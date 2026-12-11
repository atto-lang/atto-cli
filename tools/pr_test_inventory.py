"""Host reference: bind independently declared test inputs to exact local Git blobs."""
import hashlib
import json
import os
import re
import subprocess

MAX_FILE = 8 * 1024 * 1024
MAX_TOTAL = 64 * 1024 * 1024


def digest(value):
    return hashlib.sha256(json.dumps(value, ensure_ascii=True, sort_keys=True,
                                     separators=(',', ':')).encode('ascii')).hexdigest()


def path_key(path):
    if not isinstance(path, str) or not path or len(path.encode('utf-8')) > 1024:
        raise ValueError('invalid logical path')
    if any(ord(c) < 32 or 127 <= ord(c) <= 159 or c in ':\\' for c in path):
        raise ValueError('invalid logical path character')
    if any(p in ('', '.', '..') for p in path.split('/')):
        raise ValueError('invalid path component')
    return path


def inventory(repo, tree, definitions):
    env = {k: v for k, v in os.environ.items() if not k.startswith('GIT_')}
    env.update(GIT_NO_REPLACE_OBJECTS='1', GIT_NO_LAZY_FETCH='1',
               GIT_ALLOW_PROTOCOL='', GIT_OPTIONAL_LOCKS='0', GIT_TERMINAL_PROMPT='0')

    def git(*args, limit=65536):
        p = subprocess.run(['git', '--no-replace-objects', '-C', repo, *args],
                           env=env, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
                           timeout=30, check=False)
        if p.returncode or len(p.stdout) > limit:
            raise ValueError('Git object read failed or exceeds budget')
        return p.stdout

    fmt = git('rev-parse', '--show-object-format').strip().decode('ascii')
    width = {'sha1': 40, 'sha256': 64}.get(fmt)
    if width is None or not isinstance(tree, str) or not re.fullmatch('[0-9a-f]{%d}' % width, tree):
        raise ValueError('full tree object ID required')
    if git('cat-file', '-t', tree).strip() != b'tree':
        raise ValueError('expected tree object')
    if not isinstance(definitions, list) or not 1 <= len(definitions) <= 4096:
        raise ValueError('invalid test inventory size')
    cache, tests, total = {}, {}, 0

    def blob(path):
        nonlocal total
        path = path_key(path)
        if path in cache:
            return cache[path]
        if len(cache) >= 4096:
            raise ValueError('file inventory exceeds budget')
        raw = git('ls-tree', '-r', '-z', '--full-tree', tree, '--', ':(literal)' + path)
        entries = raw.split(b'\0')
        if len(entries) != 2 or entries[-1] != b'':
            raise ValueError('path must resolve to one regular Git blob')
        meta, name = entries[0].split(b'\t', 1)
        mode, kind, oid = meta.decode('ascii').split(' ')
        if name != path.encode('utf-8') or mode not in ('100644', '100755') or kind != 'blob':
            raise ValueError('non-regular or mismatched Git entry')
        if not re.fullmatch('[0-9a-f]{%d}' % width, oid):
            raise ValueError('invalid blob identity')
        size = int(git('cat-file', '-s', oid).strip())
        if not 0 <= size <= MAX_FILE or total + size > MAX_TOTAL:
            raise ValueError('test input byte budget exceeded')
        data = git('cat-file', 'blob', oid, limit=size)
        if len(data) != size or hashlib.new(fmt, b'blob ' + str(size).encode() + b'\0' + data).hexdigest() != oid:
            raise ValueError('Git blob identity mismatch')
        total += size
        cache[path] = {'path': path, 'mode': mode, 'blob': oid,
                       'sha256': hashlib.sha256(data).hexdigest()}
        return cache[path]

    for test in definitions:
        if not isinstance(test, dict) or set(test) != {'test_id', 'source', 'inputs', 'contracts'}:
            raise ValueError('invalid test definition fields')
        tid = test['test_id']
        if not isinstance(tid, str) or not re.fullmatch(r'[A-Za-z0-9_.:/-]{1,512}', tid) or tid in tests:
            raise ValueError('invalid or duplicate test ID')
        row = {'test_id': tid, 'source': blob(test['source'])}
        for role in ('inputs', 'contracts'):
            paths = test[role]
            if not isinstance(paths, list) or len(paths) > 128 or (role == 'contracts' and not paths):
                raise ValueError('invalid dependency list')
            checked = [path_key(p) for p in paths]
            if len(checked) != len(set(checked)):
                raise ValueError('duplicate dependency path')
            # Order is intentional: inputs and contract sequence can be semantic.
            row[role] = [blob(p) for p in checked]
        tests[tid] = {'definition': row, 'test_sha256': digest(row)}
    result = {'schema': 'atto-pr-test-inventory-v1', 'tree': tree,
              'object_format': fmt, 'tests': [tests[k] for k in sorted(tests)]}
    return dict(result, inventory_sha256=digest(result), merge_eligible=False,
                scope='declared Git blobs only; no dependency completeness, execution or receipt authenticity')


def review_receipts(expected, map_id, artifact_sha256, receipts):
    """Structural check only, against independently generated expected inventory."""
    hex64 = lambda s: isinstance(s, str) and re.fullmatch('[0-9a-f]{64}', s) is not None
    if not hex64(map_id) or not hex64(artifact_sha256):
        raise ValueError('invalid pinned build identity')
    if not isinstance(receipts, list) or len(receipts) > 16384:
        raise ValueError('invalid receipt inventory size')
    tests = {r['definition']['test_id']: r['test_sha256'] for r in expected['tests']}
    fields = {'test_id','test_sha256','inventory_sha256','map_id','artifact_sha256','run_id','passed','complete','lost_events'}
    grouped = {tid: [] for tid in tests}
    run_ids, unexpected = set(), set()
    for r in receipts:
        if not isinstance(r, dict) or set(r) != fields:
            raise ValueError('invalid receipt fields')
        tid, run = r['test_id'], r['run_id']
        if not all(isinstance(x,str) and re.fullmatch(r'[A-Za-z0-9_.:/-]{1,512}',x) for x in (tid,run)) or run in run_ids:
            raise ValueError('invalid or duplicate run identity')
        run_ids.add(run)
        if not all(hex64(r[k]) for k in ('test_sha256','inventory_sha256','map_id','artifact_sha256')) or type(r['passed']) is not bool or type(r['complete']) is not bool or type(r['lost_events']) is not int or not 0 <= r['lost_events'] < 2**64:
            raise ValueError('invalid receipt values')
        if tid not in tests:
            unexpected.add(tid)
            continue
        grouped[tid].append(r)
    results = []
    for tid, rows in sorted(grouped.items()):
        if len(rows) != 1:
            status = 'missing' if not rows else 'duplicate'
        else:
            r = rows[0]
            matches = (r['test_sha256'] == tests[tid] and r['inventory_sha256'] == expected['inventory_sha256'] and r['map_id'] == map_id and r['artifact_sha256'] == artifact_sha256)
            status = ('identity_mismatch' if not matches else 'invalid_execution' if not (r['passed'] and r['complete'] and r['lost_events'] == 0) else 'declared_match')
        results.append({'test_id': tid, 'status': status})
    return {'schema':'atto-pr-test-receipt-review-v1','inventory_sha256':expected['inventory_sha256'], 'map_id':map_id,'artifact_sha256':artifact_sha256,'tests':results,'unexpected_tests':sorted(unexpected),'declared_inventory_match':not unexpected and all(r['status']=='declared_match' for r in results),'merge_eligible':False,'scope':'structural declaration matching only; execution authenticity and complete input enumeration not established'}


def main():
    import argparse
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('repo')
    p.add_argument('tree')
    p.add_argument('definitions')
    p.add_argument('--receipts')
    p.add_argument('--bound-policy', action='store_true')
    p.add_argument('--map-id')
    p.add_argument('--artifact-sha256')
    a = p.parse_args()
    def load(path):
        with open(path, 'rb') as f:
            b = f.read(8*1024*1024+1)
        if len(b) > 8*1024*1024:
            raise ValueError('JSON exceeds budget')
        def unique(pairs):
            result = {}
            for k,v in pairs:
                if k in result:
                    raise ValueError('duplicate JSON key')
                result[k] = v
            return result
        return json.loads(b, object_pairs_hook=unique)
    expected = inventory(a.repo,a.tree,load(a.definitions))
    if a.bound_policy:
        if a.receipts is not None:
            p.error('--bound-policy and --receipts are exclusive')
        from pr_bound_policy import bound_policy
        expected = bound_policy(expected,a.map_id,a.artifact_sha256)
    elif a.receipts is not None:
        expected = review_receipts(expected,a.map_id,a.artifact_sha256,load(a.receipts))
    elif a.map_id is not None or a.artifact_sha256 is not None:
        p.error('build identities require --receipts or --bound-policy')
    print(json.dumps(expected,sort_keys=True))


if __name__ == '__main__':
    main()

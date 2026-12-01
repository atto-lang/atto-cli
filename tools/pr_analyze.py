"""Host reference: query pinned local PR evidence without building or merging."""
import hashlib
import json
import os
import re
import subprocess
from pathlib import Path

SIDES = ('ancestor', 'base', 'head')
HEX = re.compile(r'[0-9a-f]{64}')
OID = re.compile(r'[0-9a-f]{40}|[0-9a-f]{64}')
MAX_REPORT = 32 * 1024 * 1024


def require(ok, message):
    if not ok:
        raise ValueError(message)


def digest_id(value):
    return isinstance(value, str) and HEX.fullmatch(value) is not None


def strict_json(raw):
    require(len(raw) <= MAX_REPORT, 'report exceeds byte budget')
    def unique(pairs):
        d = {}
        for k, v in pairs:
            require(k not in d, 'duplicate JSON key')
            d[k] = v
        return d
    def reject(value):
        raise ValueError('nonfinite JSON value')
    return json.loads(raw, object_pairs_hook=unique, parse_constant=reject)


def fields(report, expected):
    require(isinstance(report, dict), 'expected evidence object')
    for k, v in expected.items():
        require(k in report and type(report[k]) is type(v) and report[k] == v,
                'evidence identity mismatch: ' + k)


def source_hashes(repo, tree):
    """Closed .atto membership only; not dependency closure or provenance."""
    require(isinstance(tree, str) and OID.fullmatch(tree) and int(tree, 16), 'invalid tree OID')
    env = {k: v for k, v in os.environ.items() if not k.startswith('GIT_')}
    env.update(GIT_NO_REPLACE_OBJECTS='1', GIT_NO_LAZY_FETCH='1', GIT_ALLOW_PROTOCOL='',
               GIT_OPTIONAL_LOCKS='0', GIT_TERMINAL_PROMPT='0')
    def git(*args, limit=MAX_REPORT):
        p = subprocess.run(['git', '--no-replace-objects', '-C', repo, *args], env=env,
                           stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, timeout=30)
        require(p.returncode == 0 and len(p.stdout) <= limit, 'Git evidence unavailable or oversized')
        return p.stdout
    require(git('cat-file', '-t', tree).strip() == b'tree', 'expected tree object')
    fmt = git('rev-parse', '--show-object-format').strip().decode('ascii')
    require(fmt in ('sha1', 'sha256') and len(tree) == (40 if fmt == 'sha1' else 64), 'object format mismatch')
    rows = git('ls-tree', '-r', '-z', '--full-tree', tree).split(b'\0')
    require(rows[-1] == b'', 'malformed tree listing')
    result, total = {}, 0
    for row in rows[:-1]:
        meta, sep, path = row.partition(b'\t')
        require(bool(sep), 'malformed tree entry')
        mode, kind, oid = meta.split(b' ')
        require(mode not in (b'120000', b'160000') and kind != b'commit', 'closed profile rejects symlinks/gitlinks')
        if not path.endswith(b'.atto'):
            continue
        require(mode in (b'100644', b'100755') and kind == b'blob', 'invalid source entry')
        name = path.decode('utf-8', errors='strict')
        require(name not in result and len(result) < 10000, 'duplicate or excessive source units')
        obj = oid.decode('ascii')
        require(OID.fullmatch(obj) and len(obj) == len(tree), 'invalid blob identity')
        size = int(git('cat-file', '-s', obj, limit=64).strip())
        total += size
        require(0 <= size <= 16*1024*1024 and total <= 128*1024*1024, 'source byte budget exceeded')
        data = git('cat-file', 'blob', obj, limit=size)
        require(len(data) == size and hashlib.new(fmt,b'blob '+str(size).encode()+b'\0'+data).hexdigest()==obj,
                'source blob identity mismatch')
        require(not data.startswith(b'version https://git-lfs.github.com/spec/v1\n'), 'unresolved LFS source')
        result[name] = hashlib.sha256(data).hexdigest()
    require(bool(result), 'no .atto source units')
    return result


def run_tool(argv):
    # Trusted operator-selected local executables. No shell, implicit fetch or build.
    p = subprocess.run(argv, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, timeout=60)
    require(p.returncode == 0, 'local evidence tool failed')
    return strict_json(p.stdout)


def analyze(repo, plan, observe, invoke, index, coverage=None):
    require(isinstance(plan,dict) and set(plan) == {'snapshots','coverage'}, 'invalid plan fields')
    snaps = plan['snapshots']
    require(isinstance(snaps,dict) and set(snaps)==set(SIDES), 'expected exactly A/B/H snapshots')
    for s in SIDES:
        p=snaps[s]
        require(isinstance(p,dict) and set(p)=={'db','snapshot_id'} and digest_id(p['snapshot_id']) and
                isinstance(p['db'],str) and p['db'] and not p['db'].startswith('-'), 'invalid snapshot pin')
    before = observe()
    require(before.get('schema')=='atto-pr-github-context-v1' and before.get('remote_freshness')=='matching_two_observations',
            'live PR context unavailable')
    reports={}
    for s in SIDES:
        p=snaps[s]
        report=invoke([index,'pr','snapshot',p['db']])
        fields(report,{'schema':'atto-pr-static-snapshot-v1','snapshot_id':p['snapshot_id']})
        require(digest_id(report.get('static_manifest_sha256')), 'missing static manifest')
        actual=source_hashes(repo,before[s]['tree'])
        fields(report,{'source_sha256_by_unit':actual})
        require(isinstance(report.get('units'),dict) and set(report['units'])==set(actual) and
                all(digest_id(v) for v in report['units'].values()), 'invalid static fingerprint inventory')
        reports[s]=report
    delta=invoke([index,'pr','delta']+[snaps[s]['db'] for s in SIDES]+[snaps[s]['snapshot_id'] for s in SIDES])
    fields(delta,dict(schema='atto-pr-static-delta-v1',merge_eligible=False,
        **{s+'_snapshot':snaps[s]['snapshot_id'] for s in SIDES},
        **{s+'_manifest':reports[s]['static_manifest_sha256'] for s in SIDES}))
    cov=None
    c=plan['coverage']
    if c is not None:
        digests=('base_map','head_map','compiler_sha256','config_sha256','base_artifact_sha256','head_artifact_sha256')
        require(coverage and isinstance(c,dict) and set(c)==set(digests)|{'db','backend','target'} and
                all(digest_id(c[k]) for k in digests) and all(isinstance(c[k],str) and c[k] and not c[k].startswith('-')
                for k in ('db','backend','target')), 'invalid coverage pins')
        expected={k:c[k] for k in digests+('backend','target')}
        for s in ('base','head'):
            expected[s+'_tree']=before[s]['tree']
            expected[s+'_manifest']=reports[s]['static_manifest_sha256']
        cov=invoke([coverage,'pr','delta',c['db'],c['base_map'],c['head_map'],expected['base_tree'],expected['head_tree'],
                    expected['base_manifest'],expected['head_manifest']])
        fields(cov,dict(schema='atto-pr-coverage-delta-v1',merge_eligible=False,**expected))
    require(observe()==before,'PR context changed during evidence queries')
    return {'schema':'atto-pr-analysis-reference-v1','context':before,'static':reports,'static_delta':delta,
            'coverage_delta':cov,'coverage_status':'not_requested' if cov is None else 'declared_identity_match',
            'merge_eligible':False,'scope':'closed .atto source membership and pinned declared reports; no candidate resolution, producer authentication, test equivalence, atomic multi-DB snapshot or merge authorization'}


def main():
    import argparse
    from github_pr_context import analyze as context
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('url');p.add_argument('--repo',required=True);p.add_argument('--repo-id',type=int,required=True)
    p.add_argument('--plan',required=True);p.add_argument('--index',required=True);p.add_argument('--coverage')
    a=p.parse_args()
    def exe(path):
        v=Path(path).resolve(strict=True)
        require(v.is_file() and os.access(v,os.X_OK),'expected trusted local executable')
        return str(v)
    with open(a.plan,'rb') as f: plan=strict_json(f.read(MAX_REPORT+1))
    if isinstance(plan,dict) and 'candidate' in plan:
        from pr_candidate import analyze_candidate
        entry=analyze_candidate
    else:
        entry=analyze
    print(json.dumps(entry(a.repo,plan,lambda:context(a.repo,a.url,a.repo_id),run_tool,exe(a.index),
                             exe(a.coverage) if a.coverage else None),sort_keys=True))


if __name__=='__main__': main()

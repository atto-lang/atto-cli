"""Read-only, exact-parent candidate evidence adapter for PR analysis."""
import hashlib
import json
import os
import subprocess

from pr_analyze import SIDES, OID, analyze, digest_id, fields, require, source_hashes


def candidate_tree(repo, commit, base, head):
    require(all(isinstance(v, str) and OID.fullmatch(v) and int(v, 16)
                for v in (commit, base, head)), 'invalid full commit identity')
    require(len({len(commit), len(base), len(head)}) == 1 and base != head,
            'mixed object formats or identical parents')
    env = {k: v for k, v in os.environ.items() if not k.startswith('GIT_')}
    env.update(GIT_NO_REPLACE_OBJECTS='1', GIT_NO_LAZY_FETCH='1',
               GIT_ALLOW_PROTOCOL='', GIT_OPTIONAL_LOCKS='0', GIT_TERMINAL_PROMPT='0')
    def git(*args):
        p = subprocess.run(['git', '--no-replace-objects', '-C', repo, *args], env=env,
                           stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, timeout=30)
        require(p.returncode == 0 and len(p.stdout) <= 1024*1024, 'Git candidate unavailable or oversized')
        return p.stdout
    fmt = git('rev-parse', '--show-object-format').strip().decode('ascii')
    require(fmt in ('sha1', 'sha256') and len(commit) == (40 if fmt == 'sha1' else 64),
            'candidate object format mismatch')
    for oid in (commit, base, head):
        require(git('cat-file', '-t', oid).strip() == b'commit', 'expected commit object')
    size = int(git('cat-file', '-s', commit).strip())
    require(0 < size <= 1024*1024, 'candidate commit size budget exceeded')
    raw = git('cat-file', 'commit', commit)
    require(len(raw) == size and hashlib.new(fmt,b'commit '+str(size).encode()+b'\0'+raw).hexdigest()==commit,
            'candidate commit hash mismatch')
    header, sep, _ = raw.partition(b'\n\n')
    require(bool(sep), 'malformed commit header')
    lines = header.split(b'\n')
    trees = [line[5:].decode('ascii') for line in lines if line.startswith(b'tree ')]
    parents = [line[7:].decode('ascii') for line in lines if line.startswith(b'parent ')]
    require(parents == [base, head], 'candidate must have exactly the ordered base and head parents')
    require(len(trees)==1 and OID.fullmatch(trees[0]) and len(trees[0])==len(commit) and
            git('cat-file','-t',trees[0]).strip()==b'tree', 'invalid candidate tree')
    return trees[0]


def expected_changes(snapshots):
    """Independent reconciliation of declared fingerprints, never semantic proof."""
    maps = [snapshots[s]['units'] for s in (*SIDES, 'candidate')]
    result = []
    for unit in sorted(set().union(*maps)):
        a,b,h,m = (v.get(unit) for v in maps)
        if a == b == h:
            classification = 'unchanged'
        elif b == h:
            classification = 'both_same_declared_change'
        elif a == b:
            classification = 'head_only'
        elif a == h:
            classification = 'base_only'
        else:
            classification = 'both_changed_differently'
        if classification == 'both_changed_differently':
            assessment = 'overlap_requires_review'
        elif m == (h if a == b else b):
            assessment = 'declared_fingerprint_preserved'
        elif classification == 'unchanged':
            assessment = 'candidate_only_change'
        else:
            assessment = 'expected_fingerprint_not_preserved'
        review = assessment != 'declared_fingerprint_preserved'
        if classification != 'unchanged' or review:
            result.append(dict(unit=unit,ancestor=a,base=b,head=h,candidate=m,
                               classification=classification,candidate_assessment=assessment,requires_review=review))
    return result


def analyze_candidate(repo, plan, observe, invoke, index, coverage=None):
    require(isinstance(plan,dict) and set(plan) in ({'snapshots','coverage','candidate'}, {'snapshots','coverage','candidate','candidate_runtime'}), 'invalid candidate plan')
    m=plan['candidate']
    require(isinstance(m,dict) and set(m)=={'commit','tree','db','snapshot_id'} and
            digest_id(m['snapshot_id']) and isinstance(m['db'],str) and m['db'] and not m['db'].startswith('-'),
            'invalid candidate pins')
    result=analyze(repo,{k:plan[k] for k in ('snapshots','coverage')},observe,invoke,index,coverage)
    before=result['context']
    tree=candidate_tree(repo,m['commit'],before['base']['commit'],before['head']['commit'])
    require(m['tree']==tree,'candidate tree mismatch')
    report=invoke([index,'pr','snapshot',m['db']])
    fields(report,{'schema':'atto-pr-static-snapshot-v1','snapshot_id':m['snapshot_id']})
    require(digest_id(report.get('static_manifest_sha256')),'invalid candidate manifest')
    actual=source_hashes(repo,tree)
    fields(report,{'source_sha256_by_unit':actual})
    require(isinstance(report.get('units'),dict) and set(report['units'])==set(actual) and
            all(digest_id(v) for v in report['units'].values()),'invalid candidate fingerprint inventory')
    all_reports=dict(result['static'],candidate=report)
    pins=[plan['snapshots'][s] for s in SIDES]+[m]
    checked=invoke([index,'pr','candidate']+[p['db'] for p in pins]+[p['snapshot_id'] for p in pins])
    expected=expected_changes(all_reports)
    fields(checked,dict(schema='atto-pr-static-candidate-v1',merge_eligible=False,
        **{s+'_snapshot':all_reports[s]['snapshot_id'] for s in all_reports},
        **{s+'_manifest':all_reports[s]['static_manifest_sha256'] for s in all_reports},
        review_count=sum(row['requires_review'] for row in expected)))
    # Canonical JSON comparison rejects bool/int equality, extra fields, omissions and duplicates.
    require(json.dumps(checked.get('changes'),sort_keys=True)==json.dumps(expected,sort_keys=True),
            'candidate classification inventory mismatch')
    result.update(schema='atto-pr-candidate-analysis-reference-v1',candidate_static=report,candidate_delta=checked,
                  candidate_commit=m['commit'],candidate_tree=tree,candidate_parent_binding='exact_ordered_parents',
                  candidate_coverage_status='NOT_ESTABLISHED',merge_eligible=False,
                  scope='declared A/B/H/M source membership and fingerprint reconciliation; exact parents do not prove correct conflict resolution; no execution authenticity or merge authorization')
    if 'candidate_runtime' in plan:
        from pr_candidate_runtime import qualify_candidate
        runtime=qualify_candidate(result,plan['candidate_runtime'],invoke,coverage)
        result.update(candidate_runtime=runtime,candidate_coverage_status=runtime['status'])
    require(observe()==before,'PR context changed during candidate analysis')
    return result

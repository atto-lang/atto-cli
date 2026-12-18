"""Candidate-only declared runtime qualification; no execution attestation."""
import hashlib
import json
import tempfile
from pathlib import Path
from pr_analyze import digest_id, fields, require, strict_json


DIGESTS = ('base_map', 'candidate_map', 'compiler_sha256', 'config_sha256',
           'base_artifact_sha256', 'candidate_artifact_sha256',
           'policy_file_sha256', 'combined_policy_sha256', 'candidate_request_sha256')


def qualify_candidate(result, spec, invoke, coverage):
    """Query B->M coverage and the independent bound semantic policy.

    One native query owns the read snapshot. No head receipt is reused as
    candidate evidence. The caller pins both policy and request identities.
    """
    require(coverage and isinstance(spec, dict) and set(spec) == set(DIGESTS) |
            {'db', 'backend', 'target', 'policy'}, 'invalid candidate runtime pins')
    require(all(digest_id(spec[k]) for k in DIGESTS), 'invalid runtime digest pin')
    require(all(isinstance(spec[k], str) and spec[k] and not spec[k].startswith('-')
                for k in ('db', 'backend', 'target', 'policy')), 'invalid runtime path or profile')
    base_tree = result['context']['base']['tree']
    tree = result['candidate_tree']
    base_manifest = result['static']['base']['static_manifest_sha256']
    manifest = result['candidate_static']['static_manifest_sha256']
    with open(spec['policy'], 'rb') as f:
        raw = f.read(8*1024*1024+1)
    require(len(raw) <= 8*1024*1024 and hashlib.sha256(raw).hexdigest() == spec['policy_file_sha256'],
            'candidate policy bytes mismatch')
    policy = strict_json(raw)
    require(isinstance(policy, dict) and set(policy) == {'version','bound','semantic'} and
            type(policy['version']) is int and policy['version']==1, 'invalid combined policy')
    bound, semantic = policy['bound'], policy['semantic']
    fields(bound, {'version':1,'map_id':spec['candidate_map'],'source_tree':tree,
                   'artifact_sha256':spec['candidate_artifact_sha256']})
    fields(semantic, {'version':1,'map_id':spec['candidate_map']})
    require(all(digest_id(bound.get(k)) for k in ('inventory_sha256','expected_tests_sha256')),
            'invalid independent inventory digests')
    tests = bound.get('expected_tests')
    require(isinstance(tests,list) and 0 < len(tests)<=4096, 'invalid expected tests')
    import re
    pairs = {}
    for t in tests:
        require(isinstance(t,dict) and set(t)=={'test_id','test_sha256'} and
                isinstance(t['test_id'],str) and re.fullmatch(r'[A-Za-z0-9_.:/-]{1,512}',t['test_id']) and
                digest_id(t['test_sha256']) and t['test_id'] not in pairs,'invalid or duplicate test identity')
        pairs[t['test_id']]=t['test_sha256']
    expected = sorted(pairs)
    projection = hashlib.sha256(b'atto-bound-test-set-v1\n'+json.dumps(sorted(pairs.items()),
                                separators=(',',':')).encode('ascii')).hexdigest()
    require(projection==bound['expected_tests_sha256'],'test content projection mismatch')
    ids=semantic.get('expected_tests')
    require(isinstance(ids,list) and all(isinstance(x,str) for x in ids) and sorted(ids)==expected,
            'semantic and bound test sets differ')
    request={'version':1,'base_map':spec['base_map'],'candidate_map':spec['candidate_map'],
             'base_tree':base_tree,'candidate_tree':tree,'base_manifest':base_manifest,
             'candidate_manifest':manifest,'policy':policy}
    # Serialize the already validated policy, not a mutable external file path.
    with tempfile.TemporaryDirectory(prefix='atto-candidate-policy-') as d:
        path=Path(d,'request.json')
        path.write_bytes(json.dumps(request,ensure_ascii=True,separators=(',',':')).encode('ascii'))
        atomic=invoke([coverage,'pr','qualify-candidate',spec['db'],str(path)])
    fields(atomic, {'schema':'atto-pr-candidate-qualification-v1','candidate_map':spec['candidate_map'],
                    'candidate_tree':tree,'candidate_manifest':manifest,
                    'candidate_request_sha256':spec['candidate_request_sha256'],
                    'single_read_transaction':True,'declared_candidate_gate':True,
                    'g8_certified':False,'merge_eligible':False})
    delta=atomic.get('coverage_delta')
    fields(delta, {'schema':'atto-pr-coverage-delta-v1','merge_eligible':False,
                   'base_map':spec['base_map'],'head_map':spec['candidate_map'],
                   'base_tree':base_tree,'head_tree':tree,'base_manifest':base_manifest,'head_manifest':manifest,
                   'base_artifact_sha256':spec['base_artifact_sha256'],
                   'head_artifact_sha256':spec['candidate_artifact_sha256'],
                   **{k:spec[k] for k in ('compiler_sha256','config_sha256','backend','target')},
                   'head_has_eligible_run':True})
    gate=atomic.get('qualification')
    fields(gate, {'schema':'atto-pr-combined-qualification-v1','map_id':spec['candidate_map'],
                  'combined_policy_sha256':spec['combined_policy_sha256'],
                  'declared_combined_gate':True,'g8_certified':False,'merge_eligible':False})
    fields(gate.get('bound'), {'schema':'atto-pr-bound-receipt-review-v1','map_id':spec['candidate_map'],
          'source_tree':tree,'artifact_sha256':spec['candidate_artifact_sha256'],
          'inventory_sha256':bound['inventory_sha256'],'expected_tests_sha256':projection,
          'declared_inventory_match':True,'g8_certified':False,'merge_eligible':False,
          'unexpected_tests':[],'tests':[{'test_id':t,'status':'declared_match'} for t in expected]})
    fields(gate.get('semantic'), {'map_id':spec['candidate_map'],'policy_gate':True,
           'semantic_gate':True,'g8_certified':False,'missing_tests':[],'unexpected_tests':[],
           'invalid_or_duplicate_tests':[],'missing_required_kinds':[],
           'critical_sites_without_contract':[],'missing_assertions':[]})
    sem=gate['semantic']
    require(type(sem.get('total')) is int and sem['total']>0 and type(sem.get('covered')) is int and
            sem['covered']==sem['total'],'nonvacuous complete declared site coverage required')
    return {'schema':'atto-pr-candidate-runtime-reference-v1','candidate_tree':tree,
            'candidate_map':spec['candidate_map'],'candidate_manifest':manifest,
            'candidate_artifact_sha256':spec['candidate_artifact_sha256'],
            'policy_file_sha256':spec['policy_file_sha256'],'candidate_request_sha256':spec['candidate_request_sha256'],
            'single_read_transaction':True,'coverage_delta':delta,'qualification':gate,
            'status':'DECLARED_BOUND_SEMANTIC_MATCH','merge_eligible':False,
            'scope':'pinned candidate map, content-bound test set and declared semantic gate; delta and qualification share one native read snapshot; no authenticity, complete obligations or merge authorization'}

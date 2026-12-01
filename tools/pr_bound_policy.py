"""Reference adapter: derive native coverage policy from a fresh Git inventory."""
import hashlib
import json
import re


def bound_policy(inventory, map_id, artifact_sha256):
    def hex64(v):
        return isinstance(v,str) and re.fullmatch('[0-9a-f]{64}',v) is not None
    if not hex64(map_id) or not hex64(artifact_sha256):
        raise ValueError('invalid pinned build identity')
    # Inventory is generated in this process by pr_test_inventory.inventory;
    # do not accept a previously stored report as an independent inventory.
    keys = ('schema','tree','object_format','tests')
    payload = {k:inventory[k] for k in keys}
    encode = lambda v: json.dumps(v, ensure_ascii=True, sort_keys=True, separators=(',', ':')).encode('ascii')
    if payload['schema'] != 'atto-pr-test-inventory-v1' or hashlib.sha256(encode(payload)).hexdigest()!=inventory['inventory_sha256']:
        raise ValueError('inventory digest mismatch')
    width = {'sha1':40,'sha256':64}.get(payload['object_format'])
    if not width or not re.fullmatch('[0-9a-f]{%d}'%width,payload['tree']) or not int(payload['tree'],16):
        raise ValueError('invalid tree identity')
    tests = payload['tests']
    if not isinstance(tests,list) or not 1 <= len(tests) <= 4096:
        raise ValueError('invalid test inventory')
    pairs = {}
    for item in tests:
        definition = item['definition']
        tid = definition['test_id']
        h = item['test_sha256']
        if not isinstance(tid,str) or not re.fullmatch(r'[A-Za-z0-9_.:/-]{1,512}',tid) or tid in pairs or not hex64(h) or hashlib.sha256(encode(definition)).hexdigest()!=h:
            raise ValueError('invalid or duplicate test content identity')
        pairs[tid]=h
    ordered = sorted(pairs.items())
    # Exact Rust domain and serde_json tuple encoding: ASCII-only IDs and hashes.
    projection = hashlib.sha256(b'atto-bound-test-set-v1\n'+encode(ordered)).hexdigest()
    return {'version':1,'map_id':map_id,'source_tree':payload['tree'],
            'inventory_sha256':inventory['inventory_sha256'],'artifact_sha256':artifact_sha256,
            'expected_tests_sha256':projection,
            'expected_tests':[{'test_id':t,'test_sha256':h} for t,h in ordered]}

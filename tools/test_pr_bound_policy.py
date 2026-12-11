import hashlib
import json
import unittest
from pr_bound_policy import bound_policy


def digest(value):
    return hashlib.sha256(json.dumps(value,ensure_ascii=True,sort_keys=True,separators=(',', ':')).encode('ascii')).hexdigest()


def inventory(ids):
    tests=[]
    for tid in ids:
        d={'test_id':tid,'source':{'path':'é.atto'},'inputs':[],'contracts':[{'path':'contract'}]}
        tests.append({'definition':d,'test_sha256':digest(d)})
    p={'schema':'atto-pr-test-inventory-v1','tree':'a'*40,'object_format':'sha1','tests':tests}
    return dict(p,inventory_sha256=digest(p))


class TestPolicy(unittest.TestCase):
    def test_projection_and_order(self):
        a=bound_policy(inventory(['z','a']), 'b'*64,'c'*64)
        b=bound_policy(inventory(['a','z']), 'b'*64,'c'*64)
        self.assertEqual(a['expected_tests_sha256'],b['expected_tests_sha256'])
        self.assertNotEqual(a['inventory_sha256'],b['inventory_sha256'])
        self.assertEqual([t['test_id'] for t in a['expected_tests']],['a','z'])
        pairs=[[t['test_id'],t['test_sha256']] for t in a['expected_tests']]
        self.assertEqual(a['expected_tests_sha256'],hashlib.sha256(b'atto-bound-test-set-v1\n'+json.dumps(pairs,separators=(',',':')).encode()).hexdigest())
    def test_invalid(self):
        for ids in ([],['a','a'],['a b'],['é']):
            with self.assertRaises(ValueError):bound_policy(inventory(ids),'b'*64,'c'*64)
        for field in ('inventory_sha256','tree'):
            p=inventory(['a']);p[field]='0'*64
            with self.assertRaises(ValueError):bound_policy(p,'b'*64,'c'*64)
        p=inventory(['a']);p['tests'][0]['definition']['source']['path']='changed'
        p['inventory_sha256']=digest({k:p[k] for k in ('schema','tree','object_format','tests')})
        with self.assertRaises(ValueError):bound_policy(p,'b'*64,'c'*64)
    def test_rust_reference_vector(self):
        # Native Rust #23 uses this fixed sorted pair projection vector.
        self.assertEqual(hashlib.sha256(b'atto-bound-test-set-v1\n'+json.dumps([['t','e'*64]],separators=(',',':')).encode()).hexdigest(),'801d8809662a7141064ffbdb856659f68a06e9aa598092e50256ddf2456f1b5e')


if __name__=='__main__':unittest.main()

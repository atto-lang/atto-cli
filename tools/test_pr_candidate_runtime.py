import copy
import hashlib
import itertools
import json
import tempfile
import unittest
from pathlib import Path
from pr_candidate_runtime import qualify_candidate


class RuntimeTests(unittest.TestCase):
    def setUp(self):
        d=tempfile.TemporaryDirectory();self.addCleanup(d.cleanup)
        self.result={'context':{'base':{'tree':'a'*40}},'candidate_tree':'b'*40,
                     'static':{'base':{'static_manifest_sha256':'a'*64}},
                     'candidate_static':{'static_manifest_sha256':'b'*64}}
        self.spec={k:str(i+1)*64 for i,k in enumerate(('base_map','candidate_map','compiler_sha256',
                   'config_sha256','base_artifact_sha256','candidate_artifact_sha256','combined_policy_sha256','candidate_request_sha256'))}
        self.spec.update(db='runtime.sqlite',backend='rs',target='wasm',policy=str(Path(d.name,'policy.json')))
        test_hash='e'*64
        projection=hashlib.sha256(b'atto-bound-test-set-v1\n'+json.dumps([['t',test_hash]],separators=(',',':')).encode()).hexdigest()
        self.policy={'version':1,'bound':{'version':1,'map_id':self.spec['candidate_map'],'source_tree':'b'*40,
                     'artifact_sha256':self.spec['candidate_artifact_sha256'],'inventory_sha256':'f'*64,
                     'expected_tests_sha256':projection,'expected_tests':[{'test_id':'t','test_sha256':test_hash}]},
                     'semantic':{'version':1,'map_id':self.spec['candidate_map'],'expected_tests':['t'],
                                 'required_kinds':['function'],'required_assertions':[]}}
        self.pin()
        self.delta={'schema':'atto-pr-coverage-delta-v1','merge_eligible':False,'base_tree':'a'*40,'head_tree':'b'*40,
                    'base_manifest':'a'*64,'head_manifest':'b'*64,'base_map':self.spec['base_map'],
                    'head_map':self.spec['candidate_map'],'head_has_eligible_run':True,
                    'base_artifact_sha256':self.spec['base_artifact_sha256'],
                    'head_artifact_sha256':self.spec['candidate_artifact_sha256'],
                    **{k:self.spec[k] for k in ('compiler_sha256','config_sha256','backend','target')}}
        self.gate={'schema':'atto-pr-combined-qualification-v1','map_id':self.spec['candidate_map'],
                   'combined_policy_sha256':self.spec['combined_policy_sha256'],'declared_combined_gate':True,
                   'g8_certified':False,'merge_eligible':False,
                   'bound':{'schema':'atto-pr-bound-receipt-review-v1','map_id':self.spec['candidate_map'],
                            'source_tree':'b'*40,'artifact_sha256':self.spec['candidate_artifact_sha256'],
                            'inventory_sha256':'f'*64,'expected_tests_sha256':projection,'declared_inventory_match':True,
                            'g8_certified':False,'merge_eligible':False,'unexpected_tests':[],
                            'tests':[{'test_id':'t','status':'declared_match'}]},
                   'semantic':{'map_id':self.spec['candidate_map'],'policy_gate':True,'semantic_gate':True,
                               'g8_certified':False,'total':1,'covered':1,
                               **{k:[] for k in ('missing_tests','unexpected_tests','invalid_or_duplicate_tests',
                                  'missing_required_kinds','critical_sites_without_contract','missing_assertions')}}}
        self.atomic={'schema':'atto-pr-candidate-qualification-v1','candidate_map':self.spec['candidate_map'],
                     'candidate_tree':'b'*40,'candidate_manifest':'b'*64,
                     'candidate_request_sha256':self.spec['candidate_request_sha256'],
                     'single_read_transaction':True,'declared_candidate_gate':True,
                     'g8_certified':False,'merge_eligible':False}
        self.calls=[]
    def pin(self):
        self.raw=json.dumps(self.policy).encode();Path(self.spec['policy']).write_bytes(self.raw)
        self.spec['policy_file_sha256']=hashlib.sha256(self.raw).hexdigest()
    def invoke(self,args):
        self.calls.append(args)
        self.assertEqual(args[1:3],['pr','qualify-candidate'])
        Path(self.spec['policy']).write_bytes(b'changed')
        request=json.loads(Path(args[-1]).read_bytes())
        self.assertEqual(request,{'version':1,'base_map':self.spec['base_map'],
            'candidate_map':self.spec['candidate_map'],'base_tree':'a'*40,'candidate_tree':'b'*40,
            'base_manifest':'a'*64,'candidate_manifest':'b'*64,'policy':json.loads(self.raw)})
        return dict(copy.deepcopy(self.atomic),coverage_delta=copy.deepcopy(self.delta),qualification=copy.deepcopy(self.gate))
    def run_gate(self):
        Path(self.spec['policy']).write_bytes(self.raw)
        return qualify_candidate(self.result,self.spec,self.invoke,'coverage')
    def test_exact_candidate_and_policy_copy(self):
        r=self.run_gate();self.assertEqual(r['status'],'DECLARED_BOUND_SEMANTIC_MATCH')
        self.assertFalse(r['merge_eligible']);self.assertEqual(len(self.calls),1)
        self.assertIs(r['single_read_transaction'],True)
        self.assertFalse(Path(self.calls[-1][-1]).exists())
    def test_head_substitution_and_bad_policy(self):
        for k in ('source_tree','map_id','artifact_sha256'):
            original=self.policy['bound'][k];self.policy['bound'][k]='0'*len(original);self.pin()
            with self.assertRaises(ValueError):self.run_gate()
            self.policy['bound'][k]=original;self.pin()
        self.policy['semantic']['expected_tests']=['other'];self.pin()
        with self.assertRaises(ValueError):self.run_gate()
    def test_missing_or_vacuous_report(self):
        for k,v in [('total',0),('covered',0),('covered',True),('missing_assertions',['x'])]:
            old=self.gate['semantic'][k];self.gate['semantic'][k]=v
            with self.assertRaises(ValueError):self.run_gate()
            self.gate['semantic'][k]=old
        self.spec['policy_file_sha256']='0'*64
        with self.assertRaises(ValueError):self.run_gate()
    def test_exhaustive_cross_lane_conditions(self):
        original_delta,original_gate,original_atomic=copy.deepcopy(self.delta),copy.deepcopy(self.gate),copy.deepcopy(self.atomic)
        mutations=[('delta','head_tree','0'*40),('delta','head_map','0'*64),
                   ('delta','head_manifest','0'*64),('delta','head_artifact_sha256','0'*64),
                   ('delta','head_has_eligible_run',False),('gate','combined_policy_sha256','0'*64),
                   ('gate','declared_combined_gate',False),('bound','declared_inventory_match',False),
                   ('bound','expected_tests_sha256','0'*64),('semantic','semantic_gate',False),
                   ('atomic','single_read_transaction',False),('atomic','candidate_request_sha256','0'*64)]
        for bits in itertools.product((False,True),repeat=len(mutations)):
            self.delta,self.gate,self.atomic=copy.deepcopy(original_delta),copy.deepcopy(original_gate),copy.deepcopy(original_atomic)
            lanes={'delta':self.delta,'gate':self.gate,'bound':self.gate['bound'],'semantic':self.gate['semantic'],'atomic':self.atomic}
            for bit,(lane,k,v) in zip(bits,mutations):
                if bit:lanes[lane][k]=v
            if any(bits):
                with self.assertRaises(ValueError):self.run_gate()
            else:self.assertFalse(self.run_gate()['merge_eligible'])


if __name__=='__main__':unittest.main()

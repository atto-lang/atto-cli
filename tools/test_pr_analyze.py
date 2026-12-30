import copy
import hashlib
import json
import subprocess
import tempfile
import unittest
from pathlib import Path
from pr_analyze import analyze, source_hashes, strict_json, SIDES, fields


class AnalysisTests(unittest.TestCase):
    def setUp(self):
        tmp=tempfile.TemporaryDirectory(); self.addCleanup(tmp.cleanup)
        self.repo=tmp.name
        self.git('init','-q')
        self.context={'schema':'atto-pr-github-context-v1','remote_freshness':'matching_two_observations'}
        self.plan={'snapshots':{},'coverage':None}; self.reports={}
        for i,s in enumerate(SIDES):
            data=f'fnc main(): int {{ return {i}; }}\n'.encode()
            Path(self.repo,'main.atto').write_bytes(data)
            self.git('add','main.atto'); tree=self.git('write-tree')
            self.context[s]={'tree':tree}
            sid=str(i+1)*64; manifest=str(i+4)*64
            self.plan['snapshots'][s]={'db':s+'.db','snapshot_id':sid}
            self.reports[s+'.db']={'schema':'atto-pr-static-snapshot-v1','snapshot_id':sid,
                'static_manifest_sha256':manifest,'source_sha256_by_unit':{'main.atto':hashlib.sha256(data).hexdigest()},
                'units':{'main.atto':'a'*64}}
        self.delta=dict(schema='atto-pr-static-delta-v1',merge_eligible=False,
            **{s+'_snapshot':self.plan['snapshots'][s]['snapshot_id'] for s in SIDES},
            **{s+'_manifest':self.reports[s+'.db']['static_manifest_sha256'] for s in SIDES})
        self.calls=[]
    def git(self,*args):
        return subprocess.check_output(['git','-C',self.repo,*args]).decode().strip()
    def invoke(self,args):
        self.calls.append(args)
        if args[:3]==['index','pr','snapshot']:return copy.deepcopy(self.reports[args[3]])
        if args[:3]==['index','pr','delta']:return copy.deepcopy(self.delta)
        if args[:3]==['coverage','pr','delta']:return copy.deepcopy(self.cov)
        raise AssertionError(args)
    def run_analysis(self,observe=None):
        return analyze(self.repo,self.plan,observe or (lambda:copy.deepcopy(self.context)),self.invoke,'index','coverage')
    def test_pinned_sources_not_worktree(self):
        Path(self.repo,'main.atto').write_text('changed')
        result=self.run_analysis()
        self.assertEqual(result['coverage_status'],'not_requested'); self.assertFalse(result['merge_eligible'])
        self.assertEqual(len(self.calls),4)
    def test_static_mismatch(self):
        self.reports['base.db']['source_sha256_by_unit']['main.atto']='0'*64
        with self.assertRaisesRegex(ValueError,'source_sha256_by_unit'):self.run_analysis()
    def test_stale_delta(self):
        self.delta['head_snapshot']='0'*64
        with self.assertRaisesRegex(ValueError,'head_snapshot'):self.run_analysis()
    def test_remote_change(self):
        changed=copy.deepcopy(self.context); changed['head']['tree']='0'*40
        states=iter([self.context,changed])
        with self.assertRaisesRegex(ValueError,'context changed'):self.run_analysis(lambda:next(states))
    def test_coverage_pins(self):
        c={'db':'runtime.db','base_map':'a'*64,'head_map':'b'*64,'compiler_sha256':'c'*64,
            'config_sha256':'d'*64,'base_artifact_sha256':'e'*64,'head_artifact_sha256':'f'*64,
            'backend':'rs','target':'wasm'}
        self.plan['coverage']=c
        self.cov=dict(schema='atto-pr-coverage-delta-v1',merge_eligible=False,**{k:v for k,v in c.items() if k!='db'})
        for s in ('base','head'):
            self.cov[s+'_tree']=self.context[s]['tree'];self.cov[s+'_manifest']=self.delta[s+'_manifest']
        self.assertEqual(self.run_analysis()['coverage_status'],'declared_identity_match')
        original=copy.deepcopy(self.cov)
        for key in original:
            self.cov=copy.deepcopy(original); self.cov[key]='wrong'
            with self.subTest(key=key),self.assertRaises(ValueError):self.run_analysis()
    def test_identity_product(self):
        expected={'schema':'atto-pr-coverage-delta-v1','merge_eligible':False,
            **{k:'a'*64 for k in ('base_map','head_map','base_manifest','head_manifest',
                'compiler_sha256','config_sha256','base_artifact_sha256','head_artifact_sha256')},
            'base_tree':'b'*40,'head_tree':'c'*40,'backend':'rs','target':'wasm'}
        keys=list(expected)
        checked=0
        for mask in range(1<<len(keys)):
            candidate=dict(expected)
            for i,k in enumerate(keys):
                if mask & (1<<i): candidate[k]=True if k=='merge_eligible' else 'wrong'
            if mask:
                with self.assertRaises(ValueError): fields(candidate,expected)
            else: fields(candidate,expected)
            checked+=1
        self.assertEqual(checked,16384)
        for k in keys:
            candidate=dict(expected); del candidate[k]
            with self.assertRaises(ValueError):fields(candidate,expected)
        with self.assertRaises(ValueError):fields(dict(expected,merge_eligible=0),expected)

    def test_unsupported_tree_and_json(self):
        Path(self.repo,'link').symlink_to('main.atto');self.git('add','link')
        with self.assertRaisesRegex(ValueError,'symlinks'):source_hashes(self.repo,self.git('write-tree'))
        for raw in (b'{"a":1,"a":2}',b'{"a":NaN}'):
            with self.assertRaises(ValueError):strict_json(raw)


if __name__=='__main__': unittest.main()

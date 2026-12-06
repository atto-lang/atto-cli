import copy
import itertools
import subprocess
import tempfile
import unittest
from pathlib import Path
from pr_candidate import candidate_tree, expected_changes, analyze_candidate


class CandidateTests(unittest.TestCase):
    def setUp(self):
        t=tempfile.TemporaryDirectory(); self.addCleanup(t.cleanup)
        self.repo=t.name
        self.git('init','-q')
        self.git('config','user.name','Fixture')
        self.git('config','user.email','fixture@example.invalid')
        Path(self.repo,'main.atto').write_text('fnc main(): int { return 0; }\n')
        self.git('add','main.atto'); self.tree=self.git('write-tree')
        self.a=self.git('commit-tree',self.tree,'-m','ancestor')
        self.b=self.git('commit-tree',self.tree,'-p',self.a,'-m','base')
        self.h=self.git('commit-tree',self.tree,'-p',self.a,'-m','head')
        self.m=self.git('commit-tree',self.tree,'-p',self.b,'-p',self.h,'-m','candidate')
    def git(self,*args):
        return subprocess.check_output(['git','-C',self.repo,*args]).decode().strip()
    def test_exact_parents(self):
        self.assertEqual(candidate_tree(self.repo,self.m,self.b,self.h),self.tree)
        for wrong in (self.a,self.b,self.h,self.tree):
            with self.assertRaises(ValueError):candidate_tree(self.repo,wrong,self.b,self.h)
        with self.assertRaises(ValueError):candidate_tree(self.repo,self.m,self.h,self.b)
        extra=self.git('commit-tree',self.tree,'-p',self.b,'-p',self.h,'-p',self.a,'-m','octopus')
        with self.assertRaises(ValueError):candidate_tree(self.repo,extra,self.b,self.h)
    def test_exhaustive_partition(self):
        values=(None,'a','b','c')
        for a,b,h,m in itertools.product(values,repeat=4):
            reports={s:{'units':{} if v is None else {'unit':v}} for s,v in zip(('ancestor','base','head','candidate'),(a,b,h,m))}
            rows=expected_changes(reports)
            overlap=len({a,b,h})==3
            wanted=set((b,h))-{a}
            desired=next(iter(wanted)) if len(wanted)==1 else a
            preserve=not overlap and m==desired
            self.assertEqual(not rows,a==b==h==m)
            if rows:
                self.assertEqual(rows[0]['requires_review'],not preserve)
                self.assertEqual(rows[0]['candidate_assessment']=='overlap_requires_review',overlap)
    def test_replace_ref_not_used(self):
        wrong=self.git('commit-tree',self.tree,'-p',self.h,'-p',self.b,'-m','reverse')
        self.git('replace',wrong,self.m)
        with self.assertRaises(ValueError):candidate_tree(self.repo,wrong,self.b,self.h)
    def test_read_only_orchestration(self):
        import hashlib
        digest=hashlib.sha256(Path(self.repo,'main.atto').read_bytes()).hexdigest()
        names=('ancestor','base','head','candidate')
        reports={s+'.db':{'schema':'atto-pr-static-snapshot-v1','snapshot_id':str(i+1)*64,
            'static_manifest_sha256':str(i+5)*64,'source_sha256_by_unit':{'main.atto':digest},
            'units':{'main.atto':str(i+1)*64}} for i,s in enumerate(names)}
        context={'schema':'atto-pr-github-context-v1','remote_freshness':'matching_two_observations',
                 **{s:{'commit':c,'tree':self.tree} for s,c in zip(names,(self.a,self.b,self.h))}}
        plan={'snapshots':{s:{'db':s+'.db','snapshot_id':reports[s+'.db']['snapshot_id']} for s in names[:3]},
            'coverage':None,'candidate':{'commit':self.m,'tree':self.tree,'db':'candidate.db','snapshot_id':'4'*64}}
        def delta(schema,selected):
            return dict(schema=schema,merge_eligible=False,**{s+'_snapshot':reports[s+'.db']['snapshot_id'] for s in selected},
                        **{s+'_manifest':reports[s+'.db']['static_manifest_sha256'] for s in selected})
        cand=delta('atto-pr-static-candidate-v1',names)
        cand.update(review_count=1,changes=[dict(unit='main.atto',ancestor='1'*64,base='2'*64,head='3'*64,candidate='4'*64,
            classification='both_changed_differently',candidate_assessment='overlap_requires_review',requires_review=True)])
        def invoke(args):
            if args[2]=='snapshot':return copy.deepcopy(reports[args[3]])
            if args[2]=='delta':return delta('atto-pr-static-delta-v1',names[:3])
            if args[2]=='candidate':return copy.deepcopy(cand)
            raise AssertionError(args)
        def run(observe=lambda:copy.deepcopy(context)):
            return analyze_candidate(self.repo,plan,observe,invoke,'index')
        result=run()
        self.assertEqual(result['candidate_tree'],self.tree)
        self.assertEqual(result['candidate_coverage_status'],'NOT_ESTABLISHED')
        self.assertFalse(result['merge_eligible'])
        for key in ('review_count','candidate_manifest','candidate_snapshot','changes'):
            original=cand[key];cand[key]=None
            with self.assertRaises(ValueError):run()
            cand[key]=original
        from unittest.mock import patch
        plan['candidate_runtime']={'independent':'pins'}
        with patch('pr_candidate_runtime.qualify_candidate',return_value={'status':'DECLARED_BOUND_SEMANTIC_MATCH'}) as runtime:
            qualified=run()
            self.assertEqual(qualified['candidate_coverage_status'],'DECLARED_BOUND_SEMANTIC_MATCH')
            self.assertFalse(qualified['merge_eligible'])
            runtime.assert_called_once()
            changed=copy.deepcopy(context);changed['head']['commit']='0'*40
            states=iter([context,context,changed])
            with self.assertRaisesRegex(ValueError,'context changed'):run(lambda:next(states))
        del plan['candidate_runtime']
        changed=copy.deepcopy(context);changed['head']['commit']='0'*40
        states=iter([context,context,changed])
        with self.assertRaisesRegex(ValueError,'context changed'):run(lambda:next(states))


if __name__=='__main__': unittest.main()

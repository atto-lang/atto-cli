import os
import subprocess
import tempfile
import unittest
from pr_test_inventory import inventory, review_receipts


class InventoryTests(unittest.TestCase):
    def setUp(self):
        t = tempfile.TemporaryDirectory()
        self.addCleanup(t.cleanup)
        self.repo = t.name
        self.git('init', '-q')
        self.defs = [{'test_id': 'a', 'source': 'test.atto', 'inputs': ['input', 'other'], 'contracts': ['contract']}]
        for p in ('test.atto', 'input', 'other', 'contract'):
            with open(os.path.join(self.repo, p), 'wb') as f:
                f.write(p.encode())
        self.git('add', '.')
        self.tree = self.git('write-tree')

    def git(self, *args):
        return subprocess.check_output(['git', '-C', self.repo, *args]).decode().strip()

    def test_exact_tree_not_worktree(self):
        a = inventory(self.repo, self.tree, self.defs)
        with open(os.path.join(self.repo, 'input'), 'wb') as f:
            f.write(b'new')
        self.assertEqual(a, inventory(self.repo, self.tree, self.defs))
        self.git('add', 'input')
        b = inventory(self.repo, self.git('write-tree'), self.defs)
        self.assertNotEqual(a['tests'][0]['test_sha256'], b['tests'][0]['test_sha256'])
        self.assertNotEqual(a['inventory_sha256'], b['inventory_sha256'])
        self.assertFalse(b['merge_eligible'])

    def test_order_and_unrelated_change(self):
        a = inventory(self.repo, self.tree, self.defs)
        b = inventory(self.repo, self.tree, [dict(self.defs[0], inputs=['other','input'])])
        self.assertNotEqual(a['tests'], b['tests'])
        with open(os.path.join(self.repo, 'unrelated'), 'w') as f:
            f.write('new')
        self.git('add', 'unrelated')
        c = inventory(self.repo, self.git('write-tree'), self.defs)
        self.assertEqual(a['tests'], c['tests'])
        self.assertNotEqual(a['inventory_sha256'], c['inventory_sha256'])

    def test_invalid_path_and_inventory(self):
        for path in ('../input','/input','./input','missing','input/',':(glob)*','input\\x'):
            with self.subTest(path=path), self.assertRaises(ValueError):
                inventory(self.repo, self.tree, [dict(self.defs[0], source=path)])
        for defs in ([], self.defs*2, [dict(self.defs[0], contracts=[])], [dict(self.defs[0], inputs=['input','input'])]):
            with self.assertRaises(ValueError):
                inventory(self.repo, self.tree, defs)

    def test_symlink_and_non_tree(self):
        os.symlink('input', os.path.join(self.repo, 'link'))
        self.git('add', 'link')
        with self.assertRaises(ValueError):
            inventory(self.repo, self.git('write-tree'), [dict(self.defs[0], source='link')])
        with self.assertRaises(ValueError):
            inventory(self.repo, self.git('rev-parse', ':input'), self.defs)

    def test_literal_unicode_and_mode_identity(self):
        p = 'a [é].atto'
        with open(os.path.join(self.repo, p), 'w') as f:
            f.write('fixture')
        self.git('add', p)
        defs = [dict(self.defs[0], source=p)]
        a = inventory(self.repo, self.git('write-tree'), defs)
        self.git('update-index', '--chmod=+x', p)
        b = inventory(self.repo, self.git('write-tree'), defs)
        self.assertNotEqual(a['tests'], b['tests'])

    def test_receipt_admission_exhaustive(self):
        import itertools
        expected = inventory(self.repo, self.tree, self.defs)
        good = dict(test_id='a', test_sha256=expected['tests'][0]['test_sha256'],
                    inventory_sha256=expected['inventory_sha256'], map_id='a'*64,
                    artifact_sha256='b'*64, run_id='r', passed=True, complete=True, lost_events=0)
        fields = ['test_sha256','inventory_sha256','map_id','artifact_sha256','passed','complete','lost_events']
        wrong = ['c'*64,'c'*64,'c'*64,'c'*64,False,False,1]
        for bits in itertools.product([False,True],repeat=len(fields)):
            r = dict(good)
            for bit,k,v in zip(bits,fields,wrong):
                if bit:r[k]=v
            report = review_receipts(expected,'a'*64,'b'*64,[r])
            self.assertEqual(report['declared_inventory_match'],not any(bits))
            self.assertFalse(report['merge_eligible'])
        for rows in ([],[good,dict(good,run_id='other')],[good,dict(good,run_id='other',test_id='unexpected')]):
            self.assertFalse(review_receipts(expected,'a'*64,'b'*64,rows)['declared_inventory_match'])
        with self.assertRaises(ValueError):
            review_receipts(expected,'a'*64,'b'*64,[good,good])


if __name__ == '__main__':
    unittest.main()

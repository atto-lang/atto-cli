import copy
import os
import subprocess
import tempfile
import unittest
from github_pr_context import analyze, parse_url


class TestGitHubContext(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.repo = tmp.name
        self.env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
        self.env.update(GIT_AUTHOR_NAME="Test", GIT_AUTHOR_EMAIL="test@example.invalid",
                        GIT_COMMITTER_NAME="Test", GIT_COMMITTER_EMAIL="test@example.invalid")
        self.git("init", "-q", "--object-format=sha1")
        self.tree = self.git("mktree", data="")
        self.a = self.git("commit-tree", self.tree, "-m", "a")
        self.b = self.git("commit-tree", self.tree, "-p", self.a, "-m", "b")
        self.h = self.git("commit-tree", self.tree, "-p", self.a, "-m", "h")
        self.url = "https://github.com/atto-lang/atto-source.rs/pull/123"
        self.data = {"number": 123, "state": "open", "merged": False, "draft": True,
                     "base": {"repo": {"id": 101, "full_name": "atto-lang/atto-source.rs"}, "ref": "main", "sha": self.b},
                     "head": {"repo": {"id": 202, "full_name": "fork/atto-source.rs"}, "ref": "work", "sha": self.h}}

    def git(self, *args, data=None):
        return subprocess.run(["git", "-C", self.repo, *args], input=data, text=True,
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                              check=True, env=self.env).stdout.strip()

    def run_pair(self, last=None, first=None, repo_id=101):
        values = iter([self.data if first is None else first, self.data if last is None else last])
        def read(repo, number):
            self.assertEqual((repo, number), ("atto-lang/atto-source.rs", 123))
            return next(values)
        return analyze(self.repo, self.url, repo_id, read)

    def test_fork_and_real_git_ancestor(self):
        result = self.run_pair()
        self.assertEqual(result["ancestor"]["commit"], self.a)
        self.assertEqual(result["base"]["tree"], self.tree)
        self.assertEqual(result["github"]["head"]["repo_id"], 202)
        self.assertEqual(result["remote_freshness"], "matching_two_observations")
        self.assertFalse(result["merge_eligible"])

    def test_moved_head_or_base_and_metadata(self):
        for side, key, value in [("head", "sha", self.b), ("base", "sha", self.h),
                                 ("head", "ref", "different"), ("base", "ref", "release")]:
            last = copy.deepcopy(self.data)
            last[side][key] = value
            with self.subTest(side=side, key=key), self.assertRaisesRegex(ValueError, "changed"):
                self.run_pair(last=last)
        last = copy.deepcopy(self.data)
        last["draft"] = False
        with self.assertRaisesRegex(ValueError, "changed"):
            self.run_pair(last=last)

    def test_repository_identity_and_deleted_fork(self):
        with self.assertRaisesRegex(ValueError, "base repository identity"):
            self.run_pair(repo_id=102)
        last = copy.deepcopy(self.data)
        last["head"]["repo"]["id"] = 999
        with self.assertRaisesRegex(ValueError, "changed"):
            self.run_pair(last=last)
        last["head"]["repo"] = None
        with self.assertRaises(ValueError):
            self.run_pair(last=last)

    def test_closed_missing_objects_and_malformed(self):
        for field, value in [("state", "closed"), ("merged", True), ("number", True)]:
            first = dict(self.data, **{field: value})
            with self.subTest(field=field), self.assertRaises(ValueError):
                self.run_pair(first=first)
        first = copy.deepcopy(self.data)
        first["head"]["sha"] = "0" * 40
        with self.assertRaises(ValueError):
            self.run_pair(first=first)
        first["head"]["sha"] = "HEAD"
        with self.assertRaises(ValueError):
            self.run_pair(first=first)

    def test_url_strict(self):
        self.assertEqual(parse_url(self.url), ("atto-lang/atto-source.rs", 123))
        for suffix in ["?x=1", "#discussion", "/files", "/", "\n"]:
            with self.subTest(suffix=suffix), self.assertRaises(ValueError):
                parse_url(self.url + suffix)
        for bad in ["https://github.com.evil/atto-lang/a/pull/1", "http://github.com/a/b/pull/1",
                    "https://github.com/a/../pull/1", "https://github.com/a/b/pull/0",
                    "https://github.com/a/b/pull/2147483648", "https://github.com/a/b/pull/01"]:
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                parse_url(bad)


if __name__ == "__main__":
    unittest.main()

import os
import subprocess
import tempfile
import unittest
from pr_context import resolve


class TestContext(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.repo = self.tmp.name
        self.env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
        self.env.update(GIT_AUTHOR_NAME="Test", GIT_AUTHOR_EMAIL="test@example.invalid",
                        GIT_COMMITTER_NAME="Test", GIT_COMMITTER_EMAIL="test@example.invalid")
        self.git("init", "-q", "--object-format=sha1")
        self.tree = self.git("mktree", data="")
        self.a = self.commit("a")
        self.b = self.commit("b", self.a)
        self.h = self.commit("h", self.a)

    def git(self, *args, data=None):
        return subprocess.run(["git", "-C", self.repo, *args], input=data, text=True,
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                              check=True, env=self.env).stdout.strip()

    def commit(self, msg, *parents):
        args = ["commit-tree", self.tree, "-m", msg]
        for parent in parents:
            args += ["-p", parent]
        return self.git(*args)

    def test_diverged(self):
        r = resolve(self.repo, self.b, self.h, self.tree)
        self.assertEqual(r["ancestor"], {"commit": self.a, "tree": self.tree})
        self.assertEqual(r["candidate_tree"], self.tree)
        self.assertEqual(r["remote_freshness"], "not_verified")
        self.assertFalse(r["merge_eligible"])

    def test_ancestor(self):
        self.assertEqual(resolve(self.repo, self.a, self.h)["ancestor"]["commit"], self.a)

    def test_invalid_ids(self):
        for bad in ["HEAD", "--help", self.b[:7], self.tree, "0" * 40]:
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                resolve(self.repo, bad, self.h)
        with self.assertRaises(ValueError):
            resolve(self.repo, self.b, self.h, self.a)

    def test_unrelated(self):
        with self.assertRaises(ValueError):
            resolve(self.repo, self.b, self.commit("unrelated"))

    def test_criss_cross(self):
        x = self.commit("x", self.b, self.h)
        y = self.commit("y", self.h, self.b)
        with self.assertRaisesRegex(ValueError, "ambiguous merge base"):
            resolve(self.repo, x, y)

    def test_grafted_history_rejected(self):
        path = os.path.join(self.repo, ".git", "info", "grafts")
        with open(path, "w", encoding="ascii") as f:
            f.write(self.b + "\n")
        with self.assertRaisesRegex(ValueError, "grafted history"):
            resolve(self.repo, self.b, self.h)

    def test_replace_ref_ignored(self):
        self.git("replace", self.b, self.commit("replacement"))
        self.assertEqual(resolve(self.repo, self.b, self.h)["ancestor"]["commit"], self.a)


if __name__ == "__main__":
    unittest.main()

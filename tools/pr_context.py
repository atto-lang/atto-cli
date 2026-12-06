#!/usr/bin/env python3
"""Read-only local Git PR context. Does not fetch, check out or execute guest code."""
import argparse
import json
import os
import re
import subprocess
import sys


def resolve(repo, base, head, candidate=None):
    # Explicit repository selection: do not inherit Git repository overrides.
    env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
    env.update(GIT_NO_REPLACE_OBJECTS="1", GIT_OPTIONAL_LOCKS="0", GIT_TERMINAL_PROMPT="0",
               GIT_NO_LAZY_FETCH="1", GIT_ALLOW_PROTOCOL="")

    def git(*args):
        p = subprocess.run(["git", "--no-replace-objects", "-C", repo, *args],
                           env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                           timeout=30, check=False)
        if p.returncode or len(p.stdout) > 65536:
            raise ValueError("Git object resolution failed or exceeded budget")
        return p.stdout.decode("ascii").strip()

    fmt = git("rev-parse", "--show-object-format")
    width = {"sha1": 40, "sha256": 64}.get(fmt)
    if width is None or git("rev-parse", "--is-shallow-repository") != "false":
        raise ValueError("unsupported object format or shallow history")

    grafts = git("rev-parse", "--git-path", "info/grafts")
    if os.path.lexists(os.path.join(repo, grafts)):
        raise ValueError("grafted history is unsupported")

    def check(oid, typ):
        if not isinstance(oid, str) or not re.fullmatch(r"[0-9a-f]{%d}" % width, oid):
            raise ValueError("full lowercase object ID required")
        if git("cat-file", "-t", oid) != typ:
            raise ValueError("unexpected Git object type")
        return oid

    base = check(base, "commit")
    head = check(head, "commit")
    ancestors = git("merge-base", "--all", base, head).splitlines()
    if len(ancestors) != 1:
        raise ValueError("ambiguous merge base; explicit strategy required")
    ancestor = check(ancestors[0], "commit")

    def snap(commit):
        return {"commit": commit, "tree": check(git("rev-parse", commit + "^{tree}"), "tree")}

    return {"schema": "atto-pr-git-context-v1", "object_format": fmt,
            "ancestor": snap(ancestor), "base": snap(base), "head": snap(head),
            "candidate_tree": None if candidate is None else check(candidate, "tree"),
            "remote_freshness": "not_verified", "candidate_relationship": "not_verified",
            "merge_eligible": False}


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("repo")
    p.add_argument("base")
    p.add_argument("head")
    p.add_argument("--candidate-tree")
    a = p.parse_args()
    try:
        print(json.dumps(resolve(a.repo, a.base, a.head, a.candidate_tree), sort_keys=True))
    except (ValueError, OSError, subprocess.TimeoutExpired) as e:
        print(str(e), file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

#!/usr/bin/env python3
"""Read-only GitHub PR context; local objects must already be present."""
import argparse
import json
import os
import re
import subprocess
import sys
from pr_context import resolve


URL = re.compile(r"https://github\.com/([A-Za-z0-9-]{1,39})/([A-Za-z0-9_.-]{1,100})/pull/([1-9][0-9]{0,9})")
OID = re.compile(r"[0-9a-f]{40}|[0-9a-f]{64}")


def parse_url(url):
    m = URL.fullmatch(url) if isinstance(url, str) else None
    if not m or m[2] in (".", "..") or int(m[3]) > 2147483647:
        raise ValueError("expected canonical github.com pull request URL")
    return m[1] + "/" + m[2], int(m[3])


def positive_id(value):
    return type(value) is int and 0 < value < 2**63


def normalize(data, repository, number, repo_id):
    if not positive_id(repo_id):
        raise ValueError("independently pinned base repository ID required")
    try:
        if (type(data["number"]) is not int or data["number"] != number
                or data["state"] != "open" or data["merged"] is not False
                or type(data["draft"]) is not bool):
            raise ValueError("PR not open or identity mismatch")
        out = {"number": number, "draft": data["draft"]}
        for side in ("base", "head"):
            value = data[side]
            repo = value["repo"]
            rid, name, sha, ref = repo["id"], repo["full_name"], value["sha"], value["ref"]
            if (not positive_id(rid) or not isinstance(name, str)
                    or not URL.fullmatch("https://github.com/" + name + "/pull/1")
                    or name.split("/")[1] in (".", "..")
                    or not isinstance(sha, str) or not OID.fullmatch(sha)
                    or not isinstance(ref, str) or not 0 < len(ref) <= 1024
                    or any(ord(c) < 32 or ord(c) == 127 for c in ref)):
                raise ValueError("invalid PR ref or repository identity")
            out[side] = {"repo_id": rid, "repo": name.lower(), "sha": sha, "ref": ref}
        if out["base"]["repo_id"] != repo_id or out["base"]["repo"] != repository.lower():
            raise ValueError("base repository identity mismatch")
        if len(out["base"]["sha"]) != len(out["head"]["sha"]):
            raise ValueError("mixed Git object formats")
        return out
    except (KeyError, TypeError, IndexError) as exc:
        raise ValueError("missing or malformed GitHub PR metadata") from exc


def github_read(repository, number):
    # Uses only the operator's existing local gh authentication. No credential
    # is copied to a carrier or printed; the caller selects a trusted local repo.
    env = dict(os.environ)
    for k in ("GH_REPO", "GH_DEBUG", "GH_ENTERPRISE_TOKEN", "GITHUB_ENTERPRISE_TOKEN"):
        env.pop(k, None)
    env.update(GH_HOST="github.com", GH_PROMPT_DISABLED="1", GH_NO_UPDATE_NOTIFIER="1", GH_PAGER="cat")
    p = subprocess.run(["gh", "api", "--hostname", "github.com", "--method", "GET",
                        f"repos/{repository}/pulls/{number}"], env=env,
                       stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, timeout=30, check=False)
    if p.returncode or len(p.stdout) > 2 * 1024 * 1024:
        raise ValueError("GitHub PR metadata unavailable or oversized")
    return json.loads(p.stdout)


def analyze(repo, url, repo_id, read_pr=github_read):
    repository, number = parse_url(url)
    first = normalize(read_pr(repository, number), repository, number, repo_id)
    local = resolve(repo, first["base"]["sha"], first["head"]["sha"])
    last = normalize(read_pr(repository, number), repository, number, repo_id)
    if first != last:
        raise ValueError("PR metadata changed during analysis; refresh required")
    local.update(schema="atto-pr-github-context-v1", github=first,
                 remote_freshness="matching_two_observations", merge_eligible=False)
    return local


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("url")
    p.add_argument("--repo", required=True)
    p.add_argument("--repo-id", required=True, type=int)
    a = p.parse_args()
    try:
        print(json.dumps(analyze(a.repo, a.url, a.repo_id), sort_keys=True))
    except (ValueError, OSError, subprocess.TimeoutExpired) as exc:
        # Do not print subprocess errors/metadata that could disclose credentials.
        print("PR context unavailable: " + (str(exc) if type(exc) is ValueError else "local/provider error"), file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

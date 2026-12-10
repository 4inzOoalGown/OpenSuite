#!/usr/bin/env python3
"""Status table and counts of the 59 projects from ecosystem/registry.json.

Usage: handover-status.py [--ci]   (--ci adds the latest OpenSuite run per app, needs gh)
"""
import collections
import json
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
REPO = "4inzOoalGown/OpenSuite"
BRANCH = "claude/ecosystem-foundation"


def latest_run(app):
    wf = ROOT / ".github" / "workflows" / f"{app}.yml"
    if not wf.exists():
        return None
    out = subprocess.run(
        ["gh", "run", "list", "-R", REPO, "--workflow", wf.name, "--branch", BRANCH, "-L", "1",
         "--json", "databaseId,status,conclusion,headSha"],
        capture_output=True, text=True)
    runs = json.loads(out.stdout or "[]")
    if not runs:
        return None
    r = runs[0]
    return r["databaseId"], r["conclusion"] or r["status"], r["headSha"][:7]


def main():
    ci = "--ci" in sys.argv
    reg = json.loads((ROOT / "ecosystem" / "registry.json").read_text())
    projects = [p for p in reg["projects"] if not p["id"].startswith("X")]
    rows = []
    for p in projects:
        loc = p.get("location") or ""
        app = loc.split("/")[-1] if loc.startswith("OpenSuite/incubator/") else None
        repo = p.get("repository", "").removesuffix(".git")
        repo_cell = f"[exists]({repo})" if p.get("repositoryStatus") == "exists" else "not found"
        cell = "–"
        if ci and app:
            r = latest_run(app)
            if r:
                cell = f"[{r[0]}](https://github.com/{REPO}/actions/runs/{r[0]}) {r[1]} ({r[2]})"
            else:
                cell = "no run"
        rows.append((p["id"], p["name"], p.get("stage", ""), p.get("version") or "–",
                     loc or "–", repo_cell, cell))
    print("| ID | Project | Stage | Version | Code location | Separate repository | Latest CI (OpenSuite) |")
    print("|---|---|---|---|---|---|---|")
    for r in rows:
        print("| " + " | ".join(r) + " |")
    stages = collections.Counter(p.get("stage") for p in projects)
    with_code = sum(1 for p in projects if p.get("stage") != "Not started")
    print()
    print(f"Projects: {len(projects)}; with code: {with_code}; "
          + "; ".join(f"{k}: {v}" for k, v in sorted(stages.items(), key=lambda kv: reg['stages'].index(kv[0]))))
    repos = collections.Counter(p.get("repositoryStatus") for p in projects)
    print(f"Separate repositories: exists {repos.get('exists', 0)}, not found {repos.get('not-found', 0)}")


if __name__ == "__main__":
    main()

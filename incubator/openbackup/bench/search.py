import json, os, random, shutil, subprocess, sys, tempfile, time

BIN = sys.argv[1]
BASE = tempfile.mkdtemp(prefix="openbackup-search-", dir=sys.argv[2] if len(sys.argv) > 2 else None)
SNAPSHOTS, FILES, EDITS = 50, 20000, 200
rnd = random.Random(20261222)

LAUNCH = """
import os, subprocess, sys, time
t = time.perf_counter()
p = subprocess.Popen(sys.argv[1:], stdin=subprocess.DEVNULL)
_, status, ru = os.wait4(p.pid, 0)
w = time.perf_counter() - t
sys.stderr.write(f"\\n@@ {os.waitstatus_to_exitcode(status)} {w} {ru.ru_maxrss}\\n")
"""


def run(*args):
    p = subprocess.run([sys.executable, "-I", "-c", LAUNCH, BIN, "--data", f"{BASE}/data", *args], capture_output=True)
    code, wall, rss = p.stderr.decode().rsplit("@@ ", 1)[1].split()
    if code not in ("0", "3"):
        raise SystemExit(p.stderr.decode()[-2000:])
    out = json.loads(p.stdout) if p.stdout.startswith(b"{") else None
    return out, float(wall), int(rss) / 1024


def ipc(label, cmd, args, show):
    r, wall, rss = run("ipc", cmd, json.dumps(args))
    if "err" in r:
        raise SystemExit(r["err"])
    print(f"[{label}] wall={wall:.2f}s peak_rss={rss:.1f}MiB {show(r['ok'])}")
    return r["ok"]


def put(i, n):
    p = f"{BASE}/src/d{i // 100:03}/sub/file-{i:05}.txt"
    os.makedirs(os.path.dirname(p), exist_ok=True)
    with open(p, "w") as f:
        f.write(f"{i} {n} " + "x" * rnd.randrange(100, 2000))


with open(f"{BASE}/pw", "w") as f:
    f.write("benchmark password\n")
for encrypted in (False, True):
    shutil.rmtree(f"{BASE}/src", ignore_errors=True)
    for i in range(FILES):
        put(i, 0)
    repo = f"{BASE}/repo-{encrypted}"
    auth = ["--password-file", f"{BASE}/pw"] if encrypted else []
    key = {"password": "benchmark password"} if encrypted else {}
    run("--repo", repo, *auth, "--json", "init", *(["--encrypt"] if encrypted else []))
    t = time.perf_counter()
    ids = []
    for s in range(SNAPSHOTS):
        for i in rnd.sample(range(FILES), EDITS) if s else []:
            put(i, s)
        ids.append(run("--repo", repo, *auth, "--json", "backup", f"{BASE}/src")[0]["snapshot"])
    size = sum(e.stat().st_size for e in os.scandir(f"{repo}/snapshots"))
    print(f"encrypted={encrypted}: {SNAPSHOTS} snapshots of {FILES} files, {size / 2**20:.1f} MiB of snapshot files, made in {time.perf_counter() - t:.1f}s")
    ipc("open the repository", "locks", {"repo": repo, **key}, lambda r: "")
    for q in ["file-12345", "*.txt", "d00?/*7.txt", "no such file", "*"]:
        ipc(f"search {q!r}", "search_files", {"repo": repo, "query": q, **key}, lambda r: f"paths={len(r['groups'])} versions={sum(len(g['versions']) for g in r['groups'])} limited={r['truncated']}")
    ipc("compare first with last", "compare_snapshots", {"repo": repo, "older": ids[0], "newer": ids[-1], **key}, lambda r: r["totals"])
    p = subprocess.Popen([BIN, "--data", f"{BASE}/data", "ipc", "search_files", json.dumps({"repo": repo, "query": "*", **key})], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    while json.loads(p.stderr.readline())["progress"]["files_done"] < 1:
        pass
    t = time.perf_counter()
    p.stdin.write(b"cancel\n")
    p.stdin.flush()
    out = json.loads(p.stdout.read())
    print(f"[cancel a running search] stopped after {(time.perf_counter() - t) * 1000:.0f}ms: {out}")
shutil.rmtree(BASE)

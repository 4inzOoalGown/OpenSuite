import hashlib, json, os, platform, random, shutil, subprocess, sys, tempfile, time

BIN = sys.argv[1]
BASE = tempfile.mkdtemp(prefix="openbackup-bench-", dir=sys.argv[2] if len(sys.argv) > 2 else None)
MiB = 1 << 20
rnd = random.Random(20261209)


LAUNCH = """
import os, subprocess, sys, time
t = time.perf_counter()
p = subprocess.Popen(sys.argv[1:])
_, status, ru = os.wait4(p.pid, 0)
w = time.perf_counter() - t
sys.stderr.write(f"\\n@@ {os.waitstatus_to_exitcode(status)} {w} {ru.ru_maxrss} {ru.ru_utime} {ru.ru_stime}\\n")
"""


def run(label, *args, env=None):
    p = subprocess.run([sys.executable, "-I", "-c", LAUNCH, BIN, *args], capture_output=True, env={**os.environ, **(env or {})})
    out, err = p.stdout, p.stderr
    code, wall, rss, ut, st = err.decode().rsplit("@@ ", 1)[1].split()
    code, wall, rss = int(code), float(wall), int(rss)
    print(f"[{label}] exit={code} wall={wall:.2f}s peak_rss={rss / 1024:.1f}MiB user={float(ut):.2f}s sys={float(st):.2f}s")
    ru = type("R", (), {"ru_maxrss": rss})
    if code not in (0, 3):
        print(err.decode()[-2000:])
        raise SystemExit(f"{label} failed")
    try:
        return json.loads(out), wall, ru.ru_maxrss / 1024
    except ValueError:
        return out.decode(), wall, ru.ru_maxrss / 1024


def stats(r):
    return {s["key"]: s["value"] for s in r["stats"]}


def put(path, data):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "wb") as f:
        f.write(data)


def tree_bytes(root):
    n = files = 0
    for d, _, fs in os.walk(root):
        for f in fs:
            n += os.lstat(os.path.join(d, f)).st_size
            files += 1
    return files, n


def hashes(root):
    out = {}
    for d, _, fs in os.walk(root):
        for f in fs:
            p = os.path.join(d, f)
            h = hashlib.sha256()
            with open(p, "rb") as fh:
                for b in iter(lambda: fh.read(4 * MiB), b""):
                    h.update(b)
            out[os.path.relpath(p, root)] = h.hexdigest()
    return out


def mixed(root):
    big = os.urandom(160 * MiB)
    for i in range(3):
        put(f"{root}/video/clip{i}.bin", os.urandom(128 * MiB))
    put(f"{root}/video/clip0-copy.bin", open(f"{root}/video/clip0.bin", "rb").read())
    edited = bytearray(big)
    for k in range(20):
        o = rnd.randrange(0, len(edited) - 4096)
        edited[o:o + 4096] = os.urandom(4096)
    put(f"{root}/vm/disk-a.img", big)
    put(f"{root}/vm/disk-b.img", bytes(edited))
    for i in range(64):
        put(f"{root}/docs/report-{i:03}.txt", (f"Line {i} of a quarterly report with some numbers {rnd.random()}\n" * 20000).encode()[: 1 * MiB])
    for i in range(3000):
        put(f"{root}/photos/{i // 100:02}/img-{i:04}.jpg", os.urandom(rnd.randrange(8 * 1024, 40 * 1024)))
    files, n = tree_bytes(root)
    rest = (1 << 30) - n
    if rest > 0:
        put(f"{root}/zeros/sparse-like.bin", bytes(rest))
    return tree_bytes(root)


def small(root, n=10000):
    for i in range(n):
        put(f"{root}/d{i // 100:03}/f{i:05}.txt", os.urandom(rnd.randrange(512, 8192)))
    return tree_bytes(root)


print("environment:", json.dumps({
    "cpu": [l.split(":", 1)[1].strip() for l in open("/proc/cpuinfo") if l.startswith("model name")][:1],
    "cpus": os.cpu_count(),
    "mem_gib": round(os.sysconf("SC_PAGE_SIZE") * os.sysconf("SC_PHYS_PAGES") / (1 << 30), 1),
    "kernel": platform.release(),
    "fs": subprocess.run(["df", "-T", BASE], capture_output=True, text=True).stdout.splitlines()[-1].split()[1],
    "binary": BIN,
}))
pw = os.path.join(BASE, "pw")
open(pw, "w").write("benchmark password\n")
common = ["--password-file", pw, "--json"]

src = os.path.join(BASE, "mixed")
t = time.perf_counter()
files, n = mixed(src)
print(f"dataset mixed: {files} files, {n} bytes ({n / MiB:.1f} MiB), generated in {time.perf_counter() - t:.1f}s")
repo = os.path.join(BASE, "repo")
run("init encrypted (argon2id m=64MiB t=3 p=1)", "--repo", repo, *common, "init", "--encrypt")
r, wall, rss = run("unlock + list snapshots (empty)", "--repo", repo, *common, "snapshots")
r1, w1, _ = run("backup 1 GiB mixed, first", "--repo", repo, *common, "backup", src)
s = stats(r1)
print(f"  files={s['files']} bytes={s['bytes']} new_chunks={s['new_chunks']} new_bytes={s['new_bytes']} stored_bytes_added={s['stored_bytes_added']} throughput={s['bytes'] / MiB / w1:.0f} MiB/s")
r2, w2, _ = run("backup 1 GiB mixed, second, unchanged (incremental)", "--repo", repo, *common, "backup", src)
s = stats(r2)
print(f"  files_read={s['files_read']} files_unchanged={s['files_unchanged']} new_chunks={s['new_chunks']} new_bytes={s['new_bytes']} stored_bytes_added={s['stored_bytes_added']}")
r3, w3, _ = run("backup 1 GiB mixed, third, unchanged, --full (re-read everything)", "--repo", repo, *common, "backup", "--full", src)
s = stats(r3)
print(f"  files_read={s['files_read']} bytes_read={s['bytes_read']} new_chunks={s['new_chunks']} new_bytes={s['new_bytes']} stored_bytes_added={s['stored_bytes_added']} throughput={s['bytes_read'] / MiB / w3:.0f} MiB/s")
_, repo_bytes = tree_bytes(repo)
print(f"  repository size on disk after three backups: {repo_bytes} bytes ({repo_bytes / MiB:.1f} MiB) for {n / MiB:.1f} MiB of source data")
rv, wv, _ = run("verify all (re-read and re-hash every chunk)", "--repo", repo, *common, "verify")
s = stats(rv)
print(f"  chunks_checked={s['chunks_checked']} bytes_checked={s['bytes_checked']} damaged={s['chunks_damaged']} throughput={s['bytes_checked'] / MiB / wv:.0f} MiB/s")
out = os.path.join(BASE, "restored")
rr, wr, _ = run("restore latest snapshot (1 GiB)", "--repo", repo, *common, "restore", "--target", out, "latest")
s = stats(rr)
print(f"  files_restored={s['files_restored']} bytes_restored={s['bytes_restored']} throughput={s['bytes_restored'] / MiB / wr:.0f} MiB/s")
t = time.perf_counter()
a, b = hashes(src), hashes(out)
print(f"  sha256 compare: {len(a)} source files, {len(b)} restored files, mismatches={sum(1 for k in a if a.get(k) != b.get(k))} ({time.perf_counter() - t:.1f}s)")
shutil.rmtree(out)
shutil.rmtree(repo)
plain = os.path.join(BASE, "repo-plain")
run("init without encryption", "--repo", plain, "--json", "init")
rp, wp, _ = run("backup 1 GiB mixed, first, repository without encryption", "--repo", plain, "--json", "backup", src)
s = stats(rp)
print(f"  new_bytes={s['new_bytes']} stored_bytes_added={s['stored_bytes_added']} throughput={s['bytes'] / MiB / wp:.0f} MiB/s")
shutil.rmtree(plain)
shutil.rmtree(src)

src = os.path.join(BASE, "small")
files, n = small(src)
print(f"dataset small: {files} files, {n} bytes ({n / MiB:.1f} MiB)")
repo = os.path.join(BASE, "repo-small")
run("init encrypted", "--repo", repo, *common, "init", "--encrypt")
r1, w1, _ = run("backup 10'000 small files, first", "--repo", repo, *common, "backup", src)
s = stats(r1)
print(f"  files={s['files']} new_chunks={s['new_chunks']} packs_written={s['packs_written']} files/s={s['files'] / w1:.0f}")
r2, w2, _ = run("backup 10'000 small files, second, unchanged", "--repo", repo, *common, "backup", src)
s = stats(r2)
print(f"  files_read={s['files_read']} new_bytes={s['new_bytes']} stored_bytes_added={s['stored_bytes_added']}")
out = os.path.join(BASE, "restored-small")
rr, wr, _ = run("restore 10'000 small files", "--repo", repo, *common, "restore", "--target", out, "latest")
s = stats(rr)
print(f"  files_restored={s['files_restored']} files/s={s['files_restored'] / wr:.0f}")
a, b = hashes(src), hashes(out)
print(f"  sha256 compare: {len(a)} source files, {len(b)} restored files, mismatches={sum(1 for k in a if a.get(k) != b.get(k))}")
shutil.rmtree(BASE)

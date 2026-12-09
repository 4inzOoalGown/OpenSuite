# OpenSearch benchmark

Measured on 2026-12-09 with `opensearch bench --files 100000 --dir <tmp>` (release build of the source committed with this file). Raw output below, unedited.

Environment: Linux 6.18 x86_64 cloud container, 4 vCPU (Intel Xeon @ 2.30GHz), ext4-family file system, synthetic tree of 100 000 small files in 1 000 folders. The tree had just been created, so directory metadata was in the page cache: this is a **warm-cache** number. Cold-cache indexing, Windows/NTFS and real user folders have **not** been measured.

```
tree: 100000 files under /tmp/claude-0/s/799118540260/scratchpad/bench/tree (prepared in 0.0 s)
full index: 101021 entries in 0.95 s (0 errors)
unchanged rescan: 101021 entries in 0.23 s, 0 rows written
cpu time for full index: 0.89 s
index size: 38.2 MB
search latency over 20 runs (first page of 200, includes total count):
  substring 'report'                         10000 hits  median    8.47 ms  max    9.21 ms
  two terms 'invoice 0042'                      11 hits  median    9.79 ms  max   10.63 ms
  rare 'final-099'                             100 hits  median    9.22 ms  max    9.38 ms
  glob '*.pdf'                               10000 hits  median    6.29 ms  max    6.81 ms
  extension filter pdf, sorted by size       10000 hits  median    6.78 ms  max    7.32 ms
  regex '^scan-0\d+1\.jpg$'                  10000 hits  median   59.96 ms  max   64.12 ms
  all entries, first page                   101021 hits  median    0.16 ms  max    0.71 ms
peak resident memory of this process: 23.4 MB
```

What the numbers mean:
- "full index" is the first scan into an empty database; "unchanged rescan" walks and stats every entry again but writes nothing.
- Search latency includes the `COUNT(*)` for the total and fetching the first 200 rows. Substring search is a full scan of the lower-cased name column (no trigram index yet); regex is evaluated per row and is about 7× slower.
- Peak memory is the whole process (`getrusage` maximum resident set size) including SQLite's page cache.
- CPU time is user + system time of the process during the full index.

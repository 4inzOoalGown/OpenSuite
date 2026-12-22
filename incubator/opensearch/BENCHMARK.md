# OpenSearch benchmark

All numbers come from `opensearch bench` (release build), raw output unedited. Two sessions are compared:

- **Session 2**: name index only, no trigram index, no watcher.
- **Session 3** (this source): schema 2 with the FTS5 trigram name index, keyset paging and the watcher. Run on 2026-12-09.

## Environment

Linux 6.18 x86_64 cloud container, 4 vCPU (Intel Xeon @ 2.30GHz), 16 GB RAM, ext4-family file system, SQLite 3.54.1 (bundled). The machine is shared with other build and test jobs: the load average is printed before and after each session 3 run, and full-index times varied between 1.43 s and 2.22 s across three identical 100 000-file runs. Treat differences under about 30 % as noise.

**Warm cache only.** Every tree had been created or walked with `find` just before the run, so directory metadata was in the page cache. Cold-cache indexing, Windows/NTFS, macOS and real user folders have **not** been measured.

The synthetic tree is the same in both sessions: N small files (0 to 15 bytes) in folders of 100, names like `report-000123.pdf`, 10 words and 10 extensions in rotation.

## 100 000 files: session 2 and session 3

| | Session 2 | Session 3 (run 1 / 2 / 3) |
|---|---|---|
| full index | 0.95 s (cpu 0.89 s) | 2.22 / 1.66 / 1.43 s (cpu 2.09 / 1.56 / 1.32 s) |
| unchanged rescan | 0.23 s | 0.27 / 0.27 / 0.25 s |
| index size | 38.2 MB | 44.8 MB, of which name trigram index 5.3 MB |
| 'report' (10 000 hits) | 8.47 ms | 9.03 ms (scan chosen; forced trigram 15.92 ms) |
| 'invoice 0042' (11 hits) | 9.79 ms | 2.15 ms (trigram) |
| 'final-099' (100 hits) | 9.22 ms | 1.31 ms (trigram) |
| 'oto-01234' (1 hit) | not measured | 1.71 ms (trigram), 9.66 ms scan |
| '*.pdf' | 6.29 ms | 6.75 ms |
| extension filter pdf, sorted by size | 6.78 ms | 7.65 ms |
| regex | 59.96 ms | 59.70 ms |
| all entries, first page | 0.16 ms | 0.18 ms |
| 'report' page 50 | not measured | offset 18.55 ms, keyset cursor 5.96 ms |
| peak resident memory | 23.4 MB | 38.8 MB (the run now also includes the watcher phases) |

Search times are medians of 20 runs from run 1. Session 2 printed the maximum and session 3 prints p95 and the maximum, so only the medians are compared.

What changed and why:
- The full index is slower than in session 2 because the trigram index is built as well. During the first scan of a folder, the per-row trigram triggers are paused and the trigram index is filled in one `INSERT ... SELECT` at the end; with the per-row triggers it took about 3.2 s in a trial run (not quoted here).
- Rare and multi-word name searches are 4 to 7 times faster at 100 000 entries and about 20 to 85 times faster at 1 000 000.
- Very common words (`report` matches 1 in 10 names) are slower through the trigram index than through a scan, because every candidate row has to be looked up. Before a search uses the trigram index, it counts the trigram matches, stopping after 1 in 20 entries. If the count reaches that limit, it scans instead. The "auto" row (no suffix) is what the app does. "(scan)" and "(trigram forced)" force one plan for comparison. The plan column says which plan ran. The auto row costs about 1 ms (100 000) or 10 ms (1 000 000) more than the plain scan for that check.
- Terms shorter than 3 characters, wildcard-only terms and regular expressions always scan.

## Session 3, 100 000 files, run 1 (complete)

```
 13:27:08 up  1:01,  0 user,  load average: 1.53, 1.66, 1.92
tree: 100000 files under /tmp/claude-0/s/799118540260/scratchpad/osbench/tree (prepared in 0.0 s)
sqlite 3.54.1
full index: 101021 entries in 2.22 s (0 errors), cpu 2.09 s
unchanged rescan: 101021 entries in 0.27 s, 0 rows written, cpu 0.27 s
index size: 44.8 MB
  entries and b-tree indexes      38.4 MB
  name trigram index               5.3 MB
  other                            0.1 MB
  content index                    0.0 MB
search latency over 20 runs (page of 200, includes total count):
  substring 'report'                         10000 hits  scan     median    9.03 ms  p95    9.10 ms  max   10.26 ms
  substring 'report' (scan)                  10000 hits  scan     median    8.14 ms  p95    8.30 ms  max    8.32 ms
  substring 'report' (trigram forced)        10000 hits  trigram  median   15.92 ms  p95   17.78 ms  max   18.49 ms
  two terms 'invoice 0042'                      11 hits  trigram  median    2.15 ms  p95    2.91 ms  max    3.00 ms
  two terms 'invoice 0042' (scan)               11 hits  scan     median    9.56 ms  p95   10.13 ms  max   13.78 ms
  rare 'final-099'                             100 hits  trigram  median    1.31 ms  p95    1.79 ms  max    1.91 ms
  rare 'final-099' (scan)                      100 hits  scan     median    9.05 ms  p95    9.66 ms  max   10.34 ms
  trigram substring 'oto-01234'                  1 hits  trigram  median    1.71 ms  p95    1.82 ms  max    2.71 ms
  trigram substring 'oto-01234' (scan)           1 hits  scan     median    9.66 ms  p95   10.20 ms  max   11.56 ms
  glob '*.pdf'                               10000 hits  scan     median    6.75 ms  p95    7.59 ms  max    7.64 ms
  glob '*.pdf' (trigram forced)              10000 hits  trigram  median   15.28 ms  p95   16.13 ms  max   16.40 ms
  short term 'pd' (scan fallback)            10000 hits  scan     median    6.20 ms  p95    6.31 ms  max    6.63 ms
  extension filter pdf, sorted by size       10000 hits  scan     median    7.65 ms  p95    8.51 ms  max    8.59 ms
  regex '^scan-0\d+1\.jpg$'                  10000 hits  scan     median   59.70 ms  p95   80.38 ms  max   81.75 ms
  all entries, first page                   101021 hits  scan     median    0.18 ms  p95    0.22 ms  max    0.82 ms
  'report' page 50 by offset                 10000 hits  scan     median   18.55 ms  p95   19.70 ms  max   21.13 ms
  'report' page 50 by cursor                 10000 hits  scan     median    5.96 ms  p95    8.24 ms  max    8.62 ms
watcher (native, 400 ms debounce): started and reconciled in 0.36 s (0 errors)
  create files                         1000 ops in      24 ms; index complete    632 ms after the last change; apply   223 ms in 2 batches (1000 events)
  modify files                         1000 ops in      33 ms; index complete    490 ms after the last change; apply    16 ms in 2 batches (1000 events)
  rename files                         1000 ops in      14 ms; index complete    578 ms after the last change; apply   104 ms in 2 batches (1000 events)
  delete files                         1000 ops in      89 ms; index complete    470 ms after the last change; apply    66 ms in 2 batches (1000 events)
  rename a folder of 100 files            1 ops in       0 ms; index complete    403 ms after the last change; apply     1 ms in 1 batches (1 events)
  rename it back                          1 ops in       0 ms; index complete    407 ms after the last change; apply     0 ms in 1 batches (1 events)
watcher totals: 11 batches, 4002 events, +1000 ~1001 -1000 renamed 1002, 0 errors
cpu time of the whole run: 8.23 s
peak resident memory of this process: 38.8 MB
exit 0
 13:27:19 up  1:02,  0 user,  load average: 1.45, 1.64, 1.91
```

Runs 2 and 3, same command, complete output:

```
 13:27:24 up  1:02,  0 user,  load average: 1.41, 1.63, 1.91
tree: 100000 files under /tmp/claude-0/s/799118540260/scratchpad/osbench/tree (prepared in 0.0 s)
sqlite 3.54.1
full index: 101021 entries in 1.66 s (0 errors), cpu 1.56 s
unchanged rescan: 101021 entries in 0.27 s, 0 rows written, cpu 0.27 s
index size: 44.8 MB
  entries and b-tree indexes      38.4 MB
  name trigram index               5.3 MB
  other                            0.1 MB
  content index                    0.0 MB
search latency over 20 runs (page of 200, includes total count):
  substring 'report'                         10000 hits  scan     median   10.65 ms  p95   12.67 ms  max   14.29 ms
  substring 'report' (scan)                  10000 hits  scan     median   11.50 ms  p95   12.77 ms  max   12.89 ms
  substring 'report' (trigram forced)        10000 hits  trigram  median   17.10 ms  p95   21.36 ms  max   21.77 ms
  two terms 'invoice 0042'                      11 hits  trigram  median    2.25 ms  p95    2.68 ms  max    4.10 ms
  two terms 'invoice 0042' (scan)               11 hits  scan     median    9.74 ms  p95   10.46 ms  max   10.71 ms
  rare 'final-099'                             100 hits  trigram  median    1.30 ms  p95    1.51 ms  max    1.61 ms
  rare 'final-099' (scan)                      100 hits  scan     median    8.99 ms  p95    9.34 ms  max    9.88 ms
  trigram substring 'oto-01234'                  1 hits  trigram  median    1.74 ms  p95    1.82 ms  max    1.97 ms
  trigram substring 'oto-01234' (scan)           1 hits  scan     median    9.94 ms  p95   10.95 ms  max   11.59 ms
  glob '*.pdf'                               10000 hits  scan     median    7.07 ms  p95    7.77 ms  max    7.94 ms
  glob '*.pdf' (trigram forced)              10000 hits  trigram  median   16.41 ms  p95   18.27 ms  max   18.70 ms
  short term 'pd' (scan fallback)            10000 hits  scan     median    6.36 ms  p95    6.90 ms  max    9.84 ms
  extension filter pdf, sorted by size       10000 hits  scan     median    6.77 ms  p95    7.43 ms  max    7.76 ms
  regex '^scan-0\d+1\.jpg$'                  10000 hits  scan     median   63.30 ms  p95   84.70 ms  max   84.71 ms
  all entries, first page                   101021 hits  scan     median    0.31 ms  p95    0.37 ms  max    1.15 ms
  'report' page 50 by offset                 10000 hits  scan     median   26.44 ms  p95   29.18 ms  max   29.32 ms
  'report' page 50 by cursor                 10000 hits  scan     median    8.62 ms  p95    9.03 ms  max    9.24 ms
watcher (native, 400 ms debounce): started and reconciled in 0.34 s (0 errors)
  create files                         1000 ops in      31 ms; index complete    619 ms after the last change; apply   226 ms in 2 batches (1000 events)
  modify files                         1000 ops in      37 ms; index complete    481 ms after the last change; apply    13 ms in 2 batches (1000 events)
  rename files                         1000 ops in       9 ms; index complete    571 ms after the last change; apply   106 ms in 2 batches (1000 events)
  delete files                         1000 ops in      99 ms; index complete    464 ms after the last change; apply    71 ms in 2 batches (1000 events)
  rename a folder of 100 files            1 ops in       0 ms; index complete    408 ms after the last change; apply     7 ms in 1 batches (1 events)
  rename it back                          1 ops in       0 ms; index complete    405 ms after the last change; apply     0 ms in 1 batches (1 events)
watcher totals: 11 batches, 4002 events, +1000 ~1001 -1000 renamed 1002, 0 errors
cpu time of the whole run: 8.20 s
peak resident memory of this process: 38.8 MB
exit 0
 13:27:34 up  1:02,  0 user,  load average: 1.34, 1.61, 1.90
```

```
 13:27:34 up  1:02,  0 user,  load average: 1.34, 1.61, 1.90
tree: 100000 files under /tmp/claude-0/s/799118540260/scratchpad/osbench/tree (prepared in 0.0 s)
sqlite 3.54.1
full index: 101021 entries in 1.43 s (0 errors), cpu 1.32 s
unchanged rescan: 101021 entries in 0.25 s, 0 rows written, cpu 0.25 s
index size: 44.8 MB
  entries and b-tree indexes      38.4 MB
  name trigram index               5.3 MB
  other                            0.1 MB
  content index                    0.0 MB
search latency over 20 runs (page of 200, includes total count):
  substring 'report'                         10000 hits  scan     median    9.08 ms  p95    9.26 ms  max    9.27 ms
  substring 'report' (scan)                  10000 hits  scan     median    8.20 ms  p95    8.26 ms  max    8.28 ms
  substring 'report' (trigram forced)        10000 hits  trigram  median   15.43 ms  p95   17.77 ms  max   18.62 ms
  two terms 'invoice 0042'                      11 hits  trigram  median    2.20 ms  p95    2.41 ms  max    2.46 ms
  two terms 'invoice 0042' (scan)               11 hits  scan     median    9.54 ms  p95    9.71 ms  max   10.62 ms
  rare 'final-099'                             100 hits  trigram  median    1.30 ms  p95    1.39 ms  max    1.78 ms
  rare 'final-099' (scan)                      100 hits  scan     median    9.04 ms  p95    9.23 ms  max    9.98 ms
  trigram substring 'oto-01234'                  1 hits  trigram  median    1.73 ms  p95    1.97 ms  max    2.41 ms
  trigram substring 'oto-01234' (scan)           1 hits  scan     median    9.43 ms  p95    9.68 ms  max   10.17 ms
  glob '*.pdf'                               10000 hits  scan     median    6.70 ms  p95    6.79 ms  max    6.87 ms
  glob '*.pdf' (trigram forced)              10000 hits  trigram  median   13.62 ms  p95   15.57 ms  max   16.34 ms
  short term 'pd' (scan fallback)            10000 hits  scan     median    6.13 ms  p95    6.70 ms  max    7.55 ms
  extension filter pdf, sorted by size       10000 hits  scan     median    5.67 ms  p95    7.15 ms  max    7.34 ms
  regex '^scan-0\d+1\.jpg$'                  10000 hits  scan     median   58.93 ms  p95   65.78 ms  max   95.11 ms
  all entries, first page                   101021 hits  scan     median    0.18 ms  p95    0.22 ms  max    0.83 ms
  'report' page 50 by offset                 10000 hits  scan     median   18.37 ms  p95   18.71 ms  max   18.89 ms
  'report' page 50 by cursor                 10000 hits  scan     median    5.73 ms  p95    5.87 ms  max    5.94 ms
watcher (native, 400 ms debounce): started and reconciled in 0.36 s (0 errors)
  create files                         1000 ops in      29 ms; index complete    615 ms after the last change; apply   202 ms in 2 batches (1000 events)
  modify files                         1000 ops in      32 ms; index complete    488 ms after the last change; apply    14 ms in 2 batches (1000 events)
  rename files                         1000 ops in      10 ms; index complete    564 ms after the last change; apply   104 ms in 2 batches (1000 events)
  delete files                         1000 ops in      98 ms; index complete    466 ms after the last change; apply    73 ms in 2 batches (1000 events)
  rename a folder of 100 files            1 ops in       0 ms; index complete    405 ms after the last change; apply     1 ms in 1 batches (1 events)
  rename it back                          1 ops in       0 ms; index complete    405 ms after the last change; apply     0 ms in 1 batches (1 events)
watcher totals: 11 batches, 4002 events, +1000 ~1001 -1000 renamed 1002, 0 errors
cpu time of the whole run: 7.23 s
peak resident memory of this process: 38.7 MB
exit 0
 13:27:44 up  1:02,  0 user,  load average: 1.21, 1.57, 1.88
```

## Session 3, 1 000 000 files

Command: `opensearch bench --files 1000000 --dir <tmp> --repeat 20 --changes 1000`. The tree (about 4.1 GB on disk) was created by a first run, walked with `find`, then measured by this second run, and deleted afterwards. The first run used an earlier build of the benchmark whose watcher completion check was itself a slow path search. Its numbers are not quoted.

```
 13:27:48 up  1:02,  0 user,  load average: 1.11, 1.54, 1.87
/dev/vda        252G   36G   34G  52% /
tree: 1000000 files under /tmp/claude-0/s/799118540260/scratchpad/osbench1m/tree (prepared in 0.0 s)
sqlite 3.54.1
full index: 1010201 entries in 17.08 s (0 errors), cpu 15.72 s
unchanged rescan: 1010201 entries in 5.57 s, 0 rows written, cpu 5.51 s
index size: 452.0 MB
  entries and b-tree indexes     397.3 MB
  name trigram index              53.1 MB
  other                            0.1 MB
  content index                    0.0 MB
search latency over 20 runs (page of 200, includes total count):
  substring 'report'                        100000 hits  scan     median  102.23 ms  p95  110.94 ms  max  113.79 ms
  substring 'report' (scan)                 100000 hits  scan     median   92.22 ms  p95  100.24 ms  max  121.66 ms
  substring 'report' (trigram forced)       100000 hits  trigram  median  173.79 ms  p95  180.63 ms  max  195.92 ms
  two terms 'invoice 0042'                      20 hits  trigram  median    5.14 ms  p95    5.33 ms  max    5.94 ms
  two terms 'invoice 0042' (scan)               20 hits  scan     median  100.49 ms  p95  113.41 ms  max  115.79 ms
  rare 'final-099'                             100 hits  trigram  median    1.24 ms  p95    2.11 ms  max    2.62 ms
  rare 'final-099' (scan)                      100 hits  scan     median  103.23 ms  p95  106.23 ms  max  106.37 ms
  trigram substring 'oto-01234'                  1 hits  trigram  median    1.68 ms  p95    1.81 ms  max    2.31 ms
  trigram substring 'oto-01234' (scan)           1 hits  scan     median  104.71 ms  p95  113.71 ms  max  125.20 ms
  glob '*.pdf'                              100000 hits  scan     median   69.78 ms  p95   70.88 ms  max   71.84 ms
  glob '*.pdf' (trigram forced)             100000 hits  trigram  median  162.16 ms  p95  164.37 ms  max  170.62 ms
  short term 'pd' (scan fallback)           100000 hits  scan     median   64.07 ms  p95   64.68 ms  max   65.36 ms
  extension filter pdf, sorted by size      100000 hits  scan     median   69.30 ms  p95   72.33 ms  max   75.39 ms
  regex '^scan-0\d+1\.jpg$'                  10000 hits  scan     median  852.93 ms  p95  958.95 ms  max  984.52 ms
  all entries, first page                  1010201 hits  scan     median    4.04 ms  p95    6.77 ms  max    7.29 ms
  'report' page 50 by offset                100000 hits  scan     median  110.22 ms  p95  118.84 ms  max  124.31 ms
  'report' page 50 by cursor                100000 hits  scan     median   58.63 ms  p95   61.34 ms  max   62.92 ms
watcher (native, 400 ms debounce): started and reconciled in 5.56 s (0 errors)
  create files                         1000 ops in      32 ms; index complete    852 ms after the last change; apply   408 ms in 2 batches (1000 events)
  modify files                         1000 ops in      26 ms; index complete    497 ms after the last change; apply    20 ms in 2 batches (1000 events)
  rename files                         1000 ops in      16 ms; index complete    830 ms after the last change; apply   350 ms in 2 batches (1000 events)
  delete files                         1000 ops in      98 ms; index complete    647 ms after the last change; apply   253 ms in 2 batches (1000 events)
  rename a folder of 100 files            1 ops in       0 ms; index complete    405 ms after the last change; apply    33 ms in 1 batches (1 events)
  rename it back                          1 ops in       0 ms; index complete    405 ms after the last change; apply     1 ms in 1 batches (1 events)
watcher totals: 11 batches, 4002 events, +1000 ~1001 -1000 renamed 1002, 0 errors
cpu time of the whole run: 77.91 s
peak resident memory of this process: 365.7 MB
exit 0
 13:29:10 up  1:04,  0 user,  load average: 1.39, 1.54, 1.85
```

At 1 000 000 entries the plain scan costs about 64 to 105 ms per search; selective words stay at 1 to 5 ms through the trigram index. Regular expressions take about 0.85 s.

The bench process covers the full index, the rescan, all searches and the watcher. Its peak memory (365.7 MB at 1 000 000) was not broken down by phase. To narrow it down, separate CLI processes on the 100 000-file tree were measured with `getrusage(RUSAGE_CHILDREN)`:
- first `opensearch index`: 13.0 MB;
- unchanged re-index: 25.0 MB;
- `search report`: 12.9 MB;
- `search --all report`, keyset paging over 10 000 results: 12.9 MB.

A rescan, and the watcher's reconcile, keep the folder's known entries in a map. That map grows with the folder, so this is the likely main part of the 1 000 000 peak. This is not measured. Search memory is bounded by the page size, at most 5 000 rows.

## Session 2 raw output (100 000 files)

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

## What the numbers mean

- "full index" is the first scan into an empty database (including the trigram index); "unchanged rescan" walks and stats every entry again but writes nothing.
- Search latency includes the `COUNT(*)` for the total and fetching one page of 200 rows.
- "page 50 by offset" uses `OFFSET 9800`; "by cursor" passes the keyset cursor of page 49, so SQLite does not step over the skipped rows.
- Watcher phases change 1 000 files spread over the tree (or rename one folder of 100 files), then wait until the index matches. "ops" is the time to make the changes. "index complete" is the time from the last change until the index answers correctly, and includes the 400 ms debounce. "apply" is the time the writer spent in its transactions. After each phase the full result counts are checked, outside the timing. The phase fails if they are wrong.
- CPU time is user + system time of the process; peak memory is the whole process (`getrusage` maximum resident set size) including SQLite's page cache.
- Content indexing is not part of the benchmark (the synthetic files are 0 to 15 bytes and not text); it is covered by tests only.

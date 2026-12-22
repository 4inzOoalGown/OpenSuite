# OpenBench methodology, version 1.1

Every result stores the methodology version it was measured with (`methodology_version`). Any change to a workload, its work size, its seed, the timing rules or the statistics below requires a new version number. The comparison rule only evaluates stored results and has its own version (see Comparisons). Results with different versions are not comparable, except 1.0 and 1.1; the comparison view says so.

**1.1 only adds tests** (memory bandwidth with several threads, random 4 KiB storage access with several threads). The 20 tests of 1.0, their fixed work, seeds, timing and statistics are unchanged, and the added tests run after them. Results of 1.0 and 1.1 are therefore comparable for these 20 tests; the added tests have their own names and appear as "not in both runs" next to a 1.0 result.

| Added in 1.1 | Quick | Standard | Custom |
|---|---|---|---|
| `memory.read_mt`, `memory.write_mt`, `memory.copy_mt` | no | yes | selectable |
| `storage.rand_read_mt`, `storage.rand_write_mt` | no | yes | selectable |

## General rules

- **Fixed work.** Each test does a fixed amount of work per repetition (listed below and in every result as `work`). Only the storage random tests run for a fixed time instead, because their work is the number of operations completed.
- **Fixed inputs.** All input data is generated from fixed seeds with SplitMix64. The same version always processes the same bytes. CPU tests compute a checksum of their output; it must be identical in every thread and every repetition, otherwise the test fails.
- **Timing.** Wall-clock time from a monotonic clock (`std::time::Instant`). Input generation, buffer allocation and thread start-up are not timed. Multi-core tests start all threads behind a barrier and stop the clock when the last thread has finished.
- **Warm-up.** CPU and memory tests run once untimed before the timed repetitions (switchable). Storage tests have no warm-up.
- **Repetitions.** Each test is repeated N times (default 3 for Quick, 5 for Standard, 1 to 20 for Custom). Each repetition gives one value.
- **Statistics.** Mean, minimum, maximum, median, sample standard deviation (n − 1), coefficient of variation CV = stdev / mean × 100 %. With one repetition stdev and CV are 0 and say nothing about variance.
- **Units.** MB/s = 10⁶ bytes per second. MiB = 2²⁰ bytes (buffer and file sizes). Mkeys/s = 10⁶ keys per second. GFLOP/s = 10⁹ double-precision floating-point operations per second. ns = nanoseconds per memory access. IOPS = operations per second. Latency percentiles in µs.
- **Threads.** (CPU tests; the added memory and storage tests are described below.) Single-core tests run one worker thread. Multi-core tests run one worker per thread (default: all logical threads reported by the OS); each worker does the full work of the single-core test, and the result is the total work of all workers divided by the wall time. Threads are not pinned to cores.
- **Conditions recorded with every result:** CPU model, cores and threads, RAM, OS and kernel, hypervisor flag (Linux), application version, build profile (debug or release), target platform, profile and all settings, duration of every repetition, CPU temperature at start, maximum and end (or the reason why it is unavailable), and for storage the folder, drive, file system, file size and I/O mode. Since OpenBench with methodology 1.1 also the power source, the power plan and the processor load before the first test (see Then and now).

## CPU tests

| Test | Work per repetition and thread | Unit |
|---|---|---|
| Integer | 24 × copy and `sort_unstable` of 1 048 576 pseudo-random `u32` keys | Mkeys/s |
| Floating point | 10 × dense `f64` matrix multiply 512 × 512 (i-k-j loop, no FMA contraction), 2·n³ FLOP each | GFLOP/s |
| Compression | 2 × DEFLATE level 6 (`flate2` with the `miniz_oxide` backend) of 8 MiB generated text (words from a fixed 512-word vocabulary and numbers) | MB/s of input |
| Decompression | 12 × inflate of the same compressed text (8 MiB output each) | MB/s of output |
| SHA-256 | 12 × SHA-256 (`sha2` crate, uses SHA extensions when the CPU has them) of 32 MiB pseudo-random bytes | MB/s |
| BLAKE3 | 64 × BLAKE3 (`blake3` crate, SIMD chosen at run time, one thread per hash) of 32 MiB pseudo-random bytes | MB/s |

## Memory tests

The tests in this table use one thread and a buffer of 256 MiB by default (configurable 16 to 4096 MiB; it should be much larger than the CPU caches). The buffer is written once before timing, so page faults are not timed.

| Test | Work per repetition | Unit |
|---|---|---|
| Read | 4 GiB in total: repeated sequential pass summing the buffer as `u64` with 8 accumulators | MB/s read |
| Write | 4 GiB in total: repeated `fill` of the buffer | MB/s written |
| Copy | 4 GiB copied in total: `copy_from_slice` between the two halves of the buffer, alternating direction. Bytes copied are counted once (not read + write) | MB/s copied |
| Latency | 4 000 000 dependent loads following a random single-cycle permutation (Sattolo's algorithm) of all 64-byte lines of the buffer; 1000 untimed loads first | ns per load |

Latency includes TLB misses (normal 4 KiB pages are used). Hardware prefetchers cannot predict the random chain.

**With several threads** (since 1.1). The same buffer size is split evenly between all threads (default: all logical threads). Every thread first writes its own part (untimed), then all start behind a barrier; the clock stops when the last thread has finished. The result is the total of all threads divided by the wall time. The total work does not depend on the number of threads. Threads are not pinned.

| Test | Work per repetition, all threads together | Unit |
|---|---|---|
| Read, several threads | 16 GiB: repeated sequential passes, summing as in the read test | MB/s read |
| Write, several threads | 16 GiB: repeated `fill` | MB/s written |
| Copy, several threads | 16 GiB copied: between the two halves of each thread's part, alternating direction, bytes counted once | MB/s copied |

With many threads and a small buffer each part can fit into the processor caches; use a larger buffer in Custom if the caches of all cores together are not much smaller than the buffer.

## Storage tests

- **Only a temporary file** named `openbench-<pid>-<time>.tmp` is created (`create_new`) in the folder the user chose. Raw devices, `/dev`, `/proc`, `/sys` and Windows device paths (`\\.\…`, `\\?\GLOBALROOT\…`) are refused. The free space must cover the file plus 64 MiB.
- The file is deleted after the storage tests, also after cancel, failure or a thermal stop; the result records whether deletion worked. While the file exists, a small note with its path and size lies in the data folder of OpenBench. If the program or the computer crashes, the next run deletes exactly this file (only if name, path and size still fit and no other OpenBench is using it).
- **Direct I/O** where the platform and file system allow it: `O_DIRECT` on Linux, `FILE_FLAG_NO_BUFFERING` on Windows, `F_NOCACHE` on macOS. Buffers are 4096-byte aligned and every transfer is a multiple of 4096 bytes. If direct I/O is switched off or not supported (for example on tmpfs), the file is opened buffered and every storage result is labelled "may include OS cache". On a virtual machine the host can still cache "direct" I/O.
- **Preparation.** Before the first storage test, the whole file is written once (untimed), so every timed write overwrites allocated blocks.
- Write data is pseudo-random and every block is stamped with its offset and the repetition number, so compression or de-duplication in the drive cannot shortcut the work.

| Test | Work per repetition | Unit |
|---|---|---|
| Sequential write | write the whole file in 1 MiB blocks, then `fsync` (included in the time) | MB/s |
| Sequential read | read the whole file in 1 MiB blocks | MB/s |
| Random read | 4 KiB reads at uniformly random 4 KiB-aligned offsets, queue depth 1, for the configured time (Quick 3 s, Standard 10 s) | IOPS (and MB/s) |
| Random write | as random read but writing, then `fsync` at the end (in the IOPS time, not in the per-operation latency) | IOPS (and MB/s) |

**With several threads** (since 1.1), on the same test file, with the same size, free-space, direct I/O and clean-up rules:

| Test | Work per repetition | Unit |
|---|---|---|
| Random read, 4 threads | 4 threads, each with 4 KiB reads at its own random offsets over the whole file and queue depth 1 (4 requests in flight), for the configured time | IOPS (and MB/s) |
| Random write, 4 threads | as above but writing, then one `fsync` after the last thread (in the IOPS time, not in the per-operation latency) | IOPS (and MB/s) |

The number of threads is fixed at 4 on every computer. IOPS are the operations of all threads divided by the time until the last thread has finished.

The random offsets come from a seed that depends on the repetition number, so a run is reproducible but repetitions do not repeat each other's offsets. Per-operation latency is measured around every read or write; percentiles (p50, p95, p99, linear interpolation) and a 1-2-5 histogram are computed over all operations of all repetitions (at most 4 000 000 per repetition are kept, 1 000 000 per thread with 4 threads).

## Thermal safeguard

If a CPU temperature sensor is readable, it is read at the start and every 500 ms during the run. Above the limit (default 90 °C, configurable 40 to 110 °C) the run stops at the next check point (between rounds of a workload, at most a fraction of a second) and the result is marked "thermal stop". If no sensor is readable, the temperature is reported as unavailable with the reason, and no safeguard is active. Durations are bounded in any case: fixed work for CPU and memory tests, at most 60 s per random storage repetition, at most 300 s per sequential storage repetition, at most 20 repetitions.

## Comparisons (comparison rule 2)

The comparison rule is applied when two results are compared; it does not change any measured or stored value, so it has its own version (`rule.version` in every comparison, currently **2**) instead of changing the methodology version. Rule 1 (until OpenBench 0.1.0) reported a difference when |Δ| > max(3 %, 2 × the larger CV of the two runs). It only saw the variation inside each run and called differences of 27–37 % "better" between unchanged runs on a shared VM.

A comparison has a **base set** and a **compared set** of one or more saved runs each. Per test:

1. **Samples.** If both sets contain the test in at least 3 runs, the samples are the run means, one per run, so the spread *between* runs is measured (basis "runs"). Otherwise the samples are all repetitions of the runs in the set (basis "repetitions"); then only the spread *within* runs is measured, and the comparison says so.
2. **Enough samples.** Each side needs at least 3 samples. With fewer, the verdict is "too few samples" and no interval is computed (Δ is still shown).
3. **Numbers per side.** n, mean, median, interquartile range (IQR, 25th to 75th percentile with linear interpolation), min, max, sample standard deviation.
4. **Δ** = (mean of compared − mean of base) / mean of base × 100 %.
5. **95 % confidence interval of Δ** (Welch): (x̄₂ − x̄₁) ± t · √(s₁²/n₁ + s₂²/n₂), divided by x̄₁, with t the two-sided 97.5 % quantile of Student's t for the Welch–Satterthwaite degrees of freedom, rounded down (conservative; table for 1–30, interpolated in 1/df up to 120, 1.96 beyond). The uncertainty of the base mean in the denominator is not included.
6. **Verdict.** "Better" or "worse" only if **both** hold: the whole confidence interval lies beyond ±3 % (lower bound > +3 % or upper bound < −3 %), **and** the IQRs of the two sides do not overlap in the same direction. The direction is mapped to better or worse by whether higher values are better for the test. Everything else is "within noise". A test that is missing or has no valid result on one side is "not in both runs".

With n = 3 per side the t quantile is large (4.30 for 2 degrees of freedom), so only clear, consistent differences pass. The comparison also lists differences in methodology version, CPU, thread count, build profile, OS, work size, memory buffer, storage I/O mode and storage settings across all runs of both sets, and runs that did not complete.

**Recommendation.** On shared, virtual or busy machines, compare sets of at least 3 runs per side. A comparison of single runs can still call a difference "better" when whole runs differ for reasons that do not show inside a run (other load, frequency, cache state).

## Then and now

A completed run can be marked as reference. There is one reference per group of comparable runs; marking another run of the same group replaces it.

- **Comparable** means the same processor model, number of logical threads, platform, profile, thread count, build profile, work size, memory buffer and warm-up setting, and a comparable methodology version. Both runs must be completed, and the run must be later than the reference. The storage area also needs the same I/O mode, test file size, random duration and mount point; otherwise only that area is left out. A computer is recognised by these values only: two computers with the same processor model and platform are not told apart.
- **Statement.** Each test is judged by comparison rule 2 with the reference as base and the run as compared set. These are single runs, so the samples are the repetitions and only the spread within each run is measured. An area (processor, memory, storage) and the overall line only count these verdicts: "slower" or "faster" if this holds for every test measured in both runs, "slower in x of n tests" if it holds for some, "faster and slower" if both occur, "too few samples" if no test differs and at least one has too few samples, and "as fast as before within the spread" if all are within noise. Within noise does not prove that nothing changed; it means that this rule finds no difference.
- **Possible reasons** are recorded facts that differ between the two runs. They are not proof of a cause. Listed are: power source and power plan (any change), processor load before the first test (20 % or more in either run), highest processor temperature (5 °C or more apart), OpenBench version, operating system, kernel, memory size (more than 5 % apart), and with storage tests free space (5 % of the drive size or more apart) and drive. A fact missing in one of the runs is shown as "not recorded".
- **How the facts are read,** all without administrator rights. Processor load: average over all threads during 0.5 s before the first test. Linux: power source from `/sys/class/power_supply`, plan from the ACPI platform profile and the frequency governor. Windows: `GetSystemPowerStatus` and `PowerGetActiveScheme`. macOS: power source and plan are not recorded.
- **Trend.** One chart per test with all completed runs that are comparable with the chosen run, in order of time: point = mean, whisker = minimum to maximum of the repetitions. The scale does not start at zero.

## What the numbers do not mean

There is no reference machine, no score and no ranking. The values describe this machine under the recorded conditions. Background load, power settings, turbo, thermal state and (on virtual machines) other guests change them; the CV shows how much they varied during the run.

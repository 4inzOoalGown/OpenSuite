# OpenBench methodology, version 1.0

Every result stores the methodology version it was measured with (`methodology_version`). Any change to a workload, its work size, its seed, the timing rules or the statistics below requires a new version number. Results with different versions are not comparable; the comparison view says so.

## General rules

- **Fixed work.** Each test does a fixed amount of work per repetition (listed below and in every result as `work`). Only the storage random tests run for a fixed time instead, because their work is the number of operations completed.
- **Fixed inputs.** All input data is generated from fixed seeds with SplitMix64. The same version always processes the same bytes. CPU tests compute a checksum of their output; it must be identical in every thread and every repetition, otherwise the test fails.
- **Timing.** Wall-clock time from a monotonic clock (`std::time::Instant`). Input generation, buffer allocation and thread start-up are not timed. Multi-core tests start all threads behind a barrier and stop the clock when the last thread has finished.
- **Warm-up.** CPU and memory tests run once untimed before the timed repetitions (switchable). Storage tests have no warm-up.
- **Repetitions.** Each test is repeated N times (default 3 for Quick, 5 for Standard, 1 to 20 for Custom). Each repetition gives one value.
- **Statistics.** Mean, minimum, maximum, median, sample standard deviation (n − 1), coefficient of variation CV = stdev / mean × 100 %. With one repetition stdev and CV are 0 and say nothing about variance.
- **Units.** MB/s = 10⁶ bytes per second. MiB = 2²⁰ bytes (buffer and file sizes). Mkeys/s = 10⁶ keys per second. GFLOP/s = 10⁹ double-precision floating-point operations per second. ns = nanoseconds per memory access. IOPS = operations per second. Latency percentiles in µs.
- **Threads.** Single-core tests run one worker thread. Multi-core tests run one worker per thread (default: all logical threads reported by the OS); each worker does the full work of the single-core test, and the result is the total work of all workers divided by the wall time. Threads are not pinned to cores.
- **Conditions recorded with every result:** CPU model, cores and threads, RAM, OS and kernel, hypervisor flag (Linux), application version, build profile (debug or release), target platform, profile and all settings, duration of every repetition, CPU temperature at start, maximum and end (or the reason why it is unavailable), and for storage the folder, drive, file system, file size and I/O mode.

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

All memory tests use one thread and a buffer of 256 MiB by default (configurable 16 to 4096 MiB; it should be much larger than the CPU caches). The buffer is written once before timing, so page faults are not timed.

| Test | Work per repetition | Unit |
|---|---|---|
| Read | 4 GiB in total: repeated sequential pass summing the buffer as `u64` with 8 accumulators | MB/s read |
| Write | 4 GiB in total: repeated `fill` of the buffer | MB/s written |
| Copy | 4 GiB copied in total: `copy_from_slice` between the two halves of the buffer, alternating direction. Bytes copied are counted once (not read + write) | MB/s copied |
| Latency | 4 000 000 dependent loads following a random single-cycle permutation (Sattolo's algorithm) of all 64-byte lines of the buffer; 1000 untimed loads first | ns per load |

Latency includes TLB misses (normal 4 KiB pages are used). Hardware prefetchers cannot predict the random chain.

## Storage tests

- **Only a temporary file** named `openbench-<pid>-<time>.tmp` is created (`create_new`) in the folder the user chose. Raw devices, `/dev`, `/proc`, `/sys` and Windows device paths (`\\.\…`, `\\?\GLOBALROOT\…`) are refused. The free space must cover the file plus 64 MiB.
- The file is deleted after the storage tests, also after cancel, failure or a thermal stop; the result records whether deletion worked.
- **Direct I/O** where the platform and file system allow it: `O_DIRECT` on Linux, `FILE_FLAG_NO_BUFFERING` on Windows, `F_NOCACHE` on macOS. Buffers are 4096-byte aligned and every transfer is a multiple of 4096 bytes. If direct I/O is switched off or not supported (for example on tmpfs), the file is opened buffered and every storage result is labelled "may include OS cache". On a virtual machine the host can still cache "direct" I/O.
- **Preparation.** Before the first storage test, the whole file is written once (untimed), so every timed write overwrites allocated blocks.
- Write data is pseudo-random and every block is stamped with its offset and the repetition number, so compression or de-duplication in the drive cannot shortcut the work.

| Test | Work per repetition | Unit |
|---|---|---|
| Sequential write | write the whole file in 1 MiB blocks, then `fsync` (included in the time) | MB/s |
| Sequential read | read the whole file in 1 MiB blocks | MB/s |
| Random read | 4 KiB reads at uniformly random 4 KiB-aligned offsets, queue depth 1, for the configured time (Quick 3 s, Standard 10 s) | IOPS (and MB/s) |
| Random write | as random read but writing, then `fsync` at the end (in the IOPS time, not in the per-operation latency) | IOPS (and MB/s) |

The random offsets come from a seed that depends on the repetition number, so a run is reproducible but repetitions do not repeat each other's offsets. Per-operation latency is measured around every read or write; percentiles (p50, p95, p99, linear interpolation) and a 1-2-5 histogram are computed over all operations of all repetitions (at most 4 000 000 per repetition are kept).

## Thermal safeguard

If a CPU temperature sensor is readable, it is read at the start and every 500 ms during the run. Above the limit (default 90 °C, configurable 40 to 110 °C) the run stops at the next check point (between rounds of a workload, at most a fraction of a second) and the result is marked "thermal stop". If no sensor is readable, the temperature is reported as unavailable with the reason, and no safeguard is active. Durations are bounded in any case: fixed work for CPU and memory tests, at most 60 s per random storage repetition, at most 300 s per sequential storage repetition, at most 20 repetitions.

## Comparisons

Two runs are compared test by test: Δ = (other − base) / base × 100 %. A difference is reported as better or worse only if |Δ| is larger than the noise threshold max(3 %, 2 × the larger CV of the two runs); otherwise it is "within noise". The comparison lists differences in methodology version, CPU, thread count, build profile, OS, memory buffer, storage I/O mode and storage settings, and non-completed outcomes.

## What the numbers do not mean

There is no reference machine, no score and no ranking. The values describe this machine under the recorded conditions. Background load, power settings, turbo, thermal state and (on virtual machines) other guests change them; the CV shows how much they varied during the run.

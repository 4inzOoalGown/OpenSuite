# OpenBackup repository format, version 1

This document describes what `openbackup-core` writes to a backup destination
(the "repository"). It is the reference for the code in
`crates/openbackup-core/src/{repo,pack,crypto,snapshot}.rs`.

## Layout

```
<repository>/
  config.json            plaintext repository description and, if encrypted, the wrapped key
  packs/<xx>/<id>.pack   chunk data; <id> is 32 random hex digits, <xx> its first two
  index/<id>.json        one index file per pack (which chunks are where)
  snapshots/<id>.json    one file per snapshot (file tree + chunk lists)
  verified/<snap>.json   marker: this snapshot passed a full verification
  locks/<random>.json    lock records of running operations
  tmp/                   packs being written (never referenced by anything)
```

`index/` and `snapshots/` files are named after the first 16 bytes (32 hex
digits) of the BLAKE3 hash of the **stored** bytes (after encryption, if any).
Every read recomputes that hash and refuses the file when it does not match
its name, so bit rot and truncation of metadata are detected even in
repositories without encryption.

## config.json

```json
{
  "format": "openbackup-repository",
  "version": 1,
  "id": "<32 hex digits, random>",
  "created": 1765280000000,
  "chunker": { "algorithm": "fastcdc-2020", "min": 262144, "avg": 1048576, "max": 4194304, "seeded": true },
  "hash": "blake3-keyed",
  "pack_target": 16777216,
  "encryption": {
    "cipher": "xchacha20poly1305",
    "kdf": "argon2id",
    "m_cost": 65536, "t_cost": 3, "p_cost": 1,
    "salt": "<16 bytes hex>",
    "key_nonce": "<24 bytes hex>",
    "key_ciphertext": "<32 byte key + 16 byte tag, hex>"
  }
}
```

Without encryption `encryption` is `null`, `hash` is `"blake3"` and
`seeded` is `false`. The file is written once (temporary file, fsync, rename,
directory fsync) and rewritten only by a password change.

`config.json` is not authenticated, so every reader validates it before use
and refuses the repository otherwise:

- at most 64 KiB; `id` is 32 hex digits;
- `chunker` must be exactly the version 1 values above;
- `hash` and `seeded` must match the encryption (`blake3-keyed` and seeded
  if, and only if, encrypted);
- `pack_target` is between 1 MiB and 64 MiB;
- Argon2id parameters: memory between 8·`p_cost` KiB and 1 GiB
  (1 048 576 KiB), `t_cost` 1 to 10, `p_cost` 1 to 16, salt 16 to 64 bytes,
  key nonce 24 bytes, wrapped key 48 bytes.

A config that says "not encrypted" is refused when a password is given, and
also when the existing snapshot or index files are not plain JSON. This stops
a changed config from making OpenBackup write plain text into an encrypted
repository.

## Chunking and chunk ids

Files are split with FastCDC (the 2020 variant from the `fastcdc` crate,
`StreamCDC`, normalization level 1) with min 256 KiB / average 1 MiB / max
4 MiB. Files smaller than the minimum become a single chunk. In encrypted
repositories the gear table is seeded with a secret value so chunk boundaries
do not reveal content.

The chunk id is 32 bytes:

- without encryption: `BLAKE3(plaintext)`;
- with encryption: `BLAKE3-keyed(chunk_id_key, plaintext)`, so equal chunks
  still deduplicate but nobody without the key can test whether a known file
  is in the repository.

Each file entry in a snapshot additionally records the BLAKE3 of the whole
file content. Restore and verify check every chunk id and this file hash.

## Encryption

All cryptography comes from maintained RustCrypto/BLAKE3 crates
(`chacha20poly1305`, `argon2`, `blake3`, `getrandom`); OpenBackup only
composes them:

1. At `init` a random 32-byte **master key** and a random 16-byte salt are
   drawn from the operating system.
2. The password is stretched with **Argon2id** (`m_cost` KiB, `t_cost`
   passes, `p_cost` lanes, 32-byte output) into a key-encryption key.
3. The master key is sealed with **XChaCha20-Poly1305** under that key, with a
   random 24-byte nonce and the associated data `OpenBackup key v1 <repo id>`
   (so the key record cannot be moved to another repository).
4. Three subkeys are derived from the master key with
   `BLAKE3 derive_key(context, master)`:
   - `"OpenBackup v1 data encryption key"`: XChaCha20-Poly1305 key for all data;
   - `"OpenBackup v1 chunk id key"`: key for the keyed chunk ids;
   - `"OpenBackup v1 chunker seed"`: first 8 bytes seed the chunker.

Every stored object is `nonce (24 bytes, random) ‖ ciphertext ‖ tag (16
bytes)`. The associated data binds each object to its role:

| object | associated data |
| --- | --- |
| chunk in a pack | the 32-byte chunk id |
| pack trailer | `pack-trailer` |
| index file | `index` |
| snapshot file | `snapshot` |

Changing the password re-wraps the same master key (new salt and nonce); no
data is rewritten. There is no password recovery.

## Size limits on untrusted data

Every file read from the repository is size-checked before it is read into
memory:

| file | limit |
| --- | --- |
| `config.json`, lock files, verified markers | 64 KiB |
| index file | 128 MiB |
| snapshot file | 1 GiB |
| pack trailer | 128 MiB |
| one stored chunk (from the index) | 4 MiB + 40 bytes (largest chunk plus nonce and tag) |

## Packs

A pack is a concatenation of stored chunks, followed by a trailer:

```
blob 0 | blob 1 | ... | trailer | u32 LE trailer length | "OBPACK01"
```

The trailer is the JSON list of `{id, offset, length, raw_length}` entries
for the pack, sealed with AAD `pack-trailer` (plain JSON without encryption).
It duplicates the index so a lost index can be detected and, in a later
version, rebuilt. Packs are closed at about 16 MiB.

A pack is written in `tmp/`, fsynced, renamed into `packs/xx/`, the directory
is fsynced, and only then its index file is written (atomically). A pack
without an index file is unused data; `prune` deletes it.

## Index files

`index/<id>.json` (sealed with AAD `index`):

```json
{ "pack": "<pack id>", "size": 16800000, "blobs": [ { "id": "<64 hex>", "offset": 0, "length": 1048616, "raw_length": 1048576 } ] }
```

## Snapshots

`snapshots/<id>.json` (sealed with AAD `snapshot`) holds `version`, `time`,
`finished`, `host`, `source`, `profile`, `parent`, `mode` (`incremental` or
`full`), the exclusion rules, a summary with counters, and a sorted list of
entries:

```json
{ "path": "docs/report.txt", "type": "file", "size": 8500, "mtime_ns": 1765280000123456789,
  "mode": 420, "inode": 1234, "chunks": ["<64 hex>"], "blake3": "<64 hex>", "changed": false }
```

`type` is `file`, `dir` or `symlink` (symlinks carry `target` and no data).
Paths are relative, use `/`, and must not be empty, absolute, contain `..`,
`.`, `\`, NUL or a drive prefix; restore refuses such entries and verify
reports the snapshot as damaged. `changed: true` marks files whose size or
modification time changed while they were read.

The snapshot is written **last**, after all packs and index files it refers
to are durable. A crash before that leaves earlier snapshots untouched; the
new data is reused by the next backup or removed by `prune`.

## Verified markers and protection

After a verification that re-read every chunk of a snapshot without errors,
`verified/<snapshot id>.json` (`{snapshot, time, report}`) is written. A
*sampled* verification (`verify --sample PERCENT`, or a scheduled sampled
check) re-reads a random part of the packs. It never writes markers. A later
verification that finds damage removes the marker. `forget` and `prune` never
remove the newest snapshot that has a marker (or, when none has, the newest
readable snapshot). Markers are plain JSON and not authenticated, even in
encrypted repositories (see [docs/REVIEW-S5.md](docs/REVIEW-S5.md), finding 11).

## Locks

`locks/<random>.json` contains `{exclusive, host, pid, time, heartbeat}`.

- Backups take a shared lock, so several backups (from several computers or
  processes) can run at the same time; their packs and snapshots have
  distinct random names.
- Restore takes a shared lock, and verify an exclusive one, when the
  destination is writable. A read-only destination can still be restored
  from.
- `forget` and `prune` take an exclusive lock.
- Every lock holder rewrites the heartbeat every 60 seconds from a separate
  thread for as long as it holds the lock.

A lock *looks stale* when its heartbeat is older than 15 minutes, or when it
was written on this computer by a process that no longer runs (checked on
Linux via `/proc`; on other systems only the age counts).

**Locks are never removed automatically.** Any conflicting lock refuses the
operation, and the message says whether the lock looks stale. A shared lock
left by a killed backup does not block the next backup, but it blocks verify,
forget and prune. The user removes it explicitly: `openbackup unlock` lists
the locks and asks for confirmation (`--yes` without a terminal, `--all` also
for locks that look active), or "Remove stale locks…" in the app.

## Files outside the repository

The app keeps profiles (`profiles.json`), the schedule state
(`schedule-state.json`: anchors, last scheduled runs, last destination check,
repository id per profile), reports and `history.jsonl` in its data folder on
the computer, never in the repository.

## Why a new format instead of embedding restic/rustic, borg or kopia

- **rustic_core** (the Rust implementation of the restic format) was evaluated
  as a library: `cargo tree -e normal` for `rustic_core 0.14.0` lists 167
  unique crates on Linux (measured again on 2026-12-10), among them `tokio`, `zstd` (C code), `aes`,
  `scrypt` and `rayon`; `openbackup-core` needs 52. Its API is built around
  restic's backend and repository abstractions, which would have to be
  wrapped again for the progress, cancellation, free-space and
  fault-injection hooks this app needs, and the restic format fixes
  AES-256-CTR + Poly1305-AES and scrypt.
- **borg** and **kopia** are not Rust libraries (Python/C and Go); embedding
  them means shipping and driving a second program.
- The app needs guarantees that are easier to keep in a small code base it
  controls: snapshot-last ordering, verified-snapshot protection, restore
  without silent overwrite, and fault injection in exactly the places the
  tests interrupt.

The cost is that OpenBackup repositories cannot be read by restic, borg or
kopia, and the format has not had outside review. Compression is not
implemented in version 1.

[docs/REVIEW-S5.md](docs/REVIEW-S5.md) (written by an AI agent, not an
independent audit) weighs this again. It recommends moving **new**
repositories to the restic format via `rustic_core`, once a spike shows the
same guarantees hold, while keeping version 1 readable.

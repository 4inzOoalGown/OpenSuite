# OpenHub

Central software manager for the Open ecosystem. OpenHub installs, updates, rolls back and removes Open applications from a **signed catalogue**. Nothing is installed unless the catalogue signature and the SHA-256 of every downloaded file have been verified.

Status: **Functional prototype, incubating** in `OpenSuite/incubator/openhub`. It will move to `https://github.com/4inzOoalGown/OpenHub.git` once that repository exists (see `ecosystem/README.md`).

## Parts

| Path | What it is |
|---|---|
| `crates/openhub-core` | Library: catalogue format, Ed25519 verification, downloads, install/update/rollback/uninstall, history |
| `crates/openhub-cli` | `openhub` command-line tool, also used for publishing (keygen, sign, hash) |
| `app/` | Desktop application (Tauri 2, React, OpenUI) |
| `app/src-tauri` | Rust shell for the desktop application |
| `app/e2e` | Browser end-to-end test against the real CLI |

## Quick start (command line)

```bash
cargo build
```

```bash
./target/debug/openhub keygen --secret release.key --public release.pub.json
```

```bash
./target/debug/openhub sign --key release.key catalog.json --out catalog.signed.json
```

```bash
./target/debug/openhub --root ./hub init --source ./catalog.signed.json --trust release.pub.json
```

```bash
./target/debug/openhub --root ./hub refresh
```

```bash
./target/debug/openhub --root ./hub install opensearch -y
```

Network settings: `openhub --root ./hub config --proxy http://proxy:3128` (or `system`, `off`), `--roots system` to use the operating system's certificate store, `--ca-file mirror-ca.pem` to trust only a private CA, `--start-menu true` on Windows.

`openhub --help` lists all commands. Destructive commands (`install`, `update`, `rollback`, `uninstall`) ask for confirmation and refuse to run non-interactively without `--yes`.

## Desktop application

```bash
cd app && npm ci && npm run tauri dev
```

The application stores its data in `OPENHUB_HOME` if set, in `OpenHub-Data/` next to the executable if a file named `portable` is placed beside it, and otherwise in the per-user application data folder.

On first start it asks for the catalogue address and the publisher's public key. No key is built in: see [SECURITY.md](SECURITY.md).

## Documents

- [ARCHITECTURE.md](ARCHITECTURE.md): data layout, catalogue format, install flow
- [SECURITY.md](SECURITY.md): threat model, signing key ceremony, reporting
- [TRUST.md](TRUST.md): trust model, TUF comparison, roles, rotation, revocation and recovery
- [TESTING.md](TESTING.md): what is tested and how to run it
- [BUILD.md](BUILD.md): building for Linux and Windows
- [ROADMAP.md](ROADMAP.md), [CHANGELOG.md](CHANGELOG.md)

## Licence

Apache-2.0

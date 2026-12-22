# OpenHub

Central software manager for the Open ecosystem. OpenHub installs, updates, rolls back and removes Open applications listed in **verified update metadata**: a signed catalogue or a TUF repository. Nothing is installed unless the update metadata and the SHA-256 of every downloaded file have been verified.

Status: **Functional prototype, incubating** in `OpenSuite/incubator/openhub`. It will move to `https://github.com/4inzOoalGown/OpenHub.git` once that repository exists (see `ecosystem/README.md`).

## Parts

| Path | What it is |
|---|---|
| `crates/openhub-core` | Library: catalogue format, Ed25519 verification, TUF client (`tough`), downloads, install/update/rollback/uninstall, history |
| `crates/openhub-cli` | `openhub` command-line tool, also used for publishing (keygen, sign, hash) |
| `app/` | Desktop application (Tauri 2, React, OpenUI) |
| `app/src-tauri` | Rust shell for the desktop application |
| `app/e2e` | Browser end-to-end test against the real CLI and native window test through `tauri-driver` |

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

TUF repository instead of a signed catalogue (see [TRUST.md](TRUST.md)):

```bash
./target/debug/openhub --root ./hub init --source https://example.org/repository --root-file root.json
```

Switch an existing data folder; the repository's first root must be signed by the trusted catalogue keys, or give `--root-file` to trust a root explicitly:

```bash
./target/debug/openhub --root ./hub trust tuf --source https://example.org/repository
```

Test repositories with throw-away keys (tests and demos only; refused unless `OPENHUB_DEV_TOOLS=1`):

```bash
OPENHUB_DEV_TOOLS=1 ./target/debug/openhub dev tuf-init /tmp/tuf-test --root-key release.key
```

```bash
OPENHUB_DEV_TOOLS=1 ./target/debug/openhub dev tuf-publish /tmp/tuf-test --catalog catalog-v2.json --target app-1.0.0.zip
```

Sources, queue and checks:

```bash
./target/debug/openhub --root ./hub sources add https://mirror.example.org/repository --name mirror
```

```bash
./target/debug/openhub --root ./hub sources test mirror
```

```bash
./target/debug/openhub --root ./hub queue add opensearch && ./target/debug/openhub --root ./hub queue run
```

```bash
./target/debug/openhub --root ./hub verify-files opensearch
```

```bash
./target/debug/openhub --root ./hub trust publisher opensearch <key-id>
```

`sources` lists, adds, removes, enables, disables and tests mirrors of the one trusted catalogue or repository; a test downloads and verifies without changing anything. `queue` keeps downloads in `queue.json`; items run one after another and can be cancelled and retried, and a queue left by a closed program is restored only while the verified metadata is unchanged. `verify-files` compares the installed files with the file list (size and SHA-256) recorded at install time. `trust publisher` allows only the given metadata signing keys for one application (or `*`).

Network settings: `openhub --root ./hub config --proxy http://proxy:3128` (or `system`, `off`), `--roots system` to use the operating system's certificate store, `--ca-file mirror-ca.pem` to trust only a private CA, `--start-menu true` on Windows.

### Controlled test catalogue

For tests and demonstrations only. It contains five generated test packages and nothing else: `sample-notes` (1.0.0, 1.1.0, 2.0.0-beta.1), `sample-tools` (0.1.0, 0.2.0), `sample-viewer` (0.5.0), `sample-installer` (placeholder bytes declared as MSI, download and verify only) and `sample-tampered` (the served file differs from the signed hash and must be refused). Every key is generated on the spot and printed as a test key; no production key is used or created.

```bash
OPENHUB_DEV_TOOLS=1 ./target/debug/openhub dev test-catalogue /tmp/openhub-sample
```

```bash
OPENHUB_DEV_TOOLS=1 ./target/debug/openhub dev serve /tmp/openhub-sample --state /tmp/openhub-sample-tls
```

`serve` listens on 127.0.0.1 only, with a CA generated per run; it prints the address. Trust that CA in a test data folder only: `openhub --root ./test-hub init --source <address>/valid/repo --root-file /tmp/openhub-sample/valid/repo/metadata/1.root.json`, then `openhub --root ./test-hub config --ca-file /tmp/openhub-sample-tls/ca.pem` (add `--proxy off` if a proxy is set in the environment) and `openhub --root ./test-hub refresh`. `dev test-catalogue-update <dir> --app sample-notes --version 1.2.0` publishes a newer test version, `dev test-catalogue-expire <dir> --seconds 10` re-signs the timestamp so the metadata expires soon. `sample.json` in the folder lists the paths and packages.

`openhub --help` lists all commands. Destructive commands (`install`, `update`, `rollback`, `uninstall`) ask for confirmation and refuse to run non-interactively without `--yes`.

## Desktop application

```bash
cd app && npm ci && npm run tauri dev
```

The application stores its data in `OPENHUB_HOME` if set, in `OpenHub-Data/` next to the executable if a file named `portable` is placed beside it, and otherwise in the per-user application data folder.

On first start it asks for the catalogue address and the publisher's public key, or for a TUF repository and its `root.json`. No key is built in: see [SECURITY.md](SECURITY.md). The interface separates three questions for each application: package verification (the downloaded file matches the size and SHA-256 in verified metadata), catalogue trust (the metadata is signed by trusted keys, current and not rolled back) and executable publisher trust (Authenticode on Windows, never inferred from the other two). Downloaded installers (MSI, NSIS) are verified and stored; OpenHub only opens their folder and never starts them. Other features: installed applications are listed even when they are no longer in the catalogue; update availability and release information (version, date, size, SHA-256, signers, notes) in the details pane; a download queue page with stages download, verify, extract and commit; a banner and status bar label for offline use with the age of the last verified metadata and its expiry (expired metadata blocks installing); a check of installed files; and errors with a stable code (`OH-…`), a translated explanation and a copyable report with secrets removed. On Windows, other programs with the same name in the uninstall registry are shown read-only.

Settings shows the trust state per source: format, TUF role versions, expiry dates and thresholds, root SHA-256, last attempt, last successful verification and the last error.

**On this PC** (start page when it finds something): lists the Open ecosystem apps installed on this Windows computer, read from the per-user and per-machine uninstall lists, and starts them on request. These apps were not installed through OpenHub and their files are not checked; the page says so. Rules (`crates/openhub-core/src/local.rs`):
- only entries whose display name is exactly one of the 32 suite app names (OpenHub itself is left out);
- the program is the `DisplayIcon` path, which must be an absolute local `.exe` directly inside the install folder (`InstallLocation`, or the uninstaller's folder) and must exist; network paths, the uninstaller and programs elsewhere are refused and listed with the reason;
- the entry is looked up again at the moment of starting; the program is started without a shell and without arguments, from its own folder; nothing is started automatically; every start or refusal is written to the history.

Apps installed with their MSI package are listed under "Not listed" when their uninstall entry names an icon file instead of the program (the per-user NSIS setups and `Installieren.cmd` name the program). On Linux and macOS the page says that it is only available on Windows. Tests: unit tests with sample entries (all platforms); a Windows-only test that writes a temporary entry into the runner's uninstall list, lists and starts a copy of `whoami.exe` and refuses an entry whose program lies outside its folder (runs only when `CI=true`); a mock-runtime test; a browser test with a test-data file (`OPENHUB_DEV_TOOLS=1` and `OPENHUB_LOCAL_APPS_FIXTURE`). Not tested: a person starting the real apps on a physical PC.

## Documents

- [ARCHITECTURE.md](ARCHITECTURE.md): data layout, catalogue format, install flow
- [SECURITY.md](SECURITY.md): threat model, signing key ceremony, reporting
- [TRUST.md](TRUST.md): trust model, TUF implementation and library evaluation, migration, attacks and tests, rotation and recovery
- [WINDOWS-CODE-SIGNING.md](WINDOWS-CODE-SIGNING.md): Authenticode plan (keys, HSM and cloud signing, timestamping, CI test certificate, enforcement)
- [TESTING.md](TESTING.md): what is tested and how to run it
- [BUILD.md](BUILD.md): building for Linux and Windows
- [ROADMAP.md](ROADMAP.md), [CHANGELOG.md](CHANGELOG.md)

## Licence

Apache-2.0

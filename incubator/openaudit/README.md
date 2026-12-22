# OpenAudit (working name)

A defensive, read-only review of the security configuration of the computer it runs on. It reads operating system settings, firewall, update, encryption and account settings, file permissions and the installed software, compares them with a baseline of expected values, ranks what deviates and shows what to change. It can also compare the lock files of your own projects with an offline copy of a public advisory database.

**OpenAudit is a configuration review tool. It is not a vulnerability scanner and not a penetration test.** A good result does not mean that a computer is secure, and the results are not a certification or a statement of compliance with any published benchmark or standard. This program was written and reviewed by an AI agent; that review is not a security audit of the tool itself.

Incubating inside OpenSuite (registry id D09); not released. Command line plus a desktop app (Tauri 2 + React).

## What it does

- **Reads, never changes.** Every check opens files for reading, reads registry values with `reg query`, or runs a read-only query command (list below). There is no code path that writes a system setting; the settings button only opens a page. Recommendations are shown as text with the exact command or settings path and the risk of the change; OpenAudit never runs them.
- **No elevation.** It runs with the rights it is started with. A check that is denied access is shown as **"Not checked (needs administrator)"** with the reason. If access is denied although it runs as administrator (containers, security policies), the result is "Unknown" with that reason.
- **States where each value comes from.** Every result carries its source (file, command with arguments, registry key, PowerShell cmdlet) and the raw text that was read (shortened to 1,500 characters). A value that could not be read is "Unknown" with a reason code and message, never a guess.
- **Operating system configuration review** (Linux and Windows): OS release, kernel, pending updates, last installation, reboot required, automatic updates, firewall state and inbound policy, root or system drive encryption, SSH server settings, Remote Desktop and NLA, SMB1, UAC, Defender state and signature age, local accounts, password and lockout policy, sudo rules, critical file permissions, world-writable files and SUID programs in system folders, kernel hardening sysctls, AppArmor/SELinux, Secure Boot, AutoRun/AutoPlay, listening TCP ports of this computer.
- **Software inventory** from dpkg or rpm (Linux) or the uninstall registry keys (Windows), with name, version, publisher, architecture and source. Exportable as CSV.
- **Baselines.** A built-in baseline (75 rules, read-only) and your own baselines: duplicate, edit (enabled, operator, expected value, severity, exposure, port, rationale, recommendation, command, settings path, risk, references), add and delete rules, import and export as JSON, choose the active baseline, and compare a stored run with another baseline without running the checks again.
- **To do.** After a run the overview starts with at most five findings from the risk order, in everyday words: what is wrong, why it matters and how to fix it step by step (texts for all 62 built-in rules that can fail, English and German; a rule without such a text, or with a changed expected value or check, shows its recommendation). Fewer than five failed findings are followed by checks that could not be done; these are marked "not checked" and never count as fine. On Windows a button opens the matching page of Windows Settings or Windows Security. "Check again" reads only the area of that finding again and says whether it is fixed now; the stored run and its score do not change until the next audit.
- **Accept a finding.** A failed finding can be accepted with a reason (up to 500 characters) and an end date (at most one year). It leaves the to-do list but stays in its own list and in the HTML, Markdown, JSON and CSV reports with reason and date. The score is shown with and without accepted findings. The finding returns when the date has passed or an audit reads another value, also when the old value comes back later; a value that cannot be read is shown as not checked, not as accepted. An acceptance can be revoked at any time. It applies to one rule on one host name.
- **Since the last run.** One line at the top of the overview counts fixed and new findings compared with the previous stored run of the same computer, for example "2 fixed, 1 new since 12.12.2026", and names findings that can no longer be checked. Dependency advisories are not counted there.
- **Risk prioritisation** with a documented formula and the reason shown for every score (below).
- **Dependency advisories.** Lock files in project folders you choose are compared with an advisory database you import yourself from disk (OSV JSON files or a RustSec `advisory-db` folder). OpenAudit never downloads anything.
- **Reports** in HTML (one file, no scripts, a Content-Security-Policy that blocks everything except inline styles), Markdown, JSON, CSV (findings and advisories) and CSV (software inventory), in English or German. They contain the date, host name (or "[host]" when hidden), tool version, baseline, the checks that ran with their result, source and raw value, and a list of what could not be checked and why.
- **History and comparison.** Every run is stored (default: the last 50). Two runs can be compared: new, fixed and changed findings, added and removed rules, new and fixed advisory matches, score before and after, and a warning when the baselines or hosts differ.
- **Desktop UI**: overview with score, coverage and counts by status, severity, priority and area; findings table with filters, search and sorting; finding details; software inventory; dependency advisories; baseline editor; history and comparison; export dialog. English and German (Swiss formats such as 03.12.2026 and 1’234), light and dark themes, keyboard shortcuts, context menu, resizable panes.

## What it does not do

- No network scanning, no connection to other hosts, no exploitation, no brute force, no proof-of-concept code.
- No credential collection: `/etc/shadow` is only examined with `stat` (mode and owner), its content is never read; password hashes, SAM, LSA secrets, browser data and key files are never read. The empty-password check reads only the second field of `/etc/passwd`.
- No attempt to bypass access controls, no elevation, no driver, no service installation.
- It never disables or weakens antivirus, firewall, updates or other protections and never recommends doing so.
- No automatic download of advisories, no telemetry, no update check.
- The to-do list does not contain dependency advisories, and accepting is only possible in the app, not with a command. `openaudit run --fail-on` still counts accepted findings.
- No macOS checks: on macOS a run contains one "not implemented" result.

## Risk score

For each failed rule:

`priority = severity weight × exposure factor`

| Severity | Weight |
|---|---|
| critical | 10 |
| high | 7 |
| medium | 4 |
| low | 2 |
| info | 0 |

| Exposure of the rule | Factor | Shown as |
|---|---|---|
| network, rule names a port that is listening on a non-loopback address of this computer | 1.5 | "network, port is listening" plus the addresses |
| network, rule names a port that is not listening | 0.8 | "network, port not listening" |
| network, rule names a port but the listening ports could not be read | 1.2 | "network, listening ports unknown" |
| network, no port | 1.5 | "reachable over the network" |
| local | 1.0 | "local" |
| physical access | 0.7 | "physical access" |
| dependency advisory | 1.0 | "dependency" |

Bands: urgent ≥ 10, high ≥ 6, medium ≥ 3, low > 0. The details pane shows the calculation, for example "severity weight 7 (High) × exposure factor 1.5 (network, port is listening) (0.0.0.0:22)".

**Score** (0–100) = 100 × sum of the weights of passed rules ÷ sum of the weights of passed and failed rules. Unknown, not checked, not applicable and info results are left out. **Coverage** = (passed + failed) ÷ (passed + failed + unknown + not checked). Both are shown together, so a high score with low coverage is visible as such.

The severity of an advisory match comes from the CVSS v3 base score computed from the vector (CVSS v3.0/3.1 formula from the public FIRST specification), else from the advisory's severity label, else it is treated as medium ("no severity given").

## Baseline format

```json
{
  "format": "openaudit-baseline", "version": 1, "id": "server-policy-…", "name": "Server policy",
  "description": { "en": "…", "de": "…" },
  "rules": [{
    "id": "OA-L-012", "check": "linux.ssh.permit_root_login", "enabled": true,
    "op": "in", "expected": ["no", "prohibit-password"],
    "severity": "high", "exposure": "network", "port": 22,
    "rationale": { "en": "…", "de": "…" },
    "remediation": { "text": { "en": "…" }, "command": "sudo sshd -t && sudo systemctl reload ssh", "path": "/etc/ssh/sshd_config.d/", "risk": { "en": "…" } },
    "references": ["OpenSSH sshd_config(5) manual page"]
  }]
}
```

Operators: `eq`, `ne`, `in`, `not_in`, `gte`, `lte`, `range` ([min, max]), `subset_of` (all items read must be in the list; extra items are shown), `empty`, `max_count`, `max_age_days` (the value is a time stamp), `mode_max` (octal permissions, no bit beyond the expected mode), `info` (report only). Text fields may be a plain string or `{ "en", "de" }`. Imported baselines are validated (operator and expected value types, unique rule ids of 1–64 printable characters, at most 2,000 rules, files up to 8 MiB). Rules for checks this version does not know are kept, listed as a warning and ignored.

The built-in rules, rationales and recommendations are OpenAudit's own text. References give names of public documents only (for example "OpenSSH sshd_config(5) manual page", "CIS Benchmarks for Linux distributions (topic only, no text copied)"); no CIS, DISA STIG or Microsoft text is copied, and no compliance is claimed.

## Dependency advisories

- **Import** (`Import advisories…` or `openaudit advisories import <folder-or-file>`): reads OSV JSON files (also nested folders, such as an unpacked OSV export) and RustSec `advisory-db` Markdown files with TOML front matter. Withdrawn advisories are skipped; files that cannot be read are counted and listed. The parsed index is stored in the data folder; your files are not changed.
- **Lock files** found in the project folders (depth 6, at most 20,000 entries per folder; `node_modules`, `target`, `.git`, `venv`, `.venv`, `__pycache__` are skipped): `Cargo.lock`, `package-lock.json` (v1, v2, v3), `npm-shrinkwrap.json`, `requirements*.txt` (only pinned `==` versions), `poetry.lock`, `Pipfile.lock`. `yarn.lock`, `pnpm-lock.yaml`, `Gemfile.lock`, `go.sum`, `composer.lock` and similar files are listed as "not evaluated".
- **Matching**: OSV `SEMVER` and `ECOSYSTEM` ranges with `introduced`, `fixed` and `last_affected` events and explicit version lists; RustSec `patched` and `unaffected` requirements (semver `VersionReq`). crates.io and npm use semantic versioning (pre-releases sort before the release), PyPI uses PEP 440 (epochs, pre-, post- and dev releases, local versions). Package names are compared per ecosystem (PyPI names normalised as in PEP 503). Versions that cannot be parsed are listed as "not evaluable" instead of being guessed.

## Checks and sources

Linux (tested in this container and with synthetic fixture hosts):

| Area | Source |
|---|---|
| OS, kernel | `/etc/os-release`, `/proc/sys/kernel/osrelease` |
| Updates | `apt-get -s -o Debug::NoLocking=1 upgrade` (simulation, from the local package cache; no download), `dnf -C -q check-update`, `/var/lib/apt/lists` age, `/var/log/apt/history.log`, `/var/log/dpkg.log`, `/var/log/dnf.rpm.log`, `/var/run/reboot-required`, `needs-restarting -r`, `/etc/apt/apt.conf.d`, `systemctl is-enabled dnf-automatic*.timer` |
| Firewall | `/etc/ufw/ufw.conf`, `/etc/default/ufw`, `systemctl is-active firewalld`, `nft list ruleset`, `iptables -S INPUT` (these two usually need root: then "not checked (needs administrator)") |
| Encryption | `lsblk -J -o NAME,TYPE,FSTYPE,MOUNTPOINT`, `/proc/self/mounts` |
| SSH server | `/etc/ssh/sshd_config` and its `Include` files (first value wins, `Match` blocks are not evaluated and this is noted) |
| Listening ports | `/proc/net/tcp`, `/proc/net/tcp6` (this computer only) |
| Accounts and policy | `/etc/passwd`, `/etc/login.defs`, `/etc/sudoers` and `/etc/sudoers.d` (NOPASSWD rules) |
| Permissions | metadata of `/etc/passwd`, `/etc/shadow`, `/etc/sudoers`, `/etc/ssh/sshd_config`, `/etc/crontab`; world-writable files and SUID programs in system folders (bounded walk, no symlinks followed) |
| Kernel | `/proc/sys/...` (ASLR, kptr_restrict, dmesg_restrict, protected symlinks and hardlinks, IP forwarding, ICMP redirects, SYN cookies) |
| MAC, boot | `/sys/module/apparmor/parameters/enabled`, `/sys/fs/selinux/enforce`, `/sys/firmware/efi/efivars` |
| Software | `/var/lib/dpkg/status`, `rpm -qa` |

Windows (**not verified on a real Windows PC**; tested only with a synthetic fixture host and type-checked; the CI workflow runs the Rust tests and the native GUI test with a fixture host on a Windows runner): one read-only PowerShell script passed with `-EncodedCommand` (`Get-NetFirewallProfile`, `Get-MpComputerStatus`, `Get-CimInstance Win32_EncryptableVolume` for BitLocker, `Get-LocalUser`, `Get-SmbServerConfiguration`, `Get-NetTCPConnection -State Listen`, `Get-ItemProperty` on the uninstall keys, `Get-CimInstance Win32_QuickFixEngineering`), each section in its own `try/catch` so a denied section becomes "not checked (needs administrator)"; `reg query` for UAC, Remote Desktop, Secure Boot, AutoRun, reboot-pending and OS version keys under `HKLM`; `net accounts` for the password and lockout policy; `netsh advfirewall show allprofiles` when PowerShell fails. Processes are started with `CREATE_NO_WINDOW`. PowerShell is started with `-ExecutionPolicy RemoteSigned` for that one process only, so the built-in Windows modules behind these cmdlets can load on machines whose policy is `Restricted`; the system's execution policy is not changed, and a policy set by Group Policy still wins (sections that then cannot run are reported as not checked).

The full list with titles is printed by `openaudit checks`; the rules are in `crates/openaudit-core/baselines/default.json`.

## Data

Settings, runs (`runs/<id>.json` plus a summary file), accepted findings (`acceptances.json`; if it is damaged, nothing counts as accepted and the file is left as it is), own baselines and the imported advisory index are stored in the app data folder (`%LOCALAPPDATA%\org.openecosystem.openaudit`, `$XDG_DATA_HOME` or `~/.local/share/org.openecosystem.openaudit`; the desktop app uses Tauri's app-local-data folder; `--data` or `OPENAUDIT_DATA` overrides it). Files are written atomically. Runs contain host name, software list and raw values: treat them like the reports.

## Command line

```
openaudit run [--baseline <id>] [--json] [--fail-on critical|high|medium|low]   # exit code 2 if a failed finding (or advisory) reaches the level
openaudit findings [--run <id>|latest] [--status fail|...] [--json]
openaudit show <rule> [--run <id>]
openaudit runs | compare <a> <b> [--json]
openaudit report --format html|md|json|csv|inventory-csv --out <file-or-folder> [--hide-host] [--lang de] [--inventory]
openaudit baseline list|show|export|import|duplicate|use
openaudit advisories import <path> | info | clear
openaudit projects list|add|remove <folder>
openaudit deps [--json] | inventory | checks
```

`--fixture <folder>` (or `OPENAUDIT_FIXTURE`) audits a synthetic host folder instead of this computer; the CLI, the reports and the UI then say "FIXTURE MODE" everywhere.

## Verification

The test counts are from 2026-12-22 (Linux container; the native GUI test was not repeated then). The other results below were measured on 2026-12-10 in a cloud container (Ubuntu 24.04.5, Linux 6.18, 4 vCPU Intel Xeon 2.10 GHz, 16 GB RAM, running as root, rustc 1.97.0, Node 22.23, Playwright 1.63.0 with Chromium, WebKitGTK through tauri-driver under Xvfb). Test data is synthetic (`crates/openaudit-core/tests/fixtures`, see its README.txt: invented hosts, packages, advisories and projects) and is copied to temporary folders.

| Suite | Command | Result |
|---|---|---|
| Core unit tests (dates, CVSS, version comparison, operators, built-in baseline, risk, report escaping, end dates, settings page list, PowerShell sections) | `cargo test -p openaudit-core --lib` | 24 passed |
| Parser tests with fixture inputs for every parser | `cargo test -p openaudit-core --test parsers` | 11 passed |
| Fixture hosts (Linux, Windows), real read-only audit of this computer, single check equals full run | `cargo test -p openaudit-core --test hosts` | 6 passed |
| Lock files and advisory matching | `cargo test -p openaudit-core --test deps` | 2 passed |
| Service: history, compare, baselines, reports in all formats, advisories, accepting (limits, expiry, changed value, damaged file, reports), check again | `cargo test -p openaudit-core --test service` | 11 passed |
| CLI integration | `cargo test -p openaudit-cli` | 2 passed |
| Tauri commands with the Tauri mock runtime (not a GUI test) | `cargo test -p openaudit-app` | 2 passed |
| Frontend unit tests (also: every built-in rule has a plain-language text in both languages, settings page names match the fixed list) | `npm test` (vitest) | 21 passed |
| Browser end-to-end (Vite + Chromium, real CLI through the dev bridge; 15 checks in fixture mode, including to do, check again, accept and the settings button with a Windows fixture, and 1 real run on this container) | `node e2e/ui.e2e.mjs` | 16 passed, 0 failed |
| Native GUI (debug app, WebKitGTK, Xvfb, fixture host) | `xvfb-run -a -s "-screen 0 1280x800x24" node e2e/native.e2e.mjs` | 4 passed, 0 failed |
| Lint | `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check`, `npm run typecheck` | clean |
| Cross-check | `cargo clippy --target x86_64-pc-windows-msvc -p openaudit-core -p openaudit-cli --all-targets -- -D warnings` (same for `x86_64-apple-darwin`; on 2026-12-22 only for `x86_64-pc-windows-gnu`) | clean |

### Measured

Real audit of this container with the debug CLI (`openaudit --data <tmp> run --json`), three runs: 3,030 ms, 3,116 ms and 3,164 ms (wall 3.06–3.19 s); 2.85–2.97 s of that is `apt-get -s upgrade`, the permission walks take 107–122 ms. `/usr/bin/time` reported a maximum RSS of about 122 MB (this figure may include child processes such as apt-get). Under heavy load from other processes on the same machine an earlier run of the real-audit test took 138 s; the first run on a cold package cache took 9.3 s. The real run through the browser bridge took 3.2–3.8 s. No release build was measured.

Result of the real run on this container (built-in baseline, not a fixture): score 65, coverage 97 %, 12 failed, 18 passed, 6 info, 1 unknown (Secure Boot: no UEFI interface in `/sys`), 0 not checked, 7 not applicable (no SSH server, no crontab). Failed, for example: host firewall not active, 72 pending security updates in the local package cache, inbound policy accept, NOPASSWD sudo rule, no AppArmor/SELinux, root file system not encrypted.

## Not verified

- The settings button was not tried on a real Windows PC: the browser test only checks that the app sends a name from the fixed list, and the plain-language steps follow the labels of Windows 11 from memory.
- No run on a real Windows PC; Windows checks were written against Microsoft's documented cmdlets and `reg`/`net`/`netsh` output and tested only with synthetic fixture output. `net accounts` and `netsh` output is parsed by English labels with a positional fallback; other display languages are not verified. The Windows CI job runs the Rust tests (including the real-system test) and the native GUI test with a fixture host; until that has run, treat all Windows results as unverified.
- macOS checks are not implemented.
- The checks were run on one Linux system (this container, as root). Behaviour as a standard user on Linux is covered only by fixture tests (denied files → "not checked (needs administrator)").
- Fedora/RHEL paths (`dnf`, `rpm`, firewalld, SELinux) are tested only with fixture output.
- The OSV and RustSec parsers were tested with synthetic advisories in the published formats, not with a full real database export.
- Accessibility was not checked with a screen reader.

## Limitations

- The update checks use the local package cache; if it is old, the counts are old (the cache age is its own check).
- SSH `Match` blocks are not evaluated; this is noted on the affected findings.
- The firewall checks report whether a firewall is active and the inbound default policy; individual rules are not analysed.
- World-writable and SUID walks are limited to system folders and to a number of entries; the raw value says when a limit was reached.
- "Check again" repeats the reads of one area (for example all firewall reads), because several values come from the same command.
- The end date of an accepted finding ends with that day in the time zone in which it was accepted.
- The score depends on the baseline and on what could be read; compare runs only with the same baseline (the comparison warns otherwise).
- Advisory matching only covers advisories you imported and lock files listed above.
- CSV exports contain no host name column.

## Security considerations

- All commands are started without a shell, with fixed arguments, `LC_ALL=C` and a timeout; file reads have size limits.
- The settings button sends only a name; the address (`ms-settings:` or `windowsdefender:`) comes from a fixed list in `pages.rs` and is started with `explorer.exe`. Addresses from baselines, imported files or fixtures are never opened.
- Imported baselines and advisories are parsed as data; nothing from them is executed. Remediation commands from a baseline are only displayed.
- HTML reports have no scripts and a restrictive CSP; Markdown and HTML escape all values; CSV cells that start with `=`, `+`, `-` or `@` are prefixed to prevent formula injection.
- Reports, runs and exports contain host details and installed software. "Hide the host name" replaces the host name with "[host]" in the content and in the file name, but other values (paths, user names in sudo rules) can still identify a computer.
- The browser test bridge (`/__bridge/call`) exists only in the Vite dev server and only when `OPENAUDIT_BRIDGE_DATA` is set.

## Layout

- `crates/openaudit-core`: probes (real system and fixture folder), parsers, checks, baseline evaluation, risk, advisories and lock files, reports, comparison, storage and the command dispatcher used by the CLI and the app. `baselines/default.json` is the built-in baseline.
- `crates/openaudit-cli`: `openaudit` command line, including the hidden `ipc` command used by the browser test bridge.
- `app/`: React UI (`src/`), Tauri shell (`src-tauri/`), browser and native tests (`e2e/`).

## Build and test

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
cargo check --target x86_64-pc-windows-msvc -p openaudit-core -p openaudit-cli
cd app && npm ci && npm run typecheck && npm test && npm run build
node e2e/ui.e2e.mjs        # needs target/debug/openaudit (or OPENAUDIT_BIN); SHOTS=<dir> saves screenshots; NO_REAL=1 skips the real run
npx tauri build --debug --no-bundle    # cargo test --workspace rebuilds the debug app without the frontend: build again right before the native test
xvfb-run -a -s "-screen 0 1280x800x24" node e2e/native.e2e.mjs   # NATIVE_APP=<binary> optional
npm run tauri dev          # desktop app, Vite port 5233
```

The browser test starts Vite on port 5233 with a dev-only bridge (`/__bridge/call`) that runs `openaudit ipc` for every call. The native test drives the app through WebDriver on port 4566.

## Screenshots

`docs/screenshots/`. Browser screenshots (Chromium, from `SHOTS=<dir> node e2e/ui.e2e.mjs`), all in fixture mode with the synthetic host `fixture-linux-01` (the yellow "FIXTURE MODE" bar is part of the UI): `openaudit-browser-light-1280.png` (findings), `openaudit-browser-overview-light-1280.png`, `openaudit-browser-findings-light-1280.png`, `openaudit-browser-dependencies-light-1280.png`, `openaudit-browser-baselines-light-1280.png`, `openaudit-browser-history-light-1280.png`, `openaudit-browser-de-light-1280.png` (German), `openaudit-browser-dark-{1280,1920,2560,3440,3840}.png`. Native app screenshots from the native test on Linux (fixture host): `openaudit-native-linux-webdriver.png` and `openaudit-native-linux-xvfb.png`.

## Attribution

| Component | Use | Licence |
|---|---|---|
| serde, serde_json, semver, toml, clap, anyhow, tempfile (Rust crates) | parsing, version requirements, CLI, tests | MIT or Apache-2.0 |
| Tauri 2, tauri-plugin-dialog, @tauri-apps/api, @tauri-apps/cli | desktop shell | MIT or Apache-2.0 |
| React 19, Vite, @vitejs/plugin-react, vitest | UI, build, tests | MIT |
| TypeScript, Playwright | type checking, browser tests | Apache-2.0 |
| OpenUI (`incubator/openui`) | UI tokens, components, WebDriver helper | MIT |
| OSV schema, RustSec advisory format | import formats only; no advisory data is included | format documentation only |
| CVSS v3.1 base score formula (FIRST) | implemented from the public specification; no text copied | specification |

## Licence

Apache-2.0, see `LICENSE`.

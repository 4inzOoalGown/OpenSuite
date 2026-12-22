# OpenPrivacy

Status: functional prototype, version 0.1.0. Licence: Apache-2.0.

OpenPrivacy is a privacy inventory for Windows. For each item it shows where the value was read (registry path or query), the raw value, what the value means and how the user can change it in Windows Settings (as text).

Everything is read-only except **four documented, reversible per-user preferences** (see "Changing per-user preferences"). Each of them can be changed only after the exact registry write is shown and explicitly approved; the original value is recorded first and can be restored. OpenPrivacy writes nothing under HKLM, needs no administrator rights, does not change services or scheduled tasks, and never touches antivirus, firewall, Windows Update or any other protection. **It is not a security hardening tool.** This statement is shown in the window, in the About dialog and at the top of every exported report.

OpenPrivacy also remembers the settings and shows what has changed since an earlier start, for example when a Windows update switched something back (see "What changed").

## What it reads (Windows)

| Item | Read from |
|---|---|
| Diagnostic data level | `HKLM\SOFTWARE\Policies\Microsoft\Windows\DataCollection\AllowTelemetry` (policy), `HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\DataCollection\AllowTelemetry` and `MaxTelemetryAllowed` (written by Settings) |
| Telemetry service DiagTrack | `HKLM\SYSTEM\CurrentControlSet\Services\DiagTrack\Start`, `DelayedAutostart` (stored start type only, not whether it runs now) |
| Advertising ID | `HKCU\…\AdvertisingInfo\Enabled`, policy `HKLM\SOFTWARE\Policies\Microsoft\Windows\AdvertisingInfo\DisabledByGroupPolicy` |
| Tailored experiences | `HKCU\…\Privacy\TailoredExperiencesWithDiagnosticDataEnabled`, policy `HKCU\Software\Policies\Microsoft\Windows\CloudContent\DisableTailoredExperiencesWithDiagnosticData` |
| Location, camera, microphone | `CapabilityAccessManager\ConsentStore\{location,webcam,microphone}` in HKLM (device) and HKCU (user), per-app subkeys, `NonPackaged` desktop apps with `LastUsedTimeStart/Stop`, policy `HKLM\SOFTWARE\Policies\Microsoft\Windows\AppPrivacy\LetAppsAccess*` |
| Activity history | policies `EnableActivityFeed`, `PublishUserActivities`, `UploadUserActivities` in `HKLM\SOFTWARE\Policies\Microsoft\Windows\System`. The per-user switch in Settings is **not** read in this version; the item says so. |
| Startup apps | `Run` and `RunOnce` in HKCU and HKLM, `HKLM\SOFTWARE\WOW6432Node\…\Run`, `Explorer\StartupApproved\{Run,Run32,StartupFolder}` (first byte 02 = enabled, 03 = disabled), the user and common Startup folders |
| Scheduled tasks (summary) | the read-only query `%SystemRoot%\System32\schtasks.exe /query /fo csv /nh` (started without a console window). Counts tasks under `\Microsoft\` and lists the others; status and next run time are shown as Windows reports them, in the Windows display language. |
| Default browser | `HKCU\Software\Microsoft\Windows\Shell\Associations\UrlAssociations\{https,http}\UserChoice\ProgId` (fallback `UserChoiceLatest`), name from a built-in ProgId table or `HKCR\<ProgId>\Application\ApplicationName` |
| General and speech (changeable, see below) | the per-user values `language_list`, `app_launches` and `online_speech` in the next section and their policy values |
| Recommendations for tips and apps in Start (Windows 11, changeable) | `HKCU\…\Explorer\Advanced\Start_IrisRecommendations`, the Windows build `HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\CurrentBuildNumber`, and for display only `HideRecommendedSection` (see below) |

Registry keys are read with `KEY_READ | KEY_WOW64_64KEY` through the `winreg` crate. A value that is missing is shown as "not present", a key that cannot be opened as "access denied" or with the error; nothing is guessed. A test (`crates/openprivacy-core/tests/safety.rs`) checks that registry write calls appear only in `src/regwrite.rs`, that this file writes only through `HKEY_CURRENT_USER` behind the allowlist check, that no key is ever deleted, and that no process other than the `schtasks /query` call is started.

## Changing per-user preferences

### The supported settings

Only settings that Microsoft documents with an exact per-user registry value, that the user can also switch in Windows Settings, and that are reversible were taken. Source for the first three: Microsoft Learn, "Manage connections from Windows 10 and Windows 11 operating system components to Microsoft services", <https://learn.microsoft.com/en-us/windows/privacy/manage-connections-from-windows-operating-system-components-to-microsoft-services> (page dated 12.02.2026, fetched 10.12.2026), section 18.1 General and 18.6 Speech. Policies were checked in the Policy CSP pages <https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-privacy> (AllowInputPersonalization) and <https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-admx-startmenu> (NoInstrumentation).

| Id | Windows Settings | Registry value (REG_DWORD) | Change offered | Policy checked first |
|---|---|---|---|---|
| `language_list` | Privacy & security > General: "Let websites show me locally relevant content by accessing my language list" | `HKCU\Control Panel\International\User Profile\HttpAcceptLanguageOptOut` | set to 1 (off), as documented | none: Microsoft documents no Group Policy for it (shown as a note) |
| `app_launches` | Privacy & security > General: "Let Windows improve Start and search results by tracking app launches" | `HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\Advanced\Start_TrackProgs` | set to 0 (off), as documented | user policy "Turn off user tracking": `HKCU\Software\Microsoft\Windows\CurrentVersion\Policies\Explorer\NoInstrumentation`; any value present = managed |
| `online_speech` | Privacy & security > Speech: "Online speech recognition" | `HKCU\Software\Microsoft\Speech_OneCore\Settings\OnlineSpeechPrivacy\HasAccepted` | set to 0 (off), as documented | device policy "Allow users to enable online speech recognition services": `HKLM\SOFTWARE\Policies\Microsoft\InputPersonalization\AllowInputPersonalization`; 1 = "choice deferred to user's preference" (not managed), any other value = managed |
| `start_recommendations` (Windows 11 only) | Personalization > Start: "Show recommendations for tips, shortcuts, new apps, and more" | `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced\Start_IrisRecommendations` | set to 0 (off) | none that is confirmed: `HideRecommendedSection` is shown only (see below) |

About `start_recommendations`:

- Source: Microsoft Learn, "Windows 11 settings", section "Personalization - Start - Recommendations", <https://learn.microsoft.com/en-us/windows/apps/develop/settings/settings-windows-11> (page dated 14.04.2026, read 22.12.2026 as the source file in Microsoft's public repository `MicrosoftDocs/windows-dev-docs`). **Microsoft documents this value for reading the setting.** OpenPrivacy writes the same value that the switch in Windows Settings uses, with the same type. This was **not verified on a real Windows**.
- It is offered only from Windows build 22000. On an older build, or when the build cannot be read, the item shows "Not available: Windows 11 only" with the reason and has no "Change…" button; a plan is refused (`unsupported`).
- `HideRecommendedSection` in `HKLM\SOFTWARE\Policies\Microsoft\Windows\Explorer` and `HKCU\Software\Policies\Microsoft\Windows\Explorer`: this location comes from a search result about the Start policy page. The page itself could not be opened and its source was not found in a public Microsoft repository, so it is **not confirmed**. If the value is present, OpenPrivacy shows "managed" and "Possibly managed by your organisation" for information. It does not stop a change.

Only the "turn off" direction that Microsoft documents is offered. Turning a setting back on is done by restoring the journal entry or in Windows Settings.

Considered and left out:

- Advertising ID: the inventory reads `HKCU\…\AdvertisingInfo\Enabled`, but the Microsoft page documents `HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\AdvertisingInfo\Enabled` plus a policy (both machine-wide). The per-user value is not documented there, so it is not changed.
- Tailored experiences: only the policy value `DisableTailoredExperiencesWithDiagnosticData` is documented, not the per-user value; OpenPrivacy does not write policies.
- "Show recently opened items in Start, Jump Lists and File Explorer" (`Start_TrackDocs`): documented, but its MDM policy (Start/HideRecentJumplists) has no documented registry location, so a policy restriction could not be checked.
- Suggested content in Settings: a Microsoft guide for virtual desktops names three `SubscribedContent-…Enabled` values (338393, 353694, 353696) without saying which one belongs to the switch; one switch would need three writes.
- Tips and suggestions, and the welcome experience after updates: the values are explained only in forum posts, not on a Microsoft documentation page.
- Search highlights: Microsoft documents only the device policy, not the per-user value.
- Inking & typing personalisation: documented as two values for one switch; left out to keep one change = one value.
- SmartScreen for Store apps (`EnableWebContentEvaluation`): a security protection; never offered.

### Flow

1. **Plan** (`change_plan`): reads the current value (exists or not, type, data) and every policy value of the setting. The plan shows current and proposed value, the exact write (for example `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced\Start_TrackProgs = REG_DWORD 0x00000000 (0)`) and a plan id `<setting>-<12 hex>`. The id is the first 6 bytes of a SHA-256 over the setting, the value path, the current value (type and bytes), the proposed value and the policy values. It is a staleness check, not a security feature.
2. **Refusals**: a plan cannot be applied if a policy manages the setting ("Managed by your organisation: <policy path> = <value>"), if a policy value cannot be read (unknown), if the current value cannot be read, if it has a type other than REG_DWORD, or if it already has the proposed value.
3. **Approval**: the desktop window shows a dialog with the exact write and policy state; "Apply this change" is enabled only after the box "I approve exactly this registry write" is ticked. The CLI needs `--approve <plan-id>`. Applying recomputes the plan; if the id differs (value or policy changed since), it is refused as stale and nothing is written.
4. **Journal before write**: an entry with the original value (existed yes/no, type code and name, data as hex) and the value to write is saved first, state `pending`. The journal is `<data>/changes/journal.json`; it is written to a temporary file in the same folder, flushed and renamed.
5. **Apply only that value**: one `RegSetValueEx` on that one HKCU value (`winreg` `set_raw_value`). The key is created if it does not exist.
6. **Verify**: the value is read back. Equal type and bytes = `applied`; otherwise `verify_failed`, shown as an error with the read-back value. A failed write is `write_failed`.
7. **Restore** (`change_restore`): an original value is written back with its exact type and bytes; an original that did not exist is deleted again. Before writing, the current value is compared with what OpenPrivacy wrote (or read back). If it differs, the restore is refused as "changed by someone else" until the user confirms the overwrite (`--force` in the CLI, a checkbox in the window). If the value already has its original state nothing is written. Restore is also refused while a policy manages the setting. The restore step is journalled before it is written and verified afterwards.
8. **Journal history**: File > Change journal… (Ctrl+J) or the toolbar button lists all entries (newest first) with original, written and read-back value, state and restore details.

On Linux and macOS the change commands answer "Changes are not available on this system". On fixture data the Change buttons are shown disabled with the reason.

The desktop app only writes for the Windows user that runs it (HKCU). Some apps (Start menu, browsers, speech apps) may need to be restarted before they notice a change; Windows Settings may show the old state until the page is reopened.

## What changed

- **At each start** OpenPrivacy reads the settings and compares them with the newest snapshot. If something differs, it saves a new snapshot and shows a banner with the number of changes, the time of the older snapshot and the button "Show comparison". The first start only saves a snapshot.
- **After its own change or restore** OpenPrivacy saves a snapshot in which only that setting is updated. So an own change causes no banner at the next start, but a reset by Windows does.
- **Comparison** (toolbar button or File > What changed…): choose any two snapshots, or "Now". The table shows setting, before, after and whether OpenPrivacy made the change. Below it are the registry path, the raw values and the journal entry.
- **"Changed by OpenPrivacy"** is "Yes" only if the last write in the change journal between the two snapshots left exactly the value in the newer one. It is "Unknown" if the journal cannot be read or if "Before" is newer than "After". OpenPrivacy cannot say who made a change it did not make itself.
- **Compared**: the registry values of all items, app permissions, and startup entries that were added, removed or switched on or off. Not compared: scheduled tasks, `RunOnce`, times of last use, and command lines of startup entries (they are not stored either).
- **Values that cannot be read** in one of the two snapshots are not compared; the window says how many. If a value was readable before and is not now, no new snapshot is saved, so the older value is not lost.
- **Files**: `<data>/snapshots/live/<UTC time>.json`; the simulated registry of the test mode has its own folder. Fixture data is never saved. At most 50 snapshots are kept; the oldest is removed first. Snapshots contain names of startup entries and paths of apps with permissions. They stay on this computer.
- **Limits**: a file larger than 8 MiB, with more than 20 000 rows, damaged, from a newer version or from another data source is listed as unreadable and skipped; the others still work.
- Settings that a newer version of OpenPrivacy reads for the first time are added without a banner.

The code follows the snapshots of OpenDriver; it is a copy, not a shared library.

## Architecture and tests

- Registry access for changes goes through the trait `change::Registry` (`get`, `set`, `delete`).
- `regwrite::WinRegistry` (Windows only) is the real backend. It refuses any write that is not `HKCU\…` or not in its allowlist of (key, value) pairs; the app builds it with the four catalogue values only.
- `fake::MemRegistry` is an in-memory registry with fault injection (`fail_writes`, `corrupt_writes`, denied keys, a hook called before each write). It is used by the unit and integration tests, and as a file-backed **simulated registry** when the environment variable `OPENPRIVACY_FAKE_REGISTRY=<file.json>` is set. This variable is honoured only in debug builds (`cfg!(debug_assertions)`); release builds ignore it. In this test mode the window shows "Test mode: simulated Windows registry … Nothing on this computer is read or changed." and the inventory is read from that file.
- `crates/openprivacy-core/tests/change.rs` (in-memory registry): plan → approve → apply → verify → restore; stale plan refused; policy-managed refused (both policy kinds, and an unreadable policy); journal entry exists before the registry write and before the restore write; failed verification reported; failed write journalled; restore of an absent value deletes it; restore conflict refused unless confirmed; exact type and data kept; catalogue only HKCU and no security areas; "not available on this system" on Linux.
- `crates/openprivacy-core/tests/windows_registry.rs` (`#[cfg(windows)]`): uses the real backend on a disposable key `HKCU\Software\OpenPrivacyTest\t<pid>-<time>` as a controlled fixture: apply on an absent value, read back, restore (value deleted), apply on an existing DWORD, conflict, forced restore to the exact bytes, policy-managed refusal, refusals outside the allowlist and outside HKCU. The fixture key is deleted afterwards (and `OpenPrivacyTest` if empty). It never touches the real privacy values. **Not verified here: it runs only on the Windows CI runner.**
- `crates/openprivacy-core/tests/snapshots.rs` (in-memory registry): first start, unchanged and changed settings, reset after an own change, own change and restore named from the journal, unreadable values, damaged, too large, newer and foreign files, limit of 50, names that try to leave the folder, clock set back, new settings of a later version, fixture data refused.
- CLI test for snapshots on a simulated registry file, and CLI test: full flow on a simulated registry file with `--approve`, stale plan, policy refusal, German restore message.
- Browser e2e (CLI bridge) switches to the simulated registry for its last 10 checks and checks the resulting state in the registry file and journal file: apply, policy refusal, stale plan, apply/restore of an absent value, restore conflict with confirmation, failed verification, snapshots with banner, comparison and a damaged file.

## Linux

On Linux the window says: "Windows-only inventory; on Linux these checks are not available." It then shows two read-only Linux items, labelled as Linux:

- Autostart entries (XDG): `.desktop` files in `$XDG_CONFIG_HOME/autostart` (default `~/.config/autostart`) and `$XDG_CONFIG_DIRS/autostart` (default `/etc/xdg/autostart`), with `Hidden` and `X-GNOME-Autostart-enabled`; a user file replaces the system file of the same name.
- Default web browser (XDG): `x-scheme-handler/https` and `http` in `mimeapps.list`.

The button "Show synthetic Windows example" (also File > Synthetic Windows example) loads a built-in, hand-written Windows 11 fixture (`crates/openprivacy-core/fixtures/windows-11-synthetic.json`). It is labelled as fixture data in a banner, in the status bar and in exports; it is not read from a real computer. On the desktop app, File > Open fixture file… loads another fixture in the same format.

## Export

File > Export JSON… / Export HTML… (Ctrl+E). The default file is `<data>/exports/openprivacy-<UTC time>.<json|html>`. An existing file is never overwritten unless it was chosen in the desktop save dialog (which asks) or `--overwrite` is given on the command line. Files are written to a temporary name and renamed. The HTML report is self-contained and escapes all values.

## User interface

Menu bar, toolbar (refresh, export, change journal, what changed, data source, search, state filter), category navigation with counts, an items table with a "Change…" button next to the supported items, an entries table for the selected item (per-app permissions, startup entries, tasks) with its own filter, a detail pane (meaning, how to change it, a "Change this preference" section for supported items, every source with its raw value), status bar (with the number of journal entries). Change preview dialog and change journal dialog as described above. Light/dark/system theme, English (en-GB formats) and German (de-CH formats, 03.12.2026, 1’234). Keyboard: F5 refresh, Ctrl+F search, Ctrl+E export, Ctrl+J change journal, Ctrl+0…8 categories, arrow keys in tables, context menu "Copy value / Copy location / Change…".

## Command line

```
openprivacy inventory [--json]            # this computer
openprivacy --example inventory           # synthetic Windows fixture
openprivacy --fixture file.json --lang de inventory
openprivacy export --format html|json [--out FILE] [--overwrite]
```

```
openprivacy change list                         # supported settings, current value, policy state
openprivacy change plan app_launches            # exact write and plan id
openprivacy change apply --approve app_launches-1a2b3c4d5e6f
openprivacy change journal [--json]
openprivacy change restore <entry-id> [--force]
```

`change` exits with code 2 when a plan cannot be applied or an apply/restore is refused or not verified. `ipc <cmd> <json>` is hidden and used by the dev bridge.

## Build and test

```
export CARGO_TARGET_DIR=/home/user/cargo-target-new   # shared target of the new apps; CI uses ./target
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --target x86_64-pc-windows-msvc -p openprivacy-core -p openprivacy-cli --all-targets -- -D warnings
CARGO_TARGET_DIR=/home/user/cargo-target-c100 cargo +1.100.1 clippy -j 2 --locked --workspace --all-targets -- -D warnings
cd app && npm ci && npm run typecheck && npm test && npm run build
node e2e/ui.e2e.mjs                                   # browser e2e (Vite 5206 + CLI bridge), SHOTS=<dir> for screenshots;
                                                      # sets OPENPRIVACY_FAKE_REGISTRY itself for the change-flow checks
npx tauri build --debug --no-bundle -- -j 2           # again after cargo test, which replaces the app binary
xvfb-run -a -s "-screen 0 1280x800x24" node e2e/native.e2e.mjs   # native GUI test (WebDriver port 4512)
```

Results on the development container (Linux x86_64, 4 vCPU, Rust 1.97 and Rust 1.100.1 for clippy, Node 22.23, Playwright 1.63 Chromium, WebKitGTK via tauri-driver), 10.12.2026, after adding the change function:

- Rust (`cargo test --workspace`): 44 passed on Linux. Core: 15 change-flow tests on the in-memory registry, 14 interpretation tests on fixtures, 4 Linux tests, 2 safety tests; CLI: 5; Tauri mock runtime: 4 (not GUI tests). Windows-only tests (`live_windows_inventory_reads_the_registry`, `real_registry_backend_on_a_disposable_hkcu_fixture_key`) compile for `x86_64-pc-windows-msvc` but are **not verified here**; they run only in the Windows CI job.
- vitest: 12 passed.
- Browser e2e (Chromium, CLI bridge, not a GUI test): 18 passed, run four times after the last functional change (two of them after the last layout change); 7 of the 18 use the simulated registry.
- Native GUI test (real Tauri window in Xvfb via WebDriver): 6 passed, two runs after rebuilding with `npx tauri build --debug --no-bundle -- -j 2`. On Linux it checks that changes are "not available on this system". Windows: not verified here.
- `cargo fmt --check` clean; `cargo clippy --workspace --all-targets -D warnings` clean with Rust 1.97 and with Rust 1.100.1 (`--locked`); clean for `x86_64-pc-windows-msvc` (core and CLI); `cargo check --target x86_64-pc-windows-msvc -p openprivacy-app --all-targets` passes. Windows linking and running, and the real registry write path: **not verified** until the Windows CI job runs.

Results after adding "What changed" and `start_recommendations`, same kind of container, 22.12.2026:

- `cargo test --locked`: 60 passed (core: 17 change flow, 14 interpretation, 4 Linux, 2 safety, 13 snapshots; CLI 6; Tauri mock runtime 4). `cargo clippy --locked --all-targets -- -D warnings` and `cargo fmt --all --check` clean. Clippy for `x86_64-pc-windows-gnu` clean (core and CLI, compile only).
- vitest: 14 passed. Browser e2e: 21 passed, 10 of them on the simulated registry.
- Not run: the native GUI test (its expected counts were updated), the Windows-only tests, and anything on a real Windows.

## Screenshots

`docs/screenshots/openprivacy-browser-*.png` are **browser screenshots** (Chromium via the CLI bridge): Linux view, the synthetic Windows example in light (1280×720, also German) and dark at 1280×720, 1920×1080, 2560×1440, 3440×1440 and 3840×2160, the change preview dialog (`openprivacy-browser-change-light-1280.png`) and the change journal with a restore preview (`openprivacy-browser-journal-light-1280.png`); the last two show the simulated registry of the e2e test, not a real computer. They were taken before "What changed" and the fourth setting were added. `openprivacy-native-linux-*.png` come from the native GUI test (WebKitGTK in Xvfb). All Windows content in screenshots is the synthetic fixture.

## Limitations

- Windows values have been checked against the fixture only; no real Windows machine was used here. The Windows CI run is the first real read.
- The per-user activity history switch, the live running state of DiagTrack, scheduled task triggers/actions and the target of `.lnk` shortcuts are not read.
- Policies set through MDM (not registry policies) are not shown separately. For changes, only the documented registry policy locations are checked; an MDM policy that Windows stores only in its PolicyManager store is not detected (Windows Settings would then show the switch as managed and may ignore the user value).
- Changes: only four settings and only the documented "off" direction. If the key of a value did not exist, it is created by the write; restoring deletes the value but leaves the empty key.
- The journal is per data folder; a change made with the CLI and one made in the desktop app are in different journals unless both use the same `--data`/`OPENPRIVACY_DATA`.
- The real registry write, read-back and restore have been run only against the in-memory and file-based simulated registry here; the real Windows path is covered by the Windows-only fixture test, which is **not verified** until the Windows CI job runs. No change was ever made on a real Windows user profile in this work.
- `schtasks` output uses the OEM code page; non-ASCII task names may be shown with replacement characters.
- macOS: shows a "not available" notice and no items.

## Security considerations

- Writes: only `src/regwrite.rs` contains registry write calls (checked by `tests/safety.rs`). It writes only `HKCU` values that are on an allowlist built from the four catalogue entries; anything else is refused before the registry is opened. No HKLM writes, no key deletion, no services, no scheduled tasks, no Defender, firewall, update or SmartScreen settings, no administrator rights.
- Every change needs an explicit approval bound to a plan id; a changed value or policy invalidates the plan.
- The original value is journalled before the write; the journal is written atomically (temporary file, flush, rename).
- Snapshot files are treated as untrusted: bounded size and row count, fixed name pattern, no links followed.
- A value changed by someone else is not overwritten by a restore unless the user confirms it.
- The simulated-registry test mode is controlled by `OPENPRIVACY_FAKE_REGISTRY` and is compiled out of the effective path in release builds (`cfg!(debug_assertions)`).
- The plan id uses SHA-256 (`sha2` crate) only to detect staleness; it is not an authentication mechanism.

## Dependencies (notable)

| Package | Licence | Use |
|---|---|---|
| tauri 2 | Apache-2.0 OR MIT | desktop shell |
| winreg 0.56 | MIT | Windows registry read and (in `regwrite.rs`) write |
| sha2 0.11 | MIT OR Apache-2.0 | plan fingerprint |
| serde, serde_json | MIT OR Apache-2.0 | data model, journal |
| clap 4 | MIT OR Apache-2.0 | CLI |
| react 19 | MIT | UI |
| vite 8 | MIT | dev server, build |
| @tauri-apps/api 2 | Apache-2.0 OR MIT | IPC |
| playwright 1.63 | Apache-2.0 | browser e2e (dev only) |

## CI verification

The runs below are for the read-only version before the change function was added; the change function, "What changed" and the Start setting have not run in CI yet.

Last verified run before this section was written: [48395453508](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48395453508) on commit 4ddb047, conclusion success.

- Linux (ubuntu-latest): 24 Rust tests, 8 vitest tests, 11 browser end-to-end tests, 5 native GUI tests (tauri-driver, Xvfb)
- Windows (windows-latest runner): 25 Rust tests, 8 vitest tests, 5 native GUI tests (msedgedriver, WebView2); NSIS and MSI installers installed, started and uninstalled by the installer smoke test
- Rust counts include Tauri mock-runtime tests; those are not GUI tests.
- Windows was verified only on the GitHub runner (Windows Server, virtual hardware). Standard user: in full regression run [48407692138](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48407692138) a new local account in the Users group only installed the NSIS build per user (no administrator rights), the app ran for 20 s as that user with its WebView2 process, and the same user uninstalled it. Not verified: physical Windows 10/11 PCs, an interactive desktop session of a standard user, display scaling of 125-200 % (the runner display is 1024x768). See ecosystem/WINDOWS-MANUAL-TEST.md.
- Builds are unsigned development builds.


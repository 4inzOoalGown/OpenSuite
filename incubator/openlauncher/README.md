# OpenLauncher (working name)

A local game library. It lists the games that Steam, Epic Games, GOG, Heroic and Lutris have installed on this computer, together with games and programs you add yourself, and starts them. It keeps its own play log for the games it starts.

Incubating inside OpenSuite; not released. Command line plus a desktop app (Tauri 2 + React).

## What it does

- **Reads store data, read-only.** Only documented or plain-text store files are read (formats below). Store files are opened for reading only; there is no code path that writes, renames or deletes them. The tests compare every store file before and after a scan.
- **Shows where it looked.** The Store detection view lists every file and folder that was searched for each store, which ones exist, the games found and the files that could not be read (with line numbers for VDF errors). A store that is not installed is shown as "Not found" together with the searched paths. Extra folders per store can be added in Settings (absolute paths only).
- **Games you added to Steam yourself** (non-Steam games) are listed as Steam entries with the mark "own" in the table and "Added by you" in the details, for every Steam user folder found. They are started through Steam.
- **Own entries.** Any program, script or shortcut, with name, arguments, working folder and tags.
- **Library view.** Table with search (name, folder, tags, ID), filters by store and tag, favourites, recently played, sorting; details pane with launch command, install folder, size reported by the store, size on disk (computed only when you click Compute), last played and play time from the own play log, and the sessions started from OpenLauncher.
- **Play time view.** Total time, number of sessions, most played games and a bar chart (also as a table) for the last 7 days, 30 days, 12 months and all time. It uses only OpenLauncher's own play log, and the view says so. Clicking a game opens it in the library.
- **Launch.** Only on an explicit user action (button, Enter, double-click, context menu, `openlauncher launch`). Store games go through the store's URL protocol; own entries and GOG games run the program directly.
- **Export and import** of the library as JSON (own entries, favourites, tags, play log; extra store folders are not exported). Import shows a check result first and changes nothing until you confirm.

## What it does not do

- No network access, no account login, no store API, no cloud sync, no downloads, no installs or updates of games.
- It never changes store files or store settings.
- It does not read the registry, SQLite databases (for example GOG Galaxy's `galaxy-2.0.db` or the Lutris `pga.db`) or other binary formats (for example Steam `appinfo.vdf`). The only binary file it reads is Steam's `shortcuts.vdf`.
- It does not measure play time of games started by a store, by another launcher or outside OpenLauncher.
- No overlays, no process injection, no admin rights.

## Stores

| Store | Files read | Searched on | Launch |
|---|---|---|---|
| Steam | `steamapps/libraryfolders.vdf` (new and legacy layout), `steamapps/appmanifest_*.acf` in every library, `userdata/<number>/config/shortcuts.vdf` (binary VDF, games added by the user) | Linux: `$XDG_DATA_HOME/Steam`, `~/.steam/steam`, `~/.steam/root`, Flatpak, Snap. Windows: `Program Files (x86)\Steam`, `Program Files\Steam`. macOS: `~/Library/Application Support/Steam` | `steam://rungameid/<appid>`; games added by the user: `steam://rungameid/<(appid << 32) \| 0x02000000>` |
| Epic Games | `Epic\EpicGamesLauncher\Data\Manifests\*.item` (JSON) | Windows: `%ProgramData%`. macOS: `~/Library/Application Support`. Linux: nothing (there is no Linux launcher; Epic games installed with Heroic appear under Heroic) | `com.epicgames.launcher://apps/<namespace>%3A<item>%3A<app>?action=launch&silent=true` |
| GOG | `goggame-<id>.info` (JSON) in each game folder; for GOG Linux installers `gameinfo` plus `start.sh` | Windows: `Program Files (x86)\GOG Galaxy\Games`, `Program Files\GOG Galaxy\Games`, `C:\GOG Games`. Linux: `~/GOG Games`. Plus extra folders | The primary play task's program, started directly. A Windows `.exe` on Linux or macOS is shown as "cannot start here" with the reason |
| Heroic | `legendaryConfig/legendary/installed.json`, `gog_store/installed.json`, titles from `gog_store/library.json` or the game's `goggame-*.info` | Linux: `$XDG_CONFIG_HOME/heroic`, Flatpak. Windows: `%APPDATA%\heroic`. macOS: `~/Library/Application Support/heroic` | `heroic://launch?appName=<app>&runner=<legendary|gog>` |
| Lutris | `games/<slug>-<number>.yml` (YAML) | Linux only: `$XDG_CONFIG_HOME/lutris/games`, `$XDG_DATA_HOME/lutris/games`, Flatpak config and data | `lutris:rungame/<slug>` |

Details:

- **VDF** (Valve KeyValues text) is parsed by our own parser in `crates/openlauncher-core/src/vdf.rs`: quoted and unquoted tokens, `//` comments, `[$COND]` tags (ignored), escape sequences, a UTF-8 BOM, keys case-insensitive, nesting limited to 64 levels. Errors carry the line number.
- Steam: app 228980 (Steamworks Common Redistributables) is skipped. A manifest whose `StateFlags` lacks the "fully installed" bit is listed with the note "not fully installed". `SizeOnDisk` is shown as the size reported by the store (marked with `*`).
- Steam `shortcuts.vdf` (`crates/openlauncher-core/src/binvdf.rs`): field names are case-insensitive (`AppName`/`appname`, `Exe`/`exe`). Limits: 4 MiB per file, 16 levels, 32 KiB per string, 200,000 values. A damaged file is listed under Problems with the byte position, and nothing from it is shown.
  - The game ID comes from the `appid` stored in the file. An entry without `appid` (old files) is listed, but cannot be started from OpenLauncher: the old ID (a CRC of program and name) is not guaranteed to be the one the installed Steam uses. The entry says so.
  - Entries with `IsHidden` are not shown. Store detection shows how many there are per file, without their names.
  - The same entry of two Steam users (same `appid`) is shown once.
- Epic: DLC manifests (`MainGameAppName` differs from `AppName`) and incomplete manifests (`bIsIncompleteInstall`) are skipped or marked.
- Lutris: the display name is stored in the Lutris database, which is not read, so the slug is shown. YAML is read with `yaml-rust2`.
- Store files over 4 MiB are not read and are listed as a problem.
- Duplicate games (same key, for example a Steam library listed twice) are shown once.

The environment variable `OPENLAUNCHER_SCAN_ROOT=<folder>` makes all searches run inside that folder instead of the real home and system folders (the layout of the current OS under `<folder>/home`, `<folder>/ProgramData`, …). The tests and the screenshots use it; the status bar then shows "Test folder instead of this computer".

## Launch and confirmation

The launch command is built and shown before anything starts ("Launch command" in the details, `openlauncher show <key>` on the command line).

- **Store games:** the URL is handed to the system URL opener (Windows `rundll32.exe url.dll,FileProtocolHandler <url>`, macOS `open <url>`, Linux `xdg-open <url>`). The store decides what happens next. OpenLauncher records the start time; the play time is not tracked because the store process is not ours.
- **Programs** (own entries, GOG): started with `std::process::Command` (no shell, arguments passed as a list), stdin/stdout/stderr closed. Arguments are split like a shell would for single and double quotes; there are no backslash escapes, so Windows paths work unchanged. Special cases: Windows `.lnk` and `.url` shortcuts go through the URL opener (not tracked); Linux `.desktop` files are read and their `Exec=` line is used (field codes like `%f` removed, `Path=` as working folder); macOS `.app` bundles run as `open -W -a <app> --args …`.
- **Confirmation:** the first launch of a program command shows a dialog with program, each argument, working folder and the full command. Only after "Start" does it run. The confirmed command (program, arguments, working folder) is stored; any change of it asks again. Store URL launches need no confirmation. On the command line, `openlauncher launch <key>` prints the command and refuses without `--yes` if it was never confirmed.
- **Race protection:** the launch request carries the command the user saw; if the entry changed in between, the launch is refused with "The command changed after it was shown".
- **Play time:** for programs we start, a thread waits for the child process and writes the end time and exit code. While the program runs, the launcher writes a heartbeat (current time) to `heartbeats/<session>.json` every 30 s. When the app (or `openlauncher launch`) exits while programs still run, their sessions get an end record with the reason "launcher closed" (`"reason": "launcher_closed"`); the program keeps running and its real end is not recorded. At the next start of the app or of the command line (all commands except the internal `ipc`), every tracked session that is still open and whose last heartbeat is older than 2 minutes is closed with the time of that heartbeat (or its start time if no heartbeat exists) and marked "estimated end" (`"reason": "estimated"`). Both kinds count as play time; the table shows them as `≥ <duration>` with a legend, and the play time line says how many sessions have no recorded program end. Sessions from imported play logs are kept. Missing files and folders are shown as warnings before the launch.

## Play time view

- Computed in the core (`playstats.rs`, command `play_stats`) from `plays.jsonl`. The UI passes the UTC offsets of the local time zone with every clock change since 2000, so days are local days, also on days with 23 or 25 hours.
- 7 and 30 days end with today and are shown per day. 12 months are the current and the previous 11 calendar months, shown per month. All time is shown per day up to 31 days, per month up to 36 months, then per year.
- A session that crosses midnight is split between the days. If it crosses the start of the period, only the part inside counts; it still counts as one session.
- Sessions without a measured time (started through a store, still running, no end recorded) count as sessions without time, as in the library. Sessions with an estimated end or "launcher closed" count with their minimum time.
- Two games running at the same time both count, so a day can have more than 24 hours. Sessions dated after today are not counted.
- The 20 most played games are listed. Games that are no longer in the library are shown with their key and cannot be opened.
- There is no command line version of this view.

## Data

Stored in the app data folder (`%LOCALAPPDATA%\org.openecosystem.openlauncher` on Windows, `~/.local/share/org.openecosystem.openlauncher` on Linux; `OPENLAUNCHER_DATA` or `--data` override it):

- `library.json` (`"format": "openlauncher-library", "version": 1`): own entries, favourites, tags, confirmed commands, last computed sizes, extra store folders. Written to a temporary file and renamed. If the file is damaged, the app shows the error and does not overwrite it.
- `heartbeats/`: one small JSON file per running tracked session (last heartbeat time); removed when the session ends.
- `plays.jsonl`: one JSON record per line, `start` (session, game key, time, tracked, command) and `end` (session, time, exit code, optional `reason`: `launcher_closed` or `estimated`). Append-only; the first `end` of a session counts; unreadable lines are counted and shown in the status bar.

Export writes `openlauncher-library-<date>-<time>.json` (`"format": "openlauncher-export"`) into the chosen folder and never overwrites a file. Confirmed commands are not exported, so imported programs ask for confirmation again. Import refuses files over 32 MiB, other formats and newer versions, and lists every problem with its JSON path; plays are merged without duplicates.

## Command line

```
openlauncher list | stores | show <key> | add <name> <program> [--args …] [--cwd …] [--tag …] | remove <key>
openlauncher launch <key> [--yes] | size <key> | plays [<key>] | export --dir <folder> | import <file> [--commit]
```

`openlauncher launch` waits for the program and records the session like the app. `openlauncher plays` marks sessions without a recorded program end with "(until the launcher closed)" or "(estimated end: last heartbeat)".

## Verification

The test results below were last run on 2026-12-22, except the native GUI test and the MSVC and macOS cross-checks (2026-12-10, before the games added to Steam and the play time view) and the measurements (2026-12-09), in a cloud VM (Linux 6.18, 4 vCPU, rustc 1.97.0, Node 22.23, Playwright 1.63.0 with Chromium, WebKitGTK through tauri-driver under Xvfb). All test data is synthetic (invented games and IDs) and lives in temporary folders that are deleted afterwards (`KEEP=1` keeps them). No test starts a real store or opens a URL: the Rust tests use a fake spawner, and the browser and native tests only start `e2e/fake-game.mjs` (a Node script that writes a marker file and exits).

| Suite | Command | Result |
|---|---|---|
| Core unit tests | `cargo test -p openlauncher-core --lib` | 13 passed |
| Parser tests (synthetic fixture files for every store format, `crates/openlauncher-core/tests/fixtures`, see its README.txt) | `cargo test -p openlauncher-core --test parsers` | 6 passed |
| Detection with a fake home folder (Linux and Windows layouts with games, empty home on Linux, Windows and macOS, extra folders, store files unchanged) | `cargo test -p openlauncher-core --test detection` | 4 passed |
| Games added to Steam by the user: field spellings, hidden, damaged and old entries, several Steam users, size limit, store files unchanged | `cargo test -p openlauncher-core --test shortcuts` | 4 passed |
| Play time statistics: local midnight, period and month borders, clock changes, running, store and estimated sessions, empty log | `cargo test -p openlauncher-core --test playstats` | 10 passed |
| Service: launch command construction, confirmation, play log, heartbeats, end at launcher exit, recovery of open sessions, export/import (fake spawner, nothing is started) | `cargo test -p openlauncher-core --test service` | 13 passed |
| CLI integration | `cargo test -p openlauncher-cli` | 2 passed |
| Tauri commands with the Tauri mock runtime (not a GUI test), including the exit hook and the recovery at the next start | `cargo test -p openlauncher-app` | 3 passed |
| Frontend unit tests | `npm test` (vitest) | 14 passed |
| Browser end-to-end (Vite + Chromium, real CLI through the dev bridge) | `node e2e/ui.e2e.mjs` | 18 passed, 0 failed |
| Native GUI (built app, WebKitGTK, Xvfb) | `xvfb-run -a -s "-screen 0 1280x800x24" node e2e/native.e2e.mjs` | 5 passed, 0 failed (2026-12-10) |
| Lint | `cargo clippy --locked --workspace --all-targets -- -D warnings`, `cargo fmt --all --check`, `npm run typecheck` | clean |
| Cross-check | `cargo clippy --locked --target x86_64-pc-windows-msvc -p openlauncher-core -p openlauncher-cli --all-targets -- -D warnings` (same for `x86_64-apple-darwin`) | clean (2026-12-10) |
| Cross-check, GNU target | `cargo clippy --locked --target x86_64-pc-windows-gnu -p openlauncher-core -p openlauncher-cli --all-targets -- -D warnings` | clean |

The native test starts the debug app with a synthetic store folder, checks store detection, computes a folder size, adds an own entry, confirms and starts it (the program really runs and its play session is recorded) and exports the library.

### Measured

Debug build of the CLI, same VM, five runs each:

- Listing a synthetic Steam library with 2,000 `appmanifest_*.acf` files (scan plus output of 2,002 lines): 60–87 ms.
- Computing the size of a synthetic folder with 50,000 files in 1,000 folders (2.4 MiB): 63–74 ms.

No release build was measured.

## Not verified

- No run on Windows or macOS. The Windows and macOS paths are tested only as fake layouts on Linux; Windows and macOS are type-checked with clippy for the core and CLI. The Tauri crate was not type-checked for Windows here. The CI workflow runs the tests and the native test on Windows.
- The store file formats were written from public descriptions and checked only against synthetic fixtures, not against files from real installations. This applies especially to Heroic (`installed.json` layouts), Lutris and the Epic launch URL.
- `shortcuts.vdf` was tested only with synthetic files, and the 64-bit ID was not tried with a real Steam. Steam may also hide games only in its own collections, which are not read; such games are listed here.
- The store URL handlers (`steam://`, `com.epicgames.launcher://`, `heroic://`, `lutris:`) were never actually opened in tests.
- Shortcut handling (`.lnk`, `.url`, `.desktop`, `.app`) is tested only for the command that is built.
- Accessibility was not checked with a screen reader.
- The end record at launcher exit is tested with the Tauri mock runtime (`RunEvent::Exit` passed to the exit handler) and in the core with a fake spawner, not by closing a real window; the native test stops the app by killing it. Recovery at the next start is tested in the core, the CLI, the mock runtime and the browser test with synthetic play logs, not after a real crash or with a real game running for hours. Heartbeat file renames were not tested on Windows.

## Limitations

- Steam libraries on drives that are not listed in `libraryfolders.vdf` and Steam installed outside the default folders are only found if added as extra folders.
- A game added to Steam belongs to one Steam user. Steam is expected to start it only when that user is signed in; OpenLauncher does not check who is signed in.
- GOG Galaxy's database is not read; GOG games are found by their `goggame-*.info` files in the default folders and extra folders.
- Lutris names come from the file name (slug).
- Play time is only recorded for programs OpenLauncher started and waited for. If the app is closed while a game runs, the session ends at the time the app closed ("launcher closed"); if the launcher was killed or crashed, it ends at the last heartbeat at the next start ("estimated end", up to 30 s too early). In both cases the real play time can be longer; the table marks such sessions with `≥`. Launchers that start the real game and exit immediately give very short sessions.
- Size on disk adds up file lengths (no symlinks followed, no hard-link or sparse-file handling, no cluster rounding).

## Layout

- `crates/openlauncher-core`: VDF parsers (text and binary), store readers, launch commands, library, play log, play time statistics, size, export/import and the command dispatcher used by the CLI and the app.
- `crates/openlauncher-cli`: `openlauncher` command line, including the hidden `ipc` command used by the browser test bridge.
- `app/`: React UI (`src/`), Tauri shell (`src-tauri/`), browser and native tests (`e2e/`).

## Build and test

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
cargo check --target x86_64-pc-windows-msvc -p openlauncher-core -p openlauncher-cli
cd app && npm ci && npm run typecheck && npm test && npm run build
node e2e/ui.e2e.mjs                       # needs target/debug/openlauncher (or OPENLAUNCHER_BIN); SHOTS=<dir> saves screenshots
npx tauri build --debug --no-bundle
xvfb-run -a -s "-screen 0 1280x800x24" node e2e/native.e2e.mjs   # NATIVE_APP=<binary> optional
npm run tauri dev                          # desktop app, Vite port 5188
```

The browser test starts Vite on port 5208 with a dev-only bridge (`/__bridge/call`, active only when `OPENLAUNCHER_BRIDGE_DATA` is set) that runs `openlauncher ipc` for every call. The native test drives the app through WebDriver on port 4516 (native driver on 4517).

## Screenshots

`docs/screenshots/`, all with synthetic games and paths. Browser screenshots (Chromium, from `SHOTS=<dir> node e2e/ui.e2e.mjs`): `openlauncher-light-1280.png` (library, English), `openlauncher-de-light-1280.png` (German, Swiss formats), `openlauncher-stores-light-1280.png` (store detection), `openlauncher-confirm-light-1280.png` (confirmation before the first launch), `openlauncher-sessions-light-1280.png` (a session closed at the last heartbeat, "estimated end"), `openlauncher-playtime-de-dark-1280.png` (play time view, German, dark), `openlauncher-steam-own-light-1280.png` (a game added to Steam by the user), `openlauncher-dark-{1280,1920,2560,3440,3840}.png`. Native app screenshots from the native test on Linux: `openlauncher-native-linux-webdriver.png` and `openlauncher-native-linux-xvfb.png`.

The other screenshots are older and do not show the "Play time" entry in the navigation.

## CI verification

Last verified run before this section was written: [48395453464](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48395453464) on commit 4ddb047, conclusion success.

- Linux (ubuntu-latest): 32 Rust tests, 10 vitest tests, 15 browser end-to-end tests, 5 native GUI tests (tauri-driver, Xvfb)
- Windows (windows-latest runner): 32 Rust tests, 10 vitest tests, 5 native GUI tests (msedgedriver, WebView2); NSIS and MSI installers installed, started and uninstalled by the installer smoke test
- Rust counts include Tauri mock-runtime tests; those are not GUI tests.
- Windows was verified only on the GitHub runner (Windows Server, virtual hardware). Standard user: in full regression run [48407692138](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48407692138) a new local account in the Users group only installed the NSIS build per user (no administrator rights), the app ran for 20 s as that user with its WebView2 process, and the same user uninstalled it. Not verified: physical Windows 10/11 PCs, an interactive desktop session of a standard user, display scaling of 125-200 % (the runner display is 1024x768). See ecosystem/WINDOWS-MANUAL-TEST.md.
- Builds are unsigned development builds.
- These CI runs predate the session end records (launcher closed, estimated end), heartbeats, the games added to Steam and the play time view; the counts above are from that older state. The current local counts are in the table under Verification.

## Licence

Apache-2.0, see `LICENSE`.

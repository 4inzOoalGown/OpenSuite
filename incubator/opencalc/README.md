# OpenCalc (working name)

Electrical engineering calculations that show their working. You enter the given values, and OpenCalc shows them in a table, says what is being calculated, converts units, and lists each step with the formula, the formula with the values put in, and the result. Final results are rounded to a stated precision, and the assumptions are listed. One input can be varied over a range ("What if"), and variants of a calculation can be compared side by side. Calculations and comparisons can be saved in projects and exported as PDF. It is incubating inside OpenSuite and has not been released. It has a command line and a desktop app (Tauri 2 + React).

## Status and scope

**MVP. For checking and learning, not for design approval.** Every calculation is a general physical formula with reference examples (see `TESTS.md`). OpenCalc does **not** check compliance with NIN (SN 411000), EN/IEC standards or other regulations, and it is not certified. The app, the CLI and every PDF page show this fixed disclaimer:

> OpenCalc shows general physical calculations for checking and learning. It does not check compliance with NIN (SN 411000), EN/IEC standards or other regulations and is not certified. Cable sizing and protective device coordination are not part of this version. Results must be checked by a qualified person before they are used for design or installation.

**Not implemented:** cable sizing (current-carrying capacity, installation methods, grouping and ambient factors) and protective device coordination (tripping characteristics, selectivity, disconnection times). The catalogue and `opencalc list` show both under "Not available in this version". They cannot be opened, and no values are given for them. OpenCalc contains no tables or limits from NIN or other standards, such as permitted voltage drop, minimum cross-sections or disconnection times.

## Calculations

| Group | Calculation | Modes / formula |
|---|---|---|
| Basics | Ohm's law | I = U/R, U = R·I, R = U/I |
| | Electrical power | P = U·I, P = I²·R, P = U²/R |
| | Series and parallel resistors | R = ΣRᵢ; 1/R = Σ1/Rᵢ (2 to 20 values) |
| | Frequency and period | T = 1/f, f = 1/T, ω = 2πf |
| AC circuits | Single-phase AC power | from U, I, cos φ: S, P, Q, φ; or I from P, U, cos φ |
| | Three-phase AC power | S = √3·U·I, P = S·cos φ, Q = S·sin φ; or I from P; phase voltage and current for star (U/√3, I) or delta (U, I/√3) |
| | Impedance | Z = √(R² + X²), φ = atan2(X, R), cos φ (X may be negative = capacitive) |
| | Capacitive and inductive reactance | X_C = 1/(2πfC), X_L = 2πfL |
| | Power factor correction | Q_C = P·(tan φ₁ − tan φ₂) in kvar and the capacitance per capacitor for delta (Q_C/(3ωU²)), star (Q_C/(ωU²) with U the line voltage) or single-phase (Q_C/(ωU²)) |
| | Transformer ratio | ü = N₁/N₂, U₂ = U₁/ü or N₂ = N₁·U₂/U₁, I₁ = I₂/ü, S = U₂·I₂ (ideal transformer) |
| | Motor current | P₁ = P₂/η, I = P₁/(√3·U·cos φ) three-phase or P₁/(U·cos φ) single-phase, losses and S; no starting current |
| Installation | Conductor resistance | R₂₀ = ρ·ℓ/A, R_θ = R₂₀·(1 + α(θ − 20 °C)); copper, aluminium or own ρ and α; −50 to 200 °C |
| | Voltage drop | ΔU = k·ℓ·I·(R′·cos φ + X′·sin φ), k = 2 single-phase, √3 three-phase; in V and in % of U_n |
| | Short-circuit current (simplified) | I_k = U₀/Z_s (fault loop) or I_k3 = c·U_n/(√3·Z_k); the voltage factor c is an input with no default |
| Electronics | Resistor colour code | 4, 5 or 6 bands to R, tolerance limits and temperature coefficient; or R to the nearest E6, E12, E24, E48 or E96 value, the deviation and the bands |
| | LED series resistor | U_R = U_S − n·U_F, R = U_R/I_F, next higher E-series value, real current and power |
| | Voltage divider | U₂₀ = U·R₂/(R₁ + R₂); with load R₂ ∥ R_L, the deviation from no load, current and power |
| Energy and cost | Energy consumption | E = P·t in kWh |
| | Electricity cost | K = E·tariff in CHF (Rp./kWh, CHF/kWh) or EUR (ct/kWh, EUR/kWh) |
| | Standby cost per year | E = P·t_d·d, K = E·tariff |
| | Battery runtime and capacity | t = E_N·k·η/P from Ah and V or from Wh; or the capacity needed for a runtime. Usable share and efficiency are inputs |
| | Charging an electric car | E = C·(s₂ − s₁)/(1 − losses), t = E/P, cost; constant power, no taper near full charge |
| | Solar yield and payback | E = P·specific yield; with own use, tariffs, cost and running cost: benefit per year and simple payback time. The specific yield is an input, OpenCalc does not estimate it |

Material constants are reference values (ρ at 20 °C: Cu 0.017241, Al 0.028264 Ω·mm²/m; α: Cu 0.00393, Al 0.00403 1/K, after IEC 60028 / IEC 60889); the assumptions say that manufacturer data takes precedence. The short-circuit calculation states that it is a simplified estimate, not a calculation to IEC 60909. Each calculation lists its own assumptions (for example RMS values, sinusoidal quantities, symmetrical load, small voltage drops, ℓ is the one-way length).

## How a result is built

The core (`crates/opencalc-core`) returns a structured outcome for each calculation, and the UI, CLI and PDF only display it:

- `given`: symbol, quantity, value with unit; `wanted`: the required quantities.
- `conversions`: each input entered in another unit, for example `R = 4.7 kΩ = 4,700 Ω`.
- `steps`: label, formula, formula with values, and result with unit. The texts come from templates in `src/text.rs` (English and German), so they are not written in the UI.
- `results`: value in a suitable SI prefix (mA, kW, kvar, µF, kA…), `=` or `≈`, and the precision used.
- `assumptions`, `errors` (per field and per list item), the precision note and the disclaimer.

**Units.** Each input has a quantity with its allowed units and prefixes (V, mV, kV; Ω, mΩ, kΩ, MΩ; µF, nF; mm²; Ω/km; Rp./kWh; …). Aliases such as `kOhm`, `uF`, `mm2` and `kVAr` are accepted. A unit of another quantity (for example `A` for a voltage) is refused with the list of allowed units.

**Numbers.** Calculations use 64-bit floating point. Final results are rounded half-up to 4 significant digits by default (2 to 8 in the settings; money to 0.01). Values in the steps show up to 6 significant digits. Very small or very large values use powers of ten. German uses the de-CH format (`1’234.56`, `03.12.2026`), English uses en-GB (`1,234.56`, `03/12/2026`). German input also accepts a decimal comma. Zero or negative values are refused wherever the quantity must be positive, and so are cos φ outside (0, 1] and temperatures outside −50 to 200 °C.

## What if

The "What if" tab varies one number of the current calculation (or one value of a list) over a range with 2 to 201 points. The other inputs stay as entered. An empty range is chosen automatically around the current value. The result is a chart of one output and a table of all outputs. The current value is added as its own row and marked in both; if it lies outside the range, a note says so. Points the calculation refuses are gaps in the chart, and the table gives the reason. Every point goes through the same evaluation as a single calculation.

"Export CSV" writes the table with full precision (up to 12 significant digits), a decimal point, UTF-8 with BOM, and `;` in German or `,` in English as separator. It never replaces a file: if the name exists, the file stays as it is and a new name is suggested.

## Compare

The "Compare" tab shows 2 to 6 variants of one calculation side by side. The first variant is the reference. Inputs that differ from it are marked, compared by value (230 V equals 0.23 kV). Results show the difference and the change in percent; amounts in different currencies get no difference. A variant with invalid inputs shows the reason and does not affect the others. A comparison can be saved in the project with a name and notes, reopened, changed, saved as new and deleted. It is part of the project PDF and can be exported alone.

## Projects and PDF

A project is one JSON file `<data>/projects/<id>.json` with a name, notes and named calculations (calculation, mode, inputs with units, notes, created and modified times). Writes are atomic: the data goes to a new temporary file, which is fsynced and renamed over the old file, and then the folder is fsynced on Unix. Damaged files are listed as unreadable and do not stop the app. IDs are checked, so paths cannot leave the folder. Projects without comparisons are written in format 1 as before. A project with comparisons is written in format 2; older versions of OpenCalc then list it as unreadable instead of dropping the comparisons. Projects can be created, renamed, duplicated and deleted. Calculations can be saved, saved as new, reopened, duplicated and deleted.

The PDF export (`printpdf` 0.13, with DejaVu Sans embedded and subset) writes either a whole project, as a cover page with the list of contents and then one section per calculation, a single calculation or a single comparison. Comparisons are printed three variants per table, with the reference repeated. Each section has the given values, the required quantities, conversions, all steps, results with precision, assumptions and notes. Every page has the header, the disclaimer and "Page n of m". When a calculation (or the list of contents) continues on a new page, that page starts with its heading followed by "(continued)" / "(Fortsetzung)". The PDF can be in English or German. The file is written atomically, and an existing file is replaced only after confirmation. Tests extract the text again with `lopdf` and check the values.

Data folder: the app's local data folder (`OPENCALC_DATA` overrides it); PDFs go to the Documents folder by default (`OPENCALC_EXPORT_DIR` overrides it).

## Desktop app

The window has a toolbar, a grouped and searchable catalogue on the left, the input form, the result with the tabs Steps, What if and Compare, a project panel with saved calculations and notes, and a status bar. Panes can be resized, and the project panel can be hidden. The app has English and German, light and dark themes, and context menus on saved calculations. Shortcuts: Ctrl+K or `/` search, Alt+↑/↓ previous or next calculation, Ctrl+S save (the comparison when its tab is open), Ctrl+Shift+S save as new, Ctrl+D duplicate, Ctrl+E export PDF, Ctrl+Shift+E example values, Ctrl+Alt+N new project, Ctrl+Shift+B project panel, Ctrl+, settings, F1 shortcut list.

## Command line

```bash
opencalc list
opencalc calc ohm U=230V R=4.7kOhm
opencalc --lang de calc vdrop system=three l=50m I=20A Rp=1.83 Xp=0.08 cosphi=0,9 Un=400V
opencalc calc resistors --mode parallel R=100 R=220 R=330 --json
opencalc project new "Workshop"
opencalc project add <project-id> ohm --name "Heater" U=230V R=4.7kOhm
opencalc project export <project-id> --out workshop.pdf [--entry <id>] [--force]
```

Invalid input exits with code 2 and prints the field messages. `opencalc ipc <cmd> <json>` (hidden) runs one service command and is used by the browser test bridge.

## Verification

### What if, Compare and nine more calculations (2026-12-22)

Linux cloud VM, 4 vCPU, local runs, CI not yet re-run:

| Kind | Command | Result |
|---|---|---|
| Rust | `cargo test --locked --workspace` | 94 passed: core unit 20, `everyday.rs` 12, `study.rs` 12, `reference.rs` 27, `projects.rs` 12, `concurrent_update.rs` 1, CLI 6, Tauri mock runtime 4 |
| Lint and format | `cargo clippy --locked --workspace --all-targets -- -D warnings`, `cargo fmt --all --check` | no warnings, clean |
| Old results | the CLI before and after the change, all 14 old calculations in every mode, English and German | 48 outcomes identical |
| Old project files | a project written by the CLI before the change (`tests/data/`) | opens, is saved with the same content, exports to PDF |
| Frontend unit | `npx tsc --noEmit`, `npx vitest run` | passed; 23 tests |
| Browser e2e | `node e2e/ui.e2e.mjs` | 35 passed, 0 failed, also with a different font set |
| WebAssembly | core built for `wasm32-wasip1` and called in Node: catalogue, project, What if, Compare, CSV, PDF | worked; not run in a browser or on a phone |

### Earlier runs

Results on 2026-12-09 (cloud VM, Linux 6.18, 4 vCPU Intel Xeon 2.30 GHz, rustc 1.97.0, Node 22.23.5, Playwright 1.63.0, `CARGO_TARGET_DIR=/home/user/cargo-target-new`). Re-run on 2026-12-10 after the PDF continuation headings (same kind of VM and target dir); the counts below are from the re-run, except the Windows type check, which was not repeated (the change has no platform-specific code):

| Kind | Command | Result |
|---|---|---|
| Unit (core) | `cargo test --workspace` | 17 passed (units, number formatting, text keys and glyph coverage, PDF markup, dates) |
| Reference examples | same | 27 passed (`tests/reference.rs`, table in `TESTS.md`) |
| Integration: projects and PDF | same | 12 passed (`tests/projects.rs`: store, atomic write, damaged files, ID checks, dispatch, PDF text extracted with lopdf, overwrite refusal, page breaks, continuation headings: a project with two long calculations in English and German and one single-calculation export, text extracted per page with lopdf; every page after the first page of a calculation must start with "<name> (continued)" / "(Fortsetzung)", first pages must not, and every page has the disclaimer) |
| CLI | same | 6 passed (`crates/opencalc-cli/tests/cli.rs`) |
| Tauri commands on the mock runtime (not a GUI test) | same | 3 passed (`app/src-tauri/tests/commands.rs`) |
| Lint and format | `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check` | no warnings, clean |
| Windows (2026-12-09 only) | `cargo check --target x86_64-pc-windows-msvc -p opencalc-core -p opencalc-cli`, and `-p opencalc-app` | passed (type check only, not run) |
| Frontend unit | `npm run typecheck`, `npm test` (vitest), `npm run build` | passed; 16 vitest tests |
| Browser e2e (Chromium, through the CLI bridge) | `node e2e/ui.e2e.mjs` | 27 passed, 0 failed |
| Native GUI (WebKitGTK through tauri-driver, Xvfb) | `npx tauri build --debug --no-bundle`, then `xvfb-run -a -s "-screen 0 1280x800x24" node e2e/native.e2e.mjs` | 6 passed, 0 failed |

The browser test covers the catalogue and search, example values with every section, unit changes, rejected zero, negative and malformed values, modes, list values, three-phase values, saving into a new project (with the JSON file checked on disk), unsaved-change state and the discard guard, reopening, duplicating (context menu and Ctrl+D), deleting, PDF export of a project and of one calculation (text checked with `pdftotext` when it is installed), the overwrite confirmation, shortcuts, reload, project notes, rename and duplicate, German formatting and decimal comma, the dark theme, and no overflow at 1280×720, 1920×1080, 2560×1440, 3440×1440 and 3840×2160. It also checks that there are no console errors. The native test runs the debug app with Tauri IPC and covers the calculation, rejection, saving to `OPENCALC_DATA`, PDF export to `OPENCALC_EXPORT_DIR`, German and the dark theme.

### Measured

Debug build of the CLI, same VM, 2026-12-09, before the continuation headings (page counts and sizes may be slightly higher now; not re-measured):

| What | Result |
|---|---|
| `opencalc calc vdrop …` (one three-phase voltage drop, process start to exit) | 4.3 to 4.8 ms (3 runs) |
| `opencalc project export` of a project with 30 calculations (6 kinds × 5) | 46 pages, 189,980 bytes, 0.27 to 0.35 s (3 runs) |
| PDF of 3 calculations (German) | 5 pages, 47,171 bytes |
| Frontend production bundle | JS 270.82 kB (83.29 kB gzip), CSS 27.49 kB (6.04 kB gzip) |

Release builds, Windows, macOS and slower machines were not measured.

## Not verified

- The native GUI test was not run after What if and Compare were added, and the native file dialog for CSV (`pick_csv`) is not covered by any test.
- OpenCalc is not yet part of the web build: `web/src/bin` has no entry for it and `apps/apps.json` does not list it as a web app.
- Windows and macOS: not run. The core, CLI and app crate were only type-checked for Windows. `native.e2e.mjs` is written to run there, but it has not been run on Windows.
- The native file dialog for "Browse…" (`pick_pdf`) was not exercised by any test. The tests type the path.
- The text of the browser-exported PDF is checked only when `pdftotext` is installed. The Rust integration and mock runtime tests always check the text.
- No independent review of the formulas by a qualified electrician or engineer. The reference values were worked out by hand from the same formulas.
- Screenshots at sizes other than 1280×720 were taken by resizing one browser window, so pane widths are the ones chosen at 1280 px.

## Limitations

- What if varies one input at a time, always in equal steps, and the chart shows one output. The settings of a What if run are not saved.
- The colour code covers the common bands; rare tolerance colours are left out.
- A value saved with a decimal comma (entered in German) is refused when the project is exported in English.
- No standards data (NIN, IEC 60364, IEC 60909 factors, cable tables). The voltage factor c and all material and line constants are inputs or reference values.
- Voltage drop is the usual approximation for small drops. The short-circuit current ignores source impedance unless it is included in Z_s or Z_k, motor contribution and DC components.
- The continuation heading repeats the calculation name only, not the section (for example "Steps") that continues. Table rows are not split across pages.
- Only English and German.

## Layout

| Path | |
|---|---|
| `crates/opencalc-core` | `units` (quantities, prefixes, conversion), `num` (rounding, formatting, parsing), `calc` (definitions, evaluation, outcome), `calcs` (the 23 calculations), `eseries` (E6 to E96), `study` (What if, CSV, Compare), `text` (EN/DE texts), `project` (store, atomic write), `pdf` (layout and export), `service` with `dispatch` |
| `crates/opencalc-cli` | `opencalc` binary |
| `app/` | Tauri 2 + React 19 + Vite with OpenUI (`incubator/openui`) |
| `TESTS.md` | reference examples and edge cases |

## Build and test

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
cargo check --target x86_64-pc-windows-msvc -p opencalc-core -p opencalc-cli
cd app && npm ci && npm run typecheck && npm test && npm run build
node e2e/ui.e2e.mjs            # needs target/debug/opencalc (OPENCALC_BIN overrides); SHOTS=<dir> saves screenshots
npx tauri build --debug --no-bundle
xvfb-run -a -s "-screen 0 1280x800x24" node e2e/native.e2e.mjs   # NATIVE_APP=<binary> optional
npm run tauri dev              # desktop app, Vite port 5184
```

The browser test starts Vite on port 5204 with a dev-only bridge (`/__bridge/<cmd>`, active only when `OPENCALC_BRIDGE_DATA` is set) that runs `opencalc ipc` for every call. The native test uses tauri-driver on port 4508. All tests use synthetic data in temporary folders and delete it afterwards (`KEEP=1` keeps it).

## Screenshots

These are browser screenshots (Chromium, through the CLI bridge, synthetic data) in `docs/screenshots/`:

- `opencalc-light-1280.png`: English, light, 1280×720.
- `opencalc-dark-{1280,1920,2560,3440,3840}.png`: German, dark, at 1280×720, 1920×1080, 2560×1440, 3440×1440 and 3840×2160.

These come from the native app on Linux (WebKitGTK, Xvfb):

- `opencalc-native-linux-webdriver.png`: WebDriver screenshot.
- `opencalc-native-linux-xvfb.png`: screen grab.

## CI verification

Last verified run before this section was written: [48395454180](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48395454180) on commit 4ddb047, conclusion success.

- (CI run before the continuation headings; local re-run after it: 65 Rust, 16 vitest, 27 browser e2e, 6 native GUI; CI not yet re-run.)
- Linux (ubuntu-latest): 64 Rust tests, 16 vitest tests, 27 browser end-to-end tests, 6 native GUI tests (tauri-driver, Xvfb)
- Windows (windows-latest runner): 64 Rust tests, 16 vitest tests, 6 native GUI tests (msedgedriver, WebView2); NSIS and MSI installers installed, started and uninstalled by the installer smoke test
- Rust counts include Tauri mock-runtime tests; those are not GUI tests.
- Windows was verified only on the GitHub runner (Windows Server, virtual hardware). Standard user: in full regression run [48407692138](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48407692138) a new local account in the Users group only installed the NSIS build per user (no administrator rights), the app ran for 20 s as that user with its WebView2 process, and the same user uninstalled it. Not verified: physical Windows 10/11 PCs, an interactive desktop session of a standard user, display scaling of 125-200 % (the runner display is 1024x768). See ecosystem/WINDOWS-MANUAL-TEST.md.
- Builds are unsigned development builds.

## Licence

Apache-2.0, see `LICENSE`. DejaVu fonts: see `crates/opencalc-core/fonts/LICENSE-DejaVu.txt`.

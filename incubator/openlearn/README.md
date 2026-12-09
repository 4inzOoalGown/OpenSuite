# OpenLearn (working name)

A learning and exam trainer for the desktop: a question bank organised by subjects and topics, spaced repetition practice, and timed exams graded on the Swiss 1–6 scale. All data stays in a local SQLite database. OpenLearn never contacts an AI service or any other online service.

Incubating inside OpenSuite; not released. Command line plus a desktop app (Tauri 2 + React 19 + OpenUI).

## Status

**MVP.** The core, the CLI and the desktop app are implemented and tested on Linux (unit and integration tests, Tauri mock-runtime tests, a browser end-to-end test through the dev bridge, and a native GUI test with WebDriver under Xvfb). It has not run on Windows or macOS yet; the CI workflow runs the native test on Windows, but that run has not been checked from this session.

## What it does

- **Question bank** in SQLite (`openlearn.sqlite` in the app data folder), organised as subjects → topics → questions. Subjects and topics can be created, renamed and deleted from the tree (context menu). Each topic has an exam weight (0 to 100).
- **Question types:** single choice, multiple choice (all-or-nothing), true/false, numeric (value, tolerance, unit) and short text (exact match or normalised match). Every question has an explanation, a source and points (more than 0, at most 1000).
- **Origin of every question:**
  - *Authored by user*: created in the app.
  - *Imported (label)*: from a file; the label defaults to the file name.
  - *AI-generated (model, date)*: imported with origin `ai`; the model and a valid `YYYY-MM-DD` date are required.
- **AI content is always marked**:
  - Question bank: rows have a purple edge and a badge, the details pane shows a notice naming the model and date, and the status bar counts AI-generated questions.
  - Practice: badge and notice on the card.
  - Exam: a dot in the question navigation, a badge and notice on the card.
  - Results: a line such as "23 of 25 questions are AI-generated", a badge on each item and the history column "AI".
  - The question bank, practice, exams and export can all filter by origin ("Only AI-generated", "Without AI-generated", …).
  - Editing a question keeps its origin; an export keeps it too.
- **Import / export** of JSON and CSV. The file is checked row by row first; the dialog lists every row with status (valid, error, duplicate), errors and warnings. Nothing is written until the user confirms. If some rows have errors, the import stays blocked until "Skip the n rows with errors" is ticked. The import is one transaction.
- **Practice** with the Leitner system (below): due questions plus a configurable number of new ones per session, immediate feedback with explanation and source, and the box move shown ("Box 2 → 3, due again on …").
- **Exam mode:**
  - 25 questions by default (1–200), drawn at random with per-topic weights. Weight 0 leaves a topic out.
  - Optional time limit (1–600 minutes). No feedback until the exam is submitted.
  - A snapshot of every question is stored with the exam, so later edits do not change past results.
  - The grade and its formula are shown with the result.
- **History and statistics:**
  - Exam history: every answer of every exam.
  - Per-topic statistics: questions, AI count, new, due, Leitner boxes 1–5, practice and exam accuracy.
  - A weak-topic list.
- **Example set:** 34 questions in two subjects ("Example: Electrical basics", "Example: General knowledge"). The set was written for OpenLearn and is labelled as *authored for the example set, not official exam material*. It was written by an AI model (Claude), so every question in it is marked **AI-generated** (model "Claude Opus 5.5", date 2026-12-09). Check it against a reliable source before relying on it.
- **Desktop UI:**
  - Menubar, toolbar, left navigation with the subject/topic tree, and dense tables (28 px rows, 13 px text) with sorting and keyboard navigation.
  - Resizable panes, a details pane, a status bar and context menus.
  - Shortcuts: Ctrl+1…5 views, Ctrl+N new question, Ctrl+I import, Ctrl+E export, Ctrl+F search, Ctrl+, settings, F1 about, Alt+←/→ in exams.
  - Light and dark themes; German (de-CH formats such as `1’234.5` and `09.12.2026`) and English (en-GB).

## What it does not do

- No AI generation and no network access of any kind. AI-generated content only enters through import with the origin `ai`.
- No partial credit: a question gives its points only if it is fully correct (all correct choices and no wrong one for multiple choice).
- Choices are shown in the stored order; they are not shuffled.
- Answers of an exam that is still open are kept in the window only. If the app is closed, the exam stays in the history as "Not submitted" and can be resumed, but the answers given so far are lost.
- No accounts, no sync, no multi-user use, no images or formulas in questions.

## Spaced repetition: Leitner system

The Leitner system is described by Sebastian Leitner in *So lernt man lernen* (Herder, 1972). OpenLearn uses 5 boxes with fixed intervals:

| Box | 1 | 2 | 3 | 4 | 5 |
|---|---|---|---|---|---|
| Due again after | 1 day | 2 days | 4 days | 8 days | 16 days |

- A new question answered correctly goes to box 2; answered wrongly, to box 1.
- A correct answer moves a question one box up (box 5 stays box 5). A wrong or empty answer sends it back to box 1; for a question that was already in a box this counts as a lapse.
- `due = answer day + interval of the new box`. Days are calendar days in the user's local time zone (the app passes today's date).
- The practice queue holds the due questions (lowest box first, then earliest due date; at most 50 per session) plus up to *n* new questions (setting "New questions per session", default 10). Every answer is logged, so statistics count practice answers per topic.
- Implementation: `crates/openlearn-core/src/schedule.rs`; tests in the same file and in `crates/openlearn-core/tests/core.rs`.

## Grading (Swiss scale)

```
grade = 1 + 5 × points / max points
```

- The result is rounded to the nearest step: 0.5 by default, or 0.25 or 0.1 (setting, also per exam). Halves round up, so 4.25 becomes 4.5 with step 0.5.
- The grade is clamped to 1–6. 4.0 or higher is a pass.
- The result shows the formula with the numbers, for example `Grade = 1 + 5 × 17 / 25 = 4.40 → 4.5`. The CLI prints `grade = 1 + 5 × 17 / 25 = 4.400 → rounded to the nearest 0.5 = 4.5`.
- Rounding is done on the step count with a tolerance of 1e-9, so values such as 4.75 are not lost to floating point error. Edge cases (0 points, full points, exactly halfway, just below halfway, invalid steps, points above the maximum) are covered by tests in `grade.rs` and `tests/core.rs`.

## Exam draw

The number of questions per topic is allocated in proportion to the weights with the largest-remainder method. Ties are broken by the larger remainder, then the larger weight, then the lower topic id. If a topic has fewer questions than its share, the shortfall is moved to the other topics until the count is reached or no questions are left; the setup table shows available and drawn per topic before the start. Questions within a topic and the final order are shuffled with a seeded random generator (`rand` `StdRng`); the seed is stored with the exam.

An exam submitted more than 30 seconds after its time limit is marked "Submitted after the time limit". In the app, an exam is submitted automatically when the time runs out.

## Weak topics

A topic is weak when fewer than 70% of its answers (practice and exams together) are correct, counted once it has at least 5 answers.

## Import format

### JSON

```json
{ "format": "openlearn-questions", "version": 1, "questions": [
  { "subject": "Physics", "topic": "Ohm's law", "type": "numeric", "prompt": "12 V across 6 Ω: current?",
    "value": 2, "tolerance": 0.01, "unit": "A", "points": 2, "explanation": "I = U / R", "source": "Script p. 4",
    "origin": { "kind": "ai", "model": "Model name", "date": "2026-11-30" } }
] }
```

A plain list of questions is accepted too. Fields per type:

- `single`: `choices` (2–10), `correct` (1-based number).
- `multiple`: `choices`, `correct` (list of 1-based numbers).
- `true_false`: `correct` (`true` or `false`).
- `numeric`: `value`, `tolerance` (0 or more), `unit`.
- `text`: `accepted` (list), `match` (`exact` or `normalised`).

`origin` is `{"kind":"user"}`, `{"kind":"imported","source":"…"}` or `{"kind":"ai","model":"…","date":"YYYY-MM-DD"}`. Questions without an origin, or with origin `user`, are recorded as *Imported (label)*.

### CSV

Columns: `subject, topic, type, prompt, choices, correct, value, tolerance, unit, accepted, match, explanation, source, points, origin, origin_source, ai_model, ai_date`. Only `subject, topic, type, prompt` are always needed.

- The delimiter is `,`, or `;` when the header contains `;` and no `,`.
- Lists (`choices`, `accepted`, `correct` for multiple choice) are separated by `|`; a literal `|` is written `\|` and a backslash `\\`.
- `correct` is 1-based.
- Numbers may use `'`, `’` or spaces as thousands separators. A comma is read as the decimal point if the number has no `.`, so `1,5` is 1.5 and `1,234` is 1.234.
- A UTF-8 BOM is ignored. At most 20 000 rows per file.
- On export, cells that start with `=`, `+`, `-` or `@` are prefixed with `'` so that spreadsheets do not run them as formulas; the import removes that prefix again.

Duplicates (same subject, topic and normalised question text, in the bank or earlier in the file) are skipped with a warning. Unknown columns are reported as warnings.

## Text matching

- **Exact:** the trimmed answer must equal one accepted answer.
- **Normalised:**
  - Unicode NFKD, with accents removed (`unicode-normalization`).
  - Lower case; punctuation turned into spaces; repeated spaces collapsed.
  - So `Zurich` matches `Zürich`.

Numeric answers accept the same number formats as the CSV import and may include the unit (`2 A`).

## Build and run

Requirements: Rust (stable), Node.js 22+, and on Linux the Tauri system packages (WebKitGTK 4.1).

```sh
cargo build -j 2                                  # core + CLI
cargo run -q -p openlearn-cli -- --help
cargo run -q -p openlearn-cli -- example          # load the example set (data folder: --data or OPENLEARN_DATA)
cargo run -q -p openlearn-cli -- import file.csv  # check only
cargo run -q -p openlearn-cli -- import file.csv --yes [--accept-partial]
cargo run -q -p openlearn-cli -- grade 17 25 --step 0.5

cd app && npm ci
npm run dev                                       # browser UI on http://localhost:5185 (needs the Tauri shell for data)
npx tauri dev                                     # desktop app
npx tauri build --debug --no-bundle               # debug binary
```

## Tests

```sh
cargo test -j 2 --workspace                       # core unit + integration, CLI, Tauri mock runtime
cargo clippy -j 2 --workspace --all-targets -- -D warnings
cargo fmt --all --check
cd app
npm test                                          # vitest
npm run typecheck
OPENLEARN_BIN=<target>/debug/openlearn SHOTS=../docs/screenshots node e2e/ui.e2e.mjs
NATIVE_APP=<target>/debug/openlearn-app SHOTS=../docs/screenshots xvfb-run -a -s "-screen 0 1280x800x24" node e2e/native.e2e.mjs
```

- `e2e/ui.e2e.mjs` starts Vite on port 5205 with a dev bridge (`/__bridge/run`). The bridge runs the real CLI (`openlearn ipc <cmd> -`) against a temporary data folder, and Playwright Chromium drives the UI.
- `e2e/native.e2e.mjs` starts the built app through `tauri-driver` (port 4510; on Windows msedgedriver) and drives the real window through Tauri IPC.

### Results (measured 2026-12-09, Linux x86_64, 4 vCPU Intel Xeon 2.3 GHz, 15 GiB RAM, rustc 1.97.0, debug builds)

| Suite | Kind | Result |
|---|---|---|
| `openlearn-core` unit tests | Rust unit | 9 passed |
| `openlearn-core` `tests/core.rs` | Rust integration | 11 passed |
| `openlearn-cli` `tests/cli.rs` | CLI integration | 2 passed |
| `app/src-tauri/tests/commands.rs` | Tauri **mock runtime** (not a GUI test) | 2 passed |
| `npm test` | vitest | 15 passed (2 files) |
| `e2e/ui.e2e.mjs` | browser e2e (Chromium, dev bridge) | 17 passed |
| `e2e/native.e2e.mjs` | native GUI (tauri-driver + WebKitWebDriver, Xvfb) | 4 passed |
| clippy `-D warnings`, `cargo fmt --check`, `tsc --noEmit` | lint | clean |

Timings with 10 000 synthetic questions (20 topics) and the debug CLI, wall clock of one run:

| Operation | Time |
|---|---|
| Check a 10 000-row CSV (`import` without `--yes`) | 0.53 s |
| Import it (`import --yes`) | 1.39 s |
| Database size afterwards | 1.6 MB |
| Draw and start a 25-question exam (`ipc exam_start`) | 0.13–0.14 s (3 runs) |
| Practice queue (`ipc practice_queue`) | 0.29 s |
| List all questions as JSON (`ipc questions`) | 0.45 s |
| Statistics (`stats`) | 0.02 s |
| Export CSV | 0.11 s |

These include process start-up. Release builds were not measured.

## Screenshots

`docs/screenshots/` (browser screenshots taken by `e2e/ui.e2e.mjs` through the dev bridge, except the two native ones):

- `openlearn-light-1280.png`: browser, light, 1280×720, exam result.
- `openlearn-dark-1280.png`, `-1920.png`, `-2560.png`, `-3440.png`, `-3840.png`: browser, dark, German, question bank at 1280×720, 1920×1080, 2560×1440, 3440×1440 and 3840×2160.
- `openlearn-settings-de.png`: browser, settings dialog in German.
- `openlearn-native-linux-webdriver.png`: native window on Linux (WebKitGTK), WebDriver screenshot.
- `openlearn-native-linux-xvfb.png`: the same window grabbed from the Xvfb screen.

## Limitations and known issues

- Not run on Windows or macOS from this session. `cargo check --target x86_64-pc-windows-msvc` could not run here because the bundled SQLite needs the MSVC tools (`lib.exe`).
- Error messages from the core are in English. The German UI translates them with a table of patterns (`app/src/model.ts`); a message without a pattern is shown in English.
- Without `--data` / `OPENLEARN_DATA`, the CLI uses `%LOCALAPPDATA%\OpenLearn`, `$XDG_DATA_HOME/OpenLearn` or `~/.local/share/OpenLearn`. The desktop app uses its Tauri app data folder (`org.openecosystem.openlearn`), so by default the CLI and the app do not share a database; set `OPENLEARN_DATA` for both to share one.
- Statistics and practice use the calendar day of the computer's local time zone. Changing the time zone can make questions due a day earlier or later.
- The browser build needs the Tauri shell or the test bridge; it has no storage of its own.
- In the browser test setup, "Save as" for exports is not available (desktop only).
- The example set is small and written by an AI model; it is a demonstration, not study material.

## CI verification

Last verified run before this section was written: [48395453253](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48395453253) on commit 4ddb047, conclusion success.

- Linux (ubuntu-latest): 24 Rust tests, 15 vitest tests, 17 browser end-to-end tests, 4 native GUI tests (tauri-driver, Xvfb)
- Windows (windows-latest runner): 24 Rust tests, 15 vitest tests, 4 native GUI tests (msedgedriver, WebView2); NSIS and MSI installers installed, started and uninstalled by the installer smoke test
- Rust counts include Tauri mock-runtime tests; those are not GUI tests.
- Windows was verified only on the GitHub runner (Windows Server, virtual hardware). Standard user: in full regression run [48407692138](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48407692138) a new local account in the Users group only installed the NSIS build per user (no administrator rights), the app ran for 20 s as that user with its WebView2 process, and the same user uninstalled it. Not verified: physical Windows 10/11 PCs, an interactive desktop session of a standard user, display scaling of 125-200 % (the runner display is 1024x768). See ecosystem/WINDOWS-MANUAL-TEST.md.
- Builds are unsigned development builds.

## Licence

Apache-2.0, see `LICENSE`.

# OpenLearn (working name)

A learning and exam trainer for the desktop: a question bank organised by subjects and topics, spaced repetition practice, and timed exams graded on the Swiss 1–6 scale. All data stays in a local SQLite database. OpenLearn never contacts an AI service or any other online service.

Incubating inside OpenSuite; not released. Command line plus a desktop app (Tauri 2 + React 19 + OpenUI).

## Status

**MVP, second iteration.** The core, the CLI and the desktop app are implemented and tested on Linux (unit and integration tests, kill tests against a real backend process, Tauri mock-runtime tests, a browser end-to-end test through the dev bridge, and a native GUI test with WebDriver under Xvfb). The second iteration adds persistent exam sessions (autosave, resume after a crash, idempotent submit), FSRS scheduling, images, formulas, PDF material with source references, mistake repetition, topic selection and score factors for exams, and more statistics. It has not run on Windows or macOS from this session; the CI workflow runs the native test on Windows, but no run with these changes has been checked.

## What it does

- **Question bank** in SQLite (`openlearn.sqlite` in the app data folder), organised as subjects → topics → questions. Subjects and topics can be created, renamed and deleted from the tree (context menu). Each topic has an exam weight (0 to 100) and a score factor (0.1 to 10, default 1).
- **Images and formulas in questions:** up to 4 images per question (PNG, JPEG, GIF or WebP, at most 5 MB each) and KaTeX formulas, `$…$` inline and `$$…$$` as a block, in question text, choices and explanations. Both are shown in the question bank, in practice and in exams and results (see below).
- **PDF material:** a PDF is imported page by page as text. A question created from a selected passage keeps a source reference (document title, SHA-256 of the file, page, the passage), which is shown with the question everywhere.
- **Question types:** single choice, multiple choice (all-or-nothing, or partial points as an exam option), true/false, numeric (value, tolerance, unit) and short text (exact match or normalised match). Every question has an explanation, a source and points (more than 0, at most 1000).
- **Shuffled choices:** single and multiple choice show their choices in a random order in practice and in exams (setting "Shuffle choices", on by default). A question whose choices refer to their position ("all of the above", "A and B") can be set to "Keep the order of the choices" in the editor. True/false is never shuffled.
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
- **Practice** with FSRS-6 (default) or the Leitner system (below): due questions plus a configurable number of new ones per session, immediate feedback with explanation, source and the next due date. The time per answer is measured.
- **Mistake repetition:** every question answered wrongly in practice or in an exam goes into a mistake set. The practice mode "Mistakes" repeats it until it is answered correctly *N* times in a row (setting, 1–10, default 2). Practising mistakes does not change the review schedule.
- **Exam mode:**
  - 25 questions by default (1–200), drawn at random with per-topic weights. Weight 0 leaves a topic out. Topics can be included or excluded one by one.
  - Per-topic score factors: points and maximum points of the questions of a topic are multiplied by its factor before the grade is computed. The result says "Weighted" when a factor other than 1 was used.
  - Optional partial points for multiple choice, chosen at the start (off by default, see "Grading").
  - Optional time limit (1–600 minutes). No feedback until the exam is submitted.
  - A snapshot of every question is stored with the exam, so later edits do not change past results.
  - **Every answer is saved in SQLite when it changes**, together with the question order and the time used. After a crash or when the app is closed, the exam can be resumed or abandoned (see "Exam sessions" below). Submitting is explicit and idempotent.
  - The grade and its formula are shown with the result.
- **History and statistics:**
  - Exam history: every answer of every exam.
  - Per-topic statistics: questions, AI count, due, attempts, accuracy, accuracy per week over the last 12 weeks (bars), average time per answer, mean FSRS recall chance or Leitner boxes, open mistakes; the details pane adds practice and exam accuracy separately and a weekly table.
  - A weak-topic list.
- **Example set:** 34 questions in two subjects ("Example: Electrical basics", "Example: General knowledge"). The set was written for OpenLearn and is labelled as *authored for the example set, not official exam material*. It was written by an AI model (Claude), so every question in it is marked **AI-generated** (model "Claude Opus 5.5", date 2026-12-09). Check it against a reliable source before relying on it.
- **Desktop UI:**
  - Menubar, toolbar, left navigation with the subject/topic tree, and dense tables (28 px rows, 13 px text) with sorting and keyboard navigation.
  - Resizable panes, a details pane, a status bar and context menus.
  - Shortcuts: Ctrl+1…6 views, Ctrl+N new question, Ctrl+I import, Ctrl+E export, Ctrl+F search, Ctrl+, settings, F1 about, Alt+←/→ in exams.
  - Light and dark themes; German (de-CH formats such as `1’234.5` and `09.12.2026`) and English (en-GB).

## What it does not do

- No AI generation and no network access of any kind. AI-generated content only enters through import with the origin `ai`.
- Partial points exist only for multiple choice in exams. Every other question type, and practice, is right or wrong.
- No detection of choices that refer to their position. The flag "Keep the order of the choices" must be set by hand or in the import file; questions from before the upgrade do not have it.
- No accounts, no sync, no multi-user use.
- No text recognition (OCR): scanned PDF pages have no text. The PDF file itself is not stored, only its text and hash.
- Images are not part of the JSON/CSV import and export; exported questions lose their images (their hashes are not exported either).
- No FSRS parameter optimisation: the FSRS-6 default parameters are used for everyone.
- Practice in the "Mistakes" mode is logged but does not move the review schedule.

## Exam sessions: autosave, timer and resume

- **State machine:** `in_progress → submitted` or `in_progress → abandoned`. Nothing leaves `submitted` or `abandoned`.
- **Autosave:** each change of an answer is sent to the core at once (`exam_answer`) and written in its own `BEGIN IMMEDIATE` transaction (WAL, `synchronous=FULL`) before the UI marks it as saved. Changes typed quickly are coalesced, and saving is serialised per exam; the navigation marks unsaved questions with a dashed border, and the toolbar shows "Saving…", "All answers saved (time)" or "Saving failed" with a retry button. Before submit and before abandon, pending saves are flushed. The answer field of an exam re-renders only when its question or its own value changes, and answer and navigation handlers act on the question that is on screen, so a reply for an earlier answer, the timer or a fast "Next" cannot overwrite a value just typed or clear the saved mark of an answer (`app/src/exam.test.tsx`).
- **Stored with the exam:** the seed and configuration (including whether partial points are on), the drawn questions as snapshots in their order (`exam_items.pos`), the shown order of the choices per question (`exam_items.choice_order`, empty = stored order), every response with the time it was saved, the current question, a revision counter, the wall-clock start and end, and the active time.
- **Timer rule:** the time of an exam runs **only while the exam is open in OpenLearn**. The UI sends a heartbeat every 5 seconds and on every answer and navigation; the core adds the time since the previous heartbeat to the active time (and to the time of the current question) only if that gap is at most 20 seconds. When the app is closed or crashes, the clock therefore stops at the last heartbeat; resuming starts a new heartbeat chain. A gap of more than 20 seconds (sleep mode, a throttled background window) is not counted. The time limit is checked against the active time; answers are refused 30 seconds after the limit, an exam submitted later is graded only with the answers saved before that point (answers sent along with such a late submission are ignored), and it is marked "Submitted after the time limit". Wall-clock start and end are still stored and shown in the history.
- **Choice order:** it is drawn once when the exam starts, from its own random stream derived from the seed, so the questions drawn for a seed are the same as before. Resuming, the result and the history show this order. Answers are stored as the position of the choice in the question, not as the position on the screen, so correctness and statistics do not depend on the order. In practice a new order is drawn each time a session is started; it stays the same while a card is open, including the feedback.
- **Resume:** on start the app lists every exam in progress (answered count, time used, time left) and offers *Resume* or *Abandon*; abandoning asks for confirmation. The history offers the same for a selected exam. A resumed exam opens at the question that was current, with every saved answer.
- **Submit:** grades the stored answers (answers sent with the submit call override them), stores the result and switches the state in one transaction. A second submit returns the stored result with `already_submitted: true` instead of grading again; submitting an abandoned exam is an error.
- **Crash tests:** `crates/openlearn-cli/tests/resume.rs` starts the real CLI as a JSON-lines backend (`openlearn serve`, hidden), answers, kills the process with SIGKILL (`Child::kill`), starts it again and checks order, answers and score. `crates/openlearn-cli/tests/crash.rs` (feature `fault-injection`) stops the backend at four points (before and after the answer commit, before and after the submit commit) and kills it there; after the restart the answer is either the old or the new one, and the exam is either still in progress with its answers or submitted exactly once. The fault points are compiled only with the feature (`OPENLEARN_FAULT=<point>`).

## Spaced repetition: FSRS (default) and Leitner

**FSRS-6** (Free Spaced Repetition Scheduler, version 6, by Jarrett Ye and the open-spaced-repetition project) is used through the Rust crate [`fsrs`](https://crates.io/crates/fsrs) **7.0.0** (BSD-3-Clause) with its default parameters `FSRS6_DEFAULT_PARAMETERS`; there is no parameter optimisation.

- A correct answer is rated *Good* (3), a wrong or empty answer *Again* (1).
- The core keeps stability, difficulty, the last review day and the due day per question. The next interval is the crate's interval for the desired retention (setting, 70–97 %, default 90 %), rounded to whole days and clamped to 1–36 500 days.
- The question list and the statistics show the stability and today's recall chance (retrievability).
- Implementation: `crates/openlearn-core/src/srs.rs`; tests in `tests/features.rs` and `tests/upgrade.rs`.

The **Leitner system** stays available (Settings → Scheduling). Both states are updated on every practice answer, so switching between them loses nothing. The Leitner system is described by Sebastian Leitner in *So lernt man lernen* (Herder, 1972). OpenLearn uses 5 boxes with fixed intervals:

| Box | 1 | 2 | 3 | 4 | 5 |
|---|---|---|---|---|---|
| Due again after | 1 day | 2 days | 4 days | 8 days | 16 days |

- A new question answered correctly goes to box 2; answered wrongly, to box 1.
- A correct answer moves a question one box up (box 5 stays box 5). A wrong or empty answer sends it back to box 1; for a question that was already in a box this counts as a lapse.
- `due = answer day + interval of the new box`. Days are calendar days in the user's local time zone (the app passes today's date).
- The practice queue holds the due questions (lowest box first, then earliest due date; at most 50 per session) plus up to *n* new questions (setting "New questions per session", default 10). Every answer is logged, so statistics count practice answers per topic.
- Implementation: `crates/openlearn-core/src/schedule.rs`; tests in the same file and in `crates/openlearn-core/tests/core.rs`.

## Database upgrades

The schema version is kept in `PRAGMA user_version` (1 = first release, 4 = current). Before an upgrade the database is copied with `VACUUM INTO` to `openlearn.sqlite.v<old>.bak` next to it; the upgrade runs in one transaction. A database with a newer version than the program is refused.

- **v2:** exam state, active time, last heartbeat, current question, revision and day; save time and time per question for exam items. Submitted exams become `submitted` with active time = finish − start; open exams become `in_progress`.
- **v3:** settings table; FSRS columns on the cards; time, mode and scheduler on review logs; mistake set; score factors; attachments; PDF documents and pages; source references on questions.
- **v4:** "keep order" flag on questions, partial points on exams, shown choice order on exam items. Existing questions get the flag off. Existing exams, also open ones, keep the stored order and all-or-nothing points; nothing is graded again.
- **FSRS migration:** for every card with a Leitner box, the FSRS state is computed from its review history with `memory_state` (the review days and correct/wrong ratings replayed); a card without usable history gets `memory_state_from_sm2` from its box interval, and keeps its Leitner due date. The mistake set is seeded from the review log and the submitted exams. A migrated database uses FSRS; Settings shows that it was upgraded.
- Test: `crates/openlearn-core/tests/upgrade.rs` opens `tests/fixtures/schema-v1.sqlite`, a database written by the CLI built from the code before this change (example set, 48 practice answers, a submitted exam, an exam left open, an own subject), and checks that subjects, questions, cards, review log, exam results and the open exam are kept, that the backup exists, and that the migrated open exam can be answered, resumed and submitted. `tests/fixtures/make-schema-v1.mjs` is the script that created it.
- A second test opens `tests/fixtures/schema-v3.sqlite`, written by the CLI built from the code before schema 4 (a submitted, an abandoned and an open exam, 30 practice answers), and compares every field of the exams, history, statistics, questions and mistake set with what that CLI returned (`schema-v3-expected.json`), and the grading columns with the backup. `make-schema-v3.mjs` created both files.

## Images, formulas and PDF material

- **Images** are stored once per content in `attachments/<first 2 hex>/<sha256>.<ext>` in the data folder, written to a temporary file, synced and renamed. The type is taken from the file content (PNG, JPEG, GIF, WebP; SVG is refused), not from the name. On reading, the hash is checked again; a damaged file is reported as such. Questions reference images by hash (at most 4).
- **Formulas** are rendered with KaTeX with `trust: false`, `strict: 'ignore'`, `maxSize: 50`, `maxExpand: 1000` and `throwOnError: false` (an invalid formula is shown as red source text). Text outside formulas is inserted as React text nodes, so HTML in a question is shown as text and never parsed. `\$` writes a literal dollar sign. As in pandoc, an opening `$` must be followed by a non-space character, and a closing `$` must follow a non-space character and must not be followed by a digit, so `costs $5 and $10` stays text. Inline formulas do not span a blank line.
- **PDF import** (Material view, Ctrl+6): the text of each page is extracted with `pdf-extract` (at most 50 MB per file; panics in the parser are caught and reported as an error). The document's title (the file name by default), SHA-256, page count and page texts are stored; importing the same file again is detected by its hash. Select a passage on a page and choose *Question from selection*: the editor opens with the passage as explanation and a reference `title, page N` plus the hash and the passage. Deleting the document keeps the references in its questions.

## Grading (Swiss scale)

```
grade = 1 + 5 × points / max points
```

Partial points (exam option, off by default) apply to multiple choice only:

```
points of the question × max(0, (correct ticks − wrong ticks) / number of correct choices)
```

- "Points of the question" already includes the topic's score factor. The partial points of each question are rounded to 0.01 (halves up) and are never more than the points of the question. Full points are not rounded, and the sum is not rounded again before the grade formula.
- Nothing ticked gives 0. Example: 3 correct choices, 2 correct ticks and 1 wrong tick on a 2-point question give 2 × 1/3 = 0.67 points.
- Only a fully correct answer counts as correct. A partly correct answer goes into the mistake set and counts as wrong in the accuracy.
- The result says "Partial points", marks such answers as "Partly" and lists the points per question. The CLI `exams` list adds "partial points".

Rounding of the grade:

- The result is rounded to the nearest step: 0.5 by default, or 0.25 or 0.1 (setting, also per exam). Halves round up, so 4.25 becomes 4.5 with step 0.5.
- The grade is clamped to 1–6. 4.0 or higher is a pass.
- The result shows the formula with the numbers, for example `Grade = 1 + 5 × 17 / 25 = 4.40 → 4.5`. The CLI prints `grade = 1 + 5 × 17 / 25 = 4.400 → rounded to the nearest 0.5 = 4.5`.
- Rounding is done on the step count with a tolerance of 1e-9, so values such as 4.75 are not lost to floating point error. Edge cases (0 points, full points, exactly halfway, just below halfway, invalid steps, points above the maximum) are covered by tests in `grade.rs` and `tests/core.rs`.

## Exam draw

The number of questions per topic is allocated in proportion to the weights with the largest-remainder method. Ties are broken by the larger remainder, then the larger weight, then the lower topic id. If a topic has fewer questions than its share, the shortfall is moved to the other topics until the count is reached or no questions are left; the setup table shows available and drawn per topic before the start. Questions within a topic and the final order are shuffled with a seeded random generator (`rand` `StdRng`); the seed is stored with the exam.

An exam submitted more than 30 seconds after its time limit (active time, see above) is marked "Submitted after the time limit". In the app, an exam is submitted automatically when the time runs out.

Topics can be left out of an exam one by one (setup table, column "Include"); only the chosen topics are drawn from. A score factor per exam overrides the topic's stored factor.

## Weak topics

A topic is weak when fewer than 70% of its answers (practice and exams together) are correct, counted once it has at least 5 answers.

Weekly accuracy uses calendar weeks starting on Monday. The average time per answer counts practice answers and exam questions that have a measured time; answers from before the upgrade have none and are not counted.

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
- `single` and `multiple`: `keep_order` (`true` or `false`, optional, default `false`): the choices are not shuffled.
- `true_false`: `correct` (`true` or `false`).
- `numeric`: `value`, `tolerance` (0 or more), `unit`.
- `text`: `accepted` (list), `match` (`exact` or `normalised`).

`origin` is `{"kind":"user"}`, `{"kind":"imported","source":"…"}` or `{"kind":"ai","model":"…","date":"YYYY-MM-DD"}`. Questions without an origin, or with origin `user`, are recorded as *Imported (label)*.

### CSV

Columns: `subject, topic, type, prompt, choices, correct, value, tolerance, unit, accepted, match, explanation, source, points, origin, origin_source, ai_model, ai_date, keep_order`. Only `subject, topic, type, prompt` are always needed.

- The delimiter is `,`, or `;` when the header contains `;` and no `,`.
- Lists (`choices`, `accepted`, `correct` for multiple choice) are separated by `|`; a literal `|` is written `\|` and a backslash `\\`.
- `correct` is 1-based.
- `keep_order` is `true` or `false`; an empty cell or a missing column means `false`, so older files still import.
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
cargo test -j 2 --workspace                       # core unit + integration, CLI, kill/resume, Tauri mock runtime
cargo test -j 2 -p openlearn-cli --features fault-injection   # adds the crash tests at fixed fault points
cargo clippy -j 2 --workspace --all-targets -- -D warnings
cargo clippy -j 2 -p openlearn-cli --all-targets --features fault-injection -- -D warnings
cargo fmt --all --check
cd app
npm test                                          # vitest
npm run typecheck
OPENLEARN_BIN=<target>/debug/openlearn SHOTS=../docs/screenshots node e2e/ui.e2e.mjs
NATIVE_APP=<target>/debug/openlearn-app SHOTS=../docs/screenshots xvfb-run -a -s "-screen 0 1280x800x24" node e2e/native.e2e.mjs
```

- `e2e/ui.e2e.mjs` starts Vite on port 5205 with a dev bridge (`/__bridge/run`). The bridge runs the real CLI (`openlearn ipc <cmd> -`) against a temporary data folder, and Playwright Chromium drives the UI.
- `e2e/native.e2e.mjs` starts the built app through `tauri-driver` (port 4510; on Windows msedgedriver) and drives the real window through Tauri IPC. It answers three exam questions (two right, one wrong, looked up through IPC), kills the app process (Linux: SIGKILL to the process whose executable is the app and whose `OPENLEARN_DATA` is the test folder; Windows: `taskkill /F /T /IM openlearn-app.exe`), starts a new session, resumes the exam from the start dialog, checks the three answers and that the score equals the points of the two right answers. Before the kill it checks that every answer shows in the window, that the navigation marks all three as saved, and that `exam_get` returns them from the database. A separate check answers four questions six times in a row and clicks "Next" 0–30 ms after each answer, then compares the navigation marks with the database. On a failed check the test prints the exam state (count, drawn, saved marks, save status, dialogs, toasts, stored answers); the kill check always closes its WebDriver session, and the driver is stopped when the test process exits. The Windows branch has not been run.
- Run the native test after `npx tauri build --debug --no-bundle`. `cargo test --workspace` rebuilds `target/debug/openlearn-app` without the bundled front end (it then loads the Vite dev URL and the window stays empty).

### Results (suites run on 2026-12-22 after the shuffle and partial points change; timings and environment from 2026-12-10, Linux x86_64, 4 vCPU Intel Xeon 2.1 GHz (shared with other jobs), 15 GiB RAM, ext4, rustc 1.97.0, Node 22.23.5, debug builds)

| Suite | Kind | Result |
|---|---|---|
| `openlearn-core` unit tests | Rust unit | 13 passed |
| `openlearn-core` `tests/choices.rs` | Rust integration (shuffled choices, keep order, partial points, import/export) | 5 passed |
| `openlearn-core` `tests/core.rs` | Rust integration | 11 passed |
| `openlearn-core` `tests/features.rs` | Rust integration (timer, answer checks, FSRS/Leitner, mistakes, topics and factors) | 5 passed |
| `openlearn-core` `tests/upgrade.rs` | Rust integration (v1 and v3 database upgrade, newer schema refused, images, PDF) | 5 passed |
| `openlearn-cli` `tests/cli.rs` | CLI integration | 2 passed |
| `openlearn-cli` `tests/resume.rs` | backend process killed and restarted | 3 passed |
| `openlearn-cli` `tests/crash.rs` (`--features fault-injection`) | backend killed at fault points | 4 passed |
| `app/src-tauri/tests/commands.rs` | Tauri **mock runtime** (not a GUI test) | 2 passed |
| `npm test` | vitest (jsdom for `src/exam.test.tsx` and `src/answer.test.tsx`) | 29 passed (5 files) |
| `e2e/ui.e2e.mjs` | browser e2e (Chromium, dev bridge; resume after a page reload) | 28 passed |
| `e2e/native.e2e.mjs` | native GUI (tauri-driver + WebKitWebDriver, Xvfb; app killed and restarted) | 7 passed, 3 runs in a row |
| clippy `-D warnings` (also with `fault-injection`), `cargo fmt --check`, `tsc --noEmit` | lint | clean |

Timings, debug CLI, wall clock including process start-up unless noted:

| Operation | Time |
|---|---|
| Save one exam answer (`exam_answer` through `openlearn serve`, no process start, 400 answers, 3 runs) | median 2.03–2.15 ms, p95 2.53–2.72 ms, max 5.4–68 ms |
| Submit a 25-question exam (`exam_submit` through `serve`, 3 runs) | 7.0–12.1 ms |
| Import a 10 000-row CSV (`import --yes`) | 2.41 s |
| Statistics with 10 000 questions and 3 000 logged practice answers (`stats`, 3 runs) | 0.04–0.06 s |
| Practice queue, same database (`ipc practice_queue`, 3 runs) | 0.36–0.38 s |
| List all questions as JSON with FSRS state (`ipc questions`, 3 runs) | 0.58–0.70 s |
| Draw and start a 25-question exam (`ipc exam_start`, 3 runs) | 0.12–0.13 s |
| Import a 100-page text PDF (300 KB, `ipc document_import`) | 0.75 s |
| First open of the v1 fixture with upgrade to v3 and backup | 0.02 s |
| Database size with 10 000 questions, 3 000 answers and the PDF text | 2.6 MB |

The synthetic data (10 000 single-choice questions in 20 topics, 3 000 practice answers over 60 days, a generated 100-page PDF) was created in a temporary folder by a script that is not part of the repository. Release builds were not measured. The earlier numbers (import 1.39 s, questions 0.45 s, practice queue 0.29 s on 2026-12-09) were taken on a less loaded machine; the CSV import did not change in this iteration, so the difference is load, not code.

## Screenshots

`docs/screenshots/` (browser screenshots taken by `e2e/ui.e2e.mjs` through the dev bridge, except the two native ones):

- `openlearn-light-1280.png`: browser, light, 1280×720, exam result.
- `openlearn-partial-points.png`: browser, exam result with partial points and the choices in the order seen.
- `openlearn-resume-dialog.png`: browser, the start dialog with an unfinished exam after a reload.
- `openlearn-formula-image.png`: browser, question with KaTeX formulas, HTML shown as text, and an attached image.
- `openlearn-material.png`: browser, Material view with a PDF page and a selected passage.
- `openlearn-stats.png`: browser, statistics with attempts, average time, topic details and weekly accuracy.
- `openlearn-dark-1280.png`, `-1920.png`, `-2560.png`, `-3440.png`, `-3840.png`: browser, dark, German, question bank at 1280×720, 1920×1080, 2560×1440, 3440×1440 and 3840×2160.
- `openlearn-settings-de.png`: browser, settings dialog in German.
- `openlearn-native-linux-webdriver.png`: native window on Linux (WebKitGTK), WebDriver screenshot.
- `openlearn-native-linux-xvfb.png`: the same window grabbed from the Xvfb screen.
- `openlearn-native-linux-resume.png`: native window after the app was killed and restarted, start dialog with the unfinished exam.

## Limitations and known issues

- Not run on Windows or macOS from this session. `cargo check --target x86_64-pc-windows-msvc` could not run here because the bundled SQLite needs the MSVC tools (`lib.exe`).
- Error messages from the core are in English. The German UI translates them with a table of patterns (`app/src/model.ts`); a message without a pattern is shown in English.
- Without `--data` / `OPENLEARN_DATA`, the CLI uses `%LOCALAPPDATA%\OpenLearn`, `$XDG_DATA_HOME/OpenLearn` or `~/.local/share/OpenLearn`. The desktop app uses its Tauri app data folder (`org.openecosystem.openlearn`), so by default the CLI and the app do not share a database; set `OPENLEARN_DATA` for both to share one.
- Statistics and practice use the calendar day of the computer's local time zone. Changing the time zone can make questions due a day earlier or later.
- The browser build needs the Tauri shell or the test bridge; it has no storage of its own.
- In the browser test setup, "Save as" for exports is not available (desktop only).
- The example set is small and written by an AI model; it is a demonstration, not study material.
- The exam timer depends on heartbeats from the UI. If the window is throttled for more than 20 seconds (for example a minimised window on some systems), that time is not counted, so the exam can take longer in wall-clock time than its limit.
- Answers are saved per change; typing in a text field sends a save for each change that is not coalesced with a newer one. On a slow disk this means many small transactions (measured: about 2 ms each here).
- The browser e2e test reloads the page instead of killing a process; the process kill is covered by the CLI tests and the native test.
- PDF text extraction (`pdf-extract`) can fail on unusual encodings or produce text in a different order than shown; such files are reported as errors or imported with empty pages. Scanned pages have no text.
- KaTeX supports a subset of LaTeX; unsupported commands are shown as red source text. No MathML-only or accessibility check was done beyond KaTeX's own MathML output.
- Mistake repetition is counted per question across practice and exams; editing a question does not reset its mistake state.
- The fault-injection tests need the `fault-injection` feature, which the existing CI workflow does not enable yet (see the requested CI change in the hand-over).

## CI verification

These runs are from before the second iteration (persistent exams, FSRS, images, formulas, PDF); no CI run with the current code has been checked. Last verified run before this section was written: [48395453253](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48395453253) on commit 4ddb047, conclusion success.

- Linux (ubuntu-latest): 24 Rust tests, 15 vitest tests, 17 browser end-to-end tests, 4 native GUI tests (tauri-driver, Xvfb)
- Windows (windows-latest runner): 24 Rust tests, 15 vitest tests, 4 native GUI tests (msedgedriver, WebView2); NSIS and MSI installers installed, started and uninstalled by the installer smoke test
- Rust counts include Tauri mock-runtime tests; those are not GUI tests.
- Windows was verified only on the GitHub runner (Windows Server, virtual hardware). Standard user: in full regression run [48407692138](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48407692138) a new local account in the Users group only installed the NSIS build per user (no administrator rights), the app ran for 20 s as that user with its WebView2 process, and the same user uninstalled it. Not verified: physical Windows 10/11 PCs, an interactive desktop session of a standard user, display scaling of 125-200 % (the runner display is 1024x768). See ecosystem/WINDOWS-MANUAL-TEST.md.
- Builds are unsigned development builds.

## Dependencies and licences

Direct dependencies (versions as resolved in `Cargo.lock` and `app/package-lock.json`):

| Dependency | Used for | Licence |
|---|---|---|
| `rusqlite` 0.43 (bundled SQLite) | database | MIT (SQLite: public domain) |
| `serde`, `serde_json` | JSON | MIT OR Apache-2.0 |
| `csv` | CSV import/export | Unlicense OR MIT |
| `unicode-normalization` | text matching | MIT OR Apache-2.0 |
| `rand` 0.9 | exam draw | MIT OR Apache-2.0 |
| `fsrs` 7.0.0 | FSRS-6 scheduling | BSD-3-Clause |
| `pdf-extract` 0.12.1 (with `lopdf`) | PDF text | MIT |
| `sha2` 0.10 | SHA-256 of images and PDFs | MIT OR Apache-2.0 |
| `base64` 0.22 | file transfer over IPC | MIT OR Apache-2.0 |
| `clap`, `anyhow` | CLI | MIT OR Apache-2.0 |
| `tauri` 2, `tauri-plugin-dialog`, `@tauri-apps/api` | desktop shell | MIT OR Apache-2.0 |
| `react`, `react-dom` 19 | UI | MIT |
| `katex` 0.19.1 | formulas (with its fonts) | MIT |
| OpenUI (`incubator/openui`) | UI components and styles | Apache-2.0 |
| dev: `tempfile`, `vite`, `vitest`, `jsdom`, `typescript`, `playwright`, `@tauri-apps/cli` | build and tests | MIT / Apache-2.0 |

Transitive licences of `openlearn-core` (106 crates, `cargo tree -p openlearn-core -e normal`, read from each crate's `Cargo.toml` on 2026-12-10): all MIT, Apache-2.0, BSD-2/3-Clause, Zlib, Unlicense, 0BSD, BSL-1.0 or Unicode-3.0 (alone or as alternatives). The whole workspace lock file (502 packages, Tauri included) additionally contains MPL-2.0 crates (5) and one crate offered as MIT OR Apache-2.0 OR LGPL-2.1-or-later; these came with Tauri and were there before this change. No licence tool (`cargo deny`, `cargo about`) was run.

## Licence

Apache-2.0, see `LICENSE`.

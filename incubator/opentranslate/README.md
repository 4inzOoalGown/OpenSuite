# OpenTranslate (working name)

An offline-first translation workbench. It translates texts and documents segment by segment with a translation memory, terminology (glossaries) and your own dictionaries, keeps the formatting of the original file, and can use local machine translation engines that you run yourself. Online services (DeepL, Google Cloud Translation) are optional, off by default and ask before every request.

Incubating inside OpenSuite; not released. Command line plus a desktop app (Tauri 2 + React).

**OpenTranslate contains no machine translation model.** The built-in engine only reuses what you already have: translation memory (exact and fuzzy matches), dictionaries and terminology. Everything it does not know stays in the source language and is marked as untranslated. Real machine translation needs a local engine (LibreTranslate on this computer, or a program you configure) or an online service you enable. Nothing in this README makes a claim about translation quality.

## What it does

- **Text translation.** Type or paste a text, translate it, edit each segment in the inspector, approve it (approved segments go into the translation memory). The result pane rebuilds the text; untranslated parts are shown in the source language and highlighted. Paste source and copy result use the system clipboard.
- **Document translation.** Open a file (formats below), pre-translate it with the selected engine, edit in a dense segment table (filter by status, search in source and target, chips with counts), check tags and terminology per segment, export next to the original (`<name>.<target language>.<ext>`) or to a chosen path. Export never replaces an existing file without a confirmation.
- **Split and join segments.** In the document editor a segment can be split at a word (separately in the source and the translation) or joined with the next segment of the same paragraph. The text of the file does not change, so export stays correct. Every split and join can be undone (Ctrl+Z outside a text field, also after a restart); if the segments were edited since, the app asks first. A split approved segment becomes "translated"; joining a translated and an untranslated segment fills the gap with the source text and marks the result as draft.
- **Quality check.** Rules over all translated segments of a document. Errors: tags missing or in the wrong order, placeholders (`{name}`, `%s`), numbers and dates, web and e-mail addresses, terminology. Hints: punctuation at the end, double spaces, same source translated differently, translation same as the source, unusually long translation. The list jumps to the segment, each hint can be ignored (stays ignored until the text it is about changes) and each rule can be switched off. Number formats of the target language are accepted (1’234.50, 1.234,50, 1,234.50). Export shows the open errors and hints but is never blocked by them.
- **Batch.** Several files into one output folder. Unsupported files are listed with the reason; existing files are not overwritten (the command line has `--overwrite`).
- **History.** Every text translation is stored locally; it can be reopened. The translation memory can be browsed, searched, edited and exchanged as TMX 1.4.
- **Terminology.** Glossary per language pair (term, translation, note, case sensitivity). Terms are highlighted in the source; a segment whose translation lacks the required term translation is flagged and approving it asks first. Import and export as CSV and TBX.
- **Dictionaries.** Named word lists per language pair that the built-in engine uses for whole-segment matches; CSV import.
- **Engines.** One table with the state of each engine and the reason if it is not available ("not configured", "not installed", "off", "no API key saved"), plus a test button.
- **Languages.** 31 language codes (en, de, fr, it, es, pt, nl, pl, cs, sk, sl, hr, hu, ro, bg, el, sv, da, fi, nb, et, lv, lt, ru, uk, tr, ar, he, ja, ko, zh). The built-in engine works for every pair for which you have memory, dictionaries or terms.
- **UI** in English and German; dates and numbers with Swiss formats (`de-CH`, apostrophe as thousands separator). Light and dark theme. Keyboard: Ctrl+1…8 views, Ctrl+F search, Ctrl+O open, Ctrl+E export, Ctrl+Shift+K quality check, Ctrl+Z undo split or join, Ctrl+Enter approve, Ctrl+S save segment, Ctrl+Insert copy source to target, Alt+↑/↓ previous/next segment.

## What it does not do

- No bundled or downloaded translation models, no model downloads, no execution of downloaded programs.
- No online access unless you enable an online engine and confirm the request. No telemetry, no update check.
- No translation quality estimation, no spell or grammar checking. The quality check only applies fixed rules; it does not understand the text.
- Joining across paragraphs, cells or slides is not possible. Normal text edits have no undo besides the one of the text field.
- No team server, no project files with several target languages, no alignment of existing translations.
- Formats not listed below (RTF, PDF, ODS, ODP, old DOC/XLS/PPT, IDML, …) and password-protected files are refused with a message; nothing is guessed.

## Engines

| Engine | Kind | Where text goes | Configuration |
|---|---|---|---|
| Built-in | offline | nowhere | none; uses memory, dictionaries, terminology |
| LibreTranslate | local | a LibreTranslate-compatible server **on this computer** | URL; only `127.0.0.1`, `::1` or `localhost` over `http`/`https` are accepted, anything else is refused when saving and when translating. Optional API key. |
| Local command | local | a program you choose | absolute program path, argument list (`{src}`/`{tgt}` are replaced), timeout 1–600 s |
| DeepL API | online | `api.deepl.com` or `api-free.deepl.com` (keys ending in `:fx`) | off by default; enable, save a key |
| Google Cloud Translation (v2) | online | `translation.googleapis.com` | off by default; enable, save a key |

Order of use: with "use memory first" (default on), exact memory matches (100 %) are used before a local or online engine is asked, so they are not sent anywhere. The built-in engine takes exact memory matches, then the best fuzzy match at or above the minimum score (default 75 %), then a whole-segment dictionary entry, then a whole-segment term.

**Local command protocol.** The program is started directly (no shell), with the configured arguments as a list. One segment per line is written to its standard input (line breaks inside a segment become spaces); it must print exactly one line per segment, UTF-8, and exit with 0. After the timeout it is killed. Its error output (first 300 characters) is shown in the error message. Examples of programs that can be wrapped this way: a Bergamot/translateLocally or CTranslate2/OPUS-MT installation you set up yourself. None of these are shipped or tested here.

**Segments and inline formatting.** Inline tags are sent to engines as placeholders `⟦1⟧`, `⟦/1⟧` and restored afterwards. A translation that lost a placeholder is flagged in the segment table.

## Security and privacy

- **Loopback only for local engines.** The LibreTranslate URL is parsed and refused unless the host is a loopback address or `localhost`; user info in the URL is refused.
- **Online engines** are off until enabled per engine. HTTPS through `ureq` with `rustls` (ring provider) and the platform certificate verifier; certificate validation is never disabled. Plain `http` is refused for online engines.
- **Every online request is confirmed.** Text: a dialog names the service, the host, the number of characters and the language pair; nothing is sent on Cancel. Documents and batch: the core refuses to send until the request carries a confirmation fingerprint (SHA-256 over engine, path, every source segment and the document id); the dialog shows file name(s), host, segment and character count. The command line needs `--send-to-cloud` for each call. The character count includes segments that later turn out to be exact memory matches and are therefore not sent.
- **API keys** are stored in the operating system keychain (`keyring`: Windows Credential Manager, macOS Keychain, Secret Service on Linux) under the service `org.openecosystem.opentranslate`. If no keychain is available, the key is written to `credentials-PLAINTEXT.json` in the data folder **only after you agree in a dialog**; the file carries a warning text and the UI shows "plain file" in the engine table. Keys are never shown again, never put in error messages, and never logged. OpenTranslate has no logging of texts or keys.
- **Local data.** History, memory, terms, dictionaries and opened documents (including the original file bytes) are stored unencrypted in `opentranslate.sqlite` in the data folder (`%LOCALAPPDATA%\org.openecosystem.opentranslate` on Windows, the Tauri app-local data folder elsewhere for the app; `$XDG_DATA_HOME` or `~/.local/share/org.openecosystem.opentranslate` for the command line; `OPENTRANSLATE_DATA` or `--data` override it). Settings are in `settings.json`.
- **Limits.** Input files over 32 MiB and texts over 200,000 characters are refused; DOCX, XLSX, PPTX and ODT files with a part over 64 MiB, more than 256 MiB unpacked or more than 20,000 entries are refused; so are XML files with a document type definition (no external entities), and XLSX and PPTX files with more than 100,000 texts.
- **Test hooks.** `OPENTRANSLATE_TEST_CLOUD_BASE` redirects the online engines to a fake server; it is honoured only in debug builds and only for loopback URLs. `OPENTRANSLATE_NO_KEYCHAIN` disables the keychain (used by tests to exercise the plain-file consent).

## Formats and what is preserved

The original file is kept byte for byte in the database; export rebuilds it from the original structure plus the translated segments. Output from `opentranslate formats`:

| Format | Extensions | Preserved | Not preserved / not translated |
|---|---|---|---|
| Text | `.txt` | line endings, blank lines, whitespace | only UTF-8 (UTF-16 and invalid UTF-8 are refused) |
| Markdown | `.md`, `.markdown` | code blocks, inline code, link URLs, images, front matter, HTML blocks, tables, list markers | image alt text and text inside HTML blocks are not translated |
| HTML | `.html`, `.htm`, `.xhtml` | tags, attributes (translated: `title`, `alt`, `placeholder`, `aria-label`, meta description/keywords, `og:title`/`og:description`), scripts and styles, `code`/`pre`, `translate="no"`, comments | text inside CSS and JavaScript |
| SubRip | `.srt` | timings, numbering, inline tags | no reflow of line lengths |
| WebVTT | `.vtt` | timings, cue settings, NOTE/STYLE blocks, inline tags | no reflow |
| Gettext PO | `.po`, `.pot` | comments, `msgctxt`, printf placeholders (protected), plural forms, `fuzzy` flag | the number of plural forms of the target language is not adjusted |
| XLIFF 1.2 | `.xlf`, `.xliff` | inline elements, `state`, other elements | `seg-source` segmentation, `alt-trans` |
| XLIFF 2.0 | `.xlf`, `.xliff` | inline elements, `state`, other elements | modules |
| Word | `.docx` | runs and their formatting, styles, tabs and breaks, fields, headers and footers, footnotes, images | comments are not translated, text box order, tracked changes |
| Excel | `.xlsx` | formulas, numbers and dates, cell formats, sheet names, table header and total rows (formulas refer to them), charts, inline formatting | charts, comments, sheet names, header/footer and pivot caches are not translated |
| PowerPoint | `.pptx` | runs and their formatting, layouts, images; slides and speaker notes are translated | charts, SmartArt, comments, layouts and masters, fields (date, slide number) |
| OpenDocument text | `.odt` | spans, styles, notes, text boxes, tables, fields, headers and footers | comments, tracked changes, metadata; tags in the wrong order are refused on export |

In XLSX, PPTX and ODT files, parts and paragraphs without a translation stay byte-identical.

Existing translations in PO and XLIFF files are imported as segments (status translated or approved by state).

## Command line

```
opentranslate translate --from en --to de [--engine …] [--send-to-cloud] [TEXT | < file]
opentranslate document  --from en --to de [--engine …] [--out FILE] [--overwrite] [--send-to-cloud] FILE
opentranslate batch     --from en --to de --out-dir DIR [--engine …] [--overwrite] [--send-to-cloud] FILES…
opentranslate engines | formats | history
opentranslate tm-import --from en --to de FILE.tmx | tm-export --from en --to de FILE.tmx
opentranslate terms-import --from en --to de FILE.(csv|tbx) | terms-export --from en --to de FILE.(csv|tbx)
```

The hidden `ipc` command is used by the browser test bridge.

## Verification

Run on 2026-12-22 in a cloud VM (Linux 6.18, 4 vCPU Intel Xeon, 16 GB RAM, rustc 1.97.0, Node 22.23.5, Playwright 1.63.0 with Chromium, WebKitGTK through tauri-driver under Xvfb). All test data is synthetic and written to temporary folders that are deleted afterwards (`KEEP=1` keeps the browser test folder). Network tests use only fake servers on 127.0.0.1 (`app/e2e/fakes.mjs`, Rust test servers in `crates/opentranslate-core/tests/common`); no test contacts DeepL, Google or a real LibreTranslate. The local command engine is tested with `app/e2e/fake-mt.mjs` and small test scripts, which only echo marked text.

| Suite | Command | Result |
|---|---|---|
| Core unit tests (segmentation, placeholders, fuzzy matching against a full ranking, every format parser and rebuild, TMX/CSV/TBX, endpoint rules, command engine timeout, plain-file consent) | `cargo test -p opentranslate-core --lib` | 37 passed |
| Engines against loopback fakes (LibreTranslate, local command, DeepL/Google opt-in and confirmation, errors without the key) | `cargo test -p opentranslate-core --test engines` | 4 passed |
| Service (built-in engine, documents keep formatting and export safely, every format round-trips, PO/XLIFF existing translations, glossary enforcement and exchange, TMX and dictionaries, batch, settings validation) | `cargo test -p opentranslate-core --test service` | 8 passed |
| Office formats (XLSX, PPTX, ODT: what is translated, what stays byte-identical, refusals for encrypted, malformed, oversized and DTD files) | `cargo test -p opentranslate-core --test office` | 4 passed |
| Editor (split, join, undo, export unchanged; quality hints, ignoring, rules; database written by the previous version, `tests/data/v1`) | `cargo test -p opentranslate-core --test editor` | 5 passed |
| Independent readers (openpyxl, python-pptx and LibreOffice write and read the files; needs Python with these packages, not part of CI) | `python3 app/e2e/readers.py target/debug/opentranslate` | 696 checks passed |
| CLI integration | `cargo test -p opentranslate-cli` | 1 passed |
| Tauri commands with the Tauri mock runtime (not a GUI test) | `cargo test -p opentranslate-app` | 2 passed |
| Frontend unit tests (every core error code, reason, origin, format and preserved feature has an English and German text; formats; text rebuild; split points; quality texts) | `npm test` (vitest) | 13 passed |
| Browser end-to-end (Vite + Chromium, real CLI through the dev bridge) | `node e2e/ui.e2e.mjs` | 23 passed, 0 failed |
| Native GUI (debug app, WebKitGTK, Xvfb) | `xvfb-run -a -s "-screen 0 1280x800x24" node e2e/native.e2e.mjs` | 6 passed, 0 failed |
| Lint | `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check`, `npx tsc --noEmit` | clean |

The browser test checks resulting state, not only visibility: terms saved and used, approved segments in the memory, documents exported and their content read back, overwrite refused until confirmed, LibreTranslate refused for `example.com` and used on loopback (fake server log), the local command run without a shell, DeepL only after enabling, plain-file key consent and a confirmation per request (nothing sent on Cancel), document confirmation with name and size, batch output files, TMX import/export, CSV/TBX, dictionaries, keyboard navigation, XLSX/PPTX/ODT export read back, split, join and undo, the quality check with jump, ignore and rules, no overflow at 960 px in German, and no console errors. The native test runs the built app through WebDriver: offline start, a term, approving a segment, opening, pre-translating and exporting a document, the local command engine, and DeepL against the loopback fake (the DeepL check is skipped when the app is a release build, because the fake redirect only exists in debug builds).

### Measured

Synthetic data: a TMX file with 5,000 English–German units (728 KB) and a Markdown file with 2,000 paragraphs (118 KB). Half of the paragraphs are exact memory matches, the other half differ by one word, so 1,000 segments need a fuzzy search over all 5,000 entries. The sentences use only 16 different words, which is a hard case for the fuzzy prefilter. Same VM as above.

| Step | Debug build | Release build (3 runs) |
|---|---|---|
| `tm-import` of 5,000 units | 0.26 s, 19.8 MB max RSS | 0.05–0.16 s, 14 MB max RSS |
| `document --engine builtin` (2,000 segments, 2,000 translated) | 46.9 s, 21 MB max RSS | 4.5–7.2 s, 14 MB max RSS |

Measured with `/usr/bin/time`. The fuzzy search keeps the 5,000 most recently used entries of a language pair as candidates, filters them by length and character counts and computes a banded edit distance only where a match is still possible. Before this was added, the same debug run took more than 300 s.

## Not verified

- No run on Windows or macOS. `cargo check --target x86_64-pc-windows-msvc` could not run here (the bundled SQLite needs the MSVC tools). The CI workflow runs the tests and the native test on Windows.
- No real LibreTranslate server, DeepL or Google account was used; all of them only against loopback fakes that implement the documented request and response shapes.
- The system keychain was not exercised in a test (tests disable it); storing keys in a real Secret Service, Credential Manager or Keychain is not verified.
- XLSX, PPTX and ODT files written by Microsoft Office were not available; files from openpyxl, python-pptx and LibreOffice were used. The result was not opened in Microsoft Office.
- DOCX is tested in Rust with synthetic documents, not in the browser or native test, and not with files from Word or LibreOffice.
- Bergamot, CTranslate2/OPUS-MT or other local MT programs were not tried with the local command engine.
- Clipboard: in the browser test with Chromium permissions; in the native app (WebKitGTK) reading the clipboard may be blocked, then the app asks to press Ctrl+V.
- Accessibility with a screen reader; display scaling.

## Known limitations

- The built-in engine is not machine translation (see above).
- Copy result copies the rebuilt text, including untranslated segments in the source language.
- Segmentation is rule-based (sentence ends, a list of abbreviations); unusual punctuation can split or join sentences wrongly.
- Fuzzy matching is character-based (word-based above 300 characters) and searches the 5,000 most recently used memory entries per language pair.
- Terminology matching is by word boundary and optional case, without inflection.
- The document confirmation for online engines counts all segments, including exact memory matches that are not sent.
- Markdown image alt texts, HTML block text in Markdown, CSS and JavaScript strings, DOCX comments and text boxes are not translated.
- XLSX: a text that is also used in a table header or total row stays untranslated in every cell that shares it. Excel shows stored formula results until it recalculates. Formulas that compare with a text (`=IF(A1="Yes";…)`) are not adjusted when the cell is translated.
- A digital signature in an Office or ODT file is no longer valid after export.

## Layout

- `crates/opentranslate-core`: segmentation, formats, SQLite store (history, memory, terms, dictionaries, documents), TMX/CSV/TBX, engines, secrets, and the command dispatcher used by the CLI and the app.
- `crates/opentranslate-cli`: `opentranslate` command line.
- `app/`: React UI (`src/`), Tauri shell (`src-tauri/`), browser and native tests and fakes (`e2e/`).

## Build and test

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
cd app && npm ci && npm run typecheck && npm test && npm run build
node e2e/ui.e2e.mjs                       # needs target/debug/opentranslate (or OPENTRANSLATE_BIN); SHOTS=<dir> saves screenshots
npx tauri build --debug --no-bundle
xvfb-run -a -s "-screen 0 1280x800x24" node e2e/native.e2e.mjs   # NATIVE_APP=<binary> optional
npm run tauri dev                          # desktop app, Vite port 5235
```

`cargo test`/`cargo build` of the workspace overwrite `target/debug/opentranslate-app` with a build that loads the Vite dev URL; run `npx tauri build --debug --no-bundle` again before the native test.

The browser test starts a Vite server on port 5265 with a dev-only bridge (`/__bridge/<command>`, active only when `OPENTRANSLATE_BRIDGE_DATA` is set) that runs `opentranslate ipc` for every call; file pickers are not available there and paths are typed. The native test drives the app through WebDriver on port 4570 (native driver on 4571).

## Screenshots

`docs/screenshots/`, all with synthetic texts and files. Browser screenshots (Chromium, from `SHOTS=<dir> node e2e/ui.e2e.mjs`): `opentranslate-translate-light-1280.png` (text translation with a memory match), `opentranslate-document-light-1280.png` (document editor with tags and the inspector), `opentranslate-cloud-notice-light-1280.png` (confirmation before an online request, fake server on 127.0.0.1), `opentranslate-engines-light-1280.png` (engine table), `opentranslate-de-light-1280.png` (German, Swiss formats), `opentranslate-dark-{1280,1920,2560,3440,3840}.png`. Native app screenshots from the native test on Linux: `opentranslate-native-linux-webdriver.png` and `opentranslate-native-linux-xvfb.png`.

## Dependencies

Rust: `rusqlite` with bundled SQLite (MIT; SQLite is public domain), `quick-xml` (MIT), `zip` (MIT), `ureq` (MIT OR Apache-2.0), `rustls` with `ring` (Apache-2.0 OR ISC OR MIT; ring: Apache-2.0 AND ISC), `rustls-platform-verifier` (MIT OR Apache-2.0), `keyring` (MIT OR Apache-2.0), `sha2` (MIT OR Apache-2.0), `serde`/`serde_json` (MIT OR Apache-2.0), `clap` (MIT OR Apache-2.0), `anyhow` (MIT OR Apache-2.0), `tauri` and `tauri-plugin-dialog` (MIT OR Apache-2.0), `tempfile` for tests (MIT OR Apache-2.0).

npm: `react`, `react-dom` (MIT), `@tauri-apps/api` and `@tauri-apps/cli` (MIT OR Apache-2.0), `vite`, `@vitejs/plugin-react`, `vitest` (MIT), `typescript` (Apache-2.0), `playwright` (Apache-2.0). UI components from OpenUI in this repository.

## Licence

Apache-2.0, see `LICENSE`.

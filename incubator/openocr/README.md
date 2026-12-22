# OpenOCR (working name)

Local document recognition. OpenOCR imports images and scanned PDFs, prepares each page (rotation, deskew, black and white), runs the Tesseract OCR engine on it, shows the page and the recognised text side by side with per-word confidence, lets you correct words, and exports a searchable PDF, a Word document, plain text or structured JSON. Everything runs on this computer.

Incubating inside OpenSuite (registry id F04); not released. Command line plus a desktop app (Tauri 2 + React).

## What it does

- **Uses a real OCR engine.** Recognition is done by Tesseract 4 or 5, called as an external program. OpenOCR finds it, shows its version and installed languages, and says clearly when it is missing. It never shows invented text.
- **Imports** PNG, JPEG, TIFF (one or many pages) and scanned PDFs (details below). You can add single files, a list of paths, or a whole folder (not recursive, at most 10'000 files per import). The same file (same path, size and modification time) is not added twice.
- **Pastes images:** Ctrl+V or "Paste image" adds the image in the clipboard, for example a screenshot, and recognises it right away with the default options if Tesseract is available.
  - The image (PNG, JPEG or TIFF; at most 64 MiB and 120 megapixels) is stored in the `clipboard` folder of the data folder as `Clipboard 22.12.2026 14.05.png` (German UI: `Zwischenablage …`).
  - Pasting an image that is already stored selects the existing document.
  - Removing the document from the history also deletes this stored image (see Security considerations). The confirmation says so.
  - Inside a text field, Ctrl+V pastes text as usual.
- **Prepares every page** before recognition. The original file is never modified, and all intermediate images live in a temporary folder.
  - Turn the page by 90°, 180° or 270° by hand.
  - Automatic orientation using Tesseract OSD (`--psm 0`). The suggested rotation is applied only when Tesseract reports a confidence of at least 2.0; otherwise the reason is shown.
  - Deskew by a measured angle: projection-profile search over ±15°, first in 0.5° steps and then in 0.05° steps. The page is then rotated by that angle.
  - Greyscale and Otsu black-and-white conversion; the threshold used is shown.
  - Optional speck removal: small connected components are removed on black-and-white pages, and a 3×3 median filter is used otherwise.
- **Recognition:**
  - Uses Tesseract's hOCR output, with TSV as the fallback.
  - Reports progress per page and stage (loading, orientation, deskew, preparing, recognising).
  - Shows per-word confidence and page confidence (the mean of the word confidences, 0–100). Words below the threshold (default 60, configurable) are highlighted.
  - Documents wait in a queue and are processed one at a time in a background worker.
  - **Cancel** stops the running document: the Tesseract process is killed, and its temporary folder is deleted. A queued document is simply taken off the queue.
- **Viewer:**
  - The page image is shown with one box per word. The image can be the original, the aligned version (after rotation and deskew), or the black-and-white image that was given to Tesseract.
  - Clicking a word in the text highlights its box on the image, and clicking a box selects the word.
  - F8 / Shift+F8 jump to the next or previous uncertain word.
- **Corrections:**
  - Double-click a word (or press F2 or Enter) to correct it. An empty text deletes the word.
  - Corrections are saved immediately. The original OCR result is kept next to them, so a word or a whole page can be reverted.
  - Recognising a document again replaces its corrections, and the app warns about this first.
- **Copy text:** copies the recognised text with your corrections, from the toolbar or the context menu. Ctrl+Shift+C copies the current page, Ctrl+Shift+D the whole document (a blank line between pages). Pages without a result are left out, and the app says how many were copied.
- **Export** (a document must have at least one recognised page):
  - Searchable PDF: the page image plus an invisible text layer containing your corrections.
  - DOCX: a plain Word document (A4) with your corrections. Each recognised paragraph becomes one paragraph, with its lines joined by spaces; hyphens at line ends stay as recognised. Every page of the source starts on a new page. The document language is the first recognition language with a known mapping (German is set to de-CH, English to en-GB).
  - TXT: UTF-8, pages separated by a form feed.
  - JSON: `"format": "openocr-result", "version": 1`, with pages, lines, words, boxes in the aligned image, boxes mapped back to the original image (`quad`), confidence, corrected text and original text.
  - Existing files are never overwritten: the file name is `<name>-ocr.<ext>`, and `<name>-ocr (2).<ext>` and so on if that name is taken.
- **History** in SQLite: documents, pages, options, results, corrections and status. Search covers file names, paths and the recognised text (including corrections). Documents that were running when the app was closed are shown as "Interrupted".

## What it does not do

- No network access, no cloud OCR, no downloads. Language data and the engine are installed by you.
- It does not modify, move or delete the imported files. "Remove from history" only removes the database entry; the one exception is the copy that OpenOCR itself stored for a pasted image.
- No handwriting recognition, no table or form structure, no layout editing (moving, merging or splitting lines or blocks). Corrections are per word.
- It does not render born-digital PDF pages (pages without a scanned image) and does not reuse an existing text layer; such pages are reported as not supported (see PDF import).

## OCR engine evaluation

| Engine | Licence | How it would be used | German | Confidence per word | Decision |
|---|---|---|---|---|---|
| **Tesseract 5.x** (and 4.1) | Apache-2.0 | external program `tesseract`, packaged by Debian/Ubuntu, Homebrew, UB Mannheim installer / Chocolatey on Windows | `deu` traineddata, plus about 100 other languages and `osd` for orientation | yes (hOCR `x_wconf`, TSV `conf`) | **chosen** |
| ocrs 0.14.0 (Rust, crates.io metadata checked) | MIT OR Apache-2.0 | linked library on the `rten` runtime | Latin-script model only, no language-specific dictionary | per character in the API, not per word | not chosen: needs separate model downloads (`.rten` files from the author's server), which conflicts with "no network" unless the models are bundled (~10 MB). Its recognition was **not run or measured here (not verified)** |
| PaddleOCR / EasyOCR | Apache-2.0 | Python runtime with PyTorch/Paddle | yes | yes | not chosen: large Python runtime, model downloads |

Tesseract was chosen because:

- it is maintained;
- it is packaged on every target OS;
- it gives word boxes and confidences in a documented format (hOCR);
- languages are installed as plain data files;
- it runs as a separate process, so it can be killed for cancellation.

OpenOCR calls it with an argument list (no shell): `tesseract <page.png> <workdir>/ocr -l <langs> --psm <n> --dpi <d> hocr tsv`.

`OMP_THREAD_LIMIT=1` is set for the child process unless you set it yourself. Measured on this VM under load from other jobs: `en-sans.png` took 0.34 s with one thread, against 1.11 s and 2.83 s with the default OpenMP threads.

### How Tesseract is found

1. A configured path, if one is set. Use the setting "Tesseract program" in Settings, or the environment variable `OPENOCR_TESSERACT`, which takes precedence. If a path is configured, it is the only candidate, and a missing file is reported as "configured program does not exist".
2. Every folder on `PATH` (`tesseract`, or `tesseract.exe` on Windows).
3. Default install folders:
   - **Windows**, in this order:
     - `%ProgramFiles%\Tesseract-OCR\tesseract.exe`
     - `%ProgramW6432%\Tesseract-OCR\tesseract.exe`
     - `%ProgramFiles(x86)%\Tesseract-OCR\tesseract.exe`
     - the literal `C:\Program Files\Tesseract-OCR\tesseract.exe`
     - `%LOCALAPPDATA%\Programs\Tesseract-OCR\tesseract.exe`
   - **macOS:** `/opt/homebrew/bin`, `/usr/local/bin`, `/opt/local/bin`.
   - **Linux:** `/usr/bin`, `/usr/local/bin`.

The first candidate that exists and answers `--version` with a Tesseract version is used; a version older than 4 is reported as "too old" and nothing is recognised. Versions printed as `tesseract v5.4.0.20240606` (UB Mannheim builds) are handled. Installed languages come from `--list-langs`; `osd` and `equ` are not offered as recognition languages. On Windows the process is started with `CREATE_NO_WINDOW`. The full list of searched paths is shown in the app when nothing is found, and by `openocr engine`.

**Language data needed:**

- `eng` and `deu` for English and German. The tests use both.
- `osd` is optional and is needed only for automatic orientation. Without it, that option is disabled and the page is recognised as it is.

On Ubuntu, `tesseract-ocr` pulls in `tesseract-ocr-eng` and `tesseract-ocr-osd`, and `tesseract-ocr-deu` is a separate package. On Windows, the UB Mannheim installer (also used by `choco install tesseract`) installs `eng` and `osd`; `deu` must be selected or copied into `Tesseract-OCR\tessdata`. Every other installed language pack appears in the language list.

Install hints shown by the app and the CLI:

- Debian/Ubuntu: `sudo apt-get install tesseract-ocr tesseract-ocr-eng tesseract-ocr-deu`
- Windows: install Tesseract to `C:\Program Files\Tesseract-OCR`, or put `tesseract.exe` on `PATH`
- macOS: `brew install tesseract tesseract-lang`

## PDF import

Two approaches were evaluated:

- **pdfium-render** would render any PDF page, vector content included. It was rejected because it needs the PDFium shared library at run time. That library is not packaged by the OS and would have to be downloaded or shipped per platform.
- **lopdf**, which extracts the embedded page images, was chosen. A scanned PDF is one image per page, and that image is used at its full resolution without re-rendering.

What is supported:

- The largest image XObject of each page, also inside Form XObjects. If a page has several images, the note "The page has N images; the largest one is used" is shown.
- Filters:
  - `DCTDecode` (JPEG), also behind `FlateDecode`
  - `FlateDecode`, `LZWDecode`, `RunLengthDecode` and unfiltered images in DeviceGray, DeviceRGB, DeviceCMYK, ICCBased (by component count) and Indexed colour spaces, at 1, 2, 4, 8 and 16 bits per component
  - `ImageMask`
  - `/Decode` inversion
  - **CCITT Group 4** (`CCITTFaxDecode`, K < 0): the data is wrapped in an in-memory TIFF and decoded by the `tiff` crate. This is tested with a Group 4 PDF made by ImageMagick.
- Page `/Rotate`. The resolution is computed from the image size and the page's MediaBox.
- Encrypted PDFs are opened only if they open with an empty password.

What is not supported:

| PDF content | Result shown |
|---|---|
| JBIG2, JPEG 2000 (JPX), CCITT Group 3 (K ≥ 0) | "The page image uses the X compression, which is not supported" |
| Pages without any image (born-digital PDFs, vector drawings) | "The PDF page contains no image" |

A page that already has text (for example a PDF written by Tesseract itself) is recognised again from its image, with the note "The PDF page already contains text".

## Searchable PDF

- Written with `pdf-writer`.
- **Page images:**
  - Each page is the aligned page image (after rotation and deskew), stored as JPEG (quality 85 by default, configurable).
  - The page size is pixels × 72 / dpi.
  - The original bytes are not copied into the PDF, because the text boxes refer to the aligned image.
- **Text layer:**
  - Invisible text: text render mode 3.
  - Font: Tesseract's "GlyphLessFont" (`pdf.ttf`, 572 bytes, Apache-2.0, embedded as `crates/openocr-core/assets/glyphless.ttf`), used as a Type0/Identity-H font with an identity ToUnicode map. Any Unicode text is therefore extractable.
  - Each word is placed on its line's baseline and scaled horizontally to its box width.
- **Verification** (independent tools):
  - Text extraction is checked with `lopdf`'s `extract_text` in the unit and integration tests.
  - It is also checked with Poppler's `pdftotext` (24.02.0) in the integration and browser tests, which assert the corrected words, `Größere` and `Gemeindesaal`.
  - `pdfinfo` reports the page count and no errors. `qpdf --check` is run only if qpdf is installed; it was not installed here.

## Building and running

All commands are run from `incubator/openocr` unless noted.

```bash
# library, CLI and tests
cargo test --workspace
cargo run -p openocr-cli -- engine
cargo run -p openocr-cli -- add scan.pdf invoice.png --recognize --lang deu --lang eng
cargo run -p openocr-cli -- list
cargo run -p openocr-cli -- show 1
cargo run -p openocr-cli -- export 1 --format pdf --dir ~/Documents
cargo run -p openocr-cli -- eval crates/openocr-core/tests/fixtures/de-scan.jpg --gt crates/openocr-core/tests/fixtures/de-sans.gt.txt --lang deu

# desktop app
cd app
npm ci
npm run typecheck && npm test && npm run build
npx tauri dev                          # Vite on port 5220
npx tauri build --debug --no-bundle    # debug binary for the native test
```

CLI options for `add`, `recognize` and `eval`:

- `--lang <code>` (repeatable)
- `--psm <1|3|4|5|6|7|11|12|13>`
- `--dpi <n>`, used when the file has no resolution
- `--rotate <quarter turns>`
- `--no-auto-rotate`, `--no-deskew`, `--no-binarize`, `--despeckle`

`openocr engine` exits with code 2 when Tesseract is missing.

Data folder: `%LOCALAPPDATA%\org.openecosystem.openocr` on Windows, `$XDG_DATA_HOME` or `~/.local/share/org.openecosystem.openocr` elsewhere. Override it with `--data` or `OPENOCR_DATA`. It contains:

- `openocr.sqlite3`
- `clipboard/` for pasted images.
- `tmp/` for per-page work folders. These are removed after each page; stale ones are removed when the desktop app starts.

### Tests

| Suite | Command | What it covers |
|---|---|---|
| Unit | `cargo test -p openocr-core --lib` | Levenshtein / CER / WER, TSV and hOCR parsing (entities, nested tags, garbage), OSD output, version and language parsing, deskew angle on synthetic lines, rotation maps, Otsu, despeckle, TIFF/PNG/JPEG resolution, multi-page TIFF, export TXT/JSON, never-overwrite naming, searchable PDF text extraction with `lopdf` |
| Offline fixtures | `cargo test -p openocr-core --test fixtures_offline` | probe and decode every fixture (pages, dpi), deskew angle of the generated skewed pages, Group 4 PDF polarity against the source PNG |
| Pasted images | `cargo test -p openocr-core --test clipboard` | storing, naming, duplicate paste, rejected data (PDF, GIF, broken, too large, bad time) leaves no file, stored copy removed with its document, foreign, changed, renamed or linked files are never deleted, a history database from before this feature. No Tesseract needed |
| DOCX and text | `cargo test -p openocr-core --test docx` | the file is unzipped and parsed again: paragraphs, corrections, escaping, page breaks, language; `text` command; never-overwrite. If LibreOffice is installed, it converts the file to TXT and PDF and the text and page count are checked; otherwise that test prints `SKIPPED`. No Tesseract needed |
| Integration (real Tesseract) | `cargo test -p openocr-core --test real` | every fixture against its reference text with a CER budget; OSD on the rotated page; deskew applied; multi-page TIFF and PDFs; a PDF written by Tesseract imported; hOCR vs TSV from the same run; PDF/TXT/JSON/DOCX export with corrections, a pasted image, `pdftotext`, `pdfinfo`, never-overwrite; missing engine. If Tesseract with `eng`+`deu` is not installed, 8 of the 9 tests print `SKIPPED (Tesseract with eng and deu not installed)` and return (Rust's test harness still counts them as passed); the missing-engine test always runs |
| CLI | `cargo test -p openocr-cli` | help, missing engine exit code 2, add/list/delete without engine, export refused without result, folder import, ipc errors and long ipc arguments from standard input, `eval` (skips without Tesseract) |
| Mock runtime | `cargo test -p openocr-app` | Tauri's mock runtime with the real command handler: missing engine, recognise + correct + export, cancel kills Tesseract and removes the temporary folder. These are **not GUI tests** |
| Vitest | `cd app && npm test` | German has every key with the same placeholders; every key used in the UI and every core error code / engine problem / note has a translation; de-CH / en-GB number and date formats; word box mapping; uncertain-word navigation; path list parsing; choice, size limit and local time of pasted images |
| Browser e2e | `cd app && node e2e/ui.e2e.mjs` (build the CLI first; `SHOTS=<dir>` writes screenshots) | Vite dev server on port 5250 with a dev-only bridge (`/__bridge`, enabled only when `OPENOCR_BRIDGE_DATA` is set) that runs `openocr ipc`. Steps: add files, recognise, check text, confidence and box count, click word ↔ box, correct a word and check the database, export TXT twice (second file gets `(2)`), PDF text via `pdftotext`, JSON content, DOCX content, page and document text on the clipboard, pasting an image with Ctrl+V and with the button, pasting text, removing a pasted image, German document queued with `deu`, OSD rotation, multi-page TIFF paging, PDF pages, text search, missing engine banner and disabled Recognise, German UI with Swiss formats, remove with confirmation, sources unchanged, no console errors |
| Native GUI | `cd app && npx tauri build --debug --no-bundle && xvfb-run -a -s "-screen 0 1280x800x24" node e2e/native.e2e.mjs` (`NATIVE_APP=<binary>` to point at another build) | the built app through WebDriver (`tauri-driver`, port 4540). Steps: engine detected, fixture image imported through the add dialog, recognition in the background worker, text and confidence shown, word click highlights the box, TXT export written and its content checked, source unchanged. Without Tesseract (`OPENOCR_TESSERACT=/nonexistent`) it checks the engine banner and skips the recognition steps |

The fixture paths are set into the add dialog's text field through an input event, not typed key by key. This is an automation workaround that avoids WebDriver typing differences; a user would type or paste the path, or use "Browse…".

### Results of this session

Environment:

- Linux 6.18 VM, 4 vCPU Intel Xeon @ 2.10 GHz, 15 GiB RAM, shared with other build jobs (load average 3–13 during the runs)
- rustc 1.97.0, Node 22.23.5
- Tesseract 5.3.4 with Leptonica 1.82.0 (Ubuntu packages, languages `deu`, `eng`, `osd`)
- Poppler 24.02.0; qpdf not installed

| Suite | Result |
|---|---|
| `cargo test --workspace` | unit 27 passed; offline fixtures 4 passed; integration with Tesseract 8 passed (none skipped); CLI 6 passed; mock runtime 3 passed; 0 failed |
| Integration with `OPENOCR_TESSERACT=/nonexistent/tesseract` | 8 "passed", of which 7 printed `SKIPPED` |
| `npm test` (vitest) | 12 passed |
| `node e2e/ui.e2e.mjs` | 17 passed, 0 failed |
| native GUI under Xvfb (WebKitGTK) | 6 passed, 0 failed; with `OPENOCR_TESSERACT=/nonexistent/tesseract`: 3 passed, 0 failed (recognition steps skipped) |
| `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check`, `npm run typecheck` | clean |
| `cargo check` and `cargo clippy -- -D warnings` with `--target x86_64-pc-windows-msvc` for `openocr-core`, `openocr-cli`, `openocr-app` | clean, but only with a stub C compiler for the bundled SQLite (no Windows SDK here), so the C code was not compiled for Windows. Nothing was run on Windows |

After pasted images, "Copy text" and DOCX export were added (22.12.2026, Linux, Tesseract 5.3.4 from the Ubuntu packages, LibreOffice installed):

| Suite | Result |
|---|---|
| `cargo test --locked --workspace` | unit 29, pasted images 6, DOCX and text 4 (LibreOffice opened the file), offline fixtures 4, concurrent open 1, integration with Tesseract 9 (none skipped), CLI 7, mock runtime 3; 0 failed |
| `npx vitest run` | 15 passed |
| `node e2e/ui.e2e.mjs` | 24 passed, 0 failed |
| native GUI, Windows, Microsoft Word | not run |

## Measurements

The numbers come from the release CLI (`cargo build --release -p openocr-cli`), with `openocr eval … --json` run under `/usr/bin/time -v`. The data folder was fresh for each run, and the environment is as above.

- **CER** = character Levenshtein distance / reference characters.
- **WER** = word Levenshtein distance / reference words.
- Whitespace is collapsed before comparing; nothing else is normalised (case, punctuation and umlauts count).
- "ms" is the CLI's own recognition time for the document (load, preparation, OSD, Tesseract).
- "wall" is the whole process.
- "peak RSS" is the maximum resident set size that GNU time reports for the process tree. It is dominated by the Tesseract child process (see below).

### Fixtures

All fixtures are **generated, not real scans**. `cargo run -p openocr-core --example make_fixtures` renders the reference texts with the DejaVu fonts (`/usr/share/fonts/truetype/dejavu`), using deterministic noise. Re-running it gives identical files.

- `de-scan.jpg` is the "scanned-looking" variant: blur, uneven grey paper, noise, 1.5° skew, 200 dpi, JPEG quality 60.
- `en-g4.pdf` was converted from `en-sans.png` by ImageMagick 6.9.12 (`convert en-sans.png -threshold 50% -density 300 -units PixelsPerInch -compress Group4 en-g4.pdf`).

Results on synthetic pages say little about real scans, phone photos or old print. No real scans were tested.

| File | Content |
|---|---|
| en-sans.png / en-serif.png / en-mono.png | English invoice text, DejaVu Sans / Serif 11 pt / Sans Mono 10 pt, 300 dpi, 2100 px wide |
| de-sans.png | German minutes text with ä ö ü ß and Swiss number `3420.75`, DejaVu Sans 11 pt, 300 dpi |
| en-rot90.png | en-sans turned 90° clockwise |
| en-skew3.png | en-serif turned 3° counter-clockwise |
| de-scan.jpg | de-sans text, "scanned" look (see above) |
| en-noisy.png | DejaVu Sans 9 pt at 200 dpi with 1.2 % salt-and-pepper noise |
| multi.tif | two pages (Deflate): en-sans, de-sans |
| scan.pdf | two pages: JPEG (`DCTDecode`, the de-scan image) and Flate greyscale (en-serif) |
| en-g4.pdf | CCITT Group 4 version of en-sans |

### Default settings

The defaults are auto-rotate, deskew and black-and-white, with no speck removal and `--psm 3`.

| File | Status | char errors | CER | word errors | WER | ms | wall | peak RSS MiB | mean conf |
|---|---|---|---|---|---|---|---|---|---|
| en-sans.png | done | 2/353 | 0.0057 | 1/66 | 0.0152 | 1030 | 1.06 s | 57.4 | 94.3 |
| en-serif.png | done | 2/353 | 0.0057 | 1/66 | 0.0152 | 1005 | 1.04 s | 57.4 | 95.5 |
| en-mono.png | done | 0/353 | 0.0000 | 0/66 | 0.0000 | 1259 | 1.29 s | 57.5 | 95.6 |
| de-sans.png | done | 0/349 | 0.0000 | 0/52 | 0.0000 | 1176 | 1.49 s | 57.6 | 95.8 |
| en-rot90.png | done | 2/353 | 0.0057 | 1/66 | 0.0152 | 1337 | 1.38 s | 57.5 | 94.3 |
| en-skew3.png | done | 2/353 | 0.0057 | 1/66 | 0.0152 | 1149 | 1.20 s | 57.4 | 95.6 |
| de-scan.jpg | done | 0/349 | 0.0000 | 0/52 | 0.0000 | 1203 | 1.22 s | 57.4 | 95.5 |
| en-noisy.png | done | 14/353 | 0.0397 | 18/66 | 0.2727 | 802 | 0.83 s | 57.5 | 82.0 |
| multi.tif (2 pages) | done | 0/702 | 0.0000 | 0/118 | 0.0000 | 2623 | 2.65 s | 57.5 | 95.6 |
| scan.pdf (2 pages) | done | 2/702 | 0.0028 | 1/118 | 0.0085 | 2312 | 2.34 s | 57.5 | 95.5 |
| en-g4.pdf | done | 2/353 | 0.0057 | 1/66 | 0.0152 | 1322 | 1.35 s | 57.5 | 94.7 |

The two character errors on the English pages are the same word in every case: "Please" was read as "Rease" (one substitution and one deletion). It is flagged as uncertain (confidence below 60) in the viewer.

### Other preprocessing settings

Each row shows char errors / CER / ms. Only `en-noisy.png`, `multi.tif` and the OSD timing change notably; the full raw table for all 11 files and all 5 settings is in the section below.

| File | default | `--no-binarize` | `--no-deskew` | `--despeckle` | `--no-auto-rotate` |
|---|---|---|---|---|---|
| en-sans.png | 2 / 0.0057 / 1030 | 1 / 0.0028 / 1084 | 2 / 0.0057 / 1120 | 2 / 0.0057 / 1085 | 2 / 0.0057 / 398 |
| en-rot90.png | 2 / 0.0057 / 1337 | 1 / 0.0028 / 1089 | 2 / 0.0057 / 971 | 2 / 0.0057 / 1239 | 2 / 0.0057 / 469 |
| en-skew3.png | 2 / 0.0057 / 1149 | 2 / 0.0057 / 1179 | 2 / 0.0057 / 1183 | 2 / 0.0057 / 1347 | 2 / 0.0057 / 514 |
| de-scan.jpg | 0 / 0.0000 / 1203 | 0 / 0.0000 / 973 | 0 / 0.0000 / 981 | 0 / 0.0000 / 1007 | 0 / 0.0000 / 349 |
| en-noisy.png | 14 / 0.0397 / 802 | 16 / 0.0453 / 819 | 14 / 0.0397 / 946 | **2 / 0.0057 / 910** | 14 / 0.0397 / 300 |
| multi.tif | 0 / 0.0000 / 2623 | 4 / 0.0057 / 2511 | 0 / 0.0000 / 2480 | 0 / 0.0000 / 2454 | 0 / 0.0000 / 1193 |

What this shows, for these synthetic pages only:

- **Speck removal** brings the noisy page from CER 0.0397 to 0.0057 (WER 0.2727 to 0.0152), while the clean pages stay unchanged. It is still optional (off by default) because on real scans it can remove dots and punctuation; this was not measured on real scans.
- **Deskew** made no measurable difference at 3° and 1.5° skew; Tesseract tolerates small angles on these pages. The measured angles are exact (3.00° and 1.50°; offline test).
- **Orientation detection (OSD)** costs about 0.6–0.9 s per page here. With `--no-auto-rotate` the 90° page was still read correctly, because Tesseract's own layout analysis in `--psm 3` coped with this one rotated text block. OSD is kept on by default for pages that are upside down or mixed; that case was not measured.
- **Black and white (Otsu)** vs greyscale: mixed (±1–4 character errors).

### Raw benchmark output

One line per run, from the benchmark script.

Columns: setting | file | status | char errors/chars | CER | word errors/words | WER | ms | wall (m:ss) | peak RSS MiB | mean conf

```
| default | en-sans.png | done | 2/353 | 0.0057 | 1/66 | 0.0152 | 1030 | 0:01.06 | 57.4 | 94.3 |
| default | en-serif.png | done | 2/353 | 0.0057 | 1/66 | 0.0152 | 1005 | 0:01.04 | 57.4 | 95.5 |
| default | en-mono.png | done | 0/353 | 0.0000 | 0/66 | 0.0000 | 1259 | 0:01.29 | 57.5 | 95.6 |
| default | de-sans.png | done | 0/349 | 0.0000 | 0/52 | 0.0000 | 1176 | 0:01.49 | 57.6 | 95.8 |
| default | en-rot90.png | done | 2/353 | 0.0057 | 1/66 | 0.0152 | 1337 | 0:01.38 | 57.5 | 94.3 |
| default | en-skew3.png | done | 2/353 | 0.0057 | 1/66 | 0.0152 | 1149 | 0:01.20 | 57.4 | 95.6 |
| default | de-scan.jpg | done | 0/349 | 0.0000 | 0/52 | 0.0000 | 1203 | 0:01.22 | 57.4 | 95.5 |
| default | en-noisy.png | done | 14/353 | 0.0397 | 18/66 | 0.2727 | 802 | 0:00.83 | 57.5 | 82.0 |
| default | multi.tif | done | 0/702 | 0.0000 | 0/118 | 0.0000 | 2623 | 0:02.65 | 57.5 | 95.6 |
| default | scan.pdf | done | 2/702 | 0.0028 | 1/118 | 0.0085 | 2312 | 0:02.34 | 57.5 | 95.5 |
| default | en-g4.pdf | done | 2/353 | 0.0057 | 1/66 | 0.0152 | 1322 | 0:01.35 | 57.5 | 94.7 |
| no-binarize | en-sans.png | done | 1/353 | 0.0028 | 1/66 | 0.0152 | 1084 | 0:01.11 | 57.6 | 94.5 |
| no-binarize | en-serif.png | done | 2/353 | 0.0057 | 1/66 | 0.0152 | 1159 | 0:01.19 | 57.5 | 95.4 |
| no-binarize | en-mono.png | done | 0/353 | 0.0000 | 0/66 | 0.0000 | 985 | 0:01.01 | 57.6 | 95.7 |
| no-binarize | de-sans.png | done | 0/349 | 0.0000 | 0/52 | 0.0000 | 1130 | 0:01.15 | 57.2 | 95.8 |
| no-binarize | en-rot90.png | done | 1/353 | 0.0028 | 1/66 | 0.0152 | 1089 | 0:01.12 | 57.5 | 94.5 |
| no-binarize | en-skew3.png | done | 2/353 | 0.0057 | 1/66 | 0.0152 | 1179 | 0:01.20 | 57.6 | 95.4 |
| no-binarize | de-scan.jpg | done | 0/349 | 0.0000 | 0/52 | 0.0000 | 973 | 0:01.00 | 57.5 | 95.8 |
| no-binarize | en-noisy.png | done | 16/353 | 0.0453 | 21/66 | 0.3182 | 819 | 0:00.85 | 57.5 | 77.3 |
| no-binarize | multi.tif | done | 4/702 | 0.0057 | 4/118 | 0.0339 | 2511 | 0:02.54 | 57.6 | 95.0 |
| no-binarize | scan.pdf | done | 2/702 | 0.0028 | 1/118 | 0.0085 | 2436 | 0:02.46 | 57.5 | 95.5 |
| no-binarize | en-g4.pdf | done | 2/353 | 0.0057 | 1/66 | 0.0152 | 1487 | 0:01.51 | 57.5 | 94.7 |
| no-deskew | en-sans.png | done | 2/353 | 0.0057 | 1/66 | 0.0152 | 1120 | 0:01.15 | 57.5 | 94.3 |
| no-deskew | en-serif.png | done | 2/353 | 0.0057 | 1/66 | 0.0152 | 1047 | 0:01.07 | 57.5 | 95.5 |
| no-deskew | en-mono.png | done | 0/353 | 0.0000 | 0/66 | 0.0000 | 1210 | 0:01.23 | 57.6 | 95.6 |
| no-deskew | de-sans.png | done | 0/349 | 0.0000 | 0/52 | 0.0000 | 1196 | 0:01.22 | 57.5 | 95.8 |
| no-deskew | en-rot90.png | done | 2/353 | 0.0057 | 1/66 | 0.0152 | 971 | 0:01.00 | 57.5 | 94.3 |
| no-deskew | en-skew3.png | done | 2/353 | 0.0057 | 1/66 | 0.0152 | 1183 | 0:01.21 | 57.6 | 95.5 |
| no-deskew | de-scan.jpg | done | 0/349 | 0.0000 | 0/52 | 0.0000 | 981 | 0:01.01 | 57.5 | 96.0 |
| no-deskew | en-noisy.png | done | 14/353 | 0.0397 | 18/66 | 0.2727 | 946 | 0:00.97 | 57.5 | 82.0 |
| no-deskew | multi.tif | done | 0/702 | 0.0000 | 0/118 | 0.0000 | 2480 | 0:02.51 | 57.6 | 95.6 |
| no-deskew | scan.pdf | done | 2/702 | 0.0028 | 1/118 | 0.0085 | 2424 | 0:02.45 | 57.6 | 95.8 |
| no-deskew | en-g4.pdf | done | 2/353 | 0.0057 | 1/66 | 0.0152 | 1024 | 0:01.05 | 57.4 | 94.7 |
| despeckle | en-sans.png | done | 2/353 | 0.0057 | 1/66 | 0.0152 | 1085 | 0:01.11 | 57.6 | 94.3 |
| despeckle | en-serif.png | done | 2/353 | 0.0057 | 1/66 | 0.0152 | 1246 | 0:01.27 | 57.5 | 95.5 |
| despeckle | en-mono.png | done | 0/353 | 0.0000 | 0/66 | 0.0000 | 1179 | 0:01.24 | 57.4 | 95.6 |
| despeckle | de-sans.png | done | 0/349 | 0.0000 | 0/52 | 0.0000 | 1324 | 0:01.35 | 57.6 | 95.8 |
| despeckle | en-rot90.png | done | 2/353 | 0.0057 | 1/66 | 0.0152 | 1239 | 0:01.27 | 57.5 | 94.3 |
| despeckle | en-skew3.png | done | 2/353 | 0.0057 | 1/66 | 0.0152 | 1347 | 0:01.37 | 57.5 | 95.6 |
| despeckle | de-scan.jpg | done | 0/349 | 0.0000 | 0/52 | 0.0000 | 1007 | 0:01.03 | 57.4 | 95.5 |
| despeckle | en-noisy.png | done | 2/353 | 0.0057 | 1/66 | 0.0152 | 910 | 0:00.93 | 57.5 | 94.7 |
| despeckle | multi.tif | done | 0/702 | 0.0000 | 0/118 | 0.0000 | 2454 | 0:02.48 | 57.5 | 95.6 |
| despeckle | scan.pdf | done | 2/702 | 0.0028 | 1/118 | 0.0085 | 2192 | 0:02.22 | 57.5 | 95.5 |
| despeckle | en-g4.pdf | done | 2/353 | 0.0057 | 1/66 | 0.0152 | 1008 | 0:01.04 | 57.5 | 94.7 |
| no-auto-rotate | en-sans.png | done | 2/353 | 0.0057 | 1/66 | 0.0152 | 398 | 0:00.42 | 40.8 | 94.3 |
| no-auto-rotate | en-serif.png | done | 2/353 | 0.0057 | 1/66 | 0.0152 | 566 | 0:00.60 | 40.4 | 95.5 |
| no-auto-rotate | en-mono.png | done | 0/353 | 0.0000 | 0/66 | 0.0000 | 418 | 0:00.45 | 41.3 | 95.6 |
| no-auto-rotate | de-sans.png | done | 0/349 | 0.0000 | 0/52 | 0.0000 | 421 | 0:00.45 | 38.7 | 95.8 |
| no-auto-rotate | en-rot90.png | done | 2/353 | 0.0057 | 1/66 | 0.0152 | 469 | 0:00.49 | 40.3 | 94.0 |
| no-auto-rotate | en-skew3.png | done | 2/353 | 0.0057 | 1/66 | 0.0152 | 514 | 0:00.54 | 41.9 | 95.6 |
| no-auto-rotate | de-scan.jpg | done | 0/349 | 0.0000 | 0/52 | 0.0000 | 349 | 0:00.37 | 36.4 | 95.5 |
| no-auto-rotate | en-noisy.png | done | 14/353 | 0.0397 | 18/66 | 0.2727 | 300 | 0:00.32 | 36.9 | 82.0 |
| no-auto-rotate | multi.tif | done | 0/702 | 0.0000 | 0/118 | 0.0000 | 1193 | 0:01.22 | 56.6 | 95.6 |
| no-auto-rotate | scan.pdf | done | 2/702 | 0.0028 | 1/118 | 0.0085 | 1100 | 0:01.13 | 53.7 | 95.5 |
| no-auto-rotate | en-g4.pdf | done | 2/353 | 0.0057 | 1/66 | 0.0152 | 812 | 0:00.84 | 40.8 | 94.7 |
```

### A4 page and memory

**A4 composite.** This is a 2480×3508 px page at 300 dpi, made only for timing with ImageMagick: the four clean text strips placed on an A4 canvas. It is also generated, not a scan.

| Run | Result |
|---|---|
| `openocr eval a4.png --lang eng --lang deu` | CER 0.0035 (5/1411), WER 0.0200 (5/250), 3364 ms, wall 3.41 s, peak RSS 102.6 MiB |
| the same with `--no-auto-rotate` | 2557 ms, wall 2.59 s, peak RSS 102.8 MiB |
| `tesseract a4.png … -l eng+deu hocr tsv` alone (`OMP_THREAD_LIMIT=1`) | wall 1.76 s, peak RSS 84.2 MiB |

**Memory by process.** Peak RSS was measured with GNU time for each process on its own:

| Process | Peak RSS |
|---|---|
| Tesseract recognition alone, en-sans.png | 40.9 MiB (0.34 s) |
| Tesseract recognition alone, multi.tif page | 41.4 MiB |
| Tesseract OSD alone, en-sans.png | 57.6 MiB (0.58 s) |
| CLI `add` of three files (no OCR) | 16.4 MiB |
| CLI `export pdf` of the two-page TIFF result (no OCR child) | 11.0 MiB, 0.03 s |

The tree peak of about 57 MiB in the tables above is therefore the OSD run. The CLI's own peak during preprocessing was not separated from its children (not measured).

**Output PDF.** The searchable PDF of the two-page TIFF:

- 219'297 bytes
- `pdfinfo`: 2 pages, 504 × 121.44 pt, not encrypted, no errors
- `pdftotext` returns the recognised text

## Desktop app

### Screenshots

These are **browser screenshots** (Chromium through Playwright, desktop UI with the CLI bridge), not screenshots of the native window, except where noted. They are in `docs/screenshots/`:

- `openocr-light-1280.png`: light theme, 1280×720
- `openocr-dark-1280.png`, `-1920.png`, `-2560.png`, `-3440.png`, `-3840.png`: dark theme at 1280×720, 1920×1080, 2560×1440, 3440×1440 and 3840×2160
- `openocr-de-properties-1280.png`: German UI, properties of a two-page PDF
- `openocr-de-copy-1280.png`: German UI, dark theme, "Copy text" menu
- `openocr-export-1280.png`: export dialog
- native window under Xvfb (WebKitGTK), from the native test (taken before "Paste image" and "Copy text" were added):
  - `openocr-native-linux-webdriver.png` (WebDriver screenshot)
  - `openocr-native-linux-xvfb.png` (screen grab)

### Layout

- **Toolbar:** Add documents (Ctrl+O), Paste image (Ctrl+V), Recognise (F5), Cancel (Esc), Export (Ctrl+E), Copy text (Ctrl+Shift+C; a small menu if the document has several pages), search (Ctrl+F), settings.
- **Left pane:** document table with pages, status and mean confidence. It has a status filter and a context menu (recognise, cancel, export as PDF/DOCX/TXT/JSON, copy text, copy path, remove; Delete key).
- **Centre:** the page viewer.
  - Page navigation: PgUp/PgDn.
  - Image choice: Original / Aligned / OCR input.
  - Zoom: Ctrl +/−/0, Fit.
  - Word boxes toggle.
- **Right pane:** two tabs.
  - **Text:** page confidence, word count, uncertain and corrected words, the text with per-word confidence colouring, undo, and copy.
  - **Properties:** file, type, size, resolution and its source, rotation, OSD result, skew angle, Otsu threshold, specks removed, duration and the recognition options for re-running.
- **Status bar:** engine version and languages, progress of the running document, document count and data folder.

Panes are resizable, and the UI has light and dark themes. It is translated into German (de-CH: `03.12.2026`, `1’234.50`) and English (en-GB).

Values that are not available are shown as "–" or with the reason, for example an assumed resolution (marked "assumed"), OSD not installed, or a page that is not supported.

## Security considerations

- **No network:**
  - The core has no network code.
  - The Tauri window's CSP only allows `self`, `data:` images and the IPC endpoint.
  - The capability file grants only `core:default`. File dialogs are opened by Rust commands, and the web view has no file system API.
- **Tesseract runs as a separate process:**
  - It is started with an argument list (no shell) and stdin closed.
  - A per-page timeout applies (default 600 s), and the process is killed on cancel or timeout.
  - It only sees the temporary page image, never the original file.
- **The configured Tesseract path is executed.** Only the local user can set it, through Settings or `OPENOCR_TESSERACT`. OpenOCR first checks that it answers `--version` with a Tesseract version before using it for recognition.
- **Untrusted input files:**
  - Limits: 512 MiB per file, 120 megapixels per page, 512 MiB per decompressed PDF stream, decoder allocation limits for PNG/JPEG/TIFF.
  - PDFs are parsed by `lopdf`; no JavaScript or fonts in them are processed.
  - Decoding errors are reported per page, and the other pages continue.
- **Files:**
  - Imported files are only read.
  - The only image files OpenOCR deletes are its own copies of pasted images. A copy is deleted only if the document was created by pasting, the file is a regular file (no link) directly in the `clipboard` folder, its name has the form OpenOCR writes, its size and modification time are unchanged and no other document uses it. Otherwise it is kept and the app shows its path.
  - A pasted image is decoded completely before it is stored; its name is built by the core from checked numbers, not taken from the clipboard.
  - Exports use create-new semantics: an existing file is never replaced, and the target folder must be absolute and exist.
  - Temporary page folders are created with `tempfile` in the data folder and deleted after each page, on cancel and at start-up.
- **Database:**
  - SQLite with parameterised queries only.
  - Word corrections are limited to 500 characters without control characters.
- **No admin rights, no drivers, no telemetry.**

## Known limitations

- PDFs: only embedded images (see the table above). Vector or born-digital pages are not rendered; JBIG2, JPX and CCITT G3 are not decoded.
- One document is recognised at a time; pages are processed one after another.
- **Cancellation:**
  - Cancel takes effect immediately for Tesseract.
  - The image preparation steps (decode, deskew, rotation) are not interrupted inside a step. Cancel takes effect at the next step boundary; how long that takes for large pages was not measured.
- The searchable PDF contains the aligned, re-encoded JPEG page image, not the original image bytes.
- Recognising a document again discards its corrections.
- Deskew covers ±15°. Pages with several differently skewed regions get one angle.
- Search in recognised text is a plain substring match (no stemming, no fuzzy search).
- "Paste image" (the button) needs the permission of the web view to read the clipboard; if it is refused, the app points to Ctrl+V. Pasting was tested in Chromium only, not in the WebView2 or WebKitGTK window.
- Pasted images are not cleaned up if the history database is deleted by hand or the document is removed with an older OpenOCR.
- **Accuracy:** only measured on generated fixtures (above). No real scans, photos, old typefaces or Fraktur were tested.
- **Windows:**
  - Code paths are compile-checked only (see Results).
  - CI installs Tesseract with Chocolatey and checks `eng`/`deu` by SHA-256 (`.github/scripts/windows-deps.ps1`), but no Windows run happened in this session.
  - Whether `osd` is present after the Chocolatey install was not verified. The OSD integration test prints `SKIPPED` without it.
- macOS was not built or tested.

## Licence and attribution

OpenOCR is licensed under Apache-2.0 (see `LICENSE`).

| Component | Licence | Use |
|---|---|---|
| Tesseract OCR (external program, not bundled) | Apache-2.0 | recognition engine |
| Tesseract `pdf.ttf` GlyphLessFont (bundled as `assets/glyphless.ttf`) | Apache-2.0, © Google / Tesseract contributors | invisible text layer font |
| DejaVu fonts (used only to generate the test fixtures; the fonts themselves are not in the repository) | Bitstream Vera licence + public domain changes (DejaVu licence, redistribution allowed) | fixture rendering |
| rusqlite 0.43 / libsqlite3-sys (bundled SQLite, public domain) | MIT | history database |
| image 0.25, png, zune-jpeg | MIT OR Apache-2.0 (zune-jpeg also Zlib) | image decoding |
| imageproc 0.27 | MIT | Otsu, median filter, rotation helpers |
| tiff 0.11, fax | MIT | TIFF and CCITT G4 decoding |
| lopdf 0.48 | MIT | PDF reading |
| pdf-writer 0.15 | MIT OR Apache-2.0 | searchable PDF writing |
| quick-xml 0.42 | MIT | hOCR parsing, escaping in DOCX files |
| zip 9.10 | MIT | DOCX writing |
| flate2, weezl, base64, serde, serde_json, clap, anyhow, tempfile | MIT OR Apache-2.0 | |
| ab_glyph 0.2 (dev only) | Apache-2.0 | fixture generator |
| Tauri 2.13, tauri-plugin-dialog | Apache-2.0 OR MIT | desktop shell |
| React 19, Vite 8, Vitest 5 | MIT | UI and tests |
| TypeScript 5.9, Playwright 1.63 | Apache-2.0 | build and tests |
| OpenUI (`incubator/openui`) | Apache-2.0 | shared CSS and React components |

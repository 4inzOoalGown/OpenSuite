<div align="center">

<sub>**English** · [Deutsch](README.md) · [Español](README.es.md) · [Français](README.fr.md)</sub>

<img src="build/icon.png" alt="" width="96">

# OpenSuite

**26 tools for planning, files, engineering and 3D in one launcher. Runs from a USB stick, no installation.**

[![Release](https://img.shields.io/github/v/release/4inzOoalGown/OpenSuite?style=flat-square&color=c8834f)](https://github.com/4inzOoalGown/OpenSuite/releases/latest)
[![Web app](https://img.shields.io/badge/web%20app-open%20in%20browser-c8834f?style=flat-square)](https://4inzooalgown.github.io/OpenSuite/)
[![Windows portable](https://img.shields.io/badge/Windows-portable-0078D6?style=flat-square)](#download)
[![License: GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-lightgrey?style=flat-square)](#license)

<a href="https://4inzooalgown.github.io/OpenSuite/"><img src="docs/screenshot.png" alt="The OpenSuite library: the file converter shown as a rating plate, the programs grouped by area below it" width="860"></a>

</div>

OpenSuite works like a game launcher: open the library, pick a program, hit **Start**, and it opens in its own window. All programs share one design and one set of settings.

> The app itself is in German, and several tools follow Swiss standards (NIN).

- **Portable:** copy the `OpenSuite` folder to a USB stick and start `OpenSuite.exe`. No installation; all data (settings, luminaire library) lives in the `Daten` folder next to it.
- **One Electron for every program:** each program runs as its own window inside the same app. That saves about 250 MB per program compared with separate desktop apps.
- **Web app:** [4inzooalgown.github.io/OpenSuite](https://4inzooalgown.github.io/OpenSuite/) runs in the browser and on phones, can be installed ("Add to Home Screen") and then works offline.
- **In the browser too:** the library and the file converter run without installing anything. The four standalone pages open in a new tab; the Lichtplaner needs the desktop app for now.

## The programs

| Area | Program | What it does |
|---|---|---|
| Files | **File converter** | Images, audio/video, documents, data, CAD (PDF/SVG → DXF), 3D ([details](#file-converter-openconvert)) |
| Files | **Folder templates** | Project folders from your own template, straight onto the stick |
| Files | **Documents** | PDF: sort, rotate, delete, merge and split pages, blank page, text (Helvetica/Times/Courier, bold), note, pen, highlighter, line, arrow, rectangle, ellipse, stamp, signature drawn or as an image, page numbers, watermark, forms, zoom, undo |
| Files | **NAS & data** | Browse, upload and download over WebDAV (from anywhere); map a network drive; credentials encrypted |
| Files | **Data recovery** ([details](#data-recovery-openrecover)) | Find deleted files on hard drives, SSDs, USB sticks and in disk images: NTFS, FAT12/16/32, exFAT, ext2/3/4 with names and folders, deep scan for more than 30 file types, lost partitions, disk image with a bad-sector map, recovery only to a different drive, report with SHA-256. Read-only, never writes to the source |
| Plan & build | **Lichtplaner** ([OPENLUX](https://github.com/4inzOoalGown/OPENLUX), a project of its own) | Lighting calculation with DWG/DXF, LDT/IES, radiosity, UGR |
| Plan & build | **Lighting calculation**, **lighting planner** | standalone calculation pages |
| Plan & build | **Drawing** | 2D CAD: line, polyline, rectangle, circle, arc, text, dimensions, layers, snapping, parallel snap (same length, aligned), ortho, typed dimensions, DXF/PDF/SVG |
| Plan & build | **Cable tray planner** | Cable trays from point to point on a floor plan (IFC storey, DXF/DWG, PDF or image underneath, snaps to wall corners), corner piece or bend per corner, width/height, detours down or up, 3D view, bill of materials with fittings, couplers, hangers, fill level, DXF/DWG |
| Plan & build | **Construction site** | Defects and open items per site with photos (iPhone too), location, company, due date, status, overdue; marker on the plan; PDF list per company, CSV, share as ZIP |
| Plan & build | **IFC models** | IFC2x3/IFC4 in 3D, storeys, element types and IFC layers on/off, hide or isolate single elements, pull storeys apart, X-ray, properties, section, measuring, quantities as CSV |
| Engineering | **Calculations** | Cable and protection according to NIN 2020 (Ib ≤ In ≤ Iz, installation method, temperature, grouping, comparison of every cross-section), voltage drop (DC too, with reactance), short circuit and disconnection, power and compensation, RLC, conduit/trunking fill, motor current, heating, water heater, energy, battery, LED, each with the working shown |
| Engineering | **KNX studio** | Read ETS projects (.knxproj) and CSV, edit group addresses and export them for ETS, operate the installation via a KNX IP interface (lights, dimmers, blinds, scenes, temperature), group monitor; simulation without an installation |
| Engineering | **Circuits** | Simulate control circuits in a circuit diagram: push buttons, contactors, self-holding, interlocking, timer relays, motor protection, limit switches |
| Engineering | **PC analysis** | CPU, motherboard, RAM, graphics, SSDs, load per core, programs by usage, network/drive throughput, NVIDIA live (temperature, load, power, memory); as administrator also SSD temperature, wear, power-on hours and errors |
| Engineering | **Schematic generator** | standalone planning page |
| Everyday | **QR codes** | with a picture in the code, logo, colours, Wi-Fi, contact, readability check |
| Everyday | **Exam trainer** *(work in progress)* | Adaptive practice (weak topics more often), timed exam simulation with grade, error analysis and progress; the question collection is private and not included |
| Everyday | **Notes** | notes with checklists, pinning, colours, saved as Markdown |
| Everyday | **Project checklists** | one list per project (templates for new build/renovation/PV with safety certificate, installation notice …), done/not applicable, due dates, notes, archive, PDF, project folder from a folder template |
| Everyday | **Site photos** | sort and number photos by capture date (`{Project}_{No}_{Date}`), rename or copy, stamp the date onto the picture, shrink (EXIF kept), undo; **photo report** as PDF (1, 2, 4 or 6 photos per page, number, capture time, remark); iPhone photos (HEIC) |
| Everyday | **Network** | find devices on the network (IP, name, manufacturer, open services), ping with history, check ports, Wake-on-LAN, traceroute, DNS |
| Everyday | **Speech to text** | dictate or drop in audio/video, offline with whisper.cpp, technical terms, TXT/SRT, as a note; a more accurate model can be downloaded; **minutes (AI)**: summary, decisions, action items and open questions with a local language model |
| 3D | **3D printing** | basic shapes, holes, templates, drop in STL/OBJ/3MF/STEP/IGES, export STL/3MF, "Print" opens the slicer (Bambu Studio, OrcaSlicer, PrusaSlicer, Cura) |
| 3D | **3D scanning** | view point clouds and scans (PLY, XYZ, PTS, LAS, OBJ, STL, GLB), measure, set the scale, thin out; **photos → 3D**: point cloud or dense textured 3D mesh (COLMAP + OpenMVS; with NVIDIA, OpenMVS runs on the graphics card) |
| 3D | **PCB holder** | Holder with standoffs for a circuit board: dimensions and holes (table or double-click, draggable), pilot or through hole, nut trap, rounded corners, templates (Raspberry Pi, Arduino), checks with suggested fix, STL/3MF/OpenSCAD, slicer |

## Download

**[Releases](https://github.com/4inzOoalGown/OpenSuite/releases/latest)** has the portable version as `OpenSuite-Portable-<version>.zip`. Unzip it, copy the `OpenSuite` folder to a USB stick or anywhere else, and start `OpenSuite.exe`.

Or skip the download and open the **[web app](https://4inzooalgown.github.io/OpenSuite/)**.

## New in 0.9

- **Five new programs:** cable tray planner, construction site (defects and open items), KNX studio, PCB holder and exam trainer (work in progress, with your own private question collection).
- **Cable tray planner:** floor plan from IFC (section per storey, building in 3D), DXF/DWG, PDF or image; points snap to wall corners. Corner piece or bend per corner, detours under or over obstacles, rising and falling bends, tees, bill of materials, fill level, DXF/DWG.
- **Trace plans:** scans, phone photos and scanned PDFs become DXF with one line per stroke (instead of two outlines); shadows and noise are evened out, scale and dpi are correct.
- **Save as DWG** in the file converter and the cable tray planner (desktop app, GNU LibreDWG).
- **KNX studio:** KNXnet/IP tunnelling, interface search, group monitor, operation per room, simulation; read ETS projects and CSV, export for ETS.
- **PCB holder:** taken over from a separate tool and extended (nut trap, rounded corners, templates, 3MF, slicer). STL checked: watertight, holes exact, sliced in Bambu Studio.

<details>
<summary><b>New in 0.8</b></summary>

- **Calculations now includes the Elektroplaner toolbox:** cable and protection according to NIN 2020 (Ib ≤ In ≤ Iz, installation method, ambient temperature, grouping, comparison of every cross-section), voltage drop (DC and aluminium too, with reactance), short circuit and disconnection (separate PE cross-section), power and compensation, RLC. Same tables and formulas as the toolbox, checked against it in 16 cases: the result and every step identical. The separate toolbox tile is gone.
- **New design:** enclosure colours like a switch cabinet (RAL 7035 light, RAL 7016 dark), copper only for actions, the five areas in the wire colours (files brown, plan & build black, engineering grey, everyday blue, 3D green-yellow). The library shows the selected program as a rating plate, with the programs below on one rail per area. Typeface Barlow / Barlow Semi Condensed (bundled).

</details>

<details>
<summary><b>New in 0.7</b></summary>

- **iPhone photos (HEIC/HEIF)** in the file converter (→ JPG/PNG/PDF, camera data kept in the JPG) and in site photos (capture date, stamping, shrinking). libheif as WebAssembly.
- **Photo report (PDF)** in site photos: a remark per photo in the list, selection by tick box, title, author, 1/2/4/6 photos per page. Saved in the photo folder.
- **Dictation** straight into notes (at the cursor) and checklists (new item, or a note on an item), offline with whisper.cpp.
- **DWG** (AutoCAD) in the file converter (→ PDF, DXF, SVG, PNG) and in the drawing program. LibreDWG turns DWG into DXF, then the same reader as for DXF takes over (layers, colours, blocks, text). Plans in metres are fitted correctly.
- **Summarise a meeting:** llama.cpp (Vulkan: NVIDIA, AMD, Intel; otherwise the CPU) with Qwen3.5-4B (2.9 GB, downloaded once). Minutes with summary, topics, decisions, action items (tickable as a note) and open questions. Long meetings are read in parts. RTX 5090: about 8 s; CPU (Ryzen 7 7800X3D): about 90 s.
- **Drawing: parallel snap.** A line almost parallel to an existing one becomes exactly parallel and snaps to the same length or flush with its start/end (dashed guide line, hint at the cursor).
- **Web app** on GitHub Pages, installable, offline (the service worker stores every part of the programs except ffmpeg for videos, which comes when needed), phone layout.

</details>

## File converter (OpenConvert)

| From | To |
|---|---|
| Images: PNG, JPG, WEBP, GIF, BMP, ICO, TIFF, AVIF, SVG | PNG, JPG, WEBP, GIF, BMP, ICO (several sizes), TIFF, PDF; **trace** to SVG and DXF |
| Video: MP4, MKV, WEBM, MOV, AVI, FLV, WMV, M4V, MPG, TS, 3GP | MP4 (H.264), WEBM, MKV, MOV, AVI, animated GIF, audio track as MP3, WAV, OGG, FLAC, M4A, OPUS |
| Audio: MP3, WAV, OGG, FLAC, M4A, AAC, OPUS, WMA, AIFF, AMR | MP3, WAV, OGG, FLAC, M4A, OPUS, AAC |
| PDF | PNG/JPG (one file per page), text, **DXF**, SVG, re-saved; **merge** several PDFs and images **into one PDF** |
| PDF (scanned too), scan or photo of a plan | **DXF as lines** (one line per stroke, filled areas as outlines, true to scale), in the desktop app also **DWG** |
| Word (DOCX), Markdown, HTML, text | PDF, HTML, Markdown, text |
| Data: Excel (XLSX/XLS), Calc (ODS), CSV, TSV, JSON, YAML, XML, TOML | any to any, plus HTML and Markdown tables |
| CAD: DXF | SVG, PDF (fitted to A3), PNG, JPG |
| CAD: SVG | DXF (lines, circles, text, transforms) |
| 3D: STL, OBJ, PLY, GLB, GLTF, 3MF | STL, OBJ, PLY, GLB |

Adjustable: maximum width/height, image quality, video quality, audio bitrate, GIF frame rate, PDF resolution, CSV separator (default `;` for Excel in Switzerland/Germany), CAD scale, keeping text and fills, colours when tracing.

<details>
<summary><b>PDF → DXF</b></summary>

- Reads the real vectors of a PDF from CAD and drawing programs: lines, polylines, curves (as a fine polyline), rectangles and text with height and rotation. Line colours become CAD colours.
- Unit: millimetres. With **scale 1:x** a plan is converted into real dimensions (1:100 → a 70.6 mm line becomes 7056 mm).
- Multi-page PDF → one DXF per page. Format DXF R12 (ASCII); opens in AutoCAD, BricsCAD, LibreCAD, DraftSight, QCAD and the Lichtplaner.
- **Scans** contain no lines, only a picture. Then go PDF → PNG first and PNG → DXF (trace) after. Tracing produces outlines (a line becomes a narrow area) and is only as accurate as the scan.

</details>

<details>
<summary><b>Browser or desktop</b></summary>

| | Browser | Desktop app |
|---|---|---|
| Audio/video | ffmpeg.wasm (loaded with the first video, about 30 MB), slower, up to about 1.8 GB | real ffmpeg, fast, no size limit |
| DOCX/Markdown/HTML → PDF | simple layout (headings, paragraphs, lists, tables as text) | exact, through Chromium's printing |
| Saving | download, several as a ZIP | straight into a folder (chosen in the settings), nothing is overwritten |

</details>

## In detail

<details>
<summary><b>Folder templates</b></summary>

Write the folder structure as indented text (one line per folder, indent = subfolder, `a/b` works too), with the placeholders `{Nr}`, `{Name}`, `{Kunde}`, `{Jahr}`, `{Datum}` (number, name, customer, year, date). Enter the project number and name, then **create folders**. In the portable version the folder ends up next to the `OpenSuite` folder, so on the stick it's right on the drive, ready to drag onto the PC. Existing folders are only added to, nothing is overwritten. Invalid Windows names (`CON`, `:` and so on) are defused, and `../` can't escape the target folder. In the browser: pick a folder (Chrome, Edge) or get a ZIP.

</details>

<details>
<summary><b>QR codes</b></summary>

Content: link, text, Wi-Fi, contact (vCard), email, phone. Styling: squares, rounded or round dots, square, rounded or round corners, your own colours, transparent background, margin. **Picture in the code:** the picture fills the code, the data modules sit on top as small dots, and the finder patterns stay solid (error correction set to H automatically). Logo in the middle. Save as PNG (1024 or 2048 px) or SVG, or copy to the clipboard. The Wi-Fi password is never stored.

The app reads every code back itself (jsQR, at two phone-like resolutions) and shows "easy to read", "borderline" or "not readable". Tested: classic, rounded, picture in the code (dot size 30 to 60 %) and a logo up to 30 % read well; a low-contrast code is correctly flagged as not readable. Round dots on very long links come out "borderline". Still test with a phone before printing.

</details>

<details id="data-recovery-openrecover">
<summary><b>Data recovery (OpenRecover)</b></summary>

**Source:** in the desktop app every hard drive, SSD, USB stick and memory card with its partitions, drive letters, SSD/HDD, bus and system disk; also raw disk images (`.img`, `.dd`, `.raw`). In the browser only disk images, because browsers may not read drives.

**Read-only:** every source is opened with `O_RDONLY`, there is no write command for sources, nothing is formatted, repaired or changed in the partition table. A destroyed boot sector is only replaced by its backup copy while reading. On Windows, Linux and macOS, reading drives needs administrator rights: on request OpenRecover starts a small helper (`electron/recover-helper.cjs`) with admin rights that can only open and read drives; the rest of the app keeps running without admin rights. The helper connects over `127.0.0.1` with a one-time key and exits with the app. It is started through the UAC prompt on Windows, through `pkexec` on Linux and through the system password prompt (`osascript`) on macOS. If macOS still refuses to read, OpenSuite needs Full Disk Access.

**Quick scan** reads the file system itself: NTFS (MFT with fixups, data runs, extension records, orphaned files, $MFTMirr as fallback), FAT12/16/32 (long names, deleted folders, lost first character via the LFN checksum), exFAT (entry sets with checksum, NoFatChain, time zone), ext2/3/4 (extents and block maps, deleted entries in directory slack, old inode and directory copies from the journal). Deleted FAT/exFAT files without a cluster chain are assumed contiguous, skipping allocated clusters, as The Sleuth Kit does; such results are marked ≈ "location estimated".

**Deep scan** checks every 512-byte sector for file headers (JPEG, PNG, GIF, BMP, WebP, HEIC, MP4/MOV, MKV/WebM, AVI, WAV, MP3, Ogg, PDF, ZIP, DOCX/XLSX/PPTX, ODT/ODS/ODP, EPUB, DOC/XLS/PPT, RTF, 7z, TAR, SQLite) and validates the structure of every hit (JPEG markers, PNG, ZIP and Ogg checksums, PDF cross references, MP4 boxes and so on). Optionally only the free space of a partition. It can be paused and resumed later; progress is saved every 20 s and at the end (`Daten/OpenRecover/Sitzungen`). It also collects boot sectors and superblocks of lost partitions.

**Each file's state:** *intact* (structure fully checked), *partial* (truncated, gap, overwritten), *corrupt* (content does not match), *unchecked* (no check for this type). There are no estimated recovery probabilities. Warnings cover SSDs (TRIM: deleted blocks read as zeros), the system disk, removable drives (decline formatting or repair), BitLocker/LUKS, unreadable sectors and SMART warnings.

**Recovery** only to a different physical drive: destination and source are compared by disk number and serial number, free space is checked first, existing files are never overwritten. Each file is hashed while writing, then read back at the destination and compared. Report as HTML, CSV and JSON with SHA-256, origin and notes. If the destination fills up, recovery stops, the half-written file is removed and everything recovered so far stays. **Create disk image** reads the drive once, fills unreadable sectors with zeros and saves a bad-sector map with SHA-256 next to it.

Limits: no RAID/LVM/Storage Spaces, no APFS/HFS+/ReFS file systems (deep scan works), encrypted drives only when unlocked, mechanically failing drives belong in a lab. The internal SSD of Macs with Apple silicon or a T2 chip is always hardware-encrypted, so a raw scan finds practically nothing there; external drives are not affected. Fragmented files without file system entries are found by the deep scan only up to the first gap.

</details>

<details>
<summary><b>The standalone pages</b></summary>

Lighting calculation, lighting planner and schematic generator are one HTML file each (the former Elektroplaner toolbox has lived in "Calculations" since 0.8). `npm run sync:tools` fetches them from the Lichtplaner folder (or `TOOLS_DIR`) into `public/tools/<id>/` and replaces Google Fonts with bundled typefaces (Barlow, SIL Open Font License), so they run offline from the USB stick. They keep their inputs in browser storage as before, which in the portable version means in `Daten`.

</details>

<details>
<summary><b>USB stick: setup, autostart, backup</b></summary>

- **Set up the stick** (settings): OpenSuite's drive name and icon, and `OpenSuite starten.cmd` in the stick's root folder.
- **Autostart on this PC:** for security reasons Windows doesn't start anything from USB sticks by itself (`autorun.inf` only sets the name and icon). So a small watcher runs on your own PC without admin rights (`%LOCALAPPDATA%\OpenSuite-Autostart`, listed as "OpenSuite USB" under startup apps). It only opens OpenSuite for sticks whose serial number is registered. Switching it off removes it again.
- **Run as admin?** At startup OpenSuite asks quietly in the top right. "Yes" restarts it with the Windows prompt (UAC). Can be switched off.
- **Back up your data:** settings, the Lichtplaner library and, if you like, the 3D scans go into a ZIP. "NAS & data" puts it on the NAS (folder `OpenSuite-Sicherungen`, the last 5) and brings the newest one back onto a new stick.

</details>

<details>
<summary><b>Updates</b></summary>

At startup OpenSuite asks GitHub Releases for the latest version (only the version number; without internet nothing happens). If there's a newer one, "Update available" appears in the bottom right with **Update now**, **Later** and **Skip**. Updating downloads `OpenSuite-Portable-<version>.zip`, unpacks it into the Temp folder, closes OpenSuite and starts a small PowerShell script (`electron/update.cjs`). It waits until OpenSuite has closed, copies the new files (`resources` and `locales` mirrored, `Daten` untouched) and starts OpenSuite again. If anything fails, the old version keeps working and the log is in `Daten/Update-Fehler.log`. If the program folder is read-only, OpenSuite offers the download page instead. Can be switched off under Settings → Updates. For testing, `OS_UPDATE_URL` points it at another source.

For this to work, every release must carry the ZIP as `OpenSuite-Portable-<version>.zip` and the tag must be called `v<version>` (exactly as `npm run dist` builds them).

</details>

<details>
<summary><b>Portable</b></summary>

- At startup the packaged app creates `Daten` next to `OpenSuite.exe` and writes everything there (browser storage and caches included). Nothing ends up in `%APPDATA%`.
- If the drive is read-only, it uses the normal program data folder.
- `OpenSuite.exe --report` shows where it writes and which programs are included.

After `npm run build`, the browser version in `dist/` can be served from any simple web server (a NAS, for example).

</details>

## Tested

- **In the browser:** every test file into every format on offer, 168 checks, all passed.
- **Desktop app** with `npm test`: 49 checks, all passed.
- **Data recovery** with `npm run test:recover`: 170 checks on images created on Linux with the real drivers (NTFS via ntfs-3g, exFAT, FAT32, ext4 via the kernel, GPT, MBR, wiped partition table). Every deleted test file is found and is bit-identical (SHA-256) to the original after recovery, including one fragmented into three pieces. Also: truncated, overwritten and corrupt files classified correctly, no invented results in random data, an interrupted and resumed deep scan equals an uninterrupted one, destroyed MFT records and boot sector, read errors, full destination, destination on the same drive rejected, source unchanged, drive list and drive mapping on Linux, Windows and macOS (APFS) from simulated system output. Nothing is ever written to real drives.
- **Portable version**, copied to another folder and started from there: every program, COLMAP and ffmpeg run, data lands in `Daten`, all 13 launcher checks pass.

<details>
<summary><b>What exactly is checked</b></summary>

In the browser with `(await import('/tests/selftest.ts')).run({ media: true })` in the dev server's console, among others:

| Check | Result |
|---|---|
| PDF → DXF: line 100/100 → 300/100 pt | 35.278/35.278 → 105.833/35.278 mm (exact) |
| PDF → DXF: circle r = 50 pt | 17.644 mm (expected 17.639) |
| PDF → DXF at scale 1:100 | 7055.6 mm |
| Reading DXF: block inserted rotated (90°) | exact |
| Reading DXF: bulge arc, MTEXT with line break and umlaut, %%c → Ø | correct |
| SVG → DXF: circle, rectangle, rotated group, umlaut | within 0.005 mm |
| CSV with `;`, decimal comma, quotes, umlauts → JSON | correct |
| JSON → XLSX → JSON | same data |
| Merging PDF + image | 3 pages |
| OBJ (6 quads) → STL | 12 triangles |

The desktop app checks with `npm test`: ffmpeg, DOCX/Markdown → PDF, saving without overwriting, the launcher, the Lichtplaner (DWG reader, calculation worker), every program in its own window, folder templates, NAS over WebDAV against a local test server (folders, uploading with an umlaut, renaming, downloading, deleting, wrong password). Since 0.6 also: speech to text (a dictation made with Windows' text-to-speech, 5 of 5 test words), ping to the router, numbering photos and undoing it, creating and restoring a backup, every new window. With `OS_SELFTEST_SCAN=1` also photos → 3D: 36 rendered photos, all used, about 8800 points in 28 s.

Checked by hand: 3D-print volume of a box with lid exact (41,900.8 mm³), STEP cube closed; every electrical calculator against a hand calculation; control circuits (self-holding, motor protection, reversing circuit with push-button interlock, star-delta after 5 s, staircase light after 10 s, oscillating circuit detected); 2D CAD snapping (end, middle, intersection), typed dimensions, DXF round trip; PDF with a form, a rotated page and annotations; IFC house with storeys and properties; vault (wrong master password rejected).

Regenerate the test files with `npm run fixtures` (needs Python with Pillow).

</details>

## Not yet

- DXF → DXF in a different version
- RAW photos, PowerPoint, ODT
- PDF → Word
- Tracing images is meant for line drawings, not photos
- Photos → 3D: the CUDA build of OpenMVS brings CUDA along and only needs the normal NVIDIA driver (no installation, no admin rights). PCs without NVIDIA calculate on the CPU. COLMAP CUDA isn't included: in testing (RTX 5090) it was slower than OpenMVS for the depth maps
- PC analysis: Windows doesn't give out temperatures and GPU load without administrator rights
- Speech to text: Swiss German is written as standard German, dialect only partly works; the small model mishears more often than the downloadable accurate one
- Autostart only on PCs where it was switched on once
- AI minutes: the small model (4 billion parameters, so it fits on a FAT32 stick) sometimes mixes up people or dates. Always check the result
- Writing DWG (reading only); the DWG test needs a file of your own (`OS_DWG=…`), third-party plans aren't part of the project
- Lichtplaner in the browser (needs a replacement for open/save/library without the desktop)
- Opening `.lpj` files in the suite with a double-click (still works with the standalone Lichtplaner)
- Data recovery: drive access on Windows and macOS so far tested only with simulated system output, not on real devices; no RAID, LVM or APFS/HFS+/ReFS readers; recreating the test images needs Linux with root (`tests/recover/make-images.sh`)

## Build it yourself

```
npm install
# Photos → 3D: COLMAP 4.2.1 (without CUDA) from github.com/colmap/colmap into vendor/colmap-x,
# OpenMVS 2.4.0 from github.com/cdcseacave/openMVS: Windows_x64 into vendor/openmvs, Windows_x64_CUDA into vendor/openmvs-cuda
npm run sync:lux   # build the Lichtplaner and pull it into programs/lux (looks in ../Lichtplaner or Desktop\Lichtplaner, else LUX_DIR)
npm run sync:tools # pull lighting calculation, lighting planner and schematic generator into public/tools
npm run dev        # browser version: http://localhost:5173
npm run app        # desktop app (launcher)
npm run dist       # portable version: release/OpenSuite/ and release/OpenSuite-Portable-<version>.zip
npm test           # self-test of the desktop app (invisible windows)
npm run test:recover # data recovery on test images (Node, no drives)
```

The web app is rebuilt automatically on every push to `main` (`.github/workflows/pages.yml`).

<details>
<summary><b>How the Lichtplaner is included</b></summary>

The Lichtplaner stays a project of its own with its own version control. `npm run sync:lux` builds it and copies the finished app, its desktop functions (`electron/ipc.cjs`, `electron/preload.cjs`) and the icon into `programs/lux/`. OpenSuite starts it from there in its own window (`app://lux/`). The desktop functions (open, save, report, luminaire library, downloads watcher) are the same code as in the Lichtplaner itself. In the suite the luminaire library lives under `Daten/Lichtplaner/`.

After changing the Lichtplaner: `npm run sync:lux`, then `npm run dist`.

</details>

### Structure

```
src/suite/        launcher (library), design (light/dark), settings, program list, browser/desktop switch
src/modules/      one folder per built-in program
  convert/engine/ image, media, docs, data, cad, model3d
  recover/engine/ data recovery: partitions, NTFS, FAT, exFAT, ext4, signatures (runs in a web worker)
programs/lux/     bundled Lichtplaner (from npm run sync:lux, not in git)
electron/         launcher and program windows, portable data folder, ffmpeg, saving, HTML → PDF
scripts/          sync-lux (fetch the Lichtplaner), make-portable (USB folder and ZIP)
```

A new program: create a folder under `src/modules/` and register it in `src/suite/modules.tsx` (name, icon, cover colour, features). A standalone program like the Lichtplaner goes into `programs/<id>/` and is registered under `PROGRAMS` in `electron/main.cjs`.

## License

GPL-3.0-or-later.

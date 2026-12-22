# OpenRecover (working name)

Recovers files from a disk image file in two ways, and makes verified copies of image files:

- **Signature carving:** it finds file headers in the raw bytes, works out where each file ends, and copies it into a new folder with a SHA-256 hash and a manifest.
- **File system metadata:** it reads the MBR or GPT partition table (and searches for partitions that have no table entry), then the FAT12/16/32 or exFAT directories, the NTFS MFT or the ext2/3/4 inodes of each partition, lists the deleted files with their original names, folders, sizes, timestamps and data runs, and recovers the ones you select.
- **Scan, look, choose:** both views list what they found first, show a preview read from the image, filter by type, size and integrity (and by name, folder path and date where the file system knows them) and write only the files you tick.
- **Disk imaging (image files only):** it copies an image or virtual disk file read-only into a new image file with SHA-256, a read error map, verification by reading back, cancellation and resume. Imaging physical devices is disabled (see "Disk imaging").

Incubating inside OpenSuite; not released. Command line plus a desktop app (Tauri 2 + React).

## Status

**MVP, not recommended for real recovery work yet.** The carving engine, the file system recovery (MBR/GPT, FAT12/16/32, exFAT, NTFS, ext2/3/4), the imaging of image files and the safety rules below are implemented and tested on generated images on Linux. The core is type-checked for Windows but has not run there. It has not been used on images of real cameras, phones or disks, and it has had no independent review. If the data matters, work on a copy of the image and keep the original untouched.

## Safety model

- **The source is only read.** The image is opened with `File::open` (read-only) and read with positional reads (`pread` / `seek_read`). No code path opens the source for writing.
- **Image files only.** Only regular files are accepted (for example `.img`, `.dd`, `.raw`, `.bin`). Raw devices are refused with the message "… is a raw device. OpenRecover only reads disk image files. Make an image first with a separate tool (for example ddrescue or dd), then open the image file.": paths under `/dev/`, `/proc/`, `/sys/`, `\\.\…` (`\\.\PhysicalDrive0`, `\\.\C:`), `//./…`, `\\?\` paths that are not `\\?\X:\…` or `\\?\UNC\…`, block and character devices, and links that resolve to one. The check runs on the path, again on the canonical path, and once more on the opened handle.
- **Output folder.** It must exist, be a folder, not be the image itself, and be writable. Each run creates a new subfolder `recovered-YYYYMMDD-HHMMSS` (UTC; `-2`, `-3`, … if it exists), so earlier runs are never touched.
- **Never overwrite.** Each file is written to `<name>.part` (`create_new`), synced, and then moved to its final name without replacing anything (hard link plus removal of the `.part`; where hard links are not supported, the final name is first reserved with `create_new` and the `.part` renamed onto that reservation). If the final name exists, the file is refused. Recovered files are named `<offset as 12 hex digits>.<ext>`, for example `00000001118e.jpg`.
- **No partial files.** On cancel, error or a full disk, the `.part` of the file being written is deleted. Files finished before that point stay and are listed in the manifest.
- **Free space.** Before the run and before every file, the free space of the output folder is checked; a file is only written if its size plus a 64 MiB margin is free. For a carving selection the total size of all chosen files must fit before the first one is written. Otherwise the run stops with "not enough free space in the output folder: … needed (including a 64.0 MiB safety margin), … available".
- **Hashes and manifest.** Every recovered file is hashed with SHA-256 (the `sha2` crate) while it is copied. `manifest.json` and `manifest.csv` list offset, length, type, status, how the end was found, SHA-256 and the file name; the JSON also has the source, the options, the outcome and timings. A run of selected files also records the selection (`selection` in the JSON: number, total size, folders by type, and the chosen offsets or entry ids). Runs are recorded in `history.jsonl` in the app data folder.
- **One run at a time** in the desktop app.

## Carving

The image is read in 8 MiB chunks; each read carries 64 bytes more, so a header that crosses a chunk boundary is found (and a header is only taken from the chunk where it starts). Memory use does not depend on the image size (12 MiB peak RSS on a 2 GiB image, see below). For every header a quick plausibility check on the header fields runs first; only then the format parser reads on from the image.

| Type | Header | End and validation |
|---|---|---|
| JPEG | `FF D8 FF` | Marker walk: segment lengths, valid marker codes, entropy-coded data with byte stuffing and restart markers, up to `FF D9`. Any invalid marker ends the file as truncated. |
| PNG | signature + `IHDR` | Chunk walk with CRC-32 check of every chunk, up to `IEND`. A CRC mismatch ends the file as truncated. |
| GIF | `GIF87a` / `GIF89a` | Block walk (colour tables, extensions, image descriptors, LZW sub-blocks) up to the `3B` trailer. |
| PDF | `%PDF-x.y` | Last `%%EOF` within the maximum size and before the next `%PDF-` header. Complete only if the `startxref` offset points to `xref` or an `n n obj` inside the carved data. |
| ZIP | `PK 03 04` | End of central directory record whose offsets match this start, then every central directory entry must point to a matching local header. Without such a record the local headers are walked as far as possible. ZIP64 end records and 64-bit sizes and offsets are read. |
| DOCX, XLSX, PPTX, ODT, EPUB | as ZIP | Same checks as ZIP. Recognised by the member names inside (`word/document.xml`, `xl/workbook.xml`, `ppt/presentation.xml` with `[Content_Types].xml`) or the stored `mimetype` member (ODT, EPUB). Macro files keep `.docm`, `.xlsm`, `.pptm`. Reported as their own type, not as ZIP. |
| BMP | `BM` | Size field, sanity-checked (reserved fields, header size, planes, bits per pixel, compression, dimensions, pixel offset). |
| WAV/RIFF | `RIFF` + `WAVE` / `AVI ` / `WEBP` | Size field; the chunk walk must fill the declared size exactly (WAVE needs `fmt ` before `data`). |
| MP4/MOV | `ftyp` at byte 4 | Box walk with checked sizes (32 and 64 bit). Complete only with `moov` and `mdat`, and if the chunk offsets in `moov` point into an `mdat`. |
| HEIC/HEIF | `ftyp` with a HEIF brand | Box walk; complete only with `meta` whose item locations lie inside the file. AVIF, CR3, JPEG 2000 and JPEG XL are not reported. |
| MP3 | `ID3` tag | Tag size, then at least 4 consecutive MPEG Layer III frames. Complete only if the frame count in the Xing/Info/VBRI header matches or an ID3v1/APE tag follows; otherwise truncated / unverified. |

**Status.** `complete` means the end marker was found and the structure walk passed (or, for BMP and WAV/RIFF, the header is consistent and the declared length is present). Everything else is `truncated` (shown as "Truncated / unverified"). Complete does **not** prove the content is undamaged: the app and README say so. Each carved file also gets an integrity level (see "Integrity levels").

## Integrity levels

Every recovered file, carved or from file system metadata, gets one of five levels. It is written to `manifest.json` and `manifest.csv` (column `integrity`) and shown in the result tables and details of the app. No level is called "intact": a file is never reported as intact because its structure looks valid.

| Level | Meaning | When |
|---|---|---|
| `verified` | A checksum covers the whole file and matched | Only PNG (CRC-32 of every chunk) that is complete with the exact length. No other format has such a checksum. |
| `structure_valid` | The file structure is complete (header to end), content not proven | Carved files with status `complete` of other types; file system files whose content parses as a complete known format |
| `unverified` | Location from consistent metadata, content not checked | File system files with high confidence whose type has no check (for example text files) |
| `partial` | Data missing, reused by another file, or the structure is broken | Truncated carved files; file system files with reused clusters or a broken format |
| `fragmented_unknown` | The file may be fragmented and the cluster order is unknown | FAT and exFAT files larger than one cluster whose chain is lost or assumed contiguous, NTFS files with missing run lists, exFAT entry sets with a bad checksum |

The rules are in `crates/openrecover-core/src/integrity.rs` and tested in `integrity_levels_are_never_intact_from_structure_alone` (`filesystems.rs`) and in `carving.rs`.

**How the end was found** (`end` in the manifest): `footer` (end marker or structure end), `length_field`, `max_size` (per-type cap reached), `end_of_image`, `invalid_data` (the structure broke; the valid part is written), `next_header` (PDF only: the next PDF started first).

**Per-type maximum size** (configurable in the app and with `--max-size`): JPEG 64 MiB, PNG 64 MiB, GIF 32 MiB, PDF 128 MiB, ZIP 256 MiB, BMP 128 MiB, WAV/RIFF 512 MiB, MP4/MOV 4 GiB, HEIC 128 MiB, DOCX/XLSX/PPTX/ODT/EPUB 256 MiB, MP3 256 MiB.

**Type selection.** Documents are types of their own: with only ZIP chosen, a complete DOCX is neither reported nor are its members reported as a ZIP. A choice saved by an earlier app version is carried over: all types chosen stays all, ZIP chosen also turns on the document types.

**Overlaps.** Bytes of a complete file (and the validated part of a broken JPEG/PNG/GIF/ZIP) are not searched again, so EXIF thumbnails inside a complete JPEG and the members of a complete ZIP are not reported twice. Inside a file that was cut at its maximum size they are reported. The media data of a broken MP4/MOV or HEIC is searched as well, because nothing in it was checked.

The parsers were written for this project from the public format descriptions; no third-party carving code is used.

## Scan, preview and select

- **Search** lists the files of the image without an output folder and without writing anything (no output folder, no history entry). Rows appear while the scan runs. **Recover all** searches and writes every file at once, as before.
- **Preview** (both views) reads only from the image file and writes nothing. JPEG, PNG, GIF, BMP and WebP up to 16 MiB and 64 megapixels are shown as pictures; the header is checked for the size before the browser engine decodes them. Text (UTF-8, UTF-16 or Latin-1) is shown as plain text, at most 64 KiB; SVG and HTML are only ever shown as text. Other types show facts (duration, brand, sample rate, member names …). The first 256 bytes are shown as hex, the integrity level stands next to the preview. HEIC, video and PDF pages are not displayed.
- **Select:** filters for type, state, size and integrity; the file system view adds name or path search, extension and modified date. Header check box = all filtered rows; ticks on hidden rows stay. The bar below the table shows number and total size against the free space (including the 64 MiB margin) and blocks "Recover selected" if it does not fit.
- **Folders by type** (optional) writes `<ext>/<name>`; in the file system view `partition-N/<ext>/<folder>/<name>`, files without extension in `_other`.
- Before a selected carved file is written it is parsed again at its offset. If type or length differ from the scan, nothing is written for it and the manifest says why.

## File system recovery

### Support levels

| | Status | Tested with images made by |
|---|---|---|
| MBR (primary, extended and logical partitions) | supported | `sfdisk` (util-linux 2.39.3) |
| GPT (CRC-checked header and entry array; falls back to the backup header) | supported | `sgdisk` (gdisk 1.0.10) |
| No partition table (whole image is one volume) | supported | `mkfs.vfat`, `mkntfs` on a bare image |
| FAT32, FAT16, FAT12 | supported | `mkfs.vfat` (dosfstools 4.2) and mtools 4.0.43 (`mcopy`, `mdel`, `mdeltree`, `mmd`) |
| NTFS | supported | `mkntfs` and the ntfs-3g 2022.10.3 FUSE driver (files written with `cp`, deleted with `rm`) |
| Partitions without a table entry (zeroed or missing table) | searched for: any file system signature OpenRecover detects, at sector 63, sector 128 and every 1 MiB boundary; marked "found by searching" | `gpt-trunc.img` with the MBR and GPT zeroed in the test |
| Truncated images | partitions and GPT backup headers beyond the image end are reported with the missing byte count | `mbr-mixed.img` (partition 3 extends 3 MiB beyond the image), `gpt-trunc.img` (cut to 7 MiB) |
| NTFS attribute lists (`$ATTRIBUTE_LIST`, resident or non-resident; `$DATA` continued in extension records) | supported; if the list does not cover all of the data, the extension records that point back to the base record are searched as well | ntfs-3g made a 1,258,000-byte file with two 200-character hard links whose `$DATA` continued in an extension record (`ntfs-attrlist.img`). ntfs-3g left the list stale, so the list path itself is only tested with the list entry patched in the test |
| NTFS compressed or EFS-encrypted files | listed, marked low confidence and not recovered (no LZNT1 decompression, no decryption) | not tested |
| exFAT | supported: allocation bitmap, active FAT, entry sets with checksum check, `NoFatChain` files, deleted folders, valid data length | `mkfs.exfat` (exfatprogs 1.2.2) and exfat-fuse 1.4.0 |
| ext2/3/4 | supported: 32 and 64-bit group descriptors, extent trees (any depth, uninitialised extents), block maps (direct and indirect), htree folders, deleted names in directory slack, orphan inodes; `meta_bg` is refused | `mkfs.ext4` and `debugfs` (e2fsprogs 1.47.0), Linux 6.18 kernel ext4 driver |
| APFS, HFS+ | detected and reported as not supported; use signature carving | — |
| BitLocker, LUKS | detected and reported as encrypted; OpenRecover does not decrypt | — |

Nothing was tested with images made by Windows, macOS, cameras or phones. The test images were made on Linux with the tools above; Windows' own FAT and NTFS drivers behave differently in places (see "Limits").

### What is shown per deleted file

Name, folder (the path is rebuilt through the parent folders, including deleted ones; if a parent record was reused the folder is shown as unknown), size, created/modified/accessed time (NTFS: UTC from `$STANDARD_INFORMATION`; FAT: local time of the device, shown without time zone conversion), the MFT record number or the image offset of the FAT directory entry, the data runs (file cluster, volume cluster, count, image offset), and:

- **Method:** always "file system metadata" in this view (carving runs are signature carving).
- **Overwritten:** how many of the file's clusters are now marked in use in the NTFS `$Bitmap` or the FAT (`Not allocated`, `Partly allocated`, `Allocated`). A cluster that is free again can still hold other data that was written and deleted in between; OpenRecover cannot see that. The test image `ntfs-whole.img` shows this: the deleted 4 KiB files `/h/1`, `/h/3`, … are reported as not allocated although a later file was written over them and deleted again.
- **Confidence:** `High` = location from metadata and no cluster in use by another file. `Medium` = no cluster in use, but the location is assumed (FAT files larger than one cluster). `Low` = clusters in use by another file, or the data cannot be read (compressed, encrypted, damaged record, runs outside the volume, missing extension records).

### FAT

On delete, FAT clears the cluster chain and overwrites the first byte of the short name. OpenRecover therefore:

- takes the first cluster from the directory entry and **assumes the file is contiguous**; this is reported per file (`Contiguous (assumed)` and a note). A fragmented FAT file comes back with wrong data after the first fragment. In the tests the fragmented `/frag.txt` is reported `Partly allocated`, `Low`, and its recovered hash differs from the original, as expected;
- recovers the long file name from the deleted LFN entries. The lost first character of the short name is found from the LFN checksum (exactly one byte value matches). Files without an LFN (8.3 names) are shown with `_` as first character, for example `_mall.txt` for `small.txt`;
- follows deleted folders when their first cluster is free and still starts with `.` and `..`.

### NTFS

All MFT records are read (through the `$MFT` data runs, with update sequence fix-ups checked). Records that are not in use but have a `$FILE_NAME` are listed. Data comes from the unnamed `$DATA` attribute: resident data from the record itself, non-resident data through its run list (fragments in any order, sparse runs written as zeros, bytes beyond the initialized size written as zeros). Alternate data streams are not recovered (a note says they exist). NTFS increments the sequence number of a freed record; a parent folder with the next sequence number is accepted as the same (deleted) folder.

### exFAT

The FAT in use (`ActiveFat` of the boot sector), the allocation bitmap and the directory entry sets (file 0x85/0x05, stream 0xC0/0x40, names 0xC1/0x41) are read. The boot region checksum and the checksum of every entry set are checked; a mismatch is a warning or a note and lowers the confidence. Deleted entry sets keep the first cluster and the size. Data is located:

- with the `NoFatChain` flag (the file was written contiguously): from first cluster and size, as in the metadata;
- through the FAT if the chain still exists, has exactly the needed length and ends with an end-of-chain mark (`ChainFromFreedFat` note, medium confidence);
- otherwise not at all: the file is marked `Cluster chain lost` and not recoverable. exfat-fuse 1.4.0 clears the FAT chain on delete, so a fragmented deleted file cannot be located. A one-cluster file needs no chain.

Data after the valid data length is written as zeros (note). Deleted folders are followed when their first cluster is free and still holds directory entries. Only deleted entries are listed for exFAT. Windows' exFAT driver was not tested; the chain-intact path is tested with a FAT chain patched into the test image (`exfat_fragmented_file_with_an_intact_fat_chain`).

### ext2/3/4

The superblock, group descriptors, block and inode bitmaps and the inode tables are read. For every folder, live entries are listed (marked "In use", hidden unless "Files in use" is ticked) and deleted names are recovered from the slack space of directory entries. Data comes from the extent tree or the block map of the inode; holes are written as zeros. Inodes that are marked deleted and still have a block map but no name are listed as `inode N` with an unknown folder (orphans).

Limits that the tests show:

- The Linux kernel (6.18 in the tests) clears the extent tree and the size of an inode on delete and often overwrites the name in the folder. Such files (`gone.txt`, `Old/inold.txt` in `mbr-mixed.img`) are either not listed at all or listed with `Extents cleared` and are not recoverable; use signature carving for them. The recoverable deleted ext4 files in the test image were deleted with `debugfs rm`, which keeps the extents.
- A deleted name whose inode is now used by another file is marked `Inode reused` and gets low confidence.
- Inline data (ext4 `inline_data`) is read from the inode. ext4 encryption is detected (warning); encrypted files are not readable. A journal that was not replayed is reported as a warning; the journal is not replayed.

### Partition detection

Besides MBR (with extended and logical partitions; loops in the EBR chain are stopped) and GPT (CRC-checked; falls back to the backup header), the following are reported as warnings: a GPT backup header that should lie beyond the end of the image ("the image is probably truncated"), partitions outside the usable GPT range, invalid GPT entries, hybrid MBRs, overlapping partitions, partitions that start or end beyond the image end (with the missing byte count; the partition note says "data there is missing"). When the image has no usable partition table, file system signatures are searched at sector 63, sector 128 and every 1 MiB boundary (at most 1,048,576 probes); partitions found that way are marked in the app ("Found by searching for a boot sector") and in the JSON (`found_by: "signature"`).

### Output

A new `recovered-YYYYMMDD-HHMMSS` folder, the same rules as carving (source opened read-only, `.part` files, no overwrite, free space checked before each file, SHA-256 while copying). Files keep their folder structure under `partition-N/`; names are cleaned for Windows (`<>:"/\|?*`, control characters, trailing dots and spaces, `CON`, `NUL`, `COM1` … get `_`). A file without a known folder goes to `partition-N/_path_unknown/`. If two deleted files have the same path, the second gets ` (#<entry id>)` before the extension. `manifest.json` (`"mode": "filesystem"`) and `manifest.csv` list per file the entry id, path, size, method, layout, confidence, overwrite state, clusters, allocated clusters, runs, notes, SHA-256, the file name or the reason it was not written, the integrity level, the detected format and whether the file was live (not deleted). The run is added to `history.jsonl` with `"mode": "filesystem"`.

### Desktop app

Three tabs under the toolbar: "Signature carving" (Ctrl+1), "File system" (Ctrl+2) and "Disk imaging" (Ctrl+3); image and output folder are shared by the first two. In the file system tab, "Analyse" reads the partition table and every supported partition; the left pane lists the partitions (unsupported ones with the reason) and earlier file system runs; the table lists the deleted files of the selected partition with search (name or path), confidence and overwrite filters and a "Folders" switch; check boxes (Space on the selected row, header box for all shown files) choose what "Recover selected" writes. The details pane shows the entry, timestamps, method, layout, confidence with its reason, overwrite state, notes, the data runs and the first 256 bytes of the data read through the runs. Volume warnings (for example a damaged exFAT boot region or an ext4 journal that was not replayed) are shown above the table. "Files in use" shows the live ext4 files as well. After a recovery the table shows the run with the integrity level and the SHA-256 or the reason per file. Cancel stops analysis or recovery; finished files stay listed in the manifest.

### Limits: SSD TRIM and encryption

- These limits are shown in the app: in the file system tab (intro) and in the "Limits" pane of the disk imaging tab.
- **TRIM:** on SSDs, and on many SD cards and USB sticks with a controller that supports it, the operating system tells the drive which blocks were freed. The drive then erases them or returns zeros for them, often within seconds or minutes. The metadata (names, runs) can still be there while the data is gone: OpenRecover then recovers files full of zeros and still reports them as not allocated, because the cluster bitmap cannot show TRIM. An image taken after TRIM cannot bring the data back; nothing in software can.
- **BitLocker, FileVault, LUKS:** an image of an encrypted volume contains only ciphertext. OpenRecover detects BitLocker and LUKS headers and refuses them with a message; FileVault (APFS) volumes are reported as APFS (not supported). OpenRecover never decrypts. Unlock the volume with the operating system's own tools, make an image of the unlocked volume (for example the opened `/dev/mapper/…` device for LUKS, with a separate imaging tool), and analyse that image. Carving on an encrypted image finds nothing.
- **Windows FAT32 high cluster word:** some Windows versions are reported to clear the high 16 bits of the first cluster when deleting on FAT32; such files then point to the wrong cluster. This was not tested (no Windows-made images).
- **Partition tables:** MBR with 512-byte sectors only; GPT with 512 or 4096-byte sectors. Hybrid MBRs, LVM, Windows dynamic disks (LDM) and RAID are not parsed.
- At most 200,000 deleted entries per partition are listed; FAT tables and NTFS bitmaps larger than 512 MiB are refused.

### File system test images

`crates/openrecover-core/tests/images/make-images.sh` builds the test images with the real tools (needs root for the ntfs-3g FUSE mount; on Ubuntu 24.04 `apt-get install fdisk gdisk dosfstools mtools ntfs-3g`, which was done for this work). The resulting images are committed gzip-compressed (`*.img.gz`, 0.5 MB in total) together with `expected.tsv` (path, size, SHA-256 and expected state of every file, computed with `sha256sum` before writing) and `tools.txt` (tool versions). The tests decompress them with the `flate2` crate, so they run on every platform without the tools. Contents:

| Image | Layout | Deleted files and states |
|---|---|---|
| `mbr-fat.img` (52 MiB) | MBR: FAT32 primary (512 B clusters), FAT16 logical in an extended partition | 8.3 names, LFN with accents, a file in a deleted folder tree, a fragmented file (partly reused), a fully reused file; FAT16: two deleted files |
| `gpt-ntfs.img` (44 MiB) | GPT: NTFS (4 KiB clusters), EFI system partition with FAT16 | resident file, contiguous file, file with 2 runs, LFN, files under deleted folders, a file whose clusters were reused by a later file |
| `ntfs-whole.img` (16 MiB) | NTFS without partition table | a deleted file with 11 runs, 200 deleted 4 KiB files |
| `floppy-fat12.img` (1.44 MB) | FAT12 without partition table | a deleted LFN file |

`make-more-images.sh` (same folder, root, additionally `exfat-fuse exfatprogs e2fsprogs`; versions in `tools-more.txt`, expected files in `expected-more.tsv`) builds four more images (together about 0.4 MB compressed):

| Image | Layout | Files and states |
|---|---|---|
| `exfat.img` (8 MiB) | exFAT without partition table | deleted: small file, contiguous file in a folder, accented long name, file in a deleted folder tree, 47-character name (all recovered exactly); fragmented `frag.txt` (chain lost); `victim.txt` overwritten by a later file; three live files |
| `mbr-mixed.img` (24 MiB) | MBR: exFAT primary, an empty Linux partition that extends 3 MiB beyond the image end, ext4 logical (1 KiB blocks, 4 groups) | exFAT: one deleted file; ext4: four live files, `sparse.bin` (21 extents, extent tree, deleted with `debugfs rm`, recovered exactly), files deleted by the kernel (names wiped), an orphan inode, a name whose inode was reused |
| `gpt-trunc.img` (7 MiB) | GPT with an exFAT partition, image cut so that the backup GPT is missing | used for the truncation warnings and, with MBR and GPT zeroed in the test, for the partition search |
| `ntfs-attrlist.img` (16 MiB) | NTFS without partition table | `linked.txt` (1,258,000 bytes, `$DATA` continued in extension record 67 through an attribute list), deleted; its base record lost its name, so it is listed as `record 65`; one live file |

Two steps are not plain file operations: mtools on FAT32 keeps allocating after the last used cluster, so the script sets the FSInfo "next free cluster" hint to `0xFFFFFFFF` (the value the specification defines as "unknown") before the writes that are meant to reuse freed clusters; and on NTFS a zero-filled filler file takes the free space so that ntfs-3g reuses the freed clusters. `ntfsundelete -s` (ntfs-3g) on the NTFS partition independently reported the same files as recoverable (100 %) and the reused `victim.txt` as 0 %.

## Disk imaging

The "Disk imaging" tab and `openrecover image SOURCE --out DEST [--resume] [--json]` copy an **image or virtual disk file** into a new image file. Physical devices are disabled.

- **Source identity and read-only handle.** The source goes through the same checks as for recovery (regular file, device paths refused, opened with `File::open`). Its identity (canonical path, size, device and inode number on Unix, modification time) is recorded at the start, compared before a resume and checked again at the end (`source_unchanged`).
- **Physical devices disabled.** Device paths, block and character devices and links to them are refused with: "Imaging physical devices is disabled: reading a physical disk safely (device identity, exclusive read-only access, removal and error handling) has not been verified yet. Use a separate imaging tool such as ddrescue for physical disks and open the resulting image file". The app shows the "Physical device" option as disabled with this explanation. A real read-only loop device (`losetup -r`) is refused in the tests.
- **Destination validation.** It must not be empty or a device path, its folder must exist and be writable, and it must not be the source (same path, same device and inode, or a `.part`/`.part.json` link to the source). `DEST`, `DEST.sha256` and `DEST.imaging.json` must not exist; OpenRecover never overwrites. Free space for the whole image is checked before `DEST.part` is created.
- **Copy.** 1 MiB chunks are read with positional reads and written to `DEST.part`; the SHA-256 is computed while copying. Every 500 ms the data is synced and the progress log `DEST.part.json` (source identity, bytes copied, bad ranges) is replaced atomically.
- **Read errors.** A chunk that cannot be read is re-read sector by sector (512 bytes); unreadable sectors are written as zeros and recorded as merged bad ranges with offset, length and error. A source that ends early stops the copy with an error.
- **Image size and integrity.** At the end the written `.part` is read back and its SHA-256 compared with the hash of the data read. Only if they match is it renamed to `DEST` (without replacing anything), and `DEST.sha256` (`sha256sum` format) and `DEST.imaging.json` (report with size, hash, verification, source state, bad ranges, timings) are written.
- **Cancellation and interrupted images.** Cancel stops after the current chunk and keeps `DEST.part` and `DEST.part.json`. An interrupted image is detected when its destination is chosen; it can only be resumed (or another name chosen). Resume checks that the source identity matches the log, cuts the `.part` back to the logged length and re-hashes it before continuing.
- **TRIM and encryption** are explained in the app next to the form: an image cannot bring back data a TRIM-capable drive has erased, and encrypted volumes are copied as ciphertext that OpenRecover cannot decrypt.

Not done: imaging of physical disks or partitions, imaging over a network, compressed or E01/VHD output formats.

## Verification

| What | Where | How |
|---|---|---|
| Every type recovered with exact length, hash and end; headers split across chunk boundaries (4 KiB chunks, signatures crossing the boundary at 1 to 7 bytes); files at image start and end | Linux | `crates/openrecover-core/tests/carving.rs` |
| New formats: MP4/MOV, HEIC, MP3, ZIP64 and documents with exact length and hash, cut and damaged files never complete, no hits in random and zero data, type choice and own maximum | Linux | `crates/openrecover-core/tests/newformats.rs` (8 tests) |
| Scan writes nothing and lists live; only chosen files written, with manifest selection and folders by type; changed image or false selection refused per file; whole selection must fit; previews (pictures, text, markup only as text, pixel limit, zeros, facts); devices refused | Linux | `crates/openrecover-core/tests/selection.rs` (10 tests), `filesystems.rs` (2) |
| Search, live rows, cancel, preview, filters, selection with hashes and folders by type, file system filters and text preview, German at 960, 1280 and 1920 px without overflow or covered button | Linux, Chromium | `app/e2e/ui.e2e.mjs` |
| Truncated files (cut by image end, broken CRC, no `%%EOF` within the cap); declared size beyond the image; 13 false-positive headers in 4 MiB of random data produce nothing; fragmented JPEG, PNG, ZIP, PDF and GIF (20 KB of random data inserted) are never reported complete; thumbnails and ZIP members not reported twice; type selection and caps; PDF end before the next PDF | Linux | `carving.rs` (10 tests) |
| Source unchanged (SHA-256, mtime and size before and after, source set to mode 0444), no overwrite (`write_new`, `copy_out`, `finalize` on an existing name; two runs into the same folder), cancel during a copy and in the middle of a 6 MiB copy leaves no `.part` and only fully listed files, cancel before scanning, free space below the margin refused before anything is written, free space running out mid-run stops cleanly with a manifest, raw device paths (`/dev/sda`, `/dev/null`, `\\.\PhysicalDrive0`, `//./PhysicalDrive1`, `\\.\C:`, `\\?\GLOBALROOT\…`, a link to `/dev/null`) refused, output folder checks, manifest JSON and CSV contents, service commands (history, load, hex preview, thumbnail), offsets beyond 4 GiB in a sparse 4 GiB+ image | Linux | `crates/openrecover-core/tests/safety.rs` (11 tests) |
| CLI: scan, JSON output, history, raw devices refused, unknown type, simulated full disk (`--fake-free-space`), `ipc` with cancel through stdin on a 3 GiB sparse image, `fs`/`undelete`, `image` (copy, hash file, devices refused) | Linux | `crates/openrecover-cli/tests/cli.rs` (6) |
| Tauri commands on the mock runtime: recovery, history, preview, thumbnail, device and output refusal, no space, stale cancel, file system analysis and recovery, imaging (copy, verification, no overwrite, destination = source refused, devices refused), scan, preview and selected recovery | Linux | `app/src-tauri/tests/commands.rs` (7) |
| Imaging: copy with SHA-256, verification by reading back, source unchanged and its identity; destinations that are the source, a link to it, a `.part` link, existing outputs or an interrupted image refused; simulated read errors mapped to merged zero-filled bad ranges; cancel keeps `.part` and log, resume continues with the same hash, a changed source refuses the resume; a real read-only loop device refused (needs `losetup` and root; otherwise the test prints `note: losetup not available or not permitted; loop device refusal not tested` and returns) | Linux | `crates/openrecover-core/tests/imaging.rs` (5) |
| Whole UI in Chromium through the CLI bridge: refusal of `/dev/sda`, recovery of a 1.2 MiB image with a real JPEG (from a canvas), PNG, GIF, PDF, ZIP, BMP, WAV and a cut PNG, every hash checked on disk, filters, hex preview, thumbnails decoded by the browser, history, cancel of a 40 GiB sparse image, image unchanged, German and dark theme, no overflow at 1280×720, 1920×1080, 2560×1440, 3440×1440, 3840×2160, no console errors | Linux, Chromium | `app/e2e/ui.e2e.mjs` |
| Native app through WebDriver (WebKitGTK): Tauri IPC, raw device refusal, recovery, hashes on disk, history in `OPENRECOVER_DATA`, hex preview, PNG thumbnail, image unchanged | Linux, Xvfb | `app/e2e/native.e2e.mjs` (5) |
| exFAT: names, paths, states, chain lost, overwritten, live files not listed, intact FAT chain of a fragmented file (patched), damaged entry set and boot region; mixed MBR with exFAT and ext4 and a partition beyond the image end; truncated GPT and partition search after zeroing the tables; ext4 live files, deleted inodes, wiped entries, orphan, inode reuse, cleared extents not recovered; NTFS `$DATA` split over an extension record (stale list and patched list); integrity levels never intact from structure alone | Linux | `crates/openrecover-core/tests/filesystems.rs` (9 of the 23) |
| MBR (primary + logical), GPT (and fallback to the backup header after corrupting the primary), no partition table; FAT32/FAT16/FAT12 and NTFS deleted entries with names, paths, sizes, timestamps, runs, overwrite state and confidence; every intact deleted file recovered with the SHA-256 from `expected.tsv`; fragmented FAT file and reused files reported low and not equal to the original; NTFS file with 2 and with 11 runs recovered exactly; image unchanged (hash, mtime, read-only file); raw devices refused; no overwrite across runs; duplicate paths; folders and unknown ids refused per file; no space and cancel mid-run leave a manifest and no `.part`; service commands, history and preview; randomly damaged or truncated images (now including `exfat.img` and `mbr-mixed.img`) analysed without panic | Linux | `crates/openrecover-core/tests/filesystems.rs` (12 of the 23) |
| CLI `fs` and `undelete` | Linux | `crates/openrecover-cli/tests/cli.rs` |
| Tauri commands `fs_analyze`, `fs_preview`, `fs_recover` on the mock runtime | Linux | `app/src-tauri/tests/commands.rs` |
| File system view in Chromium: partitions of the GPT and MBR images, deleted NTFS and FAT files, search and filters, details with runs, timestamps and hex, recovery of 6 files with hashes checked against `expected.tsv`, run list, German labels, no overflow at five sizes | Linux, Chromium | `app/e2e/ui.e2e.mjs` |
| exFAT, ext4 and imaging in Chromium: exFAT image with chain-lost file (not selectable), recovery of 6 files with hashes and integrity levels checked against `expected-more.tsv` and the manifest, nothing shown as verified without a checksum; mixed MBR with the beyond-end warning, ext4 live files filter, inode reuse note, orphan, `sparse.bin` recovered exactly; imaging: physical device option disabled with explanation, TRIM and encryption texts, `/dev/sda` refused, copy with hash file and report checked on disk, overwrite and destination = source refused, interrupted image detected, refused without resume and resumed with the same hash; German imaging view without overflow at five sizes | Linux, Chromium | `app/e2e/ui.e2e.mjs` |
| Native app: NTFS analysis, hex preview, recovery of the 2-run file through Tauri IPC with integrity level; imaging through Tauri IPC (device refused, copy, hash file, report) | Linux, Xvfb | `app/e2e/native.e2e.mjs` |
| Windows | — | `cargo check --target x86_64-pc-windows-msvc -p openrecover-core -p openrecover-cli` only |

### Results on 2026-12-22 (cloud VM, Linux 6.18), after adding the new formats, previews and the selection

| Command | Result |
|---|---|
| `cargo test --locked --workspace` | core unit 1, carving 10, filesystems 23, imaging 5, newformats 8, safety 11, selection 10, CLI 6, Tauri mock runtime 7: 81 passed, 0 failed |
| `cargo clippy --locked --workspace --all-targets -- -D warnings`, `cargo fmt --all --check` | no warnings, clean |
| `cargo check --locked --target x86_64-pc-windows-gnu -p openrecover-core -p openrecover-cli --all-targets` | passed (type check only) |
| `npx tsc --noEmit`, `npx vitest run` | passed; 24 tests |
| `node e2e/ui.e2e.mjs`, also with the wide font of the CI machines | 33 passed, 0 failed both times |
| `npx tauri build --debug --no-bundle`, then `native.e2e.mjs` under Xvfb | built; 8 passed, 0 failed |

### Results on 2026-12-10 (same VM, rustc 1.97.0; clippy also with Rust 1.100.1), after adding exFAT, ext4, attribute lists, partition search, integrity levels and imaging

| Command | Result |
|---|---|
| `cargo test --workspace` | core unit 1, carving 10, filesystems 21, imaging 5, safety 11, CLI 6, Tauri mock runtime 6: 60 passed, 0 failed (the loop device test ran with a real loop device; no skip note) |
| `cargo clippy --workspace --all-targets -- -D warnings` (1.97.0) and `cargo +1.100.1 clippy --locked --workspace --all-targets -- -D warnings` | no warnings (cargo 1.100.1 prints a manifest warning that `rust-version` in `[workspace.package]` is unused; not a clippy finding) |
| `cargo fmt --check` | clean |
| `cargo check` and `cargo clippy -- -D warnings` with `--target x86_64-pc-windows-msvc -p openrecover-core -p openrecover-cli --all-targets` | passed (type check only) |
| `npm run typecheck`, `npm test`, `npm run build` | passed; vitest 19 tests |
| `node e2e/ui.e2e.mjs`, twice | 27 passed, 0 failed both times |
| `npx tauri build --debug --no-bundle` then `xvfb-run -a node e2e/native.e2e.mjs`, twice | built; 7 passed, 0 failed both times |

### Results on 2026-12-09 (cloud VM, Linux 6.18, 4 vCPU Xeon 2.30 GHz, rustc 1.97.0, Node 22.23, Playwright 1.63.0), after adding file system recovery

| Command | Result |
|---|---|
| `cargo test --workspace` | core unit 1, carving 10, filesystems 12, safety 11, CLI 5, Tauri mock runtime 5: 44 passed |
| `cargo clippy --workspace --all-targets -- -D warnings` | no warnings |
| `cargo fmt --check` | clean |
| `cargo check --target x86_64-pc-windows-msvc -p openrecover-core -p openrecover-cli` | passed (type check only; clippy `-D warnings` for both on that target also clean) |
| `npm ci`, `npm run typecheck`, `npm test`, `npm run build` | passed; vitest 17 tests |
| `node e2e/ui.e2e.mjs` | 21 passed, 0 failed (16 carving, 5 file system) |
| `npx tauri build --debug --no-bundle` then `xvfb-run -a -s "-screen 0 1280x800x24" node e2e/native.e2e.mjs` | built; 6 passed, 0 failed |

### Measured throughput

Release build, `openrecover scan` on a generated 2 GiB image (32 blocks of 64 MiB, each random bytes plus the 1.2 MiB e2e fixture with 8 embedded files), output on the same virtio disk, every file fsynced:

| Run | Time | Throughput | Found |
|---|---|---|---|
| Cold page cache (`echo 3 > /proc/sys/vm/drop_caches` before; buff/cache fell from 772 to 397 MB) | 3.1 s | 654.5 MiB/s | 256 files, 224 complete, 32 truncated |
| Warm cache, run 2 | 2.2 s | 930.5 MiB/s | same |
| Warm cache, run 3 | 2.2 s | 919.6 MiB/s | same |

Peak RSS 12 MiB in all three runs. 256 = 32 × 8 placed files, so the 2 GiB of random data produced no false positives in this run. The image was deleted afterwards. "Cold" is cold for this VM's page cache; the virtual disk may be cached by the host, so this is not the speed of a physical disk. Spinning disks, USB media, real camera cards and Windows were not measured.

Measured again on 2026-12-22 with all 15 types (release build, another generated 2 GiB image, 32 random blocks of 64 MiB with one MP4, DOCX and PNG each; warm cache): 1.7 to 1.8 s for `scan --out` (about 1,150 MiB/s), 1.6 s for the scan without writing, peak RSS 13 MiB, exactly the 96 placed files found. Not comparable with the table above, because the image differs.

### Measured file system analysis

Release build, generated 2 GiB NTFS image (no partition table, 4 KiB clusters) made with `mkntfs` and ntfs-3g: 20,000 files of 313 bytes and 200 files of 1 MiB random data written, then every second one deleted (10,000 small and 100 large). Same VM and disk as above.

| Run | Command | Time | Peak RSS | Result |
|---|---|---|---|---|
| Cold page cache (`drop_caches` before) | `openrecover fs big.img --json` | 0.10 s | 21.1 MiB | 20,265 MFT records read, 10,100 deleted files, all `high` / `none` |
| Warm, runs 2 and 3 | same | 0.03 s, 0.04 s | 21.0, 21.2 MiB | same (`duration_ms` 27 in the report) |
| Cold page cache | `openrecover undelete big.img -p 1 --all -o OUT` | 4.33 s | 60.3 MiB | 10,100 of 10,100 files written (146 MB), each fsynced |

Times are wall clock from a Python `time.monotonic()` wrapper; RSS from `getrusage(RUSAGE_CHILDREN)`. Three of the recovered small files were compared with their known content (equal); the 1 MiB files had random content that was not kept, so their content was not compared. The image was deleted afterwards. Real NTFS volumes with millions of MFT records, FAT volumes and Windows were not measured.

## Not verified

- Real images of SD cards, phones, USB sticks or disks; real JPEGs from cameras with large EXIF or MPF blocks; progressive JPEGs (handled by the marker walk, not tested); real ZIP-based documents (tested only with generated DOCX, XLSX, PPTX, ODT and EPUB files; JAR and APK are reported as `.zip`).
- Windows: not run at all, only type-checked. The no-overwrite finalisation (hard link, or reservation plus rename) and the free-space query (`fs4`) are untested there, as are FAT/exFAT output drives where hard links fail.
- The "not writable" output check is only tested when not running as root; this VM runs as root, so that branch did not run.
- Fragmentation detection is structural. A fragment gap that happens to keep the structure valid (for example zeros inside JPEG scan data, or any gap inside BMP pixels or WAV samples) is not detected, and such a file is still reported complete. GIF detection is probabilistic.
- Power loss during a run (a `.part` file can remain after a crash or kill; the CLI handles Ctrl+C as cancel).
- Images larger than 4 GiB were tested only as sparse files; the 2 GiB benchmark is the largest real-data run.

- File system recovery: no image made by Windows, macOS, a camera or a phone; no compressed or encrypted NTFS file in the tests; the NTFS attribute list path and the exFAT intact-chain path are only tested with patched test images (the real tools did not produce those cases); exFAT only with exfat-fuse, not with the Windows or Linux kernel exFAT drivers; ext4 recovery only for files deleted without clearing the extents (`debugfs rm`); ext4 `meta_bg` refused, bigalloc not handled or tested, no journal replay; the benchmark below covers one generated NTFS image only.
- MP4/MOV, HEIC, MP3 and documents: only small generated files, none from real cameras, phones or office programs. A gap inside the media data (`mdat`) of an MP4/MOV or HEIC, or inside a document member, is not detected; such files are at most `structure_valid`. Fragmented MP4 recordings are common on camera cards and come back damaged or truncated.
- Integrity levels: only PNG can reach `verified`. `structure_valid` and `unverified` files can still contain wrong data.
- Disk imaging: only image files (up to 1.2 MiB in the end-to-end tests, sparse and generated files in the core tests); read errors only simulated with a test reader, not with failing hardware; physical devices disabled; not run on Windows.

Not implemented yet: raw devices and physical-disk imaging (by design in this MVP), other formats (RAW photo formats, AVIF, FLAC, whose end cannot be found strictly without decoding, MP3 without ID3v2 tag, MOV without `ftyp`), APFS and HFS+, NTFS LZNT1 decompression, carving restricted to free clusters, opening the output folder from the app, saving an analysis between sessions.

## Layout

| Path | |
|---|---|
| `crates/openrecover-core` | `source` (read-only access, device refusal), `formats` (signatures and parsers), `carve` (scan engine, scan-only and selected recovery), `preview` (read-only previews), `fs` (`part` MBR/GPT, partition search and file system detection, `fat`, `exfat`, `ntfs`, `ext4`, `recover`), `integrity` (integrity levels), `imaging` (read-only image copies), `output` (no-overwrite writer, free space), `manifest`, `history`, `service` with `dispatch` |
| `crates/openrecover-cli` | `openrecover` binary: `scan IMAGE --out DIR [--types jpeg,png,…] [--max-size jpeg=16M] [--json]`, `fs IMAGE [--partition N] [--json]`, `undelete IMAGE --partition N --out DIR (--ids 70,72 \| --all) [--json]` (`--all` takes deleted files only), `image SOURCE --out DEST [--resume] [--json]`, `history`, hidden `ipc <cmd> <json>` |
| `app/` | Tauri 2 + React 19 desktop app with OpenUI (`incubator/openui`) |

## Build and test

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --check
cargo check --target x86_64-pc-windows-msvc -p openrecover-core
cd app && npm ci && npm run typecheck && npm test && npm run build
node e2e/ui.e2e.mjs                       # needs target/debug/openrecover; SHOTS=<dir> saves screenshots
npx tauri build --debug --no-bundle
xvfb-run -a -s "-screen 0 1280x800x24" node e2e/native.e2e.mjs   # NATIVE_APP=<binary>, OPENRECOVER_DATA=<dir> optional
npm run tauri dev                          # desktop app, Vite port 5179
sudo crates/openrecover-core/tests/images/make-images.sh        # only to rebuild the committed file system test images (Linux, root, tools listed above)
sudo crates/openrecover-core/tests/images/make-more-images.sh   # exFAT, mixed MBR, truncated GPT, NTFS attribute list images
```

The native test drives the app through WebDriver on port 4524 (native driver on 4525).

The browser test starts Vite on port 5196 with a dev-only bridge (`/__bridge/<cmd>`, active only when `OPENRECOVER_BRIDGE_DATA` is set) that runs `openrecover ipc` for every call. All tests use generated images in temporary folders and delete them afterwards (`KEEP=1` keeps them). The file system tests decompress the committed images from `crates/openrecover-core/tests/images/` into temporary folders; the committed files are never opened for writing.

## Screenshots

`docs/screenshots/` (generated fixture data). Browser screenshots (Chromium) from `SHOTS=../docs/screenshots node e2e/ui.e2e.mjs`: search and selection (German) `openrecover-select-dark-{960,1280,1920}.png` and `openrecover-select-fs-dark-{960,1280,1920}.png`; carving view `openrecover-light-1280.png` (English), `openrecover-dark-{1280,1920,2560,3440,3840}.png` and `openrecover-settings-de.png` (German, dark); file system view `openrecover-fs-light-1280.png` (English, FAT32 partition) and `openrecover-fs-dark-{1280,1920,2560,3440,3840}.png` (German, NTFS partition); disk imaging `openrecover-imaging-light-1280.png` (English, after a resumed image) and `openrecover-imaging-dark-{1280,1920,2560,3440,3840}.png` (German). Native app screenshots from the native test: `openrecover-native-linux-webdriver.png` (now showing the disk imaging tab after a verified copy) and `openrecover-native-linux-xvfb.png`.

## CI verification

Last verified run before this section was written: [48395454144](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48395454144) on commit 4ddb047, conclusion success.

- Linux (ubuntu-latest): 44 Rust tests, 17 vitest tests, 21 browser end-to-end tests, 6 native GUI tests (tauri-driver, Xvfb)
- Windows (windows-latest runner): 44 Rust tests, 17 vitest tests, 6 native GUI tests (msedgedriver, WebView2); NSIS and MSI installers installed, started and uninstalled by the installer smoke test
- Rust counts include Tauri mock-runtime tests; those are not GUI tests.
- Windows was verified only on the GitHub runner (Windows Server, virtual hardware). Standard user: in full regression run [48407692138](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48407692138) a new local account in the Users group only installed the NSIS build per user (no administrator rights), the app ran for 20 s as that user with its WebView2 process, and the same user uninstalled it. Not verified: physical Windows 10/11 PCs, an interactive desktop session of a standard user, display scaling of 125-200 % (the runner display is 1024x768). See ecosystem/WINDOWS-MANUAL-TEST.md.
- Builds are unsigned development builds.

## Licence

Apache-2.0, see `LICENSE`.

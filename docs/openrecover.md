# OpenRecover

OpenRecover is part of the OpenSuite launcher, under **Dateien → OpenRecover**. The scanner works offline. Choose a byte-for-byte raw image such as an IMG or DD file, or select a physical device on Linux if the operating system grants read access. Browser analysis uses a local file and a worker. Windows and macOS currently support raw image analysis and previews. Verified recovery destinations, physical device access, SMART, and image creation are currently Linux features.

## Scan modes

| Mode | What it reads |
| --- | --- |
| Deep scan | Searches the whole source or a selected partition for contiguous JPG, PNG, PDF, ZIP, DOCX, XLSX, MP4 and WAV data. Files within allocated space can also appear. |
| File-system scan | Uses the optionally installed **The Sleuth Kit** tools `fls` and `icat` under Linux. Lists deleted directory entries, retaining available names, paths, and modification times, and reads file data using filesystem metadata. Support depends on the installed Sleuth Kit version and the remaining metadata for NTFS, FAT32, exFAT, or ext2/3/4. |
| Lost volume search | Looks for plausible NTFS, FAT32, exFAT and ext-family structures at sector boundaries outside known partitions. Treat these as candidates. Choose a candidate for a filesystem scan. |

The partition overview reads primary and extended MBR partitions and CRC-checked GPT tables, including the backup GPT. Whole-volume images are also recognised. MBR images use 512-byte logical sectors. The deep scan inspects up to 64 MiB per candidate and stops after 10,000 results. Interrupted image and signature scans can resume in the same window with the same source and scan settings. The session report persists the findings, scan status and SHA-256 of exported files. Reopening a report lets you inspect its contents. Starting a new scan creates a new result set.

An intact PNG label means the recognised chunk sequence and CRC checks passed. For other carved formats, the result shows that the scanner identified file boundaries. A file with damaged CRCs is labelled damaged. An incomplete candidate without a reliable length is listed as a finding but cannot be exported as a file. Files from filesystem metadata have unverified content integrity. Preview supports carved JPG and PNG files up to 8 MiB. A recovered file may contain stale or unrelated data.

## Source and destination handling

- Run OpenSuite from a different disk than a physical source. Use unmounted media or a hardware write blocker when preserving an original. Linux images are opened with `O_NOATIME`, which requires appropriate permissions. The optional filesystem tools reopen the image for reading and therefore require the image mount to be read-only or mounted with `noatime`.
- Linux writes require both ends to resolve to separate physical disks using kernel device identifiers. The app pins the selected directory, checks for device replacement, checks available space, and creates new files exclusively. Unverifiable targets such as network shares, virtual disks, or volume aggregations are rejected. When working from an image, keep the original media separate as well. An image file cannot identify the original disk on which its data was created.
- Cancel to stop between reads. A pending kernel read can delay cancellation. If a write fails or is cancelled, OpenRecover removes the in-progress output and retains completed outputs. Imaging performs a sequential copy and stops on an unreadable sector. Physically failing media may need a hardware imager or professional service.
- The module does not request elevated privileges, mount, repair, format or update partitions. Raw operations are available only to processes with existing device read permissions. SMART is optional, uses supported read-only backends from the installed smartmontools package, and depends on both permissions and the hardware bridge. A privileged helper is not included.
- SSD TRIM, overwritten sectors, encryption, and missing allocation metadata can make recovery impossible. Signature carving does not reconstruct fragmented files.

## Licensing and tests

The OpenSuite manifest declares GPL-3.0-or-later. The Sleuth Kit is invoked as a separately installed program. Its upstream licensing file lists component-specific terms including IPL, CPL and GPL. OpenRecover neither links against nor distributes that program or smartmontools, and adds no binaries to the portable distribution. [The Sleuth Kit licensing](https://github.com/sleuthkit/sleuthkit/blob/develop/licenses/README.md)

Run `npm run test:recover`. Tests generate temporary volume images with a known deleted FAT32 file, compare exported bytes to the original fixtures using SHA-256, and exercise malformed partition data, corrupt and fragmented content, interrupted operations, rejected sources and insufficient space. The optional FAT32 metadata test runs when The Sleuth Kit is installed. Physical devices are not used by the tests.

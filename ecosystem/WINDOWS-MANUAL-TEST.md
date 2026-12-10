# Windows manual test checklist

CI runs on GitHub's Windows Server runners. That is not Windows 11 on real hardware, so every item below still needs a person with a physical Windows 10 or 11 machine. Use a test account or a virtual machine, never a machine with the only copy of important files.

Record for each run: Windows edition and build (`winver`), display resolution and scale (Settings > System > Display), WebView2 runtime version (`edge://version` in Edge, or the Apps list), the installer file name and its SHA-256 (`Get-FileHash <file>`), and the OpenSuite commit it was built from.

## Install

- [ ] Download the `<app>-windows-unsigned` artifact from the CI run and compare the SHA-256 with the value published next to it.
- [ ] SmartScreen shows "Windows protected your PC" because the build is unsigned. Note it, then use "More info" > "Run anyway". Do not disable SmartScreen.
- [ ] NSIS installer (`*-setup.exe`): installs without asking for administrator rights; a Start menu entry appears.
- [ ] MSI installer (`*.msi`): installs (it may ask for administrator rights); a Start menu entry appears.
- [ ] Install as a standard (non-administrator) user with the NSIS installer.

## Start and window

- [ ] The app starts from the Start menu within a few seconds and shows its main window (no white or empty window).
- [ ] The title bar, icon and taskbar entry show the app's name.
- [ ] Display scale 100 %, 125 %, 150 % and 200 % (sign out and in after each change): text is sharp, nothing is cut off, no horizontal scroll bar at the default window size.
- [ ] Maximise on each monitor you have (for example 1920×1080, 2560×1440, 3440×1440, 3840×2160); drag the window between monitors with different scale.
- [ ] Light and dark theme follow Windows (Settings > Personalisation > Colours) and the in-app theme switch.
- [ ] Language: switch between German and English where the app offers it.

## Main workflow (per app)

- [ ] OpenHub: list the catalogue, open an app's details; trust status is shown. Do not install unknown packages. Settings: the catalogue sources table and its test button; Downloads page: pause and cancel a queued download; with the network unplugged the offline banner appears and nothing new installs; an error opens its details dialog and the copied report contains no proxy password. Programs installed outside OpenHub with the same name appear read-only and are not changed.
- [ ] OpenClean: scan a test folder, review the list, move items to quarantine, restore them. Only use a folder with copies of files.
- [ ] OpenDisk: drive list shows the real drives; sizes match Explorer; nothing is written.
- [ ] OpenMonitor: processor, memory and process list update; note the app's own memory in Task Manager after 1 minute and after 10 minutes.
- [ ] OpenSearch: index a test folder, search for a known file name and content.
- [ ] OpenRecover: open a disk image file (not a physical drive) and recover into a different folder. Make an image of a USB stick you own with a separate tool (the app does not read physical drives), formatted as exFAT, delete a few copied files, and check what OpenRecover lists and which integrity level it reports. Use the Disk imaging tab to copy an image file, cancel once, resume, and compare the SHA-256 with `certutil -hashfile`.
- [ ] OpenBackup: back up a test folder into a new repository with a password, change a file, back up again, verify, restore into an empty folder and compare; restore into the original folder and check that nothing is overwritten without asking.
- [ ] OpenBench: Quick profile; storage test only in a test folder; note the results with CPU, RAM and drive model, and whether the PC got hot or loud. Run the Quick profile twice and compare the two runs in History: a difference within the noise must not be called faster or slower.
- [ ] OpenGarage: add a vehicle, two fuel entries and a service with a document; export CSV and open it in Excel; backup and restore. Export the PDF report and open it in Edge or Acrobat (umlauts, page numbers, CHF formatting); run File → Verify backup; add a document with an expiry date in two weeks and check that a reminder appears.
- [ ] OpenParts: add articles and locations, book a receipt, an issue and a transfer, try to issue more than in stock (must be refused); CSV import with one wrong row; export a QR label as PNG and print it; if you have a USB barcode scanner, scan a QR label and a Code 128 label into the search field. Session 5: create a purchase order with two lines, receive part of it, then the rest; try to receive more than ordered (must need confirmation). Attach a PDF datasheet and open it (must open in your PDF program); attach a copy of a .bat or .exe file and press Open (must be refused, nothing may start). Print an A4 label sheet PDF at 100 % scale and, if you have a scanner, scan an EAN-13 and a Code128 label. Open an older OpenParts data folder copy: a backups/openparts-schema1-before-upgrade-*.sqlite file must appear.
- [ ] OpenCalc: run a voltage-drop example and compare it with your own calculation; export a PDF and check that the disclaimer is on every page. Results are not checked against NIN/IEC.
- [ ] OpenLearn: practise a few example questions, start and finish an exam, check the grade. Start a second exam, answer three questions, end the process in Task Manager, start the app again: the resume dialog must offer the exam with all three answers; resume it and submit.
- [ ] OpenPrivacy: compare at least five listed values with Windows Settings (telemetry level, advertising ID, location, camera, microphone); reading must not change anything. Then, as a standard user, open Changes (Ctrl+J shows the journal), plan one of the three listed per-user changes, check that the dialog shows the registry value, old and new value and the Microsoft source, apply it with your approval and compare the value in regedit (HKCU only). Restore it from the journal and check that the old value (or its absence) is back. If a policy sets the value, the change must be refused and the policy named.
- [ ] OpenDriver: compare the device count and one problem device (if any) with Device Manager; the app must not install or change drivers.
- [ ] OpenLauncher: with Steam, Epic or GOG installed, check that the games are found; start one game and check that the exact command was shown before it started. Close OpenLauncher while the game runs, start it again later and check that the session is listed with an estimated end time.
- [ ] OpenAsset: add a test folder with images, a PDF and a 3D file as library; check thumbnails, tags and search; the original files must stay unchanged (compare SHA-256 before and after).
- [ ] OpenOCR: recognise a scanned test page (German and English) with Tesseract installed as the README says; export searchable PDF and text; compare a few lines by hand.
- [ ] OpenFPS: with PresentMon installed by you, record a short run of a game you own; compare average FPS with the game's own counter or another tool; check the overlay over a windowed or borderless game (exclusive full screen is not supported).
- [ ] OpenVault (working name): create a test vault with an invented password, add entries, lock, unlock with a wrong and then the right password; copy a password and check that the clipboard is cleared after the set time. Never use real passwords for this test.
- [ ] OpenAudit (working name): run an audit as a standard user and once as administrator; compare five values with Windows Security, Windows Update and `net accounts`; note values shown as "not checked" and why. On a German Windows, note that password-policy values are reported as unknown (known limitation). The app must not change any setting.
- [ ] OpenIndex: index a test folder with PDF, DOCX, XLSX and text files; search a known phrase and open the cited page; leave generated answers off. Check in Resource Monitor that no network connection is opened.
- [ ] OpenSchema, OpenCable, OpenBIM: open the sample project, export PDF/XLSX/IFC/BCF as offered and open the exports in the program you normally use; results are planning aids only, not checked against NIN/IEC/EN.
- [ ] OpenMesh3D: open an STL, OBJ and 3MF file of your own; check the reported size and triangle count against your slicer; repair a mesh with a hole, export it and open the export in the slicer. The original file must stay unchanged.
- [ ] OpenPhoto: import a folder with copies of your photos (JPEG, PNG and, if you have them, RAW files); rate, tag and search; export a few as JPEG into a different folder. Try to export into the import folder with the same names: the app must refuse to overwrite the originals (compare SHA-256 before and after).
- [ ] OpenTranslate: translate a short text and a DOCX copy with the built-in engine (memory and glossary only); import a TMX and a CSV glossary; if you run LibreTranslate yourself on 127.0.0.1, add it and translate; check that an address on another computer is refused. Only add a DeepL or Google key if you own one: every online request must ask first, and the key must appear in Windows Credential Manager, not in a file.
- [ ] OpenPrint: add a printer only if you own one on your network (OctoPrint, Moonraker or PrusaLink); check status and temperatures against the printer's own display; do not start a print unless the bed is clear and you stay next to the printer.
- [ ] Type a long path (more than 60 characters) into a path field of OpenBackup and OpenParts and check that every character arrives (on the CI runner, WebDriver typing dropped one character; see the app READMEs).

## Network apps (only in your own network or one you are authorised to test)

- [ ] OpenTransfer: pair two of your own PCs in the same network, compare the device codes on both screens, send a folder of copies, check the received files (SHA-256) and that a third, unpaired PC is refused.
- [ ] OpenSync: sync a test folder between two of your own PCs; edit the same file on both while one is offline and check that a conflict copy is kept, not a silent overwrite.
- [ ] OpenNet: confirm only your own home network range; latency and route trace to your router; bandwidth between two OpenNet PCs; check that an address outside the list is refused.
- [ ] OpenDNS (working name): run it on 127.0.0.1 first and point one test PC's DNS to it; check blocking with a test list you wrote and that an address outside the allowed client range gets REFUSED. Do not expose it to the internet.
- [ ] Windows Firewall prompts: note which app asked for network access and whether the prompt named the app correctly. Do not turn the firewall off.

## Hardware-dependent values (stay "not verified" until checked here)

- [ ] OpenFPS: GPU load, VRAM and temperatures against Task Manager or the GPU vendor's tool; values that are not available must say why, not show zero.
- [ ] OpenDisk: SMART/NVMe values of a real drive against the drive vendor's tool.
- [ ] OpenBench: note CPU, RAM and drive model next to the results.

## Settings and data

- [ ] Change a setting, close the app, start it again: the setting is kept.
- [ ] The app's data folder is under `%APPDATA%` or `%LOCALAPPDATA%` as its README says.

## Close and uninstall

- [ ] Closing the window ends the process (check Task Manager: no leftover `msedgewebview2.exe` belonging to the app after a few seconds), unless the app documents a tray or background mode.
- [ ] Uninstall from Settings > Apps: the program folder and the Start menu entry are removed. Note whether the data folder is kept (expected unless the README says otherwise).

## Report

Send the notes, screenshots and anything unexpected as an issue in OpenSuite. Hardware verification stays "pending" in the registry until a checklist run on physical hardware is reported.

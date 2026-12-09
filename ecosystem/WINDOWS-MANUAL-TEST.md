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

- [ ] OpenHub: list the catalogue, open an app's details; trust status is shown. Do not install unknown packages.
- [ ] OpenClean: scan a test folder, review the list, move items to quarantine, restore them. Only use a folder with copies of files.
- [ ] OpenDisk: drive list shows the real drives; sizes match Explorer; nothing is written.
- [ ] OpenMonitor: processor, memory and process list update; note the app's own memory in Task Manager after 1 minute and after 10 minutes.
- [ ] OpenSearch: index a test folder, search for a known file name and content.
- [ ] OpenRecover: open a disk image file (not a physical drive) and recover into a different folder.
- [ ] Newer apps (OpenBackup, OpenBench, OpenGarage, OpenCalc and others): follow the "Use" section of each app's README.

## Settings and data

- [ ] Change a setting, close the app, start it again: the setting is kept.
- [ ] The app's data folder is under `%APPDATA%` or `%LOCALAPPDATA%` as its README says.

## Close and uninstall

- [ ] Closing the window ends the process (check Task Manager: no leftover `msedgewebview2.exe` belonging to the app after a few seconds), unless the app documents a tray or background mode.
- [ ] Uninstall from Settings > Apps: the program folder and the Start menu entry are removed. Note whether the data folder is kept (expected unless the README says otherwise).

## Report

Send the notes, screenshots and anything unexpected as an issue in OpenSuite. Hardware verification stays "pending" in the registry until a checklist run on physical hardware is reported.

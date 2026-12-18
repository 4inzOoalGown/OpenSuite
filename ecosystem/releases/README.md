# Preview builds and releases

All builds here are **unsigned development builds**. They are built and tested by OpenSuite CI on GitHub's Windows Server runners; they are not verified on physical Windows 10/11 PCs.

## Preview builds (works now, no extra permissions)

1. Each app workflow builds an NSIS setup, an MSI and the app executable on the Windows runner and checks that the executable and installer names carry the version from `tauri.conf.json`.
2. `preview.txt` lists one successful CI run per app. Changing it on a `claude/**` branch (or starting "Preview builds" by hand) runs `.github/workflows/preview-release.yml` with read-only permissions:
   - one artifact per app, `<app>-unsigned-preview`: NSIS setup, MSI, portable exe, `SHA256SUMS.txt`, `notes.md` (source commit, CI run, known limitations from the README at that commit), Windows screenshots from CI;
   - one combined artifact, `unsigned-preview-builds`, with all apps, `SHA256SUMS-all.txt`, the German guide `ANLEITUNG.md`, `WINDOWS-MANUAL-TEST.md`, and `Installieren.cmd` / `Deinstallieren.cmd` (`windows/Install-OpenApps.ps1` and `windows/Uninstall-OpenApps.ps1`: SHA-256 check, per-user silent NSIS install for the current user, uninstall of only these apps). The job `package-check` installs every app from the combined artifact with these scripts on the Windows runner, checks the program and start menu entry of each, and uninstalls them again.
   Artifacts are kept for 90 days and need a signed-in GitHub account to download.

## GitHub Releases (needs one owner action)

`.github/workflows/release.yml` ("Publish preview release") publishes one app's package from a successful "Preview builds" run as a GitHub pre-release titled "… (unsigned development build)". It is started by hand only and is the only workflow that asks for `contents: write`.

GitHub currently refuses it (HTTP 403) because the repository's default workflow token is read-only. To enable it, the owner changes **Settings → Actions → General → Workflow permissions** to **Read and write permissions**. Every other workflow in this repository declares `permissions: contents: read` (and `actions: read` where needed), so this does not give them write access; only `release.yml` asks for it. Leave "Allow GitHub Actions to create and approve pull requests" off.

Alternative without changing the setting: download the app artifact and create the release by hand, keeping "unsigned development build" in the title and attaching `SHA256SUMS.txt` and the notes.

No signing keys are used or stored. A production OpenHub catalogue is not published from these builds.

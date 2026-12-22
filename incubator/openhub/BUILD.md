# Building OpenHub

Requirements: Rust stable (tested locally with 1.97), Node.js 22 or newer, and a C compiler for the target: `ring` and `aws-lc-sys` (used by the TUF client `tough`) compile C code. On Windows this is the MSVC toolchain (Visual Studio Build Tools) that Tauri needs anyway. For Windows x86_64 the workspace enables the `prebuilt-nasm` feature of `aws-lc-rs`, so the assembly objects shipped in the `aws-lc-sys` crate are used when NASM is not installed; with NASM on the `PATH` they are built from source instead. Set `AWS_LC_SYS_PREBUILT_NASM=0` to forbid the prebuilt objects.

## Command-line tool

```bash
cargo build --release -p openhub-cli
```

The binary is `target/release/openhub` (`openhub.exe` on Windows).

## Desktop application

Linux needs the WebKitGTK development packages:

```bash
sudo apt-get install -y libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev
```

Then:

```bash
cd app && npm ci && npx tauri build
```

On Windows this produces an MSI and an NSIS installer under `target/release/bundle/`. They are **not code-signed**. Code signing needs a certificate that the project does not have yet; see WINDOWS-CODE-SIGNING.md.

Portable use: copy `openhub-app.exe` into a folder and create an empty file named `portable` beside it. Data is then kept in `OpenHub-Data/` in that folder.

## Icons

`app/src-tauri/icons/icon.svg` is the source. To regenerate the PNG, ICO and ICNS files, render it to a 1024×1024 PNG and run `npx tauri icon <png> -o src-tauri/icons`.

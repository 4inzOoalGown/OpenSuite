# Building OpenHub

Requirements: Rust stable (tested locally with 1.97), Node.js 22 or newer.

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

On Windows this produces an MSI and an NSIS installer under `target/release/bundle/`. They are **not code-signed**. Code signing needs a certificate that the project does not have yet.

Portable use: copy `openhub-app.exe` into a folder and create an empty file named `portable` beside it. Data is then kept in `OpenHub-Data/` in that folder.

## Icons

`app/src-tauri/icons/icon.svg` is the source. To regenerate the PNG, ICO and ICNS files, render it to a 1024×1024 PNG and run `npx tauri icon <png> -o src-tauri/icons`.

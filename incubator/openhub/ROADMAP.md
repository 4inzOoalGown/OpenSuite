# OpenHub roadmap

## 0.1 (this state, functional prototype)
- Signed catalogue with threshold, expiry and rollback protection
- Zip install, update, rollback, uninstall; MSI/NSIS download and verification
- CLI and desktop UI (German/English, light/dark)

## 0.2
- Windows build verified on real hardware, start-menu shortcuts for zip apps
- Root-of-trust document for key rotation (TUF-style root role): done in 0.3 as TUF metadata
- Resume interrupted downloads, parallel downloads with a limit
- Application dependencies from the ecosystem registry (e.g. OpenUI runtime)

## 0.3 (in progress)
- Self-update of OpenHub through its own update metadata
- Authenticode signature display for Windows installers (done; publisher check added)
- Mirrors and offline catalogue bundles on removable media
- TUF update metadata with migration from the signed catalogue (done in code; no production repository yet)
- Production TUF publishing: offline root and targets keys on hardware tokens, online timestamp signer, `tuftool` evaluation
- Ship the first `root.json` inside the signed installer
- Authenticode signing of OpenHub releases (WINDOWS-CODE-SIGNING.md); `publisher` required for Windows artifacts once all publishers sign

## Later
- Delta updates
- Organisation policies (pinned versions, allowed channels)

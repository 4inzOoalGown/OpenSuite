#!/usr/bin/env bash
# usage: prerelease.sh <app> <successful CI run id> [--publish]
set -euo pipefail
app=$1; run=$2; publish=${3:-}
root=$(git rev-parse --show-toplevel)
repo=$(gh repo view --json nameWithOwner --jq .nameWithOwner)
read -r concl sha url < <(gh run view "$run" --json conclusion,headSha,url --jq '"\(.conclusion) \(.headSha) \(.url)"')
[ "$concl" = success ] || { echo "run $run is $concl, not success" >&2; exit 1; }
ver=$(python3 -c "import json,sys;print(json.load(open(sys.argv[1]))['version'])" "$root/incubator/$app/app/src-tauri/tauri.conf.json")
name=$(python3 -c "import json,sys;print(json.load(open(sys.argv[1]))['productName'])" "$root/incubator/$app/app/src-tauri/tauri.conf.json")
tag="$app-v$ver-preview.${sha:0:7}"
work=$(mktemp -d)
gh run download "$run" -n "$app-windows-unsigned" -D "$work/win"
gh run download "$run" -n "$app-native-Windows" -D "$work/shots" 2>/dev/null || true
mkdir -p "$work/assets"
find "$work/win" -type f \( -name '*.msi' -o -name '*-setup.exe' \) -exec cp {} "$work/assets/" \;
exe=$(find "$work/win" -maxdepth 1 -name '*-app.exe' | head -1)
[ -n "$exe" ] && cp "$exe" "$work/assets/${name}_${ver}_x64_portable.exe"
find "$work/shots" -name '*.png' -exec cp {} "$work/assets/" \; 2>/dev/null || true
(cd "$work/assets" && sha256sum -- * > SHA256SUMS.txt)
cat > "$work/notes.md" <<NOTES
**Preview build, not a stable release. Unsigned.**

- Source: $sha ($repo, incubator/$app)
- Built and tested by CI run: $url
- Windows builds are not code-signed. Windows SmartScreen will warn; check the SHA-256 in SHA256SUMS.txt before running.
- Files: NSIS installer (per-user, no administrator rights), MSI installer (per-machine), portable exe (needs the Microsoft Edge WebView2 runtime, included in Windows 11).
- Tested only on GitHub's Windows Server runners and Linux under Xvfb. Not verified on physical Windows 10/11 hardware yet; see ecosystem/WINDOWS-MANUAL-TEST.md.
- Screenshots in the assets are from the CI native test on the Windows runner.

Install and full documentation: incubator/$app/README.md at $sha.

## Known limitations (from the README at ${sha:0:7})

NOTES
{ git -C "$root" show "$sha:incubator/$app/README.md" 2>/dev/null || cat "$root/incubator/$app/README.md"; } | python3 "$root/ecosystem/tools/readme-limits.py" >> "$work/notes.md"
echo "$tag"; cat "$work/assets/SHA256SUMS.txt"
if [ -n "${OUT:-}" ]; then
  mkdir -p "$OUT/$tag"
  cp "$work"/assets/* "$work/notes.md" "$OUT/$tag/"
  echo "$tag" > "$OUT/$tag/TAG"
fi
if [ "$publish" = --publish ]; then
  gh release create "$tag" --repo "$repo" --target "$sha" --prerelease --title "$name $ver preview (${sha:0:7}, unsigned)" --notes-file "$work/notes.md" "$work"/assets/*
fi
rm -rf "$work"

#!/usr/bin/env bash
# usage: extract-app.sh <app folder under incubator/> <destination> [branch]
set -euo pipefail
app=$1; dest=$2; branch=${3:-claude/import-from-opensuite}
root=$(git rev-parse --show-toplevel)
cd "$root"
src=$(git rev-parse --short HEAD)
git subtree split --prefix="incubator/$app" -b "split/$app" >/dev/null
mkdir -p "$dest"
git -C "$dest" init -q -b "$branch"
git -C "$dest" pull -q "$root" "split/$app"
git branch -D -q "split/$app"

mkdir -p "$dest/vendor/openui/tools" "$dest/.github/workflows" "$dest/.github/scripts"
cp -r incubator/openui/dist incubator/openui/react incubator/openui/LICENSE "$dest/vendor/openui/"
cp incubator/openui/tools/webdriver.mjs "$dest/vendor/openui/tools/"
printf 'Copied from OpenSuite %s (incubator/openui). Upstream: https://github.com/4inzOoalGown/OpenUI\nUpdate with ecosystem/tools/extract-app.sh or by copying dist/, react/ and tools/webdriver.mjs.\n' "$src" > "$dest/vendor/openui/SOURCE"
if grep -q "@registry" "incubator/$app/app/vite.config.ts"; then cp ecosystem/registry.json "$dest/vendor/registry.json"; fi
printf 'target/\nnode_modules/\ndist/\n!vendor/openui/dist/\n**/src-tauri/gen/\n' > "$dest/.gitignore"

wf=".github/workflows/$app.yml"
fault=$(sed -n 's/^      fault_crate: //p' "$wf")
smoke=$(sed -n 's/^      cli_smoke: //p' "$wf")
native=$(sed -n 's/^      native: //p' "$wf")
deps=$(sed -n "s/^      deps: '\?\([^']*\)'\?/\1/p" "$wf")
python3 - "$dest" "$app" "$fault" "$smoke" "${native:-false}" "$deps" <<'PY'
import re, sys
dest, app, fault, smoke, native, deps = sys.argv[1:]
s = open('.github/workflows/incubator-app.yml').read()
s = s.split('jobs:', 1)[1]
s = s.replace('incubator/${{ inputs.app }}/', '').replace('incubator/${{ inputs.app }}', '.')
s = re.sub(r"inputs\.app == '([a-z]+)'", lambda m: 'true' if m.group(1) == app else 'false', s)
s = s.replace('${{ inputs.app }}', app)
s = s.replace("inputs.fault_crate != ''", 'true' if fault else 'false').replace("inputs.fault_crate == ''", 'false' if fault else 'true')
s = s.replace('${{ inputs.fault_crate }}', fault)
s = s.replace("inputs.cli_smoke != ''", 'true' if smoke else 'false').replace('${{ inputs.cli_smoke }}', smoke or 'true')
s = s.replace('inputs.native', native).replace('inputs.extended', 'false')
s = s.replace(' -App ' + app, '')
s = re.sub(r"contains\(inputs\.deps, '([a-z]+)'\)", lambda m: 'true' if m.group(1) in deps.split() else 'false', s)
s = s.replace(f'node ecosystem/tools/versions.mjs {app}', 'node .github/scripts/versions.mjs --dir .')
steps = s.split('\n      - ')
keep = []
for st in steps:
    first = st.split('\n', 1)[0]
    if st.startswith('if: false\n') or '&& false &&' in first or first.endswith('&& false'):
        continue
    if st.startswith('if: true\n'):
        st = st[len('if: true\n'):].lstrip()
    st = st.replace('if: true && ', 'if: ').replace(' && true\n', '\n', 1)
    keep.append(st)
s = '\n      - '.join(keep)
s = s.replace('    defaults:\n      run:\n        working-directory: .\n', '').replace('\n        working-directory: .\n', '\n')
head = """name: CI

on:
  push:
  pull_request:
  workflow_dispatch:

permissions:
  contents: read

concurrency:
  group: ci-${{ github.ref }}
  cancel-in-progress: true

jobs:"""
open(f'{dest}/.github/workflows/ci.yml', 'w').write(head + s)
ps = open('.github/scripts/windows-installer-smoke.ps1').read()
ps = ps.replace('param([Parameter(Mandatory)][string]$App,', "param([string]$App = 'app',").replace('"incubator/$App/target/', '"target/')
open(f'{dest}/.github/scripts/windows-installer-smoke.ps1', 'w').write(ps)
open(f'{dest}/.github/scripts/versions.mjs', 'w').write(open('ecosystem/tools/versions.mjs').read())
extras = ['windows-edgedriver.ps1'] + (['windows-deps.ps1'] if deps else [])
for extra in extras:
    open(f'{dest}/.github/scripts/{extra}', 'w').write(open(f'.github/scripts/{extra}').read())
if app == 'openhub':
    sig = open('.github/scripts/windows-test-signing.ps1').read().replace('incubator/openhub/target', 'target').replace('Push-Location incubator/openhub', 'Push-Location .')
    open(f'{dest}/.github/scripts/windows-test-signing.ps1', 'w').write(sig)
PY
echo "$dest: $(git -C "$dest" log --oneline | wc -l) commits from incubator/$app at $src"

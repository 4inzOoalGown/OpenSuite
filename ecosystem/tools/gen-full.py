import glob, yaml
apps = []
for f in sorted(glob.glob('.github/workflows/*.yml')):
    w = yaml.safe_load(open(f))
    job = (w.get('jobs') or {}).get('app') or {}
    if job.get('uses') == './.github/workflows/incubator-app.yml':
        apps.append(job['with'])
out = ["name: Full regression", "", "on:", "  workflow_dispatch:", "    inputs:", "      extended:",
       "        description: Native sizes, Windows scale emulation and standard-user start", "        type: boolean", "        default: true", "  push:", "    branches: ['claude/**']", "    paths: ['.github/workflows/full.yml']",
       "", "permissions:", "  contents: read", "", "jobs:", "  registry:", "    uses: ./.github/workflows/registry.yml"]
for w in apps:
    out += [f"  {w['app']}:", "    uses: ./.github/workflows/incubator-app.yml", "    with:"]
    for k, v in w.items():
        out.append(f"      {k}: {str(v).lower() if isinstance(v, bool) else v}")
    if w.get('native'):
        out.append("      extended: ${{ github.event_name == 'push' || inputs.extended }}")
open('.github/workflows/full.yml', 'w').write('\n'.join(out) + '\n')

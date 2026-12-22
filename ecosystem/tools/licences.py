import json
import subprocess
import sys
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PERMISSIVE = {'MIT', 'Apache-2.0', 'BSD-2-Clause', 'BSD-3-Clause', 'ISC', 'Zlib', 'Unicode-3.0', 'Unicode-DFS-2016',
              'CC0-1.0', 'Unlicense', 'BSL-1.0', '0BSD', 'MIT-0', 'Apache-2.0 WITH LLVM-exception', 'CDLA-Permissive-2.0',
              'BlueOak-1.0.0', 'Python-2.0', 'CC-BY-4.0', 'OFL-1.1', 'NCSA', 'bzip2-1.0.6'}
WEAK = {'MPL-2.0', 'LGPL-2.1', 'LGPL-3.0', 'LGPL-2.1-or-later', 'LGPL-3.0-or-later', 'EPL-2.0'}


def ok(expr):
    if not expr:
        return 'unknown'
    alts = [a.strip(' ()') for a in expr.replace('/', ' OR ').split(' OR ')]
    for a in alts:
        parts = [p.strip(' ()') for p in a.split(' AND ')]
        if all(p in PERMISSIVE for p in parts):
            return 'permissive'
    for a in alts:
        parts = [p.strip(' ()') for p in a.split(' AND ')]
        if all(p in PERMISSIVE | WEAK for p in parts):
            return 'weak-copyleft'
    return 'review'


def cargo(app):
    out = subprocess.run(['cargo', 'metadata', '--locked', '--format-version', '1'], cwd=ROOT / 'incubator' / app,
                         capture_output=True, text=True)
    if out.returncode:
        return None
    m = json.loads(out.stdout)
    ws = set(m['workspace_members'])
    return [(p['name'], p['version'], p.get('license')) for p in m['packages'] if p['id'] not in ws]


def npm(app):
    p = ROOT / 'incubator' / app / 'app' / 'package-lock.json'
    if not p.exists():
        return []
    lock = json.loads(p.read_text())
    res = []
    for k, v in lock.get('packages', {}).items():
        if not k or v.get('dev') and '--prod' in sys.argv:
            continue
        lic = v.get('license')
        if isinstance(lic, dict):
            lic = lic.get('type')
        res.append((k.split('node_modules/')[-1], v.get('version'), lic))
    return res


apps = [a for a in sys.argv[1:] if not a.startswith('--')] or sorted(d.name for d in (ROOT / 'incubator').iterdir() if (d / 'Cargo.toml').exists())
bad = 0
for app in apps:
    for kind, items in (('cargo', cargo(app)), ('npm', npm(app))):
        if items is None:
            print(f'{app} {kind}: metadata unavailable (run cargo fetch first)')
            continue
        c = Counter(ok(l) for _, _, l in items)
        flagged = sorted({(n, v, l) for n, v, l in items if ok(l) in (('review', 'unknown', 'weak-copyleft') if '--all' in sys.argv else ('review', 'unknown'))})
        print(f'{app} {kind}: {len(items)} packages, ' + ', '.join(f'{k} {n}' for k, n in sorted(c.items())))
        for n, v, l in flagged:
            print(f'  {ok(l)}: {n} {v} {l}')
        bad += len(flagged)
sys.exit(1 if bad and '--strict' in sys.argv else 0)

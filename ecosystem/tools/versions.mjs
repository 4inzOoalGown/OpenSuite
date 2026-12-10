import { readFileSync, writeFileSync, existsSync, readdirSync } from 'node:fs';
import { join, dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { execFileSync } from 'node:child_process';

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '../..');
const INCUBATOR = join(ROOT, 'incubator');
const REGISTRY = join(ROOT, 'ecosystem/registry.json');
const SEMVER = /^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$/;

const read = (p) => readFileSync(p, 'utf8');
const json = (p) => JSON.parse(read(p));

export function workspaceVersion(cargoToml) {
  const m = cargoToml.match(/\[workspace\.package\][^[]*?\bversion\s*=\s*"([^"]+)"/s);
  return m ? m[1] : null;
}

function members(dir) {
  const out = [];
  const crates = join(dir, 'crates');
  if (existsSync(crates))
    for (const c of readdirSync(crates)) if (existsSync(join(crates, c, 'Cargo.toml'))) out.push(join(crates, c, 'Cargo.toml'));
  const tauri = join(dir, 'app/src-tauri/Cargo.toml');
  if (existsSync(tauri)) out.push(tauri);
  return out;
}

function crateInfo(path) {
  const t = read(path);
  const pkg = t.split(/^\[/m).find((s) => s.startsWith('package]')) ?? '';
  const name = pkg.match(/\bname\s*=\s*"([^"]+)"/)?.[1];
  if (/\bversion\.workspace\s*=\s*true/.test(pkg)) return { name, version: 'workspace' };
  return { name, version: pkg.match(/\bversion\s*=\s*"([^"]+)"/)?.[1] ?? null };
}

function lockVersions(lock, names) {
  const out = {};
  for (const block of lock.split('[[package]]')) {
    const name = block.match(/\bname = "([^"]+)"/)?.[1];
    if (names.includes(name)) out[name] = block.match(/\bversion = "([^"]+)"/)?.[1];
  }
  return out;
}

export function changelogVersion(md) {
  return md.match(/^##\s+v?(\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?)/m)?.[1] ?? null;
}

function tracked() {
  try {
    return new Set(execFileSync('git', ['ls-files', 'incubator/*/Cargo.toml'], { cwd: ROOT, encoding: 'utf8' }).split('\n').filter(Boolean).map((p) => p.split('/')[1]));
  } catch {
    return null;
  }
}

export function apps() {
  const t = tracked();
  return readdirSync(INCUBATOR).filter((a) => existsSync(join(INCUBATOR, a, 'Cargo.toml')) && existsSync(join(INCUBATOR, a, 'app/package.json')) && (!t || t.has(a))).sort();
}

function registryEntry(app) {
  if (!existsSync(REGISTRY)) return null;
  return json(REGISTRY).projects.find((p) => p.location === `OpenSuite/incubator/${app}`) ?? null;
}

export function collect(app, dir = join(INCUBATOR, app)) {
  const v = {};
  const cargo = read(join(dir, 'Cargo.toml'));
  v['Cargo.toml [workspace.package]'] = workspaceVersion(cargo);
  const crates = members(dir).map(crateInfo);
  for (const c of crates) if (c.version !== 'workspace') v[`crate ${c.name}`] = c.version;
  if (existsSync(join(dir, 'Cargo.lock'))) {
    const lv = lockVersions(read(join(dir, 'Cargo.lock')), crates.map((c) => c.name));
    for (const c of crates) v[`Cargo.lock ${c.name}`] = lv[c.name] ?? null;
  }
  const pkg = json(join(dir, 'app/package.json'));
  v['app/package.json'] = pkg.version ?? null;
  if (existsSync(join(dir, 'app/package-lock.json'))) {
    const lock = json(join(dir, 'app/package-lock.json'));
    v['app/package-lock.json'] = lock.version ?? null;
    v['app/package-lock.json packages[""]'] = lock.packages?.['']?.version ?? null;
  }
  const tauriPath = join(dir, 'app/src-tauri/tauri.conf.json');
  if (existsSync(tauriPath)) {
    const tv = json(tauriPath).version;
    v['tauri.conf.json'] = typeof tv === 'string' && tv.endsWith('.json') ? json(resolve(dirname(tauriPath), tv)).version : tv ?? null;
  }
  if (existsSync(join(dir, 'CHANGELOG.md'))) v['CHANGELOG.md'] = changelogVersion(read(join(dir, 'CHANGELOG.md')));
  return v;
}

export function check(app, dir, registryVersion) {
  const v = collect(app, dir);
  const want = v['Cargo.toml [workspace.package]'];
  const errors = [];
  if (!want) errors.push(`${app}: no [workspace.package] version in Cargo.toml`);
  else if (!SEMVER.test(want)) errors.push(`${app}: ${want} is not a semantic version`);
  for (const [k, got] of Object.entries(v)) if (want && got !== want) errors.push(`${app}: ${k} is ${got ?? 'missing'}, expected ${want}`);
  if (registryVersion !== undefined && want && registryVersion !== want) errors.push(`${app}: ecosystem/registry.json says ${registryVersion}, expected ${want}`);
  return { version: want, errors };
}

function setVersion(app, version) {
  const dir = join(INCUBATOR, app);
  const cargoPath = join(dir, 'Cargo.toml');
  writeFileSync(cargoPath, read(cargoPath).replace(/(\[workspace\.package\][^[]*?\bversion\s*=\s*")[^"]+(")/s, `$1${version}$2`));
  const crates = members(dir).map(crateInfo).map((c) => c.name);
  const lockPath = join(dir, 'Cargo.lock');
  if (existsSync(lockPath))
    writeFileSync(lockPath, read(lockPath).split('[[package]]').map((b) => {
      const name = b.match(/\bname = "([^"]+)"/)?.[1];
      return crates.includes(name) ? b.replace(/(\bversion = ")[^"]+(")/, `$1${version}$2`) : b;
    }).join('[[package]]'));
  const editVersion = (p, count) => {
    if (!existsSync(p)) return;
    let n = 0;
    writeFileSync(p, read(p).replace(/("version"\s*:\s*")([^"]+)(")/g, (m, a, v, b) => (n++ < count && !v.endsWith('.json') ? a + version + b : m)));
  };
  editVersion(join(dir, 'app/package.json'), 1);
  editVersion(join(dir, 'app/package-lock.json'), 2);
  editVersion(join(dir, 'app/src-tauri/tauri.conf.json'), 1);
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const args = process.argv.slice(2);
  if (args[0] === '--dir') {
    const dir = resolve(args[1] ?? '.');
    const { version, errors } = check('app', dir);
    for (const e of errors) console.error(e);
    if (errors.length) process.exit(1);
    console.log(`ok: ${version}`);
  } else if (args[0] === '--set') {
    const [, app, version] = args;
    if (!apps().includes(app) || !SEMVER.test(version ?? '')) {
      console.error('usage: versions.mjs --set <app> <x.y.z>');
      process.exit(2);
    }
    setVersion(app, version);
    console.log(`${app}: set to ${version}; update CHANGELOG.md and ecosystem/registry.json by hand`);
  } else {
    const list = args.length ? args : apps();
    let failed = 0;
    for (const app of list) {
      const reg = registryEntry(app);
      const { version, errors } = check(app, undefined, reg ? reg.version : undefined);
      if (errors.length) {
        failed++;
        for (const e of errors) console.error(e);
      } else console.log(`ok: ${app} ${version}`);
    }
    if (failed) process.exit(1);
  }
}

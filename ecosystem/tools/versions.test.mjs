import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, mkdirSync, writeFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { check, apps, workspaceVersion, changelogVersion } from './versions.mjs';

function fixture(v = {}) {
  const d = mkdtempSync(join(tmpdir(), 'versions-'));
  const ws = v.ws ?? '1.2.3';
  writeFileSync(join(d, 'Cargo.toml'), `[workspace]\nmembers = ["crates/x-core"]\n\n[workspace.package]\nversion = "${ws}"\nedition = "2021"\n`);
  mkdirSync(join(d, 'crates/x-core'), { recursive: true });
  writeFileSync(join(d, 'crates/x-core/Cargo.toml'), `[package]\nname = "x-core"\n${v.crate ? `version = "${v.crate}"` : 'version.workspace = true'}\n`);
  writeFileSync(join(d, 'Cargo.lock'), `version = 4\n\n[[package]]\nname = "serde"\nversion = "1.0.0"\n\n[[package]]\nname = "x-core"\nversion = "${v.lock ?? ws}"\n`);
  mkdirSync(join(d, 'app/src-tauri'), { recursive: true });
  writeFileSync(join(d, 'app/package.json'), JSON.stringify({ name: 'x', version: v.pkg ?? ws }));
  writeFileSync(join(d, 'app/package-lock.json'), JSON.stringify({ name: 'x', version: ws, packages: { '': { version: v.pkglock ?? ws } } }));
  writeFileSync(join(d, 'app/src-tauri/tauri.conf.json'), JSON.stringify({ version: v.tauri ?? ws }));
  if (v.changelog) writeFileSync(join(d, 'CHANGELOG.md'), `# Changelog\n\n## ${v.changelog} (unreleased)\n\n- x\n`);
  return d;
}

test('consistent versions pass', () => {
  const d = fixture({ changelog: '1.2.3' });
  assert.deepEqual(check('x', d, '1.2.3').errors, []);
  rmSync(d, { recursive: true });
});

test('each source of disagreement is reported', () => {
  for (const [k, msg] of [
    ['pkg', /app\/package.json is 9.9.9/],
    ['pkglock', /packages\[""\] is 9.9.9/],
    ['tauri', /tauri.conf.json is 9.9.9/],
    ['lock', /Cargo.lock x-core is 9.9.9/],
    ['crate', /crate x-core is 9.9.9/],
    ['changelog', /CHANGELOG.md is 9.9.9/],
  ]) {
    const d = fixture({ [k]: '9.9.9' });
    assert.match(check('x', d).errors.join('\n'), msg, k);
    rmSync(d, { recursive: true });
  }
});

test('registry mismatch is reported', () => {
  const d = fixture();
  assert.match(check('x', d, '0.0.1').errors.join('\n'), /registry.json says 0.0.1/);
  rmSync(d, { recursive: true });
});

test('parsers', () => {
  assert.equal(workspaceVersion('[workspace.package]\nversion = "0.3.0"\n[dependencies]\nversion = "1"'), '0.3.0');
  assert.equal(changelogVersion('# C\n\n## 0.3.0 (unreleased)\n## 0.2.0'), '0.3.0');
});

test('every incubator app is consistent', () => {
  assert.ok(apps().length >= 15);
  for (const a of apps()) assert.deepEqual(check(a).errors, [], a);
});

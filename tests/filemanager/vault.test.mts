// OpenFile/OpenStorage: Tresor öffnen und speichern, ohne das Master-Passwort zu behalten
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { stripTypeScriptTypes } from 'node:module';
const src = stripTypeScriptTypes(readFileSync(new URL('../../src/modules/storage/vault.ts', import.meta.url), 'utf8'));
const V: typeof import('../../src/modules/storage/vault.ts') = await import('data:text/javascript;base64,' + Buffer.from(src).toString('base64'));

const b64 = (u: Uint8Array) => Buffer.from(u).toString('base64');
async function lockAlt(conns: unknown, pw: string) {
  const salt = crypto.getRandomValues(new Uint8Array(16)), iv = crypto.getRandomValues(new Uint8Array(12));
  const base = await crypto.subtle.importKey('raw', new TextEncoder().encode(pw), 'PBKDF2', false, ['deriveKey']);
  const k = await crypto.subtle.deriveKey({ name: 'PBKDF2', hash: 'SHA-256', salt, iterations: 310000 }, base, { name: 'AES-GCM', length: 256 }, false, ['encrypt']);
  const data = await crypto.subtle.encrypt({ name: 'AES-GCM', iv }, k, new TextEncoder().encode(JSON.stringify(conns)));
  return { salt: b64(salt), iv: b64(iv), data: b64(new Uint8Array(data)) };
}
const conn = { id: 'a', name: 'NAS', kind: 'webdav' as const, url: 'https://nas', user: 'u', pass: 'geheim', insecure: false };

test('Tresor im bisherigen Format öffnen, mit Schlüssel neu speichern', async () => {
  const alt = await lockAlt([conn], 'passwort1');
  const o = await V.open(alt, 'passwort1');
  assert.equal(o.conns[0].pass, 'geheim');
  assert.equal(o.key.extractable, false);
  const neu = await V.relock([...o.conns, { ...conn, id: 'b' }], o.key, o.salt);
  assert.equal(neu.salt, alt.salt);
  assert.notEqual(neu.iv, alt.iv);
  assert.equal((await V.open(neu, 'passwort1')).conns.length, 2);
  await assert.rejects(V.open(neu, 'falsch'), /Master-Passwort falsch/);
});

test('Neuer Tresor ist leer und mit dem Passwort lesbar', async () => {
  const c = await V.create('neu123');
  assert.deepEqual(c.conns, []);
  assert.deepEqual((await V.open(c.locked, 'neu123')).conns, []);
});

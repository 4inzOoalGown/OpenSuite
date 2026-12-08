// Tresor für NAS-Zugangsdaten: AES-GCM mit Schlüssel aus dem Master-Passwort (PBKDF2, 310'000 Runden).
// Gespeichert wird nur der verschlüsselte Inhalt; ohne Master-Passwort ist er auf einem verlorenen Stick nicht lesbar.
export interface Conn { id: string; name: string; kind: 'webdav' | 'smb'; url: string; user: string; pass: string; insecure: boolean }
export interface Locked { salt: string; iv: string; data: string }

const b64 = (u: Uint8Array) => btoa(String.fromCharCode(...u));
const unb64 = (s: string) => Uint8Array.from(atob(s), (c) => c.charCodeAt(0));
async function key(pw: string, salt: Uint8Array) {
  const base = await crypto.subtle.importKey('raw', new TextEncoder().encode(pw), 'PBKDF2', false, ['deriveKey']);
  return crypto.subtle.deriveKey({ name: 'PBKDF2', hash: 'SHA-256', salt: salt as BufferSource, iterations: 310000 }, base, { name: 'AES-GCM', length: 256 }, false, ['encrypt', 'decrypt']);
}
export async function lock(conns: Conn[], pw: string): Promise<Locked> {
  const salt = crypto.getRandomValues(new Uint8Array(16)), iv = crypto.getRandomValues(new Uint8Array(12));
  const data = await crypto.subtle.encrypt({ name: 'AES-GCM', iv }, await key(pw, salt), new TextEncoder().encode(JSON.stringify(conns)));
  return { salt: b64(salt), iv: b64(iv), data: b64(new Uint8Array(data)) };
}
export async function unlock(l: Locked, pw: string): Promise<Conn[]> {
  try {
    const plain = await crypto.subtle.decrypt({ name: 'AES-GCM', iv: unb64(l.iv) as BufferSource }, await key(pw, unb64(l.salt)), unb64(l.data) as BufferSource);
    return JSON.parse(new TextDecoder().decode(plain));
  } catch { throw new Error('Master-Passwort falsch'); }
}

export interface Opened { conns: Conn[]; key: CryptoKey; salt: string }
export async function open(l: Locked, pw: string): Promise<Opened> {
  const k = await key(pw, unb64(l.salt));
  try {
    const plain = await crypto.subtle.decrypt({ name: 'AES-GCM', iv: unb64(l.iv) as BufferSource }, k, unb64(l.data) as BufferSource);
    return { conns: JSON.parse(new TextDecoder().decode(plain)), key: k, salt: l.salt };
  } catch { throw new Error('Master-Passwort falsch'); }
}
export async function create(pw: string): Promise<Opened & { locked: Locked }> {
  const salt = b64(crypto.getRandomValues(new Uint8Array(16)));
  const k = await key(pw, unb64(salt));
  return { conns: [], key: k, salt, locked: await relock([], k, salt) };
}
export async function relock(conns: Conn[], k: CryptoKey, salt: string): Promise<Locked> {
  const iv = crypto.getRandomValues(new Uint8Array(12));
  const data = await crypto.subtle.encrypt({ name: 'AES-GCM', iv }, k, new TextEncoder().encode(JSON.stringify(conns)));
  return { salt, iv: b64(iv), data: b64(new Uint8Array(data)) };
}

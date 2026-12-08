// OpenFile: Netzwerk-Verbindungen (WebDAV/SMB aus dem OpenStorage-Tresor, SFTP mit Schlüssel)
import { useState } from 'react';
import { I } from './icons';
import { cleanErr, fm, type SftpConn } from './api';
import { confirmDlg, Modal } from './ui';
import { desktop } from '../../suite/platform';
import { getSettings, setSettings } from '../../suite/settings';
import { create, open, relock, type Conn, type Locked } from '../storage/vault';

const KEY = 'opensuite.settings.v1';
function fresh(): any { try { return JSON.parse(localStorage.getItem(KEY) || '{}'); } catch { return {}; } }
export function saveModule(id: string, value: unknown) {
  const f = fresh();
  setSettings({ ...f, modules: { ...getSettings().modules, ...(f.modules || {}), [id]: value } });
}
export const readVault = (): Locked | null => (fresh().modules?.storage?.vault ?? (getSettings().modules.storage as any)?.vault) || null;
function saveVault(l: Locked) {
  const f = fresh();
  const st = { ...((f.modules || {}).storage || {}), vault: l };
  saveModule('storage', st);
}

export interface Vault { conns: Conn[]; key: CryptoKey; salt: string }
type Diag = { step: string; ok: boolean; ms: number; info: string }[];

export function NetTool({ vault, setVault, sftp, setSftp, openDav, openSftp, openPath, onClose }: {
  vault: Vault | null; setVault: (v: Vault | null) => void; sftp: SftpConn[]; setSftp: (l: SftpConn[]) => void;
  openDav: (c: Conn) => void; openSftp: (c: SftpConn) => void; openPath: (p: string) => void; onClose: () => void;
}) {
  const [pwIn, setPwIn] = useState('');
  const [pw2, setPw2] = useState('');
  const [msg, setMsg] = useState('');
  const [edit, setEdit] = useState<Conn | null>(null);
  const [editS, setEditS] = useState<SftpConn | null>(null);
  const [diag, setDiag] = useState<{ name: string; steps: Diag | null; err?: string } | null>(null);
  const [busy, setBusy] = useState('');
  const locked = readVault();

  async function unlockV() {
    setMsg('');
    try { const o = await open(locked!, pwIn); setPwIn(''); setVault({ conns: o.conns, key: o.key, salt: o.salt }); } catch (e) { setPwIn(''); setMsg(cleanErr(e)); }
  }
  async function createV() {
    if (pwIn.length < 6) return setMsg('Mindestens 6 Zeichen.');
    if (pwIn !== pw2) return setMsg('Die beiden Passwörter sind nicht gleich.');
    const o = await create(pwIn); setPwIn(''); setPw2(''); saveVault(o.locked); setVault({ conns: [], key: o.key, salt: o.salt });
  }
  async function persist(list: Conn[]) {
    if (readVault()?.salt !== vault!.salt) { setVault(null); setMsg('Der Tresor wurde inzwischen in „NAS & Daten“ geändert. Bitte neu entsperren und die Änderung wiederholen.'); return; }
    saveVault(await relock(list, vault!.key, vault!.salt)); setVault({ ...vault!, conns: list });
  }
  async function smb(c: Conn) {
    setBusy(c.id); setMsg('');
    try { const d = await desktop!.smbConnect(c.url, c.user, c.pass); openPath(d ? d + '\\' : c.url); onClose(); }
    catch (e) { setMsg(cleanErr(e)); } finally { setBusy(''); }
  }
  async function runDiag(name: string, c: any) {
    setDiag({ name, steps: null });
    try { setDiag({ name, steps: await fm.diagnose(c) }); } catch (e) { setDiag({ name, steps: [], err: cleanErr(e) }); }
  }

  return (
    <Modal title="Netzwerk und NAS" onClose={onClose} wide foot={<button className="btn" onClick={onClose}>Schliessen</button>}>
      <h3 className="of-h3">WebDAV und Netzlaufwerke</h3>
      <p className="hint">Dieselben Zugänge wie in „NAS & Daten“ (OpenStorage). Sie liegen verschlüsselt (AES-256, Master-Passwort) auf dem Stick, nie im Klartext.</p>
      {!vault && <div className="of-lock">
        <label className="fld"><span>Master-Passwort</span><input type="password" value={pwIn} autoFocus onChange={(e) => setPwIn(e.target.value)} onKeyDown={(e) => e.key === 'Enter' && (locked ? unlockV() : undefined)} /></label>
        {!locked && <label className="fld"><span>Nochmals</span><input type="password" value={pw2} onChange={(e) => setPw2(e.target.value)} onKeyDown={(e) => e.key === 'Enter' && createV()} /></label>}
        <button className="btn pri" onClick={locked ? unlockV : createV}><I name="lock" />{locked ? 'Tresor entsperren' : 'Tresor anlegen'}</button>
      </div>}
      {vault && <>
        <table className="tbl2 of-conns"><tbody>{vault.conns.map((c) => <tr key={c.id}>
          <td><b>{c.name}</b><div className="of-small muted">{c.kind === 'webdav' ? 'WebDAV' : 'Netzlaufwerk'} · {c.url}{c.kind === 'webdav' && c.url.startsWith('http:') ? ' · unverschlüsselt!' : ''}</div></td>
          <td className="row" style={{ justifyContent: 'flex-end' }}>
            {c.kind === 'webdav' ? <button className="btn sm pri" onClick={() => { openDav(c); onClose(); }}>Öffnen</button> : <button className="btn sm pri" disabled={busy === c.id} onClick={() => smb(c)}>{busy === c.id ? 'Verbinde …' : 'Verbinden'}</button>}
            <button className="btn sm" onClick={() => runDiag(c.name, c)}>Prüfen</button>
            <button className="btn sm ghost" onClick={() => setEdit(c)}>Bearbeiten</button>
          </td></tr>)}</tbody></table>
        {!vault.conns.length && <p className="muted">Noch keine Verbindung.</p>}
        <div className="row"><button className="btn sm" onClick={() => setEdit({ id: '', name: '', kind: 'webdav', url: 'https://', user: '', pass: '', insecure: false })}><I name="plus" />WebDAV / Netzlaufwerk</button><button className="btn sm ghost" onClick={() => setVault(null)}>Tresor sperren</button></div>
      </>}

      <h3 className="of-h3">SFTP</h3>
      <p className="hint">Über das OpenSSH von Windows, nur mit Schlüssel (oder SSH-Agent), ohne gespeichertes Passwort. Beim ersten Verbinden wird der Server-Schlüssel gemerkt, ändert er sich später, bricht die Verbindung ab. FTP ohne Verschlüsselung wird nicht angeboten.</p>
      <table className="tbl2 of-conns"><tbody>{sftp.map((c) => <tr key={c.id}><td><b>{c.name}</b><div className="of-small muted">{c.user ? c.user + '@' : ''}{c.host}:{c.port}{c.key ? ' · ' + c.key : ''}</div></td>
        <td className="row" style={{ justifyContent: 'flex-end' }}><button className="btn sm pri" onClick={() => { openSftp(c); onClose(); }}>Öffnen</button><button className="btn sm" onClick={() => runDiag(c.name, { kind: 'sftp', ...c })}>Prüfen</button><button className="btn sm ghost" onClick={() => setEditS(c)}>Bearbeiten</button></td></tr>)}</tbody></table>
      <div className="row"><button className="btn sm" onClick={() => setEditS({ id: '', name: '', host: '', port: 22, user: '', key: '' })}><I name="plus" />SFTP-Server</button></div>
      {msg && <p className="bad">{msg}</p>}

      {diag && <Modal title={`Verbindung prüfen: ${diag.name}`} onClose={() => setDiag(null)} foot={<button className="btn" onClick={() => setDiag(null)}>OK</button>}>
        {!diag.steps && <p className="muted">Wird geprüft …</p>}
        {diag.err && <p className="bad">{diag.err}</p>}
        {diag.steps && <ul className="of-diag">{diag.steps.map((s, i) => <li key={i} className={s.ok ? 'ok' : 'bad'}><I name={s.ok ? 'check' : 'warn'} /><div><b>{s.step}</b> <small className="muted">{s.ms} ms</small><div className="of-small">{s.info}</div></div></li>)}</ul>}
        {diag.steps?.every((s) => s.ok) && <p className="ok">Alles in Ordnung.</p>}
      </Modal>}

      {edit && <ConnEdit c={edit} onClose={() => setEdit(null)} onSave={async (c) => { const list = c.id ? vault!.conns.map((x) => (x.id === c.id ? c : x)) : [...vault!.conns, { ...c, id: Math.random().toString(36).slice(2, 10) }]; await persist(list); setEdit(null); }}
        onDelete={edit.id ? async () => { if (await confirmDlg('Verbindung löschen', `„${edit.name}“ löschen? Auf dem NAS wird nichts gelöscht.`, { ok: 'Löschen', danger: true })) { await persist(vault!.conns.filter((x) => x.id !== edit.id)); setEdit(null); } } : undefined} />}
      {editS && <SftpEdit c={editS} onClose={() => setEditS(null)} onSave={(c) => { setSftp(c.id ? sftp.map((x) => (x.id === c.id ? c : x)) : [...sftp, { ...c, id: Math.random().toString(36).slice(2, 10) }]); setEditS(null); }}
        onDelete={editS.id ? () => { setSftp(sftp.filter((x) => x.id !== editS.id)); setEditS(null); } : undefined} />}
    </Modal>
  );
}

function ConnEdit({ c, onClose, onSave, onDelete }: { c: Conn; onClose: () => void; onSave: (c: Conn) => void; onDelete?: () => void }) {
  const [v, setV] = useState(c);
  const set = (p: Partial<Conn>) => setV((x) => ({ ...x, ...p }));
  const err = !v.name.trim() ? 'Name fehlt' : v.kind === 'webdav' ? (!/^https?:\/\/[^/]+/.test(v.url) ? 'Adresse wie https://nas:5006' : '') : !/^\\\\[^\\]+\\[^\\]+/.test(v.url) ? 'Freigabe wie \\\\NAS\\Ordner' : '';
  return (
    <Modal title={c.id ? 'Verbindung bearbeiten' : 'Neue Verbindung'} onClose={onClose} foot={<>{onDelete && <button className="btn danger" onClick={onDelete} style={{ marginRight: 'auto' }}>Löschen</button>}<button className="btn" onClick={onClose}>Abbrechen</button><button className="btn pri" disabled={!!err} onClick={() => onSave(v)}>Speichern</button></>}>
      <div className="seg"><button className={v.kind === 'webdav' ? 'on' : ''} onClick={() => set({ kind: 'webdav', url: v.url.startsWith('http') ? v.url : 'https://' })}>WebDAV</button><button className={v.kind === 'smb' ? 'on' : ''} onClick={() => set({ kind: 'smb', url: v.url.startsWith('\\\\') ? v.url : '\\\\' })}>Netzlaufwerk (SMB)</button></div>
      <label className="fld"><span>Name</span><input value={v.name} onChange={(e) => set({ name: e.target.value })} autoFocus /></label>
      <label className="fld"><span>{v.kind === 'webdav' ? 'Adresse' : 'Freigabe'}</span><input value={v.url} onChange={(e) => set({ url: e.target.value.trim() })} spellCheck={false} /></label>
      <div className="of-g2"><label className="fld"><span>Benutzer</span><input value={v.user} onChange={(e) => set({ user: e.target.value })} autoComplete="off" /></label><label className="fld"><span>Passwort</span><input type="password" value={v.pass} onChange={(e) => set({ pass: e.target.value })} autoComplete="new-password" /></label></div>
      {v.kind === 'webdav' && <label className="of-chk"><input type="checkbox" checked={v.insecure} onChange={(e) => set({ insecure: e.target.checked })} />Selbst signiertes Zertifikat erlauben (nur im eigenen Netz)</label>}
      {v.kind === 'webdav' && v.url.startsWith('http:') && <p className="warn of-small">Ohne HTTPS gehen Passwort und Dateien unverschlüsselt durchs Netz. Nur im eigenen Netz verwenden.</p>}
      {err && <p className="muted of-small">{err}</p>}
    </Modal>
  );
}

function SftpEdit({ c, onClose, onSave, onDelete }: { c: SftpConn; onClose: () => void; onSave: (c: SftpConn) => void; onDelete?: () => void }) {
  const [v, setV] = useState(c);
  const set = (p: Partial<SftpConn>) => setV((x) => ({ ...x, ...p }));
  const err = !v.name.trim() ? 'Name fehlt' : !/^[\w.-]+$/.test(v.host) ? 'Server (Name oder IP) fehlt' : v.user && !/^[\w.@-]+$/.test(v.user) ? 'Benutzer ungültig' : !(v.port > 0 && v.port < 65536) ? 'Port ungültig' : '';
  return (
    <Modal title={c.id ? 'SFTP bearbeiten' : 'Neuer SFTP-Server'} onClose={onClose} foot={<>{onDelete && <button className="btn danger" onClick={onDelete} style={{ marginRight: 'auto' }}>Löschen</button>}<button className="btn" onClick={onClose}>Abbrechen</button><button className="btn pri" disabled={!!err} onClick={() => onSave(v)}>Speichern</button></>}>
      <label className="fld"><span>Name</span><input value={v.name} onChange={(e) => set({ name: e.target.value })} autoFocus /></label>
      <div className="of-g2"><label className="fld"><span>Server</span><input value={v.host} onChange={(e) => set({ host: e.target.value.trim() })} spellCheck={false} /></label><label className="fld"><span>Port</span><input type="number" value={v.port} onChange={(e) => set({ port: +e.target.value })} /></label></div>
      <label className="fld"><span>Benutzer</span><input value={v.user} onChange={(e) => set({ user: e.target.value.trim() })} /></label>
      <label className="fld"><span>Privater Schlüssel (leer = Standard oder SSH-Agent)</span><div className="row"><input style={{ flex: 1 }} value={v.key} onChange={(e) => set({ key: e.target.value })} spellCheck={false} /><button className="btn sm" onClick={async () => { const f = await fm.chooseFile('Schlüsseldatei wählen'); if (f) set({ key: f }); }}>Wählen …</button></div></label>
      {err && <p className="muted of-small">{err}</p>}
    </Modal>
  );
}

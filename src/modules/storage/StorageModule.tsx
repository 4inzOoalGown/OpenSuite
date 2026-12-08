import { useEffect, useState } from 'react';
import { Icon } from '../../suite/icons';
import { desktop } from '../../suite/platform';
import { moduleSettings, setModuleSettings, storedModuleSettings } from '../../suite/settings';
import { create as createVault, open as openVault, relock, type Conn, type Locked } from './vault';
import { dumpLocalStorage, restoreLocalStorage } from '../../suite/backup';

interface Entry { name: string; path: string; dir: boolean; size: number; date: string }
const NEW: Conn = { id: '', name: '', kind: 'webdav', url: 'https://', user: '', pass: '', insecure: false };
const sizeOf = (b: number) => (b < 1024 ? `${b} B` : b < 1048576 ? `${(b / 1024).toFixed(0)} KB` : b < 1073741824 ? `${(b / 1048576).toFixed(1)} MB` : `${(b / 1073741824).toFixed(2)} GB`);
const err = (e: any) => String(e?.message || e).replace(/^Error invoking remote method '[^']+': (Error: )?/, '');

export function parseDav(xml: string, baseUrl: string): Entry[] {
  const doc = new DOMParser().parseFromString(xml, 'application/xml');
  const basePath = decodeURIComponent(new URL(baseUrl.endsWith('/') ? baseUrl : baseUrl + '/').pathname);
  const all = Array.from(doc.getElementsByTagNameNS('DAV:', 'response')).map((r) => {
    const href = decodeURIComponent(r.getElementsByTagNameNS('DAV:', 'href')[0]?.textContent || '');
    const p = (href.startsWith('http') ? new URL(href).pathname : href);
    const rel = decodeURIComponent(p).replace(basePath, '').replace(/^\/+/, '');
    const dir = r.getElementsByTagNameNS('DAV:', 'collection').length > 0;
    const t = (n: string) => r.getElementsByTagNameNS('DAV:', n)[0]?.textContent || '';
    const name = t('displayname') || rel.replace(/\/+$/, '').split('/').pop() || '';
    return { name, path: rel.replace(/\/+$/, ''), dir, size: +t('getcontentlength') || 0, date: t('getlastmodified') ? new Date(t('getlastmodified')).toLocaleString('de-CH') : '' };
  });
  return all.slice(1).sort((a, b) => Number(b.dir) - Number(a.dir) || a.name.localeCompare(b.name, 'de'));
}

export default function StorageModule() {
  const saved = moduleSettings<{ vault: Locked | null }>('storage', { vault: null });
  const [vault, setVault] = useState<Locked | null>(saved.vault);
  const [key, setKey] = useState<{ key: CryptoKey; salt: string } | null>(null);
  const [pwIn, setPwIn] = useState('');
  const [pw2, setPw2] = useState('');
  const [conns, setConns] = useState<Conn[]>([]);
  const [edit, setEdit] = useState<Conn | null>(null);
  const [act, setAct] = useState<Conn | null>(null);
  const [cwd, setCwd] = useState('');
  const [entries, setEntries] = useState<Entry[] | null>(null);
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [msg, setMsg] = useState('');
  const [busy, setBusy] = useState(false);
  const [prog, setProg] = useState<{ i: number; n: number; name: string; p: number } | null>(null);
  const [drives, setDrives] = useState<{ status: string; drive: string; share: string }[]>([]);
  const [over, setOver] = useState(false);

  useEffect(() => { if (!desktop) return; desktop.smbList().then(setDrives); return desktop.onDavProgress(setProg); }, []);

  if (!desktop) return <div className="card" style={{ padding: 20 }}><p className="muted" style={{ margin: 0 }}>NAS & Daten braucht die Desktop-App (Netzwerkzugriff und Netzlaufwerke).</p></div>;

  const stored = () => storedModuleSettings<{ vault: Locked | null }>('storage')?.vault ?? vault;
  async function persist(list: Conn[]) {
    const cur = stored();
    if (!key || (cur && cur.salt !== key.salt)) { setKey(null); setConns([]); setAct(null); setEntries(null); setVault(cur); setMsg('Der Tresor wurde inzwischen in einem anderen Fenster geändert. Bitte neu entsperren und die Änderung wiederholen.'); return; }
    const l = await relock(list, key.key, key.salt);
    setVault(l); setModuleSettings('storage', { vault: l }); setConns(list);
  }
  async function open() {
    setMsg('');
    const cur = stored();
    try { const o = await openVault(cur!, pwIn); setPwIn(''); setVault(cur); setConns(o.conns); setKey({ key: o.key, salt: o.salt }); } catch (e: any) { setPwIn(''); setMsg(err(e)); }
  }
  async function create() {
    if (pwIn.length < 6) return setMsg('Mindestens 6 Zeichen.');
    if (pwIn !== pw2) return setMsg('Die beiden Passwörter sind nicht gleich.');
    const o = await createVault(pwIn); setPwIn(''); setPw2('');
    setKey({ key: o.key, salt: o.salt }); setVault(o.locked); setModuleSettings('storage', { vault: o.locked }); setConns([]); setMsg('Tresor angelegt.');
  }

  async function list(c: Conn, rel: string) {
    setBusy(true); setMsg('');
    try { setEntries(parseDav(await desktop!.davList(c, rel), c.url)); setCwd(rel); setSelected(new Set()); }
    catch (e: any) { setMsg(err(e)); setEntries(null); }
    finally { setBusy(false); }
  }
  async function connect(c: Conn) {
    setAct(c); setEntries(null); setCwd('');
    if (c.kind === 'webdav') return list(c, '');
    setBusy(true); setMsg('');
    try { const d = await desktop!.smbConnect(c.url, c.user, c.pass); setDrives(await desktop!.smbList()); setMsg(d ? `Verbunden als Laufwerk ${d}` : 'Verbunden'); if (d) desktop!.openPath(d + '\\'); }
    catch (e: any) { setMsg(err(e)); }
    finally { setBusy(false); }
  }
  const up = cwd.split('/').slice(0, -1).join('/');
  const crumbs = cwd ? cwd.split('/') : [];

  async function upload(files: File[]) {
    if (!act || act.kind !== 'webdav' || !files.length) return;
    setBusy(true);
    try {
      await desktop!.davUpload(act, cwd, await Promise.all(files.map(async (f) => { const p = desktop!.pathForFile(f); return p ? { name: f.name, path: p } : { name: f.name, data: new Uint8Array(await f.arrayBuffer()) }; })));
      setMsg(`${files.length} Datei(en) hochgeladen`); await list(act, cwd);
    } catch (e: any) { setMsg(err(e)); } finally { setBusy(false); setProg(null); }
  }
  async function download() {
    if (!act || !entries) return;
    const items = entries.filter((e) => selected.has(e.path) && !e.dir);
    if (!items.length) return setMsg('Dateien anhaken (Ordner werden nicht heruntergeladen).');
    setBusy(true);
    try { const r = await desktop!.davDownload(act, items); if (r) setMsg(`${r.length} Datei(en) gespeichert`); }
    catch (e: any) { setMsg(err(e)); } finally { setBusy(false); setProg(null); }
  }
  async function mkdir() {
    const n = (document.getElementById('nas-new') as HTMLInputElement)?.value.trim();
    if (!act || !n) return;
    try { await desktop!.davMkdir(act, (cwd ? cwd + '/' : '') + n); await list(act, cwd); } catch (e: any) { setMsg(err(e)); }
  }
  async function remove() {
    if (!act || !selected.size) return;
    if (!confirm(`${selected.size} Element(e) auf dem NAS löschen? Das lässt sich hier nicht rückgängig machen (je nach NAS landet es im Papierkorb).`)) return;
    setBusy(true);
    try { for (const p of selected) await desktop!.davDelete(act, p); await list(act, cwd); } catch (e: any) { setMsg(err(e)); } finally { setBusy(false); }
  }

  // ---------- Stick-Daten aufs NAS sichern / vom NAS holen ----------
  const BK = 'OpenSuite-Sicherungen';
  async function backupToNas() {
    if (!act || act.kind !== 'webdav') return;
    setBusy(true); setMsg('Sicherung wird erstellt …');
    try {
      const zip = await desktop!.backupCreate(dumpLocalStorage(), { scans: false });
      try { await desktop!.davMkdir(act, BK); } catch { /* gibt es schon */ }
      await desktop!.davUpload(act, BK, [{ name: zip.split(/[\\/]/).pop()!, path: zip }]);
      // nur die letzten 5 behalten
      const old = parseDav(await desktop!.davList(act, BK), act.url).filter((x) => !x.dir && /^OpenSuite-Sicherung/.test(x.name)).sort((a, b) => b.name.localeCompare(a.name)).slice(5);
      for (const o of old) await desktop!.davDelete(act, o.path);
      setMsg(`Aufs NAS gesichert: ${BK}/${zip.split(/[\\/]/).pop()}`);
      if (cwd === '' || cwd === BK) await list(act, cwd);
    } catch (e: any) { setMsg(err(e)); } finally { setBusy(false); setProg(null); }
  }
  async function restoreFromNas() {
    if (!act || act.kind !== 'webdav') return;
    setBusy(true); setMsg('');
    try {
      const all = parseDav(await desktop!.davList(act, BK), act.url).filter((x) => !x.dir && /\.zip$/i.test(x.name)).sort((a, b) => b.name.localeCompare(a.name));
      if (!all.length) { setMsg('Auf diesem NAS gibt es noch keine OpenSuite-Sicherung.'); return; }
      const newest = all[0];
      if (!confirm(`Neueste Sicherung „${newest.name}“ vom NAS holen? Die Daten auf diesem Stick werden ersetzt.`)) return;
      const tmp = await desktop!.backupTempDir();
      const [zip] = (await desktop!.davDownload(act, [{ path: newest.path, name: newest.name }], tmp)) || [];
      if (!zip) return;
      restoreLocalStorage(await desktop!.backupRestore(zip));
      setMsg('Wiederhergestellt. OpenSuite startet neu …'); setTimeout(() => desktop!.relaunch(), 800);
    } catch (e: any) { setMsg(err(e)); } finally { setBusy(false); setProg(null); }
  }

  // ---------- gesperrt / neu ----------
  if (!key) return (
    <div className="nas-lock card">
      <h2>{vault ? 'Tresor entsperren' : 'Tresor anlegen'}</h2>
      <p className="muted" style={{ margin: 0 }}>{vault ? 'Die NAS-Zugänge sind mit deinem Master-Passwort verschlüsselt.' : 'Lege ein Master-Passwort fest. Damit werden die NAS-Zugänge verschlüsselt auf dem Stick gespeichert. Geht der Stick verloren, sind sie ohne dieses Passwort nicht lesbar.'}</p>
      <label className="fld"><span>Master-Passwort</span><input type="password" value={pwIn} autoFocus onChange={(e) => setPwIn(e.target.value)} onKeyDown={(e) => e.key === 'Enter' && (vault ? open() : undefined)} /></label>
      {!vault && <label className="fld"><span>Nochmals</span><input type="password" value={pw2} onChange={(e) => setPw2(e.target.value)} onKeyDown={(e) => e.key === 'Enter' && create()} /></label>}
      <button className="btn pri" onClick={vault ? open : create}>{vault ? 'Entsperren' : 'Anlegen'}</button>
      {!vault && <p className="hint" style={{ margin: 0 }}>Das Master-Passwort lässt sich nicht wiederherstellen. Vergessen = Zugänge neu eintragen.</p>}
      {msg && <p className="bad" style={{ margin: 0, fontSize: 13 }}>{msg}</p>}
    </div>
  );

  return (
    <div className="nas">
      <aside className="card nas-side">
        <div className="row" style={{ justifyContent: 'space-between' }}><h3>Verbindungen</h3><button className="btn sm ghost" onClick={() => { setKey(null); setConns([]); setAct(null); setEntries(null); }}>Sperren</button></div>
        {conns.map((c) => <button key={c.id} className={'item2' + (act?.id === c.id ? ' on' : '')} onClick={() => connect(c)}><Icon name={c.kind === 'webdav' ? 'storage' : 'folder'} /><span>{c.name}</span><small className="muted" style={{ marginLeft: 'auto' }}>{c.kind === 'webdav' ? 'WebDAV' : 'SMB'}</small></button>)}
        {!conns.length && <p className="muted" style={{ fontSize: 13, margin: 0 }}>Noch keine Verbindung.</p>}
        <div className="row"><button className="btn sm" onClick={() => setEdit({ ...NEW, id: Math.random().toString(36).slice(2) })}><Icon name="plus" />Neue Verbindung</button>
          {act && <button className="btn sm ghost" onClick={() => setEdit({ ...act })}>Bearbeiten</button>}</div>
        {drives.length > 0 && (<><h3 style={{ marginTop: 8 }}>Verbundene Laufwerke</h3>
          {drives.map((d) => <div key={d.drive} className="bim-row"><button className="tree-el" onClick={() => desktop!.openPath(d.drive + '\\')}><b>{d.drive}</b><small>{d.share}</small></button><button className="btn sm ghost" onClick={async () => { await desktop!.smbDisconnect(d.drive).catch((e) => setMsg(err(e))); setDrives(await desktop!.smbList()); }}>Trennen</button></div>)}</>)}
        <details className="nas-help"><summary>Von unterwegs aufs NAS?</summary>
          <p>Am einfachsten über <b>WebDAV mit HTTPS</b>: Im NAS WebDAV einschalten (Synology: Paketzentrum „WebDAV Server“, Port 5006; QNAP: Systemsteuerung → Netzwerk- & Dateidienste → WebDAV) und den Port im Router nach aussen freigeben. Adresse z. B. <code>https://meinnas.ddns.net:5006</code>.</p>
          <p>Sicherer ist ein <b>VPN</b> (z. B. WireGuard, Tailscale, im NAS oder Router). Dann funktioniert auch das Netzlaufwerk (<code>\\NAS\Freigabe</code>) von überall.</p>
        </details>
      </aside>

      <section className="card nas-main" onDragOver={(e) => { if (act?.kind === 'webdav') { e.preventDefault(); setOver(true); } }} onDragLeave={() => setOver(false)} onDrop={(e) => { e.preventDefault(); setOver(false); upload(Array.from(e.dataTransfer.files)); }}>
        {edit ? (
          <div className="nas-form">
            <h3>{conns.some((c) => c.id === edit.id) ? 'Verbindung bearbeiten' : 'Neue Verbindung'}</h3>
            <div className="seg"><button className={edit.kind === 'webdav' ? 'on' : ''} onClick={() => setEdit({ ...edit, kind: 'webdav', url: edit.url.startsWith('\\\\') ? 'https://' : edit.url })}>WebDAV (von überall)</button><button className={edit.kind === 'smb' ? 'on' : ''} onClick={() => setEdit({ ...edit, kind: 'smb', url: edit.url.startsWith('http') ? '\\\\' : edit.url })}>Netzlaufwerk (SMB)</button></div>
            <label className="fld"><span>Name</span><input value={edit.name} placeholder="z. B. NAS Büro" onChange={(e) => setEdit({ ...edit, name: e.target.value })} /></label>
            <label className="fld"><span>{edit.kind === 'webdav' ? 'Adresse' : 'Freigabe'}</span><input value={edit.url} placeholder={edit.kind === 'webdav' ? 'https://meinnas.ddns.net:5006/home' : '\\\\NAS\\Daten'} onChange={(e) => setEdit({ ...edit, url: e.target.value })} /></label>
            <div className="g2"><label className="fld"><span>Benutzer</span><input value={edit.user} autoComplete="off" onChange={(e) => setEdit({ ...edit, user: e.target.value })} /></label>
              <label className="fld"><span>Passwort</span><input type="password" value={edit.pass} autoComplete="new-password" onChange={(e) => setEdit({ ...edit, pass: e.target.value })} /></label></div>
            {edit.kind === 'webdav' && <label className="chk"><input type="checkbox" checked={edit.insecure} onChange={(e) => setEdit({ ...edit, insecure: e.target.checked })} /> Zertifikat nicht prüfen (nur für das eigene NAS mit selbst signiertem Zertifikat)</label>}
            {edit.kind === 'webdav' && edit.url.startsWith('http://') && <p className="warn" style={{ margin: 0, fontSize: 13 }}>Ohne https:// gehen Passwort und Dateien unverschlüsselt durchs Netz. Nur im eigenen Netz verwenden.</p>}
            <div className="row">
              <button className="btn pri" disabled={!edit.name || edit.url.length < 8} onClick={async () => { const l = conns.some((c) => c.id === edit.id) ? conns.map((c) => (c.id === edit.id ? edit : c)) : [...conns, edit]; await persist(l); setEdit(null); }}>Speichern</button>
              <button className="btn" onClick={() => setEdit(null)}>Abbrechen</button>
              {conns.some((c) => c.id === edit.id) && <button className="btn ghost" onClick={async () => { if (confirm(`Verbindung „${edit.name}“ löschen?`)) { await persist(conns.filter((c) => c.id !== edit.id)); setEdit(null); setAct(null); setEntries(null); } }}><Icon name="x" />Löschen</button>}
            </div>
          </div>
        ) : !act ? <div className="empty">Verbindung links wählen oder neu anlegen.</div> : act.kind === 'smb' ? (
          <div className="nas-form"><h3>{act.name}</h3><p className="muted" style={{ margin: 0 }}>{act.url}</p>
            <div className="row"><button className="btn pri" onClick={() => connect(act)}>Verbinden und öffnen</button></div>
            <p className="hint" style={{ margin: 0 }}>Das Laufwerk wird nur für diese Windows-Sitzung verbunden und beim Abmelden wieder getrennt.</p></div>
        ) : (<>
          <div className="nas-bar">
            <button className="btn sm" disabled={!cwd} onClick={() => list(act, up)}>↑</button>
            <div className="crumbs"><button onClick={() => list(act, '')}>{act.name}</button>{crumbs.map((c, i) => <span key={i}> / <button onClick={() => list(act, crumbs.slice(0, i + 1).join('/'))}>{c}</button></span>)}</div>
            <span className="sp" />
            <label className="btn sm"><Icon name="plus" />Hochladen<input type="file" hidden multiple onChange={(e) => { upload(Array.from(e.target.files || [])); e.target.value = ''; }} /></label>
            <button className="btn sm" disabled={!selected.size} onClick={download}><Icon name="download" />Herunterladen</button>
            <button className="btn sm ghost" disabled={!selected.size} onClick={remove}><Icon name="x" />Löschen</button>
          </div>
          <div className="row nas-backup">
            <span className="muted" style={{ fontSize: 12.5 }}>Stick-Daten:</span>
            <button className="btn sm" disabled={busy} onClick={backupToNas}>Aufs NAS sichern</button>
            <button className="btn sm" disabled={busy} onClick={restoreFromNas}>Neueste Sicherung holen</button>
          </div>
          <div className="row"><input id="nas-new" className="p3-name" style={{ maxWidth: 240 }} placeholder="Neuer Ordner" /><button className="btn sm" onClick={mkdir}>Anlegen</button></div>
          {prog && <div className="scan-prog"><small>{prog.name} ({prog.i + 1}/{prog.n})</small><div className="prog"><div style={{ width: `${Math.max(3, prog.p * 100)}%` }} /></div></div>}
          <div className={'nas-files' + (over ? ' over' : '')}>
            {busy && !entries && <p className="muted">Verbinde …</p>}
            {entries && (<table className="tbl2"><thead><tr><th style={{ width: 24 }}><input type="checkbox" checked={!!entries.length && selected.size === entries.length} onChange={(e) => setSelected(e.target.checked ? new Set(entries.map((x) => x.path)) : new Set())} /></th><th>Name</th><th>Grösse</th><th>Geändert</th></tr></thead><tbody>
              {entries.map((x) => <tr key={x.path} onDoubleClick={() => x.dir && list(act, x.path)} className={selected.has(x.path) ? 'on' : ''}>
                <td><input type="checkbox" checked={selected.has(x.path)} onChange={() => { const n = new Set(selected); n.has(x.path) ? n.delete(x.path) : n.add(x.path); setSelected(n); }} /></td>
                <td>{x.dir ? <button className="link" onClick={() => list(act, x.path)}>📁 {x.name}</button> : x.name}</td><td>{x.dir ? '' : sizeOf(x.size)}</td><td>{x.date}</td></tr>)}
              {!entries.length && <tr><td colSpan={4} className="muted">Leerer Ordner. Dateien hierher ziehen zum Hochladen.</td></tr>}
            </tbody></table>)}
          </div>
        </>)}
        {msg && <p className="hint" style={{ margin: 0 }}>{msg}</p>}
      </section>
    </div>
  );
}

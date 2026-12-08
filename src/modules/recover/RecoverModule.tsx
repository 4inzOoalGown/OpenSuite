import { useEffect, useMemo, useRef, useState } from 'react';
import { Icon } from '../../suite/icons';
import { desktop, download } from '../../suite/platform';
import { AbortedError, RecoverClient, type Summary } from './engine/client';
import { SIGS } from './engine/carve';
import { FS_NAME, encrypted, unsupported } from './engine/partitions';
import type { SourceDesc, State } from './engine/scan';
import type { Found, Part, Progress, Status } from './engine/types';
import { Preview } from './preview';

interface DiskPart { number: number; path: string; start: number; size: number; letter: string; fs: string; label: string; mount: string }
interface Disk { id: string; path: string; name: string; serial: string; size: number; sector: number; bus: string; ssd: boolean | null; trim: boolean | null; removable: boolean; system: boolean; readOnly: boolean; health: string; parts: DiskPart[] }
interface Src { handle?: string; name: string; size: number; kind: 'disk' | 'image'; path: string; disk?: Disk; part?: DiskPart }
interface SessionInfo { id: string; source: SourceDesc; updated: string; files: number; deep: State['deep'] }
type Busy = { what: 'open' | 'quick' | 'deep' | 'lost' | 'recover' | 'image'; job?: string } | null;

const api = desktop?.recover ? (op: string, args?: unknown) => desktop!.recover!(op, args) : null;
const err = (e: unknown) => String((e as Error)?.message || e).replace(/^Error invoking remote method '[^']+': (Error: )?/, '');
const size = (b: number) => (b < 1024 ? `${b} B` : b < 1048576 ? `${(b / 1024).toFixed(0)} KB` : b < 1073741824 ? `${(b / 1048576).toFixed(1)} MB` : b < 1099511627776 ? `${(b / 1073741824).toFixed(2)} GB` : `${(b / 1099511627776).toFixed(2)} TB`);
const date = (t?: number) => (t ? new Date(t).toLocaleString('de-CH', { dateStyle: 'short', timeStyle: 'short' }) : '');
const STATUS: Record<Status, [string, string]> = { intact: ['intakt', 'ok'], partial: ['teilweise', 'warn'], corrupt: ['beschädigt', 'bad'], unchecked: ['ungeprüft', 'muted'] };
const ORIGIN: Record<string, string> = { ntfs: 'NTFS', fat: 'FAT', exfat: 'exFAT', ext: 'ext4', carve: 'Signatur' };
const GROUPS = ['Bilder', 'Dokumente', 'Archive', 'Video', 'Audio', 'Datenbanken'] as const;
const ROWS = 1500;
const fsName = (fs: string | null) => (fs ? FS_NAME[fs] || fs : 'unbekannt');
const partLabel = (p: Part) => `${p.index + 1}${p.scheme === 'lost' ? ' (verloren)' : ''}`;
const canQuick = (p: Part) => !!p.fs && ['ntfs', 'fat12', 'fat16', 'fat32', 'exfat', 'ext'].includes(p.fs);

function warnings(src: Src | null, sum: Summary | null, smart: { failing?: boolean } | null, bad: number, platform = '') {
  const w: [string, string][] = [];
  const d = src?.disk;
  w.push(['warn', 'Nichts mehr auf diesen Datenträger speichern und nichts darauf installieren: jede Schreibaktion kann gelöschte Daten überschreiben. OpenRecover liest nur.']);
  if (d?.ssd) w.push(['warn', 'SSD: Nach dem Löschen gibt das Laufwerk die Blöcke meist per TRIM frei, sie lesen sich danach als Nullen. Dann ist die Datei nicht mehr zu retten. OpenRecover prüft das pro Datei und zeigt es an.']);
  if (d && d.ssd === null) w.push(['muted', 'Ob es eine SSD ist, liess sich nicht feststellen. Bei SSDs und vielen USB-Sticks sind gelöschte Daten oft schon gelöscht (TRIM).']);
  if (platform === 'darwin' && d && !d.removable && (d.bus === 'Apple Fabric' || d.ssd)) w.push(['bad', 'Interne SSD eines Macs mit Apple-Chip oder T2-Chip: Die Daten liegen dort immer hardwareverschlüsselt. Beim Rohlesen kommen meist nur verschlüsselte Blöcke an, die Signatursuche findet dann nichts. Externe Laufwerke und USB-Sticks sind nicht betroffen.']);
  if (d?.system) w.push(['bad', 'Systemlaufwerk: Das Betriebssystem schreibt laufend darauf und überschreibt dabei gelöschte Bereiche. Am besten zuerst ein Abbild erstellen oder das Laufwerk an einem anderen PC als zweites Laufwerk untersuchen.']);
  if (d?.removable) w.push(['warn', 'Bietet das System an, den Datenträger zu formatieren, zu initialisieren oder zu reparieren: ablehnen. Formatieren, chkdsk, fsck und Erste Hilfe verändern genau die Bereiche, die gerettet werden sollen.']);
  if (smart?.failing || bad > 0) w.push(['bad', `Der Datenträger meldet Fehler${bad ? ` (${bad} unlesbare Sektoren)` : ''}. Zuerst ein Abbild erstellen und danach nur noch mit dem Abbild arbeiten: jeder weitere Lesevorgang kann ein sterbendes Laufwerk weiter schädigen.`]);
  for (const p of sum?.parts || []) {
    if (encrypted(p.fs)) w.push(['warn', `Partition ${partLabel(p)} ist verschlüsselt (${fsName(p.fs)}). Ohne Entsperren findet die Suche dort nur Datensalat. Zuerst im Betriebssystem entsperren und dann die entsperrte Partition wählen (unter Windows das Laufwerk mit dem Buchstaben).`]);
    if (unsupported(p.fs)) w.push(['muted', `Partition ${partLabel(p)}: ${fsName(p.fs)} wird nicht direkt gelesen. Die Signatursuche funktioniert trotzdem.`]);
  }
  return w;
}

export default function RecoverModule() {
  const [plat, setPlat] = useState<{ platform?: string; raw: boolean; helper: boolean } | null>(null);
  const [disks, setDisks] = useState<Disk[] | null>(null);
  const [sessions, setSessions] = useState<SessionInfo[]>([]);
  const [src, setSrc] = useState<Src | null>(null);
  const [sum, setSum] = useState<Summary | null>(null);
  const [busy, setBusy] = useState<Busy>(null);
  const [prog, setProg] = useState<Progress | null>(null);
  const [msg, setMsg] = useState<[string, string] | null>(null);
  const [needAdmin, setNeedAdmin] = useState<string | null>(null);
  const [smart, setSmart] = useState<{ available: boolean; rows?: [string, string][]; failing?: boolean; reason?: string; note?: string } | null>(null);
  const [bad, setBad] = useState(0);
  const [tick, setTick] = useState(0);
  const [types, setTypes] = useState<string[]>(SIGS.map((s) => s.id));
  const [range, setRange] = useState<number | null>(null);
  const [freeOnly, setFreeOnly] = useState(true);
  const [q, setQ] = useState('');
  const [group, setGroup] = useState('');
  const [status, setStatus] = useState('');
  const [onlyDel, setOnlyDel] = useState(true);
  const [minSize, setMinSize] = useState(0);
  const [dir, setDir] = useState<string | null>(null);
  const [sel, setSel] = useState<Set<number>>(new Set());
  const [cur, setCur] = useState<number | null>(null);
  const [meta, setMeta] = useState<[string, string][]>([]);
  const [dest, setDest] = useState<{ dir: string; ok: boolean; errors: string[]; warnings: string[]; free: number } | null>(null);
  const [result, setResult] = useState<any>(null);
  const [view, setView] = useState<'files' | 'parts'>('parts');
  const [over, setOver] = useState(false);
  const client = useRef<RecoverClient | null>(null);
  const files = useRef<Found[]>([]);
  const sessionId = useRef('');
  const pendingState = useRef<State | null>(null);
  const job = useRef('');

  const refresh = () => setTick((t) => t + 1);
  const info = (t: string, k = 'muted') => setMsg([k, t]);

  useEffect(() => {
    if (api) {
      api('platform').then(setPlat).catch(() => setPlat({ raw: false, helper: false }));
      loadDisks();
      api('sessionList').then(setSessions).catch(() => {});
    }
    const off = desktop?.onRecoverProgress?.((p) => { if (p.job === job.current) setProg({ phase: p.phase, done: p.done, total: p.total, found: 0, errors: p.bad }); });
    return () => { off?.(); client.current?.close(); closeHandle(); };
  }, []);

  async function loadDisks() {
    if (!api) return;
    setDisks(null);
    try { setDisks(await api('disks')); } catch (e) { setDisks([]); info(err(e), 'bad'); }
  }
  function closeHandle() { const h = srcRef.current?.handle; if (h && api) api('close', { handle: h }).catch(() => {}); }
  const srcRef = useRef<Src | null>(null);
  srcRef.current = src;

  function reset() {
    client.current?.close(); client.current = null; closeHandle();
    files.current = []; setSum(null); setSrc(null); setSel(new Set()); setCur(null); setDir(null); setResult(null); setDest(null); setSmart(null); setBad(0); setProg(null); setView('parts');
  }

  function newClient() {
    const c = new RecoverClient();
    c.onProgress = (p) => setProg(p);
    c.onFound = (list) => {
      const byId = new Map(files.current.map((f, i) => [f.id, i]));
      for (const f of list) { const i = byId.get(f.id); if (i === undefined) files.current.push(f); else files.current[i] = f; }
      refresh();
    };
    if (api) c.readRemote = async (h, off, len) => new Uint8Array(await api('read', { handle: h, off, len }));
    return c;
  }

  async function start(s: Src, open: { blob?: Blob; handle?: string }, state?: State) {
    reset();
    setBusy({ what: 'open' }); setMsg(null);
    const c = newClient();
    client.current = c;
    try {
      const desc: SourceDesc = { kind: s.kind, id: s.path, name: s.name, size: s.size, ssd: s.disk?.ssd ?? undefined, removable: s.disk?.removable };
      const r = await c.open({ ...open, size: s.size, desc, state });
      setSrc(s);
      files.current = r.files;
      setSum(r);
      sessionId.current = state ? sessionId.current : `${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 8)}`;
      if (r.files.length) setView('files');
      if (s.disk && api) api('smart', { id: s.disk.id }).then(setSmart).catch(() => {});
      if (!r.parts.length) info('Keine Partition und kein bekanntes Dateisystem gefunden. Die Suche nach verlorenen Partitionen oder die Tiefensuche über den ganzen Datenträger hilft weiter.', 'warn');
    } catch (e) {
      c.close(); client.current = null; closeHandle(); setSrc(null);
      info(err(e), 'bad');
    } finally { setBusy(null); }
  }

  async function openImageDesktop(path?: string) {
    try {
      const r = path ? await api!('openImage', { path }) : await api!('chooseImage');
      if (!r) return;
      await start({ handle: r.handle, name: r.name, size: r.size, kind: 'image', path: r.path }, { handle: r.handle }, pendingState.current || undefined);
    } catch (e) { info(err(e), 'bad'); }
    pendingState.current = null;
  }
  async function openFile(f: File) {
    const p = desktop?.pathForFile?.(f);
    if (api && p) return openImageDesktop(p);
    const st = pendingState.current; pendingState.current = null;
    await start({ name: f.name, size: f.size, kind: 'image', path: f.name }, { blob: f }, st || undefined);
  }
  async function openDisk(d: Disk, part?: DiskPart, state?: State) {
    const path = part ? part.path : d.path;
    setNeedAdmin(null);
    try {
      const r = await api!('openDisk', { path });
      if (r.needAdmin) { setNeedAdmin(path); pendingState.current = state || null; return; }
      setBad(0);
      await start({ handle: r.handle, name: part ? `${d.name} – ${part.letter ? part.letter + ':' : 'Partition ' + part.number}` : d.name, size: r.size, kind: 'disk', path, disk: d, part }, { handle: r.handle }, state);
    } catch (e) { info(err(e), 'bad'); }
  }
  async function elevate() {
    const path = needAdmin!;
    setBusy({ what: 'open' }); info(plat?.platform === 'darwin' ? 'Bitte das Administratorkennwort im macOS-Fenster eingeben …' : plat?.platform === 'linux' ? 'Bitte im Systemfenster das Kennwort eingeben …' : 'Bitte die Windows-Abfrage bestätigen …');
    try { await api!('elevate'); setPlat((p) => p && { ...p, helper: true }); } catch (e) { setBusy(null); return info(err(e), 'bad'); }
    setBusy(null);
    const d = disks?.find((x) => x.path === path || x.parts.some((p) => p.path === path));
    if (d) await openDisk(d, d.parts.find((p) => p.path === path), pendingState.current || undefined);
  }

  async function save() {
    const c = client.current;
    if (!c || !api || !src) return;
    try { await api('sessionSave', { id: sessionId.current, state: await c.state() }); setSessions(await api('sessionList')); } catch { /* nicht kritisch */ }
  }
  async function resume(s: SessionInfo) {
    try {
      const st: State = await api!('sessionLoad', { id: s.id });
      sessionId.current = s.id;
      if (st.source.kind === 'disk') {
        const d = disks?.find((x) => x.path === st.source.id || x.parts.some((p) => p.path === st.source.id));
        if (!d) return info('Der Datenträger dieser Sitzung ist nicht angeschlossen.', 'warn');
        await openDisk(d, d.parts.find((p) => p.path === st.source.id), st);
      } else {
        pendingState.current = st;
        await openImageDesktop(st.source.id);
      }
    } catch (e) { info(err(e), 'bad'); }
  }

  async function runOp(what: NonNullable<Busy>['what'], fn: (c: RecoverClient) => Promise<Summary>) {
    const c = client.current;
    if (!c) return;
    setBusy({ what }); setProg(null); setMsg(null);
    const timer = what === 'deep' ? setInterval(save, 20000) : null;
    try {
      const r = await fn(c);
      setSum(r);
      if (what !== 'lost') setView('files');
      if (api && src?.handle) api('badSectors', { handle: src.handle }).then((b) => setBad(b.count)).catch(() => {});
      return r;
    } catch (e) {
      if (e instanceof AbortedError) info(what === 'deep' ? 'Tiefensuche angehalten. Der Stand ist gespeichert und lässt sich fortsetzen.' : 'Abgebrochen.', 'warn');
      else info(err(e), 'bad');
      setSum({ ...(sum as Summary), deep: (await c.state().catch(() => null))?.deep ?? sum?.deep ?? null });
    } finally {
      if (timer) clearInterval(timer);
      setBusy(null); setProg(null); refresh(); save();
    }
  }
  const quick = (p: Part) => runOp('quick', (c) => c.quick(p.index));
  const lost = () => runOp('lost', async (c) => { const r = await c.findLost(); info(r.lost.length ? `${r.lost.length} verlorene Partition(en) gefunden.` : 'Keine verlorene Partition gefunden.', r.lost.length ? 'ok' : 'muted'); return r; });
  const deep = (resume = false) => runOp('deep', (c) => c.deep({ part: range, types, freeOnly: freeOnly && range !== null, resume }));
  const quickAll = async () => { for (const p of sum!.parts.filter(canQuick)) { const r = await runOp('quick', (c) => c.quick(p.index)); if (!r) break; } };

  // ---------- Filter und Baum ----------
  const filtered = useMemo(() => {
    const ql = q.trim().toLowerCase();
    return files.current.filter((f) =>
      (!onlyDel || f.deleted) && (!group || f.group === group) && (!status || f.status === status) && f.size >= minSize &&
      (!ql || (f.dir + '/' + f.name).toLowerCase().includes(ql)));
  }, [tick, q, group, status, onlyDel, minSize]);
  const tree = useMemo(() => {
    const m = new Map<string, number>();
    for (const f of filtered) {
      const parts = (f.dir || '').split('/').filter(Boolean);
      const root = `${f.part}|`;
      m.set(root, (m.get(root) || 0) + 1);
      for (let i = 1; i <= parts.length; i++) { const k = `${f.part}|${parts.slice(0, i).join('/')}`; m.set(k, (m.get(k) || 0) + 1); }
    }
    return [...m.entries()].sort((a, b) => { const [pa, da] = a[0].split('|'), [pb, db] = b[0].split('|'); return Number(pa) - Number(pb) || da.localeCompare(db, 'de'); }).slice(0, 3000);
  }, [filtered]);
  const shown = useMemo(() => {
    if (dir === null) return filtered;
    const [p, d] = dir.split('|');
    return filtered.filter((f) => String(f.part) === p && (!d || f.dir === d || f.dir.startsWith(d + '/')));
  }, [filtered, dir]);
  const curFile = cur !== null ? files.current.find((f) => f.id === cur) || null : null;
  const selFiles = useMemo(() => files.current.filter((f) => sel.has(f.id)), [sel, tick]);
  const selSize = selFiles.reduce((a, f) => a + f.size, 0);

  useEffect(() => {
    setMeta([]);
    const c = client.current;
    if (!curFile || !c) return;
    let gone = false;
    (async () => {
      if (curFile.status === 'unchecked' && curFile.deleted) { const f = await c.assess(curFile.id).catch(() => null); if (f && !gone) { Object.assign(curFile, f); refresh(); } }
      const m = await c.meta(curFile.id).catch(() => []);
      if (!gone) setMeta(m);
    })();
    return () => { gone = true; };
  }, [cur]);

  // ---------- Retten ----------
  async function chooseDest() {
    const d: string | null = await api!('chooseDest');
    if (!d) return;
    const r = await api!('checkDest', { handle: src!.handle, dest: d, need: selSize + selFiles.length * 4096 + (1 << 20) });
    setDest({ dir: d, ...r });
  }
  async function recover() {
    if (!selFiles.length) return;
    if (!api) return recoverBrowser();
    if (!dest?.ok) return;
    const id = (job.current = Math.random().toString(36).slice(2));
    setBusy({ what: 'recover', job: id }); setResult(null); setMsg(null);
    try {
      const list = selFiles.map(({ name, dir, size, runs, inline, status, notes, origin, ref }) => ({ name, dir, size, runs, inline, status, notes, origin, ref }));
      const r = await api('recover', { handle: src!.handle, dest: dest.dir, files: list, job: id });
      if (!r.ok) info(r.errors.join(' '), 'bad');
      else setResult(r);
    } catch (e) { info(err(e), 'bad'); }
    finally { setBusy(null); setProg(null); job.current = ''; }
  }
  async function recoverBrowser() {
    const c = client.current!;
    setBusy({ what: 'recover' }); setResult(null);
    try {
      if (selFiles.length === 1) {
        const f = selFiles[0], r = await c.extract(f.id);
        download(new Blob([r.bytes as BlobPart]), f.name);
        setResult({ browser: true, results: [{ path: f.name, size: f.size, status: f.status, sha256: r.sha256, notes: f.notes }] });
        return;
      }
      const { default: JSZip } = await import('jszip');
      const zip = new JSZip(), used = new Set<string>(), results: any[] = [];
      let done = 0;
      for (const f of selFiles) {
        const r = await c.extract(f.id);
        let p = [f.dir, f.name].filter(Boolean).join('/').replace(/\.\.+/g, '_'), i = 2;
        while (used.has(p)) p = p.replace(/(\.[^./]+)?$/, ` (${i++})$1`);
        used.add(p); zip.file(p, r.bytes);
        results.push({ path: p, size: f.size, status: f.status, sha256: r.sha256, notes: f.notes });
        done += f.size; setProg({ phase: 'Dateien packen', done, total: selSize, found: 0 });
      }
      zip.file('Bericht.json', JSON.stringify({ programm: 'OpenRecover', erstellt: new Date().toISOString(), quelle: src?.name, dateien: results }, null, 2));
      download(await zip.generateAsync({ type: 'blob' }), `OpenRecover ${new Date().toISOString().slice(0, 10)}.zip`);
      setResult({ browser: true, results });
    } catch (e) { info(err(e), 'bad'); }
    finally { setBusy(null); setProg(null); }
  }
  async function makeImage() {
    const file: string | null = await api!('chooseImageTarget', { name: src!.name });
    if (!file) return;
    const id = (job.current = Math.random().toString(36).slice(2));
    setBusy({ what: 'image', job: id }); setMsg(null);
    try {
      const r = await api!('image', { handle: src!.handle, file, job: id });
      if (!r.ok) info(r.errors.join(' '), 'bad');
      else info(`Abbild gespeichert: ${file} (SHA-256 ${r.info.sha256.slice(0, 16)}…, ${r.info.unlesbareSektoren} unlesbare Sektoren). Weiter am besten mit dem Abbild arbeiten.`, r.info.unlesbareSektoren ? 'warn' : 'ok');
    } catch (e) { info(err(e), 'bad'); }
    finally { setBusy(null); setProg(null); job.current = ''; }
  }
  function cancel() {
    if (busy?.job) api!('cancel', { job: busy.job });
    else client.current?.cancel();
  }
  async function exportSession() {
    const st = await client.current!.state();
    download(new Blob([JSON.stringify(st)], { type: 'application/json' }), `OpenRecover-Sitzung ${src!.name}.json`);
  }
  async function importSession(f: File) {
    try { pendingState.current = JSON.parse(await f.text()); info(`Sitzung geladen. Jetzt das Abbild „${pendingState.current!.source.name}“ öffnen.`); }
    catch { info('Diese Datei ist keine OpenRecover-Sitzung.', 'bad'); }
  }

  const toggle = (id: number) => { const n = new Set(sel); n.has(id) ? n.delete(id) : n.add(id); setSel(n); };
  const warn = warnings(src, sum, smart, bad, plat?.platform);
  const pct = prog && prog.total ? Math.min(100, (prog.done / prog.total) * 100) : 0;
  const deepState = sum?.deep;
  const running = !!busy && busy.what !== 'open';

  // ---------- Quelle wählen ----------
  if (!src) return (
    <div className={'rc-start' + (over ? ' over' : '')} onDragOver={(e) => { e.preventDefault(); setOver(true); }} onDragLeave={() => setOver(false)} onDrop={(e) => { e.preventDefault(); setOver(false); const f = e.dataTransfer.files[0]; if (f) openFile(f); }}>
      <section className="card rc-col">
        <div className="row" style={{ justifyContent: 'space-between' }}><h3>Datenträger</h3>{api && <button className="btn sm ghost" onClick={loadDisks}>Neu laden</button>}</div>
        {!api && <p className="hint" style={{ margin: 0 }}>Im Browser lassen sich nur Abbilddateien untersuchen (.img, .dd, .raw). Für Festplatten, SSDs und USB-Sticks die Desktop-App verwenden.</p>}
        {api && plat && !plat.raw && <p className="hint" style={{ margin: 0 }}>Auf diesem System lassen sich nur Abbilder untersuchen.</p>}
        {api && plat?.raw && disks === null && <p className="muted">Datenträger werden gesucht …</p>}
        {api && disks?.length === 0 && plat?.raw && <p className="muted">Keine Datenträger gefunden.</p>}
        {disks?.map((d) => (
          <div key={d.id} className="rc-disk">
            <button className="item2" disabled={!!busy} onClick={() => openDisk(d)}><Icon name="storage" /><span><b>{d.name}</b> <small className="muted">{size(d.size)}</small></span></button>
            <div className="rc-tags">
              {d.ssd === true && <span className="tag">SSD</span>}{d.ssd === false && <span className="tag">HDD</span>}
              {d.removable && <span className="tag">Wechseldatenträger</span>}{d.bus && <span className="tag">{d.bus}</span>}
              {d.system && <span className="tag rc-bad">System</span>}{/Unhealthy|Warning/i.test(d.health) && <span className="tag rc-bad">Zustand: {d.health}</span>}
            </div>
            {d.parts.map((p) => (
              <button key={p.number} className="tree-el rc-part" disabled={!!busy || !p.path} onClick={() => openDisk(d, p)} title={p.path ? '' : 'Partition ohne Laufwerksbuchstaben: den ganzen Datenträger wählen'}>
                <b>{p.letter ? `${p.letter}:` : `Partition ${p.number}`}</b><small>{[p.label, p.fs, size(p.size), p.mount && !p.letter ? p.mount : ''].filter(Boolean).join(' · ')}</small>
              </button>
            ))}
          </div>
        ))}
        {needAdmin && (
          <div className="rc-admin">
            <p style={{ margin: 0 }}>Zum Lesen von Datenträgern braucht es Administratorrechte. Dafür startet ein kleiner Hilfsdienst, der Datenträger nur öffnen und lesen kann. Die übrige App läuft weiter ohne Adminrechte.</p>
            <div className="row"><button className="btn pri" onClick={elevate}>Adminrechte für das Lesen anfordern</button><button className="btn ghost" onClick={() => setNeedAdmin(null)}>Abbrechen</button></div>
          </div>
        )}
      </section>
      <section className="card rc-col">
        <h3>Abbild untersuchen</h3>
        <p className="hint" style={{ margin: 0 }}>Rohes Abbild eines Datenträgers (dd, .img, .raw). Die Datei wird nur gelesen. Hierher ziehen oder wählen.</p>
        <div className="row">
          {api ? <button className="btn pri" disabled={!!busy} onClick={() => openImageDesktop()}><Icon name="folder" />Abbild öffnen</button>
            : <label className="btn pri"><Icon name="folder" />Abbild öffnen<input type="file" hidden onChange={(e) => { const f = e.target.files?.[0]; if (f) openFile(f); e.target.value = ''; }} /></label>}
          {!api && <label className="btn"><Icon name="download" />Sitzung laden<input type="file" accept=".json" hidden onChange={(e) => { const f = e.target.files?.[0]; if (f) importSession(f); e.target.value = ''; }} /></label>}
        </div>
        {sessions.length > 0 && (<>
          <h3 style={{ marginTop: 10 }}>Gespeicherte Sitzungen</h3>
          {sessions.slice(0, 12).map((s) => (
            <div key={s.id} className="bim-row">
              <button className="tree-el" disabled={!!busy} onClick={() => resume(s)}><b>{s.source.name}</b><small>{new Date(s.updated).toLocaleString('de-CH')} · {s.files} Funde{s.deep && !s.deep.done ? ' · Tiefensuche unterbrochen' : ''}</small></button>
              <button className="btn sm ghost" onClick={async () => { await api!('sessionDelete', { id: s.id }); setSessions(await api!('sessionList')); }}><Icon name="x" /></button>
            </div>
          ))}
        </>)}
        <details className="nas-help"><summary>So geht man vor</summary>
          <p>1. Sofort aufhören, auf den betroffenen Datenträger zu schreiben. 2. Hier den Datenträger oder ein Abbild wählen. 3. Schnellsuche liest das Dateisystem und findet gelöschte Dateien mit Namen. 4. Die Tiefensuche sucht nach Dateianfängen und findet auch Dateien ohne Namen. 5. Dateien auf einen <b>anderen</b> Datenträger retten.</p>
          <p>Bei einem Laufwerk, das klickt, sehr langsam ist oder Lesefehler meldet: zuerst ein Abbild erstellen. Für mechanische Schäden hilft nur ein Datenrettungslabor.</p>
        </details>
      </section>
      {busy && <p className="muted rc-msg">Wird geöffnet …</p>}
      {msg && <p className={`hint ${msg[0]} rc-msg`}>{msg[1]}</p>}
    </div>
  );

  // ---------- Untersuchung ----------
  return (
    <div className="rc">
      <header className="card rc-head">
        <button className="btn sm ghost" disabled={running} onClick={reset}>← Quelle</button>
        <div className="rc-title"><b>{src.name}</b><small className="muted">{size(src.size)} · {src.kind === 'disk' ? 'Datenträger, nur lesend geöffnet' : 'Abbild, nur lesend geöffnet'} · {sum?.scheme === 'gpt' ? 'GPT' : sum?.scheme === 'mbr' ? 'MBR' : 'ohne Partitionstabelle'}</small></div>
        <span className="sp" />
        <div className="seg"><button className={view === 'parts' ? 'on' : ''} onClick={() => setView('parts')}>Übersicht</button><button className={view === 'files' ? 'on' : ''} onClick={() => setView('files')}>Funde ({files.current.length})</button></div>
        {api && src.kind === 'disk' && <button className="btn sm" disabled={running} onClick={makeImage}>Abbild erstellen</button>}
        {!api && <button className="btn sm" disabled={running} onClick={exportSession}>Sitzung speichern</button>}
      </header>

      {busy && busy.what !== 'open' && (
        <div className="card rc-progress">
          <div className="row" style={{ justifyContent: 'space-between' }}>
            <span><b>{prog?.phase || { quick: 'Schnellsuche', deep: 'Tiefensuche', lost: 'Verlorene Partitionen suchen', recover: 'Dateien retten', image: 'Abbild erstellen', open: '' }[busy.what]}</b>
              {prog && prog.total > 0 && <span className="muted"> · {busy.what === 'deep' || busy.what === 'image' || busy.what === 'recover' ? `${size(prog.done)} von ${size(prog.total)}` : `${prog.done} von ${prog.total}`}</span>}
              {prog && prog.found > 0 && <span className="muted"> · {prog.found} Funde</span>}
              {!!prog?.errors && <span className="bad"> · {prog.errors} Lesefehler</span>}</span>
            <button className="btn sm" onClick={cancel}>{busy.what === 'deep' ? 'Anhalten' : 'Abbrechen'}</button>
          </div>
          <div className="prog"><div style={{ width: `${prog && prog.total ? Math.max(2, pct) : 2}%` }} /></div>
        </div>
      )}
      {msg && <p className={`hint ${msg[0]}`} style={{ margin: 0 }}>{msg[1]}</p>}

      {view === 'parts' ? (
        <div className="rc-over">
          <section className="card rc-pane">
            <div className="row" style={{ justifyContent: 'space-between' }}><h3>Partitionen</h3>
              <div className="row"><button className="btn sm" disabled={running} onClick={lost}>Verlorene Partitionen suchen</button>
                <button className="btn sm pri" disabled={running || !sum?.parts.some(canQuick)} onClick={quickAll}>Schnellsuche (alle)</button></div></div>
            <table className="tbl2">
              <thead><tr><th>Nr.</th><th>Beginn</th><th>Grösse</th><th>Dateisystem</th><th>Name</th><th>Typ</th><th /></tr></thead>
              <tbody>
                {sum?.parts.map((p) => (
                  <tr key={p.index}>
                    <td>{partLabel(p)}</td><td>{size(p.start)}</td><td>{size(p.size)}</td>
                    <td className={encrypted(p.fs) ? 'warn' : ''}>{fsName(p.fs)}</td><td>{p.label || p.name}</td>
                    <td><small>{p.type}{p.note ? ` · ${p.note}` : ''}</small></td>
                    <td>{canQuick(p) && <button className="btn sm" disabled={running} onClick={() => quick(p)}>{sum.quickDone.includes(p.index) ? 'Erneut lesen' : 'Schnellsuche'}</button>}</td>
                  </tr>
                ))}
                {!sum?.parts.length && <tr><td colSpan={7} className="muted">Keine Partition erkannt.</td></tr>}
              </tbody>
            </table>
            {sum?.notes.map((n, i) => <p key={i} className="hint" style={{ margin: 0 }}>{n}</p>)}
          </section>

          <section className="card rc-pane">
            <h3>Tiefensuche (Signaturen)</h3>
            <p className="hint" style={{ margin: 0 }}>Sucht Sektor für Sektor nach bekannten Dateianfängen und prüft jede Datei auf vollständige Struktur. Findet auch Dateien nach dem Formatieren, aber ohne Namen und Ordner. Fragmentierte Dateien werden nur bis zur ersten Lücke erkannt und als „teilweise“ markiert.</p>
            <div className="g2">
              <label className="fld"><span>Bereich</span>
                <select value={range === null ? '' : range} onChange={(e) => setRange(e.target.value === '' ? null : Number(e.target.value))}>
                  <option value="">Ganzer Datenträger ({size(src.size)})</option>
                  {sum?.parts.map((p) => <option key={p.index} value={p.index}>Partition {partLabel(p)}: {fsName(p.fs)} {p.label} ({size(p.size)})</option>)}
                </select></label>
              <label className="chk"><input type="checkbox" checked={freeOnly} disabled={range === null} onChange={(e) => setFreeOnly(e.target.checked)} /> Nur freien Bereich durchsuchen (schneller)</label>
            </div>
            <div className="rc-types">
              {GROUPS.map((g) => {
                const ids = SIGS.filter((s) => s.group === g).map((s) => s.id), all = ids.every((i) => types.includes(i));
                return (
                  <div key={g}>
                    <label className="chk"><input type="checkbox" checked={all} onChange={(e) => setTypes(e.target.checked ? [...new Set([...types, ...ids])] : types.filter((t) => !ids.includes(t)))} /> <b>{g}</b></label>
                    <div className="rc-sigs">{SIGS.filter((s) => s.group === g).map((s) => <label key={s.id} className="chk"><input type="checkbox" checked={types.includes(s.id)} onChange={(e) => setTypes(e.target.checked ? [...types, s.id] : types.filter((t) => t !== s.id))} /> {s.label}</label>)}</div>
                  </div>
                );
              })}
            </div>
            <div className="row">
              <button className="btn pri" disabled={running || !types.length} onClick={() => deep(false)}><Icon name="play" />Tiefensuche starten</button>
              {deepState && !deepState.done && deepState.part === range && <button className="btn" disabled={running} onClick={() => deep(true)}>Fortsetzen ab {size(deepState.pos - deepState.start)}</button>}
            </div>
          </section>

          <section className="card rc-pane">
            <h3>Hinweise</h3>
            {warn.map(([k, t], i) => <p key={i} className={`hint ${k}`} style={{ margin: 0 }}>{t}</p>)}
            {smart && (<details><summary>Zustand des Laufwerks (SMART)</summary>
              {smart.available ? smart.rows!.map(([k, v]) => <div key={k} className="kv"><span>{k}</span><b>{v}</b></div>) : <p className="hint">{smart.reason}</p>}
              {smart.note && <p className="hint">{smart.note}</p>}</details>)}
          </section>
        </div>
      ) : (
        <div className="rc-files">
          <aside className="card rc-tree">
            <button className={'tree-el' + (dir === null ? ' on' : '')} onClick={() => setDir(null)}><b>Alle</b><small>{filtered.length}</small></button>
            {tree.map(([k, n]) => {
              const [p, d] = k.split('|'), depth = d ? d.split('/').length : 0, part = sum?.parts[Number(p)];
              return <button key={k} className={'tree-el' + (dir === k ? ' on' : '')} style={{ paddingLeft: 6 + depth * 12 }} onClick={() => setDir(k)}>
                {d ? <span>{d.split('/').pop()}</span> : <b>{Number(p) < 0 ? 'Ganzer Datenträger' : `Partition ${part ? partLabel(part) : Number(p) + 1}`}</b>}<small>{n}</small></button>;
            })}
          </aside>
          <section className="card rc-list">
            <div className="row rc-filter">
              <input className="rc-q" placeholder="Name oder Ordner suchen" value={q} onChange={(e) => setQ(e.target.value)} />
              <select className="sel" value={group} onChange={(e) => setGroup(e.target.value)}><option value="">Alle Typen</option>{[...GROUPS, 'Sonstige'].map((g) => <option key={g}>{g}</option>)}</select>
              <select className="sel" value={status} onChange={(e) => setStatus(e.target.value)}><option value="">Jeder Zustand</option>{Object.entries(STATUS).map(([k, [l]]) => <option key={k} value={k}>{l}</option>)}</select>
              <select className="sel" value={minSize} onChange={(e) => setMinSize(Number(e.target.value))}><option value={0}>Jede Grösse</option><option value={10240}>ab 10 KB</option><option value={102400}>ab 100 KB</option><option value={1048576}>ab 1 MB</option></select>
              <label className="chk"><input type="checkbox" checked={onlyDel} onChange={(e) => setOnlyDel(e.target.checked)} /> nur gelöschte</label>
            </div>
            <div className="rc-table">
              <table className="tbl2">
                <thead><tr>
                  <th style={{ width: 24 }}><input type="checkbox" checked={shown.length > 0 && shown.every((f) => sel.has(f.id))} onChange={(e) => { const n = new Set(sel); for (const f of shown) e.target.checked ? n.add(f.id) : n.delete(f.id); setSel(n); }} /></th>
                  <th>Name</th><th>Ordner</th><th>Grösse</th><th>Zustand</th><th>Geändert</th><th>Quelle</th></tr></thead>
                <tbody>
                  {shown.slice(0, ROWS).map((f) => (
                    <tr key={f.id} className={(cur === f.id ? 'on ' : '') + (f.deleted ? '' : 'rc-live')} onClick={() => setCur(f.id)}>
                      <td onClick={(e) => e.stopPropagation()}><input type="checkbox" checked={sel.has(f.id)} onChange={() => toggle(f.id)} /></td>
                      <td title={f.name}>{f.name}{f.guessed && <span className="muted" title="Lage geschätzt"> ≈</span>}</td>
                      <td title={f.dir}><small className="muted">{f.dir}</small></td><td>{size(f.size)}</td>
                      <td className={STATUS[f.status][1]}>{STATUS[f.status][0]}</td><td>{date(f.modified)}</td><td><small>{ORIGIN[f.origin]}</small></td>
                    </tr>
                  ))}
                  {!shown.length && <tr><td colSpan={7} className="muted">{files.current.length ? 'Nichts passt zum Filter.' : 'Noch keine Funde. In der Übersicht eine Schnellsuche oder Tiefensuche starten.'}</td></tr>}
                </tbody>
              </table>
              {shown.length > ROWS && <p className="hint">Es werden {ROWS} von {shown.length} Funden angezeigt. Filter oder Ordner wählen, um einzugrenzen.</p>}
            </div>
            <div className="rc-legend hint">Zustand: <span className="ok">intakt</span> = Dateistruktur vollständig geprüft · <span className="warn">teilweise</span> = abgeschnitten, Lücken oder überschrieben · <span className="bad">beschädigt</span> = Inhalt passt nicht · <span className="muted">ungeprüft</span> = für diesen Typ keine Prüfung. Es werden keine Erfolgswahrscheinlichkeiten geschätzt.</div>
          </section>
          <aside className="card rc-side">
            {curFile ? (<>
              <h3 title={curFile.name}>{curFile.name}</h3>
              <Preview f={curFile} client={client.current!} />
              <div className="kv"><span>Zustand</span><b className={STATUS[curFile.status][1]}>{STATUS[curFile.status][0]}</b></div>
              <div className="kv"><span>Grösse</span><b>{size(curFile.size)}</b></div>
              {curFile.dir && <div className="kv"><span>Ordner</span><b title={curFile.dir}>{curFile.dir}</b></div>}
              <div className="kv"><span>Gefunden über</span><b>{ORIGIN[curFile.origin]} · {curFile.ref}</b></div>
              {curFile.created && <div className="kv"><span>Erstellt</span><b>{date(curFile.created)}</b></div>}
              {curFile.modified && <div className="kv"><span>Geändert</span><b>{date(curFile.modified)}</b></div>}
              {curFile.runs.length > 1 && <div className="kv"><span>Teile</span><b>{curFile.runs.length} (fragmentiert)</b></div>}
              {meta.map(([k, v]) => <div key={k} className="kv"><span>{k}</span><b title={v}>{v}</b></div>)}
              {curFile.notes.map((n, i) => <p key={i} className="hint" style={{ margin: 0 }}>{n}</p>)}
            </>) : <p className="muted">Fund anklicken für Vorschau, Metadaten und Prüfergebnis.</p>}
          </aside>
          <footer className="card rc-foot">
            <span><b>{sel.size}</b> ausgewählt · {size(selSize)}</span>
            {sel.size > 0 && <button className="btn sm ghost" onClick={() => setSel(new Set())}>Auswahl leeren</button>}
            <span className="sp" />
            {api ? (<>
              <button className="btn sm" disabled={running} onClick={chooseDest}><Icon name="folder" />{dest ? dest.dir : 'Ziel wählen'}</button>
              <button className="btn sm pri" disabled={running || !sel.size || !dest?.ok} onClick={recover}><Icon name="download" />Retten</button>
            </>) : <button className="btn sm pri" disabled={running || !sel.size} onClick={recover}><Icon name="download" />{sel.size > 1 ? 'Als ZIP herunterladen' : 'Herunterladen'}</button>}
            {dest && (dest.errors.length > 0 || dest.warnings.length > 0) && <div className="rc-dest">{dest.errors.map((t, i) => <p key={i} className="hint bad">{t}</p>)}{dest.warnings.map((t, i) => <p key={'w' + i} className="hint warn">{t}</p>)}</div>}
            {!api && <p className="hint rc-dest">Im Browser landen die Dateien im Download-Ordner. Liegt das Abbild auf demselben Laufwerk wie die gelöschten Originaldaten, bitte zuerst den Download-Ordner auf ein anderes Laufwerk legen.</p>}
          </footer>
          {result && (
            <div className="card rc-result">
              <div className="row" style={{ justifyContent: 'space-between' }}><h3>Bericht</h3><button className="btn sm ghost" onClick={() => setResult(null)}><Icon name="x" /></button></div>
              {result.stopped && <p className="hint bad" style={{ margin: 0 }}>{result.stopped}</p>}
              <p style={{ margin: 0 }}>{result.results.filter((r: any) => !r.error).length} Dateien gerettet: {(['intact', 'partial', 'corrupt', 'unchecked'] as Status[]).map((s) => `${result.results.filter((r: any) => r.status === s && !r.error).length} ${STATUS[s][0]}`).join(', ')}{result.failed ? `, ${result.failed} mit Fehler` : ''}.</p>
              {!result.browser && <div className="row"><button className="btn sm pri" onClick={() => api!('showFolder', { path: result.root })}><Icon name="folder" />Ordner öffnen</button><small className="muted">{result.root} · Bericht als HTML, CSV und JSON im Ordner</small></div>}
              <table className="tbl2"><thead><tr><th>Datei</th><th>Zustand</th><th>SHA-256</th><th /></tr></thead><tbody>
                {result.results.slice(0, 200).map((r: any, i: number) => <tr key={i}><td>{r.path || r.name}</td><td className={STATUS[r.status as Status]?.[1]}>{STATUS[r.status as Status]?.[0]}</td><td><code>{r.sha256?.slice(0, 16)}</code></td><td className="bad">{r.error}</td></tr>)}
              </tbody></table>
            </div>
          )}
        </div>
      )}
    </div>
  );
}

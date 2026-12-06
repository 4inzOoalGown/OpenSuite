import { useEffect, useMemo, useState } from 'react';
import { Icon } from '../../suite/icons';
import { desktop } from '../../suite/platform';
import { moduleSettings, setModuleSettings } from '../../suite/settings';
import { decodeHeic, isHeicName, withExif } from '../shared/heic';

type F = { name: string; size: number; mtime: string; taken: string | null };
interface Opts { pattern: string; projekt: string; start: number; sort: 'aufnahme' | 'datei' | 'name'; mode: 'umbenennen' | 'kopieren'; stamp: boolean; stampTime: boolean; maxPx: number; rTitle: string; rAuthor: string; rPer: 1 | 2 | 4 | 6 }
const DEF: Opts = { pattern: '{Projekt}_{Nr}_{Datum}', projekt: '', start: 1, sort: 'aufnahme', mode: 'umbenennen', stamp: false, stampTime: false, maxPx: 0, rTitle: 'Fotobericht', rAuthor: '', rPer: 2 };
// Bemerkungen und Auswahl je Ordner (bleiben gespeichert)
type Notes = Record<string, Record<string, { note?: string; off?: boolean }>>;
const pad = (n: number, w: number) => String(n).padStart(w, '0');
const iso = (f: F) => f.taken || f.mtime.slice(0, 19);

/** Foto (JPG, PNG, HEIC …) als Bild zum Zeichnen */
export async function photoBitmap(bytes: Uint8Array, name: string): Promise<CanvasImageSource & { width: number; height: number }> {
  if (isHeicName(name)) return decodeHeic(bytes);
  return createImageBitmap(new Blob([bytes as BlobPart]));
}

export default function PhotosModule() {
  const [o, setO] = useState<Opts>(() => moduleSettings('photos', DEF));
  const [dir, setDir] = useState('');
  const [files, setFiles] = useState<F[]>([]);
  const [busy, setBusy] = useState<string | null>(null);
  const [msg, setMsg] = useState('');
  const [undo, setUndo] = useState<{ date: string; pairs: { from: string; to: string }[] } | null>(null);
  const [notes, setNotes] = useState<Notes>(() => moduleSettings('photonotes', {} as Notes));
  useEffect(() => { setModuleSettings('photonotes', notes); }, [notes]);
  const meta = (f: string) => notes[dir]?.[f] || {};
  const setMeta = (f: string, v: { note?: string; off?: boolean }) => setNotes((n) => ({ ...n, [dir]: { ...(n[dir] || {}), [f]: { ...(n[dir]?.[f] || {}), ...v } } }));
  useEffect(() => { setModuleSettings('photos', o); }, [o]);
  const set = (p: Partial<Opts>) => setO((x) => ({ ...x, ...p }));

  async function load(d: string) {
    setDir(d); setMsg('');
    try { setFiles(await desktop!.photosList(d)); setUndo(await desktop!.photosUndoInfo(d)); } catch (e: any) { setMsg(String(e?.message || e)); }
  }
  const sorted = useMemo(() => [...files].sort((a, b) => (o.sort === 'name' ? a.name.localeCompare(b.name, 'de', { numeric: true }) : (o.sort === 'aufnahme' ? iso(a) : a.mtime).localeCompare(o.sort === 'aufnahme' ? iso(b) : b.mtime) || a.name.localeCompare(b.name))), [files, o.sort]);
  const width = Math.max(2, String(o.start + sorted.length - 1).length);
  const plan = useMemo(() => sorted.map((f, i) => {
    const d = iso(f), ext = (f.name.match(/\.[^.]+$/)?.[0] || '').toLowerCase(), outExt = o.mode === 'kopieren' && (o.stamp || o.maxPx) && !/\.jpe?g$/.test(ext) ? '.jpg' : ext;
    let n = o.pattern.replace(/\{Nr\}/gi, pad(o.start + i, width)).replace(/\{Datum\}/gi, d.slice(0, 10)).replace(/\{Zeit\}/gi, d.slice(11, 16).replace(':', '-'))
      .replace(/\{Projekt\}/gi, o.projekt.trim()).replace(/\{Name\}/gi, f.name.replace(/\.[^.]+$/, ''));
    n = n.replace(/[<>:"/\\|?*]/g, '_').replace(/_{2,}/g, '_').replace(/^[_\-\s]+|[_\-\s]+$/g, '') || pad(o.start + i, width);
    return { from: f.name, to: n + outExt, date: d, hasExif: !!f.taken };
  }), [sorted, o, width]);
  const dup = new Set(plan.map((p) => p.to.toLowerCase())).size !== plan.length;

  async function run() {
    if (!plan.length) return;
    setMsg('');
    try {
      if (o.mode === 'umbenennen') {
        setBusy('Benenne um …');
        const n = await desktop!.photosRename(dir, plan.map(({ from, to }) => ({ from, to })));
        setMsg(`${n} Fotos umbenannt.`); await load(dir);
      } else {
        const target = dir.replace(/[\\/]+$/, '') + '\\' + (o.projekt.trim() || 'Fotos') + ' nummeriert';
        for (const [i, p] of plan.entries()) {
          setBusy(`Foto ${i + 1} von ${plan.length} …`);
          const bytes = await desktop!.photosRead(dir, p.from);
          let out = bytes;
          if (o.stamp || o.maxPx) {
            const bmp = await photoBitmap(bytes, p.from);
            const k = o.maxPx ? Math.min(1, o.maxPx / Math.max(bmp.width, bmp.height)) : 1;
            const c = document.createElement('canvas'); c.width = Math.round(bmp.width * k); c.height = Math.round(bmp.height * k);
            const g = c.getContext('2d')!; g.drawImage(bmp, 0, 0, c.width, c.height);
            if (o.stamp) {
              const d = new Date(p.date), txt = d.toLocaleDateString('de-CH') + (o.stampTime ? ' ' + d.toLocaleTimeString('de-CH', { hour: '2-digit', minute: '2-digit' }) : '');
              const fs = Math.round(Math.max(16, c.height * 0.035));
              g.font = `600 ${fs}px Arial`; g.textAlign = 'right'; g.textBaseline = 'bottom';
              g.lineWidth = Math.max(2, fs / 7); g.strokeStyle = 'rgba(0,0,0,.75)'; g.fillStyle = '#ffd24a';
              g.strokeText(txt, c.width - fs * 0.6, c.height - fs * 0.5); g.fillText(txt, c.width - fs * 0.6, c.height - fs * 0.5);
            }
            const jpg = new Uint8Array(await (await new Promise<Blob>((r) => c.toBlob((b) => r(b!), 'image/jpeg', 0.92))).arrayBuffer());
            out = withExif(bytes, jpg);
          }
          await desktop!.photosWrite(target, p.to, out);
        }
        setMsg(`${plan.length} Fotos gespeichert in ${target}`);
        desktop!.openPath(target);
      }
    } catch (e: any) { setMsg(String(e?.message || e).replace(/^Error invoking remote method '[^']+': (Error: )?/, '')); }
    finally { setBusy(null); }
  }

  async function report() {
    const sel = plan.map((p, i) => ({ p, i })).filter(({ p }) => !meta(p.from).off);
    if (!sel.length) return;
    setMsg('');
    try {
      const { photoReport } = await import('./report');
      const pdf = await photoReport(sel.map(({ p, i }) => ({ nr: pad(o.start + i, width), date: p.date, note: meta(p.from).note || '', load: async () => photoBitmap(await desktop!.photosRead(dir, p.from), p.from) })),
        { title: o.rTitle, projekt: o.projekt.trim(), author: o.rAuthor.trim(), perPage: o.rPer, date: new Date().toLocaleDateString('de-CH', { day: '2-digit', month: '2-digit', year: 'numeric' }) },
        (i) => setBusy(`Fotobericht: Foto ${i + 1} von ${sel.length} …`));
      const name = `${(o.rTitle || 'Fotobericht').replace(/[<>:"/\|?*]/g, '_')}${o.projekt.trim() ? ' ' + o.projekt.trim().replace(/[<>:"/\|?*]/g, '_') : ''} ${new Date().toISOString().slice(0, 10)}`;
      let saved = '';
      for (let k = 1; k < 50 && !saved; k++) { try { saved = await desktop!.photosWrite(dir, `${name}${k > 1 ? ` (${k})` : ''}.pdf`, pdf); } catch (e: any) { if (!/gibt es schon/.test(String(e?.message))) throw e; } }
      setMsg(`Fotobericht mit ${sel.length} Fotos gespeichert: ${saved}`);
      desktop!.openPath(saved);
    } catch (e: any) { setMsg(String(e?.message || e).replace(/^Error invoking remote method '[^']+': (Error: )?/, '')); }
    finally { setBusy(null); }
  }

  if (!desktop) return <div className="card" style={{ padding: 20 }}><p className="muted" style={{ margin: 0 }}>Baustellenfotos braucht die Desktop-App (Dateien im Ordner umbenennen).</p></div>;
  const noExif = plan.filter((p) => !p.hasExif).length;

  return (
    <div className="photos">
      <section className="card photos-opts">
        <div className="row"><button className="btn pri" onClick={async () => { const d = await desktop!.chooseFolder(); if (d) load(d); }}><Icon name="folder" />Ordner wählen</button>
          {dir && <span className="muted" style={{ fontSize: 13, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }} title={dir}>{dir} · {files.length} Fotos</span>}</div>
        <div className="g2">
          <label className="fld"><span>Namensmuster</span><input value={o.pattern} onChange={(e) => set({ pattern: e.target.value })} /></label>
          <label className="fld"><span>Projekt (für {'{Projekt}'})</span><input value={o.projekt} placeholder="z. B. 26-104 Seestrasse" onChange={(e) => set({ projekt: e.target.value })} /></label>
        </div>
        <p className="hint" style={{ margin: 0 }}>Platzhalter: <code>{'{Nr}'}</code> <code>{'{Datum}'}</code> <code>{'{Zeit}'}</code> <code>{'{Projekt}'}</code> <code>{'{Name}'}</code> (alter Name). Datum aus der Kamera (EXIF), sonst Dateidatum.</p>
        <div className="g3">
          <label className="fld"><span>Sortieren nach</span><select value={o.sort} onChange={(e) => set({ sort: e.target.value as Opts['sort'] })}><option value="aufnahme">Aufnahmezeit</option><option value="datei">Dateidatum</option><option value="name">Name</option></select></label>
          <label className="fld"><span>Erste Nummer</span><input type="number" min={0} value={o.start} onChange={(e) => set({ start: Math.max(0, +e.target.value || 0) })} /></label>
          <label className="fld"><span>Aktion</span><select value={o.mode} onChange={(e) => set({ mode: e.target.value as Opts['mode'] })}><option value="umbenennen">Im Ordner umbenennen</option><option value="kopieren">In neuen Ordner kopieren</option></select></label>
        </div>
        <div className="row">
          <label className="chk"><input type="checkbox" checked={o.stamp} onChange={(e) => set({ stamp: e.target.checked, mode: e.target.checked ? 'kopieren' : o.mode })} />Datum ins Bild stempeln</label>
          {o.stamp && <label className="chk"><input type="checkbox" checked={o.stampTime} onChange={(e) => set({ stampTime: e.target.checked })} />mit Uhrzeit</label>}
          <label className="mini">Verkleinern auf <select value={o.maxPx} onChange={(e) => set({ maxPx: +e.target.value, mode: +e.target.value ? 'kopieren' : o.mode })}>{[0, 1280, 1920, 2560, 3840].map((v) => <option key={v} value={v}>{v ? v + ' px' : 'nein'}</option>)}</select></label>
        </div>
        {(o.stamp || o.maxPx > 0) && <p className="hint" style={{ margin: 0 }}>Stempeln und Verkleinern erzeugen neue Bilder in einem neuen Ordner. Die Originale bleiben unverändert, Kameradaten (Datum, GPS) bleiben erhalten.</p>}
        <div className="row">
          <button className="btn pri" disabled={!plan.length || dup || !!busy} onClick={run}><Icon name="play" />{o.mode === 'umbenennen' ? `${plan.length} Fotos umbenennen` : `${plan.length} Fotos kopieren`}</button>
          {undo && o.mode === 'umbenennen' && <button className="btn" disabled={!!busy} onClick={async () => { try { const n = await desktop!.photosUndo(dir); setMsg(`${n} Namen zurückgesetzt.`); await load(dir); } catch (e: any) { setMsg(String(e?.message || e)); } }}>Letztes Umbenennen rückgängig</button>}
        </div>
        {dup && <p className="bad" style={{ margin: 0, fontSize: 13 }}>Mehrere Fotos bekämen denselben Namen. Das Muster braucht {'{Nr}'}.</p>}
        <div className="photos-report">
          <h3>Fotobericht (PDF)</h3>
          <div className="g3">
            <label className="fld"><span>Titel</span><input value={o.rTitle} onChange={(e) => set({ rTitle: e.target.value })} /></label>
            <label className="fld"><span>Erstellt von (Fusszeile)</span><input value={o.rAuthor} placeholder="Name, Firma" onChange={(e) => set({ rAuthor: e.target.value })} /></label>
            <label className="fld"><span>Fotos pro Seite</span><select value={o.rPer} onChange={(e) => set({ rPer: +e.target.value as Opts['rPer'] })}>{[1, 2, 4, 6].map((v) => <option key={v} value={v}>{v}</option>)}</select></label>
          </div>
          <div className="row">
            <button className="btn" disabled={!plan.some((p) => !meta(p.from).off) || !!busy} onClick={report}><Icon name="download" />Fotobericht erstellen ({plan.filter((p) => !meta(p.from).off).length} Fotos)</button>
            <small className="muted">Nummer, Aufnahmezeit und Bemerkung (in der Liste rechts) unter jedem Foto. Wird im Fotoordner gespeichert.</small>
          </div>
        </div>
        {busy && <p className="hint" style={{ margin: 0 }}>{busy}</p>}
        {msg && <p className="hint" style={{ margin: 0 }}>{msg}</p>}
      </section>
      <section className="card photos-prev">
        <h3>Vorschau {noExif > 0 && <small className="muted" style={{ fontWeight: 400 }}>· {noExif} ohne Kameradatum (Dateidatum verwendet)</small>}</h3>
        <div className="nas-files">
          <table className="tbl2"><thead><tr><th title="im Fotobericht">✓</th><th>Jetzt</th><th>Neu</th><th>Aufnahme</th><th>Bemerkung (Fotobericht)</th></tr></thead><tbody>
            {plan.slice(0, 500).map((p) => <tr key={p.from} className={meta(p.from).off ? 'off' : ''}>
              <td><input type="checkbox" checked={!meta(p.from).off} onChange={(e) => setMeta(p.from, { off: !e.target.checked })} /></td>
              <td>{p.from}</td><td><b>{p.to}</b></td><td>{p.date.replace('T', ' ').slice(0, 16)}{p.hasExif ? '' : ' *'}</td>
              <td><input className="note-in" value={meta(p.from).note || ''} placeholder="z. B. Verteiler UG, Einführung" onChange={(e) => setMeta(p.from, { note: e.target.value })} /></td></tr>)}
            {!plan.length && <tr><td colSpan={5} className="muted">{dir ? 'Keine Fotos in diesem Ordner.' : 'Ordner mit Fotos wählen.'}</td></tr>}
          </tbody></table>
        </div>
      </section>
    </div>
  );
}

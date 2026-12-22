import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { Icon } from '../../suite/icons';
import { desktop, download, isDesktop } from '../../suite/platform';
import { getSettings, moduleSettings, setModuleSettings } from '../../suite/settings';
import { convert, mergePdf } from './engine';
import { ACCEPT, CAT_NAMES, categoryOf, label, targetsFor } from './engine/formats';
import { type Cat, DEFAULT_OPTS, type Opts, type Out, UserError, extOf } from './engine/types';

type Status = 'bereit' | 'läuft' | 'fertig' | 'fehler';
interface Item { id: string; file: File; ext: string; cat: Cat; to: string; status: Status; progress: number; outs: Out[]; error?: string; ms?: number }

const fmtSize = (n: number) => (n < 1024 ? `${n} B` : n < 1048576 ? `${(n / 1024).toFixed(0)} KB` : n < 1073741824 ? `${(n / 1048576).toFixed(1)} MB` : `${(n / 1073741824).toFixed(2)} GB`);
const CAT_CLASS: Record<Cat, string> = { bild: 'bild', media: 'media', dok: 'dok', daten: 'daten', cad: 'cadf', d3: 'd3' };
let nextId = 1;

async function saveOuts(outs: Out[], zipName: string) {
  if (!outs.length) return;
  if (isDesktop) {
    const s = getSettings();
    const dir = s.outDir || (await desktop!.chooseFolder());
    if (!dir) return;
    const files = await Promise.all(outs.map(async (o) => ({ name: o.name, data: new Uint8Array(await o.blob.arrayBuffer()) })));
    const paths = await desktop!.saveFiles(dir, files);
    if (s.openAfterSave && paths.length) desktop!.openPath(dir);
    return;
  }
  if (outs.length === 1) return download(outs[0].blob, outs[0].name);
  const { default: JSZip } = await import('jszip');
  const zip = new JSZip();
  const used = new Set<string>();
  for (const o of outs) {
    let n = o.name, i = 2;
    while (used.has(n)) n = o.name.replace(/(\.[^.]+)$/, `-${i++}$1`);
    used.add(n); zip.file(n, o.blob);
  }
  download(await zip.generateAsync({ type: 'blob' }), zipName);
}

export default function ConvertModule() {
  const [items, setItems] = useState<Item[]>([]);
  const [opts, setOptsState] = useState<Opts>(() => moduleSettings('convert', DEFAULT_OPTS));
  const [over, setOver] = useState(false);
  const [running, setRunning] = useState(false);
  const [merged, setMerged] = useState<Out | null>(null);
  const [notice, setNotice] = useState('');
  const abortRef = useRef<AbortController | null>(null);
  const inputRef = useRef<HTMLInputElement>(null);

  const setOpts = (p: Partial<Opts>) => setOptsState((o) => { const n = { ...o, ...p }; setModuleSettings('convert', n); return n; });
  const patch = (id: string, p: Partial<Item>) => setItems((xs) => xs.map((x) => (x.id === id ? { ...x, ...p } : x)));

  const add = useCallback((files: FileList | File[]) => {
    const list = Array.from(files);
    const bad: string[] = [];
    const fresh: Item[] = [];
    for (const f of list) {
      const ext = extOf(f.name), cat = categoryOf(ext);
      if (!cat) { bad.push(f.name); continue; }
      fresh.push({ id: String(nextId++), file: f, ext, cat, to: targetsFor(ext)[0], status: 'bereit', progress: 0, outs: [] });
    }
    setNotice(bad.length ? `Nicht unterstützt: ${bad.slice(0, 4).join(', ')}${bad.length > 4 ? ` und ${bad.length - 4} weitere` : ''}` : '');
    if (fresh.length) { setItems((xs) => [...xs, ...fresh]); setMerged(null); }
  }, []);

  // Dateien auch per Einfügen (Strg+V), z. B. Screenshots
  useEffect(() => {
    const f = (e: ClipboardEvent) => { if (e.clipboardData?.files.length) add(e.clipboardData.files); };
    addEventListener('paste', f);
    return () => removeEventListener('paste', f);
  }, [add]);

  const allTargets = useMemo(() => {
    const m = new Map<string, number>();
    items.forEach((it) => targetsFor(it.ext).forEach((t) => m.set(t, (m.get(t) || 0) + 1)));
    return [...m].sort((a, b) => b[1] - a[1]);
  }, [items]);
  const cats = useMemo(() => new Set(items.map((i) => i.cat)), [items]);
  const mergeable = items.filter((i) => i.to === 'pdf' && (i.ext === 'pdf' || i.cat === 'bild'));
  const todo = items.filter((i) => i.status !== 'fertig');
  const done = items.filter((i) => i.status === 'fertig');
  const errors = items.filter((i) => i.status === 'fehler').length;

  const setAll = (to: string) => setItems((xs) => xs.map((x) => (targetsFor(x.ext).includes(to) && x.status !== 'läuft' ? { ...x, to, status: 'bereit', outs: [], error: undefined, progress: 0 } : x)));

  async function runOne(it: Item, signal: AbortSignal) {
    const t0 = performance.now();
    patch(it.id, { status: 'läuft', progress: 0, error: undefined, outs: [] });
    try {
      const outs = await convert(it.file, it.to, opts, { signal, jobId: it.id, progress: (p) => patch(it.id, { progress: p }) });
      patch(it.id, { status: 'fertig', progress: 1, outs, ms: performance.now() - t0 });
    } catch (e: any) {
      const msg = e instanceof UserError ? e.message : signal.aborted ? 'Abgebrochen.' : `Fehler: ${String(e?.message || e).slice(0, 200)}`;
      if (!(e instanceof UserError)) console.error(e);
      patch(it.id, { status: 'fehler', error: msg, progress: 0 });
    }
  }

  async function runAll(list = todo) {
    if (!list.length || running) return;
    const ac = new AbortController();
    abortRef.current = ac; setRunning(true); setMerged(null);
    try {
      if (opts.merge && mergeable.length > 1 && list.some((i) => mergeable.includes(i))) {
        const ms = mergeable;
        ms.forEach((i) => patch(i.id, { status: 'läuft', progress: 0.5 }));
        try {
          const out = await mergePdf(ms.map((i) => i.file), opts, 'Zusammengefuegt.pdf');
          setMerged(out);
          ms.forEach((i) => patch(i.id, { status: 'fertig', progress: 1, outs: [] }));
        } catch (e: any) {
          ms.forEach((i) => patch(i.id, { status: 'fehler', error: e instanceof UserError ? e.message : String(e?.message || e) }));
        }
        list = list.filter((i) => !ms.includes(i));
      }
      for (const it of list) {
        if (ac.signal.aborted) break;
        await runOne(it, ac.signal);
      }
    } finally { setRunning(false); abortRef.current = null; }
  }

  const allOuts = [...(merged ? [merged] : []), ...done.flatMap((i) => i.outs)];

  return (
    <div className="conv">
      <div>
        <div
          className={'drop' + (over ? ' over' : '')}
          onClick={() => inputRef.current?.click()}
          onDragOver={(e) => { e.preventDefault(); setOver(true); }}
          onDragLeave={() => setOver(false)}
          onDrop={(e) => { e.preventDefault(); setOver(false); add(e.dataTransfer.files); }}
        >
          <b>Dateien hierher ziehen</b>
          <p>oder klicken zum Auswählen · auch Einfügen mit Strg+V · alles bleibt auf diesem Gerät</p>
          <div className="chips">{Object.values(CAT_NAMES).map((c) => <span key={c}>{c}</span>)}</div>
          <input ref={inputRef} type="file" multiple hidden accept={ACCEPT.map((e) => '.' + e).join(',')} onChange={(e) => { if (e.target.files) add(e.target.files); e.target.value = ''; }} />
        </div>
        {notice && <p className="warn" style={{ margin: '8px 2px 0', fontSize: 13 }}>{notice}</p>}

        {items.length > 0 && (
          <div className="bar">
            <span className="muted">Alle in</span>
            <select className="sel" style={{ width: 170 }} value="" onChange={(e) => e.target.value && setAll(e.target.value)} disabled={running}>
              <option value="">Format wählen …</option>
              {allTargets.map(([t, n]) => <option key={t} value={t}>{label(t)}{n < items.length ? ` (${n} von ${items.length})` : ''}</option>)}
            </select>
            <div className="sp" />
            {running
              ? <button className="btn" onClick={() => abortRef.current?.abort()}><Icon name="x" />Abbrechen</button>
              : <button className="btn pri" disabled={!todo.length} onClick={() => runAll()}><Icon name="play" />{todo.length > 1 ? `${todo.length} umwandeln` : 'Umwandeln'}</button>}
            <button className="btn" disabled={!allOuts.length || running} onClick={() => saveOuts(allOuts, 'OpenConvert.zip')}>
              <Icon name={isDesktop ? 'folder' : allOuts.length > 1 ? 'zip' : 'download'} />
              {isDesktop ? 'Alle speichern' : allOuts.length > 1 ? 'Alle als ZIP' : 'Herunterladen'}
            </button>
            <button className="btn ghost" disabled={running} onClick={() => { setItems([]); setMerged(null); setNotice(''); }}>Leeren</button>
          </div>
        )}

        {merged && (
          <div className="card file" style={{ marginBottom: 6, borderColor: 'var(--accent)' }}>
            <div className="ext dok">PDF</div>
            <div className="nm"><b>{merged.name}</b><small className="ok">{mergeable.length} Dateien zusammengefügt · {fmtSize(merged.blob.size)}</small></div>
            <div />
            <div className="act"><button className="btn sm" onClick={() => saveOuts([merged], merged.name)}><Icon name={isDesktop ? 'folder' : 'download'} />Speichern</button></div>
          </div>
        )}

        <div className="files">
          {items.map((it) => (
            <div className="card file" key={it.id}>
              <div className={'ext ' + CAT_CLASS[it.cat]}>{it.ext.slice(0, 4)}</div>
              <div className="nm">
                <b title={it.file.name}>{it.file.name}</b>
                <small>
                  {fmtSize(it.file.size)}
                  {it.status === 'läuft' && ` · wird umgewandelt${it.progress > 0.01 ? ` ${Math.round(it.progress * 100)} %` : ' …'}`}
                  {it.status === 'fertig' && it.outs.length > 0 && <span className="ok"> · fertig: {it.outs.length > 1 ? `${it.outs.length} Dateien` : it.outs[0].name}, {fmtSize(it.outs.reduce((a, o) => a + o.blob.size, 0))}{it.ms ? `, ${(it.ms / 1000).toFixed(1)} s` : ''}</span>}
                  {it.status === 'fertig' && !it.outs.length && <span className="ok"> · in „Zusammengefuegt.pdf“</span>}
                  {it.status === 'fehler' && <span className="bad"> · {it.error}</span>}
                </small>
                {it.status === 'läuft' && <div className="prog"><div style={{ width: `${Math.max(4, it.progress * 100)}%` }} /></div>}
              </div>
              <select className="sel" value={it.to} disabled={it.status === 'läuft'} onChange={(e) => patch(it.id, { to: e.target.value, status: 'bereit', outs: [], error: undefined })}>
                {targetsFor(it.ext).map((t) => <option key={t} value={t}>→ {t === 'pdf' && it.ext === 'pdf' ? 'PDF (neu speichern)' : label(t)}</option>)}
              </select>
              <div className="act">
                {it.status === 'fertig' && it.outs.length > 0
                  ? <button className="btn sm pri" onClick={() => saveOuts(it.outs, it.file.name.replace(/\.[^.]+$/, '') + '.zip')} title="Speichern"><Icon name={isDesktop ? 'folder' : 'download'} />{isDesktop ? 'Speichern' : 'Laden'}</button>
                  : <button className="btn sm" disabled={running} onClick={() => runAll([it])} title={it.status === 'fehler' ? 'Nochmals versuchen' : 'Nur diese umwandeln'}><Icon name={it.status === 'fehler' ? 'retry' : 'play'} /></button>}
                <button className="btn sm ghost" disabled={it.status === 'läuft'} onClick={() => setItems((xs) => xs.filter((x) => x.id !== it.id))} title="Entfernen"><Icon name="x" /></button>
              </div>
            </div>
          ))}
        </div>
        {items.length > 0 && (done.length > 0 || errors > 0) && !running && (
          <p className="muted" style={{ fontSize: 13, marginTop: 10 }}>{done.length} fertig{errors ? `, ${errors} mit Fehler` : ''}.</p>
        )}
      </div>

      <aside className="side">
        <Options opts={opts} set={setOpts} cats={cats} merge={mergeable.length > 1} />
        <div className="card">
          <h3>Was geht</h3>
          <div className="formats">
            <div><b>Bilder</b><span>PNG, JPG, WEBP, GIF, BMP, ICO, TIFF, AVIF, SVG ↔ untereinander, nach PDF, nachzeichnen zu SVG/DXF</span></div>
            <div><b>Audio & Video</b><span>MP4, MKV, WEBM, MOV, AVI, GIF, MP3, WAV, OGG, FLAC, M4A, OPUS{isDesktop ? '' : ' · im Browser langsamer, grosse Videos besser in der Desktop-App'}</span></div>
            <div><b>Dokumente</b><span>PDF → Bilder/Text, PDFs zusammenfügen, DOCX/Markdown/HTML/TXT → PDF, HTML, Markdown, Text</span></div>
            <div><b>Daten</b><span>Excel, Calc, CSV, TSV, JSON, YAML, XML, TOML, auch nach HTML- und Markdown-Tabelle</span></div>
            <div><b>CAD</b><span>PDF/SVG → DXF (Linien, Bögen, Text), gescannte PDF, Scan oder Foto eines Plans → DXF (nachzeichnen als Linien), DWG/DXF → SVG/PDF/PNG</span></div>
            <div><b>3D</b><span>STL, OBJ, PLY, GLB, GLTF, 3MF → STL, OBJ, PLY, GLB</span></div>
          </div>
        </div>
      </aside>
    </div>
  );
}

function Options({ opts, set, cats, merge }: { opts: Opts; set: (p: Partial<Opts>) => void; cats: Set<Cat>; merge: boolean }) {
  const all = cats.size === 0;
  const num = (v: string, min = 0) => Math.max(min, Math.round(Number(v) || 0));
  return (
    <div className="card">
      <h3>Einstellungen</h3>
      {merge && <label className="chk"><input type="checkbox" checked={opts.merge} onChange={(e) => set({ merge: e.target.checked })} /> Alle PDFs/Bilder → eine PDF</label>}
      {(all || cats.has('bild') || cats.has('media') || cats.has('cad')) && (<>
        <div className="g2">
          <label className="fld"><span>Max. Breite px</span><input type="number" min={0} placeholder="unverändert" value={opts.maxW || ''} onChange={(e) => set({ maxW: num(e.target.value) })} /></label>
          <label className="fld"><span>Max. Höhe px</span><input type="number" min={0} placeholder="unverändert" value={opts.maxH || ''} onChange={(e) => set({ maxH: num(e.target.value) })} /></label>
        </div>
      </>)}
      {(all || cats.has('bild') || cats.has('cad') || cats.has('dok')) && (
        <label className="fld"><span>Bildqualität JPG/WEBP: {Math.round(opts.quality * 100)} %</span><input type="range" min={0.3} max={1} step={0.05} value={opts.quality} onChange={(e) => set({ quality: Number(e.target.value) })} /></label>
      )}
      {(all || cats.has('media')) && (<>
        <div className="g2">
          <label className="fld"><span>Videoqualität</span><select value={opts.videoQ} onChange={(e) => set({ videoQ: e.target.value as Opts['videoQ'] })}><option value="hoch">Hoch</option><option value="mittel">Mittel</option><option value="klein">Kleine Datei</option></select></label>
          <label className="fld"><span>Audio kbit/s</span><select value={opts.audioKbps} onChange={(e) => set({ audioKbps: Number(e.target.value) })}>{[96, 128, 160, 192, 256, 320].map((k) => <option key={k} value={k}>{k}</option>)}</select></label>
        </div>
        <label className="fld"><span>GIF aus Video: Bilder/Sekunde</span><input type="number" min={2} max={30} value={opts.gifFps} onChange={(e) => set({ gifFps: Math.min(30, num(e.target.value, 2)) })} /></label>
      </>)}
      {(all || cats.has('dok')) && (
        <label className="fld"><span>PDF → Bild: Auflösung</span><select value={opts.pdfDpi} onChange={(e) => set({ pdfDpi: Number(e.target.value) })}>{[72, 100, 150, 200, 300, 600].map((d) => <option key={d} value={d}>{d} dpi</option>)}</select></label>
      )}
      {(all || cats.has('daten')) && (
        <label className="fld"><span>CSV-Trennzeichen</span><select value={opts.csvSep} onChange={(e) => set({ csvSep: e.target.value as Opts['csvSep'] })}><option value=";">Semikolon ; (Excel Schweiz/DE)</option><option value=",">Komma ,</option><option value={'\t'}>Tabulator</option></select></label>
      )}
      {(all || cats.has('cad') || cats.has('dok') || cats.has('bild')) && (<>
        <label className="fld"><span>CAD: Massstab 1 :</span><input type="number" min={1} value={opts.cadScale} onChange={(e) => set({ cadScale: num(e.target.value, 1) })} /></label>
        <p className="hint" style={{ margin: 0 }}>PDF- oder Bild-Plan im Massstab 1:{opts.cadScale} wird in echte Millimeter umgerechnet. Bei Bildern zählt die Auflösung (dpi) aus der Datei.</p>
        <label className="chk"><input type="checkbox" checked={opts.cadText} onChange={(e) => set({ cadText: e.target.checked })} /> Texte übernehmen</label>
        <label className="chk"><input type="checkbox" checked={opts.cadFills} onChange={(e) => set({ cadFills: e.target.checked })} /> Gefüllte Flächen übernehmen</label>
        <label className="fld"><span>Bild oder Scan nachzeichnen</span><select value={opts.traceMode} onChange={(e) => set({ traceMode: e.target.value as Opts['traceMode'] })}><option value="linien">Linien (Pläne, Skizzen)</option><option value="umriss">Umrisse (Logos, Flächen)</option></select></label>
        {opts.traceMode === 'umriss' && <label className="fld"><span>Umrisse: Farben</span><select value={opts.traceColors} onChange={(e) => set({ traceColors: Number(e.target.value) })}><option value={2}>2 (Schwarz/Weiss)</option><option value={4}>4</option><option value={8}>8</option><option value={16}>16 (Logos, Grafiken)</option></select></label>}
      </>)}
    </div>
  );
}

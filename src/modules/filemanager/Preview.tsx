// OpenFile: Vorschau (Bilder, PDF, Text, Code, Markdown, Audio, Video, 3D, Archive, Metadaten)
import { useEffect, useRef, useState } from 'react';
import { I } from './icons';
import { decodeText, extOf, formatDate, formatSize, KIND_LABEL, kindOf, looksBinary, type Entry, type Kind } from './logic';

export interface PreviewSource {
  entry: Entry;
  read: (max: number) => Promise<{ data: Uint8Array; size: number; truncated: boolean }>;
  media?: () => Promise<{ url: string; drop: () => void }>;
  listArchive?: () => Promise<{ name: string; dir: boolean; size: number; mtime: number; encrypted?: boolean }[]>;
  where: string;
}

const LIMITS: Partial<Record<Kind, number>> = { bild: 80 * 1048576, pdf: 150 * 1048576, text: 2 * 1048576, code: 2 * 1048576, markdown: 2 * 1048576, audio: 150 * 1048576, video: 250 * 1048576, '3d': 250 * 1048576, office: 40 * 1048576 };
const MIME: Record<string, string> = { mp3: 'audio/mpeg', wav: 'audio/wav', ogg: 'audio/ogg', oga: 'audio/ogg', flac: 'audio/flac', m4a: 'audio/mp4', aac: 'audio/aac', opus: 'audio/ogg', weba: 'audio/webm', mp4: 'video/mp4', m4v: 'video/mp4', webm: 'video/webm', mkv: 'video/webm', mov: 'video/quicktime', ogv: 'video/ogg', svg: 'image/svg+xml', png: 'image/png', jpg: 'image/jpeg', jpeg: 'image/jpeg', gif: 'image/gif', webp: 'image/webp', bmp: 'image/bmp', avif: 'image/avif', ico: 'image/x-icon' };
const asBlob = (d: Uint8Array, name: string) => new Blob([d as BlobPart], { type: MIME[extOf(name)] || 'application/octet-stream' });

type Meta = [string, string][];

export function Preview({ src, onOpenTool, actions }: { src: PreviewSource | null; onOpenTool?: () => void; actions?: React.ReactNode }) {
  const [state, setState] = useState<{ loading: boolean; error: string; meta: Meta; body: React.ReactNode }>({ loading: false, error: '', meta: [], body: null });
  const [raw, setRaw] = useState(false);
  const key = src ? src.where + '|' + src.entry.path + '|' + src.entry.mtime + '|' + raw : '';
  useEffect(() => {
    if (!src) { setState({ loading: false, error: '', meta: [], body: null }); return; }
    let alive = true;
    const cleanup: (() => void)[] = [];
    const own = (f: () => void) => { if (alive) cleanup.push(f); else f(); };
    setState((s) => ({ ...s, loading: true, error: '' }));
    const e = src.entry, kind = kindOf(e);
    const meta: Meta = [['Art', e.link ? `${KIND_LABEL[kind]} (Verknüpfung)` : KIND_LABEL[kind]], ...(e.dir ? [] : [['Grösse', `${formatSize(e.size)} (${e.size.toLocaleString('de-CH')} Bytes)`] as [string, string]]), ['Geändert', formatDate(e.mtime)], ...(e.ctime ? [['Erstellt', formatDate(e.ctime)] as [string, string]] : []), ['Ort', e.where || e.path]];
    const done = (body: React.ReactNode, more: Meta = []) => { if (alive) setState({ loading: false, error: '', meta: [...meta, ...more], body }); };
    const fail = (err: any) => { if (alive) setState({ loading: false, error: String(err?.message || err), meta, body: null }); };
    (async () => {
      if (e.dir) return done(<div className="of-pv-big"><I name="folder" /></div>);
      if (kind === 'archiv' && src.listArchive) {
        const list = await src.listArchive();
        const files = list.filter((x) => !x.dir);
        return done(<div className="of-pv-arch"><table className="tbl2"><thead><tr><th>Eintrag</th><th>Grösse</th></tr></thead><tbody>{list.slice(0, 400).map((x) => <tr key={x.name}><td>{x.dir ? '📁 ' : ''}{x.name}{x.encrypted ? ' 🔒' : ''}</td><td>{x.dir ? '' : formatSize(x.size)}</td></tr>)}</tbody></table>{list.length > 400 && <p className="muted of-small">… und {list.length - 400} weitere</p>}</div>,
          [['Einträge', `${files.length} Dateien, ${list.length - files.length} Ordner`], ['Entpackt', formatSize(files.reduce((a, x) => a + x.size, 0))]]);
      }
      if ((kind === 'audio' || kind === 'video') && src.media) {
        const m = await src.media();
        own(m.drop);
        if (!alive) return;
        return done(kind === 'audio' ? <audio controls src={m.url} className="of-pv-audio" /> : <video controls src={m.url} className="of-pv-video" />);
      }
      const lim = kind === 'office' && extOf(e.name) !== 'docx' ? 0 : LIMITS[kind];
      if (!lim) {
        const r = await src.read(64 * 1024);
        if (!looksBinary(r.data)) return done(<TextView text={decodeText(r.data)} truncated={r.truncated} />);
        return done(<div className="of-pv-big"><I name="file" /><p className="muted">Keine Vorschau für diese Dateiart.</p></div>);
      }
      if (e.size > lim && !['text', 'code', 'markdown'].includes(kind)) return done(<div className="of-pv-big"><I name="file" /><p className="muted">Für die Vorschau zu gross ({formatSize(e.size)}). Mit dem Standardprogramm öffnen.</p></div>);
      const r = await src.read(lim);
      if (!alive) return;
      if (kind === 'bild') {
        const ext = extOf(e.name);
        let url: string, w = 0, h = 0;
        if (['tif', 'tiff', 'heic', 'heif'].includes(ext)) {
          const { decodeImage } = await import('../convert/engine/image');
          const c = await decodeImage(asBlob(r.data, e.name), e.name, { maxW: 2400, maxH: 2400 });
          url = c.toDataURL('image/jpeg', 0.9); w = c.width; h = c.height;
        } else {
          url = URL.createObjectURL(asBlob(r.data, e.name)); own(() => URL.revokeObjectURL(url));
          const img = new Image(); img.src = url;
          await img.decode().catch(() => { throw new Error('Bild konnte nicht gelesen werden (beschädigt oder Format nicht unterstützt)'); });
          w = img.naturalWidth; h = img.naturalHeight;
        }
        return done(<div className="of-pv-img"><img src={url} alt={e.name} /></div>, [['Abmessungen', `${w} × ${h} px`]]);
      }
      if (kind === 'pdf') {
        const { openPdf } = await import('../convert/engine/docs');
        const doc = await openPdf(asBlob(r.data, e.name));
        own(() => { doc.loadingTask.destroy(); });
        if (!alive) return;
        const info: any = await doc.getMetadata().catch(() => null);
        return done(<PdfView doc={doc} />, [['Seiten', String(doc.numPages)], ...(info?.info?.Title ? [['Titel', String(info.info.Title)] as [string, string]] : []), ...(info?.info?.Author ? [['Autor', String(info.info.Author)] as [string, string]] : [])]);
      }
      if (kind === 'text' || kind === 'code' || kind === 'markdown') {
        if (looksBinary(r.data)) return done(<p className="muted">Die Datei enthält Binärdaten.</p>);
        const text = decodeText(r.data);
        const lines: Meta = [['Zeilen', (text.match(/\n/g)?.length ?? 0) + 1 + (r.truncated ? '+' : '')]];
        if (kind === 'markdown' && !raw) {
          const { marked } = await import('marked');
          const html = await marked.parse(text);
          const doc = `<!doctype html><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src data:; style-src 'unsafe-inline'"><style>body{font:14px/1.5 system-ui,sans-serif;margin:12px;color:#1d2124}img{max-width:100%}pre{background:#f3f3f0;padding:8px;overflow:auto}table{border-collapse:collapse}td,th{border:1px solid #ccc;padding:3px 6px}</style>${html}`;
          return done(<iframe className="of-pv-frame" sandbox="" title="Markdown-Vorschau" srcDoc={doc} />, lines);
        }
        return done(<TextView text={text} truncated={r.truncated} />, lines);
      }
      if (kind === 'audio' || kind === 'video') {
        const url = URL.createObjectURL(asBlob(r.data, e.name)); own(() => URL.revokeObjectURL(url));
        return done(kind === 'audio' ? <audio controls src={url} className="of-pv-audio" /> : <video controls src={url} className="of-pv-video" />);
      }
      if (kind === '3d') return done(<ModelView name={e.name} data={r.data} />);
      if (kind === 'office' && extOf(e.name) === 'docx') {
        const mammoth: any = await import('mammoth');
        const t = await mammoth.extractRawText({ arrayBuffer: r.data.buffer.slice(r.data.byteOffset, r.data.byteOffset + r.data.byteLength) });
        return done(<TextView text={t.value} truncated={false} />);
      }
      return done(<div className="of-pv-big"><I name="file" /><p className="muted">Keine Vorschau für diese Dateiart.</p></div>);
    })().catch(fail);
    return () => { alive = false; cleanup.forEach((f) => f()); };
  }, [key]);

  if (!src) return <div className="of-pv empty"><I name="eye" /><p>Datei wählen, um sie hier anzusehen.</p><p className="of-small muted">Leertaste schaltet die Vorschau ein und aus.</p></div>;
  const e = src.entry, kind = kindOf(e);
  return (
    <div className="of-pv">
      <div className="of-pv-head"><b title={e.name}>{e.name}</b>{kind === 'markdown' && <button className="btn sm ghost" onClick={() => setRaw(!raw)}>{raw ? 'Formatiert' : 'Quelltext'}</button>}</div>
      <div className="of-pv-body">{state.loading ? <p className="muted">Wird geladen …</p> : state.error ? <p className="bad">{state.error}</p> : state.body}</div>
      <dl className="of-pv-meta">{state.meta.map(([k, v]) => <div key={k}><dt>{k}</dt><dd title={v}>{v}</dd></div>)}</dl>
      {(actions || onOpenTool) && <div className="of-pv-act">{actions}</div>}
    </div>
  );
}

function TextView({ text, truncated }: { text: string; truncated: boolean }) {
  const lines = text.slice(0, 400000).split(/\r?\n/).slice(0, 5000);
  return <div className="of-pv-text"><pre>{lines.map((l, i) => <div key={i}><span className="ln">{i + 1}</span>{l || ' '}</div>)}</pre>{(truncated || lines.length >= 5000) && <p className="muted of-small">Nur der Anfang der Datei wird gezeigt.</p>}</div>;
}

function PdfView({ doc }: { doc: any }) {
  const [page, setPage] = useState(1);
  const ref = useRef<HTMLCanvasElement>(null);
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    let task: any, alive = true;
    (async () => {
      const p = await doc.getPage(page);
      if (!alive || !ref.current) return;
      const w = Math.max(200, (box.current?.clientWidth || 400) - 4);
      const base = p.getViewport({ scale: 1 });
      const vp = p.getViewport({ scale: (w / base.width) * Math.min(2, devicePixelRatio || 1) });
      const c = ref.current;
      c.width = vp.width; c.height = vp.height; c.style.width = '100%';
      const g = c.getContext('2d')!;
      g.fillStyle = '#fff'; g.fillRect(0, 0, c.width, c.height);
      task = p.render({ canvas: c, canvasContext: g, viewport: vp });
      await task.promise.catch(() => {});
    })();
    return () => { alive = false; task?.cancel?.(); };
  }, [doc, page]);
  return (
    <div ref={box} className="of-pv-pdf">
      <canvas ref={ref} />
      {doc.numPages > 1 && <div className="row of-pv-pages"><button className="btn sm" disabled={page <= 1} onClick={() => setPage(page - 1)} aria-label="Vorherige Seite">‹</button><span>Seite {page} / {doc.numPages}</span><button className="btn sm" disabled={page >= doc.numPages} onClick={() => setPage(page + 1)} aria-label="Nächste Seite">›</button></div>}
    </div>
  );
}

function ModelView({ name, data }: { name: string; data: Uint8Array }) {
  const ref = useRef<HTMLDivElement>(null);
  const [info, setInfo] = useState('');
  useEffect(() => {
    let viewer: any, alive = true;
    (async () => {
      const [{ Viewer3D }, { readScan }] = await Promise.all([import('../shared/viewer3d'), import('../scan/cloud')]);
      if (!alive || !ref.current) return;
      viewer = new Viewer3D(ref.current, { zUp: /\.(stl|3mf)$/i.test(name) });
      const c = await readScan({ name, data });
      if (!alive) return;
      viewer.set(c.object, true);
      setInfo(c.kind === 'punkte' ? `${c.points.toLocaleString('de-CH')} Punkte` : `${Math.round(c.tris).toLocaleString('de-CH')} Dreiecke`);
    })().catch((e) => setInfo('Modell konnte nicht gelesen werden: ' + String(e?.message || e)));
    return () => { alive = false; viewer?.dispose(); };
  }, [name, data]);
  return <div className="of-pv-3d"><div ref={ref} className="of-pv-3dhost" /><small className="muted">{info} · Drehen: linke Maus, Zoom: Mausrad</small></div>;
}

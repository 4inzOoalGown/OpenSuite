import { useEffect, useRef, useState } from 'react';
import { Icon } from '../../suite/icons';
import { saveBlob } from '../shared/save';
import { imageToPdf, loadSource, save, uid, type Ann, type PageRef, type Source, type Tool } from './edit';

const TOOLS: [Tool, string][] = [['auswahl', 'Auswahl'], ['text', 'Text'], ['stift', 'Stift'], ['markieren', 'Markieren'], ['rechteck', 'Rechteck'], ['linie', 'Linie'], ['pfeil', 'Pfeil'], ['abdecken', 'Abdecken'], ['stempel', 'Stempel'], ['bild', 'Bild']];
const STAMPS = ['GEPRÜFT', 'ERLEDIGT', 'KOPIE', 'ENTWURF', 'FREIGEGEBEN', () => new Date().toLocaleDateString('de-CH')];
const COLORS = ['#c01628', '#1b5ac2', '#1d7a39', '#111418', '#f2c94c', '#8a4a1d'];

export default function PdfModule() {
  const [sources, setSources] = useState<Source[]>([]);
  const [pages, setPages] = useState<PageRef[]>([]);
  const [anns, setAnns] = useState<Record<string, Ann[]>>({});
  const [forms, setForms] = useState<Record<number, Record<string, string | boolean>>>({});
  const [cur, setCur] = useState<string | null>(null);
  const [tool, setTool] = useState<Tool>('auswahl');
  const [color, setColor] = useState('#c01628');
  const [size, setSize] = useState(2);
  const [fontSize, setFontSize] = useState(14);
  const [stamp, setStamp] = useState(0);
  const [img, setImg] = useState<{ url: string; w: number; h: number } | null>(null);
  const [sel, setSel] = useState<string | null>(null);
  const [checked, setChecked] = useState<Set<string>>(new Set());
  const [msg, setMsg] = useState('');
  const [busy, setBusy] = useState(false);
  const [name, setName] = useState('Dokument');
  const [thumbs, setThumbs] = useState<Record<string, string>>({});
  const [view, setView] = useState<{ url: string; w: number; h: number } | null>(null);
  const draft = useRef<Ann | null>(null);
  const [, force] = useState(0);
  const svgRef = useRef<SVGSVGElement>(null);

  const page = pages.find((p) => p.key === cur) || null;
  const total = (p: PageRef) => (((p.native + p.rot) % 360) + 360) % 360;

  async function add(files: File[]) {
    setBusy(true); setMsg('');
    try {
      let srcs = [...sources], pgs = [...pages];
      for (const f of files) {
        const bytes = /\.pdf$/i.test(f.name) ? new Uint8Array(await f.arrayBuffer()) : /\.(png|jpe?g)$/i.test(f.name) ? await imageToPdf(f) : null;
        if (!bytes) { setMsg(`${f.name}: nur PDF, PNG oder JPG`); continue; }
        const { src, pages: ps } = await loadSource(f.name, bytes);
        const doc = srcs.length;
        srcs = [...srcs, src];
        pgs = [...pgs, ...ps.map((p) => ({ ...p, doc }))];
        if (!sources.length && doc === 0) setName(f.name.replace(/\.[^.]+$/, ''));
      }
      setSources(srcs); setPages(pgs);
      if (!cur && pgs.length) setCur(pgs[0].key);
    } catch (e: any) { setMsg(String(e?.message || e)); }
    finally { setBusy(false); }
  }

  // Vorschaubilder
  useEffect(() => {
    let stop = false;
    (async () => {
      for (const p of pages) {
        const k = `${p.key}:${p.rot}`;
        if (thumbs[k] || stop) continue;
        const pg = await sources[p.doc].pdf.getPage(p.index + 1);
        const vp = pg.getViewport({ scale: 0.25, rotation: total(p) });
        const c = document.createElement('canvas'); c.width = vp.width; c.height = vp.height;
        await pg.render({ canvas: c, canvasContext: c.getContext('2d')!, viewport: vp }).promise;
        if (!stop) setThumbs((t) => ({ ...t, [k]: c.toDataURL('image/jpeg', 0.7) }));
      }
    })();
    return () => { stop = true; };
  }, [pages, sources]);

  // grosse Seite
  useEffect(() => {
    if (!page) { setView(null); return; }
    let stop = false;
    (async () => {
      const pg = await sources[page.doc].pdf.getPage(page.index + 1);
      const vp = pg.getViewport({ scale: 2, rotation: total(page) });
      const c = document.createElement('canvas'); c.width = vp.width; c.height = vp.height;
      const g = c.getContext('2d')!; g.fillStyle = '#fff'; g.fillRect(0, 0, c.width, c.height);
      await pg.render({ canvas: c, canvasContext: g, viewport: vp }).promise;
      if (!stop) setView({ url: c.toDataURL('image/png'), w: vp.width, h: vp.height });
    })();
    return () => { stop = true; };
  }, [cur, page?.rot, sources]);

  const list = page ? anns[page.key] || [] : [];
  const setList = (l: Ann[]) => page && setAnns((a) => ({ ...a, [page.key]: l }));
  const ratio = view ? view.h / view.w : 1.414;
  const pt = (e: React.PointerEvent): [number, number] => {
    const r = svgRef.current!.getBoundingClientRect();
    return [(e.clientX - r.left) / r.width, (e.clientY - r.top) / r.height];
  };
  const hit = (p: [number, number]) => [...list].reverse().find((a) => {
    const xs = a.pts.map((q) => q[0]), ys = a.pts.map((q) => q[1]);
    const pad = 0.012, w = a.tool === 'text' || a.tool === 'stempel' ? 0.25 : 0, h = a.tool === 'text' || a.tool === 'stempel' ? 0.04 : 0;
    return p[0] >= Math.min(...xs) - pad && p[0] <= Math.max(...xs) + w + pad && p[1] >= Math.min(...ys) - pad && p[1] <= Math.max(...ys) + h + pad;
  });
  const moving = useRef<{ id: string; start: [number, number]; orig: [number, number][] } | null>(null);

  function down(e: React.PointerEvent) {
    if (!page) return;
    (e.target as Element).setPointerCapture?.(e.pointerId);
    const p = pt(e);
    if (tool === 'auswahl') {
      const a = hit(p); setSel(a?.id ?? null);
      if (a) moving.current = { id: a.id, start: p, orig: a.pts.map((q) => [...q] as [number, number]) };
      return;
    }
    if (tool === 'text' || tool === 'stempel') {
      const s = STAMPS[stamp];
      const a: Ann = { id: uid(), tool, color, size: fontSize, pts: [p], text: tool === 'text' ? 'Text' : typeof s === 'function' ? s() : s };
      setList([...list, a]); setSel(a.id); setTool('auswahl');
      return;
    }
    if (tool === 'bild' && !img) { setMsg('Zuerst ein Bild wählen (z. B. eine Unterschrift als PNG).'); return; }
    draft.current = { id: uid(), tool, color, size, pts: [p, p], img: tool === 'bild' ? img! : undefined };
    force((x) => x + 1);
  }
  function move(e: React.PointerEvent) {
    const p = pt(e);
    if (moving.current) {
      const m = moving.current, dx = p[0] - m.start[0], dy = p[1] - m.start[1];
      setList(list.map((a) => (a.id === m.id ? { ...a, pts: m.orig.map(([u, v]) => [u + dx, v + dy] as [number, number]) } : a)));
      return;
    }
    const d = draft.current;
    if (!d) return;
    if (d.tool === 'stift') d.pts.push(p);
    else if (d.tool === 'bild' && d.img) { const w = p[0] - d.pts[0][0]; d.pts[1] = [d.pts[0][0] + w, d.pts[0][1] + Math.abs(w) * (d.img.h / d.img.w) / ratio]; }
    else d.pts[1] = p;
    force((x) => x + 1);
  }
  function up() {
    moving.current = null;
    const d = draft.current;
    draft.current = null;
    if (!d) return;
    const [a, b] = [d.pts[0], d.pts[d.pts.length - 1]];
    if (d.tool !== 'stift' && Math.hypot(a[0] - b[0], a[1] - b[1]) < 0.005) { force((x) => x + 1); return; }
    setList([...list, d]);
  }
  useEffect(() => {
    const k = (e: KeyboardEvent) => { if ((e.key === 'Delete' || e.key === 'Backspace') && sel && !(e.target instanceof HTMLTextAreaElement) && !(e.target instanceof HTMLInputElement)) { setList(list.filter((a) => a.id !== sel)); setSel(null); } };
    addEventListener('keydown', k); return () => removeEventListener('keydown', k);
  });

  const movePage = (i: number, d: number) => { const p = [...pages]; const [x] = p.splice(i, 1); p.splice(Math.max(0, Math.min(p.length, i + d)), 0, x); setPages(p); };
  const rotate = (key: string, d: number) => setPages(pages.map((p) => (p.key === key ? { ...p, rot: (p.rot + d + 360) % 360 } : p)));
  const remove = (key: string) => { const i = pages.findIndex((p) => p.key === key); const p = pages.filter((x) => x.key !== key); setPages(p); if (cur === key) setCur(p[Math.min(i, p.length - 1)]?.key ?? null); };

  async function doSave(only?: Set<string>) {
    setBusy(true);
    try {
      const ps = only ? pages.filter((p) => only.has(p.key)) : pages;
      const bytes = await save(sources, ps, anns, forms);
      setMsg(await saveBlob(new Blob([bytes as BlobPart], { type: 'application/pdf' }), `${name}${only ? ' (Auszug)' : ''}.pdf`));
    } catch (e: any) { setMsg('Speichern: ' + String(e?.message || e)); }
    finally { setBusy(false); }
  }

  const selAnn = list.find((a) => a.id === sel);
  const fields = sources.flatMap((s, i) => s.fields.map((f) => ({ ...f, doc: i })));
  const H = 1000 * ratio;
  const drawAnn = (a: Ann, ghost = false) => {
    const P = a.pts.map(([u, v]) => [u * 1000, v * H] as [number, number]);
    const sw = a.size * (1000 / (page?.w || 595));
    const box = () => { const [p1, p2] = P; return { x: Math.min(p1[0], p2[0]), y: Math.min(p1[1], p2[1]), width: Math.abs(p2[0] - p1[0]), height: Math.abs(p2[1] - p1[1]) }; };
    const common = { key: a.id, opacity: ghost ? 0.7 : 1, className: a.id === sel ? 'pdf-sel' : '' };
    switch (a.tool) {
      case 'stift': return <polyline {...common} points={P.map((p) => p.join(',')).join(' ')} fill="none" stroke={a.color} strokeWidth={sw} strokeLinecap="round" strokeLinejoin="round" />;
      case 'linie': case 'pfeil': return <g {...common}><line x1={P[0][0]} y1={P[0][1]} x2={P[1][0]} y2={P[1][1]} stroke={a.color} strokeWidth={sw} strokeLinecap="round" />
        {a.tool === 'pfeil' && (() => { const ang = Math.atan2(P[1][1] - P[0][1], P[1][0] - P[0][0]), L = (6 + a.size * 3) * (1000 / (page?.w || 595)); return [2.6, -2.6].map((da) => <line key={da} x1={P[1][0]} y1={P[1][1]} x2={P[1][0] + L * Math.cos(ang + da)} y2={P[1][1] + L * Math.sin(ang + da)} stroke={a.color} strokeWidth={sw} strokeLinecap="round" />); })()}</g>;
      case 'rechteck': return <rect {...common} {...box()} fill="none" stroke={a.color} strokeWidth={sw} />;
      case 'markieren': return <rect {...common} {...box()} fill={a.color} fillOpacity={0.35} />;
      case 'abdecken': return <rect {...common} {...box()} fill="#fff" stroke={ghost || a.id === sel ? '#999' : 'none'} strokeDasharray="4 3" />;
      case 'bild': return a.img ? <image {...common} href={a.img.url} {...box()} preserveAspectRatio="none" /> : null;
      case 'text': case 'stempel': {
        const fs = a.size * (a.tool === 'stempel' ? 1.4 : 1) * (1000 / (page?.w || 595));
        const lines = (a.text || '').split('\n');
        return <g {...common}>{lines.map((l, i) => <text key={i} x={P[0][0]} y={P[0][1] + fs * (0.85 + i * 1.25)} fontSize={fs} fill={a.color} fontFamily="Helvetica, Arial" fontWeight={a.tool === 'stempel' ? 700 : 400}>{l}</text>)}
          {a.tool === 'stempel' && <rect x={P[0][0] - 5} y={P[0][1] - 4} width={Math.max(...lines.map((l) => l.length)) * fs * 0.68 + 10} height={lines.length * fs * 1.25 + 8} fill="none" stroke={a.color} strokeWidth={1.5} />}</g>;
      }
    }
  };

  return (
    <div className="pdfe">
      <aside className="card pdf-pages" onDragOver={(e) => e.preventDefault()} onDrop={(e) => { e.preventDefault(); add(Array.from(e.dataTransfer.files)); }}>
        <div className="row">
          <label className="btn sm pri"><Icon name="plus" />{pages.length ? 'Hinzufügen' : 'PDF öffnen'}<input type="file" hidden multiple accept=".pdf,.png,.jpg,.jpeg" onChange={(e) => { add(Array.from(e.target.files || [])); e.target.value = ''; }} /></label>
          {pages.length > 0 && <span className="muted" style={{ fontSize: 12 }}>{pages.length} Seiten</span>}
        </div>
        {pages.map((p, i) => (
          <div key={p.key} className={'pg' + (p.key === cur ? ' on' : '')} onClick={() => { setCur(p.key); setSel(null); }}>
            <div className="pg-img">{thumbs[`${p.key}:${p.rot}`] ? <img src={thumbs[`${p.key}:${p.rot}`]} alt="" /> : <span className="muted">…</span>}</div>
            <div className="pg-bar" onClick={(e) => e.stopPropagation()}>
              <input type="checkbox" checked={checked.has(p.key)} title="Für Auszug wählen" onChange={() => { const n = new Set(checked); n.has(p.key) ? n.delete(p.key) : n.add(p.key); setChecked(n); }} />
              <b>{i + 1}</b>{(anns[p.key]?.length ?? 0) > 0 && <small className="tag">{anns[p.key].length}</small>}
              <span style={{ flex: 1 }} />
              <button title="Nach oben" onClick={() => movePage(i, -1)}>↑</button><button title="Nach unten" onClick={() => movePage(i, 1)}>↓</button>
              <button title="Links drehen" onClick={() => rotate(p.key, -90)}>⟲</button><button title="Rechts drehen" onClick={() => rotate(p.key, 90)}>⟳</button>
              <button title="Seite löschen" onClick={() => remove(p.key)}>✕</button>
            </div>
          </div>
        ))}
        {!pages.length && <p className="muted" style={{ fontSize: 13 }}>PDF öffnen oder hierher ziehen. Bilder (PNG, JPG) werden zu Seiten.</p>}
      </aside>

      <section className="pdf-main">
        <div className="card pdf-tools">
          {TOOLS.map(([t, l]) => <button key={t} className={'btn sm' + (tool === t ? ' pri' : '')} onClick={() => setTool(t)}>{l}</button>)}
          <span className="sep" />
          {COLORS.map((c) => <button key={c} className={'swatch' + (color === c ? ' on' : '')} style={{ background: c }} onClick={() => { setColor(c); if (selAnn) setList(list.map((a) => (a.id === sel ? { ...a, color: c } : a))); }} />)}
          {(tool === 'text' || selAnn?.tool === 'text' || selAnn?.tool === 'stempel') ? <label className="mini">Schrift <input type="number" min={6} max={72} value={selAnn ? selAnn.size : fontSize} onChange={(e) => { const v = +e.target.value; setFontSize(v); if (selAnn) setList(list.map((a) => (a.id === sel ? { ...a, size: v } : a))); }} /></label>
            : <label className="mini">Strich <input type="number" min={0.5} max={20} step={0.5} value={size} onChange={(e) => setSize(+e.target.value)} /></label>}
          {tool === 'stempel' && <select className="sel" style={{ width: 'auto' }} value={stamp} onChange={(e) => setStamp(+e.target.value)}>{STAMPS.map((s, i) => <option key={i} value={i}>{typeof s === 'function' ? 'Datum' : s}</option>)}</select>}
          {tool === 'bild' && <label className="btn sm">{img ? 'Anderes Bild' : 'Bild wählen'}<input type="file" hidden accept=".png,.jpg,.jpeg" onChange={(e) => { const f = e.target.files?.[0]; if (!f) return; const r = new FileReader(); r.onload = () => { const im = new Image(); im.onload = () => setImg({ url: String(r.result), w: im.naturalWidth, h: im.naturalHeight }); im.src = String(r.result); }; r.readAsDataURL(f); e.target.value = ''; }} /></label>}
        </div>
        <div className="pdf-stage">
          {page && view ? (
            <div className="pdf-paper" style={{ aspectRatio: `${view.w} / ${view.h}` }}>
              <img src={view.url} alt="" draggable={false} />
              <svg ref={svgRef} viewBox={`0 0 1000 ${H}`} className={'pdf-ov t-' + tool} onPointerDown={down} onPointerMove={move} onPointerUp={up}>
                {list.map((a) => drawAnn(a))}
                {draft.current && drawAnn(draft.current, true)}
              </svg>
            </div>
          ) : <div className="empty">{busy ? 'Lädt …' : 'Noch kein Dokument.'}</div>}
        </div>
      </section>

      <aside className="card pdf-side">
        <label className="fld"><span>Dateiname</span><input value={name} onChange={(e) => setName(e.target.value)} /></label>
        <button className="btn pri" disabled={!pages.length || busy} onClick={() => doSave()}><Icon name="download" />PDF speichern</button>
        <button className="btn" disabled={!checked.size || busy} onClick={() => doSave(checked)}>Gewählte Seiten als neue PDF ({checked.size})</button>
        {selAnn && (<div className="pdf-edit">
          <h3>Gewählt: {TOOLS.find((t) => t[0] === selAnn.tool)?.[1]}</h3>
          {(selAnn.tool === 'text' || selAnn.tool === 'stempel') && <textarea rows={3} value={selAnn.text} onChange={(e) => setList(list.map((a) => (a.id === sel ? { ...a, text: e.target.value } : a)))} autoFocus />}
          <button className="btn sm" onClick={() => { setList(list.filter((a) => a.id !== sel)); setSel(null); }}><Icon name="x" />Löschen (Entf)</button>
        </div>)}
        {fields.length > 0 && (<div className="pdf-form">
          <h3>Formular ({fields.length} Felder)</h3>
          {fields.map((f) => {
            const v = forms[f.doc]?.[f.name] ?? f.value;
            const set = (val: string | boolean) => setForms((x) => ({ ...x, [f.doc]: { ...(x[f.doc] || {}), [f.name]: val } }));
            return <label key={f.doc + f.name} className={f.type === 'check' ? 'chk' : 'fld'}>
              {f.type === 'check' ? <><input type="checkbox" checked={!!v} onChange={(e) => set(e.target.checked)} />{f.name}</> : <><span>{f.name}</span>
                {f.options ? <select value={String(v)} onChange={(e) => set(e.target.value)}><option value="" />{f.options.map((o) => <option key={o}>{o}</option>)}</select> : <input value={String(v)} onChange={(e) => set(e.target.value)} />}</>}
            </label>;
          })}
          <p className="hint" style={{ margin: 0 }}>Ausgefüllte Formulare werden beim Speichern fest in die Seite geschrieben.</p>
        </div>)}
        <p className="hint" style={{ margin: 0 }}>„Abdecken“ legt ein weisses Feld darüber. Der Text darunter bleibt in der Datei, es ist keine sichere Schwärzung.</p>
        {msg && <p className="hint" style={{ margin: 0 }}>{msg}</p>}
      </aside>
    </div>
  );
}

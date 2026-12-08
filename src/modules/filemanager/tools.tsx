// OpenFile: Werkzeuge (Speicheranalyse, Duplikate, Vergleiche, Umbenennen, Prüfsummen, Index, Verlauf)
import { memo, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { I } from './icons';
import { cleanErr, fm, hasFm, runJob, type HistItem } from './api';
import { baseName, decodeText, diffLines, type DiffOp, extOf, formatDate, formatSize, joinPath, looksBinary, parentPath, parseChecksumFile, planRename, RENAME_DEFAULTS, squarify, type Entry, type RenameOpts } from './logic';
import { confirmDlg, Modal, PadRow, Progress, promptDlg, useWindow } from './ui';

export interface ToolEnv { open: (path: string) => void; reveal: (path: string) => void; refresh: () => void; note: (msg: string, bad?: boolean) => void }

function useJob<T>(job: string, args: any, deps: any[], enabled = true) {
  const [res, setRes] = useState<(T & { ms: number }) | null>(null);
  const [err, setErr] = useState('');
  const [prog, setProg] = useState<any>(null);
  const [run, setRun] = useState(0);
  const cancel = useRef<() => void>(() => {});
  useEffect(() => {
    if (!enabled) return;
    setRes(null); setErr(''); setProg({});
    const j = runJob<T>(job, args, { onProgress: setProg });
    cancel.current = j.cancel;
    j.done.then((r) => { setRes(r); setProg(null); }, (e) => { setErr(cleanErr(e)); setProg(null); });
    return () => j.cancel();
  }, [...deps, run, enabled]);
  return { res, err, prog, busy: !!prog && !res && !err, cancel: () => cancel.current(), again: () => setRun((x) => x + 1) };
}

const Busy = ({ text, prog, onCancel }: { text: string; prog: any; onCancel: () => void }) => (
  <div className="of-busy">
    <p>{text}{prog?.stage ? ` – ${prog.stage}` : ''}</p>
    <Progress value={prog?.total ? prog.done / prog.total : -1} />
    <p className="of-small muted">{prog?.count ? `${prog.count.toLocaleString('de-CH')} Einträge` : ''}{prog?.bytes ? ` · ${formatSize(prog.bytes)}` : ''}{prog?.current ? ` · ${prog.current}` : ''}</p>
    <button className="btn sm" onClick={onCancel}>Abbrechen</button>
  </div>
);

const Errors = ({ list, count }: { list: { path: string; code: string }[]; count: number }) => count ? (
  <details className="of-errs"><summary className="warn">{count} Einträge nicht lesbar</summary><ul>{list.map((e, i) => <li key={i}><code>{e.code}</code> {e.path}</li>)}</ul></details>
) : null;

async function trashPaths(paths: string[], env: ToolEnv, what: string) {
  if (!paths.length) return false;
  if (!(await confirmDlg('In den Papierkorb', <>{paths.length} {what} in den Papierkorb verschieben?<ul className="of-pathlist">{paths.slice(0, 8).map((p) => <li key={p}>{p}</li>)}{paths.length > 8 && <li>… und {paths.length - 8} weitere</li>}</ul></>, { ok: 'In den Papierkorb', danger: true }))) return false;
  try { await fm.trash(paths); env.note('Wird in den Papierkorb verschoben …'); return true; } catch (e) { env.note(cleanErr(e), true); return false; }
}

// Speicheranalyse
interface TNode { name: string; path: string; size: number; files?: number; dirs?: number; mtime?: number; children?: TNode[]; deep?: boolean; file?: boolean; rest?: boolean }
const HUES = [24, 200, 130, 280, 50, 330, 175, 95, 0, 230];
const hueOf = (n: TNode) => n.file ? HUES[[...extOf(n.name)].reduce((a, c) => a + c.charCodeAt(0), 0) % HUES.length] : 210;

export function AnalyzeTool({ root, env, onClose }: { root: string; env: ToolEnv; onClose: () => void }) {
  const [r, setR] = useState(root);
  const job = useJob<{ tree: TNode; large: { path: string; size: number; mtime: number }[]; empty: { path: string; mtime: number; sub: number }[]; exts: { ext: string; size: number; count: number }[]; count: number; bytes: number; links: number; errors: any[]; errorCount: number }>('analyze', { root: r }, [r]);
  const [tab, setTab] = useState<'karte' | 'gross' | 'leer' | 'typen'>('karte');
  const [stack, setStack] = useState<TNode[]>([]);
  const [sel, setSel] = useState<Set<string>>(new Set());
  useEffect(() => { if (job.res) { setStack([job.res.tree]); setSel(new Set()); } }, [job.res]);
  const cur = stack[stack.length - 1];
  const res = job.res;
  const toggle = (p: string) => setSel((s) => { const n = new Set(s); n.has(p) ? n.delete(p) : n.add(p); return n; });
  return (
    <Modal title={`Speicherplatz: ${r}`} onClose={onClose} wide="xl" foot={<button className="btn" onClick={onClose}>Schliessen</button>}>
      {job.busy && <Busy text="Ordner wird durchgezählt" prog={job.prog} onCancel={job.cancel} />}
      {job.err && <p className="bad">{job.err}</p>}
      {res && cur && <>
        <div className="row of-sum"><b>{formatSize(res.bytes)}</b><span className="muted">{res.count.toLocaleString('de-CH')} Einträge · {res.links} Verknüpfungen nicht verfolgt · {(res.ms / 1000).toFixed(1)} s</span>
          <div className="seg" style={{ marginLeft: 'auto' }}>{([['karte', 'Karte'], ['gross', 'Grösste Dateien'], ['leer', `Leere Ordner (${res.empty.length})`], ['typen', 'Dateitypen']] as const).map(([k, l]) => <button key={k} className={tab === k ? 'on' : ''} onClick={() => { setTab(k); setSel(new Set()); }}>{l}</button>)}</div>
          <button className="btn sm" onClick={job.again} title="Neu einlesen"><I name="refresh" /></button>
        </div>
        {tab === 'karte' && <>
          <div className="crumbs">{stack.map((n, i) => <span key={n.path + i}>{i > 0 && ' › '}<button onClick={() => setStack(stack.slice(0, i + 1))}>{i === 0 ? n.path : n.name}</button></span>)}<span className="muted">&nbsp;({formatSize(cur.size)})</span></div>
          <Treemap node={cur} onZoom={(n) => setStack([...stack, n])} onOpen={(n) => { env.reveal(n.path); onClose(); }} onDeep={(n) => setR(n.path)} />
          <p className="hint">Klick auf einen Ordner: hineinzoomen. Doppelklick: im Dateimanager zeigen. Farbe nach Dateityp, Grösse nach Speicherplatz.</p>
        </>}
        {tab === 'gross' && <SelTable rows={res.large.slice(0, 300).map((x) => ({ key: x.path, cells: [x.path, formatSize(x.size), formatDate(x.mtime)] }))} head={['Datei', 'Grösse', 'Geändert']} sel={sel} toggle={toggle} setSel={setSel} onOpen={(p) => { env.reveal(p); onClose(); }} />}
        {tab === 'leer' && <SelTable rows={res.empty.map((x) => ({ key: x.path, cells: [x.path, x.sub ? `${x.sub} leere Unterordner` : '', formatDate(x.mtime)] }))} head={['Ordner', 'Inhalt', 'Geändert']} sel={sel} toggle={toggle} setSel={setSel} onOpen={(p) => { env.open(p); onClose(); }} />}
        {tab === 'typen' && <div className="of-scroll"><table className="tbl2"><thead><tr><th>Endung</th><th>Dateien</th><th>Grösse</th><th style={{ width: '40%' }}>Anteil</th></tr></thead><tbody>{res.exts.map((x) => <tr key={x.ext}><td>{x.ext}</td><td>{x.count.toLocaleString('de-CH')}</td><td>{formatSize(x.size)}</td><td><div className="of-pbar"><div style={{ width: `${(x.size / Math.max(1, res.bytes)) * 100}%` }} /></div></td></tr>)}</tbody></table></div>}
        {(tab === 'gross' || tab === 'leer') && <div className="row"><button className="btn sm danger" disabled={!sel.size} onClick={async () => { if (await trashPaths([...sel], env, tab === 'leer' ? 'leere Ordner' : 'Dateien')) { setSel(new Set()); setTimeout(job.again, 1500); } }}><I name="trash" />Ausgewählte in den Papierkorb</button><span className="muted of-small">{sel.size ? `${sel.size} gewählt` : ''}</span></div>}
        <Errors list={res.errors} count={res.errorCount} />
      </>}
    </Modal>
  );
}

function Treemap({ node, onZoom, onOpen, onDeep }: { node: TNode; onZoom: (n: TNode) => void; onOpen: (n: TNode) => void; onDeep: (n: TNode) => void }) {
  const ref = useRef<HTMLDivElement>(null);
  const [box, setBox] = useState({ w: 800, h: 420 });
  const [tip, setTip] = useState<{ x: number; y: number; n: TNode } | null>(null);
  useLayoutEffect(() => {
    const el = ref.current!;
    const ro = new ResizeObserver(() => setBox({ w: el.clientWidth, h: el.clientHeight }));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  const rects = useMemo(() => squarify((node.children || []).filter((c) => c.size > 0), { x: 0, y: 0, w: box.w, h: box.h }), [node, box]);
  const tiles = useMemo(() => rects.map((r) => {
    const n = r.item, big = r.w > 60 && r.h > 28;
    return (
      <div key={n.path + n.name} className={'of-tm' + (n.file ? ' f' : '')} style={{ left: r.x, top: r.y, width: Math.max(0, r.w - 1), height: Math.max(0, r.h - 1), background: n.file ? `hsl(${hueOf(n)} 45% 62%)` : undefined }}
        tabIndex={0} role="button" aria-label={`${n.name}, ${formatSize(n.size)}`}
        onMouseMove={(e) => setTip({ x: e.clientX, y: e.clientY, n })}
        onClick={() => { if (!n.file && n.children?.length) onZoom(n); else if (!n.file && n.deep) onDeep(n); }}
        onDoubleClick={() => onOpen(n)}
        onKeyDown={(e) => { if (e.key === 'Enter') { if (!n.file && n.children?.length) onZoom(n); else onOpen(n); } }}>
        {!n.file && n.children?.length ? <InnerMap node={n} w={r.w} h={r.h} /> : null}
        {big && <span className="lbl">{n.name}<small>{formatSize(n.size)}</small></span>}
      </div>
    );
  }), [rects, onZoom, onOpen, onDeep]);
  return (
    <div ref={ref} className="of-tmap" onMouseLeave={() => setTip(null)}>
      {!rects.length && <div className="empty">{node.deep ? <button className="btn" onClick={() => onDeep(node)}>Diesen Ordner einzeln analysieren</button> : 'Leer'}</div>}
      {tiles}
      {tip && <div className="of-tip" style={{ left: Math.min(tip.x + 14, innerWidth - 300), top: tip.y + 14 }}><b>{tip.n.name}</b><br />{formatSize(tip.n.size)}{tip.n.files != null && !tip.n.file ? ` · ${tip.n.files.toLocaleString('de-CH')} Dateien` : ''}{tip.n.rest ? ' (kleinere Dateien zusammengefasst)' : ''}</div>}
    </div>
  );
}

const InnerMap = memo(function InnerMap({ node, w, h }: { node: TNode; w: number; h: number }) {
  if (w < 40 || h < 40) return null;
  const rects = squarify((node.children || []).filter((c) => c.size > 0).slice(0, 60), { x: 2, y: 16, w: w - 4, h: h - 18 });
  return <>{rects.map((r) => <i key={r.item.path + r.item.name} style={{ left: r.x, top: r.y, width: Math.max(0, r.w - 1), height: Math.max(0, r.h - 1), background: r.item.file ? `hsl(${hueOf(r.item)} 40% 66%)` : undefined }} />)}</>;
});

const ROW = 28;

function DiffView({ ops }: { ops: DiffOp[] }) {
  const w = useWindow(ops.length, 18, 30);
  return (
    <div className="of-diff" ref={w.ref} onScroll={w.onScroll}>
      <div style={{ height: w.before }} />
      {ops.slice(w.first, w.last).map((o, k) => <div key={w.first + k} className={'d' + (o.t === '+' ? ' add' : o.t === '-' ? ' del' : '')}><span className="ln">{o.a ?? ''}</span><span className="ln">{o.b ?? ''}</span><span className="m">{o.t === '=' ? ' ' : o.t}</span><span>{o.text || ' '}</span></div>)}
      <div style={{ height: w.after }} />
    </div>
  );
}

function SelTable({ rows, head, sel, toggle, setSel, onOpen }: { rows: { key: string; cells: string[] }[]; head: string[]; sel: Set<string>; toggle: (k: string) => void; setSel: (s: Set<string>) => void; onOpen: (k: string) => void }) {
  const w = useWindow(rows.length, ROW);
  return (
    <div className="of-scroll" ref={w.ref} onScroll={w.onScroll}>
      <table className="tbl2 of-sel of-vt"><colgroup><col style={{ width: 30 }} /><col />{head.slice(1).map((h) => <col key={h} style={{ width: 150 }} />)}</colgroup><thead><tr><th><input type="checkbox" aria-label="Alle wählen" checked={!!rows.length && sel.size === rows.length} onChange={(e) => setSel(new Set(e.target.checked ? rows.map((r) => r.key) : []))} /></th>{head.map((h) => <th key={h}>{h}</th>)}</tr></thead>
        <tbody><PadRow h={w.before} cols={head.length + 1} />{rows.slice(w.first, w.last).map((r) => <tr key={r.key} className={sel.has(r.key) ? 'on' : ''} onDoubleClick={() => onOpen(r.key)}><td><input type="checkbox" aria-label="Wählen" checked={sel.has(r.key)} onChange={() => toggle(r.key)} /></td>{r.cells.map((c, i) => <td key={i} className={i === 0 ? 'of-pathcell' : ''} title={i === 0 ? c : undefined}>{c}</td>)}</tr>)}<PadRow h={w.after} cols={head.length + 1} /></tbody>
      </table>
      {!rows.length && <p className="empty">Nichts gefunden.</p>}
    </div>
  );
}

// Duplikate
export function DupesTool({ roots, env, onClose }: { roots: string[]; env: ToolEnv; onClose: () => void }) {
  const [minKb, setMinKb] = useState(1);
  const [started, setStarted] = useState(0);
  const job = useJob<{ groups: { size: number; hash: string; files: { path: string; mtime: number }[] }[]; wasted: number; count: number; files: number; errors: any[]; errorCount: number }>('dupes', { roots, minSize: Math.max(1, minKb * 1024) }, [started], started > 0);
  const [sel, setSel] = useState<Set<string>>(new Set());
  const groups = job.res?.groups || [];
  type G = (typeof groups)[number];
  const flat = useMemo(() => { const out: { g?: G; f?: G['files'][number] }[] = []; for (const g of groups) { out.push({ g }); for (const f of g.files) out.push({ f }); } return out; }, [job.res]);
  const dw = useWindow(flat.length, ROW);
  const auto = (keep: 'neu' | 'alt') => {
    const s = new Set<string>();
    for (const g of groups) {
      const sorted = [...g.files].sort((a, b) => keep === 'neu' ? b.mtime - a.mtime : a.mtime - b.mtime);
      sorted.slice(1).forEach((f) => s.add(f.path));
    }
    setSel(s);
  };
  const safe = groups.every((g) => g.files.some((f) => !sel.has(f.path)));
  const freed = groups.reduce((a, g) => a + g.files.filter((f) => sel.has(f.path)).length * g.size, 0);
  return (
    <Modal title="Doppelte Dateien finden" onClose={onClose} wide="xl" foot={<button className="btn" onClick={onClose}>Schliessen</button>}>
      <p className="muted of-small">Ordner: {roots.join(' · ')}</p>
      {!started && <div className="row"><label className="fld" style={{ width: 200 }}><span>Mindestgrösse (KB)</span><input type="number" min={0} value={minKb} onChange={(e) => setMinKb(+e.target.value)} /></label><button className="btn pri" onClick={() => setStarted(1)}><I name="dupe" />Suchen</button></div>}
      <p className="hint">Gleich heisst: gleicher Inhalt (SHA-256), nicht nur gleicher Name. Verknüpfungen und Hardlinks auf dieselbe Datei werden nicht doppelt gezählt.</p>
      {job.busy && <Busy text="Dateien werden verglichen" prog={job.prog} onCancel={() => { job.cancel(); setStarted(0); }} />}
      {job.err && <p className="bad">{job.err}</p>}
      {job.res && <>
        <div className="row of-sum"><b>{groups.length} Gruppen</b><span className="muted">{formatSize(job.res.wasted)} doppelt belegt · {job.res.files.toLocaleString('de-CH')} Dateien geprüft · {(job.res.ms / 1000).toFixed(1)} s</span>
          <span style={{ marginLeft: 'auto' }} /><button className="btn sm" onClick={() => auto('neu')}>Alle ausser neueste wählen</button><button className="btn sm" onClick={() => auto('alt')}>Alle ausser älteste wählen</button><button className="btn sm" onClick={() => setSel(new Set())}>Auswahl leeren</button></div>
        <div className="of-scroll of-dupes" ref={dw.ref} onScroll={dw.onScroll}>
          <div style={{ height: dw.before }} />
          {flat.slice(dw.first, dw.last).map((x) => x.g ? (
            <div key={'g' + x.g.hash} className="of-dhead muted of-small">{x.g.files.length} × {formatSize(x.g.size)} · <code title="SHA-256">{x.g.hash.slice(0, 16)}…</code></div>
          ) : ((f) => <label key={f.path} className={'of-drow' + (sel.has(f.path) ? ' on' : '')}><input type="checkbox" checked={sel.has(f.path)} onChange={() => setSel((s) => { const n = new Set(s); n.has(f.path) ? n.delete(f.path) : n.add(f.path); return n; })} /><span className="of-pathcell" title={f.path}>{f.path}</span><span className="muted">{formatDate(f.mtime)}</span><button className="btn ghost sm" title="Im Dateimanager zeigen" onClick={(e) => { e.preventDefault(); env.reveal(f.path); onClose(); }}><I name="open" /></button></label>)(x.f!))}
          <div style={{ height: dw.after }} />
          {!groups.length && <p className="empty">Keine doppelten Dateien gefunden.</p>}
        </div>
        <div className="row">
          <button className="btn danger" disabled={!sel.size || !safe} onClick={async () => { if (await trashPaths([...sel], env, 'Dateien')) { setSel(new Set()); setTimeout(job.again, 1500); } }}><I name="trash" />{sel.size} in den Papierkorb ({formatSize(freed)})</button>
          {!safe && <span className="bad of-small">In mindestens einer Gruppe sind alle Dateien gewählt. Eine muss bleiben.</span>}
        </div>
        <Errors list={job.res.errors} count={job.res.errorCount} />
      </>}
    </Modal>
  );
}

// Ordnervergleich
const ST_LABEL: Record<string, string> = { 'nur-links': 'nur links', 'nur-rechts': 'nur rechts', typ: 'Ordner/Datei', gleich: 'gleich', 'neuer-links': 'links neuer', 'neuer-rechts': 'rechts neuer', fehler: 'Fehler' };
export function CompareTool({ left, right, sep, env, onClose }: { left: string; right: string; sep: string; env: ToolEnv; onClose: () => void }) {
  const [mode, setMode] = useState<'datum' | 'inhalt'>('datum');
  const job = useJob<{ rows: { rel: string; status: string; left: any; right: any }[]; errors: any[]; errorCount: number }>('compareDirs', { left, right, mode }, [mode]);
  const [show, setShow] = useState<Set<string>>(new Set(['nur-links', 'nur-rechts', 'neuer-links', 'neuer-rechts', 'typ', 'fehler']));
  const [sel, setSel] = useState<Set<string>>(new Set());
  const rows = useMemo(() => (job.res?.rows || []).filter((r) => show.has(r.status)), [job.res, show]);
  const cw = useWindow(rows.length, ROW);
  const counts = (job.res?.rows || []).reduce((m, r) => (m[r.status] = (m[r.status] || 0) + 1, m), {} as Record<string, number>);
  const native = (rel: string) => rel.split('/').join(sep);
  const top = (list: string[]) => { const set = new Set(list); return list.filter((r) => { for (let i = r.lastIndexOf('/'); i > 0; i = r.lastIndexOf('/', i - 1)) if (set.has(r.slice(0, i))) return false; return true; }); };
  async function copyDir(dir: 'lr' | 'rl') {
    const from = dir === 'lr' ? left : right, to = dir === 'lr' ? right : left;
    const want = (job.res?.rows || []).filter((r) => sel.has(r.rel) && (dir === 'lr' ? r.left : r.right) && r.status !== 'gleich' && r.status !== 'typ').map((r) => r.rel);
    const items = top(want);
    if (!items.length) return env.note('Nichts zu kopieren (nur Einträge, die auf der Quellseite existieren).', true);
    const byDest = new Map<string, string[]>();
    for (const rel of items) { const d = parentPath(joinPath(to, native(rel))) || to; (byDest.get(d) || byDest.set(d, []).get(d))!.push(joinPath(from, native(rel))); }
    if (!(await confirmDlg('Abgleichen', `${items.length} Einträge von ${dir === 'lr' ? 'links nach rechts' : 'rechts nach links'} kopieren? Bestehende Dateien werden nicht ohne Nachfrage ersetzt.`, { ok: 'Kopieren' }))) return;
    try { for (const [d, srcs] of byDest) await fm.copy(srcs, d, { policy: 'ask', verify: true }); env.note('Kopieren läuft, siehe Aufträge.'); setSel(new Set()); }
    catch (e) { env.note(cleanErr(e), true); }
  }
  return (
    <Modal title="Ordner vergleichen" onClose={onClose} wide="xl" foot={<button className="btn" onClick={onClose}>Schliessen</button>}>
      <div className="of-cmp-head"><div><small className="muted">Links</small><b title={left}>{left}</b></div><div><small className="muted">Rechts</small><b title={right}>{right}</b></div></div>
      <div className="row">
        <div className="seg"><button className={mode === 'datum' ? 'on' : ''} onClick={() => setMode('datum')}>Grösse und Datum</button><button className={mode === 'inhalt' ? 'on' : ''} onClick={() => setMode('inhalt')}>Inhalt (genau)</button></div>
        {Object.keys(ST_LABEL).map((k) => <label key={k} className="of-chk"><input type="checkbox" checked={show.has(k)} onChange={() => setShow((s) => { const n = new Set(s); n.has(k) ? n.delete(k) : n.add(k); return n; })} />{ST_LABEL[k]} ({counts[k] || 0})</label>)}
      </div>
      {job.busy && <Busy text="Ordner werden verglichen" prog={job.prog} onCancel={job.cancel} />}
      {job.err && <p className="bad">{job.err}</p>}
      {job.res && <>
        <div className="of-scroll" ref={cw.ref} onScroll={cw.onScroll}>
          <table className="tbl2 of-sel of-cmp of-vt"><colgroup><col style={{ width: 30 }} /><col /><col style={{ width: 170 }} /><col style={{ width: 110 }} /><col style={{ width: 170 }} /></colgroup><thead><tr><th><input type="checkbox" aria-label="Alle wählen" checked={!!rows.length && rows.every((r) => sel.has(r.rel))} onChange={(e) => setSel(new Set(e.target.checked ? rows.map((r) => r.rel) : []))} /></th><th>Pfad</th><th>Links</th><th>Status</th><th>Rechts</th></tr></thead>
            <tbody><PadRow h={cw.before} cols={5} />{rows.slice(cw.first, cw.last).map((r) => <tr key={r.rel} className={'st-' + r.status + (sel.has(r.rel) ? ' on' : '')}>
              <td><input type="checkbox" aria-label="Wählen" checked={sel.has(r.rel)} onChange={() => setSel((s) => { const n = new Set(s); n.has(r.rel) ? n.delete(r.rel) : n.add(r.rel); return n; })} /></td>
              <td className="of-pathcell" title={r.rel}>{r.rel}</td>
              <td>{r.left ? (r.left.dir ? 'Ordner' : `${formatSize(r.left.size)} · ${formatDate(r.left.mtime)}`) : '–'}</td>
              <td><span className="tag">{ST_LABEL[r.status]}</span></td>
              <td>{r.right ? (r.right.dir ? 'Ordner' : `${formatSize(r.right.size)} · ${formatDate(r.right.mtime)}`) : '–'}</td></tr>)}<PadRow h={cw.after} cols={5} /></tbody>
          </table>
          {!rows.length && <p className="empty">{job.res.rows.length ? 'Keine Unterschiede in den gewählten Kategorien.' : 'Beide Ordner sind leer.'}</p>}
        </div>
        <div className="row"><button className="btn" disabled={!sel.size} onClick={() => copyDir('lr')}>Gewählte nach rechts kopieren →</button><button className="btn" disabled={!sel.size} onClick={() => copyDir('rl')}>← Gewählte nach links kopieren</button><span className="muted of-small">{mode === 'datum' ? 'Gleich = gleiche Grösse und Änderungszeit (±2 s).' : 'Gleich = gleicher Inhalt (SHA-256).'}</span></div>
        <Errors list={job.res.errors} count={job.res.errorCount} />
      </>}
    </Modal>
  );
}

// Dateivergleich
export function FileCompareTool({ a, b, local, read, onClose }: { a: Entry; b: Entry; local: boolean; read: (e: Entry, max: number) => Promise<{ data: Uint8Array; truncated: boolean }>; onClose: () => void }) {
  const [out, setOut] = useState<{ text?: { ops: ReturnType<typeof diffLines>; trunc: boolean }; bin?: any; err?: string } | null>(null);
  useEffect(() => {
    let alive = true;
    (async () => {
      const max = 3 * 1048576;
      if (a.size <= max && b.size <= max) {
        const [x, y] = await Promise.all([read(a, max), read(b, max)]);
        if (!looksBinary(x.data) && !looksBinary(y.data)) {
          const ops = diffLines(decodeText(x.data).split(/\r?\n/), decodeText(y.data).split(/\r?\n/));
          if (alive) setOut({ text: { ops, trunc: x.truncated || y.truncated } });
          return;
        }
      }
      if (!hasFm || !local) {
        const lim = 512 * 1048576;
        if (a.size > lim || b.size > lim) throw new Error('Dateien über 512 MB lassen sich nur auf dem PC vergleichen.');
        const [x, y] = await Promise.all([read(a, lim), read(b, lim)]);
        let diff = 0, first = -1;
        for (let i = 0; i < Math.min(x.data.length, y.data.length); i++) if (x.data[i] !== y.data[i]) { diff++; if (first < 0) first = i; }
        if (alive) setOut({ bin: { sizeA: a.size, sizeB: b.size, equal: !diff && a.size === b.size, diffBytes: diff + Math.abs(a.size - b.size), first: first >= 0 ? first : a.size !== b.size ? Math.min(a.size, b.size) : -1, ranges: [] } });
        return;
      }
      const r = await runJob('compareFiles', { a: a.path, b: b.path }).done;
      if (alive) setOut({ bin: r });
    })().catch((e) => alive && setOut({ err: cleanErr(e) }));
    return () => { alive = false; };
  }, [a.path, b.path]);
  const t = out?.text;
  const changes = t?.ops ? t.ops.filter((o) => o.t !== '=').length : 0;
  return (
    <Modal title="Dateien vergleichen" onClose={onClose} wide="xl" foot={<button className="btn" onClick={onClose}>Schliessen</button>}>
      <div className="of-cmp-head"><div><small className="muted">A</small><b title={a.path}>{a.name}</b><small>{formatSize(a.size)} · {formatDate(a.mtime)}</small></div><div><small className="muted">B</small><b title={b.path}>{b.name}</b><small>{formatSize(b.size)} · {formatDate(b.mtime)}</small></div></div>
      {!out && <p className="muted">Wird verglichen …</p>}
      {out?.err && <p className="bad">{out.err}</p>}
      {t && (t.ops === null ? <p className="warn">Die Dateien sind zu verschieden für einen zeilenweisen Vergleich.</p> : <>
        <p className={changes ? 'warn' : 'ok'}>{changes ? `${changes} geänderte Zeilen` : 'Der Text ist gleich.'}{t.trunc ? ' (nur der Anfang verglichen)' : ''}</p>
        <DiffView ops={t.ops} />
      </>)}
      {out?.bin && <div>
        <p className={out.bin.equal ? 'ok' : 'warn'}><b>{out.bin.equal ? 'Die Dateien sind Byte für Byte gleich.' : 'Die Dateien sind verschieden.'}</b></p>
        {!out.bin.equal && <ul><li>{out.bin.diffBytes.toLocaleString('de-CH')} Bytes unterschiedlich</li>{out.bin.first >= 0 && <li>Erster Unterschied bei Byte {out.bin.first.toLocaleString('de-CH')} (0x{out.bin.first.toString(16)})</li>}{out.bin.sizeA !== out.bin.sizeB && <li>Grösse: {formatSize(out.bin.sizeA)} gegenüber {formatSize(out.bin.sizeB)}</li>}{out.bin.ranges?.slice(0, 20).map((r: [number, number], i: number) => <li key={i} className="of-small">Bereich {r[0].toLocaleString('de-CH')} – {r[1].toLocaleString('de-CH')}</li>)}</ul>}
      </div>}
    </Modal>
  );
}

// Mehrfach umbenennen
export function RenameTool({ items, siblings, apply, onClose }: { items: Entry[]; siblings: string[]; apply: (pairs: { from: string; to: string }[]) => Promise<void>; onClose: () => void }) {
  const [o, setO] = useState<RenameOpts>({ ...RENAME_DEFAULTS });
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState('');
  const set = (p: Partial<RenameOpts>) => setO((x) => ({ ...x, ...p }));
  const others = useMemo(() => { const mine = new Set(items.map((i) => i.name)); return siblings.filter((s) => !mine.has(s)); }, [items, siblings]);
  const plan = useMemo(() => { try { return planRename(items, o, others); } catch (e) { return null; } }, [items, o, others]);
  const rw = useWindow(plan?.length || 0, ROW);
  const bad = plan ? plan.filter((r) => r.error).length : 0;
  const changed = plan ? plan.filter((r) => r.changed && !r.error).length : 0;
  const tokens: [string, string][] = [['[N]', 'Name'], ['[E]', 'Endung'], ['[C]', 'Zähler'], ['[D]', 'Datum'], ['[T]', 'Zeit'], ['[P]', 'Ordner']];
  async function go() {
    if (!plan) return;
    setBusy(true); setErr('');
    try { await apply(plan.filter((r) => r.changed).map((r) => ({ from: r.path, to: r.to }))); onClose(); }
    catch (e) { setErr(cleanErr(e)); } finally { setBusy(false); }
  }
  return (
    <Modal title={`${items.length} Einträge umbenennen`} onClose={onClose} wide="xl" foot={<><button className="btn" onClick={onClose}>Abbrechen</button><button className="btn pri" disabled={busy || !changed || !!bad || !plan} onClick={go}>{changed} umbenennen</button></>}>
      <div className="of-ren">
        <div className="of-ren-form">
          <label className="fld"><span>Muster</span><input value={o.pattern} onChange={(e) => set({ pattern: e.target.value })} spellCheck={false} autoFocus /></label>
          <div className="row">{tokens.map(([t, l]) => <button key={t} className="btn sm" onClick={() => set({ pattern: o.pattern + t })} title={l}>{t}</button>)}</div>
          <p className="hint">[N] Name ohne Endung, [N:1-3] Zeichen 1–3, [C] Zähler, [C:3] mit 3 Stellen, [D] Datum JJJJ-MM-TT, [T] Zeit, [Y] Jahr, [P] Name des Ordners.</p>
          <div className="of-g2">
            <label className="fld"><span>Suchen</span><input value={o.find} onChange={(e) => set({ find: e.target.value })} spellCheck={false} /></label>
            <label className="fld"><span>Ersetzen durch</span><input value={o.replace} onChange={(e) => set({ replace: e.target.value })} spellCheck={false} /></label>
          </div>
          <label className="of-chk"><input type="checkbox" checked={o.regex} onChange={(e) => set({ regex: e.target.checked })} />Regulärer Ausdruck ($1 … für Gruppen)</label>
          <div className="of-g2">
            <label className="fld"><span>Gross/klein</span><select value={o.caseMode} onChange={(e) => set({ caseMode: e.target.value as RenameOpts['caseMode'] })}><option value="keep">unverändert</option><option value="lower">alles klein</option><option value="upper">ALLES GROSS</option><option value="title">Wörter Gross</option></select></label>
            <label className="of-chk" style={{ alignSelf: 'end' }}><input type="checkbox" checked={o.keepExt} onChange={(e) => set({ keepExt: e.target.checked })} />Endung behalten</label>
          </div>
          <div className="of-g3">
            <label className="fld"><span>Zähler ab</span><input type="number" value={o.start} onChange={(e) => set({ start: +e.target.value })} /></label>
            <label className="fld"><span>Schritt</span><input type="number" value={o.step} onChange={(e) => set({ step: +e.target.value || 1 })} /></label>
            <label className="fld"><span>Stellen</span><input type="number" min={0} max={9} value={o.pad} onChange={(e) => set({ pad: +e.target.value })} /></label>
          </div>
          <button className="btn sm ghost" onClick={() => setO({ ...RENAME_DEFAULTS })}>Zurücksetzen</button>
        </div>
        <div className="of-scroll of-ren-prev" ref={rw.ref} onScroll={rw.onScroll}>
          {!plan && <p className="bad">Der Suchausdruck ist ungültig.</p>}
          {plan && <table className="tbl2 of-vt"><colgroup><col /><col /><col style={{ width: 150 }} /></colgroup><thead><tr><th>Bisher</th><th>Neu</th><th></th></tr></thead><tbody><PadRow h={rw.before} cols={3} />{plan.slice(rw.first, rw.last).map((r) => <tr key={r.path} className={r.error ? 'bad' : r.changed ? '' : 'muted'}><td title={r.from}>{r.from}</td><td title={r.to}><b>{r.to}</b></td><td className="of-small">{r.error}</td></tr>)}<PadRow h={rw.after} cols={3} /></tbody></table>}
        </div>
      </div>
      {bad > 0 && <p className="bad">{bad} Namen gehen nicht (doppelt, gibt es schon oder unzulässig). Muster anpassen.</p>}
      {err && <p className="bad">{err}</p>}
      <p className="hint">Umbenennen geschieht in einem Schritt: geht ein Name schief, werden alle zurückgesetzt. Rückgängig mit Ctrl+Z.</p>
    </Modal>
  );
}

// Prüfsummen
const ALGOS = ['sha256', 'sha1', 'md5', 'sha512', 'crc32'];
export function ChecksumTool({ files, dir, env, onClose }: { files: Entry[]; dir: string; env: ToolEnv; onClose: () => void }) {
  const sumFile = files.length === 1 && /\.(sha256|sha1|md5|sha512|sfv|sha256sum|md5sum)$/i.test(files[0].name) ? files[0] : null;
  const [algos, setAlgos] = useState<string[]>(sumFile ? [] : ['sha256']);
  const [rows, setRows] = useState<{ path: string; size: number; sums: Record<string, string>; error: string; expect?: string; algo?: string }[] | null>(null);
  const [prog, setProg] = useState<any>(null);
  const [err, setErr] = useState('');
  const [expect, setExpect] = useState('');
  const cancel = useRef<() => void>(() => {});
  async function run(list: string[], al: string[], exp?: { hash: string; algo: string }[]) {
    setErr(''); setRows(null); setProg({});
    const j = runJob<{ rows: any[] }>('checksums', { files: list, algos: al }, { onProgress: setProg });
    cancel.current = j.cancel;
    try {
      const r = await j.done;
      setRows(r.rows.map((x, i) => exp ? { ...x, expect: exp[i].hash, algo: exp[i].algo } : x));
    } catch (e) { setErr(cleanErr(e)); } finally { setProg(null); }
  }
  async function verifyFile() {
    try {
      const r = await fm.read(sumFile!.path, { max: 8 * 1048576 });
      const list = parseChecksumFile(decodeText(r.data));
      if (!list.length) return setErr('In der Datei stehen keine Prüfsummen.');
      const base = parentPath(sumFile!.path)!;
      const sp = sumFile!.path.includes('\\') ? '\\' : '/';
      const paths = list.map((x) => { const n = x.name.replace(/[\\/]/g, sp).replace(/^\.[\\/]/, ''); return /^([A-Za-z]:|[\\/])/.test(n) ? n : joinPath(base, n); });
      await run(paths, [...new Set(list.map((x) => x.algo))], list.map((x) => ({ hash: x.hash.toLowerCase(), algo: x.algo })));
    } catch (e) { setErr(cleanErr(e)); }
  }
  useEffect(() => { if (sumFile) verifyFile(); else run(files.map((f) => f.path), algos); return () => cancel.current(); }, []);
  const ex = expect.trim().toLowerCase();
  const match = (r: { sums: Record<string, string> }) => ex && Object.values(r.sums).some((h) => h === ex);
  async function writeFile() {
    if (!rows) return;
    const have = Object.keys(rows.find((r) => !r.error)?.sums || {});
    const algo = have.includes('sha256') ? 'sha256' : have[0];
    if (!algo) return;
    const name = await promptDlg('Prüfsummen-Datei speichern', `pruefsummen.${algo === 'crc32' ? 'sfv' : algo}`, { text: `Wird in ${dir} gespeichert.` });
    if (!name) return;
    const text = rows.filter((r) => !r.error).map((r) => algo === 'crc32' ? `${baseName(r.path)} ${r.sums.crc32}` : `${r.sums[algo]} *${relTo(dir, r.path)}`).join('\n') + '\n';
    try { await fm.newFile(dir, name); await fm.writeText(joinPath(dir, name), text); env.note(`„${name}“ gespeichert`); env.refresh(); } catch (e) { setErr(cleanErr(e)); }
  }
  const good = (r: { sums: Record<string, string>; expect?: string; algo?: string; error: string }) => !r.error && !!r.expect && !!r.algo && r.sums[r.algo] === r.expect;
  const okCount = rows?.filter(good).length || 0;
  const badCount = (rows?.length || 0) - okCount;
  return (
    <Modal title={sumFile ? `Prüfen mit „${sumFile.name}“` : 'Prüfsummen'} onClose={onClose} wide="xl" foot={<>{!sumFile && <button className="btn" disabled={!rows} onClick={writeFile}>Als Prüfsummen-Datei speichern</button>}<button className="btn" onClick={onClose}>Schliessen</button></>}>
      {!sumFile && <div className="row">{ALGOS.map((a) => <label key={a} className="of-chk"><input type="checkbox" checked={algos.includes(a)} onChange={() => setAlgos((x) => x.includes(a) ? x.filter((y) => y !== a) : [...x, a])} />{a.toUpperCase()}</label>)}<button className="btn sm" disabled={!algos.length || !!prog} onClick={() => run(files.map((f) => f.path), algos)}>Berechnen</button></div>}
      {prog && <div className="of-busy"><Progress value={prog.total ? prog.done / prog.total : -1} /><p className="of-small muted">{prog.current} {prog.total ? `· ${formatSize(prog.done)} von ${formatSize(prog.total)}` : ''}</p><button className="btn sm" onClick={() => { cancel.current(); setProg(null); }}>Abbrechen</button></div>}
      {err && <p className="bad">{err}</p>}
      {sumFile && rows && <p className={badCount ? 'bad' : 'ok'}><b>{badCount ? `${badCount} Dateien stimmen NICHT oder fehlen` : `Alle ${okCount} Dateien stimmen.`}</b></p>}
      {rows && <div className="of-scroll"><table className="tbl2 of-sums"><thead><tr><th>Datei</th><th>Grösse</th><th>Prüfsumme</th>{sumFile && <th>Ergebnis</th>}</tr></thead><tbody>{rows.map((r) => (
        <tr key={r.path} className={match(r) ? 'on' : ''}><td className="of-pathcell" title={r.path}>{relTo(dir, r.path)}</td><td>{r.error ? '' : formatSize(r.size)}</td>
          <td>{r.error ? <span className="bad">{r.error === 'ENOENT' ? 'fehlt' : r.error}</span> : Object.entries(r.sums).map(([k, v]) => <div key={k} className="of-hash"><small>{k}</small><code>{v}</code><button className="btn ghost sm" title="Kopieren" onClick={() => navigator.clipboard.writeText(v).then(() => env.note('Kopiert'))}><I name="copy" /></button></div>)}</td>
          {sumFile && <td>{r.error ? <span className="bad">fehlt</span> : good(r) ? <span className="ok">stimmt</span> : <span className="bad">falsch</span>}</td>}</tr>))}</tbody></table></div>}
      {!sumFile && rows && <label className="fld"><span>Erwartete Prüfsumme (z. B. von der Download-Seite) zum Vergleichen</span><input value={expect} onChange={(e) => setExpect(e.target.value)} spellCheck={false} placeholder="einfügen …" /></label>}
      {ex && rows && <p className={rows.some(match) ? 'ok' : 'bad'}><b>{rows.some(match) ? 'Stimmt überein.' : 'Stimmt mit keiner Datei überein.'}</b></p>}
    </Modal>
  );
}
const relTo = (dir: string, p: string) => p.startsWith(dir) ? p.slice(dir.length).replace(/^[\\/]+/, '') : p;

// Index
export function IndexTool({ current, env, onClose }: { current: string; env: ToolEnv; onClose: () => void }) {
  const [list, setList] = useState<{ root: string; built: number; size: number }[]>([]);
  const [busy, setBusy] = useState<{ root: string; prog: any; cancel: () => void } | null>(null);
  const [err, setErr] = useState('');
  const load = () => fm.indexList().then(setList, (e) => setErr(cleanErr(e)));
  useEffect(() => { load(); }, []);
  function build(root: string) {
    setErr('');
    const j = runJob<{ count: number; errorCount: number }>('buildIndex', { root }, { onProgress: (p) => setBusy((b) => b && { ...b, prog: p }) });
    setBusy({ root, prog: {}, cancel: j.cancel });
    j.done.then((r) => { env.note(`Index: ${r.count.toLocaleString('de-CH')} Einträge in ${(r.ms / 1000).toFixed(1)} s${r.errorCount ? `, ${r.errorCount} nicht lesbar` : ''}`); load(); }, (e) => setErr(cleanErr(e))).finally(() => setBusy(null));
  }
  return (
    <Modal title="Suchindex" onClose={onClose} wide foot={<button className="btn" onClick={onClose}>Schliessen</button>}>
      <p className="hint">Ein Index merkt sich Namen, Grösse und Datum aller Dateien eines Ordners. Die Suche „im Index“ findet dann sofort, auch auf langsamen Laufwerken. Er wird nicht automatisch nachgeführt: bei Bedarf neu erstellen. Inhalt von Dateien wird nicht indexiert.</p>
      <div className="row"><button className="btn pri" disabled={!!busy || !current} onClick={() => build(current)}><I name="index" />Index für {current ? `„${baseName(current) || current}“` : 'diesen Ordner'} erstellen</button></div>
      {busy && <Busy text={`Index für ${busy.root}`} prog={busy.prog} onCancel={() => { busy.cancel(); setBusy(null); }} />}
      {err && <p className="bad">{err}</p>}
      <table className="tbl2"><thead><tr><th>Ordner</th><th>Erstellt</th><th>Grösse</th><th></th></tr></thead><tbody>{list.map((x) => <tr key={x.root}><td className="of-pathcell">{x.root}</td><td>{x.built ? formatDate(x.built) : <span className="bad">fehlt</span>}</td><td>{formatSize(x.size)}</td><td className="row"><button className="btn sm" disabled={!!busy} onClick={() => build(x.root)}>Neu erstellen</button><button className="btn sm ghost" onClick={async () => { await fm.indexRemove(x.root); load(); }}>Entfernen</button></td></tr>)}</tbody></table>
      {!list.length && <p className="empty">Noch kein Index.</p>}
    </Modal>
  );
}

// Verlauf
export function HistoryTool({ env, onClose }: { env: ToolEnv; onClose: () => void }) {
  const [list, setList] = useState<HistItem[]>([]);
  const load = () => fm.history().then((l) => setList([...l].reverse()), () => {});
  useEffect(() => { load(); }, []);
  async function undo(n: number) {
    try { const r = await fm.undo(n); env.note(r.errors.length ? `Teilweise rückgängig: ${r.errors[0]}` : `Rückgängig: ${r.title}`, !!r.errors.length); env.refresh(); load(); }
    catch (e) { env.note(cleanErr(e), true); }
  }
  return (
    <Modal title="Verlauf" onClose={onClose} wide foot={<><button className="btn ghost" disabled={!list.length} onClick={async () => { if (await confirmDlg('Verlauf leeren', 'Danach lässt sich nichts mehr rückgängig machen.', { ok: 'Leeren', danger: true })) { await fm.historyClear(); load(); } }}>Verlauf leeren</button><button className="btn" onClick={onClose}>Schliessen</button></>}>
      <div className="of-scroll"><table className="tbl2"><thead><tr><th>Zeit</th><th>Aktion</th><th></th></tr></thead><tbody>{list.map((h) => <tr key={h.n} className={h.undone ? 'muted' : ''}>
        <td style={{ whiteSpace: 'nowrap' }}>{formatDate(Date.parse(h.date))}</td><td>{h.title}{h.note && <div className="of-small muted">{h.note}</div>}</td>
        <td>{h.undone ? 'rückgängig gemacht' : h.undo ? <button className="btn sm" onClick={() => undo(h.n)}><I name="undo" />Rückgängig</button> : <span className="of-small muted">{h.undo === null && h.kind === 'papierkorb' ? 'aus dem Papierkorb holen' : ''}</span>}</td></tr>)}</tbody></table>
        {!list.length && <p className="empty">Noch nichts gemacht.</p>}</div>
    </Modal>
  );
}

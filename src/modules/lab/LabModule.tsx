import { Suspense, lazy, useCallback, useEffect, useMemo, useRef, useState } from 'react';
import './lab.css';
import { moduleSettings, setModuleSettings } from '../../suite/settings';
import { saveBlob } from '../shared/save';
import { analysisOf, connect, emptyProject, key, newPart, uid, type Project } from './model.ts';
import { geomKey, isTran, type Sim } from './readings.ts';
import { SimClient } from './engine/client.ts';
import { fromSpice, toSpice } from './engine/spice.ts';
import type { Diagnostic } from './engine/types.ts';
import { EXPERIMENTS, type Experiment } from './experiments.ts';
import { netlistToProject } from './importer.ts';
import Canvas, { type Highlight, type Tool } from './Canvas.tsx';
import Library from './Library.tsx';
import Inspector, { rotOf } from './Inspector.tsx';
import { Bode, DEFAULT_SCOPE, Diagnostics, Meter, Power, Results, Scope, Spectrum, type MeterCfg, type ScopeCfg } from './Instruments.tsx';
import { fmtNum } from './units.ts';
import BreadboardView, { rotated } from './Breadboard.tsx';
import { autoLayout, syncBoard, validate } from './breadboard.ts';
const Board3D = lazy(() => import('./Board3D.tsx'));

type DockTab = 'scope' | 'bode' | 'fft' | 'dmm' | 'power' | 'results' | 'diag';
type Pane = 'sch' | 'bb' | '3d';
interface Saved { pr: Project | null; exp: string | null; auto: boolean; showV: boolean; showI: boolean; dock: DockTab; dockOpen: boolean; dockH: number; lib: boolean; pane?: Pane }
const DEF: Saved = { pr: null, exp: null, auto: true, showV: true, showI: true, dock: 'scope', dockOpen: true, dockH: 250, lib: true };
const END = Number.MAX_SAFE_INTEGER;

function validProject(x: any): x is Project {
  return x && x.v === 1 && Array.isArray(x.parts) && Array.isArray(x.wires) && x.an && Array.isArray(x.probes ?? []);
}

export default function LabModule() {
  const saved = useMemo(() => moduleSettings<Saved>('lab', DEF), []);
  const [pr, setPr] = useState<Project>(() => (validProject(saved.pr) ? { ...saved.pr, probes: saved.pr.probes ?? [] } : EXPERIMENTS[0].build()));
  const prRef = useRef(pr); prRef.current = pr;
  const hist = useRef<{ past: Project[]; future: Project[]; tag?: string; t: number }>({ past: [], future: [], t: 0 });
  const [, bump] = useState(0);
  const [sel, setSel] = useState<Set<string>>(new Set());
  const [tool, setTool] = useState<Tool>({ k: 'select' });
  const [sim, setSim] = useState<Sim | null>(null);
  const [running, setRunning] = useState(false);
  const [auto, setAuto] = useState(saved.auto);
  const [showV, setShowV] = useState(saved.showV);
  const [showI, setShowI] = useState(saved.showI);
  const [tIdx, setTIdx] = useState(END);
  const [fi, setFi] = useState(0);
  const [libTab, setLibTab] = useState<'parts' | 'exp'>(saved.exp ? 'exp' : 'parts');
  const [expId, setExpId] = useState<string | null>(saved.pr ? saved.exp : EXPERIMENTS[0].id);
  const [inspTab, setInspTab] = useState<'props' | 'exp'>(saved.exp || !saved.pr ? 'exp' : 'props');
  const [dock, setDock] = useState<DockTab>(saved.dock);
  const [dockOpen, setDockOpen] = useState(saved.dockOpen);
  const [dockH, setDockH] = useState(saved.dockH);
  const [lib, setLib] = useState(saved.lib);
  const [pane, setPane] = useState<Pane>(saved.pane ?? 'sch');
  const [fitSeq, setFitSeq] = useState(0);
  const [hl, setHl] = useState<Highlight | null>(null);
  const [msg, setMsg] = useState('');
  const [scope, setScope] = useState<ScopeCfg>(DEFAULT_SCOPE);
  const [meter, setMeter] = useState<MeterCfg>({ mode: 'vdc', part: '' });
  const [avg, setAvg] = useState(20e-3);
  const clip = useRef<Project | null>(null);
  const client = useRef<SimClient | null>(null);
  const busy = useRef(false), again = useRef(false);
  const fileRef = useRef<HTMLInputElement>(null);

  const conn = useMemo(() => connect(pr), [pr]);
  const exp = EXPERIMENTS.find((e) => e.id === expId) || null;
  const geomOk = !!sim && geomKey(sim.pr) === geomKey(pr);
  const stale = !sim || sim.pr !== pr;

  useEffect(() => {
    const t = setTimeout(() => setModuleSettings<Saved>('lab', { pr, exp: expId, auto, showV, showI, dock, dockOpen, dockH, lib, pane }), 400);
    return () => clearTimeout(t);
  }, [pr, expId, auto, showV, showI, dock, dockOpen, dockH, lib, pane]);
  const sch = pane === 'sch';
  const check = useMemo(() => (sch ? null : validate(pr, conn)), [sch, pr, conn]);
  useEffect(() => { if (!sch && !pr.bb) setPr({ ...pr, bb: autoLayout(pr, conn) }); }, [sch, pr]);
  useEffect(() => () => client.current?.dispose(), []);

  const commit = useCallback((next: Project, tag?: string) => {
    if (tag && (tag.startsWith('press:') || tag.startsWith('toggle:'))) { setPr(next); return; }
    const h = hist.current, now = Date.now();
    if (!(tag && h.tag === tag && now - h.t < 1500)) { h.past.push(prRef.current); if (h.past.length > 200) h.past.shift(); }
    h.future = []; h.tag = tag; h.t = now;
    setPr(next); bump((x) => x + 1);
  }, []);
  const undo = () => { const h = hist.current; const p = h.past.pop(); if (!p) return; h.future.push(prRef.current); h.tag = undefined; setPr(p); setSel(new Set()); bump((x) => x + 1); };
  const redo = () => { const h = hist.current; const p = h.future.pop(); if (!p) return; h.past.push(prRef.current); h.tag = undefined; setPr(p); setSel(new Set()); bump((x) => x + 1); };

  const run = useCallback(async () => {
    if (busy.current) { again.current = true; return; }
    const p = prRef.current, c = connect(p), an = analysisOf(p.an);
    const errs = c.diags.filter((d) => d.level === 'error');
    if (errs.length) { setSim({ res: { ok: false, kind: an.kind, error: errs[0].text, code: errs[0].code, diags: c.diags }, conn: c, an, ms: 0, stamp: Date.now(), pr: p }); return; }
    busy.current = true; setRunning(true);
    if (!client.current) client.current = new SimClient();
    const { res, ms } = await client.current.run(c.netlist, an, undefined, 60000);
    busy.current = false; setRunning(false);
    setSim((old) => {
      if (res.ok && res.kind === 'tran' && !(old && isTran(old.res) && geomKey(old.pr) === geomKey(p))) setTIdx(END);
      if (res.ok && res.kind === 'ac') setFi((f) => (f < res.f.length ? f : 0));
      return { res: res.ok ? res : { ...res, diags: [...c.diags.filter((d) => d.level !== 'error'), ...res.diags] }, conn: c, an, ms, stamp: Date.now(), pr: p };
    });
    if (again.current) { again.current = false; run(); }
  }, []);
  const cancel = () => { client.current?.cancel(); again.current = false; };

  useEffect(() => {
    if (!auto) return;
    const t = setTimeout(run, 140);
    return () => clearTimeout(t);
  }, [pr, auto]);

  const setMode = (m: 'op' | 'tran' | 'ac') => { commit({ ...pr, an: { ...pr.an, mode: m } }); if (!auto) setTimeout(run, 0); };

  function loadExp(e: Experiment) {
    commit(e.build());
    setExpId(e.id); setInspTab('exp'); setSel(new Set()); setTool({ k: 'select' }); setHl(null);
    setScope({ ...DEFAULT_SCOPE }); setMeter({ mode: 'vdc', part: '' }); setTIdx(END); setFi(0);
    setFitSeq((x) => x + 1);
    const dk: DockTab = e.build().an.mode === 'ac' ? (e.rows(e.build()).length ? 'power' : 'bode') : e.build().an.mode === 'tran' ? 'scope' : 'dmm';
    setDock(dk === 'power' && e.id === 'rlc' ? 'bode' : dk);
    setMsg(`„${e.title}“ geladen. Rückgängig stellt die vorherige Schaltung wieder her.`);
  }

  function deleteSel() {
    if (!sel.size) return;
    if (!sch) {
      if (!pr.bb) return;
      commit({ ...pr, bb: { ...pr.bb, parts: Object.fromEntries(Object.entries(pr.bb.parts).filter(([id]) => !sel.has(id))), jumpers: pr.bb.jumpers.filter((j) => !sel.has(j.id)) } });
      setSel(new Set());
      return;
    }
    const left = pr.parts.filter((p) => !sel.has(p.id));
    if (pr.bb && left.length !== pr.parts.length) { commit({ ...pr, parts: left, wires: pr.wires.filter((w) => !sel.has(w.id)), probes: pr.probes.filter((p) => !sel.has(p.id)), bb: syncBoard({ ...pr, parts: left }) }); setSel(new Set()); return; }
    commit({ ...pr, parts: pr.parts.filter((p) => !sel.has(p.id)), wires: pr.wires.filter((w) => !sel.has(w.id)), probes: pr.probes.filter((p) => !sel.has(p.id)) });
    setSel(new Set());
  }
  function rotateSel(dir = 1) {
    if (!sch) {
      if (!pr.bb) return;
      const np = { ...pr.bb.parts };
      for (const p of pr.parts) if (sel.has(p.id) && np[p.id]) for (let k = 0; k < (dir > 0 ? 1 : 3); k++) np[p.id] = rotated(p, np[p.id]);
      commit({ ...pr, bb: { ...pr.bb, parts: np } });
      return;
    }
    if (tool.k === 'place') { setTool({ ...tool, rot: rotOf(tool.rot + dir) }); return; }
    if (!pr.parts.some((p) => sel.has(p.id))) return;
    commit({ ...pr, parts: pr.parts.map((p) => (sel.has(p.id) ? { ...p, rot: rotOf(p.rot + dir) } : p)) });
  }
  function flipSel() {
    if (!sch) return;
    if (tool.k === 'place') { setTool({ ...tool, flip: !tool.flip }); return; }
    if (!pr.parts.some((p) => sel.has(p.id))) return;
    commit({ ...pr, parts: pr.parts.map((p) => (sel.has(p.id) ? { ...p, flip: !p.flip } : p)) });
  }
  function copySel() {
    if (!sel.size) return;
    clip.current = { ...pr, parts: pr.parts.filter((p) => sel.has(p.id)), wires: pr.wires.filter((w) => sel.has(w.id)), probes: [] };
  }
  function paste() {
    const c = clip.current;
    if (!c) return;
    const parts = [...pr.parts], ids = new Set<string>();
    for (const p of c.parts) { const np = newPart(p.type, p.x + 40, p.y + 40, parts); np.rot = p.rot; np.flip = p.flip; np.p = { ...p.p }; if (p.type === 'gnd' || p.type === 'label') np.name = p.name; parts.push(np); ids.add(np.id); }
    const wires = [...pr.wires];
    for (const w of c.wires) { const nw = { id: uid('w'), x1: w.x1 + 40, y1: w.y1 + 40, x2: w.x2 + 40, y2: w.y2 + 40 }; wires.push(nw); ids.add(nw.id); }
    commit({ ...pr, parts, wires });
    clip.current = { ...c, parts: c.parts.map((p) => ({ ...p, x: p.x + 40, y: p.y + 40 })), wires: c.wires.map((w) => ({ ...w, x1: w.x1 + 40, y1: w.y1 + 40, x2: w.x2 + 40, y2: w.y2 + 40 })) };
    setSel(ids);
  }

  useEffect(() => {
    const kd = (e: KeyboardEvent) => {
      if ((e.target as HTMLElement)?.closest('input,textarea,select')) return;
      const k = e.key.toLowerCase(), mod = e.ctrlKey || e.metaKey;
      if (mod && k === 'z') { e.preventDefault(); e.shiftKey ? redo() : undo(); }
      else if (mod && k === 'y') { e.preventDefault(); redo(); }
      else if (mod && k === 'c') { if (sch) copySel(); }
      else if (mod && k === 'v') { e.preventDefault(); if (sch) paste(); }
      else if (mod && k === 'd') { e.preventDefault(); if (sch) { copySel(); paste(); } }
      else if (mod && k === 'a') { e.preventDefault(); setSel(new Set([...pr.parts.map((p) => p.id), ...pr.wires.map((w) => w.id), ...pr.probes.map((p) => p.id)])); }
      else if (mod && k === 's') { e.preventDefault(); saveProject(); }
      else if (mod && k === 'enter' || e.key === 'F5') { e.preventDefault(); run(); }
      else if (mod) return;
      else if (k === 'delete' || k === 'backspace') { e.preventDefault(); deleteSel(); }
      else if (k === 'r') rotateSel(e.shiftKey ? -1 : 1);
      else if (!sch) { if (k === 'escape') setSel(new Set()); else if (k === '0') setFitSeq((x) => x + 1); }
      else if (k === 'f') flipSel();
      else if (k === 'w') setTool({ k: 'wire' });
      else if (k === 'p') setTool({ k: 'probe' });
      else if (k === 'v' || k === 'escape') { setTool({ k: 'select' }); if (k === 'escape') { setSel(new Set()); setHl(null); } }
      else if (k === '0') setFitSeq((x) => x + 1);
    };
    addEventListener('keydown', kd);
    return () => removeEventListener('keydown', kd);
  });

  function saveProject() {
    saveBlob(new Blob([JSON.stringify(pr, null, 1)], { type: 'application/json' }), `${pr.name || 'Schaltung'}.openlab.json`).then(setMsg);
  }
  function exportSpice() {
    const { text, warnings } = toSpice(conn.netlist, analysisOf(pr.an));
    saveBlob(new Blob([text], { type: 'text/plain' }), `${pr.name || 'Schaltung'}.cir`).then((m) => setMsg(warnings.length ? `${m} · Hinweise: ${warnings.join(' ')}` : m));
  }
  async function openFile(f?: File) {
    if (!f) return;
    try {
      const txt = await f.text();
      if (/\.json$/i.test(f.name)) {
        const x = JSON.parse(txt);
        if (!validProject(x)) throw new Error('keine OpenLab-Schaltung');
        commit({ ...x, probes: x.probes ?? [] }); setExpId(null); setInspTab('props'); setSel(new Set()); setFitSeq((n) => n + 1);
        setMsg(`${f.name} geöffnet`);
      } else {
        const r = fromSpice(txt);
        if (r.errors.length) throw new Error(r.errors.join(' '));
        const { pr: np, warnings } = netlistToProject(r.netlist, r.analysis, f.name.replace(/\.[^.]+$/, ''));
        commit(np); setExpId(null); setInspTab('props'); setSel(new Set()); setFitSeq((n) => n + 1);
        const w = [...r.warnings, ...warnings];
        setMsg(`SPICE-Netzliste ${f.name} übernommen (Bauteile mit Netzlabels verbunden)${w.length ? ' · ' + w.join(' ') : ''}`);
      }
    } catch (e: any) { setMsg(`${f.name}: ${String(e?.message || e)}`); }
  }

  function pickDiag(d: Diagnostic) {
    const parts = new Set<string>(), nets = new Set<string>();
    for (const el of d.elements || []) {
      const own = conn.elOwner.get(el);
      if (own) parts.add(own.part);
      const p = pr.parts.find((q) => q.name === el || el.startsWith(q.name + '.'));
      if (p) parts.add(p.id);
    }
    for (const n of d.nodes || []) { if (n.includes(':')) { const p = pr.parts.find((q) => q.name === n.split(':')[0]); if (p) parts.add(p.id); } else nets.add(n); }
    setHl({ parts, nets });
    setSel(parts);
  }
  useEffect(() => { if (!hl) return; const t = setTimeout(() => setHl(null), 8000); return () => clearTimeout(t); }, [hl]);

  const allDiags: Diagnostic[] = useMemo(() => {
    const base = sim ? sim.res.diags : conn.diags;
    return sim && !sim.res.ok && !base.some((d) => d.level === 'error') ? [{ level: 'error', code: sim.res.code, text: sim.res.error }, ...base] : base;
  }, [sim, conn]);
  const nErr = allDiags.filter((d) => d.level === 'error').length, nWarn = allDiags.filter((d) => d.level === 'warning').length;
  const status = running ? { c: '', t: 'rechnet …' }
    : !sim ? { c: '', t: 'bereit' }
    : !sim.res.ok ? { c: 'bad', t: `Fehler: ${sim.res.error}` }
    : { c: nWarn ? 'warn' : 'ok', t: `${sim.res.kind === 'op' ? 'Arbeitspunkt' : sim.res.kind === 'tran' ? 'Transient' : 'AC'} berechnet · ${fmtNum(sim.ms, 3)} ms${nWarn ? ` · ${nWarn} Warnung${nWarn > 1 ? 'en' : ''}` : ''}${stale && !auto ? ' · veraltet' : ''}` };

  function startDockResize(e: React.PointerEvent) {
    const y0 = e.clientY, h0 = dockH;
    const mv = (ev: PointerEvent) => setDockH(Math.max(140, Math.min(innerHeight * 0.65, h0 - (ev.clientY - y0))));
    const up = () => { removeEventListener('pointermove', mv); removeEventListener('pointerup', up); };
    addEventListener('pointermove', mv); addEventListener('pointerup', up);
  }

  const pick = (which: 'plus' | 'minus') => { setTool({ k: 'pick', which }); };
  const onPick = (which: 'plus' | 'minus', net: string, x: number, y: number) => setMeter((m) => ({ ...m, [which]: { net, x, y } }));
  useEffect(() => {
    const fix = (l?: { net: string; x: number; y: number }) => { if (!l) return l; const n = conn.netOf.get(key(l.x, l.y)) ?? (l.net === '0' && conn.netPoints.has('0') ? '0' : undefined); return n === undefined ? undefined : { ...l, net: n }; };
    setMeter((m) => {
      const plus = fix(m.plus), minus = m.minus?.net === '0' ? (conn.netPoints.has('0') ? m.minus : undefined) : fix(m.minus);
      return plus?.net === m.plus?.net && minus?.net === m.minus?.net ? m : { ...m, plus, minus };
    });
  }, [conn]);

  const TABS: [DockTab, string][] = [['scope', 'Oszilloskop'], ['bode', 'Bode-Plotter'], ['fft', 'Spektrum'], ['dmm', 'Multimeter'], ['power', 'Leistung'], ['results', 'Ergebnisse'], ['diag', `Diagnose${nErr ? ` (${nErr})` : nWarn ? ` (${nWarn})` : ''}`]];
  const h = hist.current;
  const views = <div className="seg">{([['sch', 'Schaltplan'], ['bb', 'Steckbrett'], ['3d', '3D']] as const).map(([k, l]) => <button key={k} className={pane === k ? 'on' : ''} onClick={() => { setPane(k); setTool({ k: 'select' }); }}>{l}</button>)}</div>;

  return (
    <div className="lab">
      <div className="card lab-bar">
        <button className={'btn sm' + (lib ? '' : ' ghost')} onClick={() => setLib(!lib)} title="Bibliothek ein/aus">Bibliothek</button>
        <span className="sep" />
        <button className="btn sm ghost" onClick={() => { commit(emptyProject()); setExpId(null); setInspTab('props'); setSel(new Set()); setFitSeq((x) => x + 1); setMsg('Neue Schaltung. Rückgängig holt die vorherige zurück.'); }}>Neu</button>
        <button className="btn sm ghost" onClick={() => fileRef.current?.click()} title="OpenLab-Datei (.json) oder SPICE-Netzliste (.cir, .net, .sp)">Öffnen</button>
        <input ref={fileRef} type="file" hidden accept=".json,.cir,.net,.sp,.spi,.txt" onChange={(e) => { openFile(e.target.files?.[0]); e.target.value = ''; }} />
        <button className="btn sm ghost" onClick={saveProject} title="Speichern (Strg+S)">Speichern</button>
        <button className="btn sm ghost" onClick={exportSpice} title="SPICE-Netzliste für ngspice/LTspice">SPICE</button>
        <span className="sep" />
        <button className="btn sm ghost" onClick={undo} disabled={!h.past.length} title="Rückgängig (Strg+Z)">↶</button>
        <button className="btn sm ghost" onClick={redo} disabled={!h.future.length} title="Wiederholen (Strg+Y)">↷</button>
        <span className="sep" />
        <div className="seg">
          <button className={tool.k === 'select' ? 'on' : ''} onClick={() => setTool({ k: 'select' })} title="Auswählen und verschieben (V)">Auswahl</button>
          <button className={tool.k === 'wire' ? 'on' : ''} disabled={!sch} onClick={() => setTool({ k: 'wire' })} title="Leitung zeichnen (W)">Leitung</button>
          <button className={tool.k === 'probe' ? 'on' : ''} disabled={!sch} onClick={() => setTool({ k: 'probe' })} title="Tastkopf für Oszilloskop setzen (P)">Tastkopf</button>
        </div>
        <button className="btn sm ghost" onClick={() => rotateSel()} title="Drehen (R)">⟳</button>
        <button className="btn sm ghost" onClick={flipSel} disabled={!sch} title="Spiegeln (F)">⇋</button>
        <button className="btn sm ghost" onClick={deleteSel} disabled={!sel.size} title={sch ? 'Löschen (Entf)' : 'Vom Steckbrett abziehen (Entf)'}>✕</button>
        <span className="sep" />
        <div className="seg">
          {([['op', 'Arbeitspunkt'], ['tran', 'Transient'], ['ac', 'AC']] as const).map(([m, l]) => <button key={m} className={pr.an.mode === m ? 'on' : ''} onClick={() => setMode(m)}>{l}</button>)}
        </div>
        {running ? <button className="btn sm" onClick={cancel}>Abbrechen</button> : <button className="btn sm pri" onClick={run} title="Simulieren (F5)">Simulieren</button>}
        <label className="chk" style={{ fontSize: 13 }} title="Bei jeder Änderung neu rechnen"><input type="checkbox" checked={auto} onChange={(e) => setAuto(e.target.checked)} />Auto</label>
        <span className="sp" />
        <span className={'lab-status ' + status.c} title={msg || status.t} onClick={() => { setDock('diag'); setDockOpen(true); }} style={{ cursor: 'pointer' }}>{msg && !running ? msg : status.t}</span>
      </div>

      <div className={'lab-main' + (lib ? '' : ' nolib')}>
        <Library tab={libTab} setTab={setLibTab} tool={tool} setTool={setTool} exp={expId} loadExp={loadExp} />
        <div className="lab-center">
          {sch ? <Canvas pr={pr} conn={conn} sim={sim} geomOk={geomOk} tIdx={tIdx} setTIdx={setTIdx} sel={sel} setSel={(s) => { setSel(s); setMsg(''); if (s.size) setInspTab('props'); }} tool={tool} setTool={setTool}
            commit={commit} showV={showV} showI={showI} setShowV={setShowV} setShowI={setShowI} hl={hl} running={running} onPick={onPick} fitSeq={fitSeq} views={views} meter={dock === 'dmm' && dockOpen ? { plus: meter.plus && [meter.plus.x, meter.plus.y], minus: meter.minus && [meter.minus.x, meter.minus.y] } : {}} />
          : pane === 'bb' ? <BreadboardView pr={pr} conn={conn} sim={sim} live={geomOk && !!sim?.res.ok} tIdx={tIdx} setTIdx={setTIdx} sel={sel} setSel={(s) => { setSel(s); setMsg(''); if (s.size) setInspTab('props'); }}
            commit={commit} check={check!} fitSeq={fitSeq} views={views} onAuto={() => { commit({ ...pr, bb: autoLayout(pr, conn) }); setSel(new Set()); setMsg('Automatisch gesteckt. Rückgängig stellt die vorherige Anordnung wieder her.'); }} />
          : <Suspense fallback={<div className="lab-canvas" />}><Board3D pr={pr} sim={sim} live={geomOk && !!sim?.res.ok && !!check?.ok} tIdx={tIdx} fitSeq={fitSeq} views={views} check={check!} /></Suspense>}
          <div className={'card lab-dock' + (dockOpen ? '' : ' closed')} style={{ ['--dock-h' as string]: `${dockH}px` }}>
            {dockOpen && <div className="lab-resize" onPointerDown={startDockResize} title="Höhe ändern" />}
            <div className="lab-tabs">
              {TABS.map(([k, l]) => <button key={k} className={dock === k && dockOpen ? 'on' : ''} onClick={() => { setDock(k); setDockOpen(true); }}>{l}</button>)}
              <span className="grow" />
              <button onClick={() => setDockOpen(!dockOpen)} title={dockOpen ? 'Messgeräte einklappen' : 'Messgeräte ausklappen'}>{dockOpen ? '▾' : '▴'}</button>
            </div>
            {dockOpen && <div className="lab-dock-body">
              {dock === 'scope' && <Scope sim={sim} pr={pr} cfg={scope} setCfg={setScope} onMode={() => setMode('tran')} tIdx={tIdx} setTIdx={setTIdx} />}
              {dock === 'bode' && <Bode sim={sim} pr={pr} onMode={() => setMode('ac')} fi={fi} setFi={setFi} />}
              {dock === 'fft' && <Spectrum sim={sim} pr={pr} onMode={() => setMode('tran')} />}
              {dock === 'dmm' && <Meter sim={sim} pr={pr} cfg={meter} setCfg={setMeter} pick={pick} tIdx={tIdx} avg={avg} setAvg={setAvg} fi={fi} />}
              {dock === 'power' && <Power sim={sim} tIdx={tIdx} avg={avg} setAvg={setAvg} fi={fi} />}
              {dock === 'results' && <Results sim={sim} tIdx={tIdx} fi={fi} name={pr.name} />}
              {dock === 'diag' && <Diagnostics diags={allDiags} sim={sim} onPick={pickDiag} />}
            </div>}
          </div>
        </div>
        <Inspector pr={pr} conn={conn} sim={sim} sel={sel} commit={commit} tIdx={tIdx} fi={fi} exp={exp} tab={exp ? inspTab : 'props'} setTab={setInspTab} stale={stale}
          onRotate={() => rotateSel()} onFlip={flipSel} onDelete={deleteSel} />
      </div>
    </div>
  );
}


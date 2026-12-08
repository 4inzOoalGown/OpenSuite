import { useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { PART } from './parts.ts';
import { LEDS } from './engine/models.ts';
import type { Conn, Part, Project } from './model.ts';
import { uid } from './model.ts';
import { defaultSpan, elkoR, moduleWidth, emptyBoard, holeName, isElko, isHole, isPhysical, kindOf, netTitle, physLeads, resistorBands, RAILS, ROWS, type BBCheck, type BBPart, type Breadboard, type Jumper } from './breadboard.ts';
import { isTran, nodeV, partOp, partState, type Sim } from './readings.ts';
import { fmtSI } from './units.ts';
import { TimeBar, setP } from './Canvas.tsx';

export const P = 20;
type Mode = { k: 'select' } | { k: 'jumper' } | { k: 'place'; id: string };
type Drag =
  | { k: 'pan'; sx: number; sy: number; tx: number; ty: number }
  | { k: 'part'; id: string; gx: number; gy: number; dx: number; dy: number; moved: boolean }
  | { k: 'lead'; id: string; which: 0 | 1; x: number; y: number }
  | { k: 'jend'; id: string; end: 1 | 2; x: number; y: number }
  | { k: 'jumper'; x1: number; y1: number; x2: number; y2: number };

const JCOL = ['#2a9d4b', '#2f6fd6', '#e8b100', '#e86a17', '#8e44ad', '#16a2a2'];

export function placeDefault(p: Part, x: number, y: number): BBPart {
  const k = kindOf(p.type);
  if (k === 'axial') return { x, y, x2: x + defaultSpan(p), y2: y };
  if (k === 'module') return { x, y };
  return { x, y, rot: 0 };
}

export function rotated(p: Part, bp: BBPart): BBPart {
  const k = kindOf(p.type);
  if (k === 'module') return bp;
  if (k === 'axial') { const [x2, y2] = [bp.x2 ?? bp.x + defaultSpan(p), bp.y2 ?? bp.y]; const dx = x2 - bp.x, dy = y2 - bp.y; return { x: bp.x, y: bp.y, x2: bp.x - dy, y2: bp.y + dx }; }
  return { ...bp, rot: (((bp.rot ?? 0) + 1) & 3) as 0 | 1 | 2 | 3 };
}

export function moved(bp: BBPart, dx: number, dy: number): BBPart {
  return { ...bp, x: bp.x + dx, y: bp.y + dy, ...(bp.x2 !== undefined ? { x2: bp.x2 + dx, y2: (bp.y2 ?? bp.y) + dy } : {}) };
}

export const ledColor = (p: Part) => LEDS[String(p.p.model)]?.color ?? '#ff3b30';

interface Props {
  pr: Project; conn: Conn; sim: Sim | null; live: boolean; tIdx: number; setTIdx: (i: number) => void;
  sel: Set<string>; setSel: (s: Set<string>) => void; commit: (p: Project, tag?: string) => void;
  check: BBCheck; fitSeq: number; views: ReactNode; onAuto: () => void;
}

export default function BreadboardView(props: Props) {
  const { pr, sim, live, tIdx, sel, setSel, commit, check } = props;
  const bb = pr.bb ?? emptyBoard();
  const svgRef = useRef<SVGSVGElement>(null);
  const [view, setView] = useState({ tx: 40, ty: 120, s: 1.4 });
  const [size, setSize] = useState({ w: 800, h: 500 });
  const [mode, setMode] = useState<Mode>({ k: 'select' });
  const [drag, setDrag] = useState<Drag | null>(null);
  const [mouse, setMouse] = useState<{ gx: number; gy: number; sx: number; sy: number } | null>(null);
  const [hoverPart, setHoverPart] = useState<string | null>(null);
  const [focus, setFocus] = useState<number | null>(null);
  const [listOpen, setListOpen] = useState<boolean | null>(null);
  const [space, setSpace] = useState(false);
  const pressed = useRef<string | null>(null);

  useEffect(() => {
    const el = svgRef.current!;
    const ro = new ResizeObserver(() => { const r = el.getBoundingClientRect(); setSize({ w: r.width, h: r.height }); if (!touched.current) requestAnimationFrame(fitRef.current); });
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  const touched = useRef(false), fitRef = useRef(() => {});

  const parts = useMemo(() => pr.parts.filter(isPhysical), [pr.parts]);
  const shown: Breadboard = useMemo(() => {
    if (!drag) return bb;
    if (drag.k === 'part' && (drag.dx || drag.dy)) return { ...bb, parts: { ...bb.parts, [drag.id]: moved(bb.parts[drag.id], drag.dx, drag.dy) } };
    if (drag.k === 'lead') { const bp = bb.parts[drag.id]; return { ...bb, parts: { ...bb.parts, [drag.id]: drag.which === 1 ? { ...bp, x2: drag.x, y2: drag.y } : { ...bp, x: drag.x, y: drag.y, x2: bp.x2 ?? bp.x + 4, y2: bp.y2 ?? bp.y } } } };
    if (drag.k === 'jend') return { ...bb, jumpers: bb.jumpers.map((j) => (j.id === drag.id ? (drag.end === 1 ? { ...j, x1: drag.x, y1: drag.y } : { ...j, x2: drag.x, y2: drag.y }) : j)) };
    return bb;
  }, [bb, drag]);

  function bounds() {
    let y0 = -1.5, x1 = bb.cols + 0.5;
    for (const p of parts) { const bp = bb.parts[p.id]; if (bp && kindOf(p.type) === 'module') { y0 = Math.min(y0, bp.y - 5); x1 = Math.max(x1, bp.x + moduleWidth(PART[p.type].pins.length)); } }
    return { x0: -1.5, y0, x1, y1: ROWS + 0.5 };
  }
  function fit() {
    const r = svgRef.current?.getBoundingClientRect();
    if (!r) return;
    const b = bounds(), m = 24;
    const s = Math.min(4, Math.max(0.3, Math.min((r.width - 2 * m - 40) / ((b.x1 - b.x0) * P), (r.height - 2 * m - 70) / ((b.y1 - b.y0) * P))));
    setView({ s, tx: (r.width - 40 - (b.x1 - b.x0) * P * s) / 2 - b.x0 * P * s, ty: 50 + (r.height - 70 - (b.y1 - b.y0) * P * s) / 2 - b.y0 * P * s });
  }
  fitRef.current = fit;
  useEffect(() => { touched.current = false; requestAnimationFrame(fit); }, [props.fitSeq, bb.cols]);

  useEffect(() => {
    const kd = (e: KeyboardEvent) => {
      if ((e.target as HTMLElement)?.closest('input,textarea,select')) return;
      if (e.code === 'Space') setSpace(true);
      if (e.ctrlKey || e.metaKey || e.altKey) return;
      const k = e.key.toLowerCase();
      if (k === 'w') setMode({ k: 'jumper' });
      else if (k === 'v' || k === 'escape') { setMode({ k: 'select' }); setDrag(null); }
    };
    const ku = (e: KeyboardEvent) => { if (e.code === 'Space') setSpace(false); };
    addEventListener('keydown', kd); addEventListener('keyup', ku);
    return () => { removeEventListener('keydown', kd); removeEventListener('keyup', ku); };
  }, []);

  const setBB = (next: Breadboard, tag?: string) => commit({ ...pr, bb: next }, tag);
  const grid = (e: { clientX: number; clientY: number }) => {
    const r = svgRef.current!.getBoundingClientRect(), sx = e.clientX - r.left, sy = e.clientY - r.top;
    const wx = (sx - view.tx) / view.s, wy = (sy - view.ty) / view.s;
    return { gx: Math.round(wx / P), gy: Math.round(wy / P), fx: wx / P, fy: wy / P, sx, sy };
  };

  function onDown(e: React.PointerEvent<SVGSVGElement>) {
    const g = grid(e), t = e.target as Element;
    (e.currentTarget as Element).setPointerCapture(e.pointerId);
    if (e.button === 1 || e.button === 2 || space) { setDrag({ k: 'pan', sx: e.clientX, sy: e.clientY, tx: view.tx, ty: view.ty }); return; }
    if (e.button !== 0) return;
    if (mode.k === 'place') {
      const p = pr.parts.find((q) => q.id === mode.id);
      if (p) { setBB({ ...bb, parts: { ...bb.parts, [p.id]: placeDefault(p, g.gx, g.gy) } }); setSel(new Set([p.id])); }
      const rest = parts.filter((q) => q.id !== mode.id && !bb.parts[q.id]);
      setMode(rest.length && e.shiftKey ? { k: 'place', id: rest[0].id } : { k: 'select' });
      return;
    }
    const lead = t.closest('[data-lead]'), jend = t.closest('[data-jend]');
    if (lead) { const id = lead.getAttribute('data-id')!, which = +lead.getAttribute('data-lead')! as 0 | 1; setDrag({ k: 'lead', id, which, x: g.gx, y: g.gy }); return; }
    if (jend) { const id = jend.getAttribute('data-id')!, end = +jend.getAttribute('data-jend')! as 1 | 2; setDrag({ k: 'jend', id, end, x: g.gx, y: g.gy }); return; }
    if (mode.k === 'jumper') { setDrag({ k: 'jumper', x1: g.gx, y1: g.gy, x2: g.gx, y2: g.gy }); return; }
    const pe = t.closest('[data-part]'), je = t.closest('[data-jumper]');
    if (pe) {
      const id = pe.getAttribute('data-part')!;
      setSel(e.shiftKey ? new Set([...sel, id]) : new Set([id]));
      const p = pr.parts.find((q) => q.id === id);
      if (p?.type === 'button' && live) { pressed.current = id; commit(setP(pr, id, 'pressed', true), 'press:' + id); }
      setDrag({ k: 'part', id, gx: g.gx, gy: g.gy, dx: 0, dy: 0, moved: false });
      return;
    }
    if (je) { const id = je.getAttribute('data-jumper')!; setSel(new Set([id])); return; }
    setSel(new Set());
    setDrag({ k: 'pan', sx: e.clientX, sy: e.clientY, tx: view.tx, ty: view.ty });
  }
  function onMove(e: React.PointerEvent<SVGSVGElement>) {
    const g = grid(e);
    setMouse({ gx: g.gx, gy: g.gy, sx: g.sx, sy: g.sy });
    if (!drag) return;
    if (drag.k === 'pan') touched.current = true;
    if (drag.k === 'pan') setView({ ...view, tx: drag.tx + e.clientX - drag.sx, ty: drag.ty + e.clientY - drag.sy });
    else if (drag.k === 'part') { const dx = g.gx - drag.gx, dy = g.gy - drag.gy; if (dx !== drag.dx || dy !== drag.dy) setDrag({ ...drag, dx, dy, moved: true }); }
    else if (drag.k === 'lead' || drag.k === 'jend') { if (g.gx !== drag.x || g.gy !== drag.y) setDrag({ ...drag, x: g.gx, y: g.gy }); }
    else if (drag.k === 'jumper') setDrag({ ...drag, x2: g.gx, y2: g.gy });
  }
  function onUp() {
    if (pressed.current) { const id = pressed.current; pressed.current = null; commit(setP(pr, id, 'pressed', false), 'press:' + id); }
    if (!drag) return;
    if (drag.k === 'part') {
      if (drag.moved && (drag.dx || drag.dy)) {
        const ids = sel.has(drag.id) ? [...sel].filter((id) => bb.parts[id]) : [drag.id];
        const np = { ...bb.parts };
        for (const id of ids) np[id] = moved(np[id], drag.dx, drag.dy);
        setBB({ ...bb, parts: np }, 'bbmove:' + ids.join());
      } else if (!drag.moved) {
        const p = pr.parts.find((q) => q.id === drag.id);
        if (p?.type === 'switch') commit(setP(pr, p.id, 'on', !p.p.on), 'toggle:' + p.id);
      }
    } else if (drag.k === 'lead' || drag.k === 'jend') {
      if (shown !== bb) setBB(shown, 'bblead:' + drag.id);
    } else if (drag.k === 'jumper') {
      if (drag.x1 !== drag.x2 || drag.y1 !== drag.y2) {
        const rail = RAILS[drag.y1] ?? RAILS[drag.y2];
        const color = rail === '+' ? '#d63a2f' : rail === '−' ? '#262626' : JCOL[bb.jumpers.length % JCOL.length];
        const j: Jumper = { id: uid('j'), x1: drag.x1, y1: drag.y1, x2: drag.x2, y2: drag.y2, color };
        setBB({ ...bb, jumpers: [...bb.jumpers, j] });
        setSel(new Set([j.id]));
      }
    }
    setDrag(null);
  }
  function onWheel(e: React.WheelEvent<SVGSVGElement>) {
    const r = svgRef.current!.getBoundingClientRect(), sx = e.clientX - r.left, sy = e.clientY - r.top;
    touched.current = true;
    const s = Math.min(8, Math.max(0.2, view.s * Math.exp(-e.deltaY * 0.0015)));
    setView({ s, tx: sx - ((sx - view.tx) / view.s) * s, ty: sy - ((sy - view.ty) / view.s) * s });
  }

  const issueHoles = useMemo(() => {
    const out: { x: number; y: number; level: string }[] = [];
    check.issues.forEach((i, k) => { if (i.level === 'info' || (focus !== null && focus !== k)) return; for (const [x, y] of i.holes || []) out.push({ x, y, level: i.level }); });
    return out;
  }, [check, focus]);
  const issueParts = useMemo(() => new Set(check.issues.filter((i, k) => i.level === 'error' && (focus === null || focus === k)).flatMap((i) => i.parts || [])), [check, focus]);
  const showLive = live && check.ok;
  const tran = sim && isTran(sim.res) ? sim.res : null;

  const elkoWarn = useMemo(() => {
    if (!showLive || !sim) return [] as string[];
    const out: string[] = [];
    for (const p of parts) {
      const bp = bb.parts[p.id];
      if (!bp || !isElko(p)) continue;
      const [a, b] = physLeads(p, bp), na = check.netAt(a.x, a.y), nb = check.netAt(b.x, b.y);
      const r = sim.res;
      let worst = -Infinity;
      if (isTran(r)) { const va = na === '0' ? null : r.nodes[na!], vb = nb === '0' ? null : r.nodes[nb!]; for (let i = 0; i < r.t.length; i++) worst = Math.max(worst, (vb ? vb[i] : 0) - (va ? va[i] : 0)); }
      else { const va = nodeV(sim, na, 0) ?? 0, vb = nodeV(sim, nb, 0) ?? 0; worst = vb - va; }
      if (worst > 0.5) out.push(`${p.name}: Der Minuspol (Streifen) liegt bis zu ${fmtSI(worst, 'V', 3)} über dem Pluspol. Ein echter Elko wäre verpolt; die Simulation rechnet den Kondensator ideal.`);
    }
    return out;
  }, [showLive, sim, parts, bb, check]);

  const hv = useMemo(() => {
    if (!showLive || !sim) return null;
    let worst = 0;
    const nets = new Set<string>();
    for (let x = 0; x < bb.cols; x++) for (const y of [0, 1, 3, 9, 15, 16]) { const n = check.netAt(x, y); if (n && n !== '0') nets.add(n); }
    const r = sim.res;
    for (const n of nets) {
      if (isTran(r)) { const v = r.nodes[n]; if (v) for (let i = 0; i < v.length; i++) worst = Math.max(worst, Math.abs(v[i])); }
      else worst = Math.max(worst, Math.abs(nodeV(sim, n, 0) ?? 0));
    }
    return worst > 60 ? `Auf dem Steckbrett treten bis zu ${fmtSI(worst, 'V', 3)} gegen Masse auf. Steckbretter sind für Kleinspannung gedacht; höhere Spannungen gehören nicht auf ein Steckbrett.` : null;
  }, [showLive, sim, bb, check]);
  const hole = mouse && isHole(bb.cols, mouse.gx, mouse.gy) ? mouse : null;
  const tip = (() => {
    if (!mouse || drag) return null;
    if (hoverPart) {
      const p = pr.parts.find((q) => q.id === hoverPart);
      if (!p) return null;
      const d = PART[p.type], lines: [string, string][] = [];
      if (d.value) lines.push(['Wert', d.value(p.p)]);
      if (showLive && sim) {
        const o = partOp(sim, p, tIdx);
        if (o && o.v.length === 2) { lines.push(['U', fmtSI(o.v[0] - o.v[1], 'V')]); lines.push(['I', fmtSI(o.i[0], 'A')]); if (Math.abs(o.p) > 0) lines.push(['P', fmtSI(o.p, 'W')]); }
        else if (o) d.pins.forEach((pin, i) => lines.push([`U(${pin.id})`, fmtSI(o.v[i], 'V')]));
      }
      if (p.type === 'switch') lines.push(['Klick', 'umschalten']);
      if (p.type === 'button') lines.push(['Maustaste', 'gedrückt halten']);
      return { title: `${p.name} · ${d.name}`, lines };
    }
    if (!hole) return null;
    const net = check.netAt(hole.gx, hole.gy), lines: [string, string][] = [];
    if (net !== undefined) lines.push(['Netz', netTitle(net)]);
    if (showLive && sim && net !== undefined) { const v = nodeV(sim, net, tIdx); if (v !== undefined) lines.push(['U gegen Masse', fmtSI(v, 'V')]); }
    return { title: holeName(hole.gx, hole.gy), lines };
  })();

  const unplaced = parts.filter((p) => !bb.parts[p.id]);
  const errors = check.issues.filter((i) => i.level === 'error').length;
  const ghost = mode.k === 'place' && mouse ? pr.parts.find((q) => q.id === mode.id) : null;
  const hstrip = hole ? stripCells(bb.cols, hole.gx, hole.gy) : null;
  const extra = [...elkoWarn, ...(hv ? [hv] : [])];
  const open = listOpen ?? (!check.ok || extra.length > 0 || check.issues.some((i) => i.level === 'warning'));
  const nWarn = check.issues.filter((i) => i.level === 'warning').length + extra.length;
  const allIssues = [...check.issues, ...extra.map((t) => ({ level: 'warning' as const, text: t }))];

  return (
    <div className="lab-canvas bb-view">
      <svg ref={svgRef} className="bb" style={{ cursor: space || drag?.k === 'pan' ? 'grabbing' : mode.k === 'select' ? 'default' : 'crosshair' }}
        onPointerDown={onDown} onPointerMove={onMove} onPointerUp={onUp} onPointerLeave={() => { setMouse(null); setHoverPart(null); }} onWheel={onWheel} onContextMenu={(e) => e.preventDefault()}>
        <defs>
          <radialGradient id="bb-glow"><stop offset="0" stopColor="#fff" stopOpacity="0.95" /><stop offset="0.35" stopColor="currentColor" stopOpacity="0.7" /><stop offset="1" stopColor="currentColor" stopOpacity="0" /></radialGradient>
          <linearGradient id="bb-body" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stopColor="#fff" stopOpacity="0.35" /><stop offset="0.5" stopColor="#fff" stopOpacity="0" /><stop offset="1" stopColor="#000" stopOpacity="0.25" /></linearGradient>
        </defs>
        <g transform={`translate(${view.tx} ${view.ty}) scale(${view.s})`}>
          <Board cols={bb.cols} />
          {hstrip && <rect className="bb-strip" x={hstrip[0] * P - P * 0.42} y={hstrip[1] * P - P * 0.42} width={(hstrip[2] - hstrip[0]) * P + P * 0.84} height={(hstrip[3] - hstrip[1]) * P + P * 0.84} rx={P * 0.3} />}
          {shown.jumpers.filter((j) => onBoard(j)).map((j) => <JumperG key={j.id} j={j} sel={sel.has(j.id)} />)}
          {parts.map((p) => { const bp = shown.parts[p.id]; return bp ? <PartG key={p.id} p={p} bp={bp} sel={sel.has(p.id)} bad={issueParts.has(p.id)} st={showLive ? partState(sim, p, tIdx) : {}} onHover={setHoverPart} /> : null; })}
          {parts.map((p) => { const bp = shown.parts[p.id]; return bp && kindOf(p.type) === 'axial' ? <NameTag key={p.id} p={p} bp={bp} /> : null; })}
          {shown.jumpers.filter((j) => !onBoard(j)).map((j) => <JumperG key={j.id} j={j} sel={sel.has(j.id)} cable />)}
          {parts.map((p) => { const bp = shown.parts[p.id]; if (!bp || !sel.has(p.id) || kindOf(p.type) !== 'axial' || sel.size !== 1) return null; return physLeads(p, bp).map((l, i) => <circle key={i} className="bb-handle" data-lead={i} data-id={p.id} cx={l.x * P} cy={l.y * P} r={P * 0.3} />); })}
          {shown.jumpers.filter((j) => sel.has(j.id)).map((j) => [1, 2].map((e) => <circle key={j.id + e} className="bb-handle" data-jend={e} data-id={j.id} cx={(e === 1 ? j.x1 : j.x2) * P} cy={(e === 1 ? j.y1 : j.y2) * P} r={P * 0.3} />))}
          {issueHoles.map((h, i) => <circle key={i} className={'bb-issue ' + h.level} cx={h.x * P} cy={h.y * P} r={P * 0.46} />)}
          {drag?.k === 'jumper' && <JumperG j={{ id: 'draft', ...drag, color: '#888' }} sel={false} />}
          {ghost && mouse && <g className="bb-ghost"><PartG p={ghost} bp={placeDefault(ghost, mouse.gx, mouse.gy)} sel={false} bad={false} st={{}} /></g>}
        </g>
      </svg>
      <div className="lab-overlay">
        {props.views}
        <div className="seg">
          <button className={mode.k === 'select' ? 'on' : ''} onClick={() => setMode({ k: 'select' })} title="Auswählen, verschieben, Schalter bedienen (V)">Auswahl</button>
          <button className={mode.k === 'jumper' ? 'on' : ''} onClick={() => setMode({ k: 'jumper' })} title="Drahtbrücke von Loch zu Loch ziehen (W)">Drahtbrücke</button>
        </div>
        <button className="btn sm" onClick={props.onAuto} title="Alle Bauteile neu stecken. Ersetzt die aktuelle Anordnung (Rückgängig möglich).">Automatisch stecken</button>
        <button className="btn sm" onClick={() => { setBB({ ...bb, parts: {}, jumpers: [] }); setSel(new Set()); }} title="Alle Bauteile und Brücken abziehen">Leeren</button>
      </div>
      <div className={'card bb-check ' + (check.ok && !nWarn ? 'is-ok' : errors ? 'is-bad' : 'is-warn')}>
        <button className="bb-check-h" onClick={() => setListOpen(!open)}>
          <span>{check.ok ? '✓ Steckbrett entspricht dem Schaltplan' : errors ? `${errors} Fehler auf dem Steckbrett` : 'Steckbrett unvollständig'}{check.ok && nWarn ? ` · ${nWarn} Warnung${nWarn > 1 ? 'en' : ''}` : ''}</span>
          <span>{open ? '▴' : '▾'}</span>
        </button>
        {open && <div className="bb-check-b">
          {!allIssues.length && <div className="muted">Alle Verbindungen stimmen. Messwerte im Steckbrett stammen aus der Simulation des Schaltplans.</div>}
          {allIssues.map((i, k) => <div key={k} className={'bb-li ' + i.level + (focus === k ? ' on' : '')} onMouseEnter={() => setFocus(k < check.issues.length ? k : null)} onMouseLeave={() => setFocus(null)}
            onClick={() => { if ('parts' in i && i.parts?.length) setSel(new Set(i.parts)); }}>{i.text}</div>)}
          {!check.ok && live && <div className="muted small">Leuchten und Messwerte erscheinen erst, wenn das Steckbrett dem Schaltplan entspricht.</div>}
        </div>}
      </div>
      {unplaced.length > 0 && <div className="card bb-tray">
        <span className="muted">Nicht gesteckt:</span>
        {unplaced.map((p) => <button key={p.id} className={'btn sm' + (mode.k === 'place' && mode.id === p.id ? ' pri' : ' ghost')} onClick={() => setMode({ k: 'place', id: p.id })} title={`${PART[p.type].name}: anklicken, dann ins Steckbrett klicken`}>{p.name}</button>)}
      </div>}
      {mode.k !== 'select' && <div className="hint">{mode.k === 'jumper' ? 'Drahtbrücke: von Loch zu Loch ziehen · Esc beendet' : 'Ins Steckbrett klicken zum Stecken (Anschluss 1 / linkes Beinchen) · Esc bricht ab'}</div>}
      {tip && mouse && <div className="tip" style={{ left: Math.min(mouse.sx + 16, size.w - 220), top: mouse.sy + 16 }}><b>{tip.title}</b>{tip.lines.map(([k, v]) => <div key={k}>{k}: <span>{v}</span></div>)}</div>}
      {tran && <TimeBar tran={tran} tIdx={tIdx} setTIdx={props.setTIdx} />}
      <div className="zoom">
        <button className="btn sm" title="Vergrössern" onClick={() => setView({ s: Math.min(8, view.s * 1.25), tx: size.w / 2 - (size.w / 2 - view.tx) * 1.25, ty: size.h / 2 - (size.h / 2 - view.ty) * 1.25 })}>+</button>
        <button className="btn sm" title="Verkleinern" onClick={() => setView({ s: Math.max(0.2, view.s / 1.25), tx: size.w / 2 - (size.w / 2 - view.tx) / 1.25, ty: size.h / 2 - (size.h / 2 - view.ty) / 1.25 })}>−</button>
        <button className="btn sm" title="Ganzes Steckbrett zeigen (Taste 0)" onClick={fit}>⤢</button>
      </div>
    </div>
  );

  function onBoard(j: Jumper) { return isHole(bb.cols, j.x1, j.y1) && isHole(bb.cols, j.x2, j.y2); }
}

function stripCells(cols: number, x: number, y: number): [number, number, number, number] | null {
  if (y in RAILS) return [0, y, cols - 1, y];
  if (y >= 3 && y <= 7) return [x, 3, x, 7];
  if (y >= 9 && y <= 13) return [x, 9, x, 13];
  return null;
}

function Board({ cols }: { cols: number }) {
  const holes = useMemo(() => {
    let d = '';
    const h = P * 0.36;
    for (let x = 0; x < cols; x++) for (let y = 0; y < ROWS; y++) if (isHole(cols, x, y)) d += `M${x * P - h / 2} ${y * P - h / 2}h${h}v${h}h${-h}z`;
    return d;
  }, [cols]);
  const W = (cols + 1) * P;
  return <g className="bb-board" pointerEvents="none">
    <rect x={-P} y={-P} width={W} height={(ROWS + 1) * P} rx={P * 0.5} className="bb-plate" />
    <rect x={-P * 0.6} y={8 * P - P * 0.32} width={W - P * 0.8} height={P * 0.64} className="bb-groove" />
    {[[0, '#2f6fd6'], [1, '#d63a2f'], [15, '#d63a2f'], [16, '#2f6fd6']].map(([y, c]) => <line key={y} x1={-P * 0.2} x2={(cols - 0.8) * P} y1={(Number(y) + (Number(y) % 15 === 0 ? -0.5 : 0.5)) * P} y2={(Number(y) + (Number(y) % 15 === 0 ? -0.5 : 0.5)) * P} stroke={String(c)} strokeWidth={P * 0.08} />)}
    {[[0, '−'], [1, '+'], [15, '+'], [16, '−']].map(([y, s]) => <text key={'l' + y} x={-P * 0.6} y={Number(y) * P} className="bb-lbl" fill={s === '+' ? '#d63a2f' : '#2f6fd6'}>{s}</text>)}
    {'abcde'.split('').map((c, i) => <text key={c} x={-P * 0.6} y={(3 + i) * P} className="bb-lbl">{c}</text>)}
    {'fghij'.split('').map((c, i) => <text key={c} x={-P * 0.6} y={(9 + i) * P} className="bb-lbl">{c}</text>)}
    {Array.from({ length: cols }, (_, x) => (x === 0 || (x + 1) % 5 === 0 ? <text key={'n' + x} x={x * P} y={2 * P} className="bb-lbl">{x + 1}</text> : null))}
    {Array.from({ length: cols }, (_, x) => (x === 0 || (x + 1) % 5 === 0 ? <text key={'m' + x} x={x * P} y={14 * P} className="bb-lbl">{x + 1}</text> : null))}
    <path d={holes} className="bb-hole" />
  </g>;
}

function NameTag({ p, bp }: { p: Part; bp: BBPart }) {
  const L = physLeads(p, bp);
  const ax = L[0].x * P, ay = L[0].y * P, bx = L[1].x * P, by = L[1].y * P;
  const vert = Math.abs(by - ay) > Math.abs(bx - ax);
  const off = isElko(p) ? elkoR(p) * P + P * 0.35 : P * 0.85;
  return <text x={(ax + bx) / 2 + (vert ? off : 0)} y={(ay + by) / 2 - (vert ? 0 : off)} className={'bb-name' + (vert ? ' start' : '')}>{p.name}</text>;
}

function JumperG({ j, sel, cable }: { j: Jumper; sel: boolean; cable?: boolean }) {
  const ax = j.x1 * P, ay = j.y1 * P, bx = j.x2 * P, by = j.y2 * P, len = Math.hypot(bx - ax, by - ay) || 1;
  const bend = cable ? Math.min(len * 0.25, P * 2) : Math.min(len * 0.12, P * 0.8);
  const nx = -(by - ay) / len, ny = (bx - ax) / len;
  const d = `M${ax} ${ay}Q${(ax + bx) / 2 + nx * bend} ${(ay + by) / 2 + ny * bend} ${bx} ${by}`;
  return <g data-jumper={j.id} className={'bb-jumper' + (sel ? ' sel' : '')}>
    <path d={d} className="hit" />
    <path d={d} className="shadow" strokeWidth={P * (cable ? 0.42 : 0.34)} />
    <path d={d} stroke={j.color} strokeWidth={P * (cable ? 0.34 : 0.26)} className="wire" />
    {[[ax, ay], [bx, by]].map(([x, y], i) => <circle key={i} cx={x} cy={y} r={P * (cable ? 0.2 : 0.14)} className="end" />)}
  </g>;
}

type St = ReturnType<typeof partState>;

function PartG({ p, bp, sel, bad, st, onHover }: { p: Part; bp: BBPart; sel: boolean; bad: boolean; st: St; onHover?: (id: string | null) => void }) {
  const k = kindOf(p.type), L = physLeads(p, bp);
  const cls = 'bb-part' + (sel ? ' sel' : '') + (bad ? ' bad' : '');
  const ev = { 'data-part': p.id, className: cls, onPointerEnter: () => onHover?.(p.id), onPointerLeave: () => onHover?.(null) };
  if (k === 'module') return <g {...ev}><Module p={p} bp={bp} st={st} /></g>;
  if (k === 'axial') return <g {...ev}><Axial p={p} a={[L[0].x * P, L[0].y * P]} b={[L[1].x * P, L[1].y * P]} st={st} /></g>;
  const cx = L.reduce((s, l) => s + l.x, 0) / L.length * P, cy = L.reduce((s, l) => s + l.y, 0) / L.length * P;
  const rot = (bp.rot ?? 0) * 90;
  const legs = L.map((l, i) => <circle key={i} cx={l.x * P} cy={l.y * P} r={P * 0.13} className="leg-dot" />);
  if (k === 'to92') return <g {...ev}>{legs}<g transform={`translate(${cx} ${cy}) rotate(${rot})`}>
    <path d={`M${-P * 1.25} ${P * 0.25}A${P * 1.3} ${P * 1.3} 0 0 1 ${P * 1.25} ${P * 0.25}Z`} className="body black" />
    <path d={`M${-P * 1.25} ${P * 0.25}A${P * 1.3} ${P * 1.3} 0 0 1 ${P * 1.25} ${P * 0.25}Z`} fill="url(#bb-body)" />
    <text y={-P * 0.35} className="bb-txt light">{p.name}</text>
    {L.map((l, i) => <text key={i} x={(i - 1) * P} y={P * 0.72} className="bb-txt tiny">{l.label}</text>)}
  </g></g>;
  if (k === 'to220') return <g {...ev}>{legs}<g transform={`translate(${cx} ${cy}) rotate(${rot})`}>
    <rect x={-P * 2} y={-P * 2.05} width={P * 4} height={P * 0.55} rx={P * 0.08} className="body metal" />
    <rect x={-P * 2} y={-P * 1.55} width={P * 4} height={P * 1.6} rx={P * 0.1} className="body black" />
    <rect x={-P * 2} y={-P * 1.55} width={P * 4} height={P * 1.6} rx={P * 0.1} fill="url(#bb-body)" />
    <text y={-P * 0.75} className="bb-txt light">{String(p.p.model || p.name)}</text>
    {L.map((l, i) => <text key={i} x={(i - 1) * P} y={P * 0.62} className="bb-txt tiny">{l.label}</text>)}
  </g></g>;
  if (k === 'pot') {
    const pos = Number(p.p.pos ?? 50) / 100, ang = -135 + 270 * pos;
    return <g {...ev}>{legs}<g transform={`translate(${cx} ${cy}) rotate(${rot})`}>
      <rect x={-P * 1.6} y={-P * 2.6} width={P * 3.2} height={P * 2.4} rx={P * 0.2} className="body blue" />
      <g transform={`translate(0 ${-P * 1.4}) rotate(${ang})`}><circle r={P * 0.85} className="body knob" /><line y1={0} y2={-P * 0.8} className="knob-mark" /></g>
      <text y={P * 0.75} className="bb-txt tiny">{p.name}</text>
    </g></g>;
  }
  if (k === 'dip8') {
    const pin1 = L[0], pin8 = L[7];
    const mx = (pin1.x + L[3].x) / 2 * P, my = (pin1.y + pin8.y) / 2 * P;
    const w = 4 * P, h = P * 1.5;
    return <g {...ev}>
      {L.map((l, i) => { const dx = (my - l.y * P), along = Math.sign(dx) * P * 0.5; return <rect key={i} x={l.x * P - P * 0.16} y={Math.min(l.y * P, l.y * P + along)} width={P * 0.32} height={Math.abs(along)} className="pinleg" />; })}
      <g transform={`translate(${mx} ${my}) rotate(${rot})`}>
        <rect x={-w / 2} y={-h / 2} width={w} height={h} rx={P * 0.1} className="body black" />
        <path d={`M${-w / 2} ${-P * 0.3}A${P * 0.3} ${P * 0.3} 0 0 1 ${-w / 2} ${P * 0.3}`} className="notch" />
        <circle cx={-w / 2 + P * 0.45} cy={h / 2 - P * 0.35} r={P * 0.14} className="notch" />
        <text className="bb-txt light">{p.name}</text>
      </g>
      {legs}
    </g>;
  }
  return null;
}

function Axial({ p, a, b, st }: { p: Part; a: [number, number]; b: [number, number]; st: St }) {
  const [ax, ay] = a, [bx, by] = b;
  const len = Math.hypot(bx - ax, by - ay), ang = Math.atan2(by - ay, bx - ax) * 180 / Math.PI;
  const mx = (ax + bx) / 2, my = (ay + by) / 2;
  const leads = <><line x1={ax} y1={ay} x2={bx} y2={by} className="lead" /><circle cx={ax} cy={ay} r={P * 0.13} className="leg-dot" /><circle cx={bx} cy={by} r={P * 0.13} className="leg-dot" /></>;
  const t = p.type;
  const body = (Lb: number, th: number, fill: string, extra?: ReactNode) => {
    const stand = len < Lb + P * 0.3;
    if (stand) return <>{leads}<g transform={`translate(${ax} ${ay})`}><circle r={th * 0.62} fill={fill} className="body" />{extra && <circle r={th * 0.62} fill="url(#bb-body)" />}</g></>;
    return <>{leads}<g transform={`translate(${mx} ${my}) rotate(${ang})`}><rect x={-Lb / 2} y={-th / 2} width={Lb} height={th} rx={th * 0.42} fill={fill} className="body" />{extra}<rect x={-Lb / 2} y={-th / 2} width={Lb} height={th} rx={th * 0.42} fill="url(#bb-body)" /></g></>;
  };
  if (t === 'R') {
    const bands = resistorBands(Number(p.p.r)), Lb = P * 2.3, th = P * 0.8;
    return body(Lb, th, '#e2c99b', <>{bands.map((c, i) => <rect key={i} x={-Lb / 2 + Lb * (i === 3 ? 0.78 : 0.18 + i * 0.15)} y={-th / 2} width={Lb * 0.075} height={th} fill={c} />)}</>);
  }
  if (t === 'D') return body(P * 2, P * 0.8, '#2a2a2a', <rect x={P * 0.55} y={-P * 0.4} width={P * 0.22} height={P * 0.8} fill="#cfcfcf" />);
  if (t === 'Z') return body(P * 1.5, P * 0.7, '#e0893d', <rect x={P * 0.35} y={-P * 0.35} width={P * 0.2} height={P * 0.7} fill="#1a1a1a" />);
  if (t === 'L') return body(P * 2.2, P * 1.0, '#3f8a4c', <rect x={-P * 0.3} y={-P * 0.5} width={P * 0.15} height={P * 1} fill="#c9a227" />);
  if (t === 'fuse') return body(P * 2.6, P * 0.8, '#dfeaf0', <><rect x={-P * 1.3} y={-P * 0.4} width={P * 0.5} height={P * 0.8} fill="#b9b9b9" /><rect x={P * 0.8} y={-P * 0.4} width={P * 0.5} height={P * 0.8} fill="#b9b9b9" /><line x1={-P * 0.8} x2={P * 0.8} stroke={st.blown ? '#d63a2f' : '#555'} strokeWidth={P * 0.06} strokeDasharray={st.blown ? `${P * 0.6} ${P * 0.4}` : undefined} /></>);
  if (t === 'LED') {
    const c = ledColor(p), g = Math.max(0, Math.min(1, st.glow ?? 0));
    return <>{leads}<g transform={`translate(${mx} ${my}) rotate(${ang})`}>
      {g > 0.02 && <circle r={P * (1.4 + 2.2 * g)} style={{ color: c }} fill="url(#bb-glow)" opacity={Math.min(1, 0.25 + g)} pointerEvents="none" />}
      <path d={`M${P * 0.62} ${-P * 0.78}A${P} ${P} 0 1 0 ${P * 0.62} ${P * 0.78}Z`} fill={c} opacity={0.55 + 0.45 * g} className="body" />
      <circle r={P * 0.55} fill="#fff" opacity={0.25 + 0.6 * g} />
    </g></>;
  }
  if (t === 'C') {
    if (isElko(p)) {
      const r = P * elkoR(p);
      return <>{leads}<g transform={`translate(${mx} ${my}) rotate(${ang})`}>
        <circle r={r} fill="#1f4fa3" className="body" />
        <path d={`M${r * 0.55} ${-r * 0.835}A${r} ${r} 0 0 1 ${r * 0.55} ${r * 0.835}Z`} fill="#d8dde6" />
        <text x={r * 0.78} className="bb-txt tiny dark">−</text>
        <circle r={r * 0.62} fill="none" stroke="#c7ccd4" strokeWidth={P * 0.06} />
        <circle r={r} fill="url(#bb-body)" />
      </g></>;
    }
    return <>{leads}<g transform={`translate(${mx} ${my}) rotate(${ang})`}><ellipse rx={P * 0.75} ry={P * 0.45} fill="#e8933a" className="body" /><ellipse rx={P * 0.75} ry={P * 0.45} fill="url(#bb-body)" /></g></>;
  }
  if (t === 'ntc') return <>{leads}<g transform={`translate(${mx} ${my})`}><circle r={P * 0.6} fill="#262626" className="body" /><circle r={P * 0.6} fill="url(#bb-body)" /></g></>;
  if (t === 'ldr') return <>{leads}<g transform={`translate(${mx} ${my}) rotate(${ang})`}><circle r={P * 0.85} fill="#e0b25a" className="body" /><path d={`M${-P * 0.5} ${-P * 0.3}h${P}v${P * 0.2}h${-P}v${P * 0.2}h${P}`} fill="none" stroke="#8a3d12" strokeWidth={P * 0.08} /><circle r={P * 0.85} fill="url(#bb-body)" /></g></>;
  if (t === 'switch') {
    const on = !!st.on;
    return <>{leads}<g transform={`translate(${mx} ${my}) rotate(${ang})`}>
      <rect x={-P * 1.4} y={-P * 0.7} width={P * 2.8} height={P * 1.4} rx={P * 0.15} fill="#3a3f45" className="body" />
      <rect x={-P * 0.9} y={-P * 0.3} width={P * 1.8} height={P * 0.6} rx={P * 0.1} fill="#1a1d20" />
      <rect x={(on ? 0 : -P * 0.9)} y={-P * 0.3} width={P * 0.9} height={P * 0.6} rx={P * 0.1} fill={on ? '#4caf50' : '#d0d3d6'} />
    </g></>;
  }
  if (t === 'button') {
    const on = !!p.p.pressed;
    return <>{leads}<g transform={`translate(${mx} ${my}) rotate(${ang})`}>
      <rect x={-P * 1.2} y={-P * 1.2} width={P * 2.4} height={P * 2.4} rx={P * 0.2} fill="#2b2b2b" className="body" />
      <circle r={P * (on ? 0.65 : 0.75)} fill={on ? '#a8281f' : '#d63a2f'} />
      <circle r={P * 0.75} fill="url(#bb-body)" />
    </g></>;
  }
  return <>{leads}</>;
}

function Module({ p, bp, st }: { p: Part; bp: BBPart; st: St }) {
  const d = PART[p.type], n = d.pins.length;
  const x0 = bp.x * P - P * 1.3, w = moduleWidth(n) * P, top = bp.y * P - P * 4.2, h = P * 3.4;
  const val = d.value?.(p.p) ?? '';
  const termColor = (id: string) => (/^(\+|~|Out|→|P1|S1|A1)$/.test(id) ? '#d63a2f' : /^(−|⏚|COM|←|P2|S2|A2)$/.test(id) ? '#222' : '#e8b100');
  const g = Math.max(0, Math.min(1, st.glow ?? 0));
  return <g>
    <rect x={x0} y={top} width={w} height={h} rx={P * 0.35} className="mod" />
    <text x={x0 + P * 0.45} y={top + P * 0.9} className="bb-txt mod-name">{p.name}</text>
    <text x={x0 + P * 0.45} y={top + P * 1.85} className="bb-txt mod-val">{shortName(p)}{val ? ` · ${val}` : ''}</text>
    {p.type === 'lamp' && <circle cx={x0 + w - P * 1.1} cy={top + P * 1.2} r={P * 0.75} fill={g > 0.02 ? '#ffd34d' : '#eee'} stroke="#999" strokeWidth={P * 0.06} opacity={0.4 + 0.6 * Math.max(g, 0.2)} />}
    {p.type === 'motor' && st.rpm !== undefined && <text x={x0 + w - P * 0.4} y={top + P * 0.9} className="bb-txt mod-val end">{Math.round(st.rpm)} min⁻¹</text>}
    {p.type === 'relay' && st.on !== undefined && <text x={x0 + w - P * 0.4} y={top + P * 0.9} className="bb-txt mod-val end">{st.on ? 'angezogen' : 'abgefallen'}</text>}
    {d.pins.map((pin, i) => <g key={i}>
      <text x={bp.x * P + 2 * i * P} y={top + h - P * 0.45} className="bb-txt tiny mid">{pin.id}</text>
      <circle cx={bp.x * P + 2 * i * P} cy={bp.y * P} r={P * 0.45} fill={termColor(pin.id)} className="term" />
      <circle cx={bp.x * P + 2 * i * P} cy={bp.y * P} r={P * 0.16} fill="#c9c9c9" />
    </g>)}
  </g>;
}

function shortName(p: Part): string {
  const m: Record<string, string> = { vdc: 'Netzgerät', battery: 'Batterie', vac: 'Wechselspannung', fgen: 'Funktionsgenerator', psu: 'Labornetzteil', vpulse: 'Pulsquelle', vcvs: 'Steuerquelle', idc: 'Stromquelle', xfmr: 'Trafo', relay: 'Relais', motor: 'Motor', ammeter: 'Amperemeter', voltmeter: 'Voltmeter', lamp: 'Lampe' };
  return m[p.type] ?? PART[p.type].name;
}

import { useEffect, useMemo, useRef, useState, type PointerEvent as RPE, type ReactNode } from 'react';
import { GRID, key, newPart, pinPoints, snap, uid, xform, type Conn, type Part, type Project, type Rot } from './model.ts';
import { PART } from './parts.ts';
import { BOX, Sym } from './symbols.tsx';
import { isTran, netAt, nodeV, partOp, partState, wireFlow, type Sim } from './readings.ts';
import { fmtSI } from './units.ts';
import type { TranResult } from './engine/types.ts';

export type Tool =
  | { k: 'select' } | { k: 'wire' } | { k: 'probe' }
  | { k: 'place'; type: string; rot: Rot; flip: boolean }
  | { k: 'pick'; which: 'plus' | 'minus' };

export interface View { tx: number; ty: number; s: number }
export interface Highlight { nets: Set<string>; parts: Set<string> }

interface Props {
  pr: Project; conn: Conn; sim: Sim | null; geomOk: boolean; tIdx: number; setTIdx: (i: number) => void;
  sel: Set<string>; setSel: (s: Set<string>) => void;
  tool: Tool; setTool: (t: Tool) => void;
  commit: (next: Project, tag?: string) => void;
  showV: boolean; showI: boolean; setShowV: (v: boolean) => void; setShowI: (v: boolean) => void; hl: Highlight | null; running: boolean;
  onPick: (which: 'plus' | 'minus', net: string, x: number, y: number) => void;
  fitSeq: number; meter: { plus?: [number, number]; minus?: [number, number] }; views?: ReactNode;
}

const PROBE_COLORS = ['#f2c12e', '#3fb6ff', '#ff5fa2', '#62e07a', '#c38bff', '#ff8a3d'];

export function partBox(p: Part): [number, number, number, number] {
  const b = BOX[p.type] || [-20, -12, 20, 12];
  const pts = [xform(p, b[0], b[1]), xform(p, b[2], b[1]), xform(p, b[0], b[3]), xform(p, b[2], b[3])];
  return [Math.min(...pts.map((q) => q[0])), Math.min(...pts.map((q) => q[1])), Math.max(...pts.map((q) => q[0])), Math.max(...pts.map((q) => q[1]))];
}

function lPath(x0: number, y0: number, x1: number, y1: number): [number, number][] {
  if (x0 === x1 || y0 === y1) return [[x0, y0], [x1, y1]];
  return Math.abs(x1 - x0) >= Math.abs(y1 - y0) ? [[x0, y0], [x1, y0], [x1, y1]] : [[x0, y0], [x0, y1], [x1, y1]];
}

function vColor(v: number | undefined, vmax: number): string | undefined {
  if (v === undefined || !Number.isFinite(v) || vmax <= 0) return undefined;
  const t = Math.max(-1, Math.min(1, v / vmax));
  if (Math.abs(t) < 0.02) return undefined;
  const a = Math.round(25 + 75 * Math.abs(t));
  return `color-mix(in srgb, ${t > 0 ? '#1faa4c' : '#e0343f'} ${a}%, #8a9096)`;
}

type Drag =
  | { k: 'move'; sx: number; sy: number; orig: Project; parts: Set<string>; wires: Map<string, [boolean, boolean]>; probes: Set<string>; moved: boolean; ctrl?: Part }
  | { k: 'box'; x0: number; y0: number; x1: number; y1: number; add: boolean }
  | { k: 'pan'; sx: number; sy: number; tx: number; ty: number };

export default function Canvas(props: Props) {
  const { pr, conn, sim, geomOk, tIdx, sel, setSel, tool, setTool, commit, showV, showI, hl, running } = props;
  const svgRef = useRef<SVGSVGElement>(null);
  const [view, setView] = useState<View>({ tx: 60, ty: 40, s: 1.4 });
  const [size, setSize] = useState({ w: 800, h: 500 });
  const [mouse, setMouse] = useState<{ x: number; y: number; sx: number; sy: number } | null>(null);
  const [draft, setDraft] = useState<{ x: number; y: number; back: boolean } | null>(null);
  const [drag, setDrag] = useState<Drag | null>(null);
  const [preview, setPreview] = useState<Project | null>(null);
  const [hover, setHover] = useState<{ kind: string; id: string } | null>(null);
  const [space, setSpace] = useState(false);
  const pressed = useRef<Part | null>(null);

  useEffect(() => {
    const el = svgRef.current!;
    const ro = new ResizeObserver(() => { const r = el.getBoundingClientRect(); setSize({ w: r.width, h: r.height }); });
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  function fit() {
    const r = svgRef.current?.getBoundingClientRect();
    if (!r) return;
    if (!pr.parts.length && !pr.wires.length) { setView({ tx: 60, ty: 40, s: 1.4 }); return; }
    let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
    for (const p of pr.parts) { const b = partBox(p); x0 = Math.min(x0, b[0]); y0 = Math.min(y0, b[1]); x1 = Math.max(x1, b[2]); y1 = Math.max(y1, b[3]); }
    for (const p of pr.probes) { x1 = Math.max(x1, p.x + 70); y0 = Math.min(y0, p.y - 24); }
    for (const w of pr.wires) { x0 = Math.min(x0, w.x1, w.x2); y0 = Math.min(y0, w.y1, w.y2); x1 = Math.max(x1, w.x1, w.x2); y1 = Math.max(y1, w.y1, w.y2); }
    const m = 40, s = Math.min(3, Math.max(0.3, Math.min((r.width - 2 * m - 40) / Math.max(1, x1 - x0), (r.height - 2 * m) / Math.max(1, y1 - y0))));
    setView({ s, tx: (r.width - 40 - (x1 - x0) * s) / 2 - x0 * s, ty: (r.height - (y1 - y0) * s) / 2 - y0 * s });
  }
  useEffect(() => { requestAnimationFrame(fit); }, [props.fitSeq]);

  useEffect(() => {
    const kd = (e: KeyboardEvent) => { if (e.code === 'Space' && !(e.target as HTMLElement)?.closest('input,textarea,select')) { setSpace(true); } if (e.key === 'Escape') { setDraft(null); } };
    const ku = (e: KeyboardEvent) => { if (e.code === 'Space') setSpace(false); };
    addEventListener('keydown', kd); addEventListener('keyup', ku);
    return () => { removeEventListener('keydown', kd); removeEventListener('keyup', ku); };
  }, []);
  useEffect(() => { if (tool.k !== 'wire') setDraft(null); }, [tool.k]);

  const tran = sim && isTran(sim.res) ? sim.res : null;

  const world = (e: { clientX: number; clientY: number }) => {
    const r = svgRef.current!.getBoundingClientRect();
    const sx = e.clientX - r.left, sy = e.clientY - r.top;
    return { x: (sx - view.tx) / view.s, y: (sy - view.ty) / view.s, sx, sy };
  };

  const shown = preview || pr;
  const live = geomOk && !drag && sim && sim.res.ok;
  const flow = useMemo(() => (live && showI ? wireFlow(sim, tIdx) : null), [live, showI, sim, tIdx]);
  const vmax = useMemo(() => {
    if (!live || !sim) return 0;
    let m = 0;
    for (const n of conn.netPoints.keys()) { const v = nodeV(sim, n, tIdx); if (v !== undefined && Number.isFinite(v)) m = Math.max(m, Math.abs(v)); }
    return m;
  }, [live, sim, tIdx, conn]);

  const hoverNet = hover && (hover.kind === 'wire' || hover.kind === 'pin') && mouse ? netAt(conn, snap(mouse.x), snap(mouse.y)) ?? (hover.kind === 'wire' ? wireNet(hover.id) : undefined) : undefined;
  function wireNet(id: string) { const s = conn.segments.find((g) => g.wire === id); return s ? conn.netOf.get(s.a) : undefined; }
  const hlNets = new Set<string>(hl?.nets || []);
  if (hoverNet) hlNets.add(hoverNet);

  const openPins = useMemo(() => {
    const out = new Set<string>();
    for (const p of pr.parts) {
      if (p.type === 'gnd' || p.type === 'label') continue;
      for (const [x, y] of pinPoints(p)) { const n = conn.netOf.get(key(x, y)); if (n && (conn.netPoints.get(n)?.length || 0) <= 1) out.add(key(x, y)); }
    }
    return out;
  }, [pr, conn]);

  function finishWire(x: number, y: number, forceEnd: boolean) {
    if (!draft) return;
    const pts = lPath(draft.x, draft.y, x, y);
    if (pts.length < 2 || (pts[0][0] === x && pts[0][1] === y)) { if (forceEnd) { setDraft(null); if (draft.back) setTool({ k: 'select' }); } return; }
    const hit = netAt(conn, x, y) !== undefined;
    const wires = [...pr.wires];
    for (let i = 0; i + 1 < pts.length; i++) wires.push({ id: uid('w'), x1: pts[i][0], y1: pts[i][1], x2: pts[i + 1][0], y2: pts[i + 1][1] });
    commit({ ...pr, wires });
    if (hit || forceEnd) { setDraft(null); if (draft.back) setTool({ k: 'select' }); }
    else setDraft({ x, y, back: draft.back });
  }

  function onDown(e: RPE<SVGSVGElement>) {
    svgRef.current?.focus();
    const w = world(e), gx = snap(w.x), gy = snap(w.y);
    const tgt = (e.target as Element).closest('[data-kind]') as HTMLElement | null;
    const kind = tgt?.dataset.kind, id = tgt?.dataset.id || '';
    if (e.button === 1 || e.button === 2 || space) {
      if (e.button === 2 && draft) { setDraft(null); if (draft.back) setTool({ k: 'select' }); return; }
      if (e.button === 2 && tool.k !== 'select') { setTool({ k: 'select' }); return; }
      e.currentTarget.setPointerCapture(e.pointerId);
      setDrag({ k: 'pan', sx: w.sx, sy: w.sy, tx: view.tx, ty: view.ty });
      return;
    }
    if (e.button !== 0) return;
    if (tool.k === 'place') {
      const p = newPart(tool.type, gx, gy, pr.parts);
      p.rot = tool.rot; p.flip = tool.flip;
      commit({ ...pr, parts: [...pr.parts, p] });
      setSel(new Set([p.id]));
      if (!e.shiftKey) setTool({ k: 'select' });
      return;
    }
    if (tool.k === 'probe') {
      const net = netAt(conn, gx, gy);
      if (net === undefined) return;
      const used = new Set(pr.probes.map((p) => p.color));
      const color = PROBE_COLORS.find((c) => !used.has(c)) || PROBE_COLORS[pr.probes.length % PROBE_COLORS.length];
      let n = pr.probes.length + 1; while (pr.probes.some((p) => p.label === `K${n}`)) n++;
      commit({ ...pr, probes: [...pr.probes, { id: uid('pr'), x: gx, y: gy, color, label: `K${n}` }] });
      if (!e.shiftKey) setTool({ k: 'select' });
      return;
    }
    if (tool.k === 'pick') {
      const net = netAt(conn, gx, gy);
      if (net !== undefined) { props.onPick(tool.which, net, gx, gy); setTool({ k: 'select' }); }
      return;
    }
    if (tool.k === 'wire') {
      if (!draft) setDraft({ x: gx, y: gy, back: false });
      else finishWire(gx, gy, e.detail >= 2);
      return;
    }
    if (kind === 'pin') {
      const [px, py] = id.split(',').map(Number);
      setTool({ k: 'wire' }); setDraft({ x: px, y: py, back: true });
      return;
    }
    if (kind === 'part' || kind === 'wire' || kind === 'probe') {
      let s = new Set(sel);
      if (e.shiftKey || e.ctrlKey || e.metaKey) { s.has(id) ? s.delete(id) : s.add(id); }
      else if (!s.has(id)) s = new Set([id]);
      setSel(s);
      const part = kind === 'part' ? pr.parts.find((p) => p.id === id) : undefined;
      const ctrl = part && PART[part.type]?.control ? part : undefined;
      if (ctrl?.type === 'button') { pressed.current = ctrl; commit(setP(pr, ctrl.id, 'pressed', true), 'press:' + ctrl.id); }
      const parts = new Set(pr.parts.filter((p) => s.has(p.id)).map((p) => p.id));
      const movingPins = new Set(pr.parts.filter((p) => parts.has(p.id)).flatMap((p) => pinPoints(p).map(([x, y]) => key(x, y))));
      const selWires = pr.wires.filter((w) => s.has(w.id));
      const selEnds = new Set(selWires.flatMap((w) => [key(w.x1, w.y1), key(w.x2, w.y2)]));
      const wires = new Map<string, [boolean, boolean]>();
      for (const wr of pr.wires) {
        if (s.has(wr.id)) { wires.set(wr.id, [true, true]); continue; }
        const a = movingPins.has(key(wr.x1, wr.y1)) || selEnds.has(key(wr.x1, wr.y1)), b = movingPins.has(key(wr.x2, wr.y2)) || selEnds.has(key(wr.x2, wr.y2));
        if (a || b) wires.set(wr.id, [a, b]);
      }
      e.currentTarget.setPointerCapture(e.pointerId);
      setDrag({ k: 'move', sx: w.x, sy: w.y, orig: pr, parts, wires, probes: new Set(pr.probes.filter((p) => s.has(p.id)).map((p) => p.id)), moved: false, ctrl });
      return;
    }
    if (!(e.shiftKey || e.ctrlKey)) setSel(new Set());
    e.currentTarget.setPointerCapture(e.pointerId);
    setDrag({ k: 'box', x0: w.x, y0: w.y, x1: w.x, y1: w.y, add: e.shiftKey || e.ctrlKey });
  }

  function onMove(e: RPE<SVGSVGElement>) {
    const w = world(e);
    setMouse(w);
    if (!drag) return;
    if (drag.k === 'pan') { setView({ ...view, tx: drag.tx + w.sx - drag.sx, ty: drag.ty + w.sy - drag.sy }); return; }
    if (drag.k === 'box') { setDrag({ ...drag, x1: w.x, y1: w.y }); return; }
    const dx = snap(w.x - drag.sx), dy = snap(w.y - drag.sy);
    if (!drag.moved && Math.hypot(w.x - drag.sx, w.y - drag.sy) * view.s < 4) return;
    if (!drag.moved) {
      setDrag({ ...drag, moved: true });
      if (drag.ctrl?.type === 'button' && pressed.current) { pressed.current = null; }
    }
    const o = drag.orig;
    setPreview({
      ...o,
      parts: o.parts.map((p) => (drag.parts.has(p.id) ? { ...p, x: p.x + dx, y: p.y + dy } : p)),
      wires: o.wires.map((wr) => { const m = drag.wires.get(wr.id); return m ? { ...wr, x1: wr.x1 + (m[0] ? dx : 0), y1: wr.y1 + (m[0] ? dy : 0), x2: wr.x2 + (m[1] ? dx : 0), y2: wr.y2 + (m[1] ? dy : 0) } : wr; }),
      probes: o.probes.map((p) => (drag.probes.has(p.id) ? { ...p, x: p.x + dx, y: p.y + dy } : p)),
    });
  }

  function onUp() {
    if (pressed.current) { const id = pressed.current.id; pressed.current = null; commit(setP(pr, id, 'pressed', false), 'press:' + id); }
    if (drag?.k === 'move') {
      if (drag.moved && preview) {
        const base = drag.ctrl?.type === 'button' ? setP(preview, drag.ctrl.id, 'pressed', false) : preview;
        commit({ ...base, wires: base.wires.filter((w) => w.x1 !== w.x2 || w.y1 !== w.y2) });
      } else if (drag.ctrl?.type === 'switch') commit(setP(pr, drag.ctrl.id, 'on', !pr.parts.find((p) => p.id === drag.ctrl!.id)?.p.on), 'toggle:' + drag.ctrl.id);
    }
    if (drag?.k === 'box') {
      const x0 = Math.min(drag.x0, drag.x1), x1 = Math.max(drag.x0, drag.x1), y0 = Math.min(drag.y0, drag.y1), y1 = Math.max(drag.y0, drag.y1);
      if ((x1 - x0) * view.s > 3 || (y1 - y0) * view.s > 3) {
        const inside = (x: number, y: number) => x >= x0 && x <= x1 && y >= y0 && y <= y1;
        const s = drag.add ? new Set(sel) : new Set<string>();
        for (const p of pr.parts) { const b = partBox(p); if (inside(b[0], b[1]) && inside(b[2], b[3])) s.add(p.id); }
        for (const w of pr.wires) if (inside(w.x1, w.y1) && inside(w.x2, w.y2)) s.add(w.id);
        for (const p of pr.probes) if (inside(p.x, p.y)) s.add(p.id);
        setSel(s);
      }
    }
    setDrag(null); setPreview(null);
  }

  function onWheel(e: React.WheelEvent<SVGSVGElement>) {
    const w = world(e);
    const s = Math.min(6, Math.max(0.2, view.s * Math.exp(-e.deltaY * 0.0015)));
    setView({ s, tx: w.sx - w.x * s, ty: w.sy - w.y * s });
  }

  function onDrop(e: React.DragEvent) {
    const type = e.dataTransfer.getData('text/x-openlab-part');
    if (!type || !PART[type]) return;
    e.preventDefault();
    const w = world(e);
    const p = newPart(type, snap(w.x), snap(w.y), pr.parts);
    commit({ ...pr, parts: [...pr.parts, p] });
    setSel(new Set([p.id]));
    setTool({ k: 'select' });
  }

  const gs = GRID * view.s;
  const ghost = tool.k === 'place' && mouse ? { ...newPart(tool.type, snap(mouse.x), snap(mouse.y), []), rot: tool.rot, flip: tool.flip } : null;
  const hlParts = hl?.parts || new Set<string>();
  const tip = tooltip();

  function tooltip(): { lines: [string, string][]; title: string } | null {
    if (!hover || !mouse || drag) return null;
    if (hover.kind === 'part') {
      const p = pr.parts.find((q) => q.id === hover.id);
      if (!p) return null;
      const d = PART[p.type];
      const lines: [string, string][] = [];
      if (d.value) lines.push(['Wert', d.value(p.p)]);
      if (live && sim) {
        const o = partOp(sim, p, tIdx);
        if (o && o.v.length >= 2 && p.type !== 'gnd' && p.type !== 'label') {
          if (o.v.length === 2) { lines.push(['U', fmtSI(o.v[0] - o.v[1], 'V')]); lines.push(['I', fmtSI(o.i[0], 'A')]); }
          else d.pins.forEach((pin, i) => lines.push([`U(${pin.id})`, fmtSI(o.v[i], 'V')]));
          if (Math.abs(o.p) > 0) lines.push(['P', fmtSI(o.p, 'W')]);
        }
        const st = partState(sim, p, tIdx);
        if (st.rpm !== undefined) lines.push(['n', `${fmtSI(st.rpm, '').trim()} min⁻¹`]);
        if (st.on !== undefined && p.type === 'relay') lines.push(['Kontakt', st.on ? 'angezogen' : 'abgefallen']);
        if (st.blown) lines.push(['Zustand', 'geschmolzen']);
        if (st.cc !== undefined) lines.push(['Betrieb', st.cc ? 'Strombegrenzung (CC)' : 'Konstantspannung (CV)']);
      }
      return { title: `${p.name} · ${d.name}`, lines };
    }
    const net = hoverNet;
    if (net === undefined) return null;
    const lines: [string, string][] = [];
    if (live && sim) { const v = nodeV(sim, net, tIdx); if (v !== undefined) lines.push(['U gegen Masse', fmtSI(v, 'V')]); }
    return { title: net === '0' ? 'Masse (0)' : `Netz ${net}`, lines };
  }

  const cursorStyle = space || drag?.k === 'pan' ? 'grabbing' : tool.k === 'select' ? 'default' : 'crosshair';

  return (
    <div className="lab-canvas" onDragOver={(e) => { if (e.dataTransfer.types.includes('text/x-openlab-part')) e.preventDefault(); }} onDrop={onDrop}>
      <svg ref={svgRef} className="sch" tabIndex={0} style={{ cursor: cursorStyle }}
        onPointerDown={onDown} onPointerMove={onMove} onPointerUp={onUp} onPointerLeave={() => setMouse(null)} onWheel={onWheel}
        onContextMenu={(e) => e.preventDefault()} onDoubleClick={() => { if (draft && mouse) finishWire(snap(mouse.x), snap(mouse.y), true); }}>
        <defs>
          <pattern id="lab-grid" width={gs} height={gs} patternUnits="userSpaceOnUse" x={view.tx % gs} y={view.ty % gs}>
            <circle cx={0.5} cy={0.5} r={gs >= 9 ? 0.9 : 0} fill="var(--line)" />
          </pattern>
          <pattern id="lab-grid5" width={gs * 5} height={gs * 5} patternUnits="userSpaceOnUse" x={view.tx % (gs * 5)} y={view.ty % (gs * 5)}>
            <circle cx={0.5} cy={0.5} r={1.4} fill="var(--line)" />
          </pattern>
        </defs>
        <rect width={size.w} height={size.h} fill="url(#lab-grid)" />
        <rect width={size.w} height={size.h} fill="url(#lab-grid5)" />
        <g transform={`translate(${view.tx} ${view.ty}) scale(${view.s})`}>
          {shown.wires.map((w) => {
            const n = live ? wireNet(w.id) : undefined;
            const col = showV && live && sim ? vColor(nodeV(sim, n, tIdx), vmax) : undefined;
            return <g key={w.id} data-kind="wire" data-id={w.id} onPointerEnter={() => setHover({ kind: 'wire', id: w.id })} onPointerLeave={() => setHover(null)}>
              <line className="wire-hit" x1={w.x1} y1={w.y1} x2={w.x2} y2={w.y2} />
              <line className={'wire' + (sel.has(w.id) ? ' sel' : '')} x1={w.x1} y1={w.y1} x2={w.x2} y2={w.y2} style={col && !sel.has(w.id) ? { stroke: col } : undefined} />
            </g>;
          })}
          {!drag && hlNets.size > 0 && conn.segments.filter((s) => hlNets.has(conn.netOf.get(s.a) || '')).map((s, i) => <line key={'h' + i} className="wire hl" x1={s.ax} y1={s.ay} x2={s.bx} y2={s.by} pointerEvents="none" />)}
          {flow && sim && sim.conn.segments.map((s, i) => {
            const I = flow[i], a = Math.abs(I);
            if (!(a > 1e-7)) return null;
            const lvl = Math.max(0, Math.min(1, (Math.log10(a) + 6) / 5));
            const [x1, y1, x2, y2] = I > 0 ? [s.ax, s.ay, s.bx, s.by] : [s.bx, s.by, s.ax, s.ay];
            return <line key={'f' + i} className="flow" x1={x1} y1={y1} x2={x2} y2={y2} style={{ animationDuration: `${(2.4 - 2 * lvl).toFixed(2)}s`, opacity: 0.45 + 0.55 * lvl }} />;
          })}
          {!drag && conn.junctions.map(([x, y]) => <circle key={`j${x},${y}`} className="junc" cx={x} cy={y} r={3.2} />)}
          {shown.parts.map((p) => {
            const d = PART[p.type];
            const st = live && sim ? partState(sim, p, tIdx) : p.type === 'switch' ? { on: !!p.p.on } : {};
            const b = partBox(p), horiz = b[2] - b[0] >= b[3] - b[1];
            const val = d?.value?.(p.p);
            return <g key={p.id}>
              <g data-kind="part" data-id={p.id} className={'part' + (sel.has(p.id) ? ' sel' : '') + (hlParts.has(p.id) ? ' hl' : '')}
                transform={`translate(${p.x} ${p.y}) rotate(${p.rot * 90}) scale(${p.flip ? -1 : 1} 1)`}
                onPointerEnter={() => setHover({ kind: 'part', id: p.id })} onPointerLeave={() => setHover(null)} style={d?.control ? { cursor: 'pointer' } : undefined}>
                {BOX[p.type] && <rect className="hit" x={BOX[p.type][0]} y={BOX[p.type][1]} width={BOX[p.type][2] - BOX[p.type][0]} height={BOX[p.type][3] - BOX[p.type][1]} />}
                <Sym type={p.type} p={p.p} st={st} />
              </g>
              {p.type === 'label' ? <text className="ltxt" x={xform(p, 32, 0)[0]} y={xform(p, 32, 0)[1]} textAnchor="middle">{String(p.p.net)}</text>
                : p.type !== 'gnd' && (horiz
                  ? <><text className="ptxt" x={(b[0] + b[2]) / 2} y={b[1] - 4} textAnchor="middle">{p.name}</text>{val && <text className="ptxt val" x={(b[0] + b[2]) / 2} y={b[3] + 11} textAnchor="middle">{val}</text>}</>
                  : <><text className="ptxt" x={b[2] + 4} y={(b[1] + b[3]) / 2 - 2}>{p.name}</text>{val && <text className="ptxt val" x={b[2] + 4} y={(b[1] + b[3]) / 2 + 10}>{val}</text>}</>)}
            </g>;
          })}
          {!drag && tool.k !== 'place' && pr.parts.flatMap((p) => pinPoints(p).map(([x, y]) => {
            const k = key(x, y), open = openPins.has(k);
            return <circle key={p.id + k} data-kind="pin" data-id={k} className={'pin' + (open ? ' open' : '')} cx={x} cy={y} r={open ? 2.6 : 2.2}
              onPointerEnter={() => setHover({ kind: 'pin', id: k })} onPointerLeave={() => setHover(null)} style={{ cursor: 'crosshair' }} />;
          }))}
          {shown.probes.map((p) => {
            const v = live && sim ? nodeV(sim, netAt(conn, p.x, p.y), tIdx) : undefined;
            return <g key={p.id} data-kind="probe" data-id={p.id} className="probe" style={{ cursor: 'move' }}>
              <line x1={p.x} y1={p.y} x2={p.x + 10} y2={p.y - 14} stroke={p.color} strokeWidth={2} vectorEffect="non-scaling-stroke" />
              <circle cx={p.x + 12} cy={p.y - 17} r={sel.has(p.id) ? 6 : 5} fill={p.color} />
              <text x={p.x + 20} y={p.y - 14} fill={p.color}>{p.label}{v !== undefined ? ` ${fmtSI(v, 'V', 3)}` : ''}</text>
            </g>;
          })}
          {props.meter.plus && <circle cx={props.meter.plus[0]} cy={props.meter.plus[1]} r={5} fill="#e0343f" stroke="#000" strokeWidth={1} vectorEffect="non-scaling-stroke" pointerEvents="none" />}
          {props.meter.minus && <circle cx={props.meter.minus[0]} cy={props.meter.minus[1]} r={5} fill="#222" stroke="#fff" strokeWidth={1} vectorEffect="non-scaling-stroke" pointerEvents="none" />}
          {draft && mouse && <polyline className="draft" points={lPath(draft.x, draft.y, snap(mouse.x), snap(mouse.y)).map((q) => q.join(',')).join(' ')} />}
          {ghost && <g className="ghost part" transform={`translate(${ghost.x} ${ghost.y}) rotate(${ghost.rot * 90}) scale(${ghost.flip ? -1 : 1} 1)`}><Sym type={ghost.type} p={ghost.p} /></g>}
          {drag?.k === 'box' && <rect className="box" x={Math.min(drag.x0, drag.x1)} y={Math.min(drag.y0, drag.y1)} width={Math.abs(drag.x1 - drag.x0)} height={Math.abs(drag.y1 - drag.y0)} />}
        </g>
      </svg>
      {props.views && <div className="lab-overlay">{props.views}</div>}
      {!pr.parts.length && <div className="empty"><div><b>Leere Schaltung</b><br />Bauteil aus der Bibliothek hierher ziehen oder links einen Versuch laden.</div></div>}
      {tool.k !== 'select' && <div className="hint">{tool.k === 'wire' ? (draft ? 'Klicken: Knick setzen · auf Anschluss oder Leitung klicken: verbinden · Doppelklick/Esc: beenden' : 'Leitung: Startpunkt anklicken') : tool.k === 'probe' ? 'Tastkopf: auf eine Leitung oder einen Anschluss klicken' : tool.k === 'pick' ? `Messleitung ${tool.which === 'plus' ? 'rot (+)' : 'schwarz (COM)'}: Netz anklicken` : 'Klicken zum Platzieren · R drehen · F spiegeln · Esc abbrechen'}</div>}
      {tip && mouse && <div className="tip" style={{ left: Math.min(mouse.sx + 16, size.w - 200), top: mouse.sy + 16 }}><b>{tip.title}</b>{tip.lines.map(([k, v]) => <div key={k}>{k}: <span>{v}</span></div>)}</div>}
      <div className="hud">
        {mouse ? `x ${snap(mouse.x)} · y ${snap(mouse.y)}` : ''} · {Math.round(view.s * 100 / 1.4)} %{running ? ' · rechnet …' : ''}
      </div>
      {tran && <TimeBar tran={tran} tIdx={tIdx} setTIdx={props.setTIdx} />}
      <div className="zoom">
        <button className="btn sm" title="Vergrössern" onClick={() => setView({ s: Math.min(6, view.s * 1.25), tx: size.w / 2 - (size.w / 2 - view.tx) * 1.25, ty: size.h / 2 - (size.h / 2 - view.ty) * 1.25 })}>+</button>
        <button className="btn sm" title="Verkleinern" onClick={() => setView({ s: Math.max(0.2, view.s / 1.25), tx: size.w / 2 - (size.w / 2 - view.tx) / 1.25, ty: size.h / 2 - (size.h / 2 - view.ty) / 1.25 })}>−</button>
        <button className="btn sm" title="Ganze Schaltung zeigen (Taste 0)" onClick={fit}>⤢</button>
        <span style={{ height: 6 }} />
        <button className={'btn sm' + (showV ? ' pri' : '')} title="Leitungen nach Spannung einfärben (grün +, rot −)" onClick={() => props.setShowV(!showV)}>U</button>
        <button className={'btn sm' + (showI ? ' pri' : '')} title="Stromfluss animieren (technische Stromrichtung, Geschwindigkeit logarithmisch)" onClick={() => props.setShowI(!showI)}>I</button>
      </div>
    </div>
  );
}

export function TimeBar({ tran, tIdx, setTIdx }: { tran: TranResult; tIdx: number; setTIdx: (i: number) => void }) {
  const [playing, setPlaying] = useState(false);
  const n = tran.t.length, i = Math.min(tIdx, n - 1);
  useEffect(() => {
    if (!playing) return;
    const t0 = performance.now(), i0 = tIdx >= n - 1 ? 0 : tIdx, dur = 6000;
    let raf = 0;
    const step = () => {
      const k = Math.min(n - 1, i0 + Math.round(((performance.now() - t0) / dur) * (n - 1)));
      setTIdx(k);
      if (k >= n - 1) { setPlaying(false); return; }
      raf = requestAnimationFrame(step);
    };
    raf = requestAnimationFrame(step);
    return () => cancelAnimationFrame(raf);
  }, [playing]);
  return <div className="tbar">
    <button className="btn sm" onClick={() => setPlaying(!playing)} title="Zeitverlauf abspielen">{playing ? '❚❚' : '▶'}</button>
    <input type="range" min={0} max={n - 1} value={i} onChange={(e) => { setPlaying(false); setTIdx(+e.target.value); }} />
    <span>t = {fmtSI(tran.t[i], 's')}</span>
  </div>;
}

export function setP(pr: Project, id: string, k: string, v: number | string | boolean): Project {
  return { ...pr, parts: pr.parts.map((p) => (p.id === id ? { ...p, p: { ...p.p, [k]: v } } : p)) };
}

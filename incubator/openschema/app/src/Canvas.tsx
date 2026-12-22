import { memo, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import type { Analysis, Block, End, Graphic, Issue, Item, Mark, Page, Selection, Sym, SymbolDef } from './api';
import {
  arcPath, blockLabels, type Box, distToSeg, endPos, graphicBox, hasSel, inBox, joinSel, normRot, type One, PAGE_H, PAGE_W, place, type Pt, route, type Sel, selection, shiftPage,
  snap, symbolBox, TEXT_STEP, textSize, toggleSel, wirePoints,
} from './model';
export type { Sel };

export type Tool = { k: 'select' } | { k: 'wire' } | { k: 'place'; symbol: string; rot: number }
  | { k: 'text' } | { k: 'line' } | { k: 'frame' } | { k: 'block'; block: Block };
const FINE = 2.5;

export interface CanvasApi { fit: () => void; zoomBy: (f: number) => void; center: (x: number, y: number) => void }

interface Props {
  page: Page;
  defs: Map<string, SymbolDef>;
  analysis: Analysis | null;
  sel: Sel;
  tool: Tool;
  flash: { x: number; y: number; n: number } | null;
  issues: Issue[];
  marks: Mark[];
  labels: { pin: (sym: string, pin: string) => string };
  onSelect: (s: Sel) => void;
  onMove: (s: Selection, dx: number, dy: number) => void;
  onResize: (id: string, patch: Record<string, number>) => void;
  onDraw: (k: 'text' | 'line' | 'frame', box: Box) => void;
  onBlock: (x: number, y: number) => void;
  onPlace: (symbol: string, x: number, y: number, rot: number) => void;
  onWire: (a: End, b: End) => void;
  onCursor: (p: Pt | null) => void;
  onZoom: (z: number) => void;
  apiRef: (a: CanvasApi) => void;
  ariaLabel: string;
}

const FONT = 1 / 0.718;

function ItemView({ it }: { it: Item }) {
  const cls = `os-l-${it.layer}`;
  switch (it.t) {
    case 'line': return <line className={cls} x1={it.x1} y1={it.y1} x2={it.x2} y2={it.y2} strokeWidth={it.w} />;
    case 'circle': return <circle className={`${cls}${it.fill ? ' os-fill' : ''}`} cx={it.cx} cy={it.cy} r={it.r} />;
    case 'arc': return <path className={cls} d={arcPath(it.cx, it.cy, it.r, it.a0, it.a1)} />;
    case 'text': return <text className={`${cls} os-text`} x={it.x} y={it.y} fontSize={it.h * FONT} transform={it.rot ? `rotate(${it.rot} ${it.x} ${it.y})` : undefined} textAnchor={it.al === 'C' ? 'middle' : it.al === 'R' ? 'end' : 'start'}>{it.s}</text>;
  }
}

const Decor = memo(function Decor({ items }: { items: Item[] }) {
  return <g className="os-decor">{items.map((it, i) => <ItemView key={i} it={it} />)}</g>;
});

export function SymbolGraphic({ s, def, className }: { s: Pick<Sym, 'x' | 'y' | 'rot'>; def: SymbolDef; className?: string }) {
  const texts = def.g.filter((g) => g.t === 't');
  return (
    <g className={className}>
      <g transform={`translate(${s.x} ${s.y}) rotate(${s.rot})`}>
        {def.g.map((g, i) => {
          const p = g.p;
          switch (g.t) {
            case 'l': return <line key={i} x1={p[0]} y1={p[1]} x2={p[2]} y2={p[3]} strokeWidth={g.w ?? 0.25} strokeDasharray={g.d ? '2 1.5' : undefined} />;
            case 'r': return <rect key={i} x={p[0]} y={p[1]} width={p[2]} height={p[3]} />;
            case 'c': return <circle key={i} cx={p[0]} cy={p[1]} r={p[2]} className={g.f ? 'os-fill' : undefined} />;
            case 'a': return <path key={i} d={arcPath(p[0], p[1], p[2], p[3], p[4])} />;
            case 'pl': return <polyline key={i} points={p.join(' ')} />;
            default: return null;
          }
        })}
      </g>
      {texts.map((g, i) => {
        const [x, y] = place(s, g.p[0], g.p[1]);
        return <text key={i} className="os-symtext" x={x} y={y} fontSize={(g.h ?? 2.5) * FONT} textAnchor={g.al === 'c' ? 'middle' : g.al === 'r' ? 'end' : 'start'}>{g.s}</text>;
      })}
    </g>
  );
}

export function GraphicView({ g, hit }: { g: Graphic; hit?: boolean }) {
  if (g.t === 'line') return <>
    {hit && <line className="os-gfxhit" x1={g.x} y1={g.y} x2={g.x2} y2={g.y2} />}
    <line x1={g.x} y1={g.y} x2={g.x2} y2={g.y2} strokeDasharray={g.dashed ? '2 1.5' : undefined} />
  </>;
  const b = graphicBox(g);
  if (g.t === 'frame') return <>
    {hit && <rect className="os-gfxhit" x={b[0]} y={b[1]} width={b[2] - b[0]} height={b[3] - b[1]} />}
    <rect x={b[0]} y={b[1]} width={b[2] - b[0]} height={b[3] - b[1]} strokeDasharray="2 1.5" />
    <text className="os-frametitle" x={b[0] + 1} y={b[1] - 1.2} fontSize={2.5 * FONT}>{g.title.split('\n')[0]}</text>
  </>;
  const h = textSize(g.size);
  return <>
    {hit && <rect className="os-hit" x={b[0]} y={b[1]} width={b[2] - b[0]} height={b[3] - b[1]} />}
    <g transform={normRot(g.rot) ? `rotate(${normRot(g.rot)} ${g.x} ${g.y})` : undefined}>
      {g.text.split('\n').map((l, i) => <text key={i} x={g.x} y={g.y + i * h * TEXT_STEP} fontSize={h * FONT}>{l}</text>)}
    </g>
  </>;
}

export function BlockGraphic({ block, defs, names }: { block: Block; defs: Map<string, SymbolDef>; names?: Map<string, string> }) {
  return <>
    {block.graphics.map((g) => <g key={g.id} className="os-gfx"><GraphicView g={g} /></g>)}
    {block.wires.map((w) => { const p = wirePoints(block, w, defs); return p && <g key={w.id} className="os-wire"><polyline points={p.map((q) => q.join(',')).join(' ')} /></g>; })}
    {block.symbols.map((s) => { const d = defs.get(s.symbol); return d && <SymbolGraphic key={s.id} s={s} def={d} className="os-sym" />; })}
    {names && blockLabels(block, defs, names).map((l, i) => <text key={i} className="os-symtext" x={l.x} y={l.y} fontSize={2.5 * FONT} textAnchor={l.mid ? 'middle' : 'start'}>{l.s}</text>)}
  </>;
}

export function Canvas(props: Props) {
  const { page, defs, analysis, sel, tool, flash, issues, marks } = props;
  const wrap = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState({ w: 800, h: 600 });
  const [view, setView] = useState({ zoom: 2, x: -10, y: -10 });
  const [cursor, setCursor] = useState<Pt | null>(null);
  const [drag, setDrag] = useState<{ s: Selection; at: Pt; ox: number; oy: number; g: number; dx: number; dy: number; moved: boolean } | null>(null);
  const [handle, setHandle] = useState<{ id: string; kx: string; ky: string; patch: Record<string, number> } | null>(null);
  const [area, setArea] = useState<{ k: 'line' | 'frame' | 'marquee'; a: Pt; b: Pt } | null>(null);
  const [pan, setPan] = useState<{ cx: number; cy: number; x: number; y: number } | null>(null);
  const [start, setStart] = useState<End | null>(null);
  const [hoverPin, setHoverPin] = useState<string | null>(null);
  const space = useRef(false);
  const fitted = useRef<string>('');

  useLayoutEffect(() => {
    const el = wrap.current;
    if (!el) return;
    const ro = new ResizeObserver(() => setSize({ w: el.clientWidth || 800, h: el.clientHeight || 600 }));
    ro.observe(el);
    setSize({ w: el.clientWidth || 800, h: el.clientHeight || 600 });
    return () => ro.disconnect();
  }, []);

  const fit = useCallback(() => {
    const zoom = Math.max(0.2, Math.min(size.w / (PAGE_W + 16), size.h / (PAGE_H + 16)));
    setView({ zoom, x: PAGE_W / 2 - size.w / zoom / 2, y: PAGE_H / 2 - size.h / zoom / 2 });
  }, [size]);
  useEffect(() => {
    if (fitted.current !== `${page.id}:${size.w}x${size.h}`) { fit(); fitted.current = `${page.id}:${size.w}x${size.h}`; }
  }, [page.id, size, fit]);
  useEffect(() => { props.onZoom(view.zoom); }, [view.zoom]);
  useEffect(() => { setStart(null); setArea(null); setHandle(null); setDrag(null); }, [page.id, tool.k]);

  const zoomAt = useCallback((f: number, px?: number, py?: number) => {
    setView((v) => {
      const zoom = Math.max(0.3, Math.min(40, v.zoom * f));
      const ax = px ?? size.w / 2;
      const ay = py ?? size.h / 2;
      const mx = v.x + ax / v.zoom;
      const my = v.y + ay / v.zoom;
      return { zoom, x: mx - ax / zoom, y: my - ay / zoom };
    });
  }, [size]);
  useEffect(() => {
    props.apiRef({
      fit,
      zoomBy: (f) => zoomAt(f),
      center: (x, y) => setView((v) => ({ ...v, x: x - size.w / v.zoom / 2, y: y - size.h / v.zoom / 2 })),
    });
  });

  useEffect(() => {
    const down = (e: KeyboardEvent) => { if (e.code === 'Space' && !(e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement)) space.current = true; if (e.key === 'Escape') { setStart(null); setArea(null); } };
    const up = (e: KeyboardEvent) => { if (e.code === 'Space') space.current = false; };
    window.addEventListener('keydown', down);
    window.addEventListener('keyup', up);
    return () => { window.removeEventListener('keydown', down); window.removeEventListener('keyup', up); };
  }, []);

  const toMm = (e: { clientX: number; clientY: number }): Pt => {
    const r = wrap.current!.getBoundingClientRect();
    return [view.x + (e.clientX - r.left) / view.zoom, view.y + (e.clientY - r.top) / view.zoom];
  };

  const shownPage = useMemo(() => {
    const p = drag?.moved ? shiftPage(page, drag.s, drag.dx, drag.dy) : page;
    return handle ? { ...p, graphics: p.graphics?.map((g) => (g.id === handle.id ? { ...g, ...handle.patch } as Graphic : g)) } : p;
  }, [page, drag, handle]);
  const shown = shownPage.symbols;
  const wires = useMemo(() => shownPage.wires.map((w) => ({ w, pts: wirePoints(shownPage, w, defs) })), [shownPage, defs]);
  const selNet = useMemo(() => {
    if (!analysis || sel?.k !== 'wire') return null;
    const n = analysis.wire_net[sel.id];
    return n === undefined ? null : n;
  }, [analysis, sel]);

  const hitPin = (target: EventTarget | null): End | null => {
    const el = (target as Element | null)?.closest?.('[data-pin]');
    if (!el) return null;
    const [sym, pin] = (el.getAttribute('data-pin') ?? '').split('|');
    return { sym, pin };
  };

  const onDown = (e: React.PointerEvent) => {
    const m = toMm(e);
    (e.currentTarget as Element).setPointerCapture?.(e.pointerId);
    if (e.button === 1 || (e.button === 0 && space.current)) {
      setPan({ cx: e.clientX, cy: e.clientY, x: view.x, y: view.y });
      return;
    }
    if (e.button !== 0) return;
    if (tool.k === 'place') {
      props.onPlace(tool.symbol, snap(m[0]), snap(m[1]), tool.rot);
      return;
    }
    if (tool.k === 'wire') {
      const pin = hitPin(e.target);
      const end: End = pin ?? { x: snap(m[0]), y: snap(m[1]) };
      if (!start) setStart(end);
      else { props.onWire(start, end); setStart(null); }
      return;
    }
    if (tool.k === 'block') { props.onBlock(snap(m[0]), snap(m[1])); return; }
    if (tool.k === 'text') { props.onDraw('text', [snap(m[0], FINE), snap(m[1], FINE), 0, 0]); return; }
    if (tool.k === 'line' || tool.k === 'frame') {
      const a: Pt = [snap(m[0], FINE), snap(m[1], FINE)];
      setArea({ k: tool.k, a, b: a });
      return;
    }
    const pick = (o: One, at: Pt, g: number) => {
      if (e.shiftKey) { props.onSelect(toggleSel(sel, o)); return; }
      const keep = sel?.k === 'multi' && hasSel(sel, o);
      const s: Sel = keep ? sel : o;
      if (!keep) props.onSelect(o);
      if (keep || o.k !== 'wire') setDrag({ s: selection(s), at, ox: m[0] - at[0], oy: m[1] - at[1], g, dx: 0, dy: 0, moved: false });
    };
    const el = e.target as Element;
    const hd = el.closest?.('[data-handle]');
    if (hd) {
      const [id, kx, ky] = hd.getAttribute('data-handle')!.split('|');
      setHandle({ id, kx, ky, patch: {} });
      return;
    }
    const symEl = el.closest?.('[data-sym]');
    if (symEl) {
      const id = symEl.getAttribute('data-sym')!;
      const s = page.symbols.find((q) => q.id === id)!;
      pick({ k: 'sym', id }, [s.x, s.y], 5);
      return;
    }
    let best: { id: string; d: number } | null = null;
    for (const { w, pts } of wires) {
      if (!pts) continue;
      for (let i = 0; i + 1 < pts.length; i++) {
        const d = distToSeg(m, pts[i], pts[i + 1]);
        if (d < 1.5 && (!best || d < best.d)) best = { id: w.id, d };
      }
    }
    if (best) { const o: Pt = [snap(m[0]), snap(m[1])]; pick({ k: 'wire', id: best.id }, o, 5); return; }
    const gfxEl = el.closest?.('[data-gfx]');
    if (gfxEl) {
      const id = gfxEl.getAttribute('data-gfx')!;
      const g = page.graphics?.find((q) => q.id === id);
      const only = !(sel?.k === 'multi' && hasSel(sel, { k: 'gfx', id }) && (sel.symbols.length || sel.wires.length));
      if (g) { pick({ k: 'gfx', id }, [g.x, g.y], only ? FINE : 5); return; }
    }
    if (e.shiftKey) { setArea({ k: 'marquee', a: m, b: m }); return; }
    props.onSelect(null);
    setPan({ cx: e.clientX, cy: e.clientY, x: view.x, y: view.y });
  };

  const onMove = (e: React.PointerEvent) => {
    const m = toMm(e);
    setCursor(m);
    props.onCursor(m);
    if (pan) {
      setView((v) => ({ ...v, x: pan.x - (e.clientX - pan.cx) / v.zoom, y: pan.y - (e.clientY - pan.cy) / v.zoom }));
      return;
    }
    if (area) { setArea({ ...area, b: area.k === 'marquee' ? m : [snap(m[0], FINE), snap(m[1], FINE)] }); return; }
    if (handle) {
      const g = page.graphics?.find((q) => q.id === handle.id);
      const [x, y] = [snap(m[0], FINE), snap(m[1], FINE)];
      if (g?.t === 'line') setHandle({ ...handle, patch: handle.kx === 'a' ? { x, y } : { x2: x, y2: y } });
      else if (g?.t === 'frame') {
        const b = graphicBox(g);
        const x0 = handle.kx === 'l' ? Math.min(x, b[2] - 5) : b[0];
        const x1 = handle.kx === 'r' ? Math.max(x, b[0] + 5) : b[2];
        const y0 = handle.ky === 't' ? Math.min(y, b[3] - 5) : b[1];
        const y1 = handle.ky === 'b' ? Math.max(y, b[1] + 5) : b[3];
        setHandle({ ...handle, patch: { x: x0, y: y0, w: x1 - x0, h: y1 - y0 } });
      }
      return;
    }
    if (drag) {
      const dx = snap(m[0] - drag.ox, drag.g) - drag.at[0];
      const dy = snap(m[1] - drag.oy, drag.g) - drag.at[1];
      const far = drag.moved || Math.hypot(m[0] - drag.ox - drag.at[0], m[1] - drag.oy - drag.at[1]) >= drag.g / 2;
      if (far && (dx !== drag.dx || dy !== drag.dy || !drag.moved)) setDrag({ ...drag, dx, dy, moved: true });
    }
    const pin = hitPin(e.target);
    setHoverPin(pin && 'sym' in pin ? `${pin.sym}|${pin.pin}` : null);
  };

  const onUp = () => {
    if (drag?.moved && (drag.dx || drag.dy)) props.onMove(drag.s, drag.dx, drag.dy);
    if (handle && Object.keys(handle.patch).length) props.onResize(handle.id, handle.patch);
    if (area) {
      const b: Box = [...area.a, ...area.b];
      if (area.k === 'marquee') props.onSelect(joinSel(sel, inBox(page, b, defs)));
      else if (area.k === 'line' ? area.a[0] !== area.b[0] || area.a[1] !== area.b[1] : area.a[0] !== area.b[0] && area.a[1] !== area.b[1]) props.onDraw(area.k, b);
    }
    setArea(null);
    setHandle(null);
    setDrag(null);
    setPan(null);
  };

  const onWheel = (e: React.WheelEvent) => {
    const r = wrap.current!.getBoundingClientRect();
    zoomAt(e.deltaY < 0 ? 1.15 : 1 / 1.15, e.clientX - r.left, e.clientY - r.top);
  };

  const vb = `${view.x} ${view.y} ${size.w / view.zoom} ${size.h / view.zoom}`;
  const showPins = tool.k === 'wire';
  const startPt = start ? endPos(shownPage, start, defs) : null;
  const ghostDef = tool.k === 'place' ? defs.get(tool.symbol) : undefined;
  const cur = cursor ? ([snap(cursor[0]), snap(cursor[1])] as Pt) : null;
  const items = analysis?.page === page.id ? analysis.items ?? [] : [];
  const chosen = selection(sel);
  const boxes: Box[] = [
    ...shown.flatMap((s) => { const d = chosen.symbols.includes(s.id) && defs.get(s.symbol); return d ? [symbolBox(s, d)] : []; }),
    ...(shownPage.graphics ?? []).filter((g) => chosen.graphics.includes(g.id)).map((g): Box => { const b = graphicBox(g); return [b[0] - 0.8, b[1] - 0.8, b[2] + 0.8, b[3] + 0.8]; }),
  ];
  const selGfx = sel?.k === 'gfx' ? shownPage.graphics?.find((g) => g.id === sel.id) : undefined;
  const handles: [string, number, number][] = !selGfx || tool.k !== 'select' ? [] : selGfx.t === 'line' ? [['a|', selGfx.x, selGfx.y], ['b|', selGfx.x2, selGfx.y2]]
    : selGfx.t === 'frame' ? (['l|t', 'r|t', 'l|b', 'r|b'] as const).map((k) => { const b = graphicBox(selGfx); return [k, k[0] === 'l' ? b[0] : b[2], k[2] === 't' ? b[1] : b[3]]; }) : [];
  const fine = tool.k === 'text' || tool.k === 'line' || tool.k === 'frame';
  const curFine = cursor && fine ? ([snap(cursor[0], FINE), snap(cursor[1], FINE)] as Pt) : cur;

  return (
    <div ref={wrap} className={`os-canvas os-tool-${tool.k}${pan ? ' os-panning' : ''}`} onWheel={onWheel}>
      <svg role="img" aria-label={props.ariaLabel} viewBox={vb} width={size.w} height={size.h} onPointerDown={onDown} onPointerMove={onMove} onPointerUp={onUp}
        onPointerLeave={() => { setCursor(null); props.onCursor(null); }} onContextMenu={(e) => e.preventDefault()} data-zoom={view.zoom.toFixed(2)}>
        <defs>
          <pattern id="os-grid" width="5" height="5" patternUnits="userSpaceOnUse"><circle cx="0" cy="0" r={Math.min(0.35, 1.2 / view.zoom)} className="os-griddot" /></pattern>
        </defs>
        <rect className="os-paper" x="0" y="0" width={PAGE_W} height={PAGE_H} />
        {view.zoom > 1.2 && <rect x="10" y="15" width="400" height="247" fill="url(#os-grid)" pointerEvents="none" />}
        <Decor items={items} />
        <g className="os-gfxs">
          {(shownPage.graphics ?? []).map((g) => <g key={g.id} data-gfx={g.id} data-kind={g.t} className={`os-gfx${hasSel(sel, { k: 'gfx', id: g.id }) ? ' os-sel' : ''}`}><GraphicView g={g} hit /></g>)}
        </g>
        <g className="os-wires">
          {wires.map(({ w, pts }) => pts && (
            <g key={w.id} data-wire={w.id} className={`os-wire${hasSel(sel, { k: 'wire', id: w.id }) ? ' os-sel' : ''}${selNet !== null && analysis?.wire_net[w.id] === selNet ? ' os-net' : ''}`}>
              <polyline points={pts.map((p) => p.join(',')).join(' ')} />
              {(['a', 'b'] as const).map((k) => { const e = w[k]; return 'x' in e ? <circle key={k} className="os-free" cx={e.x} cy={e.y} r={0.8} /> : null; })}
            </g>
          ))}
        </g>
        <g className="os-symbols">
          {shown.map((s) => {
            const d = defs.get(s.symbol);
            if (!d) return <g key={s.id} data-sym={s.id}><rect className="os-unknown" x={s.x - 5} y={s.y - 5} width={10} height={10} /></g>;
            const b = symbolBox(s, d);
            return (
              <g key={s.id} data-sym={s.id} data-symbol={s.symbol} className="os-sym">
                <rect className="os-hit" x={b[0]} y={b[1]} width={b[2] - b[0]} height={b[3] - b[1]} />
                <SymbolGraphic s={s} def={d} />
                {(showPins || sel?.k === 'sym' && sel.id === s.id) && d.pins.map((p) => {
                  const [x, y] = place(s, p.x, p.y);
                  const key = `${s.id}|${p.n}`;
                  return <circle key={p.n} data-pin={key} className={`os-pin${hoverPin === key ? ' os-hover' : ''}`} cx={x} cy={y} r={showPins ? 1.4 : 0.7}><title>{props.labels.pin(s.id, p.n)}</title></circle>;
                })}
              </g>
            );
          })}
        </g>
        {marks.map((m, i) => (
          <g key={i} className={`os-mark os-mark-${m.change}`} data-mark={m.change}>
            <polyline points={m.pts.map((p) => p.join(',')).join(' ')} />
            {m.pts[0] && <text x={m.pts[0][0] - 0.6} y={m.pts[0][1] - 0.6} fontSize={3 * FONT} textAnchor="end">{m.change === 'added' ? '+' : m.change === 'removed' ? '–' : '~'}</text>}
          </g>
        ))}
        {boxes.map((b, i) => <rect key={i} className="os-selbox" x={b[0]} y={b[1]} width={b[2] - b[0]} height={b[3] - b[1]} />)}
        {handles.map(([k, x, y]) => <rect key={k} className="os-handle" data-handle={`${selGfx!.id}|${k}`} x={x - 1.2} y={y - 1.2} width={2.4} height={2.4} />)}
        {issues.map((i, k) => <circle key={k} className={`os-issue os-${i.severity}`} cx={i.x} cy={i.y} r={2.2}><title>{i.code}</title></circle>)}
        {ghostDef && cur && <SymbolGraphic s={{ x: cur[0], y: cur[1], rot: tool.k === 'place' ? tool.rot : 0 }} def={ghostDef} className="os-ghost" />}
        {tool.k === 'block' && cur && <g className="os-ghost" transform={`translate(${cur[0]} ${cur[1]})`}><BlockGraphic block={tool.block} defs={defs} /></g>}
        {area && (area.k === 'line' ? <line className="os-rubber" x1={area.a[0]} y1={area.a[1]} x2={area.b[0]} y2={area.b[1]} />
          : <rect className="os-rubber" x={Math.min(area.a[0], area.b[0])} y={Math.min(area.a[1], area.b[1])} width={Math.abs(area.b[0] - area.a[0])} height={Math.abs(area.b[1] - area.a[1])} />)}
        {startPt && cur && <polyline className="os-rubber" points={route(startPt, cur).map((p) => p.join(',')).join(' ')} />}
        {flash && <circle key={flash.n} className="os-flash" cx={flash.x} cy={flash.y} r={6} />}
        {curFine && tool.k !== 'select' && <g className="os-cross"><line x1={curFine[0] - 2} y1={curFine[1]} x2={curFine[0] + 2} y2={curFine[1]} /><line x1={curFine[0]} y1={curFine[1] - 2} x2={curFine[0]} y2={curFine[1] + 2} /></g>}
      </svg>
    </div>
  );
}

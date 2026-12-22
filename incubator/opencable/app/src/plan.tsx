import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { api, type Segment } from './api';
import { useApp } from './ctx';
import { fillClass, fitView, gridStep, routePoints, snap, toScreen, toWorld, zoomAt, type ViewBox } from './model';
import { Icon } from './ui';

export type Tool = 'select' | 'node' | 'segment';

export function PlanView({ cable, onCursor }: { cable: string | null; onCursor: (p: { x: number; y: number } | null) => void }) {
  const c = useApp();
  const { snap: s, ix, t, sel } = c;
  const p = s.project;
  const ref = useRef<HTMLDivElement>(null);
  const svgRef = useRef<SVGSVGElement>(null);
  const [size, setSize] = useState({ w: 0, h: 0 });
  const [vb, setVb] = useState<ViewBox | null>(null);
  const [tool, setTool] = useState<Tool>('select');
  const [first, setFirst] = useState<string | null>(null);
  const [drag, setDrag] = useState<{ id: string; x: number; y: number; sx: number; sy: number; moved: boolean } | null>(null);
  const pan = useRef<{ sx: number; sy: number; ox: number; oy: number } | null>(null);

  const pts = useMemo(() => [...p.nodes, ...p.equipment].map((n) => ({ x: n.x, y: n.y })), [p.nodes, p.equipment]);
  const fit = useCallback(() => { if (size.w) setVb(fitView(pts, size.w, size.h)); }, [pts, size]);

  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const ro = new ResizeObserver(() => setSize({ w: el.clientWidth, h: el.clientHeight }));
    ro.observe(el);
    setSize({ w: el.clientWidth, h: el.clientHeight });
    return () => ro.disconnect();
  }, []);
  useEffect(() => { if (!vb && size.w > 0) fit(); }, [size, vb, fit]);
  const empty = pts.length === 0;
  useEffect(() => { setVb(null); }, [s.path, p.name, empty]);

  useEffect(() => {
    const el = svgRef.current;
    if (!el) return;
    const wheel = (e: WheelEvent) => {
      e.preventDefault();
      const r = el.getBoundingClientRect();
      setVb((v) => (v ? zoomAt(v, e.clientX - r.left, e.clientY - r.top, e.deltaY < 0 ? 1.15 : 1 / 1.15) : v));
    };
    el.addEventListener('wheel', wheel, { passive: false });
    return () => el.removeEventListener('wheel', wheel);
  }, []);

  const defaultZ = () => {
    const n = sel?.kind === 'node' ? ix.nodes.get(sel.id) : undefined;
    return n?.z ?? p.nodes[p.nodes.length - 1]?.z ?? 3;
  };

  const local = (e: React.PointerEvent | React.MouseEvent) => {
    const r = svgRef.current!.getBoundingClientRect();
    return { sx: e.clientX - r.left, sy: e.clientY - r.top };
  };

  const addSegment = async (a: string, b: string) => {
    const last = sel?.kind === 'segment' ? p.segments.find((x) => x.id === sel.id) : p.segments[p.segments.length - 1];
    const seg: Segment = {
      id: '', name: '', from: a, to: b, kind: last?.kind ?? 'tray', width_mm: last?.width_mm ?? 200, height_mm: last?.height_mm ?? 60,
      max_fill_percent: null, allowed: [], compartments: [],
    };
    const r = await c.run(api.upsertSegment(seg), t('segmentAdded'));
    if (r) c.setSel({ kind: 'segment', id: r.result as string });
  };

  const onBgDown = async (e: React.PointerEvent) => {
    if (!vb || e.button === 2) return;
    const { sx, sy } = local(e);
    if (tool === 'node' && e.button === 0) {
      const w = toWorld(vb, sx, sy);
      const r = await c.run(api.upsertNode({ id: '', name: '', x: snap(w.x), y: snap(w.y), z: defaultZ() }), t('nodeAdded'));
      if (r) c.setSel({ kind: 'node', id: r.result as string });
      return;
    }
    if (tool === 'segment') setFirst(null);
    if (tool === 'select' && e.button === 0 && !e.shiftKey) c.setSel(null);
    pan.current = { sx, sy, ox: vb.ox, oy: vb.oy };
    (e.currentTarget as Element).setPointerCapture(e.pointerId);
  };

  const onMove = (e: React.PointerEvent) => {
    if (!vb) return;
    const { sx, sy } = local(e);
    const w = toWorld(vb, sx, sy);
    onCursor(w);
    if (pan.current) {
      const pn = pan.current;
      setVb({ ...vb, ox: pn.ox + sx - pn.sx, oy: pn.oy + sy - pn.sy });
    } else if (drag) {
      const moved = drag.moved || Math.hypot(sx - drag.sx, sy - drag.sy) > 3;
      setDrag({ ...drag, x: snap(w.x), y: snap(w.y), moved });
    }
  };

  const onUp = async () => {
    pan.current = null;
    if (drag) {
      const d = drag;
      setDrag(null);
      const n = ix.nodes.get(d.id);
      if (d.moved && n && (n.x !== d.x || n.y !== d.y)) {
          await c.run(api.upsertNode({ ...n, x: d.x, y: d.y }), t('nodeMoved'));
      }
    }
  };

  const onNodeDown = (e: React.PointerEvent, id: string) => {
    e.stopPropagation();
    if (!vb || e.button !== 0) return;
    if (tool === 'segment') {
      if (!first) setFirst(id);
      else if (first !== id) { void addSegment(first, id); setFirst(null); }
      return;
    }
    c.setSel({ kind: 'node', id });
    if (tool === 'select') {
      const { sx, sy } = local(e);
      const n = ix.nodes.get(id)!;
      setDrag({ id, x: n.x, y: n.y, sx, sy, moved: false });
      svgRef.current?.setPointerCapture(e.pointerId);
    }
  };

  const onKey = (e: React.KeyboardEvent) => {
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    const k = e.key.toLowerCase();
    if (k === 'v') setTool('select');
    else if (k === 'n') setTool('node');
    else if (k === 's') setTool('segment');
    else if (k === 'f') fit();
    else if (k === '+' || k === '=') setVb((v) => (v ? zoomAt(v, size.w / 2, size.h / 2, 1.25) : v));
    else if (k === '-') setVb((v) => (v ? zoomAt(v, size.w / 2, size.h / 2, 0.8) : v));
    else if (k === 'escape') { setFirst(null); setTool('select'); }
    else return;
    e.preventDefault();
  };

  const view = vb ?? { scale: 10, ox: 0, oy: 0 };
  const grid = useMemo(() => {
    if (!size.w) return [];
    const st = gridStep(view.scale);
    const a = toWorld(view, 0, size.h);
    const b = toWorld(view, size.w, 0);
    const lines: { k: string; x1: number; y1: number; x2: number; y2: number; major: boolean }[] = [];
    const maxLines = 400;
    for (let x = Math.floor(a.x / st) * st; x <= b.x && lines.length < maxLines; x += st) {
      const sx = toScreen(view, x, 0).x;
      lines.push({ k: `x${x.toFixed(3)}`, x1: sx, y1: 0, x2: sx, y2: size.h, major: Math.abs(Math.round(x / st) % 5) === 0 });
    }
    for (let y = Math.floor(a.y / st) * st; y <= b.y && lines.length < maxLines * 2; y += st) {
      const sy = toScreen(view, 0, y).y;
      lines.push({ k: `y${y.toFixed(3)}`, x1: 0, y1: sy, x2: size.w, y2: sy, major: Math.abs(Math.round(y / st) % 5) === 0 });
    }
    return lines;
  }, [view, size]);

  const pos = (id: string) => {
    if (drag && drag.id === id) return toScreen(view, drag.x, drag.y);
    const n = ix.nodes.get(id);
    return n ? toScreen(view, n.x, n.y) : null;
  };
  const hl = cable ? p.cables.find((x) => x.id === cable) : undefined;
  const hlRoute = hl ? ix.routes.get(hl.id) : undefined;
  const hlSegs = new Set(hlRoute?.steps.map((x) => x.segment) ?? []);
  const routePts = hl ? routePoints(hl, hlRoute, ix).map((q) => toScreen(view, q.x, q.y)) : [];
  const showLabels = view.scale > 9;

  return (
    <div className="oc-plan" ref={ref} tabIndex={0} onKeyDown={onKey} aria-label={t('view.plan')} data-tool={tool}>
      <svg ref={svgRef} className="oc-plan-svg" width={size.w} height={size.h} onPointerDown={onBgDown} onPointerMove={onMove} onPointerUp={onUp}
        onPointerLeave={() => onCursor(null)} role="img" aria-label={t('planAria', { n: p.segments.length })}>
        <g className="oc-grid">{grid.map((g) => <line key={g.k} x1={g.x1} y1={g.y1} x2={g.x2} y2={g.y2} className={g.major ? 'oc-major' : undefined} />)}</g>
        <g>
          {p.segments.map((sg) => {
            const a = pos(sg.from);
            const b = pos(sg.to);
            if (!a || !b) return null;
            const ld = ix.loads.get(sg.id);
            const w = Math.max(2, Math.min(16, (sg.width_mm / 1000) * view.scale));
            const selected = sel?.kind === 'segment' && sel.id === sg.id;
            const na = ix.nodes.get(sg.from)!;
            const nb = ix.nodes.get(sg.to)!;
            const vertical = Math.abs(na.z - nb.z) > 0.01;
            return (
              <g key={sg.id} className={`oc-seg ${fillClass(ld?.state)}${selected ? ' oc-selected' : ''}${hlSegs.has(sg.id) ? ' oc-on-route' : ''}${sg.kind === 'conduit' ? ' oc-conduit' : ''}${vertical ? ' oc-vertical' : ''}`}
                onPointerDown={(e) => { e.stopPropagation(); if (tool === 'select' && e.button === 0) c.setSel({ kind: 'segment', id: sg.id }); }}>
                {selected && <line x1={a.x} y1={a.y} x2={b.x} y2={b.y} className="oc-seg-sel" strokeWidth={w + 6} />}
                <line x1={a.x} y1={a.y} x2={b.x} y2={b.y} className="oc-seg-line" strokeWidth={w} data-seg={sg.id} />
                <line x1={a.x} y1={a.y} x2={b.x} y2={b.y} className="oc-seg-hit" strokeWidth={Math.max(w, 12)} />
                {showLabels && view.scale > 18 && <text x={(a.x + b.x) / 2} y={(a.y + b.y) / 2 - w / 2 - 4} className="oc-seg-label">{sg.name || sg.id}{ld && ld.cables ? ` · ${c.num(Math.max(ld.fill_percent, ...ld.compartments.map((x) => x.fill_percent)), 0)}%` : ''}</text>}
              </g>
            );
          })}
        </g>
        <g>
          {p.segments.map((sg) => {
            const ld = ix.loads.get(sg.id);
            if (!ld?.conflict) return null;
            const a = pos(sg.from);
            const b = pos(sg.to);
            if (!a || !b) return null;
            return (
              <g key={sg.id} className="oc-conflict" data-conflict={sg.id} onPointerDown={(e) => { e.stopPropagation(); c.setSel({ kind: 'segment', id: sg.id }); }}>
                <title>{t('conflictMark')}</title>
                <circle cx={(a.x + b.x) / 2} cy={(a.y + b.y) / 2} r={8} />
                <path d={`M${(a.x + b.x) / 2 - 4} ${(a.y + b.y) / 2 - 4}l8 8m0 -8l-8 8`} />
              </g>
            );
          })}
        </g>
        {routePts.length > 1 && (
          <g className="oc-route" data-route={hl?.id}>
            <polyline points={routePts.map((q) => `${q.x},${q.y}`).join(' ')} />
            <circle cx={routePts[0].x} cy={routePts[0].y} r={5} />
            <circle cx={routePts[routePts.length - 1].x} cy={routePts[routePts.length - 1].y} r={5} />
          </g>
        )}
        <g>
          {p.equipment.map((e) => {
            const q = toScreen(view, e.x, e.y);
            const selected = sel?.kind === 'equipment' && sel.id === e.id;
            return (
              <g key={e.id} className={`oc-eq${selected ? ' oc-selected' : ''}`} data-eq={e.id} transform={`translate(${q.x},${q.y})`}
                onPointerDown={(ev) => { ev.stopPropagation(); if (ev.button === 0) c.setSel({ kind: 'equipment', id: e.id }); }}>
                <rect x={-5} y={-5} width={10} height={10} transform="rotate(45)" />
                {(view.scale > 18 || selected) && <text x={8} y={4}>{e.tag}</text>}
              </g>
            );
          })}
        </g>
        <g>
          {p.nodes.map((n) => {
            const q = pos(n.id)!;
            const selected = sel?.kind === 'node' && sel.id === n.id;
            return (
              <g key={n.id} className={`oc-node${selected ? ' oc-selected' : ''}${first === n.id ? ' oc-first' : ''}`} transform={`translate(${q.x},${q.y})`}
                onPointerDown={(e) => onNodeDown(e, n.id)} data-node={n.id}>
                <rect x={-4} y={-4} width={8} height={8} />
                {showLabels && n.name && <text x={7} y={-6}>{n.name}</text>}
              </g>
            );
          })}
        </g>
      </svg>
      <div className="oc-plan-tools" role="toolbar" aria-label={t('planTools')}>
        <button className="ou-icon-btn" aria-pressed={tool === 'select'} aria-label={t('tool.select')} title={`${t('tool.select')} (V)`} onClick={() => setTool('select')}><Icon name="cursor" /></button>
        <button className="ou-icon-btn" aria-pressed={tool === 'node'} aria-label={t('tool.node')} title={`${t('tool.node')} (N)`} onClick={() => setTool('node')}><Icon name="nodeadd" /></button>
        <button className="ou-icon-btn" aria-pressed={tool === 'segment'} aria-label={t('tool.segment')} title={`${t('tool.segment')} (S)`} onClick={() => { setTool('segment'); setFirst(null); }}><Icon name="segadd" /></button>
        <span className="oc-tsep" />
        <button className="ou-icon-btn" aria-label={t('zoomIn')} title={`${t('zoomIn')} (+)`} onClick={() => setVb((v) => (v ? zoomAt(v, size.w / 2, size.h / 2, 1.25) : v))}><Icon name="plus" /></button>
        <button className="ou-icon-btn" aria-label={t('zoomOut')} title={`${t('zoomOut')} (-)`} onClick={() => setVb((v) => (v ? zoomAt(v, size.w / 2, size.h / 2, 0.8) : v))}><Icon name="minus" /></button>
        <button className="ou-icon-btn" aria-label={t('fit')} title={`${t('fit')} (F)`} onClick={fit}><Icon name="fit" /></button>
      </div>
      {tool !== 'select' && <div className="oc-plan-hint" role="status">{tool === 'node' ? t('hint.node') : first ? t('hint.segment2', { n: ix.nodes.get(first)?.name || first }) : t('hint.segment1')}</div>}
      <div className="oc-legend" aria-label={t('legend')}>
        <span><i className="oc-sw oc-fill-empty" />{t('legend.empty')}</span>
        <span><i className="oc-sw oc-fill-ok" />{t('legend.ok', { w: c.num(p.settings.warn_fill_percent) })}</span>
        <span><i className="oc-sw oc-fill-warn" />{t('legend.warn')}</span>
        <span><i className="oc-sw oc-fill-over" />{t('legend.over')}</span>
        <span><i className="oc-sw oc-sw-conflict" />{t('legend.conflict')}</span>
        <span><i className="oc-sw oc-sw-route" />{t('legend.route')}</span>
        <span className="oc-scale">{t('scale', { v: c.num(view.scale, view.scale < 10 ? 1 : 0) })}</span>
      </div>
      {!p.nodes.length && !p.equipment.length && (
        <div className="ou-empty oc-plan-empty">
          <b>{t('emptyPlan')}</b>
          <span>{t('emptyPlanHint')}</span>
        </div>
      )}
    </div>
  );
}

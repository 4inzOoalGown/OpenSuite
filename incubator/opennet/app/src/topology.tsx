import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { api, type Topology } from './api';
import { Dot, Empty, Frame, KV, useC } from './common';
import type { Key } from './i18n';
import { layout, NODE_H, NODE_W, type Placed } from './model';
import { Icon } from './ui';

type View = { x: number; y: number; k: number };

export function TopologyView() {
  const c = useC();
  const { t } = c;
  const [topo, setTopo] = useState<Topology | null>(null);
  const [sel, setSel] = useState<string | null>(null);
  const [v, setV] = useState<View>({ x: 0, y: 0, k: 1 });
  const box = useRef<HTMLDivElement>(null);
  const drag = useRef<{ x: number; y: number; vx: number; vy: number } | null>(null);
  const load = useCallback(async () => { try { setTopo(await api.topology()); } catch (e) { c.fail(e); } }, [c.fail]);
  useEffect(() => { void load(); }, [load]);
  const L = useMemo(() => (topo ? layout(topo.nodes, topo.edges) : null), [topo]);
  const byId = useMemo(() => new Map((L?.nodes ?? []).map((n) => [n.id, n])), [L]);
  const fit = useCallback(() => {
    const el = box.current;
    if (!el || !L) return;
    const w = el.clientWidth, h = el.clientHeight;
    const k = Math.max(0.3, Math.min(1.5, Math.min(w / L.width, h / L.height)));
    setV({ k, x: (w - L.width * k) / 2, y: (h - L.height * k) / 2 });
  }, [L]);
  useEffect(() => { fit(); }, [fit]);
  const zoom = (f: number, cx?: number, cy?: number) => {
    const el = box.current;
    if (!el) return;
    const px = cx ?? el.clientWidth / 2, py = cy ?? el.clientHeight / 2;
    setV((o) => {
      const k = Math.max(0.3, Math.min(3, o.k * f));
      return { k, x: px - ((px - o.x) / o.k) * k, y: py - ((py - o.y) / o.k) * k };
    });
  };
  const lab = (n: Placed) => n.label || t(`node.${n.kind}` as Key);
  const q = c.q.trim().toLowerCase();
  const hit = (n: Placed) => !!q && `${lab(n)} ${n.ip ?? ''}`.toLowerCase().includes(q);
  const node = sel ? byId.get(sel) ?? null : null;
  const links = node && topo ? topo.edges.filter((e) => e.from === node.id || e.to === node.id) : [];
  const details = node ? (
    <div className="on-dbody">
      <div className="on-dhead"><Dot up={node.up} /><b>{lab(node)}</b></div>
      <div className="ou-props on-props">
        <KV k={t('col.type')}>{node.roles.map((r) => t(`node.${r}` as Key)).join(', ')}</KV>
        <KV k={t('col.ip')} mono>{node.ip ?? '–'}</KV>
        <KV k={t('col.state')}>{node.up == null ? t('notChecked') : t(node.up ? 'up' : 'down')}</KV>
        <KV k={t('links')}>{links.map((e, i) => <div key={i}>{t(`edge.${e.kind}` as Key)}: {(() => { const o = byId.get(e.from === node.id ? e.to : e.from); return o ? lab(o) : ''; })()}</div>)}</KV>
      </div>
      {node.ip && <div className="on-actions">
        <button className="ou-btn" onClick={() => c.go('latency', { address: node.ip! })}><Icon name="clock" />{t('nav.latency')}</button>
        <button className="ou-btn" onClick={() => c.go('trace', { address: node.ip! })}><Icon name="tree" />{t('nav.trace')}</button>
      </div>}
    </div>
  ) : (
    <div className="on-dbody">
      <p className="on-note">{t('topoHelp')}</p>
      <h4>{t('legend')}</h4>
      <ul className="on-legend">
        {(['local', 'route', 'neighbour', 'trace', 'inferred'] as const).map((k) => <li key={k}><svg width="34" height="8"><line x1="0" y1="4" x2="34" y2="4" className={`on-edge on-edge-${k}`} /></svg>{t(`edge.${k}` as Key)}</li>)}
      </ul>
    </div>
  );
  return (
    <Frame title={t('nav.topology')} sub={topo ? t('topoSub', { n: topo.nodes.length, e: topo.edges.length }) : t('loading')} details={details}
      actions={<>
        <button className="ou-btn" onClick={() => zoom(1 / 1.2)} aria-label={t('zoomOut')} title={t('zoomOut')}>−</button>
        <button className="ou-btn" onClick={() => zoom(1.2)} aria-label={t('zoomIn')} title={t('zoomIn')}>+</button>
        <button className="ou-btn" onClick={fit}>{t('fit')}</button>
        <button className="ou-btn" onClick={() => void load()}><Icon name="refresh" />{t('refresh')}</button>
      </>}>
      <p className="ou-inline-msg ou-info on-msg on-inferred" data-inferred={topo?.inferred}>{t('inferredNote')}</p>
      <div className="on-canvas" ref={box} tabIndex={0} aria-label={t('nav.topology')}
        onWheel={(e) => { const r = box.current!.getBoundingClientRect(); zoom(e.deltaY < 0 ? 1.1 : 1 / 1.1, e.clientX - r.left, e.clientY - r.top); }}
        onPointerDown={(e) => { if ((e.target as Element).closest('.on-node')) return; drag.current = { x: e.clientX, y: e.clientY, vx: v.x, vy: v.y }; (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId); }}
        onPointerMove={(e) => { const d = drag.current; if (d) setV((o) => ({ ...o, x: d.vx + e.clientX - d.x, y: d.vy + e.clientY - d.y })); }}
        onPointerUp={() => { drag.current = null; }}
        onKeyDown={(e) => {
          if (e.key === '+' || e.key === '=') zoom(1.2);
          else if (e.key === '-') zoom(1 / 1.2);
          else if (e.key === '0') fit();
          else if (e.key === 'Escape') setSel(null);
        }}>
        {!L || !L.nodes.length ? <Empty title={t('noTopology')} /> : (
          <svg width="100%" height="100%" role="img" aria-label={t('inferredNote')}>
            <g transform={`translate(${v.x},${v.y}) scale(${v.k})`}>
              {topo!.edges.map((e, i) => {
                const a = byId.get(e.from), b = byId.get(e.to);
                if (!a || !b) return null;
                const x1 = a.x + NODE_W, y1 = a.y + NODE_H / 2, x2 = b.x, y2 = b.y + NODE_H / 2;
                const mx = (x1 + x2) / 2;
                const on = sel === a.id || sel === b.id;
                return <path key={i} className={`on-edge on-edge-${e.kind}${on ? ' on-edge-sel' : ''}`} d={`M${x1},${y1} C${mx},${y1} ${mx},${y2} ${x2},${y2}`} />;
              })}
              {L.nodes.map((n) => (
                <g key={n.id} className={`on-node on-node-${n.kind}${sel === n.id ? ' on-node-sel' : ''}${hit(n) ? ' on-node-hit' : ''}`} transform={`translate(${n.x},${n.y})`}
                  onClick={() => setSel(n.id)} data-node={n.id} role="button" aria-label={`${t(`node.${n.kind}` as Key)} ${lab(n)}`}>
                  <rect width={NODE_W} height={NODE_H} rx={3} />
                  <circle cx={12} cy={NODE_H / 2} r={4} className={n.up == null ? 'on-st-none' : n.up ? 'on-st-up' : 'on-st-down'} />
                  <text x={24} y={16} className="on-node-label">{lab(n).length > 22 ? `${lab(n).slice(0, 21)}…` : lab(n)}</text>
                  <text x={24} y={31} className="on-node-sub">{t(`node.${n.kind}` as Key)}{n.ip && n.ip !== n.label ? ` · ${n.ip.length > 24 ? `${n.ip.slice(0, 23)}…` : n.ip}` : ''}</text>
                </g>
              ))}
            </g>
          </svg>
        )}
      </div>
    </Frame>
  );
}

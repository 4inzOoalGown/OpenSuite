import { useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import type { Project } from './model.ts';
import { PART } from './parts.ts';
import { isAc, isOp, isTran, netAt, nodeV, ohmmeter, partOp, partPhasor, partSeries, type Sim } from './readings.ts';
import { frequency, interp, mean, meanProduct, minMax, rms, spectrum, window } from './engine/measure.ts';
import { SimClient } from './engine/client.ts';
import type { Diagnostic, TranResult } from './engine/types.ts';
import { fmtNum, fmtSI, nearest125, SEQ125 } from './units.ts';
import { saveBlob } from '../shared/save';

export interface Signal { id: string; label: string; unit: 'V' | 'A'; color: string }
const PART_COLORS = ['#ffa94d', '#74c0fc', '#f783ac', '#8ce99a', '#d0bfff', '#ffe066'];

export function signals(pr: Project): Signal[] {
  const out: Signal[] = pr.probes.map((p) => ({ id: 'probe:' + p.id, label: p.label, unit: 'V', color: p.color }));
  let k = 0;
  for (const p of pr.parts) {
    const d = PART[p.type];
    if (!d?.build || d.pins.length < 2) continue;
    const c = PART_COLORS[k++ % PART_COLORS.length];
    out.push({ id: 'v:' + p.id, label: `U(${p.name})`, unit: 'V', color: c });
    out.push({ id: 'i:' + p.id, label: `I(${p.name})`, unit: 'A', color: c });
  }
  return out;
}

export function seriesOf(sim: Sim, pr: Project, id: string): Float64Array | undefined {
  const r = sim.res;
  if (!isTran(r)) return undefined;
  const [kind, ref] = [id.slice(0, id.indexOf(':')), id.slice(id.indexOf(':') + 1)];
  if (kind === 'probe') { const p = pr.probes.find((q) => q.id === ref); const n = p && netAt(sim.conn, p.x, p.y); return n !== undefined ? r.nodes[n] : undefined; }
  const part = sim.pr.parts.find((p) => p.id === ref);
  if (!part) return undefined;
  const s = partSeries(sim, part);
  return kind === 'v' ? s.v : s.i;
}

export function phasorOf(sim: Sim, pr: Project, id: string, fi: number): [number, number] | undefined {
  const r = sim.res;
  if (!isAc(r)) return undefined;
  const [kind, ref] = [id.slice(0, id.indexOf(':')), id.slice(id.indexOf(':') + 1)];
  if (kind === 'probe') { const p = pr.probes.find((q) => q.id === ref); const n = p && netAt(sim.conn, p.x, p.y); const z = n !== undefined ? r.nodes[n] : undefined; return n === '0' ? [0, 0] : z ? [z.re[fi], z.im[fi]] : undefined; }
  const part = sim.pr.parts.find((p) => p.id === ref);
  const z = part && partPhasor(sim, part, fi);
  return z ? (kind === 'v' ? z.v : z.i) : undefined;
}

function Plot({ draw, onClick, onDbl, onHover, height }: { draw: (c: CanvasRenderingContext2D, w: number, h: number) => void; onClick?: (fx: number, fy: number, e: React.MouseEvent) => void; onDbl?: (fx: number) => void; onHover?: (fx: number | null) => void; height?: number }) {
  const ref = useRef<HTMLCanvasElement>(null);
  const [sz, setSz] = useState({ w: 0, h: 0 });
  useEffect(() => {
    const el = ref.current!;
    const ro = new ResizeObserver(() => { const r = el.getBoundingClientRect(); setSz({ w: r.width, h: r.height }); });
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  useEffect(() => {
    const el = ref.current!;
    if (!sz.w || !sz.h) return;
    const dpr = devicePixelRatio || 1;
    el.width = Math.round(sz.w * dpr); el.height = Math.round(sz.h * dpr);
    const c = el.getContext('2d')!;
    c.setTransform(dpr, 0, 0, dpr, 0, 0);
    c.clearRect(0, 0, sz.w, sz.h);
    draw(c, sz.w, sz.h);
  });
  const rel = (e: React.MouseEvent) => { const r = ref.current!.getBoundingClientRect(); return [(e.clientX - r.left) / r.width, (e.clientY - r.top) / r.height]; };
  return <div className="scr" style={height ? { height } : undefined}>
    <canvas ref={ref} onMouseDown={(e) => { const [x, y] = rel(e); onClick?.(x, y, e); }} onDoubleClick={(e) => onDbl?.(rel(e)[0])}
      onMouseMove={(e) => onHover?.(rel(e)[0])} onMouseLeave={() => onHover?.(null)} onContextMenu={(e) => e.preventDefault()} />
  </div>;
}

const GRIDC = 'rgba(160,200,180,.16)', GRIDC2 = 'rgba(160,200,180,.38)', TXT = '#9fb8ac';
function screenGrid(c: CanvasRenderingContext2D, w: number, h: number, nx: number, ny: number) {
  c.lineWidth = 1;
  for (let i = 0; i <= nx; i++) { const x = Math.round(i * (w - 1) / nx) + 0.5; c.strokeStyle = i === nx / 2 ? GRIDC2 : GRIDC; c.beginPath(); c.moveTo(x, 0); c.lineTo(x, h); c.stroke(); }
  for (let j = 0; j <= ny; j++) { const y = Math.round(j * (h - 1) / ny) + 0.5; c.strokeStyle = j === ny / 2 ? GRIDC2 : GRIDC; c.beginPath(); c.moveTo(0, y); c.lineTo(w, y); c.stroke(); }
}

function trace(c: CanvasRenderingContext2D, t: ArrayLike<number>, y: ArrayLike<number>, a: number, b: number, X: (t: number) => number, Y: (v: number) => number, w: number) {
  c.beginPath();
  const n = b - a + 1;
  if (n > w * 3) {
    let col = -1, lo = 0, hi = 0, first = true;
    for (let i = a; i <= b; i++) {
      const px = Math.floor(X(t[i])), v = y[i];
      if (px !== col) {
        if (col >= 0) { if (first) { c.moveTo(col, Y(lo)); first = false; } c.lineTo(col, Y(lo)); c.lineTo(col, Y(hi)); }
        col = px; lo = hi = v;
      } else { lo = Math.min(lo, v); hi = Math.max(hi, v); }
    }
    if (col >= 0) { c.lineTo(col, Y(lo)); c.lineTo(col, Y(hi)); }
  } else for (let i = a; i <= b; i++) { const px = X(t[i]), py = Y(y[i]); i === a ? c.moveTo(px, py) : c.lineTo(px, py); }
  c.stroke();
}

const fmtDiv = (v: number, u: string) => fmtSI(v, u, 3);
const sel125 = (v: number, set: (x: number) => void, unit: string, min = 1e-9, max = 1000) => (
  <select value={v} onChange={(e) => set(+e.target.value)}>{SEQ125.filter((x) => x >= min * 0.999 && x <= max * 1.001).map((x) => <option key={x} value={x}>{fmtDiv(x, unit)}/div</option>)}</select>
);

function NeedTran({ what, onMode }: { what: string; onMode: () => void }) {
  return <div className="inst"><div className="note" style={{ margin: 'auto', textAlign: 'center' }}>{what} braucht eine Transientenanalyse (Zeitverlauf).<br /><button className="btn sm" style={{ marginTop: 8 }} onClick={onMode}>Auf Transient umstellen und rechnen</button></div></div>;
}
function NoResult({ sim }: { sim: Sim | null }) {
  return <div className="inst"><div className="note" style={{ margin: 'auto', textAlign: 'center' }}>{!sim ? 'Noch keine Simulation. Oben auf „Simulieren“ klicken.' : 'Die Simulation ist fehlgeschlagen. Es werden keine Messwerte angezeigt. Siehe Register „Diagnose“.'}</div></div>;
}

// ---------------------------------------------------------------- Oszilloskop
interface Ch { src: string; vdiv: number; off: number; ac: boolean }
export interface ScopeCfg { ch: Ch[]; tdiv: number; tpos: number; trig: { mode: 'aus' | 'auto' | 'normal'; ch: number; level: number; rising: boolean }; ca?: number; cb?: number; auto: boolean }
export const DEFAULT_SCOPE: ScopeCfg = { ch: [0, 1, 2, 3].map(() => ({ src: '', vdiv: 1, off: 0, ac: false })), tdiv: 1e-3, tpos: 0, trig: { mode: 'aus', ch: 0, level: 0, rising: true }, auto: true };

function autoset(cfg: ScopeCfg, r: TranResult, get: (id: string) => Float64Array | undefined): ScopeCfg {
  const tstop = r.t[r.t.length - 1];
  const ch = cfg.ch.map((c) => {
    const y = c.src ? get(c.src) : undefined;
    if (!y) return c;
    const [lo, hi] = minMax(y);
    const big = Math.max(Math.abs(hi), Math.abs(lo));
    if (hi - lo < 1e-6 * Math.max(big, 1e-12)) { const vdiv = nearest125(Math.max(big, 1e-9) / 3); return { ...c, vdiv, off: 0, ac: false }; }
    const vdiv = nearest125((hi - lo) / 6.5);
    return { ...c, vdiv, off: Math.round(((hi + lo) / 2) / vdiv) * vdiv, ac: false };
  });
  return { ...cfg, ch, tdiv: nearest125(tstop / 10), tpos: 0, auto: true };
}

export function Scope({ sim, pr, cfg, setCfg, onMode, tIdx, setTIdx }: { sim: Sim | null; pr: Project; cfg: ScopeCfg; setCfg: (c: ScopeCfg) => void; onMode: () => void; tIdx: number; setTIdx: (i: number) => void }) {
  const sigs = useMemo(() => signals(pr), [pr]);
  const r = sim && isTran(sim.res) ? sim.res : null;
  const get = (id: string) => (sim ? seriesOf(sim, pr, id) : undefined);
  useEffect(() => {
    if (!r) return;
    let c = cfg;
    if (!c.ch.some((x) => x.src && sigs.some((s) => s.id === x.src))) {
      const ps = sigs.filter((s) => s.id.startsWith('probe:')).slice(0, 4);
      c = { ...c, ch: c.ch.map((x, i) => ({ ...x, src: ps[i]?.id || (i === 0 ? sigs.find((s) => s.id.startsWith('v:'))?.id || '' : '') })) };
    }
    if (c.auto || c !== cfg) setCfg(autoset(c, r, get));
  }, [r]);
  useEffect(() => {
    const fresh = sigs.filter((s) => s.id.startsWith('probe:') && !cfg.ch.some((c) => c.src === s.id));
    if (!fresh.length) return;
    const ch = cfg.ch.map((c) => ({ ...c }));
    for (const s of fresh) { const k = ch.findIndex((c) => !c.src || !sigs.some((x) => x.id === c.src) || c.src.startsWith('v:') || c.src.startsWith('i:')); if (k < 0) break; ch[k] = { ...ch[k], src: s.id }; }
    const next = { ...cfg, ch };
    setCfg(r ? autoset(next, r, get) : next);
  }, [pr.probes.length]);
  if (!sim || !sim.res.ok) return <NoResult sim={sim} />;
  if (!r) return <NeedTran what="Das Oszilloskop" onMode={onMode} />;
  const tstop = r.t[r.t.length - 1], span = cfg.tdiv * 10;
  const data = cfg.ch.map((c) => (c.src ? get(c.src) : undefined));
  let t0 = Math.min(cfg.tpos, Math.max(0, tstop - span)), trigMiss = false;
  if (cfg.trig.mode !== 'aus' && data[cfg.trig.ch]) {
    const y = data[cfg.trig.ch]!, lv = cfg.trig.level;
    const [a] = window(r.t, t0 + cfg.tdiv, tstop);
    let found = -1;
    for (let i = Math.max(1, a); i < r.t.length; i++) { const p = y[i - 1], q = y[i]; if (cfg.trig.rising ? p < lv && q >= lv : p > lv && q <= lv) { found = i; break; } }
    if (found >= 0) { const tc = r.t[found - 1] + (lv - y[found - 1]) / (y[found] - y[found - 1] || 1) * (r.t[found] - r.t[found - 1]); t0 = tc - cfg.tdiv; }
    else trigMiss = true;
  }
  const t1 = t0 + span;
  const hideTraces = trigMiss && cfg.trig.mode === 'normal';
  const acMean = data.map((y) => (y ? mean(r.t, y, t0, t1) : 0));
  const meas = cfg.ch.map((c, i) => {
    const y = data[i];
    if (!y) return null;
    const [a, b] = window(r.t, t0, t1);
    const [lo, hi] = minMax(y, a, b);
    const pp = hi - lo < 1e-9 * Math.max(Math.abs(hi), Math.abs(lo)) ? 0 : hi - lo;
    return { lo, hi, pp, mean: mean(r.t, y, t0, t1), rms: rms(r.t, y, t0, t1), f: pp ? frequency(r.t, y, t0, t1) : null };
  });
  const draw = (c: CanvasRenderingContext2D, w: number, h: number) => {
    c.fillStyle = '#0d1512'; c.fillRect(0, 0, w, h);
    screenGrid(c, w, h, 10, 8);
    const X = (t: number) => (t - t0) / span * w;
    cfg.ch.forEach((ch, i) => {
      const y = data[i];
      if (!y || hideTraces) return;
      const sig = sigs.find((s) => s.id === ch.src);
      const off = ch.ac ? acMean[i] : ch.off;
      const Y = (v: number) => h / 2 - (v - off) / ch.vdiv * (h / 8);
      const [a, b] = window(r.t, t0, t1);
      c.strokeStyle = sig?.color || '#fff'; c.lineWidth = 1.6;
      trace(c, r.t, y, Math.max(0, a - 1), Math.min(r.t.length - 1, b + 1), X, Y, w);
      c.fillStyle = sig?.color || '#fff'; c.beginPath(); const gy = Math.max(4, Math.min(h - 4, Y(ch.ac ? acMean[i] : 0))); c.moveTo(0, gy - 5); c.lineTo(7, gy); c.lineTo(0, gy + 5); c.fill();
    });
    if (cfg.trig.mode !== 'aus' && data[cfg.trig.ch]) {
      const ch = cfg.ch[cfg.trig.ch], off = ch.ac ? acMean[cfg.trig.ch] : ch.off, y = h / 2 - (cfg.trig.level - off) / ch.vdiv * (h / 8);
      c.fillStyle = '#ffb02e'; c.beginPath(); c.moveTo(w, y - 5); c.lineTo(w - 7, y); c.lineTo(w, y + 5); c.fill();
      const tx = X(t0 + cfg.tdiv); c.beginPath(); c.moveTo(tx - 5, 0); c.lineTo(tx + 5, 0); c.lineTo(tx, 7); c.fill();
    }
    const tc = r.t[Math.min(tIdx, r.t.length - 1)];
    if (tc >= t0 && tc <= t1) { c.strokeStyle = 'rgba(255,255,255,.35)'; c.setLineDash([2, 3]); c.beginPath(); c.moveTo(X(tc), 0); c.lineTo(X(tc), h); c.stroke(); c.setLineDash([]); }
    for (const [k, col] of [['ca', '#ffffff'], ['cb', '#ffd166']] as const) {
      const v = cfg[k];
      if (v === undefined) continue;
      c.strokeStyle = col; c.setLineDash([5, 4]); c.beginPath(); c.moveTo(X(v), 0); c.lineTo(X(v), h); c.stroke(); c.setLineDash([]);
      c.fillStyle = col; c.font = '11px Consolas,monospace'; c.fillText(k === 'ca' ? 'A' : 'B', X(v) + 3, 12);
    }
    c.fillStyle = TXT; c.font = '11px Consolas,monospace';
    c.fillText(`${fmtDiv(cfg.tdiv, 's')}/div   t₀ = ${fmtSI(t0, 's', 4)}`, 6, h - 6);
    if (trigMiss) { c.fillStyle = '#ffb02e'; c.fillText(cfg.trig.mode === 'normal' ? 'Warte auf Trigger (keine Flanke im Signal)' : 'Kein Trigger gefunden: freilaufend', 6, 14); }
  };
  const upd = (i: number, patch: Partial<Ch>) => setCfg({ ...cfg, auto: false, ch: cfg.ch.map((c, k) => (k === i ? { ...c, ...patch } : c)) });
  const sigLabel = (id: string) => sigs.find((s) => s.id === id);
  return (
    <div className="inst">
      <Plot draw={draw} onClick={(fx, _fy, e) => { const t = t0 + fx * span; setCfg({ ...cfg, [e.shiftKey || e.button === 2 ? 'cb' : 'ca']: t }); }} onDbl={(fx) => { const t = t0 + fx * span; let k = 0; while (k < r.t.length - 1 && r.t[k] < t) k++; setTIdx(k); }} />
      <div className="ctl">
        <div className="row"><button className="btn sm" onClick={() => setCfg(autoset(cfg, r, get))}>Autoset</button><button className="btn sm" onClick={() => setCfg({ ...cfg, ca: undefined, cb: undefined })} disabled={cfg.ca === undefined && cfg.cb === undefined}>Cursor weg</button></div>
        <div className="row"><span>Zeit</span>{sel125(cfg.tdiv, (v) => setCfg({ ...cfg, auto: false, tdiv: v }), 's', 1e-9, 100)}</div>
        <div className="row"><span>Position</span><input type="range" min={0} max={Math.max(0, tstop - span)} step={Math.max(tstop - span, 1e-12) / 500} value={Math.min(cfg.tpos, Math.max(0, tstop - span))} onChange={(e) => setCfg({ ...cfg, auto: false, tpos: +e.target.value })} disabled={tstop <= span} /></div>
        <div className="row"><span>Trigger</span>
          <select value={cfg.trig.mode} onChange={(e) => setCfg({ ...cfg, trig: { ...cfg.trig, mode: e.target.value as ScopeCfg['trig']['mode'] } })}><option value="aus">aus</option><option value="auto">Auto</option><option value="normal">Normal</option></select>
          <select value={cfg.trig.ch} onChange={(e) => setCfg({ ...cfg, trig: { ...cfg.trig, ch: +e.target.value } })}>{cfg.ch.map((_, i) => <option key={i} value={i}>K{i + 1}</option>)}</select>
          <button className="btn sm" title="Flanke" onClick={() => setCfg({ ...cfg, trig: { ...cfg.trig, rising: !cfg.trig.rising } })}>{cfg.trig.rising ? '↗' : '↘'}</button>
        </div>
        {cfg.trig.mode !== 'aus' && <div className="row"><span>Pegel</span><input type="text" defaultValue={fmtNum(cfg.trig.level)} key={cfg.trig.level} onBlur={(e) => { const v = Number(e.target.value.replace(',', '.')); if (Number.isFinite(v)) setCfg({ ...cfg, trig: { ...cfg.trig, level: v } }); }} /><small className="muted">V/A</small></div>}
        {cfg.ch.map((ch, i) => {
          const s = sigLabel(ch.src), m = meas[i];
          return <div key={i} className="ch" style={{ ['--c' as string]: s?.color || 'var(--line)' }}>
            <div className="row"><b style={{ minWidth: 22 }}>K{i + 1}</b>
              <select value={ch.src} onChange={(e) => upd(i, { src: e.target.value })}><option value="">aus</option>{sigs.map((x) => <option key={x.id} value={x.id}>{x.label}</option>)}</select></div>
            {ch.src && <div className="row">{sel125(ch.vdiv, (v) => upd(i, { vdiv: v }), s?.unit || 'V', 1e-6, 1000)}
              <button className={'btn sm' + (ch.ac ? ' pri' : '')} title="AC-Kopplung (Gleichanteil ausblenden)" onClick={() => upd(i, { ac: !ch.ac })}>AC</button></div>}
            {ch.src && !ch.ac && <div className="row"><span>Offset</span><input type="range" min={-ch.vdiv * 8} max={ch.vdiv * 8} step={ch.vdiv / 10} value={ch.off} onChange={(e) => upd(i, { off: +e.target.value })} /></div>}
            {m && s && <div className="meas">Uss {fmtSI(m.pp, s.unit, 3)} · Mittel {fmtSI(m.mean, s.unit, 3)}<br />Eff {fmtSI(m.rms, s.unit, 3)} · f {m.f ? fmtSI(m.f, 'Hz', 4) : '–'}</div>}
          </div>;
        })}
        {(cfg.ca !== undefined || cfg.cb !== undefined) && <div className="meas">
          {cfg.ca !== undefined && <div><b>A</b> t = {fmtSI(cfg.ca, 's')}</div>}
          {cfg.cb !== undefined && <div><b>B</b> t = {fmtSI(cfg.cb, 's')}</div>}
          {cfg.ca !== undefined && cfg.cb !== undefined && <div>Δt = {fmtSI(cfg.cb - cfg.ca, 's')} · 1/Δt = {fmtSI(1 / Math.abs(cfg.cb - cfg.ca), 'Hz')}</div>}
          {cfg.ch.map((ch, i) => data[i] && <div key={i}>K{i + 1}: {cfg.ca !== undefined ? fmtSI(interp(r.t, data[i]!, cfg.ca), sigLabel(ch.src)?.unit || 'V', 4) : ''}{cfg.cb !== undefined ? ` · ${fmtSI(interp(r.t, data[i]!, cfg.cb), sigLabel(ch.src)?.unit || 'V', 4)}` : ''}{cfg.ca !== undefined && cfg.cb !== undefined ? ` · Δ ${fmtSI(interp(r.t, data[i]!, cfg.cb) - interp(r.t, data[i]!, cfg.ca), sigLabel(ch.src)?.unit || 'V', 4)}` : ''}</div>)}
        </div>}
        <div className="note">Klick: Cursor A · Umschalt+Klick: Cursor B · Doppelklick: Zeitpunkt im Schaltplan</div>
      </div>
    </div>
  );
}

// ---------------------------------------------------------------- Bode
const logTicks = (a: number, b: number) => { const out: number[] = []; for (let e = Math.floor(Math.log10(a)); e <= Math.ceil(Math.log10(b)); e++) for (const m of [1, 2, 5]) { const v = m * 10 ** e; if (v >= a * 0.999 && v <= b * 1.001) out.push(v); } return out; };

export function Bode({ sim, pr, onMode, fi, setFi }: { sim: Sim | null; pr: Project; onMode: () => void; fi: number; setFi: (i: number) => void }) {
  const sigs = useMemo(() => signals(pr).filter((s) => s.unit === 'V'), [pr]);
  const [out, setOut] = useState('');
  const [ref, setRef] = useState('');
  const [hov, setHov] = useState<number | null>(null);
  const r = sim && isAc(sim.res) ? sim.res : null;
  useEffect(() => {
    if (!sigs.some((s) => s.id === out)) setOut(sigs.find((s) => s.id.startsWith('probe:'))?.id || sigs[0]?.id || '');
    if (ref && !sigs.some((s) => s.id === ref)) setRef('');
  }, [sigs]);
  if (!sim || !sim.res.ok) return <NoResult sim={sim} />;
  if (!r) return <div className="inst"><div className="note" style={{ margin: 'auto', textAlign: 'center' }}>Der Bode-Plotter braucht eine AC-Analyse (Frequenzgang).<br /><button className="btn sm" style={{ marginTop: 8 }} onClick={onMode}>Auf AC umstellen und rechnen</button></div></div>;
  const n = r.f.length;
  const H = Array.from({ length: n }, (_, i) => {
    const a = phasorOf(sim, pr, out, i);
    if (!a) return null;
    const b = ref ? phasorOf(sim, pr, ref, i) : [1, 0] as [number, number];
    if (!b) return null;
    const d = b[0] * b[0] + b[1] * b[1];
    if (!(d > 0)) return null;
    return [(a[0] * b[0] + a[1] * b[1]) / d, (a[1] * b[0] - a[0] * b[1]) / d] as [number, number];
  });
  const ok = H.every(Boolean);
  const db = H.map((z) => (z ? 20 * Math.log10(Math.max(Math.hypot(z[0], z[1]), 1e-300)) : NaN));
  const ph = H.map((z) => (z ? Math.atan2(z[1], z[0]) * 180 / Math.PI : NaN));
  for (let i = 1; i < n; i++) { while (ph[i] - ph[i - 1] > 180) ph[i] -= 360; while (ph[i] - ph[i - 1] < -180) ph[i] += 360; }
  let imax = 0; db.forEach((v, i) => { if (v > db[imax]) imax = i; });
  const cross = (lvl: number) => { const out: number[] = []; for (let i = 1; i < n; i++) if ((db[i - 1] - lvl) * (db[i] - lvl) < 0) { const k = (lvl - db[i - 1]) / (db[i] - db[i - 1]); out.push(10 ** (Math.log10(r.f[i - 1]) + k * (Math.log10(r.f[i]) - Math.log10(r.f[i - 1])))); } return out; };
  const c3 = cross(db[imax] - 3);
  const fa = r.f[0], fb = r.f[n - 1];
  const fin = db.filter(Number.isFinite);
  const dmax0 = Math.ceil((Math.max(...fin) + 3) / 10) * 10, dmin0 = Math.max(dmax0 - 120, Math.floor((Math.min(...fin) - 3) / 10) * 10);
  const dstep = [10, 20, 30, 40].find((s) => (dmax0 - dmin0) / s <= 6) || 40;
  const dmax = Math.ceil(dmax0 / dstep) * dstep, dmin = Math.min(dmax - dstep, Math.floor(dmin0 / dstep) * dstep);
  const pmax = Math.ceil(Math.max(...ph.filter(Number.isFinite)) / 45) * 45, pmin = Math.floor(Math.min(...ph.filter(Number.isFinite)) / 45) * 45;
  const L = 52;
  const draw = (c: CanvasRenderingContext2D, w: number, h: number) => {
    c.fillStyle = '#0d1512'; c.fillRect(0, 0, w, h);
    const pw = w - L - 44, hh = (h - 26) / 2;
    const X = (f: number) => L + (Math.log10(f) - Math.log10(fa)) / (Math.log10(fb) - Math.log10(fa)) * pw;
    const Y1 = (v: number) => 6 + (dmax - v) / (dmax - dmin || 1) * (hh - 6);
    const Y2 = (v: number) => hh + 10 + (pmax - v) / (pmax - pmin || 1) * (hh - 6);
    c.font = '10.5px Consolas,monospace'; c.lineWidth = 1;
    for (const f of logTicks(fa, fb)) { const x = Math.round(X(f)) + 0.5, dec = Math.abs(Math.log10(f) % 1) < 1e-9; c.strokeStyle = dec ? GRIDC2 : GRIDC; c.beginPath(); c.moveTo(x, 6); c.lineTo(x, h - 16); c.stroke(); if (dec || pw > 500) { c.fillStyle = TXT; c.fillText(fmtSI(f, 'Hz', 2), x - 14, h - 4); } }
    for (let v = dmin; v <= dmax; v += dstep) { const y = Math.round(Y1(v)) + 0.5; c.strokeStyle = GRIDC; c.beginPath(); c.moveTo(L, y); c.lineTo(L + pw, y); c.stroke(); c.fillStyle = '#7fd1a0'; c.fillText(`${v} dB`, 4, y + 3); }
    for (let v = pmin; v <= pmax; v += (pmax - pmin) / 45 > 6 ? 90 : 45) { const y = Math.round(Y2(v)) + 0.5; c.strokeStyle = GRIDC; c.beginPath(); c.moveTo(L, y); c.lineTo(L + pw, y); c.stroke(); c.fillStyle = '#ffb86b'; c.fillText(`${fmtNum(v, 3)}°`, L + pw + 4, y + 3); }
    const line = (ys: number[], Y: (v: number) => number, col: string) => { c.strokeStyle = col; c.lineWidth = 1.8; c.beginPath(); ys.forEach((v, i) => { const x = X(r.f[i]), y = Y(v); i ? c.lineTo(x, y) : c.moveTo(x, y); }); c.stroke(); };
    if (ok) { line(db, Y1, '#4ee08a'); line(ph, Y2, '#ffa94d'); }
    if (ok && c3.length) { c.strokeStyle = 'rgba(255,255,255,.35)'; c.setLineDash([3, 3]); for (const f of c3) { c.beginPath(); c.moveTo(X(f), 6); c.lineTo(X(f), hh); c.stroke(); } c.setLineDash([]); }
    const mark = hov !== null ? hov : fi;
    if (mark >= 0 && mark < n) { c.strokeStyle = hov !== null ? 'rgba(255,255,255,.5)' : '#ffffff'; c.beginPath(); c.moveTo(X(r.f[mark]), 6); c.lineTo(X(r.f[mark]), h - 16); c.stroke(); }
  };
  const idxAt = (fx: number | null, w = 1) => { if (fx === null) return null; const el = 1; void el; const lf = Math.log10(fa) + Math.max(0, Math.min(1, fx)) * (Math.log10(fb) - Math.log10(fa)); let k = 0, best = Infinity; r.f.forEach((f, i) => { const d = Math.abs(Math.log10(f) - lf); if (d < best) { best = d; k = i; } }); void w; return k; };
  const pick = hov ?? fi;
  return (
    <div className="inst">
      <Plot draw={draw} onClick={(fx) => { const k = idxAt(fx); if (k !== null) setFi(k); }} onHover={(fx) => setHov(idxAt(fx))} />
      <div className="ctl">
        <div className="row"><span>Ausgang</span><select value={out} onChange={(e) => setOut(e.target.value)}>{sigs.map((s) => <option key={s.id} value={s.id}>{s.label}</option>)}</select></div>
        <div className="row"><span>Bezug</span><select value={ref} onChange={(e) => setRef(e.target.value)}><option value="">absolut (1 V)</option>{sigs.map((s) => <option key={s.id} value={s.id}>{s.label}</option>)}</select></div>
        {!ok ? <div className="note">Signal nicht verfügbar (Tastkopf nicht auf einer Leitung oder Bezug ist 0 V).</div> : <div className="meas">
          <div>f = {fmtSI(r.f[pick], 'Hz')}</div>
          <div>|H| = {fmtNum(10 ** (db[pick] / 20), 4)} ({fmtNum(db[pick], 4)} dB)</div>
          <div>φ = {fmtNum(ph[pick], 4)}°</div>
          <hr style={{ border: 0, borderTop: '1px solid var(--line2)' }} />
          <div>Maximum {fmtNum(db[imax], 4)} dB bei {fmtSI(r.f[imax], 'Hz')}</div>
          <div>−3 dB: {c3.length ? c3.map((f) => fmtSI(f, 'Hz')).join(', ') : 'nicht im Bereich'}</div>
          {c3.length === 2 && <div>Bandbreite {fmtSI(c3[1] - c3[0], 'Hz')} · Güte {fmtNum(r.f[imax] / (c3[1] - c3[0]), 3)}</div>}
        </div>}
        <div className="note">Klick wählt die Frequenz für Multimeter, Leistung und Ergebnisse. Die AC-Analyse ist linear um den Arbeitspunkt (Kleinsignal).</div>
      </div>
    </div>
  );
}

// ---------------------------------------------------------------- Spektrum
export function Spectrum({ sim, pr, onMode }: { sim: Sim | null; pr: Project; onMode: () => void }) {
  const sigs = useMemo(() => signals(pr), [pr]);
  const [src, setSrc] = useState('');
  const [from, setFrom] = useState(50);
  const [fmax, setFmax] = useState(0);
  const r = sim && isTran(sim.res) ? sim.res : null;
  useEffect(() => { if (!sigs.some((s) => s.id === src)) setSrc(sigs.find((s) => s.id.startsWith('probe:'))?.id || sigs[0]?.id || ''); }, [sigs]);
  const res = useMemo(() => {
    if (!r || !sim) return null;
    const y = seriesOf(sim, pr, src);
    if (!y) return null;
    const tstop = r.t[r.t.length - 1], t0 = tstop * from / 100;
    const sp = spectrum(r.t, y, t0, tstop, 8192);
    let k1 = 1; for (let k = 2; k < sp.amp.length; k++) if (sp.amp[k] > sp.amp[k1]) k1 = k;
    const harm: { n: number; f: number; a: number }[] = [];
    for (let n = 1; n <= 10; n++) { const c = Math.round(k1 * n); if (c + 2 >= sp.amp.length) break; let best = c; for (let k = c - 2; k <= c + 2; k++) if (sp.amp[k] > sp.amp[best]) best = k; let e = 0; for (let k = best - 2; k <= best + 2; k++) e += sp.amp[k] ** 2; harm.push({ n, f: sp.f[best], a: Math.sqrt(e / 1.5) }); }
    const thd = harm.length > 1 && harm[0].a > 0 ? Math.sqrt(harm.slice(1).reduce((s, h) => s + h.a * h.a, 0)) / harm[0].a : NaN;
    return { sp, harm, thd, dc: sp.amp[0], t0, tstop, df: sp.f[1] };
  }, [r, sim, src, from]);
  if (!sim || !sim.res.ok) return <NoResult sim={sim} />;
  if (!r) return <NeedTran what="Der Spektrumanalysator" onMode={onMode} />;
  const unit = sigs.find((s) => s.id === src)?.unit || 'V';
  const fTop = res ? (fmax || Math.min(res.sp.f[res.sp.f.length - 1], nearest125((res.harm[0]?.f || res.sp.f[res.sp.f.length - 1] / 10) * 12))) : 1;
  const draw = (c: CanvasRenderingContext2D, w: number, h: number) => {
    c.fillStyle = '#0d1512'; c.fillRect(0, 0, w, h);
    if (!res) return;
    const L = 46, pw = w - L - 8, ph = h - 22, top = 0, bot = -120;
    const ref = Math.max(...res.harm.map((x) => x.a), res.dc, 1e-12);
    const dTop = Math.ceil(20 * Math.log10(ref) / 10) * 10 + 10;
    const X = (f: number) => L + f / fTop * pw, Y = (d: number) => 4 + (dTop - d) / (top - bot) * (ph - 4);
    c.font = '10.5px Consolas,monospace'; c.lineWidth = 1;
    for (let d = dTop; d >= dTop - 120; d -= 20) { const y = Math.round(Y(d)) + 0.5; c.strokeStyle = GRIDC; c.beginPath(); c.moveTo(L, y); c.lineTo(L + pw, y); c.stroke(); c.fillStyle = TXT; c.fillText(`${d} dB${unit}`, 2, y + 3); }
    for (let i = 0; i <= 10; i++) { const x = Math.round(L + i * pw / 10) + 0.5; c.strokeStyle = GRIDC; c.beginPath(); c.moveTo(x, 4); c.lineTo(x, ph); c.stroke(); if (i % 2 === 0) { c.fillStyle = TXT; c.fillText(fmtSI(fTop * i / 10, 'Hz', 3), x - 12, h - 6); } }
    c.strokeStyle = '#4ee08a'; c.lineWidth = 1.4; c.beginPath();
    let first = true;
    for (let k = 0; k < res.sp.f.length && res.sp.f[k] <= fTop; k++) { const d = 20 * Math.log10(Math.max(res.sp.amp[k], 1e-15)); const x = X(res.sp.f[k]), y = Math.min(ph, Y(d)); first ? c.moveTo(x, y) : c.lineTo(x, y); first = false; }
    c.stroke();
  };
  return (
    <div className="inst">
      <Plot draw={draw} />
      <div className="ctl">
        <div className="row"><span>Signal</span><select value={src} onChange={(e) => setSrc(e.target.value)}>{sigs.map((s) => <option key={s.id} value={s.id}>{s.label}</option>)}</select></div>
        <div className="row"><span>Ab</span><select value={from} onChange={(e) => setFrom(+e.target.value)}>{[0, 25, 50, 75, 90].map((v) => <option key={v} value={v}>{v} % der Simulationszeit</option>)}</select></div>
        <div className="row"><span>Bis f</span><select value={fmax} onChange={(e) => setFmax(+e.target.value)}><option value={0}>automatisch</option>{SEQ125.filter((v) => v >= 1 && res && v <= res.sp.f[res.sp.f.length - 1]).map((v) => <option key={v} value={v}>{fmtSI(v, 'Hz')}</option>)}</select></div>
        {res && <div className="meas">
          <div>Fenster {fmtSI(res.t0, 's')} … {fmtSI(res.tstop, 's')} (Hann), Auflösung {fmtSI(res.df, 'Hz')}</div>
          <div>Gleichanteil {fmtSI(res.dc, unit)}</div>
          {res.harm.slice(0, 6).map((x) => <div key={x.n}>{x.n === 1 ? 'Grundwelle' : `${x.n}. Harm.`} {fmtSI(x.f, 'Hz', 4)}: {fmtSI(x.a, unit, 3)}</div>)}
          <div><b>THD</b> {Number.isFinite(res.thd) ? `${fmtNum(res.thd * 100, 3)} %` : '–'}</div>
        </div>}
        <div className="note">Für genaue Harmonische ganze Perioden im Fenster und einen eingeschwungenen Zustand verwenden.</div>
      </div>
    </div>
  );
}

// ---------------------------------------------------------------- Multimeter
export type MeterMode = 'vdc' | 'vac' | 'adc' | 'aac' | 'ohm' | 'hz';
export interface Lead { net: string; x: number; y: number }
export interface MeterCfg { mode: MeterMode; plus?: Lead; minus?: Lead; part: string }
export const AVG: [number, string][] = [[0, 'Momentanwert'], [1e-3, '1 ms'], [10e-3, '10 ms'], [20e-3, '20 ms'], [100e-3, '100 ms'], [1, '1 s'], [-1, 'ganze Simulation']];

export function avgWindow(r: TranResult, tIdx: number, avg: number): [number, number] {
  const t1 = r.t[Math.min(tIdx, r.t.length - 1)];
  if (avg < 0) return [0, r.t[r.t.length - 1]];
  return [Math.max(0, t1 - avg), t1];
}

export function Meter({ sim, pr, cfg, setCfg, pick, tIdx, avg, setAvg, fi }: { sim: Sim | null; pr: Project; cfg: MeterCfg; setCfg: (c: MeterCfg) => void; pick: (w: 'plus' | 'minus') => void; tIdx: number; avg: number; setAvg: (v: number) => void; fi: number }) {
  const [ohm, setOhm] = useState<{ v?: number; err?: string; busy?: boolean }>({});
  const client = useRef<SimClient | null>(null);
  useEffect(() => () => client.current?.dispose(), []);
  const parts = pr.parts.filter((p) => PART[p.type]?.build && PART[p.type].pins.length >= 2);
  const needLeads = cfg.mode !== 'adc' && cfg.mode !== 'aac';
  const leadsOk = !!cfg.plus && !!cfg.minus;
  useEffect(() => {
    if (cfg.mode !== 'ohm' || !leadsOk) { setOhm({}); return; }
    const { nl, plus, minus } = ohmmeter(pr, cfg.plus!.net, cfg.minus!.net);
    if (!client.current) client.current = new SimClient();
    setOhm({ busy: true });
    let alive = true;
    client.current.run(nl, { kind: 'op' }, undefined, 15000).then(({ res }) => {
      if (!alive) return;
      if (!res.ok || res.kind !== 'op') { setOhm({ err: res.ok ? 'keine Messung' : res.error }); return; }
      setOhm({ v: ((res.nodes[plus] ?? 0) - (res.nodes[minus] ?? 0)) / 1e-3 });
    });
    return () => { alive = false; };
  }, [cfg.mode, cfg.plus?.net, cfg.minus?.net, pr]);

  let value: number | undefined, unit = 'V', note = '';
  const r = sim?.res;
  const vdiff = (k: number) => (sim ? (nodeV(sim, cfg.plus!.net, k) ?? NaN) - (nodeV(sim, cfg.minus!.net, k) ?? NaN) : NaN);
  if (cfg.mode === 'ohm') { unit = 'Ω'; value = ohm.v; note = ohm.busy ? 'misst …' : ohm.err ? ohm.err : 'Messstrom 1 mA, Quellen ausgeschaltet (Spannungsquellen kurzgeschlossen, Stromquellen offen).'; }
  else if (sim && r?.ok && (!needLeads || leadsOk) && (needLeads || cfg.part)) {
    const part = sim.pr.parts.find((p) => p.id === cfg.part);
    const curSeries = () => (part ? partSeries(sim, part).i : undefined);
    if (cfg.mode === 'adc' || cfg.mode === 'aac') unit = 'A';
    if (cfg.mode === 'hz') unit = 'Hz';
    if (isTran(r)) {
      const [t0, t1] = avgWindow(r, tIdx, avg);
      const y = needLeads ? (() => { const a = r.nodes[cfg.plus!.net], b = r.nodes[cfg.minus!.net]; if (!a || !b) return undefined; return a.map((v, k) => v - b[k]); })() : curSeries();
      if (y) {
        const inst = avg === 0;
        if (cfg.mode === 'vdc' || cfg.mode === 'adc') value = inst ? interp(r.t, y, t1) : mean(r.t, y, t0, t1);
        else if (cfg.mode === 'vac' || cfg.mode === 'aac') value = inst ? undefined : rms(r.t, y, t0, t1, true);
        else { const f = frequency(r.t, y, t0, t1); value = f ?? undefined; if (f === null) note = 'Keine Periode im Messfenster.'; }
        note = note || (inst ? `Momentanwert bei t = ${fmtSI(t1, 's')}` : `Messfenster ${fmtSI(t0, 's')} … ${fmtSI(t1, 's')}`) + (cfg.mode === 'vac' || cfg.mode === 'aac' ? ' · Echt-Effektivwert, nur Wechselanteil' : '');
        if (inst && (cfg.mode === 'vac' || cfg.mode === 'aac')) note = 'Für Effektivwerte ein Messfenster wählen.';
      }
    } else if (isAc(r)) {
      const k = Math.min(fi, r.f.length - 1);
      if (cfg.mode === 'vdc') value = vdiff(0);
      else if (cfg.mode === 'adc') value = part ? partOp(sim, part, 0)?.i[0] : undefined;
      else if (cfg.mode === 'hz') value = r.f[k];
      else {
        const pz = needLeads
          ? (() => { const a = r.nodes[cfg.plus!.net], b = r.nodes[cfg.minus!.net]; return [(a?.re[k] ?? 0) - (b?.re[k] ?? 0), (a?.im[k] ?? 0) - (b?.im[k] ?? 0)]; })()
          : part ? partPhasor(sim, part, k)?.i : undefined;
        if (pz) value = Math.hypot(pz[0], pz[1]) / Math.SQRT2;
        note = `AC-Analyse bei ${fmtSI(r.f[k], 'Hz')}: Effektivwert = Scheitelwert / √2`;
      }
      if (cfg.mode === 'vdc' || cfg.mode === 'adc') note = 'Gleichanteil aus dem Arbeitspunkt';
    } else if (isOp(r)) {
      if (cfg.mode === 'vdc') value = vdiff(0);
      else if (cfg.mode === 'adc') value = part ? partOp(sim, part, 0)?.i[0] : undefined;
      else { value = undefined; note = 'Im Gleichstrom-Arbeitspunkt gibt es keinen Wechselanteil. Transient oder AC wählen.'; }
    }
  }
  if (needLeads && !leadsOk) note = 'Rote und schwarze Messleitung im Plan auf ein Netz setzen.';
  else if (!needLeads && !cfg.part) note = 'Bauteil für die Strommessung wählen.';
  const OL = cfg.mode === 'ohm' && value !== undefined && value > 1e9 * 0.5;
  const disp = value === undefined || !Number.isFinite(value) ? '– – – –' : OL ? 'O.L.' : fmtSI(value, '', 5).trim();
  const MODES: [MeterMode, string][] = [['vdc', 'V ⎓'], ['vac', 'V ~'], ['adc', 'A ⎓'], ['aac', 'A ~'], ['ohm', 'Ω'], ['hz', 'Hz']];
  return (
    <div className="inst">
      <div style={{ display: 'flex', flexDirection: 'column', gap: 8, flex: 1, minWidth: 0 }}>
        <div className="seg" style={{ alignSelf: 'flex-start' }}>{MODES.map(([m, l]) => <button key={m} className={cfg.mode === m ? 'on' : ''} onClick={() => setCfg({ ...cfg, mode: m })}>{l}</button>)}</div>
        <div className="big7">{disp}<small>{value !== undefined && !OL ? unit : ''}</small></div>
        <div className="note">{!sim && cfg.mode !== 'ohm' ? 'Noch keine Simulation.' : sim && !sim.res.ok && cfg.mode !== 'ohm' ? 'Simulation fehlgeschlagen: keine Anzeige.' : note}</div>
      </div>
      <div className="ctl">
        {needLeads ? <>
          <div className="row"><span style={{ color: '#e0343f' }}>● rot</span><button className="btn sm" onClick={() => pick('plus')}>{cfg.plus ? `Netz ${cfg.plus.net}` : 'im Plan wählen'}</button></div>
          <div className="row"><span>● COM</span><button className="btn sm" onClick={() => pick('minus')}>{cfg.minus ? `Netz ${cfg.minus.net}` : 'im Plan wählen'}</button></div>
          <div className="row"><button className="btn sm" onClick={() => { const z = pr.parts.find((p) => p.type === 'gnd'); if (z) setCfg({ ...cfg, minus: { net: '0', x: z.x, y: z.y } }); }} disabled={!pr.parts.some((p) => p.type === 'gnd')}>COM an Masse</button></div>
        </> : <div className="row"><span>Zange um</span><select value={cfg.part} onChange={(e) => setCfg({ ...cfg, part: e.target.value })}><option value="">Bauteil wählen</option>{parts.map((p) => <option key={p.id} value={p.id}>{p.name}</option>)}</select></div>}
        {cfg.mode !== 'ohm' && <div className="row"><span>Messzeit</span><select value={avg} onChange={(e) => setAvg(+e.target.value)}>{AVG.map(([v, l]) => <option key={v} value={v}>{l}</option>)}</select></div>}
        <div className="note">Spannung: rote und schwarze Messleitung auf Netze setzen. Strom: wie eine Stromzange um ein Bauteil, Richtung in Anschluss 1 hinein. Messzeit endet am Zeitpunkt im Schaltplan.</div>
      </div>
    </div>
  );
}

// ---------------------------------------------------------------- Leistung
export function Power({ sim, tIdx, avg, setAvg, fi }: { sim: Sim | null; tIdx: number; avg: number; setAvg: (v: number) => void; fi: number }) {
  if (!sim || !sim.res.ok) return <NoResult sim={sim} />;
  const r = sim.res;
  const rows: { name: string; type: string; u: number; i: number; p: number; q?: number; s?: number }[] = [];
  let info = '';
  for (const part of sim.pr.parts) {
    const d = PART[part.type];
    if (!d?.build || d.pins.length !== 2) continue;
    if (isTran(r)) {
      const [t0, t1] = avgWindow(r, tIdx, avg < 0 || avg > 0 ? avg : 20e-3);
      const s = partSeries(sim, part);
      if (!s.v || !s.i || !s.p) continue;
      const u = rms(r.t, s.v, t0, t1), i = rms(r.t, s.i, t0, t1);
      rows.push({ name: part.name, type: d.name, u, i, p: mean(r.t, s.p, t0, t1), s: u * i });
      info = `Effektivwerte und Wirkleistung (Mittelwert von u·i) über ${fmtSI(t0, 's')} … ${fmtSI(t1, 's')}.`;
    } else if (isAc(r)) {
      const z = partPhasor(sim, part, Math.min(fi, r.f.length - 1));
      if (!z) continue;
      const [vr, vi] = z.v, [ir, ii] = z.i;
      const P = 0.5 * (vr * ir + vi * ii), Q = 0.5 * (vi * ir - vr * ii);
      rows.push({ name: part.name, type: d.name, u: Math.hypot(vr, vi) / Math.SQRT2, i: Math.hypot(ir, ii) / Math.SQRT2, p: P, q: Q, s: Math.hypot(P, Q) });
      info = `AC-Analyse bei ${fmtSI(r.f[Math.min(fi, r.f.length - 1)], 'Hz')}: P = ½·Re(U·I*), Q = ½·Im(U·I*), Effektivwerte = Scheitelwert/√2.`;
    } else {
      const o = partOp(sim, part, 0);
      if (!o) continue;
      rows.push({ name: part.name, type: d.name, u: o.v[0] - o.v[1], i: o.i[0], p: o.p });
      info = 'Gleichstrom-Arbeitspunkt.';
    }
  }
  const ref = Math.max(1e-30, ...rows.map((x) => Math.max(Math.abs(x.p), x.s ?? 0)));
  for (const x of rows) { if (Math.abs(x.p) < ref * 1e-9) x.p = 0; if (x.q !== undefined && Math.abs(x.q) < ref * 1e-9) x.q = 0; }
  const pin = rows.filter((x) => x.p > 0).reduce((s, x) => s + x.p, 0), pout = -rows.filter((x) => x.p < 0).reduce((s, x) => s + x.p, 0);
  const ac = isAc(r), tr = isTran(r);
  return (
    <div className="inst">
      <div className="tbl">
        <table>
          <thead><tr><th>Bauteil</th><th>{tr || ac ? 'U eff' : 'U'}</th><th>{tr || ac ? 'I eff' : 'I'}</th><th>P</th>{ac && <th>Q</th>}{(tr || ac) && <th>S</th>}{(tr || ac) && <th>λ = P/S</th>}</tr></thead>
          <tbody>{rows.map((x) => <tr key={x.name}><td title={x.type}>{x.name}</td><td>{fmtSI(x.u, 'V')}</td><td>{fmtSI(x.i, 'A')}</td><td>{fmtSI(x.p, 'W')}</td>{ac && <td>{fmtSI(x.q ?? NaN, 'var')}</td>}{(tr || ac) && <td>{fmtSI(x.s ?? NaN, 'VA')}</td>}{(tr || ac) && <td>{x.s && x.s > ref * 1e-9 ? (x.p / x.s).toLocaleString('de-CH', { minimumFractionDigits: 3, maximumFractionDigits: 3 }) : '–'}</td>}</tr>)}</tbody>
        </table>
      </div>
      <div className="ctl">
        {tr && <div className="row"><span>Messzeit</span><select value={avg} onChange={(e) => setAvg(+e.target.value)}>{AVG.filter(([v]) => v !== 0).map(([v, l]) => <option key={v} value={v}>{l}</option>)}</select></div>}
        <div className="meas"><div>Aufgenommen {fmtSI(pin, 'W')}</div><div>Abgegeben {fmtSI(pout, 'W')}</div><div>Bilanz {fmtSI(Math.abs(pin - pout) < ref * 1e-9 ? 0 : pin - pout, 'W')}</div></div>
        <div className="note">{info} P &gt; 0: Bauteil nimmt Leistung auf, P &lt; 0: gibt ab (Quelle).</div>
      </div>
    </div>
  );
}

// ---------------------------------------------------------------- Ergebnisse
export function Results({ sim, tIdx, fi, name }: { sim: Sim | null; tIdx: number; fi: number; name: string }) {
  if (!sim || !sim.res.ok) return <NoResult sim={sim} />;
  const r = sim.res;
  const nets = Object.keys(isAc(r) ? r.nodes : isTran(r) ? r.nodes : r.nodes).filter((n) => n !== '0' && !n.includes(':')).sort((a, b) => a.localeCompare(b, 'de', { numeric: true }));
  const k = isTran(r) ? Math.min(tIdx, r.t.length - 1) : Math.min(fi, isAc(r) ? r.f.length - 1 : 0);
  function csv() {
    const sep = ';', num = (v: number) => String(v).replace('.', ',');
    let out = '';
    if (isTran(r)) {
      const cols = [...nets.map((n) => `U(${n})`), ...Object.keys(r.els).map((e) => `I(${e})`)];
      out = ['t/s', ...cols].join(sep) + '\n';
      for (let i = 0; i < r.t.length; i++) out += [num(r.t[i]), ...nets.map((n) => num(r.nodes[n][i])), ...Object.values(r.els).map((e) => num(e.i[0][i]))].join(sep) + '\n';
    } else if (isAc(r)) {
      out = ['f/Hz', ...nets.flatMap((n) => [`|U(${n})|/V`, `phi(${n})/°`])].join(sep) + '\n';
      for (let i = 0; i < r.f.length; i++) out += [num(r.f[i]), ...nets.flatMap((n) => [num(Math.hypot(r.nodes[n].re[i], r.nodes[n].im[i])), num(Math.atan2(r.nodes[n].im[i], r.nodes[n].re[i]) * 180 / Math.PI)])].join(sep) + '\n';
    } else {
      out = `Netz${sep}U/V\n` + nets.map((n) => `${n}${sep}${num(r.nodes[n])}`).join('\n') + `\n\nElement${sep}I/A${sep}P/W\n` + Object.entries(r.els).map(([n, e]) => `${n}${sep}${num(e.i[0])}${sep}${num(e.p)}`).join('\n') + '\n';
    }
    saveBlob(new Blob(['﻿' + out], { type: 'text/csv' }), `${name || 'Schaltung'}-${r.kind}.csv`);
  }
  const els = Object.keys(r.els);
  return (
    <div className="inst">
      <div className="tbl"><table>
        <thead><tr><th>Netz</th><th>{isAc(r) ? '|U| (Scheitel)' : 'U gegen Masse'}</th>{isAc(r) && <th>φ</th>}</tr></thead>
        <tbody>{nets.map((n) => {
          if (isAc(r)) { const z = r.nodes[n]; return <tr key={n}><td>{n}</td><td>{fmtSI(Math.hypot(z.re[k], z.im[k]), 'V')}</td><td>{fmtNum(Math.atan2(z.im[k], z.re[k]) * 180 / Math.PI, 4)}°</td></tr>; }
          return <tr key={n}><td>{n}</td><td>{fmtSI(isTran(r) ? r.nodes[n][k] : r.nodes[n], 'V')}</td></tr>;
        })}</tbody>
      </table></div>
      <div className="tbl"><table>
        <thead><tr><th>Element</th><th>I (Anschluss 1)</th>{!isAc(r) && <th>P</th>}</tr></thead>
        <tbody>{els.map((n) => {
          if (isAc(r)) { const e = r.els[n]; return <tr key={n}><td>{n}</td><td>{fmtSI(Math.hypot(e.re[0][k], e.im[0][k]), 'A')} ∠ {fmtNum(Math.atan2(e.im[0][k], e.re[0][k]) * 180 / Math.PI, 4)}°</td></tr>; }
          if (isTran(r)) { const e = r.els[n]; return <tr key={n}><td>{n}</td><td>{fmtSI(e.i[0][k], 'A')}</td><td>{fmtSI(e.p[k], 'W')}</td></tr>; }
          const e = r.els[n]; return <tr key={n}><td>{n}</td><td>{fmtSI(e.i[0], 'A')}</td><td>{fmtSI(e.p, 'W')}</td></tr>;
        })}</tbody>
      </table></div>
      <div className="ctl" style={{ width: 190 }}>
        <div className="meas">{isTran(r) ? `t = ${fmtSI(r.t[k], 's')}` : isAc(r) ? `f = ${fmtSI(r.f[k], 'Hz')}` : 'Arbeitspunkt'}</div>
        <button className="btn sm" onClick={csv}>Als CSV speichern</button>
        <div className="note">Ströme fliessen positiv in Anschluss 1 des Elements hinein.</div>
      </div>
    </div>
  );
}

// ---------------------------------------------------------------- Diagnose
export function Diagnostics({ diags, sim, onPick }: { diags: Diagnostic[]; sim: Sim | null; onPick: (d: Diagnostic) => void }) {
  const r = sim?.res;
  const stats: ReactNode = !sim ? 'Noch keine Simulation.' : !r?.ok ? <span className="bad">Fehlgeschlagen ({r?.code}): {r?.error}</span>
    : isTran(r) ? `Transient: ${r.steps} Schritte, ${r.rejected} verworfen, ${r.t.length} Punkte, ${fmtNum(sim.ms, 3)} ms`
    : isAc(r) ? `AC: ${r.f.length} Frequenzpunkte, Arbeitspunkt in ${r.op.iterations} Iterationen, ${fmtNum(sim.ms, 3)} ms`
    : `Arbeitspunkt in ${r.iterations} Newton-Iterationen, ${fmtNum(sim.ms, 3)} ms`;
  return (
    <div className="inst" style={{ flexDirection: 'column', gap: 4, overflow: 'auto' }}>
      <div className="note">{stats}</div>
      {diags.length === 0 && sim?.res.ok && <div className="diag info"><i>✓</i>Keine Auffälligkeiten.</div>}
      {diags.map((d, i) => <div key={i} className={'diag ' + d.level} onClick={() => onPick(d)} title="Klicken: betroffene Stellen im Plan markieren">
        <i>{d.level === 'error' ? '✕' : d.level === 'warning' ? '!' : 'i'}</i><span>{d.text}</span>
      </div>)}
    </div>
  );
}

import { useEffect, useRef, useState } from 'react';
import { Icon } from '../../suite/icons';
import { moduleSettings, setModuleSettings } from '../../suite/settings';
import { saveBlob } from '../shared/save';
import { check, cid, CKINDS, closed, EXAMPLES, initState, isInput, OKINDS, remaining, step, type CKind, type Circuit, type Contact, type OKind, type Path, type State } from './sim';

const G = 64, TOP = 40, COLW = 56; // Glied-Höhe, L-Schiene, Spaltenbreite je Parallelkontakt
const LIVE = '#e0482f', DEAD = '#9aa0a8';

export default function CircuitModule() {
  const saved = moduleSettings<{ c: Circuit | null }>('circuit', { c: null });
  const [c, setC] = useState<Circuit>(saved.c && saved.c.paths ? saved.c : EXAMPLES[0].make());
  const [s, setS] = useState<State>(initState());
  const sRef = useRef(s); sRef.current = s;
  const cRef = useRef(c); cRef.current = c;
  const [selPath, setSelPath] = useState<string | null>(null);
  const [info, setInfo] = useState(EXAMPLES[0].info);
  const [now, setNow] = useState(Date.now());
  const [msg, setMsg] = useState('');
  const svg = useRef<SVGSVGElement>(null);

  useEffect(() => { setModuleSettings('circuit', { c }); }, [c]);
  // Simulation läuft ständig (Zeitrelais)
  useEffect(() => {
    const t = setInterval(() => { const n = Date.now(); setNow(n); setS((st) => step(cRef.current, st, n)); }, 80);
    return () => clearInterval(t);
  }, []);
  const apply = (fn: (st: State) => void) => setS((st) => { const n = { ...st, pressed: new Set(st.pressed), latched: new Set(st.latched) }; fn(n); return step(cRef.current, n, Date.now()); });
  const press = (ref: string, on: boolean) => apply((n) => { on ? n.pressed.add(ref) : n.pressed.delete(ref); });
  const toggle = (ref: string) => apply((n) => { n.latched.has(ref) ? n.latched.delete(ref) : n.latched.add(ref); });
  useEffect(() => { const up = () => apply((n) => n.pressed.clear()); addEventListener('pointerup', up); return () => removeEventListener('pointerup', up); }, []);

  // ---------- Layout ----------
  const widths = c.paths.map((p) => Math.max(1, ...p.groups.map((g) => g.length)) * COLW + 34);
  const xs: number[] = []; widths.reduce((x, w, i) => { xs[i] = x; return x + w; }, 30);
  const maxG = Math.max(1, ...c.paths.map((p) => p.groups.length));
  const NY = TOP + maxG * G + 120, W = 30 + widths.reduce((a, b) => a + b, 0) + 30;

  // ---------- Bearbeiten ----------
  const sp = c.paths.find((p) => p.id === selPath) || null;
  const updPath = (id: string, fn: (p: Path) => Path) => setC({ ...c, paths: c.paths.map((p) => (p.id === id ? fn(p) : p)) });
  const refsOf = (pref: string) => [...new Set(c.paths.flatMap((p) => [p.out.ref, ...p.groups.flat().map((x) => x.ref)]).filter((r) => r.startsWith(pref)))];
  const nextRef = (pref: string) => { let i = 1; const used = new Set(refsOf(pref)); while (used.has(pref + i)) i++; return pref + i; };
  const defRef = (k: CKind) => (k.startsWith('KT') ? refsOf('KT')[0] || 'KT1' : k.startsWith('K') ? refsOf('K').filter((r) => !r.startsWith('KT'))[0] || 'K1' : k.startsWith('F') ? 'F1' : k.startsWith('B') ? nextRef('B') : k === 'ESTOP' ? 'S0' : nextRef('S'));

  function exportSvg() {
    if (!svg.current) return;
    const txt = new XMLSerializer().serializeToString(svg.current);
    saveBlob(new Blob([`<?xml version="1.0" encoding="UTF-8"?>\n${txt}`], { type: 'image/svg+xml' }), `${c.name || 'Schaltung'}.svg`).then(setMsg);
  }
  function exportJson() { saveBlob(new Blob([JSON.stringify(c, null, 2)], { type: 'application/json' }), `${c.name || 'Schaltung'}.schaltung.json`).then(setMsg); }
  async function importJson(f?: File) {
    if (!f) return;
    try { const x = JSON.parse(await f.text()); if (!Array.isArray(x.paths)) throw new Error('keine Schaltung'); setC(x); setS(initState()); setSelPath(null); setMsg(`${f.name} geladen`); }
    catch (e: any) { setMsg('Datei nicht lesbar: ' + String(e?.message || e)); }
  }
  const warnings = check(c);
  const inputs = [...new Map(c.paths.flatMap((p) => p.groups.flat()).filter((x) => isInput(x.kind)).map((x) => [x.ref + (x.kind === 'F_NO' ? '' : ''), x])).values()].filter((x, i, a) => a.findIndex((y) => y.ref === x.ref) === i);

  return (
    <div className="circ">
      <div className="card circ-tools">
        <select className="sel" style={{ width: 'auto' }} value="" onChange={(e) => { const ex = EXAMPLES[+e.target.value]; if (ex) { setC(ex.make()); setS(initState()); setInfo(ex.info); setSelPath(null); } }}>
          <option value="">Beispiel laden …</option>{EXAMPLES.map((x, i) => <option key={x.name} value={i}>{x.name}</option>)}
        </select>
        <button className="btn sm" onClick={() => { setC({ name: 'Neue Schaltung', paths: [] }); setS(initState()); setInfo(''); setSelPath(null); }}>Leer</button>
        <button className="btn sm" onClick={() => { const p: Path = { id: cid(), groups: [[{ id: cid(), kind: 'S_NO', ref: nextRef('S') }]], out: { kind: 'K', ref: nextRef('K') } }; setC({ ...c, paths: [...c.paths, p] }); setSelPath(p.id); }}><Icon name="plus" />Strompfad</button>
        <button className="btn sm" onClick={() => setS(initState())} title="Alle Schalter zurück, Spulen aus">Zurücksetzen</button>
        <span className="sep" />
        <button className="btn sm" onClick={exportSvg}>Als SVG</button>
        <button className="btn sm" onClick={exportJson}>Speichern</button>
        <label className="btn sm">Öffnen<input type="file" hidden accept=".json" onChange={(e) => { importJson(e.target.files?.[0]); e.target.value = ''; }} /></label>
        {s.unstable && <span className="bad" style={{ fontSize: 13, fontWeight: 600 }}>Schaltung schwingt (kein stabiler Zustand)</span>}
      </div>

      <div className="circ-body">
        <div className="card circ-plan">
          {info && <p className="hint" style={{ margin: '0 0 6px' }}>{info}</p>}
          <div className="circ-inputs">
            {inputs.map((x) => {
              const momentary = x.kind === 'S_NO' || x.kind === 'S_NC';
              const active = momentary ? s.pressed.has(x.ref) : s.latched.has(x.ref);
              const label = x.kind === 'F' || x.kind === 'F_NO' ? (active ? 'ausgelöst – zurücksetzen' : 'auslösen') : x.kind === 'ESTOP' ? (active ? 'gedrückt – entriegeln' : 'drücken') : '';
              return <button key={x.ref} className={'btn sm' + (active ? ' pri' : '')}
                onPointerDown={momentary ? (e) => { e.preventDefault(); press(x.ref, true); } : undefined}
                onClick={momentary ? undefined : () => toggle(x.ref)}>{x.ref}{x.label ? ` ${x.label}` : ''}{label ? ` · ${label}` : ''}</button>;
            })}
          </div>
          <div className="circ-scroll">
            <svg ref={svg} xmlns="http://www.w3.org/2000/svg" viewBox={`0 0 ${W} ${NY + 30}`} width={W} height={NY + 30} className="circ-svg" fontFamily="Arial, sans-serif">
              <rect width={W} height={NY + 30} fill="#fff" />
              <line x1={14} y1={TOP} x2={W - 14} y2={TOP} stroke={LIVE} strokeWidth={2.5} /><text x={4} y={TOP + 4} fontSize={12} fontWeight={700} fill={LIVE}>L</text>
              <line x1={14} y1={NY} x2={W - 14} y2={NY} stroke="#2f7bf6" strokeWidth={2.5} /><text x={4} y={NY + 4} fontSize={12} fontWeight={700} fill="#2f7bf6">N</text>
              {c.paths.map((p, pi) => {
                const live = s.live.get(p.id) || [], cols = Math.max(1, ...p.groups.map((g) => g.length));
                const cx = xs[pi] + 20 + ((cols - 1) * COLW) / 2;
                const outOn = !!s.outs.get(p.id);
                const yEnd = TOP + p.groups.length * G;
                const rem = remaining(p, s, now);
                return (
                  <g key={p.id} className={'cpath' + (selPath === p.id ? ' sel' : '')}>
                    <rect x={xs[pi] + 2} y={TOP + 4} width={widths[pi] - 4} height={NY - TOP - 8} fill={selPath === p.id ? 'rgba(47,123,246,.06)' : 'transparent'} rx={6} onClick={() => setSelPath(p.id)} style={{ cursor: 'pointer' }} />
                    <text x={cx} y={NY + 20} fontSize={11} textAnchor="middle" fill="#5a6068">{pi + 1}</text>
                    {p.groups.map((g, gi) => {
                      const yTop = TOP + gi * G, inLive = gi === 0 ? true : live[gi - 1], outLive = live[gi];
                      const gx0 = cx - ((g.length - 1) * COLW) / 2;
                      return (
                        <g key={gi}>
                          {g.length > 1 && <line x1={gx0} y1={yTop + 6} x2={gx0 + (g.length - 1) * COLW} y2={yTop + 6} stroke={inLive ? LIVE : DEAD} strokeWidth={2} />}
                          {g.length > 1 && <line x1={gx0} y1={yTop + G - 6} x2={gx0 + (g.length - 1) * COLW} y2={yTop + G - 6} stroke={outLive ? LIVE : DEAD} strokeWidth={2} />}
                          {g.length > 1 && <><line x1={cx} y1={yTop} x2={cx} y2={yTop + 6} stroke={inLive ? LIVE : DEAD} strokeWidth={2} /><line x1={cx} y1={yTop + G - 6} x2={cx} y2={yTop + G} stroke={outLive ? LIVE : DEAD} strokeWidth={2} /></>}
                          {g.map((x, xi) => <Sym key={x.id} x={x} cx={gx0 + xi * COLW} y0={g.length > 1 ? yTop + 6 : yTop} y1={g.length > 1 ? yTop + G - 6 : yTop + G} inLive={!!inLive} closedNow={closed(x, s)}
                            s={s} onPress={(on) => press(x.ref, on)} onToggle={() => toggle(x.ref)} />)}
                        </g>
                      );
                    })}
                    <line x1={cx} y1={yEnd} x2={cx} y2={NY - 56} stroke={outOn ? LIVE : DEAD} strokeWidth={2} />
                    <Out p={p} cx={cx} y={NY - 56} on={outOn} s={s} rem={rem} />
                    <line x1={cx} y1={NY - 22} x2={cx} y2={NY} stroke={DEAD} strokeWidth={2} />
                  </g>
                );
              })}
            </svg>
          </div>
          {warnings.map((w) => <p key={w} className="warn" style={{ margin: 0, fontSize: 12.5 }}>{w}</p>)}
        </div>

        <aside className="card circ-side">
          <label className="fld"><span>Name</span><input value={c.name} onChange={(e) => setC({ ...c, name: e.target.value })} /></label>
          {!sp ? <p className="muted" style={{ margin: 0, fontSize: 13 }}>Strompfad im Plan anklicken, um ihn zu bearbeiten. Taster im Plan oder oben anklicken und halten, Schalter, Not-Aus, Motorschutz und Endschalter einmal anklicken.</p> : (<>
            <div className="row" style={{ justifyContent: 'space-between' }}><h3>Strompfad {c.paths.indexOf(sp) + 1}</h3>
              <div className="row">
                <button className="btn sm ghost" title="Nach links" onClick={() => { const i = c.paths.indexOf(sp); if (i > 0) { const ps = [...c.paths]; [ps[i - 1], ps[i]] = [ps[i], ps[i - 1]]; setC({ ...c, paths: ps }); } }}>←</button>
                <button className="btn sm ghost" title="Nach rechts" onClick={() => { const i = c.paths.indexOf(sp); if (i < c.paths.length - 1) { const ps = [...c.paths]; [ps[i + 1], ps[i]] = [ps[i], ps[i + 1]]; setC({ ...c, paths: ps }); } }}>→</button>
                <button className="btn sm ghost" onClick={() => { setC({ ...c, paths: c.paths.filter((p) => p.id !== sp.id) }); setSelPath(null); }}><Icon name="x" /></button>
              </div></div>
            {sp.groups.map((g, gi) => (
              <div key={gi} className="circ-group">
                <div className="row" style={{ justifyContent: 'space-between' }}><small className="muted">Glied {gi + 1}{g.length > 1 ? ' (parallel)' : ''}</small>
                  <div className="row">
                    <button className="mini-btn" title="Nach oben" onClick={() => updPath(sp.id, (p) => { const gs = [...p.groups]; if (gi > 0) [gs[gi - 1], gs[gi]] = [gs[gi], gs[gi - 1]]; return { ...p, groups: gs }; })}>↑</button>
                    <button className="mini-btn" title="Parallelen Kontakt dazu" onClick={() => updPath(sp.id, (p) => ({ ...p, groups: p.groups.map((x, i) => (i === gi ? [...x, { id: cid(), kind: 'K_NO', ref: defRef('K_NO') }] : x)) }))}>+ parallel</button>
                  </div></div>
                {g.map((x, xi) => (
                  <div key={x.id} className="circ-contact">
                    <select value={x.kind} onChange={(e) => updPath(sp.id, (p) => ({ ...p, groups: p.groups.map((gg, i) => (i === gi ? gg.map((y, j) => (j === xi ? { ...y, kind: e.target.value as CKind, ref: y.ref } : y)) : gg)) }))}>
                      {Object.entries(CKINDS).map(([k, l]) => <option key={k} value={k}>{l}</option>)}
                    </select>
                    <input value={x.ref} title="Kennzeichen (S1, K1, KT1, F1, B1)" onChange={(e) => updPath(sp.id, (p) => ({ ...p, groups: p.groups.map((gg, i) => (i === gi ? gg.map((y, j) => (j === xi ? { ...y, ref: e.target.value.toUpperCase() } : y)) : gg)) }))} />
                    <input value={x.label || ''} placeholder="Text" onChange={(e) => updPath(sp.id, (p) => ({ ...p, groups: p.groups.map((gg, i) => (i === gi ? gg.map((y, j) => (j === xi ? { ...y, label: e.target.value } : y)) : gg)) }))} />
                    <button className="mini-btn" onClick={() => updPath(sp.id, (p) => ({ ...p, groups: p.groups.map((gg, i) => (i === gi ? gg.filter((_, j) => j !== xi) : gg)).filter((gg) => gg.length) }))}>✕</button>
                  </div>
                ))}
              </div>
            ))}
            <button className="btn sm" onClick={() => updPath(sp.id, (p) => ({ ...p, groups: [...p.groups, [{ id: cid(), kind: 'S_NO', ref: nextRef('S') }]] }))}><Icon name="plus" />Kontakt in Reihe</button>
            <h3>Ausgang</h3>
            <div className="circ-contact">
              <select value={sp.out.kind} onChange={(e) => { const k = e.target.value as OKind; updPath(sp.id, (p) => ({ ...p, out: { ...p.out, kind: k, ref: k.startsWith('KT') ? (p.out.ref.startsWith('KT') ? p.out.ref : nextRef('KT')) : k === 'K' ? (p.out.ref.startsWith('K') && !p.out.ref.startsWith('KT') ? p.out.ref : nextRef('K')) : k === 'M' ? nextRef('M') : k === 'H' ? nextRef('H') : nextRef('P'), time: k.startsWith('KT') ? p.out.time ?? 3 : undefined } })); }}>
                {Object.entries(OKINDS).map(([k, l]) => <option key={k} value={k}>{l}</option>)}
              </select>
              <input value={sp.out.ref} onChange={(e) => updPath(sp.id, (p) => ({ ...p, out: { ...p.out, ref: e.target.value.toUpperCase() } }))} />
              <input value={sp.out.label || ''} placeholder="Text" onChange={(e) => updPath(sp.id, (p) => ({ ...p, out: { ...p.out, label: e.target.value } }))} />
            </div>
            {sp.out.kind.startsWith('KT') && <label className="fld"><span>Zeit (s)</span><input type="number" min={0} step={0.5} value={sp.out.time ?? 3} onChange={(e) => updPath(sp.id, (p) => ({ ...p, out: { ...p.out, time: Math.max(0, +e.target.value) } }))} /></label>}
            {sp.out.kind === 'H' && <label className="fld"><span>Farbe</span><input type="color" value={sp.out.color || '#2fa45a'} onChange={(e) => updPath(sp.id, (p) => ({ ...p, out: { ...p.out, color: e.target.value } }))} /></label>}
          </>)}
          {msg && <p className="hint" style={{ margin: 0 }}>{msg}</p>}
        </aside>
      </div>
    </div>
  );
}

/** Kontakt-Symbol, senkrecht zwischen y0 und y1 */
function Sym({ x, cx, y0, y1, inLive, closedNow, s, onPress, onToggle }: { x: Contact; cx: number; y0: number; y1: number; inLive: boolean; closedNow: boolean; s: State; onPress: (on: boolean) => void; onToggle: () => void }) {
  const m = (y0 + y1) / 2, a = m - 11, b = m + 11;
  const outLive = inLive && closedNow;
  const col = (l: boolean) => (l ? LIVE : DEAD);
  const nc = x.kind.endsWith('NC') || x.kind === 'ESTOP' || x.kind === 'F';
  const momentary = x.kind === 'S_NO' || x.kind === 'S_NC';
  const clickable = isInput(x.kind);
  const actuated = momentary ? s.pressed.has(x.ref) : clickable ? s.latched.has(x.ref) : x.kind.startsWith('KT') ? !!s.timer.get(x.ref)?.out : !!s.coil.get(x.ref);
  // Schaltglied: geschlossen = senkrecht, offen = schräg
  const blade = closedNow ? <line x1={cx} y1={b} x2={cx - 2} y2={a} stroke={col(outLive)} strokeWidth={2.2} /> : <line x1={cx} y1={b} x2={cx - 11} y2={a + 2} stroke={DEAD} strokeWidth={2.2} />;
  const handlers = clickable ? (momentary ? { onPointerDown: (e: React.PointerEvent) => { e.preventDefault(); onPress(true); } } : { onClick: onToggle }) : {};
  return (
    <g {...handlers} style={{ cursor: clickable ? 'pointer' : 'default' }}>
      <rect x={cx - 26} y={a - 6} width={44} height={b - a + 12} fill="transparent" />
      <line x1={cx} y1={y0} x2={cx} y2={a} stroke={col(inLive)} strokeWidth={2} />
      <line x1={cx} y1={b} x2={cx} y2={y1} stroke={col(outLive)} strokeWidth={2} />
      {nc && <line x1={cx} y1={a} x2={cx + 6} y2={a} stroke={col(inLive)} strokeWidth={2} />}
      {blade}
      {/* Betätigung */}
      {(momentary || x.kind === 'SW' || x.kind === 'ESTOP' || x.kind.startsWith('B')) && <line x1={cx - 6} y1={m} x2={cx - 20} y2={m} stroke="#444" strokeWidth={1.2} strokeDasharray="3 2" />}
      {momentary && <line x1={cx - 20} y1={m - 5} x2={cx - 20} y2={m + 5} stroke="#444" strokeWidth={1.6} />}
      {x.kind === 'SW' && <path d={`M${cx - 20} ${m - 5} L${cx - 23} ${m - 5} L${cx - 23} ${m + 5} L${cx - 20} ${m + 5}`} stroke="#444" fill="none" strokeWidth={1.4} />}
      {x.kind === 'ESTOP' && <path d={`M${cx - 20} ${m - 7} A7 7 0 0 0 ${cx - 20} ${m + 7} Z`} fill={actuated ? '#c01628' : '#e0482f'} />}
      {x.kind.startsWith('B') && <path d={`M${cx - 20} ${m - 5} L${cx - 26} ${m} L${cx - 20} ${m + 5}`} stroke="#444" fill="none" strokeWidth={1.4} />}
      {x.kind.startsWith('KT') && <path d={`M${cx - 6} ${m - 6} A6 6 0 0 1 ${cx - 6} ${m + 6}`} stroke="#444" fill="none" strokeWidth={1.2} />}
      {x.kind.startsWith('F') && <path d={`M${cx - 22} ${m - 4} l3 0 l0 8 l3 0 l0 -8 l3 0`} stroke="#444" fill="none" strokeWidth={1.2} />}
      <text x={cx + 9} y={m - 2} fontSize={11} fontWeight={700} fill={actuated ? '#2f7bf6' : '#15171a'}>{x.ref}</text>
      {x.label && <text x={cx + 9} y={m + 11} fontSize={9.5} fill="#5a6068">{x.label}</text>}
    </g>
  );
}

function Out({ p, cx, y, on, s, rem }: { p: Path; cx: number; y: number; on: boolean; s: State; rem: number | null }) {
  const o = p.out, col = on ? LIVE : '#444';
  const label = <><text x={cx + 18} y={y + 14} fontSize={11} fontWeight={700} fill="#15171a">{o.ref}</text>{o.label && <text x={cx + 18} y={y + 26} fontSize={9.5} fill="#5a6068">{o.label}</text>}</>;
  if (o.kind === 'H') return <g><circle cx={cx} cy={y + 17} r={11} fill={on ? o.color || '#2fa45a' : '#fff'} stroke={col} strokeWidth={2} style={on ? { filter: `drop-shadow(0 0 6px ${o.color || '#2fa45a'})` } : undefined} /><path d={`M${cx - 7.5} ${y + 9.5} L${cx + 7.5} ${y + 24.5} M${cx + 7.5} ${y + 9.5} L${cx - 7.5} ${y + 24.5}`} stroke={col} strokeWidth={1.5} /><line x1={cx} y1={y} x2={cx} y2={y + 6} stroke={col} strokeWidth={2} /><line x1={cx} y1={y + 28} x2={cx} y2={y + 34} stroke={col} strokeWidth={2} />{label}</g>;
  if (o.kind === 'M') return <g><circle cx={cx} cy={y + 17} r={14} fill={on ? '#fde7e1' : '#fff'} stroke={col} strokeWidth={2} /><text x={cx} y={y + 22} fontSize={13} fontWeight={700} textAnchor="middle" fill={col}>M</text>{on && <path d={`M${cx - 9} ${y + 3} A14 14 0 0 1 ${cx + 9} ${y + 3}`} stroke={LIVE} strokeWidth={2} fill="none"><animateTransform attributeName="transform" type="rotate" from={`0 ${cx} ${y + 17}`} to={`360 ${cx} ${y + 17}`} dur="0.8s" repeatCount="indefinite" /></path>}{label}</g>;
  if (o.kind === 'P') return <g><path d={`M${cx - 12} ${y + 26} A12 12 0 0 1 ${cx + 12} ${y + 26} Z`} fill={on ? '#ffd166' : '#fff'} stroke={col} strokeWidth={2} /><line x1={cx} y1={y} x2={cx} y2={y + 14} stroke={col} strokeWidth={2} />{label}{on && <text x={cx} y={y - 4} fontSize={10} textAnchor="middle" fill={LIVE}>♪</text>}</g>;
  // Spulen
  const timer = o.kind !== 'K';
  return <g>
    <rect x={cx - 14} y={y + 4} width={28} height={26} fill={on ? '#fde7e1' : '#fff'} stroke={col} strokeWidth={2} />
    {o.kind === 'KT_ON' && <rect x={cx - 14} y={y + 4} width={10} height={26} fill={col} opacity={0.9} />}
    {o.kind === 'KT_OFF' && <path d={`M${cx - 14} ${y + 4} L${cx - 4} ${y + 30} M${cx - 4} ${y + 4} L${cx - 14} ${y + 30}`} stroke={col} strokeWidth={1.5} />}
    <line x1={cx} y1={y} x2={cx} y2={y + 4} stroke={col} strokeWidth={2} /><line x1={cx} y1={y + 30} x2={cx} y2={y + 34} stroke={col} strokeWidth={2} />
    {label}
    {timer && <text x={cx + 18} y={y + 38} fontSize={9.5} fill={rem != null ? LIVE : '#5a6068'}>{rem != null ? `${rem.toFixed(1)} s` : `${p.out.time ?? 3} s`}</text>}
  </g>;
}

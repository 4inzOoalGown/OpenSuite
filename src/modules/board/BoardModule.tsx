// Platinenhalter: Halter mit Abstandshaltern für eine Platine, druckfertig als STL/3MF und parametrisch als OpenSCAD.
import { useEffect, useMemo, useRef, useState } from 'react';
import * as THREE from 'three';
import { Icon } from '../../suite/icons';
import { desktop } from '../../suite/platform';
import { moduleSettings, setModuleSettings } from '../../suite/settings';
import { saveBlob } from '../shared/save';
import { useViewer } from '../shared/viewer3d';
import { to3mf, toStl, type Result } from '../print/model';
import { analyze, BOARDS, build, DEFAULTS, fmt, hexR, mountPositions, plateRect, scadText, SCREWS, topZ, validate, type Issue } from './model';

type Raw = any;
const clone = <T,>(v: T): T => JSON.parse(JSON.stringify(v));
const getP = (o: any, path: string) => path.split('.').reduce((c, k) => (c == null ? c : c[k]), o);
const setP = (o: any, path: string, v: unknown) => { const n = clone(o); const ks = path.split('.'); let c = n; for (const k of ks.slice(0, -1)) c = c[k] ??= {}; c[ks[ks.length - 1]] = v; return n; };
const safeName = (s: string) => (s || 'platinenhalter').replace(/[<>:"/\\|?*]/g, '_');

export default function BoardModule() {
  const [raw, setRaw] = useState<Raw>(() => moduleSettings('board', { raw: clone(DEFAULTS) }).raw);
  const [res, setRes] = useState<Result | null>(null);
  const [busy, setBusy] = useState(false);
  const [msg, setMsg] = useState('');
  const [showPcb, setShowPcb] = useState(true);
  const [slicers, setSlicers] = useState<string[]>([]);
  const [slicer, setSlicer] = useState('');
  const fileRef = useRef<HTMLInputElement>(null);
  const [ref, viewer] = useViewer({ zUp: true });
  const v = useMemo(() => validate(raw), [raw]);
  const errs = v.errors, bad = new Set(v.issues.flatMap((i) => i.paths));

  useEffect(() => { setModuleSettings('board', { raw }); }, [raw]);
  useEffect(() => { desktop?.slicers().then((l) => { setSlicers(l); setSlicer(l[0] || ''); }); }, []);

  // Geometrie nur rechnen, wenn alle Zahlen gültig sind (Fehler im Mass sperren nur den Export)
  useEffect(() => {
    if (!v.ok) { setRes(null); return; }
    let stop = false;
    setBusy(true);
    const t = setTimeout(async () => {
      try { const r = await build(v.p); if (!stop) setRes(r); }
      catch (e: any) { if (!stop) { setRes(null); setMsg('Geometrie konnte nicht berechnet werden: ' + String(e?.message || e)); } }
      finally { if (!stop) setBusy(false); }
    }, 100);
    return () => { stop = true; clearTimeout(t); };
  }, [v]);

  const [fitted, setFitted] = useState(false);
  useEffect(() => {
    if (!viewer) return;
    const g = new THREE.Group();
    if (res?.idx.length) {
      const geo = new THREE.BufferGeometry();
      geo.setAttribute('position', new THREE.BufferAttribute(res.pos, 3));
      geo.setIndex(new THREE.BufferAttribute(res.idx, 1));
      const flat = geo.toNonIndexed(); flat.computeVertexNormals(); geo.dispose();
      g.add(new THREE.Mesh(flat, new THREE.MeshStandardMaterial({ color: 0xd08a52, roughness: 0.55, metalness: 0.05 })));
      if (showPcb) {
        const p = v.p;
        const pcb = new THREE.Mesh(new THREE.BoxGeometry(p.pcb.length, p.pcb.width, p.pcb.thickness), new THREE.MeshStandardMaterial({ color: 0x2f8a4a, transparent: true, opacity: 0.35, depthWrite: false }));
        pcb.position.set(p.pcb.length / 2, p.pcb.width / 2, topZ(p) + p.pcb.thickness / 2);
        g.add(pcb);
      }
    }
    viewer.set(g, !fitted);
    if (!fitted && res) setFitted(true);
    if (res) viewer.setGrid(new THREE.Box3(new THREE.Vector3(...res.min), new THREE.Vector3(...res.max)));
  }, [viewer, res, showPcb]);

  const set = (path: string, val: unknown) => setRaw((r: Raw) => setP(r, path, val));
  const field = (path: string, label: string, unit = 'mm', hint?: string) => (
    <label className={'fld ph-fld' + (bad.has(path) ? ' ph-bad' : '')} title={hint}>
      <span>{label}</span>
      <span className="ph-in"><input id={'ph-' + path} inputMode="decimal" value={String(getP(raw, path) ?? '')} onChange={(e) => set(path, e.target.value)} /><i>{unit}</i></span>
    </label>
  );
  const holes: any[] = Array.isArray(raw.holes) ? raw.holes : [];
  const setHole = (i: number, k: string, val: unknown) => set(`holes.${i}.${k}`, val);
  const addHole = (x = 10, y = 10) => set('holes', [...holes, { x: +x.toFixed(2), y: +y.toFixed(2), d: holes[holes.length - 1]?.d ?? 3.2 }]);

  function applyScrew(name: string) {
    const s = SCREWS[name];
    setRaw((r: Raw) => {
      let n = setP(r, 'screw.drill_d', r.screw?.mode === 'through' ? s.through : s.pilot);
      n = setP(n, 'screw.nut_af', s.nut_af); n = setP(n, 'screw.nut_h', s.nut_h);
      n = setP(n, 'mount.d', s.through);
      return setP(n, 'mount.head_d', s.head);
    });
  }
  function applyBoard(i: number) {
    const b = BOARDS[i], s = SCREWS[b.screw];
    setRaw((r: Raw) => {
      let n = setP(r, 'pcb', { length: b.pcb[0], width: b.pcb[1], thickness: b.pcb[2] });
      n = setP(n, 'holes', clone(b.holes));
      n = setP(n, 'name', b.name.toLowerCase().replace(/[^a-z0-9]+/g, '_').replace(/^_|_$/g, ''));
      n = setP(n, 'screw.drill_d', n.screw?.mode === 'through' ? s.through : s.pilot);
      n = setP(n, 'standoff.outer_d', Math.max(Number(getP(n, 'standoff.outer_d')) || 0, +(s.pilot + 4.4).toFixed(1)));
      return n;
    });
    setFitted(false);
  }

  async function exportAs(kind: 'stl' | '3mf' | 'scad' | 'json') {
    setMsg('');
    const name = safeName(v.p.name);
    if (kind === 'json') { setMsg(await saveBlob(new Blob([JSON.stringify(raw, null, 2)], { type: 'application/json' }), `${name}.json`)); return; }
    if (errs.length) { setMsg('Export gesperrt: zuerst die rot markierten Masse korrigieren.'); return; }
    if (kind === 'scad') { setMsg(await saveBlob(new Blob([scadText(v.p)], { type: 'text/plain' }), `${name}.scad`)); return; }
    const r = await build(v.p);
    const a = analyze(r);
    if (!a.closed || !r.idx.length) { setMsg(`Das Netz ist nicht geschlossen (${a.open} offene Kanten, ${a.degenerate} entartete Dreiecke) – es wurde nichts gespeichert.`); return; }
    const blob = kind === 'stl' ? new Blob([toStl(r, name) as BlobPart], { type: 'model/stl' }) : await to3mf(r, name);
    setMsg(await saveBlob(blob, `${name}.${kind}`) + ` · geprüft: geschlossen, ${r.tris.toLocaleString('de-CH')} Dreiecke, ${(r.volume / 1000).toFixed(2)} cm³`);
  }
  async function toSlicer() {
    if (!desktop || errs.length) return;
    const r = await build(v.p);
    if (!analyze(r).closed) { setMsg('Das Netz ist nicht geschlossen – nicht an den Slicer geschickt.'); return; }
    const p = await desktop.openInSlicer(slicer, safeName(v.p.name) + '.3mf', new Uint8Array(await (await to3mf(r, v.p.name)).arrayBuffer()));
    setMsg(slicer ? `In ${slicer} geöffnet: ${p}` : `Mit dem Standardprogramm geöffnet: ${p}`);
  }
  async function load(f?: File) {
    if (!f) return;
    try { const j = JSON.parse(await f.text()); setRaw(j); setFitted(false); setMsg(`${f.name} geladen.`); }
    catch { setMsg(`${f.name} ist keine gültige JSON-Datei.`); }
  }
  const focus = (i: Issue) => { const el = document.getElementById('ph-' + i.paths.find((p) => document.getElementById('ph-' + p))); el?.focus(); el?.scrollIntoView({ block: 'center', behavior: 'smooth' }); };

  const mode = getP(raw, 'screw.mode') === 'through' ? 'through' : 'pilot';
  return (
    <div className="ph">
      <aside className="card ph-side">
        <div className="ph-row2">
          <label className="fld"><span>Vorlage</span><select defaultValue="" onChange={(e) => { if (e.target.value !== '') applyBoard(+e.target.value); e.target.value = ''; }}><option value="">Platine wählen …</option>{BOARDS.map((b, i) => <option key={b.name} value={i}>{b.name}</option>)}</select></label>
          <label className="fld"><span>Schraube</span><select defaultValue="" onChange={(e) => { if (e.target.value) applyScrew(e.target.value); e.target.value = ''; }}><option value="">Werte für …</option>{Object.keys(SCREWS).map((k) => <option key={k}>{k}</option>)}</select></label>
        </div>
        <h3>Platine</h3>
        <div className="ph-grid">{field('pcb.length', 'Länge X')}{field('pcb.width', 'Breite Y')}{field('pcb.thickness', 'Dicke')}</div>
        <h3>Löcher der Platine</h3>
        <p className="hint">X/Y = Lochmitte ab der <b>linken unteren Ecke</b> der Platine (roter Punkt in der Draufsicht). Ø = Loch in der Platine.</p>
        <table className="ph-holes">
          <thead><tr><th>#</th><th>X</th><th>Y</th><th>Ø</th><th /></tr></thead>
          <tbody>{holes.map((h, i) => (
            <tr key={i}>
              <td>{i + 1}</td>
              {(['x', 'y', 'd'] as const).map((k) => <td key={k}><input id={`ph-holes.${i}.${k}`} className={bad.has(`holes.${i}.${k}`) ? 'ph-bad' : ''} inputMode="decimal" value={String(h?.[k] ?? '')} onChange={(e) => setHole(i, k, e.target.value)} /></td>)}
              <td><button className="btn sm ghost" title="Loch löschen" onClick={() => set('holes', holes.filter((_, j) => j !== i))}><Icon name="x" /></button></td>
            </tr>))}
          </tbody>
        </table>
        <div className="row"><button className="btn sm" onClick={() => addHole()}>+ Loch</button><span className="hint">oder Doppelklick in die Draufsicht, Löcher dort ziehen</span></div>
        <h3>Grundplatte</h3>
        <div className="ph-grid">{field('base.thickness', 'Dicke')}{field('base.margin', 'Randzugabe', 'mm', 'Überstand der Grundplatte rund um die Platine')}{field('base.corner_r', 'Eckenradius')}</div>
        <h3>Abstandshalter</h3>
        <div className="ph-grid">{field('standoff.height', 'Höhe')}{field('standoff.outer_d', 'Aussen-Ø')}</div>
        <h3>Schraubloch im Halter</h3>
        <div className="seg ph-seg"><button className={mode === 'pilot' ? 'on' : ''} onClick={() => set('screw.mode', 'pilot')}>Pilotloch (selbstschneidend)</button><button className={mode === 'through' ? 'on' : ''} onClick={() => set('screw.mode', 'through')}>Durchgangsloch</button></div>
        <div className="ph-grid">
          {field('screw.drill_d', 'Bohr-Ø im Halter', 'mm', 'Unabhängig vom Lochdurchmesser der Platine')}
          {mode === 'pilot' && field('screw.pilot_depth', 'Pilotloch-Tiefe')}
        </div>
        {mode === 'pilot' && <label className="chk"><input type="checkbox" checked={!!getP(raw, 'screw.pilot_depth_auto')} onChange={(e) => set('screw.pilot_depth_auto', e.target.checked)} /> Tiefe = Abstandshalterhöhe</label>}
        {mode === 'through' && (<>
          <label className="chk"><input type="checkbox" checked={!!getP(raw, 'screw.nut_trap')} onChange={(e) => set('screw.nut_trap', e.target.checked)} /> Mutterfalle unten (Sechskant)</label>
          {getP(raw, 'screw.nut_trap') && <div className="ph-grid">{field('screw.nut_af', 'Schlüsselweite', 'mm', 'Schlüsselweite der Mutter + 0,3 mm Spiel')}{field('screw.nut_h', 'Höhe')}</div>}
        </>)}
        <h3>Befestigung der Grundplatte</h3>
        <label className="chk"><input type="checkbox" checked={!!getP(raw, 'mount.enabled')} onChange={(e) => set('mount.enabled', e.target.checked)} /> Vier Löcher in den Plattenecken</label>
        {getP(raw, 'mount.enabled') && <div className="ph-grid">{field('mount.d', 'Loch-Ø')}{field('mount.inset', 'Abstand vom Rand')}{field('mount.head_d', 'Kopf-Ø', 'mm', 'Für die Kollisionsprüfung mit den Abstandshaltern')}</div>}
        <h3>Qualität und Prüfung</h3>
        <div className="ph-grid">{field('quality.segments', 'Kreissegmente', '')}{field('quality.min_wall', 'Mindestwand')}</div>
      </aside>

      <section className="ph-main">
        <div className="card ph-top">
          <div className="ph-head"><b>Draufsicht</b><span className="muted">Ursprung (0 | 0) = linke untere Platinenecke · +X rechts · +Y oben</span></div>
          <TopView v={v} onMove={(i, x, y) => setRaw((r: Raw) => setP(setP(r, `holes.${i}.x`, +x.toFixed(2)), `holes.${i}.y`, +y.toFixed(2)))} onAdd={addHole} />
        </div>
        <div className="card ph-3d">
          <div className="ph-head"><b>3D-Vorschau</b><span className="muted">Ziehen: drehen · Rechts ziehen: verschieben · Rad: zoomen</span>
            <span className="grow" />
            <button className="btn sm" onClick={() => viewer?.fit()}>Einpassen</button>
            <button className="btn sm" onClick={() => viewer?.fit(new THREE.Vector3(0, 0, 1))}>Oben</button>
            <label className="chk"><input type="checkbox" checked={showPcb} onChange={(e) => setShowPcb(e.target.checked)} /> Platine</label>
            {busy && <span className="muted">rechnet …</span>}
          </div>
          <div ref={ref} className="ph-canvas" />
        </div>
      </section>

      <footer className="card ph-foot">
        <div className="ph-issues">
          {!v.issues.length && <p className="ok" style={{ margin: 0 }}>Alle Prüfungen bestanden.</p>}
          {v.issues.map((i, k) => (
            <button key={k} className={'ph-issue ' + i.level} onClick={() => focus(i)}>
              <b>{i.level === 'error' ? 'Fehler' : 'Hinweis'}</b> {i.msg}{i.fix && <span> → {i.fix}</span>}
            </button>))}
        </div>
        <div className="ph-export">
          <label className="fld"><span>Dateiname</span><input id="ph-name" value={String(raw.name ?? '')} onChange={(e) => set('name', e.target.value)} /></label>
          {res && <p className="hint" style={{ margin: 0 }}>{(res.max[0] - res.min[0]).toFixed(1)} × {(res.max[1] - res.min[1]).toFixed(1)} × {(res.max[2] - res.min[2]).toFixed(1)} mm · {(res.volume / 1000).toFixed(2)} cm³ · {res.tris.toLocaleString('de-CH')} Dreiecke</p>}
          <div className="row">
            <button className="btn pri" disabled={!!errs.length || !res} onClick={() => exportAs('stl')}><Icon name="download" />STL</button>
            <button className="btn" disabled={!!errs.length || !res} onClick={() => exportAs('3mf')}>3MF</button>
            <button className="btn" disabled={!!errs.length || !v.ok} onClick={() => exportAs('scad')}>OpenSCAD</button>
            {desktop && <button className="btn" disabled={!!errs.length || !res} onClick={toSlicer} title="Als 3MF im Slicer öffnen"><Icon name="print" />Slicer</button>}
            {desktop && slicers.length > 1 && <select className="sel" style={{ width: 'auto' }} value={slicer} onChange={(e) => setSlicer(e.target.value)}>{slicers.map((x) => <option key={x}>{x}</option>)}</select>}
          </div>
          <div className="row">
            <button className="btn sm" onClick={() => exportAs('json')}>Einstellungen speichern</button>
            <button className="btn sm" onClick={() => fileRef.current?.click()}>Einstellungen laden …</button>
            <button className="btn sm ghost" onClick={() => { setRaw(clone(DEFAULTS)); setFitted(false); }}>Zurücksetzen</button>
            <input ref={fileRef} type="file" accept=".json,application/json" hidden onChange={(e) => { load(e.target.files?.[0]); e.target.value = ''; }} />
          </div>
          {!!errs.length && <p className="bad" style={{ margin: 0 }}>Export gesperrt: {errs.length} {errs.length === 1 ? 'Fehler' : 'Fehler'} oben beheben.</p>}
          {msg && <p className="hint" style={{ margin: 0 }}>{msg}</p>}
        </div>
      </footer>
    </div>
  );
}

/** Draufsicht als SVG: Platte, Platine, Ursprung, Abstandshalter, Bohrungen, Befestigung; Löcher ziehbar */
function TopView({ v, onMove, onAdd }: { v: ReturnType<typeof validate>; onMove: (i: number, x: number, y: number) => void; onAdd: (x: number, y: number) => void }) {
  const p = v.p;
  const [x0, y0, x1, y1] = plateRect(p);
  const pad = Math.max(8, (x1 - x0) * 0.08);
  const vb = [x0 - pad, -(y1 + pad), x1 - x0 + 2 * pad, y1 - y0 + 2 * pad];
  const svgRef = useRef<SVGSVGElement>(null);
  const [drag, setDrag] = useState<number | null>(null);
  const [cur, setCur] = useState<[number, number] | null>(null);
  const toMm = (e: React.PointerEvent | React.MouseEvent): [number, number] => {
    const s = svgRef.current!, pt = s.createSVGPoint(); pt.x = e.clientX; pt.y = e.clientY;
    const q = pt.matrixTransform(s.getScreenCTM()!.inverse());
    return [q.x, -q.y];
  };
  const snap = (v: number) => Math.round(v * 10) / 10;
  const k = (x1 - x0) / 100; // Strichstärken relativ zur Grösse
  const cr = Math.min(p.base.corner_r, (x1 - x0) / 2, (y1 - y0) / 2);
  const badHole = (i: number) => v.issues.some((s) => s.level === 'error' && s.paths.some((q) => q.startsWith(`holes.${i}.`)));
  return (
    <div className="ph-svgwrap">
      <svg ref={svgRef} className="ph-svg" viewBox={vb.join(' ')} preserveAspectRatio="xMidYMid meet"
        onPointerMove={(e) => { const m = toMm(e); setCur(m); if (drag != null) onMove(drag, snap(m[0]), snap(m[1])); }}
        onPointerUp={() => setDrag(null)} onPointerLeave={() => { setDrag(null); setCur(null); }}
        onDoubleClick={(e) => { const [x, y] = toMm(e); if (x >= 0 && y >= 0 && x <= p.pcb.length && y <= p.pcb.width) onAdd(snap(x), snap(y)); }}>
        <g transform="scale(1,-1)">
          <rect x={x0} y={y0} width={x1 - x0} height={y1 - y0} rx={cr} className="ph-plate" style={{ strokeWidth: k * 0.4 }} />
          <rect x={0} y={0} width={p.pcb.length} height={p.pcb.width} className="ph-pcb" style={{ strokeWidth: k * 0.35 }} />
          {p.mount.enabled && mountPositions(p).map(([mx, my], i) => <g key={'m' + i}><circle cx={mx} cy={my} r={p.mount.head_d / 2} className="ph-head-c" style={{ strokeWidth: k * 0.2 }} /><circle cx={mx} cy={my} r={p.mount.d / 2} className="ph-drill" /></g>)}
          {p.holes.map((h, i) => (
            <g key={i} className={'ph-hole' + (badHole(i) ? ' err' : '') + (drag === i ? ' drag' : '')} onPointerDown={(e) => { (e.target as Element).setPointerCapture?.(e.pointerId); setDrag(i); e.stopPropagation(); }}>
              <circle cx={h.x} cy={h.y} r={p.standoff.outer_d / 2} className="ph-so" style={{ strokeWidth: k * 0.3 }} />
              {p.screw.mode === 'through' && p.screw.nut_trap && <polygon className="ph-nut" style={{ strokeWidth: k * 0.2 }} points={Array.from({ length: 6 }, (_, j) => `${h.x + hexR(p.screw.nut_af) * Math.cos((j * Math.PI) / 3)},${h.y + hexR(p.screw.nut_af) * Math.sin((j * Math.PI) / 3)}`).join(' ')} />}
              <circle cx={h.x} cy={h.y} r={p.screw.drill_d / 2} className="ph-drill" />
              <circle cx={h.x} cy={h.y} r={h.d / 2} className="ph-pcbhole" style={{ strokeWidth: k * 0.2 }} />
            </g>))}
          {/* Ursprung und Achsen */}
          <line x1={0} y1={0} x2={Math.min(15, p.pcb.length * 0.3)} y2={0} className="ph-ax" style={{ strokeWidth: k * 0.5 }} markerEnd="url(#ph-arr)" />
          <line x1={0} y1={0} x2={0} y2={Math.min(15, p.pcb.width * 0.3)} className="ph-ax" style={{ strokeWidth: k * 0.5 }} markerEnd="url(#ph-arr)" />
          <circle cx={0} cy={0} r={k * 1.3} className="ph-origin" />
        </g>
        <defs><marker id="ph-arr" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="5" markerHeight="5" orient="auto-start-reverse"><path d="M0,0 L10,5 L0,10 z" className="ph-origin" /></marker></defs>
        <text x={k * 2} y={k * 5} className="ph-t" style={{ fontSize: k * 3.2 }}>0 | 0</text>
        <text x={Math.min(15, p.pcb.length * 0.3) + k} y={k * 1.2} className="ph-t" style={{ fontSize: k * 3 }}>X</text>
        <text x={-k * 3.5} y={-Math.min(15, p.pcb.width * 0.3) - k} className="ph-t" style={{ fontSize: k * 3 }}>Y</text>
        {p.holes.map((h, i) => <text key={i} x={h.x + p.standoff.outer_d / 2 + k} y={-h.y - p.standoff.outer_d / 2} className="ph-t" style={{ fontSize: k * 2.8 }}>{i + 1}</text>)}
      </svg>
      <span className="ph-cur">{cur ? `X ${fmt(cur[0])} · Y ${fmt(cur[1])} mm` : 'Doppelklick: Loch setzen'}</span>
    </div>
  );
}

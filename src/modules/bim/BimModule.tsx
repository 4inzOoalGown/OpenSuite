import { useEffect, useMemo, useRef, useState } from 'react';
import * as THREE from 'three';
import { Icon } from '../../suite/icons';
import { useViewer } from '../shared/viewer3d';
import { saveBlob } from '../shared/save';
import { close, loadIfc, properties, quantities, typeLabel, type Model, type Props, type TreeNode } from './ifc';

const HILITE = new THREE.MeshStandardMaterial({ color: 0x2f7bf6, emissive: 0x0b2a66, side: THREE.DoubleSide });

export default function BimModule() {
  const [ref, viewer] = useViewer({ background: 0xe9ecef });
  const [model, setModel] = useState<Model | null>(null);
  const [name, setName] = useState('');
  const [busy, setBusy] = useState<string | null>(null);
  const [err, setErr] = useState('');
  const [sel, setSel] = useState<number | null>(null);
  const [props, setProps] = useState<Props | null>(null);
  const [hiddenStoreys, setHiddenStoreys] = useState<Set<number>>(new Set());
  const [hiddenTypes, setHiddenTypes] = useState<Set<string>>(new Set(['IFCSPACE']));
  const [cut, setCut] = useState<number | null>(null);
  const [tab, setTab] = useState<'struktur' | 'typen' | 'layer' | 'mengen'>('struktur');
  const [qty, setQty] = useState<Awaited<ReturnType<typeof quantities>> | null>(null);
  const [meas, setMeas] = useState<string | null>(null);
  const [over, setOver] = useState(false);
  const [hiddenEls, setHiddenEls] = useState<Set<number>>(new Set());
  const [isolated, setIsolated] = useState<Set<number> | null>(null);
  const [hiddenLayers, setHiddenLayers] = useState<Set<string>>(new Set());
  const [explode, setExplode] = useState(0);
  const [xray, setXray] = useState(false);
  const orig = useRef(new Map<THREE.Mesh, THREE.Material>());

  useEffect(() => () => { if (model) close(model); }, [model]);

  async function open(f: File) {
    setBusy(`Lese ${f.name} …`); setErr(''); setSel(null); setProps(null); setQty(null); setCut(null);
    try {
      if (model) close(model);
      const m = await loadIfc(new Uint8Array(await f.arrayBuffer()), (p) => setBusy(`Lese ${f.name} … ${Math.round(p * 100)} %`));
      setModel(m); setName(f.name); setHiddenStoreys(new Set()); setHiddenTypes(new Set(['IFCSPACE'])); setHiddenEls(new Set()); setIsolated(null); setHiddenLayers(new Set()); setExplode(0); setXray(false);
      viewer?.set(m.group);
    } catch (e: any) { setErr(String(e?.message || e)); }
    finally { setBusy(null); }
  }

  // Sichtbarkeit (Geschosse, Typen)
  useEffect(() => {
    if (!model || !viewer) return;
    const layerOf = new Map<number, string>();
    model.layers.forEach((ids, name) => ids.forEach((id) => layerOf.set(id, name)));
    for (const [eid, list] of model.meshes) {
      const st = model.storeyOf.get(eid), ly = layerOf.get(eid);
      const vis = !(st != null && hiddenStoreys.has(st)) && !hiddenTypes.has(model.typeOf.get(eid) || '') && !hiddenEls.has(eid)
        && (!isolated || isolated.has(eid)) && !(ly && hiddenLayers.has(ly));
      list.forEach((m) => (m.visible = vis));
    }
    viewer.render();
  }, [model, viewer, hiddenStoreys, hiddenTypes, hiddenEls, isolated, hiddenLayers]);

  // Stockwerke auseinanderziehen: jedes Geschoss um ein Vielfaches der Geschosshöhe anheben
  const storeyRank = useMemo(() => {
    const rank = new Map<number, number>();
    if (!model) return { rank, step: 3 };
    const low = new Map<number, number>();
    for (const [eid, list] of model.meshes) {
      const st = model.storeyOf.get(eid); if (st == null) continue;
      for (const m of list) { m.geometry.computeBoundingBox(); const y = m.geometry.boundingBox!.min.y; low.set(st, Math.min(low.get(st) ?? Infinity, y)); }
    }
    const order = [...low].sort((a, b) => a[1] - b[1]);
    order.forEach(([st], i) => rank.set(st, i));
    const span = order.length > 1 ? (order[order.length - 1][1] - order[0][1]) / (order.length - 1) : 3;
    return { rank, step: Math.max(1, span || 3) };
  }, [model]);
  useEffect(() => {
    if (!model || !viewer) return;
    for (const [eid, list] of model.meshes) {
      const st = model.storeyOf.get(eid);
      const off = st != null ? (storeyRank.rank.get(st) ?? 0) * explode * storeyRank.step : 0;
      list.forEach((m) => (m.position.y = off));
    }
    viewer.render();
  }, [explode, model, viewer, storeyRank]);

  // Röntgen: alles durchsichtig, Auswahl bleibt kräftig
  useEffect(() => {
    if (!model || !viewer) return;
    const mats = new Set<THREE.MeshStandardMaterial>();
    model.group.traverse((o: any) => { if (o.isMesh && o.material !== HILITE) mats.add(o.material); });
    for (const m of mats) {
      if (m.userData.orig == null) m.userData.orig = { t: m.transparent, o: m.opacity, d: m.depthWrite };
      const o = m.userData.orig;
      if (xray) { m.transparent = true; m.opacity = Math.min(o.o, 0.15); m.depthWrite = false; } else { m.transparent = o.t; m.opacity = o.o; m.depthWrite = o.d; }
      m.needsUpdate = true;
    }
    viewer.render();
  }, [xray, model, viewer, sel]);
  useEffect(() => {
    const k = (e: KeyboardEvent) => {
      if (e.target instanceof HTMLInputElement) return;
      if (e.key.toLowerCase() === 'h' && sel != null) { setHiddenEls((x) => new Set(x).add(sel)); setSel(null); }
      if (e.key.toLowerCase() === 'i' && sel != null) setIsolated(new Set([sel]));
      if (e.key === 'Escape') { setSel(null); }
    };
    addEventListener('keydown', k); return () => removeEventListener('keydown', k);
  }, [sel]);

  // Auswahl hervorheben
  useEffect(() => {
    if (!model || !viewer) return;
    for (const [m, mat] of orig.current) m.material = mat;
    orig.current.clear();
    if (sel != null) for (const m of model.meshes.get(sel) || []) { orig.current.set(m, m.material as THREE.Material); m.material = HILITE; }
    viewer.render();
    setProps(null);
    if (sel != null) properties(model, sel).then(setProps).catch((e) => setProps([{ title: 'Fehler', rows: [['', String(e?.message || e)]] }]));
  }, [sel, model, viewer]);

  useEffect(() => { if (viewer) viewer.onPick = (p) => setSel(p ? (p.object.userData.id ?? null) : null); }, [viewer]);
  useEffect(() => {
    if (!viewer) return;
    viewer.setMeasure(meas !== null, (d) => setMeas(d == null ? 'Zweiten Punkt anklicken' : `Abstand: ${d.toFixed(3)} m`));
  }, [viewer, meas !== null]);

  // Horizontaler Schnitt
  const bounds = useMemo(() => (model ? new THREE.Box3().setFromObject(model.group) : null), [model]);
  useEffect(() => {
    if (!viewer || !bounds) return;
    viewer.renderer.localClippingEnabled = true;
    const planes = cut == null ? [] : [new THREE.Plane(new THREE.Vector3(0, -1, 0), cut)];
    viewer.renderer.clippingPlanes = planes;
    viewer.render();
  }, [cut, viewer, bounds]);

  const storeys = useMemo(() => {
    const out: TreeNode[] = [];
    const walk = (n: TreeNode) => { if (n.type === 'IFCBUILDINGSTOREY') out.push(n); n.children.forEach(walk); };
    if (model) walk(model.tree);
    return out;
  }, [model]);
  const types = useMemo(() => {
    const c = new Map<string, number>();
    model?.typeOf.forEach((t) => c.set(t, (c.get(t) || 0) + 1));
    return [...c].sort((a, b) => b[1] - a[1]);
  }, [model]);
  const isolate = (sid: number) => setHiddenStoreys(new Set(storeys.filter((s) => s.id !== sid).map((s) => s.id)));
  const toggle = <T,>(set: Set<T>, v: T) => { const n = new Set(set); n.has(v) ? n.delete(v) : n.add(v); return n; };

  async function loadQty() {
    if (!model) return;
    setBusy('Mengen werden gezählt …');
    try { setQty(await quantities(model, (p) => setBusy(`Mengen werden gezählt … ${Math.round(p * 100)} %`))); } finally { setBusy(null); }
  }
  async function exportQty() {
    if (!qty) return;
    const keys = [...new Set(qty.flatMap((q) => Object.keys(q.sums)))];
    const rows = [['Bauteil', 'IFC-Typ', 'Anzahl', ...keys], ...qty.map((q) => [typeLabel(q.type), q.type, String(q.count), ...keys.map((k) => (q.sums[k] != null ? q.sums[k].toFixed(3).replace('.', ',') : ''))])];
    const csv = '﻿' + rows.map((r) => r.map((c) => (/[;"\n]/.test(c) ? `"${c.replace(/"/g, '""')}"` : c)).join(';')).join('\r\n');
    setErr(await saveBlob(new Blob([csv], { type: 'text/csv' }), name.replace(/\.ifc$/i, '') + '-Mengen.csv'));
  }

  return (
    <div className="bim">
      <aside className="card bim-side">
        <div className="row">
          <label className="btn sm pri"><Icon name="folder" />IFC öffnen<input type="file" hidden accept=".ifc" onChange={(e) => { const f = e.target.files?.[0]; if (f) open(f); e.target.value = ''; }} /></label>
          {model && <span className="muted" style={{ fontSize: 12 }}>{model.schema} · {model.elements.toLocaleString('de-CH')} Bauteile</span>}
        </div>
        {model && (<>
          <div className="seg wide">{([['struktur', 'Geschosse'], ['typen', 'Bauteile'], ['layer', 'Layer'], ['mengen', 'Mengen']] as const).map(([k, l]) => <button key={k} className={tab === k ? 'on' : ''} onClick={() => setTab(k)}>{l}</button>)}</div>
          {tab === 'struktur' && (<div className="bim-list">
            {storeys.map((s) => (
              <div key={s.id} className="bim-row">
                <label className="chk"><input type="checkbox" checked={!hiddenStoreys.has(s.id)} onChange={() => setHiddenStoreys(toggle(hiddenStoreys, s.id))} />{s.name || 'Geschoss'}</label>
                <button className="btn sm ghost" onClick={() => isolate(s.id)} title="Nur dieses Geschoss">nur</button>
              </div>
            ))}
            {storeys.length > 0 && <button className="btn sm" onClick={() => setHiddenStoreys(new Set())}>Alle zeigen</button>}
            {!storeys.length && <p className="muted">Keine Geschosse im Modell.</p>}
            <Tree node={model.tree} model={model} sel={sel} onSel={setSel} hidden={hiddenEls} onHide={(id) => setHiddenEls(toggle(hiddenEls, id))} />
          </div>)}
          {tab === 'typen' && (<div className="bim-list">
            {types.map(([t, n]) => <label key={t} className="chk bim-row"><input type="checkbox" checked={!hiddenTypes.has(t)} onChange={() => setHiddenTypes(toggle(hiddenTypes, t))} />{typeLabel(t)}<small className="muted" style={{ marginLeft: 'auto' }}>{n}</small></label>)}
          </div>)}
          {tab === 'layer' && (<div className="bim-list">
            {[...model.layers].sort((a, b) => a[0].localeCompare(b[0], 'de')).map(([n, ids]) => <label key={n} className="chk bim-row"><input type="checkbox" checked={!hiddenLayers.has(n)} onChange={() => setHiddenLayers(toggle(hiddenLayers, n))} />{n}<small className="muted" style={{ marginLeft: 'auto' }}>{ids.size}</small></label>)}
            {model.layers.size > 0 && <div className="row"><button className="btn sm" onClick={() => setHiddenLayers(new Set())}>Alle an</button><button className="btn sm" onClick={() => setHiddenLayers(new Set(model.layers.keys()))}>Alle aus</button></div>}
            {!model.layers.size && <p className="muted" style={{ fontSize: 13 }}>Dieses Modell hat keine IFC-Layer. Nach Bauteiltyp ein- und ausblenden geht unter „Bauteile“.</p>}
          </div>)}
          {(hiddenEls.size > 0 || isolated) && <button className="btn sm" onClick={() => { setHiddenEls(new Set()); setIsolated(null); }}>Alle Bauteile wieder zeigen ({isolated ? 'isoliert' : `${hiddenEls.size} ausgeblendet`})</button>}
          {tab === 'mengen' && (<div className="bim-list">
            {!qty ? <button className="btn" onClick={loadQty}>Mengen zählen</button> : (<>
              <table className="tbl2"><thead><tr><th>Bauteil</th><th>Anz.</th><th>Mengen</th></tr></thead><tbody>
                {qty.map((q) => <tr key={q.type}><td>{typeLabel(q.type)}</td><td>{q.count}</td><td>{Object.entries(q.sums).map(([k, v]) => `${k}: ${v.toFixed(2)}`).join(' · ') || '–'}</td></tr>)}
              </tbody></table>
              <p className="hint" style={{ margin: 0 }}>Flächen und Volumen nur, wenn das Modell Basismengen (Qto) enthält.</p>
              <button className="btn sm" onClick={exportQty}><Icon name="download" />Als CSV (Excel)</button>
            </>)}
          </div>)}
        </>)}
        {!model && !busy && <p className="muted" style={{ margin: 0 }}>IFC-Datei (IFC2x3, IFC4) öffnen oder ins Fenster ziehen. Bauteil anklicken zeigt seine Eigenschaften.</p>}
        {busy && <p className="hint" style={{ margin: 0 }}>{busy}</p>}
        {err && <p className="hint" style={{ margin: 0 }}>{err}</p>}
      </aside>

      <div className={'card bim-view' + (over ? ' over' : '')} onDragOver={(e) => { e.preventDefault(); setOver(true); }} onDragLeave={() => setOver(false)}
        onDrop={(e) => { e.preventDefault(); setOver(false); const f = e.dataTransfer.files[0]; if (f) open(f); }}>
        <div ref={ref} className="p3-canvas" />
        {!model && <div className="scan-empty" style={{ color: 'var(--mute)' }}><b>IFC-Modell hierher ziehen</b></div>}
        {over && <div className="p3-drop">Loslassen zum Öffnen</div>}
        {model && (<div className="p3-tools">
          <button className="btn sm" onClick={() => viewer?.fit()}>Einpassen</button>
          <button className={'btn sm' + (meas !== null ? ' pri' : '')} onClick={() => setMeas(meas === null ? 'Ersten Punkt anklicken' : null)}>Messen</button>
          <label className="chk"><input type="checkbox" checked={cut != null} onChange={(e) => setCut(e.target.checked && bounds ? bounds.min.y + (bounds.max.y - bounds.min.y) * 0.6 : null)} /> Schnitt</label>
          {cut != null && bounds && <input type="range" min={bounds.min.y} max={bounds.max.y} step={(bounds.max.y - bounds.min.y) / 300} value={cut} onChange={(e) => setCut(+e.target.value)} style={{ width: 140 }} />}
          {cut != null && bounds && <span className="muted" style={{ fontSize: 12 }}>{(cut - bounds.min.y).toFixed(2)} m</span>}
          <label className="chk"><input type="checkbox" checked={xray} onChange={(e) => setXray(e.target.checked)} /> Röntgen</label>
          {storeyRank.rank.size > 1 && <label className="chk" title="Stockwerke auseinanderziehen">Stockwerke <input type="range" min={0} max={2} step={0.05} value={explode} onChange={(e) => setExplode(+e.target.value)} style={{ width: 110 }} /></label>}
          {meas && <span className="p3-meas">{meas}</span>}
        </div>)}
      </div>

      <aside className="card bim-props">
        <h3>Eigenschaften</h3>
        {sel == null ? <p className="muted" style={{ margin: 0 }}>Bauteil im Modell oder in der Liste anklicken.</p> : !props ? <p className="muted">Lädt …</p> : props.map((g) => (
          <details key={g.title} open={g.title === 'Allgemein' || props.length < 4}>
            <summary>{g.title}</summary>
            {g.rows.map(([k, v], i) => <div key={i} className="kv"><span>{k}</span><b title={v}>{v}</b></div>)}
          </details>
        ))}
        {sel != null && (<div className="row">
          <button className="btn sm" title="Taste H" onClick={() => { setHiddenEls((x) => new Set(x).add(sel)); setSel(null); }}>Ausblenden</button>
          <button className="btn sm" title="Taste I" onClick={() => setIsolated(new Set([sel]))}>Isolieren</button>
          <button className="btn sm ghost" onClick={() => setSel(null)}>Auswahl aufheben</button>
        </div>)}
      </aside>
    </div>
  );
}

function Tree({ node, model, sel, onSel, hidden, onHide, depth = 0 }: { node: TreeNode; model: Model; sel: number | null; onSel: (id: number) => void; hidden: Set<number>; onHide: (id: number) => void; depth?: number }) {
  const [open, setOpen] = useState(depth < 3);
  const isEl = model.meshes.has(node.id);
  const label = node.name || typeLabel(node.type);
  if (!node.children.length) return isEl ? <div className="tree-row"><button className={'tree-el' + (sel === node.id ? ' on' : '')} style={{ paddingLeft: 8 + depth * 12 }} onClick={() => onSel(node.id)}>{label}<small>{typeLabel(node.type)}</small></button><button className="eye" title={hidden.has(node.id) ? 'Einblenden' : 'Ausblenden'} onClick={() => onHide(node.id)}>{hidden.has(node.id) ? '○' : '◉'}</button></div> : null;
  return (
    <div>
      <button className="tree-el grp" style={{ paddingLeft: 8 + depth * 12 }} onClick={() => setOpen(!open)}>{open ? '▾' : '▸'} {label}<small>{typeLabel(node.type)}</small></button>
      {open && node.children.slice(0, 2000).map((c) => <Tree key={c.id} node={c} model={model} sel={sel} onSel={onSel} hidden={hidden} onHide={onHide} depth={depth + 1} />)}
    </div>
  );
}

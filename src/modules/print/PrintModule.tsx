import { useEffect, useMemo, useState } from 'react';
import * as THREE from 'three';
import { Icon } from '../../suite/icons';
import { moduleSettings, setModuleSettings } from '../../suite/settings';
import { useViewer } from '../shared/viewer3d';
import { saveBlob } from '../shared/save';
import { desktop } from '../../suite/platform';
import { compute, KINDS, MATERIALS, MODEL_EXT, readModel, shape, TEMPLATES, to3mf, toStl, type Kind, type Result, type Shape } from './model';

interface Saved { shapes: Shape[]; name: string; mat: string }

export default function PrintModule() {
  const saved = moduleSettings<Saved>('print', { shapes: TEMPLATES[0].make(Object.fromEntries(TEMPLATES[0].params.map(([k, , v]) => [k, v]))), name: 'Box', mat: 'PLA' });
  const [shapes, setShapes] = useState<Shape[]>(saved.shapes);
  const [name, setName] = useState(saved.name);
  const [mat, setMat] = useState(saved.mat);
  const [sel, setSel] = useState<string | null>(shapes[0]?.id ?? null);
  const [res, setRes] = useState<Result | null>(null);
  const [busy, setBusy] = useState(false);
  const [ghosts, setGhosts] = useState(true);
  const [tpl, setTpl] = useState<number | null>(null);
  const [tv, setTv] = useState<Record<string, number>>({});
  const [msg, setMsg] = useState('');
  const [measure, setMeasure] = useState<string | null>(null);
  const [ref, viewer] = useViewer({ zUp: true });
  const [slicers, setSlicers] = useState<string[]>([]);
  const [slicer, setSlicer] = useState('');
  const [over, setOver] = useState(false);
  useEffect(() => { desktop?.slicers().then((l) => { setSlicers(l); setSlicer(l[0] || ''); }); }, []);

  // Importierte Netze nicht in den Einstellungen speichern (können gross sein)
  useEffect(() => { setModuleSettings<Saved>('print', { shapes: shapes.filter((s) => s.kind !== 'import'), name, mat }); }, [shapes, name, mat]);

  useEffect(() => {
    let stop = false;
    setBusy(true);
    const t = setTimeout(async () => {
      try { const r = await compute(shapes); if (!stop) setRes(r); }
      catch (e: any) { if (!stop) setMsg('Fehler: ' + String(e?.message || e)); }
      finally { if (!stop) setBusy(false); }
    }, 120);
    return () => { stop = true; clearTimeout(t); };
  }, [shapes]);

  // Anzeige
  const [fitted, setFitted] = useState(false);
  useEffect(() => {
    if (!viewer) return;
    const g = new THREE.Group();
    if (res && res.idx.length) {
      const geo = new THREE.BufferGeometry();
      geo.setAttribute('position', new THREE.BufferAttribute(res.pos, 3));
      geo.setIndex(new THREE.BufferAttribute(res.idx, 1));
      const flat = geo.toNonIndexed(); flat.computeVertexNormals(); geo.dispose();
      g.add(new THREE.Mesh(flat, new THREE.MeshStandardMaterial({ color: 0xd08a52, roughness: 0.55, metalness: 0.05 })));
    }
    // Löcher halbdurchsichtig zeigen, gewählte Form umrahmen
    shapes.forEach((s) => {
      if (!(ghosts && s.hole) && s.id !== sel) return;
      const box = ghostGeo(s);
      if (!box) return;
      const m = new THREE.Mesh(box, new THREE.MeshBasicMaterial({ color: s.hole ? 0xc01628 : 0x1b5ac2, transparent: true, opacity: s.id === sel ? 0.22 : 0.1, depthWrite: false }));
      m.position.set(s.x, s.y, s.z); m.rotation.set(THREE.MathUtils.degToRad(s.rx), THREE.MathUtils.degToRad(s.ry), THREE.MathUtils.degToRad(s.rz), 'XYZ');
      g.add(m);
      if (s.id === sel) { const e = new THREE.LineSegments(new THREE.EdgesGeometry(box, 30), new THREE.LineBasicMaterial({ color: s.hole ? 0xc01628 : 0x1b5ac2 })); e.position.copy(m.position); e.rotation.copy(m.rotation); g.add(e); }
    });
    viewer.set(g, !fitted);
    if (!fitted && res) setFitted(true);
    if (res) viewer.setGrid(new THREE.Box3(new THREE.Vector3(...res.min), new THREE.Vector3(...res.max)));
  }, [viewer, res, ghosts, sel]);

  useEffect(() => {
    if (!viewer) return;
    viewer.setMeasure(!!measure, (d) => setMeasure(d == null ? 'Zweiten Punkt anklicken' : `Abstand: ${d.toFixed(2)} mm`));
  }, [viewer, measure !== null]);

  const s = shapes.find((x) => x.id === sel);
  const upd = (p: Partial<Shape>) => setShapes((xs) => xs.map((x) => (x.id === sel ? { ...x, ...p } : x)));
  const add = (k: Kind) => { const n = shape(k); setShapes((xs) => [...xs, n]); setSel(n.id); };
  const density = MATERIALS.find((m) => m[0] === mat)?.[1] ?? 1.24;
  const grams = res ? (res.volume / 1000) * density : 0;
  const meters = res ? res.volume / 2.405 / 1000 : 0; // 1.75 mm Filament: 2.405 mm² Querschnitt

  async function exportAs(kind: 'stl' | '3mf') {
    if (!res || !res.idx.length) return;
    const file = (name || 'Modell').replace(/[<>:"/\\|?*]/g, '_');
    const blob = kind === 'stl' ? new Blob([toStl(res, name) as BlobPart], { type: 'model/stl' }) : await to3mf(res, name);
    setMsg(await saveBlob(blob, `${file}.${kind}`));
  }
  async function toSlicer() {
    if (!res || !res.idx.length || !desktop) return;
    const file = (name || 'Modell').replace(/[<>:"/\\|?*]/g, '_') + '.3mf';
    const blob = await to3mf(res, name);
    const p = await desktop.openInSlicer(slicer, file, new Uint8Array(await blob.arrayBuffer()));
    setMsg(slicer ? `In ${slicer} geöffnet: ${p}` : `Mit dem Standardprogramm geöffnet: ${p}`);
  }
  async function importFile(f?: File) {
    if (!f) return;
    setMsg(`Lese ${f.name} …`);
    try {
      const mesh = await readModel(f);
      const n = shape('import', { name: f.name.replace(/\.[^.]+$/, ''), mesh });
      setShapes((xs) => [...xs, n]); setSel(n.id); setFitted(false);
      setMsg(`${f.name}: ${(mesh.idx.length / 3).toLocaleString('de-CH')} Dreiecke importiert`);
    } catch (e: any) { setMsg('Import: ' + String(e?.message || e)); }
  }
  const num = (v: string) => (v === '' || v === '-' ? 0 : Number(v));
  const size = res ? res.max.map((v, i) => v - res.min[i]) : null;

  return (
    <div className="p3">
      <aside className="card p3-side">
        <div className="row">
          <input className="p3-name" value={name} onChange={(e) => setName(e.target.value)} title="Name des Modells" />
        </div>
        <h3>Formen</h3>
        <div className="p3-add">{(Object.keys(KINDS) as Kind[]).filter((k) => k !== 'import').map((k) => <button key={k} className="btn sm" onClick={() => add(k)}><Icon name="plus" />{KINDS[k].label}</button>)}
          <label className="btn sm" title={MODEL_EXT.join(', ').toUpperCase()}><Icon name="folder" />Datei laden<input type="file" hidden multiple accept={MODEL_EXT.map((e) => '.' + e).join(',')} onChange={async (e) => { for (const f of Array.from(e.target.files || [])) await importFile(f); e.target.value = ''; }} /></label>
        </div>
        <div className="p3-list">
          {shapes.map((x) => (
            <button key={x.id} className={'item2' + (x.id === sel ? ' on' : '')} onClick={() => setSel(x.id)}>
              <span className={'p3-dot' + (x.hole ? ' hole' : '')} /><span>{x.name}</span><small className="muted">{x.hole ? 'Loch' : KINDS[x.kind].label}</small>
            </button>
          ))}
          {!shapes.length && <p className="muted">Form hinzufügen oder Vorlage wählen.</p>}
        </div>
        <h3>Vorlagen</h3>
        <select className="sel" value={tpl ?? ''} onChange={(e) => { const i = e.target.value === '' ? null : +e.target.value; setTpl(i); if (i != null) setTv(Object.fromEntries(TEMPLATES[i].params.map(([k, , v]) => [k, v]))); }}>
          <option value="">Vorlage wählen …</option>
          {TEMPLATES.map((t, i) => <option key={t.name} value={i}>{t.name}</option>)}
        </select>
        {tpl != null && (<div className="p3-tpl">
          {TEMPLATES[tpl].params.map(([k, l]) => <label key={k} className="fld"><span>{l} (mm)</span><input type="number" step="0.1" value={tv[k] ?? ''} onChange={(e) => setTv({ ...tv, [k]: num(e.target.value) })} /></label>)}
          <button className="btn pri" onClick={() => { const n = TEMPLATES[tpl].make(tv); setShapes(n); setSel(n[0].id); setName(TEMPLATES[tpl].name); setFitted(false); setTpl(null); }}>Übernehmen (ersetzt das Modell)</button>
        </div>)}
      </aside>

      <section className="p3-main">
        <div className={'card p3-view' + (over ? ' over' : '')}
          onDragOver={(e) => { e.preventDefault(); setOver(true); }} onDragLeave={() => setOver(false)}
          onDrop={async (e) => { e.preventDefault(); setOver(false); for (const f of Array.from(e.dataTransfer.files)) await importFile(f); }}>
          {over && <div className="p3-drop">Loslassen: STL, OBJ, 3MF, PLY, GLB, STEP oder IGES</div>}
          <div ref={ref} className="p3-canvas" />
          <div className="p3-tools">
            <button className="btn sm" onClick={() => viewer?.fit()} title="Alles zeigen">Einpassen</button>
            <button className={'btn sm' + (measure !== null ? ' pri' : '')} onClick={() => setMeasure(measure === null ? 'Ersten Punkt anklicken' : null)}>Messen</button>
            <label className="chk"><input type="checkbox" checked={ghosts} onChange={(e) => setGhosts(e.target.checked)} /> Löcher zeigen</label>
            {busy && <span className="muted" style={{ fontSize: 12 }}>rechnet …</span>}
            {measure && <span className="p3-meas">{measure}</span>}
          </div>
        </div>
        <div className="p3-bottom">
          {s ? (
            <div className="card p3-edit">
              <div className="row" style={{ justifyContent: 'space-between' }}>
                <input className="p3-name" value={s.name} onChange={(e) => upd({ name: e.target.value })} />
                <div className="row">
                  <div className="seg"><button className={!s.hole ? 'on' : ''} onClick={() => upd({ hole: false })}>Körper</button><button className={s.hole ? 'on' : ''} onClick={() => upd({ hole: true })}>Loch</button></div>
                  <button className="btn sm" title="Duplizieren" onClick={() => { const n = { ...s, id: shape(s.kind).id, name: s.name + ' 2', x: s.x + 10 }; setShapes((xs) => [...xs, n]); setSel(n.id); }}>Duplizieren</button>
                  <button className="btn sm ghost" onClick={() => { setShapes((xs) => xs.filter((x) => x.id !== s.id)); setSel(null); }}><Icon name="x" />Löschen</button>
                </div>
              </div>
              <div className="p3-grid">
                {KINDS[s.kind].params.map(([k, l]) => <label key={k} className="fld"><span>{l}{k === 'n' ? '' : k === 'S' ? '' : ' mm'}</span><input type="number" step={k === 'n' ? 1 : 0.1} value={s.p[k] ?? 0} onChange={(e) => upd({ p: { ...s.p, [k]: num(e.target.value) } })} /></label>)}
              </div>
              <div className="p3-grid">
                {(['x', 'y', 'z'] as const).map((k) => <label key={k} className="fld"><span>Position {k.toUpperCase()} mm</span><input type="number" step="0.5" value={s[k]} onChange={(e) => upd({ [k]: num(e.target.value) } as any)} /></label>)}
                {(['rx', 'ry', 'rz'] as const).map((k) => <label key={k} className="fld"><span>Drehen {k[1].toUpperCase()} °</span><input type="number" step="15" value={s[k]} onChange={(e) => upd({ [k]: num(e.target.value) } as any)} /></label>)}
              </div>
              <p className="hint" style={{ margin: 0 }}>Position = Mitte unten. „Loch“ zieht die Form vom Modell ab.</p>
            </div>
          ) : <div className="card p3-edit"><p className="muted" style={{ margin: 0 }}>Form in der Liste anklicken, um sie zu bearbeiten.</p></div>}
          <div className="card p3-info">
            <h3>Modell</h3>
            {res && res.idx.length ? (<>
              <div className="kv"><span>Grösse</span><b>{size!.map((v) => v.toFixed(1)).join(' × ')} mm</b></div>
              <div className="kv"><span>Volumen</span><b>{(res.volume / 1000).toFixed(2)} cm³</b></div>
              <div className="kv"><span>Material</span><select value={mat} onChange={(e) => setMat(e.target.value)}>{MATERIALS.map(([m]) => <option key={m}>{m}</option>)}</select></div>
              <div className="kv"><span>Gewicht (voll)</span><b>{grams.toFixed(1)} g</b></div>
              <div className="kv"><span>Filament 1.75 mm</span><b>{meters.toFixed(2)} m</b></div>
              <p className="hint" style={{ margin: 0 }}>Bei 100 % Füllung. Mit üblicher Füllung (15–20 %) braucht der Druck deutlich weniger. Geschlossener Körper, {res.tris.toLocaleString('de-CH')} Dreiecke.</p>
              {desktop && (<div className="row">
                <button className="btn pri" onClick={toSlicer} title="Modell als 3MF im Slicer öffnen, dort schneiden und drucken"><Icon name="print" />Drucken</button>
                <select className="sel" style={{ width: 'auto', flex: 1 }} value={slicer} onChange={(e) => setSlicer(e.target.value)}>
                  {slicers.map((x) => <option key={x}>{x}</option>)}<option value="">Standardprogramm für 3MF</option>
                </select>
              </div>)}
              <div className="row"><button className={'btn' + (desktop ? '' : ' pri')} onClick={() => exportAs('stl')}><Icon name="download" />STL</button><button className="btn" onClick={() => exportAs('3mf')}>3MF</button></div>
            </>) : <p className="muted" style={{ margin: 0 }}>{busy ? 'Rechnet …' : 'Noch kein Körper.'}</p>}
            {res?.errors.map((e) => <p key={e} className="bad" style={{ margin: 0, fontSize: 12.5 }}>{e}</p>)}
            {msg && <p className="hint" style={{ margin: 0 }}>{msg}</p>}
          </div>
        </div>
      </section>
    </div>
  );
}

/** Umriss einer Form für die Anzeige (Löcher, Auswahl) */
function ghostGeo(s: Shape): THREE.BufferGeometry | null {
  const p = s.p, seg = 48;
  let g: THREE.BufferGeometry;
  switch (s.kind) {
    case 'quader': g = new THREE.BoxGeometry(p.L, p.B, p.H); g.translate(0, 0, p.H / 2); break;
    case 'zylinder': g = new THREE.CylinderGeometry(p.D / 2, p.D / 2, p.H, seg); g.rotateX(Math.PI / 2); g.translate(0, 0, p.H / 2); break;
    case 'kugel': g = new THREE.SphereGeometry(p.D / 2, seg, seg / 2); g.translate(0, 0, p.D / 2); break;
    case 'kegel': g = new THREE.CylinderGeometry(p.D2 / 2, p.D1 / 2, p.H, seg); g.rotateX(Math.PI / 2); g.translate(0, 0, p.H / 2); break;
    case 'rohr': g = new THREE.CylinderGeometry(p.Da / 2, p.Da / 2, p.H, seg); g.rotateX(Math.PI / 2); g.translate(0, 0, p.H / 2); break;
    case 'prisma': g = new THREE.CylinderGeometry(p.D / 2, p.D / 2, p.H, Math.max(3, Math.round(p.n))); g.rotateX(Math.PI / 2); g.translate(0, 0, p.H / 2); break;
    case 'import': {
      if (!s.mesh) return null;
      g = new THREE.BufferGeometry(); g.setAttribute('position', new THREE.Float32BufferAttribute(s.mesh.pos, 3));
      const k = (p.S || 100) / 100; g.scale(k, k, k); break;
    }
    default: return null;
  }
  return g;
}

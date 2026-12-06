import { useEffect, useRef, useState } from 'react';
import * as THREE from 'three';
import { Icon } from '../../suite/icons';
import { desktop } from '../../suite/platform';
import { useViewer } from '../shared/viewer3d';
import { saveBlob } from '../shared/save';
import { colorByHeight, pointsToPly, readScan, SCAN_EXT, voxelDown, type Cloud } from './cloud';

type Tab = 'ansehen' | 'fotos';
const fmt = (n: number) => n.toLocaleString('de-CH');
const len = (v: number) => (Math.abs(v) >= 100 ? v.toFixed(1) : Math.abs(v) >= 1 ? v.toFixed(3) : v.toPrecision(3));

export default function ScanModule() {
  const [tab, setTab] = useState<Tab>('ansehen');
  const [ref, viewer] = useViewer({ background: 0x20242a });
  const [cloud, setCloud] = useState<(Cloud & { name: string }) | null>(null);
  const [msg, setMsg] = useState('');
  const [over, setOver] = useState(false);
  const [ptSize, setPtSize] = useState(2);
  const [cell, setCell] = useState(0);
  const [meas, setMeas] = useState<{ on: boolean; d: number | null; text: string }>({ on: false, d: null, text: '' });
  const [real, setReal] = useState('');
  const [, force] = useState(0);

  // Fotos → 3D
  const [photos, setPhotos] = useState<File[]>([]);
  const [scanName, setScanName] = useState('Scan');
  const [quality, setQuality] = useState<'schnell' | 'normal' | 'genau'>('normal');
  const [order, setOrder] = useState<'frei' | 'reihenfolge'>('frei');
  const [prog, setProg] = useState<{ stage: string; pct: number; line: string } | null>(null);
  const [running, setRunning] = useState(false);
  const [avail, setAvail] = useState<{ cpu: boolean; cuda: boolean; mvs: boolean; nvidia: boolean } | null>(null);
  const [mode, setMode] = useState<'punkte' | 'netz'>('netz');
  const [last, setLast] = useState<{ dir: string; cloud: Uint8Array | null; mesh: Uint8Array | null } | null>(null);
  const t0 = useRef(0);
  useEffect(() => { desktop?.scanAvailable().then(setAvail); return desktop?.onScanProgress((p) => setProg(p)); }, []);

  useEffect(() => {
    if (!viewer) return;
    viewer.setMeasure(meas.on, (d) => setMeas((m) => ({ ...m, d, text: d == null ? 'Zweiten Punkt anklicken' : `Abstand: ${len(d)}` })));
  }, [viewer, meas.on]);

  function show(c: Cloud, name: string) {
    if (c.kind === 'punkte') {
      const p = c.object as THREE.Points;
      if (!c.hasColor) colorByHeight(p, 1);
      (p.material as THREE.PointsMaterial).size = ptSize;
    }
    viewer?.set(c.object);
    setCloud({ ...c, name });
    setMeas({ on: false, d: null, text: '' });
    const b = new THREE.Box3().setFromObject(c.object), s = b.getSize(new THREE.Vector3());
    setCell(+(Math.max(s.x, s.y, s.z) / 200).toPrecision(2));
  }
  async function open(f: File) {
    setMsg(`Lese ${f.name} …`);
    try { const c = await readScan(f); show(c, f.name); setMsg(''); }
    catch (e: any) { setMsg(`${f.name}: ${String(e?.message || e)}`); }
  }
  const size = cloud ? new THREE.Box3().setFromObject(cloud.object).getSize(new THREE.Vector3()) : null;

  function setSize(v: number) {
    setPtSize(v);
    if (cloud?.kind === 'punkte') { ((cloud.object as THREE.Points).material as THREE.PointsMaterial).size = v; viewer?.render(); }
  }
  function thin() {
    if (cloud?.kind !== 'punkte' || !(cell > 0)) return;
    const before = cloud.points;
    const np = voxelDown(cloud.object as THREE.Points, cell);
    viewer?.set(np, false);
    setCloud({ ...cloud, object: np, points: np.geometry.attributes.position.count });
    setMsg(`Ausgedünnt: ${fmt(before)} → ${fmt(np.geometry.attributes.position.count)} Punkte`);
  }
  function applyScale() {
    const r = Number(real.replace(',', '.'));
    if (!cloud || !meas.d || !(r > 0)) return;
    const k = r / meas.d;
    cloud.object.scale.multiplyScalar(k);
    cloud.object.updateMatrixWorld(true);
    // Massstab fest einrechnen, damit Export und Messung stimmen
    cloud.object.traverse((o: any) => { if (o.geometry) { o.geometry.applyMatrix4(new THREE.Matrix4().makeScale(k, k, k)); } });
    cloud.object.scale.set(1, 1, 1);
    viewer?.set(cloud.object); viewer?.setMeasure(true, (d) => setMeas((m) => ({ ...m, d, text: d == null ? 'Zweiten Punkt anklicken' : `Abstand: ${len(d)}` })));
    setMsg(`Massstab gesetzt: × ${k.toPrecision(4)}. Die gemessene Strecke ist jetzt ${r}.`);
    setReal(''); force((x) => x + 1);
  }
  async function exportPly() {
    if (!cloud) return;
    if (cloud.kind === 'punkte') setMsg(await saveBlob(new Blob([pointsToPly(cloud.object as THREE.Points) as BlobPart]), cloud.name.replace(/\.[^.]+$/, '') + '.ply'));
    else {
      const { STLExporter } = await import('three/examples/jsm/exporters/STLExporter.js');
      const dv = new STLExporter().parse(cloud.object, { binary: true }) as DataView;
      setMsg(await saveBlob(new Blob([dv.buffer as ArrayBuffer]), cloud.name.replace(/\.[^.]+$/, '') + '.stl'));
    }
  }

  async function startScan() {
    if (!desktop || photos.length < 3) return;
    setRunning(true); setProg({ stage: 'Start', pct: 0, line: '' }); t0.current = Date.now();
    try {
      const files = await Promise.all(photos.map(async (f) => { const p = desktop!.pathForFile(f); return p ? { name: f.name, path: p } : { name: f.name, data: new Uint8Array(await f.arrayBuffer()) }; }));
      const r = await desktop.scanRun({ name: scanName, quality, order, mode, files });
      setLast({ dir: r.dir, cloud: r.cloud, mesh: r.mesh });
      const c = await readScan({ name: 'scan.ply', data: (r.mesh || r.cloud)! });
      show(c, scanName + (r.mesh ? ' (Netz).ply' : '.ply')); setTab('ansehen');
      const min = Math.max(1, Math.round((Date.now() - t0.current) / 60000));
      setMsg(`Fertig nach ${min} min mit ${r.method}: ${r.registered} von ${r.total} Fotos verwendet${r.mesh ? `, Netz mit ${fmt(Math.round(c.tris))} Dreiecken` : `, ${fmt(c.points)} Punkte`}. Gespeichert in ${r.dir}.${r.notes.length ? ' ' + r.notes.join(' ') : ''} Tipp: Massstab mit einer bekannten Strecke setzen.`);
    } catch (e: any) {
      setMsg(String(e?.message || e).replace(/^Error invoking remote method '[^']+': (Error: )?/, ''));
    } finally { setRunning(false); setProg(null); }
  }

  return (
    <div className="scan">
      <div className="seg">{([['ansehen', 'Ansehen & messen'], ['fotos', 'Fotos → 3D']] as [Tab, string][]).map(([k, l]) => <button key={k} className={tab === k ? 'on' : ''} onClick={() => setTab(k)}>{l}</button>)}</div>

      <div className="scan-body" style={{ display: tab === 'ansehen' ? '' : 'none' }}>
        <div className={'card scan-view' + (over ? ' over' : '')} onDragOver={(e) => { e.preventDefault(); setOver(true); }} onDragLeave={() => setOver(false)}
          onDrop={(e) => { e.preventDefault(); setOver(false); const f = e.dataTransfer.files[0]; if (f) open(f); }}>
          <div ref={ref} className="p3-canvas" />
          {!cloud && <div className="scan-empty"><b>Punktwolke oder Scan hierher ziehen</b><span>{SCAN_EXT.map((e) => e.toUpperCase()).join(', ')}</span></div>}
          {over && <div className="p3-drop">Loslassen zum Öffnen</div>}
          <div className="p3-tools">
            <label className="btn sm"><Icon name="folder" />Öffnen<input type="file" hidden accept={SCAN_EXT.map((e) => '.' + e).join(',')} onChange={(e) => { const f = e.target.files?.[0]; if (f) open(f); e.target.value = ''; }} /></label>
            {cloud && <button className="btn sm" onClick={() => viewer?.fit()}>Einpassen</button>}
            {cloud && <button className={'btn sm' + (meas.on ? ' pri' : '')} onClick={() => setMeas({ on: !meas.on, d: null, text: !meas.on ? 'Ersten Punkt anklicken' : '' })}>Messen</button>}
            {meas.text && <span className="p3-meas">{meas.text}</span>}
          </div>
        </div>
        <aside className="card scan-side">
          <h3>{cloud ? cloud.name : 'Kein Modell'}</h3>
          {cloud && size && (<>
            <div className="kv"><span>Art</span><b>{cloud.kind === 'punkte' ? 'Punktwolke' : 'Netz (Dreiecke)'}</b></div>
            <div className="kv"><span>{cloud.kind === 'punkte' ? 'Punkte' : 'Eckpunkte'}</span><b>{fmt(cloud.points)}</b></div>
            {cloud.tris > 0 && <div className="kv"><span>Dreiecke</span><b>{fmt(Math.round(cloud.tris))}</b></div>}
            <div className="kv"><span>Ausdehnung</span><b>{len(size.x)} × {len(size.y)} × {len(size.z)}</b></div>
            <p className="hint" style={{ margin: 0 }}>Einheit wie in der Datei (Laserscanner meist m, CAD meist mm). Scans aus Fotos haben keinen Massstab, bis du ihn setzt.</p>
            {meas.d != null && (<div className="scan-scale">
              <span className="muted" style={{ fontSize: 12 }}>Massstab setzen: Die gemessene Strecke ist in Wirklichkeit</span>
              <div className="row"><input className="p3-name" style={{ flex: 1 }} placeholder="z. B. 120" value={real} onChange={(e) => setReal(e.target.value)} /><button className="btn sm pri" onClick={applyScale}>Setzen</button></div>
            </div>)}
            {cloud.kind === 'punkte' && (<>
              <label className="fld"><span>Punktgrösse: {ptSize} px</span><input type="range" min={1} max={8} value={ptSize} onChange={(e) => setSize(+e.target.value)} /></label>
              <div className="row"><label className="fld" style={{ flex: 1 }}><span>Ausdünnen: Rasterweite</span><input type="number" min={0} step="any" value={cell} onChange={(e) => setCell(+e.target.value)} /></label><button className="btn sm" onClick={thin} style={{ alignSelf: 'end' }}>Ausdünnen</button></div>
              <button className="btn sm" onClick={() => { colorByHeight(cloud.object as THREE.Points, 1); viewer?.render(); }}>Nach Höhe einfärben</button>
            </>)}
            <button className="btn pri" onClick={exportPly}><Icon name="download" />{cloud.kind === 'punkte' ? 'Als PLY speichern' : 'Als STL speichern'}</button>
          </>)}
          {!cloud && <p className="muted" style={{ margin: 0 }}>Öffnet Punktwolken von Laserscannern und Handy-Apps (PLY, XYZ, PTS, LAS) und 3D-Modelle (OBJ, STL, GLB). Drehen: linke Maus, Verschieben: rechte Maus, Zoom: Mausrad.</p>}
          {msg && <p className="hint" style={{ margin: 0 }}>{msg}</p>}
        </aside>
      </div>

      <div className="scan-body" style={{ display: tab === 'fotos' ? '' : 'none' }}>
        <div className="card scan-photos">
          {!desktop ? <p className="muted">Fotos → 3D braucht die Desktop-App (COLMAP rechnet auf dem PC).</p> : avail && !avail.cpu && !avail.cuda ? <p className="bad">COLMAP fehlt in dieser Version.</p> : (<>
            <div className="drop" onDragOver={(e) => e.preventDefault()} onDrop={(e) => { e.preventDefault(); setPhotos((p) => [...p, ...Array.from(e.dataTransfer.files).filter((f) => /\.(jpe?g|png|tiff?)$/i.test(f.name))]); }}
              onClick={() => (document.getElementById('scan-in') as HTMLInputElement)?.click()}>
              <b>Fotos hierher ziehen</b><p>20 bis 80 Fotos rund um das Objekt · JPG, PNG, TIFF</p>
              <input id="scan-in" type="file" multiple hidden accept=".jpg,.jpeg,.png,.tif,.tiff" onChange={(e) => { setPhotos((p) => [...p, ...Array.from(e.target.files || [])]); e.target.value = ''; }} />
            </div>
            <div className="row" style={{ justifyContent: 'space-between' }}>
              <b>{photos.length} Fotos{photos.length ? `, ${(photos.reduce((a, f) => a + f.size, 0) / 1048576).toFixed(0)} MB` : ''}</b>
              {photos.length > 0 && !running && <button className="btn sm ghost" onClick={() => setPhotos([])}><Icon name="x" />Leeren</button>}
            </div>
            <div className="seg wide">
              <button className={mode === 'netz' ? 'on' : ''} onClick={() => setMode('netz')}>Dichtes 3D-Netz</button>
              <button className={mode === 'punkte' ? 'on' : ''} onClick={() => setMode('punkte')}>Nur Punktwolke (schnell)</button>
            </div>
            {avail && <p className="hint" style={{ margin: 0 }}>{mode === 'punkte' ? 'Grobe Punktwolke, in wenigen Minuten.' : avail.nvidia && avail.cuda ? 'NVIDIA-Grafikkarte erkannt: OpenMVS rechnet die dichte Punktwolke auf der Grafikkarte. Klappt das nicht, rechnet es auf dem Prozessor weiter.' : avail.mvs ? 'Ohne NVIDIA-Grafikkarte rechnet OpenMVS auf dem Prozessor. Das dauert länger (je nach Fotos 15–90 Minuten), liefert aber auch ein Netz und eine Textur.' : 'OpenMVS fehlt: nur Punktwolke möglich.'}</p>}
            <div className="g3">
              <label className="fld"><span>Name</span><input value={scanName} onChange={(e) => setScanName(e.target.value)} /></label>
              <label className="fld"><span>Qualität</span><select value={quality} onChange={(e) => setQuality(e.target.value as any)}><option value="schnell">Schnell</option><option value="normal">Normal</option><option value="genau">Genau (langsam)</option></select></label>
              <label className="fld"><span>Aufnahme</span><select value={order} onChange={(e) => setOrder(e.target.value as any)}><option value="frei">Beliebig</option><option value="reihenfolge">Der Reihe nach (rundherum)</option></select></label>
            </div>
            {running && prog ? (
              <div className="scan-prog">
                <div className="row" style={{ justifyContent: 'space-between' }}><b>{prog.stage}</b><span className="muted">{Math.round((Date.now() - t0.current) / 1000)} s</span></div>
                <div className="prog"><div style={{ width: prog.pct >= 0 ? `${Math.max(3, prog.pct * 100)}%` : '100%', opacity: prog.pct >= 0 ? 1 : 0.4 }} /></div>
                <small className="muted mono1">{prog.line.slice(0, 140)}</small>
                <button className="btn" onClick={() => desktop!.scanCancel()}><Icon name="x" />Abbrechen</button>
              </div>
            ) : <button className="btn pri" disabled={photos.length < 3} onClick={startScan}><Icon name="play" />3D-Modell berechnen</button>}
            {msg && tab === 'fotos' && <p className="hint" style={{ margin: 0 }}>{msg}</p>}
            {last && <div className="row"><button className="btn sm" onClick={() => desktop!.openPath(last.dir)}><Icon name="folder" />Ergebnis-Ordner öffnen</button>
              {last.mesh && last.cloud && <button className="btn sm" onClick={async () => { const c = await readScan({ name: 'p.ply', data: last.cloud! }); show(c, scanName + ' (Punktwolke).ply'); setTab('ansehen'); }}>Punktwolke ansehen</button>}
              {last.mesh && <button className="btn sm" onClick={async () => { const c = await readScan({ name: 'n.ply', data: last.mesh! }); show(c, scanName + ' (Netz).ply'); setTab('ansehen'); }}>Netz ansehen</button>}</div>}
          </>)}
        </div>
        <aside className="card scan-side">
          <h3>So gelingt der Scan</h3>
          <ul className="tips">
            <li>Langsam rundherum gehen, alle 10–15° ein Foto, dazu eine zweite Runde von schräg oben.</li>
            <li>Jede Stelle muss auf mindestens drei Fotos zu sehen sein (viel Überlappung).</li>
            <li>Nicht zoomen, gleiche Kamera, scharfe Bilder ohne Bewegungsunschärfe.</li>
            <li>Matte, strukturierte Oberflächen gehen gut; Glas, Spiegel und einfarbige Flächen nicht.</li>
            <li>Gleichmässiges Licht, das Objekt nicht bewegen.</li>
          </ul>
          <p className="hint" style={{ margin: 0 }}>Ergebnis: Punktwolke und 3D-Netz als PLY, mit OpenMVS zusätzlich ein texturiertes OBJ (für Blender), alles im Ordner Daten/3D-Scans. Das Netz lässt sich als STL speichern und im 3D-Druck weiterverwenden. Rechnet offline mit COLMAP (BSD) und OpenMVS (AGPL).</p>
        </aside>
      </div>
    </div>
  );
}

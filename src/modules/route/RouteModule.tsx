// Trassenplaner: grobe Erschliessung mit Kabeltrassen im Grundriss, 3D-Ansicht und Stückliste.
import { useEffect, useMemo, useRef, useState } from 'react';
import * as THREE from 'three';
import { Icon } from '../../suite/icons';
import { desktop } from '../../suite/platform';
import { moduleSettings, setModuleSettings } from '../../suite/settings';
import { saveBlob } from '../shared/save';
import { useViewer } from '../shared/viewer3d';
import { bounds, drawingSegs, guessUnit, ifcSection, ifcStorey3D, snapIndex, storeys, type Storey, type VecPlan } from './plans';
import { bom, centerline, EXAMPLE, fill, fittings, HEIGHTS, insertBypass, junctions, KINDS, newRoute, routeLength, WIDTHS, type Corner, type Project, type Route, type RPoint } from './model';

type Mode = 'select' | 'draw' | 'calib';
interface Bg { url: string; x0: number; y0: number; mpp: number; w: number; h: number; name: string }
interface View { cx: number; cy: number; s: number }
const clone = <T,>(v: T): T => JSON.parse(JSON.stringify(v));
const f2 = (v: number) => v.toFixed(2).replace('.', ',');
const r3 = (v: number) => Math.round(v * 1000) / 1000;

export default function RouteModule() {
  const [pr, setPr] = useState<Project>(() => moduleSettings('route', { pr: clone(EXAMPLE) }).pr);
  const [selR, setSelR] = useState<string | null>(pr.routes[0]?.id ?? null);
  const [selP, setSelP] = useState<number | null>(null);
  const [selS, setSelS] = useState<number | null>(null);
  const [mode, setMode] = useState<Mode>('select');
  const [ortho, setOrtho] = useState(true);
  const [zDefault, setZDefault] = useState(2.6);
  const [bg, setBg] = useState<Bg | null>(null);
  const [vec, setVec] = useState<VecPlan | null>(null);
  const [ifc, setIfc] = useState<{ model: any; storeys: Storey[]; sel: number; cut: number } | null>(null);
  const [dxf, setDxf] = useState<{ d: any; unit: number; name: string } | null>(null);
  const [loading, setLoading] = useState('');
  const [fitKey, setFitKey] = useState(0);
  // IFC: Schnitt neu rechnen, wenn Geschoss oder Schnitthöhe ändern
  useEffect(() => {
    if (!ifc) return;
    const st = ifc.storeys[ifc.sel];
    const segs = ifcSection(ifc.model, (st?.base ?? 0) + ifc.cut);
    setVec({ name: 'IFC', segs, note: `${st?.name ?? 'Modell'}, Schnitt ${f2(ifc.cut)} m über Boden` });
  }, [ifc]);
  useEffect(() => { if (dxf) setVec({ name: dxf.name, segs: drawingSegs(dxf.d, dxf.unit), note: `Einheit ${dxf.unit === 0.001 ? 'mm' : dxf.unit === 0.01 ? 'cm' : 'm'}` }); }, [dxf]);
  const building = useMemo(() => (ifc && ifc.storeys[ifc.sel] ? ifcStorey3D(ifc.model, ifc.storeys[ifc.sel]) : null), [ifc?.model, ifc?.sel]);
  const [calib, setCalib] = useState<{ pts: [number, number][]; real: string }>({ pts: [], real: '' });
  const [pdfScale, setPdfScale] = useState(100);
  const [byp, setByp] = useState({ at: '1', dz: '-0.4', length: '1.2', ramp: '0.3' });
  const [msg, setMsg] = useState('');
  const fileRef = useRef<HTMLInputElement>(null), bgRef = useRef<HTMLInputElement>(null);

  useEffect(() => { setModuleSettings('route', { pr }); }, [pr]);
  const route = pr.routes.find((r) => r.id === selR) || null;
  const b = useMemo(() => bom(pr), [pr]);
  const updR = (id: string, f: (r: Route) => Route) => setPr((p) => ({ ...p, routes: p.routes.map((r) => (r.id === id ? f(r) : r)) }));
  const setRouteField = (k: keyof Route, v: any) => route && updR(route.id, (r) => ({ ...r, [k]: v }));
  const setPoint = (i: number, p: Partial<RPoint>) => route && updR(route.id, (r) => ({ ...r, pts: r.pts.map((q, j) => (j === i ? { ...q, ...p } : q)) }));

  function addRoute() {
    const r = newRoute(pr.routes.length);
    setPr((p) => ({ ...p, routes: [...p.routes, r] }));
    setSelR(r.id); setSelP(null); setSelS(null); setMode('draw');
  }
  function delPoint() {
    if (!route || selP == null) return;
    updR(route.id, (r) => ({ ...r, pts: r.pts.filter((_, j) => j !== selP) }));
    setSelP(null);
  }
  function bypass() {
    if (!route || selS == null) return;
    try {
      const o = { at: +byp.at.replace(',', '.'), dz: +byp.dz.replace(',', '.'), length: +byp.length.replace(',', '.'), ramp: +byp.ramp.replace(',', '.') };
      if ([o.at, o.dz, o.length, o.ramp].some((v) => !Number.isFinite(v))) throw new Error('Bitte alle vier Werte als Zahl eingeben.');
      if (o.length <= 0 || o.ramp < 0 || !o.dz) throw new Error('Länge > 0, Rampe ≥ 0 und Höhe ≠ 0 eingeben.');
      updR(route.id, (r) => insertBypass(r, selS, o));
      setMsg(`Ausweichung eingefügt: ${o.dz < 0 ? 'nach unten' : 'nach oben'} ${f2(Math.abs(o.dz))} m auf ${f2(o.length)} m, Rampe ${o.ramp ? f2(o.ramp) + ' m' : 'senkrecht'}.`);
      setSelS(null);
    } catch (e: any) { setMsg(String(e.message || e)); }
  }

  // ---------- Export ----------
  const safe = (s: string) => (s || 'Trassen').replace(/[<>:"/\\|?*]/g, '_');
  async function exportCsv() {
    const rows = [['Pos', 'Bezeichnung', 'Menge', 'Einheit'], ...b.lines.map((l) => [l.pos, l.text, String(l.qty), l.unit])];
    rows.push([], ['Trasse', 'Typ', 'Länge m', 'gerade m', 'Füllgrad %']);
    for (const r of pr.routes) rows.push([r.name, `${r.kind} ${r.B}×${r.H}`, f2(routeLength(r)), f2(b.perRoute[r.id]?.straight ?? 0), fill(r).pct.toFixed(0)]);
    const csv = '﻿' + rows.map((r) => r.map((c) => (/[;"\n]/.test(c) ? `"${c.replace(/"/g, '""')}"` : c)).join(';')).join('\r\n');
    setMsg(await saveBlob(new Blob([csv], { type: 'text/csv' }), `${safe(pr.name)} Stückliste.csv`));
  }
  async function dxfText() {
    const { writeDxf } = await import('../convert/engine/cad');
    const polys: any[] = [], texts: any[] = [];
    for (const r of pr.routes) {
      const c = centerline(r).map((p) => [p[0] * 1000, p[1] * 1000] as [number, number]).filter((p, i, a) => !i || Math.hypot(p[0] - a[i - 1][0], p[1] - a[i - 1][1]) > 0.5);
      if (c.length < 2) continue;
      const rgb = parseInt(r.color.slice(1), 16);
      polys.push({ pts: c, closed: false, layer: 'TRASSE-ACHSE', rgb });
      for (const side of [1, -1]) polys.push({ pts: offset(c, (side * r.B) / 2), closed: false, layer: 'TRASSE', rgb });
      texts.push({ p: [c[0][0], c[0][1] + r.B], h: Math.max(100, r.B / 2), rot: 0, s: `${r.name} – ${r.kind} ${r.B}×${r.H}`, layer: 'TRASSE-TEXT', rgb: null });
    }
    return writeDxf({ polys, circles: [], arcs: [], texts });
  }
  async function exportDxf(dwg = false) {
    const t = await dxfText();
    if (dwg && desktop?.dxfToDwg) { try { setMsg(await saveBlob(new Blob([(await desktop.dxfToDwg(t)) as BlobPart]), `${safe(pr.name)}.dwg`)); } catch (e: any) { setMsg('DWG: ' + String(e.message || e)); } return; }
    setMsg(await saveBlob(new Blob([t], { type: 'image/vnd.dxf' }), `${safe(pr.name)}.dxf`));
  }
  async function saveJson() { setMsg(await saveBlob(new Blob([JSON.stringify({ ...pr, background: bg }, null, 1)], { type: 'application/json' }), `${safe(pr.name)}.trasse.json`)); }
  async function loadJson(f?: File) {
    if (!f) return;
    try {
      const j = JSON.parse(await f.text());
      if (!Array.isArray(j.routes)) throw new Error();
      const { background, ...rest } = j;
      setPr({ ...clone(EXAMPLE), ...rest, routes: rest.routes });
      setBg(background || null); setSelR(rest.routes[0]?.id ?? null); setSelP(null); setSelS(null);
      setMsg(`${f.name} geladen.`);
    } catch { setMsg(`${f.name} ist keine Trassen-Datei.`); }
  }
  async function loadBg(f?: File) {
    if (!f) return;
    try {
      if (/\.ifc$/i.test(f.name)) {
        setLoading(`Lese ${f.name} …`);
        const { loadIfc, close } = await import('../bim/ifc');
        if (ifc) close(ifc.model);
        const model = await loadIfc(new Uint8Array(await f.arrayBuffer()), (q) => setLoading(`Lese ${f.name} … ${Math.round(q * 100)} %`));
        const st = storeys(model);
        setDxf(null); setBg(null);
        setIfc({ model, storeys: st, sel: 0, cut: 1.0 }); setFitKey((k) => k + 1);
        setLoading('');
        setMsg(`${f.name}: ${model.elements} Bauteile, ${st.length} Geschoss(e). Grundriss = Schnitt 1 m über Boden. Punkte fangen an Wandecken.`);
        return;
      }
      if (/\.(dxf|dwg)$/i.test(f.name)) {
        setLoading(`Lese ${f.name} …`);
        const cad = await import('../convert/engine/cad');
        const text = /\.dwg$/i.test(f.name) ? await cad.dwgToDxf(new Uint8Array(await f.arrayBuffer())) : await f.text();
        const d = await cad.dxfToDrawing(text);
        const unit = guessUnit(drawingSegs(d as any, 1));
        setIfc(null); setBg(null);
        setDxf({ d, unit, name: f.name }); setFitKey((k) => k + 1);
        setLoading('');
        setMsg(`${f.name} hinterlegt. Einheit geschätzt: ${unit === 0.001 ? 'mm' : unit === 0.01 ? 'cm' : 'm'} – unten anpassen, falls die Masse nicht stimmen.`);
        return;
      }
      if (/\.pdf$/i.test(f.name)) {
        const { openPdf } = await import('../convert/engine/docs');
        const doc = await openPdf(f), page = await doc.getPage(1);
        const dpi = 150, vp = page.getViewport({ scale: dpi / 72 });
        const c = document.createElement('canvas'); c.width = Math.ceil(vp.width); c.height = Math.ceil(vp.height);
        const g = c.getContext('2d')!; g.fillStyle = '#fff'; g.fillRect(0, 0, c.width, c.height);
        await page.render({ canvas: c, canvasContext: g, viewport: vp }).promise;
        const mpp = ((25.4 / dpi) * pdfScale) / 1000;
        setBg({ url: c.toDataURL('image/jpeg', 0.85), x0: 0, y0: 0, mpp, w: c.width, h: c.height, name: f.name });
        await doc.loadingTask.destroy();
        setMsg(`${f.name}: Seite 1 im Massstab 1:${pdfScale} hinterlegt. Stimmt der Massstab nicht, mit «Einmessen» korrigieren.`);
      } else {
        const url = await new Promise<string>((ok) => { const r = new FileReader(); r.onload = () => ok(String(r.result)); r.readAsDataURL(f); });
        const img = new Image(); await new Promise((ok, no) => { img.onload = ok; img.onerror = no; img.src = url; });
        setBg({ url, x0: 0, y0: 0, mpp: 30 / img.naturalWidth, w: img.naturalWidth, h: img.naturalHeight, name: f.name });
        setMsg(`${f.name} hinterlegt (vorläufig 30 m breit). Jetzt mit «Einmessen» zwei Punkte mit bekanntem Abstand anklicken.`);
      }
    } catch (e: any) { setLoading(''); setMsg(`${f.name} konnte nicht als Grundriss geladen werden${e?.message ? ': ' + e.message : ''}.`); }
  }
  function applyCalib() {
    const real = Number(calib.real.replace(',', '.'));
    if (!bg || calib.pts.length < 2 || !(real > 0)) return;
    const [a, c] = calib.pts, measured = Math.hypot(c[0] - a[0], c[1] - a[1]);
    const k = real / measured;
    setBg({ ...bg, mpp: bg.mpp * k, x0: a[0] + (bg.x0 - a[0]) * k, y0: a[1] + (bg.y0 - a[1]) * k });
    setCalib({ pts: [], real: '' }); setMode('select');
    setMsg(`Hintergrund eingemessen: gemessen ${f2(measured)} m → ${f2(real)} m.`);
  }

  const fit = route ? fittings(route) : [];
  const warns = route ? b.perRoute[route.id]?.warns ?? [] : [];
  const fl = route ? fill(route) : null;
  return (
    <div className="tp">
      <aside className="card tp-side">
        <label className="fld"><span>Projekt</span><input value={pr.name} onChange={(e) => setPr({ ...pr, name: e.target.value })} /></label>
        <div className="tp-list">
          {pr.routes.map((r) => (
            <button key={r.id} className={'tp-item' + (r.id === selR ? ' on' : '')} onClick={() => { setSelR(r.id); setSelP(null); setSelS(null); }}>
              <i style={{ background: r.color }} /><span>{r.name}</span><small>{f2(routeLength(r))} m</small>
            </button>))}
        </div>
        <div className="row"><button className="btn sm" onClick={addRoute}><Icon name="plus" />Neue Trasse</button>
          {route && <button className="btn sm ghost" onClick={() => { setPr((p) => ({ ...p, routes: p.routes.filter((r) => r.id !== route.id) })); setSelR(null); }}><Icon name="x" />Löschen</button>}</div>
        {route && (<>
          <h3>Trasse</h3>
          <label className="fld"><span>Name</span><input value={route.name} onChange={(e) => setRouteField('name', e.target.value)} /></label>
          <div className="tp-g2">
            <label className="fld"><span>Art</span><select value={route.kind} onChange={(e) => setRouteField('kind', e.target.value)}>{KINDS.map((k) => <option key={k}>{k}</option>)}</select></label>
            <label className="fld"><span>Farbe</span><input type="color" value={route.color} onChange={(e) => setRouteField('color', e.target.value)} /></label>
            <label className="fld"><span>Breite mm</span><select value={route.B} onChange={(e) => setRouteField('B', +e.target.value)}>{WIDTHS.map((w) => <option key={w}>{w}</option>)}</select></label>
            <label className="fld"><span>Höhe mm</span><select value={route.H} onChange={(e) => setRouteField('H', +e.target.value)}>{HEIGHTS.map((w) => <option key={w}>{w}</option>)}</select></label>
          </div>
          <span className="tp-lab">Ecken (Standard)</span>
          <div className="seg"><button className={route.corner === 'eck' ? 'on' : ''} onClick={() => setRouteField('corner', 'eck')}>Eckstück</button><button className={route.corner === 'bogen' ? 'on' : ''} onClick={() => setRouteField('corner', 'bogen')}>Bogen</button></div>
          {(route.corner === 'bogen' || route.pts.some((p) => p.corner === 'bogen')) && <label className="fld"><span>Bogenradius mm (Mitte)</span><input type="number" min={20} step={10} value={route.R} onChange={(e) => setRouteField('R', Math.max(20, +e.target.value || 0))} /></label>}
          <p className="hint">{fit.length} Formteile, {f2(routeLength(route))} m, Höhe {route.pts.length ? f2(Math.min(...route.pts.map((p) => p.z))) + '–' + f2(Math.max(...route.pts.map((p) => p.z))) : '–'} m</p>
          {warns.map((w) => <p key={w} className="warn tp-small">{w}</p>)}

          {selP != null && route.pts[selP] && (<>
            <h3>Punkt {selP + 1}</h3>
            <div className="tp-g3">
              {(['x', 'y', 'z'] as const).map((k) => <label key={k} className="fld"><span>{k === 'z' ? 'Höhe Z m' : k.toUpperCase() + ' m'}</span><input type="number" step={0.05} value={route.pts[selP][k]} onChange={(e) => setPoint(selP, { [k]: r3(+e.target.value || 0) })} /></label>)}
            </div>
            {selP > 0 && selP < route.pts.length - 1 && (
              <div className="seg"><button className={!route.pts[selP].corner ? 'on' : ''} onClick={() => setPoint(selP, { corner: undefined })}>wie Trasse</button><button className={route.pts[selP].corner === 'eck' ? 'on' : ''} onClick={() => setPoint(selP, { corner: 'eck' as Corner })}>Eckstück</button><button className={route.pts[selP].corner === 'bogen' ? 'on' : ''} onClick={() => setPoint(selP, { corner: 'bogen' as Corner })}>Bogen</button></div>)}
            <div className="row"><button className="btn sm ghost" onClick={delPoint}><Icon name="x" />Punkt löschen</button></div>
          </>)}

          {selS != null && route.pts[selS] && (<>
            <h3>Ausweichung in Abschnitt {selS}–{selS + 1}</h3>
            <p className="hint">Unter oder über einem Hindernis durch: ab Start runter (oder hoch), gerade weiter, wieder zurück. Rampe 0 = senkrecht.</p>
            <div className="tp-g2">
              <label className="fld"><span>Start ab Punkt {selS} m</span><input value={byp.at} onChange={(e) => setByp({ ...byp, at: e.target.value })} /></label>
              <label className="fld"><span>Höhe m (− = runter)</span><input value={byp.dz} onChange={(e) => setByp({ ...byp, dz: e.target.value })} /></label>
              <label className="fld"><span>Hindernis-Länge m</span><input value={byp.length} onChange={(e) => setByp({ ...byp, length: e.target.value })} /></label>
              <label className="fld"><span>Rampe m</span><input value={byp.ramp} onChange={(e) => setByp({ ...byp, ramp: e.target.value })} /></label>
            </div>
            <button className="btn sm pri" onClick={bypass}>Ausweichung einfügen</button>
          </>)}

          <h3>Kabel und Füllgrad</h3>
          {route.cables.map((c, i) => (
            <div key={i} className="tp-cable">
              <input value={c.name} placeholder="Kabel" onChange={(e) => setRouteField('cables', route.cables.map((x, j) => (j === i ? { ...x, name: e.target.value } : x)))} />
              <input type="number" min={1} value={c.d} title="Aussen-Ø mm" onChange={(e) => setRouteField('cables', route.cables.map((x, j) => (j === i ? { ...x, d: +e.target.value || 0 } : x)))} />
              <input type="number" min={1} value={c.n} title="Anzahl" onChange={(e) => setRouteField('cables', route.cables.map((x, j) => (j === i ? { ...x, n: +e.target.value || 0 } : x)))} />
              <button className="btn sm ghost" onClick={() => setRouteField('cables', route.cables.filter((_, j) => j !== i))}><Icon name="x" /></button>
            </div>))}
          <div className="row"><button className="btn sm" onClick={() => setRouteField('cables', [...route.cables, { name: '', d: 12, n: 1 }])}>+ Kabel (Ø mm, Anzahl)</button></div>
          {fl && route.cables.length > 0 && <p className={'tp-small ' + (fl.pct <= 50 ? 'ok' : fl.pct <= 70 ? 'warn' : 'bad')}>Füllgrad {fl.pct.toFixed(0)} % – {fl.text}</p>}
        </>)}
        <h3>Projekt</h3>
        <div className="tp-g2">
          <label className="fld"><span>Gerades Stück m</span><input type="number" min={0.5} step={0.5} value={pr.pieceLen} onChange={(e) => setPr({ ...pr, pieceLen: Math.max(0.5, +e.target.value || 3) })} /></label>
          <label className="fld"><span>Abhänger alle m</span><input type="number" min={0.5} step={0.25} value={pr.hangerDist} onChange={(e) => setPr({ ...pr, hangerDist: Math.max(0.25, +e.target.value || 1.5) })} /></label>
        </div>
        <label className="chk"><input type="checkbox" checked={pr.lid} onChange={(e) => setPr({ ...pr, lid: e.target.checked })} /> Deckel mitbestellen</label>
        <h3>Grundriss</h3>
        <p className="hint">IFC, DXF, DWG, PDF oder Bild. Bei IFC wird jedes Geschoss geschnitten und in 3D gezeigt.</p>
        {loading && <p className="tp-small muted">{loading}</p>}
        {ifc && (<div className="tp-g2">
          <label className="fld"><span>Geschoss</span><select value={ifc.sel} onChange={(e) => setIfc({ ...ifc, sel: +e.target.value })}>{ifc.storeys.map((st, i) => <option key={st.id} value={i}>{st.name} ({f2(st.base)} m)</option>)}</select></label>
          <label className="fld"><span>Schnitt m über Boden</span><input type="number" step={0.1} min={0.1} value={ifc.cut} onChange={(e) => setIfc({ ...ifc, cut: Math.max(0.05, +e.target.value || 1) })} /></label>
        </div>)}
        {ifc && ifc.storeys[ifc.sel] && <p className="hint">Raumhöhe ca. {f2(ifc.storeys[ifc.sel].top - ifc.storeys[ifc.sel].base)} m. Trassenhöhe Z gilt ab diesem Boden.</p>}
        {dxf && <label className="fld tp-inline"><span>Einheit der Zeichnung</span><select value={dxf.unit} onChange={(e) => { setDxf({ ...dxf, unit: +e.target.value }); setFitKey((k) => k + 1); }}><option value={0.001}>mm</option><option value={0.01}>cm</option><option value={1}>m</option></select></label>}
        {vec && <div className="row"><span className="tp-small muted" style={{ flex: 1 }}>{vec.note}</span><button className="btn sm ghost" onClick={() => { setVec(null); setIfc(null); setDxf(null); }}>Entfernen</button></div>}
        <div className="tp-g2">
          <button className="btn sm" onClick={() => bgRef.current?.click()}>Plan laden …</button>
          <label className="fld tp-inline"><span>PDF 1:</span><input type="number" min={1} value={pdfScale} onChange={(e) => setPdfScale(Math.max(1, +e.target.value || 100))} /></label>
        </div>
        {bg && <div className="row"><button className={'btn sm' + (mode === 'calib' ? ' pri' : '')} onClick={() => { setMode('calib'); setCalib({ pts: [], real: '' }); }}>Einmessen</button><button className="btn sm ghost" onClick={() => setBg(null)}>Entfernen</button></div>}
        {mode === 'calib' && <p className="hint">{calib.pts.length < 2 ? `Punkt ${calib.pts.length + 1} von 2 auf dem Plan anklicken (z. B. Enden einer Masslinie).` : ''}</p>}
        {mode === 'calib' && calib.pts.length === 2 && <div className="row"><input className="tp-real" placeholder="echter Abstand m" value={calib.real} onChange={(e) => setCalib({ ...calib, real: e.target.value })} /><button className="btn sm pri" onClick={applyCalib}>Übernehmen</button></div>}
        <input ref={bgRef} type="file" hidden accept=".ifc,.dxf,.dwg,.pdf,.png,.jpg,.jpeg,.webp" onChange={(e) => { loadBg(e.target.files?.[0]); e.target.value = ''; }} />
      </aside>

      <section className="tp-main">
        <div className="card tp-plan">
          <div className="tp-head">
            <div className="seg"><button className={mode === 'select' ? 'on' : ''} onClick={() => setMode('select')}>Auswählen</button><button className={mode === 'draw' ? 'on' : ''} onClick={() => { if (!route) addRoute(); else setMode('draw'); }}>Zeichnen</button></div>
            <label className="chk"><input type="checkbox" checked={ortho} onChange={(e) => setOrtho(e.target.checked)} /> Winkelfang 45°</label>
            <label className="fld tp-inline"><span>neue Punkte Z</span><input type="number" step={0.1} value={zDefault} onChange={(e) => setZDefault(+e.target.value || 0)} /></label>
            <span className="muted tp-small">{mode === 'draw' ? 'Klicken setzt Punkte · Doppelklick oder Esc beendet · Alt: ohne Fang' : mode === 'calib' ? 'Zwei Punkte anklicken' : 'Punkt ziehen · Abschnitt anklicken für Ausweichung · Entf löscht · Rad zoomt · rechte Taste verschiebt'}</span>
          </div>
          <Plan pr={pr} bg={bg} vec={vec} fitKey={fitKey} selR={selR} selP={selP} selS={selS} mode={mode} ortho={ortho} zDefault={zDefault} calib={calib.pts}
            onSelect={(r, p, s) => { setSelR(r); setSelP(p); setSelS(s); }}
            onAddPoint={(p) => route && updR(route.id, (r) => { const l = r.pts[r.pts.length - 1]; if (l && Math.hypot(l.x - p.x, l.y - p.y) < 1e-6) return r; return { ...r, pts: [...r.pts, { ...p, z: l ? l.z : zDefault }] }; })}
            onMovePoint={(i, x, y) => route && setPoint(i, { x: r3(x), y: r3(y) })}
            onFinish={() => setMode('select')} onDelete={delPoint}
            onCalib={(p) => setCalib((c) => ({ ...c, pts: [...c.pts, p].slice(-2) }))} />
        </div>
        <div className="card tp-3d"><Tray3D pr={pr} selR={selR} building={building} /></div>
      </section>

      <footer className="card tp-foot">
        <div className="tp-bom">
          <table>
            <thead><tr><th>Pos</th><th>Bezeichnung</th><th className="r">Menge</th><th /></tr></thead>
            <tbody>{b.lines.map((l) => <tr key={l.pos}><td>{l.pos}</td><td>{l.text}</td><td className="r">{l.qty}</td><td>{l.unit}</td></tr>)}</tbody>
          </table>
          {!b.lines.length && <p className="muted">Noch keine Trasse mit zwei Punkten.</p>}
        </div>
        <div className="tp-export">
          <p className="hint" style={{ margin: 0 }}>Total {f2(pr.routes.reduce((s, r) => s + routeLength(r), 0))} m Trasse, {junctions(pr).length} T-Stück(e).</p>
          <div className="row">
            <button className="btn pri" onClick={exportCsv}><Icon name="download" />Stückliste CSV</button>
            <button className="btn" onClick={() => exportDxf(false)}>DXF</button>
            {desktop?.dxfToDwg && <button className="btn" onClick={() => exportDxf(true)}>DWG</button>}
          </div>
          <div className="row">
            <button className="btn sm" onClick={saveJson}>Projekt speichern</button>
            <button className="btn sm" onClick={() => fileRef.current?.click()}>Projekt laden …</button>
            <button className="btn sm ghost" onClick={() => { setPr(clone(EXAMPLE)); setSelR(EXAMPLE.routes[0].id); setBg(null); }}>Beispiel</button>
            <button className="btn sm ghost" onClick={() => { setPr({ ...clone(EXAMPLE), name: 'Neues Projekt', routes: [] }); setSelR(null); setBg(null); }}>Leeren</button>
            <input ref={fileRef} type="file" hidden accept=".json" onChange={(e) => { loadJson(e.target.files?.[0]); e.target.value = ''; }} />
          </div>
          {msg && <p className="hint" style={{ margin: 0 }}>{msg}</p>}
        </div>
      </footer>
    </div>
  );
}

/** 2D-Versatz einer Polylinie (Gehrung an den Ecken), d in denselben Einheiten */
function offset(p: [number, number][], d: number): [number, number][] {
  const n = p.length, out: [number, number][] = [];
  const nrm = (a: [number, number], b: [number, number]) => { const dx = b[0] - a[0], dy = b[1] - a[1], l = Math.hypot(dx, dy) || 1; return [-dy / l, dx / l]; };
  for (let i = 0; i < n; i++) {
    const n1 = i > 0 ? nrm(p[i - 1], p[i]) : nrm(p[0], p[1]), n2 = i < n - 1 ? nrm(p[i], p[i + 1]) : n1;
    let mx = n1[0] + n2[0], my = n1[1] + n2[1];
    const ml = Math.hypot(mx, my) || 1; mx /= ml; my /= ml;
    const k = Math.min(4, 1 / Math.max(0.25, mx * n1[0] + my * n1[1]));
    out.push([p[i][0] + mx * d * k, p[i][1] + my * d * k]);
  }
  return out;
}

// ---------- Plan-Editor ----------
function Plan(props: {
  pr: Project; bg: Bg | null; vec: VecPlan | null; fitKey: number; selR: string | null; selP: number | null; selS: number | null; mode: Mode; ortho: boolean; zDefault: number; calib: [number, number][];
  onSelect: (r: string | null, p: number | null, s: number | null) => void; onAddPoint: (p: { x: number; y: number }) => void; onMovePoint: (i: number, x: number, y: number) => void;
  onFinish: () => void; onDelete: () => void; onCalib: (p: [number, number]) => void;
}) {
  const { pr, bg, vec, selR, selP, selS, mode } = props;
  const canvas = useRef<HTMLCanvasElement>(null);
  const vecSnap = useMemo(() => (vec ? snapIndex(vec.segs) : null), [vec]);
  const host = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState({ w: 600, h: 400 });
  const [v, setV] = useState<View>({ cx: 10, cy: 2, s: 30 });
  const [hover, setHover] = useState<[number, number] | null>(null);
  const drag = useRef<{ kind: 'pt' | 'pan'; i?: number; sx: number; sy: number; v: View } | null>(null);
  useEffect(() => {
    const el = host.current!; const ro = new ResizeObserver(() => setSize({ w: el.clientWidth, h: el.clientHeight })); ro.observe(el);
    return () => ro.disconnect();
  }, []);
  // beim ersten Mal alles einpassen
  const fitted = useRef(-1);
  useEffect(() => {
    if (fitted.current === props.fitKey || size.w < 50) return;
    const pts: { x: number; y: number }[] = pr.routes.flatMap((r) => r.pts);
    const bb = vec ? bounds(vec.segs) : null;
    if (bb) pts.push({ x: bb[0], y: bb[1] }, { x: bb[2], y: bb[3] });
    if (!pts.length) return;
    fitted.current = props.fitKey;
    const xs = pts.map((p) => p.x), ys = pts.map((p) => p.y);
    const w = Math.max(...xs) - Math.min(...xs) || 10, h = Math.max(...ys) - Math.min(...ys) || 10;
    setV({ cx: (Math.max(...xs) + Math.min(...xs)) / 2, cy: (Math.max(...ys) + Math.min(...ys)) / 2, s: Math.min(size.w / (w * 1.25), size.h / (h * 1.35)) });
  }, [size, pr, vec, props.fitKey]);
  // Grundriss-Linien auf eine Leinwand zeichnen (schnell auch bei vielen tausend Linien)
  useEffect(() => {
    const c = canvas.current; if (!c) return;
    const dpr = window.devicePixelRatio || 1;
    c.width = Math.round(size.w * dpr); c.height = Math.round(size.h * dpr);
    const g = c.getContext('2d')!; g.setTransform(dpr, 0, 0, dpr, 0, 0); g.clearRect(0, 0, size.w, size.h);
    if (!vec) return;
    g.strokeStyle = getComputedStyle(c).color; g.lineWidth = 1; g.beginPath();
    const S = vec.segs, hw = size.w / 2, hh = size.h / 2;
    for (let i = 0; i < S.length; i += 4) { g.moveTo((S[i] - v.cx) * v.s + hw, hh - (S[i + 1] - v.cy) * v.s); g.lineTo((S[i + 2] - v.cx) * v.s + hw, hh - (S[i + 3] - v.cy) * v.s); }
    g.stroke();
  }, [vec, v, size]);
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if ((e.target as HTMLElement)?.tagName === 'INPUT') return;
      if (e.key === 'Escape' || e.key === 'Enter') props.onFinish();
      if ((e.key === 'Delete' || e.key === 'Backspace') && selP != null) props.onDelete();
    };
    window.addEventListener('keydown', key); return () => window.removeEventListener('keydown', key);
  });
  const X = (x: number) => (x - v.cx) * v.s + size.w / 2, Y = (y: number) => size.h / 2 - (y - v.cy) * v.s;
  const toW = (e: React.PointerEvent | React.WheelEvent | React.MouseEvent): [number, number] => {
    const r = host.current!.getBoundingClientRect();
    return [(e.clientX - r.left - size.w / 2) / v.s + v.cx, (size.h / 2 - (e.clientY - r.top)) / v.s + v.cy];
  };
  const route = pr.routes.find((r) => r.id === selR);
  // Fang: bestehende Punkte und Abschnitte (für T-Abzweige), Raster 5 cm, Winkel 45° zum letzten Punkt
  function snap(p: [number, number], alt: boolean, exclude?: { r: string; i: number }): [number, number] {
    const tol = 10 / v.s;
    // Wandecken/Endpunkte im Grundriss fangen (nicht mit Alt)
    const vs = !alt && vecSnap ? vecSnap(p[0], p[1], tol) : null;
    if (vs) return [r3(vs[0]), r3(vs[1])];
    for (const r of pr.routes) r.pts.forEach((q, i) => { if (!(exclude && exclude.r === r.id && exclude.i === i) && Math.hypot(q.x - p[0], q.y - p[1]) < tol) p = [q.x, q.y]; });
    if (!alt) {
      for (const r of pr.routes) for (let i = 1; i < r.pts.length; i++) {
        if (exclude && exclude.r === r.id && (exclude.i === i || exclude.i === i - 1)) continue;
        const a = r.pts[i - 1], b = r.pts[i], dx = b.x - a.x, dy = b.y - a.y, l2 = dx * dx + dy * dy;
        if (!l2) continue;
        const t = Math.max(0, Math.min(1, ((p[0] - a.x) * dx + (p[1] - a.y) * dy) / l2));
        const q: [number, number] = [a.x + t * dx, a.y + t * dy];
        if (Math.hypot(q[0] - p[0], q[1] - p[1]) < tol) return [r3(q[0]), r3(q[1])];
      }
    }
    const last = mode === 'draw' && route?.pts.length ? route.pts[route.pts.length - 1] : null;
    if (last && props.ortho && !alt) {
      const dx = p[0] - last.x, dy = p[1] - last.y, L = Math.hypot(dx, dy);
      const a = Math.round(Math.atan2(dy, dx) / (Math.PI / 4)) * (Math.PI / 4);
      const Ls = Math.round(L * 20) / 20;
      return [r3(last.x + Math.cos(a) * Ls), r3(last.y + Math.sin(a) * Ls)];
    }
    return alt ? [r3(p[0]), r3(p[1])] : [Math.round(p[0] * 20) / 20, Math.round(p[1] * 20) / 20];
  }
  function hit(p: [number, number]) {
    const tol = 8 / v.s;
    const order = [...pr.routes].sort((a) => (a.id === selR ? -1 : 1));
    for (const r of order) { const i = r.pts.findIndex((q) => Math.hypot(q.x - p[0], q.y - p[1]) < tol); if (i >= 0) return { r: r.id, p: i, s: null as number | null }; }
    for (const r of order) for (let i = 1; i < r.pts.length; i++) {
      const a = r.pts[i - 1], b = r.pts[i], dx = b.x - a.x, dy = b.y - a.y, l2 = dx * dx + dy * dy;
      if (!l2) continue;
      const t = Math.max(0, Math.min(1, ((p[0] - a.x) * dx + (p[1] - a.y) * dy) / l2));
      if (Math.hypot(a.x + t * dx - p[0], a.y + t * dy - p[1]) < Math.max(tol, (r.B / 2000))) return { r: r.id, p: null, s: i };
    }
    return null;
  }
  function down(e: React.PointerEvent) {
    (e.target as Element).setPointerCapture?.(e.pointerId);
    if (e.button === 2 || e.button === 1) { drag.current = { kind: 'pan', sx: e.clientX, sy: e.clientY, v }; return; }
    const w = toW(e);
    if (mode === 'calib') { props.onCalib(w); return; }
    if (mode === 'draw') { const q = snap(w, e.altKey); props.onAddPoint({ x: q[0], y: q[1] }); return; }
    const h = hit(w);
    if (!h) { props.onSelect(selR, null, null); drag.current = { kind: 'pan', sx: e.clientX, sy: e.clientY, v }; return; }
    props.onSelect(h.r, h.p, h.s);
    if (h.p != null) drag.current = { kind: 'pt', i: h.p, sx: e.clientX, sy: e.clientY, v };
  }
  function move(e: React.PointerEvent) {
    const w = toW(e);
    setHover(mode === 'draw' ? snap(w, e.altKey) : w);
    const d = drag.current; if (!d) return;
    if (d.kind === 'pan') setV({ ...d.v, cx: d.v.cx - (e.clientX - d.sx) / d.v.s, cy: d.v.cy + (e.clientY - d.sy) / d.v.s });
    else if (d.i != null && selR) { const q = snap(w, e.altKey, { r: selR, i: d.i }); props.onMovePoint(d.i, q[0], q[1]); }
  }
  function wheel(e: React.WheelEvent) {
    const w = toW(e), k = Math.exp(-e.deltaY * 0.0015), s = Math.max(2, Math.min(2000, v.s * k));
    setV({ s, cx: w[0] - (w[0] - v.cx) * (v.s / s), cy: w[1] - (w[1] - v.cy) * (v.s / s) });
  }
  // Raster
  const step = [0.5, 1, 2, 5, 10, 20, 50].find((s) => s * v.s > 28) || 100;
  const gx: number[] = [], gy: number[] = [];
  for (let x = Math.floor((v.cx - size.w / 2 / v.s) / step) * step; x < v.cx + size.w / 2 / v.s; x += step) gx.push(x);
  for (let y = Math.floor((v.cy - size.h / 2 / v.s) / step) * step; y < v.cy + size.h / 2 / v.s; y += step) gy.push(y);
  const last = mode === 'draw' && route?.pts.length ? route.pts[route.pts.length - 1] : null;
  return (
    <div ref={host} className="tp-svgwrap" onContextMenu={(e) => e.preventDefault()}>
      <canvas ref={canvas} className="tp-vec" style={{ width: size.w, height: size.h }} />
      <svg className="tp-svg" width={size.w} height={size.h} onDoubleClick={() => mode === 'draw' && props.onFinish()} onPointerDown={down} onPointerMove={move} onPointerUp={() => (drag.current = null)} onWheel={wheel}>
        {bg && <image href={bg.url} x={X(bg.x0)} y={Y(bg.y0 + bg.h * bg.mpp)} width={bg.w * bg.mpp * v.s} height={bg.h * bg.mpp * v.s} opacity={0.55} preserveAspectRatio="none" />}
        {gx.map((x) => <line key={'x' + x} x1={X(x)} x2={X(x)} y1={0} y2={size.h} className={'tp-grid' + (Math.abs(x) < 1e-9 ? ' axis' : '')} />)}
        {gy.map((y) => <line key={'y' + y} y1={Y(y)} y2={Y(y)} x1={0} x2={size.w} className={'tp-grid' + (Math.abs(y) < 1e-9 ? ' axis' : '')} />)}
        {pr.routes.map((r) => {
          const c = centerline(r);
          const d = c.map((p, i) => `${i ? 'L' : 'M'}${X(p[0]).toFixed(1)},${Y(p[1]).toFixed(1)}`).join('');
          const on = r.id === selR;
          return (
            <g key={r.id} opacity={on ? 1 : 0.75}>
              <path d={d} stroke={r.color} strokeOpacity={0.28} strokeWidth={Math.max(3, (r.B / 1000) * v.s)} fill="none" strokeLinejoin="round" strokeLinecap="butt" />
              <path d={d} stroke={r.color} strokeWidth={on ? 2 : 1.4} fill="none" />
              {on && selS != null && r.pts[selS] && <line x1={X(r.pts[selS - 1].x)} y1={Y(r.pts[selS - 1].y)} x2={X(r.pts[selS].x)} y2={Y(r.pts[selS].y)} className="tp-selseg" />}
              {r.pts.map((p, i) => {
                const zChange = i > 0 && Math.abs(p.z - r.pts[i - 1].z) > 1e-6;
                return <g key={i}>
                  <circle cx={X(p.x)} cy={Y(p.y)} r={on && i === selP ? 6 : on ? 4 : 2.5} className={'tp-pt' + (on && i === selP ? ' sel' : '')} style={{ stroke: r.color }} />
                  {on && (zChange || i === 0) && <text x={X(p.x) + 7} y={Y(p.y) - 7} className="tp-z">{f2(p.z)}</text>}
                </g>;
              })}
              {r.pts.length > 1 && <text x={X(r.pts[0].x) + 6} y={Y(r.pts[0].y) + 14} className="tp-name" style={{ fill: r.color }}>{r.name}</text>}
            </g>);
        })}
        {last && hover && <line x1={X(last.x)} y1={Y(last.y)} x2={X(hover[0])} y2={Y(hover[1])} className="tp-rubber" />}
        {last && hover && <text x={X(hover[0]) + 10} y={Y(hover[1]) - 10} className="tp-z">{f2(Math.hypot(hover[0] - last.x, hover[1] - last.y))} m</text>}
        {props.calib.map((p, i) => <circle key={i} cx={X(p[0])} cy={Y(p[1])} r={5} className="tp-calib" />)}
        {props.calib.length === 2 && <line x1={X(props.calib[0][0])} y1={Y(props.calib[0][1])} x2={X(props.calib[1][0])} y2={Y(props.calib[1][1])} className="tp-calib-l" />}
        <text x={8} y={size.h - 8} className="tp-z">Raster {step} m{hover ? ` · X ${f2(hover[0])} · Y ${f2(hover[1])}` : ''}</text>
      </svg>
    </div>
  );
}

// ---------- 3D ----------
function Tray3D({ pr, selR, building }: { pr: Project; selR: string | null; building: THREE.Group | null }) {
  const [ref, viewer] = useViewer({ zUp: true });
  const fitted = useRef(false);
  useEffect(() => {
    if (!viewer) return;
    const g = new THREE.Group();
    const t = 0.004;
    const up = new THREE.Vector3(0, 0, 1);
    for (const r of pr.routes) {
      const c = centerline(r, 10).map((p) => new THREE.Vector3(...p));
      const mat = new THREE.MeshStandardMaterial({ color: r.color, roughness: 0.6, metalness: 0.3, transparent: r.id !== selR && !!selR, opacity: r.id !== selR && selR ? 0.55 : 1 });
      const B = r.B / 1000, H = r.H / 1000;
      let side = new THREE.Vector3(0, 1, 0);
      for (let i = 1; i < c.length; i++) {
        const a = c[i - 1], b = c[i], f = b.clone().sub(a), L = f.length();
        if (L < 1e-5) continue;
        f.normalize();
        const s = new THREE.Vector3().crossVectors(up, f);
        if (s.length() > 1e-3) side = s.normalize(); // bei senkrechten Abschnitten Seite vom vorherigen übernehmen
        const u = new THREE.Vector3().crossVectors(f, side).normalize();
        const m = new THREE.Matrix4().makeBasis(f, side, u);
        const mid = a.clone().add(b).multiplyScalar(0.5);
        const parts: [number, number, number, number][] = [[B, t, 0, -H / 2 + t / 2], [t, H, -B / 2, 0], [t, H, B / 2, 0]];
        for (const [w, h, oy, oz] of parts) {
          const box = new THREE.Mesh(new THREE.BoxGeometry(L + 0.002, w, h), mat);
          box.applyMatrix4(m);
          box.position.copy(mid).add(side.clone().multiplyScalar(oy)).add(u.clone().multiplyScalar(oz));
          g.add(box);
        }
      }
      // Abhänger als dünne Stangen zur Decke (Z max + 0.4 m)
    }
    if (building) g.add(building.clone());
    viewer.set(g, !fitted.current);
    fitted.current = g.children.length > 0;
    const box = new THREE.Box3().setFromObject(g);
    if (!box.isEmpty()) viewer.setGrid(new THREE.Box3(new THREE.Vector3(box.min.x, box.min.y, 0), box.max));
  }, [viewer, pr, selR, building]);
  return (<>
    <div className="tp-head"><b>3D</b><span className="muted tp-small">Ziehen: drehen · Rechts: verschieben · Rad: zoomen</span><span className="grow" /><button className="btn sm" onClick={() => viewer?.fit()}>Einpassen</button></div>
    <div ref={ref} className="tp-canvas" />
  </>);
}

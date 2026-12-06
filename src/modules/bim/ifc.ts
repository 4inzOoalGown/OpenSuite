// IFC lesen mit web-ifc: Geometrie (three.js), Gebäudestruktur, Eigenschaften, Mengen.
import * as THREE from 'three';
import * as WebIFC from 'web-ifc';
import wasmUrl from 'web-ifc/web-ifc.wasm?url';

let api: Promise<WebIFC.IfcAPI> | null = null;
function ifcApi() {
  if (!api) api = (async () => { const a = new WebIFC.IfcAPI(); await a.Init(() => wasmUrl, true); return a; })();
  return api;
}

export interface TreeNode { id: number; type: string; name: string; children: TreeNode[] }
export interface Model {
  id: number; api: WebIFC.IfcAPI; group: THREE.Group; tree: TreeNode;
  /** Bauteil-ID → Meshes */
  meshes: Map<number, THREE.Mesh[]>;
  /** Bauteil-ID → Geschoss-ID */
  storeyOf: Map<number, number>;
  typeOf: Map<number, string>;
  schema: string; elements: number;
  /** IFC-Layer (IfcPresentationLayerAssignment) → Bauteile */
  layers: Map<string, Set<number>>;
}

const val = (v: any) => (v && typeof v === 'object' && 'value' in v ? v.value : v);
const str = (v: any) => { const x = val(v); return x == null ? '' : String(x); };

export const TYPE_DE: Record<string, string> = {
  IFCWALL: 'Wände', IFCWALLSTANDARDCASE: 'Wände', IFCSLAB: 'Decken/Böden', IFCROOF: 'Dächer', IFCDOOR: 'Türen', IFCWINDOW: 'Fenster',
  IFCCOLUMN: 'Stützen', IFCBEAM: 'Träger', IFCSTAIR: 'Treppen', IFCSTAIRFLIGHT: 'Treppenläufe', IFCRAILING: 'Geländer', IFCCOVERING: 'Bekleidungen',
  IFCFURNISHINGELEMENT: 'Möbel', IFCFURNITURE: 'Möbel', IFCSPACE: 'Räume', IFCCURTAINWALL: 'Vorhangfassaden', IFCPLATE: 'Platten', IFCMEMBER: 'Profile',
  IFCFOOTING: 'Fundamente', IFCBUILDINGELEMENTPROXY: 'Sonstige Bauteile', IFCFLOWSEGMENT: 'Leitungen', IFCFLOWTERMINAL: 'Endgeräte', IFCFLOWFITTING: 'Formteile',
  IFCLIGHTFIXTURE: 'Leuchten', IFCOUTLET: 'Steckdosen', IFCSWITCHINGDEVICE: 'Schalter', IFCCABLESEGMENT: 'Kabel', IFCCABLECARRIERSEGMENT: 'Kabeltrassen',
  IFCPIPESEGMENT: 'Rohre', IFCDUCTSEGMENT: 'Kanäle', IFCELECTRICAPPLIANCE: 'Elektrogeräte', IFCDISTRIBUTIONBOARD: 'Verteiler', IFCOPENINGELEMENT: 'Öffnungen',
  IFCBUILDINGSTOREY: 'Geschoss', IFCBUILDING: 'Gebäude', IFCSITE: 'Grundstück', IFCPROJECT: 'Projekt',
};
export const typeLabel = (t: string) => TYPE_DE[t] || t.replace(/^IFC/, '').toLowerCase().replace(/^./, (c) => c.toUpperCase());

export async function loadIfc(data: Uint8Array, onProgress?: (p: number) => void): Promise<Model> {
  const a = await ifcApi();
  const id = a.OpenModel(data, { COORDINATE_TO_ORIGIN: true });
  if (id < 0) throw new Error('IFC-Datei konnte nicht geöffnet werden');
  const group = new THREE.Group();
  group.rotation.x = 0; // IFC ist Z-oben; web-ifc liefert bereits Y-oben
  const meshes = new Map<number, THREE.Mesh[]>(), typeOf = new Map<number, string>();
  const mats = new Map<string, THREE.MeshStandardMaterial>();
  const mat = (c: { x: number; y: number; z: number; w: number }) => {
    const k = `${c.x.toFixed(3)},${c.y.toFixed(3)},${c.z.toFixed(3)},${c.w.toFixed(2)}`;
    let m = mats.get(k);
    if (!m) { m = new THREE.MeshStandardMaterial({ color: new THREE.Color(c.x, c.y, c.z), transparent: c.w < 0.99, opacity: c.w, side: THREE.DoubleSide, roughness: 0.85, depthWrite: c.w >= 0.99 }); mats.set(k, m); }
    return m;
  };
  a.StreamAllMeshes(id, (fm, i, total) => {
    const list: THREE.Mesh[] = [];
    for (let k = 0; k < fm.geometries.size(); k++) {
      const pg = fm.geometries.get(k);
      const geo = a.GetGeometry(id, pg.geometryExpressID);
      const v = a.GetVertexArray(geo.GetVertexData(), geo.GetVertexDataSize());
      const ix = a.GetIndexArray(geo.GetIndexData(), geo.GetIndexDataSize());
      const n = v.length / 6, pos = new Float32Array(n * 3), nor = new Float32Array(n * 3);
      for (let j = 0; j < n; j++) { pos[j * 3] = v[j * 6]; pos[j * 3 + 1] = v[j * 6 + 1]; pos[j * 3 + 2] = v[j * 6 + 2]; nor[j * 3] = v[j * 6 + 3]; nor[j * 3 + 1] = v[j * 6 + 4]; nor[j * 3 + 2] = v[j * 6 + 5]; }
      const g = new THREE.BufferGeometry();
      g.setAttribute('position', new THREE.BufferAttribute(pos, 3)); g.setAttribute('normal', new THREE.BufferAttribute(nor, 3)); g.setIndex(new THREE.BufferAttribute(ix, 1));
      g.applyMatrix4(new THREE.Matrix4().fromArray(pg.flatTransformation));
      const mesh = new THREE.Mesh(g, mat(pg.color));
      mesh.userData.id = fm.expressID;
      list.push(mesh); group.add(mesh);
      geo.delete();
    }
    meshes.set(fm.expressID, list);
    if (onProgress && i % 50 === 0) onProgress(i / total);
  });
  for (const eid of meshes.keys()) { try { typeOf.set(eid, a.GetNameFromTypeCode(a.GetLineType(id, eid)).toUpperCase()); } catch { typeOf.set(eid, 'IFC'); } }

  // Struktur mit Namen
  const raw: any = await a.properties.getSpatialStructure(id, false);
  const storeyOf = new Map<number, number>();
  const name = (eid: number) => { try { const l = a.GetLine(id, eid); return str(l.Name) || str(l.LongName) || ''; } catch { return ''; } };
  const walk = (n: any, storey: number | null): TreeNode => {
    const type = String(n.type || '').toUpperCase();
    const st = type === 'IFCBUILDINGSTOREY' ? n.expressID : storey;
    if (st != null && meshes.has(n.expressID)) storeyOf.set(n.expressID, st);
    return { id: n.expressID, type, name: name(n.expressID), children: (n.children || []).map((c: any) => walk(c, st)) };
  };
  const tree = walk(raw, null);
  // Räume standardmässig ausblenden (sie verdecken sonst alles)
  for (const [eid, t] of typeOf) if (t === 'IFCSPACE') meshes.get(eid)!.forEach((m) => (m.visible = false));
  // IFC-Layer: Layer → Darstellungen → Bauteile
  const layers = new Map<string, Set<number>>();
  try {
    const repLayer = new Map<number, string>();
    const ids = a.GetLineIDsWithType(id, WebIFC.IFCPRESENTATIONLAYERASSIGNMENT);
    for (let i = 0; i < ids.size(); i++) {
      const l = a.GetLine(id, ids.get(i));
      const nm = str(l.Name) || 'Layer';
      for (const r of l.AssignedItems || []) repLayer.set(val(r), nm);
    }
    if (repLayer.size) for (const eid of meshes.keys()) {
      try {
        const el = a.GetLine(id, eid);
        const pds = el.Representation ? a.GetLine(id, val(el.Representation)) : null;
        const reps: number[] = (pds?.Representations || []).map(val);
        const hit = reps.map((r) => repLayer.get(r)).find(Boolean)
          // manche Programme hängen den Layer an die Geometrie-Elemente statt an die Darstellung
          || reps.flatMap((r) => { try { return (a.GetLine(id, r).Items || []).map(val); } catch { return []; } }).map((it: number) => repLayer.get(it)).find(Boolean);
        if (hit) { let set = layers.get(hit); if (!set) layers.set(hit, (set = new Set())); set.add(eid); }
      } catch { /* ohne Darstellung */ }
    }
  } catch { /* keine Layer */ }
  let schema = '';
  try { schema = a.GetModelSchema(id); } catch { /* alt */ }
  onProgress?.(1);
  return { id, api: a, group, tree, meshes, storeyOf, typeOf, schema, elements: meshes.size, layers };
}

export type Props = { title: string; rows: [string, string][] }[];

export async function properties(m: Model, eid: number): Promise<Props> {
  const a = m.api, out: Props = [];
  const line = a.GetLine(m.id, eid);
  const type = m.typeOf.get(eid) || a.GetNameFromTypeCode(a.GetLineType(m.id, eid)).toUpperCase();
  out.push({ title: 'Allgemein', rows: ([['Typ', `${typeLabel(type)} (${type})`], ['Name', str(line.Name)], ['Beschreibung', str(line.Description)], ['Objekttyp', str(line.ObjectType)], ['Kennung', str(line.Tag)], ['GlobalId', str(line.GlobalId)], ['Express-ID', String(eid)]] as [string, string][]).filter(([, v]) => v) });
  const fmtVal = (p: any): string => {
    if (p.NominalValue) return str(p.NominalValue) + (p.Unit ? '' : '');
    for (const k of ['LengthValue', 'AreaValue', 'VolumeValue', 'CountValue', 'WeightValue', 'TimeValue']) if (p[k]) return String(+(+val(p[k])).toFixed(3));
    if (p.EnumerationValues) return (p.EnumerationValues || []).map(str).join(', ');
    if (p.ListValues) return (p.ListValues || []).map(str).join(', ');
    return '';
  };
  const sets = await a.properties.getPropertySets(m.id, eid, true, true);
  for (const s of sets) {
    const items = s.HasProperties || s.Quantities || [];
    const rows = items.map((p: any) => [str(p.Name), fmtVal(p)] as [string, string]).filter(([k, v]: [string, string]) => k && v !== '');
    if (rows.length) out.push({ title: str(s.Name) || 'Eigenschaften', rows });
  }
  try {
    const mats = await a.properties.getMaterialsProperties(m.id, eid, true, true);
    const names = new Set<string>();
    const collect = (o: any) => { if (!o || typeof o !== 'object') return; if (o.Name && (o.type === WebIFC.IFCMATERIAL)) names.add(str(o.Name)); for (const v of Object.values(o)) if (v && typeof v === 'object') collect(v); };
    mats.forEach(collect);
    if (names.size) out.push({ title: 'Material', rows: [...names].map((n, i) => [`Material ${i + 1}`, n]) });
  } catch { /* ohne Material */ }
  return out;
}

/** Mengen je Bauteiltyp: Anzahl und Summen aus den Basismengen (Qto), falls vorhanden */
export async function quantities(m: Model, onProgress?: (p: number) => void): Promise<{ type: string; count: number; sums: Record<string, number> }[]> {
  const by = new Map<string, { count: number; sums: Record<string, number> }>();
  const ids = [...m.meshes.keys()];
  for (let i = 0; i < ids.length; i++) {
    const t = m.typeOf.get(ids[i]) || 'IFC';
    let e = by.get(t); if (!e) by.set(t, (e = { count: 0, sums: {} }));
    e.count++;
    try {
      const sets = await m.api.properties.getPropertySets(m.id, ids[i], true, false);
      for (const s of sets) for (const q of s.Quantities || []) {
        const n = str(q.Name);
        for (const [k, unit] of [['AreaValue', 'm²'], ['VolumeValue', 'm³'], ['LengthValue', 'm']] as const) if (q[k] && /^(Net|Gross)?(Side)?(Area|Volume|Length|FootprintArea)$/i.test(n)) { const key = `${n} (${unit})`; e.sums[key] = (e.sums[key] || 0) + +val(q[k]); }
      }
    } catch { /* ohne Mengen */ }
    if (onProgress && i % 25 === 0) onProgress(i / ids.length);
  }
  return [...by].map(([type, v]) => ({ type, ...v })).sort((a, b) => b.count - a.count);
}

export function close(m: Model) { try { m.api.CloseModel(m.id); } catch { /* schon zu */ } }

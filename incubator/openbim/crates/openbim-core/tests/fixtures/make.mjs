import { writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { join } from 'node:path';
import { createHash } from 'node:crypto';

const here = fileURLToPath(new URL('.', import.meta.url));
const ALPHA = '0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_$';

function guid(key) {
  const h = createHash('sha256').update(`openbim-fixture:${key}`).digest();
  let s = ALPHA[h[0] % 4];
  for (let i = 1; i < 22; i++) s += ALPHA[h[i] & 63];
  return s;
}

const r = (v) => (Number.isInteger(v) ? `${v}.` : String(v));

class Ifc {
  constructor(schema, file, unit) {
    this.schema = schema; this.file = file; this.lines = []; this.id = 0; this.unit = unit;
  }
  e(s) { this.id++; this.lines.push(`#${this.id}=${s};`); return `#${this.id}`; }
  p3(x, y, z) { return this.e(`IFCCARTESIANPOINT((${r(x)},${r(y)},${r(z)}))`); }
  p2(x, y) { return this.e(`IFCCARTESIANPOINT((${r(x)},${r(y)}))`); }
  dir(x, y, z) { return this.e(`IFCDIRECTION((${r(x)},${r(y)},${r(z)}))`); }
  ax(x = 0, y = 0, z = 0, axis = null, ref = null) { return this.e(`IFCAXIS2PLACEMENT3D(${this.p3(x, y, z)},${axis ?? '$'},${ref ?? '$'})`); }
  lp(rel, ax) { return this.e(`IFCLOCALPLACEMENT(${rel ?? '$'},${ax})`); }
  rect(w, h, cx = 0, cy = 0) { return this.e(`IFCRECTANGLEPROFILEDEF(.AREA.,$,${this.e(`IFCAXIS2PLACEMENT2D(${this.p2(cx, cy)},$)`)},${r(w)},${r(h)})`); }
  extrude(prof, depth, pos = null) { return this.e(`IFCEXTRUDEDAREASOLID(${prof},${pos ?? this.ax()},${this.Z},${r(depth)})`); }
  rep(items, type = 'SweptSolid', ident = 'Body') { return this.e(`IFCSHAPEREPRESENTATION(${this.body},'${ident}','${type}',(${items.join(',')}))`); }
  pds(reps) { return this.e(`IFCPRODUCTDEFINITIONSHAPE($,$,(${reps.join(',')}))`); }
  shape(items, type) { return this.pds([this.rep(items, type)]); }
  polyline(pts) { return this.e(`IFCPOLYLINE((${pts.map(([x, y]) => this.p2(x, y)).join(',')}))`); }
  loop(pts) { return this.e(`IFCPOLYLOOP((${pts.map(([x, y, z]) => this.p3(x, y, z)).join(',')}))`); }
  brepBox(x0, y0, z0, x1, y1, z1) {
    const P = [[x0, y0, z0], [x1, y0, z0], [x1, y1, z0], [x0, y1, z0], [x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]];
    const F = [[0, 3, 2, 1], [4, 5, 6, 7], [0, 1, 5, 4], [1, 2, 6, 5], [2, 3, 7, 6], [3, 0, 4, 7]];
    const faces = F.map((f) => this.e(`IFCFACE((${this.e(`IFCFACEOUTERBOUND(${this.loop(f.map((i) => P[i]))},.T.)`)}))`));
    return this.e(`IFCFACETEDBREP(${this.e(`IFCCLOSEDSHELL((${faces.join(',')}))`)})`);
  }
  pointList3(pts) { return this.e(`IFCCARTESIANPOINTLIST3D((${pts.map((p) => `(${p.map(r).join(',')})`).join(',')}))`); }
  head() {
    const o = this.p3(0, 0, 0);
    this.Z = this.dir(0, 0, 1); this.X = this.dir(1, 0, 0); this.Y = this.dir(0, 1, 0);
    this.wcs = this.e(`IFCAXIS2PLACEMENT3D(${o},${this.Z},${this.X})`);
    const person = this.e(`IFCPERSON($,'Fixture','OpenBIM',$,$,$,$,$)`);
    const org = this.e(`IFCORGANIZATION($,'OpenBIM test fixtures',$,$,$)`);
    const po = this.e(`IFCPERSONANDORGANIZATION(${person},${org},$)`);
    const app = this.e(`IFCAPPLICATION(${org},'0.1.0','OpenBIM fixture script','OBFIX')`);
    this.oh = this.e(`IFCOWNERHISTORY(${po},${app},$,.ADDED.,$,$,$,1796860800)`);
    this.ctx = this.e(`IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-05,${this.wcs},${this.e('IFCDIRECTION((0.,1.))')})`);
    this.body = this.e(`IFCGEOMETRICREPRESENTATIONSUBCONTEXT('Body','Model',*,*,*,*,${this.ctx},$,.MODEL_VIEW.,$)`);
    const lu = this.unit === 'mm' ? this.e(`IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.)`) : this.e(`IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.)`);
    const au = this.e(`IFCSIUNIT(*,.PLANEANGLEUNIT.,$,.RADIAN.)`);
    const ua = this.e(`IFCUNITASSIGNMENT((${lu},${au}))`);
    this.project = this.e(`IFCPROJECT('${guid(this.file + 'project')}',${this.oh},'OpenBIM sample project',$,$,$,$,(${this.ctx}),${ua})`);
  }
  site(lat, lon) {
    this.siteLp = this.lp(null, this.ax());
    this.siteEl = this.e(`IFCSITE('${guid(this.file + 'site')}',${this.oh},'Parcel 1234',$,$,${this.siteLp},$,$,.ELEMENT.,${lat},${lon},${r(400)},$,$)`);
    this.bldLp = this.lp(this.siteLp, this.ax());
    this.bld = this.e(`IFCBUILDING('${guid(this.file + 'bld')}',${this.oh},'House A',$,$,${this.bldLp},$,$,.ELEMENT.,$,$,$)`);
    this.rel('IFCRELAGGREGATES', 'agg1', this.project, [this.siteEl]);
    this.rel('IFCRELAGGREGATES', 'agg2', this.siteEl, [this.bld]);
    this.storeys = [];
  }
  storey(name, elev) {
    const lp = this.lp(this.bldLp, this.ax(0, 0, elev));
    const s = this.e(`IFCBUILDINGSTOREY('${guid(this.file + name)}',${this.oh},'${name}',$,$,${lp},$,$,.ELEMENT.,${r(elev)})`);
    this.storeys.push(s);
    return { s, lp, items: [] };
  }
  rel(type, key, a, list) { return this.e(`${type}('${guid(this.file + key)}',${this.oh},$,$,${a},(${list.join(',')}))`); }
  relRev(type, key, list, b) { return this.e(`${type}('${guid(this.file + key)}',${this.oh},$,$,(${list.join(',')}),${b})`); }
  pset(key, name, props, objs) {
    const ps = props.map(([n, v]) => this.e(`IFCPROPERTYSINGLEVALUE('${n}',$,${v},$)`));
    const set = this.e(`IFCPROPERTYSET('${guid(this.file + key)}',${this.oh},'${name}',$,(${ps.join(',')}))`);
    if (objs) this.relRev('IFCRELDEFINESBYPROPERTIES', key + 'rel', objs, set);
    return set;
  }
  qto(key, name, qs, objs) {
    const f = this.schema === 'IFC4' ? ',$' : '';
    const q = qs.map(([t, n, v]) => this.e(`IFCQUANTITY${t}('${n}',$,$,${r(v)}${f})`));
    const set = this.e(`IFCELEMENTQUANTITY('${guid(this.file + key)}',${this.oh},'${name}',$,$,(${q.join(',')}))`);
    this.relRev('IFCRELDEFINESBYPROPERTIES', key + 'rel', objs, set);
  }
  el(type, key, name, place, shape, tail, st) {
    const id = this.e(`${type}('${guid(key)}',${this.oh},'${name}',$,$,${place},${shape ?? '$'},${tail})`);
    if (st) st.items.push(id);
    return id;
  }
  finish(desc) {
    for (const s of this.allStoreys ?? []) if (s.items.length) this.relRev('IFCRELCONTAINEDINSPATIALSTRUCTURE', `cont${s.s}`, s.items, s.s);
    this.rel('IFCRELAGGREGATES', 'agg3', this.bld, this.storeys);
    return `ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('ViewDefinition [${desc}]'),'2;1');\nFILE_NAME('${this.file}','2026-12-01T09:00:00',('OpenBIM'),('OpenBIM test fixtures'),'OpenBIM fixture script','handwritten synthetic fixture','');\nFILE_SCHEMA(('${this.schema}'));\nENDSEC;\nDATA;\n${this.lines.join('\n')}\nENDSEC;\nEND-ISO-10303-21;\n`;
  }
}

function wall(f, st, key, name, x, y, ang, len, h, t, mat, extra = {}) {
  const rd = (v) => Math.round(v * 1e9) / 1e9;
  const ref = f.dir(rd(Math.cos(ang)), rd(Math.sin(ang)), 0);
  const place = f.lp(st.lp, f.ax(x, y, 0, f.Z, ref));
  const shape = f.shape([f.extrude(f.rect(len, t, len / 2, 0), h)]);
  const tail = f.schema === 'IFC4' ? '$,.STANDARD.' : '$';
  const w = f.el(f.schema === 'IFC4' ? 'IFCWALL' : 'IFCWALLSTANDARDCASE', key, name, place, shape, tail, st);
  if (mat) f.relRev('IFCRELASSOCIATESMATERIAL', key + 'mat', [w], mat);
  return { w, place, ...extra };
}

function opening(f, host, key, cx, cz, w, h, t) {
  const place = f.lp(host.place, f.ax());
  const shape = f.shape([f.extrude(f.rect(w, t, cx, 0), h, f.ax(0, 0, cz))]);
  const o = f.e(`IFCOPENINGELEMENT('${guid(key)}',${f.oh},'Opening',$,$,${place},${shape},$${f.schema === 'IFC4' ? ',.OPENING.' : ''})`);
  f.e(`IFCRELVOIDSELEMENT('${guid(key + 'v')}',${f.oh},$,$,${host.w},${o})`);
  return { o, place };
}

function architecture(rev) {
  const name = rev === 2 ? 'architecture-rev2.ifc' : 'architecture.ifc';
  const f = new Ifc('IFC4', name, 'm');
  f.head();
  const crs = f.e(`IFCPROJECTEDCRS('EPSG:2056','CH1903+ / LV95','CH1903+','LN02','Swiss Oblique Mercator',$,$)`);
  f.e(`IFCMAPCONVERSION(${f.ctx},${crs},2600000.,1200000.,400.,1.,0.,$)`);
  f.site('(47,22,0,0)', '(8,32,0,0)');
  const eg = f.storey('EG', 0);
  const og = f.storey('1.OG', 3);
  f.allStoreys = [eg, og];
  const brick = f.e(`IFCMATERIAL('Brick 200',$,'Masonry')`);
  const layer = f.e(`IFCMATERIALLAYER(${brick},0.2,$,'Core',$,$,$)`);
  const lset = f.e(`IFCMATERIALLAYERSET((${layer}),'Masonry 200',$)`);
  const usage = f.e(`IFCMATERIALLAYERSETUSAGE(${lset},.AXIS2.,.POSITIVE.,-0.1,$)`);
  const typePset = f.pset('wtps', 'Pset_WallCommon', [['AcousticRating', "IFCLABEL('R 45 dB')"]]);
  const wtype = f.e(`IFCWALLTYPE('${guid('arch-walltype')}',${f.oh},'Masonry 200',$,$,(${typePset}),$,$,$,.STANDARD.)`);
  const h = 2.75;
  const w1 = wall(f, eg, 'arch-W1', 'W-01 South', 0, 0.1, 0, 10, h, 0.2, usage);
  const w2 = wall(f, eg, 'arch-W2', 'W-02 East', 9.9, 0, Math.PI / 2, 8, h, 0.2, usage);
  const w3 = wall(f, eg, 'arch-W3', 'W-03 North', 0, rev === 2 ? 8.4 : 7.9, 0, 10, h, 0.2, usage);
  const w4 = wall(f, eg, 'arch-W4', 'W-04 West', 0.1, 0, Math.PI / 2, 8, h, 0.2, usage);
  const walls = [w1.w, w2.w, w3.w, w4.w];
  if (rev === 2) walls.push(wall(f, eg, 'arch-W5', 'W-05 Partition', 4, 0.2, Math.PI / 2, 3.6, h, 0.1, null).w);
  f.relRev('IFCRELDEFINESBYTYPE', 'wtrel', walls, wtype);
  f.pset('w1ps', 'Pset_WallCommon', [['IsExternal', 'IFCBOOLEAN(.T.)'], ['FireRating', `IFCLABEL('${rev === 2 ? 'EI 60' : 'EI 30'}')`], ['LoadBearing', 'IFCBOOLEAN(.T.)']], [w1.w]);
  f.pset('wxps', 'Pset_WallCommon', [['IsExternal', 'IFCBOOLEAN(.T.)'], ['FireRating', "IFCLABEL('EI 30')"], ['LoadBearing', 'IFCBOOLEAN(.F.)']], [w2.w, w3.w, w4.w]);
  f.qto('w1q', 'Qto_WallBaseQuantities', [['LENGTH', 'Length', 10], ['LENGTH', 'Width', 0.2], ['LENGTH', 'Height', h], ['VOLUME', 'NetVolume', 5.08]], [w1.w]);
  const dOp = opening(f, w1, 'arch-O1', 2.5, 0, 1.0, 2.1, 0.3);
  const door = f.el('IFCDOOR', 'arch-D1', rev === 2 ? 'T-01a' : 'T-01', f.lp(dOp.place, f.ax()), f.shape([f.extrude(f.rect(1.0, 0.05, 2.5, 0), 2.1)]), '$,2.1,1.,.DOOR.,.SINGLE_SWING_LEFT.,$', eg);
  f.e(`IFCRELFILLSELEMENT('${guid('arch-D1f')}',${f.oh},$,$,${dOp.o},${door})`);
  f.pset('d1ps', 'Pset_DoorCommon', [['FireRating', "IFCLABEL('EI 30')"], ['IsExternal', 'IFCBOOLEAN(.T.)']], [door]);
  opening(f, w2, 'arch-O2', 6.0, 2.15, 0.8, 0.5, 0.3);
  if (rev !== 2) {
    const wOp = opening(f, w3, 'arch-O3', 6.75, 0.9, 1.5, 1.2, 0.3);
    const win = f.el('IFCWINDOW', 'arch-F1', 'F-01', f.lp(wOp.place, f.ax()), f.shape([f.brepBox(6, -0.04, 0.9, 7.5, 0.04, 2.1)], 'Brep'), '$,1.2,1.5,.WINDOW.,.SINGLE_PANEL.,$', eg);
    f.e(`IFCRELFILLSELEMENT('${guid('arch-F1f')}',${f.oh},$,$,${wOp.o},${win})`);
  }
  const slabEg = f.extrude(f.e(`IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,'EG floor',${f.polyline([[0, 0], [10, 0], [10, 8], [0, 8], [0, 0]])})`), 0.25, f.ax(0, 0, -0.25));
  const s1 = f.el('IFCSLAB', 'arch-S1', 'D-EG Floor slab', f.lp(eg.lp, f.ax()), f.shape([slabEg]), '$,.FLOOR.', eg);
  const outer = f.e(`IFCINDEXEDPOLYCURVE(${f.e('IFCCARTESIANPOINTLIST2D(((0.,0.),(10.,0.),(10.,8.),(0.,8.)))')},(IFCLINEINDEX((1,2,3,4,1))),.F.)`);
  const hole = f.polyline([[7.5, 1.5], [8.5, 1.5], [8.5, 2.5], [7.5, 2.5], [7.5, 1.5]]);
  const slabOg = f.extrude(f.e(`IFCARBITRARYPROFILEDEFWITHVOIDS(.AREA.,'OG slab with shaft',${outer},(${hole}))`), 0.25, f.ax(0, 0, -0.25));
  const s2 = f.el('IFCSLAB', 'arch-S2', 'D-OG Slab with shaft', f.lp(og.lp, f.ax()), f.shape([slabOg]), '$,.FLOOR.', og);
  f.pset('slps', 'Pset_SlabCommon', [['IsExternal', 'IFCBOOLEAN(.F.)'], ['LoadBearing', 'IFCBOOLEAN(.T.)']], [s1, s2]);
  const tbl = [[0, 0, 0], [1.6, 0, 0], [1.6, 0.8, 0], [0, 0.8, 0], [0, 0, 0.75], [1.6, 0, 0.75], [1.6, 0.8, 0.75], [0, 0.8, 0.75]];
  const tris = '((1,3,2),(1,4,3),(5,6,7),(5,7,8),(1,2,6),(1,6,5),(2,3,7),(2,7,6),(3,4,8),(3,8,7),(4,1,5),(4,5,8))';
  const tfs = f.e(`IFCTRIANGULATEDFACESET(${f.pointList3(tbl)},$,.T.,${tris},$)`);
  f.el('IFCFURNITURE', 'arch-M1', 'Table', f.lp(eg.lp, f.ax(6, 3, 0)), f.pds([f.rep([tfs], 'Tessellation')]), '$,.TABLE.', eg);
  const cpts = [[0, 0, 0], [2, 0, 0], [2, 2, 0], [0, 2, 0], [0, 0, 0.02], [2, 0, 0.02], [2, 2, 0.02], [0, 2, 0.02]];
  const quads = [[1, 4, 3, 2], [5, 6, 7, 8], [1, 2, 6, 5], [2, 3, 7, 6], [3, 4, 8, 7], [4, 1, 5, 8]].map((q) => f.e(`IFCINDEXEDPOLYGONALFACE((${q.join(',')}))`));
  const pfs = f.e(`IFCPOLYGONALFACESET(${f.pointList3(cpts)},.T.,(${quads.join(',')}),$)`);
  f.el('IFCCOVERING', 'arch-K1', 'Ceiling panel', f.lp(eg.lp, f.ax(1, 1, 2.6)), f.pds([f.rep([pfs], 'Tessellation')]), '$,.CEILING.', eg);
  const shell = f.e(`IFCCLOSEDSHELL((${f.e(`IFCFACE((${f.e(`IFCFACEOUTERBOUND(${f.loop([[0, 0, 0], [1, 0, 0], [1, 1, 0]])},.T.)`)}))`)}))`);
  f.el('IFCRAILING', 'arch-R1', 'Railing (advanced B-rep)', f.lp(eg.lp, f.ax(1, 7, 0)), f.pds([f.rep([f.e(`IFCADVANCEDBREP(${shell})`)], 'AdvancedBrep')]), '$,.HANDRAIL.', eg);
  const rev1 = f.e(`IFCREVOLVEDAREASOLID(${f.rect(0.3, 2.75, 0.15, 1.375)},${f.ax()},${f.e(`IFCAXIS1PLACEMENT(${f.p3(0, 0, 0)},${f.Z})`)},3.14159)`);
  const box = f.e(`IFCBOUNDINGBOX(${f.p3(0, 0, 0)},1.2,2.3,2.75)`);
  f.el('IFCSTAIR', 'arch-T1', 'Stair (revolved, box fallback)', f.lp(eg.lp, f.ax(8.5, 1.5, 0)), f.pds([f.rep([rev1], 'SweptSolid'), f.rep([box], 'BoundingBox', 'Box')]), '$,.STRAIGHT_RUN_STAIR.', eg);
  const spaceShape = f.shape([f.extrude(f.e(`IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,${f.polyline([[0.2, 0.2], [9.8, 0.2], [9.8, 7.8], [0.2, 7.8], [0.2, 0.2]])})`), 2.75)]);
  const space = f.e(`IFCSPACE('${guid('arch-SP1')}',${f.oh},'001','Living',$,${f.lp(eg.lp, f.ax())},${spaceShape},'Living room',.ELEMENT.,.INTERNAL.,$)`);
  f.rel('IFCRELAGGREGATES', 'agg4', eg.s, [space]);
  return f.finish('ReferenceView_V1.2');
}

function structure() {
  const f = new Ifc('IFC2X3', 'structure.ifc', 'mm');
  f.head();
  f.site('(47,22,0)', '(8,32,0)');
  const eg = f.storey('EG', 0);
  const og = f.storey('1.OG', 3000);
  f.allStoreys = [eg, og];
  const steel = f.e(`IFCMATERIAL('S235')`);
  const concrete = f.e(`IFCMATERIAL('C30/37')`);
  const hea = f.e(`IFCISHAPEPROFILEDEF(.AREA.,'HEA200',${f.e(`IFCAXIS2PLACEMENT2D(${f.p2(0, 0)},$)`)},200.,190.,6.5,10.,18.)`);
  const map = f.e(`IFCREPRESENTATIONMAP(${f.ax()},${f.rep([f.extrude(hea, 2250)])})`);
  const cols = [];
  for (const [i, [x, y]] of [[5000, 600], [5000, 7400]].entries()) {
    const op = f.e(`IFCCARTESIANTRANSFORMATIONOPERATOR3D($,$,${f.p3(0, 0, 0)},$,$)`);
    const mi = f.e(`IFCMAPPEDITEM(${map},${op})`);
    cols.push(f.el('IFCCOLUMN', `str-C${i + 1}`, `S-C${i + 1} HEA200`, f.lp(eg.lp, f.ax(x, y, 0)), f.pds([f.rep([mi], 'MappedRepresentation')]), '$', eg));
  }
  f.relRev('IFCRELASSOCIATESMATERIAL', 'colmat', cols, steel);
  const by = f.el('IFCBEAM', 'str-B1', 'S-B1 300x500', f.lp(eg.lp, f.ax(5000, 600, 2500, f.Y, f.Z)), f.shape([f.extrude(f.rect(500, 300), 6800)]), '$', eg);
  const bx = f.el('IFCBEAM', 'str-B2', 'S-B2 300x500', f.lp(eg.lp, f.ax(200, 4000, 2500, f.X, f.Z)), f.shape([f.extrude(f.rect(500, 300), 9600)]), '$', eg);
  f.relRev('IFCRELASSOCIATESMATERIAL', 'beammat', [by, bx], concrete);
  f.pset('bps', 'Pset_BeamCommon', [['LoadBearing', 'IFCBOOLEAN(.T.)'], ['Span', 'IFCPOSITIVELENGTHMEASURE(6800.)']], [by]);
  const fts = [];
  for (const [i, [x, y]] of [[5000, 600], [5000, 7400]].entries()) {
    fts.push(f.el('IFCFOOTING', `str-F${i + 1}`, `S-F${i + 1} Pad footing`, f.lp(eg.lp, f.ax(x, y, 0)), f.shape([f.brepBox(-500, -500, -1000, 500, 500, -250)], 'Brep'), '$,.PAD_FOOTING.', eg));
  }
  f.relRev('IFCRELASSOCIATESMATERIAL', 'ftmat', fts, concrete);
  const plane = f.e(`IFCPLANE(${f.ax(0, 0, 1800, f.dir(0.3, 0, 1), null)})`);
  const half = f.e(`IFCHALFSPACESOLID(${plane},.F.)`);
  const clip = f.e(`IFCBOOLEANCLIPPINGRESULT(.DIFFERENCE.,${f.extrude(f.rect(100, 100), 2000)},${half})`);
  f.el('IFCMEMBER', 'str-M1', 'S-M1 Post (clipped)', f.lp(eg.lp, f.ax(8000, 6000, 0)), f.shape([clip], 'Clipping'), '$', eg);
  return f.finish('CoordinationView_V2.0');
}

function mep() {
  const f = new Ifc('IFC4', 'mep.ifc', 'm');
  f.head();
  const crs = f.e(`IFCPROJECTEDCRS('EPSG:2056','CH1903+ / LV95','CH1903+','LN02','Swiss Oblique Mercator',$,$)`);
  f.e(`IFCMAPCONVERSION(${f.ctx},${crs},2600010.,1200000.,400.,1.,0.,$)`);
  f.site('(47,22,0,0)', '(8,32,0,0)');
  const eg = f.storey('EG', 0);
  f.allStoreys = [eg];
  const X0 = -10;
  const duct = f.el('IFCDUCTSEGMENT', 'mep-D1', 'Supply duct 600x300', f.lp(eg.lp, f.ax(X0 - 1, 6, 2.4, f.X, f.Z)), f.shape([f.extrude(f.rect(0.3, 0.6), 12)]), '$,.RIGIDSEGMENT.', eg);
  f.pset('dps', 'Pset_DuctSegmentOccurrence', [['System', "IFCLABEL('Supply air')"], ['FlowRate', 'IFCVOLUMETRICFLOWRATEMEASURE(0.45)']], [duct]);
  const fitMap = f.e(`IFCREPRESENTATIONMAP(${f.ax()},${f.rep([f.extrude(f.rect(0.4, 0.7, 0.2, 0), 0.4)])})`);
  const op = f.e(`IFCCARTESIANTRANSFORMATIONOPERATOR3D($,$,${f.p3(0, 0, 0)},1.,$)`);
  f.el('IFCDUCTFITTING', 'mep-D2', 'Duct bend', f.lp(eg.lp, f.ax(X0 + 11, 6, 2.2)), f.pds([f.rep([f.e(`IFCMAPPEDITEM(${fitMap},${op})`)], 'MappedRepresentation')]), '$,.BEND.', eg);
  const pipe = f.el('IFCPIPESEGMENT', 'mep-P1', 'Heating pipe DN100', f.lp(eg.lp, f.ax(X0 + 3.5, -1, 1.0, f.Y, f.Z)), f.shape([f.extrude(f.e(`IFCCIRCLEHOLLOWPROFILEDEF(.AREA.,'DN100',${f.e(`IFCAXIS2PLACEMENT2D(${f.p2(0, 0)},$)`)},0.05,0.004)`), 10)]), '$,.RIGIDSEGMENT.', eg);
  f.pset('pps', 'Pset_PipeSegmentOccurrence', [['System', "IFCLABEL('Heating flow')"]], [pipe]);
  const ptype = f.e(`IFCPIPESEGMENTTYPE('${guid('mep-PT')}',${f.oh},'Riser DN100',$,$,$,$,$,$,.RIGIDSEGMENT.)`);
  const path = f.e(`IFCPOLYLINE((${f.p3(0, 0, -0.5)},${f.p3(0, 0, 3.2)}))`);
  const riser = f.el('IFCFLOWSEGMENT', 'mep-P2', 'Riser (generic flow segment)', f.lp(eg.lp, f.ax(X0 + 8, 2, 0)), f.shape([f.e(`IFCSWEPTDISKSOLID(${path},0.05,0.045,$,$)`)], 'AdvancedSweptSolid'), '$', eg);
  f.relRev('IFCRELDEFINESBYTYPE', 'ptrel', [riser], ptype);
  f.el('IFCCABLECARRIERSEGMENT', 'mep-E1', 'Cable tray 300x60', f.lp(eg.lp, f.ax(X0 + 1, 1.0, 2.1, f.X, f.Z)), f.shape([f.extrude(f.rect(0.06, 0.3), 8)]), '$,.CABLETRAYSEGMENT.', eg);
  const tpts = [[0, 0, 0], [0.4, 0, 0], [0.4, 0.4, 0], [0, 0.4, 0], [0.1, 0.1, 0.1], [0.3, 0.1, 0.1], [0.3, 0.3, 0.1], [0.1, 0.3, 0.1]];
  const faces = [[1, 4, 3, 2], [5, 6, 7, 8], [1, 2, 6, 5], [2, 3, 7, 6], [3, 4, 8, 7], [4, 1, 5, 8]].map((q) => f.e(`IFCINDEXEDPOLYGONALFACE((${q.join(',')}))`));
  f.el('IFCAIRTERMINAL', 'mep-A1', 'Supply diffuser', f.lp(eg.lp, f.ax(X0 + 1.8, 5.8, 2.15)), f.pds([f.rep([f.e(`IFCPOLYGONALFACESET(${f.pointList3(tpts)},.T.,(${faces.join(',')}),$)`)], 'Tessellation')]), '$,.DIFFUSER.', eg);
  const lpts = [[0, 0, 0], [0.6, 0, 0], [0.6, 0.6, 0], [0, 0.6, 0], [0, 0, 0.05], [0.6, 0, 0.05], [0.6, 0.6, 0.05], [0, 0.6, 0.05]];
  const tris = '((1,3,2),(1,4,3),(5,6,7),(5,7,8),(1,2,6),(1,6,5),(2,3,7),(2,7,6),(3,4,8),(3,8,7),(4,1,5),(4,5,8))';
  const light = f.el('IFCLIGHTFIXTURE', 'mep-L1', 'Ceiling luminaire', f.lp(eg.lp, f.ax(X0 + 3.7, 2.2, 2.65)), f.pds([f.rep([f.e(`IFCTRIANGULATEDFACESET(${f.pointList3(lpts)},$,.T.,${tris},$)`)], 'Tessellation')]), '$,.DIRECTIONSOURCE.', eg);
  f.pset('lps', 'Pset_LightFixtureTypeCommon', [['TotalWattage', 'IFCPOWERMEASURE(36.)'], ['NumberOfSources', 'IFCINTEGER(1)']], [light]);
  const rv = f.e(`IFCREVOLVEDAREASOLID(${f.rect(0.1, 0.1, 0.1, 0)},${f.ax()},${f.e(`IFCAXIS1PLACEMENT(${f.p3(0, 0, 0)},${f.Y})`)},6.28318)`);
  f.el('IFCVALVE', 'mep-V1', 'Valve (revolved solid)', f.lp(eg.lp, f.ax(X0 + 3.5, 1.5, 1.0)), f.shape([rv]), '$,.ISOLATING.', eg);
  return f.finish('ReferenceView_V1.2');
}

const out = { 'architecture.ifc': architecture(1), 'architecture-rev2.ifc': architecture(2), 'structure.ifc': structure(), 'mep.ifc': mep() };
for (const [n, s] of Object.entries(out)) writeFileSync(join(here, n), s);
console.log(Object.keys(out).join('\n'));

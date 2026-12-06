// Prüfung aller Umwandlungen im echten Browser (Dev-Server).
// Aufruf in der Browser-Konsole: (await import('/tests/selftest.ts')).run()
import { convert, mergePdf } from '/src/modules/convert/engine/index.ts';
import { dxfToDrawing } from '/src/modules/convert/engine/cad.ts';
import { targetsFor } from '/src/modules/convert/engine/formats.ts';
import { DEFAULT_OPTS, type Opts, type Out } from '/src/modules/convert/engine/types.ts';
import { PDFDocument } from 'pdf-lib';

type R = { fall: string; ok: boolean; info: string };
const res: R[] = [];
const ok = (fall: string, cond: boolean, info = '') => { res.push({ fall, ok: !!cond, info }); };

async function fx(name: string) {
  const r = await fetch(`/tests/fixtures/${name}`);
  return new File([await r.blob()], name);
}
const head = async (b: Blob, n = 16) => new Uint8Array(await b.slice(0, n).arrayBuffer());
const ascii = (u: Uint8Array) => String.fromCharCode(...u);

async function magicOk(o: Out): Promise<boolean> {
  const h = await head(o.blob, 64), s = ascii(h), ext = o.name.split('.').pop()!;
  switch (ext) {
    case 'png': return s.startsWith('\x89PNG');
    case 'jpg': return h[0] === 0xff && h[1] === 0xd8;
    case 'gif': return s.startsWith('GIF8');
    case 'webp': return s.startsWith('RIFF') && s.slice(8, 12) === 'WEBP';
    case 'bmp': return s.startsWith('BM');
    case 'ico': return h[0] === 0 && h[2] === 1;
    case 'tiff': return s.startsWith('II*') || s.startsWith('MM');
    case 'pdf': return s.startsWith('%PDF');
    case 'mp4': case 'mov': case 'm4a': return s.slice(4, 8) === 'ftyp';
    case 'webm': case 'mkv': return h[0] === 0x1a && h[1] === 0x45;
    case 'avi': return s.startsWith('RIFF') && s.slice(8, 11) === 'AVI';
    case 'wav': return s.startsWith('RIFF') && s.slice(8, 12) === 'WAVE';
    case 'mp3': return s.startsWith('ID3') || h[0] === 0xff;
    case 'aac': return h[0] === 0xff && (h[1] & 0xf0) === 0xf0;
    case 'ogg': case 'opus': return s.startsWith('OggS');
    case 'flac': return s.startsWith('fLaC');
    case 'xlsx': case 'ods': return s.startsWith('PK');
    case 'glb': return s.startsWith('glTF');
    case 'ply': return s.startsWith('ply');
    case 'stl': return o.blob.size >= 84 && (o.blob.size - 84) % 50 === 0;
    case 'obj': return /^#|^o |^v /m.test(await o.blob.text());
    case 'dxf': { const t = await o.blob.text(); return t.includes('SECTION') && t.trimEnd().endsWith('EOF'); }
    case 'svg': return (await o.blob.text()).includes('<svg');
    case 'json': try { JSON.parse(await o.blob.text()); return true; } catch { return false; }
    default: return o.blob.size > 0;
  }
}

async function conv(file: File, to: string, o: Partial<Opts> = {}) {
  const ac = new AbortController();
  return convert(file, to, { ...DEFAULT_OPTS, ...o }, { signal: ac.signal, jobId: 't' + Math.random(), progress: () => {} });
}

export const progress: string[] = [];
export async function run(opts: { media?: boolean } = {}) {
  res.length = 0;
  const files = ['skizze.png', 'foto.jpg', 'icon.png', 'scan.tif', 'logo.svg', 'zeichnung.dxf', 'plan.pdf', 'offerte.docx', 'notiz.md', 'seite.html',
    'kunden.csv', 'projekt.json', 'config.yaml', 'katalog.xml', 'liste.xlsx', 'teil.stl', 'wuerfel.obj', ...(opts.media ? ['ton.wav', 'clip.mp4'] : [])];
  const F: Record<string, File> = {};
  for (const n of files) F[n] = await fx(n);

  // 1) Jede Datei in jedes angebotene Zielformat
  for (const n of files) {
    for (const to of targetsFor(n.split('.').pop()!)) {
      if (n === 'foto.jpg' && (to === 'svg' || to === 'dxf')) continue; // Foto nachzeichnen: zu langsam für die Schnellprüfung
      const t0 = performance.now();
      progress.push(`${n} → ${to}`);
      try {
        const outs = await conv(F[n], to);
        const good = outs.length > 0 && (await Promise.all(outs.map(magicOk))).every(Boolean);
        ok(`${n} → ${to}`, good, `${outs.length} Datei(en), ${outs.reduce((a, o) => a + o.blob.size, 0)} B, ${Math.round(performance.now() - t0)} ms`);
      } catch (e: any) { ok(`${n} → ${to}`, false, String(e?.message || e)); }
    }
  }

  // 2) Inhalte prüfen
  const near = (a: number, b: number, tol = 0.01) => Math.abs(a - b) <= tol;
  try {
    const outs = await conv(F['plan.pdf'], 'dxf');
    ok('PDF→DXF: eine DXF pro Seite', outs.length === 2, outs.map((o) => o.name).join(', '));
    const d = await dxfToDrawing(await outs[0].blob.text());
    const k = 25.4 / 72;
    const line = d.polys.find((p) => p.pts.length === 2 && near(p.pts[0][1], 100 * k) && near(p.pts[1][1], 100 * k));
    ok('PDF→DXF: Linie 100/100→300/100 pt in mm', !!line && near(Math.abs(line.pts[1][0] - line.pts[0][0]), 200 * k), line ? JSON.stringify(line.pts.map((p) => p.map((v) => +v.toFixed(3)))) : 'nicht gefunden');
    ok('PDF→DXF: Linie rot (Farbe 1)', (await outs[0].blob.text()).includes('\r\n62\r\n1\r\n'));
    const rect = d.polys.find((p) => p.closed && p.pts.length === 4);
    ok('PDF→DXF: Rechteck geschlossen', !!rect, rect ? JSON.stringify(rect.pts.map((p) => p.map((v) => +v.toFixed(2)))) : '');
    const circ = d.polys.find((p) => p.pts.length > 8);
    const r = circ ? Math.max(...circ.pts.map((p) => Math.hypot(p[0] - 400 * k, p[1] - 400 * k))) : 0;
    ok('PDF→DXF: Kreis r = 50 pt', near(r, 50 * k, 0.05), `r = ${r.toFixed(3)} mm (soll ${(50 * k).toFixed(3)})`);
    const txt = d.texts.find((t) => t.s.includes('Grundriss'));
    ok('PDF→DXF: Text übernommen', !!txt && near(txt.h, 14 * k, 0.05), txt ? `"${txt.s}" h=${txt.h.toFixed(2)} bei ${txt.p.map((v) => v.toFixed(1))}` : '');
    const s100 = await conv(F['plan.pdf'], 'dxf', { cadScale: 100 });
    const d100 = await dxfToDrawing(await s100[0].blob.text());
    const l100 = d100.polys.find((p) => p.pts.length === 2 && near(p.pts[0][1], 100 * k * 100, 1));
    ok('PDF→DXF Massstab 1:100', !!l100 && near(Math.abs(l100.pts[1][0] - l100.pts[0][0]), 200 * k * 100, 0.5), l100 ? `Länge ${(l100.pts[1][0] - l100.pts[0][0]).toFixed(1)} mm` : '');
  } catch (e: any) { ok('PDF→DXF Inhalt', false, String(e?.message || e)); }

  try {
    const d = await dxfToDrawing(await F['zeichnung.dxf'].text());
    const door = d.polys.find((p) => p.layer === 'TUER' && p.pts.length === 2);
    ok('DXF lesen: Block gedreht eingefügt', !!door && near(door.pts[0][0], 1000) && near(door.pts[1][0], 1000) && near(door.pts[1][1], 900), door ? JSON.stringify(door.pts) : '');
    ok('DXF lesen: Bogen aus Block', d.arcs.length === 1 && near(d.arcs[0].a0, 90) && near(d.arcs[0].a1, 180), JSON.stringify(d.arcs.map((a) => [a.a0, a.a1])));
    const wall = d.polys.find((p) => p.layer === 'WAND');
    const maxY = wall ? Math.max(...wall.pts.map((p) => p[1])) : 0;
    ok('DXF lesen: Bulge-Bogen (Halbkreis nach oben)', !!wall && wall.closed && near(maxY, 6500, 2), `max y = ${maxY.toFixed(1)} (soll 6500)`);
    ok('DXF lesen: MTEXT Umbruch + Umlaut', d.texts.some((t) => t.s === 'Wohnen \nKüche'), JSON.stringify(d.texts.map((t) => t.s)));
    ok('DXF lesen: %%c → Ø', d.texts.some((t) => t.s.includes('Ø')));
    ok('DXF lesen: Layerfarbe rot', wall?.rgb === 0xff0000, String(wall?.rgb));
    const svg = await (await conv(F['zeichnung.dxf'], 'svg'))[0].blob.text();
    ok('DXF→SVG: Pfade und Text', svg.includes('<path') && svg.includes('Küche'));
  } catch (e: any) { ok('DXF lesen', false, String(e?.message || e)); }

  try {
    const out = await conv(F['logo.svg'], 'dxf');
    const txt = await out[0].blob.text();
    const d = await dxfToDrawing(txt);
    const c = d.circles[0];
    ok('SVG→DXF: Kreis bei (150|20) r=10 mm', !!c && near(c.c[0], 150, 0.05) && near(c.c[1], 20, 0.05) && near(c.r, 10, 0.05), c ? JSON.stringify(c) : 'kein Kreis');
    const rect = d.polys.find((p) => p.closed && p.pts.length === 4);
    ok('SVG→DXF: Rechteck 80×40 mm', !!rect && near(Math.max(...rect.pts.map((p) => p[0])) - Math.min(...rect.pts.map((p) => p[0])), 80, 0.05));
    const rot = d.polys.find((p) => p.pts.length === 2);
    ok('SVG→DXF: Transform (45° gedreht)', !!rot && near(Math.abs(rot.pts[1][0] - rot.pts[0][0]), 20 / Math.SQRT2, 0.05), rot ? JSON.stringify(rot.pts) : '');
    ok('SVG→DXF: Umlaut als \\U+00D6', txt.includes('\\U+00D6ffnung'));
  } catch (e: any) { ok('SVG→DXF', false, String(e?.message || e)); }

  try {
    const out = await conv(F['skizze.png'], 'dxf');
    const d = await dxfToDrawing(await out[0].blob.text());
    ok('Bild nachzeichnen → DXF', d.polys.length >= 2, `${d.polys.length} Linienzüge`);
  } catch (e: any) { ok('Bild nachzeichnen', false, String(e?.message || e)); }

  // Bilder
  try {
    const o = await conv(F['foto.jpg'], 'png', { maxW: 300 });
    const bmp = await createImageBitmap(o[0].blob);
    ok('Bild verkleinern 1200→300 px', bmp.width === 300 && bmp.height === 200, `${bmp.width}×${bmp.height}`);
    const ico = await conv(F['icon.png'], 'ico');
    const h = await head(ico[0].blob, 6);
    ok('ICO mit mehreren Grössen', h[4] >= 3, `${h[4]} Grössen`);
    const tif = await conv(F['scan.tif'], 'png');
    const tb = await createImageBitmap(tif[0].blob);
    ok('TIFF lesen', tb.width === 64, `${tb.width}×${tb.height}`);
  } catch (e: any) { ok('Bilder', false, String(e?.message || e)); }

  // Dokumente
  try {
    ok('PDF→Text', (await (await conv(F['plan.pdf'], 'txt'))[0].blob.text()).includes('Grundriss EG Wohnung'));
    ok('PDF→PNG: eine Datei pro Seite', (await conv(F['plan.pdf'], 'png')).length === 2);
    ok('DOCX→Text', (await (await conv(F['offerte.docx'], 'txt'))[0].blob.text()).includes('Offerte Elektro'));
    const dh = await (await conv(F['offerte.docx'], 'html'))[0].blob.text();
    ok('DOCX→HTML: Überschrift', dh.includes('<h1>Offerte Elektro</h1>'), dh.slice(dh.indexOf('<body>'), dh.indexOf('<body>') + 80));
    const mh = await (await conv(F['notiz.md'], 'html'))[0].blob.text();
    ok('MD→HTML: Liste + Tabelle', mh.includes('<li>Schrauben M6</li>') && mh.includes('<table>'));
    const md = await (await conv(F['seite.html'], 'md'))[0].blob.text();
    ok('HTML→MD: ohne Skript', md.includes('# Titel') && !md.includes('alert'), JSON.stringify(md.slice(0, 80)));
    const m = await mergePdf([F['plan.pdf'], F['skizze.png']], DEFAULT_OPTS, 'x.pdf');
    const pd = await PDFDocument.load(await m.blob.arrayBuffer());
    ok('PDF + Bild zusammenfügen', pd.getPageCount() === 3, `${pd.getPageCount()} Seiten`);
  } catch (e: any) { ok('Dokumente', false, String(e?.message || e)); }

  // Daten
  try {
    const j = JSON.parse(await (await conv(F['kunden.csv'], 'json'))[0].blob.text());
    ok('CSV (;) → JSON: Zahlen, Anführungszeichen, Umlaute', j.length === 3 && j[0].Betrag === 1234.5 && j[0].Name === 'Müller' && j[1].Ort === 'Bern; Altstadt' && j[2].Name === 'Meier "Hans"', JSON.stringify(j));
    const csv = await (await conv(F['projekt.json'], 'csv'))[0].blob.text();
    ok('JSON (verschachtelt) → CSV', csv.includes('leuchten.typ') && csv.includes('Küche') && csv.includes('22,04'), JSON.stringify(csv.slice(0, 120)));
    const xj = JSON.parse(await (await conv(F['liste.xlsx'], 'json'))[0].blob.text());
    ok('XLSX (2 Blätter) → JSON', xj['Räume']?.[0]?.Lux === 500 && xj.Leuchten?.[0]?.Typ === 'Panel', JSON.stringify(xj));
    const xc = await conv(F['liste.xlsx'], 'csv');
    ok('XLSX (2 Blätter) → 2 CSV', xc.length === 2, xc.map((o) => o.name).join(', '));
    const x2 = await conv(F['katalog.xml'], 'json');
    const xx = JSON.parse(await x2[0].blob.text());
    ok('XML → JSON mit Attributen', xx.katalog?.artikel?.[1]?.['@id'] === 2 || xx.katalog?.artikel?.[1]?.['@id'] === '2', JSON.stringify(xx));
    const y = await (await conv(F['config.yaml'], 'toml'))[0].blob.text();
    ok('YAML → TOML', y.includes('host = "nas.local"'), JSON.stringify(y.slice(0, 80)));
    const back = await conv(new File([await (await conv(F['projekt.json'], 'xlsx'))[0].blob.arrayBuffer()], 'p.xlsx'), 'json');
    const bj = JSON.parse(await back[0].blob.text());
    ok('JSON → XLSX → JSON (Rückweg)', bj[0]?.leuchten?.anzahl === 6 && bj[1]?.name === 'Küche', JSON.stringify(bj));
  } catch (e: any) { ok('Daten', false, String(e?.message || e)); }

  // 3D
  try {
    const s = await conv(F['wuerfel.obj'], 'stl');
    ok('OBJ (6 Vierecke) → STL 12 Dreiecke', s[0].blob.size === 84 + 50 * 12, `${s[0].blob.size} B`);
  } catch (e: any) { ok('3D', false, String(e?.message || e)); }

  const bad = res.filter((r) => !r.ok);
  return { total: res.length, ok: res.length - bad.length, failed: bad, all: res };
}

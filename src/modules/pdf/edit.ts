// PDF bearbeiten: Seiten (sortieren, drehen, löschen, einfügen), Anmerkungen, Formulare. Speichern mit pdf-lib.
import { PDFDocument, StandardFonts, degrees, rgb, PDFTextField, PDFCheckBox, PDFDropdown, PDFRadioGroup } from 'pdf-lib';
import { openPdf } from '../convert/engine/docs';

export type Tool = 'auswahl' | 'text' | 'stift' | 'markieren' | 'rechteck' | 'ellipse' | 'linie' | 'pfeil' | 'abdecken' | 'bild' | 'stempel' | 'notiz';
export type Font = 'helv' | 'times' | 'courier';
/** Koordinaten 0..1 auf der angezeigten (gedrehten) Seite, y von oben */
export interface Ann {
  id: string; tool: Tool; color: string; size: number;
  pts: [number, number][]; text?: string; img?: { url: string; w: number; h: number }; font?: Font; bold?: boolean;
}
export interface PageRef { key: string; doc: number; index: number; rot: number; native: number; w: number; h: number }
export interface Source { name: string; bytes: Uint8Array; pdf: Awaited<ReturnType<typeof openPdf>>; fields: FieldInfo[] }
export interface FieldInfo { name: string; type: 'text' | 'check' | 'select' | 'radio'; value: string | boolean; options?: string[] }

let n = 0;
export const uid = () => `a${Date.now().toString(36)}${(n++).toString(36)}`;

export async function imageToPdf(file: File): Promise<Uint8Array> {
  const pdf = await PDFDocument.create();
  const b = new Uint8Array(await file.arrayBuffer());
  const img = /png$/i.test(file.type) || /\.png$/i.test(file.name) ? await pdf.embedPng(b) : await pdf.embedJpg(b);
  // auf A4 einpassen
  const W = 595.28, H = 841.89, land = img.width > img.height;
  const pw = land ? H : W, ph = land ? W : H, k = Math.min((pw - 40) / img.width, (ph - 40) / img.height);
  const page = pdf.addPage([pw, ph]);
  page.drawImage(img, { x: (pw - img.width * k) / 2, y: (ph - img.height * k) / 2, width: img.width * k, height: img.height * k });
  return pdf.save();
}

export async function loadSource(name: string, bytes: Uint8Array): Promise<{ src: Source; pages: Omit<PageRef, 'doc'>[] }> {
  const pdf = await openPdf(new Blob([bytes as BlobPart]));
  const pages: Omit<PageRef, 'doc'>[] = [];
  for (let i = 0; i < pdf.numPages; i++) {
    const p = await pdf.getPage(i + 1);
    const vp = p.getViewport({ scale: 1, rotation: 0 });
    pages.push({ key: uid(), index: i, rot: 0, native: p.rotate || 0, w: vp.width, h: vp.height });
  }
  let fields: FieldInfo[] = [];
  try {
    const doc = await PDFDocument.load(bytes, { ignoreEncryption: true });
    fields = doc.getForm().getFields().map((f): FieldInfo | null => {
      const name = f.getName();
      if (f instanceof PDFTextField) return { name, type: 'text', value: f.getText() || '' };
      if (f instanceof PDFCheckBox) return { name, type: 'check', value: f.isChecked() };
      if (f instanceof PDFDropdown) return { name, type: 'select', value: f.getSelected()[0] || '', options: f.getOptions() };
      if (f instanceof PDFRadioGroup) return { name, type: 'radio', value: f.getSelected() || '', options: f.getOptions() };
      return null;
    }).filter(Boolean) as FieldInfo[];
  } catch { /* kein Formular */ }
  return { src: { name, bytes, pdf, fields }, pages };
}

const hex = (c: string) => { const v = parseInt(c.replace('#', ''), 16); return rgb(((v >> 16) & 255) / 255, ((v >> 8) & 255) / 255, (v & 255) / 255); };

export interface SaveOpts { pageNumbers?: boolean; watermark?: string }

/** Leere A4-Seite als eigene Quelle */
export async function blankPdf(): Promise<Uint8Array> { const d = await PDFDocument.create(); d.addPage([595.28, 841.89]); return d.save(); }

export async function save(sources: Source[], pages: PageRef[], anns: Record<string, Ann[]>, forms: Record<number, Record<string, string | boolean>>, opts: SaveOpts = {}): Promise<Uint8Array> {
  const out = await PDFDocument.create();
  const font = await out.embedFont(StandardFonts.Helvetica), bold = await out.embedFont(StandardFonts.HelveticaBold);
  const FONTS = {
    helv: [font, bold], times: [await out.embedFont(StandardFonts.TimesRoman), await out.embedFont(StandardFonts.TimesRomanBold)],
    courier: [await out.embedFont(StandardFonts.Courier), await out.embedFont(StandardFonts.CourierBold)],
  } as const;
  const docs = await Promise.all(sources.map(async (s, i) => {
    const d = await PDFDocument.load(s.bytes, { ignoreEncryption: true });
    const vals = forms[i];
    if (vals && Object.keys(vals).length) {
      const form = d.getForm();
      for (const [k, v] of Object.entries(vals)) {
        try {
          const f = form.getField(k);
          if (f instanceof PDFTextField) f.setText(String(v));
          else if (f instanceof PDFCheckBox) (v ? f.check() : f.uncheck());
          else if (f instanceof PDFDropdown && v) f.select(String(v));
          else if (f instanceof PDFRadioGroup && v) f.select(String(v));
        } catch { /* Feld fehlt */ }
      }
      form.updateFieldAppearances(font);
      form.flatten(); // Werte fest in die Seite, damit sie beim Kopieren erhalten bleiben
    }
    return d;
  }));
  const okc = new Map<string, boolean>();
  const clean = (s: string, f = font) => [...s].map((ch) => { const k = ch + f.name; if (!okc.has(k)) { try { f.encodeText(ch); okc.set(k, true); } catch { okc.set(k, false); } } return okc.get(k) ? ch : ch === '–' ? '-' : '?'; }).join('');

  for (const [pi, pr] of pages.entries()) {
    const [page] = await out.copyPages(docs[pr.doc], [pr.index]);
    const total = (((pr.native + pr.rot) % 360) + 360) % 360;
    page.setRotation(degrees(total));
    out.addPage(page);
    const list = anns[pr.key] || [];
    if (!list.length && !opts.pageNumbers && !opts.watermark) continue;
    // Abbildung angezeigte Seite (0..1) → PDF-Punkte, mit der Drehung von pdf.js
    const pdfPage = await sources[pr.doc].pdf.getPage(pr.index + 1);
    const vp = pdfPage.getViewport({ scale: 1, rotation: total });
    const P = (u: number, v: number) => { const [x, y] = vp.convertToPdfPoint(u * vp.width, v * vp.height); return { x, y }; };
    const angle = (() => { const a = P(0, 0), b = P(1, 0); return (Math.atan2(b.y - a.y, b.x - a.x) * 180) / Math.PI; })();
    for (const a of list) {
      const c = hex(a.color), w = Math.max(0.5, a.size);
      const pts = a.pts.map(([u, v]) => P(u, v));
      const box = () => { const [p1, p2] = a.pts; const u0 = Math.min(p1[0], p2[0]), u1 = Math.max(p1[0], p2[0]), v0 = Math.min(p1[1], p2[1]), v1 = Math.max(p1[1], p2[1]); return [P(u0, v0), P(u1, v0), P(u1, v1), P(u0, v1)]; };
      const poly = (q: { x: number; y: number }[], fill?: ReturnType<typeof rgb>, op = 1, stroke?: ReturnType<typeof rgb>) => {
        const d = 'M' + q.map((p) => `${p.x} ${-p.y}`).join('L') + 'Z';
        page.drawSvgPath(d, { x: 0, y: 0, color: fill, opacity: op, borderColor: stroke, borderWidth: stroke ? w : 0, borderOpacity: 1 });
      };
      switch (a.tool) {
        case 'stift': case 'linie': case 'pfeil': {
          for (let i = 1; i < pts.length; i++) page.drawLine({ start: pts[i - 1], end: pts[i], thickness: w, color: c, lineCap: 1 as any });
          if (a.tool === 'pfeil' && pts.length === 2) {
            const [s0, e0] = pts, ang = Math.atan2(e0.y - s0.y, e0.x - s0.x), L = 6 + w * 3;
            for (const da of [2.6, -2.6]) page.drawLine({ start: e0, end: { x: e0.x + L * Math.cos(ang + da), y: e0.y + L * Math.sin(ang + da) }, thickness: w, color: c });
          }
          break;
        }
        case 'rechteck': poly(box(), undefined, 1, c); break;
        case 'ellipse': {
          const [p1, p2] = a.pts; const cu = (p1[0] + p2[0]) / 2, cv = (p1[1] + p2[1]) / 2, ru = Math.abs(p2[0] - p1[0]) / 2, rv = Math.abs(p2[1] - p1[1]) / 2;
          poly(Array.from({ length: 64 }, (_, i) => P(cu + ru * Math.cos((i / 64) * Math.PI * 2), cv + rv * Math.sin((i / 64) * Math.PI * 2))), undefined, 1, c);
          break;
        }
        case 'notiz': {
          poly(box(), rgb(1, 0.95, 0.55), 1, rgb(0.85, 0.7, 0.1));
          const [p1, p2] = a.pts; const u0 = Math.min(p1[0], p2[0]) + 6 / vp.width, v0 = Math.min(p1[1], p2[1]) + 4 / vp.height;
          const size = a.size, f = FONTS.helv[0], o = P(u0, v0), rad = (angle * Math.PI) / 180;
          const maxW = Math.abs(p2[0] - p1[0]) * vp.width - 12;
          const lines = clean(a.text || '', f).split(/\n/).flatMap((l) => { const out2: string[] = []; let cur = ''; for (const w of l.split(' ')) { if (cur && f.widthOfTextAtSize(cur + ' ' + w, size) > maxW) { out2.push(cur); cur = w; } else cur = cur ? cur + ' ' + w : w; } out2.push(cur); return out2; });
          lines.forEach((l, i) => { const off = size * (1 + i * 1.25); page.drawText(l, { x: o.x + Math.sin(rad) * off, y: o.y - Math.cos(rad) * off, size, font: f, color: rgb(0.2, 0.18, 0.05), rotate: degrees(angle) }); });
          break;
        }
        case 'markieren': poly(box(), c, 0.35); break;
        case 'abdecken': poly(box(), rgb(1, 1, 1), 1); break;
        case 'text': case 'stempel': {
          const size = a.size * (a.tool === 'stempel' ? 1.4 : 1), f = a.tool === 'stempel' ? bold : FONTS[a.font || 'helv'][a.bold ? 1 : 0];
          const lines = clean(a.text || '', f).split('\n');
          const [p0] = pts;
          const rad = (angle * Math.PI) / 180;
          lines.forEach((l, i) => {
            const off = size * (0.85 + i * 1.25);
            page.drawText(l, { x: p0.x + Math.sin(rad) * off, y: p0.y - Math.cos(rad) * off, size, font: f, color: c, rotate: degrees(angle) });
          });
          if (a.tool === 'stempel') {
            const tw = Math.max(...lines.map((l) => f.widthOfTextAtSize(l, size))) + 10, th = lines.length * size * 1.25 + 8;
            const u0 = a.pts[0][0] - 5 / vp.width, v0 = a.pts[0][1] - 4 / vp.height, u1 = u0 + tw / vp.width, v1 = v0 + th / vp.height;
            poly([P(u0, v0), P(u1, v0), P(u1, v1), P(u0, v1)], undefined, 1, c);
          }
          break;
        }
        case 'bild': {
          if (!a.img) break;
          const bytes = Uint8Array.from(atob(a.img.url.split(',')[1]), (ch) => ch.charCodeAt(0));
          const im = a.img.url.startsWith('data:image/png') ? await out.embedPng(bytes) : await out.embedJpg(bytes);
          const [p1, p2] = a.pts;
          const u0 = Math.min(p1[0], p2[0]), v1 = Math.max(p1[1], p2[1]);
          const wpt = Math.abs(p2[0] - p1[0]) * vp.width, hpt = Math.abs(p2[1] - p1[1]) * vp.height;
          const o = P(u0, v1);
          page.drawImage(im, { x: o.x, y: o.y, width: wpt, height: hpt, rotate: degrees(angle) });
          break;
        }
      }
    }
    if (opts.watermark) {
      const s2 = Math.min(vp.width, vp.height) / Math.max(4, opts.watermark.length) * 1.3, wm = clean(opts.watermark, bold);
      const w = bold.widthOfTextAtSize(wm, s2), c0 = P(0.5, 0.5), ang = angle + 35, r2 = (ang * Math.PI) / 180;
      page.drawText(wm, { x: c0.x - (Math.cos(r2) * w) / 2 + (Math.sin(r2) * s2) / 3, y: c0.y - (Math.sin(r2) * w) / 2 - (Math.cos(r2) * s2) / 3, size: s2, font: bold, color: rgb(0.6, 0.6, 0.6), opacity: 0.18, rotate: degrees(ang) });
    }
    if (opts.pageNumbers) {
      const txt = `Seite ${pi + 1} von ${pages.length}`, sz = 9, w = font.widthOfTextAtSize(txt, sz), rad2 = (angle * Math.PI) / 180;
      const b0 = P(0.5, 1 - 18 / vp.height);
      page.drawText(txt, { x: b0.x - (Math.cos(rad2) * w) / 2, y: b0.y - (Math.sin(rad2) * w) / 2, size: sz, font, color: rgb(0.35, 0.35, 0.35), rotate: degrees(angle) });
    }
  }
  return out.save();
}

// Mängel- und Pendenzenliste als PDF (A4 hoch), mit Fotos und optional dem Plan mit Markierungen.
import { PDFDocument, StandardFonts, rgb, type PDFFont, type PDFPage } from 'pdf-lib';
import { getBlob, overdue, type Item, type Site } from './store';

const mm = 72 / 25.4;
const W = 210 * mm, H = 297 * mm, M = 15 * mm;
const grey = rgb(0.4, 0.4, 0.4), line = rgb(0.78, 0.78, 0.78), red = rgb(0.72, 0.09, 0.16);

const SUB: Record<string, string> = { '–': '-', '—': '-', '…': '...', '→': '->', '←': '<-', '≥': '>=', '≤': '<=', '≠': '!=', '×': 'x', ' ': ' ', ' ': ' ' };
const clean = (f: PDFFont, s: string) => [...(s || '')].map((ch) => { try { f.encodeText(ch); return ch; } catch { return SUB[ch] ?? '?'; } }).join('');
function wrap(f: PDFFont, text: string, size: number, maxW: number) {
  const out: string[] = [];
  for (const para of clean(f, text).split(/\r?\n/)) {
    let l = '';
    for (const w of para.split(/\s+/).filter(Boolean)) { const t = l ? l + ' ' + w : w; if (f.widthOfTextAtSize(t, size) <= maxW) l = t; else { if (l) out.push(l); l = w; } }
    out.push(l);
  }
  return out;
}
export const dateCH = (iso: string) => (iso ? iso.slice(0, 10).split('-').reverse().join('.') : '');

export interface ReportOpts { title: string; items: Item[]; photos: boolean; plan: boolean; filter: string; author: string }

export async function siteReport(s: Site, o: ReportOpts, progress?: (p: number) => void): Promise<Uint8Array> {
  const pdf = await PDFDocument.create();
  pdf.setTitle(`${o.title} ${s.name}`); pdf.setCreator('OpenSuite');
  const font = await pdf.embedFont(StandardFonts.Helvetica), bold = await pdf.embedFont(StandardFonts.HelveticaBold);
  const today = new Date().toLocaleDateString('de-CH', { day: '2-digit', month: '2-digit', year: 'numeric' });
  let page: PDFPage, y = 0;
  const pages: PDFPage[] = [];
  const head = () => {
    page = pdf.addPage([W, H]); pages.push(page);
    page.drawText(clean(bold, o.title), { x: M, y: H - M - 6 * mm, size: 15, font: bold });
    page.drawText(clean(font, s.name), { x: M, y: H - M - 11.5 * mm, size: 10, font, color: grey });
    page.drawText(today, { x: W - M - font.widthOfTextAtSize(today, 10), y: H - M - 6 * mm, size: 10, font, color: grey });
    page.drawLine({ start: { x: M, y: H - M - 14 * mm }, end: { x: W - M, y: H - M - 14 * mm }, thickness: 0.6, color: line });
    y = H - M - 20 * mm;
  };
  const need = (h: number) => { if (y - h < M + 10 * mm) head(); };
  head();
  // Kopfdaten
  const kv: [string, string][] = [['Baustelle', s.name], ['Adresse', s.address], ['Bauherr', s.client], ['Bauleitung', s.lead], ['Auswahl', o.filter]];
  for (const [k, v] of kv) if (v) { page!.drawText(k, { x: M, y, size: 9.5, font: bold }); page!.drawText(clean(font, v), { x: M + 28 * mm, y, size: 9.5, font }); y -= 5 * mm; }
  const open = o.items.filter((i) => i.status === 'offen' || i.status === 'in Arbeit').length;
  const late = o.items.filter((i) => overdue(i)).length;
  page!.drawText(clean(font, `${o.items.length} Einträge, davon ${open} offen${late ? `, ${late} überfällig` : ''}`), { x: M, y, size: 9.5, font, color: grey });
  y -= 9 * mm;

  // Plan mit Markierungen
  if (o.plan && s.plan) {
    const b = await getBlob(s.plan.id);
    if (b) {
      const img = await pdf.embedJpg(new Uint8Array(await b.arrayBuffer()));
      const maxW = W - 2 * M, maxH = y - M - 12 * mm;
      let k = Math.min(maxW / img.width, maxH / img.height);
      if (k * img.height < 70 * mm) { head(); k = Math.min(maxW / img.width, (y - M - 12 * mm) / img.height); }
      const pw = img.width * k, ph = img.height * k, px = M, py = y - ph;
      page!.drawImage(img, { x: px, y: py, width: pw, height: ph });
      page!.drawRectangle({ x: px, y: py, width: pw, height: ph, borderColor: line, borderWidth: 0.6 });
      for (const it of o.items) if (it.pin) {
        const cx = px + it.pin.x * pw, cy = py + (1 - it.pin.y) * ph, t = String(it.nr);
        page!.drawCircle({ x: cx, y: cy, size: 3.6 * mm / 2 + 1, color: it.type === 'mangel' ? red : rgb(0.12, 0.35, 0.65), borderColor: rgb(1, 1, 1), borderWidth: 0.8 });
        page!.drawText(t, { x: cx - bold.widthOfTextAtSize(t, 7) / 2, y: cy - 2.4, size: 7, font: bold, color: rgb(1, 1, 1) });
      }
      y = py - 8 * mm;
    }
  }

  // Einträge
  const colW = W - 2 * M;
  for (let n = 0; n < o.items.length; n++) {
    const it = o.items[n]; progress?.(n / o.items.length);
    const textLines = wrap(font, it.text, 9.5, colW);
    const photos = o.photos ? it.photos.slice(0, 3) : [];
    const photoH = photos.length ? 48 * mm : 0;
    need(14 * mm + textLines.length * 4.4 * mm + 6 * mm + photoH);
    page!.drawLine({ start: { x: M, y: y + 3.5 * mm }, end: { x: W - M, y: y + 3.5 * mm }, thickness: 0.4, color: line });
    const late = overdue(it);
    const headL = `Nr. ${it.nr}  ${it.type === 'mangel' ? 'Mangel' : 'Pendenz'}  ·  ${it.status}  ·  Priorität ${it.prio}`;
    page!.drawText(clean(bold, headL), { x: M, y, size: 9, font: bold, color: it.type === 'mangel' ? red : rgb(0.12, 0.35, 0.65) });
    const due = it.due ? `Termin ${dateCH(it.due)}${late ? ' (überfällig)' : ''}` : '';
    if (due) page!.drawText(clean(font, due), { x: W - M - font.widthOfTextAtSize(clean(font, due), 9), y, size: 9, font, color: late ? red : grey });
    y -= 5.5 * mm;
    page!.drawText(clean(bold, it.title || '(ohne Titel)'), { x: M, y, size: 11, font: bold });
    y -= 5 * mm;
    const meta = [it.place && `Ort: ${it.place}`, it.firm && `Firma: ${it.firm}`].filter(Boolean).join('   ');
    if (meta) { page!.drawText(clean(font, meta), { x: M, y, size: 9, font, color: grey }); y -= 5 * mm; }
    for (const l of textLines) { if (y < M + 12 * mm) head(); page!.drawText(l, { x: M, y, size: 9.5, font }); y -= 4.4 * mm; }
    if (photos.length) {
      const gap = 4 * mm, cw = (colW - 2 * gap) / 3;
      let x = M, top = y - 1 * mm;
      for (const id of photos) {
        const b = await getBlob(id); if (!b) continue;
        const img = await pdf.embedJpg(new Uint8Array(await b.arrayBuffer()));
        const k = Math.min(cw / img.width, (photoH - 4 * mm) / img.height);
        page!.drawImage(img, { x, y: top - img.height * k, width: img.width * k, height: img.height * k });
        x += cw + gap;
      }
      y = top - photoH;
    }
    y -= 6 * mm;
  }
  if (!o.items.length) page!.drawText('Keine Einträge in dieser Auswahl.', { x: M, y, size: 10, font, color: grey });
  // Fusszeile mit Seitenzahlen
  pages.forEach((p, i) => {
    p.drawLine({ start: { x: M, y: M + 5 * mm }, end: { x: W - M, y: M + 5 * mm }, thickness: 0.6, color: line });
    if (o.author) p.drawText(clean(font, o.author), { x: M, y: M, size: 8.5, font, color: grey });
    const t = `Seite ${i + 1} von ${pages.length}`;
    p.drawText(t, { x: W - M - font.widthOfTextAtSize(t, 8.5), y: M, size: 8.5, font, color: grey });
  });
  progress?.(1);
  return pdf.save();
}

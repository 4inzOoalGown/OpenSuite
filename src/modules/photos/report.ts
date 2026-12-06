// Fotobericht: Fotos mit Nummer, Aufnahmedatum und Bemerkung als PDF (A4 hoch).
import { PDFDocument, StandardFonts, rgb, type PDFFont } from 'pdf-lib';

export interface ReportPhoto { nr: string; date: string; note: string; load: () => Promise<CanvasImageSource & { width: number; height: number }> }
export interface ReportOpts { title: string; projekt: string; author: string; perPage: 1 | 2 | 4 | 6; date: string }

const mm = 72 / 25.4;
const W = 210 * mm, H = 297 * mm, M = 14 * mm;
const GRID: Record<number, [number, number]> = { 1: [1, 1], 2: [1, 2], 4: [2, 2], 6: [2, 3] };

function clean(font: PDFFont, s: string) {
  return [...s].map((ch) => { try { font.encodeText(ch); return ch; } catch { return ch === '–' || ch === '—' ? '-' : '?'; } }).join('');
}
function wrap(font: PDFFont, text: string, size: number, maxW: number, maxLines: number) {
  const lines: string[] = [];
  for (const para of text.split(/\r?\n/)) {
    let line = '';
    for (const word of para.split(/\s+/).filter(Boolean)) {
      const t = line ? line + ' ' + word : word;
      if (font.widthOfTextAtSize(t, size) <= maxW) line = t;
      else { if (line) lines.push(line); line = word; }
    }
    lines.push(line);
  }
  if (lines.length > maxLines) { lines.length = maxLines; lines[maxLines - 1] = lines[maxLines - 1].replace(/\s*\S*$/, '') + ' …'; }
  return lines.filter((l, i) => l || i === 0);
}
const fmt = (iso: string) => { const d = new Date(iso); return isNaN(+d) ? iso : d.toLocaleDateString('de-CH', { day: '2-digit', month: '2-digit', year: 'numeric' }) + ' ' + d.toLocaleTimeString('de-CH', { hour: '2-digit', minute: '2-digit' }); };

export async function photoReport(photos: ReportPhoto[], o: ReportOpts, progress: (i: number) => void): Promise<Uint8Array> {
  const pdf = await PDFDocument.create();
  pdf.setTitle(`${o.title} ${o.projekt}`.trim()); pdf.setCreator('OpenSuite');
  const font = await pdf.embedFont(StandardFonts.Helvetica), bold = await pdf.embedFont(StandardFonts.HelveticaBold);
  const [cols, rows] = GRID[o.perPage];
  const pages = Math.max(1, Math.ceil(photos.length / o.perPage));
  const top = H - M - 16 * mm, bottom = M + 8 * mm; // Kopf- und Fusszeile
  const gap = 6 * mm, capH = (o.perPage >= 4 ? 13 : 15) * mm;
  const cw = (W - 2 * M - (cols - 1) * gap) / cols, ch = (top - bottom - (rows - 1) * gap) / rows;
  const longSide = o.perPage <= 2 ? 1800 : 1200;
  const grey = rgb(0.4, 0.4, 0.4), line = rgb(0.75, 0.75, 0.75);
  for (let pi = 0; pi < pages; pi++) {
    const page = pdf.addPage([W, H]);
    // Kopf
    page.drawText(clean(bold, o.title || 'Fotobericht'), { x: M, y: H - M - 6 * mm, size: 15, font: bold });
    if (o.projekt) page.drawText(clean(font, o.projekt), { x: M, y: H - M - 11.5 * mm, size: 10, font, color: grey });
    const right = clean(font, o.date);
    page.drawText(right, { x: W - M - font.widthOfTextAtSize(right, 10), y: H - M - 6 * mm, size: 10, font, color: grey });
    page.drawLine({ start: { x: M, y: H - M - 14 * mm }, end: { x: W - M, y: H - M - 14 * mm }, thickness: 0.6, color: line });
    // Fuss
    page.drawLine({ start: { x: M, y: M + 5 * mm }, end: { x: W - M, y: M + 5 * mm }, thickness: 0.6, color: line });
    if (o.author) page.drawText(clean(font, o.author), { x: M, y: M, size: 8.5, font, color: grey });
    const pg = `Seite ${pi + 1} von ${pages}`;
    page.drawText(pg, { x: W - M - font.widthOfTextAtSize(pg, 8.5), y: M, size: 8.5, font, color: grey });
    // Fotos
    for (let k = 0; k < o.perPage; k++) {
      const idx = pi * o.perPage + k; if (idx >= photos.length) break;
      const p = photos[idx]; progress(idx);
      const cx = M + (k % cols) * (cw + gap), cy = top - Math.floor(k / cols) * (ch + gap); // oben links der Zelle
      const boxH = ch - capH;
      const src = await p.load();
      const s = Math.min(1, longSide / Math.max(src.width, src.height));
      const c = document.createElement('canvas'); c.width = Math.round(src.width * s); c.height = Math.round(src.height * s);
      c.getContext('2d')!.drawImage(src, 0, 0, c.width, c.height);
      if ('close' in src && typeof (src as any).close === 'function') (src as any).close();
      const jpg = await pdf.embedJpg(new Uint8Array(await (await new Promise<Blob>((r) => c.toBlob((b) => r(b!), 'image/jpeg', 0.82))).arrayBuffer()));
      const k2 = Math.min(cw / jpg.width, boxH / jpg.height), iw = jpg.width * k2, ih = jpg.height * k2;
      page.drawImage(jpg, { x: cx + (cw - iw) / 2, y: cy - ih, width: iw, height: ih });
      page.drawRectangle({ x: cx + (cw - iw) / 2, y: cy - ih, width: iw, height: ih, borderColor: line, borderWidth: 0.4 });
      // Beschriftung direkt unter dem Bild
      let ty = cy - ih - 4.2 * mm;
      page.drawText(clean(bold, `Nr. ${p.nr}`), { x: cx, y: ty, size: 9.5, font: bold });
      page.drawText(clean(font, fmt(p.date)), { x: cx + bold.widthOfTextAtSize(`Nr. ${p.nr}`, 9.5) + 3 * mm, y: ty, size: 9, font, color: grey });
      for (const l of wrap(font, clean(font, p.note.trim()), 9, cw, o.perPage >= 4 ? 2 : 3)) { if (!l) continue; ty -= 4.1 * mm; page.drawText(l, { x: cx, y: ty, size: 9, font }); }
    }
  }
  return pdf.save();
}

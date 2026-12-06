// Dokumente: PDF, Word (DOCX), Markdown, HTML, Text.
import * as pdfjs from 'pdfjs-dist';
import pdfWorker from 'pdfjs-dist/build/pdf.worker.min.mjs?url';
import { PDFDocument, StandardFonts, rgb, type PDFFont } from 'pdf-lib';
import { desktop } from '../../../suite/platform';
import { canvasToPdfBytes, decodeImage, encodeImage } from './image';
import { type Ctx, type Opts, type Out, UserError, base, blob, bytes, extOf } from './types';

pdfjs.GlobalWorkerOptions.workerSrc = pdfWorker;

export async function openPdf(file: Blob) {
  try {
    return await pdfjs.getDocument({ data: await bytes(file) }).promise;
  } catch (e: any) {
    if (e?.name === 'PasswordException') throw new UserError('Die PDF ist mit einem Passwort geschützt.');
    throw new UserError('PDF konnte nicht gelesen werden.');
  }
}
export type PdfDoc = Awaited<ReturnType<typeof openPdf>>;

const pad = (i: number, n: number) => String(i).padStart(String(n).length, '0');

async function pdfToImages(file: File, to: 'png' | 'jpg', o: Opts, ctx: Ctx): Promise<Out[]> {
  const doc = await openPdf(file);
  const out: Out[] = [];
  for (let i = 1; i <= doc.numPages; i++) {
    if (ctx.signal.aborted) throw new UserError('Abgebrochen.');
    const page = await doc.getPage(i);
    const vp = page.getViewport({ scale: o.pdfDpi / 72 });
    const c = document.createElement('canvas');
    c.width = Math.ceil(vp.width); c.height = Math.ceil(vp.height);
    const g = c.getContext('2d')!;
    g.fillStyle = '#fff'; g.fillRect(0, 0, c.width, c.height);
    await page.render({ canvas: c, canvasContext: g, viewport: vp }).promise;
    const name = doc.numPages > 1 ? `${base(file.name)}-S${pad(i, doc.numPages)}.${to}` : `${base(file.name)}.${to}`;
    out.push({ name, blob: await encodeImage(c, to, { ...o, maxW: 0, maxH: 0 }) });
    page.cleanup();
    ctx.progress(i / doc.numPages);
  }
  await doc.loadingTask.destroy();
  return out;
}

/** Text einer PDF, Zeilen anhand der Y-Position zusammengesetzt */
export async function pdfText(doc: PdfDoc): Promise<string> {
  const pages: string[] = [];
  for (let i = 1; i <= doc.numPages; i++) {
    const page = await doc.getPage(i);
    const tc = await page.getTextContent();
    const lines: { y: number; parts: { x: number; s: string }[] }[] = [];
    for (const it of tc.items as any[]) {
      if (typeof it.str !== 'string' || !it.str) continue;
      const y = it.transform[5], x = it.transform[4], h = Math.abs(it.transform[3]) || 10;
      let l = lines.find((L) => Math.abs(L.y - y) < h * 0.5);
      if (!l) lines.push((l = { y, parts: [] }));
      l.parts.push({ x, s: it.str });
    }
    lines.sort((a, b) => b.y - a.y);
    pages.push(lines.map((l) => l.parts.sort((a, b) => a.x - b.x).map((p) => p.s).join(' ').replace(/\s+/g, ' ').trim()).join('\n'));
  }
  return pages.join('\n\n\f');
}

export async function mergeToPdf(files: File[], o: Opts, name: string): Promise<Out> {
  const out = await PDFDocument.create();
  for (const f of files) {
    const ext = extOf(f.name);
    if (ext === 'pdf') {
      let src: PDFDocument;
      try { src = await PDFDocument.load(await bytes(f), { ignoreEncryption: false }); }
      catch { throw new UserError(`${f.name}: PDF ist geschützt oder beschädigt.`); }
      const pages = await out.copyPages(src, src.getPageIndices());
      pages.forEach((p) => out.addPage(p));
    } else {
      const c = await decodeImage(f, f.name, o);
      const one = await PDFDocument.load(await canvasToPdfBytes([c], true, o.quality));
      const [p] = await out.copyPages(one, [0]);
      out.addPage(p);
    }
  }
  return { name, blob: blob(await out.save(), 'application/pdf') };
}

// ---------- HTML / Markdown / DOCX ----------
const CSS = `body{font:11pt/1.5 "Segoe UI",Arial,sans-serif;color:#15171a;max-width:800px;margin:2em auto;padding:0 1.2em}
h1,h2,h3{line-height:1.25}table{border-collapse:collapse}td,th{border:1px solid #ccc;padding:4px 8px}
pre,code{font-family:Consolas,monospace;background:#f4f4f2}pre{padding:10px;overflow:auto}img{max-width:100%}
@page{margin:18mm}`;
export const htmlDoc = (title: string, body: string) =>
  `<!doctype html>\n<html lang="de"><head><meta charset="utf-8"><title>${title.replace(/</g, '&lt;')}</title><style>${CSS}</style></head><body>\n${body}\n</body></html>\n`;

async function toHtmlBody(file: File): Promise<string> {
  const ext = extOf(file.name);
  if (ext === 'docx') {
    const mammoth = await import('mammoth');
    const r = await mammoth.convertToHtml({ arrayBuffer: await file.arrayBuffer() });
    return r.value;
  }
  if (ext === 'md' || ext === 'markdown') {
    const { marked } = await import('marked');
    return marked.parse(await file.text(), { async: false }) as string;
  }
  if (ext === 'html' || ext === 'htm') {
    const d = new DOMParser().parseFromString(await file.text(), 'text/html');
    d.querySelectorAll('script,style,noscript,iframe').forEach((n) => n.remove());
    return d.body.innerHTML;
  }
  // txt
  const esc = (await file.text()).replace(/&/g, '&amp;').replace(/</g, '&lt;');
  return esc.split(/\n{2,}/).map((p) => `<p>${p.replace(/\n/g, '<br>')}</p>`).join('\n');
}

function htmlToText(html: string): string {
  const d = new DOMParser().parseFromString(html, 'text/html');
  d.querySelectorAll('br').forEach((b) => b.replaceWith('\n'));
  d.querySelectorAll('p,div,h1,h2,h3,h4,h5,h6,li,tr,pre,blockquote').forEach((b) => b.append('\n'));
  d.querySelectorAll('td,th').forEach((b) => b.append('\t'));
  return (d.body.textContent || '').replace(/[ \t]+\n/g, '\n').replace(/\n{3,}/g, '\n\n').trim() + '\n';
}

async function htmlToMd(html: string): Promise<string> {
  const { default: Turndown } = await import('turndown');
  const td = new Turndown({ headingStyle: 'atx', codeBlockStyle: 'fenced', bulletListMarker: '-' });
  return td.turndown(html) + '\n';
}

/** Einfaches PDF-Layout mit pdf-lib (Browser). Desktop nutzt den Chromium-Druck für exaktes Layout. */
async function simplePdf(html: string): Promise<Uint8Array> {
  const pdf = await PDFDocument.create();
  const fonts = {
    r: await pdf.embedFont(StandardFonts.Helvetica), b: await pdf.embedFont(StandardFonts.HelveticaBold),
    m: await pdf.embedFont(StandardFonts.Courier),
  };
  const W = 595.28, H = 841.89, M = 56, maxW = W - 2 * M;
  let page = pdf.addPage([W, H]), y = H - M;
  const ok = new Map<string, boolean>();
  const clean = (s: string, f: PDFFont) => [...s].map((ch) => {
    const k = ch + (f === fonts.m ? 'm' : 'r');
    if (!ok.has(k)) { try { f.encodeText(ch); ok.set(k, true); } catch { ok.set(k, false); } }
    return ok.get(k) ? ch : ch === '\t' ? '    ' : /[‘’]/.test(ch) ? "'" : /[“”„]/.test(ch) ? '"' : /[–—]/.test(ch) ? '-' : '?';
  }).join('');
  const line = (text: string, size: number, f: PDFFont, indent = 0, gap = 0.35) => {
    const words = clean(text, f).split(/(\s+)/);
    let cur = '';
    const flush = () => {
      if (y - size < M) { page = pdf.addPage([W, H]); y = H - M; }
      y -= size * 1.25;
      page.drawText(cur.trimEnd(), { x: M + indent, y, size, font: f, color: rgb(0.08, 0.09, 0.1) });
      cur = '';
    };
    for (const w of words) {
      if (cur && f.widthOfTextAtSize((cur + w).trimEnd(), size) > maxW - indent) { flush(); if (/^\s+$/.test(w)) continue; }
      cur += w;
    }
    if (cur.trim() || !text) flush();
    y -= size * gap;
  };
  const d = new DOMParser().parseFromString(html, 'text/html');
  const walk = (el: Element, depth = 0) => {
    for (const n of Array.from(el.children)) {
      const t = n.tagName.toLowerCase();
      const txt = (n.textContent || '').replace(/\s+/g, ' ').trim();
      if (/^h[1-6]$/.test(t)) { y -= 6; line(txt, [20, 16, 13.5, 12, 11, 11][+t[1] - 1], fonts.b, 0, 0.4); }
      else if (t === 'p' || t === 'blockquote') { if (txt) line(txt, 10.5, fonts.r, t === 'blockquote' ? 18 : 0, 0.6); }
      else if (t === 'ul' || t === 'ol') {
        Array.from(n.children).forEach((li, i) => {
          const own = Array.from(li.childNodes).filter((c) => !(c instanceof Element && /^(ul|ol)$/i.test(c.tagName))).map((c) => c.textContent).join(' ').replace(/\s+/g, ' ').trim();
          line(`${t === 'ol' ? `${i + 1}.` : '•'} ${own}`, 10.5, fonts.r, 14 + depth * 14, 0.2);
          Array.from(li.children).filter((c) => /^(ul|ol)$/i.test(c.tagName)).forEach((sub) => walk({ children: [sub] } as any, depth + 1));
        });
        y -= 5;
      } else if (t === 'pre') { (n.textContent || '').split('\n').forEach((l) => line(l, 9, fonts.m, 8, 0.05)); y -= 6; }
      else if (t === 'table') {
        n.querySelectorAll('tr').forEach((tr) => line(Array.from(tr.children).map((c) => (c.textContent || '').trim()).join('   |   '), 9.5, tr.querySelector('th') ? fonts.b : fonts.r, 0, 0.15));
        y -= 6;
      } else if (t === 'hr') { y -= 8; page.drawLine({ start: { x: M, y }, end: { x: W - M, y }, thickness: 0.5, color: rgb(0.7, 0.7, 0.7) }); y -= 8; }
      else if (n.children.length) walk(n, depth);
      else if (txt) line(txt, 10.5, fonts.r, 0, 0.6);
    }
  };
  walk(d.body);
  return pdf.save();
}

async function htmlToPdf(title: string, body: string): Promise<Uint8Array> {
  if (desktop) return desktop.htmlToPdf(htmlDoc(title, body));
  return simplePdf(body);
}

export async function convertDoc(file: File, to: string, o: Opts, ctx: Ctx): Promise<Out[]> {
  const ext = extOf(file.name), b = base(file.name);
  if (ext === 'pdf') {
    if (to === 'png' || to === 'jpg') return pdfToImages(file, to, o, ctx);
    if (to === 'txt') { const d = await openPdf(file); const t = await pdfText(d); await d.loadingTask.destroy(); return [{ name: `${b}.txt`, blob: blob(t, 'text/plain;charset=utf-8') }]; }
    if (to === 'pdf') return [await mergeToPdf([file], o, `${b}-neu.pdf`)];
    throw new UserError(`PDF nach ${to.toUpperCase()} wird nicht unterstützt.`);
  }
  if (ext === 'docx' && to === 'txt') {
    const mammoth = await import('mammoth');
    const r = await mammoth.extractRawText({ arrayBuffer: await file.arrayBuffer() });
    return [{ name: `${b}.txt`, blob: blob(r.value, 'text/plain;charset=utf-8') }];
  }
  if ((ext === 'txt') && to === 'md') return [{ name: `${b}.md`, blob: blob(await file.text(), 'text/markdown;charset=utf-8') }];
  const body = await toHtmlBody(file);
  ctx.progress(0.5);
  switch (to) {
    case 'html': return [{ name: `${b}.html`, blob: blob(htmlDoc(b, body), 'text/html;charset=utf-8') }];
    case 'md': return [{ name: `${b}.md`, blob: blob(await htmlToMd(body), 'text/markdown;charset=utf-8') }];
    case 'txt': return [{ name: `${b}.txt`, blob: blob(htmlToText(body), 'text/plain;charset=utf-8') }];
    case 'pdf': return [{ name: `${b}.pdf`, blob: blob(await htmlToPdf(b, body), 'application/pdf') }];
  }
  throw new UserError(`${ext.toUpperCase()} nach ${to.toUpperCase()} wird nicht unterstützt.`);
}

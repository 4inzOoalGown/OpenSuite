import { useEffect, useRef, useState } from 'react';
import type { Found } from './engine/types';
import type { RecoverClient } from './engine/client';

const IMG: Record<string, string> = { jpg: 'image/jpeg', jpeg: 'image/jpeg', png: 'image/png', gif: 'image/gif', bmp: 'image/bmp', webp: 'image/webp' };
const VID: Record<string, string> = { mp4: 'video/mp4', m4v: 'video/mp4', webm: 'video/webm', mov: 'video/mp4', mp3: 'audio/mpeg', m4a: 'audio/mp4', wav: 'audio/wav', ogg: 'audio/ogg' };
const TXT = new Set(['txt', 'md', 'csv', 'json', 'xml', 'html', 'htm', 'log', 'ini', 'cfg', 'yaml', 'yml', 'svg', 'rtf', 'tex', 'js', 'ts', 'css', 'py', 'bat', 'ps1', 'sh', 'dxf', 'obj']);
const LIMIT = 48 << 20;

function hex(b: Uint8Array) {
  const out: string[] = [];
  for (let o = 0; o < b.length; o += 16) {
    const row = b.subarray(o, o + 16);
    out.push(`${o.toString(16).padStart(6, '0')}  ${Array.from(row, (x) => x.toString(16).padStart(2, '0')).join(' ').padEnd(47)}  ${Array.from(row, (x) => (x >= 32 && x < 127 ? String.fromCharCode(x) : '.')).join('')}`);
  }
  return out.join('\n');
}

async function pdfPage(data: Uint8Array, canvas: HTMLCanvasElement) {
  const pdfjs = await import('pdfjs-dist');
  const worker = (await import('pdfjs-dist/build/pdf.worker.min.mjs?url')).default;
  pdfjs.GlobalWorkerOptions.workerSrc = worker;
  const doc = await pdfjs.getDocument({ data }).promise;
  const page = await doc.getPage(1);
  const vp = page.getViewport({ scale: 1 });
  const scale = Math.min(2, 520 / vp.width);
  const v = page.getViewport({ scale });
  canvas.width = v.width; canvas.height = v.height;
  await page.render({ canvas, canvasContext: canvas.getContext('2d')!, viewport: v }).promise;
  await doc.cleanup();
}

export function Preview({ f, client }: { f: Found; client: RecoverClient }) {
  const [url, setUrl] = useState('');
  const [text, setText] = useState('');
  const [dump, setDump] = useState('');
  const [err, setErr] = useState('');
  const canvas = useRef<HTMLCanvasElement>(null);
  const kind = IMG[f.ext] ? 'img' : VID[f.ext] ? 'media' : f.ext === 'pdf' ? 'pdf' : TXT.has(f.ext) ? 'text' : 'hex';

  useEffect(() => {
    let gone = false, u = '';
    setUrl(''); setText(''); setDump(''); setErr('');
    (async () => {
      try {
        const head = await client.read(f.id, 0, Math.min(f.size, 512));
        if (gone) return;
        setDump(hex(head));
        if (kind === 'hex' || !f.size) return;
        if (kind === 'text') { const b = await client.read(f.id, 0, Math.min(f.size, 64 << 10)); if (!gone) setText(new TextDecoder().decode(b)); return; }
        if (f.size > LIMIT) { setErr('Für die Vorschau zu gross.'); return; }
        const b = await client.read(f.id, 0, f.size);
        if (gone) return;
        if (kind === 'pdf') { if (canvas.current) await pdfPage(b, canvas.current); return; }
        u = URL.createObjectURL(new Blob([b as BlobPart], { type: IMG[f.ext] || VID[f.ext] }));
        setUrl(u);
      } catch (e) { if (!gone) setErr(`Keine Vorschau: ${(e as Error).message}`); }
    })();
    return () => { gone = true; if (u) URL.revokeObjectURL(u); };
  }, [f.id, f.size, kind, client]);

  return (
    <div className="rc-prev">
      {kind === 'img' && url && <img src={url} alt="" onError={() => setErr('Bild lässt sich nicht anzeigen (beschädigt oder unvollständig).')} />}
      {kind === 'media' && url && (f.group === 'Audio' ? <audio src={url} controls /> : <video src={url} controls />)}
      {kind === 'pdf' && <canvas ref={canvas} />}
      {kind === 'text' && text && <pre className="rc-text">{text}</pre>}
      {err && <p className="hint warn" style={{ margin: 0 }}>{err}</p>}
      {dump && <details open={kind === 'hex'}><summary>Erste Bytes</summary><pre className="rc-hex">{dump}</pre></details>}
    </div>
  );
}

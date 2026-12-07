// Baustellen-Manager: Daten und Fotos.
// Texte stehen in den Einstellungen, Fotos und Pläne als Blobs in der IndexedDB
// (Desktop-App: im Daten-Ordner, also auf dem Stick).

export type ItemType = 'mangel' | 'pendenz';
export type Status = 'offen' | 'in Arbeit' | 'erledigt' | 'abgenommen';
export type Prio = 'hoch' | 'mittel' | 'tief';
export interface Item {
  id: string; nr: number; type: ItemType; title: string; text: string;
  place: string; firm: string; due: string; prio: Prio; status: Status;
  photos: string[]; pin?: { x: number; y: number }; created: string; done?: string;
}
export interface Site {
  id: string; name: string; address: string; client: string; lead: string; created: string;
  plan?: { id: string; w: number; h: number; name: string };
  items: Item[]; nextNr: number;
}

export const STATUS: Status[] = ['offen', 'in Arbeit', 'erledigt', 'abgenommen'];
export const PRIOS: Prio[] = ['hoch', 'mittel', 'tief'];
export const isOpen = (i: Item) => i.status === 'offen' || i.status === 'in Arbeit';
export const overdue = (i: Item, today = new Date().toISOString().slice(0, 10)) => isOpen(i) && !!i.due && i.due < today;

let n = 0;
export const uid = (p = 's') => p + Date.now().toString(36) + (n++).toString(36) + Math.random().toString(36).slice(2, 5);
export const newSite = (name = 'Neue Baustelle'): Site => ({ id: uid('b'), name, address: '', client: '', lead: '', created: new Date().toISOString(), items: [], nextNr: 1 });
export function newItem(s: Site, type: ItemType): Item {
  return { id: uid('i'), nr: s.nextNr, type, title: '', text: '', place: '', firm: '', due: '', prio: 'mittel', status: 'offen', photos: [], created: new Date().toISOString() };
}

// ---------- IndexedDB ----------
let dbp: Promise<IDBDatabase> | null = null;
function db() {
  return (dbp ??= new Promise((ok, no) => {
    const r = indexedDB.open('opensuite-site', 1);
    r.onupgradeneeded = () => r.result.createObjectStore('blobs');
    r.onsuccess = () => ok(r.result);
    r.onerror = () => no(r.error);
  }));
}
const tx = async <T,>(mode: IDBTransactionMode, f: (s: IDBObjectStore) => IDBRequest<T>): Promise<T> => {
  const d = await db();
  return new Promise((ok, no) => { const q = f(d.transaction('blobs', mode).objectStore('blobs')); q.onsuccess = () => ok(q.result); q.onerror = () => no(q.error); });
};
export const putBlob = (id: string, b: Blob) => tx('readwrite', (s) => s.put(b, id));
export const getBlob = (id: string) => tx<Blob | undefined>('readonly', (s) => s.get(id));
export const delBlob = (id: string) => tx('readwrite', (s) => s.delete(id));

/** Foto/Bild verkleinern (max. Kantenlänge) und als JPEG speichern; HEIC vom iPhone geht auch */
export async function storeImage(f: Blob, name: string, max = 1600): Promise<{ id: string; w: number; h: number }> {
  let src: CanvasImageSource & { width: number; height: number };
  if (/\.(heic|heif)$/i.test(name)) { const { decodeHeic } = await import('../shared/heic'); src = await decodeHeic(new Uint8Array(await f.arrayBuffer())); }
  else src = await createImageBitmap(f, { imageOrientation: 'from-image' } as any);
  const k = Math.min(1, max / Math.max(src.width, src.height));
  const c = document.createElement('canvas'); c.width = Math.round(src.width * k); c.height = Math.round(src.height * k);
  const g = c.getContext('2d')!; g.fillStyle = '#fff'; g.fillRect(0, 0, c.width, c.height); g.drawImage(src, 0, 0, c.width, c.height);
  const b = await new Promise<Blob>((ok) => c.toBlob((x) => ok(x!), 'image/jpeg', 0.82));
  const id = uid('f');
  await putBlob(id, b);
  return { id, w: c.width, h: c.height };
}

/** Plan (PDF Seite 1 oder Bild) als Hintergrund für Markierungen */
export async function storePlan(f: File): Promise<{ id: string; w: number; h: number; name: string }> {
  if (/\.pdf$/i.test(f.name)) {
    const { openPdf } = await import('../convert/engine/docs');
    const doc = await openPdf(f), page = await doc.getPage(1);
    const vp0 = page.getViewport({ scale: 1 }), k = Math.min(3, 2400 / Math.max(vp0.width, vp0.height));
    const vp = page.getViewport({ scale: k });
    const c = document.createElement('canvas'); c.width = Math.ceil(vp.width); c.height = Math.ceil(vp.height);
    const g = c.getContext('2d')!; g.fillStyle = '#fff'; g.fillRect(0, 0, c.width, c.height);
    await page.render({ canvas: c, canvasContext: g, viewport: vp }).promise;
    await doc.loadingTask.destroy();
    const b = await new Promise<Blob>((ok) => c.toBlob((x) => ok(x!), 'image/jpeg', 0.85));
    const id = uid('p'); await putBlob(id, b);
    return { id, w: c.width, h: c.height, name: f.name };
  }
  const r = await storeImage(f, f.name, 2400);
  return { ...r, name: f.name };
}

/** Baustelle mit Fotos und Plan als ZIP (zum Weitergeben oder Sichern) */
export async function exportZip(s: Site): Promise<Blob> {
  const { default: JSZip } = await import('jszip');
  const z = new JSZip();
  z.file('baustelle.json', JSON.stringify(s, null, 1));
  const ids = [...s.items.flatMap((i) => i.photos), ...(s.plan ? [s.plan.id] : [])];
  for (const id of ids) { const b = await getBlob(id); if (b) z.file(`bilder/${id}.jpg`, b); }
  return z.generateAsync({ type: 'blob', compression: 'STORE' });
}
export async function importZip(f: Blob): Promise<Site> {
  const { default: JSZip } = await import('jszip');
  const z = await JSZip.loadAsync(f);
  const j = z.file('baustelle.json');
  if (!j) throw new Error('Keine Baustellen-Datei (baustelle.json fehlt).');
  const s = JSON.parse(await j.async('string')) as Site;
  if (!Array.isArray(s.items)) throw new Error('Baustellen-Datei ist beschädigt.');
  for (const name of Object.keys(z.files)) {
    const m = name.match(/^bilder\/(.+)\.jpg$/); if (!m) continue;
    await putBlob(m[1], new Blob([await z.file(name)!.async('uint8array') as BlobPart], { type: 'image/jpeg' }));
  }
  return { ...s, id: uid('b') };
}

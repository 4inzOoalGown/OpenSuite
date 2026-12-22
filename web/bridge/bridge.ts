// ersetzt im Browser die Tauri-Schnittstelle der App
import { DATA, OUT, type FileMsg, type Reply, type Request } from './shared';
import './mobile.css';

const app = document.documentElement.dataset.app!;
const store = (k: string, v: string, force = false) => { if (force || localStorage.getItem(`${app}.${k}`) == null) localStorage.setItem(`${app}.${k}`, v); };
store('lang', 'de');
if (app === 'openparts') for (const k of ['outDir', 'labelDir', 'exportDir', 'backupDir']) store(k, OUT, true);

const worker = new Worker(new URL(`./worker.ts`, import.meta.url), { type: 'module', name: app });
const open = new Map<number, (r: Reply) => void>();
let n = 0;
worker.onmessage = (e: MessageEvent<{ id: number; r: Reply }>) => { open.get(e.data.id)?.(e.data.r); open.delete(e.data.id); };
worker.onerror = (e) => { for (const f of open.values()) f({ err: `${e.message || 'worker'}` }); open.clear(); };
const send = (req: Request, transfer: Transferable[] = []) => new Promise<Reply>((ok) => { open.set(++n, ok); worker.postMessage({ id: n, req }, transfer); });

async function call(cmd: string, args: unknown) {
  const r = await send({ kind: 'call', cmd, args });
  if (r.err !== undefined) throw r.err;
  if (r.files?.length) offer(r.files);
  return r.ok;
}

function pick(accept = ''): Promise<string | null> {
  return new Promise((ok, no) => {
    const i = document.createElement('input');
    i.type = 'file';
    i.accept = accept;
    i.style.display = 'none';
    document.body.append(i);
    const end = (v: string | null) => { i.remove(); ok(v); };
    i.oncancel = () => end(null);
    i.onchange = async () => {
      const f = i.files?.[0];
      if (!f) return end(null);
      try {
        const data = new Uint8Array(await f.arrayBuffer());
        const r = await send({ kind: 'add', file: { name: f.name.replace(/[\\/]/g, '-'), data } }, [data.buffer]);
        end(String(r.ok));
      } catch (e) { i.remove(); no(e); }
    };
    i.click();
  });
}

const TYPES: Record<string, string> = {
  pdf: 'application/pdf', png: 'image/png', jpg: 'image/jpeg', jpeg: 'image/jpeg', webp: 'image/webp', gif: 'image/gif', heic: 'image/heic', txt: 'text/plain',
  csv: 'text/csv', html: 'text/html', zip: 'application/zip', svg: 'image/svg+xml',
};
const SHOW = ['pdf', 'png', 'jpg', 'jpeg', 'webp', 'gif', 'txt'];
const ext = (s: string) => s.split('.').pop()!.toLowerCase();

let sheet: HTMLDialogElement | null = null;
function offer(files: FileMsg[], title = 'Datei ist bereit') {
  if (!sheet) {
    sheet = document.createElement('dialog');
    sheet.className = 'mob-files';
    const h = document.createElement('b');
    const list = document.createElement('div');
    const close = document.createElement('button');
    close.className = 'ou-btn';
    close.textContent = 'Schliessen';
    close.onclick = () => sheet?.close();
    sheet.append(h, list, close);
    sheet.onclose = () => { sheet?.querySelectorAll('a').forEach((a) => URL.revokeObjectURL(a.href)); sheet?.remove(); sheet = null; };
    document.body.append(sheet);
    sheet.showModal();
  }
  sheet.querySelector('b')!.textContent = title;
  for (const f of files) {
    const type = TYPES[ext(f.name)] ?? 'application/octet-stream';
    const file = new File([f.data as BlobPart], f.name, { type });
    const url = URL.createObjectURL(file);
    const row = document.createElement('div');
    row.className = 'mob-file';
    const label = document.createElement('span');
    label.textContent = f.name;
    const acts = document.createElement('div');
    const link = (text: string, o: { download?: boolean }) => {
      const a = document.createElement('a');
      a.className = 'ou-btn';
      a.href = url;
      a.textContent = text;
      if (o.download) a.download = f.name; else { a.target = '_blank'; a.rel = 'noopener'; }
      return a;
    };
    if (type.startsWith('image/') && SHOW.includes(ext(f.name))) { const img = document.createElement('img'); img.src = url; img.alt = f.name; row.append(img); }
    if (SHOW.includes(ext(f.name))) acts.append(link('Öffnen', {}));
    const save = link('Speichern', { download: true });
    save.classList.add('ou-primary');
    acts.append(save);
    if (matchMedia('(pointer: coarse)').matches && navigator.canShare?.({ files: [file] })) {
      const b = document.createElement('button');
      b.className = 'ou-btn';
      b.textContent = 'Teilen';
      b.onclick = () => void navigator.share({ files: [file] }).catch(() => {});
      acts.append(b);
    }
    row.append(label, acts);
    sheet.querySelector('div')!.append(row);
  }
}

async function show(path: string) {
  const r = await send({ kind: 'read', path });
  if (r.err !== undefined) throw r.err;
  offer(r.files!, 'Datei');
  return path;
}

const ACCEPT: Record<string, string> = { csv: '.csv,.txt,text/csv', backup: '', attachment: '' };
const commands: Record<string, (a: any) => Promise<unknown>> = {
  garage: (a) => call(a.cmd, a.args ?? {}),
  call: (a) => call(a.cmd, a.args ?? {}),
  open_document: async (a) => show(String(await call('document_path', { id: a.id }))),
  open_attachment: async (a) => show(String(await call('attachment_path', { id: a.id }))),
  open_export: (a) => show(a.path),
  data_folder: async () => DATA,
  pick_file: (a) => pick(ACCEPT[a?.kind] ?? ''),
  pick_backup: () => pick(''),
  pick_folder: async () => OUT,
  pick_save: async (a) => `${OUT}/${a.name}`,
};
(window as any).__TAURI_INTERNALS__ = {
  invoke: (cmd: string, args: unknown) => commands[cmd]?.(args) ?? Promise.reject(`unknown command ${cmd}`),
};

// Farbschema folgt OpenSuite
addEventListener('storage', (ev) => {
  const e = ev as StorageEvent;
  if (e.key !== `${app}.theme`) return;
  if (e.newValue === 'light' || e.newValue === 'dark') document.documentElement.dataset.theme = e.newValue;
  else delete document.documentElement.dataset.theme;
});

// Handy: Liste und Details als eigene Ebenen
const root = document.documentElement;
const narrow = matchMedia('(max-width: 760px), (max-height: 480px) and (pointer: coarse)');
const layer = (l: 'nav' | 'details' | null) => { if (l && root.dataset.layer !== l) root.dataset.layer = l; else delete root.dataset.layer; const d = document.querySelector('.mob-bar [data-to=details]'); if (d) d.textContent = root.dataset.layer === 'details' ? 'Details schliessen' : 'Details'; };
// Tabellen werden zu Karten: Spaltentitel an jede Zelle
function cards() {
  for (const t of document.querySelectorAll<HTMLTableElement>('#root table.ou-table')) {
    const heads = [...(t.tHead?.rows[0]?.cells ?? [])].map((c) => c.textContent?.trim() ?? '');
    if (heads.length < 3) continue;
    t.classList.add('mob-cards');
    for (const r of t.querySelectorAll<HTMLTableRowElement>('tbody tr, tfoot tr')) {
      if (r.cells.length !== heads.length) continue;
      [...r.cells].forEach((c, i) => {
        if (c.dataset.label !== heads[i]) c.dataset.label = heads[i];
        c.toggleAttribute('data-empty', !c.querySelector('button, input, select, img, svg') && /^[–-]?$/.test(c.textContent!.trim()));
      });
    }
  }
}
let due = 0;
addEventListener('DOMContentLoaded', () => {
  new MutationObserver(() => { cancelAnimationFrame(due); due = requestAnimationFrame(cards); }).observe(document.getElementById('root')!, { childList: true, characterData: true, subtree: true });
  const bar = document.createElement('div');
  bar.className = 'mob-bar';
  const button = (text: string, l: 'nav' | 'details') => {
    const b = document.createElement('button');
    b.type = 'button';
    b.textContent = text;
    b.dataset.to = l;
    b.onclick = () => layer(l);
    bar.append(b);
  };
  button(app === 'opengarage' ? 'Fahrzeuge' : 'Bereiche', 'nav');
  button('Details', 'details');
  const shade = document.createElement('div');
  shade.className = 'mob-shade';
  shade.onclick = () => layer(null);
  document.body.append(shade, bar);
});
addEventListener('click', (e) => {
  if (!narrow.matches) return;
  const el = e.target as Element;
  if (el.closest('.ou-side .ou-nav button')) setTimeout(() => layer(null), 0);
  else if (el.closest('.ou-main tbody tr[aria-selected], .og-main tbody tr[aria-selected], .op-main tbody tr[aria-selected]') && !el.closest('button, input, select, a')) { layer(null); layer('details'); }
}, true);
void navigator.storage?.persist?.().catch(() => {});

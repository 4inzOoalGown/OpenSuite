import type { Edit, ExportSettings, Filter, Photo } from './api';

export type Locale = 'de-CH' | 'en-GB';

const nf = new Map<string, Intl.NumberFormat>();
function numberFormat(min: number, max: number) {
  const k = `${min}|${max}`;
  let f = nf.get(k);
  if (!f) {
    f = new Intl.NumberFormat('en-US', { minimumFractionDigits: min, maximumFractionDigits: max });
    nf.set(k, f);
  }
  return f;
}

export function fmtNumber(n: number, locale: Locale, min = 0, max = 0) {
  const s = numberFormat(min, max).format(n);
  return locale === 'de-CH' ? s.replace(/,/g, '’') : s;
}

export const fmtCount = (n: number, locale: Locale) => fmtNumber(n, locale);

const UNITS = ['B', 'KiB', 'MiB', 'GiB', 'TiB'];
export function fmtBytes(b: number, locale: Locale) {
  let v = b;
  let i = 0;
  while (v >= 1024 && i < UNITS.length - 1) { v /= 1024; i++; }
  if (i === 0) return `${fmtNumber(b, locale)} B`;
  return `${fmtNumber(v, locale, 1, 1)} ${UNITS[i]}`;
}

export function fmtDate(ms: number, locale: Locale) {
  return new Intl.DateTimeFormat(locale, { day: '2-digit', month: '2-digit', year: 'numeric', hour: '2-digit', minute: '2-digit' }).format(new Date(ms));
}

export function fmtTime(ms: number, locale: Locale) {
  return new Intl.DateTimeFormat(locale, { hour: '2-digit', minute: '2-digit', second: '2-digit' }).format(new Date(ms));
}

export function fmtCaptured(s: string | null, locale: Locale) {
  if (!s) return null;
  const m = /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2})/.exec(s);
  if (!m) return s;
  return locale === 'de-CH' ? `${m[3]}.${m[2]}.${m[1]} ${m[4]}:${m[5]}` : `${m[3]}/${m[2]}/${m[1]} ${m[4]}:${m[5]}`;
}

export function fmtSigned(v: number, locale: Locale, digits: number) {
  const s = fmtNumber(Math.abs(v), locale, digits, digits);
  return v > 0 ? `+${s}` : v < 0 ? `−${s}` : s;
}

export function defaultEdit(): Edit {
  return {
    temperature: 6504, tint: 0, exposure: 0, contrast: 0, highlights: 0, shadows: 0, whites: 0, blacks: 0, saturation: 0, vibrance: 0,
    curve: [[0, 0], [1, 1]], hsl: Array.from({ length: 8 }, () => ({ h: 0, s: 0, l: 0 })),
    crop: { x: 0, y: 0, w: 1, h: 1 }, angle: 0, rotate: 0, flip: false,
    sharpen: { amount: 0, radius: 1, threshold: 0 }, denoise: { luma: 0, chroma: 0 },
    vignette: { amount: 0, midpoint: 50, feather: 50 }, lens: { distortion: 0, vignetting: 0, ca_red: 0, ca_blue: 0 },
  };
}

export const GROUPS = ['white_balance', 'exposure', 'tone', 'curve', 'presence', 'hsl', 'geometry', 'detail', 'vignette', 'lens'] as const;
export type Group = (typeof GROUPS)[number];
export const BANDS = ['red', 'orange', 'yellow', 'green', 'aqua', 'blue', 'purple', 'magenta'] as const;
export const BAND_COLOURS = ['#d23c3c', '#e08a2c', '#d8c43a', '#4aa84a', '#3ab3b3', '#3c68d8', '#8a4fd8', '#c84fb0'];
export const LABELS = ['red', 'yellow', 'green', 'blue', 'purple'] as const;
export const LABEL_COLOURS: Record<string, string> = { red: '#d84a4a', yellow: '#d8b83a', green: '#4aa84a', blue: '#3c78d8', purple: '#9a5ad8' };

export type Path = string;
export interface SliderSpec { path: Path; min: number; max: number; step: number; digits: number; group: Group; unit?: string }

export const SLIDERS: Record<string, SliderSpec> = {
  temperature: { path: 'temperature', min: 2000, max: 25000, step: 50, digits: 0, group: 'white_balance', unit: 'K' },
  tint: { path: 'tint', min: -150, max: 150, step: 1, digits: 0, group: 'white_balance' },
  exposure: { path: 'exposure', min: -5, max: 5, step: 0.05, digits: 2, group: 'exposure', unit: 'EV' },
  contrast: { path: 'contrast', min: -100, max: 100, step: 1, digits: 0, group: 'tone' },
  highlights: { path: 'highlights', min: -100, max: 100, step: 1, digits: 0, group: 'tone' },
  shadows: { path: 'shadows', min: -100, max: 100, step: 1, digits: 0, group: 'tone' },
  whites: { path: 'whites', min: -100, max: 100, step: 1, digits: 0, group: 'tone' },
  blacks: { path: 'blacks', min: -100, max: 100, step: 1, digits: 0, group: 'tone' },
  vibrance: { path: 'vibrance', min: -100, max: 100, step: 1, digits: 0, group: 'presence' },
  saturation: { path: 'saturation', min: -100, max: 100, step: 1, digits: 0, group: 'presence' },
  'sharpen.amount': { path: 'sharpen.amount', min: 0, max: 150, step: 1, digits: 0, group: 'detail' },
  'sharpen.radius': { path: 'sharpen.radius', min: 0.5, max: 3, step: 0.1, digits: 1, group: 'detail', unit: 'px' },
  'sharpen.threshold': { path: 'sharpen.threshold', min: 0, max: 100, step: 1, digits: 0, group: 'detail' },
  'denoise.luma': { path: 'denoise.luma', min: 0, max: 100, step: 1, digits: 0, group: 'detail' },
  'denoise.chroma': { path: 'denoise.chroma', min: 0, max: 100, step: 1, digits: 0, group: 'detail' },
  'lens.distortion': { path: 'lens.distortion', min: -100, max: 100, step: 1, digits: 0, group: 'lens' },
  'lens.vignetting': { path: 'lens.vignetting', min: 0, max: 100, step: 1, digits: 0, group: 'lens' },
  'lens.ca_red': { path: 'lens.ca_red', min: -100, max: 100, step: 1, digits: 0, group: 'lens' },
  'lens.ca_blue': { path: 'lens.ca_blue', min: -100, max: 100, step: 1, digits: 0, group: 'lens' },
  'vignette.amount': { path: 'vignette.amount', min: -100, max: 100, step: 1, digits: 0, group: 'vignette' },
  'vignette.midpoint': { path: 'vignette.midpoint', min: 0, max: 100, step: 1, digits: 0, group: 'vignette' },
  'vignette.feather': { path: 'vignette.feather', min: 0, max: 100, step: 1, digits: 0, group: 'vignette' },
  angle: { path: 'angle', min: -45, max: 45, step: 0.1, digits: 1, group: 'geometry', unit: '°' },
};

export function getPath(e: Edit, path: Path): number {
  let o: unknown = e;
  for (const k of path.split('.')) o = (o as Record<string, unknown>)[k];
  return o as number;
}

export function setPath(e: Edit, path: Path, v: number): Edit {
  const next = structuredClone(e);
  const keys = path.split('.');
  let o = next as unknown as Record<string, unknown>;
  for (const k of keys.slice(0, -1)) o = o[k] as Record<string, unknown>;
  o[keys[keys.length - 1]] = v;
  return next;
}

export function clamp(v: number, lo: number, hi: number) {
  return Math.min(hi, Math.max(lo, v));
}

export function snap(v: number, s: SliderSpec) {
  const r = Math.round(v / s.step) * s.step;
  return Number(clamp(r, s.min, s.max).toFixed(s.digits + 2));
}

export function monotone(points: [number, number][]) {
  const xs = points.map((p) => p[0]);
  const ys = points.map((p) => p[1]);
  const n = xs.length;
  const d = xs.slice(0, -1).map((_, i) => (ys[i + 1] - ys[i]) / (xs[i + 1] - xs[i]));
  const m = new Array<number>(n).fill(0);
  m[0] = d[0];
  m[n - 1] = d[n - 2];
  for (let i = 1; i < n - 1; i++) m[i] = d[i - 1] * d[i] <= 0 ? 0 : (d[i - 1] + d[i]) / 2;
  for (let i = 0; i < n - 1; i++) {
    if (d[i] === 0) { m[i] = 0; m[i + 1] = 0; continue; }
    const a = m[i] / d[i];
    const b = m[i + 1] / d[i];
    const s = a * a + b * b;
    if (s > 9) { const t = 3 / Math.sqrt(s); m[i] = t * a * d[i]; m[i + 1] = t * b * d[i]; }
  }
  return (x: number) => {
    if (x <= xs[0]) return ys[0];
    if (x >= xs[n - 1]) return ys[n - 1];
    let i = 0;
    while (i < n - 2 && x > xs[i + 1]) i++;
    const h = xs[i + 1] - xs[i];
    const t = (x - xs[i]) / h;
    const t2 = t * t;
    const t3 = t2 * t;
    return (2 * t3 - 3 * t2 + 1) * ys[i] + (t3 - 2 * t2 + t) * h * m[i] + (-2 * t3 + 3 * t2) * ys[i + 1] + (t3 - t2) * h * m[i + 1];
  };
}

export function histPath(bins: number[], w: number, h: number, max: number) {
  if (!bins.length || max <= 0) return '';
  let d = `M0 ${h}`;
  for (let i = 0; i < 256; i++) {
    const x = (i / 255) * w;
    const y = h - Math.min(1, Math.sqrt(bins[i] / max)) * h;
    d += ` L${x.toFixed(1)} ${y.toFixed(1)}`;
  }
  return `${d} L${w} ${h} Z`;
}

export function histMax(bins: number[][]) {
  let m = 1;
  for (const b of bins) for (let i = 1; i < 255; i++) m = Math.max(m, b[i]);
  return m;
}

const TOKENS = ['name', 'seq', 'date', 'rating', 'copy', 'id', 'label'];

export function templateError(t: string): string | null {
  if (!t.trim()) return 'empty';
  for (const m of t.matchAll(/\{([^}]*)\}?/g)) {
    if (!m[0].endsWith('}')) return 'unclosed';
    const [name, pad] = m[1].split(':');
    if (!TOKENS.includes(name)) return m[1];
    if (pad !== undefined && (name !== 'seq' || !/^\d$/.test(pad))) return m[1];
  }
  if ((t.match(/\{/g) ?? []).length !== (t.match(/\}/g) ?? []).length) return 'unclosed';
  return null;
}

function sanitize(s: string) {
  return s.replace(/[<>:"/\\|?*\u0000-\u001f]/g, '_').trim().replace(/\.+$/, '').trim().slice(0, 180);
}

export function fileName(template: string, p: Photo, seq: number, ext: string) {
  const stem = p.name.includes('.') ? p.name.slice(0, p.name.lastIndexOf('.')) : p.name;
  const out = template.replace(/\{([^}]*)\}/g, (_, tok: string) => {
    const [name, pad = '3'] = tok.split(':');
    switch (name) {
      case 'name': return stem;
      case 'seq': return String(seq).padStart(Number(pad), '0');
      case 'date': return p.captured ? p.captured.slice(0, 10) : 'undated';
      case 'rating': return String(p.rating);
      case 'copy': return p.copy_name ?? '';
      case 'id': return String(p.id);
      case 'label': return p.label;
      default: return '';
    }
  });
  return `${sanitize(out) || sanitize(stem)}.${ext}`;
}

export const EXT = { jpeg: 'jpg', png: 'png', tiff: 'tif' } as const;

export function defaultExport(): ExportSettings {
  return {
    dir: '', format: 'jpeg', quality: 90, bits: 8, space: 'srgb', resize: 'none', long_edge: 2048, max_w: 1920, max_h: 1080,
    sharpen: 'none', metadata: 'all', strip_location: true, template: '{name}', start: 1,
  };
}

export function outputSize(p: Photo, e: Edit) {
  const swap = e.rotate === 90 || e.rotate === 270;
  const fw = swap ? p.height : p.width;
  const fh = swap ? p.width : p.height;
  return { w: Math.max(1, Math.round(fw * e.crop.w)), h: Math.max(1, Math.round(fh * e.crop.h)) };
}

export function fitSize(w: number, h: number, s: ExportSettings) {
  const [mw, mh] = s.resize === 'long_edge' ? [s.long_edge, s.long_edge] : s.resize === 'fit' ? [s.max_w, s.max_h] : [w, h];
  if (w <= mw && h <= mh) return { w, h };
  const k = Math.min(mw / w, mh / h);
  return { w: Math.max(1, Math.round(w * k)), h: Math.max(1, Math.round(h * k)) };
}

export type View = 'all' | 'picks' | 'rejects' | 'edited' | 'raw' | `folder:${number}` | `collection:${number}` | `keyword:${string}`;

export function viewFilter(v: View): Filter {
  if (v === 'picks') return { flag: 1 };
  if (v === 'rejects') return { flag: -1 };
  if (v === 'edited') return { edited: true };
  if (v === 'raw') return { raw: true };
  if (v.startsWith('folder:')) return { folder: Number(v.slice(7)) };
  if (v.startsWith('collection:')) return { collection: Number(v.slice(11)) };
  if (v.startsWith('keyword:')) return { keyword: v.slice(8) };
  return {};
}

export function isEditable(el: Element | null) {
  if (!el) return false;
  const tag = el.tagName;
  return tag === 'TEXTAREA' || tag === 'SELECT' || (tag === 'INPUT' && !['range', 'checkbox', 'radio', 'button'].includes((el as HTMLInputElement).type)) || (el as HTMLElement).isContentEditable === true;
}

export function markClipping(img: ImageData) {
  const d = img.data;
  let hi = 0;
  let lo = 0;
  for (let i = 0; i < d.length; i += 4) {
    if (d[i] >= 255 || d[i + 1] >= 255 || d[i + 2] >= 255) { d[i] = 255; d[i + 1] = 0; d[i + 2] = 0; hi++; }
    else if (d[i] === 0 && d[i + 1] === 0 && d[i + 2] === 0) { d[i] = 0; d[i + 1] = 90; d[i + 2] = 255; lo++; }
  }
  return { hi, lo };
}

export function cropAspect(a: string, frameW: number, frameH: number): number | null {
  if (a === 'free') return null;
  if (a === 'original') return frameW / frameH;
  const [x, y] = a.split(':').map(Number);
  return frameW >= frameH ? x / y : y / x;
}

export function fitCrop(c: { x: number; y: number; w: number; h: number }, ratio: number | null, frameW: number, frameH: number) {
  if (!ratio) return c;
  const cx = c.x + c.w / 2;
  const cy = c.y + c.h / 2;
  let w = c.w;
  let h = (c.w * frameW) / ratio / frameH;
  if (h > 1) { h = 1; w = (ratio * frameH) / frameW; }
  if (w > 1) { w = 1; h = frameW / ratio / frameH; }
  const x = clamp(cx - w / 2, 0, 1 - w);
  const y = clamp(cy - h / 2, 0, 1 - h);
  return { x, y, w, h };
}

export const SHOW_MIN = 2;
export const SHOW_MAX = 30;
export interface ShowSettings { interval: number; caption: boolean }

export function showSettings(raw: string | null): ShowSettings {
  let v: Partial<ShowSettings> | null = null;
  try { v = JSON.parse(raw ?? 'null'); } catch { /* defaults */ }
  const n = Number(v?.interval);
  return { interval: Number.isFinite(n) && n ? clamp(Math.round(n), SHOW_MIN, SHOW_MAX) : 5, caption: v?.caption !== false };
}

export function slidesFor(photos: Photo[], sel: Set<number>, active: number | null) {
  const chosen = photos.filter((p) => sel.has(p.id));
  const list = chosen.length > 1 ? chosen : photos;
  return { photos: list, start: Math.max(0, list.findIndex((p) => p.id === active)) };
}

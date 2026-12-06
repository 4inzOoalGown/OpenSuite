// QR-Codes: Inhalt bauen, gestaltet zeichnen (Canvas und SVG), Lesbarkeit prüfen.
import QRCode from 'qrcode';
import jsQR from 'jsqr';

// ---------- Inhalte ----------
export type Kind = 'link' | 'text' | 'wlan' | 'kontakt' | 'mail' | 'tel';
export interface Content {
  kind: Kind;
  link: string; text: string;
  ssid: string; pass: string; sec: 'WPA' | 'WEP' | 'nopass'; hidden: boolean;
  vorname: string; nachname: string; firma: string; funktion: string; tel: string; mobile: string; email: string; web: string; strasse: string; plz: string; ort: string; land: string;
  mailTo: string; mailSubject: string; mailBody: string;
  phone: string;
}
export const EMPTY: Content = {
  kind: 'link', link: '', text: '', ssid: '', pass: '', sec: 'WPA', hidden: false,
  vorname: '', nachname: '', firma: '', funktion: '', tel: '', mobile: '', email: '', web: '', strasse: '', plz: '', ort: '', land: '',
  mailTo: '', mailSubject: '', mailBody: '', phone: '',
};

const wifiEsc = (s: string) => s.replace(/([\\;,:"])/g, '\\$1');
const vEsc = (s: string) => s.replace(/\\/g, '\\\\').replace(/\n/g, '\\n').replace(/([,;])/g, '\\$1');

export function payload(c: Content): string {
  switch (c.kind) {
    case 'link': {
      const u = c.link.trim();
      if (!u) return '';
      return /^[a-z][a-z0-9+.-]*:/i.test(u) ? u : `https://${u}`;
    }
    case 'text': return c.text;
    case 'wlan':
      if (!c.ssid) return '';
      return `WIFI:T:${c.sec};S:${wifiEsc(c.ssid)};${c.sec !== 'nopass' ? `P:${wifiEsc(c.pass)};` : ''}${c.hidden ? 'H:true;' : ''};`;
    case 'kontakt': {
      if (!c.vorname && !c.nachname && !c.firma) return '';
      const L = ['BEGIN:VCARD', 'VERSION:3.0', `N:${vEsc(c.nachname)};${vEsc(c.vorname)};;;`, `FN:${vEsc([c.vorname, c.nachname].filter(Boolean).join(' ') || c.firma)}`];
      if (c.firma) L.push(`ORG:${vEsc(c.firma)}`);
      if (c.funktion) L.push(`TITLE:${vEsc(c.funktion)}`);
      if (c.tel) L.push(`TEL;TYPE=WORK,VOICE:${c.tel}`);
      if (c.mobile) L.push(`TEL;TYPE=CELL:${c.mobile}`);
      if (c.email) L.push(`EMAIL;TYPE=INTERNET:${c.email}`);
      if (c.web) L.push(`URL:${c.web}`);
      if (c.strasse || c.plz || c.ort || c.land) L.push(`ADR;TYPE=WORK:;;${vEsc(c.strasse)};${vEsc(c.ort)};;${vEsc(c.plz)};${vEsc(c.land)}`);
      L.push('END:VCARD');
      return L.join('\r\n');
    }
    case 'mail': {
      if (!c.mailTo) return '';
      const q = [c.mailSubject && `subject=${encodeURIComponent(c.mailSubject)}`, c.mailBody && `body=${encodeURIComponent(c.mailBody)}`].filter(Boolean).join('&');
      return `mailto:${c.mailTo.trim()}${q ? '?' + q : ''}`;
    }
    case 'tel': return c.phone ? `tel:${c.phone.replace(/[^\d+]/g, '')}` : '';
  }
}

// ---------- Gestaltung ----------
export type Shape = 'quadrat' | 'abgerundet' | 'punkte';
export type Eye = 'quadrat' | 'abgerundet' | 'rund';
export interface Style {
  ec: 'auto' | 'L' | 'M' | 'Q' | 'H';
  shape: Shape; eye: Eye;
  fg: string; bg: string; eyeColor: string; transparent: boolean;
  margin: number;
  /** Bild im Code: Grösse der Punkte (Anteil eines Moduls) */
  dot: number;
  /** Bild im Code: Bild etwas aufhellen, damit dunkle Punkte sich abheben */
  lighten: number;
  /** Logo: Anteil an der Codebreite */
  logoSize: number;
  logoPad: boolean;
}
export const DEFAULT_STYLE: Style = {
  ec: 'auto', shape: 'quadrat', eye: 'quadrat', fg: '#111418', bg: '#ffffff', eyeColor: '#111418', transparent: false,
  margin: 4, dot: 0.42, lighten: 0.15, logoSize: 0.2, logoPad: true,
};
export interface Images { bg?: HTMLImageElement; bgUrl?: string; logo?: HTMLImageElement; logoUrl?: string }

export interface Matrix { n: number; dark(r: number, c: number): boolean; reserved(r: number, c: number): boolean; version: number; ec: string }

export function makeMatrix(text: string, style: Style, img: Images): Matrix {
  const ec = style.ec !== 'auto' ? style.ec : img.bg || img.logo ? 'H' : 'M';
  const q = QRCode.create(text, { errorCorrectionLevel: ec as any });
  const m = q.modules as any;
  return { n: m.size, dark: (r, c) => !!m.get(r, c), reserved: (r, c) => !!m.isReserved(r, c), version: q.version, ec };
}

const inFinder = (n: number, r: number, c: number) => (r < 7 && c < 7) || (r < 7 && c >= n - 7) || (r >= n - 7 && c < 7);
/** Modul liegt unter dem Logo (wird frei gelassen) */
const underLogo = (n: number, r: number, c: number, size: number) => {
  const half = (n * size) / 2 + 0.5, mid = n / 2;
  return Math.abs(r + 0.5 - mid) < half && Math.abs(c + 0.5 - mid) < half;
};

/** Zeichnet den Code. Einheit: 1 = ein Modul. Gemeinsam für Canvas und SVG. */
interface Pen {
  rect(x: number, y: number, w: number, h: number, color: string, radius?: number): void;
  circle(cx: number, cy: number, r: number, color: string): void;
  ring(x: number, y: number, size: number, width: number, color: string, eye: Eye): void;
  image(img: HTMLImageElement, url: string | undefined, x: number, y: number, w: number, h: number, lighten: number): void;
}

function draw(mx: Matrix, s: Style, img: Images, pen: Pen) {
  const n = mx.n, q = s.margin, N = n + 2 * q;
  if (!s.transparent) pen.rect(0, 0, N, N, s.bg);
  const art = !!img.bg;
  if (art) pen.image(img.bg!, img.bgUrl, q, q, n, n, s.lighten);
  const logo = img.logo ? Math.min(0.3, s.logoSize) : 0;

  // Module
  for (let r = 0; r < n; r++) for (let c = 0; c < n; c++) {
    if (inFinder(n, r, c)) continue;
    if (logo && underLogo(n, r, c, logo + (s.logoPad ? 0.04 : 0))) continue;
    const d = mx.dark(r, c), x = q + c, y = q + r;
    if (art) {
      // Steuerungsmuster voll zeichnen (sicher lesbar), Datenmodule als Punkte über dem Bild
      if (mx.reserved(r, c)) { pen.rect(x, y, 1, 1, d ? s.fg : s.bg); continue; }
      const k = Math.max(0.2, Math.min(0.9, s.dot)), o = (1 - k) / 2;
      if (s.shape === 'punkte') pen.circle(x + 0.5, y + 0.5, k / 2, d ? s.fg : s.bg);
      else pen.rect(x + o, y + o, k, k, d ? s.fg : s.bg, s.shape === 'abgerundet' ? k * 0.3 : 0);
      continue;
    }
    if (!d) continue;
    if (s.shape === 'punkte') pen.circle(x + 0.5, y + 0.5, 0.48, s.fg);
    else if (s.shape === 'abgerundet') pen.rect(x + 0.04, y + 0.04, 0.92, 0.92, s.fg, 0.3);
    else pen.rect(x, y, 1, 1, s.fg);
  }

  // Positionsmarker (Augen) mit hellem Rand
  for (const [r, c] of [[0, 0], [0, n - 7], [n - 7, 0]]) {
    const x = q + c, y = q + r;
    if (art || s.transparent) pen.rect(x - (c ? 1 : 0), y - (r ? 1 : 0), 8, 8, s.bg);
    pen.ring(x, y, 7, 1, s.eyeColor, s.eye);
    if (s.eye === 'rund') pen.circle(x + 3.5, y + 3.5, 1.5, s.eyeColor);
    else pen.rect(x + 2, y + 2, 3, 3, s.eyeColor, s.eye === 'abgerundet' ? 0.8 : 0);
  }

  if (img.logo) {
    const sz = n * logo, x = q + (n - sz) / 2, y = q + (n - sz) / 2;
    if (s.logoPad) pen.rect(x - 0.4, y - 0.4, sz + 0.8, sz + 0.8, s.bg, 0.8);
    const a = img.logo.naturalWidth / img.logo.naturalHeight || 1;
    const w = a >= 1 ? sz : sz * a, h = a >= 1 ? sz / a : sz;
    pen.image(img.logo, img.logoUrl, x + (sz - w) / 2, y + (sz - h) / 2, w, h, 0);
  }
}

export function renderCanvas(canvas: HTMLCanvasElement, mx: Matrix, s: Style, img: Images, px: number) {
  const N = mx.n + 2 * s.margin, k = px / N;
  canvas.width = canvas.height = px;
  const g = canvas.getContext('2d')!;
  g.clearRect(0, 0, px, px);
  const rr = (x: number, y: number, w: number, h: number, r: number) => { g.beginPath(); g.roundRect(x * k, y * k, w * k, h * k, r * k); };
  draw(mx, s, img, {
    rect(x, y, w, h, color, radius = 0) {
      g.fillStyle = color;
      if (radius) { rr(x, y, w, h, radius); g.fill(); }
      else { const x0 = Math.round(x * k), y0 = Math.round(y * k); g.fillRect(x0, y0, Math.round((x + w) * k) - x0, Math.round((y + h) * k) - y0); } // auf ganze Pixel: keine Haarlinien
    },
    circle(cx, cy, r, color) { g.fillStyle = color; g.beginPath(); g.arc(cx * k, cy * k, r * k, 0, Math.PI * 2); g.fill(); },
    ring(x, y, size, width, color, eye) {
      g.fillStyle = color; g.beginPath();
      if (eye === 'rund') { g.arc((x + size / 2) * k, (y + size / 2) * k, (size / 2) * k, 0, Math.PI * 2); g.arc((x + size / 2) * k, (y + size / 2) * k, (size / 2 - width) * k, 0, Math.PI * 2, true); }
      else {
        const r = eye === 'abgerundet' ? 1.6 : 0;
        g.roundRect(x * k, y * k, size * k, size * k, r * k);
        g.roundRect((x + width) * k, (y + width) * k, (size - 2 * width) * k, (size - 2 * width) * k, Math.max(0, r - width) * k);
      }
      g.fill('evenodd');
    },
    image(im, _url, x, y, w, h, lighten) {
      // Bild quadratisch zuschneiden (Mitte), ganz ausfüllen
      const iw = im.naturalWidth, ih = im.naturalHeight, ta = w / h, ia = iw / ih;
      let sx = 0, sy = 0, sw = iw, sh = ih;
      if (ia > ta) { sw = ih * ta; sx = (iw - sw) / 2; } else { sh = iw / ta; sy = (ih - sh) / 2; }
      g.drawImage(im, sx, sy, sw, sh, x * k, y * k, w * k, h * k);
      if (lighten > 0) { g.fillStyle = `rgba(255,255,255,${lighten})`; g.fillRect(x * k, y * k, w * k, h * k); }
    },
  });
}

export function renderSvg(mx: Matrix, s: Style, img: Images): string {
  const N = mx.n + 2 * s.margin;
  const out: string[] = [];
  const f = (v: number) => +v.toFixed(3);
  let clip = 0;
  draw(mx, s, img, {
    rect(x, y, w, h, color, radius = 0) { out.push(`<rect x="${f(x)}" y="${f(y)}" width="${f(w)}" height="${f(h)}"${radius ? ` rx="${f(radius)}"` : ''} fill="${color}"/>`); },
    circle(cx, cy, r, color) { out.push(`<circle cx="${f(cx)}" cy="${f(cy)}" r="${f(r)}" fill="${color}"/>`); },
    ring(x, y, size, width, color, eye) {
      if (eye === 'rund') out.push(`<circle cx="${f(x + size / 2)}" cy="${f(y + size / 2)}" r="${f(size / 2 - width / 2)}" fill="none" stroke="${color}" stroke-width="${width}"/>`);
      else out.push(`<rect x="${f(x + width / 2)}" y="${f(y + width / 2)}" width="${f(size - width)}" height="${f(size - width)}"${eye === 'abgerundet' ? ' rx="1.2"' : ''} fill="none" stroke="${color}" stroke-width="${width}"/>`);
    },
    image(im, url, x, y, w, h, lighten) {
      if (!url) return;
      const id = `c${clip++}`;
      const par = im.naturalWidth && w / h !== im.naturalWidth / im.naturalHeight ? 'xMidYMid slice' : 'none';
      out.push(`<clipPath id="${id}"><rect x="${f(x)}" y="${f(y)}" width="${f(w)}" height="${f(h)}"/></clipPath><image href="${url}" x="${f(x)}" y="${f(y)}" width="${f(w)}" height="${f(h)}" preserveAspectRatio="${par}" clip-path="url(#${id})"/>`);
      if (lighten > 0) out.push(`<rect x="${f(x)}" y="${f(y)}" width="${f(w)}" height="${f(h)}" fill="#fff" fill-opacity="${lighten}"/>`);
    },
  });
  return `<?xml version="1.0" encoding="UTF-8"?>\n<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${N} ${N}" width="1024" height="1024" shape-rendering="${s.shape === 'quadrat' && !img.bg ? 'crispEdges' : 'auto'}">\n${out.join('\n')}\n</svg>\n`;
}

/** Liest den gezeichneten Code wieder ein (jsQR), in zwei handyähnlichen Auflösungen. */
export function checkReadable(mx: Matrix, s: Style, img: Images, expected: string): 'gut' | 'knapp' | 'nein' {
  const ok = (px: number) => {
    const c = document.createElement('canvas');
    renderCanvas(c, mx, { ...s, transparent: false }, img, px);
    const g = c.getContext('2d', { willReadFrequently: true })!;
    const d = g.getImageData(0, 0, px, px);
    const r = jsQR(d.data, px, px, { inversionAttempts: 'attemptBoth' });
    return !!r && r.data === expected;
  };
  // In der Grösse, in der eine Handykamera den Code sieht: 4 und 7 Pixel pro Modul
  const N = mx.n + 2 * s.margin;
  const small = ok(N * 4), mid = ok(N * 7);
  return small && mid ? 'gut' : small || mid ? 'knapp' : 'nein';
}

export function loadImage(file: Blob): Promise<{ img: HTMLImageElement; url: string }> {
  return new Promise((res, rej) => {
    const fr = new FileReader();
    fr.onload = () => {
      const url = String(fr.result);
      const img = new Image();
      img.onload = () => res({ img, url });
      img.onerror = () => rej(new Error('Bild nicht lesbar'));
      img.src = url;
    };
    fr.onerror = () => rej(new Error('Datei nicht lesbar'));
    fr.readAsDataURL(file);
  });
}

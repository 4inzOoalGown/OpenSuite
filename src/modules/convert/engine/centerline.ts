// Mittellinien-Nachzeichnen: aus einem Scan oder Foto eines Plans einfache Linien
// (eine Linie pro Strich, nicht zwei Umrisse wie beim Umriss-Nachzeichnen).
// Ablauf: Schwarz/Weiss (Otsu) → Skelett (Zhang-Suen) → Treppen entfernen →
// Linien verfolgen → kurze Ästchen weg → vereinfachen (Douglas-Peucker).

type P = [number, number];

export interface CenterOpts {
  /** Toleranz für das Vereinfachen in Pixel */
  tol?: number;
  /** Schwelle 0–255, sonst automatisch (Otsu) */
  threshold?: number;
}

/** Linien in Pixelkoordinaten (Y nach unten) */
export function centerlines(img: ImageData, o: CenterOpts = {}): { lines: P[][]; outlines: P[][]; stroke: number } {
  const { width: W, height: H, data } = img;
  // 1) Graustufen (transparent = weiss) und Schwelle
  const gray = new Uint8Array(W * H);
  const hist = new Uint32Array(256);
  for (let i = 0, j = 0; i < gray.length; i++, j += 4) {
    const a = data[j + 3] / 255;
    const v = Math.round((0.299 * data[j] + 0.587 * data[j + 1] + 0.114 * data[j + 2]) * a + 255 * (1 - a));
    gray[i] = v; hist[v]++;
  }
  const thr = o.threshold ?? Math.min(200, otsu(hist, gray.length));
  // Bild mit 1 Pixel Rand, damit die Nachbarn nie ausserhalb liegen
  const w = W + 2, h = H + 2;
  const b = new Uint8Array(w * h);
  if (o.threshold != null) {
    for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) if (gray[y * W + x] < thr) b[(y + 1) * w + x + 1] = 1;
  } else {
    // Ungleichmässig belichtete Fotos: Pixel ist Strich, wenn er deutlich dunkler ist als seine Umgebung
    // (Bradley-Roth mit Summenbild); sicher dunkle Pixel zählen immer
    const S = new Float32Array((W + 1) * (H + 1)); // Float32 reicht: Fehler weit unter 0.1 % der Fenstersumme
    for (let y = 0; y < H; y++) {
      let row = 0;
      for (let x = 0; x < W; x++) { row += gray[y * W + x]; S[(y + 1) * (W + 1) + x + 1] = S[y * (W + 1) + x + 1] + row; }
    }
    const r = Math.max(12, Math.round(Math.min(W, H) / 48)), dark = thr * 0.5;
    for (let y = 0; y < H; y++) {
      const y0 = Math.max(0, y - r), y1 = Math.min(H, y + r + 1);
      for (let x = 0; x < W; x++) {
        const v = gray[y * W + x];
        if (v >= 235) continue;
        const x0 = Math.max(0, x - r), x1 = Math.min(W, x + r + 1);
        const mean = (S[y1 * (W + 1) + x1] - S[y0 * (W + 1) + x1] - S[y1 * (W + 1) + x0] + S[y0 * (W + 1) + x0]) / ((x1 - x0) * (y1 - y0));
        if (v < dark || v < mean * 0.82) b[(y + 1) * w + x + 1] = 1;
      }
    }
  }
  // Störpixel und kleine Flecken entfernen
  const speck = Math.max(6, Math.round((W * H) / 250000));
  removeSpecks(b, w, h, speck);
  // Gefüllte Flächen (Stützen, schwarze Wände) als Umriss, nicht als Mittellinie
  const outlines = solids(b, w, h).map((l) => l.map(([x, y]) => [x - 1, y - 1] as P));
  if (outlines.length) removeSpecks(b, w, h, speck); // Reste am Rand der Flächen
  let ink = 0;
  for (let i = 0; i < b.length; i++) ink += b[i];
  if (!ink) return { lines: [], outlines, stroke: 0 };
  // 2) Skelett
  thin(b, w, h);
  // 3) Treppenstufen entfernen: Pixel, deren Nachbarn auch ohne sie verbunden bleiben
  destair(b, w, h);
  let skel = 0;
  for (let i = 0; i < b.length; i++) skel += b[i];
  const stroke = skel ? ink / skel : 1; // mittlere Strichbreite in Pixel
  // 4) Linien verfolgen
  let paths = trace(b, w, h);
  // 5) Ästchen (Artefakte an Ecken) entfernen, die kürzer als die Strichbreite sind
  paths = prune(paths, Math.max(3, stroke * 1.2));
  // 6) vereinfachen, Randverschiebung zurück
  const tol = o.tol ?? Math.max(0.8, Math.min(2, stroke * 0.35));
  const simp: P[][] = [];
  for (const p of paths) {
    if (plen(p) < Math.max(2, stroke * 0.8)) continue;
    const closed = p.length > 3 && p[0][0] === p[p.length - 1][0] && p[0][1] === p[p.length - 1][1];
    simp.push(closed ? rdpClosed(p, tol) : rdp(p, tol));
  }
  // 7) Freie Linienenden um die halbe Strichbreite verlängern (das Skelett endet so viel zu früh)
  const ek = (q: P) => q[0] + ',' + q[1];
  const ends = new Map<string, number>();
  for (const p of simp) for (const q of [p[0], p[p.length - 1]]) ends.set(ek(q), (ends.get(ek(q)) || 0) + 1);
  const ext = stroke / 2;
  const lines = simp.map((p) => {
    const q = p.map((v) => [v[0], v[1]] as P);
    const closed = q.length > 3 && ek(q[0]) === ek(q[q.length - 1]);
    if (!closed && ext >= 0.5) for (const [i, j] of [[0, 1], [q.length - 1, q.length - 2]]) {
      if (ends.get(ek(p[i])) !== 1) continue;
      const dx = q[i][0] - q[j][0], dy = q[i][1] - q[j][1], L = Math.hypot(dx, dy);
      if (L > ext) { q[i] = [q[i][0] + (dx / L) * ext, q[i][1] + (dy / L) * ext]; }
    }
    return q.map(([x, y]) => [x - 1 + 0.5, y - 1 + 0.5] as P);
  });
  return { lines, outlines, stroke };
}

function otsu(hist: Uint32Array, n: number): number {
  let sum = 0;
  for (let i = 0; i < 256; i++) sum += i * hist[i];
  let sb = 0, wb = 0, best = 0, t = 128;
  for (let i = 0; i < 256; i++) {
    wb += hist[i]; if (!wb) continue;
    const wf = n - wb; if (!wf) break;
    sb += i * hist[i];
    const mb = sb / wb, mf = (sum - sb) / wf;
    const v = wb * wf * (mb - mf) * (mb - mf);
    if (v > best) { best = v; t = i + 1; }
  }
  return t;
}

/** Zusammenhängende Flecken mit weniger als minArea Pixeln entfernen */
function removeSpecks(b: Uint8Array, w: number, _h: number, minArea: number) {
  const seen = new Uint8Array(b.length);
  const off = [-w - 1, -w, -w + 1, -1, 1, w - 1, w, w + 1];
  const st: number[] = [], comp: number[] = [];
  for (let i = 0; i < b.length; i++) {
    if (!b[i] || seen[i]) continue;
    st.length = 0; comp.length = 0;
    st.push(i); seen[i] = 1;
    while (st.length) {
      const j = st.pop()!;
      if (comp.length < minArea) comp.push(j); else comp.length = minArea; // nur zählen, bis es gross genug ist
      for (const d of off) { const n = j + d; if (b[n] && !seen[n]) { seen[n] = 1; st.push(n); } }
    }
    if (comp.length < minArea) for (const j of comp) b[j] = 0;
  }
}

/** Zhang-Suen, nur über die Kandidaten (Tintenpixel) */
function thin(b: Uint8Array, w: number, h: number) {
  let cand: number[] = [];
  for (let i = 0; i < b.length; i++) if (b[i]) cand.push(i);
  const del: number[] = [];
  let changed = true;
  while (changed) {
    changed = false;
    for (let step = 0; step < 2; step++) {
      del.length = 0;
      for (const i of cand) {
        if (!b[i]) continue;
        const p2 = b[i - w], p3 = b[i - w + 1], p4 = b[i + 1], p5 = b[i + w + 1], p6 = b[i + w], p7 = b[i + w - 1], p8 = b[i - 1], p9 = b[i - w - 1];
        const n = p2 + p3 + p4 + p5 + p6 + p7 + p8 + p9;
        if (n < 2 || n > 6) continue;
        const a = (+(!p2 && p3)) + (+(!p3 && p4)) + (+(!p4 && p5)) + (+(!p5 && p6)) + (+(!p6 && p7)) + (+(!p7 && p8)) + (+(!p8 && p9)) + (+(!p9 && p2));
        if (a !== 1) continue;
        if (step === 0 ? (p2 && p4 && p6) || (p4 && p6 && p8) : (p2 && p4 && p8) || (p2 && p6 && p8)) continue;
        del.push(i);
      }
      for (const i of del) b[i] = 0;
      if (del.length) changed = true;
    }
    if (changed) cand = cand.filter((i) => b[i]);
  }
}

// Nachbarn im Uhrzeigersinn ab Norden
const DX = [0, 1, 1, 1, 0, -1, -1, -1];
const DY = [-1, -1, 0, 1, 1, 1, 0, -1];

function destair(b: Uint8Array, w: number, h: number) {
  const off = DX.map((dx, k) => DY[k] * w + dx);
  for (let y = 1; y < h - 1; y++) for (let x = 1; x < w - 1; x++) {
    const i = y * w + x;
    if (!b[i]) continue;
    const nb: number[] = [];
    for (let k = 0; k < 8; k++) if (b[i + off[k]]) nb.push(k);
    if (nb.length < 2 || nb.length > 3) continue;
    // Bleiben die Nachbarn untereinander (8er-Nachbarschaft) verbunden?
    const seen = new Set<number>([nb[0]]), st = [nb[0]];
    while (st.length) {
      const k = st.pop()!;
      for (const m of nb) if (!seen.has(m) && Math.abs(DX[k] - DX[m]) <= 1 && Math.abs(DY[k] - DY[m]) <= 1) { seen.add(m); st.push(m); }
    }
    if (seen.size === nb.length) b[i] = 0;
  }
}

function trace(b: Uint8Array, w: number, h: number): P[][] {
  const off = DX.map((dx, k) => DY[k] * w + dx);
  const deg = new Uint8Array(b.length);
  for (let i = 0; i < b.length; i++) if (b[i]) { let n = 0; for (let k = 0; k < 8; k++) n += b[i + off[k]]; deg[i] = n; }
  const isNode = (i: number) => deg[i] !== 2;
  const used = new Set<number>(); // Kanten als Paar (kleinerer Index * N + grösserer)
  const N = b.length;
  const key = (a: number, c: number) => (a < c ? a * N + c : c * N + a);
  const visited = new Uint8Array(b.length);
  const pt = (i: number): P => [i % w, Math.floor(i / w)];
  const paths: P[][] = [];
  // Nachbarn: zuerst die geraden (N/O/S/W), damit Ecken sauber bleiben
  const ORDER = [0, 2, 4, 6, 1, 3, 5, 7];
  const walk = (start: number, next: number): P[] => {
    const p: P[] = [pt(start)];
    let prev = start, cur = next;
    used.add(key(prev, cur));
    for (;;) {
      p.push(pt(cur));
      visited[cur] = 1;
      if (isNode(cur) || cur === start) break;
      let nx = -1;
      for (const k of ORDER) { const j = cur + off[k]; if (b[j] && j !== prev && !used.has(key(cur, j))) { nx = j; break; } }
      if (nx < 0) break;
      used.add(key(cur, nx));
      prev = cur; cur = nx;
    }
    return p;
  };
  for (let i = 0; i < N; i++) {
    if (!b[i] || !isNode(i)) continue;
    visited[i] = 1;
    for (const k of ORDER) { const j = i + off[k]; if (b[j] && !used.has(key(i, j))) paths.push(walk(i, j)); }
  }
  // geschlossene Schleifen ohne Knoten
  for (let i = 0; i < N; i++) {
    if (!b[i] || visited[i]) continue;
    visited[i] = 1;
    for (const k of ORDER) { const j = i + off[k]; if (b[j] && !used.has(key(i, j))) { paths.push(walk(i, j)); break; } }
  }
  return paths;
}

const plen = (p: P[]) => { let s = 0; for (let i = 1; i < p.length; i++) s += Math.hypot(p[i][0] - p[i - 1][0], p[i][1] - p[i - 1][1]); return s; };

/** Äste entfernen, die an einem freien Ende aufhören und kurz sind (nur wenn am anderen Ende mehr als 2 Linien zusammenkommen) */
function prune(paths: P[][], minLen: number): P[][] {
  const k = (q: P) => q[0] + ',' + q[1];
  for (let round = 0; round < 3; round++) {
    const cnt = new Map<string, number>();
    for (const p of paths) for (const q of [p[0], p[p.length - 1]]) cnt.set(k(q), (cnt.get(k(q)) || 0) + 1);
    const before = paths.length;
    paths = paths.filter((p) => {
      const a = cnt.get(k(p[0]))!, c = cnt.get(k(p[p.length - 1]))!;
      const free = (a === 1 && c >= 3) || (c === 1 && a >= 3);
      return !(free && plen(p) < minLen);
    });
    // Linien, die sich nach dem Entfernen an einem Punkt mit genau 2 Enden treffen, verbinden
    paths = join(paths);
    if (paths.length === before) break;
  }
  return paths;
}

function join(paths: P[][]): P[][] {
  const k = (q: P) => q[0] + ',' + q[1];
  const ends = new Map<string, number[]>();
  paths.forEach((p, i) => { for (const q of [p[0], p[p.length - 1]]) { const a = ends.get(k(q)) || []; a.push(i); ends.set(k(q), a); } });
  const alive = paths.map(() => true);
  const out: P[][] = [];
  for (let i = 0; i < paths.length; i++) {
    if (!alive[i]) continue;
    alive[i] = false;
    let p = paths[i];
    for (let side = 0; side < 2; side++) {
      for (;;) {
        const e = p[p.length - 1], lst = ends.get(k(e))!;
        if (lst.length !== 2) break;
        const j = lst[0] === i || !alive[lst[0]] ? lst[1] : lst[0];
        if (!alive[j] || j === i) break;
        alive[j] = false;
        let q = paths[j];
        if (k(q[0]) !== k(e)) q = [...q].reverse();
        p = p.concat(q.slice(1));
        if (k(p[0]) === k(p[p.length - 1])) break;
      }
      p = [...p].reverse();
    }
    out.push(p);
  }
  return out;
}

function rdp(p: P[], tol: number): P[] {
  if (p.length < 3) return p;
  const keep = new Uint8Array(p.length);
  keep[0] = keep[p.length - 1] = 1;
  const st: [number, number][] = [[0, p.length - 1]];
  while (st.length) {
    const [a, c] = st.pop()!;
    const [ax, ay] = p[a], [cx, cy] = p[c];
    const dx = cx - ax, dy = cy - ay, L = Math.hypot(dx, dy) || 1;
    let best = -1, bi = -1;
    for (let i = a + 1; i < c; i++) {
      const d = L > 1e-9 ? Math.abs(dy * (p[i][0] - ax) - dx * (p[i][1] - ay)) / L : Math.hypot(p[i][0] - ax, p[i][1] - ay);
      if (d > best) { best = d; bi = i; }
    }
    if (best > tol) { keep[bi] = 1; st.push([a, bi], [bi, c]); }
  }
  return p.filter((_, i) => keep[i]);
}

/** Geschlossene Linie: am weitesten entfernten Punkt teilen, damit der Start keine falsche Ecke wird */
function rdpClosed(p: P[], tol: number): P[] {
  let far = 0, fd = -1;
  for (let i = 1; i < p.length - 1; i++) { const d = Math.hypot(p[i][0] - p[0][0], p[i][1] - p[0][1]); if (d > fd) { fd = d; far = i; } }
  const a = rdp(p.slice(0, far + 1), tol), c = rdp(p.slice(far), tol);
  return a.concat(c.slice(1));
}

/** Abstand zum Hintergrund (Chamfer 3-4, Einheit 1/3 Pixel) */
function chamfer(b: Uint8Array, w: number, h: number): Uint16Array {
  const d = new Uint16Array(b.length);
  const INF = 65000;
  for (let i = 0; i < b.length; i++) d[i] = b[i] ? INF : 0;
  for (let y = 1; y < h - 1; y++) for (let x = 1; x < w - 1; x++) {
    const i = y * w + x; if (!d[i]) continue;
    d[i] = Math.min(d[i], d[i - 1] + 3, d[i - w] + 3, d[i - w - 1] + 4, d[i - w + 1] + 4);
  }
  for (let y = h - 2; y > 0; y--) for (let x = w - 2; x > 0; x--) {
    const i = y * w + x; if (!d[i]) continue;
    d[i] = Math.min(d[i], d[i + 1] + 3, d[i + w] + 3, d[i + w + 1] + 4, d[i + w - 1] + 4);
  }
  return d;
}

/** Dicke, gefüllte Flächen finden, als Umrisse zurückgeben und aus b entfernen */
function solids(b: Uint8Array, w: number, h: number): P[][] {
  const d = chamfer(b, w, h);
  // typische halbe Strichbreite: Median des Abstands auf den Kämmen (lokale Maxima)
  const ridge: number[] = [];
  for (let y = 1; y < h - 1; y++) for (let x = 1; x < w - 1; x++) {
    const i = y * w + x, v = d[i];
    if (v && v >= d[i - 1] && v >= d[i + 1] && v >= d[i - w] && v >= d[i + w]) ridge.push(v);
    if (ridge.length > 400000) break;
  }
  if (!ridge.length) return [];
  ridge.sort((a, c) => a - c);
  const hw = ridge[ridge.length >> 1];
  const T = Math.max(3 * hw, 6 * 3); // mindestens 12 px dick
  // Kern (d ≥ T) mit seinem Radius wieder auffüllen → ganze Fläche
  const R = new Int32Array(b.length);
  let any = false;
  for (let i = 0; i < b.length; i++) if (d[i] >= T) { R[i] = d[i]; any = true; }
  if (!any) return [];
  for (let y = 1; y < h - 1; y++) for (let x = 1; x < w - 1; x++) {
    const i = y * w + x;
    R[i] = Math.max(R[i], R[i - 1] - 3, R[i - w] - 3, R[i - w - 1] - 4, R[i - w + 1] - 4);
  }
  for (let y = h - 2; y > 0; y--) for (let x = w - 2; x > 0; x--) {
    const i = y * w + x;
    R[i] = Math.max(R[i], R[i + 1] - 3, R[i + w] - 3, R[i + w + 1] - 4, R[i + w - 1] - 4);
  }
  const m = new Uint8Array(b.length);
  for (let i = 0; i < b.length; i++) if (b[i] && R[i] > 0) m[i] = 1;
  // Ecken nachfüllen: die Kreise der Rekonstruktion erreichen rechte Winkel nicht ganz
  const grow = Math.ceil(T / 3 * 0.5) + 1;
  let front: number[] = [];
  for (let i = 0; i < b.length; i++) if (m[i]) front.push(i);
  const off8 = [-w - 1, -w, -w + 1, -1, 1, w - 1, w, w + 1];
  for (let k = 0; k < grow && front.length; k++) {
    const nx: number[] = [];
    for (const i of front) for (const o of off8) { const j = i + o; if (b[j] && !m[j]) { m[j] = 1; nx.push(j); } }
    front = nx;
  }
  const loops = contours(m, w, h).map((l) => rdpClosed(l, 1.0)).filter((l) => l.length >= 4);
  for (let i = 0; i < b.length; i++) if (m[i]) b[i] = 0;
  return loops;
}

/** Umrisse einer Maske entlang der Pixelkanten (geschlossen, erster = letzter Punkt) */
function contours(m: Uint8Array, w: number, h: number): P[][] {
  const W1 = w + 1;
  const out = new Map<number, number[]>();
  const add = (a: number, c: number) => { const l = out.get(a); if (l) l.push(c); else out.set(a, [c]); };
  for (let y = 1; y < h - 1; y++) for (let x = 1; x < w - 1; x++) {
    const i = y * w + x; if (!m[i]) continue;
    const tl = y * W1 + x, tr = tl + 1, bl = tl + W1, br = bl + 1;
    if (!m[i - w]) add(tl, tr);
    if (!m[i + 1]) add(tr, br);
    if (!m[i + w]) add(br, bl);
    if (!m[i - 1]) add(bl, tl);
  }
  const loops: P[][] = [];
  const pt = (c: number): P => [c % W1, Math.floor(c / W1)];
  for (const [start] of out) {
    let l = out.get(start);
    while (l && l.length) {
      const loop: P[] = [pt(start)];
      let cur = start;
      for (let guard = 0; guard < 1e7; guard++) {
        const nx = out.get(cur);
        if (!nx || !nx.length) break;
        const n = nx.pop()!;
        loop.push(pt(n));
        cur = n;
        if (cur === start) break;
      }
      if (loop.length > 4) loops.push(loop);
      l = out.get(start);
    }
  }
  return loops;
}

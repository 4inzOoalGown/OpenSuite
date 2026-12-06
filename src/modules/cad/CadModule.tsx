import { useCallback, useEffect, useRef, useState } from 'react';
import { Icon } from '../../suite/icons';
import { moduleSettings, setModuleSettings } from '../../suite/settings';
import { saveBlob } from '../shared/save';
import { angleOf, trackSnap, arcEnd, bounds, deg, dimGeo, dist, findSnap, fmtLen, fromDrawing, hitDist, newDoc, parseInput, rotate, segments, toDrawing, transform, uid, type Doc, type Ent, type Pt, type Snap } from './model';

type Tool = 'select' | 'line' | 'poly' | 'rect' | 'circle' | 'arc' | 'text' | 'dim' | 'move' | 'copy' | 'rotate' | 'measure';
const TOOLS: [Tool, string, string][] = [
  ['select', 'Auswahl', 'Esc'], ['line', 'Linie', 'L'], ['poly', 'Polylinie', 'P'], ['rect', 'Rechteck', 'R'], ['circle', 'Kreis', 'C'], ['arc', 'Bogen', 'A'],
  ['text', 'Text', 'T'], ['dim', 'Bemassung', 'D'], ['move', 'Verschieben', 'M'], ['copy', 'Kopieren', 'K'], ['rotate', 'Drehen', 'O'], ['measure', 'Messen', 'I'],
];
const HELP: Record<Tool, string[]> = {
  select: ['Element anklicken (Shift = dazu), Rahmen aufziehen, Entf löscht'],
  line: ['Startpunkt', 'Nächster Punkt (Länge tippen + Enter, Esc beendet)'],
  poly: ['Startpunkt', 'Nächster Punkt (Enter oder Doppelklick beendet, „s“ = schliessen)'],
  rect: ['Erste Ecke', 'Gegenecke (oder Breite;Höhe tippen, z. B. „4000;3000“ mit @)'],
  circle: ['Mittelpunkt', 'Radius (klicken oder tippen)'],
  arc: ['Mittelpunkt', 'Startpunkt (bestimmt den Radius)', 'Endpunkt (gegen den Uhrzeigersinn)'],
  text: ['Einfügepunkt klicken (Text rechts eingeben)'],
  dim: ['Erster Punkt', 'Zweiter Punkt', 'Lage der Masslinie'],
  move: ['Basispunkt', 'Zielpunkt'], copy: ['Basispunkt', 'Zielpunkt (mehrfach, Esc beendet)'], rotate: ['Drehpunkt', 'Winkel (klicken oder Grad tippen)'],
  measure: ['Erster Punkt', 'Zweiter Punkt'],
};

export default function CadModule() {
  const saved = moduleSettings<{ doc: Doc | null }>('cad', { doc: null });
  const [doc, setDocState] = useState<Doc>(saved.doc && saved.doc.ents ? saved.doc : newDoc());
  const docRef = useRef(doc); docRef.current = doc;
  const past = useRef<Doc[]>([]), future = useRef<Doc[]>([]);
  const [tool, setToolState] = useState<Tool>('select');
  const toolRef = useRef<Tool>('select'); toolRef.current = tool;
  const tmp = useRef<Pt[]>([]);
  const [sel, setSel] = useState<Set<string>>(new Set());
  const selRef = useRef(sel); selRef.current = sel;
  const [opts, setOpts] = useState({ snap: true, ortho: false, grid: 0 });
  const optsRef = useRef(opts); optsRef.current = opts;
  const [cmd, setCmd] = useState('');
  const [status, setStatus] = useState('');
  const [text, setText] = useState('Text');
  const [step, setStep] = useState(0);
  const [msg, setMsg] = useState('');
  const cv = useRef<HTMLCanvasElement>(null);
  const view = useRef({ cx: 5000, cy: 3000, s: 0.08 });
  const mouse = useRef<Pt>({ x: 0, y: 0 }), screenM = useRef({ x: 0, y: 0 });
  const snap = useRef<Snap | null>(null);
  const drag = useRef<{ kind: 'pan' | 'box'; sx: number; sy: number; vx?: number; vy?: number } | null>(null);
  const shift = useRef(false);
  const cmdRef = useRef<HTMLInputElement>(null);

  const setDoc = useCallback((d: Doc, undoable = true) => {
    if (undoable) { past.current.push(docRef.current); if (past.current.length > 100) past.current.shift(); future.current = []; }
    docRef.current = d; setDocState(d);
  }, []);
  useEffect(() => { const t = setTimeout(() => setModuleSettings('cad', { doc: doc.ents.length < 20000 ? doc : null }), 600); return () => clearTimeout(t); }, [doc]);
  const setTool = (t: Tool) => { tmp.current = []; setStep(0); setToolState(t); if (!['move', 'copy', 'rotate', 'select'].includes(t)) setSel(new Set()); setStatus(''); };

  // ---------- Umrechnung ----------
  const W = () => cv.current!.clientWidth, H = () => cv.current!.clientHeight;
  const toS = (p: Pt) => ({ x: (p.x - view.current.cx) * view.current.s + W() / 2, y: H() / 2 - (p.y - view.current.cy) * view.current.s });
  const toW = (x: number, y: number): Pt => ({ x: (x - W() / 2) / view.current.s + view.current.cx, y: (H() / 2 - y) / view.current.s + view.current.cy });
  const layerOf = (n: string) => docRef.current.layers.find((l) => l.name === n);

  // ---------- Zeichnen ----------
  const draw = useCallback(() => {
    const c = cv.current; if (!c) return;
    const dpr = devicePixelRatio || 1, w = c.clientWidth, h = c.clientHeight;
    if (c.width !== w * dpr || c.height !== h * dpr) { c.width = w * dpr; c.height = h * dpr; }
    const g = c.getContext('2d')!;
    g.setTransform(dpr, 0, 0, dpr, 0, 0);
    g.fillStyle = '#16191d'; g.fillRect(0, 0, w, h);
    const s = view.current.s;
    // Raster
    const stepW = Math.pow(10, Math.ceil(Math.log10(25 / s)));
    g.strokeStyle = 'rgba(255,255,255,0.05)'; g.lineWidth = 1; g.beginPath();
    const tl = toW(0, 0), br = toW(w, h);
    for (let x = Math.floor(tl.x / stepW) * stepW; x < br.x; x += stepW) { const X = toS({ x, y: 0 }).x; g.moveTo(X, 0); g.lineTo(X, h); }
    for (let y = Math.floor(br.y / stepW) * stepW; y < tl.y; y += stepW) { const Y = toS({ x: 0, y }).y; g.moveTo(0, Y); g.lineTo(w, Y); }
    g.stroke();
    const o = toS({ x: 0, y: 0 }); g.strokeStyle = 'rgba(255,90,90,.6)'; g.beginPath(); g.moveTo(o.x, o.y); g.lineTo(o.x + 30, o.y); g.stroke(); g.strokeStyle = 'rgba(90,220,120,.6)'; g.beginPath(); g.moveTo(o.x, o.y); g.lineTo(o.x, o.y - 30); g.stroke();

    const paint = (e: Ent, color: string, dash = false) => {
      g.strokeStyle = color; g.fillStyle = color; g.lineWidth = dash ? 1.5 : 1.2; g.setLineDash(dash ? [6, 4] : []);
      g.beginPath();
      if (e.t === 'line' || e.t === 'poly') { for (const [a, b] of segments(e)) { const A = toS(a), B = toS(b); g.moveTo(A.x, A.y); g.lineTo(B.x, B.y); } }
      if (e.t === 'circle') { const C = toS(e.c); g.arc(C.x, C.y, e.r * s, 0, Math.PI * 2); }
      if (e.t === 'arc') { const C = toS(e.c); g.arc(C.x, C.y, e.r * s, -(e.a0 * Math.PI) / 180, -(e.a1 * Math.PI) / 180, true); }
      if (e.t === 'dim') { const d = dimGeo(e); for (const [a, b] of d.lines) { const A = toS(a), B = toS(b); g.moveTo(A.x, A.y); g.lineTo(B.x, B.y); } g.stroke(); txt(d.text.p, docRef.current.textH * 0.8, d.text.s, d.text.rot, true); return; }
      g.stroke();
      if (e.t === 'text') txt(e.p, e.h, e.s, e.rot, false);
    };
    const txt = (p: Pt, hh: number, str: string, rot: number, center: boolean) => {
      const P = toS(p), px = hh * s;
      if (px < 2) return;
      g.save(); g.translate(P.x, P.y); g.rotate((-rot * Math.PI) / 180); g.font = `${px}px Arial`; g.textAlign = center ? 'center' : 'left'; g.textBaseline = center ? 'bottom' : 'alphabetic';
      g.setLineDash([]); g.fillText(str, 0, 0); g.restore();
    };
    for (const e of docRef.current.ents) {
      const L = layerOf(e.layer); if (L && !L.visible) continue;
      paint(e, selRef.current.has(e.id) ? '#4da3ff' : L?.color || '#ddd', selRef.current.has(e.id));
    }
    // Vorschau
    const m = snap.current?.p || mouse.current, t = toolRef.current, P = tmp.current, prev = (e: Ent) => paint(e, '#ffd166', true);
    const last = P[P.length - 1];
    if (t === 'line' && last) prev({ id: '', layer: '', t: 'line', a: last, b: m });
    if (t === 'poly' && last) prev({ id: '', layer: '', t: 'poly', pts: [...P, m], closed: false });
    if (t === 'rect' && last) prev({ id: '', layer: '', t: 'poly', pts: [last, { x: m.x, y: last.y }, m, { x: last.x, y: m.y }], closed: true });
    if (t === 'circle' && last) prev({ id: '', layer: '', t: 'circle', c: last, r: dist(last, m) });
    if (t === 'arc' && P.length === 1) prev({ id: '', layer: '', t: 'line', a: P[0], b: m });
    if (t === 'arc' && P.length === 2) prev({ id: '', layer: '', t: 'arc', c: P[0], r: dist(P[0], P[1]), a0: angleOf(P[0], P[1]), a1: angleOf(P[0], m) });
    if (t === 'dim' && P.length === 1) prev({ id: '', layer: '', t: 'line', a: P[0], b: m });
    if (t === 'dim' && P.length === 2) prev({ id: '', layer: '', t: 'dim', a: P[0], b: P[1], off: offOf(P[0], P[1], m) });
    if (t === 'measure' && last) prev({ id: '', layer: '', t: 'line', a: last, b: m });
    if ((t === 'move' || t === 'copy') && last) { const dx = m.x - last.x, dy = m.y - last.y; for (const e of docRef.current.ents) if (selRef.current.has(e.id)) prev(transform(e, (p) => ({ x: p.x + dx, y: p.y + dy }))); }
    if (t === 'rotate' && last) { const a = angleOf(last, m); for (const e of docRef.current.ents) if (selRef.current.has(e.id)) prev(transform(e, (p) => rotate(p, last, a), a)); prev({ id: '', layer: '', t: 'line', a: last, b: m }); }
    g.setLineDash([]);
    // Fangsymbol
    if (snap.current && snap.current.kind !== 'grid') {
      const S = toS(snap.current.p); g.strokeStyle = '#ffd166'; g.lineWidth = 1.5; g.beginPath();
      const k = snap.current.kind;
      if (k === 'end') g.rect(S.x - 5, S.y - 5, 10, 10);
      else if (k === 'mid') { g.moveTo(S.x, S.y - 6); g.lineTo(S.x + 6, S.y + 5); g.lineTo(S.x - 6, S.y + 5); g.closePath(); }
      else if (k === 'center' || k === 'quad') g.arc(S.x, S.y, 6, 0, 7);
      else if (k === 'par') {
        // Bezugslinie hervorheben, Ausrichtung gestrichelt, Hinweis am Cursor
        g.save(); g.setLineDash([6, 4]); g.strokeStyle = 'rgba(255,209,102,.8)';
        for (const [a, b] of snap.current.guide || []) { const A = toS(a), B = toS(b); g.moveTo(A.x, A.y); g.lineTo(B.x, B.y); }
        g.stroke(); g.restore(); g.beginPath();
        g.moveTo(S.x - 6, S.y + 4); g.lineTo(S.x + 2, S.y - 6); g.moveTo(S.x - 2, S.y + 6); g.lineTo(S.x + 6, S.y - 4);
        if (snap.current.label) { g.font = '12px system-ui'; g.fillStyle = '#ffd166'; g.fillText(snap.current.label, S.x + 12, S.y - 10); }
      }
      else { g.moveTo(S.x - 5, S.y - 5); g.lineTo(S.x + 5, S.y + 5); g.moveTo(S.x + 5, S.y - 5); g.lineTo(S.x - 5, S.y + 5); }
      g.stroke();
    }
    // Rahmenauswahl
    if (drag.current?.kind === 'box') { const d = drag.current; g.strokeStyle = '#4da3ff'; g.fillStyle = 'rgba(77,163,255,.08)'; g.setLineDash([4, 3]); g.fillRect(d.sx, d.sy, screenM.current.x - d.sx, screenM.current.y - d.sy); g.strokeRect(d.sx, d.sy, screenM.current.x - d.sx, screenM.current.y - d.sy); g.setLineDash([]); }
    // Fadenkreuz
    const M = screenM.current; g.strokeStyle = 'rgba(255,255,255,.35)'; g.lineWidth = 1; g.beginPath(); g.moveTo(M.x - 14, M.y); g.lineTo(M.x + 14, M.y); g.moveTo(M.x, M.y - 14); g.lineTo(M.x, M.y + 14); g.stroke();
  }, []);
  const offOf = (a: Pt, b: Pt, m: Pt) => { const dx = b.x - a.x, dy = b.y - a.y, L = Math.hypot(dx, dy) || 1; return ((m.x - a.x) * -dy + (m.y - a.y) * dx) / L; };
  useEffect(() => { draw(); }, [doc, sel, tool, opts, draw]);
  useEffect(() => { const ro = new ResizeObserver(() => draw()); if (cv.current) ro.observe(cv.current); return () => ro.disconnect(); }, [draw]);

  const fit = useCallback(() => {
    const b = bounds(docRef.current.ents.filter((e) => layerOf(e.layer)?.visible !== false));
    if (!b || !cv.current) return;
    // Pläne in Metern sind nur wenige Einheiten gross: Mindestgrösse nur gegen Division durch null
    const span = Math.max(b.max.x - b.min.x, b.max.y - b.min.y) || 100;
    const w = Math.max(b.max.x - b.min.x, span / 1000), h = Math.max(b.max.y - b.min.y, span / 1000);
    view.current = { cx: (b.min.x + b.max.x) / 2, cy: (b.min.y + b.max.y) / 2, s: Math.min(W() / w, H() / h) * 0.9 };
    draw();
  }, [draw]);
  useEffect(() => { setTimeout(fit, 50); }, []);

  // ---------- Punkte setzen ----------
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  const add = (e: Record<string, any>) => ({ id: uid(), layer: docRef.current.cur, ...e } as Ent);
  function point(p: Pt) {
    const t = toolRef.current, P = tmp.current, d = docRef.current;
    if (layerOf(d.cur)?.locked && !['select', 'measure', 'move', 'copy', 'rotate'].includes(t)) { setStatus(`Layer „${d.cur}“ ist gesperrt`); return; }
    const push = (...es: Ent[]) => setDoc({ ...d, ents: [...d.ents, ...es] });
    switch (t) {
      case 'line': if (P.length) push(add({ t: 'line', a: P[P.length - 1], b: p })); tmp.current = [p]; break;
      case 'poly': tmp.current = [...P, p]; break;
      case 'rect': if (!P.length) tmp.current = [p]; else { push(add({ t: 'poly', pts: [P[0], { x: p.x, y: P[0].y }, p, { x: P[0].x, y: p.y }], closed: true })); tmp.current = []; } break;
      case 'circle': if (!P.length) tmp.current = [p]; else { push(add({ t: 'circle', c: P[0], r: dist(P[0], p) })); tmp.current = []; } break;
      case 'arc': if (P.length < 2) tmp.current = [...P, p]; else { push(add({ t: 'arc', c: P[0], r: dist(P[0], P[1]), a0: angleOf(P[0], P[1]), a1: angleOf(P[0], p) })); tmp.current = []; } break;
      case 'text': if (text.trim()) push(add({ t: 'text', p, h: d.textH, s: text, rot: 0, layer: d.cur })); break;
      case 'dim': if (P.length < 2) tmp.current = [...P, p]; else { push(add({ t: 'dim', a: P[0], b: P[1], off: offOf(P[0], P[1], p) })); tmp.current = []; } break;
      case 'measure': if (!P.length) tmp.current = [p]; else { const L = dist(P[0], p); setStatus(`Abstand ${fmtLen(L)} mm · ΔX ${fmtLen(p.x - P[0].x)} · ΔY ${fmtLen(p.y - P[0].y)} · Winkel ${angleOf(P[0], p).toFixed(1)}°`); tmp.current = []; } break;
      case 'move': case 'copy': {
        if (!selRef.current.size) { setStatus('Zuerst Elemente auswählen (Werkzeug Auswahl)'); return; }
        if (!P.length) { tmp.current = [p]; break; }
        const dx = p.x - P[0].x, dy = p.y - P[0].y, f = (q: Pt) => ({ x: q.x + dx, y: q.y + dy });
        if (t === 'move') { setDoc({ ...d, ents: d.ents.map((e) => (selRef.current.has(e.id) ? transform(e, f) : e)) }); tmp.current = []; }
        else { push(...d.ents.filter((e) => selRef.current.has(e.id)).map((e) => ({ ...transform(e, f), id: uid() }))); }
        break;
      }
      case 'rotate': {
        if (!selRef.current.size) { setStatus('Zuerst Elemente auswählen'); return; }
        if (!P.length) { tmp.current = [p]; break; }
        doRotate(P[0], angleOf(P[0], p)); break;
      }
    }
    setStep(tmp.current.length);
    draw();
  }
  function doRotate(c: Pt, a: number) { const d = docRef.current; setDoc({ ...d, ents: d.ents.map((e) => (selRef.current.has(e.id) ? transform(e, (q) => rotate(q, c, a), a) : e)) }); tmp.current = []; setStep(0); }
  function finish() {
    const t = toolRef.current, P = tmp.current, d = docRef.current;
    if (t === 'poly' && P.length >= 2) setDoc({ ...d, ents: [...d.ents, add({ t: 'poly', pts: P, closed: false })] });
    tmp.current = []; setStep(0); draw();
  }
  function submitCmd() {
    const s = cmd.trim(); setCmd('');
    const t = toolRef.current, P = tmp.current, last = P[P.length - 1] || null;
    if (!s) { finish(); return; }
    if (t === 'poly' && /^s$/i.test(s) && P.length > 2) { const d = docRef.current; setDoc({ ...d, ents: [...d.ents, add({ t: 'poly', pts: P, closed: true })] }); tmp.current = []; setStep(0); return; }
    if (t === 'circle' && last && /^[\d.,]+$/.test(s)) { const r = Number(s.replace(',', '.')); point({ x: last.x + r, y: last.y }); return; }
    if (t === 'rotate' && last && /^-?[\d.,]+$/.test(s)) { doRotate(last, Number(s.replace(',', '.'))); return; }
    const p = parseInput(s, t === 'rect' && last ? last : last, mouse.current);
    if (p) point(p); else setStatus(`Eingabe „${s}“ nicht verstanden. Beispiele: 4500 · 4500<90 · @1000;500 · 0;0`);
  }

  // ---------- Maus ----------
  const world = (e: React.MouseEvent) => { const r = cv.current!.getBoundingClientRect(); screenM.current = { x: e.clientX - r.left, y: e.clientY - r.top }; return toW(e.clientX - r.left, e.clientY - r.top); };
  function onMove(e: React.MouseEvent) {
    let p = world(e);
    if (drag.current?.kind === 'pan') { const d = drag.current; view.current.cx = d.vx! - (screenM.current.x - d.sx) / view.current.s; view.current.cy = d.vy! + (screenM.current.y - d.sy) / view.current.s; draw(); return; }
    const P = tmp.current, last = P[P.length - 1];
    if ((optsRef.current.ortho || e.shiftKey) && last && toolRef.current !== 'select') p = Math.abs(p.x - last.x) > Math.abs(p.y - last.y) ? { x: p.x, y: last.y } : { x: last.x, y: p.y };
    mouse.current = p;
    snap.current = toolRef.current === 'select' && !drag.current ? null : findSnap(docRef.current.ents.filter((x) => layerOf(x.layer)?.visible !== false), p, 10 / view.current.s, { snap: optsRef.current.snap, grid: optsRef.current.grid });
    if (snap.current && (optsRef.current.ortho || e.shiftKey) && last && snap.current.kind === 'grid') snap.current = null;
    // Parallel-Fang: Linie/Polylinie/Messen parallel zu vorhandenen Linien, gleich lang oder bündig
    if (optsRef.current.snap && last && (!snap.current || snap.current.kind === 'grid') && ['line', 'poly', 'measure'].includes(toolRef.current)) {
      const tr = trackSnap(docRef.current.ents.filter((x) => layerOf(x.layer)?.visible !== false), last, p, 10 / view.current.s);
      if (tr) snap.current = tr;
    }
    const c = snap.current?.p || p;
    setStatusXY(c, last);
    draw();
  }
  const [xy, setXY] = useState('');
  const setStatusXY = (c: Pt, last?: Pt) => setXY(`X ${fmtLen(c.x)}  Y ${fmtLen(c.y)}${last ? `   L ${fmtLen(dist(last, c))}  ∠ ${angleOf(last, c).toFixed(1)}°` : ''}`);
  function onDown(e: React.MouseEvent) {
    cv.current?.focus();
    const r = cv.current!.getBoundingClientRect(), sx = e.clientX - r.left, sy = e.clientY - r.top;
    if (e.button === 1 || e.button === 2) { drag.current = { kind: 'pan', sx, sy, vx: view.current.cx, vy: view.current.cy }; e.preventDefault(); return; }
    if (e.button !== 0) return;
    if (toolRef.current === 'select') {
      const p = world(e), tol = 7 / view.current.s;
      const hit = docRef.current.ents.filter((x) => layerOf(x.layer)?.visible !== false).map((x) => ({ x, d: hitDist(x, p) })).filter((h) => h.d < tol).sort((a, b) => a.d - b.d)[0];
      if (hit) { const n = new Set(e.shiftKey ? selRef.current : []); n.has(hit.x.id) && e.shiftKey ? n.delete(hit.x.id) : n.add(hit.x.id); setSel(n); return; }
      drag.current = { kind: 'box', sx, sy };
      if (!e.shiftKey) setSel(new Set());
      return;
    }
    onMove(e); // Position und Fang genau an der Klickstelle (auch ohne vorherige Mausbewegung, z. B. Touch)
    point(snap.current?.p || mouse.current);
  }
  function onUp() {
    const d = drag.current; drag.current = null;
    if (d?.kind === 'box') {
      const a = toW(d.sx, d.sy), b = toW(screenM.current.x, screenM.current.y);
      const x0 = Math.min(a.x, b.x), x1 = Math.max(a.x, b.x), y0 = Math.min(a.y, b.y), y1 = Math.max(a.y, b.y);
      if (Math.abs(d.sx - screenM.current.x) > 3) {
        const n = new Set(selRef.current);
        for (const e of docRef.current.ents) { const bb = bounds([e]); if (bb && layerOf(e.layer)?.visible !== false && bb.min.x >= x0 && bb.max.x <= x1 && bb.min.y >= y0 && bb.max.y <= y1) n.add(e.id); }
        setSel(n);
      }
      draw();
    }
  }
  function onWheel(e: React.WheelEvent) {
    const before = world(e), k = Math.pow(1.0015, -e.deltaY);
    view.current.s = Math.max(1e-5, Math.min(1000, view.current.s * k));
    const after = toW(screenM.current.x, screenM.current.y);
    view.current.cx += before.x - after.x; view.current.cy += before.y - after.y;
    draw();
  }

  // ---------- Tastatur ----------
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      const typing = e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement || e.target instanceof HTMLSelectElement;
      if (e.key === 'Shift') shift.current = true;
      if (typing && e.target !== cmdRef.current) return;
      if (e.ctrlKey && e.key.toLowerCase() === 'z') { e.preventDefault(); const p = past.current.pop(); if (p) { future.current.push(docRef.current); docRef.current = p; setDocState(p); } return; }
      if (e.ctrlKey && e.key.toLowerCase() === 'y') { e.preventDefault(); const f = future.current.pop(); if (f) { past.current.push(docRef.current); docRef.current = f; setDocState(f); } return; }
      if (e.ctrlKey && e.key.toLowerCase() === 'a') { e.preventDefault(); setSel(new Set(docRef.current.ents.map((x) => x.id))); return; }
      if (e.key === 'Escape') { if (tmp.current.length) { if (toolRef.current === 'poly') finish(); else { tmp.current = []; setStep(0); } } else { setTool('select'); setSel(new Set()); } setCmd(''); draw(); return; }
      if (e.key === 'F8') { e.preventDefault(); setOpts((o) => ({ ...o, ortho: !o.ortho })); return; }
      if (e.key === 'F3') { e.preventDefault(); setOpts((o) => ({ ...o, snap: !o.snap })); return; }
      if (typing) return;
      if ((e.key === 'Delete' || e.key === 'Backspace') && selRef.current.size) { const d = docRef.current; setDoc({ ...d, ents: d.ents.filter((x) => !selRef.current.has(x.id)) }); setSel(new Set()); return; }
      if (e.key === 'Enter') { finish(); return; }
      if (/^[\d@<;.,-]$/.test(e.key) && toolRef.current !== 'select') { cmdRef.current?.focus(); return; }
      const t = TOOLS.find(([, , k]) => k.toLowerCase() === e.key.toLowerCase());
      if (t && !e.ctrlKey && !e.altKey) setTool(t[0]);
    };
    const up = (e: KeyboardEvent) => { if (e.key === 'Shift') shift.current = false; };
    addEventListener('keydown', key); addEventListener('keyup', up);
    return () => { removeEventListener('keydown', key); removeEventListener('keyup', up); };
  }, []);

  // ---------- Dateien ----------
  async function openDxf(f?: File) {
    if (!f) return;
    try {
      const { dxfToDrawing, dwgToDxf } = await import('../convert/engine/cad');
      if (/\.dwg$/i.test(f.name)) setMsg(`${f.name} wird gelesen …`);
      const dr = await dxfToDrawing(/\.dwg$/i.test(f.name) ? await dwgToDxf(new Uint8Array(await f.arrayBuffer())) : await f.text());
      const d = fromDrawing(dr, { ...newDoc(), layers: [] });
      if (!d.layers.length) d.layers.push({ name: '0', color: '#e8e9ea', visible: true, locked: false });
      d.cur = d.layers[0].name;
      // Texthöhe an die Zeichnung anpassen
      const b = bounds(d.ents); if (b) d.textH = Math.max(1, Math.round(Math.max(b.max.x - b.min.x, b.max.y - b.min.y) / 80));
      setDoc(d); setSel(new Set()); setMsg(`${f.name}: ${d.ents.length.toLocaleString('de-CH')} Elemente, ${d.layers.length} Layer`); setTimeout(fit, 30);
    } catch (e: any) { setMsg(String(e?.message || e)); }
  }
  async function exportAs(kind: 'dxf' | 'pdf' | 'svg') {
    const cad = await import('../convert/engine/cad');
    const vis = (e: Ent) => layerOf(e.layer)?.visible !== false;
    const dr = toDrawing(doc, vis);
    if (!dr.polys.length && !dr.circles.length && !dr.arcs.length && !dr.texts.length) return setMsg('Nichts zu speichern.');
    const blob = kind === 'dxf' ? new Blob([cad.writeDxf(dr)], { type: 'image/vnd.dxf' }) : kind === 'svg' ? new Blob([cad.drawingToSvg(dr)], { type: 'image/svg+xml' }) : new Blob([(await cad.drawingToPdf(dr)) as BlobPart], { type: 'application/pdf' });
    setMsg(await saveBlob(blob, `Zeichnung.${kind}`));
  }

  // ---------- Eigenschaften ----------
  const selEnts = doc.ents.filter((e) => sel.has(e.id));
  const one = selEnts.length === 1 ? selEnts[0] : null;
  const patch = (fn: (e: Ent) => Ent) => setDoc({ ...doc, ents: doc.ents.map((e) => (sel.has(e.id) ? fn(e) : e)) });
  const num = (v: string) => Number(v.replace(',', '.'));
  const info = (e: Ent): [string, string][] => {
    if (e.t === 'line') return [['Länge', fmtLen(dist(e.a, e.b)) + ' mm'], ['Winkel', angleOf(e.a, e.b).toFixed(1) + '°']];
    if (e.t === 'poly') { const L = segments(e).reduce((a, [p, q]) => a + dist(p, q), 0); let A = 0; if (e.closed) e.pts.forEach((p, i) => { const q = e.pts[(i + 1) % e.pts.length]; A += p.x * q.y - q.x * p.y; }); return [['Punkte', String(e.pts.length)], ['Länge', fmtLen(L) + ' mm'], ...(e.closed ? [['Fläche', (Math.abs(A) / 2 / 1e6).toFixed(3).replace('.', ',') + ' m²'] as [string, string]] : [])]; }
    if (e.t === 'circle') return [['Durchmesser', fmtLen(e.r * 2) + ' mm'], ['Fläche', (Math.PI * e.r * e.r / 1e6).toFixed(3).replace('.', ',') + ' m²']];
    if (e.t === 'arc') return [['Radius', fmtLen(e.r) + ' mm'], ['Winkel', `${e.a0.toFixed(1)}° → ${e.a1.toFixed(1)}°`]];
    if (e.t === 'dim') return [['Mass', fmtLen(dimGeo(e).len) + ' mm']];
    return [];
  };

  return (
    <div className="cad">
      <div className="card cad-tools">
        {TOOLS.map(([t, l, k]) => <button key={t} className={'btn sm' + (tool === t ? ' pri' : '')} title={`${l} (${k})`} onClick={() => setTool(t)}>{l}</button>)}
        <span className="sep" />
        <label className="chk" title="F3"><input type="checkbox" checked={opts.snap} onChange={(e) => setOpts({ ...opts, snap: e.target.checked })} />Fang</label>
        <label className="chk" title="F8 oder Shift halten"><input type="checkbox" checked={opts.ortho} onChange={(e) => setOpts({ ...opts, ortho: e.target.checked })} />Ortho</label>
        <label className="mini">Raster <select value={opts.grid} onChange={(e) => setOpts({ ...opts, grid: +e.target.value })}>{[0, 10, 50, 100, 250, 500, 1000].map((g) => <option key={g} value={g}>{g ? g + ' mm' : 'aus'}</option>)}</select></label>
        <span className="sep" />
        <button className="btn sm" onClick={fit} title="Alles zeigen">Einpassen</button>
        <button className="btn sm" title="Rückgängig (Strg+Z)" onClick={() => { const p = past.current.pop(); if (p) { future.current.push(docRef.current); docRef.current = p; setDocState(p); } }}>↶</button>
        <button className="btn sm" title="Wiederholen (Strg+Y)" onClick={() => { const f = future.current.pop(); if (f) { past.current.push(docRef.current); docRef.current = f; setDocState(f); } }}>↷</button>
      </div>

      <div className="cad-body">
        <div className="cad-canvas-wrap">
          <canvas ref={cv} className="cad-canvas" tabIndex={0} onMouseMove={onMove} onMouseDown={onDown} onMouseUp={onUp} onWheel={onWheel} onDoubleClick={() => toolRef.current === 'poly' && finish()} onContextMenu={(e) => e.preventDefault()} onMouseLeave={() => { snap.current = null; draw(); }} />
          <div className="cad-cmd">
            <span className="cad-hint">{HELP[tool][Math.min(step, HELP[tool].length - 1)]}</span>
            <input ref={cmdRef} value={cmd} placeholder="Wert tippen: 4500 · 4500<90 · @1000;500 · x;y" onChange={(e) => setCmd(e.target.value)} onKeyDown={(e) => { if (e.key === 'Enter') { e.preventDefault(); submitCmd(); cv.current?.focus(); } }} />
            <span className="cad-xy">{xy}</span>
          </div>
          {status && <div className="cad-status">{status}</div>}
        </div>

        <aside className="card cad-side">
          <div className="row">
            <label className="btn sm"><Icon name="folder" />DXF/DWG öffnen<input type="file" hidden accept=".dxf,.dwg" onChange={(e) => { openDxf(e.target.files?.[0]); e.target.value = ''; }} /></label>
            <button className="btn sm" onClick={() => { if (!doc.ents.length || confirm('Neue Zeichnung? Die aktuelle wird verworfen (Strg+Z holt sie zurück).')) { setDoc(newDoc()); setSel(new Set()); } }}>Neu</button>
          </div>
          <div className="row"><button className="btn sm pri" onClick={() => exportAs('dxf')}><Icon name="download" />DXF</button><button className="btn sm" onClick={() => exportAs('pdf')}>PDF</button><button className="btn sm" onClick={() => exportAs('svg')}>SVG</button></div>
          {msg && <p className="hint" style={{ margin: 0 }}>{msg}</p>}

          <h3>Layer</h3>
          <div className="cad-layers">
            {doc.layers.map((l) => (
              <div key={l.name} className={'cad-layer' + (doc.cur === l.name ? ' on' : '')}>
                <input type="radio" checked={doc.cur === l.name} onChange={() => setDoc({ ...doc, cur: l.name }, false)} title="Aktueller Layer" />
                <input type="color" value={l.color} onChange={(e) => setDoc({ ...doc, layers: doc.layers.map((x) => (x.name === l.name ? { ...x, color: e.target.value } : x)) }, false)} />
                <span onClick={() => setDoc({ ...doc, cur: l.name }, false)}>{l.name}</span>
                <button title={l.visible ? 'Ausblenden' : 'Einblenden'} onClick={() => setDoc({ ...doc, layers: doc.layers.map((x) => (x.name === l.name ? { ...x, visible: !x.visible } : x)) }, false)}>{l.visible ? '◉' : '○'}</button>
                <button title={l.locked ? 'Entsperren' : 'Sperren'} onClick={() => setDoc({ ...doc, layers: doc.layers.map((x) => (x.name === l.name ? { ...x, locked: !x.locked } : x)) }, false)}>{l.locked ? '🔒' : '🔓'}</button>
              </div>
            ))}
            <div className="row"><input id="cad-new-layer" className="p3-name" placeholder="Neuer Layer" style={{ flex: 1, height: 28 }} onKeyDown={(e) => { const v = (e.target as HTMLInputElement).value.trim(); if (e.key === 'Enter' && v && !doc.layers.some((l) => l.name === v)) { setDoc({ ...doc, layers: [...doc.layers, { name: v, color: '#b48cff', visible: true, locked: false }], cur: v }); (e.target as HTMLInputElement).value = ''; } }} /></div>
          </div>

          {tool === 'text' && <label className="fld"><span>Text</span><input value={text} onChange={(e) => setText(e.target.value)} /></label>}
          <label className="fld"><span>Texthöhe (mm)</span><input type="number" value={doc.textH} onChange={(e) => setDoc({ ...doc, textH: Math.max(1, +e.target.value) }, false)} /></label>

          <h3>Auswahl {selEnts.length ? `(${selEnts.length})` : ''}</h3>
          {selEnts.length > 0 ? (<>
            <label className="fld"><span>Layer</span><select value={one ? one.layer : ''} onChange={(e) => patch((x) => ({ ...x, layer: e.target.value }))}>{!one && <option value="">…</option>}{doc.layers.map((l) => <option key={l.name}>{l.name}</option>)}</select></label>
            {one && info(one).map(([k, v]) => <div key={k} className="kv"><span>{k}</span><b>{v}</b></div>)}
            {one?.t === 'circle' && <label className="fld"><span>Radius (mm)</span><input type="number" value={+one.r.toFixed(3)} onChange={(e) => patch((x) => (x.t === 'circle' ? { ...x, r: Math.max(0.001, num(e.target.value)) } : x))} /></label>}
            {one?.t === 'text' && (<><label className="fld"><span>Text</span><input value={one.s} onChange={(e) => patch((x) => (x.t === 'text' ? { ...x, s: e.target.value } : x))} /></label>
              <div className="g2"><label className="fld"><span>Höhe</span><input type="number" value={one.h} onChange={(e) => patch((x) => (x.t === 'text' ? { ...x, h: Math.max(1, num(e.target.value)) } : x))} /></label><label className="fld"><span>Drehung °</span><input type="number" value={one.rot} onChange={(e) => patch((x) => (x.t === 'text' ? { ...x, rot: num(e.target.value) } : x))} /></label></div></>)}
            <button className="btn sm" onClick={() => { setDoc({ ...doc, ents: doc.ents.filter((x) => !sel.has(x.id)) }); setSel(new Set()); }}><Icon name="x" />Löschen (Entf)</button>
          </>) : <p className="muted" style={{ margin: 0, fontSize: 12.5 }}>Nichts ausgewählt.</p>}
          <details className="nas-help"><summary>Tasten</summary>
            <p>L Linie · P Polylinie · R Rechteck · C Kreis · A Bogen · T Text · D Bemassung · M Verschieben · K Kopieren · O Drehen · I Messen · Esc Abbrechen · Entf Löschen · Strg+Z/Y · F3 Fang · F8 Ortho (oder Shift halten) · Mausrad Zoom · rechte Maustaste Verschieben der Ansicht</p>
          </details>
        </aside>
      </div>
    </div>
  );
}

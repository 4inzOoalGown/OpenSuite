import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { api, isDesktop, parseError, type ArrangeResult, type Edit, type IcpResult, type Info, type MaterialOpts, type ObjectSummary, type Overhang, type PinOpts, type PrintOpts, type PrintReport, type Report, type Section, type Settings, type SplitPlan, type SplitResult, type V3 } from './api';
import { ExportDialog, OpenDialog, SettingsDialog } from './dialogs';
import { has, initialLang, translate, translateError, type Key, type Lang, type Tr } from './i18n';
import { angleDeg, dist, fmtCount, fmtDeg, fmtLen, fmtMs, fmtValue, parseMeshBuffer, parseOverlay, centredSection, sectionPlane, sectionRange, UNIT_MM, type Locale, type SectionState } from './model';
import { AnalysisPanel, MeasurePanel, ModifyPanel, ObjectPanel, PrintPanel, RepairPanel, type C, type LastChange, type Measure } from './panels';
import { ArrangePanel, DEFAULT_MATERIAL, DEFAULT_PINS, MaterialPanel, SplitPanel, splitText } from './prepare';
import { Confirm, Icon, Toasts, useSplitter, type ConfirmSpec, type Toast } from './ui';
import { OVERLAY_COLORS, Viewer, type ViewMode } from './viewer';

type Tab = 'object' | 'analysis' | 'repair' | 'modify' | 'measure' | 'print';
type Tool = 'select' | 'distance' | 'angle' | 'edge' | 'thickness' | 'faceToBed';
type Dlg = { k: 'open' } | { k: 'export' } | { k: 'settings' } | null;
type Menu = { x: number; y: number; id: number } | null;

const TOOLS: { k: Tool; key: string }[] = [
  { k: 'select', key: 'Esc' }, { k: 'distance', key: 'D' }, { k: 'angle', key: 'A' }, { k: 'edge', key: 'E' }, { k: 'thickness', key: 'T' }, { k: 'faceToBed', key: 'B' },
];
const TOOL_PATHS: Record<Tool, string> = {
  select: 'M4 2.5v10l2.8-2.6 1.9 4.1 1.6-.7-1.9-4h3.7z',
  distance: 'M2 5v6M14 5v6M2 8h12M4.5 6 2.5 8l2 2M11.5 6l2 2-2 2',
  angle: 'M2.5 13.5h11M2.5 13.5 10 3M7 13.5a4.5 4.5 0 0 0-1.6-3.4',
  edge: 'M3 13 13 3M3 13h0M13 3h0M1.8 11.8l2.4 2.4M11.8 1.8l2.4 2.4',
  thickness: 'M3 2v12M13 2v12M5 8h6M6.5 6.5 5 8l1.5 1.5M9.5 6.5 11 8l-1.5 1.5',
  faceToBed: 'M5 2.5h6v5H5zM8 9v3M6.5 10.5 8 12l1.5-1.5M1.5 14h13',
};
function ToolIcon({ k }: { k: Tool }) {
  return <svg className="ou-icon" viewBox="0 0 16 16" aria-hidden="true"><path d={TOOL_PATHS[k]} fill="none" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" strokeLinejoin="round" /></svg>;
}
const MODES: ViewMode[] = ['shaded', 'wireframe', 'xray'];
const DEFAULT_PRINT: PrintOpts = { min_wall_mm: 0.8, overhang_deg: 45, min_feature_mm: 0.4, build_mm: [220, 220, 250], max_overhang_percent: 10 };
const hexColor = (n: number) => `#${n.toString(16).padStart(6, '0')}`;

function applyTheme(theme: string) {
  if (theme === 'system') document.documentElement.removeAttribute('data-theme');
  else document.documentElement.setAttribute('data-theme', theme);
}
const isDark = (theme: string) => theme === 'dark' || (theme === 'system' && !!window.matchMedia?.('(prefers-color-scheme: dark)').matches);

function Brand() {
  return (
    <div className="om-brand">
      <svg viewBox="0 0 18 18" aria-hidden="true"><rect x="1.5" y="1.5" width="15" height="15" rx="3" fill="var(--ou-accent)" /><path d="M9 3.6 13.7 6.3v5.4L9 14.4 4.3 11.7V6.3z M9 3.6v10.8 M4.3 6.3l9.4 5.4 M13.7 6.3l-9.4 5.4" fill="none" stroke="var(--ou-accent-text)" strokeWidth="1.1" strokeLinejoin="round" /></svg>
      OpenMesh3D
    </div>
  );
}

export function App() {
  const [lang, setLangState] = useState<Lang>(initialLang);
  const [theme, setThemeState] = useState(() => localStorage.getItem('openmesh3d.theme') ?? 'system');
  const locale: Locale = lang === 'de' ? 'de-CH' : 'en-GB';
  const t: Tr = useCallback((k: Key, v?: Record<string, string | number>) => translate(lang, k, v), [lang]);
  const [info, setInfo] = useState<Info | null>(null);
  const [settings, setSettings] = useState<Settings | null>(null);
  const [objects, setObjects] = useState<ObjectSummary[]>([]);
  const [selId, setSelId] = useState<number | null>(null);
  const [detail, setDetail] = useState<ObjectSummary | null>(null);
  const [tab, setTab] = useState<Tab>('object');
  const [tool, setTool] = useState<Tool>('select');
  const [pending, setPending] = useState<V3[]>([]);
  const [measures, setMeasures] = useState<Measure[]>([]);
  const [reports, setReports] = useState<Record<number, { rev: number; report: Report }>>({});
  const [shown, setShown] = useState<Record<number, string[]>>({});
  const [lastChange, setLastChange] = useState<Record<number, LastChange>>({});
  const [busy, setBusy] = useState<string | null>(null);
  const [progress, setProgress] = useState<{ stage: string; fraction: number } | null>(null);
  const [lastOp, setLastOp] = useState<{ op: string; ms: number } | null>(null);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [confirm, setConfirm] = useState<ConfirmSpec | null>(null);
  const [dlg, setDlg] = useState<Dlg>(null);
  const [menu, setMenu] = useState<Menu>(null);
  const [shapeMenu, setShapeMenu] = useState(false);
  const [q, setQ] = useState('');
  const [mode, setMode] = useState<ViewMode>('shaded');
  const [glError, setGlError] = useState<string | null>(null);
  const [section, setSectionState] = useState<SectionState>({ on: false, axis: 'z', pos: 0, normal: [1, 0, 1] });
  const [sectionResult, setSectionResult] = useState<Section | null>(null);
  const [overhang, setOverhang] = useState<{ id: number; rev: number; r: Overhang } | null>(null);
  const [printOpts, setPrintOpts] = useState<PrintOpts>(DEFAULT_PRINT);
  const [printReport, setPrintReport] = useState<{ id: number; rev: number; r: PrintReport } | null>(null);
  const [material, setMaterial] = useState<MaterialOpts>(DEFAULT_MATERIAL);
  const [pins, setPins] = useState<PinOpts>(DEFAULT_PINS);
  const [usePins, setUsePins] = useState(false);
  const [plan, setPlan] = useState<{ key: string; p: SplitPlan } | null>(null);
  const [splitResult, setSplitResult] = useState<SplitResult | null>(null);
  const [arrangeResult, setArrangeResult] = useState<ArrangeResult | null>(null);
  const [icp, setIcp] = useState<IcpResult | null>(null);
  const [stat, setStat] = useState({ ms: 0, tris: 0, meshes: 0 });
  const [meshRevs, setMeshRevs] = useState('');
  const [sideW, sideHandle] = useSplitter(250, 180, 480, 'before', 'openmesh3d.side');
  const [inspW, inspHandle] = useSplitter(380, 300, 640, 'after', 'openmesh3d.insp');
  const hostRef = useRef<HTMLDivElement>(null);
  const labelsRef = useRef<HTMLDivElement>(null);
  const viewer = useRef<Viewer | null>(null);
  const loaded = useRef(new Map<number, number>());
  const down = useRef<{ x: number; y: number } | null>(null);
  const toastId = useRef(1);
  const searchRef = useRef<HTMLInputElement>(null);
  const V = () => viewer.current;

  const toast = useCallback((kind: Toast['kind'], title: string, text?: string) => {
    const id = toastId.current++;
    setToasts((l) => [...l.slice(-3), { id, kind, title, text }]);
    window.setTimeout(() => setToasts((l) => l.filter((x) => x.id !== id)), kind === 'error' ? 9000 : 4500);
  }, []);
  const tErr = useCallback((e: unknown) => translateError(lang, parseError(e), locale), [lang, locale]);
  const fail = useCallback((e: unknown) => toast('error', t('failed'), tErr(e)), [toast, t, tErr]);
  const c: C = useMemo(() => ({ t, tErr, locale, lang, toast, fail }), [t, tErr, locale, lang, toast, fail]);
  const setLang = (l: Lang) => { localStorage.setItem('openmesh3d.lang', l); setLangState(l); };
  const setTheme = (x: string) => { localStorage.setItem('openmesh3d.theme', x); setThemeState(x); };

  const sel = objects.find((o) => o.id === selId) ?? null;
  const units = info?.units ?? ['micron', 'millimeter', 'centimeter', 'meter', 'inch', 'foot'];

  useEffect(() => { document.documentElement.lang = lang === 'de' ? 'de-CH' : 'en-GB'; }, [lang]);
  const toolbarRef = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const el = toolbarRef.current;
    if (!el) return;
    const fit = () => {
      for (const level of ['0', '1', '2', '3', '4']) {
        el.dataset.compact = level;
        if (el.scrollWidth <= el.clientWidth + 1) break;
      }
    };
    fit();
    const ro = new ResizeObserver(fit);
    ro.observe(el);
    return () => ro.disconnect();
  }, [lang]);
  useEffect(() => {
    applyTheme(theme);
    V()?.setTheme(isDark(theme));
    const mq = window.matchMedia?.('(prefers-color-scheme: dark)');
    const f = () => V()?.setTheme(isDark(theme));
    mq?.addEventListener?.('change', f);
    return () => mq?.removeEventListener?.('change', f);
  }, [theme]);

  useEffect(() => {
    if (!hostRef.current || !labelsRef.current) return;
    try {
      const v = new Viewer(hostRef.current, labelsRef.current);
      v.setTheme(isDark(theme));
      viewer.current = v;
    } catch (e) {
      setGlError(String((e as Error)?.message ?? e));
    }
    const iv = window.setInterval(() => {
      const v = V();
      if (!v) return;
      setStat((s) => {
        const n = { ms: Math.round(v.lastRenderMs * 10) / 10, tris: v.triangles(), meshes: v.objects.size };
        return n.ms === s.ms && n.tris === s.tris && n.meshes === s.meshes ? s : n;
      });
    }, 500);
    return () => { window.clearInterval(iv); viewer.current?.dispose(); viewer.current = null; loaded.current.clear(); };
  }, []);

  const reload = useCallback(async () => {
    try {
      const [i, s, l] = await Promise.all([api.info(), api.settings(), api.objects()]);
      setInfo(i); setSettings(s); setPrintOpts(s.print); setMaterial(s.material); setObjects(l);
      setSelId((cur) => (cur !== null && l.some((o) => o.id === cur) ? cur : l[0]?.id ?? null));
    } catch (e) { fail(e); }
  }, [fail]);
  useEffect(() => { void reload(); }, []);

  useEffect(() => {
    if (!isDesktop()) return;
    let off: (() => void) | undefined;
    void import('@tauri-apps/api/event').then(({ listen }) => listen<{ stage: string; fraction: number }>('progress', (e) => setProgress(e.payload)).then((u) => { off = u; }));
    return () => off?.();
  }, []);

  useEffect(() => {
    const v = V();
    let firstLoad = loaded.current.size === 0;
    const ids = new Set(objects.map((o) => o.id));
    for (const id of [...loaded.current.keys()]) if (!ids.has(id)) { loaded.current.delete(id); v?.remove(id); }
    for (const o of objects) {
      if (loaded.current.get(o.id) === o.rev) { v?.setVisible(o.id, o.visible); continue; }
      loaded.current.set(o.id, o.rev);
      setShown((s) => (s[o.id]?.length ? { ...s, [o.id]: [] } : s));
      if (!v) continue;
      void api.meshBuffer(o.id).then((b) => {
        const mb = parseMeshBuffer(b);
        if (loaded.current.get(o.id) !== mb.rev) return;
        const cur = objects.find((x) => x.id === o.id);
        v.setMesh(o.id, mb, cur?.visible ?? true);
        v.setSelected(selRef.current);
        if (firstLoad || !v.userMoved) { v.fit(); firstLoad = false; }
        setMeshRevs([...loaded.current.entries()].map(([k, r]) => `${k}:${r}`).join(','));
      }, fail);
    }
    setMeshRevs([...loaded.current.entries()].filter(([k]) => V()?.objects.has(k)).map(([k, r]) => `${k}:${r}`).join(','));
  }, [objects]);

  const selRef = useRef<number | null>(null);
  useEffect(() => { selRef.current = selId; V()?.setSelected(selId); }, [selId]);
  useEffect(() => { V()?.setMode(mode); }, [mode]);

  useEffect(() => {
    if (selId === null) { setDetail(null); return; }
    let live = true;
    void api.object(selId).then((d) => { if (live) setDetail(d); }, () => {});
    return () => { live = false; };
  }, [selId, sel?.rev, sel?.name, sel?.unit]);

  const upsert = (o: ObjectSummary) => setObjects((l) => (l.some((x) => x.id === o.id) ? l.map((x) => (x.id === o.id ? o : x)) : [...l, o]));

  const timed = async <T,>(label: string, f: () => Promise<T>): Promise<T | undefined> => {
    if (busy) return undefined;
    setBusy(label); setProgress(null);
    const t0 = performance.now();
    try {
      const r = await f();
      setLastOp({ op: label, ms: performance.now() - t0 });
      return r;
    } catch (e) { fail(e); return undefined; } finally { setBusy(null); setProgress(null); }
  };

  const opLabel = (op: string) => {
    const alias: Record<string, Key> = { printability: 'printCheck', overhang: 'overhang', boolean: 'booleans', duplicate: 'duplicate', undo: 'undo', redo: 'redo', analyze: 'analyze', open: 'open' };
    if (has(`op.${op}`)) return t(`op.${op}` as Key);
    if (alias[op]) return t(alias[op]);
    return has(`shape.${op}`) ? t(`shape.${op}` as Key) : op;
  };

  const edit = async (op: string, f: () => Promise<Edit>, extra?: (e: Edit) => string | undefined) => {
    if (!sel) return;
    const id = sel.id;
    const e = await timed(op, f);
    if (!e) return;
    upsert(e.object);
    const ex = extra?.(e);
    setLastChange((m) => ({ ...m, [id]: { change: e.change, steps: e.steps, extra: ex } }));
    toast('ok', opLabel(op), ex ?? t('countsChange', { a: fmtCount(e.change.faces_before, locale), b: fmtCount(e.change.faces_after, locale), c: fmtCount(e.change.vertices_before, locale), d: fmtCount(e.change.vertices_after, locale) }));
  };

  const runAnalyze = async (id = sel?.id) => {
    if (id === undefined) return;
    const r = await timed('analyze', () => api.analyze(id));
    if (r) { setReports((m) => ({ ...m, [id]: { rev: r.rev, report: r.report } })); setObjects((l) => l.map((o) => (o.id === id ? { ...o, analyzed: true } : o))); }
  };

  const toggleOverlay = async (kind: string, on: boolean, id = sel?.id) => {
    const v = V();
    if (id === undefined) return;
    if (!on) { v?.setOverlay(id, kind, null); setShown((s) => ({ ...s, [id]: (s[id] ?? []).filter((k) => k !== kind) })); return; }
    setShown((s) => ({ ...s, [id]: [...(s[id] ?? []).filter((k) => k !== kind), kind] }));
    try {
      v?.setOverlay(id, kind, parseOverlay(await api.overlay(id, kind)));
    } catch (e) {
      setShown((s) => ({ ...s, [id]: (s[id] ?? []).filter((k) => k !== kind) }));
      fail(e);
    }
  };

  const clearHighlights = () => {
    for (const [id, kinds] of Object.entries(shown)) for (const k of kinds) V()?.setOverlay(Number(id), k, null);
    setShown({});
  };

  const openDone = (objs: ObjectSummary[], ms: number) => {
    setDlg(null);
    setObjects((l) => [...l, ...objs]);
    if (objs[0]) setSelId(objs[0].id);
    toast('ok', objs.length === 1 ? t('opened', { n: objs[0].name }) : t('opened.many', { n: objs.length }), t('loadMs', { ms: fmtMs(ms, locale) }));
    setLastOp({ op: 'open', ms });
  };

  const addShape = async (kind: string) => {
    setShapeMenu(false);
    const o = await timed(kind, () => api.addPrimitive(kind, 20));
    if (o) { upsert(o); setSelId(o.id); }
  };

  const removeObj = (o: ObjectSummary) => setConfirm({
    title: t('removeTitle', { n: o.name }), body: t('removeBody'), action: t('remove'), danger: true,
    run: () => void (async () => {
      try {
        await api.remove(o.id);
        setObjects((l) => l.filter((x) => x.id !== o.id));
        setMeasures((m) => m.filter((x) => x.object !== o.id));
        if (selId === o.id) setSelId(null);
        toast('ok', t('removed', { n: o.name }));
      } catch (e) { fail(e); }
    })(),
  });

  const setVisible = async (o: ObjectSummary, v: boolean) => {
    upsert({ ...o, visible: v });
    try { upsert(await api.setVisible(o.id, v)); } catch (e) { upsert(o); fail(e); }
  };

  const duplicate = async (o: ObjectSummary) => {
    const d = await timed('duplicate', () => api.duplicate(o.id));
    if (d) { upsert(d); setSelId(d.id); }
  };

  const undoRedo = async (redo: boolean) => {
    if (!sel) return;
    const r = await timed(redo ? 'redo' : 'undo', () => (redo ? api.redo(sel.id) : api.undo(sel.id)));
    if (!r) { api.objects().then(setObjects, () => {}); return; }
    if (r.objects) { setObjects(r.objects); setSelId(r.object.id); setSplitResult(null); setArrangeResult(null); } else upsert(r.object);
    toast('info', t(redo ? 'redone' : 'undone', { op: opLabel(r.label) }));
  };

  const pinArg = usePins ? pins : null;
  const planKey = sel ? JSON.stringify([sel.id, sel.rev, sel.unit, printOpts.build_mm, pinArg]) : '';
  const runPlan = async () => {
    if (!sel) return;
    const p = await timed('split', () => api.splitPlan(sel.id, printOpts.build_mm, pinArg));
    if (p) setPlan({ key: planKey, p });
  };

  const splitDone = (r: SplitResult | undefined) => {
    if (!r) return;
    const v = V();
    if (v) v.userMoved = false;
    setSectionState((s) => ({ ...s, on: false }));
    setPlan(null); setSplitResult(r); setObjects(r.objects); setSelId(r.created[0]);
    toast(r.pins && r.pins.placed < r.pins.wanted ? 'warn' : 'ok', t('split'), splitText(c, r));
  };
  const runSplit = async () => {
    const plane = sel?.bbox ? sectionPlane(section, sel.bbox) : null;
    if (sel && plane) splitDone(await timed('split', () => api.split(sel.id, plane, pinArg)));
  };
  const runSplitFit = async () => {
    if (sel) splitDone(await timed('split', () => api.splitFit(sel.id, printOpts.build_mm, pinArg)));
  };

  const runArrange = async (items: { id: number; copies: number }[], gap: number, turn: boolean) => {
    const r = await timed('arrange', () => api.arrange(items, gap, turn, printOpts.build_mm));
    if (!r) return false;
    const v = V();
    if (v) v.userMoved = false;
    setArrangeResult(r); setObjects(r.objects);
    toast(r.left_out.length ? 'warn' : 'ok', t('arrange'), t('arrangeDone', { a: fmtCount(r.placed, locale), b: fmtCount(r.wanted, locale) }));
    return true;
  };

  const setSection = (s: SectionState) => {
    const o = sel;
    if (o?.bbox && s.on && !section.on) {
      const [lo, hi] = sectionRange(s, o.bbox);
      if (s.pos <= lo || s.pos >= hi) s = centredSection(s, o.bbox);
    }
    setSectionState(s);
  };

  useEffect(() => {
    const v = V();
    const plane = section.on && sel?.bbox ? sectionPlane(section, sel.bbox) : null;
    if (!sel || !plane) { v?.setSection(null, null); setSectionResult(null); return; }
    const { origin, normal } = plane;
    const h = window.setTimeout(() => {
      void api.section(sel.id, origin, normal).then((s) => { setSectionResult(s); V()?.setSection({ origin, normal }, s.loops.map((l) => l.points)); }, fail);
    }, 60);
    return () => window.clearTimeout(h);
  }, [section, sel?.id, sel?.rev]);

  const bedUnit = sel?.unit ?? objects[0]?.unit ?? 'millimeter';
  useEffect(() => { V()?.setBed(tab === 'print' ? (printOpts.build_mm.map((x) => x / (UNIT_MM[bedUnit] ?? 1)) as V3) : null); }, [tab, printOpts.build_mm, bedUnit]);

  useEffect(() => { setPending([]); V()?.setPending([]); }, [tool]);

  const addMeasure = (m: Omit<Measure, 'id'>) => {
    const id = `m${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}`;
    const label = m.value === null ? '–' : m.kind === 'angle' ? fmtDeg(m.value, locale) : fmtLen(m.value, m.unit, locale);
    setMeasures((l) => [...l, { ...m, id }]);
    V()?.addMarker({ id, points: m.points, label, kind: m.kind });
    setTab('measure');
  };

  const onCanvasClick = async (e: React.PointerEvent) => {
    const v = V();
    if (!v || busy) return;
    const r = v.ray(e.clientX, e.clientY);
    let hit: Awaited<ReturnType<typeof api.pick>>;
    try { hit = await api.pick(r.origin, r.dir); } catch (err) { fail(err); return; }
    if (tool === 'select') { setSelId(hit ? hit.id : null); return; }
    if (!hit) return;
    if (selId === null) setSelId(hit.id);
    const o = objects.find((x) => x.id === hit!.id);
    const unit = o?.unit ?? 'millimeter';
    const p = hit.hit.point;
    if (tool === 'distance' || tool === 'angle') {
      const pts = [...pending, p];
      const need = tool === 'distance' ? 2 : 3;
      if (pts.length < need) { setPending(pts); v.setPending(pts); return; }
      setPending([]); v.setPending([]);
      if (tool === 'distance') addMeasure({ kind: 'distance', value: dist(pts[0], pts[1]), points: pts, object: hit.id, unit, delta: [pts[1][0] - pts[0][0], pts[1][1] - pts[0][1], pts[1][2] - pts[0][2]] });
      else addMeasure({ kind: 'angle', value: angleDeg(pts[0], pts[1], pts[2]), points: pts, object: hit.id, unit });
    } else if (tool === 'edge') {
      addMeasure({ kind: 'edge', value: hit.hit.edge_length, points: hit.hit.edge_points, object: hit.id, unit });
    } else if (tool === 'thickness') {
      try {
        const th = await api.thickness(hit.id, hit.hit.face, p);
        addMeasure({ kind: 'thickness', value: th.thickness, points: th.to ? [th.from, th.to] : [th.from], object: hit.id, unit });
        if (th.thickness === null) toast('warn', t('m.thickness'), t('noHitBehind'));
      } catch (err) { fail(err); }
    } else if (tool === 'faceToBed') {
      if (hit.id !== selId) setSelId(hit.id);
      const id = hit.id;
      const face = hit.hit.face;
      const e2 = await timed('face_to_bed', () => api.faceToBed(id, face));
      if (e2) { upsert(e2.object); setLastChange((m) => ({ ...m, [id]: { change: e2.change } })); toast('ok', opLabel('face_to_bed')); }
      setTool('select');
    }
  };

  const removeMeasure = (id: string) => { setMeasures((l) => l.filter((m) => m.id !== id)); V()?.removeMarker(id); };
  const clearMeasures = () => { setMeasures([]); V()?.clearMarkers(); setPending([]); V()?.setPending([]); };

  const runOverhang = async (angle: number) => {
    if (!sel) return;
    const id = sel.id, rev = sel.rev;
    const r = await timed('overhang', () => api.overhang(id, angle));
    if (r) { setOverhang({ id, rev, r }); await toggleOverlay('overhang', true, id); }
  };

  const runPrint = async () => {
    if (!sel) return;
    const id = sel.id, rev = sel.rev;
    const r = await timed('printability', () => api.printability(id, printOpts));
    if (r) setPrintReport({ id, rev, r: r.report });
  };

  const savePrint = async () => {
    try { const s = await api.saveSettings({ print: printOpts, material }); setSettings(s); toast('ok', t('settingsSaved')); } catch (e) { fail(e); }
  };

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const el = e.target as HTMLElement;
      const typing = el && (el.tagName === 'INPUT' || el.tagName === 'SELECT' || el.tagName === 'TEXTAREA');
      if (document.querySelector('dialog[open]')) return;
      const k = e.key.toLowerCase();
      if (e.ctrlKey || e.metaKey) {
        if (k === 'o') { e.preventDefault(); setDlg({ k: 'open' }); }
        else if (k === 'e') { e.preventDefault(); if (objects.length) setDlg({ k: 'export' }); }
        else if (k === 'f') { e.preventDefault(); searchRef.current?.focus(); }
        else if (!typing && k === 'z' && !e.shiftKey) { e.preventDefault(); void undoRedo(false); }
        else if (!typing && (k === 'y' || (k === 'z' && e.shiftKey))) { e.preventDefault(); void undoRedo(true); }
        return;
      }
      if (typing || e.altKey) return;
      if (k === 'escape') { setTool('select'); setMenu(null); setShapeMenu(false); }
      else if (k === 'f') V()?.fit(selId ?? undefined);
      else if (k === '1' || k === '2' || k === '3') setMode(MODES[Number(k) - 1]);
      else if (k === 'd') setTool('distance');
      else if (k === 'a') setTool('angle');
      else if (k === 'e') setTool('edge');
      else if (k === 't') setTool('thickness');
      else if (k === 'b' && sel) setTool('faceToBed');
      else if (k === 'delete' && sel) removeObj(sel);
      else if (k === 'f2' && sel) { e.preventDefault(); setTab('object'); window.setTimeout(() => (document.querySelector('[data-testid=obj-name]') as HTMLInputElement | null)?.select(), 30); }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  });

  useEffect(() => {
    if (!menu && !shapeMenu) return;
    const close = () => { setMenu(null); setShapeMenu(false); };
    window.addEventListener('click', close);
    window.addEventListener('blur', close);
    return () => { window.removeEventListener('click', close); window.removeEventListener('blur', close); };
  }, [menu, shapeMenu]);

  const filtered = objects.filter((o) => !q.trim() || o.name.toLowerCase().includes(q.trim().toLowerCase()));
  const visible = objects.filter((o) => o.visible);
  const totalTris = objects.reduce((s, o) => s + o.faces, 0);
  const report = sel ? reports[sel.id] ?? null : null;
  const shownSel = sel ? shown[sel.id] ?? [] : [];
  const allShown = Object.values(shown).flat().filter((k, i, a) => a.indexOf(k) === i);
  const hintKey: Key | null = tool === 'distance' ? (pending.length ? 'hint.distance2' : 'hint.distance1')
    : tool === 'angle' ? (['hint.angle1', 'hint.angle2', 'hint.angle3'] as Key[])[pending.length] ?? 'hint.angle1'
      : tool === 'edge' ? 'hint.edge' : tool === 'thickness' ? 'hint.thickness' : tool === 'faceToBed' ? 'hint.faceToBed' : null;

  const tabs: { k: Tab; n?: number }[] = [{ k: 'object' }, { k: 'analysis' }, { k: 'repair' }, { k: 'modify' }, { k: 'measure', n: measures.length }, { k: 'print' }];

  let inspector: React.ReactNode = <div className="ou-empty om-insp-empty"><Icon name="box" /><span>{t('selectObject')}</span></div>;
  if (sel) {
    const others = objects.filter((o) => o.id !== sel.id);
    if (tab === 'object') inspector = <ObjectPanel c={c} o={sel} units={units} history={detail?.id === sel.id ? detail.history : undefined}
      onRename={async (n) => { try { upsert(await api.rename(sel.id, n)); } catch (e) { fail(e); } }}
      onUnit={async (u) => { try { upsert(await api.setUnit(sel.id, u)); } catch (e) { fail(e); } }}
      onTransform={(x) => void edit('transform', () => api.transform(sel.id, x))} onBed={() => void edit('place_on_bed', () => api.placeOnBed(sel.id))} onCenter={() => void edit('center', () => api.center(sel.id))} />;
    else if (tab === 'analysis') inspector = <AnalysisPanel c={c} o={sel} report={report} busy={!!busy} onRun={() => void runAnalyze()} shown={shownSel} onToggle={(k, on) => void toggleOverlay(k, on)} />;
    else if (tab === 'repair') inspector = <RepairPanel c={c} o={sel} weldTol={settings?.weld_tolerance ?? 1e-6} busy={!!busy} last={lastChange[sel.id] ?? null}
      onRun={(op, p) => void edit(op, () => api.repair(sel.id, op, p))} />;
    else if (tab === 'modify') inspector = <ModifyPanel key={sel.id} c={c} o={sel} others={others} busy={!!busy} area={report?.rev === sel.rev ? report.report.area : null} icp={icp}
      split={<SplitPanel c={c} o={sel} busy={!!busy} section={section} setSection={setSection} pins={pins} setPins={setPins} usePins={usePins} setUsePins={setUsePins} build={printOpts.build_mm}
        plan={plan?.key === planKey ? plan.p : null} onPlan={() => void runPlan()} onSplit={() => void runSplit()} onFit={() => void runSplitFit()} result={splitResult} />}
      onSimplify={(a) => void edit('simplify', () => api.simplify(sel.id, a), (e) => t('simplifyDone', { a: fmtCount(e.change.faces_before, locale), b: fmtCount(e.change.faces_after, locale), e: fmtValue(e.max_error ?? 0, locale) }))}
      onRemesh={(l, it, fa) => void edit('remesh', () => api.remesh(sel.id, l, it, fa))} onSmooth={(it, l, m) => void edit('smooth', () => api.smooth(sel.id, it, l, m))}
      onBoolean={async (b, op) => {
        const r = await timed('boolean', () => api.boolean(sel.id, b, op));
        if (r) { upsert(r.object); void setVisible(sel, false); const bo = objects.find((x) => x.id === b); if (bo) void setVisible(bo, false); setSelId(r.object.id); toast('ok', t(`bool.${op}` as Key), t('booleanDone', { n: r.object.name, ms: fmtMs(r.ms, locale) })); }
      }}
      onIcp={async (target, it) => {
        const id = sel.id;
        const r = await timed('icp', () => api.icp(id, target, it));
        if (r) { upsert(r.object); setIcp(r.result); setLastChange((m) => ({ ...m, [id]: { change: r.change } })); toast('ok', t('icp'), t('icpDone', { a: fmtValue(r.result.rms_before, locale), b: fmtValue(r.result.rms_after, locale), n: r.result.iterations })); }
      }} />;
    else if (tab === 'measure') inspector = <MeasurePanel c={c} o={sel} measures={measures} onRemove={removeMeasure} onClear={clearMeasures} section={section} setSection={setSection} sectionResult={sectionResult}
      overhang={overhang && overhang.id === sel.id && overhang.rev === sel.rev ? overhang.r : null} onOverhang={(a) => void runOverhang(a)} shownOverhang={shownSel.includes('overhang')} onToggleOverhang={(on) => void toggleOverlay('overhang', on)} />;
    else inspector = <PrintPanel c={c} opts={printOpts} setOpts={setPrintOpts} report={printReport && printReport.id === sel.id && printReport.rev === sel.rev ? printReport.r : null} busy={!!busy} onRun={() => void runPrint()} onSave={() => void savePrint()}>
      <ArrangePanel c={c} objects={visible} busy={!!busy} result={arrangeResult} onRun={runArrange} />
      <MaterialPanel c={c} objects={visible} opts={material} setOpts={setMaterial} load={api.material} />
    </PrintPanel>;
  }

  return (
    <div className="ou-app om-app">
      <div className="ou-toolbar om-toolbar" role="toolbar" aria-label="OpenMesh3D" ref={toolbarRef}>
        <Brand />
        <span className="ou-sep" />
        <button className="ou-btn ou-primary om-tb-main" title={`${t('open')} (Ctrl+O)`} onClick={() => setDlg({ k: 'open' })} data-testid="open"><Icon name="folder" /><span>{t('open')}</span></button>
        <div className="om-rel">
          <button className="ou-btn om-tb-sec" aria-haspopup="menu" aria-expanded={shapeMenu} onClick={(e) => { e.stopPropagation(); setShapeMenu((x) => !x); }} data-testid="add-shape"><Icon name="plus" /><span>{t('addShape')}</span></button>
          {shapeMenu && (
            <div className="ou-menu om-dropdown" role="menu" onClick={(e) => e.stopPropagation()}>
              {['cube', 'sphere', 'cylinder', 'torus'].map((k) => <button key={k} role="menuitem" data-shape={k} onClick={() => void addShape(k)}>{t(`shape.${k}` as Key)}</button>)}
            </div>
          )}
        </div>
        <button className="ou-btn om-tb-sec" disabled={!objects.length} onClick={() => setDlg({ k: 'export' })} title={`${t('export')} (Ctrl+E)`} data-testid="export"><Icon name="download" /><span>{t('export')}</span></button>
        <span className="ou-sep" />
        <button className="ou-icon-btn" disabled={!sel?.can_undo || !!busy} onClick={() => void undoRedo(false)} title={`${t('undo')}${sel?.can_undo ? `: ${opLabel(sel.can_undo)}` : ''} (Ctrl+Z)`} aria-label={t('undo')} data-testid="undo"><Icon name="undo" /></button>
        <button className="ou-icon-btn om-flip" disabled={!sel?.can_redo || !!busy} onClick={() => void undoRedo(true)} title={`${t('redo')}${sel?.can_redo ? `: ${opLabel(sel.can_redo)}` : ''} (Ctrl+Y)`} aria-label={t('redo')} data-testid="redo"><Icon name="undo" /></button>
        <span className="ou-sep" />
        <div className="om-seg" role="group" aria-label={t('viewMode')}>
          {MODES.map((m, i) => <button key={m} className="ou-btn" aria-pressed={mode === m} onClick={() => setMode(m)} title={`${t(`mode.${m}` as Key)} (${i + 1})`} data-mode={m}><span>{t(`mode.${m}` as Key)}</span></button>)}
        </div>
        <select className="ou-select om-view" aria-label={t('viewPreset')} value="" onChange={(e) => { if (e.target.value) V()?.view(e.target.value as 'iso'); }}>
          <option value="">{t('viewPreset')}</option>
          {['iso', 'top', 'front', 'right', 'bottom'].map((k) => <option key={k} value={k}>{t(`view.${k}` as Key)}</option>)}
        </select>
        <button className="ou-btn om-tb-sec" disabled={!objects.length} onClick={() => V()?.fit(selId ?? undefined)} title={`${t('fit')} (F)`} aria-label={t('fit')}><Icon name="search" /><span>{t('fit')}</span></button>
        <span className="ou-sep" />
        <div className="om-seg" role="group" aria-label={t('tools')}>
          {TOOLS.map((x) => (
            <button key={x.k} className="ou-btn om-tool" aria-pressed={tool === x.k} disabled={x.k !== 'select' && !objects.length} onClick={() => setTool(x.k)} title={`${t(`tool.${x.k}` as Key)} (${x.key})`} data-tool={x.k}>
              <ToolIcon k={x.k} /><span>{t(`tool.${x.k}` as Key)}</span>
            </button>
          ))}
        </div>
        <span className="ou-grow" />
        <button className="ou-btn om-tb-main" disabled={!sel || !!busy} onClick={() => { setTab('analysis'); void runAnalyze(); }} title={t('analyze')} data-testid="tb-analyze"><Icon name="search" /><span>{t('analyze')}</span></button>
        <button className="ou-icon-btn" aria-label={t('settings')} title={t('settings')} onClick={() => setDlg({ k: 'settings' })} data-testid="settings"><Icon name="gear" /></button>
      </div>
      <div className="ou-workspace">
        <aside className="ou-panel ou-side om-side" style={{ flex: `0 0 ${sideW}px` }} aria-label={t('objects')}>
          <div className="ou-panel-head om-phead"><span>{t('objects')}</span><span className="om-tcount">{fmtCount(objects.length, locale)}</span></div>
          <div className="ou-search om-tsearch">
            <Icon name="search" />
            <input ref={searchRef} className="ou-input" type="search" aria-label={t('searchObjects')} placeholder={t('searchObjects')} value={q} onChange={(e) => setQ(e.target.value)} onKeyDown={(e) => { if (e.key === 'Escape') setQ(''); }} />
          </div>
          <div className="ou-panel-body">
            <div className="om-list" role="listbox" aria-label={t('objects')} tabIndex={0} data-testid="object-list"
              onKeyDown={(e) => {
                if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
                e.preventDefault();
                const i = filtered.findIndex((o) => o.id === selId);
                const n = filtered[Math.max(0, Math.min(filtered.length - 1, i + (e.key === 'ArrowDown' ? 1 : -1)))];
                if (n) setSelId(n.id);
              }}>
              {filtered.map((o) => (
                <div key={o.id} role="option" aria-selected={o.id === selId} className="om-row" data-id={o.id} onClick={() => setSelId(o.id)}
                  onDoubleClick={() => V()?.fit(o.id)} onContextMenu={(e) => { e.preventDefault(); setSelId(o.id); setMenu({ x: e.clientX, y: e.clientY, id: o.id }); }}>
                  <input type="checkbox" className="om-vis" checked={o.visible} aria-label={`${t('visible')}: ${o.name}`} onClick={(e) => e.stopPropagation()} onChange={(e) => void setVisible(o, e.target.checked)} />
                  <span className="om-rname" title={o.source ?? o.name}>{o.name}</span>
                  {o.parts.length > 1 && <span className="om-tsub">{t('partsN', { n: o.parts.length })}</span>}
                  <span className="om-tcount" title={t('triangles')}>{fmtCount(o.faces, locale)}</span>
                  {reports[o.id] && reports[o.id].rev === o.rev && <span className={`ou-dot ou-${reports[o.id].report.closed && !reports[o.id].report.nonmanifold_edges ? 'ok' : 'warn'}`} />}
                </div>
              ))}
              {!objects.length && <div className="om-dim om-pad">{t('noObjects')}</div>}
            </div>
          </div>
        </aside>
        <div {...sideHandle} aria-label={t('resizeTree')} />
        <main className="om-center">
          <div className="om-viewport">
            <div ref={hostRef} className={`om-canvas${tool !== 'select' ? ' om-measuring' : ''}`} data-testid="canvas" data-meshes={meshRevs} data-mode={mode} data-tool={tool}
              onPointerDown={(e) => { down.current = { x: e.clientX, y: e.clientY }; }}
              onPointerUp={(e) => { const d = down.current; down.current = null; if (e.button === 0 && d && Math.hypot(e.clientX - d.x, e.clientY - d.y) < 4) void onCanvasClick(e); }}
              onDoubleClick={() => { if (tool === 'select') V()?.fit(selId ?? undefined); }}
              onContextMenu={(e) => e.preventDefault()} />
            <div ref={labelsRef} className="om-labels" aria-hidden="true" />
            {!objects.length && !glError && (
              <div className="ou-empty om-overlay-empty">
                <Icon name="box" /><b>{t('noObjects')}</b><span>{t('noObjectsHint')}</span>
                <div className="om-actions om-center-actions">
                  <button className="ou-btn ou-primary" onClick={() => setDlg({ k: 'open' })}><Icon name="folder" />{t('open')}</button>
                  <button className="ou-btn" onClick={() => void addShape('cube')} data-testid="empty-cube"><Icon name="plus" />{t('shape.cube')}</button>
                  <button className="ou-btn" onClick={() => void addShape('torus')}><Icon name="plus" />{t('shape.torus')}</button>
                </div>
              </div>
            )}
            {glError && <div className="om-gl-error ou-inline-msg ou-warn" role="alert"><Icon name="alert" />{t('noWebGl')}</div>}
            {hintKey && <div className="om-vhint" role="status" data-testid="tool-hint">{t(hintKey)}</div>}
            {(allShown.length > 0 || (objects.length > 0 && mode !== 'xray')) && (
              <div className="om-legend" data-testid="legend">
                {allShown.length > 0 && (
                  <>
                    <b>{t('legend')}</b>
                    {allShown.map((k) => <span key={k} className="om-leg"><i style={{ background: hexColor(OVERLAY_COLORS[k] ?? 0xe03131) }} />{has(`chk.${k}`) ? t(`chk.${k}` as Key) : t(k === 'overhang' ? 'overhang' : 'legend')}</span>)}
                    <button className="ou-btn om-small" onClick={clearHighlights} data-testid="clear-highlights">{t('hideHighlights')}</button>
                  </>
                )}
                <span className="om-leg om-dim"><i style={{ background: '#c2410c' }} />{t('backfaceNote')}</span>
              </div>
            )}
            <Toasts items={toasts} dismiss={(id) => setToasts((l) => l.filter((x) => x.id !== id))} closeLabel={t('close')} />
          </div>
        </main>
        <div {...inspHandle} aria-label={t('resizeInspector')} />
        <aside className="ou-panel om-inspector" style={{ flex: `0 0 ${inspW}px` }} aria-label={t('inspector')}>
          <div className="ou-panel-head om-phead"><span className="om-trunc" data-testid="insp-title">{sel ? sel.name : t('inspector')}</span>{sel && <span className="om-tcount">{t('counts', { v: fmtCount(sel.vertices, locale), f: fmtCount(sel.faces, locale) })}</span>}</div>
          <div className="ou-tabs om-tabs" role="tablist" aria-label={t('inspector')}>
            {tabs.map((x) => (
              <button key={x.k} role="tab" aria-selected={tab === x.k} data-tab={x.k} onClick={() => setTab(x.k)} disabled={!sel}>
                {t(`tab.${x.k}` as Key)}{x.n ? <span className="om-tcount">{x.n}</span> : null}
              </button>
            ))}
          </div>
          <div className="ou-panel-body om-insp-scroll" data-testid="inspector">{inspector}</div>
        </aside>
      </div>
      <footer className="ou-statusbar">
        <span className="om-sb" data-testid="sb-objects">{t('sbObjects', { n: objects.length })}</span>
        <span className="om-sb" data-testid="sb-tris">{t('sbTriangles', { n: fmtCount(totalTris, locale) })}</span>
        <span className="om-sb" title="WebGL">{t('sbRender', { ms: fmtMs(stat.ms, locale) })}</span>
        {sel && <span className="om-sb" data-testid="sb-sel">{t('sbSelected', { n: sel.name })}</span>}
        {busy && <span className="om-sb om-busy" data-testid="sb-busy"><span className="ou-spinner" />{progress && has(`stage.${progress.stage}`) ? t('progress', { s: t(`stage.${progress.stage}` as Key), p: Math.round(progress.fraction * 100) }) : `${opLabel(busy)} – ${t('working')}`}</span>}
        {!busy && lastOp && <span className="om-sb" data-testid="sb-last">{t('lastOp', { op: opLabel(lastOp.op), ms: fmtMs(lastOp.ms, locale) })}</span>}
        <span className="ou-grow" />
        <span className="om-sb-path" title={info?.data ?? ''}>{info ? t('sbData', { p: info.data }) : ''}</span>
        <span className="om-sb">{info ? `v${info.version}` : ''}</span>
      </footer>
      {menu && (() => {
        const o = objects.find((x) => x.id === menu.id);
        if (!o) return null;
        return (
          <div className="ou-menu om-menu" role="menu" style={{ left: Math.min(menu.x, window.innerWidth - 230), top: Math.min(menu.y, window.innerHeight - 300) }} onClick={(e) => e.stopPropagation()}>
            <button role="menuitem" onClick={() => { setMenu(null); V()?.fit(o.id); }}>{t('fit')}<kbd>F</kbd></button>
            <button role="menuitem" onClick={() => { setMenu(null); void setVisible(o, !o.visible); }}>{t('visible')}{o.visible ? ' ✓' : ''}</button>
            <button role="menuitem" onClick={() => { setMenu(null); setTab('object'); window.setTimeout(() => (document.querySelector('[data-testid=obj-name]') as HTMLInputElement | null)?.select(), 30); }}>{t('rename')}<kbd>F2</kbd></button>
            <button role="menuitem" onClick={() => { setMenu(null); void duplicate(o); }}>{t('duplicate')}</button>
            <hr />
            <button role="menuitem" disabled={!!busy} onClick={() => { setMenu(null); setTab('analysis'); void runAnalyze(o.id); }}>{t('analyze')}</button>
            <button role="menuitem" disabled={!!busy} onClick={() => { setMenu(null); setTab('repair'); void edit('auto', () => api.repair(o.id, 'auto', {})); }}>{t('autoRepair')}</button>
            <button role="menuitem" onClick={() => { setMenu(null); setDlg({ k: 'export' }); }}>{t('export')}…</button>
            <hr />
            <button role="menuitem" onClick={() => { setMenu(null); removeObj(o); }}>{t('remove')}…<kbd>Del</kbd></button>
          </div>
        );
      })()}
      {dlg?.k === 'open' && <OpenDialog c={c} info={info} onClose={() => setDlg(null)} onOpened={openDone} />}
      {dlg?.k === 'export' && <ExportDialog c={c} selected={sel} visible={visible} units={units} onClose={() => setDlg(null)} onDone={(m) => { setDlg(null); toast('ok', t('export'), m); }} />}
      {dlg?.k === 'settings' && <SettingsDialog c={c} info={info} settings={settings} theme={theme} setTheme={setTheme} setLang={setLang} onClose={() => setDlg(null)} onSaved={(s) => { setDlg(null); setSettings(s); toast('ok', t('settingsSaved')); }} />}
      <Confirm spec={confirm} cancelLabel={t('cancel')} onClose={() => setConfirm(null)} />
    </div>
  );
}

import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { api, isDesktop, PAGE_TYPES, parseError, type Analysis, type End, type Info, type Issue, type Library, type Numbering, type Page, type PageType, type Project, type Sym, type SymbolDef, type Table } from './api';
import { Canvas, SymbolGraphic, type CanvasApi, type Sel, type Tool } from './Canvas';
import { CableDialog, DeviceDialog, NumberDialog, PathDialog, SettingsDialog, type PathKind } from './dialogs';
import { checkText, initialLang, translate, translateError, type Key, type Lang, type Tr } from './i18n';
import {
  addCable, addDevice, addPage, addSymbol, addWire, baseName, columnOf, deleteCable, deleteDevice, deletePage, deleteSymbol, deleteWire, fmtBytes, fmtNumber,
  History, LETTER, movePage, moveSymbol, nextProduct, rotateSymbol, symbolBox, tagFull, updateCable, updateDevice, updatePage, updateSymbol, updateWire, wirePoints, type Locale, type Pt,
} from './model';
import { Confirm, Icon, Toasts, useSplitter, type ConfirmSpec, type Toast } from './ui';

type Dlg =
  | { k: 'path'; kind: PathKind }
  | { k: 'number' } | { k: 'settings' }
  | { k: 'device'; id: string | null; assignTo?: string }
  | { k: 'cable'; id: string | null }
  | null;
type BottomTab = 'checks' | 'wires' | 'terminals' | 'cables' | 'bom' | 'nets';
const BOTTOM: BottomTab[] = ['checks', 'wires', 'terminals', 'cables', 'bom', 'nets'];
type LeftTab = 'pages' | 'devices' | 'cables';
type MenuItem = { label: string; kbd?: string; run: () => void; disabled?: boolean; testid?: string } | 'sep';

function applyTheme(theme: string) {
  if (theme === 'system') document.documentElement.removeAttribute('data-theme');
  else document.documentElement.setAttribute('data-theme', theme);
}

function Brand() {
  return (
    <span className="os-brand" aria-hidden="true">
      <svg viewBox="0 0 18 18"><rect x="1.5" y="1.5" width="15" height="15" rx="3" fill="var(--ou-accent)" /><path d="M5 4.5v3.2M5 10.3v3.2M5 10.3 3.3 7.6M9 9h4.5" stroke="var(--ou-accent-text)" strokeWidth="1.2" fill="none" strokeLinecap="round" /><rect x="10.5" y="4.5" width="3" height="3" fill="none" stroke="var(--ou-accent-text)" strokeWidth="1.1" /><circle cx="9" cy="9" r="1" fill="var(--ou-accent-text)" /></svg>
    </span>
  );
}

function SymbolIcon({ def }: { def: SymbolDef }) {
  const b = symbolBox({ id: '', symbol: def.id, x: 0, y: 0, rot: 0 }, def);
  const w = Math.max(b[2] - b[0], 8);
  const h = Math.max(b[3] - b[1], 8);
  return (
    <svg className="os-libicon" viewBox={`${b[0] - (w - (b[2] - b[0])) / 2 - 1} ${b[1] - (h - (b[3] - b[1])) / 2 - 1} ${w + 2} ${h + 2}`} aria-hidden="true">
      <SymbolGraphic s={{ x: 0, y: 0, rot: 0 }} def={def} />
    </svg>
  );
}

export function App() {
  const [lang, setLang] = useState<Lang>(initialLang);
  const [theme, setTheme] = useState(() => localStorage.getItem('openschema.theme') ?? 'system');
  const t = useCallback<Tr>((k, v) => translate(lang, k, v), [lang]);
  const locale: Locale = lang === 'de' ? 'de-CH' : 'en-GB';
  const tErr = useCallback((e: unknown) => translateError(lang, parseError(e)), [lang]);

  const [lib, setLib] = useState<Library | null>(null);
  const [info, setInfo] = useState<Info | null>(null);
  const defs = useMemo(() => new Map((lib?.symbols ?? []).map((s) => [s.id, s])), [lib]);
  const [project, setProject] = useState<Project | null>(null);
  const hist = useRef(new History());
  const [, setHv] = useState(0);
  const [path, setPath] = useState<string | null>(null);
  const [dirty, setDirty] = useState(false);
  const [pageId, setPageId] = useState<string | null>(null);
  const [sel, setSel] = useState<Sel>(null);
  const [tool, setTool] = useState<Tool>({ k: 'select' });
  const [analysis, setAnalysis] = useState<Analysis | null>(null);
  const [analysing, setAnalysing] = useState(false);
  const [cursor, setCursor] = useState<Pt | null>(null);
  const [zoom, setZoom] = useState(1);
  const [flash, setFlash] = useState<{ x: number; y: number; n: number } | null>(null);
  const [menu, setMenu] = useState<{ id: string; x: number; y: number; items: MenuItem[] } | null>(null);
  const [dlg, setDlg] = useState<Dlg>(null);
  const [confirm, setConfirm] = useState<ConfirmSpec | null>(null);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [leftTab, setLeftTab] = useState<LeftTab>('pages');
  const [bottomTab, setBottomTab] = useState<BottomTab>('checks');
  const [report, setReport] = useState<Table | null>(null);
  const [libQ, setLibQ] = useState('');
  const [sevFilter, setSevFilter] = useState<'all' | 'error' | 'warning' | 'info'>('all');
  const [leftW, leftHandle] = useSplitter(220, 160, 420, 'before', 'openschema.leftWidth');
  const [rightW, rightHandle] = useSplitter(300, 240, 560, 'after', 'openschema.rightWidth');
  const [bottomH, setBottomH] = useState(() => Number(localStorage.getItem('openschema.bottomHeight')) || Math.min(280, Math.max(130, Math.round(window.innerHeight * 0.22))));
  const canvas = useRef<CanvasApi | null>(null);
  const seq = useRef(0);

  const toast = useCallback((kind: Toast['kind'], title: string, text?: string) => {
    const id = Date.now() + Math.random();
    setToasts((l) => [...l.slice(-2), { id, kind, title, text }]);
    setTimeout(() => setToasts((l) => l.filter((y) => y.id !== id)), kind === 'error' ? 9000 : 5000);
  }, []);
  const fail = useCallback((e: unknown) => toast('error', t('failed'), tErr(e)), [t, tErr, toast]);

  useEffect(() => { applyTheme(theme); localStorage.setItem('openschema.theme', theme); }, [theme]);
  useEffect(() => { document.documentElement.lang = lang === 'de' ? 'de-CH' : 'en-GB'; localStorage.setItem('openschema.lang', lang); }, [lang]);
  useEffect(() => { localStorage.setItem('openschema.bottomHeight', String(bottomH)); }, [bottomH]);

  const loadProject = useCallback((p: Project, file: string | null) => {
    hist.current.clear();
    setProject(p);
    setPath(file);
    setDirty(false);
    setSel(null);
    setTool({ k: 'select' });
    setPageId(p.pages[0]?.id ?? null);
    setHv((v) => v + 1);
  }, []);

  useEffect(() => {
    api.library().then(setLib, fail);
    api.info().then(setInfo, fail);
    api.newProject('').then((p) => loadProject(p, null), fail);
  }, []);

  const page: Page | null = project?.pages.find((p) => p.id === pageId) ?? null;

  useEffect(() => {
    if (!project) return;
    const n = ++seq.current;
    setAnalysing(true);
    const h = setTimeout(() => {
      api.analyze(project, pageId, lang).then((a) => { if (n === seq.current) { setAnalysis(a); setAnalysing(false); } }, (e) => { if (n === seq.current) { setAnalysing(false); fail(e); } });
    }, 120);
    return () => clearTimeout(h);
  }, [project, pageId, lang]);

  useEffect(() => {
    if (!project || bottomTab === 'checks' || !analysis) { setReport(null); return; }
    let live = true;
    api.report(project, bottomTab, lang).then((r) => { if (live) setReport(r); }, fail);
    return () => { live = false; };
  }, [analysis, bottomTab]);

  const projRef = useRef<Project | null>(null);
  projRef.current = project;
  const lastEdit = useRef<{ k: string; t: number } | null>(null);
  const edit = useCallback((f: (p: Project) => Project, key?: string) => {
    const p = projRef.current;
    if (!p) return;
    const n = f(p);
    if (n === p) return;
    const now = Date.now();
    const merge = !!key && lastEdit.current?.k === key && now - lastEdit.current.t < 1500;
    if (!merge) hist.current.push(p);
    lastEdit.current = key ? { k: key, t: now } : null;
    projRef.current = n;
    setProject(n);
    setDirty(true);
    setHv((v) => v + 1);
  }, []);

  const undo = () => { if (!project) return; const p = hist.current.undo(project); if (p) { setProject(p); setDirty(true); setSel(null); setHv((v) => v + 1); if (!p.pages.some((x) => x.id === pageId)) setPageId(p.pages[0]?.id ?? null); } };
  const redo = () => { if (!project) return; const p = hist.current.redo(project); if (p) { setProject(p); setDirty(true); setSel(null); setHv((v) => v + 1); } };

  const guard = (run: () => void) => {
    if (!dirty) { run(); return; }
    setConfirm({ title: t('discardTitle'), body: t('discardBody'), action: t('discard'), danger: true, run });
  };

  const save = async (target: string | null): Promise<string | null> => {
    if (!project) return null;
    if (!target) { setDlg({ k: 'path', kind: 'save' }); return null; }
    try {
      const r = await api.save(target, project);
      setPath(r.path);
      setDirty(false);
      toast('ok', t('saved'), `${baseName(r.path)} · ${fmtBytes(r.bytes, locale)}${r.backup ? ` · ${t('backupKept')}` : ''}`);
      return null;
    } catch (e) { return tErr(e); }
  };

  const jump = useCallback((pg: string | null, target: string, id: string, x?: number, y?: number) => {
    if (!project || !pg) return;
    const p = project.pages.find((q) => q.id === pg);
    if (!p) return;
    setPageId(pg);
    let pt: [number, number] | null = x != null && y != null && (x || y) ? [x, y] : null;
    if (target === 'sym') {
      const s = p.symbols.find((q) => q.id === id);
      if (s) { setSel({ k: 'sym', id }); pt = pt ?? [s.x, s.y]; }
    } else if (target === 'wire') {
      const w = p.wires.find((q) => q.id === id);
      if (w) { setSel({ k: 'wire', id }); const pts = wirePoints(p, w, defs); if (!pt && pts) pt = pts[0]; }
    }
    if (pt) {
      const [cx, cy] = pt;
      setTimeout(() => canvas.current?.center(cx, cy), 30);
      setFlash((f) => ({ x: cx, y: cy, n: (f?.n ?? 0) + 1 }));
    }
  }, [project, defs]);

  const selSym = sel?.k === 'sym' ? page?.symbols.find((s) => s.id === sel.id) ?? null : null;
  const selWire = sel?.k === 'wire' ? page?.wires.find((w) => w.id === sel.id) ?? null : null;

  const del = () => {
    if (!page) return;
    if (selSym) { edit((p) => deleteSymbol(p, page.id, selSym.id, defs)); setSel(null); }
    else if (selWire) { edit((p) => deleteWire(p, page.id, selWire.id)); setSel(null); }
  };
  const rotate = () => {
    if (tool.k === 'place') { setTool({ ...tool, rot: (tool.rot + 90) % 360 }); return; }
    if (page && selSym) edit((p) => rotateSymbol(p, page.id, selSym.id));
  };
  const gotoPage = (by: number) => {
    if (!project || !page) return;
    const i = project.pages.findIndex((p) => p.id === page.id) + by;
    if (i >= 0 && i < project.pages.length) { setPageId(project.pages[i].id); setSel(null); }
  };
  const newPage = (kind: PageType) => {
    let id = '';
    edit((p) => { const [q, i] = addPage(p, kind, pageId ?? undefined); id = i; return q; });
    setTimeout(() => { if (id) { setPageId(id); setSel(null); } }, 0);
  };
  const removePage = () => {
    if (!project || !page || project.pages.length < 2) return;
    setConfirm({
      title: t('deletePageTitle', { n: page.number }), body: t('deletePageBody', { s: page.symbols.length, w: page.wires.length }), action: t('delete'), danger: true,
      run: () => { const i = project.pages.findIndex((p) => p.id === page.id); edit((p) => deletePage(p, page.id)); setPageId(project.pages[i === 0 ? 1 : i - 1].id); setSel(null); },
    });
  };

  const runNumbering = async (n: Numbering, mode: 'all' | 'new') => {
    if (!project) return;
    try {
      const r = await api.number({ ...project, numbering: n }, mode, n);
      edit(() => r.project);
      setDlg(null);
      toast('ok', t('numbered'), t('numberedDetail', { n: r.outcome.numbered, c: r.outcome.changed, l: r.outcome.locked, k: r.outcome.kept }));
    } catch (e) { fail(e); }
  };

  const exportTo = async (kind: PathKind, target: string, opts: { csv: string; scope: 'all' | 'page' }, overwrite = false): Promise<string | null> => {
    if (!project) return null;
    const pages = opts.scope === 'page' && pageId ? [pageId] : undefined;
    try {
      if (kind === 'pdf') { const r = await api.exportPdf(project, target, lang, overwrite, pages); toast('ok', t('exportedPdf', { n: r.pages }), `${r.path} · ${fmtBytes(r.bytes, locale)}`); }
      else if (kind === 'dxf') { const r = await api.exportDxf(project, target, lang, overwrite, pages); toast('ok', t('exportedDxf', { n: r.files.length }), target); }
      else { const r = await api.exportCsv(project, opts.csv, target, lang, overwrite); toast('ok', t('exportedCsv', { n: r.rows }), r.path); }
      setDlg(null);
      return null;
    } catch (e) {
      const err = parseError(e);
      if (err.code === 'exists' && !overwrite) {
        setConfirm({ title: t('overwriteTitle'), body: t('overwriteBody', { p: String(err.params.path ?? target) }), action: t('overwrite'), danger: true, run: () => { void exportTo(kind, target, opts, true); } });
        return null;
      }
      return tErr(err);
    }
  };

  const openFile = async (target: string): Promise<string | null> => {
    try {
      const r = await api.open(target);
      loadProject(r.project, r.path);
      setDlg(null);
      toast('ok', t('opened'), baseName(r.path));
      return null;
    } catch (e) { return tErr(e); }
  };

  const menus: Record<string, MenuItem[]> = {
    file: [
      { label: t('m.new'), kbd: 'Ctrl+N', run: () => guard(() => api.newProject('').then((p) => loadProject(p, null), fail)) },
      { label: t('m.open'), kbd: 'Ctrl+O', run: () => guard(() => setDlg({ k: 'path', kind: 'open' })) },
      { label: t('m.sample'), run: () => guard(() => api.sample().then((p) => loadProject(p, null), fail)), testid: 'menu-sample' },
      'sep',
      { label: t('m.save'), kbd: 'Ctrl+S', run: () => void save(path).then((e) => e && toast('error', t('failed'), e)) },
      { label: t('m.saveAs'), kbd: 'Ctrl+Shift+S', run: () => setDlg({ k: 'path', kind: 'save' }) },
      'sep',
      { label: t('m.pdf'), kbd: 'Ctrl+P', run: () => setDlg({ k: 'path', kind: 'pdf' }) },
      { label: t('m.dxf'), run: () => setDlg({ k: 'path', kind: 'dxf' }) },
      { label: t('m.csv'), run: () => setDlg({ k: 'path', kind: 'csv' }) },
      'sep',
      { label: t('settings'), run: () => setDlg({ k: 'settings' }) },
    ],
    edit: [
      { label: t('undo'), kbd: 'Ctrl+Z', run: undo, disabled: !hist.current.canUndo },
      { label: t('redo'), kbd: 'Ctrl+Y', run: redo, disabled: !hist.current.canRedo },
      'sep',
      { label: t('rotate'), kbd: 'R', run: rotate, disabled: !selSym && tool.k !== 'place' },
      { label: t('delete'), kbd: 'Del', run: del, disabled: !sel },
      'sep',
      { label: t('tool.select'), kbd: 'Esc', run: () => setTool({ k: 'select' }) },
      { label: t('tool.wire'), kbd: 'W', run: () => setTool({ k: 'wire' }) },
    ],
    page: [
      ...PAGE_TYPES.map((k) => ({ label: t('newPageOf', { t: t(`pt.${k}`) }), run: () => newPage(k) })),
      'sep',
      { label: t('prevPage'), kbd: 'PgUp', run: () => gotoPage(-1) },
      { label: t('nextPage'), kbd: 'PgDn', run: () => gotoPage(1) },
      { label: t('moveUp'), run: () => page && edit((p) => movePage(p, page.id, -1)) },
      { label: t('moveDown'), run: () => page && edit((p) => movePage(p, page.id, 1)) },
      'sep',
      { label: t('deletePage'), run: removePage, disabled: (project?.pages.length ?? 0) < 2 },
    ],
    project: [
      { label: t('m.number'), kbd: 'F9', run: () => setDlg({ k: 'number' }) },
      { label: t('m.clearNumbers'), run: () => project && api.clearNumbers(project).then((r) => { edit(() => r.project); toast('ok', t('cleared', { n: r.cleared })); }, fail) },
      'sep',
      { label: t('newDevice'), run: () => setDlg({ k: 'device', id: null }) },
      { label: t('newCable'), run: () => setDlg({ k: 'cable', id: null }) },
      { label: t('titleBlock'), run: () => { setSel(null); setTool({ k: 'select' }); } },
    ],
    view: [
      { label: t('fit'), kbd: 'Home', run: () => canvas.current?.fit() },
      { label: t('zoomIn'), kbd: '+', run: () => canvas.current?.zoomBy(1.25) },
      { label: t('zoomOut'), kbd: '-', run: () => canvas.current?.zoomBy(0.8) },
    ],
  };

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const tg = e.target as HTMLElement;
      const typing = tg instanceof HTMLInputElement || tg instanceof HTMLTextAreaElement || tg instanceof HTMLSelectElement;
      if (document.querySelector('dialog[open]')) return;
      const ctrl = e.ctrlKey || e.metaKey;
      const k = e.key.toLowerCase();
      if (ctrl && k === 's') { e.preventDefault(); if (e.shiftKey) setDlg({ k: 'path', kind: 'save' }); else void save(path).then((x) => x && toast('error', t('failed'), x)); return; }
      if (ctrl && k === 'o') { e.preventDefault(); guard(() => setDlg({ k: 'path', kind: 'open' })); return; }
      if (ctrl && k === 'n') { e.preventDefault(); guard(() => api.newProject('').then((p) => loadProject(p, null), fail)); return; }
      if (ctrl && k === 'p') { e.preventDefault(); setDlg({ k: 'path', kind: 'pdf' }); return; }
      if (typing) return;
      if (ctrl && k === 'z' && !e.shiftKey) { e.preventDefault(); undo(); return; }
      if (ctrl && (k === 'y' || (k === 'z' && e.shiftKey))) { e.preventDefault(); redo(); return; }
      if (ctrl) return;
      if (e.key === 'Escape') { setTool({ k: 'select' }); setMenu(null); }
      else if (k === 'w') setTool({ k: 'wire' });
      else if (k === 'v') setTool({ k: 'select' });
      else if (k === 'r') rotate();
      else if (e.key === 'Delete' || e.key === 'Backspace') { e.preventDefault(); del(); }
      else if (e.key === 'PageUp') { e.preventDefault(); gotoPage(-1); }
      else if (e.key === 'PageDown') { e.preventDefault(); gotoPage(1); }
      else if (e.key === 'Home') canvas.current?.fit();
      else if (e.key === '+' || e.key === '=') canvas.current?.zoomBy(1.25);
      else if (e.key === '-') canvas.current?.zoomBy(0.8);
      else if (e.key === 'F9') { e.preventDefault(); setDlg({ k: 'number' }); }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  });

  useEffect(() => {
    if (!menu) return;
    const close = () => setMenu(null);
    window.addEventListener('pointerdown', close);
    return () => window.removeEventListener('pointerdown', close);
  }, [menu]);

  const openMenu = (id: string, el: HTMLElement) => {
    const r = el.getBoundingClientRect();
    setMenu(menu?.id === id ? null : { id, x: r.left, y: r.bottom, items: menus[id] });
  };

  const pinLabel = (symId: string, pin: string) => {
    const s = page?.symbols.find((x) => x.id === symId);
    const d = s && defs.get(s.symbol);
    const i = d?.pins.findIndex((p) => p.n === pin) ?? -1;
    const lab = (i >= 0 && s?.pin_labels?.[i]) || pin;
    const tag = analysis?.symbols[symId]?.tag ?? '';
    return `${tag}:${lab}`;
  };

  const onWire = (a: End, b: End) => {
    if (!page) return;
    edit((p) => addWire(p, page.id, a, b)[0]);
  };
  const onPlace = (symbol: string, x: number, y: number, rot: number) => {
    const d = defs.get(symbol);
    if (!page || !d) return;
    let id = '';
    edit((p) => { const [q, i] = addSymbol(p, page.id, d, x, y, rot); id = i; return q; });
    setTimeout(() => setSel({ k: 'sym', id }), 0);
  };

  const issuesHere = useMemo(() => (analysis?.checks ?? []).filter((i) => i.page === pageId && i.severity !== 'info' && (i.x || i.y)), [analysis, pageId]);
  const checks = useMemo(() => (analysis?.checks ?? []).filter((i) => sevFilter === 'all' || i.severity === sevFilter), [analysis, sevFilter]);
  const pageNum = (id: string | null) => project?.pages.find((p) => p.id === id)?.number ?? '–';
  const stats = analysis?.stats;
  const name = (d: SymbolDef) => d.name[lang] ?? d.name.en;

  const libGroups = useMemo(() => {
    const q = libQ.trim().toLowerCase();
    const m = new Map<string, SymbolDef[]>();
    for (const s of lib?.symbols ?? []) {
      if (q && !`${s.name.en} ${s.name.de} ${s.id}`.toLowerCase().includes(q)) continue;
      m.set(s.cat, [...(m.get(s.cat) ?? []), s]);
    }
    return [...m.entries()];
  }, [lib, libQ]);

  const deviceUse = useMemo(() => {
    const m = new Map<string, { n: number; page: string; sym: string }>();
    for (const pg of project?.pages ?? []) for (const s of pg.symbols) if (s.device) {
      const e = m.get(s.device);
      if (e) e.n++; else m.set(s.device, { n: 1, page: pg.id, sym: s.id });
    }
    return m;
  }, [project]);
  const coreUse = useMemo(() => {
    const m = new Map<string, number>();
    for (const pg of project?.pages ?? []) for (const w of pg.wires) if (w.core) m.set(w.core.cable, (m.get(w.core.cable) ?? 0) + 1);
    return m;
  }, [project]);

  const inspector = () => {
    if (!project || !page) return null;
    if (selSym) {
      const d = defs.get(selSym.symbol);
      const inf = analysis?.symbols[selSym.id];
      const dev = selSym.device ? project.devices.find((x) => x.id === selSym.device) : undefined;
      const role = d?.role;
      const up = (patch: Partial<Sym>, key?: string) => edit((p) => updateSymbol(p, page.id, selSym.id, patch), key && `${selSym.id}.${key}`);
      const named = role === 'link' || role === 'potential' || role === 'terminal' || role === 'overview';
      return (
        <div className="ou-props" data-testid="inspector-symbol">
          <div className="ou-group">{d ? name(d) : selSym.symbol}</div>
          <span className="ou-key">{t('field.position')}</span>
          <span className="ou-val">
            <input className="ou-input os-num" aria-label="X" type="number" step={5} value={selSym.x} onChange={(e) => up({ x: Number(e.target.value) })} /><span className="ou-unit">mm</span>
            <input className="ou-input os-num" aria-label="Y" type="number" step={5} value={selSym.y} onChange={(e) => up({ y: Number(e.target.value) })} /><span className="ou-unit">mm</span>
          </span>
          <span className="ou-key">{t('field.column')}</span><span className="ou-val">{page.number}.{columnOf(selSym.x)}</span>
          <span className="ou-key">{t('field.rotation')}</span>
          <span className="ou-val"><select className="ou-select" aria-label={t('field.rotation')} value={selSym.rot} onChange={(e) => up({ rot: Number(e.target.value) })}>{[0, 90, 180, 270].map((r) => <option key={r} value={r}>{r}°</option>)}</select></span>
          {named && <>
            <span className="ou-key">{t(role === 'terminal' ? 'field.terminal' : role === 'overview' ? 'field.label' : 'field.name')}</span>
            <span className="ou-val"><input className="ou-input" aria-label={t('field.name')} data-testid="sym-name" value={selSym.name ?? ''} onChange={(e) => up({ name: e.target.value }, 'name')} /></span>
          </>}
          {role !== 'junction' && role !== 'link' && role !== 'potential' && <>
            <span className="ou-key">{t(role === 'terminal' ? 'field.strip' : 'field.device')}</span>
            <span className="ou-val">
              <select className="ou-select" aria-label={t('field.device')} data-testid="sym-device" value={selSym.device ?? ''} onChange={(e) => up({ device: e.target.value || undefined })}>
                <option value="">{t('none')}</option>
                {[...project.devices].sort((a, b) => tagFull(a.tag).localeCompare(tagFull(b.tag))).map((x) => <option key={x.id} value={x.id}>{tagFull(x.tag)}</option>)}
              </select>
              <button className="ou-icon-btn" type="button" title={t('newDevice')} aria-label={t('newDevice')} onClick={() => setDlg({ k: 'device', id: null, assignTo: selSym.id })}><Icon name="plus" /></button>
              {dev && <button className="ou-icon-btn" type="button" title={t('editDeviceShort')} aria-label={t('editDeviceShort')} onClick={() => setDlg({ k: 'device', id: dev.id })}><Icon name="pencil" /></button>}
            </span>
          </>}
          {dev && <>
            <span className="ou-key">{t('component')}</span>
            <span className="ou-val ou-trunc" title={dev.component}>{lib?.components.find((c) => c.id === dev.component)?.description[lang] ?? (dev.component || <span className="ou-muted">{t('noComponent')}</span>)}</span>
          </>}
          {(role === 'main' || role === 'secondary') && d && <>
            <span className="ou-key">{t('field.pinLabels')}</span>
            <span className="ou-val"><input className="ou-input" aria-label={t('field.pinLabels')} placeholder={d.pins.map((p) => p.n).join(', ')} value={(selSym.pin_labels ?? []).join(', ')}
              onChange={(e) => up({ pin_labels: e.target.value ? e.target.value.split(',').map((x) => x.trim()) : undefined }, 'pins')} /></span>
          </>}
          {inf && (inf.refs.length > 0 || inf.mirror.length > 0) && <div className="ou-group">{t('crossRefs')}</div>}
          {inf?.refs.map((r, i) => (
            <button key={`r${i}`} className="os-xref" type="button" onClick={() => jump(r.page, 'sym', r.sym)}><span>{t('refTo')}</span><b className="ou-mono">{r.text}</b></button>
          ))}
          {inf?.mirror.map((m, i) => (
            <button key={`m${i}`} className="os-xref" type="button" onClick={() => jump(m.page, 'sym', m.sym)}><span>{t(`contact.${m.kind}` as Key)} {m.pins}</span><b className="ou-mono">{m.text}</b></button>
          ))}
        </div>
      );
    }
    if (selWire) {
      const up = (patch: Record<string, unknown>, key?: string) => edit((p) => updateWire(p, page.id, selWire.id, patch), key && `${selWire.id}.${key}`);
      const net = analysis?.wire_net[selWire.id];
      const meta = net !== undefined ? analysis?.net_meta[net] : undefined;
      const cable = selWire.core ? project.cables.find((c) => c.id === selWire.core!.cable) : undefined;
      const endText = (e: End) => ('sym' in e ? pinLabel(e.sym, e.pin) : t('freeEnd', { x: fmtNumber(e.x, locale), y: fmtNumber(e.y, locale) }));
      return (
        <div className="ou-props" data-testid="inspector-wire">
          <div className="ou-group">{t('wire')}</div>
          <span className="ou-key">{t('field.from')}</span><span className="ou-val ou-mono">{endText(selWire.a)}</span>
          <span className="ou-key">{t('field.to')}</span><span className="ou-val ou-mono">{endText(selWire.b)}</span>
          <span className="ou-key">{t('field.potential')}</span><span className="ou-val">{meta ? `${meta[0]}${meta[1] ? ` · ${meta[1]}` : ''}` : <span className="ou-muted">{t('calculating')}</span>}{meta?.[2] && <span className="ou-badge ou-error">{t('short')}</span>}</span>
          <span className="ou-key">{t('field.number')}</span>
          <span className="ou-val"><input className="ou-input" aria-label={t('field.number')} data-testid="wire-number" value={selWire.number ?? ''} onChange={(e) => up({ number: e.target.value || undefined }, 'number')} /></span>
          <span className="ou-key">{t('field.locked')}</span>
          <span className="ou-val"><label className="ou-check"><input type="checkbox" aria-label={t('field.locked')} checked={!!selWire.locked} onChange={(e) => up({ locked: e.target.checked || undefined })} />{t('lockedHint')}</label></span>
          <span className="ou-key">{t('field.crossSection')}</span>
          <span className="ou-val"><input className="ou-input" aria-label={t('field.crossSection')} value={selWire.cross_section ?? ''} onChange={(e) => up({ cross_section: e.target.value }, 'cs')} /><span className="ou-unit">mm²</span></span>
          <span className="ou-key">{t('field.colour')}</span>
          <span className="ou-val"><input className="ou-input" aria-label={t('field.colour')} value={selWire.colour ?? ''} onChange={(e) => up({ colour: e.target.value }, 'colour')} /></span>
          <span className="ou-key">{t('field.bend')}</span>
          <span className="ou-val"><select className="ou-select" aria-label={t('field.bend')} value={selWire.bend_h ? 'h' : 'v'} onChange={(e) => up({ bend_h: e.target.value === 'h' || undefined })}><option value="v">{t('bend.v')}</option><option value="h">{t('bend.h')}</option></select></span>
          <div className="ou-group">{t('cable')}</div>
          <span className="ou-key">{t('cable')}</span>
          <span className="ou-val">
            <select className="ou-select" aria-label={t('cable')} data-testid="wire-cable" value={selWire.core?.cable ?? ''} onChange={(e) => {
              const c = project.cables.find((x) => x.id === e.target.value);
              up({ core: c ? { cable: c.id, core: c.cores[0] ?? '' } : undefined });
            }}>
              <option value="">{t('none')}</option>
              {project.cables.map((c) => <option key={c.id} value={c.id}>{tagFull(c.tag)}</option>)}
            </select>
          </span>
          {cable && <>
            <span className="ou-key">{t('core')}</span>
            <span className="ou-val"><select className="ou-select" aria-label={t('core')} data-testid="wire-core" value={selWire.core?.core ?? ''} onChange={(e) => up({ core: { cable: cable.id, core: e.target.value } })}>
              {cable.cores.map((c) => <option key={c} value={c}>{c}</option>)}
            </select></span>
          </>}
        </div>
      );
    }
    const upPage = (patch: Partial<Page>) => edit((p) => updatePage(p, page.id, patch), `${page.id}.${Object.keys(patch).join()}`);
    const strips = project.devices.filter((d) => lib?.components.find((c) => c.id === d.component)?.kind === 'terminal' || [...deviceUse.keys()].includes(d.id));
    return (
      <div className="ou-props" data-testid="inspector-page">
        <div className="ou-group">{t('pageProps')}</div>
        <span className="ou-key">{t('field.pageNumber')}</span><span className="ou-val"><input className="ou-input" aria-label={t('field.pageNumber')} value={page.number} onChange={(e) => upPage({ number: e.target.value })} /></span>
        <span className="ou-key">{t('field.title')}</span><span className="ou-val"><input className="ou-input" aria-label={t('field.title')} data-testid="page-title" value={page.title} onChange={(e) => upPage({ title: e.target.value })} /></span>
        <span className="ou-key">{t('field.pageType')}</span>
        <span className="ou-val"><select className="ou-select" aria-label={t('field.pageType')} value={page.type} onChange={(e) => upPage({ type: e.target.value as PageType })}>{PAGE_TYPES.map((k) => <option key={k} value={k}>{t(`pt.${k}`)}</option>)}</select></span>
        <span className="ou-key">{t('aspect.function')}</span><span className="ou-val"><input className="ou-input" aria-label={t('aspect.function')} value={page.function} onChange={(e) => upPage({ function: e.target.value })} /></span>
        <span className="ou-key">{t('aspect.location')}</span><span className="ou-val"><input className="ou-input" aria-label={t('aspect.location')} value={page.location} onChange={(e) => upPage({ location: e.target.value })} /></span>
        {page.type === 'terminal' && <>
          <span className="ou-key">{t('field.strip')}</span>
          <span className="ou-val"><select className="ou-select" aria-label={t('field.strip')} value={page.strip} onChange={(e) => upPage({ strip: e.target.value })}>
            <option value="">{t('none')}</option>
            {strips.map((d) => <option key={d.id} value={d.id}>{tagFull(d.tag)}</option>)}
          </select></span>
        </>}
        <div className="ou-group">{t('titleBlock')}</div>
        <span className="ou-key">{t('field.projectName')}</span><span className="ou-val"><input className="ou-input" aria-label={t('field.projectName')} value={project.name} onChange={(e) => { const v = e.target.value; edit((p) => ({ ...p, name: v }), 'name'); }} /></span>
        {project.fields.map((f, i) => (
          <FieldRow key={f.key} label={f.label} valueLabel={t('fieldValue', { f: f.label })} value={f.value} onLabel={(v) => edit((p) => ({ ...p, fields: p.fields.map((x, j) => (j === i ? { ...x, label: v } : x)) }), `fl${i}`)}
            onValue={(v) => edit((p) => ({ ...p, fields: p.fields.map((x, j) => (j === i ? { ...x, value: v } : x)) }), `fv${i}`)} />
        ))}
        <p className="os-note">{t('titleBlockNote')}</p>
      </div>
    );
  };

  const statusText = () => {
    if (!stats) return t('calculating');
    return t('sbCounts', { s: fmtNumber(stats.symbols, locale), w: fmtNumber(stats.wires, locale), n: fmtNumber(stats.nets, locale), d: fmtNumber(stats.devices, locale) });
  };

  const bottom = () => {
    if (bottomTab === 'checks') {
      return (
        <table className="ou-table ou-dense os-checks" data-testid="checks">
          <thead><tr><th style={{ width: 90 }}>{t('col.severity')}</th><th>{t('col.message')}</th><th style={{ width: 70 }}>{t('col.page')}</th><th style={{ width: 90 }}>{t('col.at')}</th></tr></thead>
          <tbody>
            {checks.map((i: Issue, k) => (
              <tr key={k} data-code={i.code} tabIndex={0} onClick={() => jump(i.page, i.target, i.id, i.x, i.y)} onKeyDown={(e) => { if (e.key === 'Enter') jump(i.page, i.target, i.id, i.x, i.y); }}>
                <td><span className={`ou-badge ou-${i.severity === 'info' ? 'info' : i.severity}`}>{t(`sev.${i.severity}`)}</span></td>
                <td className="ou-trunc" title={i.code}>{checkText(lang, i)}</td>
                <td>{i.page ? pageNum(i.page) : '–'}</td>
                <td className="ou-mono">{i.page && (i.x || i.y) ? `/${pageNum(i.page)}.${columnOf(i.x)}` : '–'}</td>
              </tr>
            ))}
            {!checks.length && <tr><td colSpan={4} className="ou-muted">{analysis ? t('noIssues') : t('calculating')}</td></tr>}
          </tbody>
        </table>
      );
    }
    if (!report || report.kind !== bottomTab) return <div className="ou-empty"><span className="ou-spinner" /></div>;
    return (
      <table className="ou-table ou-dense os-report" data-testid={`report-${bottomTab}`}>
        <thead><tr>{report.columns.map((c) => <th key={c}>{t(`col.${c}` as Key)}</th>)}</tr></thead>
        <tbody>
          {report.rows.map((r, k) => {
            const tg = report.targets?.[k];
            return (
              <tr key={k} tabIndex={tg ? 0 : undefined} onClick={() => tg && jump(tg[0], bottomTab === 'terminals' || bottomTab === 'bom' ? 'sym' : 'wire', tg[1])}>
                {r.map((c, j) => <td key={j} className={report.columns[j] === 'qty' ? 'ou-num' : undefined} title={c}>{c}</td>)}
              </tr>
            );
          })}
          {!report.rows.length && <tr><td colSpan={report.columns.length} className="ou-muted">{t('emptyReport')}</td></tr>}
        </tbody>
      </table>
    );
  };

  const startResizeBottom = (e: React.PointerEvent<HTMLDivElement>) => {
    const y0 = e.clientY;
    const h0 = bottomH;
    const el = e.currentTarget;
    el.setPointerCapture(e.pointerId);
    const move = (ev: PointerEvent) => setBottomH(Math.max(90, Math.min(window.innerHeight - 260, h0 - (ev.clientY - y0))));
    const up = () => { el.removeEventListener('pointermove', move); el.removeEventListener('pointerup', up); };
    el.addEventListener('pointermove', move);
    el.addEventListener('pointerup', up);
  };

  const pageIndex = project && page ? project.pages.findIndex((p) => p.id === page.id) + 1 : 0;
  const title = `${path ? baseName(path) : project?.name || t('untitled')}${dirty ? ' •' : ''}`;
  useEffect(() => { document.title = `${title} – OpenSchema`; }, [title]);

  return (
    <div className="ou-app os-app">
      <nav className="ou-menubar os-menubar" aria-label={t('mainMenu')}>
        <Brand />
        {Object.keys(menus).map((id) => (
          <button key={id} type="button" data-menu={id} aria-haspopup="menu" aria-expanded={menu?.id === id} onPointerDown={(e) => e.stopPropagation()} onClick={(e) => openMenu(id, e.currentTarget)}>{t(`menu.${id}` as Key)}</button>
        ))}
        <span className="ou-grow" />
        <span className="os-doc" title={path ?? ''}>{title}</span>
      </nav>
      <div className="ou-toolbar os-toolbar" role="toolbar" aria-label={t('toolbar')}>
        <button className="ou-icon-btn" type="button" title={`${t('m.open')} (Ctrl+O)`} aria-label={t('m.open')} onClick={() => guard(() => setDlg({ k: 'path', kind: 'open' }))}><Icon name="folder" /></button>
        <button className="ou-icon-btn" type="button" title={`${t('m.save')} (Ctrl+S)`} aria-label={t('m.save')} onClick={() => void save(path).then((x) => x && toast('error', t('failed'), x))}><Icon name="download" /></button>
        <span className="ou-sep" />
        <button className="ou-icon-btn" type="button" title={`${t('undo')} (Ctrl+Z)`} aria-label={t('undo')} disabled={!hist.current.canUndo} onClick={undo}><Icon name="undo" /></button>
        <button className="ou-icon-btn os-flip" type="button" title={`${t('redo')} (Ctrl+Y)`} aria-label={t('redo')} disabled={!hist.current.canRedo} onClick={redo}><Icon name="undo" /></button>
        <span className="ou-sep" />
        <button className="ou-btn ou-ghost" type="button" aria-pressed={tool.k === 'select'} data-tool="select" title={`${t('tool.select')} (V, Esc)`} onClick={() => setTool({ k: 'select' })}><svg viewBox="0 0 16 16"><path d="M4 2.5v10l3-3 2 4.5 1.6-.7-2-4.4H13z" /></svg>{t('tool.select')}</button>
        <button className="ou-btn ou-ghost" type="button" aria-pressed={tool.k === 'wire'} data-tool="wire" title={`${t('tool.wire')} (W)`} onClick={() => setTool({ k: 'wire' })}><svg viewBox="0 0 16 16"><path d="M2.5 13.5v-6h11v-5" /><circle cx="2.5" cy="13.5" r="1" /><circle cx="13.5" cy="2.5" r="1" /></svg>{t('tool.wire')}</button>
        <button className="ou-icon-btn" type="button" title={`${t('rotate')} (R)`} aria-label={t('rotate')} disabled={!selSym && tool.k !== 'place'} onClick={rotate}><Icon name="refresh" /></button>
        <button className="ou-icon-btn" type="button" title={`${t('delete')} (Del)`} aria-label={t('delete')} disabled={!sel} onClick={del}><Icon name="trash" /></button>
        <span className="ou-sep" />
        <button className="ou-btn" type="button" data-action="number" title={`${t('m.number')} (F9)`} onClick={() => setDlg({ k: 'number' })}><svg viewBox="0 0 16 16"><path d="M3 5.5h10M3 10.5h10M6.5 2.5l-1 11M10.5 2.5l-1 11" /></svg>{t('numberShort')}</button>
        <button className="ou-btn" type="button" data-action="pdf" title={`${t('m.pdf')} (Ctrl+P)`} onClick={() => setDlg({ k: 'path', kind: 'pdf' })}><Icon name="file" />PDF</button>
        <button className="ou-btn" type="button" data-action="dxf" title={t('m.dxf')} onClick={() => setDlg({ k: 'path', kind: 'dxf' })}><Icon name="open" />DXF</button>
        <span className="ou-grow" />
        {tool.k === 'place' && <span className="os-hint">{t('placeHint', { s: defs.has(tool.symbol) ? name(defs.get(tool.symbol)!) : tool.symbol })}</span>}
        {tool.k === 'wire' && <span className="os-hint">{t('wireHint')}</span>}
        <button className="ou-icon-btn" type="button" title={t('settings')} aria-label={t('settings')} onClick={() => setDlg({ k: 'settings' })}><Icon name="gear" /></button>
      </div>
      <div className="ou-workspace os-work">
        <aside className="ou-panel ou-side os-left" style={{ flex: `0 0 ${leftW}px` }} aria-label={t('projectTree')}>
          <div className="ou-tabs" role="tablist">
            {(['pages', 'devices', 'cables'] as LeftTab[]).map((k) => <button key={k} role="tab" type="button" aria-selected={leftTab === k} onClick={() => setLeftTab(k)}>{t(`left.${k}`)}</button>)}
          </div>
          {leftTab === 'pages' && <>
            <div className="ou-panel-head">{t('pagesCount', { n: project?.pages.length ?? 0 })}<span className="ou-grow" />
              <button className="ou-icon-btn" type="button" title={t('newCircuitPage')} aria-label={t('newCircuitPage')} onClick={() => newPage('circuit')}><Icon name="plus" /></button>
              <button className="ou-icon-btn" type="button" title={t('deletePage')} aria-label={t('deletePage')} disabled={(project?.pages.length ?? 0) < 2} onClick={removePage}><Icon name="trash" /></button>
            </div>
            <div className="ou-panel-body">
              <nav className="ou-nav os-pages" aria-label={t('left.pages')}>
                {project?.pages.map((p) => {
                  const errs = analysis?.checks.filter((i) => i.page === p.id && i.severity === 'error').length ?? 0;
                  return (
                    <button key={p.id} type="button" data-page={p.id} aria-current={p.id === pageId ? 'page' : undefined} onClick={() => { setPageId(p.id); setSel(null); }}
                      onContextMenu={(e) => { e.preventDefault(); setPageId(p.id); setMenu({ id: 'ctx', x: e.clientX, y: e.clientY, items: menus.page }); }}>
                      <span className="os-pnum">{p.number}</span>
                      <span className="ou-trunc">{p.title || t(`pt.${p.type}`)}</span>
                      {errs > 0 && <span className="ou-dot ou-error" title={t('errorsN', { n: errs })} />}
                      <span className={`os-pt os-pt-${p.type}`} title={t(`pt.${p.type}`)}>{t(`ptShort.${p.type}`)}</span>
                    </button>
                  );
                })}
              </nav>
            </div>
          </>}
          {leftTab === 'devices' && <>
            <div className="ou-panel-head">{t('devicesCount', { n: project?.devices.length ?? 0 })}<span className="ou-grow" />
              <button className="ou-icon-btn" type="button" title={t('newDevice')} aria-label={t('newDevice')} onClick={() => setDlg({ k: 'device', id: null })}><Icon name="plus" /></button>
            </div>
            <div className="ou-panel-body">
              <table className="ou-table ou-dense os-devices">
                <thead><tr><th>{t('col.tag')}</th><th className="ou-num">{t('col.uses')}</th><th style={{ width: 54 }} /></tr></thead>
                <tbody>{[...(project?.devices ?? [])].sort((a, b) => tagFull(a.tag).localeCompare(tagFull(b.tag))).map((d) => {
                  const u = deviceUse.get(d.id);
                  return (
                    <tr key={d.id} onClick={() => u && jump(u.page, 'sym', u.sym)} title={lib?.components.find((c) => c.id === d.component)?.description[lang] ?? ''}>
                      <td className="ou-mono">{tagFull(d.tag)}</td><td className="ou-num">{u?.n ?? 0}</td>
                      <td className="os-rowbtns">
                        <button className="ou-icon-btn" type="button" aria-label={t('editDeviceShort')} onClick={(e) => { e.stopPropagation(); setDlg({ k: 'device', id: d.id }); }}><Icon name="pencil" /></button>
                        <button className="ou-icon-btn" type="button" aria-label={t('delete')} onClick={(e) => { e.stopPropagation(); setConfirm({ title: t('deleteDeviceTitle', { t: tagFull(d.tag) }), body: t('deleteDeviceBody', { n: u?.n ?? 0 }), action: t('delete'), danger: true, run: () => edit((p) => deleteDevice(p, d.id)) }); }}><Icon name="trash" /></button>
                      </td>
                    </tr>
                  );
                })}</tbody>
              </table>
            </div>
          </>}
          {leftTab === 'cables' && <>
            <div className="ou-panel-head">{t('cablesCount', { n: project?.cables.length ?? 0 })}<span className="ou-grow" />
              <button className="ou-icon-btn" type="button" title={t('newCable')} aria-label={t('newCable')} onClick={() => setDlg({ k: 'cable', id: null })}><Icon name="plus" /></button>
            </div>
            <div className="ou-panel-body">
              <table className="ou-table ou-dense os-cables">
                <thead><tr><th>{t('col.cable')}</th><th className="ou-num">{t('col.coresUsed')}</th><th style={{ width: 54 }} /></tr></thead>
                <tbody>{(project?.cables ?? []).map((c) => (
                  <tr key={c.id}>
                    <td className="ou-mono">{tagFull(c.tag)}</td><td className="ou-num">{coreUse.get(c.id) ?? 0}/{c.cores.length}</td>
                    <td className="os-rowbtns">
                      <button className="ou-icon-btn" type="button" aria-label={t('editCableShort')} onClick={() => setDlg({ k: 'cable', id: c.id })}><Icon name="pencil" /></button>
                      <button className="ou-icon-btn" type="button" aria-label={t('delete')} onClick={() => setConfirm({ title: t('deleteCableTitle', { t: tagFull(c.tag) }), body: t('deleteCableBody'), action: t('delete'), danger: true, run: () => edit((p) => deleteCable(p, c.id)) })}><Icon name="trash" /></button>
                    </td>
                  </tr>
                ))}</tbody>
              </table>
            </div>
          </>}
        </aside>
        <div {...leftHandle} aria-label={t('resizeLeft')} />
        <main className="ou-panel os-center">
          <div className="os-canvashead">
            <b>{page ? `${t('page')} ${page.number}` : ''}</b>
            <span className="ou-trunc">{page?.title}</span>
            {page && <span className={`os-pt os-pt-${page.type}`}>{t(`pt.${page.type}`)}</span>}
            {page && page.type !== 'circuit' && page.type !== 'terminal' && <span className="ou-muted os-small">{t('overviewNote')}</span>}
            {page?.type === 'terminal' && <span className="ou-muted os-small">{t('terminalNote')}</span>}
          </div>
          {page && lib ? (
            <Canvas page={page} defs={defs} analysis={analysis} sel={sel} tool={tool} flash={flash} issues={issuesHere} labels={{ pin: pinLabel }} ariaLabel={t('canvas')}
              onSelect={setSel} onMove={(id, x, y) => edit((p) => moveSymbol(p, page.id, id, x, y))} onPlace={onPlace} onWire={onWire}
              onCursor={setCursor} onZoom={setZoom} apiRef={(a) => { canvas.current = a; }} />
          ) : <div className="ou-empty"><span className="ou-spinner" /></div>}
          <div className="ou-splitter ou-horizontal" role="separator" aria-orientation="horizontal" aria-label={t('resizeBottom')} tabIndex={0} onPointerDown={startResizeBottom}
            onKeyDown={(e) => { if (e.key === 'ArrowUp') setBottomH((h) => h + 20); if (e.key === 'ArrowDown') setBottomH((h) => Math.max(90, h - 20)); }} />
          <section className="os-bottom" style={{ flex: `0 0 ${bottomH}px` }} aria-label={t('results')}>
            <div className="ou-tabs" role="tablist">
              {BOTTOM.map((k) => (
                <button key={k} role="tab" type="button" data-tab={k} aria-selected={bottomTab === k} onClick={() => setBottomTab(k)}>
                  {t(`tab.${k}`)}
                  {k === 'checks' && stats && <span className={`ou-badge ${stats.errors ? 'ou-error' : stats.warnings ? 'ou-warn' : 'ou-ok'} os-tabbadge`}>{stats.errors + stats.warnings}</span>}
                </button>
              ))}
              <span className="ou-grow" />
              {bottomTab === 'checks' && (
                <select className="ou-select os-sevfilter" aria-label={t('filterSeverity')} value={sevFilter} onChange={(e) => setSevFilter(e.target.value as typeof sevFilter)}>
                  <option value="all">{t('sev.all')}</option><option value="error">{t('sev.error')}</option><option value="warning">{t('sev.warning')}</option><option value="info">{t('sev.info')}</option>
                </select>
              )}
              {bottomTab !== 'checks' && <button className="ou-btn ou-ghost os-small" type="button" onClick={() => setDlg({ k: 'path', kind: 'csv' })}>{t('exportCsv')}</button>}
            </div>
            <div className="ou-panel-body">{bottom()}</div>
          </section>
          <Toasts items={toasts} dismiss={(id) => setToasts((l) => l.filter((x) => x.id !== id))} closeLabel={t('close')} />
        </main>
        <div {...rightHandle} aria-label={t('resizeRight')} />
        <aside className="ou-panel os-right" style={{ flex: `0 0 ${rightW}px` }}>
          <section className="os-lib" aria-label={t('library')}>
            <div className="ou-panel-head">{t('library')}</div>
            <div className="os-libsearch ou-search"><Icon name="search" /><input className="ou-input" type="search" aria-label={t('searchSymbols')} placeholder={t('searchSymbols')} value={libQ} onChange={(e) => setLibQ(e.target.value)} /></div>
            <div className="ou-panel-body os-libbody">
              {libGroups.map(([cat, list]) => (
                <div key={cat} className="os-libgroup">
                  <h4>{t(`cat.${cat}` as Key)}</h4>
                  {list.map((d) => (
                    <button key={d.id} type="button" data-symbol={d.id} className="os-libitem" aria-pressed={tool.k === 'place' && tool.symbol === d.id} title={name(d)}
                      onClick={() => setTool({ k: 'place', symbol: d.id, rot: 0 })}>
                      <SymbolIcon def={d} /><span className="ou-trunc">{name(d)}</span>
                    </button>
                  ))}
                </div>
              ))}
              <p className="os-note">{t('libNote')}</p>
            </div>
          </section>
          <section className="os-inspector" aria-label={t('properties')}>
            <div className="ou-panel-head">{t('properties')}</div>
            <div className="ou-panel-body">{inspector()}</div>
          </section>
        </aside>
      </div>
      <footer className="ou-statusbar os-status">
        <span data-testid="sb-page">{page ? t('sbPage', { n: page.number, i: pageIndex, c: project?.pages.length ?? 0 }) : ''}</span>
        <span className="os-sb-cursor">{cursor ? t('sbCursor', { x: fmtNumber(cursor[0], locale, 1), y: fmtNumber(cursor[1], locale, 1), c: columnOf(cursor[0]) }) : t('sbNoCursor')}</span>
        <span data-testid="sb-counts">{statusText()}</span>
        <span data-testid="sb-checks" className={stats?.errors ? 'os-sb-err' : undefined}>{stats ? t('sbChecks', { e: stats.errors, w: stats.warnings }) : ''}</span>
        <span>{stats ? t('sbNumbered', { n: fmtNumber(stats.numbered, locale), t: fmtNumber(stats.electrical_wires, locale) }) : ''}</span>
        <span className="ou-grow" />
        {analysing ? <span className="ou-spinner" aria-label={t('calculating')} /> : analysis && <span>{t('sbAnalysis', { ms: fmtNumber(analysis.ms, locale, 1) })}</span>}
        <span>{fmtNumber(Math.round(zoom / 3.78 * 100), locale)} %</span>
        <span>{isDesktop() ? t('desktop') : t('browserBridge')}</span>
      </footer>
      {menu && (
        <div className="ou-menu" role="menu" style={{ left: Math.min(menu.x, window.innerWidth - 260), top: Math.min(menu.y, window.innerHeight - 40 - menu.items.length * 28) }} onPointerDown={(e) => e.stopPropagation()}>
          {menu.items.map((m, i) => (m === 'sep' ? <hr key={i} /> : (
            <button key={i} role="menuitem" type="button" data-testid={m.testid} aria-disabled={m.disabled || undefined} onClick={() => { if (m.disabled) return; setMenu(null); m.run(); }}>{m.label}{m.kbd && <kbd>{m.kbd}</kbd>}</button>
          )))}
        </div>
      )}
      {dlg?.k === 'path' && (
        <PathDialog t={t} kind={dlg.kind} pageScope={dlg.kind === 'pdf' || dlg.kind === 'dxf'} csvKinds={BOTTOM.filter((k) => k !== 'checks')}
          initial={dlg.kind === 'open' || dlg.kind === 'save' ? path ?? '' : ''} onClose={() => setDlg(null)}
          onSubmit={async (target, opts) => {
            if (dlg.kind === 'open') return openFile(target);
            if (dlg.kind === 'save') { const r = await save(target); if (!r) setDlg(null); return r; }
            return exportTo(dlg.kind, target, opts);
          }} />
      )}
      {dlg?.k === 'number' && project && <NumberDialog t={t} numbering={project.numbering} onClose={() => setDlg(null)} onRun={runNumbering} />}
      {dlg?.k === 'settings' && <SettingsDialog t={t} lang={lang} setLang={setLang} theme={theme} setTheme={setTheme} version={info?.version ?? '–'} onClose={() => setDlg(null)} />}
      {dlg?.k === 'device' && project && lib && (() => {
        const dev = dlg.id ? project.devices.find((d) => d.id === dlg.id) ?? null : null;
        const target = dlg.assignTo ? page?.symbols.find((s) => s.id === dlg.assignTo) : undefined;
        const letter = LETTER[target?.symbol ?? ''] ?? 'A';
        const suggest = { function: page?.function ?? '', location: page?.location ?? '', product: nextProduct(project, letter) };
        return (
          <DeviceDialog t={t} lang={lang} components={lib.components} device={dev} suggest={suggest} onClose={() => setDlg(null)}
            onSave={(tag, component, description) => {
              const full = tagFull(tag);
              if (project.devices.some((d) => d.id !== dlg.id && tagFull(d.tag) === full)) return t('tagExists', { t: full });
              if (dev) edit((p) => updateDevice(p, dev.id, { tag, component, description }));
              else edit((p) => {
                const [q, id] = addDevice(p, tag, component);
                const r = { ...q, devices: q.devices.map((d) => (d.id === id ? { ...d, description } : d)) };
                return target && page ? updateSymbol(r, page.id, target.id, { device: id }) : r;
              });
              setDlg(null);
              return null;
            }} />
        );
      })()}
      {dlg?.k === 'cable' && project && lib && (() => {
        const c = dlg.id ? project.cables.find((x) => x.id === dlg.id) ?? null : null;
        const used = new Set(project.cables.map((x) => x.tag.product));
        let n = 1; while (used.has(`W${n}`)) n++;
        return (
          <CableDialog t={t} lang={lang} components={lib.components} cable={c} suggest={{ function: page?.function ?? '', location: '', product: `W${n}` }} onClose={() => setDlg(null)}
            onSave={(tag, component, cores, length) => {
              if (!cores.length) return t('noCores');
              if (c) edit((p) => updateCable(p, c.id, { tag, component, cores, length_m: length }));
              else edit((p) => { const [q, id] = addCable(p, tag, component, cores); return updateCable(q, id, { length_m: length }); });
              setDlg(null);
              return null;
            }} />
        );
      })()}
      <Confirm spec={confirm} cancelLabel={t('cancel')} onClose={() => setConfirm(null)} />
    </div>
  );
}

function FieldRow({ label, valueLabel, value, onLabel, onValue }: { label: string; valueLabel: string; value: string; onLabel: (v: string) => void; onValue: (v: string) => void }) {
  return <>
    <span className="ou-key"><input className="ou-input os-fieldlabel" aria-label={label} value={label} onChange={(e) => onLabel(e.target.value)} /></span>
    <span className="ou-val"><input className="ou-input" aria-label={valueLabel} value={value} onChange={(e) => onValue(e.target.value)} /></span>
  </>;
}

import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { api, isDesktop, parseError, type ClashRow, type ClashTest, type Diff, type ElementDetail, type Info, type ChangeKind, type Issue, type ModelEntry, type ModelSummary, type ProjectState, type QtyKey, type QtyRow, type Room, type Tolerance, type V3, type Viewpoint } from './api';
import { AddModelDialog, BcfExportDialog, BcfImportDialog, ClashTestDialog, ExportCopyDialog, ExportTableDialog, IssueDialog, ReportDialog, SettingsDialog, type C, type Notify } from './dialogs';
import { initialLang, translate, translateError, type Key, type Lang, type Tr } from './i18n';
import { catColor, catLabel, changeRows, setCategoryLang, farFromOrigin, fmtCount, fmtLen, fmtMs, isEditable, transformMatrix, applyM, type ChangeRow, type Locale, type TreeNode } from './model';
import {
  ClashInspector, ClashPanel, ElementInspector, IssueInspector, IssuesPanel, MeasurePanel, ModelInspector, ModelTree, NodeInspector, SectionPanel,
  type Sel,
} from './panels';
import { ChangeInspector, ComparePanel, Legend, QuantitiesPanel, QuantityInspector, RoomInspector, RoomsPanel, roomDefault, roomKey, cmpDefault, cmpTolerance, detailText, oldNew, qtyDefault, type QtyResult } from './tables';
import { Confirm, Icon, Toasts, useSplitter, type ConfirmSpec, type Toast } from './ui';
import { Viewer, type Measure, type Section } from './viewer';

type Focus = { k: 'element'; s: Sel } | { k: 'model'; id: string } | { k: 'node'; model: string; node: TreeNode; count: number } | { k: 'clash'; id: string } | { k: 'issue'; guid: string } | { k: 'change'; row: ChangeRow } | { k: 'room'; room: Room } | { k: 'qty'; row: QtyRow; by: QtyKey[]; total: boolean } | null;
type Tab = 'clashes' | 'issues' | 'quantities' | 'rooms' | 'compare' | 'measure' | 'sections';
type Dlg = { k: 'add' } | { k: 'test'; test: ClashTest | null } | { k: 'issue'; issue: Issue | null } | { k: 'bcfExport' } | { k: 'bcfImport' } | { k: 'report' } | { k: 'copy'; id: string } | { k: 'settings' } | { k: 'qtyExport' } | { k: 'roomExport'; models: string[]; only: [string, number][] | null } | { k: 'cmpExport'; guids: string[] | null } | null;
type Menu = { x: number; y: number; items: Sel[]; model?: string; clash?: ClashRow } | null;
type Tint = { model: string; index: number; color: V3 };

const CLASH_A: V3 = [1, 0.23, 0.19];
const CLASH_B: V3 = [0, 0.48, 1];
const CHG: Record<ChangeKind, V3> = { added: [0.18, 0.7, 0.3], removed: [0.88, 0.2, 0.2], geometry: [0.98, 0.6, 0.1], position: [0.15, 0.5, 0.92], storey: [0.6, 0.35, 0.85], properties: [0.85, 0.78, 0.15] };
const CHG_ORDER = Object.keys(CHG) as ChangeKind[];
const baseName = (p: string) => p.split(/[\\/]/).pop() ?? p;
const MODEL_COLORS: V3[] = [[0.78, 0.76, 0.72], [0.55, 0.62, 0.78], [0.35, 0.68, 0.62], [0.9, 0.72, 0.3], [0.8, 0.5, 0.35], [0.62, 0.5, 0.75]];
const hex = (c: V3) => `FF${c.map((x) => Math.round(x * 255).toString(16).padStart(2, '0')).join('').toUpperCase()}`;
const unhex = (h: string): V3 | null => {
  const m = /^(?:[0-9a-f]{2})?([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(h.trim());
  return m ? [parseInt(m[1], 16) / 255, parseInt(m[2], 16) / 255, parseInt(m[3], 16) / 255] : null;
};

function applyTheme(theme: string) {
  if (theme === 'system') document.documentElement.removeAttribute('data-theme');
  else document.documentElement.setAttribute('data-theme', theme);
}
const isDark = (theme: string) => theme === 'dark' || (theme === 'system' && window.matchMedia?.('(prefers-color-scheme: dark)').matches);

function Brand() {
  return (
    <div className="ob-brand">
      <svg viewBox="0 0 18 18" aria-hidden="true"><rect x="1.5" y="1.5" width="15" height="15" rx="3" fill="var(--ou-accent)" /><path d="M5 12.5V7.2L9 4.8l4 2.4v5.3L9 14.9z" fill="none" stroke="var(--ou-accent-text)" strokeWidth="1.2" strokeLinejoin="round" /><path d="M5 7.2l4 2.4 4-2.4M9 9.6v5.3" fill="none" stroke="var(--ou-accent-text)" strokeWidth="1.2" /></svg>
      OpenBIM
    </div>
  );
}

function useVSplit(initial: number, min: number, key: string) {
  const [h, setH] = useState(() => { const s = Number(localStorage.getItem(key)); return Number.isFinite(s) && s >= min ? s : initial; });
  useEffect(() => { localStorage.setItem(key, String(h)); }, [h, key]);
  const clamp = (v: number) => Math.max(min, Math.min(window.innerHeight - 220, v));
  const onPointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    e.preventDefault();
    const start = e.clientY, base = h, el = e.currentTarget;
    el.setPointerCapture(e.pointerId);
    el.classList.add('ou-dragging');
    const move = (ev: PointerEvent) => setH(clamp(base - (ev.clientY - start)));
    const up = () => { el.classList.remove('ou-dragging'); el.removeEventListener('pointermove', move); el.removeEventListener('pointerup', up); };
    el.addEventListener('pointermove', move);
    el.addEventListener('pointerup', up);
  };
  const onKeyDown = (e: React.KeyboardEvent) => {
    const d = e.key === 'ArrowUp' ? 10 : e.key === 'ArrowDown' ? -10 : 0;
    if (d) { e.preventDefault(); setH((x) => clamp(x + d)); }
  };
  return [h, { role: 'separator', 'aria-orientation': 'horizontal' as const, tabIndex: 0, className: 'ou-splitter ou-horizontal', onPointerDown, onKeyDown, 'aria-valuenow': h }] as const;
}

export function App() {
  const [lang, setLang] = useState<Lang>(initialLang);
  setCategoryLang(lang);
  const [theme, setTheme] = useState(() => localStorage.getItem('openbim.theme') ?? 'system');
  const t = useCallback<Tr>((k, v) => translate(lang, k, v), [lang]);
  const locale: Locale = lang === 'de' ? 'de-CH' : 'en-GB';
  const tErr = useCallback((e: unknown) => translateError(lang, parseError(e), locale), [lang, locale]);

  const [info, setInfo] = useState<Info | null>(null);
  const [project, setProject] = useState<ProjectState | null>(null);
  const [summaries, setSummaries] = useState<Record<string, ModelSummary>>({});
  const [issues, setIssues] = useState<Issue[]>([]);
  const [sel, setSel] = useState<Sel[]>([]);
  const [focus, setFocus] = useState<Focus>(null);
  const [detail, setDetail] = useState<ElementDetail | null>(null);
  const [tab, setTab] = useState<Tab>('clashes');
  const [tool, setTool] = useState<'select' | 'measure'>('select');
  const [pending, setPending] = useState<V3 | null>(null);
  const [measures, setMeasures] = useState<Measure[]>([]);
  const [sections, setSections] = useState<Section[]>([]);
  const [tints, setTints] = useState<Tint[]>([]);
  const [colorMode, setColorMode] = useState<'category' | 'discipline' | 'model'>('category');
  const [activeTest, setActiveTest] = useState('');
  const [clashSel, setClashSel] = useState<string[]>([]);
  const [issueSel, setIssueSel] = useState<string[]>([]);
  const [running, setRunning] = useState(false);
  const [pair, setPair] = useState({ old: '', neu: '' });
  const [diff, setDiff] = useState<{ diff: Diff; old: string; neu: string; tol: Tolerance } | null>(null);
  const [cmp, setCmp] = useState(cmpDefault);
  const [qty, setQty] = useState(qtyDefault);
  const [qtyRes, setQtyRes] = useState<QtyResult | null>(null);
  const [roomView, setRoomView] = useState(roomDefault);
  const [issuing, setIssuing] = useState(false);
  const [cmpColored, setCmpColored] = useState(false);
  const [comparing, setComparing] = useState(false);
  const [q, setQ] = useState('');
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [confirm, setConfirm] = useState<ConfirmSpec | null>(null);
  const [menu, setMenu] = useState<Menu>(null);
  const [dlg, setDlg] = useState<Dlg>(null);
  const [glError, setGlError] = useState<string | null>(null);
  const [busy, setBusy] = useState<{ cmd: string; stage: string; fraction: number } | null>(null);
  const [loadingIds, setLoadingIds] = useState<string[]>([]);
  const [vstat, setVstat] = useState({ ms: 0, frames: 0, visible: 0, hidden: 0, tris: 0, box: null as { min: V3; max: V3 } | null });
  const [sideW, sideHandle] = useSplitter(280, 200, 520, 'before', 'openbim.sideWidth');
  const [inspW, inspHandle] = useSplitter(Math.round(Math.min(460, Math.max(340, window.innerWidth * 0.24))), 280, 760, 'after', 'openbim.inspWidth');
  const [bottomH, bottomHandle] = useVSplit(Math.round(window.innerHeight * 0.3), 120, 'openbim.bottomHeight');
  const [tallH, tallHandle] = useVSplit(Math.round(window.innerHeight * 0.45), 120, 'openbim.tableHeight');
  const tall = tab === 'quantities' || tab === 'rooms' || tab === 'compare';
  const hostRef = useRef<HTMLDivElement>(null);
  const labelsRef = useRef<HTMLDivElement>(null);
  const viewerRef = useRef<Viewer | null>(null);
  const loading = useRef(new Set<string>());
  const searchRef = useRef<HTMLInputElement>(null);
  const down = useRef<{ x: number; y: number } | null>(null);
  const nextId = useRef(1);
  const cmpHidden = useRef<Sel[]>([]);

  const toast = useCallback<Notify>((kind, title, text) => {
    const id = Date.now() + Math.random();
    setToasts((l) => [...l.slice(-2), { id, kind, title, text }]);
    setTimeout(() => setToasts((l) => l.filter((y) => y.id !== id)), kind === 'error' ? 9000 : 5000);
  }, []);
  const fail = useCallback((e: unknown) => toast('error', t('failed'), tErr(e)), [t, tErr, toast]);
  const c: C = useMemo(() => ({ t, tErr, locale, lang, toast, fail }), [t, tErr, locale, lang, toast, fail]);
  const V = () => viewerRef.current;

  const reload = useCallback(async () => {
    try { setProject(await api.project()); } catch (e) { fail(e); }
  }, [fail]);
  const reloadIssues = useCallback(async () => {
    try { setIssues(await api.issues()); } catch (e) { fail(e); }
  }, [fail]);

  useEffect(() => {
    let v: Viewer;
    try { v = new Viewer(hostRef.current!, labelsRef.current!); } catch (e) {
      setGlError(String((e as Error)?.message ?? e));
      void reload(); void reloadIssues(); api.info().then(setInfo, fail);
      return;
    }
    viewerRef.current = v;
    let timer = 0;
    v.onRender = () => {
      if (timer) return;
      timer = window.setTimeout(() => {
        timer = 0;
        setVstat({ ms: v.lastRenderMs, frames: v.frames, visible: v.visibleCount(), hidden: v.hiddenCount(), tris: v.triangles(), box: v.worldBox() });
      }, 120);
    };
    (window as unknown as { __openbim: unknown }).__openbim = { viewer: v };
    void reload();
    void reloadIssues();
    api.info().then(setInfo, fail);
    let un: (() => void) | undefined;
    if (isDesktop()) {
      void import('@tauri-apps/api/event').then(({ listen }) => listen<{ cmd: string; stage: string; fraction: number }>('progress', (e) => setBusy(e.payload.stage === 'done' || e.payload.fraction >= 1 ? null : e.payload))).then((f) => { un = f; });
    }
    return () => { clearTimeout(timer); un?.(); v.dispose(); viewerRef.current = null; };
  }, []);

  useEffect(() => { applyTheme(theme); localStorage.setItem('openbim.theme', theme); V()?.setTheme(isDark(theme)); }, [theme]);
  useEffect(() => { document.documentElement.lang = lang === 'de' ? 'de-CH' : 'en-GB'; localStorage.setItem('openbim.lang', lang); }, [lang]);

  const entries = project?.models ?? [];
  const entryOf = (id: string) => entries.find((m) => m.entry.id === id)?.entry;
  const colorOf = useCallback((e: ModelEntry, s: ModelSummary, mode = colorMode) => {
    const mi = Math.max(0, entries.findIndex((m) => m.entry.id === e.id));
    if (mode === 'model') return () => MODEL_COLORS[mi % MODEL_COLORS.length];
    if (mode === 'discipline') return () => catColor('', e.discipline);
    return (i: number) => catColor(s.elements[i]?.[1] ?? '', e.discipline);
  }, [entries, colorMode]);

  useEffect(() => {
    const v = V();
    if (!v || !project) return;
    const ids = new Set(project.models.map((m) => m.entry.id));
    for (const id of [...v.models.keys()]) if (!ids.has(id)) v.removeModel(id);
    setSummaries((x) => Object.fromEntries(Object.entries(x).filter(([k]) => ids.has(k))));
    for (const { entry, state } of project.models) {
      if (!state.ok) continue;
      if (v.models.has(entry.id)) {
        v.setVisible(entry.id, entry.visible);
        v.setTransform(entry.id, transformMatrix(entry.transform));
        continue;
      }
      if (loading.current.has(entry.id)) continue;
      loading.current.add(entry.id);
      setLoadingIds((l) => [...l, entry.id]);
      void (async () => {
        try {
          const s = await api.model(entry.id);
          const mesh = await api.mesh(entry.id);
          const vv = V();
          if (!vv) return;
          setSummaries((x) => ({ ...x, [entry.id]: s }));
          vv.setModel(entry.id, mesh, transformMatrix(entry.transform), entry.visible, colorOf(entry, s));
          if (!vv.userMoved) vv.fitAll();
        } catch (e) { fail(e); } finally {
          loading.current.delete(entry.id);
          setLoadingIds((l) => l.filter((x) => x !== entry.id));
        }
      })();
    }
  }, [project]);

  useEffect(() => {
    const v = V();
    if (!v) return;
    for (const { entry } of entries) { const s = summaries[entry.id]; if (s && v.models.has(entry.id)) v.recolor(entry.id, colorOf(entry, s)); }
  }, [colorMode, entries.map((m) => `${m.entry.id}${m.entry.discipline}`).join()]);
  useEffect(() => { V()?.select(sel); }, [sel, summaries]);
  useEffect(() => { V()?.setColors(tints); }, [tints, summaries]);
  useEffect(() => { V()?.setSections(sections); }, [sections]);
  useEffect(() => { V()?.setMeasures(measures, (m) => fmtLen(Math.hypot(m.b[0] - m.a[0], m.b[1] - m.a[1], m.b[2] - m.a[2]), locale)); }, [measures, locale]);
  useEffect(() => { V()?.setPending(pending); }, [pending]);

  useEffect(() => {
    if (focus?.k !== 'element') { setDetail(null); return; }
    let live = true;
    api.element(focus.s.model, focus.s.index).then((d) => live && setDetail(d), (e) => { if (live) { setDetail(null); fail(e); } });
    return () => { live = false; };
  }, [focus, project]);

  const tests = project?.clash_tests ?? [];
  const test = tests.find((x) => x.id === activeTest) ?? tests[0] ?? null;
  const rows = test?.last?.clashes ?? [];
  const guidIndex = useMemo(() => {
    const m = new Map<string, Sel[]>();
    for (const [id, s] of Object.entries(summaries)) s.elements.forEach((e, index) => { const l = m.get(e[0]); if (l) l.push({ model: id, index }); else m.set(e[0], [{ model: id, index }]); });
    return m;
  }, [summaries]);
  const guidOf = (s: Sel) => summaries[s.model]?.elements[s.index]?.[0];
  const loaded = entries.some((m) => m.state.ok);

  const selectEl = (items: Sel[], add = false, node?: { model: string; node: TreeNode }) => {
    V()?.setGhost(null);
    const next = add ? [...sel.filter((s) => !items.some((i) => i.model === s.model && i.index === s.index)), ...items] : items;
    setSel(next);
    if (node) setFocus({ k: 'node', model: node.model, node: node.node, count: items.length });
    else if (next.length === 1) setFocus({ k: 'element', s: next[0] });
    else if (!next.length && focus?.k === 'element') setFocus(null);
  };
  const fitSel = (items = sel) => { const v = V(); if (!v) return; if (items.length) v.fit(v.boxOf(items)); else v.fitAll(); };
  const hide = (items = sel) => { if (!items.length) return; V()?.hide(items); setSel([]); };
  const isolate = (items = sel) => { if (!items.length) return; V()?.isolate(items); };
  const showAll = () => V()?.showAll();

  const updateModel = async (id: string, patch: Parameters<typeof api.updateModel>[1]) => {
    try { await api.updateModel(id, patch); await reload(); } catch (e) { fail(e); }
  };
  const removeModel = (id: string) => {
    const e = entryOf(id);
    setConfirm({
      title: t('removeModelTitle', { n: e?.name ?? id }), body: t('removeModelBody'), action: t('removeModel'), danger: true,
      run: () => void api.removeModel(id).then(() => { if (diff && (diff.old === id || diff.neu === id)) { stopCompare(); setDiff(null); } setSel((s) => s.filter((x) => x.model !== id)); setFocus(null); toast('ok', t('modelRemoved', { n: e?.name ?? id })); return reload(); }, fail),
    });
  };

  const zoomClash = (r: ClashRow) => {
    leaveCompare();
    const v = V();
    const tt: Tint[] = [{ model: r.a.model, index: r.a.index, color: CLASH_A }, { model: r.b.model, index: r.b.index, color: CLASH_B }];
    setTints(tt);
    setSel([]);
    setFocus({ k: 'clash', id: r.id });
    if (!v) return;
    v.show(tt);
    v.setGhost(tt);
    v.setColors(tt);
    v.select([]);
    const g = 1.5;
    v.fit({ min: r.region.min.map((x) => x - g) as V3, max: r.region.max.map((x) => x + g) as V3 });
  };

  const hiddenGuids = (v: Viewer) => {
    const hidden = v.hiddenItems();
    const keys = new Set(hidden.map((x) => `${x.model}#${x.index}`));
    const shown = (g: string) => guidIndex.get(g)?.some((s) => entryOf(s.model)?.visible && !keys.has(`${s.model}#${s.index}`));
    return [...new Set(hidden.map(guidOf).filter((x): x is string => !!x && !shown(x)))];
  };
  const capture = async (): Promise<Viewpoint> => {
    const v = V();
    if (!v) return { guid: '', camera: null, selection: sel.map(guidOf).filter((x): x is string => !!x), default_visibility: true, exceptions: [], coloring: [], clipping: [], snapshot: null };
    const png = v.snapshot();
    let snapshot: string | null = null;
    try { snapshot = (await api.saveSnapshot(png)).snapshot; } catch (e) { toast('warn', t('snapshotFailed'), tErr(e)); }
    const coloring = new Map<string, string[]>();
    for (const x of tints) { const g = guidOf(x); if (g) { const k = hex(x.color); coloring.set(k, [...(coloring.get(k) ?? []), g]); } }
    return {
      guid: '', camera: v.getCamera(), selection: sel.map(guidOf).filter((x): x is string => !!x), default_visibility: true,
      exceptions: hiddenGuids(v).slice(0, 5000), coloring: [...coloring.entries()], clipping: v.clippingPlanes(), snapshot,
    };
  };

  const applyViewpoint = (vp: Viewpoint) => {
    const v = V();
    if (!v) return;
    leaveCompare();
    const items = (gs: string[]) => gs.flatMap((g) => guidIndex.get(g) ?? []);
    v.setGhost(null);
    v.showAll();
    if (!vp.default_visibility) v.isolate(items(vp.exceptions)); else if (vp.exceptions.length) v.hide(items(vp.exceptions));
    const selItems = items(vp.selection);
    if (selItems.length) v.setGhost(selItems);
    setSel(vp.coloring.length ? [] : selItems);
    setTints(vp.coloring.flatMap(([h, gs]) => { const col = unhex(h); return col ? items(gs).map((s) => ({ ...s, color: col })) : []; }));
    const secs: Section[] = [];
    let skipped = 0;
    for (const p of vp.clipping) {
      const k = p.direction.findIndex((d) => Math.abs(Math.abs(d) - 1) < 1e-6);
      if (k < 0) { skipped++; continue; }
      secs.push({ id: nextId.current++, axis: (['x', 'y', 'z'] as const)[k], value: p.location[k], flip: p.direction[k] < 0 });
    }
    setSections(secs);
    if (skipped) toast('warn', t('planesSkipped', { n: skipped }));
    const missing = vp.selection.filter((g) => !guidIndex.has(g)).length;
    if (missing) toast('info', t('vpMissing', { n: missing }));
    if (vp.camera) v.setCamera(vp.camera);
  };

  const runClash = async () => {
    if (!test) return;
    setRunning(true);
    try {
      const r = await api.runClash(test.id);
      await reload();
      toast('ok', t('clashDone', { n: fmtCount(r.last?.clashes.length ?? 0, locale) }), r.last ? fmtMs(r.last.ms, locale) : undefined);
    } catch (e) { fail(e); } finally { setRunning(false); setBusy(null); }
  };
  const setClashStatus = async (ids: string[], s: string) => {
    if (!test) return;
    try { await api.clashStatus(test.id, ids, s); await reload(); } catch (e) { fail(e); }
  };
  const issueFromClash = async (r: ClashRow) => {
    if (!test) return;
    try {
      zoomClash(r);
      const vp = await capture();
      vp.selection = [r.a.guid, r.b.guid];
      vp.coloring = [[hex(CLASH_A), [r.a.guid]], [hex(CLASH_B), [r.b.guid]]];
      const i = await api.issueFromClash(test.id, r.id, vp);
      await Promise.all([reload(), reloadIssues()]);
      setIssueSel([i.guid]);
      toast('ok', t('issueCreated'), i.title);
    } catch (e) { fail(e); }
  };
  const deleteTest = () => {
    if (!test) return;
    setConfirm({ title: t('deleteTestTitle', { n: test.name }), body: t('deleteTestBody'), action: t('delete'), danger: true, run: () => void api.deleteClashTest(test.id).then(reload, fail) });
  };
  const deleteIssue = (i: Issue) => setConfirm({
    title: t('deleteIssueTitle', { n: i.title }), body: t('deleteIssueBody'), action: t('delete'), danger: true,
    run: () => void api.deleteIssue(i.guid).then(() => { setFocus(null); setIssueSel([]); return Promise.all([reloadIssues(), reload()]); }, fail),
  });

  const leaveCompare = () => { V()?.show(cmpHidden.current); cmpHidden.current = []; setCmpColored(false); };
  const stopCompare = () => { leaveCompare(); setTints([]); V()?.setGhost(null); };
  const runCompare = async () => {
    const tol = cmpTolerance(cmp);
    if (!tol) return;
    setComparing(true);
    try { const d = await api.compare(pair.old, pair.neu, tol); setDiff({ diff: d, old: pair.old, neu: pair.neu, tol }); setFocus((f) => (f?.k === 'change' ? null : f)); } catch (e) { fail(e); } finally { setComparing(false); }
  };
  useEffect(() => {
    const v = V();
    if (!cmpColored || !diff) return;
    const tt = changeRows(diff.diff, diff.old, diff.neu).map((r) => ({ ...(r.neu ?? r.old!), color: CHG[r.kinds[0]] }));
    setTints(tt);
    if (!v) return;
    v.show(cmpHidden.current);
    const removed = new Set(diff.diff.removed.map((x) => x.index));
    const old = v.models.get(diff.old);
    cmpHidden.current = old ? Array.from({ length: old.count }, (_, index) => ({ model: diff.old, index })).filter((x) => !removed.has(x.index) && !old.hidden[x.index]) : [];
    v.hide(cmpHidden.current);
    v.setGhost(tt);
  }, [cmpColored, diff]);
  const onCompareRow = (r: ChangeRow) => {
    const s = r.neu ?? r.old!;
    setSel([s]); setFocus({ k: 'change', row: r }); fitSel([s]);
  };
  const issueFromChange = async (r: ChangeRow) => {
    if (issuing || !diff) return;
    setIssuing(true);
    try {
      onCompareRow(r);
      const vp = await capture();
      vp.selection = [r.guid];
      vp.coloring = [[hex(CHG[r.kinds[0]]), [r.guid]]];
      const kinds = r.kinds.map((k) => t(`chg.${k}` as Key));
      const files = [diff.old, diff.neu].map((id) => entryOf(id)).filter((x): x is ModelEntry => !!x);
      const i = await api.saveIssue({
        guid: '', title: t('changeIssueTitle', { n: r.name || catLabel(r.category), k: kinds.join(', ') }).slice(0, 250),
        description: [`${files.map((f) => f.name).join(' → ')}`, `GlobalId: ${r.guid}`, detailText(c, r), ...oldNew(c, r).map(([f, a, b]) => `${f}: ${a || '∅'} → ${b || '∅'}`)].filter((x, j, l) => x && l.indexOf(x) === j).join('\n').slice(0, 20000),
        topic_type: 'Issue', status: 'Open', priority: 'Normal', labels: kinds, assigned_to: '', due_date: null, stage: '', creation_date: '', creation_author: project?.author ?? '', modified_date: null, modified_author: null,
        reference_links: [], comments: [], viewpoints: [vp], ifc_files: [...new Set(files.map((f) => baseName(f.path)))], clash: null,
      });
      await Promise.all([reload(), reloadIssues()]);
      toast('ok', t('issueCreated'), i.title);
    } catch (e) { fail(e); } finally { setIssuing(false); }
  };
  const onQtyRow = (row: QtyRow, by: QtyKey[]) => {
    const total = row === qtyRes?.q.total;
    V()?.setGhost(null);
    setSel((total ? qtyRes!.q.rows : [row]).flatMap((r) => Object.entries(r.items).flatMap(([model, l]) => l.map((index) => ({ model, index })))));
    setFocus({ k: 'qty', row, by, total });
  };

  const onRoom = (room: Room) => { V()?.setGhost(null); setSel([]); setFocus({ k: 'room', room }); };
  const roomBox = useRef<{ min: V3; max: V3 } | null>(null);
  const shownRoom = focus?.k === 'room' ? focus.room : null;
  const roomPlace = shownRoom ? JSON.stringify(entryOf(shownRoom.model)?.transform) : '';
  useEffect(() => {
    let live = true;
    roomBox.current = null;
    V()?.setRoom([]);
    if (!shownRoom) return;
    api.roomMesh(shownRoom.model, shownRoom.index).then(({ pos }) => {
      const v = V(), e = entryOf(shownRoom.model);
      if (!live || !v || !e || !pos.length) return;
      const m = transformMatrix(e.transform);
      roomBox.current = v.setRoom(pos.map((p) => applyM(m, p)));
      v.fit(roomBox.current);
    }, (e) => { if (live) fail(e); });
    return () => { live = false; };
  }, [shownRoom && roomKey(shownRoom), roomPlace]);

  const onCanvasClick = (e: React.PointerEvent) => {
    const v = V();
    if (!v) return;
    const p = v.pick(e.clientX, e.clientY);
    if (tool === 'measure') {
      if (!p) { toast('info', t('noSurface')); return; }
      if (!pending) setPending(p.point);
      else { setMeasures((m) => [...m, { id: nextId.current++, a: pending, b: p.point }]); setPending(null); }
      return;
    }
    if (p) selectEl([{ model: p.model, index: p.index }], e.ctrlKey || e.metaKey);
    else if (!e.ctrlKey && !e.metaKey) { setSel([]); if (focus?.k === 'element' || focus?.k === 'node' || focus?.k === 'room') setFocus(null); }
  };
  const onCanvasMenu = (e: React.MouseEvent) => {
    e.preventDefault();
    const p = V()?.pick(e.clientX, e.clientY);
    let items = sel;
    if (p && !sel.some((s) => s.model === p.model && s.index === p.index)) { items = [{ model: p.model, index: p.index }]; setSel(items); setFocus({ k: 'element', s: items[0] }); }
    setMenu({ x: e.clientX, y: e.clientY, items });
  };

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && menu) { setMenu(null); return; }
      if (document.querySelector('dialog[open]')) return;
      const mod = e.ctrlKey || e.metaKey;
      if (mod && e.key.toLowerCase() === 'o') { e.preventDefault(); setDlg({ k: 'add' }); return; }
      if ((mod && e.key.toLowerCase() === 'f') || (e.key === '/' && !isEditable(document.activeElement))) { e.preventDefault(); searchRef.current?.focus(); searchRef.current?.select(); return; }
      if (e.key === 'F5') { e.preventDefault(); void reload(); void reloadIssues(); return; }
      if (isEditable(document.activeElement) || mod || e.altKey) return;
      const k = e.key.toLowerCase();
      if (e.key === 'Escape') { if (pending) setPending(null); else if (tool === 'measure') setTool('select'); else { setSel([]); if (cmpColored) stopCompare(); else { setTints([]); V()?.setGhost(null); } } return; }
      if (k === 'f') { e.preventDefault(); fitSel(); }
      else if (k === 'm') { e.preventDefault(); setTool((x) => (x === 'measure' ? 'select' : 'measure')); setPending(null); setTab('measure'); }
      else if (k === 'h' && e.shiftKey) { e.preventDefault(); showAll(); }
      else if (k === 'h') { e.preventDefault(); hide(); }
      else if (k === 'i') { e.preventDefault(); isolate(); }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  });
  useEffect(() => {
    if (!menu) return;
    const close = () => setMenu(null);
    window.addEventListener('click', close);
    window.addEventListener('blur', close);
    return () => { window.removeEventListener('click', close); window.removeEventListener('blur', close); };
  }, [menu]);

  const addSection = (axis: Section['axis']) => {
    const b = vstat.box ?? V()?.worldBox();
    if (!b) return;
    const k = axis === 'x' ? 0 : axis === 'y' ? 1 : 2;
    const value = axis === 'z' ? b.min[2] + (b.max[2] - b.min[2]) * 0.6 : (b.min[k] + b.max[k]) / 2;
    setSections((s) => [...s, { id: nextId.current++, axis, value, flip: false }]);
    setTab('sections');
  };

  const focusedClash = focus?.k === 'clash' ? rows.find((r) => r.id === focus.id) : undefined;
  const focusedIssue = focus?.k === 'issue' ? issues.find((i) => i.guid === focus.guid) : undefined;
  useEffect(() => { if (issueSel.length === 1) setFocus({ k: 'issue', guid: issueSel[0] }); }, [issueSel]);
  const totalElements = Object.values(summaries).reduce((a, s) => a + s.elements.length, 0);
  const far = farFromOrigin(vstat.box);

  const curTol = cmpTolerance(cmp);
  const curDiff = diff && diff.old === pair.old && diff.neu === pair.neu && curTol && diff.tol.length === curTol.length && diff.tol.number === curTol.number ? diff.diff : null;

  let inspector: React.ReactNode = <p className="ob-side-note ob-pad">{t('inspectorEmpty')}</p>;
  if (focus?.k === 'element') {
    inspector = detail && detail.model === focus.s.model && detail.index === focus.s.index
      ? <ElementInspector c={c} d={detail} entry={entryOf(detail.model)} onSelect={(s) => { setSel([s]); setFocus({ k: 'element', s }); }} />
      : <div className="ou-empty"><span className="ou-spinner" /></div>;
  } else if (focus?.k === 'model') {
    const m = entries.find((x) => x.entry.id === focus.id);
    if (m) inspector = (
      <ModelInspector c={c} entry={m.entry} state={m.state} s={summaries[m.entry.id]} models={entries} info={info}
        onUpdate={(p) => updateModel(m.entry.id, p)} onExport={() => setDlg({ k: 'copy', id: m.entry.id })} onRemove={() => removeModel(m.entry.id)}
        onFit={() => { const s = summaries[m.entry.id]; if (s) fitSel(s.elements.map((_, index) => ({ model: m.entry.id, index }))); }}
        onAlign={async (ref) => {
          try { const r = await api.alignGeoref(m.entry.id, ref); await reload(); toast('ok', t('aligned', { n: m.entry.name })); return r.notes; } catch (e) { fail(e); return []; }
        }} />
    );
  } else if (focus?.k === 'node' && summaries[focus.model]) {
    inspector = <NodeInspector c={c} s={summaries[focus.model]} node={focus.node} count={focus.count} />;
  } else if (focusedClash && test) {
    inspector = (
      <ClashInspector c={c} row={focusedClash} test={test} statuses={info?.statuses ?? ['new', 'active', 'reviewed', 'approved', 'resolved']} onStatus={(s) => void setClashStatus([focusedClash.id], s)}
        onIssue={() => void issueFromClash(focusedClash)} onZoom={() => zoomClash(focusedClash)}
        onIsolate={() => { V()?.isolate([{ model: focusedClash.a.model, index: focusedClash.a.index }, { model: focusedClash.b.model, index: focusedClash.b.index }]); zoomClash(focusedClash); }} onSelect={(s) => { setSel([s]); setFocus({ k: 'element', s }); }}
        onOpenIssue={(g) => { setTab('issues'); setIssueSel([g]); }} />
    );
  } else if (focusedIssue) {
    inspector = (
      <IssueInspector c={c} issue={focusedIssue} onEdit={() => setDlg({ k: 'issue', issue: focusedIssue })} onDelete={() => deleteIssue(focusedIssue)} onApply={applyViewpoint}
        onComment={async (text) => { try { await api.addComment(focusedIssue.guid, text); await reloadIssues(); } catch (e) { fail(e); } }} />
    );
  }

  if (focus?.k === 'change') {
    inspector = (
      <ChangeInspector c={c} row={focus.row} busy={issuing} oldName={focus.row.old ? entryOf(focus.row.old.model)?.name ?? '' : ''} newName={focus.row.neu ? entryOf(focus.row.neu.model)?.name ?? '' : ''}
        onZoom={() => onCompareRow(focus.row)} onIssue={() => void issueFromChange(focus.row)} onSelect={(s) => { setSel([s]); setFocus({ k: 'element', s }); }} />
    );
  } else if (focus?.k === 'qty') inspector = <QuantityInspector c={c} row={focus.row} by={focus.by} total={focus.total} />;
  else if (shownRoom) {
    inspector = (
      <RoomInspector c={c} room={shownRoom} modelName={entryOf(shownRoom.model)?.name ?? ''} onZoom={() => V()?.fit(roomBox.current)}
        onElements={() => setSel(shownRoom.elements.map((index) => ({ model: shownRoom.model, index })))} />
    );
  }

  const tabs: { k: Tab; label: string; n?: number }[] = [
    { k: 'clashes', label: t('clashes'), n: rows.length }, { k: 'issues', label: t('issues'), n: issues.length }, { k: 'quantities', label: t('quantities') }, { k: 'rooms', label: t('rooms') }, { k: 'compare', label: t('compare') },
    { k: 'measure', label: t('measurements'), n: measures.length }, { k: 'sections', label: t('sections'), n: sections.length },
  ];
  const models = entries.map((m) => m.entry);

  return (
    <div className="ou-app ob-app">
      <div className="ou-toolbar ob-toolbar" role="toolbar" aria-label="OpenBIM">
        <Brand />
        <span className="ou-sep" />
        <button className="ou-btn ou-primary" title={`${t('addModel')} (Ctrl+O)`} onClick={() => setDlg({ k: 'add' })} data-testid="add-model"><Icon name="plus" /><span>{t('addModel')}</span></button>
        <span className="ou-sep" />
        <div className="ob-seg" role="group" aria-label={t('tools')}>
          <button className="ou-btn" aria-pressed={tool === 'select'} onClick={() => { setTool('select'); setPending(null); }} title={`${t('selectTool')} (Esc)`}><Icon name="check" /><span>{t('selectTool')}</span></button>
          <button className="ou-btn" aria-pressed={tool === 'measure'} onClick={() => { setTool('measure'); setTab('measure'); }} title={`${t('measureTool')} (M)`} data-testid="tool-measure"><Icon name="plus" /><span>{t('measureTool')}</span></button>
        </div>
        <button className="ou-btn" disabled={!loaded} onClick={() => addSection('z')} title={t('addSectionZ')}><Icon name="box" /><span>{t('section')}</span></button>
        <span className="ou-sep" />
        <button className="ou-btn ob-tb-sec" disabled={!loaded} onClick={() => fitSel()} title={`${t('fit')} (F)`} aria-label={t('fit')}><Icon name="search" /><span>{t('fit')}</span></button>
        <button className="ou-btn ob-tb-sec" disabled={!sel.length} onClick={() => isolate()} title={`${t('isolate')} (I)`} aria-label={t('isolate')} data-testid="isolate"><Icon name="filter" /><span>{t('isolate')}</span></button>
        <button className="ou-btn ob-tb-sec" disabled={!sel.length} onClick={() => hide()} title={`${t('hide')} (H)`} aria-label={t('hide')} data-testid="hide"><Icon name="x" /><span>{t('hide')}</span></button>
        <button className="ou-btn ob-tb-sec" disabled={!vstat.hidden} onClick={showAll} title={`${t('showAll')} (Shift+H)`} aria-label={t('showAll')} data-testid="show-all"><Icon name="undo" /><span>{t('showAll')}</span></button>
        <button className="ou-btn ob-tb-sec" disabled={!tints.length && !V()?.ghosted()} onClick={() => { stopCompare(); }} title={t('resetColours')} aria-label={t('resetColours')}><Icon name="refresh" /><span>{t('resetColours')}</span></button>
        <select className="ou-select ob-colormode" aria-label={t('colourBy')} title={t('colourBy')} value={colorMode} onChange={(e) => setColorMode(e.target.value as typeof colorMode)}>
          <option value="category">{t('colour.category')}</option><option value="discipline">{t('colour.discipline')}</option><option value="model">{t('colour.model')}</option>
        </select>
        <span className="ou-grow" />
        <button className="ou-btn" onClick={() => setDlg({ k: 'report' })} disabled={!entries.length} data-testid="report"><Icon name="file" /><span>{t('report')}</span></button>
        <button className="ou-icon-btn" aria-label={t('settings')} title={t('settings')} onClick={() => setDlg({ k: 'settings' })} data-testid="settings"><Icon name="gear" /></button>
      </div>
      <div className="ou-workspace">
        <aside className="ou-panel ou-side ob-side" style={{ flex: `0 0 ${sideW}px` }} aria-label={t('modelTree')}>
          <div className="ou-panel-head ob-phead"><span>{t('models')}</span><span className="ob-tcount">{fmtCount(entries.length, locale)}</span></div>
          <div className="ou-search ob-tsearch">
            <Icon name="search" />
            <input ref={searchRef} className="ou-input" type="search" aria-label={t('searchElements')} placeholder={t('searchElements')} value={q} onChange={(e) => setQ(e.target.value)} onKeyDown={(e) => { if (e.key === 'Escape') setQ(''); }} />
            <kbd>Ctrl F</kbd>
          </div>
          <div className="ou-panel-body">
            <ModelTree c={c} models={entries} summaries={summaries} sel={sel} q={q} onSelect={selectEl} onModel={(id) => setFocus({ k: 'model', id })}
              onVisible={(id, v) => void updateModel(id, { visible: v })} onContext={(e, items, model) => setMenu({ x: e.clientX, y: e.clientY, items, model })} />
            {loadingIds.length > 0 && <div className="ob-loading"><span className="ou-spinner" />{t('loadingModels', { n: loadingIds.length })}</div>}
          </div>
        </aside>
        <div {...sideHandle} aria-label={t('resizeTree')} />
        <main className="ob-center">
          <div className="ob-viewport">
            <div ref={hostRef} className={`ob-canvas${tool === 'measure' ? ' ob-measuring' : ''}`} data-testid="canvas"
              onPointerDown={(e) => { down.current = { x: e.clientX, y: e.clientY }; }}
              onPointerUp={(e) => { const d = down.current; down.current = null; if (e.button === 0 && d && Math.hypot(e.clientX - d.x, e.clientY - d.y) < 4) onCanvasClick(e); }}
              onDoubleClick={(e) => { const p = V()?.pick(e.clientX, e.clientY); if (p && tool === 'select') fitSel([{ model: p.model, index: p.index }]); }}
              onContextMenu={onCanvasMenu} />
            <div ref={labelsRef} className="ob-labels" aria-hidden="true" />
            {!entries.length && (
              <div className="ou-empty ob-overlay-empty">
                <Icon name="box" /><b>{t('noModels')}</b><span>{t('noModelsHint')}</span>
                <button className="ou-btn ou-primary" onClick={() => setDlg({ k: 'add' })}><Icon name="plus" />{t('addModel')}</button>
              </div>
            )}
            {glError && <div className="ou-empty ob-overlay-empty" role="alert"><Icon name="alert" /><b>{t('noWebGl')}</b><span>{glError}</span></div>}
            {tool === 'measure' && <div className="ob-hint" role="status">{pending ? t('measureSecond') : t('measureFirst')}</div>}
            {cmpColored && diff && <Legend c={c} items={CHG_ORDER.map((k) => ({ k, n: tints.filter((x) => x.color === CHG[k]).length })).filter((x) => x.n > 0)} />}
            {far && <div className="ob-hint ob-hint-far" role="status">{t('farNote')}</div>}
            <Toasts items={toasts} dismiss={(id) => setToasts((l) => l.filter((x) => x.id !== id))} closeLabel={t('close')} />
          </div>
          <div {...(tall ? tallHandle : bottomHandle)} aria-label={t('resizeBottom')} />
          <section className="ob-bottom" style={{ height: tall ? tallH : bottomH }}>
            <div className="ou-tabs" role="tablist" aria-label={t('coordination')}>
              {tabs.map((x) => (
                <button key={x.k} role="tab" aria-selected={tab === x.k} data-tab={x.k} onClick={() => setTab(x.k)}>
                  {x.label}{x.n !== undefined && x.n > 0 && <span className="ob-tcount">{fmtCount(x.n, locale)}</span>}
                </button>
              ))}
            </div>
            {tab === 'clashes' && (
              <ClashPanel c={c} tests={tests} active={test} setActive={(id) => { setActiveTest(id); setClashSel([]); }} models={models} sel={clashSel} setSel={setClashSel}
                onRow={zoomClash} onNew={() => setDlg({ k: 'test', test: null })} onEdit={() => test && setDlg({ k: 'test', test })} onDelete={deleteTest} onRun={() => void runClash()} running={running}
                onStatus={(ids, s) => void setClashStatus(ids, s)} onContext={(e, r) => setMenu({ x: e.clientX, y: e.clientY, items: [], clash: r })} />
            )}
            {tab === 'issues' && (
              <IssuesPanel c={c} issues={issues} sel={issueSel} setSel={setIssueSel} canNew onNew={() => setDlg({ k: 'issue', issue: null })} onImport={() => setDlg({ k: 'bcfImport' })} onExport={() => setDlg({ k: 'bcfExport' })} />
            )}
            {tab === 'quantities' && (
              <QuantitiesPanel c={c} models={models} summaries={summaries} state={qty} setState={setQty} result={qtyRes} setResult={setQtyRes} sel={focus?.k === 'qty' ? focus.row : null} onRow={onQtyRow}
                onExport={() => setDlg({ k: 'qtyExport' })} />
            )}
            {tab === 'rooms' && (
              <RoomsPanel c={c} models={models} summaries={summaries} state={roomView} setState={setRoomView} sel={shownRoom ? roomKey(shownRoom) : ''} onRow={onRoom} onExport={(ids, only) => setDlg({ k: 'roomExport', models: ids, only })} />
            )}
            {tab === 'compare' && (
              <ComparePanel c={c} models={models} summaries={summaries} diff={curDiff} pair={pair} setPair={(p) => { if (cmpColored) stopCompare(); setPair(p); }} state={cmp} setState={setCmp} onRun={() => void runCompare()} running={comparing}
                sel={focus?.k === 'change' ? focus.row.key : ''} onRow={onCompareRow} colored={cmpColored} setColored={(v) => { if (v) setCmpColored(true); else stopCompare(); }} onExport={(guids) => setDlg({ k: 'cmpExport', guids })} />
            )}
            {tab === 'measure' && (
              <MeasurePanel c={c} measures={measures} measuring={tool === 'measure'} pending={!!pending} onToggle={() => { setTool((x) => (x === 'measure' ? 'select' : 'measure')); setPending(null); }}
                onRemove={(id) => setMeasures((m) => m.filter((x) => x.id !== id))} onClear={() => { setMeasures([]); setPending(null); }} />
            )}
            {tab === 'sections' && (
              <SectionPanel c={c} sections={sections} box={vstat.box} onAdd={addSection} onChange={(s) => setSections((l) => l.map((x) => (x.id === s.id ? s : x)))}
                onRemove={(id) => setSections((l) => l.filter((x) => x.id !== id))} onClear={() => setSections([])} />
            )}
          </section>
        </main>
        <div {...inspHandle} aria-label={t('resizeInspector')} />
        <aside className="ou-panel ob-inspector" style={{ flex: `0 0 ${inspW}px` }} aria-label={t('inspector')}>
          <div className="ou-panel-head ob-phead"><span>{focus?.k === 'model' ? t('modelProps') : focus?.k === 'clash' ? t('clashProps') : focus?.k === 'issue' ? t('issueProps') : focus?.k === 'change' ? t('changeProps') : focus?.k === 'qty' ? t('quantityProps') : focus?.k === 'room' ? t('sp.space') : t('inspector')}</span>{sel.length > 1 && <span className="ob-tcount">{t('selectedN', { n: sel.length })}</span>}</div>
          <div className="ou-panel-body ob-insp-scroll" key={focus ? `${focus.k}:${focus.k === 'element' ? `${focus.s.model}#${focus.s.index}` : focus.k === 'model' ? focus.id : focus.k === 'clash' ? focus.id : focus.k === 'issue' ? focus.guid : focus.k === 'change' ? focus.row.key : focus.k === 'qty' ? focus.row.key.join('|') : focus.k === 'room' ? roomKey(focus.room) : focus.node.key}` : ''}>{inspector}</div>
        </aside>
      </div>
      <footer className="ou-statusbar">
        <span className="ob-sb">{t('sbModels', { n: entries.length })}</span>
        <span className="ob-sb" data-testid="sb-elements">{t('sbElements', { n: fmtCount(totalElements, locale), v: fmtCount(vstat.visible, locale), h: fmtCount(vstat.hidden, locale) })}</span>
        <span className="ob-sb">{t('sbTriangles', { n: fmtCount(vstat.tris, locale) })}</span>
        <span className="ob-sb" title={t('renderTimeHelp')} data-testid="sb-render">{t('sbRender', { ms: fmtMs(vstat.ms, locale) })}</span>
        {sel.length > 0 && <span className="ob-sb" data-testid="sb-sel">{sel.length === 1 && summaries[sel[0].model] ? `${catLabel(summaries[sel[0].model].elements[sel[0].index][1])}: ${summaries[sel[0].model].elements[sel[0].index][2] || summaries[sel[0].model].elements[sel[0].index][0]}` : t('selectedN', { n: sel.length })}</span>}
        {sections.length > 0 && <span className="ob-sb">{t('planesN', { n: sections.length })}</span>}
        {(busy || running || comparing || loadingIds.length > 0) && <span className="ob-sb ob-busy"><span className="ou-spinner" />{busy ? t('progress', { s: t(`stage.${busy.stage}` as Key), p: Math.round(busy.fraction * 100) }) : t('working')}</span>}
        <span className="ou-grow" />
        <span className="ob-sb-path" title={info?.project_file ?? ''}>{project?.name ? `${project.name} · ` : ''}{info ? t('sbData', { p: info.data }) : ''}</span>
      </footer>
      {menu && (
        <div className="ou-menu ob-menu" role="menu" style={{ left: Math.min(menu.x, window.innerWidth - 250), top: Math.min(menu.y, window.innerHeight - 280) }} onClick={(e) => e.stopPropagation()}>
          {menu.clash ? (
            <>
              <button role="menuitem" onClick={() => { setMenu(null); zoomClash(menu.clash!); }}>{t('zoom')}</button>
              <button role="menuitem" onClick={() => { setMenu(null); const r = menu.clash!; V()?.isolate([{ model: r.a.model, index: r.a.index }, { model: r.b.model, index: r.b.index }]); zoomClash(r); }}>{t('isolatePair')}</button>
              <button role="menuitem" disabled={!!menu.clash.issue} onClick={() => { setMenu(null); void issueFromClash(menu.clash!); }}>{t('createIssue')}</button>
              <hr />
              {['new', 'active', 'reviewed', 'approved', 'resolved'].map((s) => (
                <button key={s} role="menuitem" onClick={() => { setMenu(null); void setClashStatus(clashSel.includes(menu.clash!.id) ? clashSel : [menu.clash!.id], s); }}>{t('setStatus', { s: t(`status.${s}` as Key) })}</button>
              ))}
            </>
          ) : (
            <>
              <button role="menuitem" disabled={!menu.items.length} onClick={() => { setMenu(null); fitSel(menu.items); }}>{t('fit')}<kbd>F</kbd></button>
              <button role="menuitem" disabled={!menu.items.length} onClick={() => { setMenu(null); setSel(menu.items); isolate(menu.items); }}>{t('isolate')}<kbd>I</kbd></button>
              <button role="menuitem" disabled={!menu.items.length} onClick={() => { setMenu(null); hide(menu.items); }}>{t('hide')}<kbd>H</kbd></button>
              <button role="menuitem" onClick={() => { setMenu(null); showAll(); }}>{t('showAll')}<kbd>Shift+H</kbd></button>
              {menu.items.length === 1 && <button role="menuitem" onClick={() => { setMenu(null); const g = guidOf(menu.items[0]); if (g) void navigator.clipboard?.writeText(g).then(() => toast('ok', t('guidCopied'), g), () => toast('info', g)); }}>{t('copyGuid')}</button>}
              {menu.model && <hr />}
              {menu.model && <button role="menuitem" onClick={() => { setMenu(null); setFocus({ k: 'model', id: menu.model! }); }}>{t('modelProps')}</button>}
              {menu.model && <button role="menuitem" onClick={() => { setMenu(null); removeModel(menu.model!); }}>{t('removeModel')}…</button>}
            </>
          )}
        </div>
      )}
      {dlg?.k === 'add' && <AddModelDialog c={c} info={info} onClose={() => setDlg(null)} onAdded={(e) => { setDlg(null); toast('ok', t('modelAdded', { n: e.name })); setFocus({ k: 'model', id: e.id }); void reload(); }} />}
      {dlg?.k === 'test' && <ClashTestDialog c={c} test={dlg.test} models={models} summaries={summaries} onClose={() => setDlg(null)} onSaved={(x) => { setDlg(null); setActiveTest(x.id); setTab('clashes'); void reload(); }} />}
      {dlg?.k === 'issue' && (
        <IssueDialog c={c} issue={dlg.issue} authorDefault={project?.author ?? ''} canCapture={loaded} capture={capture} onClose={() => setDlg(null)}
          onSaved={(i) => { setDlg(null); toast('ok', t('issueSaved'), i.title); setTab('issues'); setIssueSel([i.guid]); setFocus({ k: 'issue', guid: i.guid }); void reloadIssues(); }} />
      )}
      {dlg?.k === 'bcfExport' && <BcfExportDialog c={c} count={issues.length} selected={issueSel} onClose={() => setDlg(null)} onDone={(m) => { setDlg(null); toast('ok', t('bcfExport'), m); }} />}
      {dlg?.k === 'bcfImport' && <BcfImportDialog c={c} onClose={() => setDlg(null)} onDone={(m, w) => { setDlg(null); toast(w.length ? 'warn' : 'ok', m, w.slice(0, 3).join('; ')); void reloadIssues(); }} />}
      {dlg?.k === 'report' && <ReportDialog c={c} models={models} onClose={() => setDlg(null)} onDone={(m) => { setDlg(null); toast('ok', t('report'), m); }} />}
      {dlg?.k === 'copy' && entryOf(dlg.id) && <ExportCopyDialog c={c} model={entryOf(dlg.id)!} onClose={() => setDlg(null)} onDone={(m) => { setDlg(null); toast('ok', t('exportCopy'), m); }} />}
      {dlg?.k === 'qtyExport' && qtyRes && (
        <ExportTableDialog c={c} title={t('exportQuantities')} formats={['xlsx', 'csv']} note={t('exportQuantitiesHelp')} write={(p, f) => api.exportQuantities(qtyRes.models, qtyRes.by, p, f, lang)}
          onClose={() => setDlg(null)} onDone={(m) => { setDlg(null); toast('ok', t('exportQuantities'), m); }} />
      )}
      {dlg?.k === 'roomExport' && (
        <ExportTableDialog c={c} title={t('exportRooms')} formats={['xlsx', 'csv']} note={t('exportRoomsHelp')} write={(p, f) => api.exportRooms(dlg.models, dlg.only, p, f, lang)}
          onClose={() => setDlg(null)} onDone={(m) => { setDlg(null); toast('ok', t('exportRooms'), m); }} />
      )}
      {dlg?.k === 'cmpExport' && diff && (
        <ExportTableDialog c={c} title={t('exportCompare')} formats={['csv']} note={t('exportCompareHelp', { n: fmtCount(dlg.guids?.length ?? diff.diff.added.length + diff.diff.removed.length + diff.diff.changed.length, locale) })}
          write={(p) => api.exportCompare(diff.old, diff.neu, diff.tol, dlg.guids, p, lang)} onClose={() => setDlg(null)} onDone={(m) => { setDlg(null); toast('ok', t('exportCompare'), m); }} />
      )}
      {dlg?.k === 'settings' && <SettingsDialog c={c} info={info} theme={theme} setTheme={setTheme} setLang={setLang} project={project} onClose={() => setDlg(null)} onSaved={() => { setDlg(null); toast('ok', t('settingsSaved')); void reload(); }} />}
      <Confirm spec={confirm} cancelLabel={t('cancel')} onClose={() => setConfirm(null)} />
    </div>
  );
}

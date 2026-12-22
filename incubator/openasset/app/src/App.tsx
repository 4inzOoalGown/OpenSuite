import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  api, parseError, type Asset, type Detail, type DupGroup, type Folder, type Group, type GroupKind, type Info, type Issue, type Library, type LikeResult, type Moved, type SimilarResult,
  type Page, type ScanStatus, type Summary, type Verify,
} from './api';
import { AddFolderDialog, NameDialog, PreviewDialog, SettingsDialog } from './dialogs';
import { initialLang, translate, translateError, type Key, type Lang, type Tr } from './i18n';
import { MultiInspector, SingleInspector, Stars, type Actions } from './Inspector';
import { MovedView } from './Moved';
import { LevelSelect, LikeView, SimilarGroups, type CardProps } from './Similar';
import {
  buildQuery, COLORS, fmtBytes, fmtDate, fmtNumber, fmtTime, moveIndex, NO_FILTERS, progressPct, rangeSelect, sameView, summaryLine, toggle,
  type Filters, type Level, type Locale, type Sort, type SortKey, type View,
} from './model';
import { useThumbs, useVisible } from './thumbs';
import { Confirm, Icon, Toasts, useSplitter, type ConfirmSpec, type Toast } from './ui';

type Menu =
  | { k: 'asset'; x: number; y: number; ids: number[] }
  | { k: 'library'; x: number; y: number; lib: Library }
  | { k: 'group'; x: number; y: number; kind: GroupKind; g: Group }
  | null;
type Dlg =
  | { k: 'add' } | { k: 'settings' } | { k: 'preview'; a: Asset }
  | { k: 'name'; kind: GroupKind; ids?: number[]; id?: number; initial?: string }
  | null;

const PAGE = 500;
const GROUPS = 50;

function applyTheme(theme: string) {
  if (theme === 'system') document.documentElement.removeAttribute('data-theme');
  else document.documentElement.setAttribute('data-theme', theme);
}

function Brand() {
  return (
    <div className="oa-brand">
      <svg viewBox="0 0 18 18" aria-hidden="true"><rect x="1.5" y="1.5" width="15" height="15" rx="3" fill="var(--ou-accent)" /><rect x="4" y="4" width="4.4" height="4.4" rx=".6" fill="var(--ou-accent-text)" /><rect x="9.6" y="4" width="4.4" height="4.4" rx=".6" fill="none" stroke="var(--ou-accent-text)" strokeWidth="1" /><rect x="4" y="9.6" width="4.4" height="4.4" rx=".6" fill="none" stroke="var(--ou-accent-text)" strokeWidth="1" /><path d="M11.8 9.6 14 14H9.6z" fill="var(--ou-accent-text)" /></svg>
      OpenAsset
    </div>
  );
}

function KindIcon({ kind }: { kind: string }) {
  if (kind === 'audio') return <svg className="ou-icon" viewBox="0 0 16 16" aria-hidden="true"><path d="M2 6v4M5 4v8M8 2v12M11 5v6M14 7v2" /></svg>;
  if (kind === 'model') return <Icon name="box" />;
  return <svg className="ou-icon" viewBox="0 0 16 16" aria-hidden="true"><rect x="2" y="2.5" width="12" height="11" rx="1" /><path d="m2.5 12 4-4.5 3 3 2-2 2.5 3" /><circle cx="10.5" cy="5.5" r="1" /></svg>;
}

function Thumbnail({ a, thumbs, className }: { a: Asset; thumbs: ReturnType<typeof useThumbs>; className: string }) {
  const [visible, setVisible] = useState(false);
  const ref = useVisible<HTMLDivElement>(() => setVisible(true));
  useEffect(() => { if (visible) thumbs.want(a); }, [visible, a, thumbs]);
  const th = thumbs.get(a);
  return (
    <div ref={ref} className={`${className}${th?.error ? ' oa-thumb-err' : ''}`} title={th?.error ?? undefined} data-thumb={th ? (th.error ? 'error' : 'ok') : 'pending'}>
      {th?.data ? <img src={th.data} alt="" draggable={false} /> : <KindIcon kind={a.kind} />}
    </div>
  );
}

function TreeNode({ f, lib, depth, view, go, expanded, setExpanded, locale }: {
  f: Folder; lib: number; depth: number; view: View; go: (v: View) => void; expanded: Set<string>; setExpanded: (fn: (s: Set<string>) => Set<string>) => void; locale: Locale;
}) {
  const key = `${lib}:${f.path}`;
  const open = expanded.has(key);
  const cur = view.k === 'folder' && view.library === lib && view.path === f.path;
  return (
    <li role="treeitem" aria-expanded={f.children.length ? open : undefined} aria-selected={cur}>
      <div className="ou-row" style={{ paddingLeft: 6 + depth * 12 }} onClick={() => go({ k: 'folder', library: lib, path: f.path })}>
        {f.children.length ? (
          <button className="oa-twisty" aria-label={f.name} onClick={(e) => { e.stopPropagation(); setExpanded((s) => { const n = new Set(s); if (open) n.delete(key); else n.add(key); return n; }); }}>
            <Icon name="chev" className="ou-icon ou-twisty" />
          </button>
        ) : <span className="oa-twisty" />}
        <Icon name="folder" /><span className="ou-trunc">{f.name}</span><span className="ou-count">{fmtNumber(f.count, locale)}</span>
      </div>
      {f.children.length > 0 && open && (
        <ul role="group">{f.children.map((c) => <TreeNode key={c.path} f={c} lib={lib} depth={depth + 1} view={view} go={go} expanded={expanded} setExpanded={setExpanded} locale={locale} />)}</ul>
      )}
    </li>
  );
}

export function App() {
  const [lang, setLang] = useState<Lang>(initialLang);
  const [theme, setTheme] = useState(() => localStorage.getItem('openasset.theme') ?? 'system');
  const t = useCallback<Tr>((k, v) => translate(lang, k, v), [lang]);
  const locale: Locale = lang === 'de' ? 'de-CH' : 'en-GB';
  const tErr = useCallback((e: unknown) => translateError(lang, parseError(e), locale), [lang, locale]);

  const [info, setInfo] = useState<Info | null>(null);
  const [libs, setLibs] = useState<Library[] | null>(null);
  const [folders, setFolders] = useState<Record<number, Folder>>({});
  const [summary, setSummary] = useState<Summary | null>(null);
  const [tags, setTags] = useState<{ name: string; count: number }[]>([]);
  const [collections, setCollections] = useState<Group[]>([]);
  const [projects, setProjects] = useState<Group[]>([]);
  const [status, setStatus] = useState<ScanStatus | null>(null);
  const [view, setView] = useState<View>({ k: 'all' });
  const [q, setQ] = useState('');
  const [dq, setDq] = useState('');
  const [filters, setFilters] = useState<Filters>(NO_FILTERS);
  const [showFilters, setShowFilters] = useState(false);
  const [sort, setSort] = useState<Sort>({ key: 'name', desc: false });
  const [mode, setMode] = useState<'grid' | 'list'>(() => (localStorage.getItem('openasset.mode') === 'list' ? 'list' : 'grid'));
  const [limit, setLimit] = useState(PAGE);
  const [page, setPage] = useState<Page | null>(null);
  const [loading, setLoading] = useState(false);
  const [sel, setSel] = useState<number[]>([]);
  const [anchor, setAnchor] = useState<number | null>(null);
  const [detail, setDetail] = useState<Detail | null>(null);
  const [dups, setDups] = useState<DupGroup[]>([]);
  const [dupHash, setDupHash] = useState<string | null>(null);
  const [dupFiles, setDupFiles] = useState<Asset[]>([]);
  const [verify, setVerify] = useState<Verify | null>(null);
  const [issues, setIssues] = useState<Issue[]>([]);
  const [level, setLevel] = useState<Level>(() => { const l = localStorage.getItem('openasset.level'); return l === 'strict' || l === 'loose' ? l : 'normal'; });
  const [groupLimit, setGroupLimit] = useState(GROUPS);
  const [similar, setSimilar] = useState<SimilarResult | null>(null);
  const [like, setLike] = useState<LikeResult | null>(null);
  const [moved, setMoved] = useState<Moved | null>(null);
  const [searching, setSearching] = useState(false);
  const [expanded, setExpanded] = useState<Set<string>>(new Set());
  const [menu, setMenu] = useState<Menu>(null);
  const [dlg, setDlg] = useState<Dlg>(null);
  const [confirm, setConfirm] = useState<ConfirmSpec | null>(null);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [sideW, sideHandle] = useSplitter(250, 180, 420, 'before', 'openasset.side');
  const [inspW, inspHandle] = useSplitter(340, 260, 620, 'after', 'openasset.insp');
  const thumbs = useThumbs();
  const searchRef = useRef<HTMLInputElement>(null);
  const contentRef = useRef<HTMLDivElement>(null);
  const toastId = useRef(0);
  const reqId = useRef(0);
  const simId = useRef(0);

  useEffect(() => { localStorage.setItem('openasset.lang', lang); document.documentElement.lang = lang === 'de' ? 'de-CH' : 'en-GB'; }, [lang]);
  useEffect(() => { localStorage.setItem('openasset.theme', theme); applyTheme(theme); }, [theme]);
  useEffect(() => { localStorage.setItem('openasset.mode', mode); }, [mode]);
  useEffect(() => { localStorage.setItem('openasset.level', level); }, [level]);
  useEffect(() => { const h = setTimeout(() => setDq(q), 200); return () => clearTimeout(h); }, [q]);

  const toast = useCallback((kind: Toast['kind'], title: string, text?: string) => {
    const id = ++toastId.current;
    setToasts((l) => [...l.slice(-3), { id, kind, title, text }]);
    if (kind !== 'error') setTimeout(() => setToasts((l) => l.filter((x) => x.id !== id)), 5000);
  }, []);
  const fail = useCallback((e: unknown) => toast('error', t('failed'), tErr(e)), [t, tErr, toast]);

  const loadSide = useCallback(async () => {
    const [l, s, tg, c, p] = await Promise.all([api.libraries(), api.summary(), api.tags(), api.groups('collection'), api.groups('project')]);
    setLibs(l); setSummary(s); setTags(tg); setCollections(c); setProjects(p);
    const fs = await Promise.all(l.map((x) => api.folders(x.id).then((f) => [x.id, f] as const)));
    setFolders(Object.fromEntries(fs));
  }, []);

  const query = useMemo(() => buildQuery(view, dq, filters, sort, limit), [view, dq, filters, sort, limit]);
  const loadPage = useCallback(async () => {
    const id = ++reqId.current;
    setLoading(true);
    try {
      const p = await api.search(query);
      if (id === reqId.current) setPage(p);
    } catch (e) { if (id === reqId.current) fail(e); } finally { if (id === reqId.current) setLoading(false); }
  }, [query, fail]);

  const loadDetail = useCallback(async (id: number | null) => {
    if (id == null) { setDetail(null); return; }
    try { setDetail(await api.asset(id)); } catch { setDetail(null); }
  }, []);

  const loadDups = useCallback(async () => { try { setDups(await api.duplicates()); } catch (e) { fail(e); } }, [fail]);
  const loadIssues = useCallback(async () => { try { setIssues(await api.issues()); } catch (e) { fail(e); } }, [fail]);

  const likeId = view.k === 'like' ? view.id : null;
  const loadSimilar = useCallback(async () => {
    const id = ++simId.current;
    setSearching(true);
    try {
      if (likeId != null) { const r = await api.similarTo(likeId, level); if (id === simId.current) setLike(r); }
      else { const r = await api.similarGroups(level, groupLimit); if (id === simId.current) setSimilar(r); }
    } catch (e) { if (id === simId.current) fail(e); } finally { if (id === simId.current) setSearching(false); }
  }, [likeId, level, groupLimit, fail]);
  const loadMoved = useCallback(async () => { try { setMoved(await api.moved()); } catch (e) { fail(e); } }, [fail]);

  const refreshAll = useCallback(async () => {
    try { await loadSide(); } catch (e) { fail(e); }
    await loadPage();
    if (view.k === 'duplicates') await loadDups();
    if (view.k === 'problems') await loadIssues();
    if (view.k === 'moved') await loadMoved();
    if (view.k === 'similar' || view.k === 'like') await loadSimilar();
  }, [loadSide, loadPage, loadDups, loadIssues, loadMoved, loadSimilar, view.k, fail]);

  useEffect(() => {
    api.info().then(setInfo, fail);
    api.scanStatus().then(setStatus, () => {});
    loadSide().catch(fail);
  }, []);
  useEffect(() => { void loadPage(); }, [loadPage]);
  useEffect(() => { if (view.k === 'duplicates') void loadDups(); if (view.k === 'problems') void loadIssues(); if (view.k === 'moved') void loadMoved(); }, [view.k]);
  useEffect(() => { if (view.k === 'similar' || view.k === 'like') void loadSimilar(); }, [view.k, loadSimilar]);
  useEffect(() => { setLimit(PAGE); }, [view, dq, filters, sort]);

  const single = sel.length === 1 ? sel[0] : null;
  useEffect(() => { void loadDetail(single); }, [single, loadDetail]);

  const running = !!status?.progress.running;
  const wasRunning = useRef(false);
  const announce = useCallback((s: ScanStatus | null) => { if (s?.progress.moved) toast('ok', t('movedToast'), t('sbMoved', { n: fmtNumber(s.progress.moved, locale) })); }, [toast, t, locale]);
  useEffect(() => {
    if (!running) {
      if (wasRunning.current) {
        wasRunning.current = false;
        announce(status);
        void refreshAll();
        if (single != null) void loadDetail(single);
      }
      return;
    }
    wasRunning.current = true;
    let n = 0;
    const h = setInterval(() => {
      api.scanStatus().then(setStatus, () => {});
      if (++n % 5 === 0) { void loadPage(); api.summary().then(setSummary, () => {}); }
    }, 300);
    return () => clearInterval(h);
  }, [running]);

  const startScan = useCallback(async (lib?: number) => {
    try {
      const s = await api.scanStart(lib);
      setStatus(s);
      if (!s.progress.running) { announce(s); void refreshAll(); }
    } catch (e) { fail(e); }
  }, [fail, refreshAll, announce]);

  const items = useMemo(() => {
    if (view.k === 'duplicates') return dupHash ? dupFiles : (page?.items ?? []);
    if (view.k === 'similar') return similar?.groups.flatMap((g) => g.items) ?? [];
    if (view.k === 'like') return like ? [like.asset, ...like.items] : [];
    if (view.k === 'moved') return moved?.open.flatMap((o) => [o.missing, ...o.present]) ?? [];
    return page?.items ?? [];
  }, [page, view.k, dupHash, dupFiles, similar, like, moved]);
  const ids = useMemo(() => items.map((x) => x.id), [items]);
  const selItems = useMemo(() => items.filter((x) => sel.includes(x.id)), [items, sel]);

  const go = (v: View) => { if (v.k === 'like') setLike(null); if (v.k === 'similar') { setSimilar(null); setGroupLimit(GROUPS); } setView(v); setSel([]); setDupHash(null); setVerify(null); setMenu(null); };

  const openDupGroup = useCallback(async (hash: string) => {
    if (view.k !== 'duplicates') { setView({ k: 'duplicates' }); }
    setDupHash(hash); setVerify(null);
    try {
      const f = await api.duplicateGroup(hash);
      setDupFiles(f);
      setSel(f.length ? [f[0].id] : []);
    } catch (e) { fail(e); }
  }, [view.k, fail]);

  const afterEdit = useCallback(async (ids: number[]) => {
    await Promise.all([loadPage(), api.tags().then(setTags), api.groups('collection').then(setCollections), api.groups('project').then(setProjects), api.summary().then(setSummary)]);
    if (dupHash) setDupFiles(await api.duplicateGroup(dupHash));
    if (single != null && ids.includes(single)) await loadDetail(single);
  }, [loadPage, loadDetail, single, dupHash]);

  const actions: Actions = {
    tag: async (ids, add, remove = []) => { try { await api.setTags(ids, add, remove); await afterEdit(ids); } catch (e) { fail(e); } },
    rate: async (ids, r) => { try { await api.setRating(ids, r); await afterEdit(ids); } catch (e) { fail(e); } },
    texture: async (ids, v) => { try { await api.setTexture(ids, v); await afterEdit(ids); } catch (e) { fail(e); } },
    link: async (kind, gid, ids, add) => { try { await api.link(kind, gid, ids, add); await afterEdit(ids); } catch (e) { fail(e); } },
    newGroup: (kind, ids) => setDlg({ k: 'name', kind, ids }),
    licence: async (id, l, u, a) => {
      try { await api.setLicence(id, l, u, a); toast('ok', t('licenceSaved')); await afterEdit([id]); return true; } catch (e) { fail(e); return false; }
    },
    showDuplicates: (hash) => void openDupGroup(hash),
    select: (id) => {
      if (ids.includes(id)) setSel([id]);
      else { go({ k: 'all' }); setSel([id]); }
    },
    removeMissing: (rm) => setConfirm({
      title: t('removeMissingTitle', { n: rm.length }), body: t('removeMissingBody'), action: t('removeFromCatalogue'), danger: true,
      run: () => void api.removeMissing(rm).then((r) => { toast('ok', t('removedN', { n: r.removed })); setSel([]); void refreshAll(); }, fail),
    }),
    openPreview: (a) => setDlg({ k: 'preview', a }),
    findSimilar: (a) => { go({ k: 'like', id: a.id, name: a.name }); setSel([a.id]); },
    copyColor: (hex) => void navigator.clipboard?.writeText(hex).then(() => toast('ok', t('copied', { v: hex })), fail),
  };

  const sameFile = (missing: Asset, present: Asset) => setConfirm({
    title: t('sameTitle'), body: t('sameBody', { a: missing.path, b: present.path }), action: t('sameFile'),
    run: () => void api.sameFile(missing.id, present.id).then(() => { toast('ok', t('sameDone')); setSel([missing.id]); void loadDetail(missing.id); void refreshAll(); }, fail),
  });

  const removeLibrary = (l: Library) => setConfirm({
    title: t('removeLibraryTitle', { p: l.path }), body: t('removeLibraryBody'), action: t('removeFromCatalogue'), danger: true,
    run: () => void api.removeLibrary(l.id).then(() => { toast('ok', t('libraryRemoved')); go({ k: 'all' }); void refreshAll(); }, fail),
  });
  const deleteGroup = (kind: GroupKind, g: Group) => setConfirm({
    title: t(kind === 'collection' ? 'deleteCollectionTitle' : 'deleteProjectTitle', { n: g.name }), body: t('deleteGroupBody'), action: t('delete'), danger: true,
    run: () => void api.deleteGroup(kind, g.id).then(() => { if ((view.k === 'collection' || view.k === 'project') && view.id === g.id) go({ k: 'all' }); void refreshAll(); }, fail),
  });

  const clickItem = (e: React.MouseEvent, id: number) => {
    if (e.shiftKey) setSel(rangeSelect(ids, anchor, id));
    else if (e.ctrlKey || e.metaKey) { setSel((s) => toggle(s, id)); setAnchor(id); }
    else { setSel([id]); setAnchor(id); }
  };
  const ctxItem = (e: React.MouseEvent, id: number) => {
    e.preventDefault();
    const s = sel.includes(id) ? sel : [id];
    if (!sel.includes(id)) { setSel([id]); setAnchor(id); }
    setMenu({ k: 'asset', x: e.clientX, y: e.clientY, ids: s });
  };

  const cols = () => {
    const el = contentRef.current?.querySelector('.oa-grid');
    if (!el || mode !== 'grid') return 1;
    const first = el.firstElementChild as HTMLElement | null;
    return first ? Math.max(1, Math.floor(el.clientWidth / (first.offsetWidth + 8))) : 1;
  };
  const onContentKey = (e: React.KeyboardEvent) => {
    if ((e.target as HTMLElement).closest('input, textarea, select')) return;
    const cur = sel.length ? ids.indexOf(sel[sel.length - 1]) : -1;
    if (['ArrowRight', 'ArrowLeft', 'ArrowDown', 'ArrowUp', 'Home', 'End'].includes(e.key)) {
      e.preventDefault();
      const c = mode === 'grid' ? cols() : 1;
      const k = mode === 'list' && (e.key === 'ArrowRight' || e.key === 'ArrowLeft') ? '' : e.key;
      const i = moveIndex(cur, k, ids.length, c);
      if (i >= 0) {
        const id = ids[i];
        if (e.shiftKey) setSel(rangeSelect(ids, anchor, id)); else { setSel([id]); setAnchor(id); }
        contentRef.current?.querySelector(`[data-id="${id}"]`)?.scrollIntoView({ block: 'nearest' });
      }
    } else if (e.key === 'a' && (e.ctrlKey || e.metaKey)) { e.preventDefault(); setSel(ids); }
    else if (/^[0-5]$/.test(e.key) && sel.length && !e.ctrlKey && !e.altKey) { e.preventDefault(); void actions.rate(sel, Number(e.key)); }
    else if ((e.key === ' ' || e.key === 'Enter') && single != null) { e.preventDefault(); const a = items.find((x) => x.id === single); if (a) setDlg({ k: 'preview', a }); }
    else if (e.key === 'Escape') setSel([]);
    else if (e.key === 'Delete') { const m = selItems.filter((x) => x.status === 'missing').map((x) => x.id); if (m.length) actions.removeMissing(m); }
  };

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (document.querySelector('dialog[open]')) return;
      const ctrl = e.ctrlKey || e.metaKey;
      if (ctrl && e.key.toLowerCase() === 'f') { e.preventDefault(); searchRef.current?.focus(); searchRef.current?.select(); }
      else if (ctrl && e.key.toLowerCase() === 'o') { e.preventDefault(); setDlg({ k: 'add' }); }
      else if (e.key === 'F5') { e.preventDefault(); if (!running) void startScan(); }
      else if (ctrl && e.key === '1') { e.preventDefault(); setMode('grid'); }
      else if (ctrl && e.key === '2') { e.preventDefault(); setMode('list'); }
      else if (ctrl && e.key === ',') { e.preventDefault(); setDlg({ k: 'settings' }); }
      else if (e.key === 'Escape') setMenu(null);
    };
    const close = () => setMenu(null);
    window.addEventListener('keydown', onKey);
    window.addEventListener('click', close);
    return () => { window.removeEventListener('keydown', onKey); window.removeEventListener('click', close); };
  }, [running, startScan]);

  const viewTitle = (() => {
    switch (view.k) {
      case 'all': return t('view.all');
      case 'missing': return t('view.missing');
      case 'problems': return t('view.problems');
      case 'duplicates': return t('view.duplicates');
      case 'textures': return t('view.textures');
      case 'similar': return t('view.similar');
      case 'moved': return t('view.moved');
      case 'like': return t('likeN', { n: view.name });
      case 'kind': return t(`view.${view.kind}` as Key);
      case 'folder': { const l = libs?.find((x) => x.id === view.library); return view.path ? `${view.path}` : (l?.path ?? ''); }
      case 'collection': return t('collectionN', { n: collections.find((g) => g.id === view.id)?.name ?? '' });
      case 'project': return t('projectN', { n: projects.find((g) => g.id === view.id)?.name ?? '' });
      case 'tag': return t('tagN', { n: view.tag });
    }
  })();

  const setF = (k: keyof Filters) => (v: string | number) => setFilters((f) => ({ ...f, [k]: v }));
  const activeFilters = JSON.stringify(filters) !== JSON.stringify(NO_FILTERS);
  const sortTh = (k: SortKey, label: string, num?: boolean, cls?: string) => (
    <th className={[num ? 'ou-num' : '', cls ?? ''].join(' ').trim() || undefined} aria-sort={sort.key === k ? (sort.desc ? 'descending' : 'ascending') : 'none'}
      onClick={() => setSort((s) => ({ key: k, desc: s.key === k ? !s.desc : false }))}>{label}</th>
  );

  const grid = (
    <div className="oa-grid" role="listbox" aria-multiselectable="true" aria-label={viewTitle}>
      {items.map((a) => (
        <div key={a.id} data-id={a.id} role="option" aria-selected={sel.includes(a.id)} className={`oa-tile oa-st-${a.status}`} onClick={(e) => clickItem(e, a.id)}
          onDoubleClick={() => setDlg({ k: 'preview', a })} onContextMenu={(e) => ctxItem(e, a.id)} title={a.path}>
          <Thumbnail a={a} thumbs={thumbs} className="oa-tthumb" />
          <div className="oa-tname">{a.name}</div>
          <div className="oa-tmeta">
            <span>{a.format.toUpperCase()}</span><span>{summaryLine(a, locale)}</span>
            {a.status !== 'ok' && <span className={`oa-sdot oa-s-${a.status}`} title={t(`status.${a.status}` as Key)} />}
            {a.duplicates > 0 && <span className="oa-dupmark" title={t('duplicatesN', { n: a.duplicates })}>×{a.duplicates + 1}</span>}
            {a.rating > 0 && <span className="oa-rate">{'★'.repeat(a.rating)}</span>}
          </div>
        </div>
      ))}
    </div>
  );

  const list = (
    <table className="ou-table oa-list">
      <colgroup><col className="oa-c-th" /><col /><col className="oa-c-fmt" /><col className="oa-c-info" /><col className="oa-c-size" /><col className="oa-c-date" /><col className="oa-c-rate" /><col className="oa-c-tags" /><col className="oa-c-path" /></colgroup>
      <thead><tr>
        <th aria-label={t('col.preview')} />
        {sortTh('name', t('col.name'))}{sortTh('kind', t('col.type'))}{sortTh('dimensions', t('col.info'), true)}{sortTh('size', t('col.size'), true)}
        {sortTh('mtime', t('col.modified'))}{sortTh('rating', t('col.rating'))}<th>{t('col.tags')}</th>{sortTh('path', t('col.folder'))}
      </tr></thead>
      <tbody>
        {items.map((a) => (
          <tr key={a.id} data-id={a.id} aria-selected={sel.includes(a.id)} className={`oa-st-${a.status}`} onClick={(e) => clickItem(e, a.id)} onDoubleClick={() => setDlg({ k: 'preview', a })} onContextMenu={(e) => ctxItem(e, a.id)}>
            <td className="oa-lthumb-cell"><Thumbnail a={a} thumbs={thumbs} className="oa-lthumb" /></td>
            <td title={a.name}>
              {a.status !== 'ok' && <span className={`oa-sdot oa-s-${a.status}`} title={a.error ?? t(`status.${a.status}` as Key)} />}
              {a.name}
              {a.duplicates > 0 && <span className="oa-dupmark" title={t('duplicatesN', { n: a.duplicates })}>×{a.duplicates + 1}</span>}
            </td>
            <td>{a.format.toUpperCase()}{a.texture && <span className="oa-texmark" title={t('texture')}>T</span>}</td>
            <td className="ou-num">{summaryLine(a, locale) || '–'}</td>
            <td className="ou-num">{fmtBytes(a.size, locale)}</td>
            <td>{fmtDate(a.mtime, locale)}</td>
            <td className="oa-rate">{a.rating ? '★'.repeat(a.rating) : ''}</td>
            <td className="oa-tags-cell">{a.tags.map((x) => <span key={x} className="oa-tag">{x}</span>)}</td>
            <td className="ou-mono oa-path-cell" title={a.path}>{a.rel.includes('/') ? a.rel.slice(0, a.rel.lastIndexOf('/')) : '.'}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );

  const empty = (() => {
    if (libs && libs.length === 0) {
      return (
        <div className="ou-empty" data-testid="empty-libraries">
          <Icon name="folder" /><b>{t('empty.noLibraries')}</b><span>{t('empty.noLibrariesHint')}</span>
          <button className="ou-btn ou-primary" onClick={() => setDlg({ k: 'add' })}><Icon name="plus" />{t('addFolder')}</button>
        </div>
      );
    }
    if (running && !items.length) return <div className="ou-empty"><span className="ou-spinner" /><b>{t('indexing')}</b></div>;
    return <div className="ou-empty"><b>{dq || activeFilters ? t('empty.noMatch') : t(`empty.${view.k}` as Key)}</b></div>;
  })();

  const special = view.k === 'similar' || view.k === 'like' || view.k === 'moved';
  const thumbOf = (a: Asset, cls: string) => <Thumbnail a={a} thumbs={thumbs} className={cls} />;
  const cards: CardProps = { sel, t, locale, thumb: thumbOf, onClick: clickItem, onOpen: (a) => setDlg({ k: 'preview', a }), onMenu: ctxItem };
  const wait = <div className="ou-empty"><span className="ou-spinner" /><b>{t('comparing')}</b></div>;

  let main: React.ReactNode;
  if (view.k === 'similar') {
    main = similar ? <SimilarGroups {...cards} groups={similar.groups} total={similar.total} more={() => setGroupLimit((n) => n + GROUPS)} /> : wait;
  } else if (view.k === 'like') {
    main = like ? <LikeView {...cards} r={like} /> : wait;
  } else if (view.k === 'moved') {
    main = moved && <MovedView m={moved} sel={sel} busy={running} onSelect={(id) => { setSel([id]); setAnchor(id); }} onSame={sameFile} thumb={thumbOf} t={t} locale={locale} />;
  } else if (view.k === 'duplicates' && !dupHash) {
    main = dups.length ? (
      <table className="ou-table oa-dups" aria-label={t('view.duplicates')}>
        <thead><tr><th>{t('col.files')}</th><th className="ou-num">{t('col.copies')}</th><th className="ou-num">{t('col.size')}</th><th className="ou-num">{t('col.wasted')}</th><th>{t('col.hash')}</th></tr></thead>
        <tbody>{dups.map((g) => (
          <tr key={g.hash} data-hash={g.hash} onClick={() => void openDupGroup(g.hash)} tabIndex={0} onKeyDown={(e) => { if (e.key === 'Enter') void openDupGroup(g.hash); }}>
            <td title={g.names.join(', ')}>{[...new Set(g.names)].join(', ')}</td>
            <td className="ou-num">{g.count}</td><td className="ou-num">{fmtBytes(g.size, locale)}</td><td className="ou-num">{fmtBytes(g.wasted, locale)}</td>
            <td className="ou-mono">{g.hash.slice(0, 16)}…</td>
          </tr>
        ))}</tbody>
      </table>
    ) : <div className="ou-empty"><b>{t('empty.duplicates')}</b><span>{t('dupHelp')}</span></div>;
  } else if (view.k === 'problems') {
    main = (
      <>
        {items.length ? (mode === 'grid' ? grid : list) : null}
        <h4 className="oa-section-title">{t('scanIssues', { n: issues.length })}</h4>
        {issues.length ? (
          <table className="ou-table ou-dense oa-issues">
            <thead><tr><th>{t('col.problem')}</th><th>{t('col.file')}</th><th>{t('col.message')}</th></tr></thead>
            <tbody>{issues.map((i, n) => {
              const a = items.find((x) => x.path === i.path);
              return (
                <tr key={n} onClick={() => a && setSel([a.id])} aria-selected={!!a && sel.includes(a.id)}>
                  <td><span className={`ou-badge ${i.code === 'parse_error' ? 'ou-warn' : 'ou-error'}`}>{t(`issue.${i.code}` as Key)}</span></td>
                  <td className="ou-mono" title={i.path}>{i.path}</td><td title={i.message}>{i.message}</td>
                </tr>
              );
            })}</tbody>
          </table>
        ) : <p className="oa-help oa-pad">{t('noIssues')}</p>}
      </>
    );
  } else {
    main = items.length ? (mode === 'grid' ? grid : list) : empty;
  }

  const groupHead = view.k === 'duplicates' && dupHash ? (
    <div className="oa-duphead">
      <button className="ou-btn ou-ghost" onClick={() => { setDupHash(null); setSel([]); setVerify(null); }}><Icon name="undo" />{t('allGroups')}</button>
      <span className="ou-mono oa-trunc" title={dupHash}>{dupHash}</span>
      <button className="ou-btn" data-testid="verify" onClick={() => void api.verifyDuplicates(dupHash).then(setVerify, fail)}><Icon name="shield" />{t('verify')}</button>
      {verify && <span className={`ou-badge ${verify.verified ? 'ou-ok' : 'ou-error'}`} data-testid="verify-result">
        {verify.verified ? t('verifiedSame', { n: verify.files.length, d: fmtTime(verify.at, locale) }) : t('verifiedDiffer', { n: verify.files.filter((f) => !f.same).length })}
      </span>}
    </div>
  ) : null;

  const headCount = (() => {
    if (view.k === 'similar') return similar ? t('similarGroupsN', { n: fmtNumber(similar.total, locale) }) : '';
    if (view.k === 'like') return like ? t('similarN', { n: fmtNumber(like.total, locale) }) : '';
    if (view.k === 'moved') return moved ? t('movedOpenN', { n: fmtNumber(moved.total, locale) }) : '';
    if (view.k === 'duplicates' && !dupHash) return t('groupsN', { n: fmtNumber(dups.length, locale) });
    return page ? t('assetsN', { n: fmtNumber(view.k === 'duplicates' ? dupFiles.length : page.total, locale) }) : '';
  })();

  const p = status?.progress;
  const lastRun = status?.last[0];
  const sb = (() => {
    if (p?.running) {
      const pct = progressPct(p.files_done, p.files_total);
      return (
        <span className="oa-sb-item oa-sb-scan" data-testid="sb-scan">
          <span className="ou-spinner" />
          {p.state === 'listing' ? t('sbListing', { p: p.library }) : t('sbIndexing', { d: fmtNumber(p.files_done, locale), n: fmtNumber(p.files_total, locale) })}
          <span className="ou-progress oa-sb-progress" role="progressbar" aria-valuenow={pct} aria-valuemin={0} aria-valuemax={100}><span style={{ width: `${pct}%` }} /></span>
          {p.bytes_total > 0 && <span className="ou-muted">{fmtBytes(p.bytes_done, locale)} / {fmtBytes(p.bytes_total, locale)}</span>}
          <span className="ou-muted oa-sb-cur ou-mono" title={p.current}>{p.current}</span>
          <button className="ou-btn ou-ghost oa-small" onClick={() => void api.scanCancel().then(setStatus, fail)}>{t('cancelScan')}</button>
        </span>
      );
    }
    if (p && p.state && p.state !== '' && p.finished) {
      const txt = p.state === 'done' ? t('sbDone', { n: p.new, c: p.changed, m: p.missing, e: p.errors })
        : p.state === 'cancelled' ? t('sbCancelled') : t('sbFailed', { m: p.message ?? '' });
      const back = p.moved ? ` · ${t('sbMoved', { n: fmtNumber(p.moved, locale) })}` : '';
      return <span className={`oa-sb-item oa-sb-end${p.state === 'done' ? '' : ' oa-warn'}`} data-testid="sb-scan" title={txt + back}><span className="oa-sb-cut">{txt}{back}</span></span>;
    }
    if (lastRun) return <span className="oa-sb-item" data-testid="sb-scan">{t('sbLast', { d: fmtDate(lastRun.finished ?? lastRun.started, locale), s: t(`scanState.${lastRun.state}` as Key) })}</span>;
    return <span className="oa-sb-item" data-testid="sb-scan">{t('sbNever')}</span>;
  })();

  const nav: { v: View; icon: React.ReactNode; label: string; count?: number; warn?: boolean }[] = [
    { v: { k: 'all' }, icon: <Icon name="apps" />, label: t('view.all'), count: summary?.assets },
    { v: { k: 'kind', kind: 'image' }, icon: <KindIcon kind="image" />, label: t('view.image'), count: summary?.images },
    { v: { k: 'textures' }, icon: <svg className="ou-icon" viewBox="0 0 16 16" aria-hidden="true"><rect x="2" y="2" width="12" height="12" /><path d="M2 7h12M7 2v12" /></svg>, label: t('view.textures'), count: summary?.textures },
    { v: { k: 'kind', kind: 'audio' }, icon: <KindIcon kind="audio" />, label: t('view.audio'), count: summary?.audio },
    { v: { k: 'kind', kind: 'model' }, icon: <KindIcon kind="model" />, label: t('view.model'), count: summary?.models },
    { v: { k: 'duplicates' }, icon: <Icon name="copy" />, label: t('view.duplicates'), count: summary?.duplicate_groups },
    { v: { k: 'similar' }, icon: <svg className="ou-icon" viewBox="0 0 16 16" aria-hidden="true"><rect x="1.5" y="4" width="7" height="8" rx="1" /><rect x="10.5" y="5.5" width="4" height="5" rx=".8" /></svg>, label: t('view.similar') },
    { v: { k: 'missing' }, icon: <Icon name="alert" />, label: t('view.missing'), count: summary?.missing, warn: !!summary?.missing },
    { v: { k: 'moved' }, icon: <svg className="ou-icon" viewBox="0 0 16 16" aria-hidden="true"><path d="M2 8h11M9 4l4 4-4 4" /></svg>, label: t('view.moved'), count: summary?.moved, warn: !!summary?.moved },
    { v: { k: 'problems' }, icon: <Icon name="alert" />, label: t('view.problems'), count: summary?.issues, warn: !!summary?.issues },
  ];

  const allTags = tags.map((x) => x.name);
  const selThumb = single != null ? (() => { const a = items.find((x) => x.id === single); return a ? thumbs.get(a)?.data : undefined; })() : undefined;
  const menuAsset = menu?.k === 'asset' ? items.filter((x) => menu.ids.includes(x.id)) : [];

  return (
    <div className="ou-app oa-app">
      <div className="ou-toolbar oa-toolbar" role="toolbar" aria-label="OpenAsset">
        <Brand />
        <span className="ou-sep" />
        <div className="ou-search oa-search">
          <Icon name="search" />
          <input ref={searchRef} className="ou-input" type="search" aria-label={t('search')} placeholder={t('searchPlaceholder')} value={q} spellCheck={false}
            onChange={(e) => setQ(e.target.value)} onKeyDown={(e) => { if (e.key === 'Escape') setQ(''); if (e.key === 'Enter') { setDq(q); contentRef.current?.focus(); } }} />
          <kbd>Ctrl F</kbd>
        </div>
        <button className="ou-btn" aria-pressed={showFilters} aria-label={t('filters')} title={t('filters')} onClick={() => setShowFilters((x) => !x)}>
          <Icon name="filter" /><span>{t('filters')}</span>{activeFilters && <span className="ou-dot ou-warn" />}
        </button>
        <span className="ou-sep" />
        <button className="ou-btn" title={`${t('addFolder')} (Ctrl+O)`} aria-label={t('addFolder')} onClick={() => setDlg({ k: 'add' })}><Icon name="plus" /><span>{t('addFolder')}</span></button>
        <button className="ou-btn" title={`${t('rescan')} (F5)`} aria-label={t('rescan')} disabled={running || !libs?.length} onClick={() => void startScan()}><Icon name="refresh" /><span>{t('rescan')}</span></button>
        {running && <button className="ou-btn" aria-label={t('cancelScan')} onClick={() => void api.scanCancel().then(setStatus, fail)}><Icon name="stop" /><span>{t('cancelScan')}</span></button>}
        <span className="ou-grow" />
        <div className="oa-seg" role="group" aria-label={t('viewMode')}>
          <button className="ou-icon-btn" aria-pressed={mode === 'grid'} aria-label={t('grid')} title={`${t('grid')} (Ctrl+1)`} onClick={() => setMode('grid')}><Icon name="apps" /></button>
          <button className="ou-icon-btn" aria-pressed={mode === 'list'} aria-label={t('list')} title={`${t('list')} (Ctrl+2)`} onClick={() => setMode('list')}>
            <svg className="ou-icon" viewBox="0 0 16 16" aria-hidden="true"><path d="M2 4h12M2 8h12M2 12h12" /></svg>
          </button>
        </div>
        <button className="ou-icon-btn" aria-label={t('settings')} title={`${t('settings')} (Ctrl+,)`} onClick={() => setDlg({ k: 'settings' })}><Icon name="gear" /></button>
      </div>
      <div className="ou-workspace">
        <aside className="ou-panel ou-side" style={{ flex: `0 0 ${sideW}px` }}>
          <div className="ou-panel-body">
            <nav className="ou-nav" aria-label={t('navigation')}>
              <h4>{t('nav.catalogue')}</h4>
              {nav.map((n) => (
                <button key={JSON.stringify(n.v)} aria-current={sameView(view, n.v) ? 'page' : undefined} onClick={() => go(n.v)} className={n.warn ? 'oa-nav-warn' : undefined}>
                  {n.icon}<span className="ou-trunc">{n.label}</span>{n.count != null && <span className="ou-count">{fmtNumber(n.count, locale)}</span>}
                </button>
              ))}
              <h4 className="oa-navhead">{t('nav.folders')}<button className="ou-icon-btn" aria-label={t('addFolder')} title={t('addFolder')} onClick={() => setDlg({ k: 'add' })}><Icon name="plus" /></button></h4>
              {libs?.length === 0 && <p className="oa-help oa-pad">{t('noFoldersYet')}</p>}
              <ul className="ou-tree oa-tree" role="tree" aria-label={t('nav.folders')}>
                {(libs ?? []).map((l) => {
                  const key = `${l.id}:`;
                  const open = !expanded.has(`closed:${l.id}`);
                  const cur = view.k === 'folder' && view.library === l.id && view.path === '';
                  const f = folders[l.id];
                  return (
                    <li key={l.id} role="treeitem" aria-expanded={open} aria-selected={cur} data-library={l.path}>
                      <div className="ou-row oa-libnode" onClick={() => go({ k: 'folder', library: l.id, path: '' })} onContextMenu={(e) => { e.preventDefault(); setMenu({ k: 'library', x: e.clientX, y: e.clientY, lib: l }); }} title={l.path}>
                        <button className="oa-twisty" aria-label={l.path} onClick={(e) => { e.stopPropagation(); setExpanded((s) => { const n = new Set(s); if (open) n.add(`closed:${l.id}`); else n.delete(`closed:${l.id}`); return n; }); }}>
                          <Icon name="chev" className="ou-icon ou-twisty" />
                        </button>
                        <svg className="ou-icon" viewBox="0 0 16 16" aria-hidden="true"><rect x="1.5" y="3" width="13" height="10" rx="1" /><path d="M1.5 6h13" /></svg>
                        <span className="ou-trunc">{l.path.split(/[\\/]/).filter(Boolean).pop() ?? l.path}</span>
                        {!l.available && <span className="ou-badge ou-warn" title={t('libUnavailable')}>!</span>}
                        <span className="ou-count">{fmtNumber(l.assets, locale)}</span>
                      </div>
                      {open && f && f.children.length > 0 && (
                        <ul role="group">{f.children.map((c) => <TreeNode key={key + c.path} f={c} lib={l.id} depth={1} view={view} go={go} expanded={expanded} setExpanded={setExpanded} locale={locale} />)}</ul>
                      )}
                    </li>
                  );
                })}
              </ul>
              {(['collection', 'project'] as GroupKind[]).map((kind) => {
                const list = kind === 'collection' ? collections : projects;
                return (
                  <div key={kind}>
                    <h4 className="oa-navhead">{t(kind === 'collection' ? 'collections' : 'projects')}
                      <button className="ou-icon-btn" aria-label={t(kind === 'collection' ? 'newCollection' : 'newProject')} title={t(kind === 'collection' ? 'newCollection' : 'newProject')} onClick={() => setDlg({ k: 'name', kind, ids: sel })}><Icon name="plus" /></button>
                    </h4>
                    {list.map((g) => (
                      <button key={g.id} className="oa-groupnav" data-group={g.name} aria-current={(view.k === kind && view.id === g.id) ? 'page' : undefined} onClick={() => go({ k: kind, id: g.id })}
                        onContextMenu={(e) => { e.preventDefault(); setMenu({ k: 'group', x: e.clientX, y: e.clientY, kind, g }); }}>
                        {kind === 'collection' ? <Icon name="star" /> : <Icon name="file" />}<span className="ou-trunc">{g.name}</span><span className="ou-count">{fmtNumber(g.count, locale)}</span>
                      </button>
                    ))}
                    {!list.length && <p className="oa-help oa-pad">{t(kind === 'collection' ? 'noCollections' : 'noProjects')}</p>}
                  </div>
                );
              })}
              {tags.length > 0 && <h4>{t('tags')}</h4>}
              {tags.map((x) => (
                <button key={x.name} className="oa-tagnav" aria-current={view.k === 'tag' && view.tag === x.name ? 'page' : undefined} onClick={() => go({ k: 'tag', tag: x.name })}>
                  <span className="oa-hash">#</span><span className="ou-trunc">{x.name}</span><span className="ou-count">{fmtNumber(x.count, locale)}</span>
                </button>
              ))}
            </nav>
          </div>
        </aside>
        <div {...sideHandle} aria-label={t('resizeNav')} />
        <main className="ou-panel oa-main">
          <div className={special ? 'oa-head oa-head-wrap' : 'oa-head'}>
            <div className="oa-head-text">
              <b title={viewTitle}>{viewTitle}</b>
              <span data-testid="count">{headCount}{(special ? searching : loading) && <span className="ou-spinner oa-inline-spin" />}</span>
            </div>
            {view.k === 'like' && <button className="ou-btn" onClick={() => go({ k: 'similar' })}><Icon name="undo" />{t('allSimilar')}</button>}
            {(view.k === 'similar' || view.k === 'like') && <LevelSelect value={level} onSet={setLevel} t={t} />}
            {view.k !== 'duplicates' && !special && mode === 'grid' && (
              <select className="ou-select" aria-label={t('sortBy')} value={`${sort.key}:${sort.desc ? 'd' : 'a'}`} onChange={(e) => { const [k, d] = e.target.value.split(':'); setSort({ key: k as SortKey, desc: d === 'd' }); }}>
                {(['name', 'mtime', 'size', 'rating', 'kind', 'dimensions', 'path'] as SortKey[]).flatMap((k) => [
                  <option key={`${k}a`} value={`${k}:a`}>{t(`sort.${k}` as Key)} ↑</option>, <option key={`${k}d`} value={`${k}:d`}>{t(`sort.${k}` as Key)} ↓</option>,
                ])}
              </select>
            )}
            {view.k === 'missing' && (page?.total ?? 0) > 0 && <button className="ou-btn ou-danger" onClick={() => actions.removeMissing(items.map((x) => x.id))}><Icon name="trash" />{t('removeAllMissing')}</button>}
            {(view.k === 'collection' || view.k === 'project') && (() => {
              const g = (view.k === 'collection' ? collections : projects).find((x) => x.id === view.id);
              return g ? <button className="ou-btn" onClick={() => setDlg({ k: 'name', kind: view.k as GroupKind, id: g.id, initial: g.name })}><Icon name="pencil" />{t('rename')}</button> : null;
            })()}
          </div>
          {showFilters && (
            <div className="oa-filters" role="group" aria-label={t('filters')}>
              <label>{t('f.format')}
                <select className="ou-select" value={filters.format} onChange={(e) => setF('format')(e.target.value)} aria-label={t('f.format')}>
                  <option value="">{t('f.any')}</option>
                  {['png', 'jpeg', 'webp', 'tiff', 'wav', 'mp3', 'flac', 'obj', 'stl', 'gltf', 'glb'].map((f) => <option key={f} value={f}>{f.toUpperCase()}</option>)}
                </select>
              </label>
              <label>{t('f.minW')}<input className="ou-input oa-num" inputMode="numeric" aria-label={t('f.minW')} value={filters.minW} onChange={(e) => setF('minW')(e.target.value)} placeholder="px" /></label>
              <label>{t('f.minH')}<input className="ou-input oa-num" inputMode="numeric" aria-label={t('f.minH')} value={filters.minH} onChange={(e) => setF('minH')(e.target.value)} placeholder="px" /></label>
              <label>{t('f.minSize')}<input className="ou-input oa-num" aria-label={t('f.minSize')} value={filters.minSize} onChange={(e) => setF('minSize')(e.target.value)} placeholder="100 KB" /></label>
              <label>{t('f.maxSize')}<input className="ou-input oa-num" aria-label={t('f.maxSize')} value={filters.maxSize} onChange={(e) => setF('maxSize')(e.target.value)} placeholder="20 MB" /></label>
              <label>{t('f.color')}
                <select className="ou-select" value={filters.color} onChange={(e) => setF('color')(e.target.value)} aria-label={t('f.color')}>
                  <option value="">{t('f.any')}</option>
                  {COLORS.map((c) => <option key={c} value={c}>{t(`color.${c}` as Key)}</option>)}
                </select>
                {filters.color && <span className={`oa-colordot oa-color-${filters.color}`} />}
              </label>
              <label>{t('f.rating')}<Stars value={filters.rating} onSet={(r) => setF('rating')(r)} t={t} label={t('f.rating')} /></label>
              <button className="ou-btn ou-ghost" disabled={!activeFilters} onClick={() => setFilters(NO_FILTERS)}>{t('f.reset')}</button>
            </div>
          )}
          {groupHead}
          <div className="ou-panel-body oa-content" ref={contentRef} tabIndex={0} onKeyDown={onContentKey} aria-label={viewTitle} data-mode={mode}>
            {main}
            {page && page.total > items.length && view.k !== 'duplicates' && !special && (
              <div className="oa-more"><button className="ou-btn" onClick={() => setLimit((l) => l + PAGE)}>{t('showMore', { n: fmtNumber(items.length, locale), m: fmtNumber(page.total, locale) })}</button></div>
            )}
          </div>
          <Toasts items={toasts} dismiss={(id) => setToasts((l) => l.filter((x) => x.id !== id))} closeLabel={t('close')} />
        </main>
        <div {...inspHandle} aria-label={t('resizeInspector')} />
        <aside className="ou-panel oa-inspector" style={{ flex: `0 0 ${inspW}px` }} aria-label={t('inspector')}>
          <div className="ou-panel-head">{t('inspector')}</div>
          <div className="ou-panel-body">
            {sel.length > 1 ? <MultiInspector items={selItems} t={t} locale={locale} a={actions} allTags={allTags} collections={collections} projects={projects} />
              : detail && single === detail.asset.id ? <SingleInspector d={detail} thumb={selThumb} t={t} tErr={tErr} locale={locale} a={actions} allTags={allTags} collections={collections} projects={projects} />
                : <div className="ou-empty"><span>{t('selectAsset')}</span></div>}
          </div>
        </aside>
      </div>
      <footer className="ou-statusbar">
        {sb}
        {summary && <span className="oa-sb-item" data-testid="sb-count">{t('sbAssets', { n: fmtNumber(summary.assets, locale), s: fmtBytes(summary.bytes, locale) })}</span>}
        {!!summary?.missing && <span className="oa-sb-item oa-warn">{t('sbMissing', { n: summary.missing })}</span>}
        {!!summary?.issues && <span className="oa-sb-item oa-warn">{t('sbIssues', { n: summary.issues })}</span>}
        <span className="ou-grow" />
        {sel.length > 1 && <span className="oa-sb-item">{t('selectedN', { n: fmtNumber(sel.length, locale) })}</span>}
        <span className="oa-sb-path" title={info?.db ?? ''}>{info ? t('sbData', { p: info.data }) : ''}</span>
      </footer>
      {menu?.k === 'asset' && (
        <div className="ou-menu oa-menu" role="menu" style={{ left: Math.min(menu.x, window.innerWidth - 260), top: Math.min(menu.y, window.innerHeight - 380) }} onClick={(e) => e.stopPropagation()}>
          {menu.ids.length === 1 && <button role="menuitem" onClick={() => { setMenu(null); if (menuAsset[0]) setDlg({ k: 'preview', a: menuAsset[0] }); }}>{t('openPreview')}<kbd>Space</kbd></button>}
          {menu.ids.length === 1 && <button role="menuitem" onClick={() => { setMenu(null); void navigator.clipboard?.writeText(menuAsset[0]?.path ?? ''); }}>{t('copyPath')}</button>}
          {menuAsset.length === 1 && menuAsset[0].kind === 'image' && menuAsset[0].status === 'ok' && <button role="menuitem" onClick={() => { setMenu(null); actions.findSimilar(menuAsset[0]); }}>{t('findSimilar')}</button>}
          <div className="oa-menu-rate"><span>{t('rating')}</span><Stars value={0} onSet={(r) => { setMenu(null); void actions.rate(menu.ids, r); }} t={t} label={t('rating')} /></div>
          <hr />
          {collections.slice(0, 8).map((g) => <button key={`c${g.id}`} role="menuitem" onClick={() => { setMenu(null); void actions.link('collection', g.id, menu.ids, true); }}>{t('addToN', { n: g.name })}</button>)}
          <button role="menuitem" onClick={() => { setMenu(null); setDlg({ k: 'name', kind: 'collection', ids: menu.ids }); }}>{t('newCollection')}…</button>
          {projects.slice(0, 8).map((g) => <button key={`p${g.id}`} role="menuitem" onClick={() => { setMenu(null); void actions.link('project', g.id, menu.ids, true); }}>{t('linkToN', { n: g.name })}</button>)}
          <button role="menuitem" onClick={() => { setMenu(null); setDlg({ k: 'name', kind: 'project', ids: menu.ids }); }}>{t('newProject')}…</button>
          {menuAsset.some((x) => x.kind === 'image') && <>
            <hr />
            <button role="menuitem" onClick={() => { setMenu(null); void actions.texture(menu.ids, true); }}>{t('texYes')}</button>
            <button role="menuitem" onClick={() => { setMenu(null); void actions.texture(menu.ids, false); }}>{t('texNo')}</button>
          </>}
          {menuAsset.length === 1 && menuAsset[0].duplicates > 0 && <><hr /><button role="menuitem" onClick={() => { setMenu(null); if (menuAsset[0].hash) void openDupGroup(menuAsset[0].hash); }}>{t('showGroup')}</button></>}
          {menuAsset.some((x) => x.status === 'missing') && <><hr /><button role="menuitem" onClick={() => { setMenu(null); actions.removeMissing(menuAsset.filter((x) => x.status === 'missing').map((x) => x.id)); }}>{t('removeFromCatalogue')}…<kbd>Del</kbd></button></>}
        </div>
      )}
      {menu?.k === 'library' && (
        <div className="ou-menu oa-menu" role="menu" style={{ left: Math.min(menu.x, window.innerWidth - 260), top: Math.min(menu.y, window.innerHeight - 120) }} onClick={(e) => e.stopPropagation()}>
          <button role="menuitem" disabled={running} onClick={() => { setMenu(null); void startScan(menu.lib.id); }}>{t('rescanFolder')}</button>
          <button role="menuitem" onClick={() => { setMenu(null); void navigator.clipboard?.writeText(menu.lib.path); }}>{t('copyPath')}</button>
          <hr />
          <button role="menuitem" disabled={running} onClick={() => { setMenu(null); removeLibrary(menu.lib); }}>{t('removeLibrary')}…</button>
        </div>
      )}
      {menu?.k === 'group' && (
        <div className="ou-menu oa-menu" role="menu" style={{ left: Math.min(menu.x, window.innerWidth - 260), top: Math.min(menu.y, window.innerHeight - 120) }} onClick={(e) => e.stopPropagation()}>
          <button role="menuitem" onClick={() => { setMenu(null); setDlg({ k: 'name', kind: menu.kind, id: menu.g.id, initial: menu.g.name }); }}>{t('rename')}…</button>
          <button role="menuitem" onClick={() => { setMenu(null); deleteGroup(menu.kind, menu.g); }}>{t('delete')}…</button>
        </div>
      )}
      {dlg?.k === 'add' && <AddFolderDialog t={t} tErr={tErr} onClose={() => setDlg(null)} onAdded={(id, path, index) => {
        setDlg(null); toast('ok', t('libraryAdded'), path); go({ k: 'folder', library: id, path: '' });
        void loadSide().then(() => { if (index) void startScan(id); });
      }} />}
      {dlg?.k === 'settings' && <SettingsDialog t={t} tErr={tErr} lang={lang} setLang={setLang} theme={theme} setTheme={setTheme} info={info} locale={locale}
        onClose={() => setDlg(null)} onSaved={() => { setDlg(null); toast('ok', t('settingsSaved')); void refreshAll(); }} />}
      {dlg?.k === 'name' && <NameDialog t={t} tErr={tErr} kind={dlg.kind} ids={dlg.ids} id={dlg.id} initial={dlg.initial} onClose={() => setDlg(null)}
        onDone={(name) => { setDlg(null); toast('ok', t(dlg.id != null ? 'renamed' : 'groupCreated', { n: name })); void afterEdit(dlg.ids ?? []); }} />}
      {dlg?.k === 'preview' && <PreviewDialog asset={dlg.a} t={t} tErr={tErr} locale={locale} thumb={thumbs.get(dlg.a)?.data} onClose={() => setDlg(null)} />}
      <Confirm spec={confirm} cancelLabel={t('cancel')} onClose={() => setConfirm(null)} />
    </div>
  );
}

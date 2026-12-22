import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { api, onProgress, parseError, type Detail, type Edit, type ExportReport, type ImportReport, type Info, type Library, type Photo, type Preset, type ProgressEvent, type XmpRead } from './api';
import { Develop } from './develop';
import { ExportDialog, ExportResult, FailedList, GroupsDialog, ImportDialog, ImportResult, NameDialog, PathDialog, SettingsDialog } from './dialogs';
import { initialLang, translate, translateError, type Key, type Lang, type Tr } from './i18n';
import { Filmstrip, Grid, Inspector, ListTable, Nav, loadThumbs, type ThumbMap } from './library';
import { LABELS, fmtCount, isEditable, slidesFor, viewFilter, type Locale, type View } from './model';
import { Modal, type Notify, type UI } from './shared';
import { Slideshow } from './slideshow';
import { Confirm, Icon, Toasts, useSplitter, type ConfirmSpec, type Toast } from './ui';

type Module = 'library' | 'develop';
type Dlg =
  | { k: 'import' } | { k: 'export'; ids: number[] } | { k: 'settings' } | { k: 'newCollection'; ids: number[] } | { k: 'renameCollection'; id: number; name: string }
  | { k: 'savePreset'; edit: Edit } | { k: 'copy'; edit: Edit; groups: string[] } | { k: 'importPreset' } | { k: 'exportPreset'; p: Preset }
  | null;
type Ctx = { x: number; y: number; kind: 'photo' | 'folder' | 'collection'; id: number } | null;

function ReportDialog({ ui, id, title, onClose, children }: { ui: UI; id: string; title: string; onClose: () => void; children: React.ReactNode }) {
  return <Modal id={id} title={title} onClose={onClose} footer={<button type="button" className="ou-btn ou-primary" onClick={onClose} autoFocus>{ui.t('close')}</button>}>{children}</Modal>;
}

function applyTheme(theme: string) {
  if (theme === 'system') document.documentElement.removeAttribute('data-theme');
  else document.documentElement.setAttribute('data-theme', theme);
}

function Brand() {
  return (
    <div className="op-brand">
      <svg viewBox="0 0 18 18" aria-hidden="true"><rect x="1.5" y="1.5" width="15" height="15" rx="3" fill="var(--ou-accent)" /><circle cx="9" cy="9.5" r="3.6" fill="none" stroke="var(--ou-accent-text)" strokeWidth="1.3" /><path d="M5 5.2h2l1-1.4h2l1 1.4h2" fill="none" stroke="var(--ou-accent-text)" strokeWidth="1.2" strokeLinejoin="round" /></svg>
      OpenPhoto
    </div>
  );
}

export function App() {
  const [lang, setLang] = useState<Lang>(initialLang);
  const [theme, setTheme] = useState(() => localStorage.getItem('openphoto.theme') ?? 'dark');
  const t = useCallback<Tr>((k, v) => translate(lang, k, v), [lang]);
  const locale: Locale = lang === 'de' ? 'de-CH' : 'en-GB';
  const tErr = useCallback((e: unknown) => translateError(lang, parseError(e), locale), [lang, locale]);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const toast = useCallback<Notify>((kind, title, text) => {
    const id = Date.now() + Math.random();
    setToasts((l) => [...l.slice(-2), { id, kind, title, text }]);
    setTimeout(() => setToasts((l) => l.filter((y) => y.id !== id)), kind === 'error' ? 9000 : 5000);
  }, []);
  const fail = useCallback((e: unknown) => toast('error', t('failed'), tErr(e)), [t, tErr, toast]);
  const ui: UI = useMemo(() => ({ t, locale, toast, fail, tErr }), [t, locale, toast, fail, tErr]);

  const [module, setModule] = useState<Module>('library');
  const [info, setInfo] = useState<Info | null>(null);
  const [lib, setLib] = useState<Library | null>(null);
  const [presets, setPresets] = useState<Preset[]>([]);
  const [photos, setPhotos] = useState<Photo[]>([]);
  const [loaded, setLoaded] = useState(false);
  const [view, setView] = useState<View>('all');
  const [q, setQ] = useState('');
  const [minRating, setMinRating] = useState(0);
  const [labelF, setLabelF] = useState('');
  const [sort, setSort] = useState(() => localStorage.getItem('openphoto.sort') ?? 'captured');
  const [layout, setLayout] = useState<'grid' | 'list'>(() => (localStorage.getItem('openphoto.layout') as 'grid' | 'list') ?? 'grid');
  const [size, setSize] = useState(() => Number(localStorage.getItem('openphoto.cell') ?? 168));
  const [sel, setSel] = useState<Set<number>>(new Set());
  const [active, setActive] = useState<number | null>(null);
  const activeRef = useRef(active);
  activeRef.current = active;
  const [detail, setDetail] = useState<Detail | null>(null);
  const [thumbs, setThumbs] = useState<ThumbMap>({});
  const [dlg, setDlg] = useState<Dlg>(null);
  const [confirm, setConfirm] = useState<ConfirmSpec | null>(null);
  const [ctx, setCtx] = useState<Ctx>(null);
  const [menu, setMenu] = useState<string | null>(null);
  const [progress, setProgress] = useState<ProgressEvent | null>(null);
  const [status, setStatus] = useState('');
  const [clip, setClip] = useState<{ edit: Edit; groups: string[] } | null>(null);
  const [importReport, setImportReport] = useState<ImportReport | null>(null);
  const [exportReport, setExportReport] = useState<ExportReport | null>(null);
  const [xmpReport, setXmpReport] = useState<XmpRead | null>(null);
  const [show, setShow] = useState<ReturnType<typeof slidesFor> | null>(null);
  const [sideW, sideHandle] = useSplitter(220, 170, 380, 'before', 'openphoto.sideWidth');
  const [inspW, inspHandle] = useSplitter(320, 260, 560, 'after', 'openphoto.inspectorWidth');
  const searchRef = useRef<HTMLInputElement>(null);
  const gridRef = useRef<HTMLDivElement>(null);
  const versions = useRef<Record<number, number | null>>({});
  const pending = useRef<Set<number>>(new Set());
  const flushTimer = useRef<number | null>(null);

  useEffect(() => { applyTheme(theme); localStorage.setItem('openphoto.theme', theme); }, [theme]);
  useEffect(() => { document.documentElement.lang = lang === 'de' ? 'de-CH' : 'en-GB'; localStorage.setItem('openphoto.lang', lang); }, [lang]);
  useEffect(() => { localStorage.setItem('openphoto.layout', layout); localStorage.setItem('openphoto.cell', String(size)); localStorage.setItem('openphoto.sort', sort); }, [layout, size, sort]);
  useEffect(() => { let off = () => {}; void onProgress(setProgress).then((f) => { off = f; }); return () => off(); }, []);

  const filter = useMemo(() => {
    const [key, dir] = sort.split(':');
    return { ...viewFilter(view), q: q || undefined, min_rating: minRating || undefined, label: labelF || undefined, sort: key, desc: dir === 'desc' };
  }, [view, q, minRating, labelF, sort]);

  const loadLib = useCallback(async () => {
    try { setLib(await api.library()); } catch (e) { fail(e); }
  }, [fail]);
  const loadPhotos = useCallback(async () => {
    try {
      const list = await api.photos(filter);
      setPhotos(list);
      setThumbs((th) => {
        const next = { ...th };
        for (const p of list) {
          if (versions.current[p.id] !== undefined && versions.current[p.id] !== p.edited_at) delete next[p.id];
          versions.current[p.id] = p.edited_at;
        }
        return next;
      });
      setLoaded(true);
    } catch (e) { fail(e); }
  }, [filter, fail]);
  const loadPresets = useCallback(async () => { try { setPresets(await api.presets()); } catch (e) { fail(e); } }, [fail]);
  const loadDetail = useCallback(async (id: number | null) => {
    if (id == null) { setDetail(null); return; }
    try { const d = await api.photo(id); if (activeRef.current === id) setDetail(d); } catch (e) { if (activeRef.current === id) { setDetail(null); fail(e); } }
  }, [fail]);
  const reload = useCallback(async () => { await Promise.all([loadLib(), loadPhotos()]); }, [loadLib, loadPhotos]);

  useEffect(() => { api.info().then(setInfo, fail); void loadLib(); void loadPresets(); }, []);
  useEffect(() => { void loadPhotos(); }, [filter]);
  useEffect(() => { void loadDetail(active); }, [active]);

  const loadThumb = useCallback((id: number) => {
    pending.current.add(id);
    if (flushTimer.current) return;
    flushTimer.current = window.setTimeout(async () => {
      const ids = [...pending.current];
      pending.current.clear();
      flushTimer.current = null;
      try {
        const r = await loadThumbs(ids);
        setThumbs((th) => ({ ...th, ...r }));
      } catch (e) { fail(e); }
    }, 30);
  }, [fail]);

  const selIds = useMemo(() => {
    const ids = photos.filter((p) => sel.has(p.id)).map((p) => p.id);
    return ids.length ? ids : active != null ? [active] : [];
  }, [photos, sel, active]);

  const pick = useCallback((id: number, e: React.MouseEvent | null) => {
    setCtx(null);
    if (e && (e.ctrlKey || e.metaKey)) {
      setSel((s) => { const n = new Set(s); if (n.has(id)) n.delete(id); else n.add(id); return n; });
      setActive(id);
      return;
    }
    if (e && e.shiftKey && active != null) {
      const a = photos.findIndex((p) => p.id === active);
      const b = photos.findIndex((p) => p.id === id);
      const [lo, hi] = a < b ? [a, b] : [b, a];
      setSel(new Set(photos.slice(lo, hi + 1).map((p) => p.id)));
      return;
    }
    setSel(new Set([id]));
    setActive(id);
  }, [active, photos]);

  const afterMeta = useCallback(async () => { await reload(); await loadDetail(active); }, [reload, loadDetail, active]);
  const setMeta = useCallback(async (v: Parameters<typeof api.setMeta>[1], ids = selIds) => {
    if (!ids.length) return;
    try { await api.setMeta(ids, v); await afterMeta(); } catch (e) { fail(e); }
  }, [selIds, afterMeta, fail]);
  const setKeywords = async (add: string[], remove: string[]) => {
    try { await api.keywords(selIds, add, remove); await afterMeta(); } catch (e) { fail(e); }
  };
  const setCollection = async (id: number, add: boolean) => {
    try { await (add ? api.collectionAdd(id, selIds) : api.collectionRemove(id, selIds)); await afterMeta(); } catch (e) { fail(e); }
  };
  const writeXmp = async (overwrite = false) => {
    try {
      const r = await api.writeXmp(selIds, overwrite);
      toast('ok', t('xmpWritten', { n: r.written.length }), r.skipped_copies.length ? t('xmpCopiesSkipped', { n: r.skipped_copies.length }) : r.written[0]);
      await loadDetail(active);
    } catch (e) {
      const err = parseError(e);
      if (err.code === 'sidecars_exist') {
        setConfirm({ title: t('xmpExistsTitle'), body: t('xmpExistsBody', { n: Number(err.params.count ?? 0), p: String((err.params.paths as string[] | undefined)?.[0] ?? '') }), action: t('overwrite'), danger: true, run: () => void writeXmp(true) });
      } else fail(err);
    }
  };
  const xmpRest = (r: XmpRead) => t('xmpReadRest', { u: fmtCount(r.unchanged, locale), s: fmtCount(r.missing, locale) });
  const applyXmp = async (ids: number[], issues: XmpRead['issues']) => {
    try {
      const r = await api.readXmp(ids, true);
      await afterMeta();
      toast(issues.length ? 'warn' : 'ok', t('xmpReadDone', { n: fmtCount(r.changes.length, locale) }));
      if (issues.length) setXmpReport({ ...r, issues });
    } catch (e) { fail(e); }
  };
  const readXmp = async () => {
    try {
      const r = await api.readXmp(selIds, false);
      const copies = r.skipped_copies.length ? t('xmpCopiesSkipped', { n: r.skipped_copies.length }) : '';
      if (!r.changes.length) {
        if (r.issues.length) setXmpReport(r);
        else toast('info', t('xmpReadNone'), [xmpRest(r), copies].filter(Boolean).join('. '));
        return;
      }
      const fields = ['rating', 'label', 'title', 'caption', 'keywords'].map((f) => [f, r.changes.filter((c) => c.fields.includes(f)).length] as const).filter(([, n]) => n);
      setConfirm({
        title: t('xmpReadTitle'), action: t('xmpReadApply'), danger: true,
        body: [
          t('xmpReadBody', { n: fmtCount(r.changes.length, locale), m: fmtCount(selIds.length, locale), f: fields.map(([f, n]) => `${t(`field.${f}` as Key)} (${fmtCount(n, locale)})`).join(', ') }),
          r.issues.length ? t('xmpReadIssues', { n: fmtCount(r.issues.length, locale) }) : '', copies && `${copies}.`,
        ].filter(Boolean).join(' '),
        run: () => void applyXmp(r.changes.map((c) => c.id), r.issues),
      });
    } catch (e) { fail(e); }
  };
  const startShow = () => { if (photos.length) setShow(slidesFor(photos, sel, active)); };
  const virtualCopy = async () => {
    if (active == null) return;
    try {
      const r = await api.virtualCopy(active);
      await reload();
      setSel(new Set([r.id]));
      setActive(r.id);
      toast('ok', t('copyMade'));
    } catch (e) { fail(e); }
  };
  const removePhotos = () => {
    const ids = selIds;
    if (!ids.length) return;
    setConfirm({
      title: t('removeTitle', { n: ids.length }), body: t('removeBody'), action: t('remove'), danger: true,
      run: () => void api.removePhotos(ids).then(async () => { setSel(new Set()); setActive(null); await reload(); toast('ok', t('removedN', { n: ids.length })); }, fail),
    });
  };
  const paste = async () => {
    if (!clip || !selIds.length) return;
    try { await api.paste(selIds, clip.edit, clip.groups); await reload(); await loadDetail(active); toast('ok', t('pastedN', { n: selIds.length })); } catch (e) { fail(e); }
  };
  const openDevelop = (id?: number) => {
    if (id != null) { setActive(id); if (!sel.has(id)) setSel(new Set([id])); }
    if ((id ?? active) == null) { toast('info', t('selectPhoto')); return; }
    setModule('develop');
  };
  const onDetail = useCallback((d: Detail) => {
    if (d.photo.id === activeRef.current) setDetail(d);
    setPhotos((ps) => ps.map((p) => (p.id === d.photo.id ? d.photo : p)));
    setThumbs((th) => { const n = { ...th }; delete n[d.photo.id]; return n; });
    versions.current[d.photo.id] = d.photo.edited_at;
    void loadLib();
  }, [loadLib]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && (ctx || menu)) { setCtx(null); setMenu(null); return; }
      if (document.querySelector('dialog[open]')) return;
      const mod = e.ctrlKey || e.metaKey;
      const k = e.key.toLowerCase();
      if (mod && k === 'f') { e.preventDefault(); setModule('library'); setTimeout(() => searchRef.current?.focus(), 0); return; }
      if (mod && e.shiftKey && k === 'i') { e.preventDefault(); setDlg({ k: 'import' }); return; }
      if (mod && !e.shiftKey && k === 'e') { e.preventDefault(); if (selIds.length) setDlg({ k: 'export', ids: selIds }); return; }
      if (mod && e.shiftKey && k === 'c' && detail) { e.preventDefault(); setDlg({ k: 'copy', edit: detail.edit, groups: detail.groups }); return; }
      if (mod && e.shiftKey && k === 'v') { e.preventDefault(); void paste(); return; }
      if (mod && e.key === "'") { e.preventDefault(); void virtualCopy(); return; }
      if (e.key === 'F5') { e.preventDefault(); void reload(); return; }
      if (isEditable(document.activeElement)) return;
      if (mod && k === 'a' && module === 'library') { e.preventDefault(); setSel(new Set(photos.map((p) => p.id))); return; }
      if (mod && e.key === 'Enter') { e.preventDefault(); startShow(); return; }
      if (mod) return;
      if (k === 'g') { setModule('library'); return; }
      if (k === 'd') { openDevelop(); return; }
      if (/^[0-5]$/.test(e.key)) { void setMeta({ rating: Number(e.key) }); return; }
      if (/^[6-9]$/.test(e.key)) { const l = LABELS[Number(e.key) - 6]; void setMeta({ label: detail?.photo.label === l ? '' : l }); return; }
      if (k === 'p') { void setMeta({ flag: 1 }); return; }
      if (k === 'x') { void setMeta({ flag: -1 }); return; }
      if (k === 'u') { void setMeta({ flag: 0 }); return; }
      if (e.key === 'Delete' && module === 'library') { e.preventDefault(); removePhotos(); return; }
      if (e.key === 'Enter' && module === 'library' && active != null) { openDevelop(); return; }
      if (['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown', 'Home', 'End'].includes(e.key)) {
        if ((document.activeElement as HTMLInputElement | null)?.type === 'range') return;
        if (!photos.length) return;
        e.preventDefault();
        const i = photos.findIndex((p) => p.id === active);
        const cols = layout === 'grid' && module === 'library' && gridRef.current ? Math.max(1, Math.floor((gridRef.current.clientWidth - 8) / (size + 6))) : 1;
        const step = e.key === 'ArrowLeft' ? -1 : e.key === 'ArrowRight' ? 1 : e.key === 'ArrowUp' ? -cols : e.key === 'ArrowDown' ? cols : 0;
        const n = e.key === 'Home' ? 0 : e.key === 'End' ? photos.length - 1 : Math.max(0, Math.min(photos.length - 1, (i < 0 ? 0 : i + step)));
        pick(photos[n].id, null);
        document.querySelector(`[data-id="${photos[n].id}"]`)?.scrollIntoView({ block: 'nearest' });
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  });

  useEffect(() => {
    if (!ctx && !menu) return;
    const close = () => { setCtx(null); setMenu(null); };
    const h = setTimeout(() => window.addEventListener('click', close), 0);
    window.addEventListener('blur', close);
    return () => { clearTimeout(h); window.removeEventListener('click', close); window.removeEventListener('blur', close); };
  }, [ctx, menu]);

  const go = (v: View) => { setView(v); setSel(new Set()); };
  const viewTitle = () => {
    if (view.startsWith('folder:')) return lib?.folders.find((f) => `folder:${f.id}` === view)?.path ?? '';
    if (view.startsWith('collection:')) return lib?.collections.find((c) => `collection:${c.id}` === view)?.name ?? '';
    if (view.startsWith('keyword:')) return t('keywordView', { k: view.slice(8) });
    return t(`view.${view}` as Key);
  };
  const photoMenu = (e: React.MouseEvent, id: number) => { e.preventDefault(); if (!sel.has(id)) pick(id, null); setCtx({ x: e.clientX, y: e.clientY, kind: 'photo', id }); };
  const navMenu = (e: React.MouseEvent, kind: 'folder' | 'collection', id: number) => { e.preventDefault(); setCtx({ x: e.clientX, y: e.clientY, kind, id }); };

  const menus: Record<string, { label: string; kbd?: string; run: () => void; disabled?: boolean; sep?: boolean }[]> = {
    file: [
      { label: `${t('importFolder')}…`, kbd: 'Ctrl+Shift+I', run: () => setDlg({ k: 'import' }) },
      { label: `${t('export')}…`, kbd: 'Ctrl+E', run: () => setDlg({ k: 'export', ids: selIds }), disabled: !selIds.length },
      { label: t('writeXmp'), run: () => void writeXmp(), disabled: !selIds.length, sep: true },
      { label: `${t('readXmp')}…`, run: () => void readXmp(), disabled: !selIds.length },
      { label: `${t('importPreset')}…`, run: () => setDlg({ k: 'importPreset' }) },
      { label: `${t('settings')}…`, run: () => setDlg({ k: 'settings' }), sep: true },
    ],
    edit: [
      { label: t('selectAll'), kbd: 'Ctrl+A', run: () => setSel(new Set(photos.map((p) => p.id))) },
      { label: t('selectNone'), run: () => setSel(new Set()) },
      { label: `${t('copySettings')}…`, kbd: 'Ctrl+Shift+C', run: () => detail && setDlg({ k: 'copy', edit: detail.edit, groups: detail.groups }), disabled: !detail, sep: true },
      { label: t('pasteSettings'), kbd: 'Ctrl+Shift+V', run: () => void paste(), disabled: !clip || !selIds.length },
    ],
    photo: [
      ...[0, 1, 2, 3, 4, 5].map((n) => ({ label: n ? t('starsN', { n }) : t('noStars'), kbd: String(n), run: () => void setMeta({ rating: n }), disabled: !selIds.length })),
      { label: t('flag.pick'), kbd: 'P', run: () => void setMeta({ flag: 1 }), disabled: !selIds.length, sep: true },
      { label: t('flag.reject'), kbd: 'X', run: () => void setMeta({ flag: -1 }), disabled: !selIds.length },
      { label: t('flag.none'), kbd: 'U', run: () => void setMeta({ flag: 0 }), disabled: !selIds.length },
      { label: t('virtualCopy'), kbd: "Ctrl+'", run: () => void virtualCopy(), disabled: active == null, sep: true },
      { label: `${t('addToNewCollection')}…`, run: () => setDlg({ k: 'newCollection', ids: selIds }), disabled: !selIds.length },
      { label: `${t('removeFromCatalogue')}…`, kbd: 'Del', run: removePhotos, disabled: !selIds.length },
    ],
    view: [
      { label: t('module.library'), kbd: 'G', run: () => setModule('library') },
      { label: t('module.develop'), kbd: 'D', run: () => openDevelop(), disabled: active == null },
      { label: t('slideshow'), kbd: 'Ctrl+Enter', run: startShow, disabled: !photos.length },
      { label: t('layout.grid'), run: () => setLayout('grid'), sep: true },
      { label: t('layout.list'), run: () => setLayout('list') },
      { label: t('theme.dark'), run: () => setTheme('dark'), sep: true },
      { label: t('theme.light'), run: () => setTheme('light') },
    ],
  };

  const activePhoto = photos.find((p) => p.id === active) ?? detail?.photo ?? null;
  const exportPhotos = dlg?.k === 'export' ? dlg.ids.map((id) => photos.find((p) => p.id === id) ?? (detail?.photo.id === id ? detail.photo : null)).filter((p): p is Photo => !!p) : [];
  const empty = loaded && photos.length === 0;

  const filterBar = (
    <div className="op-filterbar" role="toolbar" aria-label={t('filters')}>
      <div className="op-head-text"><b className="ou-trunc">{viewTitle()}</b><span>{t('countOf', { n: fmtCount(photos.length, locale) })}{sel.size > 1 ? ` · ${t('selectedN', { n: sel.size })}` : ''}</span></div>
      <label className="op-inline">{t('minRating')}
        <select className="ou-select" aria-label={t('minRating')} value={minRating} onChange={(e) => setMinRating(Number(e.target.value))}>
          {[0, 1, 2, 3, 4, 5].map((n) => <option key={n} value={n}>{n ? `≥ ${'★'.repeat(n)}` : t('any')}</option>)}
        </select></label>
      <label className="op-inline">{t('field.label')}
        <select className="ou-select" aria-label={t('filterLabel')} value={labelF} onChange={(e) => setLabelF(e.target.value)}>
          <option value="">{t('any')}</option><option value="none">{t('label.none')}</option>
          {LABELS.map((l) => <option key={l} value={l}>{t(`label.${l}` as Key)}</option>)}
        </select></label>
      <label className="op-inline">{t('sortBy')}
        <select className="ou-select" aria-label={t('sortBy')} value={sort} onChange={(e) => setSort(e.target.value)}>
          {['captured', 'captured:desc', 'name', 'rating:desc', 'imported:desc', 'edited:desc'].map((s) => <option key={s} value={s}>{t(`sort.${s.replace(':', '_')}` as Key)}</option>)}
        </select></label>
      <div className="op-seg" role="group" aria-label={t('layout')}>
        <button type="button" aria-pressed={layout === 'grid'} onClick={() => setLayout('grid')} title={t('layout.grid')} aria-label={t('layout.grid')}><Icon name="apps" /></button>
        <button type="button" aria-pressed={layout === 'list'} onClick={() => setLayout('list')} title={t('layout.list')} aria-label={t('layout.list')}><Icon name="tree" /></button>
      </div>
      {layout === 'grid' && <input type="range" className="op-size" min={110} max={320} step={10} value={size} onChange={(e) => setSize(Number(e.target.value))} aria-label={t('thumbSize')} title={t('thumbSize')} />}
    </div>
  );

  return (
    <div className="ou-app op-app">
      <div className="ou-toolbar op-top" role="toolbar" aria-label="OpenPhoto">
        <Brand />
        <div className="op-menubar" role="menubar">
          {Object.keys(menus).map((m) => (
            <button key={m} type="button" role="menuitem" aria-haspopup="true" aria-expanded={menu === m} onClick={(e) => { e.stopPropagation(); setCtx(null); setMenu(menu === m ? null : m); }}
              onMouseEnter={() => menu && setMenu(m)} data-menu={m}>{t(`menu.${m}` as Key)}</button>
          ))}
        </div>
        <span className="ou-sep" />
        <div className="op-seg op-modules" role="tablist" aria-label={t('modules')}>
          <button type="button" role="tab" aria-selected={module === 'library'} onClick={() => setModule('library')} title="G">{t('module.library')}</button>
          <button type="button" role="tab" aria-selected={module === 'develop'} onClick={() => openDevelop()} title="D" disabled={active == null}>{t('module.develop')}</button>
        </div>
        <span className="ou-sep" />
        <div className="ou-search op-search">
          <Icon name="search" />
          <input ref={searchRef} className="ou-input" type="search" aria-label={t('search')} placeholder={t('searchPlaceholder')} value={q} spellCheck={false}
            onChange={(e) => { setQ(e.target.value); setModule('library'); }} onKeyDown={(e) => { if (e.key === 'Escape') setQ(''); }} />
          <kbd>Ctrl F</kbd>
        </div>
        <span className="ou-grow" />
        <button className="ou-btn" onClick={() => setDlg({ k: 'import' })} title={`${t('importFolder')} (Ctrl+Shift+I)`} aria-label={t('importFolder')}><Icon name="download" /><span>{t('import')}</span></button>
        <button className="ou-btn ou-primary" disabled={!selIds.length} onClick={() => setDlg({ k: 'export', ids: selIds })} title={`${t('export')} (Ctrl+E)`} aria-label={t('export')}><Icon name="open" /><span>{t('export')}</span></button>
        <button className="ou-icon-btn" aria-label={t('settings')} title={t('settings')} onClick={() => setDlg({ k: 'settings' })}><Icon name="gear" /></button>
      </div>
      {menu && (
        <div className="ou-menu op-dropdown" role="menu" style={{ left: (document.querySelector(`[data-menu="${menu}"]`) as HTMLElement | null)?.getBoundingClientRect().left ?? 0 }} onClick={(e) => e.stopPropagation()}>
          {menus[menu].map((it, i) => (<span key={i} className="op-mi">{it.sep && <hr />}<button role="menuitem" disabled={it.disabled} onClick={() => { setMenu(null); it.run(); }}>{it.label}{it.kbd && <kbd>{it.kbd}</kbd>}</button></span>))}
        </div>
      )}
      <div className="ou-workspace op-work">
        {module === 'library' ? (<>
          <aside className="ou-panel ou-side" style={{ flex: `0 0 ${sideW}px` }}>
            <div className="ou-panel-body"><Nav ui={ui} lib={lib} view={view} go={go} onNewCollection={() => setDlg({ k: 'newCollection', ids: [] })} onMenu={navMenu} /></div>
          </aside>
          <div {...sideHandle} aria-label={t('resizeNav')} />
          <main className="ou-panel op-main">
            {filterBar}
            <div className="op-scroll" ref={gridRef}>
              {empty ? (
                <div className="ou-empty op-empty">
                  <b>{q || minRating || labelF ? t('noMatch') : (lib?.counts.all ?? 0) === 0 ? t('emptyCatalogue') : t('emptyView')}</b>
                  {(lib?.counts.all ?? 0) === 0 && <><p>{t('emptyHint')}</p><button className="ou-btn ou-primary" onClick={() => setDlg({ k: 'import' })}>{t('importFolder')}…</button></>}
                </div>
              ) : layout === 'grid' ? (
                <Grid t={t} photos={photos} thumbs={thumbs} loadThumb={loadThumb} sel={sel} active={active} onPick={pick} onOpen={(id) => openDevelop(id)} onMenu={photoMenu} size={size} />
              ) : (
                <ListTable ui={ui} photos={photos} sel={sel} active={active} onPick={pick} onOpen={(id) => openDevelop(id)} onMenu={photoMenu} />
              )}
            </div>
            <Toasts items={toasts} dismiss={(id) => setToasts((l) => l.filter((x) => x.id !== id))} closeLabel={t('close')} />
          </main>
          <div {...inspHandle} aria-label={t('resizeInspector')} />
          <aside className="ou-panel op-insp" style={{ flex: `0 0 ${inspW}px` }} aria-label={t('inspector')}>
            <div className="ou-panel-head">{t('inspector')}</div>
            <div className="ou-panel-body">
              <Inspector ui={ui} detail={detail} selCount={selIds.length} lib={lib} onMeta={(v) => void setMeta(v)} onKeywords={(a, r) => void setKeywords(a, r)} onCollection={(id, add) => void setCollection(id, add)} onXmp={() => void writeXmp()} onReadXmp={() => void readXmp()} />
            </div>
          </aside>
        </>) : detail && detail.photo.id === active ? (
          <div className="op-dev-wrap">
            <Develop ui={ui} detail={detail} presets={presets} onDetail={onDetail} onPresets={loadPresets} onStatus={setStatus}
              onSavePreset={(edit) => setDlg({ k: 'savePreset', edit })} onCopy={(edit) => setDlg({ k: 'copy', edit, groups: detail.groups })}
              onPaste={() => void paste()} canPaste={!!clip} onVirtualCopy={() => void virtualCopy()}
              onExportPreset={(p) => setDlg({ k: 'exportPreset', p })} onImportPreset={() => setDlg({ k: 'importPreset' })}
              onDeletePreset={(p) => setConfirm({ title: t('deletePresetTitle', { n: p.name }), body: t('deletePresetBody'), action: t('delete'), danger: true, run: () => void api.deletePreset(p.id).then(loadPresets, fail) })} />
            <Toasts items={toasts} dismiss={(id) => setToasts((l) => l.filter((x) => x.id !== id))} closeLabel={t('close')} />
          </div>
        ) : (
          <div className="ou-empty op-empty"><b>{active == null ? t('selectPhoto') : t('loadingPhoto')}</b></div>
        )}
      </div>
      <div className="op-film-wrap">
        <Filmstrip t={t} photos={photos} thumbs={thumbs} loadThumb={loadThumb} sel={sel} active={active} onPick={pick} onOpen={(id) => openDevelop(id)} />
      </div>
      <footer className="ou-statusbar">
        <span className="op-sb">{t('sbPhotos', { n: fmtCount(lib?.counts.all ?? 0, locale) })}</span>
        <span className="op-sb">{t('sbShown', { n: fmtCount(photos.length, locale), s: fmtCount(selIds.length, locale) })}</span>
        {activePhoto && <span className="op-sb ou-trunc" data-testid="sb-active">{activePhoto.name}{activePhoto.copy_name ? ` (${activePhoto.copy_name})` : ''}</span>}
        {progress && progress.done < progress.total && <span className="op-sb">{t(progress.kind === 'import' ? 'sbImporting' : 'sbExporting', { d: progress.done, n: progress.total })}</span>}
        {clip && <span className="op-sb" title={clip.groups.map((g) => t(`group.${g}` as Key)).join(', ')}>{t('sbClipboard', { n: clip.groups.length })}</span>}
        <span className="ou-grow" />
        {module === 'develop' && status && <span className="op-sb" data-testid="sb-render">{status}</span>}
        <span className="op-sb" title={info?.raw_decoder ?? ''}>{info ? t('sbEngine', { n: info.threads }) : ''}</span>
        <span className="op-sb op-sb-path" title={info?.catalog ?? ''}>{info ? t('sbCatalogue', { p: info.catalog }) : ''}</span>
      </footer>
      {ctx && (
        <div className="ou-menu op-ctx" role="menu" style={{ left: Math.min(ctx.x, window.innerWidth - 260), top: Math.min(ctx.y, window.innerHeight - 360) }} onClick={(e) => e.stopPropagation()}>
          {ctx.kind === 'photo' && (<>
            <button role="menuitem" onClick={() => { setCtx(null); openDevelop(ctx.id); }}>{t('openInDevelop')}<kbd>D</kbd></button>
            <button role="menuitem" onClick={() => { setCtx(null); startShow(); }}>{t('slideshow')}<kbd>Ctrl+Enter</kbd></button>
            <button role="menuitem" onClick={() => { setCtx(null); void virtualCopy(); }}>{t('virtualCopy')}<kbd>Ctrl+'</kbd></button>
            <button role="menuitem" onClick={() => { setCtx(null); setDlg({ k: 'export', ids: selIds }); }}>{t('export')}…<kbd>Ctrl+E</kbd></button>
            <button role="menuitem" disabled={!clip} onClick={() => { setCtx(null); void paste(); }}>{t('pasteSettings')}<kbd>Ctrl+Shift+V</kbd></button>
            <hr />
            {(lib?.collections ?? []).map((c) => <button key={c.id} role="menuitem" onClick={() => { setCtx(null); void setCollection(c.id, true); }}>{t('addToCollection', { n: c.name })}</button>)}
            <button role="menuitem" onClick={() => { setCtx(null); setDlg({ k: 'newCollection', ids: selIds }); }}>{t('addToNewCollection')}…</button>
            <button role="menuitem" onClick={() => { setCtx(null); void writeXmp(); }}>{t('writeXmp')}</button>
            <button role="menuitem" onClick={() => { setCtx(null); void readXmp(); }}>{t('readXmp')}…</button>
            <hr />
            <button role="menuitem" onClick={() => { setCtx(null); removePhotos(); }}>{t('removeFromCatalogue')}…<kbd>Del</kbd></button>
          </>)}
          {ctx.kind === 'collection' && (<>
            <button role="menuitem" onClick={() => { const c = lib?.collections.find((x) => x.id === ctx.id); setCtx(null); if (c) setDlg({ k: 'renameCollection', id: c.id, name: c.name }); }}>{t('rename')}…</button>
            <button role="menuitem" onClick={() => { const c = lib?.collections.find((x) => x.id === ctx.id); setCtx(null); setConfirm({ title: t('deleteCollectionTitle', { n: c?.name ?? '' }), body: t('deleteCollectionBody'), action: t('delete'), danger: true, run: () => void api.deleteCollection(ctx.id).then(() => { go('all'); return reload(); }, fail) }); }}>{t('delete')}…</button>
          </>)}
          {ctx.kind === 'folder' && (
            <button role="menuitem" onClick={() => { const f = lib?.folders.find((x) => x.id === ctx.id); setCtx(null); setConfirm({ title: t('removeFolderTitle', { n: f?.path ?? '' }), body: t('removeFolderBody'), action: t('remove'), danger: true, run: () => void api.removeFolder(ctx.id).then(() => { go('all'); setActive(null); return reload(); }, fail) }); }}>{t('removeFolder')}…</button>
          )}
        </div>
      )}
      {dlg?.k === 'import' && <ImportDialog ui={ui} progress={progress} onClose={() => setDlg(null)} onDone={(r) => { setDlg(null); toast(r.failed.length ? 'warn' : 'ok', t(r.cancelled ? 'importCancelled' : 'importDone'), ''); setImportReport(r); setView(`folder:${r.folder_id}`); void reload(); }} />}
      {dlg?.k === 'export' && <ExportDialog ui={ui} photos={exportPhotos} edits={detail ? { [detail.photo.id]: detail.edit } : {}} progress={progress} onClose={() => setDlg(null)}
        onDone={(r) => { setDlg(null); toast(r.failed.length ? 'warn' : 'ok', t(r.cancelled ? 'exportCancelled' : 'exportDone'), ''); setExportReport(r); }} />}
      {dlg?.k === 'settings' && <SettingsDialog ui={ui} lang={lang} setLang={setLang} theme={theme} setTheme={setTheme} info={info} onClose={() => setDlg(null)} />}
      {dlg?.k === 'newCollection' && <NameDialog ui={ui} id="collection" title={t('newCollection')} label={t('field.name')} initial="" action={t('create')} onClose={() => setDlg(null)}
        onSave={async (name) => { const r = await api.createCollection(name, dlg.ids); setDlg(null); await reload(); if (!dlg.ids.length) go(`collection:${r.id}`); await loadDetail(active); toast('ok', t('collectionCreated', { n: name.trim() })); }} />}
      {dlg?.k === 'renameCollection' && <NameDialog ui={ui} id="rename" title={t('renameCollection')} label={t('field.name')} initial={dlg.name} action={t('rename')} onClose={() => setDlg(null)}
        onSave={async (name) => { await api.renameCollection(dlg.id, name); setDlg(null); await reload(); }} />}
      {dlg?.k === 'savePreset' && <GroupsDialog ui={ui} id="preset" title={t('savePreset')} action={t('save')} withName initial={detail?.groups.length ? detail.groups : ['exposure']} onClose={() => setDlg(null)}
        onSave={async (groups, name) => { await api.savePreset(name, groups, dlg.edit); setDlg(null); await loadPresets(); toast('ok', t('presetSaved', { n: name.trim() })); }} />}
      {dlg?.k === 'copy' && <GroupsDialog ui={ui} id="copy" title={t('copySettings')} action={t('copy')} initial={dlg.groups.length ? dlg.groups : ['exposure']} onClose={() => setDlg(null)}
        onSave={async (groups) => { setClip({ edit: dlg.edit, groups }); setDlg(null); toast('ok', t('copiedSettings', { n: groups.length })); }} />}
      {dlg?.k === 'importPreset' && <PathDialog ui={ui} id="import-preset" kind="file" title={t('importPreset')} label={t('field.presetFile')} action={t('import')} onClose={() => setDlg(null)}
        onSave={async (path) => { const r = await api.importPreset(path); setDlg(null); await loadPresets(); toast('ok', t('presetImported', { n: r.name })); }} />}
      {dlg?.k === 'exportPreset' && <PathDialog ui={ui} id="export-preset" kind="folder" title={t('exportPresetN', { n: dlg.p.name })} label={t('field.targetFolder')} action={t('export')} onClose={() => setDlg(null)}
        onSave={async (dir) => { const r = await api.exportPreset(dlg.p.id, dir); setDlg(null); toast('ok', t('presetExported'), r.path); }} />}
      {importReport && <ReportDialog ui={ui} id="import-result" title={t('importResult')} onClose={() => setImportReport(null)}><ImportResult ui={ui} r={importReport} /></ReportDialog>}
      {exportReport && <ReportDialog ui={ui} id="export-result" title={t('exportResult')} onClose={() => setExportReport(null)}>
        <ExportResult ui={ui} r={exportReport} />
        {exportReport.failed.length > 0 && <FailedList ui={ui} items={exportReport.failed} />}
        {exportReport.warnings.length > 0 && <FailedList ui={ui} items={exportReport.warnings} />}
        {exportReport.written.length > 0 && <ul className="op-written">{exportReport.written.slice(0, 8).map((w) => <li key={w.path} className="ou-mono">{w.path} · {w.width} × {w.height}</li>)}</ul>}
      </ReportDialog>}
      {xmpReport && <ReportDialog ui={ui} id="xmp-result" title={t('readXmp')} onClose={() => setXmpReport(null)}>
        <div className="op-import-result"><p>{xmpReport.applied ? t('xmpReadDone', { n: fmtCount(xmpReport.changes.length, locale) }) : `${t('xmpReadNone')}: ${xmpRest(xmpReport)}`}</p><p>{t('sidecarIssues')}</p><FailedList ui={ui} items={xmpReport.issues} /></div>
      </ReportDialog>}
      {show && <Slideshow ui={ui} photos={show.photos} start={show.start} onClose={() => setShow(null)} />}
      <Confirm spec={confirm} cancelLabel={t('cancel')} onClose={() => setConfirm(null)} />
    </div>
  );
}

import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { api, parseError, type Detail, type List, type Meta, type Status, type TotpRow } from './api';
import { ExportDialog, FolderDialog, ImportDialog, ItemDialog, MoveDialog, SettingsDialog, type Notify } from './dialogs';
import { initialLang, translate, translateError, type Key, type Lang, type Tr } from './i18n';
import { Ic } from './icons';
import { filterItems, fmtCountdown, fmtDate, fmtDay, fmtNumber, hostOf, isEditable, mib, nextSort, sortItems, type Locale, type Sort, type SortKey, type View } from './model';
import { Confirm, Toasts, useSplitter, type ConfirmSpec, type Toast } from './ui';
import { Brand, GeneratorView, ItemDetails, LockScreen, ReportView, ScoreBadge, TotpView } from './views';

type Menu = { x: number; y: number; it: Meta } | { x: number; y: number; folder: string } | null;
type Dlg =
  | { k: 'item'; edit: Detail | null; kind: 'login' | 'note'; password?: string }
  | { k: 'settings' } | { k: 'import' } | { k: 'export' }
  | { k: 'folder'; rename: string | null }
  | { k: 'move'; ids: string[]; folder: string }
  | null;

function applyTheme(theme: string) {
  if (theme === 'system') document.documentElement.removeAttribute('data-theme');
  else document.documentElement.setAttribute('data-theme', theme);
}

function SortTh({ k, sort, setSort, children, className }: { k: SortKey; sort: Sort; setSort: (s: Sort) => void; children: React.ReactNode; className?: string }) {
  return <th className={className} aria-sort={sort.key === k ? (sort.dir === 1 ? 'ascending' : 'descending') : 'none'} onClick={() => setSort(nextSort(sort, k))}>{children}</th>;
}

export function App() {
  const [lang, setLang] = useState<Lang>(initialLang);
  const [theme, setTheme] = useState(() => localStorage.getItem('openvault.theme') ?? 'system');
  const t = useCallback<Tr>((k, v) => translate(lang, k, v), [lang]);
  const locale: Locale = lang === 'de' ? 'de-CH' : 'en-GB';
  const tErr = useCallback((e: unknown) => translateError(lang, parseError(e), locale), [lang, locale]);

  const [status, setStatus] = useState<Status | null>(null);
  const [list, setList] = useState<List | null>(null);
  const [view, setView] = useState<View>('all');
  const [q, setQ] = useState('');
  const [sort, setSort] = useState<Sort>({ key: 'title', dir: 1 });
  const [sel, setSel] = useState<string | null>(null);
  const [detail, setDetail] = useState<Detail | null>(null);
  const [codes, setCodes] = useState<TotpRow[]>([]);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [confirm, setConfirm] = useState<ConfirmSpec | null>(null);
  const [menu, setMenu] = useState<Menu>(null);
  const [dlg, setDlg] = useState<Dlg>(null);
  const [lockNote, setLockNote] = useState<string | null>(null);
  const [sideW, sideHandle] = useSplitter(220, 170, 360, 'before', 'openvault.sideWidth');
  const [detW, detHandle] = useSplitter(Math.round(Math.min(620, Math.max(360, window.innerWidth * 0.28))), 300, 800, 'after', 'openvault.detailsWidth');
  const searchRef = useRef<HTMLInputElement>(null);
  const tableRef = useRef<HTMLDivElement>(null);
  const unlocked = !!status?.unlocked;

  const toast = useCallback<Notify>((kind, title, text, keep) => {
    const id = Date.now() + Math.random();
    setToasts((l) => [...l.slice(-2), { id, kind, title, text }]);
    if (!keep) setTimeout(() => setToasts((l) => l.filter((y) => y.id !== id)), kind === 'error' ? 9000 : 4000);
  }, []);
  const fail = useCallback((e: unknown) => toast('error', t('failed'), tErr(e)), [t, tErr, toast]);

  const refreshStatus = useCallback(async () => {
    try { setStatus(await api.status()); } catch (e) { fail(e); }
  }, [fail]);
  const loadList = useCallback(async () => {
    try { setList(await api.list()); } catch (e) { if (parseError(e).code !== 'locked') fail(e); }
  }, [fail]);
  const loadDetail = useCallback(async (id: string | null) => {
    if (!id) { setDetail(null); return; }
    try { setDetail(await api.get(id)); } catch (e) { setDetail(null); if (parseError(e).code !== 'locked') fail(e); }
  }, [fail]);
  const reload = useCallback(async (id = sel) => { await loadList(); await loadDetail(id); }, [loadList, loadDetail, sel]);

  useEffect(() => { void refreshStatus(); }, []);
  useEffect(() => { applyTheme(theme); localStorage.setItem('openvault.theme', theme); }, [theme]);
  useEffect(() => { document.documentElement.lang = lang; localStorage.setItem('openvault.lang', lang); }, [lang]);
  useEffect(() => { void loadDetail(sel); }, [sel]);

  useEffect(() => {
    const h = setInterval(() => void api.status().then(setStatus, () => undefined), 1000);
    return () => clearInterval(h);
  }, []);

  useEffect(() => {
    if (unlocked) { setLockNote(null); void loadList(); return; }
    setList(null); setDetail(null); setSel(null); setCodes([]); setDlg(null); setMenu(null); setConfirm(null);
    if (status?.lock_reason && status.lock_reason !== 'manual') setLockNote(t(`lockReason.${status.lock_reason}` as Key));
  }, [unlocked]);

  const needCodes = unlocked && (view === 'totp' || !!detail?.has_totp);
  useEffect(() => {
    if (!needCodes) return;
    const get = () => void api.totpCodes().then((r) => setCodes(r.codes), () => undefined);
    get();
    const h = setInterval(get, 1000);
    return () => clearInterval(h);
  }, [needCodes]);

  useEffect(() => {
    if (!unlocked) return;
    let last = 0;
    const on = () => {
      const now = Date.now();
      if (now - last > 10000) { last = now; void api.touch().catch(() => undefined); }
    };
    const evs = ['keydown', 'pointerdown', 'wheel'] as const;
    evs.forEach((e) => window.addEventListener(e, on, { passive: true }));
    return () => evs.forEach((e) => window.removeEventListener(e, on));
  }, [unlocked]);

  const items = list?.items ?? [];
  const shown = useMemo(() => sortItems(filterItems(items, view, q), sort), [items, view, q, sort]);
  const selected = items.find((x) => x.id === sel) ?? null;
  const listView = !(view === 'generator' || view === 'report' || view === 'totp');

  const lock = useCallback(async () => { try { await api.lock(); } finally { await refreshStatus(); } }, [refreshStatus]);
  const copy = useCallback(async (id: string, field: 'password' | 'username' | 'totp_code' | 'notes') => {
    try {
      const r = await api.copy(id, field);
      toast('ok', t(`copied.${field}` as Key), t('clipboardClears', { n: Math.round(r.clear_in_ms / 1000) }));
      void refreshStatus();
    } catch (e) { fail(e); }
  }, [t, toast, fail, refreshStatus]);
  const toggleFav = async (it: Meta) => { try { await api.setFavourite(it.id, !it.favourite); await reload(); } catch (e) { fail(e); } };
  const remove = (it: Meta) => setConfirm({
    title: t('deleteTitle', { n: it.title }), body: t('deleteBody'), action: t('delete'), danger: true,
    run: () => void api.remove([it.id]).then(() => { toast('ok', t('deleted', { n: it.title })); setSel(null); return loadList(); }, fail),
  });
  const edit = async (id: string) => { try { setDlg({ k: 'item', edit: await api.get(id), kind: 'login' }); } catch (e) { fail(e); } };
  const deleteFolder = (name: string) => setConfirm({
    title: t('deleteFolderTitle', { n: name }), body: t('deleteFolderBody'), action: t('delete'), danger: true,
    run: () => void api.deleteFolder(name).then(() => { if (view === `folder:${name}`) setView('all'); return loadList(); }, fail),
  });

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && menu) { setMenu(null); return; }
      if (!unlocked || document.querySelector('dialog[open]')) return;
      const mod = e.ctrlKey || e.metaKey;
      const k = e.key.toLowerCase();
      if (mod && k === 'l') { e.preventDefault(); void lock(); return; }
      if ((mod && k === 'f') || (e.key === '/' && !isEditable(document.activeElement))) { e.preventDefault(); if (!listView) setView('all'); setTimeout(() => { searchRef.current?.focus(); searchRef.current?.select(); }); return; }
      if (mod && k === 'n') { e.preventDefault(); setDlg({ k: 'item', edit: null, kind: e.shiftKey ? 'note' : 'login' }); return; }
      if (mod && k === 'g') { e.preventDefault(); setView('generator'); return; }
      if (isEditable(document.activeElement) || !selected || !listView) return;
      if (mod && k === 'c' && !window.getSelection()?.toString()) { e.preventDefault(); void copy(selected.id, 'password'); return; }
      if (mod && k === 'b') { e.preventDefault(); void copy(selected.id, 'username'); return; }
      if (mod && k === 't' && selected.has_totp) { e.preventDefault(); void copy(selected.id, 'totp_code'); return; }
      if (mod && k === 'd') { e.preventDefault(); void toggleFav(selected); return; }
      if (e.key === 'F2') { e.preventDefault(); void edit(selected.id); return; }
      if (e.key === 'Delete') { e.preventDefault(); remove(selected); }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [selected, menu, unlocked, listView, lock, copy]);

  useEffect(() => {
    if (!menu) return;
    const close = () => setMenu(null);
    window.addEventListener('click', close);
    window.addEventListener('blur', close);
    return () => { window.removeEventListener('click', close); window.removeEventListener('blur', close); };
  }, [menu]);

  const onTableKey = (e: React.KeyboardEvent) => {
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp' && e.key !== 'Home' && e.key !== 'End') return;
    e.preventDefault();
    const i = shown.findIndex((x) => x.id === sel);
    const n = e.key === 'Home' ? 0 : e.key === 'End' ? shown.length - 1 : Math.max(0, Math.min(shown.length - 1, i + (e.key === 'ArrowDown' ? 1 : -1)));
    if (shown[n]) {
      setSel(shown[n].id);
      tableRef.current?.querySelector(`tr[data-id="${CSS.escape(shown[n].id)}"]`)?.scrollIntoView({ block: 'nearest' });
    }
  };

  if (!status) return <div className="ov-boot" />;
  if (!unlocked) {
    return (
      <LockScreen t={t} tErr={tErr} locale={locale} status={status} note={lockNote} lang={lang} setLang={setLang}
        onDone={async () => { setView('all'); setQ(''); await refreshStatus(); }} />
    );
  }

  const count = (v: View) => filterItems(items, v, '').length;
  const viewTitle = view === 'all' ? t('view.all') : view === 'favourites' ? t('view.favourites') : view === 'logins' ? t('view.logins') : view === 'notes' ? t('view.notes')
    : view === 'totp' ? t('view.totp') : view === 'nofolder' ? t('view.nofolder') : view === 'generator' ? t('view.generator') : view === 'report' ? t('view.report')
    : view.startsWith('folder:') ? t('folderView', { f: view.slice(7) }) : t('tagView', { t: view.slice(4) });
  const go = (v: View) => { setView(v); setMenu(null); };
  const openItem = (id: string) => { setView('all'); setQ(''); setSel(id); };

  const table = (
    <table className="ou-table ov-items">
      <colgroup><col className="ov-c-fav" /><col /><col className="ov-c-user" /><col className="ov-c-url" /><col className="ov-c-folder" /><col className="ov-c-score" /><col className="ov-c-date" /></colgroup>
      <thead><tr>
        <th aria-label={t('col.favourite')}><Ic name="star" /></th>
        <SortTh k="title" sort={sort} setSort={setSort}>{t('col.title')}</SortTh>
        <SortTh k="username" sort={sort} setSort={setSort}>{t('col.username')}</SortTh>
        <SortTh k="url" sort={sort} setSort={setSort}>{t('col.url')}</SortTh>
        <SortTh k="folder" sort={sort} setSort={setSort}>{t('col.folder')}</SortTh>
        <SortTh k="score" sort={sort} setSort={setSort}>{t('col.strength')}</SortTh>
        <SortTh k="updated" sort={sort} setSort={setSort}>{t('col.updated')}</SortTh>
      </tr></thead>
      <tbody>
        {shown.map((it) => (
          <tr key={it.id} data-id={it.id} aria-selected={it.id === sel} onClick={() => setSel(it.id)} onDoubleClick={() => void edit(it.id)}
            onContextMenu={(e) => { e.preventDefault(); setSel(it.id); setMenu({ x: e.clientX, y: e.clientY, it }); }}>
            <td className="ov-fav-cell">
              <button className={`ov-fav${it.favourite ? ' ov-on' : ''}`} aria-pressed={it.favourite} aria-label={t(it.favourite ? 'unfavourite' : 'favourite')} title={t(it.favourite ? 'unfavourite' : 'favourite')}
                onClick={(e) => { e.stopPropagation(); void toggleFav(it); }}><Ic name="star" /></button>
            </td>
            <td title={it.title}><span className={`ov-kind ov-k-${it.kind}`}><Ic name={it.kind === 'note' ? 'note' : 'key'} /></span>{it.title}{it.has_totp && <span className="ov-mini" title={t('hasTotp')}>2FA</span>}</td>
            <td title={it.username}>{it.username || <span className="ov-muted">–</span>}</td>
            <td title={it.url}>{it.url ? hostOf(it.url) : <span className="ov-muted">–</span>}</td>
            <td title={it.folder}>{it.folder || <span className="ov-muted">–</span>}</td>
            <td>{it.kind === 'login' && it.has_password ? <ScoreBadge t={t} score={it.score} /> : <span className="ov-muted">–</span>}</td>
            <td title={fmtDate(it.updated, locale)}>{fmtDay(it.updated, locale)}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );

  let main: React.ReactNode;
  if (view === 'generator') main = <GeneratorView t={t} tErr={tErr} locale={locale} notify={toast} onUse={(password) => setDlg({ k: 'item', edit: null, kind: 'login', password })} onCopied={() => void refreshStatus()} />;
  else if (view === 'report') main = <ReportView t={t} tErr={tErr} locale={locale} open={openItem} />;
  else if (view === 'totp') main = <TotpView t={t} codes={codes} copy={(id) => void copy(id, 'totp_code')} select={setSel} sel={sel} />;
  else {
    main = (
      <div className="ou-panel-body ov-tablewrap" ref={tableRef} tabIndex={0} onKeyDown={onTableKey} aria-label={viewTitle}>
        {!list ? <div className="ou-empty"><span className="ou-spinner" /></div> : !shown.length ? (
          <div className="ou-empty">
            <Ic name={view === 'favourites' ? 'star' : 'key'} />
            <b>{q ? t('noMatch') : items.length ? t('emptyView') : t('emptyVault')}</b>
            {!items.length && !q && <span>{t('emptyVaultHint')}</span>}
            {!q && (
              <div className="ov-empty-actions">
                <button className="ou-btn ou-primary" onClick={() => setDlg({ k: 'item', edit: null, kind: view === 'notes' ? 'note' : 'login' })}><Ic name="plus" />{view === 'notes' ? t('newNote') : t('newLogin')}</button>
                {!items.length && <button className="ou-btn" onClick={() => setDlg({ k: 'import' })}><Ic name="download" />{t('import')}</button>}
              </div>
            )}
          </div>
        ) : table}
      </div>
    );
  }

  const details = selected && detail && detail.id === sel && view !== 'generator' && view !== 'report'
    ? <ItemDetails key={detail.id} t={t} tErr={tErr} locale={locale} d={detail} code={codes.find((c) => c.id === detail.id) ?? null} copy={copy} notify={toast}
        onEdit={() => setDlg({ k: 'item', edit: detail, kind: detail.kind })} onFav={() => void toggleFav(detail)} onDelete={() => remove(detail)}
        onMove={() => setDlg({ k: 'move', ids: [detail.id], folder: detail.folder })} />
    : <p className="ov-side-note ov-pad">{view === 'generator' ? t('generatorSide') : view === 'report' ? t('reportSide') : t('selectItem')}</p>;

  const navs: { v: View; icon: string }[] = [
    { v: 'all', icon: 'apps' }, { v: 'favourites', icon: 'star' }, { v: 'logins', icon: 'key' }, { v: 'notes', icon: 'note' }, { v: 'totp', icon: 'clock' },
  ];
  const lockIn = status.lock_in_ms ?? 0;

  return (
    <div className="ou-app ov-app">
      <div className="ou-toolbar ov-toolbar" role="toolbar" aria-label="OpenVault">
        <Brand />
        <span className="ou-sep" />
        <div className="ou-search ov-search">
          <Ic name="search" />
          <input ref={searchRef} className="ou-input" type="search" aria-label={t('search')} placeholder={t('searchPlaceholder')} value={q} spellCheck={false}
            onChange={(e) => { setQ(e.target.value); if (!listView) setView('all'); }}
            onKeyDown={(e) => { if (e.key === 'Escape') setQ(''); if (e.key === 'Enter' && shown[0]) { setSel(shown[0].id); tableRef.current?.focus(); } }} />
          <kbd>Ctrl F</kbd>
        </div>
        <span className="ou-sep" />
        <button className="ou-btn ou-primary" title={`${t('newLogin')} (Ctrl+N)`} aria-label={t('newLogin')} onClick={() => setDlg({ k: 'item', edit: null, kind: 'login' })}><Ic name="plus" /><span>{t('newLogin')}</span></button>
        <button className="ou-btn" title={`${t('newNote')} (Ctrl+Shift+N)`} aria-label={t('newNote')} onClick={() => setDlg({ k: 'item', edit: null, kind: 'note' })}><Ic name="note" /><span>{t('newNote')}</span></button>
        <button className="ou-btn" title={`${t('view.generator')} (Ctrl+G)`} aria-label={t('view.generator')} onClick={() => go('generator')}><Ic name="dice" /><span>{t('view.generator')}</span></button>
        <span className="ou-grow" />
        <button className="ou-btn" title={t('import')} aria-label={t('import')} onClick={() => setDlg({ k: 'import' })}><Ic name="download" /><span>{t('import')}</span></button>
        <button className="ou-btn" title={t('exportBackup')} aria-label={t('exportBackup')} onClick={() => setDlg({ k: 'export' })}><Ic name="open" /><span>{t('exportBackup')}</span></button>
        <button className="ou-icon-btn" aria-label={t('settings')} title={t('settings')} onClick={() => setDlg({ k: 'settings' })}><Ic name="gear" /></button>
        <button className="ou-btn ov-lockbtn" title={`${t('lock')} (Ctrl+L)`} aria-label={t('lock')} onClick={() => void lock()}><Ic name="lock" /><span>{t('lock')}</span></button>
      </div>
      <div className="ou-workspace">
        <aside className="ou-panel ou-side" style={{ flex: `0 0 ${sideW}px` }}>
          <div className="ou-panel-body">
            <nav className="ou-nav" aria-label={t('navigation')}>
              <h4>{t('nav.vault')}</h4>
              {navs.map((n) => (
                <button key={n.v} aria-current={view === n.v ? 'page' : undefined} onClick={() => go(n.v)}>
                  <Ic name={n.icon} /><span className="ou-trunc">{t(`view.${n.v}` as Key)}</span>
                  {list && <span className="ou-count">{fmtNumber(count(n.v), locale)}</span>}
                </button>
              ))}
              <h4 className="ov-navhead">{t('nav.folders')}<button className="ov-navadd" aria-label={t('newFolder')} title={t('newFolder')} onClick={() => setDlg({ k: 'folder', rename: null })}><Ic name="plus" /></button></h4>
              <button aria-current={view === 'nofolder' ? 'page' : undefined} onClick={() => go('nofolder')}>
                <Ic name="folder" /><span className="ou-trunc">{t('view.nofolder')}</span>{list && <span className="ou-count">{fmtNumber(count('nofolder'), locale)}</span>}
              </button>
              {(list?.folders ?? []).map((f) => (
                <button key={f.name} className="ov-folder" aria-current={view === `folder:${f.name}` ? 'page' : undefined} onClick={() => go(`folder:${f.name}`)}
                  onContextMenu={(e) => { e.preventDefault(); setMenu({ x: e.clientX, y: e.clientY, folder: f.name }); }}>
                  <Ic name="folder" /><span className="ou-trunc">{f.name}</span><span className="ou-count">{fmtNumber(f.count, locale)}</span>
                </button>
              ))}
              {(list?.tags.length ?? 0) > 0 && <h4>{t('nav.tags')}</h4>}
              {(list?.tags ?? []).map((x) => (
                <button key={x.name} aria-current={view === `tag:${x.name}` ? 'page' : undefined} onClick={() => go(`tag:${x.name}`)}>
                  <Ic name="tag" /><span className="ou-trunc">{x.name}</span><span className="ou-count">{fmtNumber(x.count, locale)}</span>
                </button>
              ))}
              <h4>{t('nav.tools')}</h4>
              <button aria-current={view === 'generator' ? 'page' : undefined} onClick={() => go('generator')}><Ic name="dice" /><span className="ou-trunc">{t('view.generator')}</span></button>
              <button aria-current={view === 'report' ? 'page' : undefined} onClick={() => go('report')}><Ic name="shield" /><span className="ou-trunc">{t('view.report')}</span></button>
            </nav>
          </div>
        </aside>
        <div {...sideHandle} aria-label={t('resizeNav')} />
        <main className="ou-panel ov-main">
          <div className="ov-head">
            <div className="ov-head-text">
              <b>{viewTitle}</b>
              <span>{listView || view === 'totp' ? t('countOf', { n: fmtNumber(view === 'totp' ? codes.length : shown.length, locale) }) : view === 'generator' ? t('generatorSub') : t('reportSub')}</span>
            </div>
            {view.startsWith('folder:') && (
              <>
                <button className="ou-btn" onClick={() => setDlg({ k: 'folder', rename: view.slice(7) })}><Ic name="pencil" />{t('renameFolder')}</button>
                <button className="ou-btn" onClick={() => deleteFolder(view.slice(7))}><Ic name="trash" />{t('deleteFolder')}</button>
              </>
            )}
          </div>
          {main}
          <Toasts items={toasts} dismiss={(id) => setToasts((l) => l.filter((x) => x.id !== id))} closeLabel={t('close')} />
        </main>
        <div {...detHandle} aria-label={t('resizeDetails')} />
        <aside className="ou-panel ov-details" style={{ flex: `0 0 ${detW}px` }} aria-label={t('details')}>
          <div className="ou-panel-head">{t('details')}</div>
          <div className="ou-panel-body ov-details-scroll">{details}</div>
        </aside>
      </div>
      <footer className="ou-statusbar">
        <span className="ov-sb-item"><span className="ou-dot ou-ok" />{t('sbUnlocked')}</span>
        <span className="ov-sb-item">{t('sbItems', { n: fmtNumber(items.length, locale) })}</span>
        <span className="ov-sb-item" data-testid="lock-in">{t('sbLockIn', { d: fmtCountdown(lockIn) })}</span>
        {status.clipboard_in_ms != null && <span className="ov-sb-item ov-warn" data-testid="clip-in">{t('sbClipboard', { n: Math.ceil(status.clipboard_in_ms / 1000) })}</span>}
        <span className="ou-grow" />
        <span className="ov-sb-item ov-warn">{t('prototype')}</span>
        {status.kdf && <span className="ov-sb-item" title={t('kdfExplain')}>{t('sbKdf', { m: mib(status.kdf.m_kib), t: status.kdf.t })}</span>}
        <span className="ov-sb-path" title={status.path}><bdi>{status.path}</bdi></span>
      </footer>
      {menu && 'it' in menu && (
        <div className="ou-menu ov-menu" role="menu" style={{ left: Math.min(menu.x, window.innerWidth - 250), top: Math.min(menu.y, window.innerHeight - 300) }} onClick={(e) => e.stopPropagation()}>
          <button role="menuitem" disabled={!menu.it.username} onClick={() => { setMenu(null); void copy(menu.it.id, 'username'); }}>{t('copyUsername')}<kbd>Ctrl+B</kbd></button>
          <button role="menuitem" disabled={!menu.it.has_password} onClick={() => { setMenu(null); void copy(menu.it.id, 'password'); }}>{t('copyPassword')}<kbd>Ctrl+C</kbd></button>
          <button role="menuitem" disabled={!menu.it.has_totp} onClick={() => { setMenu(null); void copy(menu.it.id, 'totp_code'); }}>{t('copyTotp')}<kbd>Ctrl+T</kbd></button>
          <hr />
          <button role="menuitem" onClick={() => { setMenu(null); void toggleFav(menu.it); }}>{t(menu.it.favourite ? 'unfavourite' : 'favourite')}<kbd>Ctrl+D</kbd></button>
          <button role="menuitem" onClick={() => { setMenu(null); setDlg({ k: 'move', ids: [menu.it.id], folder: menu.it.folder }); }}>{t('moveTo')}…</button>
          <button role="menuitem" onClick={() => { setMenu(null); void edit(menu.it.id); }}>{t('edit')}…<kbd>F2</kbd></button>
          <button role="menuitem" onClick={() => { setMenu(null); remove(menu.it); }}>{t('delete')}…<kbd>Del</kbd></button>
        </div>
      )}
      {menu && 'folder' in menu && (
        <div className="ou-menu ov-menu" role="menu" style={{ left: Math.min(menu.x, window.innerWidth - 250), top: Math.min(menu.y, window.innerHeight - 120) }} onClick={(e) => e.stopPropagation()}>
          <button role="menuitem" onClick={() => { setMenu(null); setDlg({ k: 'folder', rename: menu.folder }); }}>{t('renameFolder')}…</button>
          <button role="menuitem" onClick={() => { setMenu(null); deleteFolder(menu.folder); }}>{t('deleteFolder')}…</button>
        </div>
      )}
      {dlg?.k === 'item' && (
        <ItemDialog t={t} tErr={tErr} locale={locale} edit={dlg.edit} kind={dlg.kind} password={dlg.password} folders={(list?.folders ?? []).map((f) => f.name)} tags={(list?.tags ?? []).map((x) => x.name)}
          defaultFolder={view.startsWith('folder:') ? view.slice(7) : ''} onClose={() => setDlg(null)}
          onSaved={(id, title) => { setDlg(null); toast('ok', t('saved', { n: title })); if (!listView) setView('all'); setSel(id); void reload(id); }} />
      )}
      {dlg?.k === 'settings' && (
        <SettingsDialog t={t} tErr={tErr} locale={locale} lang={lang} setLang={setLang} theme={theme} setTheme={setTheme} status={status} notify={toast}
          onClose={() => { setDlg(null); void refreshStatus(); }} />
      )}
      {dlg?.k === 'import' && <ImportDialog t={t} tErr={tErr} locale={locale} onClose={() => setDlg(null)} onImported={(n, p) => { setDlg(null); toast('warn', t('importDone', { n }), t('deleteCsvHint', { p }), true); void reload(); }} />}
      {dlg?.k === 'export' && <ExportDialog t={t} tErr={tErr} locale={locale} notify={toast} onClose={() => setDlg(null)} />}
      {dlg?.k === 'folder' && (
        <FolderDialog t={t} tErr={tErr} rename={dlg.rename} onClose={() => setDlg(null)}
          onDone={(name) => { setDlg(null); if (dlg.rename && view === `folder:${dlg.rename}`) setView(`folder:${name}`); void reload(); }} />
      )}
      {dlg?.k === 'move' && <MoveDialog t={t} tErr={tErr} ids={dlg.ids} folder={dlg.folder} folders={(list?.folders ?? []).map((f) => f.name)} onClose={() => setDlg(null)} onDone={() => { setDlg(null); void reload(); }} />}
      <Confirm spec={confirm} cancelLabel={t('cancel')} onClose={() => setConfirm(null)} />
    </div>
  );
}

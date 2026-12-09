import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { Icon, Toasts, useSplitter, type Toast } from '@openui/react';
import { api, isDesktop, type Category, type Defaults, type Entry, type Inventory, type Item, type Source, type State } from './api';
import { DataTable, Menubar, MenuList, Modal, type Col, type Menu, type MenuItem } from './components';
import { initialLang, translate, type Key, type Lang } from './i18n';
import { CATEGORIES, STATES, countBy, entryTone, exportName, filterEntries, filterItems, fmtDateTime, fmtInt, joinPath, primarySource, stateTone } from './model';

type Tr = (k: Key, v?: Record<string, string | number>) => string;
type Theme = 'system' | 'light' | 'dark';
type EntryRow = Entry & { id: string };

const errText = (e: unknown) => String((e as Error)?.message ?? e);

function applyTheme(theme: Theme) {
  if (theme === 'system') document.documentElement.removeAttribute('data-theme');
  else document.documentElement.setAttribute('data-theme', theme);
}

function Brand() {
  return (
    <div className="op-brand">
      <svg viewBox="0 0 18 18" aria-hidden="true"><rect x="1" y="1" width="16" height="16" rx="3.5" fill="var(--ou-accent)" /><path d="M9 3.6 4.6 5.3v3.2c0 2.9 1.9 5 4.4 5.9 2.5-.9 4.4-3 4.4-5.9V5.3z" fill="none" stroke="var(--ou-accent-text)" strokeWidth="1.3" strokeLinejoin="round" /><circle cx="9" cy="8.2" r="1.2" fill="var(--ou-accent-text)" /><path d="M8.4 8.8h1.2l.3 2.6H8.1z" fill="var(--ou-accent-text)" /></svg>
      OpenPrivacy
    </div>
  );
}

function StateBadge({ s, t }: { s: State; t: Tr }) {
  return <span className={`ou-badge ${stateTone(s)}`} data-state={s}>{t(`state.${s}` as Key)}</span>;
}

function Inspector({ item, t }: { item: Item; t: Tr }) {
  return (
    <div className="op-insp">
      <div className="op-insp-head">
        <b>{item.title}</b>
        <div className="op-insp-tags">
          <StateBadge s={item.state} t={t} />
          {item.platform === 'linux' && <span className="ou-badge">{t('linuxTag')}</span>}
        </div>
        <span className="op-insp-value">{item.value}</span>
      </div>
      {item.note && <div className="ou-inline-msg op-insp-note"><Icon name="alert" /><span><b>{t('note')}:</b> {item.note}</span></div>}
      <section><h4>{t('meaning')}</h4><p>{item.meaning}</p></section>
      <section><h4>{item.platform === 'windows' ? t('changeWin') : t('change')}</h4><p data-change>{item.change}</p></section>
      <section>
        <h4>{t('sources')}</h4>
        <table className="ou-table op-sources">
          <thead><tr><th>{t('colLocation')}</th><th>{t('colRaw')}</th></tr></thead>
          <tbody>
            {item.sources.map((s, i) => (
              <tr key={i} data-status={s.status}>
                <td><code className="ou-mono">{s.name === '*' ? s.location : `${s.location}\\${s.name}`}</code></td>
                <td>{s.raw ? <code className="ou-mono">{s.raw}</code> : <span className="ou-muted">{s.detail ?? t(`read.${s.status}` as Key)}</span>}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </section>
    </div>
  );
}

export function App() {
  const [lang, setLang] = useState<Lang>(initialLang);
  const [theme, setTheme] = useState<Theme>(() => (localStorage.getItem('openprivacy.theme') as Theme) ?? 'system');
  const t = useCallback<Tr>((k, v) => translate(lang, k, v), [lang]);
  const [src, setSrc] = useState<Source>({ example: false, fixture: null });
  const [inv, setInv] = useState<Inventory | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [defaults, setDefaults] = useState<Defaults | null>(null);
  const [cat, setCat] = useState<Category | 'all'>('all');
  const [stateFilter, setStateFilter] = useState<State | 'all'>('all');
  const [q, setQ] = useState('');
  const [sel, setSel] = useState<string | null>(null);
  const [entrySel, setEntrySel] = useState<string | null>(null);
  const [entryQ, setEntryQ] = useState('');
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [exp, setExp] = useState<{ format: 'json' | 'html'; path: string; overwrite: boolean; busy: boolean; done: { path: string; bytes: number } | null; err: string | null } | null>(null);
  const [about, setAbout] = useState(false);
  const [ctx, setCtx] = useState<{ x: number; y: number; items: MenuItem[] } | null>(null);
  const [sideW, sideHandle] = useSplitter(200, 160, 360, 'before', 'openprivacy.sideWidth');
  const [insW, insHandle] = useSplitter(Math.round(Math.min(560, Math.max(360, window.innerWidth * 0.27))), 300, 900, 'after', 'openprivacy.inspectorWidth');
  const searchRef = useRef<HTMLInputElement>(null);

  const toast = useCallback((x: Omit<Toast, 'id'>) => {
    const id = Date.now() + Math.random();
    setToasts((l) => [...l.slice(-2), { ...x, id }]);
    setTimeout(() => setToasts((l) => l.filter((y) => y.id !== id)), x.kind === 'error' ? 9000 : 4000);
  }, []);

  const load = useCallback(async (s: Source, l: Lang, notify = false) => {
    setLoading(true);
    try {
      const r = await api.inventory(l, s);
      setInv(r);
      setError(null);
      setSel((cur) => (cur && r.items.some((i) => i.id === cur) ? cur : r.items[0]?.id ?? null));
      if (notify) toast({ kind: 'ok', title: t('refreshed') });
    } catch (e) {
      setError(errText(e));
    } finally {
      setLoading(false);
    }
  }, [t, toast]);

  useEffect(() => { api.defaults().then(setDefaults).catch((e) => setError(errText(e))); }, []);
  useEffect(() => { void load(src, lang); }, [src, lang]);
  useEffect(() => { applyTheme(theme); localStorage.setItem('openprivacy.theme', theme); }, [theme]);
  useEffect(() => { document.documentElement.lang = lang; localStorage.setItem('openprivacy.lang', lang); }, [lang]);
  useEffect(() => { setEntrySel(null); setEntryQ(''); }, [sel]);

  const items = inv?.items ?? [];
  const shown = useMemo(() => filterItems(items, cat, stateFilter, q), [items, cat, stateFilter, q]);
  const counts = useMemo(() => countBy(items), [items]);
  const item = items.find((i) => i.id === sel) ?? null;
  const entries: EntryRow[] = useMemo(() => (item ? filterEntries(item.entries, entryQ).map((e) => ({ ...e, id: String(item.entries.indexOf(e)) })) : []), [item, entryQ]);
  const totalEntries = items.reduce((s, i) => s + i.entries.length, 0);

  const openExport = (format: 'json' | 'html') => {
    const dir = defaults?.exports ?? '';
    setExp({ format, path: dir ? joinPath(dir, exportName(Math.floor(Date.now() / 1000), format)) : '', overwrite: false, busy: false, done: null, err: null });
  };
  const runExport = async () => {
    if (!exp) return;
    setExp({ ...exp, busy: true, err: null });
    try {
      const r = await api.exportReport(lang, src, exp.format, exp.path.trim() || null, exp.overwrite);
      setExp({ ...exp, busy: false, done: { path: r.path, bytes: r.bytes }, err: null });
      toast({ kind: 'ok', title: t('exported'), text: r.path });
    } catch (e) {
      setExp({ ...exp, busy: false, err: errText(e) });
    }
  };
  const browseExport = async () => {
    if (!exp) return;
    try {
      const p = await api.pickSave(exp.path.split(/[\\/]/).pop() ?? exportName(Math.floor(Date.now() / 1000), exp.format), exp.format);
      if (p) setExp({ ...exp, path: p, overwrite: true, err: null });
    } catch (e) { setExp({ ...exp, err: errText(e) }); }
  };
  const openFixture = async () => {
    try {
      const p = await api.pickFixture();
      if (p) setSrc({ example: false, fixture: p });
    } catch (e) { toast({ kind: 'error', title: t('failed'), text: errText(e) }); }
  };
  const copy = (text: string) => { void navigator.clipboard?.writeText(text).then(() => toast({ kind: 'info', title: t('copied') }), () => {}); };

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (document.querySelector('dialog[open]')) return;
      if (e.key === 'F5') { e.preventDefault(); void load(src, lang, true); }
      else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'f') { e.preventDefault(); searchRef.current?.focus(); }
      else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'e') { e.preventDefault(); openExport('html'); }
      else if ((e.ctrlKey || e.metaKey) && /^[0-8]$/.test(e.key)) { e.preventDefault(); const n = Number(e.key); setCat(n === 0 ? 'all' : CATEGORIES[n - 1] ?? 'all'); }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  });

  const srcKey = src.fixture ? 'fixture' : src.example ? 'example' : 'live';
  const menus: Menu[] = [
    { label: t('menu.file'), items: [
      { id: 'refresh', label: t('refresh'), kbd: 'F5', onClick: () => void load(src, lang, true) },
      { sep: true },
      { id: 'export-json', label: t('exportJson'), onClick: () => openExport('json') },
      { id: 'export-html', label: t('exportHtml'), kbd: 'Ctrl+E', onClick: () => openExport('html') },
      { sep: true },
      { id: 'src-live', label: t('data.live'), checked: srcKey === 'live', onClick: () => setSrc({ example: false, fixture: null }) },
      { id: 'src-example', label: t('data.example'), checked: srcKey === 'example', onClick: () => setSrc({ example: true, fixture: null }) },
      { id: 'open-fixture', label: t('openFixture'), disabled: !isDesktop(), onClick: () => void openFixture() },
    ] },
    { label: t('menu.view'), items: [
      ...(['system', 'light', 'dark'] as Theme[]).map((x) => ({ id: `theme-${x}`, label: t(`theme.${x}` as Key), checked: theme === x, onClick: () => setTheme(x) })),
      { sep: true },
      ...(['en', 'de'] as Lang[]).map((x) => ({ id: `lang-${x}`, label: t(`lang.${x}` as Key), checked: lang === x, onClick: () => setLang(x) })),
    ] },
    { label: t('menu.help'), items: [{ id: 'about', label: t('about'), onClick: () => setAbout(true) }] },
  ];

  const itemCols: Col<Item>[] = [
    { key: 'title', label: t('colSetting'), width: 270, render: (i) => i.title, title: (i) => i.title, sort: (i) => i.title.toLowerCase() },
    { key: 'state', label: t('colState'), width: 100, render: (i) => <StateBadge s={i.state} t={t} />, sort: (i) => STATES.indexOf(i.state) },
    { key: 'value', label: t('colValue'), width: 230, render: (i) => i.value, title: (i) => i.value, sort: (i) => i.value.toLowerCase() },
    { key: 'source', label: t('colSource'), min: 110, render: (i) => <span className="ou-mono op-path">{primarySource(i)}</span>, title: (i) => primarySource(i) },
  ];
  const entryCols: Col<EntryRow>[] = [
    { key: 'name', label: t('colName'), min: 140, render: (e) => e.name, title: (e) => e.name, sort: (e) => e.name.toLowerCase() },
    { key: 'state', label: t('colState'), width: 96, render: (e) => <span className={`ou-badge ${entryTone(e.state)}`}>{t(`entry.${e.state}` as Key)}</span>, sort: (e) => e.state },
    { key: 'value', label: t('colValue'), width: 220, render: (e) => <span className="ou-mono">{e.value}</span>, title: (e) => e.value },
    { key: 'last', label: t('colLastUsed'), width: 140, render: (e) => fmtDateTime(e.last_used, lang), sort: (e) => e.last_used },
    { key: 'detail', label: t('colDetail'), min: 110, render: (e) => e.detail ?? '', title: (e) => `${e.location}${e.detail ? `\n${e.detail}` : ''}` },
  ];

  const itemMenu = (i: Item, x: number, y: number) => setCtx({ x, y, items: [
    { id: 'copy-value', label: t('copyValue'), onClick: () => copy(i.value) },
    { id: 'copy-location', label: t('copyLocation'), onClick: () => copy(primarySource(i)) },
  ] });
  const entryMenu = (e: EntryRow, x: number, y: number) => setCtx({ x, y, items: [
    { id: 'copy-value', label: t('copyValue'), onClick: () => copy(e.value) },
    { id: 'copy-location', label: t('copyLocation'), onClick: () => copy(e.location) },
  ] });

  const toastsNode = <Toasts items={toasts} dismiss={(id) => setToasts((l) => l.filter((x) => x.id !== id))} />;

  return (
    <div className="ou-app op-app">
      <Menubar menus={menus} />
      <div className="ou-toolbar op-toolbar" role="toolbar" aria-label="OpenPrivacy">
        <Brand />
        <span className="ou-sep" />
        <button className="ou-btn" data-act="refresh" onClick={() => void load(src, lang, true)} disabled={loading} title="F5"><Icon name="refresh" />{t('refresh')}</button>
        <button className="ou-btn" data-act="export" onClick={() => openExport('html')} disabled={!inv} title="Ctrl+E"><Icon name="download" />{t('export')}</button>
        <span className="ou-sep" />
        <label className="op-data">
          <span>{t('data')}</span>
          <select className="ou-select" aria-label={t('data')} value={srcKey} onChange={(e) => setSrc({ example: e.target.value === 'example', fixture: e.target.value === 'fixture' ? src.fixture : null })}>
            <option value="live">{t('data.live')}</option>
            <option value="example">{t('data.example')}</option>
            {src.fixture && <option value="fixture">{t('data.fixture')}</option>}
          </select>
        </label>
        <span className="ou-grow" />
        <label className="ou-search op-search">
          <Icon name="search" />
          <input ref={searchRef} className="ou-input" type="search" aria-label={t('search')} placeholder={t('searchShort')} value={q} onChange={(e) => setQ(e.target.value)} />
          <kbd>Ctrl+F</kbd>
        </label>
        <select className="ou-select op-statefilter" aria-label={t('filterState')} value={stateFilter} onChange={(e) => setStateFilter(e.target.value as State | 'all')}>
          <option value="all">{t('allStates')}</option>
          {STATES.map((s) => <option key={s} value={s}>{t(`state.${s}` as Key)}</option>)}
        </select>
      </div>
      <div className="op-banner">
        <div className="op-ro" data-banner="read-only"><Icon name="shield" /><span>{inv?.read_only ?? t('aboutNone')}</span></div>
        {inv?.notice && (
          <div className="ou-inline-msg ou-warn op-msg" data-banner="notice" role="status">
            <Icon name="alert" /><span>{inv.notice}</span>
            <button className="ou-btn" data-act="show-example" onClick={() => setSrc({ example: true, fixture: null })}>{t('showExample')}</button>
          </div>
        )}
        {inv?.origin === 'fixture' && (
          <div className="ou-inline-msg ou-warn op-msg" data-banner="fixture" role="status">
            <Icon name="alert" /><span>{t('fixtureTag')}: {inv.fixture}</span>
            <button className="ou-btn" data-act="back-live" onClick={() => setSrc({ example: false, fixture: null })}>{t('backToLive')}</button>
          </div>
        )}
        {error && <div className="ou-inline-msg ou-error op-msg" role="alert"><Icon name="alert" /><span>{error}</span></div>}
      </div>
      <div className="ou-workspace">
        <aside className="ou-panel ou-side" style={{ flex: `0 0 ${sideW}px` }}>
          <div className="ou-panel-body">
            <nav className="ou-nav op-nav" aria-label={t('categories')}>
              <button data-cat="all" aria-current={cat === 'all' ? 'page' : undefined} onClick={() => setCat('all')} title="Ctrl+0"><Icon name="apps" /><span>{t('cat.all')}</span><span className="ou-count">{counts.all}</span></button>
              <h4>{t('categories')}</h4>
              {CATEGORIES.map((c, i) => (
                <button key={c} data-cat={c} aria-current={cat === c ? 'page' : undefined} onClick={() => setCat(c)} title={`Ctrl+${i + 1}`} disabled={!counts[c]}>
                  <span>{t(`cat.${c}` as Key)}</span><span className="ou-count">{counts[c] ?? 0}</span>
                </button>
              ))}
            </nav>
          </div>
        </aside>
        <div {...sideHandle} aria-label="Resize categories" />
        <main className="ou-panel op-main">
          {!inv && loading ? <div className="ou-empty"><span className="ou-spinner" /><b>{t('loading')}</b></div> : (
            <>
              <div className="op-items">
                <DataTable label={t('items')} cols={itemCols} rows={shown} sel={sel} onSelect={setSel} onContext={itemMenu} empty={items.length ? t('noMatches') : t('noItems')} className="op-itemtable" />
              </div>
              <div className="op-entries" aria-label={t('entries')}>
                <div className="op-sub">
                  <b>{item ? t('entriesOf', { n: fmtInt(item.entries.length, lang), item: item.title }) : t('entries')}</b>
                  <span className="ou-grow" />
                  <input className="ou-input op-entryfilter" type="search" aria-label={t('filterEntries')} placeholder={t('filterEntries')} value={entryQ} onChange={(e) => setEntryQ(e.target.value)} disabled={!item?.entries.length} />
                </div>
                <DataTable label={t('entries')} cols={entryCols} rows={entries} sel={entrySel} onSelect={setEntrySel} onContext={entryMenu}
                  empty={item?.entries.length ? t('noMatches') : t('noEntries')} className="op-entrytable" />
              </div>
            </>
          )}
          {toastsNode}
        </main>
        <div {...insHandle} aria-label="Resize details" />
        <aside className="ou-panel op-inspector" style={{ flex: `0 0 ${insW}px` }} aria-label={t('details')}>
          <div className="ou-panel-head">{t('details')}</div>
          <div className="ou-panel-body">{item ? <Inspector item={item} t={t} /> : <p className="op-side-note">{t('selectItem')}</p>}</div>
        </aside>
      </div>
      <footer className="ou-statusbar">
        <span data-sb="platform">{t('sbPlatform', { p: t(`platform.${inv?.platform ?? 'none'}` as Key) })}</span>
        <span data-sb="origin" className={inv?.origin === 'fixture' ? 'op-sb-fixture' : ''}>{t('sbOrigin', { o: t(`origin.${inv?.origin ?? 'live'}` as Key) })}</span>
        {inv && <span data-sb="time">{t('sbRead', { t: fmtDateTime(inv.collected_at, lang) })}</span>}
        <span data-sb="count">{t('sbCount', { n: fmtInt(items.length, lang), e: fmtInt(totalEntries, lang) })}</span>
        <span className="ou-grow" />
        {loading && <span className="ou-spinner op-sb-spin" aria-label={t('loading')} />}
        <span className="op-sb-ro"><Icon name="shield" />{t('readOnly')}</span>
      </footer>
      {ctx && <MenuList items={ctx.items} x={ctx.x} y={ctx.y} label={t('copyValue')} onClose={() => setCtx(null)} />}
      {exp && (
        <Modal id="export" title={t('exportTitle')} onClose={() => setExp(null)} className="op-export"
          footer={exp.done ? <button className="ou-btn ou-primary" autoFocus onClick={() => setExp(null)}>{t('close')}</button> : <>
            <button className="ou-btn" onClick={() => setExp(null)}>{t('cancel')}</button>
            <button className="ou-btn ou-primary" disabled={exp.busy || !exp.path.trim()} onClick={() => void runExport()}>{t('save')}</button>
          </>}>
          {exp.done ? (
            <div className="op-export-done">
              <div className="ou-inline-msg ou-ok"><Icon name="check" /><span>{t('exported')} · {t('bytes', { n: fmtInt(exp.done.bytes, lang) })}</span></div>
              <span className="op-label">{t('exportedTo')}</span>
              <code className="ou-mono op-export-path">{exp.done.path}</code>
            </div>
          ) : (
            <div className="op-form">
              <div className="op-field">
                <span className="op-label">{t('format')}</span>
                <div className="op-radios" role="radiogroup" aria-label={t('format')}>
                  {(['html', 'json'] as const).map((f) => (
                    <label key={f} className="ou-check"><input type="radio" name="fmt" value={f} checked={exp.format === f}
                      onChange={() => setExp({ ...exp, format: f, path: exp.path.replace(/\.(json|html)$/i, `.${f}`) })} />{f.toUpperCase()}</label>
                  ))}
                </div>
              </div>
              <div className="op-field">
                <label className="op-label" htmlFor="exp-path">{t('file')}</label>
                <div className="op-pathrow">
                  <input id="exp-path" className="ou-input ou-mono" value={exp.path} spellCheck={false} onChange={(e) => setExp({ ...exp, path: e.target.value, overwrite: false })} />
                  <button className="ou-btn" disabled={!isDesktop()} title={isDesktop() ? '' : t('desktopOnly')} onClick={() => void browseExport()}>{t('browse')}</button>
                </div>
              </div>
              <p className="ou-hint">{t('exportHint')}</p>
              {exp.err && <div className="ou-inline-msg ou-error" role="alert"><Icon name="alert" /><span>{exp.err}</span></div>}
            </div>
          )}
        </Modal>
      )}
      {about && (
        <Modal id="about" title={t('about')} onClose={() => setAbout(false)} footer={<button className="ou-btn ou-primary" autoFocus onClick={() => setAbout(false)}>{t('close')}</button>}>
          <div className="op-about"><p>{t('aboutText', { v: defaults?.version ?? '' })}</p><p><b>{t('aboutNone')}</b></p></div>
        </Modal>
      )}
    </div>
  );
}

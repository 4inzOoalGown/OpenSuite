import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { api, isDesktop, onIndexProgress, type Hit, type Query, type ScanProgress, type SortKey, type Status, type WatchStatus } from './api';
import { LangCtx, errText, initialLang, translate, type Key, type Lang } from './i18n';
import { PAGE, contentLimits, dateRange, emptyQuery, formatClock, formatCount, formatSize, formatTime, hasContentTerm, pagesFor, parseExts, sizePresetOf, sizePresets, type DatePreset, type SizePreset } from './model';
import { Results, Snippet } from './Results';
import { Confirm, Icon, Toasts, useSplitter, type ConfirmSpec, type Toast } from './ui';

type Menu = { hit: Hit; x: number; y: number } | null;

function applyTheme(theme: string) {
  if (theme === 'system') document.documentElement.removeAttribute('data-theme');
  else document.documentElement.setAttribute('data-theme', theme);
}

export function App() {
  const [lang, setLang] = useState<Lang>(initialLang);
  const [theme, setTheme] = useState(() => localStorage.getItem('opensearch.theme') ?? 'system');
  const [scale, setScale] = useState(() => Number(localStorage.getItem('opensearch.scale')) || 100);
  const t = useCallback((k: Key, v?: Record<string, string | number>) => translate(lang, k, v), [lang]);
  const locale = lang === 'de' ? 'de-CH' : 'en-GB';
  const [status, setStatus] = useState<Status | null>(null);
  const [loadErr, setLoadErr] = useState<string | null>(null);
  const [text, setText] = useState('');
  const [q, setQ] = useState<Query>(emptyQuery);
  const [extText, setExtText] = useState('');
  const [datePreset, setDatePreset] = useState<DatePreset>('any');
  const [total, setTotal] = useState(0);
  const [ms, setMs] = useState<number | null>(null);
  const [searchErr, setSearchErr] = useState<string | null>(null);
  const [pages, setPages] = useState<Map<number, Hit[]>>(new Map());
  const [sel, setSel] = useState(0);
  const [indexing, setIndexing] = useState<ScanProgress | null>(null);
  const [busyIndex, setBusyIndex] = useState(false);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [confirm, setConfirm] = useState<ConfirmSpec | null>(null);
  const [menu, setMenu] = useState<Menu>(null);
  const [newRoot, setNewRoot] = useState('');
  const [newExclude, setNewExclude] = useState('');
  const [saving, setSaving] = useState<string | null>(null);
  const [settings, setSettings] = useState(false);
  const [watch, setWatch] = useState<WatchStatus | null>(null);
  const [resetKey, setResetKey] = useState(0);
  const generation = useRef(-1);
  const lastStatus = useRef(0);
  const [sideW, sideHandle] = useSplitter(280, 200, 480, 'before', 'opensearch.sideWidth');
  const token = useRef(0);
  const inflight = useRef(new Set<number>());
  const searchRef = useRef<HTMLInputElement>(null);

  const toast = useCallback((x: Omit<Toast, 'id'>) => {
    const id = Date.now() + Math.random();
    setToasts((l) => [...l.slice(-2), { ...x, id }]);
    setTimeout(() => setToasts((l) => l.filter((y) => y.id !== id)), x.kind === 'error' ? 9000 : 4000);
  }, []);
  const fail = useCallback((e: unknown) => toast({ kind: 'error', title: t('failed'), text: errText(e) }), [t, toast]);

  const load = useCallback(async () => {
    try { setStatus(await api.status()); setLoadErr(null); } catch (e) { setLoadErr(errText(e)); }
  }, []);
  useEffect(() => { void load(); }, [load]);
  useEffect(() => { applyTheme(theme); localStorage.setItem('opensearch.theme', theme); }, [theme]);
  useEffect(() => { document.documentElement.lang = lang; localStorage.setItem('opensearch.lang', lang); }, [lang]);
  useEffect(() => {
    document.documentElement.style.zoom = scale === 100 ? '' : String(scale / 100);
    localStorage.setItem('opensearch.scale', String(scale));
  }, [scale]);
  useEffect(() => {
    let off = () => {};
    onIndexProgress(setIndexing).then((f) => (off = f));
    return () => off();
  }, []);

  const wantWatch = status?.settings.watch;
  useEffect(() => {
    if (wantWatch === undefined) return;
    (wantWatch ? api.watchStart() : api.watchStop()).then(setWatch, () => {});
  }, [wantWatch]);
  useEffect(() => {
    if (!wantWatch) return;
    const id = setInterval(() => {
      api.watchStatus().then((w) => {
        setWatch(w);
        if (generation.current >= 0 && w.generation !== generation.current) {
          setLive((x) => x + 1);
          if (Date.now() - lastStatus.current > 3000) { lastStatus.current = Date.now(); void load(); }
        }
        generation.current = w.generation;
      }, () => {});
    }, 1000);
    return () => clearInterval(id);
  }, [wantWatch, load]);

  useEffect(() => {
    const id = setTimeout(() => setQ((x) => (x.text === text ? x : { ...x, text })), 120);
    return () => clearTimeout(id);
  }, [text]);

  const [stamp, setStamp] = useState(0);
  const [live, setLive] = useState(0);
  const lastQuery = useRef<{ q: Query; stamp: number } | null>(null);
  useEffect(() => {
    const fresh = lastQuery.current?.q !== q || lastQuery.current?.stamp !== stamp;
    lastQuery.current = { q, stamp };
    const my = ++token.current;
    inflight.current.clear();
    api.search({ ...q, offset: 0, limit: PAGE }, false, true, my).then((r) => {
      if (my !== token.current) return;
      setTotal(r.total);
      setMs(r.ms);
      setPages(new Map([[0, r.hits]]));
      if (fresh) { setSel(0); setResetKey((k) => k + 1); } else setSel((x) => Math.min(x, Math.max(0, r.total - 1)));
      setSearchErr(null);
    }, (e) => {
      if (my !== token.current) return;
      const m = String((e as Error).message ?? e);
      if (m === 'cancelled') return;
      setSearchErr(errText(m));
      setTotal(0);
      setPages(new Map());
    });
  }, [q, stamp, live]);

  const need = useCallback((first: number, last: number) => {
    const my = token.current;
    for (const p of pagesFor(first, last)) {
      if (pages.has(p) || inflight.current.has(p)) continue;
      inflight.current.add(p);
      api.search({ ...q, offset: p * PAGE, limit: PAGE }, false, false, my).then((r) => {
        if (my !== token.current) return;
        setPages((m) => new Map(m).set(p, r.hits));
      }, () => inflight.current.delete(p));
    }
  }, [pages, q]);
  const row = useCallback((i: number) => pages.get(Math.floor(i / PAGE))?.[i % PAGE], [pages]);

  const copy = useCallback(async (s: string) => {
    try { await navigator.clipboard.writeText(s); toast({ kind: 'info', title: t('copied'), text: s }); } catch (e) { fail(e); }
  }, [fail, t, toast]);
  const open = useCallback(async (h: Hit) => {
    if (q.text.trim()) void api.search({ ...q, limit: 1 }, true).then(load, () => {});
    try { await api.open(h.path); } catch (e) { fail(e); }
  }, [fail, load, q]);

  const runIndex = useCallback(async (root: number | null) => {
    setBusyIndex(true);
    setIndexing(null);
    try {
      const reps = await api.index(root);
      const sum = (k: 'seen' | 'added' | 'updated' | 'removed' | 'errors') => reps.reduce((a, r) => a + r[k], 0);
      if (reps.some((r) => r.cancelled)) toast({ kind: 'warn', title: t('indexStopped') });
      else {
        const read = reps.reduce((a, r) => a + (r.content?.indexed ?? 0), 0);
        const unread = reps.reduce((a, r) => a + (r.content?.skipped ?? 0), 0);
        const cloud = reps.reduce((a, r) => a + (r.content?.cloud ?? 0), 0);
        const notes = [sum('errors') ? t('indexErrors', { n: sum('errors') }) : '', read ? t('contentIndexed', { n: formatCount(read, locale) }) : '', unread ? t('contentSkipped', { n: formatCount(unread, locale) }) : '', cloud ? t('contentCloud', { n: formatCount(cloud, locale) }) : ''].filter(Boolean).join(' · ');
        toast({ kind: 'ok', title: t('indexDone', { n: formatCount(sum('seen'), locale), a: sum('added'), u: sum('updated'), r: sum('removed') }), text: notes || undefined });
      }
    } catch (e) { fail(e); }
    finally { setBusyIndex(false); setIndexing(null); await load(); setStamp((s) => s + 1); }
  }, [fail, load, locale, t, toast]);

  const addRoot = async (path: string) => {
    if (!path.trim()) return;
    try {
      const st = await api.addRoot(path.trim());
      setStatus(st);
      setNewRoot('');
      const r = st.roots.find((x) => !x.scanned);
      if (r) void runIndex(r.id);
    } catch (e) { fail(e); }
  };
  const browse = async () => {
    try { const p = await api.pickFolder(); if (p) await addRoot(p); } catch (e) { fail(e); }
  };

  const setFilter = (patch: Partial<Query>) => setQ((x) => ({ ...x, ...patch }));
  const onSort = (k: SortKey) => setFilter(q.sort === k ? { desc: !q.desc } : { sort: k, desc: k === 'size' || k === 'modified' });
  const applySaved = (sq: Query) => {
    setText(sq.text);
    setExtText(sq.exts.join(', '));
    setDatePreset('any');
    setQ({ ...emptyQuery, ...sq, offset: 0, limit: PAGE });
  };

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const k = e.key.toLowerCase();
      if ((e.ctrlKey || e.metaKey) && (k === 'f' || k === 'l')) { e.preventDefault(); searchRef.current?.focus(); searchRef.current?.select(); }
      else if (e.key === 'F5') { e.preventDefault(); if (!busyIndex) void runIndex(null); }
      else if (e.key === 'Escape') setMenu(null);
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [busyIndex, runIndex]);

  const setRootOptions = (id: number, content: boolean, max: number) => {
    setStatus((st) => st && { ...st, roots: st.roots.map((r) => (r.id === id ? { ...r, content, content_max: max } : r)) });
    api.setRootOptions(id, content, max).then((s) => { setStatus(s); if (content) void runIndex(id); else setStamp((x) => x + 1); }, (e) => { fail(e); void load(); });
  };
  const setWatching = (on: boolean) => {
    setStatus((st) => st && { ...st, settings: { ...st.settings, watch: on } });
    api.setSettings({ watch: on }).then(setStatus, (e) => { fail(e); void load(); });
  };

  const selectedHit = row(sel);
  const contentMode = q.content || (!q.regex && hasContentTerm(q.text));
  const contentRoots = (status?.roots ?? []).filter((r) => r.content).length;
  const roots = status?.roots ?? [];
  const hasFilters = q.exts.length > 0 || q.kind !== null || q.min_size !== null || q.max_size !== null || q.after !== null || q.before !== null || q.root !== null;
  const statusLine = useMemo(() => {
    if (!status) return '';
    return `${t('indexed', { files: formatCount(status.stats.files, locale), dirs: formatCount(status.stats.dirs, locale) })} · ${t('indexSize', { size: formatSize(status.stats.index_bytes, locale) })}`;
  }, [status, t, locale]);
  const watchProblems = (watch?.errors ?? 0) + (watch?.roots.filter((r) => r.state === 'unavailable').length ?? 0);
  const watchLine = useMemo(() => {
    if (!status) return '';
    if (!status.settings.watch || !watch?.running) return t('watch.off');
    const n = watch.roots.filter((r) => r.state !== 'unavailable').length;
    const base = n === 1 ? t('watch.one') : t('watch.on', { n: formatCount(n, locale) });
    return watch.last_update ? `${base} · ${t('watch.updated', { t: formatClock(watch.last_update, locale) })}` : base;
  }, [status, watch, t, locale]);

  if (loadErr && !status)
    return <div className="ou-empty" style={{ height: '100vh' }}><Icon name="alert" /><b>OpenSearch</b><span>{loadErr}</span><button className="ou-btn" onClick={load}>OK</button></div>;
  if (!status) return <div className="ou-empty" style={{ height: '100vh' }}><span className="ou-spinner" /></div>;

  return (
    <LangCtx.Provider value={lang}>
      <div className="ou-app os-app" onClick={() => menu && setMenu(null)}>
        <div className="ou-toolbar" role="toolbar" aria-label="OpenSearch">
          <div className="os-brand"><svg viewBox="0 0 18 18" aria-hidden="true"><rect x="1.5" y="1.5" width="15" height="15" rx="3" fill="var(--ou-accent)" /><circle cx="8" cy="8" r="3.2" fill="none" stroke="var(--ou-accent-text)" strokeWidth="1.6" /><path d="m10.4 10.4 3 3" stroke="var(--ou-accent-text)" strokeWidth="1.6" strokeLinecap="round" /></svg>OpenSearch</div>
          <span className="ou-sep" />
          <div className="ou-search os-query">
            <Icon name="search" />
            <input ref={searchRef} className="ou-input" autoFocus placeholder={q.content ? t('searchContentHint') : t('search')} aria-label={t('search')} value={text}
              onChange={(e) => setText(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Escape') setText('');
                else if (e.key === 'Enter') { void api.search({ ...q, text, limit: 1 }, true).then(load, () => {}); }
                else if (e.key === 'ArrowDown') { e.preventDefault(); document.querySelector<HTMLElement>('.os-body')?.focus(); }
              }} />
            <kbd>Ctrl+F</kbd>
          </div>
          <button className="ou-btn os-toggle" aria-pressed={q.regex} title={t('regex')} aria-label={t('regex')} onClick={() => setFilter({ regex: !q.regex })}>.*</button>
          <button className="ou-btn os-toggle" aria-pressed={q.match_path} title={t('matchPath')} aria-label={t('matchPath')} onClick={() => setFilter({ match_path: !q.match_path })}>/</button>
          <button className="ou-btn os-toggle os-toggle-text" aria-pressed={q.content} title={t('searchContentHint')} aria-label={t('searchContents')} onClick={() => setFilter({ content: !q.content })}><Icon name="file" />{t('contents')}</button>
          <button className="ou-btn" onClick={() => setSaving('')} disabled={!q.text && !hasFilters}><Icon name="star" />{t('saveSearch')}</button>
          <span className="ou-grow" />
          {busyIndex
            ? <button className="ou-btn" onClick={() => void api.cancelIndex()}><Icon name="stop" />{t('stop')}</button>
            : <button className="ou-btn" onClick={() => runIndex(null)} disabled={!roots.length} title="F5"><Icon name="refresh" />{t('indexNow')}</button>}
          <button className="ou-icon-btn" aria-label={t('settings')} title={t('settings')} onClick={() => setSettings(true)}><Icon name="gear" /></button>
        </div>
        <div className="os-filters" role="group" aria-label={t('filters')}>
          <select className="ou-select" aria-label={t('type')} value={q.kind ?? 'any'} onChange={(e) => setFilter({ kind: e.target.value === 'any' ? null : (e.target.value as Query['kind']) })}>
            {(['any', 'file', 'dir', 'link'] as const).map((k) => <option key={k} value={k}>{t(`kind.${k}` as Key)}</option>)}
          </select>
          <input className="ou-input os-extfilter" aria-label={t('extensions')} placeholder={`${t('extensions')}: ${t('extHint')}`} value={extText}
            onChange={(e) => setExtText(e.target.value)} onBlur={() => setFilter({ exts: parseExts(extText) })}
            onKeyDown={(e) => { if (e.key === 'Enter') setFilter({ exts: parseExts(extText) }); }} />
          <select className="ou-select" aria-label={t('size')} value={sizePresetOf(q)} onChange={(e) => { const [min_size, max_size] = sizePresets[e.target.value as SizePreset]; setFilter({ min_size, max_size }); }}>
            {(Object.keys(sizePresets) as SizePreset[]).map((k) => <option key={k} value={k}>{t(`size.${k}` as Key)}</option>)}
          </select>
          <select className="ou-select" aria-label={t('modified')} value={datePreset} onChange={(e) => { const p = e.target.value as DatePreset; setDatePreset(p); const [after, before] = dateRange(p, new Date()); setFilter({ after, before }); }}>
            {(['any', 'today', 'week', 'month', 'year', 'older'] as const).map((k) => <option key={k} value={k}>{t(`date.${k}` as Key)}</option>)}
          </select>
          <select className="ou-select os-rootsel" aria-label={t('folder')} value={q.root ?? ''} onChange={(e) => setFilter({ root: e.target.value ? Number(e.target.value) : null })}>
            <option value="">{t('allFolders')}</option>
            {roots.map((r) => <option key={r.id} value={r.id}>{r.path}</option>)}
          </select>
          {hasFilters && <button className="ou-btn ou-ghost" onClick={() => { setExtText(''); setDatePreset('any'); setFilter({ exts: [], kind: null, min_size: null, max_size: null, after: null, before: null, root: null }); }}>{t('resetFilters')}</button>}
        </div>
        <div className="ou-workspace">
          <aside className="ou-panel ou-side" style={{ flex: `0 0 ${sideW}px` }}>
            <div className="ou-panel-body os-side">
              <section>
                <h4>{t('folders')}</h4>
                {roots.map((r) => (
                  <div key={r.id} className="os-root">
                    <div className="os-root-path" title={r.path}><Icon name="folder" /><span>{r.path.split(/[\\/]/).filter(Boolean).pop() ?? r.path}</span></div>
                    <div className="os-root-full ou-mono" title={r.path}><bdi>{r.path}</bdi></div>
                    <div className="os-root-meta">
                      {r.scanned ? `${formatCount(r.files, locale)} · ${formatSize(r.bytes, locale)} · ${t('lastIndexed', { d: formatTime(r.scanned, locale) })}` : t('neverIndexed')}
                      {r.scanned && !r.complete && <span className="ou-badge ou-warn">{t('partial')}</span>}
                      {r.errors > 0 && <span className="ou-badge ou-warn" title={t('indexErrors', { n: r.errors })}>{r.errors}</span>}
                      {r.content && <span className="ou-badge" title={t('contentSetting')}>{t('contentFiles', { n: formatCount(r.content_files, locale) })}</span>}
                      {watch?.running && watch.roots.find((x) => x.id === r.id)?.state === 'unavailable' && <span className="ou-badge ou-warn" title={watch.roots.find((x) => x.id === r.id)?.error ?? ''}>{t('watch.unavailable')}</span>}
                    </div>
                    <div className="os-root-actions">
                      <button className="ou-btn ou-ghost os-mini" disabled={busyIndex} onClick={() => runIndex(r.id)}>{t('indexNow')}</button>
                      <button className="ou-btn ou-ghost os-mini" disabled={busyIndex} onClick={() => setConfirm({
                        title: t('confirm.remove.title', { path: r.path }), body: t('confirm.remove.body', { n: formatCount(r.files + r.dirs, locale) }), action: t('remove'), danger: true,
                        run: () => { api.removeRoot(r.id).then((s) => { setStatus(s); setStamp((x) => x + 1); }, fail); },
                      })}>{t('remove')}</button>
                    </div>
                  </div>
                ))}
                <form className="os-add" onSubmit={(e) => { e.preventDefault(); void addRoot(newRoot); }}>
                  <input className="ou-input" aria-label={t('folderPath')} placeholder={t('folderPath')} value={newRoot} onChange={(e) => setNewRoot(e.target.value)} />
                  <button className="ou-btn" disabled={!newRoot.trim() || busyIndex}>{t('add')}</button>
                </form>
                {isDesktop() && <button className="ou-btn os-browse" disabled={busyIndex} onClick={browse}><Icon name="plus" />{t('addFolder')}</button>}
              </section>
              <section>
                <h4>{t('exclusions')}</h4>
                <ul className="os-list">
                  {status.excludes.map((p) => (
                    <li key={p}><span className="ou-mono" title={p}>{p}</span><button className="ou-icon-btn" aria-label={`${t('remove')} ${p}`} onClick={() => api.removeExclude(p).then(setStatus, fail)}><Icon name="x" /></button></li>
                  ))}
                </ul>
                <form className="os-add" onSubmit={(e) => { e.preventDefault(); if (newExclude.trim()) api.addExclude(newExclude).then((s) => { setStatus(s); setNewExclude(''); setStamp((x) => x + 1); }, fail); }}>
                  <input className="ou-input" aria-label={t('exclusions')} placeholder="node_modules" title={t('excludeHint')} value={newExclude} onChange={(e) => setNewExclude(e.target.value)} />
                  <button className="ou-btn" disabled={!newExclude.trim()}>{t('add')}</button>
                </form>
              </section>
              {status.saved.length > 0 && (
                <section>
                  <h4>{t('saved')}</h4>
                  <ul className="os-list">
                    {status.saved.map((s) => (
                      <li key={s.name}><button className="os-link" onClick={() => applySaved(s.query)}>{s.name}</button><button className="ou-icon-btn" aria-label={`${t('remove')} ${s.name}`} onClick={() => api.deleteSaved(s.name).then(setStatus, fail)}><Icon name="x" /></button></li>
                    ))}
                  </ul>
                </section>
              )}
              {status.recent.length > 0 && (
                <section>
                  <h4>{t('recent')}<button className="os-link os-clear" onClick={() => api.clearRecent().then(setStatus, fail)}>{t('clear')}</button></h4>
                  <ul className="os-list">
                    {status.recent.slice(0, 10).map((r) => <li key={r}><button className="os-link" onClick={() => setText(r)}>{r}</button></li>)}
                  </ul>
                </section>
              )}
            </div>
          </aside>
          <div {...sideHandle} aria-label="Resize sidebar" />
          <main className="ou-panel os-main" style={{ flex: 1 }}>
            {searchErr && <div className="ou-inline-msg ou-error os-banner"><Icon name="alert" /><div>{searchErr}</div></div>}
            {!roots.length ? (
              <div className="ou-empty"><Icon name="folder" /><b>{t('noFolders')}</b><span>{t('noFoldersHint')}</span></div>
            ) : total === 0 && !searchErr && contentMode && contentRoots === 0 ? (
              <div className="ou-empty"><Icon name="file" /><b>{t('noContent')}</b><span>{t('noContentHint')}</span></div>
            ) : total === 0 && !searchErr ? (
              <div className="ou-empty"><Icon name="search" /><b>{t('noResults')}</b><span>{t('noResultsHint')}</span></div>
            ) : (
              <Results total={total} row={row} need={need} selected={sel} onSelect={setSel} onOpen={open} content={contentMode} resetKey={resetKey}
                onMenu={(hit, x, y) => setMenu({ hit, x, y })} onCopy={(h) => copy(h.path)} sort={q.sort} desc={q.desc} onSort={onSort} />
            )}
            {contentMode && total > 0 && selectedHit && (
              <section className="os-detail" aria-label={t('match')}>
                <div className="os-detail-head"><Icon name="file" /><b>{selectedHit.name}</b><span className="ou-mono" title={selectedHit.dir}>{selectedHit.dir}</span></div>
                <p className="os-detail-text">{selectedHit.snippet ? <Snippet text={selectedHit.snippet} /> : <span className="ou-muted">–</span>}</p>
              </section>
            )}
            <Toasts items={toasts} dismiss={(id) => setToasts((l) => l.filter((x) => x.id !== id))} />
          </main>
        </div>
        <footer className="ou-statusbar">
          <span>{ms !== null ? t('resultsMs', { n: formatCount(total, locale), ms }) : ''}</span>
          {selectedHit && <span className="ou-mono os-sel" title={selectedHit.path}>{selectedHit.path}</span>}
          <span className="ou-grow" />
          {busyIndex && <span><span className="ou-spinner" style={{ display: 'inline-block', verticalAlign: -3, marginRight: 6 }} />{indexing ? t('indexing', { root: indexing.root, n: formatCount(indexing.seen, locale) }) : t('indexNow')}</span>}
          <span className="os-watch" data-state={!status.settings.watch || !watch?.running ? 'off' : watch.busy ? 'busy' : 'on'}>
            <span className="ou-dot" aria-hidden="true" />{watchLine}
            {watch?.running && watch.busy && !busyIndex && <> · {watch.roots.some((r) => r.state === 'waiting') ? t('watch.waiting') : t('watch.busy')}</>}
            {watch?.running && watch.pending > 0 && <> · {t('watch.pending', { n: formatCount(watch.pending, locale) })}</>}
          </span>
          {watch?.running && watchProblems > 0 && <span className="ou-badge ou-warn" title={[...watch.roots.filter((r) => r.error).map((r) => `${r.path}: ${r.error}`), ...watch.error_samples].join('\n')}>{t('watch.problems', { n: watchProblems })}</span>}
          <span>{statusLine}</span>
        </footer>
        {menu && (
          <div className="ou-menu os-menu" role="menu" style={{ left: Math.min(menu.x, innerWidth - 230), top: Math.min(menu.y, innerHeight - 150) }}
            ref={(el) => el?.querySelector<HTMLElement>('[role=menuitem]')?.focus()}
            onKeyDown={(e) => {
              const items = [...e.currentTarget.querySelectorAll<HTMLElement>('[role=menuitem]')];
              const i = items.indexOf(document.activeElement as HTMLElement);
              if (e.key === 'ArrowDown') items[(i + 1) % items.length].focus();
              else if (e.key === 'ArrowUp') items[(i + items.length - 1) % items.length].focus();
              else if (e.key === 'Escape') { setMenu(null); document.querySelector<HTMLElement>('.os-body')?.focus(); }
              else return;
              e.preventDefault();
            }}>
            <button role="menuitem" onClick={() => { void open(menu.hit); setMenu(null); }}><Icon name="open" />{t('open')}</button>
            <button role="menuitem" onClick={() => { api.reveal(menu.hit.path).catch(fail); setMenu(null); }}><Icon name="folder" />{t('reveal')}</button>
            <button role="menuitem" onClick={() => { void copy(menu.hit.path); setMenu(null); }}><Icon name="copy" />{t('copyPath')}</button>
            <button role="menuitem" onClick={() => { void copy(menu.hit.name); setMenu(null); }}><Icon name="copy" />{t('copyName')}</button>
          </div>
        )}
        <Confirm spec={confirm} cancelLabel={t('cancel')} onClose={() => setConfirm(null)} />
        {saving !== null && (
          <dialog className="ou-dialog" ref={(d) => { if (d && !d.open) d.showModal(); }} onClose={() => setSaving(null)} aria-labelledby="save-title">
            <form onSubmit={(e) => { e.preventDefault(); api.saveSearch(saving, { ...q, text }).then((s) => { setStatus(s); setSaving(null); toast({ kind: 'ok', title: t('saveDone') }); }, fail); }}>
              <header id="save-title">{t('saveSearch')}</header>
              <div className="ou-dialog-body"><input className="ou-input" autoFocus aria-label={t('saveName')} placeholder={t('saveName')} value={saving} onChange={(e) => setSaving(e.target.value)} style={{ width: '100%' }} /></div>
              <footer><button type="button" className="ou-btn" onClick={() => setSaving(null)}>{t('cancel')}</button><button className="ou-btn ou-primary" disabled={!saving.trim()}>{t('save')}</button></footer>
            </form>
          </dialog>
        )}
        {settings && (
          <dialog className="ou-dialog" ref={(d) => { if (d && !d.open) d.showModal(); }} onClose={() => setSettings(false)} aria-labelledby="set-title">
            <header id="set-title">{t('settings')}</header>
            <div className="ou-dialog-body ou-settings">
              <div className="ou-setting"><div>{t('language')}</div><select className="ou-select" aria-label={t('language')} value={lang} onChange={(e) => setLang(e.target.value as Lang)}><option value="de">Deutsch (Schweiz)</option><option value="en">English</option></select></div>
              <div className="ou-setting"><div>{t('theme')}</div><select className="ou-select" aria-label={t('theme')} value={theme} onChange={(e) => setTheme(e.target.value)}><option value="system">{t('theme.system')}</option><option value="light">{t('theme.light')}</option><option value="dark">{t('theme.dark')}</option></select></div>
              <div className="ou-setting"><div>{t('scale')}</div><select className="ou-select" aria-label={t('scale')} value={scale} onChange={(e) => setScale(Number(e.target.value))}>{[90, 100, 110, 125, 150, 175, 200].map((n) => <option key={n} value={n}>{n} %</option>)}</select></div>
              <div className="ou-setting"><div>{t('watchSetting')}<div className="ou-hint">{t('watchSettingHint')}</div></div><input type="checkbox" className="ou-switch" aria-label={t('watchSetting')} checked={status.settings.watch} onChange={(e) => setWatching(e.target.checked)} /></div>
              <div className="ou-setting"><div>{t('dataFolder')}</div><div className="ou-mono os-datadir" title={status.data_dir}>{status.data_dir}</div></div>
              <h4 className="os-set-head">{t('contentSection')}</h4>
              <p className="ou-hint os-set-hint">{t('contentHint')}</p>
              {roots.map((r) => (
                <div key={r.id} className="ou-setting os-content-row">
                  <div className="ou-mono os-datadir" title={r.path}>{r.path}</div>
                  <div className="os-content-ctl">
                    <label className="ou-check"><input type="checkbox" className="ou-switch" aria-label={`${t('contentSetting')}: ${r.path}`} checked={r.content} onChange={(e) => setRootOptions(r.id, e.target.checked, r.content_max)} />{t('contentSetting')}</label>
                    <select className="ou-select" aria-label={`${t('contentLimit')}: ${r.path}`} title={t('contentLimit')} value={r.content_max} disabled={!r.content} onChange={(e) => setRootOptions(r.id, true, Number(e.target.value))}>
                      {[...new Set([...contentLimits, r.content_max])].sort((a, b) => a - b).map((n) => <option key={n} value={n}>{t('contentUpTo', { size: formatSize(n, locale) })}</option>)}
                    </select>
                  </div>
                </div>
              ))}
            </div>
            <footer><button className="ou-btn ou-primary" autoFocus onClick={() => setSettings(false)}>OK</button></footer>
          </dialog>
        )}
      </div>
    </LangCtx.Provider>
  );
}

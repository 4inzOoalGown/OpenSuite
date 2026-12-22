import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { api, parseError, type Config, type Info, type Status } from './api';
import { PAGES, useInterval, type Ctx, type Page, type RuleAsk } from './common';
import { Groups, Lists, Records, Rules, Upstreams } from './editors';
import { initialLang, translate, translateError, type Key, type Lang, type Tr } from './i18n';
import { cacheHitRate, clone, fmtCount, fmtPct, isEditable, type Locale } from './model';
import { Overview, QueryLog, Statistics } from './pages';
import { Settings } from './settings';
import { Confirm, Icon, Toasts, useSplitter, type ConfirmSpec, type Toast } from './ui';
import { PauseBanner, PauseDialog, RuleDialog } from './why';

function applyTheme(theme: string) {
  if (theme === 'system') document.documentElement.removeAttribute('data-theme');
  else document.documentElement.setAttribute('data-theme', theme);
}

function Brand() {
  return (
    <div className="od-brand">
      <svg viewBox="0 0 18 18" aria-hidden="true">
        <rect x="1.5" y="1.5" width="15" height="15" rx="3" fill="var(--ou-accent)" />
        <circle cx="9" cy="8.2" r="4.3" fill="none" stroke="var(--ou-accent-text)" strokeWidth="1.1" />
        <path d="M4.7 8.2h8.6M9 3.9c-1.6 1.7-1.6 6.9 0 8.6M9 3.9c1.6 1.7 1.6 6.9 0 8.6" fill="none" stroke="var(--ou-accent-text)" strokeWidth="1" />
        <path d="M5.5 14.2h7" stroke="var(--ou-accent-text)" strokeWidth="1.2" strokeLinecap="round" />
      </svg>
      OpenDNS
    </div>
  );
}

const NAV: { h: Key; items: { p: Page; icon: string }[] }[] = [
  { h: 'nav.monitor', items: [{ p: 'overview', icon: 'apps' }, { p: 'log', icon: 'file' }, { p: 'stats', icon: 'clock' }] },
  { h: 'nav.filtering', items: [{ p: 'lists', icon: 'shield' }, { p: 'rules', icon: 'filter' }, { p: 'groups', icon: 'tree' }] },
  { h: 'nav.dns', items: [{ p: 'records', icon: 'box' }, { p: 'upstreams', icon: 'link' }] },
  { h: 'nav.system', items: [{ p: 'settings', icon: 'gear' }] },
];

export function App() {
  const [lang, setLang] = useState<Lang>(initialLang);
  const [theme, setTheme] = useState(() => localStorage.getItem('opendns.theme') ?? 'system');
  const t = useCallback<Tr>((k, v) => translate(lang, k, v), [lang]);
  const locale: Locale = lang === 'de' ? 'de-CH' : 'en-GB';
  const tErr = useCallback((e: unknown) => translateError(lang, parseError(e), locale), [lang, locale]);
  const [page, setPage] = useState<Page>(() => (PAGES.includes(location.hash.slice(1) as Page) ? location.hash.slice(1) as Page : 'overview'));
  const [info, setInfo] = useState<Info | null>(null);
  const [status, setStatus] = useState<Status | null>(null);
  const [config, setConfig] = useState<Config | null>(null);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [confirm, setConfirm] = useState<ConfirmSpec | null>(null);
  const [busy, setBusy] = useState<'start' | 'stop' | 'update' | null>(null);
  const [testQ, setTestQ] = useState('');
  const [test, setTest] = useState({ name: '', group: '', n: 0 });
  const [pausing, setPausing] = useState(false);
  const [ruleAsk, setRuleAsk] = useState<RuleAsk | null>(null);
  const [undo, setUndo] = useState<{ kind: 'block' | 'allow'; rule: string } | null>(null);
  const [unreachable, setUnreachable] = useState<string | null>(null);
  const [sideW, sideHandle] = useSplitter(196, 160, 320, 'before', 'opendns.navWidth');
  const [detW, detHandle] = useSplitter(Math.round(Math.min(440, Math.max(340, window.innerWidth * 0.26))), 280, 760, 'after', 'opendns.detailsWidth');
  const searchRef = useRef<HTMLInputElement>(null);
  const testRef = useRef<HTMLInputElement>(null);
  const configRef = useRef<Config | null>(null);
  configRef.current = config;

  const toast = useCallback<Ctx['toast']>((kind, title, text) => {
    const id = Date.now() + Math.random();
    setToasts((l) => [...l.slice(-2), { id, kind, title, text }]);
    setTimeout(() => setToasts((l) => l.filter((y) => y.id !== id)), kind === 'error' || kind === 'warn' ? 9000 : 5000);
  }, []);
  const fail = useCallback((e: unknown) => toast('error', t('failed'), tErr(e)), [t, tErr, toast]);

  const reloadConfig = useCallback(async () => {
    try { setConfig(await api.config()); } catch (e) { fail(e); }
  }, [fail]);
  const refreshStatus = useCallback(async () => {
    try {
      const s = await api.status();
      setStatus(s);
      setUnreachable(null);
      if (!configRef.current || s.config.revision !== configRef.current.revision) {
        if (!s.config.error) setConfig(await api.config());
      }
    } catch (e) { setUnreachable(tErr(e)); }
  }, [tErr]);

  useEffect(() => { api.info().then(setInfo, fail); void reloadConfig(); void refreshStatus(); }, []);
  useInterval(() => void refreshStatus(), 2000);
  useEffect(() => { applyTheme(theme); localStorage.setItem('opendns.theme', theme); }, [theme]);
  useEffect(() => { document.documentElement.lang = lang === 'de' ? 'de-CH' : 'en-GB'; localStorage.setItem('opendns.lang', lang); }, [lang]);
  useEffect(() => { history.replaceState(null, '', `#${page}`); }, [page]);

  const saveWhole = useCallback(async (c: Config) => {
    try {
      const saved = await api.saveConfig(c);
      setConfig(saved);
      void refreshStatus();
      return saved;
    } catch (e) {
      const err = parseError(e);
      if (err.code === 'config_changed') await reloadConfig();
      throw err;
    }
  }, [refreshStatus, reloadConfig]);
  const save = useCallback(async (mutate: (c: Config) => void, okTitle?: string) => {
    if (!configRef.current) return null;
    const c = clone(configRef.current);
    mutate(c);
    try {
      const s = await saveWhole(c);
      if (okTitle) toast('ok', okTitle);
      return s;
    } catch (e) { fail(e); return null; }
  }, [saveWhole, toast, fail]);

  const running = status?.mode === 'in_process' || status?.mode === 'external';
  const start = async () => {
    setBusy('start');
    try {
      const s = await api.start();
      toast('ok', t('started'), t('startedOn', { a: s.udp }));
      await refreshStatus();
    } catch (e) { fail(e); } finally { setBusy(null); }
  };
  const stop = async () => {
    setBusy('stop');
    try { await api.stop(); toast('ok', t('stopped')); await refreshStatus(); } catch (e) { fail(e); } finally { setBusy(null); }
  };
  const updateAll = async () => {
    setBusy('update');
    try {
      const r = await api.updateLists();
      const failed = r.results.filter((x) => x.outcome === 'failed');
      if (!r.results.length) toast('info', t('noListsToUpdate'));
      else if (failed.length) toast('warn', t('updateFailed', { n: failed.length }), failed.map((f) => `${f.id}: ${f.error_code ? tErr({ code: f.error_code, message: f.error ?? '', params: {} }) : f.error}`).join('\n'));
      else toast('ok', t('updateDone', { n: r.results.length }));
      await refreshStatus();
      await reloadConfig();
    } catch (e) { fail(e); } finally { setBusy(null); }
  };
  const undoRule = async () => {
    if (!undo) return;
    try {
      await api.removeRule(undo.kind, undo.rule);
      setUndo(null);
      await reloadConfig();
      toast('ok', t('ruleRemoved', { n: undo.rule }));
    } catch (e) { fail(e); }
  };
  const go = useCallback((p: Page) => setPage(p), []);
  const testDomain = useCallback((name: string, group = '') => { setTest((x) => ({ name, group, n: x.n + 1 })); setPage('rules'); }, []);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (document.querySelector('dialog[open]')) return;
      const mod = e.ctrlKey || e.metaKey;
      const k = e.key.toLowerCase();
      if (mod && /^[1-9]$/.test(e.key)) { e.preventDefault(); setPage(PAGES[Number(e.key) - 1]); return; }
      if (mod && k === 'f') { e.preventDefault(); if (page !== 'log') setPage('log'); setTimeout(() => { searchRef.current?.focus(); searchRef.current?.select(); }, 0); return; }
      if (mod && k === 'k') { e.preventDefault(); testRef.current?.focus(); testRef.current?.select(); return; }
      if (mod && k === 'u') { e.preventDefault(); void updateAll(); return; }
      if (e.key === 'F5') { e.preventDefault(); void refreshStatus(); void reloadConfig(); return; }
      if (e.key === '/' && !isEditable(document.activeElement)) { e.preventDefault(); testRef.current?.focus(); }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [page, refreshStatus, reloadConfig]);

  const ctx: Ctx = {
    t, tErr, locale, lang, setLang, theme, setTheme, info, status, config, save, saveWhole, reloadConfig, refreshStatus,
    toast, fail, confirm: setConfirm, go, testDomain, askRule: setRuleAsk, detW, detHandle: detHandle as unknown as Record<string, unknown>,
  };

  const counts: Partial<Record<Page, number>> = useMemo(() => (config ? {
    lists: config.lists.length, rules: config.rules.allow.length + config.rules.block.length, groups: config.groups.length + 1,
    records: config.records.length, upstreams: config.upstreams.length,
  } : {}), [config]);

  let content: React.ReactNode;
  switch (page) {
    case 'overview': content = <Overview ctx={ctx} onStart={() => void start()} />; break;
    case 'log': content = <QueryLog ctx={ctx} searchRef={searchRef} />; break;
    case 'stats': content = <Statistics ctx={ctx} />; break;
    case 'lists': content = <Lists ctx={ctx} />; break;
    case 'rules': content = <Rules key={test.n} ctx={ctx} initial={test.name} group={test.group} />; break;
    case 'groups': content = <Groups ctx={ctx} />; break;
    case 'records': content = <Records ctx={ctx} />; break;
    case 'upstreams': content = <Upstreams ctx={ctx} />; break;
    case 'settings': content = <Settings ctx={ctx} />; break;
  }

  const s = status?.server;
  const c = s?.counters;
  const modeClass = !status ? '' : running ? 'ou-ok' : status.mode === 'stale' ? 'ou-warn' : '';
  return (
    <div className="ou-app od-app">
      <div className="ou-toolbar od-toolbar" role="toolbar" aria-label="OpenDNS">
        <Brand />
        <span className="ou-sep" />
        {info?.can_serve && (running && status?.mode === 'in_process' ? (
          <button className="ou-btn" data-testid="stop" disabled={!!busy} onClick={() => void stop()}>{busy === 'stop' ? <span className="ou-spinner" /> : <Icon name="stop" />}<span>{t('stopService')}</span></button>
        ) : (
          <button className="ou-btn ou-primary" data-testid="start" disabled={!!busy || running} title={running ? t('runningElsewhere') : undefined} onClick={() => void start()}>{busy === 'start' ? <span className="ou-spinner" /> : <Icon name="play" />}<span>{t('startService')}</span></button>
        ))}
        <button className="ou-btn" disabled={!!busy || !config?.lists.length} title={`${t('updateAll')} (Ctrl+U)`} aria-label={t('updateAll')} onClick={() => void updateAll()}>{busy === 'update' ? <span className="ou-spinner" /> : <Icon name="download" />}<span>{t('updateAll')}</span></button>
        <button className="ou-btn" data-testid="pause-open" title={t('pauseFilter')} aria-label={t('pauseFilter')} disabled={!config} onClick={() => setPausing(true)}><Icon name="clock" /><span>{t('pauseFilter')}</span></button>
        <span className="ou-sep" />
        <form className="ou-search od-testbox" onSubmit={(e) => { e.preventDefault(); if (testQ.trim()) testDomain(testQ.trim()); }}>
          <Icon name="search" />
          <input ref={testRef} className="ou-input" type="search" aria-label={t('testDomain')} placeholder={t('testPlaceholder')} value={testQ} spellCheck={false} onChange={(e) => setTestQ(e.target.value)} onKeyDown={(e) => { if (e.key === 'Escape') setTestQ(''); }} data-testid="toolbar-test" />
          <kbd>Ctrl K</kbd>
        </form>
        <span className="ou-grow" />
        <button className="ou-icon-btn" aria-label={t('page.settings')} title={t('page.settings')} onClick={() => setPage('settings')}><Icon name="gear" /></button>
      </div>
      <div className="od-banners">
        {unreachable && <div className="ou-inline-msg ou-error od-banner" role="alert">{t('unreachable', { e: unreachable })}</div>}
        {status?.config.error && <div className="ou-inline-msg ou-error od-banner" role="alert">{tErr(status.config.error)}</div>}
        {status && status.pauses.length > 0 && <PauseBanner ctx={ctx} pauses={status.pauses} now={status.now} />}
        {undo && (
          <div className="ou-inline-msg ou-info od-banner od-banner-row" role="status" data-testid="undo-banner">
            <span>{t(undo.kind === 'allow' ? 'undoAllowed' : 'undoBlocked', { n: undo.rule })}</span>
            <button className="ou-btn od-small" data-testid="undo-rule" onClick={() => void undoRule()}><Icon name="undo" />{t('undo')}</button>
            <button className="ou-icon-btn od-x" aria-label={t('close')} onClick={() => setUndo(null)}><Icon name="x" /></button>
          </div>
        )}
      </div>
      <div className="ou-workspace">
        <aside className="ou-panel ou-side" style={{ flex: `0 0 ${sideW}px` }}>
          <div className="ou-panel-body">
            <nav className="ou-nav" aria-label={t('navigation')}>
              {NAV.map((g) => (
                <div key={g.h}>
                  <h4>{t(g.h)}</h4>
                  {g.items.map((n) => (
                    <button key={n.p} data-page={n.p} aria-current={page === n.p ? 'page' : undefined} onClick={() => setPage(n.p)} title={`${t(`page.${n.p}` as Key)} (Ctrl+${PAGES.indexOf(n.p) + 1})`}>
                      <Icon name={n.icon} /><span className="ou-trunc">{t(`page.${n.p}` as Key)}</span>
                      {n.p === 'overview' ? <span className={`ou-dot ${modeClass} od-navdot`} /> : counts[n.p] != null && <span className="ou-count">{fmtCount(counts[n.p], locale)}</span>}
                    </button>
                  ))}
                </div>
              ))}
            </nav>
          </div>
        </aside>
        <div {...sideHandle} aria-label={t('resizeNav')} />
        {content}
      </div>
      <footer className="ou-statusbar">
        <span className="od-sb-item" data-testid="sb-state"><span className={`ou-dot ${modeClass}`} />{status ? t(`mode.${status.mode}` as Key) : t('loading')}</span>
        {running && s && <span className="od-sb-item ou-mono">{s.udp}</span>}
        {running && c && <span className="od-sb-item">{t('sbQueries', { n: fmtCount(c.total, locale), b: fmtPct(c.blocked, c.total, locale) })}</span>}
        {running && s && <span className="od-sb-item">{t('sbCache', { r: cacheHitRate(s.cache.hits, s.cache.misses, locale) })}</span>}
        {running && s && <span className="od-sb-item">{t('sbFilters', { n: fmtCount(s.filters.entries, locale) })}</span>}
        {config && <span className="od-sb-item">{t(`logmode.${config.privacy.log_mode}` as Key)}</span>}
        <span className="ou-grow" />
        <span className="od-sb-path" title={info?.config_file ?? ''}>{info ? t('sbData', { p: info.data }) : ''}</span>
        {info && <span className="od-sb-item">v{info.version}</span>}
      </footer>
      {pausing && <PauseDialog ctx={ctx} onClose={() => setPausing(false)} />}
      {ruleAsk && <RuleDialog ask={ruleAsk} ctx={ctx} onClose={() => setRuleAsk(null)} onAdded={(kind, rule) => setUndo({ kind, rule })} />}
      <Toasts items={toasts} dismiss={(id) => setToasts((l) => l.filter((x) => x.id !== id))} closeLabel={t('close')} />
      <Confirm spec={confirm} cancelLabel={t('cancel')} onClose={() => setConfirm(null)} />
    </div>
  );
}

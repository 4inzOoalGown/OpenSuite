import { useCallback, useEffect, useMemo, useState } from 'react';
import { api, ENGINES, parseError, type EngineStatus, type Info, type Settings } from './api';
import { initialLang, translate, translateError, type Key, type Lang, type Tr } from './i18n';
import { DictsView, HistoryView, TermsView } from './lists';
import { fmtNumber, VIEWS, type Locale, type View } from './model';
import { EnginesView, reasonText, SettingsView } from './setup';
import { Icon, Toasts, useSplitter, type Toast } from './ui';
import { BatchView, DocumentsView, TranslateView } from './views';
import { AppCtx, AskDialog, engineName, isCloud, LangSelect, type AskSpec, type Counts, type Ctx, type Notify } from './widgets';

function applyTheme(theme: string) {
  if (theme === 'system') document.documentElement.removeAttribute('data-theme');
  else document.documentElement.setAttribute('data-theme', theme);
}

function Brand() {
  return (
    <div className="ot-brand">
      <svg viewBox="0 0 18 18" aria-hidden="true"><rect x="1.5" y="1.5" width="15" height="15" rx="3" fill="var(--ou-accent)" /><path d="M4.5 5.5h5M7 5.5v6" stroke="var(--ou-accent-text)" strokeWidth="1.4" strokeLinecap="round" fill="none" /><path d="m9.5 13 2-5 2 5M10.2 11.4h2.6" stroke="var(--ou-accent-text)" strokeWidth="1.2" strokeLinecap="round" strokeLinejoin="round" fill="none" /></svg>
      OpenTranslate
    </div>
  );
}

const NAV_ICON: Record<View, string> = { translate: 'play', documents: 'file', batch: 'box', history: 'clock', terms: 'star', dicts: 'tree', engines: 'apps', settings: 'gear' };

export function App() {
  const [lang, setLangState] = useState<Lang>(initialLang);
  const [theme, setThemeState] = useState(() => localStorage.getItem('opentranslate.theme') ?? 'system');
  const t = useCallback<Tr>((k, v) => translate(lang, k, v), [lang]);
  const locale: Locale = lang === 'de' ? 'de-CH' : 'en-GB';
  const tErr = useCallback((e: unknown) => translateError(lang, parseError(e), locale), [lang, locale]);
  const [view, setView] = useState<View>(() => (VIEWS as string[]).includes(localStorage.getItem('opentranslate.view') ?? '') ? localStorage.getItem('opentranslate.view') as View : 'translate');
  const [settings, setSettings] = useState<Settings | null>(null);
  const [engines, setEngines] = useState<EngineStatus[]>([]);
  const [info, setInfo] = useState<Info | null>(null);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [asks, setAsks] = useState<{ spec: AskSpec; done: (ok: boolean) => void }[]>([]);
  const [counts, setCounts] = useState<Counts | null>(null);
  const [pending, setPending] = useState<{ view: string; id: number } | null>(null);
  const [loadErr, setLoadErr] = useState('');
  const [sideW, sideHandle] = useSplitter(196, 150, 320, 'before', 'opentranslate.sideWidth');

  useEffect(() => { applyTheme(theme); localStorage.setItem('opentranslate.theme', theme); }, [theme]);
  useEffect(() => { document.documentElement.lang = lang; localStorage.setItem('opentranslate.lang', lang); }, [lang]);
  useEffect(() => { localStorage.setItem('opentranslate.view', view); }, [view]);

  const toast = useCallback<Notify>((kind, title, text) => {
    const id = Date.now() + Math.random();
    setToasts((l) => [...l.slice(-2), { id, kind, title, text }]);
    setTimeout(() => setToasts((l) => l.filter((y) => y.id !== id)), kind === 'error' ? 9000 : 5000);
  }, []);
  const fail = useCallback((e: unknown) => toast('error', t('failed'), tErr(e)), [t, tErr, toast]);
  const ask = useCallback((spec: AskSpec) => new Promise<boolean>((resolve) => setAsks((l) => [...l, { spec, done: resolve }])), []);
  const reloadEngines = useCallback(async () => { try { setEngines(await api.engines()); } catch (e) { fail(e); } }, [fail]);
  const reloadInfo = useCallback(async () => { try { setInfo(await api.info()); } catch (e) { fail(e); } }, [fail]);
  const saveSettings = useCallback(async (s: Settings) => {
    setSettings(s);
    try { setSettings(await api.saveSettings(s)); await reloadEngines(); return true; } catch (e) {
      fail(e);
      try { setSettings(await api.settings()); } catch { /* keep */ }
      return false;
    }
  }, [fail, reloadEngines]);

  useEffect(() => {
    Promise.all([api.info(), api.settings(), api.engines()])
      .then(([i, s, e]) => { setInfo(i); setSettings(s); setEngines(e); })
      .catch((e) => setLoadErr(translateError(initialLang(), parseError(e), locale)));
  }, []); // eslint-disable-line react-hooks/exhaustive-deps

  const go = useCallback((v: View) => { setView(v); setCounts(null); }, []);
  const ctx = useMemo<Ctx | null>(() => settings && {
    t, tErr, lang, locale, setLang: setLangState, theme, setTheme: setThemeState, settings, saveSettings, engines, reloadEngines, info, reloadInfo, toast, fail, ask, setCounts,
    openHistory: (id) => { setPending({ view: 'translate', id }); go('translate'); },
    openDocument: (id) => { setPending({ view: 'documents', id }); go('documents'); },
    pending, clearPending: () => setPending(null),
  }, [t, tErr, lang, locale, theme, settings, saveSettings, engines, reloadEngines, info, reloadInfo, toast, fail, ask, pending, go]);

  useEffect(() => {
    const k = (e: KeyboardEvent) => {
      if (document.querySelector('dialog[open]')) return;
      const mod = e.ctrlKey || e.metaKey;
      if (mod && !e.shiftKey && !e.altKey && /^[1-8]$/.test(e.key)) { e.preventDefault(); go(VIEWS[Number(e.key) - 1]); }
      else if (mod && e.key.toLowerCase() === 'f') { const s = document.querySelector<HTMLInputElement>('.ot-main [data-search]'); if (s) { e.preventDefault(); s.focus(); s.select(); } }
      else if (mod && e.key.toLowerCase() === 'o') { e.preventDefault(); setPending({ view: 'documents', id: -1 }); go('documents'); }
    };
    window.addEventListener('keydown', k);
    return () => window.removeEventListener('keydown', k);
  }, [go]);

  if (!ctx || !settings) {
    return (
      <div className="ou-app ot-app">
        <div className="ou-toolbar ot-toolbar"><Brand /></div>
        <div className="ou-workspace">{loadErr ? <div className="ou-empty"><b>{t('startFailed')}</b><span>{loadErr}</span></div> : <div className="ou-empty"><span className="ou-spinner" /></div>}</div>
        <footer className="ou-statusbar" />
      </div>
    );
  }

  const eng = engines.find((e) => e.id === settings.engine);
  const swap = () => void saveSettings({ ...settings, src: settings.tgt, tgt: settings.src });
  const navCount = (v: View) => {
    const c = info?.counts;
    if (!c) return null;
    if (v === 'documents') return c.docs;
    if (v === 'history') return c.history;
    if (v === 'terms') return c.terms;
    if (v === 'dicts') return c.dicts;
    return null;
  };

  return (
    <AppCtx.Provider value={ctx}>
      <div className="ou-app ot-app">
        <div className="ou-toolbar ot-toolbar" role="toolbar" aria-label="OpenTranslate">
          <Brand />
          <span className="ou-sep" />
          <LangSelect value={settings.src} label={t('sourceLang')} testid="src-lang" exclude={settings.tgt} onChange={(v) => void saveSettings({ ...settings, src: v })} />
          <button className="ou-icon-btn ot-swap" aria-label={t('swap')} title={t('swap')} data-testid="swap" onClick={swap}><svg viewBox="0 0 16 16" aria-hidden="true"><path d="M2.5 5.5h10M10 3l2.5 2.5L10 8M13.5 10.5h-10M6 8l-2.5 2.5L6 13" /></svg></button>
          <LangSelect value={settings.tgt} label={t('targetLang')} testid="tgt-lang" exclude={settings.src} onChange={(v) => void saveSettings({ ...settings, tgt: v })} />
          <span className="ou-sep" />
          <select className="ou-select ot-engine" aria-label={t('engine')} title={t('engine')} value={settings.engine} data-testid="engine" onChange={(e) => void saveSettings({ ...settings, engine: e.target.value as Settings['engine'] })}>
            {ENGINES.map((id) => {
              const s = engines.find((x) => x.id === id);
              return <option key={id} value={id} disabled={!s?.available && id !== settings.engine}>{engineName(t, id)}{s && !s.available ? ` (${reasonText(t, s)})` : ''}</option>;
            })}
          </select>
          {isCloud(settings.engine) && <span className="ou-badge ou-warn ot-online" data-testid="online-badge" title={t('onlineHint', { host: eng?.host ?? '' })}><Icon name="alert" />{t('online', { host: eng?.host ?? '' })}</span>}
          {!isCloud(settings.engine) && <span className="ou-badge ou-ok ot-online" title={t('offlineHint')}><Icon name="shield" />{t(settings.engine === 'builtin' ? 'offline' : 'localOnly')}</span>}
          <span className="ou-grow" />
        </div>
        <div className="ou-workspace">
          <aside className="ou-panel ou-side" style={{ flex: `0 0 ${sideW}px` }}>
            <div className="ou-panel-body">
              <nav className="ou-nav" aria-label={t('navigation')}>
                {VIEWS.map((v, i) => {
                  const n = navCount(v);
                  return (
                    <button key={v} aria-current={view === v ? 'page' : undefined} title={`${t(`nav.${v}` as Key)} (Ctrl+${i + 1})`} onClick={() => go(v)} data-nav={v}>
                      <Icon name={NAV_ICON[v]} /><span className="ou-trunc">{t(`nav.${v}` as Key)}</span>
                      {n != null && <span className="ou-count">{fmtNumber(n, locale)}</span>}
                    </button>
                  );
                })}
              </nav>
            </div>
          </aside>
          <div {...sideHandle} aria-label={t('resizeNav')} />
          {view === 'translate' && <TranslateView />}
          {view === 'documents' && <DocumentsView />}
          {view === 'batch' && <BatchView />}
          {view === 'history' && <HistoryView />}
          {view === 'terms' && <TermsView />}
          {view === 'dicts' && <DictsView />}
          {view === 'engines' && <EnginesView />}
          {view === 'settings' && <SettingsView />}
        </div>
        <footer className="ou-statusbar" data-testid="statusbar">
          <span className="ot-sb-item" data-testid="sb-engine"><span className={`ou-dot ${eng?.available ? 'ou-ok' : 'ou-warn'}`} />{engineName(t, settings.engine)}{eng && !eng.available ? `: ${reasonText(t, eng)}` : ''}</span>
          <span className="ot-sb-item">{settings.src} → {settings.tgt}</span>
          {counts && <span className="ot-sb-item" data-testid="sb-counts">{t('sbCounts', { n: fmtNumber(counts.total, locale), d: fmtNumber(counts.done, locale), a: fmtNumber(counts.approved, locale) })}</span>}
          {counts && counts.issues > 0 && <span className="ot-sb-item ot-warn">{t('sbIssues', { n: counts.issues })}</span>}
          <span className="ou-grow" />
          {info && <span className="ot-sb-item">{t('sbTm', { n: fmtNumber(info.counts.tm, locale) })}</span>}
          {info && <span className="ot-sb-item">{t('sbTerms', { n: fmtNumber(info.counts.terms, locale) })}</span>}
          {info && <span className="ot-sb-path" title={info.db}>{t('sbData', { p: info.data })}</span>}
        </footer>
        <Toasts items={toasts} dismiss={(id) => setToasts((l) => l.filter((x) => x.id !== id))} closeLabel={t('close')} />
        {asks[0] && <AskDialog key={asks.length} spec={asks[0].spec} onDone={(ok) => { const a = asks[0]; setAsks((l) => l.slice(1)); a.done(ok); }} />}
      </div>
    </AppCtx.Provider>
  );
}

import { useCallback, useEffect, useRef, useState } from 'react';
import { api, isDesktop, type AlertEvent, type Info, type RecordStatus, type Rule, type Sample } from './api';
import { initialLang, translate, type Key, type Lang } from './i18n';
import { CHARTS, formatCount, formatPct, formatRate, formatSize, formatTemp, formatUnit, METRICS, parseCharts, val, type ChartId } from './model';
import { MIcon, SLOTS, type T } from './parts';
import { Icon, Toasts, useSplitter, type Toast } from './ui';
import { Alerts, Disks, Gpu, Memory, Network, Overview, Processes, Processor, Sensors, Statistics, type Ctx } from './views';

const KEEP = 3600;
const VIEWS = ['overview', 'cpu', 'memory', 'disks', 'network', 'gpu', 'processes', 'sensors', 'stats', 'alerts'] as const;
type View = (typeof VIEWS)[number];
const VIEW_LABEL: Record<View, Key> = { overview: 'overview', cpu: 'cpu', memory: 'memory', disks: 'disks', network: 'network', gpu: 'gpu', processes: 'processes', sensors: 'sensors', stats: 'statistics', alerts: 'alerts' };
const VIEW_ICON: Record<View, string> = { overview: 'overview', cpu: 'cpu', memory: 'memory', disks: 'disk', network: 'network', gpu: 'gpu', processes: 'processes', sensors: 'sensors', stats: 'stats', alerts: 'alerts' };
const CHART_LABEL: Record<ChartId, Key> = { cpu: 'cpu', mem: 'memory', disk: 'disk', net: 'network', gpu: 'gpu', cores: 'cores', sensors: 'sensors' };

function applyTheme(theme: string) {
  if (theme === 'system') document.documentElement.removeAttribute('data-theme');
  else document.documentElement.setAttribute('data-theme', theme);
}

const stored = (k: string, d: number) => Number(localStorage.getItem(k)) || d;
const fileName = (p: string) => p.split(/[\\/]/).pop() ?? p;

export function App() {
  const [lang, setLang] = useState<Lang>(initialLang);
  const [theme, setTheme] = useState(() => localStorage.getItem('openmonitor.theme') ?? 'system');
  const [scale, setScale] = useState(() => stored('openmonitor.scale', 100));
  const [interval, setIntervalMs] = useState(() => stored('openmonitor.interval', 1000));
  const [charts, setCharts] = useState(() => parseCharts(localStorage.getItem('openmonitor.charts')));
  const [gpuOn, setGpuOn] = useState(() => localStorage.getItem('openmonitor.gpu') !== 'off');
  const [recMax, setRecMax] = useState(() => stored('openmonitor.recordMb', 50));
  const [view, setView] = useState<View>(() => (VIEWS as readonly string[]).includes(localStorage.getItem('openmonitor.view') ?? '') ? localStorage.getItem('openmonitor.view') as View : 'overview');
  const t = useCallback<T>((k, v) => translate(lang, k, v), [lang]);
  const locale = lang === 'de' ? 'de-CH' : 'en-GB';
  const [samples, setSamples] = useState<Sample[]>([]);
  const [info, setInfo] = useState<Info | null>(null);
  const [paused, setPaused] = useState(false);
  const [settings, setSettings] = useState(false);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [rules, setRulesState] = useState<Rule[]>([]);
  const [events, setEvents] = useState<AlertEvent[]>([]);
  const [unseen, setUnseen] = useState(0);
  const [rec, setRec] = useState<RecordStatus | null>(null);
  const [sideW, sideHandle] = useSplitter(196, 150, 320, 'before', 'openmonitor.side');
  const last = useRef(-1);
  const lastSeq = useRef(0);
  const viewRef = useRef(view);

  const toast = useCallback((x: Omit<Toast, 'id'>) => {
    const id = Date.now() + Math.random();
    setToasts((l) => [...l.slice(-2), { ...x, id }]);
    setTimeout(() => setToasts((l) => l.filter((y) => y.id !== id)), 6000);
  }, []);
  const fail = useCallback((e: unknown) => toast({ kind: 'error', title: t('failed'), text: String((e as Error)?.message ?? e) }), [toast, t]);

  useEffect(() => { applyTheme(theme); localStorage.setItem('openmonitor.theme', theme); }, [theme]);
  useEffect(() => { document.documentElement.lang = lang; localStorage.setItem('openmonitor.lang', lang); }, [lang]);
  useEffect(() => {
    document.documentElement.style.zoom = scale === 100 ? '' : String(scale / 100);
    localStorage.setItem('openmonitor.scale', String(scale));
  }, [scale]);
  useEffect(() => { localStorage.setItem('openmonitor.charts', [...charts].join(',')); }, [charts]);
  useEffect(() => { localStorage.setItem('openmonitor.gpu', gpuOn ? 'on' : 'off'); }, [gpuOn]);
  useEffect(() => { localStorage.setItem('openmonitor.recordMb', String(recMax)); }, [recMax]);
  useEffect(() => {
    viewRef.current = view;
    localStorage.setItem('openmonitor.view', view);
    if (view === 'alerts') setUnseen(0);
  }, [view]);

  useEffect(() => {
    void api.info().then(setInfo, fail);
    void api.alertsGet().then(setRulesState, fail);
    void api.recordStatus().then(setRec, () => undefined);
  }, []);

  useEffect(() => {
    if (paused) { void api.stop(); return; }
    localStorage.setItem('openmonitor.interval', String(interval));
    let alive = true;
    last.current = -1;
    setSamples([]);
    void api.start(interval, gpuOn).then(() => api.info()).then((i) => { if (alive) setInfo(i); }).catch(fail);
    const id = setInterval(async () => {
      try {
        const fresh = await api.samples(last.current);
        if (!alive || !fresh.length) return;
        last.current = fresh[fresh.length - 1].at_ms;
        setSamples((l) => [...l, ...fresh].slice(-KEEP));
      } catch { return; }
    }, Math.min(interval, 500));
    return () => { alive = false; clearInterval(id); };
  }, [interval, paused, gpuOn]);

  useEffect(() => {
    const id = setInterval(async () => {
      try {
        const fresh = await api.alertEvents(lastSeq.current);
        if (!fresh.length) return;
        lastSeq.current = fresh[fresh.length - 1].seq;
        setEvents((l) => [...l, ...fresh].slice(-500));
        if (viewRef.current !== 'alerts') setUnseen((n) => n + fresh.length);
        const e = fresh[fresh.length - 1];
        const unit = METRICS[e.metric].unit;
        toast({ kind: 'warn', title: t('alert'), text: t('alertText', { metric: t(`metric.${e.metric}` as Key) + (e.subject ? ` (${e.subject})` : ''), value: formatUnit(e.value, unit, locale), cond: METRICS[e.metric].below ? t('below') : t('above'), threshold: formatUnit(e.threshold, unit, locale) }) });
      } catch { return; }
    }, 1000);
    return () => clearInterval(id);
  }, [t, locale, toast]);

  useEffect(() => {
    if (!rec?.active) return;
    const id = setInterval(() => {
      void api.recordStatus().then((s) => {
        setRec(s);
        if (!s.active && s.error) toast({ kind: 'error', title: t('recordError'), text: s.error });
      }, () => undefined);
    }, 2000);
    return () => clearInterval(id);
  }, [rec?.active, t, toast]);

  const setRules = (next: Rule[]) => {
    setRulesState(next);
    api.alertsSet(next).catch((e) => { toast({ kind: 'error', title: t('notSaved'), text: String((e as Error)?.message ?? e) }); void api.alertsGet().then(setRulesState); });
  };

  const clearEvents = () => { void api.alertsClear().then(() => { setEvents([]); setUnseen(0); }, fail); };

  const toggleRecord = async () => {
    try {
      if (rec?.active) {
        const s = await api.recordStop();
        setRec(s);
        toast({ kind: 'ok', title: t('recordStopped'), text: t('recordRows', { rows: formatCount(s.rows, locale), file: s.file }) });
      } else {
        const s = await api.recordStart(recMax);
        setRec(s);
        toast({ kind: 'ok', title: t('recordStarted'), text: s.file });
      }
    } catch (e) { fail(e); }
  };

  const exportCsv = async () => {
    try {
      if (isDesktop()) {
        const p = await api.saveCsv();
        if (p) toast({ kind: 'ok', title: t('saved'), text: t('savedTo', { path: p }) });
      } else {
        const csv = await api.exportCsv();
        const a = document.createElement('a');
        a.href = URL.createObjectURL(new Blob([csv], { type: 'text/csv' }));
        a.download = `openmonitor-${new Date().toISOString().slice(0, 19).replace(/[:T]/g, '-')}.csv`;
        a.click();
        URL.revokeObjectURL(a.href);
        toast({ kind: 'ok', title: t('downloaded') });
      }
    } catch (e) { fail(e); }
  };

  const cur = samples[samples.length - 1];
  const mean = (f: (s: Sample) => number) => (samples.length ? samples.reduce((n, s) => n + f(s), 0) / samples.length : 0);
  const ctx: Ctx | null = cur ? { t, locale, samples, cur, info } : null;
  const dir = info?.data_dir ?? '–';

  const navValue = (v: View): string | undefined => {
    if (!cur) return undefined;
    switch (v) {
      case 'cpu': return formatPct(cur.cpu, locale);
      case 'memory': return cur.mem_total ? formatPct((cur.mem_used * 100) / cur.mem_total, locale) : undefined;
      case 'disks': return formatRate(cur.disk_read_bps + cur.disk_write_bps, locale);
      case 'network': return formatRate(cur.net_rx_bps + cur.net_tx_bps, locale);
      case 'gpu': { const g = val(cur.gpu)?.[0]; const u = g ? val(g.util) : null; return u === null ? '–' : formatPct(u, locale); }
      case 'sensors': { const ts = val(cur.temps); return ts?.length ? formatTemp(Math.max(...ts.map((x) => x.celsius)), locale) : '–'; }
      default: return undefined;
    }
  };

  const body = () => {
    if (view === 'processes') return <Processes t={t} locale={locale} onError={fail} />;
    if (view === 'alerts') return <div className="om-view"><Alerts t={t} locale={locale} rules={rules} setRules={setRules} events={events} clear={clearEvents} dir={dir} /></div>;
    if (!ctx) return <div className="ou-empty"><span className="ou-spinner" /><span>{paused ? t('paused') : t('waiting')}</span></div>;
    const inner = {
      overview: <Overview c={ctx} charts={charts} />,
      cpu: <Processor c={ctx} />,
      memory: <Memory c={ctx} />,
      disks: <Disks c={ctx} />,
      network: <Network c={ctx} />,
      gpu: <Gpu c={ctx} />,
      sensors: <Sensors c={ctx} />,
      stats: <Statistics c={ctx} />,
    }[view];
    return <div className="om-view">{inner}</div>;
  };

  return (
    <div className="ou-app om-app">
      <div className="ou-toolbar" role="toolbar" aria-label="OpenMonitor">
        <div className="om-brand"><svg viewBox="0 0 18 18" aria-hidden="true"><rect x="1.5" y="1.5" width="15" height="15" rx="3" fill="var(--ou-accent)" /><path d="M4 11h2.5l1.5-4 2 6 1.5-3H14" fill="none" stroke="var(--ou-accent-text)" strokeWidth="1.5" strokeLinejoin="round" strokeLinecap="round" /></svg>OpenMonitor</div>
        <span className="ou-sep" />
        <label className="om-interval">{t('interval')}
          <select className="ou-select" aria-label={t('interval')} value={interval} onChange={(e) => setIntervalMs(Number(e.target.value))}>
            {[250, 500, 1000, 2000, 5000].map((n) => <option key={n} value={n}>{(n / 1000).toLocaleString(locale)} s</option>)}
          </select>
        </label>
        <button className="ou-btn" onClick={() => setPaused((p) => !p)}><Icon name={paused ? 'play' : 'stop'} />{paused ? t('resume') : t('pause')}</button>
        <button className={`ou-btn om-rec${rec?.active ? ' om-on' : ''}`} aria-pressed={!!rec?.active} onClick={() => void toggleRecord()}><MIcon name="record" />{rec?.active ? t('stopRecord') : t('record')}</button>
        <span className="ou-grow" />
        <button className="ou-btn" disabled={!samples.length} onClick={() => void exportCsv()}><Icon name="download" />{t('exportCsv')}</button>
        <button className="ou-icon-btn" aria-label={t('settings')} title={t('settings')} onClick={() => setSettings(true)}><Icon name="gear" /></button>
      </div>
      <div className="ou-workspace">
        <aside className="ou-panel ou-side" style={{ flex: `0 0 ${sideW}px` }}>
          <nav className="ou-nav om-nav" aria-label={t('views')}>
            {VIEWS.map((v) => (
              <button key={v} data-view={v} aria-current={view === v ? 'page' : undefined} onClick={() => setView(v)}>
                <MIcon name={VIEW_ICON[v]} /><span className="om-navlabel">{t(VIEW_LABEL[v])}</span>
                {v === 'alerts' && unseen > 0 ? <span className="ou-badge ou-warn om-navbadge">{t('newAlerts', { n: unseen })}</span>
                  : navValue(v) !== undefined && <span className="ou-count">{navValue(v)}</span>}
              </button>
            ))}
          </nav>
        </aside>
        <div {...sideHandle} aria-label="Resize sidebar" />
        <main className="ou-panel om-main" aria-label={t(VIEW_LABEL[view])}>
          {body()}
          <Toasts items={toasts} dismiss={(id) => setToasts((l) => l.filter((x) => x.id !== id))} />
        </main>
      </div>
      <footer className="ou-statusbar">
        <span>{paused ? t('paused') : t('samples', { n: samples.length.toLocaleString(locale) })}</span>
        <span>{t('history', { s: Math.round((Math.min(samples.length, SLOTS) * interval) / 1000) })}</span>
        {rec?.active && <span className="om-recstat" title={rec.file}><i className="om-recdot" />{t('recording', { file: fileName(rec.file), size: formatSize(rec.total_bytes, locale) })}</span>}
        {events.length > 0 && <button className="om-statbtn" onClick={() => setView('alerts')}><Icon name="alert" />{t('events')}: {formatCount(events.length, locale)}</button>}
        <span className="ou-grow" />
        {cur && <span className="om-overhead">{t('overhead', { cpu: formatPct(mean((s) => s.self_cpu), locale), ms: mean((s) => s.sample_ms).toLocaleString(locale, { maximumFractionDigits: 2 }), mb: (cur.self_rss / 1e6).toLocaleString(locale, { maximumFractionDigits: 1 }) })}</span>}
      </footer>
      {settings && (
        <dialog className="ou-dialog om-settings" ref={(d) => { if (d && !d.open) d.showModal(); }} onClose={() => setSettings(false)} aria-labelledby="set-title">
          <header id="set-title">{t('settings')}</header>
          <div className="ou-dialog-body ou-settings">
            <div className="ou-setting"><div>{t('language')}</div><select className="ou-select" aria-label={t('language')} value={lang} onChange={(e) => setLang(e.target.value as Lang)}><option value="de">Deutsch (Schweiz)</option><option value="en">English</option></select></div>
            <div className="ou-setting"><div>{t('theme')}</div><select className="ou-select" aria-label={t('theme')} value={theme} onChange={(e) => setTheme(e.target.value)}><option value="system">{t('theme.system')}</option><option value="light">{t('theme.light')}</option><option value="dark">{t('theme.dark')}</option></select></div>
            <div className="ou-setting"><div>{t('scale')}</div><select className="ou-select" aria-label={t('scale')} value={scale} onChange={(e) => setScale(Number(e.target.value))}>{[90, 100, 110, 125, 150, 175, 200].map((n) => <option key={n} value={n}>{n} %</option>)}</select></div>
            <fieldset className="om-fieldset">
              <legend>{t('charts')}</legend>
              {CHARTS.map((c) => (
                <label key={c} className="ou-check"><input type="checkbox" checked={charts.has(c)} onChange={(e) => setCharts((s) => { const n = new Set(s); if (e.target.checked) n.add(c); else n.delete(c); return n; })} />{t(CHART_LABEL[c])}</label>
              ))}
            </fieldset>
            <label className="ou-check om-setcheck"><input type="checkbox" checked={gpuOn} onChange={(e) => setGpuOn(e.target.checked)} />{t('gpuMonitoring')}</label>
            <div className="ou-setting"><div>{t('recordMax')}</div><select className="ou-select" aria-label={t('recordMax')} value={recMax} onChange={(e) => setRecMax(Number(e.target.value))}>{[10, 50, 100, 500].map((n) => <option key={n} value={n}>{n} MB</option>)}</select></div>
            <p className="om-note">{t('recordHint', { dir: info?.data_dir ? `${info.data_dir}${info.data_dir.includes('\\') ? '\\' : '/'}recordings` : '–' })}</p>
          </div>
          <footer><button className="ou-btn ou-primary" autoFocus onClick={() => setSettings(false)}>OK</button></footer>
        </dialog>
      )}
    </div>
  );
}

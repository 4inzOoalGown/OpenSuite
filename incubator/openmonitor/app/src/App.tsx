import { useCallback, useEffect, useRef, useState } from 'react';
import { api, isDesktop, type Sample } from './api';
import { initialLang, translate, type Key, type Lang } from './i18n';
import { formatBytes, formatPct, formatRate, niceMax, path, toCsv } from './model';
import { Icon, Toasts, type Toast } from './ui';

type T = (k: Key, v?: Record<string, string | number>) => string;
const SLOTS = 120;
const KEEP = 3600;

function applyTheme(theme: string) {
  if (theme === 'system') document.documentElement.removeAttribute('data-theme');
  else document.documentElement.setAttribute('data-theme', theme);
}

interface Series { label: string; values: number[]; cls: string; text: string }

function Chart({ title, series, max, axis, id }: { title: string; series: Series[]; max: number; axis: string; id: string }) {
  const W = 600;
  const H = 160;
  return (
    <section className="ou-panel om-card" aria-labelledby={`${id}-t`}>
      <div className="om-card-head">
        <b id={`${id}-t`}>{title}</b>
        <span className="ou-grow" />
        {series.map((s) => <span key={s.label} className={`om-legend ${s.cls}`}><i />{s.label} <b className="om-val">{s.text}</b></span>)}
      </div>
      <div className="om-plot">
        <span className="om-axis">{axis}</span>
        <svg viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="none" role="img" aria-label={title}>
          {[0.25, 0.5, 0.75].map((f) => <line key={f} x1="0" x2={W} y1={H * f} y2={H * f} className="om-grid" />)}
          {series.map((s) => <path key={s.label} d={path(s.values, max, W, H, SLOTS)} className={`om-line ${s.cls}`} vectorEffect="non-scaling-stroke" />)}
        </svg>
      </div>
    </section>
  );
}

export function App() {
  const [lang, setLang] = useState<Lang>(initialLang);
  const [theme, setTheme] = useState(() => localStorage.getItem('openmonitor.theme') ?? 'system');
  const [scale, setScale] = useState(() => Number(localStorage.getItem('openmonitor.scale')) || 100);
  const [interval, setIntervalMs] = useState(() => Number(localStorage.getItem('openmonitor.interval')) || 1000);
  const t = useCallback<T>((k, v) => translate(lang, k, v), [lang]);
  const locale = lang === 'de' ? 'de-CH' : 'en-GB';
  const [samples, setSamples] = useState<Sample[]>([]);
  const [paused, setPaused] = useState(false);
  const [settings, setSettings] = useState(false);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const last = useRef(-1);

  const toast = useCallback((x: Omit<Toast, 'id'>) => {
    const id = Date.now() + Math.random();
    setToasts((l) => [...l.slice(-2), { ...x, id }]);
    setTimeout(() => setToasts((l) => l.filter((y) => y.id !== id)), 5000);
  }, []);

  useEffect(() => { applyTheme(theme); localStorage.setItem('openmonitor.theme', theme); }, [theme]);
  useEffect(() => { document.documentElement.lang = lang; localStorage.setItem('openmonitor.lang', lang); }, [lang]);
  useEffect(() => {
    document.documentElement.style.zoom = scale === 100 ? '' : String(scale / 100);
    localStorage.setItem('openmonitor.scale', String(scale));
  }, [scale]);

  useEffect(() => {
    if (paused) { void api.stop(); return; }
    localStorage.setItem('openmonitor.interval', String(interval));
    let alive = true;
    last.current = -1;
    setSamples([]);
    void api.start(interval).catch((e) => toast({ kind: 'error', title: t('failed'), text: String(e?.message ?? e) }));
    const id = setInterval(async () => {
      try {
        const fresh = await api.samples(last.current);
        if (!alive || !fresh.length) return;
        last.current = fresh[fresh.length - 1].at_ms;
        setSamples((l) => [...l, ...fresh].slice(-KEEP));
      } catch { return; }
    }, Math.min(interval, 500));
    return () => { alive = false; clearInterval(id); };
  }, [interval, paused]);

  const exportCsv = async () => {
    const csv = toCsv(samples);
    try {
      if (isDesktop()) {
        const p = await api.saveCsv(csv);
        if (p) toast({ kind: 'ok', title: t('saved'), text: t('savedTo', { path: p }) });
      } else {
        const a = document.createElement('a');
        a.href = URL.createObjectURL(new Blob([csv], { type: 'text/csv' }));
        a.download = `openmonitor-${new Date().toISOString().slice(0, 19).replace(/[:T]/g, '-')}.csv`;
        a.click();
        URL.revokeObjectURL(a.href);
        toast({ kind: 'ok', title: t('downloaded') });
      }
    } catch (e) { toast({ kind: 'error', title: t('failed'), text: String((e as Error).message ?? e) }); }
  };

  const view = samples.slice(-SLOTS);
  const cur = samples[samples.length - 1];
  const col = (f: (s: Sample) => number) => view.map(f);
  const diskMax = niceMax(Math.max(0, ...view.map((s) => Math.max(s.disk_read_bps, s.disk_write_bps))), 1e6);
  const netMax = niceMax(Math.max(0, ...view.map((s) => Math.max(s.net_rx_bps, s.net_tx_bps))), 1e5);
  const mean = (f: (s: Sample) => number) => (samples.length ? samples.reduce((n, s) => n + f(s), 0) / samples.length : 0);

  return (
    <div className="ou-app om-app">
      <div className="ou-toolbar" role="toolbar" aria-label="OpenMonitor">
        <div className="om-brand"><svg viewBox="0 0 18 18" aria-hidden="true"><rect x="1.5" y="1.5" width="15" height="15" rx="3" fill="var(--ou-accent)" /><path d="M4 11h2.5l1.5-4 2 6 1.5-3H14" fill="none" stroke="var(--ou-accent-text)" strokeWidth="1.5" strokeLinejoin="round" strokeLinecap="round" /></svg>OpenMonitor</div>
        <span className="ou-sep" />
        <label className="om-interval">{t('interval')}
          <select className="ou-select" aria-label={t('interval')} value={interval} onChange={(e) => setIntervalMs(Number(e.target.value))}>
            {[500, 1000, 2000, 5000].map((n) => <option key={n} value={n}>{(n / 1000).toLocaleString(locale)} s</option>)}
          </select>
        </label>
        <button className="ou-btn" onClick={() => setPaused((p) => !p)}><Icon name={paused ? 'play' : 'stop'} />{paused ? t('resume') : t('pause')}</button>
        <span className="ou-grow" />
        <button className="ou-btn" disabled={!samples.length} onClick={() => void exportCsv()}><Icon name="download" />{t('exportCsv')}</button>
        <button className="ou-icon-btn" aria-label={t('settings')} title={t('settings')} onClick={() => setSettings(true)}><Icon name="gear" /></button>
      </div>
      <main className="om-main">
        {!cur ? <div className="ou-empty"><span className="ou-spinner" /><span>{paused ? t('paused') : t('waiting')}</span></div> : (
          <div className="om-grid">
            <Chart id="cpu" title={t('cpu')} max={100} axis="100 %" series={[{ label: t('used'), values: col((s) => s.cpu), cls: 'om-s1', text: formatPct(cur.cpu, locale) }]} />
            <Chart id="mem" title={t('memory')} max={cur.mem_total || 1} axis={formatBytes(cur.mem_total, locale)} series={[
              { label: t('used'), values: col((s) => s.mem_used), cls: 'om-s1', text: `${formatBytes(cur.mem_used, locale)} ${t('of', { total: formatBytes(cur.mem_total, locale) })}` },
              ...(cur.swap_total ? [{ label: t('swap'), values: col((s) => (s.swap_used / (s.swap_total || 1)) * (cur.mem_total || 1)), cls: 'om-s2', text: formatBytes(cur.swap_used, locale) }] : []),
            ]} />
            <Chart id="disk" title={t('disk')} max={diskMax} axis={formatRate(diskMax, locale)} series={[
              { label: t('read'), values: col((s) => s.disk_read_bps), cls: 'om-s1', text: formatRate(cur.disk_read_bps, locale) },
              { label: t('write'), values: col((s) => s.disk_write_bps), cls: 'om-s2', text: formatRate(cur.disk_write_bps, locale) },
            ]} />
            <Chart id="net" title={t('network')} max={netMax} axis={formatRate(netMax, locale)} series={[
              { label: t('received'), values: col((s) => s.net_rx_bps), cls: 'om-s1', text: formatRate(cur.net_rx_bps, locale) },
              { label: t('sent'), values: col((s) => s.net_tx_bps), cls: 'om-s2', text: formatRate(cur.net_tx_bps, locale) },
            ]} />
            <section className="ou-panel om-card om-cores" aria-labelledby="cores-t">
              <div className="om-card-head"><b id="cores-t">{t('cores')}</b><span className="ou-grow" /><span className="om-muted">{cur.cores.length}</span></div>
              <div className="om-bars">
                {cur.cores.map((c, i) => <div key={i} className="om-bar" title={`${i}: ${formatPct(c, locale)}`}><div style={{ height: `${Math.min(100, c)}%` }} /><span>{i}</span></div>)}
              </div>
            </section>
            <section className="ou-panel om-card om-sensors" aria-labelledby="sens-t">
              <div className="om-card-head"><b id="sens-t">{t('sensors')}</b></div>
              {cur.temps.state === 'available' ? (
                <table className="ou-table ou-dense"><thead><tr><th>{t('sensor')}</th><th className="ou-num">{t('value')}</th></tr></thead>
                  <tbody>{cur.temps.value.map((s) => <tr key={s.label}><td>{s.label}</td><td className="ou-num">{s.celsius.toLocaleString(locale, { maximumFractionDigits: 1 })} °C</td></tr>)}</tbody></table>
              ) : <div className="om-unavail" title={cur.temps.reason}><b>{t('unavailable')}</b><span>{t('noSensors')}</span></div>}
              <div className="om-card-head om-sub"><b>{t('gpu')}</b></div>
              {cur.gpu.state === 'available' ? <div className="om-unavail">{formatPct(cur.gpu.value, locale)}</div> : <div className="om-unavail" title={cur.gpu.reason}><b>{t('unavailable')}</b><span>{t('noGpu')}</span></div>}
            </section>
          </div>
        )}
        <Toasts items={toasts} dismiss={(id) => setToasts((l) => l.filter((x) => x.id !== id))} />
      </main>
      <footer className="ou-statusbar">
        <span>{paused ? t('paused') : t('samples', { n: samples.length.toLocaleString(locale) })}</span>
        <span>{t('history', { s: Math.round((Math.min(samples.length, SLOTS) * interval) / 1000) })}</span>
        <span className="ou-grow" />
        {cur && <span className="om-overhead">{t('overhead', { cpu: formatPct(mean((s) => s.self_cpu), locale), ms: mean((s) => s.sample_ms).toLocaleString(locale, { maximumFractionDigits: 2 }), mb: (cur.self_rss / 1e6).toLocaleString(locale, { maximumFractionDigits: 1 }) })}</span>}
      </footer>
      {settings && (
        <dialog className="ou-dialog" ref={(d) => { if (d && !d.open) d.showModal(); }} onClose={() => setSettings(false)} aria-labelledby="set-title">
          <header id="set-title">{t('settings')}</header>
          <div className="ou-dialog-body ou-settings">
            <div className="ou-setting"><div>{t('language')}</div><select className="ou-select" aria-label={t('language')} value={lang} onChange={(e) => setLang(e.target.value as Lang)}><option value="de">Deutsch (Schweiz)</option><option value="en">English</option></select></div>
            <div className="ou-setting"><div>{t('theme')}</div><select className="ou-select" aria-label={t('theme')} value={theme} onChange={(e) => setTheme(e.target.value)}><option value="system">{t('theme.system')}</option><option value="light">{t('theme.light')}</option><option value="dark">{t('theme.dark')}</option></select></div>
            <div className="ou-setting"><div>{t('scale')}</div><select className="ou-select" aria-label={t('scale')} value={scale} onChange={(e) => setScale(Number(e.target.value))}>{[90, 100, 110, 125, 150, 175, 200].map((n) => <option key={n} value={n}>{n} %</option>)}</select></div>
          </div>
          <footer><button className="ou-btn ou-primary" autoFocus onClick={() => setSettings(false)}>OK</button></footer>
        </dialog>
      )}
    </div>
  );
}

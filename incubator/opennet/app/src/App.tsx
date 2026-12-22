import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { api, parseError, type Info, type Monitor, type Target, type TargetRow } from './api';
import { C, type Ctx, type Notify, type Prefill, type View } from './common';
import { ConnectionView } from './connection';
import { initialLang, translate, translateError, type Key, type Lang, type Tr } from './i18n';
import { fmtNumber, fmtTime, isEditable, type Locale } from './model';
import { InternetLogView } from './netlog';
import { ReportsView, ScopeView, SettingsDialog, TargetDialog } from './setup';
import { BandwidthView, DnsView, LatencyView, SnmpView, TraceView } from './tools';
import { TopologyView } from './topology';
import { Confirm, Icon, Toasts, useSplitter, type ConfirmSpec, type Toast } from './ui';
import { DevicesView, HistoryView, InterfacesView, RoutesView, TargetsView } from './views';

function applyTheme(theme: string) {
  if (theme === 'system') document.documentElement.removeAttribute('data-theme');
  else document.documentElement.setAttribute('data-theme', theme);
}

function Brand() {
  return (
    <div className="on-brand">
      <svg viewBox="0 0 18 18" aria-hidden="true"><rect x="1.5" y="1.5" width="15" height="15" rx="3" fill="var(--ou-accent)" /><path d="M9 5.2 5.4 12h7.2z" fill="none" stroke="var(--ou-accent-text)" strokeWidth="1.1" /><circle cx="9" cy="5.2" r="1.7" fill="var(--ou-accent-text)" /><circle cx="5.4" cy="12" r="1.7" fill="var(--ou-accent-text)" /><circle cx="12.6" cy="12" r="1.7" fill="var(--ou-accent-text)" /></svg>
      OpenNet
    </div>
  );
}

type Dlg = { k: 'target'; target: Target | null; address?: string } | { k: 'settings' } | null;

const NAV: { group: Key; items: { v: View; icon: string }[] }[] = [
  { group: 'nav.own', items: [{ v: 'connection', icon: 'link' }, { v: 'internetlog', icon: 'clock' }] },
  { group: 'nav.monitor', items: [{ v: 'targets', icon: 'check' }, { v: 'history', icon: 'clock' }, { v: 'devices', icon: 'box' }, { v: 'topology', icon: 'tree' }] },
  { group: 'nav.diagnostics', items: [{ v: 'latency', icon: 'up' }, { v: 'trace', icon: 'link' }, { v: 'dns', icon: 'search' }, { v: 'snmp', icon: 'file' }, { v: 'bandwidth', icon: 'download' }] },
  { group: 'nav.local', items: [{ v: 'interfaces', icon: 'apps' }, { v: 'routes', icon: 'open' }] },
  { group: 'nav.setup', items: [{ v: 'scope', icon: 'shield' }, { v: 'reports', icon: 'file' }] },
];

export function App() {
  const [lang, setLang] = useState<Lang>(initialLang);
  const [theme, setTheme] = useState(() => localStorage.getItem('opennet.theme') ?? 'system');
  const t = useCallback<Tr>((k, v) => translate(lang, k, v), [lang]);
  const locale: Locale = lang === 'de' ? 'de-CH' : 'en-GB';
  const tErr = useCallback((e: unknown) => translateError(lang, parseError(e), locale), [lang, locale]);
  const [info, setInfo] = useState<Info | null>(null);
  const [targets, setTargets] = useState<TargetRow[]>([]);
  const [mon, setMon] = useState<Monitor | null>(null);
  const [view, setView] = useState<View>(() => (localStorage.getItem('opennet.view') as View) || 'targets');
  const [prefill, setPrefill] = useState<Prefill | null>(null);
  const [sel, setSel] = useState<number | null>(null);
  const [q, setQ] = useState('');
  const [rev, setRev] = useState(0);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [confirm, setConfirm] = useState<ConfirmSpec | null>(null);
  const [dlg, setDlg] = useState<Dlg>(null);
  const [checking, setChecking] = useState(false);
  const [sideW, sideHandle] = useSplitter(200, 160, 320, 'before', 'opennet.sideWidth');
  const [detW, detHandle] = useSplitter(Math.round(Math.min(480, Math.max(340, window.innerWidth * 0.26))), 280, 900, 'after', 'opennet.detailsWidth');
  const searchRef = useRef<HTMLInputElement>(null);

  const toast = useCallback<Notify>((kind, title, text) => {
    const id = Date.now() + Math.random();
    setToasts((l) => [...l.slice(-2), { id, kind, title, text }]);
    setTimeout(() => setToasts((l) => l.filter((y) => y.id !== id)), kind === 'error' ? 9000 : 5000);
  }, []);
  const fail = useCallback((e: unknown) => toast('error', t('failed'), tErr(e)), [t, tErr, toast]);
  const reloadInfo = useCallback(async () => { try { setInfo(await api.info()); } catch (e) { fail(e); } }, [fail]);
  const reloadTargets = useCallback(async () => { try { setTargets(await api.targets()); } catch (e) { fail(e); } }, [fail]);
  const reloadMon = useCallback(async () => { try { setMon(await api.monitor()); } catch (e) { fail(e); } }, [fail]);

  useEffect(() => { void reloadInfo(); void reloadTargets(); void reloadMon(); }, []);
  useEffect(() => { applyTheme(theme); localStorage.setItem('opennet.theme', theme); }, [theme]);
  useEffect(() => { document.documentElement.lang = lang; localStorage.setItem('opennet.lang', lang); }, [lang]);
  useEffect(() => { localStorage.setItem('opennet.view', view); }, [view]);
  useEffect(() => {
    const h = setInterval(() => { void api.info().then(setInfo, () => undefined); if (mon?.on) { void api.targets().then(setTargets, () => undefined); void api.monitor().then(setMon, () => undefined); } }, 5000);
    return () => clearInterval(h);
  }, [mon?.on]);

  const go = useCallback((v: View, p?: Prefill) => { setPrefill(p ?? null); setView(v); }, []);
  const refresh = useCallback(async () => { await Promise.all([reloadInfo(), reloadTargets(), reloadMon()]); setRev((r) => r + 1); }, [reloadInfo, reloadTargets, reloadMon]);
  const editTarget = useCallback((id: number | null, address?: string) => {
    const r = id == null ? null : targets.find((x) => x.target.id === id)?.target ?? null;
    setDlg({ k: 'target', target: r, address });
  }, [targets]);
  const selected = targets.find((r) => r.target.id === sel) ?? null;

  const checkSelected = async () => {
    if (!selected) return;
    setChecking(true);
    try {
      const r = await api.check({ id: selected.target.id });
      toast(r.up ? 'ok' : 'warn', t(r.up ? 'checkUp' : 'checkDown', { n: selected.target.name }), r.error ? t(`err.${r.error}` as Key) : undefined);
      await reloadTargets();
      setRev((x) => x + 1);
    } catch (e) { fail(e); } finally { setChecking(false); }
  };
  const toggleMonitor = async () => {
    try { const m = await api.monitorSet(!mon?.on); setMon(m); toast('info', t(m.on ? 'monitorOn' : 'monitorOff')); await reloadInfo(); } catch (e) { fail(e); }
  };

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (document.querySelector('dialog[open]')) return;
      const mod = e.ctrlKey || e.metaKey;
      if ((mod && e.key.toLowerCase() === 'f') || (e.key === '/' && !isEditable(document.activeElement))) { e.preventDefault(); searchRef.current?.focus(); searchRef.current?.select(); return; }
      if (mod && e.key.toLowerCase() === 'n') { e.preventDefault(); editTarget(null); return; }
      if (e.key === 'F5' || (mod && e.key.toLowerCase() === 'r')) { e.preventDefault(); void refresh(); return; }
      if (mod && e.key === ',') { e.preventDefault(); setDlg({ k: 'settings' }); return; }
      if (e.altKey && /^[1-9]$/.test(e.key)) {
        const all = NAV.slice(1).flatMap((g) => g.items);
        const it = all[Number(e.key) - 1];
        if (it) { e.preventDefault(); go(it.v); }
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [editTarget, refresh, go]);

  const ctx: Ctx = useMemo(() => ({
    t, lang, locale, tErr, toast, fail, info, reloadInfo, targets, reloadTargets, reloadMonitor: reloadMon, go, prefill, q, detW, detHandle: detHandle as unknown as Record<string, unknown>, editTarget, confirm: setConfirm,
  }), [t, lang, locale, tErr, toast, fail, info, reloadInfo, targets, reloadTargets, reloadMon, go, prefill, q, detW, detHandle, editTarget]);

  const views: Record<View, ReactNode> = {
    connection: <ConnectionView />,
    internetlog: <InternetLogView />,
    targets: <TargetsView sel={sel} setSel={setSel} />,
    history: <HistoryView />,
    devices: <DevicesView />,
    topology: <TopologyView />,
    latency: <LatencyView />,
    trace: <TraceView />,
    dns: <DnsView />,
    snmp: <SnmpView />,
    bandwidth: <BandwidthView />,
    interfaces: <InterfacesView />,
    routes: <RoutesView />,
    scope: <ScopeView />,
    reports: <ReportsView />,
  };
  const count = (v: View) => (v === 'targets' ? targets.length : null);
  const lim = info?.limits;

  return (
    <C.Provider value={ctx}>
      <div className="ou-app on-app">
        <div className="ou-toolbar on-toolbar-main" role="toolbar" aria-label="OpenNet">
          <Brand />
          <span className="ou-sep" />
          <div className="ou-search on-search">
            <Icon name="search" />
            <input ref={searchRef} className="ou-input" type="search" aria-label={t('search')} placeholder={t('searchPlaceholder')} value={q} spellCheck={false}
              onChange={(e) => setQ(e.target.value)} onKeyDown={(e) => { if (e.key === 'Escape') setQ(''); }} />
            <kbd>Ctrl F</kbd>
          </div>
          <span className="ou-sep" />
          <button className="ou-btn ou-primary" disabled={!selected || view !== 'targets' || checking} title={`${t('checkNow')} (Enter)`} onClick={() => void checkSelected()}>{checking ? <span className="ou-spinner" /> : <Icon name="play" />}<span>{t('checkNow')}</span></button>
          <button className="ou-btn" title={`${t('addTarget')} (Ctrl+N)`} aria-label={t('addTarget')} onClick={() => editTarget(null)}><Icon name="plus" /><span>{t('addTarget')}</span></button>
          <button className="ou-btn" title={`${t('refresh')} (F5)`} aria-label={t('refresh')} onClick={() => void refresh()}><Icon name="refresh" /><span>{t('refresh')}</span></button>
          <span className="ou-grow" />
          <button className="ou-btn on-mon-btn" aria-pressed={!!mon?.on} title={t('monitorHint', { n: mon?.min_interval_s ?? 30 })} onClick={() => void toggleMonitor()} data-monitor={mon?.on ? 'on' : 'off'}>
            <span className={`ou-dot ${mon?.on ? 'ou-ok' : 'on-dot-none'}`} /><span>{t(mon?.on ? 'monitorRunning' : 'monitorPaused')}</span>
          </button>
          <button className="ou-btn" title={t('nav.reports')} aria-label={t('nav.reports')} onClick={() => go('reports')}><Icon name="file" /><span>{t('report')}</span></button>
          <button className="ou-icon-btn" aria-label={t('settings')} title={`${t('settings')} (Ctrl+,)`} onClick={() => setDlg({ k: 'settings' })}><Icon name="gear" /></button>
        </div>
        <div className="on-banner-slot">
          {info && !info.scope_confirmed && (
            <div className="on-banner" role="alert" data-banner="scope">
              <Icon name="alert" /><span>{t('bannerScope')}</span>
              {view !== 'scope' && <button className="ou-btn" onClick={() => go('scope')}>{t('openScope')}</button>}
            </div>
          )}
        </div>
        <div className="ou-workspace">
          <aside className="ou-panel ou-side" style={{ flex: `0 0 ${sideW}px` }}>
            <div className="ou-panel-body">
              <nav className="ou-nav" aria-label={t('navigation')}>
                {NAV.map((g) => (
                  <div key={g.group} className="on-navgroup">
                    <h4>{t(g.group)}</h4>
                    {g.items.map((n) => (
                      <button key={n.v} aria-current={view === n.v ? 'page' : undefined} onClick={() => go(n.v)} data-nav={n.v}>
                        <Icon name={n.icon} /><span className="ou-trunc">{t(`nav.${n.v}` as Key)}</span>
                        {count(n.v) != null && <span className="ou-count">{fmtNumber(count(n.v)!, locale)}</span>}
                        {n.v === 'scope' && info && !info.scope_confirmed && <span className="ou-dot ou-warn" title={t('scopeNotConfirmed')} />}
                      </button>
                    ))}
                  </div>
                ))}
              </nav>
            </div>
          </aside>
          <div {...sideHandle} aria-label={t('resizeNav')} />
          <div className="on-viewhost" key={`${view}-${rev}`}>
            {views[view]}
          </div>
          <Toasts items={toasts} dismiss={(id) => setToasts((l) => l.filter((x) => x.id !== id))} closeLabel={t('close')} />
        </div>
        <footer className="ou-statusbar">
          <span className={`on-sb-item ${info?.scope_confirmed ? '' : 'on-warn'}`} data-sb="scope">{info ? t(info.scope_confirmed ? 'sbScope' : 'sbScopeNo', { n: info.scope_entries }) : t('loading')}</span>
          {info && <span className="on-sb-item" title={info.icmp.available ? undefined : t(`reason.${info.icmp.reason ?? 'icmp_error'}` as Key)} data-sb="icmp">{info.icmp.available ? t('sbIcmp') : t('sbIcmpNo')}</span>}
          {lim && <span className="on-sb-item" data-sb="limits">{t('sbLimits', { r: lim.rate, c: lim.concurrency, h: fmtNumber(lim.host_interval_ms, locale) })}</span>}
          {mon && <span className="on-sb-item">{mon.on ? t('sbMonitor', { d: mon.last_pass ? fmtTime(mon.last_pass, locale) : '–' }) : t('sbMonitorOff')}</span>}
          {info && <span className="on-sb-item" data-sb="issued">{t('sbIssued', { n: fmtNumber(info.issued, locale) })}</span>}
          {info?.bw_server && <span className="on-sb-item">{t('sbBw', { a: info.bw_server })}</span>}
          <span className="ou-grow" />
          <span className="on-sb-path" title={info?.db ?? ''}>{info ? t('sbData', { p: info.data }) : ''}</span>
          {info && <span className="on-sb-item">v{info.version}</span>}
        </footer>
        {dlg?.k === 'target' && (
          <TargetDialog target={dlg.target} address={dlg.address} caps={info?.caps ?? null} onClose={() => setDlg(null)}
            onSaved={(id, name) => { setDlg(null); toast('ok', t('savedTarget', { n: name })); setSel(id); setView('targets'); void reloadTargets(); }} />
        )}
        {dlg?.k === 'settings' && (
          <SettingsDialog t={t} tErr={tErr} lang={lang} setLang={setLang} theme={theme} setTheme={setTheme} locale={locale} onClose={() => setDlg(null)}
            onSaved={() => { setDlg(null); toast('ok', t('settingsSaved')); void reloadInfo(); }} />
        )}
        <Confirm spec={confirm} cancelLabel={t('cancel')} onClose={() => setConfirm(null)} />
      </div>
    </C.Provider>
  );
}

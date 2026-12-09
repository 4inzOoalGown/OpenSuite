import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { api, isDesktop, type Avail, type Device, type Health, type Inventory, type ReportedStatus, type ReportFormat, type Snapshot, type SourceRead } from './api';
import { has, initialLang, smartNamesDe, translate, type Key, type Lang } from './i18n';
import {
  attention, matches, sensorRows, type Attention,
  criticalWarnings, deviceKey, deviceTitle, formatBytes, formatCount, formatTemp, formatTime, linePath, mediaKind, MIME, percent, range, reportName,
  segments, series, smartState, unallocated, val, type Point,
} from './model';
import { Icon, Toasts, useSplitter, type Toast } from './ui';

type Tr = (k: Key, v?: Record<string, string | number>) => string;
type Tab = 'overview' | 'health' | 'info' | 'history';
type View = { kind: 'drive'; name: string } | { kind: 'volumes' } | { kind: 'health' } | { kind: 'temps' } | { kind: 'partitions' };
const FORMATS: ReportFormat[] = ['html', 'csv', 'json', 'text'];
const TABS: Tab[] = ['overview', 'health', 'info', 'history'];

function applyTheme(theme: string) {
  if (theme === 'system') document.documentElement.removeAttribute('data-theme');
  else document.documentElement.setAttribute('data-theme', theme);
}

function reasonText(a: { reason: string; code?: string }, t: Tr): string {
  const k = `reason.${a.code}`;
  if (!a.code || !has(k)) return a.reason;
  return a.code === 'os_error' || a.code === 'invalid_data' ? `${t(k)}: ${a.reason}` : t(k);
}

function Na({ a, t, short, tiny }: { a: { reason: string; code?: string }; t: Tr; short?: boolean; tiny?: boolean }) {
  if (tiny) return <span className="od-na" title={`${t('unavailable')} — ${reasonText(a, t)} (${a.reason})`}>{t('na')}</span>;
  if (short) return <span className="od-na" title={`${reasonText(a, t)} (${a.reason})`}>{t('unavailable')}</span>;
  return <span className="od-na" title={a.reason}>{t('unavailable')} — {reasonText(a, t)}</span>;
}

function V<X>({ a, t, f, short, tiny }: { a: Avail<X>; t: Tr; f?: (v: X) => ReactNode; short?: boolean; tiny?: boolean }) {
  if (a.state === 'unavailable') return <Na a={a} t={t} short={short} tiny={tiny} />;
  return <>{f ? f(a.value) : String(a.value)}</>;
}

function originLabel(id: string | undefined, t: Tr): string {
  if (!id) return '';
  const k = `origin.${id}`;
  return has(k) ? t(k) : id;
}

function statusText(r: ReportedStatus, t: Tr): string {
  const k = `status.${r.status}`;
  const base = has(k) ? t(k) : r.status;
  return r.detail ? `${base} · ${r.detail}` : base;
}

function AttBadge({ a, t }: { a: Attention; t: Tr }) {
  const cls = a === 'bad' ? 'ou-error' : a === 'warn' ? 'ou-warn' : a === 'ok' ? 'ou-ok' : '';
  return <span className={`ou-badge od-att ${cls}`}>{t(`att.${a}` as Key)}</span>;
}

function resultText(v: string, t: Tr): string {
  if (v === 'read') return t('resultRead');
  const m = /^(\d+) (sensors|partitions|attributes)$/.exec(v);
  if (m) return t(m[2] === 'sensors' ? 'sensorCount' : m[2] === 'partitions' ? 'partCount' : 'attrCount', { n: m[1] });
  return v;
}

function SourcesTable({ sources, t }: { sources: SourceRead[]; t: Tr }) {
  return (
    <div className="od-tablewrap">
      <table className="ou-table ou-dense od-sources" aria-label={t('sourcesTitle')}>
        <colgroup><col className="od-c-src" /><col /><col className="od-c-res" /></colgroup>
        <thead><tr><th>{t('source')}</th><th>{t('location')}</th><th>{t('result')}</th></tr></thead>
        <tbody>
          {sources.map((s, i) => (
            <tr key={i}>
              <td>{originLabel(s.id, t)}</td>
              <td className="ou-mono od-loc" title={s.location}>{s.location}</td>
              <td><V a={s.result} t={t} f={(v) => resultText(v, t)} /></td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

function ThermoIcon() {
  return <svg className="ou-icon" viewBox="0 0 16 16" aria-hidden="true"><path d="M6.5 9.2V3a1.5 1.5 0 0 1 3 0v6.2a3 3 0 1 1-3 0z" /><path d="M8 6v5" /></svg>;
}

function DiskIcon() {
  return <svg className="ou-icon" viewBox="0 0 16 16" aria-hidden="true"><rect x="2.5" y="1.5" width="11" height="13" rx="1.5" /><circle cx="8" cy="7" r="2.6" /><path d="M5 12h3" /></svg>;
}

function busLabel(b: string, t: Tr): string {
  const k = `bus.${b}`;
  return has(k) ? t(k) : b.toUpperCase();
}

function kindLabel(k: string, t: Tr): string {
  const key = `ptype.${k}`;
  return has(key) ? t(key) : k;
}

function TempGauge({ h, t, locale }: { h: Health; t: Tr; locale: string }) {
  const cur = h.temperature_c;
  if (cur.state === 'unavailable') return <div className="od-gauge"><Na a={cur} t={t} /></div>;
  const warn = val(h.warning_temperature_c);
  const crit = val(h.critical_temperature_c);
  const top = Math.max(crit ?? 85, warn ?? 0, cur.value + 10);
  const pos = (v: number) => `${percent(v, top)}%`;
  const level = crit !== null && cur.value >= crit ? 'od-crit' : warn !== null && cur.value >= warn ? 'od-warn' : '';
  return (
    <div className="od-gauge">
      <div className={`od-gauge-val ${level}`}>{formatTemp(cur.value, locale)}</div>
      <div className="od-gauge-bar" role="meter" aria-label={t('temperature')} aria-valuemin={0} aria-valuemax={top} aria-valuenow={cur.value}>
        <span className={level} style={{ width: pos(cur.value) }} />
        {warn !== null && <i className="od-mark" style={{ left: pos(warn) }} title={`${t('warningTemp')} ${formatTemp(warn, locale)}`} />}
        {crit !== null && <i className="od-mark od-mark-crit" style={{ left: pos(crit) }} title={`${t('criticalTemp')} ${formatTemp(crit, locale)}`} />}
      </div>
      <div className="od-gauge-scale"><span>0 °C</span><span>{formatTemp(top, locale)}</span></div>
    </div>
  );
}

function MiniChart({ title, points, fmt, t }: { title: string; points: Point[]; fmt: (v: number) => string; t: Tr }) {
  const r = range(points);
  const W = 400;
  const H = 72;
  const last = [...points].reverse().find((p) => p.value !== null);
  return (
    <section className="od-chart" aria-label={title}>
      <div className="od-chart-head"><b>{title}</b><span className="ou-grow" />{last && <span className="od-chart-val">{fmt(last.value!)}</span>}</div>
      {!r ? <div className="od-chart-empty"><span className="od-na">{t('unavailable')}</span></div> : (
        <div className="od-chart-plot">
          <div className="od-chart-axis"><span>{fmt(r[1])}</span><span>{fmt(r[0])}</span></div>
          <svg viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="none" role="img" aria-label={title}>
            <line x1="0" x2={W} y1={H / 2} y2={H / 2} className="od-grid" />
            <path d={linePath(points, W, H - 4, r[0], r[1])} transform="translate(0 2)" className="od-line" vectorEffect="non-scaling-stroke" />
          </svg>
        </div>
      )}
    </section>
  );
}

function PartitionMap({ d, t, locale, sel, onSel }: { d: Device; t: Tr; locale: string; sel: number | null; onSel: (i: number) => void }) {
  const segs = segments(d);
  return (
    <div className="od-map" role="list" aria-label={t('partitionMap')}>
      {segs.map((s, i) => {
        const p = s.partition;
        const label = s.type === 'free' ? t('unallocated') : s.type === 'whole' ? t('wholeDisk') : val(p!.mount) ?? val(p!.label) ?? (val(p!.kind) ? kindLabel(val(p!.kind)!, t) : p!.name);
        const num = p ? val(p.number) : null;
        return (
          <div key={i} role="listitem" className={`od-seg od-seg-${s.type} ${s.index !== undefined ? `od-c${s.index % 6}` : ''}`} aria-selected={s.index !== undefined && s.index === sel}
            style={{ flexGrow: Math.max(s.size / (d.size || 1), 0.0001) }} title={`${num !== null ? `#${num} ` : ''}${label} · ${formatBytes(s.size, locale)}`}
            onClick={() => s.index !== undefined && onSel(s.index)}>
            {s.size / (d.size || 1) >= 0.04 && <><b>{num !== null ? `${num} ` : ''}{label}</b><span>{formatBytes(s.size, locale)}</span></>}
          </div>
        );
      })}
    </div>
  );
}

export function App() {
  const [lang, setLang] = useState<Lang>(initialLang);
  const [theme, setTheme] = useState(() => localStorage.getItem('opendisk.theme') ?? 'system');
  const [scale, setScale] = useState(() => Number(localStorage.getItem('opendisk.scale')) || 100);
  const [format, setFormat] = useState<ReportFormat>(() => (localStorage.getItem('opendisk.format') as ReportFormat) || 'html');
  const t = useCallback<Tr>((k, v) => translate(lang, k, v), [lang]);
  const locale = lang === 'de' ? 'de-CH' : 'en-GB';
  const [inv, setInv] = useState<Inventory | null>(null);
  const [hist, setHist] = useState<Snapshot[]>([]);
  const [loadErr, setLoadErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [view, setView] = useState<View | null>(null);
  const [tab, setTab] = useState<Tab>('overview');
  const [selPart, setSelPart] = useState<number | null>(null);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [settings, setSettings] = useState(false);
  const [query, setQuery] = useState('');
  const [selHealth, setSelHealth] = useState<string | null>(null);
  const [sideW, sideHandle] = useSplitter(260, 200, 440, 'before', 'opendisk.sideWidth');
  const started = useRef(false);

  const toast = useCallback((x: Omit<Toast, 'id'>) => {
    const id = Date.now() + Math.random();
    setToasts((l) => [...l.slice(-2), { ...x, id }]);
    setTimeout(() => setToasts((l) => l.filter((y) => y.id !== id)), x.kind === 'error' ? 9000 : 5000);
  }, []);
  const fail = useCallback((e: unknown) => toast({ kind: 'error', title: t('failed'), text: String((e as Error).message ?? e) }), [t, toast]);

  const refresh = useCallback(async () => {
    setBusy(true);
    try {
      const i = await api.inventory();
      setInv(i);
      setLoadErr(null);
      const list = i.devices.state === 'available' ? i.devices.value : [];
      setView((v) => (v && (v.kind !== 'drive' || list.some((d) => d.name === v.name)) ? v : list.length ? { kind: 'drive', name: list[0].name } : { kind: 'volumes' }));
      setHist(await api.history(i.source));
    } catch (e) {
      setLoadErr(String((e as Error).message ?? e));
    } finally { setBusy(false); }
  }, []);

  useEffect(() => { if (!started.current) { started.current = true; void refresh(); } }, [refresh]);
  useEffect(() => { applyTheme(theme); localStorage.setItem('opendisk.theme', theme); }, [theme]);
  useEffect(() => { document.documentElement.lang = lang; localStorage.setItem('opendisk.lang', lang); }, [lang]);
  useEffect(() => { localStorage.setItem('opendisk.format', format); }, [format]);
  useEffect(() => {
    document.documentElement.style.zoom = scale === 100 ? '' : String(scale / 100);
    localStorage.setItem('opendisk.scale', String(scale));
  }, [scale]);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'F5') { e.preventDefault(); if (!busy) void refresh(); }
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'e') { e.preventDefault(); exportRef.current(); }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [busy, refresh]);
  const exportRef = useRef<() => void>(() => {});

  const devices = inv?.devices.state === 'available' ? inv.devices.value : [];
  const dev = view?.kind === 'drive' ? devices.find((d) => d.name === view.name) ?? null : null;
  const devHist = useMemo(() => (dev ? hist.filter((h) => h.devices.some((x) => x.key === deviceKey(dev))) : []), [dev, hist]);

  const exportReport = async () => {
    try {
      if (isDesktop()) {
        const p = await api.exportReport(format);
        if (p) toast({ kind: 'ok', title: t('saved'), text: p });
      } else {
        const body = await api.report(format);
        const a = document.createElement('a');
        a.href = URL.createObjectURL(new Blob([body], { type: MIME[format] }));
        a.download = reportName(format);
        a.click();
        URL.revokeObjectURL(a.href);
        toast({ kind: 'ok', title: t('downloaded'), text: a.download });
      }
    } catch (e) { fail(e); }
  };
  exportRef.current = () => { void exportReport(); };

  if (!inv) {
    return loadErr
      ? <div className="ou-empty" style={{ height: '100vh' }}><Icon name="alert" /><b>OpenDisk</b><span>{loadErr}</span><button className="ou-btn" onClick={() => void refresh()}>{t('refresh')}</button></div>
      : <div className="ou-empty" style={{ height: '100vh' }}><span className="ou-spinner" /></div>;
  }

  const sourceLabel = inv.fixture ? t('fixture', { path: inv.source.replace(/^fixture: /, '') }) : t('thisComputer');
  const yn = (b: boolean) => (b ? t('yes') : t('no'));
  const kind = (d: Device) => { const k = mediaKind(d); return k ? t(k) : null; };
  const smartName = (id: number, name: string) => (lang === 'de' ? smartNamesDe[id] ?? name : name);
  const hours = (n: number) => t('hours', { n: formatCount(n, locale) });
  const pct = (n: number) => `${formatCount(n, locale)} %`;

  const overview = (d: Device) => {
    const segs = segments(d);
    return (
      <>
        <div className="od-cols">
          <section className="od-section" aria-label={t('summary')}>
            <h3>{t('summary')}</h3>
            <div className="ou-props od-props">
              <div className="ou-key">{t('model')}</div><div className="ou-val"><V a={d.model} t={t} /></div>
              <div className="ou-key">{t('vendor')}</div><div className="ou-val"><V a={d.vendor} t={t} /></div>
              <div className="ou-key">{t('serial')}</div><div className="ou-val ou-mono"><V a={d.serial} t={t} /></div>
              <div className="ou-key">{t('firmware')}</div><div className="ou-val"><V a={d.firmware} t={t} /></div>
              <div className="ou-key">{t('bus')}</div><div className="ou-val"><V a={d.transport} t={t} f={(b) => busLabel(b, t)} /></div>
              <div className="ou-key">{t('capacity')}</div><div className="ou-val" title={t('bytesExact', { n: formatCount(d.size, locale) })}>{formatBytes(d.size, locale)}</div>
              <div className="ou-key">{t('mediaType')}</div><div className="ou-val"><V a={d.rotational} t={t} f={() => kind(d)} /></div>
              <div className="ou-key">{t('removable')}</div><div className="ou-val">{yn(d.removable)}</div>
            </div>
          </section>
          <section className="od-section" aria-label={t('temperature')}>
            <h3>{t('temperature')}</h3>
            <TempGauge h={d.health} t={t} locale={locale} />
            <div className="ou-props od-props">
              <div className="ou-key">{t('powerOnHours')}</div><div className="ou-val"><V a={d.health.power_on_hours} t={t} f={hours} /></div>
              <div className="ou-key">{t('powerCycles')}</div><div className="ou-val"><V a={d.health.power_cycles} t={t} f={(n) => formatCount(n, locale)} /></div>
              <div className="ou-key" title={t('percentageUsed')}>{t('percentageUsedShort')}</div><div className="ou-val"><V a={d.health.nvme.percentage_used} t={t} f={pct} /></div>
            </div>
          </section>
        </div>
        <section className="od-section" aria-label={t('partitionMap')}>
          <h3>{t('partitionMap')}<span className="od-sub">{t('partitionsOf', { n: d.partitions.length, free: formatBytes(unallocated(d), locale) })} · <V a={d.partition_style} t={t} f={(s) => (has(`style.${s}`) ? t(`style.${s}` as Key) : s)} /></span></h3>
          <PartitionMap d={d} t={t} locale={locale} sel={selPart} onSel={setSelPart} />
          <div className="od-tablewrap">
            <table className="ou-table ou-dense od-parts" aria-label={t('partitions')}>
              <colgroup><col className="od-c-num" /><col /><col className="od-c-off" /><col className="od-c-size" /><col className="od-c-type" /><col className="od-c-fs" /><col className="od-c-mount" /><col className="od-c-size" /><col className="od-c-size" /></colgroup>
              <thead><tr><th className="ou-num">{t('number')}</th><th>{t('label')}</th><th className="ou-num">{t('offset')}</th><th className="ou-num">{t('size')}</th><th>{t('type')}</th><th>{t('fileSystem')}</th><th>{t('mount')}</th><th className="ou-num">{t('used')}</th><th className="ou-num">{t('free')}</th></tr></thead>
              <tbody>
                {segs.map((s, i) => {
                  const p = s.partition;
                  if (!p) {
                    return (
                      <tr key={i} className="od-free-row">
                        <td /><td>{s.type === 'whole' ? t('wholeDisk') : t('unallocated')}</td>
                        <td className="ou-num" title={formatCount(s.start, locale)}>{formatBytes(s.start, locale)}</td><td className="ou-num">{formatBytes(s.size, locale)}</td>
                        <td /><td /><td>{s.type === 'whole' ? d.mounts.join(', ') : ''}</td><td /><td />
                      </tr>
                    );
                  }
                  return (
                    <tr key={i} aria-selected={selPart === s.index} onClick={() => setSelPart(s.index!)}>
                      <td className="ou-num"><V a={p.number} t={t} short /></td>
                      <td title={p.name}>{val(p.label) ?? p.name}</td>
                      <td className="ou-num" title={t('bytesExact', { n: formatCount(p.start, locale) })}>{formatBytes(p.start, locale)}</td>
                      <td className="ou-num" title={t('bytesExact', { n: formatCount(p.size, locale) })}>{formatBytes(p.size, locale)}</td>
                      <td title={val(p.type_id) ?? undefined}><V a={p.kind} t={t} f={(k) => kindLabel(k, t)} short /></td>
                      <td><V a={p.file_system} t={t} short /></td>
                      <td className="ou-mono">{val(p.mount) ?? <span className="od-dim">{reasonText(p.mount as { reason: string; code?: string }, t)}</span>}</td>
                      <td className="ou-num">{val(p.used) !== null ? formatBytes(val(p.used), locale) : '–'}</td>
                      <td className="ou-num">{val(p.free) !== null ? formatBytes(val(p.free), locale) : '–'}</td>
                    </tr>
                  );
                })}
                {!segs.length && <tr><td colSpan={9}>{t('noPartitions')}</td></tr>}
              </tbody>
            </table>
          </div>
        </section>
      </>
    );
  };

  const health = (d: Device) => {
    const h = d.health;
    const n = h.nvme;
    const e = h.errors;
    const o = h.origins;
    const row = <X,>(label: string, a: Avail<X>, f: (v: X) => ReactNode, origin?: string) => (
      <tr><td>{label}</td><td><V a={a} t={t} f={f} /></td><td className="od-dim">{a.state === 'available' ? originLabel(origin, t) : ''}</td></tr>
    );
    const temp = (v: number) => formatTemp(v, locale);
    const count = (v: number) => formatCount(v, locale);
    const bad = (v: number) => <span className={v > 0 ? 'od-bad' : ''}>{formatCount(v, locale)}</span>;
    const mins = (v: number) => t('minutes', { n: formatCount(v, locale) });
    return (
      <>
        <div className="od-cols">
          <section className="od-section" aria-label={t('temperature')}>
            <h3>{t('temperature')}</h3>
            <TempGauge h={h} t={t} locale={locale} />
          </section>
          <section className="od-section">
            <h3>{t('basicHealth')}</h3>
            <p className="od-note">{t('basicHealthNote')}</p>
            <p className="od-note od-status-line">{t('reportedStatus')}: <V a={h.reported_status} t={t} f={(r) => <b>{statusText(r, t)}</b>} /> <AttBadge a={attention(h)} t={t} /></p>
          </section>
        </div>
        <section className="od-section">
          <table className="ou-table od-health" aria-label={t('basicHealth')}>
            <colgroup><col className="od-c-metric" /><col /><col className="od-c-origin" /></colgroup>
            <thead><tr><th>{t('metric')}</th><th>{t('value')}</th><th>{t('readFrom')}</th></tr></thead>
            <tbody>
              {row(t('reportedStatus'), h.reported_status, (r) => statusText(r, t), o.reported_status)}
              {row(t('temperature'), h.temperature_c, temp, o.temperature_c)}
              {row(t('warningTemp'), h.warning_temperature_c, temp, o.warning_temperature_c)}
              {row(t('criticalTemp'), h.critical_temperature_c, temp, o.critical_temperature_c)}
              {row(t('maxTemp'), h.max_temperature_c, temp, o.max_temperature_c)}
              {row(t('powerOnHours'), h.power_on_hours, hours, o.power_on_hours)}
              {row(t('powerCycles'), h.power_cycles, count, o.power_cycles)}
              {row(t('wear'), h.wear_percent, pct, o.wear_percent)}
              <tr className="od-group"><td colSpan={3}>{t('nvmeLog')}</td></tr>
              {row(t('criticalWarning'), n.critical_warning, (v) => { const w = criticalWarnings(v); return w.length ? <span className="od-bad">{w.map((x) => t(`cw.${x}` as Key)).join(', ')}</span> : t('none'); }, o.nvme)}
              {row(t('availableSpare'), n.available_spare, pct, o.nvme)}
              {row(t('spareThreshold'), n.available_spare_threshold, pct, o.nvme)}
              {row(t('percentageUsed'), n.percentage_used, pct, o.nvme)}
              {row(t('mediaErrors'), n.media_errors, bad, o.nvme)}
              {row(t('dataRead'), n.data_read_bytes, (v) => formatBytes(v, locale), o.nvme)}
              {row(t('dataWritten'), n.data_written_bytes, (v) => formatBytes(v, locale), o.nvme)}
              {row(t('unsafeShutdowns'), n.unsafe_shutdowns, count, o.nvme)}
              {row(t('errorLogEntries'), n.error_log_entries, count, o.nvme)}
              {row(t('warnTempTime'), n.warning_temp_minutes, mins, o.nvme)}
              {row(t('critTempTime'), n.critical_temp_minutes, mins, o.nvme)}
              <tr className="od-group"><td colSpan={3}>{t('errorCounters')}</td></tr>
              {row(t('readTotal'), e.read_total, count, o['errors.read_total'])}
              {row(t('readCorrected'), e.read_corrected, count, o['errors.read_corrected'])}
              {row(t('readUncorrected'), e.read_uncorrected, bad, o['errors.read_uncorrected'])}
              {row(t('writeTotal'), e.write_total, count, o['errors.write_total'])}
              {row(t('writeCorrected'), e.write_corrected, count, o['errors.write_corrected'])}
              {row(t('writeUncorrected'), e.write_uncorrected, bad, o['errors.write_uncorrected'])}
              {row(t('loggedErrors'), e.logged_errors, count, o['errors.logged_errors'])}
              {row(t('kernelIoErrors'), e.kernel_io_errors, count, o['errors.kernel_io_errors'])}
            </tbody>
          </table>
        </section>
        <section className="od-section" aria-label={t('smartAttributes')}>
          <h3>{t('smartAttributes')}{h.smart.state === 'available' && <span className="od-sub">{formatCount(h.smart.value.length, locale)} · {originLabel(o.smart, t)}</span>}</h3>
          {h.smart.state === 'unavailable' ? <p className="od-smart-na"><Na a={h.smart} t={t} /></p> : (
            <div className="od-tablewrap">
              <table className="ou-table ou-dense od-smart">
                <colgroup><col className="od-c-num" /><col /><col className="od-c-v" /><col className="od-c-v" /><col className="od-c-v" /><col className="od-c-raw" /><col className="od-c-state" /></colgroup>
                <thead><tr><th className="ou-num">{t('id')}</th><th>{t('attribute')}</th><th className="ou-num">{t('currentVal')}</th><th className="ou-num">{t('worst')}</th><th className="ou-num">{t('threshold')}</th><th className="ou-num">{t('raw')}</th><th>{t('status')}</th></tr></thead>
                <tbody>
                  {h.smart.value.map((a) => {
                    const st = smartState(a);
                    return (
                      <tr key={a.id}>
                        <td className="ou-num">{a.id}</td>
                        <td title={a.name}>{smartName(a.id, a.name)}{a.prefailure && <span className="od-tag">{t('prefail')}</span>}</td>
                        <td className="ou-num">{a.current}</td><td className="ou-num">{a.worst}</td>
                        <td className="ou-num">{a.threshold.state === 'available' ? a.threshold.value : <span className="od-dim" title={a.threshold.reason}>–</span>}</td>
                        <td className="ou-num ou-mono">{formatCount(a.raw, locale)}</td>
                        <td><span className={`ou-badge ${st === 'failing' ? 'ou-error' : st === 'failedBefore' ? 'ou-warn' : st === 'ok' ? 'ou-ok' : ''}`}>{t(`smart.${st}` as Key)}</span></td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            </div>
          )}
        </section>
        <section className="od-section" aria-label={t('sensors')}>
          <h3>{t('sensors')}<span className="od-sub">{t('sensorCount', { n: h.sensors.length })}</span></h3>
          {!h.sensors.length ? <p className="od-empty-note od-dim">{t('noSensors')}</p> : (
            <div className="od-tablewrap">
              <table className="ou-table ou-dense od-sensors">
                <colgroup><col className="od-c-sensor" /><col className="od-c-size" /><col className="od-c-src" /><col /></colgroup>
                <thead><tr><th>{t('sensor')}</th><th className="ou-num">{t('currentVal')}</th><th>{t('readFrom')}</th><th>{t('location')}</th></tr></thead>
                <tbody>{h.sensors.map((x, i) => <tr key={i}><td>{x.label}</td><td className="ou-num">{formatTemp(x.current_c, locale)}</td><td>{originLabel(x.origin, t)}</td><td className="ou-mono od-loc" title={x.location}>{x.location}</td></tr>)}</tbody>
              </table>
            </div>
          )}
        </section>
        <section className="od-section" aria-label={t('sourcesTitle')}>
          <h3>{t('sourcesTitle')}</h3>
          <SourcesTable sources={d.sources} t={t} />
        </section>
      </>
    );
  };

  const info = (d: Device) => (
    <section className="od-section" aria-label={t('tab.info')}>
      <div className="ou-props od-props od-info">
        <div className="ou-group">{t('tab.info')}</div>
        <div className="ou-key">{t('deviceName')}</div><div className="ou-val ou-mono">{d.name}</div>
        <div className="ou-key">{t('model')}</div><div className="ou-val"><V a={d.model} t={t} /></div>
        <div className="ou-key">{t('vendor')}</div><div className="ou-val"><V a={d.vendor} t={t} /></div>
        <div className="ou-key">{t('serial')}</div><div className="ou-val ou-mono"><V a={d.serial} t={t} /></div>
        <div className="ou-key">{t('firmware')}</div><div className="ou-val"><V a={d.firmware} t={t} /></div>
        <div className="ou-key">{t('bus')}</div><div className="ou-val"><V a={d.transport} t={t} f={(b) => busLabel(b, t)} /></div>
        <div className="ou-key">{t('capacity')}</div><div className="ou-val">{formatBytes(d.size, locale)} ({t('bytesExact', { n: formatCount(d.size, locale) })})</div>
        <div className="ou-key">{t('sectorSize')}</div><div className="ou-val"><V a={d.sector_size} t={t} f={(n) => t('bytesExact', { n: formatCount(n, locale) })} /></div>
        <div className="ou-key">{t('mediaType')}</div><div className="ou-val"><V a={d.rotational} t={t} f={() => kind(d)} /></div>
        <div className="ou-key">{t('removable')}</div><div className="ou-val">{yn(d.removable)}</div>
        <div className="ou-key">{t('readOnly')}</div><div className="ou-val">{yn(d.read_only)}</div>
        <div className="ou-key">{t('deviceState')}</div><div className="ou-val"><V a={d.state} t={t} /></div>
        <div className="ou-group">{t('partitions')}</div>
        <div className="ou-key">{t('partitionStyle')}</div><div className="ou-val"><V a={d.partition_style} t={t} f={(s) => (has(`style.${s}`) ? t(`style.${s}` as Key) : s)} /></div>
        <div className="ou-key">{t('partitions')}</div><div className="ou-val">{formatCount(d.partitions.length, locale)}</div>
        <div className="ou-key">{t('unallocated')}</div><div className="ou-val">{formatBytes(unallocated(d), locale)}</div>
        <div className="ou-key">{t('mounts')}</div><div className="ou-val ou-mono">{[...d.mounts, ...d.partitions.map((p) => val(p.mount)).filter(Boolean)].join(', ') || '–'}</div>
        <div className="ou-group">{t('source')}</div>
        <div className="ou-key">{t('source')}</div><div className="ou-val" title={inv.source}>{sourceLabel}</div>
        <div className="ou-key">{t('platform')}</div><div className="ou-val">{inv.platform}</div>
      </div>
    </section>
  );

  const history = (d: Device) => {
    const key = deviceKey(d);
    if (!devHist.length) return <div className="ou-empty"><Icon name="clock" /><b>{t('noHistory')}</b><span>{t('noHistoryHint')}</span></div>;
    const temp = series(devHist, key, (x) => x.temperature_c);
    const poh = series(devHist, key, (x) => x.power_on_hours);
    const cell = (v: number | null, f: (n: number) => string) => (v === null ? <span className="od-dim">–</span> : f(v));
    return (
      <>
        <div className="od-cols">
          <MiniChart title={t('tempTrend')} points={temp} fmt={(v) => formatTemp(v, locale)} t={t} />
          <MiniChart title={t('pohTrend')} points={poh} fmt={hours} t={t} />
        </div>
        <section className="od-section">
          <h3>{t('tab.history')}<span className="od-sub">{t('snapshots', { n: formatCount(devHist.length, locale) })}</span></h3>
          <div className="od-tablewrap">
            <table className="ou-table ou-dense od-history" aria-label={t('tab.history')}>
              <thead><tr><th>{t('when')}</th><th className="ou-num">{t('temperature')}</th><th className="ou-num">{t('powerOnHours')}</th><th className="ou-num">{t('powerCycles')}</th><th className="ou-num">{t('percentageUsedShort')}</th><th className="ou-num">{t('dataWritten')}</th></tr></thead>
              <tbody>
                {[...devHist].reverse().map((h, i) => {
                  const x = h.devices.find((y) => y.key === key)!;
                  return (
                    <tr key={i}>
                      <td>{formatTime(h.at, locale, true)}</td>
                      <td className="ou-num">{cell(x.temperature_c, (v) => formatTemp(v, locale))}</td>
                      <td className="ou-num">{cell(x.power_on_hours, hours)}</td>
                      <td className="ou-num">{cell(x.power_cycles, (v) => formatCount(v, locale))}</td>
                      <td className="ou-num">{cell(x.percentage_used, pct)}</td>
                      <td className="ou-num">{cell(x.data_written_bytes, (v) => formatBytes(v, locale))}</td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        </section>
      </>
    );
  };

  const volumes = () => (
    <>
      <div className="od-head">
        <div className="od-head-text"><b>{t('volumesTitle')}</b><span>{inv.fixture ? t('volumesFixture') : t('readOnlyNote')}</span></div>
      </div>
      <div className="ou-panel-body od-body">
        {!inv.volumes.length ? <div className="ou-empty"><Icon name="box" /><b>{t('noVolumes')}</b></div> : (
          <section className="od-section">
            <div className="od-tablewrap">
              <table className="ou-table od-volumes" aria-label={t('volumesTitle')}>
                <colgroup><col /><col className="od-c-dev" /><col className="od-c-fs" /><col className="od-c-size" /><col className="od-c-size" /><col className="od-c-size" /><col className="od-c-usage" /><col className="od-c-flags" /></colgroup>
                <thead><tr><th>{t('mountPoint')}</th><th>{t('device')}</th><th>{t('fileSystem')}</th><th className="ou-num">{t('total')}</th><th className="ou-num">{t('used')}</th><th className="ou-num">{t('free')}</th><th>{t('usage')}</th><th>{t('flags')}</th></tr></thead>
                <tbody>
                  {inv.volumes.map((v) => {
                    const p = percent(v.used, v.total);
                    return (
                      <tr key={v.mount}>
                        <td className="ou-mono" title={v.mount}>{v.mount}</td>
                        <td className="ou-mono" title={v.name}>{v.name}</td>
                        <td>{v.file_system}</td>
                        <td className="ou-num">{formatBytes(v.total, locale)}</td>
                        <td className="ou-num">{formatBytes(v.used, locale)}</td>
                        <td className="ou-num">{formatBytes(v.available, locale)}</td>
                        <td><div className="od-usage"><div className="od-usage-bar"><span className={p >= 90 ? 'od-crit' : p >= 75 ? 'od-warn' : ''} style={{ width: `${p}%` }} /></div><span>{p.toLocaleString(locale, { maximumFractionDigits: 1, minimumFractionDigits: 1 })} %</span></div></td>
                        <td>{[v.removable && t('removable'), v.read_only && t('readOnly')].filter(Boolean).join(', ')}</td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            </div>
          </section>
        )}
      </div>
    </>
  );

  const openHealth = (name: string) => { setView({ kind: 'drive', name }); setTab('health'); setSelPart(null); };
  const filterBox = (label: string) => (
    <input className="ou-input od-filter" type="search" aria-label={label} placeholder={label} value={query} onChange={(e) => setQuery(e.target.value)} />
  );
  const header = (title: string, note: string, extra?: ReactNode) => (
    <div className="od-head">
      <div className="od-head-text"><b>{title}</b><span title={note}>{note}</span></div>
      {extra}
    </div>
  );

  const healthOverview = () => {
    const list = devices.filter((d) => matches(query, d.name, val(d.model), val(d.serial), val(d.transport)));
    const sel = list.find((d) => d.name === selHealth) ?? list[0] ?? null;
    const move = (e: React.KeyboardEvent) => {
      if (!sel) return;
      const i = list.indexOf(sel);
      if (e.key === 'ArrowDown' && i < list.length - 1) { e.preventDefault(); setSelHealth(list[i + 1].name); }
      if (e.key === 'ArrowUp' && i > 0) { e.preventDefault(); setSelHealth(list[i - 1].name); }
      if (e.key === 'Enter') { e.preventDefault(); openHealth(sel.name); }
    };
    return (
      <>
        {header(t('view.health'), t('healthNote'), filterBox(t('filter')))}
        <div className="ou-panel-body od-body">
          <section className="od-section">
            <div className="od-tablewrap" tabIndex={0} onKeyDown={move} aria-label={t('view.health')}>
              <table className="ou-table ou-dense od-overview" aria-label={t('view.health')}>
                <colgroup><col /><col className="od-c-status" /><col className="od-c-n" /><col className="od-c-n" /><col className="od-c-s" /><col className="od-c-s" /><col className="od-c-s" /><col className="od-c-s" /></colgroup>
                <thead><tr><th>{t('drive')}</th><th>{t('reportedStatus')}</th><th className="ou-num" title={t('temperature')}>{t('col.temp')}</th><th className="ou-num" title={t('powerOnHours')}>{t('col.poh')}</th><th className="ou-num" title={t('wear')}>{t('col.wear')}</th><th className="ou-num" title={t('availableSpare')}>{t('col.spare')}</th><th className="ou-num" title={t('mediaErrors')}>{t('col.media')}</th><th className="ou-num" title={t('uncorrected')}>{t('col.unc')}</th></tr></thead>
                <tbody>
                  {list.map((d) => {
                    const h = d.health;
                    const unc = [val(h.errors.read_uncorrected), val(h.errors.write_uncorrected)].filter((x): x is number => x !== null);
                    return (
                      <tr key={d.name} aria-selected={sel?.name === d.name} onClick={() => setSelHealth(d.name)} onDoubleClick={() => openHealth(d.name)}>
                        <td title={`${d.name} · ${deviceTitle(d)}`}><b>{deviceTitle(d)}</b>{val(d.model) !== null && <span className="od-dim"> {d.name}</span>}</td>
                        <td className="od-status-cell" title={val(h.reported_status) ? statusText(val(h.reported_status)!, t) : undefined}>{attention(h) !== 'unknown' && <AttBadge a={attention(h)} t={t} />}<V a={h.reported_status} t={t} f={(r) => statusText(r, t)} short /></td>
                        <td className="ou-num"><V a={h.temperature_c} t={t} f={(v) => formatTemp(v, locale)} tiny /></td>
                        <td className="ou-num"><V a={h.power_on_hours} t={t} f={hours} tiny /></td>
                        <td className="ou-num"><V a={h.wear_percent} t={t} f={pct} tiny /></td>
                        <td className="ou-num"><V a={h.nvme.available_spare} t={t} f={pct} tiny /></td>
                        <td className="ou-num"><V a={h.nvme.media_errors} t={t} f={(v) => <span className={v > 0 ? 'od-bad' : ''}>{formatCount(v, locale)}</span>} tiny /></td>
                        <td className="ou-num">{unc.length ? <span className={unc.some((x) => x > 0) ? 'od-bad' : ''}>{formatCount(unc.reduce((a, b) => a + b, 0), locale)}</span> : <Na a={h.errors.read_uncorrected as { reason: string; code?: string }} t={t} tiny />}</td>
                      </tr>
                    );
                  })}
                  {!list.length && <tr><td colSpan={8}>{devices.length ? t('noMatch') : t('noDrives')}</td></tr>}
                </tbody>
              </table>
            </div>
          </section>
          {sel && (
            <section className="od-section od-detail" aria-label={t('sourcesTitle')}>
              <h3>{t('sourcesTitle')}<span className="od-sub">{deviceTitle(sel)} · {sel.name}</span><span className="ou-grow" /><button className="ou-btn" onClick={() => openHealth(sel.name)}>{t('openHealth')}</button></h3>
              <SourcesTable sources={sel.sources} t={t} />
            </section>
          )}
        </div>
      </>
    );
  };

  const temps = () => {
    const list = devices.filter((d) => matches(query, d.name, val(d.model)));
    const rows = sensorRows(list);
    return (
      <>
        {header(t('view.temps'), t('healthNote'), filterBox(t('filter')))}
        <div className="ou-panel-body od-body">
          <section className="od-section">
            <h3>{t('driveTemp')}<span className="od-sub">{t('healthCount', { n: list.length })}</span></h3>
            <div className="od-tablewrap">
              <table className="ou-table ou-dense od-temps" aria-label={t('driveTemp')}>
                <colgroup><col /><col className="od-c-t" /><col className="od-c-t" /><col className="od-c-t" /><col className="od-c-t" /><col className="od-c-origin" /></colgroup>
                <thead><tr><th>{t('drive')}</th><th className="ou-num">{t('currentVal')}</th><th className="ou-num">{t('warningTemp')}</th><th className="ou-num">{t('criticalTemp')}</th><th className="ou-num" title={t('maxTemp')}>{t('col.max')}</th><th>{t('readFrom')}</th></tr></thead>
                <tbody>
                  {list.map((d) => {
                    const h = d.health;
                    const f = (v: number) => formatTemp(v, locale);
                    return (
                      <tr key={d.name} onDoubleClick={() => openHealth(d.name)}>
                        <td title={d.name}><b>{deviceTitle(d)}</b>{val(d.model) !== null && <span className="od-dim"> {d.name}</span>}</td>
                        <td className="ou-num"><V a={h.temperature_c} t={t} f={f} tiny /></td>
                        <td className="ou-num"><V a={h.warning_temperature_c} t={t} f={f} tiny /></td>
                        <td className="ou-num"><V a={h.critical_temperature_c} t={t} f={f} tiny /></td>
                        <td className="ou-num"><V a={h.max_temperature_c} t={t} f={f} tiny /></td>
                        <td>{h.temperature_c.state === 'available' ? originLabel(h.origins.temperature_c, t) : <Na a={h.temperature_c} t={t} />}</td>
                      </tr>
                    );
                  })}
                  {!list.length && <tr><td colSpan={6}>{devices.length ? t('noMatch') : t('noDrives')}</td></tr>}
                </tbody>
              </table>
            </div>
          </section>
          <section className="od-section">
            <h3>{t('sensors')}<span className="od-sub">{t('sensorCount', { n: rows.length })}</span></h3>
            {!rows.length ? <p className="od-empty-note od-dim">{t('noSensors')}</p> : (
              <div className="od-tablewrap">
                <table className="ou-table ou-dense od-sensors" aria-label={t('sensors')}>
                  <colgroup><col className="od-c-dev" /><col className="od-c-sensor" /><col className="od-c-size" /><col className="od-c-src" /><col /></colgroup>
                  <thead><tr><th>{t('drive')}</th><th>{t('sensor')}</th><th className="ou-num">{t('currentVal')}</th><th>{t('readFrom')}</th><th>{t('location')}</th></tr></thead>
                  <tbody>{rows.map((r, i) => <tr key={i}><td title={r.device.name}>{r.device.name}</td><td>{r.label}</td><td className="ou-num">{formatTemp(r.current, locale)}</td><td>{originLabel(r.origin, t)}</td><td className="ou-mono od-loc" title={r.location}>{r.location}</td></tr>)}</tbody>
                </table>
              </div>
            )}
          </section>
        </div>
      </>
    );
  };

  const allPartitions = () => {
    const rows = devices.flatMap((d) => d.partitions.map((p) => ({ d, p }))).filter(({ d, p }) => matches(query, d.name, val(d.model), p.name, val(p.label), val(p.kind), val(p.file_system), val(p.mount)));
    return (
      <>
        {header(t('view.partitions'), t('readOnlyNote'), filterBox(t('filter')))}
        <div className="ou-panel-body od-body">
          <section className="od-section">
            <h3>{t('partitions')}<span className="od-sub">{t('partCount', { n: rows.length })}</span></h3>
            <div className="od-tablewrap">
              <table className="ou-table ou-dense od-allparts" aria-label={t('view.partitions')}>
                <colgroup><col className="od-c-drv" /><col className="od-c-num" /><col /><col className="od-c-type" /><col className="od-c-fs" /><col className="od-c-off" /><col className="od-c-size" /><col className="od-c-mount" /><col className="od-c-size" /><col className="od-c-size" /></colgroup>
                <thead><tr><th>{t('drive')}</th><th className="ou-num">{t('number')}</th><th>{t('label')}</th><th>{t('type')}</th><th>{t('fileSystem')}</th><th className="ou-num">{t('offset')}</th><th className="ou-num">{t('size')}</th><th>{t('mount')}</th><th className="ou-num">{t('used')}</th><th className="ou-num">{t('free')}</th></tr></thead>
                <tbody>
                  {rows.map(({ d, p }) => (
                    <tr key={`${d.name}/${p.name}`} onDoubleClick={() => { setView({ kind: 'drive', name: d.name }); setTab('overview'); setSelPart(d.partitions.indexOf(p)); }}>
                      <td title={deviceTitle(d)}>{d.name}</td>
                      <td className="ou-num"><V a={p.number} t={t} short /></td>
                      <td title={p.name}>{val(p.label) ?? p.name}</td>
                      <td title={val(p.type_id) ?? undefined}><V a={p.kind} t={t} f={(k) => kindLabel(k, t)} short /></td>
                      <td><V a={p.file_system} t={t} short /></td>
                      <td className="ou-num" title={t('bytesExact', { n: formatCount(p.start, locale) })}>{formatBytes(p.start, locale)}</td>
                      <td className="ou-num" title={t('bytesExact', { n: formatCount(p.size, locale) })}>{formatBytes(p.size, locale)}</td>
                      <td className="ou-mono">{val(p.mount) ?? <span className="od-dim">{reasonText(p.mount as { reason: string; code?: string }, t)}</span>}</td>
                      <td className="ou-num">{val(p.used) !== null ? formatBytes(val(p.used), locale) : '–'}</td>
                      <td className="ou-num">{val(p.free) !== null ? formatBytes(val(p.free), locale) : '–'}</td>
                    </tr>
                  ))}
                  {!rows.length && <tr><td colSpan={10}>{query ? t('noMatch') : t('noPartitions')}</td></tr>}
                </tbody>
              </table>
            </div>
          </section>
        </div>
      </>
    );
  };

  const drive = (d: Device) => {
    const cw = val(d.health.nvme.critical_warning);
    const bus = val(d.transport);
    return (
      <>
        <div className="od-head">
          <div className="od-head-text">
            <b>{deviceTitle(d)}</b>
            <span>{[d.name, formatBytes(d.size, locale), bus && busLabel(bus, t), kind(d)].filter(Boolean).join(' · ')}</span>
          </div>
          <div className="od-badges">
            {d.removable && <span className="ou-badge">{t('removable')}</span>}
            {d.read_only && <span className="ou-badge">{t('readOnly')}</span>}
            {cw !== null && cw > 0 && <span className="ou-badge ou-error">{t('criticalWarning')}</span>}
          </div>
        </div>
        <div className="ou-tabs" role="tablist" aria-label={deviceTitle(d)}>
          {TABS.map((x) => <button key={x} role="tab" aria-selected={tab === x} onClick={() => setTab(x)}>{t(`tab.${x}` as Key)}</button>)}
        </div>
        <div className="ou-panel-body od-body" role="tabpanel">
          {tab === 'overview' ? overview(d) : tab === 'health' ? health(d) : tab === 'info' ? info(d) : history(d)}
        </div>
      </>
    );
  };

  return (
    <div className="ou-app od-app">
      <div className="ou-toolbar" role="toolbar" aria-label="OpenDisk">
        <div className="od-brand"><svg viewBox="0 0 18 18" aria-hidden="true"><rect x="1.5" y="1.5" width="15" height="15" rx="3" fill="var(--ou-accent)" /><rect x="5" y="4" width="8" height="10" rx="1" fill="none" stroke="var(--ou-accent-text)" strokeWidth="1.4" /><circle cx="9" cy="8" r="1.8" fill="none" stroke="var(--ou-accent-text)" strokeWidth="1.3" /></svg>OpenDisk</div>
        <span className="ou-sep" />
        <button className="ou-btn" disabled={busy} onClick={() => void refresh()} title="F5">{busy ? <span className="ou-spinner od-spin" /> : <Icon name="refresh" />}{t('refresh')}</button>
        <span className="ou-grow" />
        <select className="ou-select od-format" aria-label={t('format')} title={t('format')} value={format} onChange={(e) => setFormat(e.target.value as ReportFormat)}>
          {FORMATS.map((f) => <option key={f} value={f}>{t(`fmt.${f}` as Key)}</option>)}
        </select>
        <button className="ou-btn" onClick={() => void exportReport()} title="Ctrl+E"><Icon name="download" />{t('exportReport')}</button>
        <button className="ou-icon-btn" aria-label={t('settings')} title={t('settings')} onClick={() => setSettings(true)}><Icon name="gear" /></button>
      </div>
      <div className="ou-workspace">
        <aside className="ou-panel ou-side" style={{ flex: `0 0 ${sideW}px` }}>
          <div className="ou-panel-body od-side">
            <nav className="ou-nav od-nav" aria-label={t('drives')}>
              <h4>{t('drives')}</h4>
              {inv.devices.state === 'unavailable' ? <p className="od-side-note"><Na a={inv.devices} t={t} /></p> : !devices.length ? <p className="od-side-note">{t('noDrives')}</p> : devices.map((d) => (
                <button key={d.name} className="od-drive" aria-current={view?.kind === 'drive' && view.name === d.name ? 'page' : undefined} title={`${d.name} · ${deviceTitle(d)}`}
                  onClick={() => { setView({ kind: 'drive', name: d.name }); setSelPart(null); }}>
                  <DiskIcon />
                  <span className="od-drive-text"><b>{deviceTitle(d)}</b><span>{d.name} · {formatBytes(d.size, locale)}</span></span>
                </button>
              ))}
              <h4>{t('diagnostics')}</h4>
              <button aria-current={view?.kind === 'health' ? 'page' : undefined} onClick={() => { setView({ kind: 'health' }); setQuery(''); }}><Icon name="shield" />{t('view.health')}</button>
              <button aria-current={view?.kind === 'temps' ? 'page' : undefined} onClick={() => { setView({ kind: 'temps' }); setQuery(''); }}><ThermoIcon />{t('view.temps')}</button>
              <button aria-current={view?.kind === 'partitions' ? 'page' : undefined} onClick={() => { setView({ kind: 'partitions' }); setQuery(''); }}><Icon name="tree" />{t('view.partitions')}<span className="ou-count">{devices.reduce((n, d) => n + d.partitions.length, 0)}</span></button>
              <h4>{t('volumes')}</h4>
              <button aria-current={view?.kind === 'volumes' ? 'page' : undefined} onClick={() => setView({ kind: 'volumes' })}><Icon name="box" />{t('volumesTitle')}<span className="ou-count">{inv.volumes.length}</span></button>
            </nav>
          </div>
        </aside>
        <div {...sideHandle} aria-label="Resize sidebar" />
        <main className="ou-panel od-main">
          {view?.kind === 'volumes' ? volumes() : view?.kind === 'health' ? healthOverview() : view?.kind === 'temps' ? temps() : view?.kind === 'partitions' ? allPartitions() : dev ? drive(dev) : <div className="ou-empty"><DiskIcon /><b>{t('noDrives')}</b></div>}
          <Toasts items={toasts} dismiss={(id) => setToasts((l) => l.filter((x) => x.id !== id))} />
        </main>
      </div>
      <footer className="ou-statusbar">
        <span className={`od-source ${inv.fixture ? 'od-fixture' : ''}`} title={inv.source}>{t('source')}: {sourceLabel}</span>
        <span>{t('lastRefresh', { t: formatTime(inv.collected, locale, true) })}</span>
        <span>{t('driveCount', { n: devices.length })}</span>
        {inv.history_error && <span className="od-bad" title={inv.history_error}>{t('historyFailed')}</span>}
        {loadErr && <span className="od-bad od-trunc" title={loadErr}>{t('failed')}: {loadErr}</span>}
        <span className="ou-grow" />
        <span>{inv.platform}</span>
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

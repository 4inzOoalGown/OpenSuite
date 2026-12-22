import { memo, useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { api, type AlertEvent, type Avail, type GpuReading, type Info, type Metric, type ProcDetails, type ProcRow, type ProcSnapshot, type ProcSort, type Rule, type Sample, type Stat } from './api';
import type { Key } from './i18n';
import { formatBytes, formatCount, formatMHz, formatNumber, formatPct, formatRate, formatSize, formatTemp, formatTime, formatUnit, formatWatts, METRICS, nextRuleId, niceMax, val, visibleRange, type ChartId } from './model';
import { AvailText, Chart, Props, reasonText, SLOTS, Unavail, type Series, type T } from './parts';
import { Icon, type Toast } from './ui';

export interface Ctx { t: T; locale: string; samples: Sample[]; cur: Sample; info: Info | null }

const last = (c: Ctx) => c.samples.slice(-SLOTS);

function CpuChart({ c, id = 'cpu' }: { c: Ctx; id?: string }) {
  return <Chart id={id} title={c.t('cpu')} max={100} axis="100 %" series={[{ label: c.t('used'), values: last(c).map((s) => s.cpu), cls: 'om-s1', text: formatPct(c.cur.cpu, c.locale) }]} />;
}

function MemChart({ c, id = 'mem' }: { c: Ctx; id?: string }) {
  const { t, locale, cur } = c;
  return (
    <Chart id={id} title={t('memory')} max={cur.mem_total || 1} axis={formatBytes(cur.mem_total, locale)} series={[
      { label: t('used'), values: last(c).map((s) => s.mem_used), cls: 'om-s1', text: `${formatBytes(cur.mem_used, locale)} ${t('of', { total: formatBytes(cur.mem_total, locale) })}` },
      ...(cur.swap_total ? [{ label: t('swap'), values: last(c).map((s) => (s.swap_used / (s.swap_total || 1)) * (cur.mem_total || 1)), cls: 'om-s2', text: formatBytes(cur.swap_used, locale) }] : []),
    ]} />
  );
}

function RateChart({ c, id, title, a, b, la, lb }: { c: Ctx; id: string; title: string; a: (s: Sample) => number | null; b: (s: Sample) => number | null; la: string; lb: string }) {
  const v = last(c);
  const va = v.map(a);
  const vb = v.map(b);
  const max = niceMax(Math.max(0, ...va.map((x) => x ?? 0), ...vb.map((x) => x ?? 0)), 1e5);
  const lastA = va[va.length - 1] ?? 0;
  const lastB = vb[vb.length - 1] ?? 0;
  return <Chart id={id} title={title} max={max} axis={formatRate(max, c.locale)} series={[
    { label: la, values: va, cls: 'om-s1', text: formatRate(lastA, c.locale) },
    { label: lb, values: vb, cls: 'om-s2', text: formatRate(lastB, c.locale) },
  ]} />;
}

function CoresCard({ c, freq }: { c: Ctx; freq?: boolean }) {
  const { t, locale, cur } = c;
  const showMhz = freq && cur.cores.length <= 16 && cur.core_mhz.some((m) => m > 0);
  return (
    <section className={`ou-panel om-card om-cores${freq ? ' om-wide' : ''}`} aria-labelledby="cores-t">
      <div className="om-card-head"><b id="cores-t">{freq ? t('perCore') : t('cores')}</b><span className="ou-grow" /><span className="om-muted">{cur.cores.length}</span></div>
      <div className={`om-bars${showMhz ? ' om-bars-mhz' : ''}`}>
        {cur.cores.map((v, i) => (
          <div key={i} className="om-bar" title={`${i}: ${formatPct(v, locale)}${cur.core_mhz[i] ? ` · ${formatMHz(cur.core_mhz[i], locale)}` : ''}`}>
            <div style={{ height: `${Math.min(100, v)}%` }} />
            <span>{i}{showMhz && <em>{formatMHz(cur.core_mhz[i], locale)}</em>}</span>
          </div>
        ))}
      </div>
    </section>
  );
}

function GpuCard({ c }: { c: Ctx }) {
  const { t, locale, cur } = c;
  const gpus = val(cur.gpu);
  if (!gpus) return (
    <section className="ou-panel om-card om-gpu" aria-labelledby="gpu-t" data-chart="gpu">
      <div className="om-card-head"><b id="gpu-t">{t('gpu')}</b></div>
      {cur.gpu.state === 'unavailable' && <Unavail t={t} a={cur.gpu} />}
    </section>
  );
  const series: Series[] = gpus.map((g, i) => ({
    label: g.name,
    values: last(c).map((s) => { const x = val(s.gpu)?.find((y) => y.id === g.id); return x ? val(x.util) : null; }),
    cls: `om-s${(i % 4) + 1}`,
    text: g.util.state === 'available' ? formatPct(g.util.value, locale) : '–',
  }));
  return <Chart id="gpu" title={t('gpu')} max={100} axis="100 %" series={series} />;
}

function SensorsCard({ c }: { c: Ctx }) {
  const { t, locale, cur } = c;
  return (
    <section className="ou-panel om-card om-sensors" aria-labelledby="sens-t">
      <div className="om-card-head"><b id="sens-t">{t('sensors')}</b></div>
      {cur.temps.state === 'available' ? (
        <div className="om-scroll">
          <table className="ou-table ou-dense"><thead><tr><th>{t('sensor')}</th><th className="ou-num">{t('value')}</th></tr></thead>
            <tbody>{cur.temps.value.map((s) => <tr key={s.label}><td>{s.label}</td><td className="ou-num">{formatTemp(s.celsius, locale)}</td></tr>)}</tbody></table>
        </div>
      ) : <Unavail t={t} a={cur.temps} />}
    </section>
  );
}

export function Overview({ c, charts }: { c: Ctx; charts: Set<ChartId> }) {
  const { t } = c;
  return (
    <div className="om-grid">
      {charts.has('cpu') && <CpuChart c={c} />}
      {charts.has('mem') && <MemChart c={c} />}
      {charts.has('disk') && <RateChart c={c} id="disk" title={t('disk')} a={(s) => s.disk_read_bps} b={(s) => s.disk_write_bps} la={t('read')} lb={t('write')} />}
      {charts.has('net') && <RateChart c={c} id="net" title={t('network')} a={(s) => s.net_rx_bps} b={(s) => s.net_tx_bps} la={t('received')} lb={t('sent')} />}
      {charts.has('gpu') && <GpuCard c={c} />}
      {charts.has('cores') && <CoresCard c={c} />}
      {charts.has('sensors') && <SensorsCard c={c} />}
    </div>
  );
}

export function Processor({ c }: { c: Ctx }) {
  const { t, locale, cur, info } = c;
  const v = last(c);
  const mhz = v.map((s) => val(s.cpu_mhz));
  const fmax = niceMax(Math.max(1000, ...mhz.map((x) => x ?? 0)), 1000);
  const cpu = info?.cpu;
  return (
    <div className="om-grid">
      <section className="ou-panel om-card" aria-labelledby="cpuinfo-t">
        <div className="om-card-head"><b id="cpuinfo-t">{t('cpu')}</b></div>
        <Props label={t('cpu')} rows={[
          [t('model'), <span className="om-trunc" title={cpu?.brand}>{cpu?.brand || '–'}</span>],
          [t('vendor'), cpu?.vendor || '–'],
          [t('arch'), cpu?.arch || '–'],
          [t('physical'), cpu?.physical_cores != null ? formatCount(cpu.physical_cores, locale) : <span className="om-na">{t('unavailable')}</span>],
          [t('logical'), formatCount(cpu?.logical_cores ?? cur.cores.length, locale)],
          [t('utilisation'), formatPct(cur.cpu, locale)],
          [t('frequency'), <AvailText t={t} a={cur.cpu_mhz} fmt={(x) => formatMHz(x, locale)} />],
          [t('temperature'), <AvailText t={t} a={cur.cpu_temp} fmt={(x) => `${formatTemp(x.celsius, locale)} (${x.label})`} />],
          [t('power'), <AvailText t={t} a={cur.cpu_power_w} fmt={(x) => formatWatts(x, locale)} />],
          [t('os'), <span className="om-trunc" title={cpu?.os}>{cpu?.os || '–'}</span>],
        ]} />
      </section>
      <CpuChart c={c} id="cpuload" />
      <Chart id="cpufreq" title={t('frequency')} max={fmax} axis={formatMHz(fmax, locale)} series={[{ label: t('avg'), values: mhz, cls: 'om-s1', text: val(cur.cpu_mhz) !== null ? formatMHz(val(cur.cpu_mhz)!, locale) : '–' }]} />
      <CoresCard c={c} freq />
    </div>
  );
}

export function Memory({ c }: { c: Ctx }) {
  const { t, locale, cur } = c;
  const pct = cur.mem_total ? (cur.mem_used * 100) / cur.mem_total : 0;
  return (
    <div className="om-grid">
      <section className="ou-panel om-card" aria-labelledby="meminfo-t">
        <div className="om-card-head"><b id="meminfo-t">{t('memory')}</b></div>
        <Props label={t('memory')} rows={[
          [t('total'), formatSize(cur.mem_total, locale)],
          [t('used'), formatSize(cur.mem_used, locale)],
          [t('available'), formatSize(cur.mem_available, locale)],
          [t('load'), formatPct(pct, locale)],
          [`${t('swap')} · ${t('total')}`, formatSize(cur.swap_total, locale)],
          [`${t('swap')} · ${t('used')}`, formatSize(cur.swap_used, locale)],
        ]} />
      </section>
      <MemChart c={c} id="memory" />
      <Chart id="memload" title={t('load')} max={100} axis="100 %" series={[{ label: t('used'), values: last(c).map((s) => (s.mem_total ? (s.mem_used * 100) / s.mem_total : 0)), cls: 'om-s1', text: formatPct(pct, locale) }]} />
    </div>
  );
}

export function Disks({ c }: { c: Ctx }) {
  const { t, locale, cur } = c;
  const [sel, setSel] = useState<string | null>(null);
  const name = sel && cur.disks.some((d) => d.name === sel) ? sel : cur.disks[0]?.name ?? null;
  const one = (s: Sample) => s.disks.find((d) => d.name === name);
  return (
    <div className="om-grid">
      <section className="ou-panel om-card om-wide" aria-labelledby="disks-t">
        <div className="om-card-head"><b id="disks-t">{t('disks')}</b><span className="ou-grow" /><span className="om-muted">{cur.disks.length}</span></div>
        {cur.disks.length === 0 ? <div className="om-unavail">{t('noDisks')}</div> : (
          <div className="om-scroll">
            <table className="ou-table om-table" aria-label={t('disks')}>
              <thead><tr><th>{t('name')}</th><th>{t('mount')}</th><th>{t('fs')}</th><th className="ou-num">{t('size')}</th><th className="ou-num">{t('free')}</th><th className="ou-num">{t('free')} %</th><th className="ou-num">{t('read')}</th><th className="ou-num">{t('write')}</th></tr></thead>
              <tbody>
                {cur.disks.map((d) => (
                  <tr key={d.name} aria-selected={d.name === name} onClick={() => setSel(d.name)}>
                    <td className="ou-mono">{d.name}</td><td className="ou-mono">{d.mount}</td><td>{d.fs}</td>
                    <td className="ou-num">{formatSize(d.total, locale)}</td><td className="ou-num">{formatSize(d.available, locale)}</td>
                    <td className="ou-num">{d.total ? formatPct((d.available * 100) / d.total, locale) : '–'}</td>
                    <td className="ou-num">{formatRate(d.read_bps, locale)}</td><td className="ou-num">{formatRate(d.write_bps, locale)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </section>
      {name && <RateChart c={c} id="diskone" title={`${t('disk')} ${name}`} a={(s) => one(s)?.read_bps ?? null} b={(s) => one(s)?.write_bps ?? null} la={t('read')} lb={t('write')} />}
      <RateChart c={c} id="diskall" title={`${t('disks')} · ${t('total')}`} a={(s) => s.disk_read_bps} b={(s) => s.disk_write_bps} la={t('read')} lb={t('write')} />
    </div>
  );
}

export function Network({ c }: { c: Ctx }) {
  const { t, locale, cur } = c;
  const [sel, setSel] = useState<string | null>(null);
  const name = sel && cur.nets.some((d) => d.name === sel) ? sel : [...cur.nets].sort((a, b) => b.rx_total - a.rx_total)[0]?.name ?? null;
  const one = (s: Sample) => s.nets.find((d) => d.name === name);
  return (
    <div className="om-grid">
      <section className="ou-panel om-card om-wide" aria-labelledby="nets-t">
        <div className="om-card-head"><b id="nets-t">{t('network')}</b><span className="ou-grow" /><span className="om-muted">{cur.nets.length}</span></div>
        {cur.nets.length === 0 ? <div className="om-unavail">{t('noNets')}</div> : (
          <div className="om-scroll">
            <table className="ou-table om-table" aria-label={t('network')}>
              <thead><tr><th>{t('iface')}</th><th className="ou-num">{t('received')}</th><th className="ou-num">{t('sent')}</th><th className="ou-num">{t('totalReceived')}</th><th className="ou-num">{t('totalSent')}</th></tr></thead>
              <tbody>
                {cur.nets.map((n) => (
                  <tr key={n.name} aria-selected={n.name === name} onClick={() => setSel(n.name)}>
                    <td className="ou-mono">{n.name}</td>
                    <td className="ou-num">{formatRate(n.rx_bps, locale)}</td><td className="ou-num">{formatRate(n.tx_bps, locale)}</td>
                    <td className="ou-num">{formatSize(n.rx_total, locale)}</td><td className="ou-num">{formatSize(n.tx_total, locale)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </section>
      {name && <RateChart c={c} id="netone" title={`${t('network')} ${name}`} a={(s) => one(s)?.rx_bps ?? null} b={(s) => one(s)?.tx_bps ?? null} la={t('received')} lb={t('sent')} />}
      <RateChart c={c} id="netall" title={`${t('network')} · ${t('total')}`} a={(s) => s.net_rx_bps} b={(s) => s.net_tx_bps} la={t('received')} lb={t('sent')} />
    </div>
  );
}

export function Gpu({ c }: { c: Ctx }) {
  const { t, locale, cur, info } = c;
  const gpus = val(cur.gpu) ?? [];
  return (
    <div className="om-grid">
      {cur.gpu.state === 'unavailable' && (
        <section className="ou-panel om-card om-wide om-gpu" aria-labelledby="gpuna-t">
          <div className="om-card-head"><b id="gpuna-t">{t('gpu')}</b></div>
          <div className="om-unavail"><b>{t('noGpuRead')}</b><span>{reasonText(t, cur.gpu)}</span></div>
        </section>
      )}
      {gpus.map((g, i) => {
        const hist = (f: (x: GpuReading) => number | null) =>
          last(c).map((s) => { const x = val(s.gpu)?.find((y) => y.id === g.id); return x ? f(x) : null; });
        return [
          <section key={`${g.id}-p`} className="ou-panel om-card" aria-labelledby={`gpu${i}-t`}>
            <div className="om-card-head"><b id={`gpu${i}-t`} className="om-trunc">{g.name}</b><span className="ou-grow" />{g.vendor && <span className="ou-badge">{g.vendor}</span>}</div>
            <Props label={g.name} rows={[
              [t('utilisation'), <AvailText t={t} a={g.util} fmt={(x) => formatPct(x, locale)} />],
              [t('temperature'), <AvailText t={t} a={g.temp_c} fmt={(x) => formatTemp(x, locale)} />],
              [`${t('vram')} · ${t('used')}`, <AvailText t={t} a={g.vram_used} fmt={(x) => formatSize(x, locale)} />],
              [`${t('vram')} · ${t('total')}`, <AvailText t={t} a={g.vram_total} fmt={(x) => formatSize(x, locale)} />],
              [t('clock'), <AvailText t={t} a={g.clock_mhz} fmt={(x) => formatMHz(x, locale)} />],
              [t('power'), <AvailText t={t} a={g.power_w} fmt={(x) => formatWatts(x, locale)} />],
              [t('fan'), <AvailText t={t} a={g.fan_pct} fmt={(x) => formatPct(x, locale)} />],
              [t('source'), g.source],
            ]} />
          </section>,
          <Chart key={`${g.id}-c`} id={`gpu${i}`} title={g.name} max={100} axis="100 % · 100 °C" series={[
            { label: t('utilisation'), values: hist((x) => val(x.util)), cls: 'om-s1', text: g.util.state === 'available' ? formatPct(g.util.value, locale) : '–' },
            { label: t('temperature'), values: hist((x) => val(x.temp_c)), cls: 'om-s2', text: g.temp_c.state === 'available' ? formatTemp(g.temp_c.value, locale) : '–' },
          ]} />,
        ];
      })}
      <section className="ou-panel om-card om-wide" aria-labelledby="gpusrc-t">
        <div className="om-card-head"><b id="gpusrc-t">{t('sources')}</b></div>
        <table className="ou-table om-table" aria-label={t('sources')}>
          <thead><tr><th>{t('source')}</th><th>{t('status')}</th></tr></thead>
          <tbody>
            {(info?.gpu_providers ?? []).map((p) => (
              <tr key={p.provider}><td>{p.provider}</td><td>{p.adapters.state === 'available' ? t('adapters', { n: p.adapters.value }) : <AvailText t={t} a={p.adapters} fmt={String} />}</td></tr>
            ))}
          </tbody>
        </table>
        <p className="om-note">{t('gpuNote')}</p>
      </section>
    </div>
  );
}

const ROW = 28;

const sameRow = (a: ProcRow, b: ProcRow) => a.pid === b.pid && a.name === b.name && a.cpu === b.cpu && a.rss === b.rss && a.read_bps === b.read_bps && a.write_bps === b.write_bps && a.io === b.io;

const ProcLine = memo(function ProcLine({ r, selected, onSelect, t, locale }: { r: ProcRow; selected: boolean; onSelect: (pid: number) => void; t: T; locale: string }) {
  return (
    <tr aria-selected={selected} onClick={() => onSelect(r.pid)}>
      <td title={r.name}>{r.name}</td>
      <td className="ou-num">{r.pid}</td>
      <td className="ou-num">{formatPct(r.cpu, locale)}</td>
      <td className="ou-num">{formatSize(r.rss, locale)}</td>
      {r.io ? <><td className="ou-num">{formatRate(r.read_bps, locale)}</td><td className="ou-num">{formatRate(r.write_bps, locale)}</td></>
        : <><td className="ou-num om-na" title={t('ioHidden')}>–</td><td className="ou-num om-na" title={t('ioHidden')}>–</td></>}
    </tr>
  );
}, (a, b) => a.selected === b.selected && a.onSelect === b.onSelect && a.t === b.t && a.locale === b.locale && sameRow(a.r, b.r));

type EndStep = 'ask' | 'waiting' | 'stuck' | 'failed';

function EndDialog({ d, gone, t, onClose, onEnded }: { d: ProcDetails; gone: boolean; t: T; onClose: () => void; onEnded: () => void }) {
  const [step, setStep] = useState<EndStep>('ask');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const who = { name: d.name, pid: d.pid };
  const run = async (force: boolean) => {
    setBusy(true);
    try {
      const r = await api.endProcess(d.pid, d.key, force);
      if (r.state === 'ended') return onEnded();
      if (r.state === 'running') setStep(force ? 'stuck' : 'waiting');
      else { setError(r.reason ? reasonText(t, r.reason) : ''); setStep('failed'); }
    } catch (e) {
      setError(String((e as Error)?.message ?? e));
      setStep('failed');
    }
    setBusy(false);
  };
  useEffect(() => { if (gone && !busy && (step === 'waiting' || step === 'stuck')) onEnded(); }, [gone, busy, step]);
  return (
    <dialog className="ou-dialog om-end" ref={(e) => { if (e && !e.open) e.showModal(); }} onClose={onClose} aria-labelledby="end-title">
      <header id="end-title">{step === 'failed' ? t('endFailed', who) : t('endTitle')}</header>
      <div className="ou-dialog-body">
        {step === 'ask' && <><p><b>{t('endAsk', who)}</b></p><p>{d.polite ? t('endPolite') : t('endHard')}</p><p>{t('endLoss')}</p></>}
        {step === 'waiting' && <><p><b>{t('endWaiting', who)}</b></p><p>{t('endForceInfo')}</p></>}
        {step === 'stuck' && <p><b>{t('endStuck', who)}</b></p>}
        {step === 'failed' && <p>{error}</p>}
      </div>
      <footer>
        <button key="cancel" className="ou-btn" autoFocus onClick={onClose}>{step === 'ask' || step === 'waiting' ? t('cancel') : t('close')}</button>
        {step === 'ask' && <button key="ask" className="ou-btn ou-danger" disabled={busy} onClick={() => void run(!d.polite)}>{t('endProcess')}</button>}
        {step === 'waiting' && <button key="force" className="ou-btn ou-danger" disabled={busy} onClick={() => void run(true)}>{t('endForce')}</button>}
      </footer>
    </dialog>
  );
}

function ProcInfo({ pid, t, locale, active, onClose, onError, toast }: { pid: number; t: T; locale: string; active: boolean; onClose: () => void; onError: (e: unknown) => void; toast: (x: Omit<Toast, 'id'>) => void }) {
  const [d, setD] = useState<ProcDetails | null>(null);
  const [gone, setGone] = useState(false);
  const [ending, setEnding] = useState<ProcDetails | null>(null);
  const key = useRef<string | undefined>(undefined);

  useEffect(() => {
    if (!active || gone) return;
    let alive = true;
    const load = () => api.processDetails(pid, key.current).then((x) => {
      if (!alive) return;
      if (!x) { setGone(true); return; }
      key.current = x.key;
      setD(x);
    });
    load().catch((e) => { if (alive) onError(e); });
    const id = setInterval(() => void load().catch(() => undefined), 2000);
    return () => { alive = false; clearInterval(id); };
  }, [pid, active, gone]);

  const text = <V,>(a: Avail<V>, fmt: (v: V) => string) => (a.state === 'available' ? <span title={fmt(a.value)}>{fmt(a.value)}</span> : <AvailText t={t} a={a} fmt={fmt} />);
  const blocked = d?.blocked ? reasonText(t, d.blocked) : '';
  return (
    <section className="om-procinfo" aria-label={t('procDetails')}>
      <div className="om-card-head">
        <b className="om-trunc" title={d?.name}>{d ? `${d.name} (${t('pid')} ${d.pid})` : `${t('pid')} ${pid}`}</b>
        <button className="ou-btn ou-danger om-mini" disabled={!d || gone || !!d.blocked} title={blocked || undefined} onClick={() => setEnding(d)}>{t('endProcess')}</button>
        <span className="ou-grow" />
        <button className="ou-icon-btn" aria-label={t('close')} title={t('close')} onClick={onClose}><Icon name="x" /></button>
      </div>
      {gone && <p className="om-note">{t('procGone')}</p>}
      {!gone && blocked && <p className="om-note">{blocked}</p>}
      {d && !gone && (
        <div className="om-procprops">
          <Props rows={[
            [t('path'), text(d.path, String)],
            [t('command'), text(d.command, String)],
            [t('parentProc'), text(d.parent, (p) => `${p.name ?? '–'} (${t('pid')} ${p.pid})`)],
            [t('user'), text(d.user, String)],
          ]} />
          <Props rows={[
            [t('started'), text(d.start_ms, (ms) => formatTime(ms, locale))],
            [t('threads'), text(d.threads, (n) => formatCount(n, locale))],
            [t('memory'), text(d.rss, (n) => formatSize(n, locale))],
            [t('cpuCol'), text(d.cpu, (n) => formatPct(n, locale))],
          ]} />
        </div>
      )}
      {ending && <EndDialog d={ending} gone={gone} t={t} onClose={() => setEnding(null)} onEnded={() => {
        setEnding(null);
        setGone(true);
        toast({ kind: 'ok', title: t('endDone'), text: `${ending.name} (${t('pid')} ${ending.pid})` });
      }} />}
    </section>
  );
}

export const Processes = memo(function Processes({ t, locale, onError, toast, active = true }: { t: T; locale: string; onError: (e: unknown) => void; toast: (x: Omit<Toast, 'id'>) => void; active?: boolean }) {
  const [sort, setSort] = useState<ProcSort>('cpu');
  const [desc, setDesc] = useState(true);
  const [every, setEvery] = useState(() => Number(localStorage.getItem('openmonitor.procInterval')) || 2000);
  const [snap, setSnap] = useState<ProcSnapshot | null>(null);
  const [filter, setFilter] = useState('');
  const [sel, setSel] = useState<number | null>(null);
  const [pick, setPick] = useState(0);
  const select = useCallback((pid: number) => { setSel(pid); setPick((n) => n + 1); }, []);
  const [scroll, setScroll] = useState(0);
  const [height, setHeight] = useState(600);
  const box = useRef<HTMLDivElement>(null);

  useEffect(() => {
    localStorage.setItem('openmonitor.procInterval', String(every));
    void api.setProcesses(true, every).catch(onError);
    return () => { void api.setProcesses(false).catch(() => undefined); };
  }, [every]);

  useEffect(() => {
    if (!active) return;
    let alive = true;
    let since = 0;
    const load = () => api.processes(sort, desc, since || undefined).then((s) => {
      if (!alive || s.unchanged) return;
      since = s.unix_ms;
      setSnap(s);
    }, () => undefined);
    void load();
    const id = setInterval(load, 1000);
    return () => { alive = false; clearInterval(id); };
  }, [sort, desc, active]);

  useEffect(() => {
    const el = box.current;
    if (!el) return;
    const ro = new ResizeObserver(() => setHeight(el.clientHeight));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const rows = useMemo(() => {
    const f = filter.trim().toLowerCase();
    return (snap?.rows ?? []).filter((r) => !f || r.name.toLowerCase().includes(f) || String(r.pid) === f);
  }, [snap, filter]);
  const { start, end } = visibleRange(Math.max(0, scroll - ROW), height, ROW, rows.length);
  const head = (k: ProcSort, label: Key, num = true) => (
    <th className={num ? 'ou-num' : undefined} aria-sort={sort === k ? (desc ? 'descending' : 'ascending') : 'none'}
      onClick={() => { if (sort === k) setDesc((d) => !d); else { setSort(k); setDesc(k !== 'name' && k !== 'pid'); } }}>{t(label)}</th>
  );
  return (
    <div className="om-procs">
      <div className="om-subbar">
        <span className="om-muted">{snap?.unix_ms ? t('procCount', { n: formatCount(snap.count, locale) }) : t('procWaiting')}</span>
        {snap?.unix_ms ? <span className="om-muted">{t('procCost', { ms: formatNumber(snap.refresh_ms, locale, 1) })}</span> : null}
        <span className="ou-grow" />
        <label className="om-interval">{t('processInterval')}
          <select className="ou-select" aria-label={t('processInterval')} value={every} onChange={(e) => setEvery(Number(e.target.value))}>
            {[1000, 2000, 5000, 10000].map((n) => <option key={n} value={n}>{formatNumber(n / 1000, locale)} s</option>)}
          </select>
        </label>
        <div className="ou-search om-filter"><Icon name="search" /><input className="ou-input" type="search" aria-label={t('filter')} placeholder={t('filter')} value={filter} onChange={(e) => setFilter(e.target.value)} /></div>
      </div>
      <div className="om-proc-scroll" ref={box} onScroll={(e) => setScroll(e.currentTarget.scrollTop)}>
        <table className="ou-table om-proc-table" aria-label={t('processes')} aria-rowcount={rows.length}>
          <colgroup><col /><col className="om-c-pid" /><col className="om-c-num" /><col className="om-c-num" /><col className="om-c-num" /><col className="om-c-num" /></colgroup>
          <thead><tr>{head('name', 'name', false)}{head('pid', 'pid')}{head('cpu', 'cpuCol')}{head('memory', 'memory')}{head('read', 'diskRead')}{head('write', 'diskWrite')}</tr></thead>
          <tbody>
            {start > 0 && <tr className="om-spacer" style={{ height: start * ROW }} aria-hidden="true"><td colSpan={6} /></tr>}
            {rows.slice(start, end).map((r) => <ProcLine key={r.pid} r={r} selected={sel === r.pid} onSelect={select} t={t} locale={locale} />)}
            {end < rows.length && <tr className="om-spacer" style={{ height: (rows.length - end) * ROW }} aria-hidden="true"><td colSpan={6} /></tr>}
          </tbody>
        </table>
      </div>
      {sel !== null && <ProcInfo key={`${sel}-${pick}`} pid={sel} t={t} locale={locale} active={active} onClose={() => setSel(null)} onError={onError} toast={toast} />}
      <div className="om-subbar om-foot"><span className="om-muted">{t('procNote')}</span></div>
    </div>
  );
});

function useStats(windowMs: number | undefined, tick: number) {
  const [stats, setStats] = useState<Stat[]>([]);
  const at = useRef(0);
  useEffect(() => {
    if (Date.now() - at.current < 1500 && stats.length) return;
    at.current = Date.now();
    let alive = true;
    api.stats(windowMs).then((s) => { if (alive) setStats(s); }, () => undefined);
    return () => { alive = false; };
  }, [windowMs, tick]);
  useEffect(() => { at.current = 0; }, [windowMs]);
  return stats;
}

export function statLabel(t: T, s: Stat): string {
  const base = s.key.split(':')[0];
  const k = `stat.${base}` as Key;
  return s.label && base !== 'cpu_temp' ? `${t(k)} · ${s.label}` : s.label ? `${t(k)} (${s.label})` : t(k);
}

export function Sensors({ c }: { c: Ctx }) {
  const { t, locale, cur } = c;
  const stats = useStats(undefined, c.samples.length);
  const rows = stats.filter((s) => s.key.startsWith('temp:') || s.key.startsWith('gpu_temp:'));
  return (
    <div className="om-grid">
      <section className="ou-panel om-card om-wide om-sensors" aria-labelledby="sensall-t">
        <div className="om-card-head"><b id="sensall-t">{t('sensors')}</b><span className="ou-grow" /><span className="om-muted">{t('win.all')}</span></div>
        {rows.length === 0 ? (cur.temps.state === 'unavailable' ? <Unavail t={t} a={cur.temps} /> : <div className="om-unavail">{t('noStats')}</div>) : (
          <table className="ou-table om-table" aria-label={t('sensors')}>
            <thead><tr><th>{t('sensor')}</th><th className="ou-num">{t('current')}</th><th className="ou-num">{t('min')}</th><th className="ou-num">{t('avg')}</th><th className="ou-num">{t('max')}</th></tr></thead>
            <tbody>{rows.map((s) => (
              <tr key={s.key}><td>{s.key.startsWith('gpu_temp:') ? `${t('gpu')} · ${s.label}` : s.label}</td><td className="ou-num">{formatTemp(s.last, locale)}</td><td className="ou-num">{formatTemp(s.min, locale)}</td><td className="ou-num">{formatTemp(s.avg, locale)}</td><td className="ou-num">{formatTemp(s.max, locale)}</td></tr>
            ))}</tbody>
          </table>
        )}
      </section>
      <section className="ou-panel om-card om-wide" aria-labelledby="cputemp-t">
        <div className="om-card-head"><b id="cputemp-t">{t('stat.cpu_temp')}</b></div>
        <Props rows={[[t('temperature'), <AvailText t={t} a={cur.cpu_temp} fmt={(x) => `${formatTemp(x.celsius, locale)} (${x.label})`} />]]} />
      </section>
    </div>
  );
}

export function Statistics({ c }: { c: Ctx }) {
  const { t, locale } = c;
  const [win, setWin] = useState<number>(() => Number(localStorage.getItem('openmonitor.statsWindow')) || 0);
  useEffect(() => { localStorage.setItem('openmonitor.statsWindow', String(win)); }, [win]);
  const stats = useStats(win || undefined, c.samples.length);
  return (
    <div className="om-grid">
      <section className="ou-panel om-card om-wide" aria-labelledby="stats-t">
        <div className="om-card-head">
          <b id="stats-t">{t('statistics')}</b><span className="ou-grow" />
          <label className="om-interval">{t('window')}
            <select className="ou-select" aria-label={t('window')} value={win} onChange={(e) => setWin(Number(e.target.value))}>
              <option value={120000}>{t('win.120000')}</option><option value={600000}>{t('win.600000')}</option><option value={0}>{t('win.all')}</option>
            </select>
          </label>
        </div>
        {stats.length === 0 ? <div className="om-unavail">{t('noStats')}</div> : (
          <table className="ou-table om-table om-stats" aria-label={t('statistics')}>
            <thead><tr><th>{t('metric')}</th><th className="ou-num">{t('current')}</th><th className="ou-num">{t('min')}</th><th className="ou-num">{t('avg')}</th><th className="ou-num">{t('max')}</th><th className="ou-num">{t('count')}</th></tr></thead>
            <tbody>{stats.map((s) => (
              <tr key={s.key} data-key={s.key}>
                <td className="om-trunc" title={statLabel(t, s)}>{statLabel(t, s)}</td>
                <td className="ou-num">{formatUnit(s.last, s.unit, locale)}</td><td className="ou-num">{formatUnit(s.min, s.unit, locale)}</td>
                <td className="ou-num">{formatUnit(s.avg, s.unit, locale)}</td><td className="ou-num">{formatUnit(s.max, s.unit, locale)}</td>
                <td className="ou-num">{formatCount(s.count, locale)}</td>
              </tr>
            ))}</tbody>
          </table>
        )}
      </section>
    </div>
  );
}

const METRIC_KEYS = Object.keys(METRICS) as Metric[];

export function Alerts({ t, locale, rules, setRules, events, clear, dir, osNotify, setOsNotify }: { t: T; locale: string; rules: Rule[]; setRules: (r: Rule[]) => void; events: AlertEvent[]; clear: () => void; dir: string; osNotify: boolean; setOsNotify: (on: boolean) => void }) {
  const edit = (id: number, patch: Partial<Rule>) => setRules(rules.map((r) => (r.id === id ? { ...r, ...patch } : r)));
  const cond = (m: Metric) => (METRICS[m].below ? t('below') : t('above'));
  return (
    <div className="om-grid">
      <section className="ou-panel om-card om-wide" aria-labelledby="rules-t">
        <div className="om-card-head">
          <b id="rules-t">{t('rules')}</b><span className="ou-grow" />
          <button className="ou-btn om-mini" onClick={() => setRules([...rules, { id: nextRuleId(rules), metric: 'cpu', threshold: 90, seconds: 30, enabled: true }])}><Icon name="plus" />{t('addRule')}</button>
        </div>
        <table className="ou-table om-table om-rules" aria-label={t('rules')}>
          <colgroup><col className="om-c-on" /><col /><col className="om-c-cond" /><col className="om-c-in" /><col className="om-c-cond" /><col className="om-c-in" /><col className="om-c-x" /></colgroup>
          <thead><tr><th>{t('enabled')}</th><th>{t('metric')}</th><th>{t('condition')}</th><th className="ou-num">{t('threshold')}</th><th /><th className="ou-num">{t('duration')}</th><th /></tr></thead>
          <tbody>
            {rules.map((r) => (
              <tr key={r.id} data-rule={r.id}>
                <td><input type="checkbox" aria-label={`${t('enabled')} ${t(`metric.${r.metric}` as Key)}`} checked={r.enabled} onChange={(e) => edit(r.id, { enabled: e.target.checked })} /></td>
                <td><select className="ou-select om-cell" aria-label={t('metric')} value={r.metric} onChange={(e) => edit(r.id, { metric: e.target.value as Metric })}>
                  {METRIC_KEYS.map((m) => <option key={m} value={m}>{t(`metric.${m}` as Key)}</option>)}
                </select></td>
                <td>{cond(r.metric)}</td>
                <td className="ou-num"><span className="om-numin"><input className="ou-input" type="number" aria-label={t('threshold')} value={r.threshold} min={0} max={METRICS[r.metric].max} step={1}
                  onChange={(e) => { const v = Number(e.target.value); if (e.target.value !== '' && Number.isFinite(v)) edit(r.id, { threshold: v }); }} /><span>{METRICS[r.metric].unit}</span></span></td>
                <td>{t('forAtLeast')}</td>
                <td className="ou-num"><span className="om-numin"><input className="ou-input" type="number" aria-label={t('duration')} value={r.seconds} min={0} max={86400} step={5}
                  onChange={(e) => { const v = Math.round(Number(e.target.value)); if (e.target.value !== '' && v >= 0 && v <= 86400) edit(r.id, { seconds: v }); }} /><span>{t('seconds')}</span></span></td>
                <td><button className="ou-icon-btn" aria-label={t('removeRule')} title={t('removeRule')} onClick={() => setRules(rules.filter((x) => x.id !== r.id))}><Icon name="x" /></button></td>
              </tr>
            ))}
          </tbody>
        </table>
        <label className="ou-check om-notify"><input type="checkbox" checked={osNotify} onChange={(e) => setOsNotify(e.target.checked)} />{t('osNotify')}</label>
        <p className="om-note">{t('alertsNote', { dir })}</p>
      </section>
      <section className="ou-panel om-card om-wide" aria-labelledby="events-t">
        <div className="om-card-head">
          <b id="events-t">{t('events')}</b><span className="ou-grow" /><span className="om-muted">{formatCount(events.length, locale)}</span>
          <button className="ou-btn om-mini" disabled={!events.length} onClick={clear}><Icon name="trash" />{t('clearList')}</button>
        </div>
        {events.length === 0 ? <div className="om-unavail">{t('noEvents')}</div> : (
          <div className="om-scroll om-events">
            <table className="ou-table ou-dense om-table" aria-label={t('events')}>
              <thead><tr><th>{t('time')}</th><th>{t('metric')}</th><th>{t('where')}</th><th className="ou-num">{t('value')}</th><th>{t('condition')}</th><th className="ou-num">{t('duration')}</th></tr></thead>
              <tbody>{[...events].reverse().map((e) => (
                <tr key={e.seq}>
                  <td>{formatTime(e.unix_ms, locale)}</td><td>{t(`metric.${e.metric}` as Key)}</td><td className="om-trunc" title={e.subject}>{e.subject || '–'}</td>
                  <td className="ou-num">{formatUnit(e.value, METRICS[e.metric].unit, locale)}</td>
                  <td>{cond(e.metric)} {formatUnit(e.threshold, METRICS[e.metric].unit, locale)}</td>
                  <td className="ou-num">{e.seconds} {t('seconds')}</td>
                </tr>
              ))}</tbody>
            </table>
          </div>
        )}
      </section>
    </div>
  );
}


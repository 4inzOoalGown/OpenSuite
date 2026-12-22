import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { api, type CheckResult, type Devices, type History, type Iface, type Listing, type Probe, type Route, type TargetRow } from './api';
import { TimeChart } from './charts';
import { Dot, Empty, filterRows, Frame, KV, SortTh, useC } from './common';
import type { Key } from './i18n';
import { cmp, fmtBps, fmtBytes, fmtDate, fmtMs, fmtNumber, fmtPct, ipKey, parsePorts, type Sort } from './model';
import { Icon } from './ui';

export function ProbeTable({ probes }: { probes: Probe[] }) {
  const { t, locale } = useC();
  return (
    <table className="ou-table ou-dense on-probes">
      <thead><tr><th>{t('col.method')}</th><th>{t('col.state')}</th><th className="ou-num">{t('col.rtt')}</th></tr></thead>
      <tbody>
        {probes.map((p, i) => (
          <tr key={i} title={p.detail ?? undefined}>
            <td>{p.method === 'tcp' ? `TCP ${p.port}` : 'ICMP'}</td>
            <td><Dot up={p.method === 'icmp' && p.state === 'unavailable' ? null : p.ok} />{t(`state.${p.state}` as Key)}</td>
            <td className="ou-num">{fmtMs(p.rtt_ms, locale)}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

type TKey = 'name' | 'address' | 'pct' | 'rtt' | 'last';

export function TargetsView({ sel, setSel }: { sel: number | null; setSel: (id: number | null) => void }) {
  const c = useC();
  const { t, locale } = c;
  const [sort, setSort] = useState<Sort<TKey>>({ key: 'name', dir: 1 });
  const [menu, setMenu] = useState<{ x: number; y: number; r: TargetRow } | null>(null);
  const [last, setLast] = useState<Record<number, CheckResult>>({});
  const [hist, setHist] = useState<History | null>(null);
  const [week, setWeek] = useState<number | null>(null);
  const [checking, setChecking] = useState<number | null>(null);
  const tableRef = useRef<HTMLDivElement>(null);
  const rows = useMemo(() => {
    const f = filterRows(c.targets, c.q, (r) => `${r.target.name} ${r.target.address} ${r.target.notes}`);
    const v = (r: TargetRow) => sort.key === 'name' ? r.target.name : sort.key === 'address' ? ipKey(r.target.address) : sort.key === 'pct' ? r.day.pct : sort.key === 'rtt' ? r.day.last_rtt_ms : r.day.last_at;
    return [...f].sort((a, b) => cmp(v(a), v(b)) * sort.dir);
  }, [c.targets, c.q, sort]);
  const row = c.targets.find((r) => r.target.id === sel) ?? null;

  const loadDetail = useCallback(async (id: number | null) => {
    if (id == null) { setHist(null); return; }
    try {
      const [h, w] = await Promise.all([api.history(id, '24h'), api.history(id, '7d')]);
      setHist(h);
      setWeek(w.availability.pct);
    } catch (e) { c.fail(e); }
  }, [c.fail]);
  useEffect(() => { void loadDetail(sel); }, [sel, c.targets]);

  const check = async (r: TargetRow) => {
    setChecking(r.target.id);
    try {
      const res = await api.check({ id: r.target.id });
      setLast((l) => ({ ...l, [r.target.id]: res }));
      c.toast(res.up ? 'ok' : 'warn', t(res.up ? 'checkUp' : 'checkDown', { n: r.target.name }), res.error ? t(`err.${res.error}` as Key) : `${t(`method.${res.method}` as Key)} · ${fmtMs(res.rtt_ms, locale)}`);
      await c.reloadTargets();
    } catch (e) { c.fail(e); } finally { setChecking(null); }
  };
  const remove = (r: TargetRow) => c.confirm({
    title: t('removeTargetQ', { n: r.target.name }), body: t('removeTargetBody'), action: t('remove'), danger: true,
    run: () => void api.targetDelete(r.target.id).then(async () => { setSel(null); await c.reloadTargets(); c.toast('ok', t('removedTarget', { n: r.target.name })); }, c.fail),
  });

  useEffect(() => {
    if (!menu) return;
    const close = () => setMenu(null);
    window.addEventListener('click', close);
    return () => window.removeEventListener('click', close);
  }, [menu]);

  const onKey = (e: React.KeyboardEvent) => {
    if (e.key === 'Enter' && row) { e.preventDefault(); void check(row); return; }
    if (e.key === 'Delete' && row) { e.preventDefault(); remove(row); return; }
    if (e.key === 'F2' && row) { e.preventDefault(); c.editTarget(row.target.id); return; }
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
    e.preventDefault();
    const i = rows.findIndex((r) => r.target.id === sel);
    const n = Math.max(0, Math.min(rows.length - 1, i + (e.key === 'ArrowDown' ? 1 : -1)));
    if (rows[n]) setSel(rows[n].target.id);
  };

  const lr = row ? last[row.target.id] : undefined;
  const details = row ? (
    <div className="on-dbody">
      <div className="on-dhead"><Dot up={row.day.last_up} /><b title={row.target.name}>{row.target.name}</b></div>
      <div className="on-actions" role="toolbar" aria-label={t('actions')}>
        <button className="ou-btn ou-primary on-check-now" disabled={checking === row.target.id} onClick={() => void check(row)}>{checking === row.target.id ? <span className="ou-spinner" /> : <Icon name="play" />}{t('checkNow')}</button>
        <button className="ou-btn" onClick={() => c.go('latency', { id: row.target.id, address: row.target.address })}><Icon name="clock" />{t('nav.latency')}</button>
        <button className="ou-btn" onClick={() => c.go('trace', { id: row.target.id, address: row.target.address })}><Icon name="tree" />{t('nav.trace')}</button>
        <button className="ou-btn" title="F2" onClick={() => c.editTarget(row.target.id)}><Icon name="pencil" />{t('edit')}</button>
      </div>
      <div className="ou-props on-props">
        <KV k={t('field.address')} mono>{row.target.address}</KV>
        <KV k={t('field.ports')}>{row.target.ports.length ? row.target.ports.join(', ') : <span className="on-muted">{t('noPorts')}</span>}</KV>
        <KV k={t('field.monitor')}>{row.target.monitor ? t('everyS', { n: row.target.interval_s }) : <span className="on-muted">{t('off')}</span>}</KV>
        <KV k={t('avail24')}>{fmtPct(row.day.pct, locale)} <span className="on-muted">{t('checksN', { n: row.day.checks })}</span></KV>
        <KV k={t('avail7d')}>{fmtPct(week, locale)}</KV>
        <KV k={t('avgRtt24')}>{fmtMs(row.day.avg_rtt_ms, locale)}</KV>
        <KV k={t('lastCheck')}>{row.day.last_at ? fmtDate(row.day.last_at, locale) : <span className="on-muted">{t('never')}</span>}</KV>
        {row.next_check && <KV k={t('nextCheck')}>{fmtDate(row.next_check, locale)}</KV>}
        {row.target.notes && <KV k={t('field.notes')}>{row.target.notes}</KV>}
      </div>
      {lr && (
        <>
          <h4>{t('lastResult')}</h4>
          {lr.resolved && lr.resolved.via === 'system' && <p className="on-note">{t('resolvedTo', { n: lr.resolved.input, ip: lr.resolved.ip })}</p>}
          <ProbeTable probes={lr.probes} />
        </>
      )}
      <h4>{t('latency24')}</h4>
      {hist && hist.checks.length ? (
        <TimeChart points={hist.checks.map((x) => ({ t: x.at, v: x.up ? x.rtt_ms : null, up: x.up }))} from={hist.from} to={hist.to} locale={locale} height={150} label={t('latency24')} downLabel={t('availability')} />
      ) : <p className="on-note">{t('noChecks')}</p>}
      <div className="on-actions">
        <button className="ou-btn" onClick={() => c.go('history', { id: row.target.id })}><Icon name="clock" />{t('openHistory')}</button>
        <button className="ou-btn ou-danger" onClick={() => remove(row)}><Icon name="trash" />{t('remove')}</button>
      </div>
    </div>
  ) : <p className="on-note on-pad">{t('selectTarget')}</p>;

  return (
    <Frame title={t('nav.targets')} sub={t('targetsSub', { n: fmtNumber(rows.length, locale) })} details={details}
      actions={<button className="ou-btn" onClick={() => c.editTarget(null)}><Icon name="plus" />{t('addTarget')}</button>}>
      <div className="ou-panel-body on-tablewrap" ref={tableRef} tabIndex={0} onKeyDown={onKey} aria-label={t('nav.targets')}>
        {!rows.length ? (
          <Empty title={c.q ? t('noMatch') : t('noTargets')} hint={c.q ? undefined : t('noTargetsHint')}>
            {!c.q && <button className="ou-btn ou-primary" onClick={() => c.editTarget(null)}><Icon name="plus" />{t('addTarget')}</button>}
          </Empty>
        ) : (
          <table className="ou-table on-targets">
            <colgroup><col className="on-c-dot" /><col /><col className="on-c-addr" /><col className="on-c-ports" /><col className="on-c-mon" /><col className="on-c-pct" /><col className="on-c-rtt" /><col className="on-c-date" /></colgroup>
            <thead><tr>
              <th aria-label={t('col.status')} />
              <SortTh k="name" sort={sort} setSort={setSort}>{t('col.name')}</SortTh>
              <SortTh k="address" sort={sort} setSort={setSort}>{t('col.address')}</SortTh>
              <th>{t('col.ports')}</th>
              <th>{t('col.monitor')}</th>
              <SortTh k="pct" sort={sort} setSort={setSort} num>{t('col.avail24')}</SortTh>
              <SortTh k="rtt" sort={sort} setSort={setSort} num>{t('col.lastRtt')}</SortTh>
              <SortTh k="last" sort={sort} setSort={setSort}>{t('col.lastCheck')}</SortTh>
            </tr></thead>
            <tbody>
              {rows.map((r) => (
                <tr key={r.target.id} data-id={r.target.id} aria-selected={r.target.id === sel} onClick={() => setSel(r.target.id)} onDoubleClick={() => void check(r)}
                  onContextMenu={(e) => { e.preventDefault(); setSel(r.target.id); setMenu({ x: e.clientX, y: e.clientY, r }); }}>
                  <td><Dot up={r.day.last_up} title={r.day.last_up == null ? t('never') : t(r.day.last_up ? 'up' : 'down')} /></td>
                  <td title={r.target.name}>{r.target.name}</td>
                  <td className="ou-mono">{r.target.address}</td>
                  <td>{r.target.ports.join(', ') || <span className="on-muted">–</span>}</td>
                  <td>{r.target.monitor ? t('everyS', { n: r.target.interval_s }) : <span className="on-muted">{t('off')}</span>}</td>
                  <td className="ou-num">{fmtPct(r.day.pct, locale)}</td>
                  <td className="ou-num">{fmtMs(r.day.last_rtt_ms, locale)}</td>
                  <td>{r.day.last_at ? fmtDate(r.day.last_at, locale) : <span className="on-muted">{t('never')}</span>}</td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </div>
      {menu && (
        <div className="ou-menu on-menu" role="menu" style={{ left: Math.min(menu.x, window.innerWidth - 240), top: Math.min(menu.y, window.innerHeight - 220) }} onClick={(e) => e.stopPropagation()}>
          <button role="menuitem" onClick={() => { setMenu(null); void check(menu.r); }}>{t('checkNow')}<kbd>Enter</kbd></button>
          <button role="menuitem" onClick={() => { setMenu(null); c.go('latency', { id: menu.r.target.id, address: menu.r.target.address }); }}>{t('nav.latency')}</button>
          <button role="menuitem" onClick={() => { setMenu(null); c.go('trace', { id: menu.r.target.id, address: menu.r.target.address }); }}>{t('nav.trace')}</button>
          <button role="menuitem" onClick={() => { setMenu(null); c.go('history', { id: menu.r.target.id }); }}>{t('openHistory')}</button>
          <hr />
          <button role="menuitem" onClick={() => { setMenu(null); c.editTarget(menu.r.target.id); }}>{t('edit')}…<kbd>F2</kbd></button>
          <button role="menuitem" onClick={() => { setMenu(null); remove(menu.r); }}>{t('remove')}…<kbd>Del</kbd></button>
        </div>
      )}
    </Frame>
  );
}

type DKey = 'ip' | 'name' | 'mac' | 'iface' | 'source' | 'check';

export function DevicesView() {
  const c = useC();
  const { t, locale } = c;
  const [d, setD] = useState<Devices | null>(null);
  const [sel, setSel] = useState<string | null>(null);
  const [sort, setSort] = useState<Sort<DKey>>({ key: 'ip', dir: 1 });
  const [ports, setPorts] = useState('');
  const [name, setName] = useState('');
  const [running, setRunning] = useState(false);
  const load = useCallback(async () => { try { setD(await api.devices()); } catch (e) { c.fail(e); } }, [c.fail]);
  useEffect(() => { void load(); }, [load]);
  const rows = useMemo(() => {
    const f = filterRows(d?.devices ?? [], c.q, (x) => `${x.ip} ${x.name} ${x.mac ?? ''} ${x.interface ?? ''}`);
    const v = (x: Devices['devices'][number]) => sort.key === 'ip' ? ipKey(x.ip) : sort.key === 'name' ? x.name : sort.key === 'mac' ? x.mac : sort.key === 'iface' ? x.interface : sort.key === 'source' ? x.source : x.check_at;
    return [...f].sort((a, b) => cmp(v(a), v(b)) * sort.dir);
  }, [d, c.q, sort]);
  const dev = d?.devices.find((x) => x.ip === sel) ?? null;
  useEffect(() => { setName(dev?.name ?? ''); }, [sel, dev?.name]);
  const pp = parsePorts(ports);
  const checkIps = async (ips: string[]) => {
    if (!pp) return;
    setRunning(true);
    try {
      const r = await api.deviceCheck(ips, pp);
      c.toast('ok', t('devicesChecked', { n: r.length }), t('devicesUp', { n: r.filter((x) => x.up).length }));
      await load();
    } catch (e) { c.fail(e); } finally { setRunning(false); }
  };
  const inScope = rows.filter((x) => x.in_scope).map((x) => x.ip).slice(0, 64);
  const details = dev ? (
    <div className="on-dbody">
      <div className="on-dhead"><Dot up={dev.check_up} /><b className="ou-mono">{dev.ip}</b></div>
      <div className="ou-props on-props">
        <KV k={t('field.name')}><input className="ou-input" aria-label={t('field.name')} value={name} onChange={(e) => setName(e.target.value)}
          onBlur={() => { if (name !== dev.name) void api.deviceName(dev.ip, name).then(load, c.fail); }} onKeyDown={(e) => { if (e.key === 'Enter') (e.target as HTMLInputElement).blur(); }} /></KV>
        <KV k={t('col.mac')} mono>{dev.mac ?? <span className="on-muted">{t('notKnown')}</span>}</KV>
        <KV k={t('col.interface')}>{dev.interface ?? '–'}</KV>
        <KV k={t('col.class')}>{dev.class ? t(`class.${dev.class}` as Key) : '–'}</KV>
        <KV k={t('col.scope')}>{dev.in_scope ? t('inScope') : <span className="on-warn">{t('outOfScope')}</span>}</KV>
        <KV k={t('col.source')}>{dev.source.split(',').map((s) => t(`source.${s}` as Key)).join(', ')}</KV>
        <KV k={t('neighbourState')}>{dev.neighbour ?? <span className="on-muted">{t('notInTable')}</span>}</KV>
        <KV k={t('firstSeen')}>{fmtDate(dev.first_seen, locale)}</KV>
        <KV k={t('lastSeen')}>{fmtDate(dev.last_seen, locale)}</KV>
        <KV k={t('lastCheck')}>{dev.check_at ? `${t(dev.check_up ? 'up' : 'down')} · ${fmtMs(dev.check_rtt, locale)} · ${fmtDate(dev.check_at, locale)}` : <span className="on-muted">{t('never')}</span>}</KV>
      </div>
      <div className="on-actions">
        <button className="ou-btn ou-primary" disabled={!dev.in_scope || !pp || running} onClick={() => void checkIps([dev.ip])}><Icon name="play" />{t('checkNow')}</button>
        <button className="ou-btn" onClick={() => c.editTarget(null, dev.ip)}><Icon name="plus" />{t('addAsTarget')}</button>
        <button className="ou-btn ou-danger" onClick={() => void api.deviceDelete(dev.ip).then(() => { setSel(null); return load(); }, c.fail)}><Icon name="trash" />{t('forget')}</button>
      </div>
      {!dev.in_scope && <p className="ou-inline-msg ou-warn">{t('deviceOutOfScope')}</p>}
    </div>
  ) : <p className="on-note on-pad">{t('selectDevice')}</p>;
  return (
    <Frame title={t('nav.devices')} sub={d ? t('devicesSub', { n: rows.length, s: d.source || '–' }) : t('loading')} details={details}
      actions={<>
        <input className="ou-input on-ports-in" aria-label={t('checkPorts')} placeholder={t('checkPortsPh')} value={ports} onChange={(e) => setPorts(e.target.value)} />
        <button className="ou-btn" disabled={!inScope.length || !pp || running} title={t('checkInScopeHint')} onClick={() => void checkIps(inScope)}>{running ? <span className="ou-spinner" /> : <Icon name="play" />}{t('checkInScope', { n: inScope.length })}</button>
        <button className="ou-btn" onClick={() => void load()}><Icon name="refresh" />{t('readTable')}</button>
      </>}>
      {!pp && <p className="ou-inline-msg ou-error on-msg" role="alert">{t('badPorts')}</p>}
      {d?.unavailable && <p className="ou-inline-msg ou-warn on-msg">{t(`reason.${d.unavailable}` as Key)}</p>}
      <div className="ou-panel-body on-tablewrap" tabIndex={0} aria-label={t('nav.devices')}>
        {!rows.length ? <Empty title={t('noDevices')} hint={t('noDevicesHint')} /> : (
          <table className="ou-table on-devices">
            <colgroup><col className="on-c-dot" /><col className="on-c-ip" /><col /><col className="on-c-mac" /><col className="on-c-if" /><col className="on-c-src" /><col className="on-c-scope" /><col className="on-c-rtt" /></colgroup>
            <thead><tr>
              <th aria-label={t('col.status')} />
              <SortTh k="ip" sort={sort} setSort={setSort}>{t('col.ip')}</SortTh>
              <SortTh k="name" sort={sort} setSort={setSort}>{t('col.name')}</SortTh>
              <SortTh k="mac" sort={sort} setSort={setSort}>{t('col.mac')}</SortTh>
              <SortTh k="iface" sort={sort} setSort={setSort}>{t('col.interface')}</SortTh>
              <SortTh k="source" sort={sort} setSort={setSort}>{t('col.source')}</SortTh>
              <th>{t('col.scope')}</th>
              <SortTh k="check" sort={sort} setSort={setSort} num>{t('col.lastRtt')}</SortTh>
            </tr></thead>
            <tbody>
              {rows.map((x) => (
                <tr key={x.ip} data-ip={x.ip} aria-selected={x.ip === sel} onClick={() => setSel(x.ip)}>
                  <td><Dot up={x.check_up} /></td>
                  <td className="ou-mono">{x.ip}</td>
                  <td>{x.name || <span className="on-muted">–</span>}</td>
                  <td className="ou-mono">{x.mac ?? '–'}</td>
                  <td>{x.interface ?? '–'}</td>
                  <td>{x.source.split(',').map((s) => t(`source.${s}` as Key)).join(', ')}</td>
                  <td>{x.in_scope ? t('inScope') : <span className="on-warn">{t('outOfScope')}</span>}</td>
                  <td className="ou-num">{x.check_at ? (x.check_up ? fmtMs(x.check_rtt, locale) : t('down')) : '–'}</td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </div>
      <p className="on-foot">{t('devicesNote')}{d?.notes.map((n) => ` ${t(`note.${n}` as Key)}`).join('')}</p>
    </Frame>
  );
}

const RANGES = ['1h', '24h', '7d', '30d'] as const;

export function HistoryView() {
  const c = useC();
  const { t, locale } = c;
  const [id, setId] = useState<number | null>(c.prefill?.id ?? c.targets[0]?.target.id ?? null);
  const [range, setRange] = useState<string>('24h');
  const [h, setH] = useState<History | null>(null);
  const [sel, setSel] = useState<number | null>(null);
  const [probes, setProbes] = useState<Probe[] | null>(null);
  useEffect(() => { if (c.prefill?.id) setId(c.prefill.id); }, [c.prefill]);
  useEffect(() => { if (id == null && c.targets[0]) setId(c.targets[0].target.id); }, [c.targets]);
  const load = useCallback(async () => { if (id == null) return; try { setH(await api.history(id, range)); } catch (e) { c.fail(e); } }, [id, range]);
  useEffect(() => { void load(); }, [load, c.targets]);
  useEffect(() => { setProbes(null); if (sel != null) api.checkDetail(sel).then((p) => setProbes(p as Probe[]), c.fail); }, [sel]);
  const checks = useMemo(() => [...(h?.checks ?? [])].reverse(), [h]);
  const ck = checks.find((x) => x.id === sel);
  const details = ck ? (
    <div className="on-dbody">
      <div className="on-dhead"><Dot up={ck.up} /><b>{fmtDate(ck.at, locale)}</b></div>
      <div className="ou-props on-props">
        <KV k={t('field.address')} mono>{ck.address}</KV>
        <KV k={t('col.ip')} mono>{ck.ip ?? '–'}</KV>
        <KV k={t('col.method')}>{ck.method ? t(`method.${ck.method}` as Key) : '–'}</KV>
        <KV k={t('col.rtt')}>{fmtMs(ck.rtt_ms, locale)}</KV>
        {ck.error && <KV k={t('col.error')}>{t(`err.${ck.error}` as Key)}</KV>}
      </div>
      {probes && <ProbeTable probes={probes} />}
    </div>
  ) : <p className="on-note on-pad">{t('selectCheck')}</p>;
  const a = h?.availability;
  return (
    <Frame title={t('nav.history')} sub={h ? t('historySub', { n: h.target.name, c: t('checksCount', { n: a?.checks ?? 0 }), p: fmtPct(a?.pct, locale) }) : t('noTargets')} details={details}
      actions={<>
        <select className="ou-select" aria-label={t('field.target')} value={id ?? ''} onChange={(e) => { setId(Number(e.target.value)); setSel(null); }}>
          {c.targets.map((r) => <option key={r.target.id} value={r.target.id}>{r.target.name}</option>)}
        </select>
        <div className="on-seg" role="group" aria-label={t('range')}>
          {RANGES.map((r) => <button key={r} className="ou-btn" aria-pressed={range === r} onClick={() => setRange(r)}>{t(`range.${r}` as Key)}</button>)}
        </div>
      </>}>
      <div className="ou-panel-body on-scroll">
        {!h ? <Empty title={t('noTargets')} hint={t('noTargetsHint')} /> : (
          <>
            <div className="on-summary">
              <span>{t('availability')}: <b>{fmtPct(a?.pct, locale)}</b></span>
              <span>{t('checksUp', { n: a?.checks ?? 0, u: a?.up ?? 0 })}</span>
              <span>{t('avgRtt')}: <b>{fmtMs(a?.avg_rtt_ms, locale)}</b></span>
            </div>
            {h.checks.length ? <TimeChart points={h.checks.map((x) => ({ t: x.at, v: x.up ? x.rtt_ms : null, up: x.up }))} from={h.from} to={h.to} locale={locale} label={t('latencyChart')} downLabel={t('availability')} />
              : <p className="on-note on-pad">{t('noChecksRange')}</p>}
            <table className="ou-table on-checks">
              <thead><tr><th className="on-c-dot" /><th>{t('col.time')}</th><th>{t('col.method')}</th><th className="ou-num">{t('col.rtt')}</th><th>{t('col.error')}</th></tr></thead>
              <tbody>
                {checks.slice(0, 500).map((x) => (
                  <tr key={x.id} aria-selected={x.id === sel} onClick={() => setSel(x.id)}>
                    <td><Dot up={x.up} /></td>
                    <td>{fmtDate(x.at, locale)}</td>
                    <td>{x.method ? t(`method.${x.method}` as Key) : '–'}</td>
                    <td className="ou-num">{fmtMs(x.rtt_ms, locale)}</td>
                    <td>{x.error ? t(`err.${x.error}` as Key) : ''}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </>
        )}
      </div>
    </Frame>
  );
}

export function InterfacesView() {
  const c = useC();
  const { t, locale } = c;
  const [ifs, setIfs] = useState<Iface[] | null>(null);
  const [sel, setSel] = useState<string | null>(null);
  const load = useCallback(async () => { try { const r = await api.interfaces(); setIfs(r); setSel((s) => s ?? r[0]?.name ?? null); } catch (e) { c.fail(e); } }, [c.fail]);
  useEffect(() => { void load(); }, [load]);
  const rows = filterRows(ifs ?? [], c.q, (i) => `${i.name} ${i.friendly ?? ''} ${i.mac ?? ''} ${i.ipv4.map((a) => a.ip).join(' ')} ${i.ipv6.map((a) => a.ip).join(' ')}`);
  const i = ifs?.find((x) => x.name === sel) ?? null;
  const details = i ? (
    <div className="on-dbody">
      <div className="on-dhead"><Dot up={i.up} /><b>{i.friendly ?? i.name}</b>{i.default && <span className="ou-badge ou-info">{t('defaultRoute')}</span>}</div>
      <div className="ou-props on-props">
        <KV k={t('col.name')} mono>{i.name}</KV>
        <KV k={t('col.index')}>{i.index}</KV>
        <KV k={t('col.type')}>{i.kind}</KV>
        <KV k={t('col.state')}>{i.state}</KV>
        <KV k={t('col.mac')} mono>{i.mac ?? '–'}</KV>
        <KV k="MTU">{i.mtu ?? '–'}</KV>
        <KV k={t('col.speed')}>{i.speed_bps ? fmtBps(i.speed_bps, locale) : <span className="on-muted">{t('notReported')}</span>}</KV>
        <KV k="IPv4" mono>{i.ipv4.map((a) => `${a.ip}/${a.prefix}`).join(', ') || '–'}</KV>
        <KV k="IPv6" mono>{i.ipv6.map((a) => `${a.ip}/${a.prefix}`).join(', ') || '–'}</KV>
        <KV k={t('col.gateway')} mono>{i.gateway.join(', ') || '–'}</KV>
        <KV k="DNS" mono>{i.dns.join(', ') || '–'}</KV>
        <KV k="DHCP">{i.dhcp4 == null ? <span className="on-muted">{t('notReported')}</span> : t(i.dhcp4 ? 'yes' : 'no')}</KV>
        <KV k={t('rxBytes')}>{fmtBytes(i.rx_bytes, locale)}</KV>
        <KV k={t('txBytes')}>{fmtBytes(i.tx_bytes, locale)}</KV>
      </div>
    </div>
  ) : <p className="on-note on-pad">{t('selectInterface')}</p>;
  return (
    <Frame title={t('nav.interfaces')} sub={ifs ? t('ifSub', { n: ifs.length, u: ifs.filter((x) => x.up).length }) : t('loading')} details={details}
      actions={<button className="ou-btn" onClick={() => void load()}><Icon name="refresh" />{t('refresh')}</button>}>
      <div className="ou-panel-body on-tablewrap" tabIndex={0} aria-label={t('nav.interfaces')}>
        <table className="ou-table on-ifs">
          <colgroup><col className="on-c-dot" /><col className="on-c-ifname" /><col className="on-c-type" /><col className="on-c-mac" /><col /><col className="on-c-gw" /><col className="on-c-mtu" /></colgroup>
          <thead><tr><th aria-label={t('col.status')} /><th>{t('col.name')}</th><th>{t('col.type')}</th><th>{t('col.mac')}</th><th>{t('col.addresses')}</th><th>{t('col.gateway')}</th><th className="ou-num">MTU</th></tr></thead>
          <tbody>
            {rows.map((x) => (
              <tr key={x.name} data-if={x.name} aria-selected={x.name === sel} onClick={() => setSel(x.name)}>
                <td><Dot up={x.up} /></td>
                <td title={x.friendly ?? x.name}>{x.friendly ?? x.name}</td>
                <td>{x.kind}</td>
                <td className="ou-mono">{x.mac ?? '–'}</td>
                <td className="ou-mono on-trunc" title={[...x.ipv4, ...x.ipv6].map((a) => `${a.ip}/${a.prefix}`).join('\n')}>{[...x.ipv4, ...x.ipv6].map((a) => `${a.ip}/${a.prefix}`).join(', ') || '–'}</td>
                <td className="ou-mono">{x.gateway.join(', ') || '–'}</td>
                <td className="ou-num">{x.mtu ?? '–'}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <p className="on-foot">{t('ifNote')}</p>
    </Frame>
  );
}

export function RoutesView() {
  const c = useC();
  const { t } = c;
  const [r, setR] = useState<Listing<Route> | null>(null);
  const [dns, setDns] = useState<Listing<string> | null>(null);
  const load = useCallback(async () => { try { const [a, b] = await Promise.all([api.routes(), api.resolvers()]); setR(a); setDns(b); } catch (e) { c.fail(e); } }, [c.fail]);
  useEffect(() => { void load(); }, [load]);
  const rows = filterRows(r?.items ?? [], c.q, (x) => `${x.destination} ${x.gateway ?? ''} ${x.interface}`);
  const details = (
    <div className="on-dbody">
      <h4>{t('resolvers')}</h4>
      {dns?.items.length ? <ul className="on-list ou-mono">{dns.items.map((x) => <li key={x}>{x}</li>)}</ul> : <p className="on-note">{dns?.unavailable ? t(`reason.${dns.unavailable}` as Key) : '–'}</p>}
      <p className="on-note">{t('readFrom', { s: dns?.source ?? '–' })}</p>
      <h4>{t('routeSource')}</h4>
      <p className="on-note ou-mono">{r?.source ?? '–'}</p>
      {r?.notes.map((n) => <p key={n} className="on-note">{t(`note.${n}` as Key)}</p>)}
    </div>
  );
  return (
    <Frame title={t('nav.routes')} sub={r ? t('routesSub', { n: rows.length, d: rows.filter((x) => x.default).length }) : t('loading')} details={details} detailsTitle={t('sources')}
      actions={<button className="ou-btn" onClick={() => void load()}><Icon name="refresh" />{t('refresh')}</button>}>
      {r?.unavailable && <p className="ou-inline-msg ou-warn on-msg">{t(`reason.${r.unavailable}` as Key)}</p>}
      <div className="ou-panel-body on-tablewrap" tabIndex={0} aria-label={t('nav.routes')}>
        <table className="ou-table on-routes">
          <colgroup><col /><col className="on-c-gw2" /><col className="on-c-if" /><col className="on-c-mtu" /><col className="on-c-mtu" /></colgroup>
          <thead><tr><th>{t('col.destination')}</th><th>{t('col.gateway')}</th><th>{t('col.interface')}</th><th className="ou-num">{t('col.metric')}</th><th>IP</th></tr></thead>
          <tbody>
            {rows.map((x, i) => (
              <tr key={i} className={x.default ? 'on-default' : undefined}>
                <td className="ou-mono">{x.destination}{x.default && <span className="ou-badge ou-info on-inline-badge">{t('defaultRoute')}</span>}</td>
                <td className="ou-mono">{x.gateway ?? <span className="on-muted">{t('onLink')}</span>}</td>
                <td>{x.interface}</td>
                <td className="ou-num">{x.metric}</td>
                <td>IPv{x.family}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </Frame>
  );
}

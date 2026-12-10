import { useCallback, useEffect, useRef, useState } from 'react';
import { api, OUTCOMES, type Count, type Explain, type LogRow, type Stats } from './api';
import { Head, HourChart, Layout, OutcomeBadge, useInterval, type Ctx } from './common';
import type { Key } from './i18n';
import { cacheHitRate, fmtCount, fmtDate, fmtLogTime, fmtMs, fmtPct, fmtUptime, isEditable } from './model';
import { Icon } from './ui';

export function Overview({ ctx, onStart }: { ctx: Ctx; onStart: () => void }) {
  const { t, locale, status } = ctx;
  const s = status?.server ?? null;
  const running = status?.mode === 'in_process' || status?.mode === 'external';
  const [stats, setStats] = useState<Stats | null>(null);
  const load = useCallback(() => { api.stats(24).then(setStats, () => setStats(null)); }, []);
  useEffect(load, [load]);
  useInterval(load, 10000);
  const c = s?.counters;
  const exp = status?.exposure;
  const state = status ? t(`mode.${status.mode}` as Key) : t('loading');
  const head = (
    <Head title={t('page.overview')} sub={state}>
      {ctx.info?.can_serve && !running && <button className="ou-btn ou-primary" onClick={onStart}><Icon name="play" />{t('startService')}</button>}
    </Head>
  );
  const counterRows: [Key, number | undefined][] = c ? [
    ['ctr.total', c.total], ['ctr.forwarded', c.forwarded], ['ctr.cached', c.cached], ['ctr.blocked', c.blocked], ['ctr.local', c.local],
    ['ctr.refused', c.refused], ['ctr.rate_limited', c.rate_limited], ['ctr.failed', c.failed], ['ctr.rejected', c.rejected],
    ['ctr.truncated', c.truncated], ['ctr.malformed', c.malformed],
  ] : [];
  const body = (
    <div className="ou-panel-body od-scroll" tabIndex={0} aria-label={t('page.overview')}>
      <div className="od-overview">
        <section className="od-sec">
          <h4>{t('sec.service')}</h4>
          {!running && (
            <p className="ou-inline-msg ou-info" data-testid="stopped-note">
              {status?.mode === 'stale' ? t('staleNote', { d: s ? fmtDate(s.heartbeat, locale) : '–' }) : t('stoppedNote')} {ctx.info?.can_serve ? t('stoppedDesktop') : t('stoppedCli')}
            </p>
          )}
          <div className="ou-props od-props">
            <span className="ou-key">{t('field.state')}</span><span className="ou-val" data-testid="state">{state}</span>
            <span className="ou-key">{t('field.udp')}</span><span className="ou-val ou-mono">{running && s ? s.udp : `${status?.config.listen.address ?? '–'}:${status?.config.listen.port ?? '–'}`}</span>
            <span className="ou-key">{t('field.tcp')}</span><span className="ou-val ou-mono">{running && s ? (s.tcp ?? t('off')) : status?.config.listen.tcp ? t('notRunning') : t('off')}</span>
            {running && s && <><span className="ou-key">{t('field.started')}</span><span className="ou-val">{fmtDate(s.started, locale)} · {fmtUptime(status!.now - s.started)}</span></>}
            {running && s && <><span className="ou-key">{t('field.pid')}</span><span className="ou-val">{s.pid}</span></>}
            {running && s && <><span className="ou-key">{t('field.cache')}</span><span className="ou-val">{t('cacheText', { n: fmtCount(s.cache.entries, locale), m: fmtCount(s.cache.max, locale), r: cacheHitRate(s.cache.hits, s.cache.misses, locale) })}</span></>}
            {running && s && <><span className="ou-key">{t('field.filters')}</span><span className="ou-val">{t('filtersText', { n: fmtCount(s.filters.entries, locale), l: s.filters.lists })}</span></>}
            {running && s && s.log.dropped > 0 && <><span className="ou-key">{t('field.logDropped')}</span><span className="ou-val od-warn">{fmtCount(s.log.dropped, locale)}</span></>}
          </div>
          {s?.restart_required && running && <p className="ou-inline-msg ou-warn">{t('restartRequired')}</p>}
          {s?.reload_error && running && <p className="ou-inline-msg ou-error">{t('reloadError', { e: s.reload_error })}</p>}
          {(s?.filters.missing.length ?? 0) > 0 && running && <p className="ou-inline-msg ou-warn">{t('listsMissing', { n: s!.filters.missing.map((m) => m.id).join(', ') })}</p>}
        </section>
        <section className="od-sec">
          <h4>{t('sec.exposure')}</h4>
          {exp?.ok && exp.summary ? (
            <>
              <div className="ou-props od-props">
                <span className="ou-key">{t('field.bind')}</span><span className="ou-val"><span className="ou-mono">{exp.summary.bind}</span> · {t(`scope.${exp.summary.bind_scope}` as Key)}</span>
                <span className="ou-key">{t('field.allowedClients')}</span>
                <span className="ou-val od-wrap" data-testid="allowed-clients">{exp.summary.clients.map((x) => `${x.net} (${t(`scope.${x.scope}` as Key)})`).join(', ')}</span>
              </div>
              <p className={`ou-inline-msg ${exp.summary.confirmed_public ? 'ou-warn' : 'ou-ok'}`}>{exp.summary.confirmed_public ? t('exposurePublic') : exp.summary.bind_scope === 'loopback' ? t('exposureLocal') : t('exposureLan')}</p>
            </>
          ) : exp?.error ? <p className="ou-inline-msg ou-error">{ctx.tErr(exp.error)}</p> : null}
        </section>
        <section className="od-sec od-span2">
          <h4>{t('sec.last24')}</h4>
          {stats ? <HourChart hours={stats.hours} t={t} locale={locale} /> : <p className="od-side-note">{t('statsUnavailable')}</p>}
        </section>
        <section className="od-sec">
          <h4>{t('sec.counters')}</h4>
          {running && c ? (
            <table className="ou-table ou-dense od-counters">
              <tbody>{counterRows.map(([k, v]) => <tr key={k} data-counter={k}><td>{t(k)}</td><td className="ou-num">{fmtCount(v ?? 0, locale)}</td><td className="ou-num od-muted">{k === 'ctr.total' ? '' : fmtPct(v ?? 0, c.total, locale)}</td></tr>)}</tbody>
            </table>
          ) : <p className="od-side-note">{t('countersUnavailable')}</p>}
          {running && <p className="od-side-note">{t('countersNote')}</p>}
        </section>
        <section className="od-sec">
          <h4>{t('sec.upstreams')}</h4>
          {running && s ? (
            <table className="ou-table ou-dense od-health">
              <thead><tr><th>{t('col.name')}</th><th className="ou-num">{t('col.ok')}</th><th className="ou-num">{t('col.failed')}</th><th className="ou-num">{t('col.rtt')}</th><th>{t('col.lastError')}</th></tr></thead>
              <tbody>{s.upstreams.map((u) => (
                <tr key={u.id} title={u.target}>
                  <td><span className={`ou-dot ${u.fail > 0 && (u.last_fail ?? 0) > (u.last_ok ?? 0) ? 'ou-error' : u.ok > 0 ? 'ou-ok' : ''}`} /> {u.name || u.id}</td>
                  <td className="ou-num">{fmtCount(u.ok, locale)}</td>
                  <td className="ou-num">{fmtCount(u.fail, locale)}</td>
                  <td className="ou-num">{fmtMs(u.last_rtt_ms, locale)}</td>
                  <td className="od-trunc" title={u.last_error ?? ''}>{u.last_error ?? '–'}</td>
                </tr>
              ))}</tbody>
            </table>
          ) : <p className="od-side-note">{t('healthUnavailable')}</p>}
        </section>
      </div>
    </div>
  );
  return <Layout ctx={ctx} head={head} body={body} />;
}

type Menu = { x: number; y: number; r: LogRow } | null;

export function QueryLog({ ctx, searchRef }: { ctx: Ctx; searchRef: React.RefObject<HTMLInputElement | null> }) {
  const { t, locale } = ctx;
  const [rows, setRows] = useState<LogRow[] | null>(null);
  const [total, setTotal] = useState(0);
  const [q, setQ] = useState('');
  const [outcome, setOutcome] = useState('');
  const [live, setLive] = useState(true);
  const [sel, setSel] = useState<number | null>(null);
  const [menu, setMenu] = useState<Menu>(null);
  const [ex, setEx] = useState<Explain | null>(null);
  const tableRef = useRef<HTMLDivElement>(null);
  const load = useCallback(async () => {
    try {
      const r = await api.querylog({ q, outcome, limit: 500 });
      setRows(r.rows);
      setTotal(r.total);
    } catch (e) { ctx.fail(e); }
  }, [q, outcome]);
  useEffect(() => { void load(); }, [load]);
  useInterval(() => void load(), 3000, live);
  const row = rows?.find((r) => r.id === sel) ?? null;
  const exSeq = useRef(0);
  const loadExplain = (name: string) => {
    const n = ++exSeq.current;
    api.explain(name, '').then((e) => { if (n === exSeq.current) setEx(e); }, () => { if (n === exSeq.current) setEx(null); });
  };
  useEffect(() => {
    setEx(null);
    if (row) loadExplain(row.qname);
  }, [row?.id]);
  useEffect(() => {
    if (!menu) return;
    const close = () => setMenu(null);
    window.addEventListener('click', close);
    return () => window.removeEventListener('click', close);
  }, [menu]);
  const rule = async (kind: 'block' | 'allow', name: string) => {
    try {
      await api.addRule(kind, name);
      await ctx.reloadConfig();
      ctx.toast('ok', t(kind === 'block' ? 'ruleBlocked' : 'ruleAllowed', { n: name }));
      loadExplain(name);
    } catch (e) { ctx.fail(e); }
  };
  const onKey = (e: React.KeyboardEvent) => {
    if (!rows?.length || isEditable(e.target as Element)) return;
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
    e.preventDefault();
    const i = rows.findIndex((r) => r.id === sel);
    const n = Math.max(0, Math.min(rows.length - 1, i + (e.key === 'ArrowDown' ? 1 : -1)));
    setSel(rows[n].id);
    tableRef.current?.querySelector(`tr[data-id="${rows[n].id}"]`)?.scrollIntoView({ block: 'nearest' });
  };
  const logOff = ctx.config?.privacy.log_mode === 'off';
  const head = (
    <Head title={t('page.log')} sub={rows ? t('logSub', { n: fmtCount(rows.length, locale), m: fmtCount(total, locale) }) : t('loading')}>
      <div className="ou-search od-search">
        <Icon name="search" />
        <input ref={searchRef} className="ou-input" type="search" aria-label={t('searchLog')} placeholder={t('searchLog')} value={q} spellCheck={false} onChange={(e) => setQ(e.target.value)} onKeyDown={(e) => { if (e.key === 'Escape') setQ(''); }} />
      </div>
      <select className="ou-select" aria-label={t('filterOutcome')} value={outcome} onChange={(e) => setOutcome(e.target.value)}>
        <option value="">{t('allOutcomes')}</option>
        {OUTCOMES.map((o) => <option key={o} value={o}>{t(`outcome.${o}` as Key)}</option>)}
      </select>
      <label className="od-check od-live" title={t('live')}><input type="checkbox" className="ou-switch" aria-label={t('live')} checked={live} onChange={(e) => setLive(e.target.checked)} /><span>{t('live')}</span></label>
      <button className="ou-btn" onClick={() => void load()} title="F5"><Icon name="refresh" />{t('refresh')}</button>
      <button className="ou-btn" onClick={() => ctx.confirm({
        title: t('clearLogTitle'), body: t('clearLogBody'), action: t('clearLog'), danger: true,
        run: () => void api.clearLog(false).then((r) => { ctx.toast('ok', t('logCleared', { n: fmtCount(r.log_rows, locale) })); setSel(null); return load(); }, ctx.fail),
      })}><Icon name="trash" />{t('clearLog')}</button>
    </Head>
  );
  const body = (
    <div className="ou-panel-body od-tablewrap" ref={tableRef} tabIndex={0} onKeyDown={onKey} aria-label={t('page.log')}>
      {rows && rows.length === 0 ? (
        <div className="ou-empty"><Icon name="file" /><b>{q || outcome ? t('noMatch') : logOff ? t('logOff') : t('logEmpty')}</b>{logOff && <span>{t('logOffHint')}</span>}</div>
      ) : (
        <table className="ou-table od-log">
          <colgroup><col className="od-c-time" /><col className="od-c-client" /><col className="od-c-group" /><col /><col className="od-c-type" /><col className="od-c-outcome" /><col className="od-c-detail" /><col className="od-c-ms" /></colgroup>
          <thead><tr><th>{t('col.time')}</th><th>{t('col.client')}</th><th>{t('col.group')}</th><th>{t('col.domain')}</th><th>{t('col.type')}</th><th>{t('col.result')}</th><th>{t('col.detail')}</th><th className="ou-num">{t('col.duration')}</th></tr></thead>
          <tbody>
            {(rows ?? []).map((r) => (
              <tr key={r.id} data-id={r.id} aria-selected={r.id === sel} onClick={() => setSel(r.id)} onContextMenu={(e) => { e.preventDefault(); setSel(r.id); setMenu({ x: e.clientX, y: e.clientY, r }); }}>
                <td title={fmtDate(r.ts, locale)}>{fmtLogTime(r.ts, Date.now(), locale)}</td>
                <td className="ou-mono od-trunc">{r.client ?? '–'}</td>
                <td className="od-trunc">{r.group === 'default' ? t('defaultGroupShort') : r.group}</td>
                <td className="od-trunc ou-mono" title={r.qname}>{r.qname}</td>
                <td>{r.qtype}</td>
                <td><OutcomeBadge o={r.outcome} t={t} /></td>
                <td className="od-trunc" title={r.rule ?? r.upstream ?? ''}>{r.outcome === 'blocked' ? `${r.list === 'custom' ? t('ownRules') : r.list}: ${r.rule ?? ''}` : r.rule ?? r.upstream ?? (r.outcome === 'cached' ? t('fromCache') : '')}</td>
                <td className="ou-num">{fmtMs(r.elapsed_ms, locale)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </div>
  );
  const details = row ? (
    <div className="od-details-body">
      <div className="od-dhead"><b className="ou-mono" title={row.qname}>{row.qname}</b><OutcomeBadge o={row.outcome} t={t} /></div>
      <div className="od-actions">
        <button className="ou-btn" data-testid="log-block" onClick={() => void rule('block', row.qname)}><Icon name="stop" />{t('blockDomain')}</button>
        <button className="ou-btn" data-testid="log-allow" onClick={() => void rule('allow', row.qname)}><Icon name="check" />{t('allowDomain')}</button>
        <button className="ou-btn" onClick={() => ctx.testDomain(row.qname)}><Icon name="search" />{t('testDomain')}</button>
      </div>
      <div className="ou-props od-props">
        <span className="ou-key">{t('col.time')}</span><span className="ou-val">{fmtDate(row.ts, locale)}</span>
        <span className="ou-key">{t('col.client')}</span><span className="ou-val ou-mono">{row.client ?? t('notLogged')}</span>
        <span className="ou-key">{t('col.group')}</span><span className="ou-val">{row.group === 'default' ? t('defaultGroup') : row.group}</span>
        <span className="ou-key">{t('col.type')}</span><span className="ou-val">{row.qtype} · {row.proto.toUpperCase()}</span>
        <span className="ou-key">{t('field.rcode')}</span><span className="ou-val ou-mono">{row.rcode}</span>
        {row.upstream && <><span className="ou-key">{t('field.upstream')}</span><span className="ou-val">{row.upstream}</span></>}
        {row.list && <><span className="ou-key">{t('field.list')}</span><span className="ou-val">{row.list === 'custom' ? t('ownRules') : row.list}{row.category ? ` · ${t(`cat.${row.category}` as Key)}` : ''}</span></>}
        {row.rule && <><span className="ou-key">{t('field.rule')}</span><span className="ou-val ou-mono">{row.rule}</span></>}
        <span className="ou-key">{t('col.duration')}</span><span className="ou-val">{fmtMs(row.elapsed_ms, locale)}</span>
      </div>
      <h4>{t('currentPolicy')}</h4>
      {ex ? <p className="od-side-note" data-testid="log-explain">{explainText(ex, ctx)}</p> : <p className="od-side-note">–</p>}
    </div>
  ) : <p className="od-side-note od-pad">{t('selectLog')}</p>;
  return (
    <>
      <Layout ctx={ctx} head={head} body={body} details={details} note={<p className="od-note">{t('logNote', { m: t(`logmode.${ctx.config?.privacy.log_mode ?? 'anonymised'}` as Key), d: ctx.config?.privacy.log_retention_days ?? 7 })}</p>} />
      {menu && (
        <div className="ou-menu od-menu" role="menu" style={{ left: Math.min(menu.x, window.innerWidth - 230), top: Math.min(menu.y, window.innerHeight - 140) }} onClick={(e) => e.stopPropagation()}>
          <button role="menuitem" onClick={() => { setMenu(null); void rule('block', menu.r.qname); }}>{t('blockDomain')}</button>
          <button role="menuitem" onClick={() => { setMenu(null); void rule('allow', menu.r.qname); }}>{t('allowDomain')}</button>
          <button role="menuitem" onClick={() => { setMenu(null); ctx.testDomain(menu.r.qname); }}>{t('testDomain')}</button>
          <hr />
          <button role="menuitem" onClick={() => { setMenu(null); void navigator.clipboard.writeText(menu.r.qname).then(() => ctx.toast('ok', t('copied'), menu.r.qname)); }}>{t('copyDomain')}</button>
        </div>
      )}
    </>
  );
}

export function explainText(e: Explain, ctx: Ctx) {
  const { t } = ctx;
  const g = e.group === 'default' ? t('defaultGroup') : e.group;
  if (!e.allowed_client) return t('explain.refused', { c: e.client });
  if (e.local.length) return t('explain.local', { g, v: e.local.map((r) => `${r.type} ${r.value}`).join(', ') });
  const d = e.decision;
  if (d.decision === 'blocked') return t('explain.blocked', { g, l: d.by === 'custom' ? t('ownRules') : d.by, r: d.rule });
  if (d.decision === 'allowed') return t('explain.allowed', { g, l: d.by === 'custom' ? t('ownRules') : d.by, r: d.rule });
  if (!e.blocking) return t('explain.noFilter', { g });
  return t('explain.none', { g });
}

function CountTable({ title, rows, total, ctx, mono, label, testid }: { title: string; rows: Count[]; total: number; ctx: Ctx; mono?: boolean; label?: (k: string) => string; testid: string }) {
  const max = Math.max(1, ...rows.map((r) => r.n));
  return (
    <section className="od-sec" data-testid={testid}>
      <h4>{title}</h4>
      {rows.length ? (
        <table className="ou-table ou-dense od-counts">
          <tbody>{rows.map((r) => (
            <tr key={r.key}>
              <td className={`od-trunc${mono ? ' ou-mono' : ''}`} title={r.key}>{label ? label(r.key) : r.key}</td>
              <td className="od-barcell"><span className="od-minibar" style={{ width: `${(100 * r.n) / max}%` }} /></td>
              <td className="ou-num">{fmtCount(r.n, ctx.locale)}</td>
              <td className="ou-num od-muted">{fmtPct(r.n, total, ctx.locale)}</td>
            </tr>
          ))}</tbody>
        </table>
      ) : <p className="od-side-note">{ctx.t('noData')}</p>}
    </section>
  );
}

export function Statistics({ ctx }: { ctx: Ctx }) {
  const { t, locale } = ctx;
  const [hours, setHours] = useState(24);
  const [s, setS] = useState<Stats | null>(null);
  const load = useCallback(() => { api.stats(hours).then(setS, ctx.fail); }, [hours]);
  useEffect(load, [load]);
  useInterval(load, 15000);
  const total = s?.hours.reduce((a, h) => a + h.total, 0) ?? 0;
  const blocked = s?.hours.reduce((a, h) => a + h.blocked, 0) ?? 0;
  const cached = s?.hours.reduce((a, h) => a + h.cached, 0) ?? 0;
  const statsOff = ctx.config && !ctx.config.privacy.stats;
  const head = (
    <Head title={t('page.stats')} sub={s ? t('statsSub', { n: fmtCount(total, locale), b: fmtPct(blocked, total, locale), c: fmtPct(cached, total, locale) }) : t('loading')}>
      <select className="ou-select" aria-label={t('range')} value={hours} onChange={(e) => setHours(Number(e.target.value))}>
        <option value={24}>{t('range.24h')}</option>
        <option value={168}>{t('range.7d')}</option>
        <option value={720}>{t('range.30d')}</option>
      </select>
      <button className="ou-btn" onClick={load}><Icon name="refresh" />{t('refresh')}</button>
    </Head>
  );
  const body = (
    <div className="ou-panel-body od-scroll" tabIndex={0} aria-label={t('page.stats')}>
      {statsOff && <p className="ou-inline-msg ou-warn od-pad">{t('statsOff')}</p>}
      {s && (
        <div className="od-stats">
          <section className="od-sec od-span3">
            <h4>{t('queriesPerHour')}</h4>
            <HourChart hours={s.hours} t={t} locale={locale} height={200} />
          </section>
          <CountTable testid="top-domains" title={t('topDomains')} rows={s.domains} total={total} ctx={ctx} mono />
          <CountTable testid="top-blocked" title={t('topBlocked')} rows={s.blocked} total={blocked} ctx={ctx} mono />
          <CountTable testid="by-outcome" title={t('byOutcome')} rows={s.outcomes} total={total} ctx={ctx} label={(k) => t(`outcome.${k}` as Key)} />
          <CountTable testid="by-group" title={t('byGroup')} rows={s.groups} total={total} ctx={ctx} label={(k) => (k === 'default' ? t('defaultGroup') : k === '-' ? t('notAllowedClients') : k)} />
          <CountTable testid="by-category" title={t('byCategory')} rows={s.categories} total={blocked} ctx={ctx} label={(k) => (k === 'custom' ? t('ownRules') : t(`cat.${k}` as Key))} />
          <CountTable testid="by-client" title={t('byClient')} rows={s.clients} total={total} ctx={ctx} mono />
          <CountTable testid="by-upstream" title={t('byUpstream')} rows={s.upstreams} total={total - cached} ctx={ctx} />
        </div>
      )}
    </div>
  );
  return <Layout ctx={ctx} head={head} body={body} note={<p className="od-note">{t('statsNote')}</p>} />;
}

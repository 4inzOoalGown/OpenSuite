import { useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import {
  CATEGORIES, EXPOSURES, OPS, SEVERITIES, STATUSES,
  type AcceptItem, type AcceptView, type AdvisoryInfo, type Baseline, type BaselineMeta, type CatalogEntry, type Category, type Comparison, type DepFinding, type DepReport, type Finding, type Op, type Rule,
  type Run, type RunMeta, type Severity, type Status, type Summary,
} from './api';
import type { Key, Lang, Tr } from './i18n';
import {
  categoryCounts, expectedText, fmtIsoDay, isAccepted, filterFindings, filterSoftware, fmtCount, fmtDate, fmtMs, fmtScore, formatExpected, nextSort, parseExpected, sortDeps, sortFindings, txt, valueText,
  type FindingFilter, type Locale, type Sort, type SortKey, type SwSortKey,
} from './model';
import { AcceptedSection, SinceLine, TodoSection, type Recheck, type TodoActions } from './todo';
import { Icon } from './ui';

export interface Ctx { t: Tr; lang: Lang; locale: Locale }

export function Sev({ s, t }: { s: Severity; t: Tr }) {
  return <span className={`ou-badge oa-sev oa-sev-${s}`}>{t(`sev.${s}` as Key)}</span>;
}

export function StatusBadge({ s, t }: { s: Status; t: Tr }) {
  return <span className={`oa-status oa-st-${s}`}><span className="oa-st-mark" aria-hidden="true" /><span className="oa-trunc">{t(`status.${s}` as Key)}</span></span>;
}

function Th<K extends string>({ k, sort, setSort, children, num, className }: { k: K; sort: { key: K; dir: 1 | -1 }; setSort: (s: { key: K; dir: 1 | -1 }) => void; children: ReactNode; num?: boolean; className?: string }) {
  const asc = k === 'priority' ? sort.dir === -1 : sort.dir === 1;
  return <th className={[num ? 'ou-num' : '', className ?? ''].join(' ').trim() || undefined} aria-sort={sort.key === k ? (asc ? 'ascending' : 'descending') : 'none'} onClick={() => setSort(nextSort(sort, k))}>{children}</th>;
}

export function useRowKeys<T>(rows: T[], key: (r: T) => string, sel: string | null, setSel: (k: string) => void, onEnter?: (r: T) => void) {
  const ref = useRef<HTMLDivElement>(null);
  const onKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === 'Enter' && onEnter) { const r = rows.find((x) => key(x) === sel); if (r) { e.preventDefault(); onEnter(r); } return; }
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp' && e.key !== 'Home' && e.key !== 'End') return;
    e.preventDefault();
    const i = rows.findIndex((x) => key(x) === sel);
    const n = e.key === 'Home' ? 0 : e.key === 'End' ? rows.length - 1 : Math.max(0, Math.min(rows.length - 1, i + (e.key === 'ArrowDown' ? 1 : -1)));
    if (rows[n]) {
      setSel(key(rows[n]));
      ref.current?.querySelector(`tr[data-key="${CSS.escape(key(rows[n]))}"]`)?.scrollIntoView({ block: 'nearest' });
    }
  };
  return { ref, onKeyDown };
}

function Head({ title, sub, children }: { title: string; sub?: ReactNode; children?: ReactNode }) {
  return (
    <div className="oa-head">
      <div className="oa-head-text"><b>{title}</b>{sub != null && <span>{sub}</span>}</div>
      {children}
    </div>
  );
}

function Empty({ icon, title, text, children }: { icon: string; title: string; text?: string; children?: ReactNode }) {
  return <div className="ou-empty"><Icon name={icon} /><b>{title}</b>{text && <span>{text}</span>}{children}</div>;
}

export function reasonText(f: { reason_code?: string | null; reason?: string | null }, t: Tr) {
  const k = `reason.${f.reason_code}` as Key;
  return f.reason_code && t(k) !== k ? t(k) : f.reason ?? '';
}

export function SummaryLine({ s, c }: { s: Summary; c: Ctx }) {
  const { t, locale } = c;
  return <>{t('summaryLine', { f: fmtCount(s.fail, locale), p: fmtCount(s.pass, locale), u: fmtCount(s.unknown, locale), a: fmtCount(s.needs_admin, locale) })}</>;
}

export function Overview({ c, run, acc, since, builtin, canOpen, rechecks, act, open, openStatus, runAudit, busy }: {
  c: Ctx; acc: { id: string; view: AcceptView | null } | null; since: Comparison | null; builtin: Rule[]; canOpen: boolean; rechecks: Record<string, Recheck>; act: TodoActions; run: Run | null; open: (rule: string) => void; openStatus: (s: Status | 'open', cat?: Category) => void; runAudit: () => void; busy: boolean;
}) {
  const { t, lang, locale } = c;
  if (!run) {
    return (
      <div className="ou-panel-body" data-testid="overview">
        <Empty icon="shield" title={t('noRunYet')} text={t('noRunHint')}>
          <button className="ou-btn ou-primary" disabled={busy} onClick={runAudit}><Icon name="play" />{t('runAudit')}</button>
        </Empty>
      </div>
    );
  }
  const s = run.summary;
  const fails = run.findings.filter((f) => f.status === 'fail');
  const view = acc?.id === run.id ? acc.view : null;
  const top = fails.filter((f) => !isAccepted(f, view)).slice(0, 8);
  const notChecked = run.findings.filter((f) => f.status === 'unknown' || f.status === 'needs_admin');
  const cats = categoryCounts(run.findings);
  const deps = run.dependencies;
  return (
    <div className="ou-panel-body oa-overview" data-testid="overview">
      <SinceLine c={c} run={run} cmp={since} />
      {acc?.id === run.id && <TodoSection c={c} run={run} acc={view} builtin={builtin} canOpen={canOpen} rechecks={rechecks} act={act} />}
      <section className="oa-ov-top">
        <div className="oa-score" aria-label={t('score')}>
          <span className="oa-score-n" data-testid="score">{s.score ?? '–'}</span>
          <span className="oa-score-of">/ 100</span>
          <div className="oa-score-bar" aria-hidden="true"><span style={{ width: `${s.score ?? 0}%` }} /></div>
          {!!view?.active && <span className="oa-score-alt" data-testid="score-without">{t('scoreWithout', { s: view.score_without ?? '–' })}</span>}
          <span className="oa-muted">{t('scoreHelp')}</span>
        </div>
        <div className="ou-props oa-props oa-ov-host">
          <span className="ou-key">{t('field.host')}</span><span className="ou-val">{run.host.name}{run.host.fixture && <span className="ou-badge ou-warn oa-inline">{t('fixtureBadge')}</span>}</span>
          <span className="ou-key">{t('field.os')}</span><span className="ou-val">{run.host.os_name}</span>
          <span className="ou-key">{t('field.started')}</span><span className="ou-val">{fmtDate(run.started, locale)} · {fmtMs(run.duration_ms, locale)}</span>
          <span className="ou-key">{t('field.baseline')}</span><span className="ou-val">{run.baseline.name}</span>
          <span className="ou-key">{t('field.rights')}</span><span className="ou-val">{run.host.admin == null ? t('rightsUnknown') : run.host.admin ? t('rightsAdmin') : t('rightsUser')}</span>
          <span className="ou-key">{t('field.coverage')}</span><span className="ou-val">{s.coverage != null ? `${s.coverage} %` : '–'} <span className="oa-muted">{t('coverageHelp')}</span></span>
        </div>
      </section>
      <div className="oa-ov-grid">
        <section>
          <h4>{t('ovStatus')}</h4>
          <table className="ou-table ou-dense oa-mini" data-testid="status-counts">
            <tbody>
              {STATUSES.map((st) => (
                <tr key={st} className="oa-click" onClick={() => openStatus(st)}><td><StatusBadge s={st} t={t} /></td><td className="ou-num">{fmtCount(s[st], locale)}</td></tr>
              ))}
            </tbody>
          </table>
        </section>
        <section>
          <h4>{t('ovSeverity')}</h4>
          <table className="ou-table ou-dense oa-mini" data-testid="severity-counts">
            <tbody>
              {SEVERITIES.filter((x) => x !== 'info').map((sv) => (
                <tr key={sv}><td><Sev s={sv} t={t} /></td><td className="ou-num">{fmtCount(s.fail_by_severity[sv] ?? 0, locale)}</td></tr>
              ))}
              <tr><td>{t('depMatches')}</td><td className="ou-num">{fmtCount(deps.findings.length, locale)}</td></tr>
            </tbody>
          </table>
        </section>
        <section>
          <h4>{t('ovBands')}</h4>
          <table className="ou-table ou-dense oa-mini">
            <tbody>
              {(['urgent', 'high', 'medium', 'low'] as const).map((b) => (
                <tr key={b}><td><span className={`oa-band oa-band-${b}`}>{t(`band.${b}` as Key)}</span></td><td className="oa-muted">{t(`bandRange.${b}` as Key)}</td><td className="ou-num">{fmtCount(s.by_band[b] ?? 0, locale)}</td></tr>
              ))}
            </tbody>
          </table>
        </section>
        <section>
          <h4>{t('ovCategories')}</h4>
          <table className="ou-table ou-dense oa-mini oa-cats">
            <thead><tr><th>{t('col.category')}</th><th className="ou-num" title={t('status.fail')}>{t('status.fail')}</th><th className="ou-num" title={t('status.pass')}>{t('status.pass')}</th><th className="ou-num" title={t('notChecked')}>{t('col.open')}</th></tr></thead>
            <tbody>
              {CATEGORIES.filter((k) => cats.has(k)).map((k) => {
                const n = cats.get(k)!;
                return <tr key={k} className="oa-click" onClick={() => openStatus('open', k)}><td>{t(`cat.${k}` as Key)}</td><td className={`ou-num${n.fail ? ' oa-bad' : ''}`}>{n.fail}</td><td className="ou-num">{n.pass}</td><td className="ou-num">{n.open || ''}</td></tr>;
              })}
            </tbody>
          </table>
        </section>
      </div>
      <section>
        <h4>{t('topPriorities')}</h4>
        {top.length ? (
          <table className="ou-table oa-top" data-testid="top-findings">
            <colgroup><col className="oa-c-prio" /><col className="oa-c-sev" /><col className="oa-c-rule" /><col /><col className="oa-c-basis" /></colgroup>
            <thead><tr><th className="ou-num">{t('col.priority')}</th><th>{t('col.severity')}</th><th>{t('col.rule')}</th><th>{t('col.check')}</th><th>{t('col.exposure')}</th></tr></thead>
            <tbody>
              {top.map((f) => (
                <tr key={f.rule} data-key={f.rule} className="oa-click" onClick={() => open(f.rule)}>
                  <td className="ou-num"><span className={`oa-band oa-band-${f.risk?.band}`}>{f.risk ? fmtScore(f.risk.score, locale) : ''}</span></td>
                  <td><Sev s={f.severity} t={t} /></td>
                  <td className="ou-mono">{f.rule}</td>
                  <td className="oa-trunc" title={txt(f.title, lang)}>{txt(f.title, lang)}</td>
                  <td className="oa-trunc">{f.risk ? t(`basis.${f.risk.basis}` as Key) : ''}</td>
                </tr>
              ))}
            </tbody>
          </table>
        ) : <p className="oa-side-note">{t('noFails')}</p>}
        {fails.length > top.length && <button className="ou-btn oa-more" onClick={() => openStatus('fail')}>{t('showAllFails', { n: fails.length })}</button>}
      </section>
      <AcceptedSection c={c} acc={view} act={act} />
      <section>
        <h4>{t('notCheckedTitle', { n: notChecked.length })}</h4>
        {notChecked.length ? (
          <table className="ou-table ou-dense oa-nc" data-testid="not-checked">
            <colgroup><col className="oa-c-rule" /><col className="oa-c-status" /><col /><col /></colgroup>
            <tbody>
              {notChecked.map((f) => (
                <tr key={f.rule} className="oa-click" onClick={() => open(f.rule)}><td className="ou-mono">{f.rule}</td><td><StatusBadge s={f.status} t={t} /></td><td className="oa-trunc">{txt(f.title, lang)}</td><td className="oa-trunc oa-muted" title={f.reason ?? ''}>{reasonText(f, t)}</td></tr>
              ))}
            </tbody>
          </table>
        ) : <p className="oa-side-note">{t('allChecked')}</p>}
      </section>
      <section>
        <h4>{t('timings')}</h4>
        <p className="oa-timings">{run.timings.map((x) => <span key={x.group}>{t(`group.${x.group}` as Key)} <b>{fmtMs(x.ms, locale)}</b></span>)}</p>
      </section>
      <p className="oa-disclaimer">{t('disclaimer')}</p>
    </div>
  );
}

export function FindingDetail({ c, f, item, onAccept, onRevoke, copy, toBaseline }: { c: Ctx; f: Finding; item: AcceptItem | null; onAccept: (f: Finding) => void; onRevoke: (i: AcceptItem) => void; copy: (s: string) => void; toBaseline?: (rule: string) => void }) {
  const { t, lang, locale } = c;
  const r = f.risk;
  const exp = expectedText(f.op, f.expected, locale);
  return (
    <div className="oa-details-body" data-testid="finding-detail">
      <div className="oa-dhead"><b title={txt(f.title, lang)}>{txt(f.title, lang)}</b></div>
      <div className="oa-dbadges"><StatusBadge s={f.status} t={t} /><Sev s={f.severity} t={t} /><span className="ou-mono oa-muted">{f.rule}</span></div>
      {(f.status === 'unknown' || f.status === 'needs_admin' || f.status === 'not_applicable') && (
        <div className={`ou-inline-msg ${f.status === 'needs_admin' ? 'ou-warn' : 'ou-info'}`} data-testid="reason">
          <b>{f.status === 'needs_admin' ? t('status.needs_admin') : f.status === 'unknown' ? t('unknownWhy') : t('status.not_applicable')}</b>: {reasonText(f, t)}
        </div>
      )}
      {item && <div className="ou-inline-msg ou-info" data-testid="accepted-note"><span><b>{t('acceptedUntil', { d: fmtIsoDay(item.until, locale) })}</b> {item.reason}</span></div>}
      <div className="ou-props oa-props">
        {r && <><span className="ou-key">{t('col.priority')}</span><span className="ou-val" data-testid="priority"><span className={`oa-band oa-band-${r.band}`}>{fmtScore(r.score, locale)} {t(`band.${r.band}` as Key)}</span><span className="oa-muted oa-calc">{t('prioCalc', { w: r.weight, s: t(`sev.${f.severity}` as Key), x: fmtScore(r.factor, locale), b: t(`basis.${r.basis}` as Key) })}{r.detail ? ` (${r.detail})` : ''}</span></span></>}
        <span className="ou-key">{t('field.valueRead')}</span><span className="ou-val ou-mono" data-testid="value">{valueText(f.value, f.op, locale)}</span>
        {f.op !== 'info' && <><span className="ou-key">{t('field.expected')}</span><span className="ou-val"><span className="oa-op">{t(`op.${f.op}` as Key)}</span> <span className="ou-mono">{exp}</span></span></>}
        {f.unexpected.length > 0 && <><span className="ou-key">{f.status === 'pass' ? t('field.listed') : t('field.unexpected')}</span><span className="ou-val ou-mono oa-bad">{f.unexpected.join(', ')}</span></>}
        <span className="ou-key">{t('field.source')}</span><span className="ou-val ou-mono" data-testid="source">{f.source}</span>
        <span className="ou-key">{t('col.category')}</span><span className="ou-val">{t(`cat.${f.category}` as Key)} · {t(`exp.${f.exposure}` as Key)}</span>
        <span className="ou-key">{t('col.check')}</span><span className="ou-val ou-mono">{f.check}</span>
        {f.note && <><span className="ou-key">{t('field.note')}</span><span className="ou-val">{f.note}</span></>}
        {f.reason && <><span className="ou-key">{t('field.message')}</span><span className="ou-val oa-muted">{f.reason}</span></>}
      </div>
      <h4>{t('why')}</h4>
      <p className="oa-text">{txt(f.rationale, lang)}</p>
      {f.op !== 'info' && txt(f.remediation.text, lang) && (
        <>
          <h4>{t('recommendation')}</h4>
          <div className="oa-reco" data-testid="remediation">
            <p>{txt(f.remediation.text, lang)}</p>
            {f.remediation.command && (
              <div className="oa-cmd"><code className="ou-mono">{f.remediation.command}</code><button className="ou-icon-btn" aria-label={t('copyCommand')} title={t('copyCommand')} onClick={() => copy(f.remediation.command!)}><Icon name="copy" /></button></div>
            )}
            {f.remediation.path && <p><span className="oa-muted">{t('settingPath')}</span> <span className="ou-mono">{f.remediation.path}</span></p>}
            {txt(f.remediation.risk, lang) && <p className="oa-risk"><b>{t('changeRisk')}</b> {txt(f.remediation.risk, lang)}</p>}
            <p className="oa-muted oa-small">{t('notExecuted')}</p>
          </div>
        </>
      )}
      {f.references.length > 0 && (<><h4>{t('references')}</h4><ul className="oa-refs">{f.references.map((x) => <li key={x}>{x}</li>)}</ul></>)}
      <h4>{t('rawValue')}</h4>
      <pre className="oa-raw" data-testid="raw">{f.raw || t('rawEmpty')}</pre>
      {toBaseline && <div className="oa-actions">{item ? <button className="ou-btn" onClick={() => onRevoke(item)}>{t('revoke')}</button> : f.status === 'fail' && <button className="ou-btn" onClick={() => onAccept(f)} data-testid="detail-accept">{t('acceptDots')}</button>}<button className="ou-btn" onClick={() => toBaseline(f.rule)}><Icon name="pencil" />{t('editRule')}</button></div>}
    </div>
  );
}

export function FindingsTable({ c, acc, list, sel, setSel, sort, setSort, onMenu, keys }: {
  c: Ctx; acc: AcceptView | null; list: Finding[]; sel: string | null; setSel: (r: string) => void; sort: Sort; setSort: (s: Sort) => void;
  onMenu: (e: React.MouseEvent, f: Finding) => void; keys: ReturnType<typeof useRowKeys<Finding>>;
}) {
  const { t, lang, locale } = c;
  return (
    <div className="ou-panel-body oa-tablewrap" ref={keys.ref} tabIndex={0} onKeyDown={keys.onKeyDown} aria-label={t('view.findings')}>
      <table className="ou-table oa-findings" data-testid="findings-table">
        <colgroup><col className="oa-c-prio" /><col className="oa-c-sev" /><col className="oa-c-status" /><col className="oa-c-rule" /><col /><col className="oa-c-value" /></colgroup>
        <thead><tr>
          <Th k={'priority' as SortKey} sort={sort} setSort={setSort} num>{t('col.priority')}</Th>
          <Th k={'severity' as SortKey} sort={sort} setSort={setSort}>{t('col.severity')}</Th>
          <Th k={'status' as SortKey} sort={sort} setSort={setSort}>{t('col.status')}</Th>
          <Th k={'rule' as SortKey} sort={sort} setSort={setSort}>{t('col.rule')}</Th>
          <Th k={'title' as SortKey} sort={sort} setSort={setSort}>{t('col.check')}</Th>
          <th>{t('col.value')}</th>
        </tr></thead>
        <tbody>
          {list.map((f) => {
            const v = f.status === 'unknown' || f.status === 'needs_admin' || f.status === 'not_applicable' ? reasonText(f, t) : valueText(f.value, f.op, locale);
            return (
              <tr key={f.rule} data-key={f.rule} aria-selected={f.rule === sel} onClick={() => setSel(f.rule)} onContextMenu={(e) => { e.preventDefault(); setSel(f.rule); onMenu(e, f); }}>
                <td className="ou-num">{f.risk ? <span className={`oa-band oa-band-${f.risk.band}`}>{fmtScore(f.risk.score, locale)}</span> : ''}</td>
                <td><Sev s={f.severity} t={t} /></td>
                <td><StatusBadge s={f.status} t={t} /></td>
                <td className="ou-mono">{f.rule}</td>
                <td className="oa-trunc" title={txt(f.title, lang)}>{isAccepted(f, acc) && <span className="ou-badge oa-accbadge">{t('accState.active')}</span>}{txt(f.title, lang)}</td>
                <td className={`oa-trunc ou-mono${f.status === 'fail' ? '' : ' oa-muted'}`} title={v}>{v}</td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
}

export function FindingsHead({ c, filter, setFilter, shown, total }: { c: Ctx; filter: FindingFilter; setFilter: (f: FindingFilter) => void; shown: number; total: number }) {
  const { t, locale } = c;
  return (
    <Head title={t('view.findings')} sub={t('shownOf', { n: fmtCount(shown, locale), m: fmtCount(total, locale) })}>
      <select className="ou-select" aria-label={t('filterStatus')} value={filter.status} onChange={(e) => setFilter({ ...filter, status: e.target.value as FindingFilter['status'] })} data-testid="filter-status">
        <option value="">{t('allStatuses')}</option>
        <option value="open">{t('openOnly')}</option>
        {STATUSES.map((s) => <option key={s} value={s}>{t(`status.${s}` as Key)}</option>)}
      </select>
      <select className="ou-select" aria-label={t('filterSeverity')} value={filter.severity} onChange={(e) => setFilter({ ...filter, severity: e.target.value as Severity | '' })} data-testid="filter-severity">
        <option value="">{t('allSeverities')}</option>
        {SEVERITIES.map((s) => <option key={s} value={s}>{t(`sev.${s}` as Key)}</option>)}
      </select>
      <select className="ou-select" aria-label={t('filterCategory')} value={filter.category} onChange={(e) => setFilter({ ...filter, category: e.target.value as Category | '' })}>
        <option value="">{t('allCategories')}</option>
        {CATEGORIES.map((s) => <option key={s} value={s}>{t(`cat.${s}` as Key)}</option>)}
      </select>
    </Head>
  );
}

export function useFindings(run: Run | null, filter: FindingFilter, sort: Sort, lang: string) {
  return useMemo(() => sortFindings(filterFindings(run?.findings ?? [], filter), sort, lang), [run, filter, sort, lang]);
}

export function SoftwareView({ c, run, q }: { c: Ctx; run: Run | null; q: string }) {
  const { t, locale } = c;
  const [sort, setSort] = useState<{ key: SwSortKey; dir: 1 | -1 }>({ key: 'name', dir: 1 });
  const [sel, setSel] = useState<string | null>(null);
  const list = useMemo(() => filterSoftware(run?.software ?? [], q, sort), [run, q, sort]);
  const key = (s: { name: string; version: string; arch: string }) => `${s.name}|${s.version}|${s.arch}`;
  const keys = useRowKeys(list, key, sel, setSel);
  const obs = run?.observations.find((o) => o.id.endsWith('software.packages'));
  return (
    <>
      <Head title={t('view.software')} sub={run ? t('swSub', { n: fmtCount(list.length, locale), m: fmtCount(run.software.length, locale), s: obs?.source ?? '' }) : ''} />
      {!run ? <div className="ou-panel-body"><Empty icon="box" title={t('noRunYet')} /></div> : !run.software.length ? (
        <div className="ou-panel-body"><Empty icon="box" title={t('swEmpty')} text={obs ? reasonText(obs, t) : undefined} /></div>
      ) : (
        <div className="ou-panel-body oa-tablewrap" ref={keys.ref} tabIndex={0} onKeyDown={keys.onKeyDown} aria-label={t('view.software')}>
          <table className="ou-table oa-sw" data-testid="software-table">
            <colgroup><col /><col className="oa-c-ver" /><col className="oa-c-pub" /><col className="oa-c-arch" /><col className="oa-c-src" /></colgroup>
            <thead><tr>
              <Th k="name" sort={sort} setSort={setSort}>{t('col.name')}</Th>
              <Th k="version" sort={sort} setSort={setSort}>{t('col.version')}</Th>
              <Th k="publisher" sort={sort} setSort={setSort}>{t('col.publisher')}</Th>
              <th>{t('col.arch')}</th>
              <Th k="source" sort={sort} setSort={setSort}>{t('col.source')}</Th>
            </tr></thead>
            <tbody>
              {list.map((s) => (
                <tr key={key(s)} data-key={key(s)} aria-selected={sel === key(s)} onClick={() => setSel(key(s))}>
                  <td className="oa-trunc" title={s.name}>{s.name}</td><td className="oa-trunc ou-mono" title={s.version}>{s.version}</td><td className="oa-trunc" title={s.publisher}>{s.publisher}</td><td>{s.arch}</td><td className="oa-muted">{s.source}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </>
  );
}

export function DepsTable({ c, deps, sel, setSel, q }: { c: Ctx; deps: DepReport | null; sel: string | null; setSel: (k: string) => void; q: string }) {
  const { t, locale } = c;
  const list = useMemo(() => {
    const w = q.trim().toLowerCase().split(/\s+/).filter(Boolean);
    const all = sortDeps(deps?.findings ?? []);
    return w.length ? all.filter((d) => { const h = `${d.package} ${d.version} ${d.advisory} ${d.aliases.join(' ')} ${d.summary} ${d.ecosystem}`.toLowerCase(); return w.every((x) => h.includes(x)); }) : all;
  }, [deps, q]);
  const keys = useRowKeys(list, depKey, sel, setSel);
  if (!list.length) return null;
  return (
    <div className="oa-tablewrap oa-deps-table" ref={keys.ref} tabIndex={0} onKeyDown={keys.onKeyDown} aria-label={t('view.dependencies')}>
      <table className="ou-table oa-deps" data-testid="deps-table">
        <colgroup><col className="oa-c-prio" /><col className="oa-c-sev" /><col /><col className="oa-c-ver" /><col className="oa-c-adv" /><col className="oa-c-fix" /><col className="oa-c-eco" /></colgroup>
        <thead><tr><th className="ou-num">{t('col.priority')}</th><th>{t('col.severity')}</th><th>{t('col.package')}</th><th>{t('col.version')}</th><th>{t('col.advisory')}</th><th>{t('col.fixed')}</th><th>{t('col.ecosystem')}</th></tr></thead>
        <tbody>
          {list.map((d) => (
            <tr key={depKey(d)} data-key={depKey(d)} aria-selected={sel === depKey(d)} onClick={() => setSel(depKey(d))}>
              <td className="ou-num"><span className={`oa-band oa-band-${d.risk.band}`}>{fmtScore(d.risk.score, locale)}</span></td>
              <td><Sev s={d.severity} t={t} /></td>
              <td className="oa-trunc" title={d.package}>{d.package}</td>
              <td className="ou-mono">{d.version}</td>
              <td className="ou-mono oa-trunc" title={d.advisory}>{d.advisory}</td>
              <td className="ou-mono oa-trunc">{d.fixed.join(', ') || '–'}</td>
              <td>{d.ecosystem}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

export const depKey = (d: DepFinding) => `${d.lockfile}|${d.package}|${d.version}|${d.advisory}`;

export function DepsOverview({ c, deps, info, projects, fromRun, actions }: { c: Ctx; deps: DepReport | null; info: AdvisoryInfo | null; projects: string[]; fromRun: string | null; actions: ReactNode }) {
  const { t, locale } = c;
  const n = deps?.findings.length ?? 0;
  return (
    <>
      <Head title={t('view.dependencies')} sub={deps ? t('depsSub', { n: fmtCount(n, locale), p: fmtCount(deps.packages, locale), l: fmtCount(deps.projects.reduce((a, p) => a + p.lockfiles.length, 0), locale) }) : t('depsNotScanned')} />
      <div className="oa-deps-bar" role="toolbar" aria-label={t('actions')}>{actions}</div>
      <div className="oa-deps-info">
        <span>{info ? t('dbInfo', { n: fmtCount(info.advisories, locale), d: fmtDate(info.imported_at, locale) }) : <span className="oa-warn">{t('dbNone')}</span>}</span>
        {info && <span className="oa-muted ou-mono oa-trunc" title={info.source}>{info.source}</span>}
        {info && info.problem_count > 0 && <span className="oa-warn">{t('dbProblems', { n: info.problem_count })}</span>}
        <span className="ou-grow" />
        <span className="oa-muted">{fromRun ? t('depsFromRun', { d: fromRun }) : deps ? t('depsFromScan') : ''}</span>
      </div>
      {!projects.length && <div className="oa-deps-empty"><Empty icon="folder" title={t('noProjects')} text={t('noProjectsHint')} /></div>}
      {projects.length > 0 && deps && n === 0 && <div className="oa-deps-empty"><Empty icon="check" title={info ? t('noDepMatches') : t('dbNone')} text={info ? t('noDepMatchesHint') : t('dbNoneHint')} /></div>}
    </>
  );
}

export function DepDetail({ c, d }: { c: Ctx; d: DepFinding }) {
  const { t, locale } = c;
  return (
    <div className="oa-details-body" data-testid="dep-detail">
      <div className="oa-dhead"><b>{d.package} {d.version}</b></div>
      <div className="oa-dbadges"><Sev s={d.severity} t={t} /><span className="ou-mono">{d.advisory}</span></div>
      <p className="oa-text">{d.summary}</p>
      <div className="ou-props oa-props">
        <span className="ou-key">{t('col.priority')}</span><span className="ou-val"><span className={`oa-band oa-band-${d.risk.band}`}>{fmtScore(d.risk.score, locale)} {t(`band.${d.risk.band}` as Key)}</span><span className="oa-muted oa-calc">{t('prioCalc', { w: d.risk.weight, s: t(`sev.${d.severity}` as Key), x: fmtScore(d.risk.factor, locale), b: t('basis.dependency') })}</span></span>
        <span className="ou-key">{t('field.sevSource')}</span><span className="ou-val">{t(`sevsrc.${d.severity_source}` as Key)}{d.score != null ? ` · CVSS ${fmtScore(d.score, locale)}` : ''}</span>
        {d.vector && <><span className="ou-key">CVSS</span><span className="ou-val ou-mono">{d.vector}</span></>}
        {d.aliases.length > 0 && <><span className="ou-key">{t('field.aliases')}</span><span className="ou-val ou-mono">{d.aliases.join(', ')}</span></>}
        <span className="ou-key">{t('col.fixed')}</span><span className="ou-val ou-mono">{d.fixed.join(', ') || t('noFix')}</span>
        {d.informational && <><span className="ou-key">{t('field.informational')}</span><span className="ou-val">{d.informational}</span></>}
        <span className="ou-key">{t('field.lockfile')}</span><span className="ou-val ou-mono">{d.lockfile}</span>
        <span className="ou-key">{t('field.advisoryFile')}</span><span className="ou-val ou-mono">{d.advisory_file}</span>
        {d.url && <><span className="ou-key">{t('field.url')}</span><span className="ou-val ou-mono">{d.url}</span></>}
      </div>
      <h4>{t('recommendation')}</h4>
      <div className="oa-reco"><p>{d.fixed.length ? t('depReco', { p: d.package, v: d.fixed.join(', ') }) : t('depRecoNoFix', { p: d.package })}</p><p className="oa-muted oa-small">{t('notExecuted')}</p></div>
    </div>
  );
}

export function DepsSide({ c, deps, projects, removeProject }: { c: Ctx; deps: DepReport | null; projects: string[]; removeProject: (p: string) => void }) {
  const { t, locale } = c;
  return (
    <div className="oa-details-body">
      <h4>{t('projectFolders')}</h4>
      {projects.length ? (
        <ul className="oa-plist" data-testid="projects">
          {projects.map((p) => {
            const s = deps?.projects.find((x) => x.path === p);
            return (
              <li key={p}>
                <div className="oa-prow"><span className="ou-mono oa-trunc" title={p}>{p}</span><button className="ou-icon-btn" aria-label={t('removeProject')} title={t('removeProject')} onClick={() => removeProject(p)}><Icon name="x" /></button></div>
                {s?.error && <span className="oa-warn">{s.error}</span>}
                {s?.lockfiles.map((l) => <span key={l.path} className="oa-muted oa-small ou-mono" title={l.path}>{l.kind}: {t('nPackages', { n: fmtCount(l.packages, locale) })}{l.error ? ` · ${l.error}` : ''}</span>)}
                {s && s.unsupported.length > 0 && <span className="oa-warn oa-small" title={s.unsupported.join('\n')}>{t('unsupportedFiles', { n: s.unsupported.length, f: s.unsupported.map((x) => x.split(/[\\/]/).pop()).join(', ') })}</span>}
                {s?.truncated && <span className="oa-warn oa-small">{t('truncated')}</span>}
              </li>
            );
          })}
        </ul>
      ) : <p className="oa-side-note">{t('noProjectsHint')}</p>}
      {deps && deps.undetermined.length > 0 && (<><h4>{t('undetermined', { n: deps.undetermined.length })}</h4><ul className="oa-refs oa-small">{deps.undetermined.slice(0, 50).map((x) => <li key={x}>{x}</li>)}</ul></>)}
      <p className="oa-side-note">{t('depsHelp')}</p>
    </div>
  );
}

export function BaselinesView({ c, list, active, sel, setSel, b, setB, dirty, ruleSel, setRuleSel, catalog, onUse, onDuplicate, onDelete, onImport, onExport, onSave, onRevert, onAddRule, evalResult, onEvaluate, hasRun }: {
  c: Ctx; list: BaselineMeta[]; active: string; sel: string | null; setSel: (id: string) => void; b: Baseline | null; setB: (b: Baseline) => void; dirty: boolean;
  ruleSel: string | null; setRuleSel: (id: string | null) => void; catalog: CatalogEntry[];
  onUse: () => void; onDuplicate: () => void; onDelete: () => void; onImport: () => void; onExport: () => void; onSave: () => void; onRevert: () => void; onAddRule: () => void;
  evalResult: { summary: Summary; differs: number } | null; onEvaluate: () => void; hasRun: boolean;
}) {
  const { t, lang, locale } = c;
  const [q, setQ] = useState('');
  const rules = useMemo(() => {
    const w = q.trim().toLowerCase();
    return (b?.rules ?? []).filter((r) => !w || `${r.id} ${r.check} ${catTitle(catalog, r.check, lang)}`.toLowerCase().includes(w));
  }, [b, q, catalog, lang]);
  const keys = useRowKeys(rules, (r) => r.id, ruleSel, setRuleSel);
  const ro = b?.builtin ?? true;
  const setRule = (r: Rule) => b && setB({ ...b, rules: b.rules.map((x) => (x.id === r.id ? r : x)) });
  return (
    <>
      <Head title={t('view.baselines')} sub={t('baselinesSub')}>
        <button className="ou-btn" onClick={onImport}><Icon name="download" />{t('importBaseline')}</button>
      </Head>
      <div className="oa-bl">
        <div className="oa-bl-list">
          <table className="ou-table oa-bltable" data-testid="baseline-list">
            <thead><tr><th>{t('col.name')}</th><th className="ou-num">{t('col.rules')}</th></tr></thead>
            <tbody>
              {list.map((x) => (
                <tr key={x.id} data-key={x.id} aria-selected={sel === x.id} onClick={() => setSel(x.id)}>
                  <td className="oa-trunc" title={x.id}>{x.id === active && <span className="ou-dot ou-ok oa-active-dot" title={t('activeBaseline')} />}{x.name}{x.builtin && <span className="ou-badge oa-inline">{t('builtin')}</span>}</td>
                  <td className="ou-num">{x.enabled}/{x.rules}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
        <div className="oa-bl-main">
          {b && (
            <>
              <div className="oa-bl-bar" role="toolbar" aria-label={t('actions')}>
                {ro ? <span className="oa-bl-name"><b>{b.name}</b> <span className="oa-muted">{t('builtinReadonly')}</span></span> : (
                  <input className="ou-input oa-bl-name-in" aria-label={t('baselineName')} value={b.name} maxLength={120} onChange={(e) => setB({ ...b, name: e.target.value })} data-testid="baseline-name" />
                )}
                <span className="ou-grow" />
                <button className="ou-btn" disabled={b.id === active} onClick={onUse} data-testid="use-baseline">{b.id === active ? t('isActive') : t('useBaseline')}</button>
                <button className="ou-btn" onClick={onDuplicate} data-testid="duplicate-baseline"><Icon name="copy" />{t('duplicate')}</button>
                <button className="ou-btn" onClick={onExport}><Icon name="open" />{t('export')}</button>
                {!ro && <button className="ou-btn ou-danger" onClick={onDelete}><Icon name="trash" />{t('delete')}</button>}
              </div>
              <div className="oa-bl-bar">
                <div className="ou-search oa-rule-search"><Icon name="search" /><input className="ou-input" type="search" aria-label={t('searchRules')} placeholder={t('searchRules')} value={q} onChange={(e) => setQ(e.target.value)} /></div>
                {!ro && <button className="ou-btn" onClick={onAddRule}><Icon name="plus" />{t('addRule')}</button>}
                <span className="ou-grow" />
                <button className="ou-btn" disabled={!hasRun || dirty} title={dirty ? t('saveFirst') : undefined} onClick={onEvaluate} data-testid="evaluate">{t('compareWithRun')}</button>
                {!ro && <button className="ou-btn" disabled={!dirty} onClick={onRevert}><Icon name="undo" />{t('revert')}</button>}
                {!ro && <button className="ou-btn ou-primary" disabled={!dirty} onClick={onSave} title="Ctrl+S" data-testid="save-baseline">{t('save')}</button>}
              </div>
              {evalResult && (
                <div className="ou-inline-msg ou-info oa-eval" data-testid="eval-result">
                  {t('evalResult', { s: evalResult.summary.score ?? '–', f: evalResult.summary.fail, p: evalResult.summary.pass, d: evalResult.differs })}
                </div>
              )}
              <div className="oa-tablewrap" ref={keys.ref} tabIndex={0} onKeyDown={keys.onKeyDown} aria-label={t('col.rules')}>
                <table className="ou-table oa-rules" data-testid="rules-table">
                  <colgroup><col className="oa-c-on" /><col className="oa-c-rule" /><col /><col className="oa-c-op" /><col className="oa-c-exp" /><col className="oa-c-sev" /></colgroup>
                  <thead><tr><th aria-label={t('enabled')}>✓</th><th>{t('col.rule')}</th><th>{t('col.check')}</th><th>{t('col.op')}</th><th>{t('field.expected')}</th><th>{t('col.severity')}</th></tr></thead>
                  <tbody>
                    {rules.map((r) => (
                      <tr key={r.id} data-key={r.id} aria-selected={ruleSel === r.id} onClick={() => setRuleSel(r.id)} className={r.enabled ? undefined : 'oa-off'}>
                        <td><input type="checkbox" aria-label={t('enabledFor', { r: r.id })} checked={r.enabled} disabled={ro} onClick={(e) => e.stopPropagation()} onChange={(e) => setRule({ ...r, enabled: e.target.checked })} /></td>
                        <td className="ou-mono">{r.id}</td>
                        <td className="oa-trunc" title={r.check}>{r.title?.en ? txt(r.title, lang) : catTitle(catalog, r.check, lang)}</td>
                        <td>{t(`op.${r.op}` as Key)}</td>
                        <td className="oa-trunc ou-mono" title={expectedText(r.op, r.expected, locale)}>{expectedText(r.op, r.expected, locale)}</td>
                        <td><Sev s={r.severity} t={t} /></td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </>
          )}
        </div>
      </div>
    </>
  );
}

export function catTitle(catalog: CatalogEntry[], check: string, lang: string) {
  const e = catalog.find((x) => x.id === check);
  return e ? (lang === 'de' ? e.de : e.en) : check;
}

export function RuleEditor({ c, r, ro, catalog, onChange, onDelete }: { c: Ctx; r: Rule; ro: boolean; catalog: CatalogEntry[]; onChange: (r: Rule) => void; onDelete: () => void }) {
  const { t, lang } = c;
  const [exp, setExp] = useState(formatExpected(r.expected));
  useEffect(() => setExp(formatExpected(r.expected)), [r.id]);
  const known = catalog.some((x) => x.id === r.check);
  const setText = (k: 'rationale', v: string) => onChange({ ...r, [k]: lang === 'de' ? { ...r[k], de: v } : { ...r[k], en: v } });
  const setRem = (k: 'text' | 'risk', v: string) => onChange({ ...r, remediation: { ...r.remediation, [k]: lang === 'de' ? { ...r.remediation[k], de: v } : { ...r.remediation[k], en: v } } });
  return (
    <div className="oa-details-body oa-rule-ed" data-testid="rule-editor">
      <div className="oa-dhead"><b className="ou-mono">{r.id}</b></div>
      <p className="oa-side-note">{catTitle(catalog, r.check, lang)} <span className="ou-mono">({r.check})</span></p>
      {!known && <div className="ou-inline-msg ou-warn">{t('unknownCheck')}</div>}
      {ro && <p className="oa-side-note">{t('builtinEditHint')}</p>}
      <fieldset disabled={ro} className="oa-fs">
        <div className="oa-form">
          <label className="ou-check oa-wide"><input type="checkbox" checked={r.enabled} onChange={(e) => onChange({ ...r, enabled: e.target.checked })} /><span>{t('enabled')}</span></label>
          <label className="ou-field oa-field"><span className="ou-label">{t('col.op')}</span>
            <select className="ou-select" aria-label={t('col.op')} value={r.op} onChange={(e) => onChange({ ...r, op: e.target.value as Op })}>{OPS.map((o) => <option key={o} value={o}>{t(`op.${o}` as Key)}</option>)}</select>
          </label>
          <label className="ou-field oa-field"><span className="ou-label">{t('col.severity')}</span>
            <select className="ou-select" aria-label={t('col.severity')} value={r.severity} onChange={(e) => onChange({ ...r, severity: e.target.value as Severity })} data-testid="rule-severity">{SEVERITIES.map((o) => <option key={o} value={o}>{t(`sev.${o}` as Key)}</option>)}</select>
          </label>
          <label className="ou-field oa-field oa-wide"><span className="ou-label">{t('field.expected')}</span>
            <input className="ou-input ou-mono" aria-label={t('field.expected')} value={exp} spellCheck={false} data-testid="rule-expected" onChange={(e) => { setExp(e.target.value); onChange({ ...r, expected: parseExpected(e.target.value) }); }} />
            <span className="ou-hint">{t(`opHint.${r.op}` as Key)}</span>
          </label>
          <label className="ou-field oa-field"><span className="ou-label">{t('col.exposure')}</span>
            <select className="ou-select" aria-label={t('col.exposure')} value={r.exposure} onChange={(e) => onChange({ ...r, exposure: e.target.value as Rule['exposure'] })}>{EXPOSURES.map((o) => <option key={o} value={o}>{t(`exp.${o}` as Key)}</option>)}</select>
          </label>
          <label className="ou-field oa-field"><span className="ou-label">{t('field.port')}</span>
            <input className="ou-input" type="number" min={1} max={65535} aria-label={t('field.port')} value={r.port ?? ''} disabled={r.exposure !== 'network'} onChange={(e) => onChange({ ...r, port: e.target.value ? Number(e.target.value) : null })} />
          </label>
          <label className="ou-field oa-field oa-wide"><span className="ou-label">{t('why')} ({lang.toUpperCase()})</span>
            <textarea className="ou-textarea" rows={3} aria-label={t('why')} value={txt(r.rationale, lang)} onChange={(e) => setText('rationale', e.target.value)} />
          </label>
          <label className="ou-field oa-field oa-wide"><span className="ou-label">{t('recommendation')} ({lang.toUpperCase()})</span>
            <textarea className="ou-textarea" rows={3} aria-label={t('recommendation')} value={txt(r.remediation.text, lang)} onChange={(e) => setRem('text', e.target.value)} />
          </label>
          <label className="ou-field oa-field oa-wide"><span className="ou-label">{t('field.command')}</span>
            <input className="ou-input ou-mono" aria-label={t('field.command')} value={r.remediation.command ?? ''} spellCheck={false} onChange={(e) => onChange({ ...r, remediation: { ...r.remediation, command: e.target.value || null } })} />
          </label>
          <label className="ou-field oa-field oa-wide"><span className="ou-label">{t('settingPath')}</span>
            <input className="ou-input ou-mono" aria-label={t('settingPath')} value={r.remediation.path ?? ''} spellCheck={false} onChange={(e) => onChange({ ...r, remediation: { ...r.remediation, path: e.target.value || null } })} />
          </label>
          <label className="ou-field oa-field oa-wide"><span className="ou-label">{t('changeRisk')} ({lang.toUpperCase()})</span>
            <textarea className="ou-textarea" rows={2} aria-label={t('changeRisk')} value={txt(r.remediation.risk, lang)} onChange={(e) => setRem('risk', e.target.value)} />
          </label>
          <label className="ou-field oa-field oa-wide"><span className="ou-label">{t('references')}</span>
            <textarea className="ou-textarea" rows={2} aria-label={t('references')} value={r.references.join('\n')} onChange={(e) => onChange({ ...r, references: e.target.value.split('\n').map((x) => x.trim()).filter(Boolean) })} />
            <span className="ou-hint">{t('referencesHint')}</span>
          </label>
        </div>
      </fieldset>
      {!ro && <div className="oa-actions"><button className="ou-btn ou-danger" onClick={onDelete}><Icon name="trash" />{t('deleteRule')}</button></div>}
    </div>
  );
}

export function HistoryView({ c, runs, current, a, b, setA, setB, cmp, onCompare, onOpen, onDelete }: {
  c: Ctx; runs: RunMeta[]; current: string | null; a: string; b: string; setA: (x: string) => void; setB: (x: string) => void; cmp: Comparison | null;
  onCompare: () => void; onOpen: (id: string) => void; onDelete: (id: string) => void;
}) {
  const { t, lang, locale } = c;
  const [sel, setSel] = useState<string | null>(current);
  const keys = useRowKeys(runs, (r) => r.id, sel, setSel, (r) => onOpen(r.id));
  const label = (r: RunMeta) => `${fmtDate(r.started, locale)} · ${r.summary.score ?? '–'}`;
  return (
    <>
      <Head title={t('view.history')} sub={t('historySub', { n: runs.length })}>
        <select className="ou-select" aria-label={t('runA')} value={a} onChange={(e) => setA(e.target.value)} data-testid="cmp-a">{runs.map((r) => <option key={r.id} value={r.id}>{label(r)}</option>)}</select>
        <span className="oa-muted">→</span>
        <select className="ou-select" aria-label={t('runB')} value={b} onChange={(e) => setB(e.target.value)} data-testid="cmp-b">{runs.map((r) => <option key={r.id} value={r.id}>{label(r)}</option>)}</select>
        <button className="ou-btn ou-primary" disabled={!a || !b || a === b} onClick={onCompare} data-testid="compare">{t('compare')}</button>
      </Head>
      <div className="oa-hist">
        <div className="oa-tablewrap oa-hist-runs" ref={keys.ref} tabIndex={0} onKeyDown={keys.onKeyDown} aria-label={t('view.history')}>
          {!runs.length ? <Empty icon="clock" title={t('noRunYet')} /> : (
            <table className="ou-table oa-runs" data-testid="runs-table">
              <colgroup><col className="oa-c-date" /><col /><col className="oa-c-n" /><col className="oa-c-n" /><col className="oa-c-n" /><col className="oa-c-bl" /><col className="oa-c-n" /><col className="oa-c-act" /></colgroup>
              <thead><tr><th>{t('col.date')}</th><th>{t('field.host')}</th><th className="ou-num">{t('score')}</th><th className="ou-num">{t('status.fail')}</th><th className="ou-num">{t('notChecked')}</th><th>{t('field.baseline')}</th><th className="ou-num">{t('col.duration')}</th><th /></tr></thead>
              <tbody>
                {runs.map((r) => (
                  <tr key={r.id} data-key={r.id} aria-selected={sel === r.id} onClick={() => setSel(r.id)} onDoubleClick={() => onOpen(r.id)}>
                    <td>{current === r.id && <span className="ou-dot ou-ok oa-active-dot" title={t('shownRun')} />}{fmtDate(r.started, locale)}</td>
                    <td className="oa-trunc">{r.host.name}{r.host.fixture && <span className="ou-badge ou-warn oa-inline">{t('fixtureBadge')}</span>}</td>
                    <td className="ou-num">{r.summary.score ?? '–'}</td>
                    <td className="ou-num">{r.summary.fail}</td>
                    <td className="ou-num">{r.summary.unknown + r.summary.needs_admin}</td>
                    <td className="oa-trunc">{r.baseline.name}</td>
                    <td className="ou-num">{fmtMs(r.duration_ms, locale)}</td>
                    <td className="oa-rowact">
                      <button className="ou-btn oa-small" onClick={(e) => { e.stopPropagation(); onOpen(r.id); }}>{t('open')}</button>
                      <button className="ou-icon-btn" aria-label={t('deleteRun')} title={t('deleteRun')} onClick={(e) => { e.stopPropagation(); onDelete(r.id); }}><Icon name="trash" /></button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </div>
        {cmp && (
          <div className="oa-cmp" data-testid="comparison">
            <div className="oa-cmp-head">
              <b>{t('cmpTitle', { a: fmtDate(cmp.a_started, locale), b: fmtDate(cmp.b_started, locale) })}</b>
              <span>{t('cmpCounts', { n: cmp.counts.new, f: cmp.counts.fixed, c: cmp.counts.changed, u: cmp.counts.unchanged })}</span>
              <span>{t('cmpScore', { a: cmp.score_a ?? '–', b: cmp.score_b ?? '–' })}</span>
              {cmp.baseline_differs && <span className="oa-warn">{t('cmpBaselineDiffers')}</span>}
              {cmp.host_differs && <span className="oa-warn">{t('cmpHostDiffers')}</span>}
            </div>
            <div className="oa-tablewrap">
              {cmp.changes.length ? (
                <table className="ou-table ou-dense oa-changes" data-testid="changes-table">
                  <colgroup><col className="oa-c-kind" /><col className="oa-c-sev" /><col className="oa-c-key" /><col /><col className="oa-c-ba" /></colgroup>
                  <thead><tr><th>{t('col.change')}</th><th>{t('col.severity')}</th><th>{t('col.rule')}</th><th>{t('col.check')}</th><th>{t('col.beforeAfter')}</th></tr></thead>
                  <tbody>
                    {cmp.changes.map((x) => (
                      <tr key={x.key} data-kind={x.kind}>
                        <td><span className={`oa-kind oa-kind-${x.kind}`}>{t(`kind.${x.kind}` as Key)}</span></td>
                        <td><Sev s={x.severity} t={t} /></td>
                        <td className="ou-mono oa-trunc" title={x.key}>{x.key.startsWith('dep:') ? t('dependency') : x.key}</td>
                        <td className="oa-trunc" title={txt(x.title, lang)}>{txt(x.title, lang)}</td>
                        <td className="oa-trunc">{x.key.startsWith('dep:') ? '' : <>{x.before ? t(`status.${x.before}` as Key) : '–'} → {x.after ? t(`status.${x.after}` as Key) : '–'}</>}{x.kind === 'changed' && x.before === x.after ? ` (${valueText(x.before_value)} → ${valueText(x.after_value)})` : ''}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              ) : <p className="oa-side-note oa-pad">{t('cmpNoChanges')}</p>}
            </div>
          </div>
        )}
      </div>
    </>
  );
}

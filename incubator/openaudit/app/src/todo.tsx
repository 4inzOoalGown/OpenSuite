import type { AcceptItem, AcceptView, Comparison, Finding, Rule, Run, Status } from './api';
import type { Key } from './i18n';
import { fmtDate, fmtDay, fmtIsoDay, sinceCounts, todoList, txt, valueText } from './model';
import { plainFor, plainText, type Page } from './plain';
import { Icon } from './ui';
import { reasonText, Sev, StatusBadge, type Ctx } from './views';

export type Recheck = { busy: true } | { busy: false; finding: Finding; checked_at: number };

export interface TodoActions {
  openPage: (p: Page) => void; recheck: (rule: string) => void; accept: (f: Finding) => void; revoke: (i: AcceptItem) => void; details: (rule: string) => void; showFails: () => void;
}

export function SinceLine({ c, run, cmp }: { c: Ctx; run: Run; cmp: Comparison | null }) {
  const { t, locale } = c;
  if (!cmp || cmp.b !== run.id) return null;
  const n = sinceCounts(cmp);
  const sameDay = fmtDay(cmp.a_started, locale) === fmtDay(cmp.b_started, locale);
  const d = sameDay ? fmtDate(cmp.a_started, locale) : fmtDay(cmp.a_started, locale);
  return (
    <p className="oa-since" data-testid="since">
      <Icon name="clock" />
      <span>{n.fixed || n.new ? t('since', { f: n.fixed, w: n.new, d }) : t('sinceNone', { d })}{n.lost > 0 && <>, {t('sinceLost', { n: n.lost })}</>}{cmp.baseline_differs && <span className="oa-muted"> · {t('sinceBaseline')}</span>}</span>
    </p>
  );
}

const RESULT: Record<Status, Key> = { pass: 'recheck.fixed', fail: 'recheck.open', unknown: 'recheck.failed', needs_admin: 'recheck.failed', not_applicable: 'recheck.gone', info: 'recheck.gone' };

function RecheckLine({ c, r }: { c: Ctx; r: Extract<Recheck, { busy: false }> }) {
  const { t, locale } = c;
  const f = r.finding;
  const kind = f.status === 'pass' ? 'ou-ok' : f.status === 'fail' ? 'ou-error' : 'ou-warn';
  return (
    <div className={`ou-inline-msg ${kind}`} role="status" data-testid="recheck-result" data-status={f.status}>
      <span><b>{t(RESULT[f.status])}</b> {f.status === 'fail' ? t('recheckValue', { v: valueText(f.value, f.op, locale) }) : f.status === 'unknown' || f.status === 'needs_admin' ? reasonText(f, t) : f.status === 'pass' ? t('recheckNext') : ''} <span className="oa-muted">{t('recheckAt', { d: fmtDate(r.checked_at, locale) })}</span></span>
    </div>
  );
}

function TodoCard({ c, n, f, ended, builtin, canOpen, recheck, act }: { c: Ctx; n: number; f: Finding; ended: AcceptItem | null; builtin: Rule[]; canOpen: boolean; recheck?: Recheck; act: TodoActions }) {
  const { t, lang } = c;
  const open = f.status !== 'fail';
  const plain = plainFor(f, builtin);
  const text = plain ? plainText(plain, lang) : null;
  const steps = text?.steps ?? [txt(f.remediation.text, lang)].filter(Boolean);
  const done = recheck && !recheck.busy && recheck.finding.status === 'pass';
  return (
    <li className={`oa-todo${done ? ' oa-todo-done' : ''}`} data-todo={f.rule}>
      <span className="oa-todo-n" aria-hidden="true">{n}</span>
      <div className="oa-todo-body">
        <div className="oa-todo-head"><b>{open || !text ? txt(f.title, lang) : text.what}</b>{open ? <StatusBadge s={f.status} t={t} /> : <Sev s={f.severity} t={t} />}</div>
        {open && <p className="oa-warn">{t('todoNotChecked')} {reasonText(f, t)}</p>}
        {ended && <p className="oa-warn">{t('todoReturned')} {t(`accState.${ended.state}` as Key)}.</p>}
        <p>{text?.why ?? txt(f.rationale, lang)}</p>
        {!open && steps.length > 0 && (
          <><span className="oa-todo-label">{t('todoHow')}</span><ol>{steps.map((s) => <li key={s}>{s}</li>)}</ol></>
        )}
        <div className="oa-actions">
          {canOpen && plain?.page && <button className="ou-btn ou-primary" onClick={() => act.openPage(plain.page!)} data-testid="open-page"><Icon name="open" />{t('openPage')}</button>}
          <button className="ou-btn" disabled={recheck?.busy} onClick={() => act.recheck(f.rule)} data-testid="recheck">{recheck?.busy ? <span className="ou-spinner" /> : <Icon name="refresh" />}{t('recheck')}</button>
          {!open && !done && <button className="ou-btn" onClick={() => act.accept(f)} data-testid="accept">{t('acceptDots')}</button>}
          <button className="ou-btn" onClick={() => act.details(f.rule)}>{t('details')}</button>
        </div>
        {recheck && !recheck.busy && <RecheckLine c={c} r={recheck} />}
      </div>
    </li>
  );
}

export function TodoSection({ c, run, acc, builtin, canOpen, rechecks, act }: { c: Ctx; run: Run; acc: AcceptView | null; builtin: Rule[]; canOpen: boolean; rechecks: Record<string, Recheck>; act: TodoActions }) {
  const { t } = c;
  const { items, moreFails, notChecked } = todoList(run.findings, acc);
  return (
    <section data-testid="todo">
      <h4>{t('todo')}</h4>
      {items.length > 0 ? (
        <ol className="oa-todos">
          {items.map((f, i) => <TodoCard key={f.rule} c={c} n={i + 1} f={f} ended={acc?.items.find((x) => x.rule === f.rule && x.check === f.check && x.state !== 'active') ?? null} builtin={builtin} canOpen={canOpen} recheck={rechecks[f.rule]} act={act} />)}
        </ol>
      ) : notChecked === 0 && <p className="oa-side-note">{t('todoNone')}</p>}
      {(moreFails > 0 || notChecked > 0) && (
        <div className="oa-todo-foot">
          {moreFails > 0 && <button className="ou-btn" onClick={act.showFails}>{t('todoMore', { n: moreFails })}</button>}
          {notChecked > 0 && <button className="ou-btn" data-testid="todo-unchecked" onClick={() => document.querySelector('[data-testid="not-checked"]')?.scrollIntoView({ block: 'center' })}>{t('todoUnchecked', { n: notChecked })}</button>}
        </div>
      )}
    </section>
  );
}

export function AcceptedSection({ c, acc, act }: { c: Ctx; acc: AcceptView | null; act: TodoActions }) {
  const { t, lang, locale } = c;
  if (!acc?.items.length) return null;
  return (
    <section>
      <h4>{t('acceptedTitle', { n: acc.active })}</h4>
      <p className="oa-side-note">{t('acceptedHelp')}</p>
      <table className="ou-table oa-accepted" data-testid="accepted">
        <colgroup><col className="oa-c-accsev" /><col /><col /><col className="oa-c-until" /><col className="oa-c-accstate" /><col className="oa-c-revoke" /></colgroup>
        <thead><tr><th>{t('col.severity')}</th><th>{t('col.check')}</th><th>{t('field.reason')}</th><th>{t('field.until')}</th><th>{t('col.status')}</th><th /></tr></thead>
        <tbody>
          {acc.items.map((i) => (
            <tr key={`${i.rule}|${i.check}`} data-key={i.rule} data-state={i.state}>
              <td className="oa-wrap"><Sev s={i.severity} t={t} /></td>
              <td className="oa-wrap">{txt(i.title, lang)}</td>
              <td className="oa-wrap">{i.reason}</td>
              <td className="oa-wrap">{fmtIsoDay(i.until, locale)}</td>
              <td className={`oa-wrap oa-accstate${i.state === 'active' ? '' : ' oa-warn'}`}>{t(`accState.${i.state}` as Key)}</td>
              <td className="oa-wrap ou-num"><button className="ou-btn oa-small" onClick={() => act.revoke(i)} data-testid="revoke">{i.state === 'active' ? t('revoke') : t('removeEntry')}</button></td>
            </tr>
          ))}
        </tbody>
      </table>
    </section>
  );
}

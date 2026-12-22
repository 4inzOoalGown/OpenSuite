import { useCallback, useEffect, useRef, useState } from 'react';
import { api, PAUSE_LENGTHS, type BlockedRow, type Explain, type PauseLength, type PauseView, type RulePreview, type RuleStep } from './api';
import { Field, Modal, useInterval, type Ctx, type RuleAsk } from './common';
import type { Key } from './i18n';
import { fmtCount, fmtDate, fmtLeft, fmtLogTime, fmtTime } from './model';
import { Icon } from './ui';

export function groupName(id: string, ctx: Ctx) {
  if (id === '*') return ctx.t('allDevices');
  if (id === 'default') return ctx.t('defaultGroup');
  return ctx.config?.groups.find((g) => g.id === id)?.name ?? id;
}

const listLabel = (by: string, ctx: Ctx) => (by === 'custom' ? ctx.t('ownRules') : by);

export function explainText(e: Explain, ctx: Ctx) {
  const { t } = ctx;
  const g = e.group === 'default' ? t('defaultGroup') : e.group;
  if (!e.allowed_client) return t('explain.refused', { c: e.client ?? '–' });
  if (e.local.length) return t('explain.local', { g, v: e.local.map((r) => `${r.type} ${r.value}`).join(', ') });
  const d = e.decision;
  if (d.decision === 'blocked') return t('explain.blocked', { g, l: listLabel(d.by, ctx), r: d.rule });
  if (d.decision === 'allowed') return t('explain.allowed', { g, l: listLabel(d.by, ctx), r: d.rule });
  if (!e.blocking) return t('explain.noFilter', { g });
  if (e.steps.some((s) => s.step === 'paused')) return t('explain.paused', { g });
  return t('explain.none', { g });
}

function ruleText(s: RuleStep, ctx: Ctx) {
  const { t } = ctx;
  const allow = s.stage === 'own_allow' || s.stage === 'allow_list';
  if (s.found === 'match') return t(allow ? 'found.allows' : 'found.blocks', { r: s.rule ?? '' });
  if (s.found === 'exception') return t('found.exception', { r: s.rule ?? '' });
  if (s.found === 'category_off') return t('found.categoryOff', { c: t(`cat.${s.category ?? 'other'}` as Key) });
  return t('found.nothing');
}

export function Steps({ ex, ctx }: { ex: Explain; ctx: Ctx }) {
  const { t } = ctx;
  if (!ex.allowed_client || ex.local.length) return null;
  return (
    <>
      <ol className="od-steps" data-testid="explain-steps">
        {ex.steps.map((s, i) => {
          if (s.step === 'filter_off') return <li key={i}><b>{t(s.everywhere ? 'step.offEverywhere' : 'step.offGroup')}</b></li>;
          if (s.step === 'paused') return <li key={i} className="od-step-hit"><b>{t('step.paused')}</b></li>;
          const prev = ex.steps[i - 1];
          const target = s.name !== ex.name && !(prev?.step === 'rule' && prev.name === s.name);
          const kind = s.found === 'match' ? (s.stage === 'own_allow' || s.stage === 'allow_list' ? ' od-step-allow' : ' od-step-block') : '';
          return (
            <li key={i} className={kind} data-stage={s.stage} data-found={s.found}>
              {target && <span className="od-step-target">{t('step.target')} <span className="ou-mono">{s.name}</span></span>}
              <b>{t(`stage.${s.stage}` as Key, { n: s.list_name })}</b> <span>{ruleText(s, ctx)}</span>
            </li>
          );
        })}
      </ol>
      {ex.targets !== 'not_needed' && ex.targets !== 'known' && <p className="od-side-note" data-testid="explain-targets">{t(`targets.${ex.targets}` as Key)}</p>}
    </>
  );
}

export function RuleActions({ name, group, client, ctx }: { name: string; group: string; client?: string; ctx: Ctx }) {
  const { t } = ctx;
  const ask = (kind: 'allow' | 'block') => ctx.askRule({ kind, name, group, client: client ?? '' });
  return (
    <>
      <button type="button" className="ou-btn" data-testid="ask-allow" onClick={() => ask('allow')}><Icon name="check" />{t('allowDomain')}</button>
      <button type="button" className="ou-btn" data-testid="ask-block" onClick={() => ask('block')}><Icon name="stop" />{t('blockDomain')}</button>
    </>
  );
}

export function RuleDialog({ ask, ctx, onClose, onAdded }: { ask: RuleAsk; ctx: Ctx; onClose: () => void; onAdded: (kind: 'allow' | 'block', rule: string) => void }) {
  const { t, locale } = ctx;
  const [p, setP] = useState<RulePreview | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => { api.previewRule(ask).then(setP, (e) => setErr(ctx.tErr(e))); }, [ask]);
  const allow = ask.kind === 'allow';
  const add = async () => {
    if (!p) return;
    setBusy(true);
    try {
      await api.addRule(ask.kind, p.rule);
      onAdded(ask.kind, p.rule);
      onClose();
      await ctx.reloadConfig();
      ctx.toast('ok', t(allow ? 'ruleAllowed' : 'ruleBlocked', { n: p.rule }));
    } catch (e) { setErr(ctx.tErr(e)); setBusy(false); }
  };
  const footer = (
    <>
      <button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button>
      <button type="submit" className="ou-btn ou-primary" data-testid="rule-confirm" disabled={!p || p.exists || busy}>{t(allow ? 'allowDomain' : 'blockDomain')}</button>
    </>
  );
  return (
    <Modal id="rule" title={t(allow ? 'allowTitle' : 'blockTitle')} onClose={onClose} onSubmit={() => void add()} footer={footer}>
      {err && <p className="ou-inline-msg ou-error" role="alert">{err}</p>}
      {!p && !err && <p className="od-dlg-text">{t('loading')}</p>}
      {p && (
        <div className="od-preview" data-testid="rule-preview">
          <b className="ou-mono od-wrap">{p.rule}</b>
          <p className="od-dlg-text">{t(allow ? 'preview.allowScope' : 'preview.blockScope', { n: p.rule })}</p>
          {p.exists && <p className="ou-inline-msg ou-info">{t('preview.exists')}</p>}
          {(ctx.status?.pauses.length ?? 0) > 0 && <p className="ou-inline-msg ou-info">{t('preview.paused')}</p>}
          <div className="ou-props od-props">
            <span className="ou-key">{t('preview.now')}</span><span className="ou-val">{explainText(p.before, ctx)}</span>
            <span className="ou-key">{t('preview.after')}</span><span className="ou-val">{explainText(p.after, ctx)}</span>
          </div>
          {!allow && p.after.decision.decision === 'allowed' && <p className="ou-inline-msg ou-warn">{t('preview.allowWins')}</p>}
          {p.below.count > 0 && (
            <div data-testid="rule-below">
              <p className="od-dlg-text">{t(allow ? 'preview.alsoAllowed' : 'preview.stayAllowed', { n: fmtCount(p.below.count, locale) })}</p>
              <ul className="od-below">{p.below.examples.map((x) => <li key={x} className="ou-mono">{x}</li>)}</ul>
            </div>
          )}
        </div>
      )}
    </Modal>
  );
}

export function RecentBlocked({ ctx, onPick }: { ctx: Ctx; onPick: (name: string, group: string) => void }) {
  const { t, locale } = ctx;
  const [r, setR] = useState<{ log: boolean; rows: BlockedRow[] } | null>(null);
  const load = useCallback(() => { api.recentBlocked(20).then(setR, () => setR(null)); }, []);
  useEffect(load, [load, ctx.config?.revision]);
  useInterval(load, 3000);
  if (!r) return null;
  return (
    <section className="od-recent" data-testid="recent-blocked">
      <h4>{t('recentBlocked')}</h4>
      {!r.log ? <p className="od-side-note">{t('recentLogOff')}</p> : r.rows.length === 0 ? <p className="od-side-note">{t('recentNone')}</p> : (
        <ul>
          {r.rows.map((x) => (
            <li key={`${x.group} ${x.qname}`}>
              <button type="button" data-name={x.qname} title={`${x.qname} · ${groupName(x.group, ctx)}`} onClick={() => onPick(x.qname, x.group)}>
                <span className="ou-mono od-trunc">{x.qname}</span>
                <span className="od-muted">{x.n > 1 ? `${fmtCount(x.n, locale)}× · ` : ''}{fmtLogTime(x.ts, Date.now(), locale)}</span>
              </button>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}

export function PauseDialog({ ctx, onClose }: { ctx: Ctx; onClose: () => void }) {
  const { t } = ctx;
  const [group, setGroup] = useState('*');
  const [err, setErr] = useState<string | null>(null);
  const start = async (length: PauseLength) => {
    try {
      await api.pause(group, length);
      await ctx.refreshStatus();
      onClose();
    } catch (e) { setErr(ctx.tErr(e)); }
  };
  return (
    <Modal id="pause" title={t('pauseFilter')} onClose={onClose} footer={<button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button>}>
      {err && <p className="ou-inline-msg ou-error" role="alert">{err}</p>}
      <Field label={t('pauseFor')}>
        <select className="ou-select" aria-label={t('pauseFor')} data-testid="pause-group" value={group} onChange={(e) => setGroup(e.target.value)}>
          {['*', 'default', ...(ctx.config?.groups ?? []).map((g) => g.id)].map((g) => <option key={g} value={g}>{groupName(g, ctx)}</option>)}
        </select>
      </Field>
      <div className="od-pause-lengths">
        {PAUSE_LENGTHS.map((l) => <button key={l} type="button" className="ou-btn" data-length={l} onClick={() => void start(l)}>{t(`pauseLength.${l}` as Key)}</button>)}
      </div>
      <p className="od-side-note">{t('pauseHint', { s: ctx.config?.blocking.blocked_ttl ?? 60 })}</p>
    </Modal>
  );
}

export function PauseBanner({ ctx, pauses, now }: { ctx: Ctx; pauses: PauseView[]; now: number }) {
  const { t, locale } = ctx;
  const at = useRef({ pauses, ms: performance.now() });
  if (at.current.pauses !== pauses) at.current = { pauses, ms: performance.now() };
  const [, tick] = useState(0);
  useInterval(() => tick((n) => n + 1), 500);
  const passed = performance.now() - at.current.ms;
  const resume = async (group: string) => {
    try { await api.resume(group); await ctx.refreshStatus(); ctx.toast('ok', t('resumed')); } catch (e) { ctx.fail(e); }
  };
  return (
    <>
      {pauses.filter((p) => p.left_ms > passed).map((p) => (
        <div key={p.group} className="ou-inline-msg ou-warn od-banner od-banner-row" role="status" data-testid="pause-banner" data-group={p.group}>
          <span>{t('pausedFor', { g: groupName(p.group, ctx) })}</span>
          <b className="od-countdown" role="timer" aria-live="off">{fmtLeft(p.left_ms - passed)}</b>
          <span className="od-pause-until">{t('pausedUntil', { d: new Date(p.until).toDateString() === new Date(now).toDateString() ? fmtTime(p.until, locale) : fmtDate(p.until, locale) })}</span>
          <button className="ou-btn od-small" data-testid="pause-resume" onClick={() => void resume(p.group)}><Icon name="play" />{t('resumeNow')}</button>
        </div>
      ))}
    </>
  );
}

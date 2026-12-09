import { useEffect, useState } from 'react';
import { AnswerInput } from './answer';
import { api, type Checked, type OriginFilter, type PublicQuestion, type Queue } from './api';
import { AiNotice, OriginBadge } from './components';
import type { ViewProps } from './library';
import { fmtDate, fmtNum, fmtPct, isAnswered } from './model';
import { Icon } from './ui';

interface Session { items: PublicQuestion[]; idx: number; results: Checked[] }

export function PracticeView(p: ViewProps & { pick: { subject_id: number; topic_id: number; n: number } | null }) {
  const { t, locale, scope, settings } = p;
  const [queue, setQueue] = useState<Queue | null>(null);
  const [origin, setOrigin] = useState<OriginFilter>(settings.practiceOrigin);
  const [newLimit, setNewLimit] = useState(settings.newPerSession);
  const [session, setSession] = useState<Session | null>(null);
  const [response, setResponse] = useState<unknown>(null);
  const [checked, setChecked] = useState<Checked | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => { setNewLimit(settings.newPerSession); }, [settings.newPerSession]);
  useEffect(() => { setOrigin(settings.practiceOrigin); }, [settings.practiceOrigin]);
  useEffect(() => {
    if (session || !p.active) return;
    let live = true;
    api.queue({ subject_id: scope.subject_id, topic_id: scope.topic_id, origin, new_limit: newLimit }).then((q) => live && setQueue(q), p.fail);
    return () => { live = false; };
  }, [p.active, scope.subject_id, scope.topic_id, origin, newLimit, p.rev, session === null, p.pick?.n]);

  const start = () => {
    if (!queue?.questions.length) return;
    setSession({ items: queue.questions, idx: 0, results: [] });
    setResponse(null);
    setChecked(null);
  };
  const cur = session && session.idx < session.items.length ? session.items[session.idx] : null;
  const check = async () => {
    if (!cur || checked || busy) return;
    setBusy(true);
    try {
      const r = await api.answer(cur.id, isAnswered(cur.answer.type, response) ? response : null);
      setChecked(r);
      setSession((s) => s && { ...s, results: [...s.results, r] });
    } catch (e) { p.fail(e); } finally { setBusy(false); }
  };
  const next = () => {
    setSession((s) => s && { ...s, idx: s.idx + 1 });
    setResponse(null);
    setChecked(null);
  };
  const finish = () => { setSession(null); setChecked(null); setResponse(null); void p.refresh(); };

  const scopeLabel = scope.topic_id !== null
    ? p.tree.flatMap((s) => s.topics.map((x) => ({ x, s }))).find((y) => y.x.id === scope.topic_id)?.x.name ?? ''
    : scope.subject_id !== null ? p.tree.find((s) => s.id === scope.subject_id)?.name ?? '' : t('allSubjects');

  const head = (
    <div className="ol-viewhead">
      <div className="ol-viewtitle"><b>{t('view.practice')}</b><span>{scopeLabel}</span></div>
      <span className="ou-grow" />
      {!session && <>
        <label className="ol-inline">{t('originShort')}
          <select className="ou-select" aria-label={t('filterOrigin')} value={origin} onChange={(e) => setOrigin(e.target.value as OriginFilter)}>
            {(['all', 'not_ai', 'ai', 'user', 'imported'] as const).map((o) => <option key={o} value={o}>{t(`originFilter.${o}`)}</option>)}
          </select>
        </label>
        <label className="ol-inline">{t('newPerSession')}
          <input className="ou-input ol-num-input" type="number" min={0} max={200} aria-label={t('newPerSession')} value={newLimit} onChange={(e) => setNewLimit(Math.max(0, Math.min(200, Math.round(Number(e.target.value) || 0))))} />
        </label>
        <button className="ou-btn ou-primary" disabled={!queue?.questions.length} onClick={start}><Icon name="play" />{t('startPractice')}</button>
      </>}
      {session && <button className="ou-btn" onClick={finish}><Icon name="stop" />{t('endSession')}</button>}
    </div>
  );

  if (!session) {
    return (
      <div className="ol-viewcol">
        {head}
        <div className="ou-panel-body ol-pad">
          <div className="ol-narrow">
            <div className="ou-props ol-props ol-summary" aria-label={t('practiceSummary')}>
              <div className="ou-group">{t('practiceSummary')}</div>
              <span className="ou-key">{t('dueToday')}</span><span className="ou-val" data-k="due">{queue ? queue.due_total : '–'}</span>
              <span className="ou-key">{t('newQuestions')}</span><span className="ou-val" data-k="new">{queue ? t('newOf', { n: queue.new_total, k: Math.min(newLimit, queue.new_total) }) : '–'}</span>
              <span className="ou-key">{t('inThisSession')}</span><span className="ou-val" data-k="session">{queue ? queue.questions.length : '–'}</span>
              <span className="ou-key">{t('notYetDue')}</span><span className="ou-val">{queue ? queue.later : '–'}</span>
              <span className="ou-key">{t('nextDue')}</span><span className="ou-val">{queue?.next_due ? fmtDate(queue.next_due, locale) : t('noneScheduled')}</span>
            </div>
            {queue && !queue.questions.length && <div className="ou-inline-msg ol-msg" role="status"><Icon name="check" /><span>{queue.due_total + queue.new_total === 0 && queue.later === 0 ? t('nothingToPractiseEmpty') : t('nothingToPractise')}</span></div>}
            <section className="ol-help">
              <h4>{t('algorithmTitle')}</h4>
              <p>{t('algorithmText')}</p>
              <table className="ou-table ol-boxes">
                <thead><tr><th>{t('box')}</th>{[1, 2, 3, 4, 5].map((b) => <th key={b} className="ou-num">{b}</th>)}</tr></thead>
                <tbody><tr><td>{t('interval')}</td>{(queue?.intervals ?? [1, 2, 4, 8, 16]).map((d, i) => <td key={i} className="ou-num">{t('days', { n: d })}</td>)}</tr></tbody>
              </table>
              <p className="ol-muted">{t('algorithmRules')}</p>
            </section>
          </div>
        </div>
      </div>
    );
  }

  if (!cur) {
    const ok = session.results.filter((r) => r.correct).length;
    const n = session.results.length;
    return (
      <div className="ol-viewcol">
        {head}
        <div className="ou-panel-body ol-pad">
          <div className="ol-narrow">
            <div className="ou-props ol-props ol-summary" aria-label={t('sessionDone')}>
              <div className="ou-group">{t('sessionDone')}</div>
              <span className="ou-key">{t('answered')}</span><span className="ou-val">{n}</span>
              <span className="ou-key">{t('correctN')}</span><span className="ou-val" data-k="correct">{ok} ({fmtPct(n ? ok / n : 0, locale)})</span>
              <span className="ou-key">{t('movedUp')}</span><span className="ou-val">{session.results.filter((r) => r.box_after > r.box_before).length}</span>
              <span className="ou-key">{t('backToBox1')}</span><span className="ou-val">{session.results.filter((r) => !r.correct).length}</span>
            </div>
            <div className="ol-actions"><button className="ou-btn ou-primary" onClick={finish}>{t('done')}</button></div>
          </div>
        </div>
      </div>
    );
  }

  const pct = (session.idx / session.items.length) * 100;
  return (
    <div className="ol-viewcol">
      {head}
      <div className="ol-sessionbar">
        <span className="ol-progress-text">{t('questionOf', { i: session.idx + 1, n: session.items.length })}</span>
        <div className="ou-progress ol-bar" role="progressbar" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(pct)} aria-label={t('progress')}><span style={{ width: `${pct}%` }} /></div>
        <span className="ol-muted">{t('correctSoFar', { n: session.results.filter((r) => r.correct).length })}</span>
      </div>
      <div className="ou-panel-body ol-pad">
        <article className="ol-card" aria-label={t('question')}>
          <div className="ol-card-meta">
            <span>{cur.subject} / {cur.topic}</span>
            <span className="ou-badge">{cur.card?.new ? t('newCard') : t('boxN', { n: cur.card?.box ?? 0 })}</span>
            <span>{t('pointsN', { n: fmtNum(cur.points, locale) })}</span>
            <span className="ou-grow" />
            <OriginBadge o={cur.origin} t={t} locale={locale} short />
          </div>
          <AiNotice o={cur.origin} t={t} locale={locale} />
          <p className="ol-prompt ol-prompt-lg">{cur.prompt}</p>
          <AnswerInput q={cur} value={response} onChange={setResponse} disabled={!!checked} t={t} onEnter={() => (checked ? next() : void check())}
            mark={checked ? { correct: checked.answer.type === 'single' ? [checked.answer.correct] : checked.answer.type === 'multiple' ? checked.answer.correct : checked.answer.type === 'true_false' ? checked.answer.correct : null } : undefined} />
          {checked && (
            <div className={`ol-feedback ${checked.correct ? 'ol-good' : 'ol-bad'}`} role="status">
              <b>{checked.correct ? t('right') : t('wrong')}</b>
              {!checked.correct && <span>{t('expected', { a: checked.expected })}</span>}
              <span className="ol-muted">{t('boxMove', { a: checked.box_before || t('newShort'), b: checked.box_after, d: fmtDate(checked.due, locale) })}</span>
              {checked.explanation && <p>{checked.explanation}</p>}
              {checked.source && <p className="ol-muted">{t('source')}: {checked.source}</p>}
            </div>
          )}
          <div className="ol-actions">
            {!checked
              ? <button className="ou-btn ou-primary" disabled={busy} onClick={() => void check()}><Icon name="check" />{t('check')}<kbd>Enter</kbd></button>
              : <button className="ou-btn ou-primary" autoFocus onClick={next}><Icon name="chev" />{session.idx + 1 < session.items.length ? t('next') : t('showSummary')}<kbd>Enter</kbd></button>}
            {!checked && !isAnswered(cur.answer.type, response) && <span className="ol-muted">{t('emptyCountsWrong')}</span>}
          </div>
        </article>
      </div>
    </div>
  );
}

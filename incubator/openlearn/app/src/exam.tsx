import { useEffect, useMemo, useRef, useState } from 'react';
import { AnswerInput } from './answer';
import { api, type ExamConfig, type ExamPlan, type ExamResult, type OpenExam, type OriginFilter, type ResultItem, type Step } from './api';
import { AiNotice, DataTable, OriginBadge, originLabel, type Col, type Tr } from './components';
import type { ViewProps } from './library';
import { fmtClock, fmtDateTime, fmtGrade, fmtNum, formulaText, isAnswered } from './model';
import { Icon, useSplitter, type ConfirmSpec } from './ui';

type Row = ResultItem & { id: number };

export function ResultView({ r, t, locale }: { r: ExamResult; t: Tr; locale: string }) {
  const [sel, setSel] = useState<number | null>(0);
  const [detW, detHandle] = useSplitter(Math.round(Math.min(520, Math.max(300, window.innerWidth * 0.24))), 260, 800, 'after', 'openlearn.resultDetailWidth');
  useEffect(() => setSel(0), [r.id]);
  const rows: Row[] = useMemo(() => r.items.map((i) => ({ ...i, id: i.pos })), [r]);
  const cur = rows.find((x) => x.id === sel) ?? null;
  const cols: Col<Row>[] = [
    { key: 'n', label: '#', width: 44, num: true, render: (x) => x.pos + 1, sort: (x) => x.pos },
    { key: 'q', label: t('colQuestion'), render: (x) => x.prompt, title: (x) => x.prompt, sort: (x) => x.prompt },
    { key: 'yours', label: t('colYourAnswer'), width: 150, render: (x) => (x.answered ? x.response_display : <span className="ol-muted">{t('noAnswer')}</span>), title: (x) => x.response_display },
    { key: 'right', label: t('colCorrectAnswer'), width: 150, render: (x) => x.correct_display, title: (x) => x.correct_display },
    { key: 'pts', label: t('colPoints'), width: 76, num: true, render: (x) => `${fmtNum(x.awarded, locale)} / ${fmtNum(x.points, locale)}`, sort: (x) => x.awarded - x.points },
    { key: 'res', label: t('colResult'), width: 92, render: (x) => <span className={`ou-badge ${x.correct ? 'ou-ok' : 'ou-error'}`}>{x.correct ? t('right') : t('wrong')}</span>, sort: (x) => Number(x.correct) },
    { key: 'origin', label: t('colOrigin'), width: 124, render: (x) => <OriginBadge o={x.origin} t={t} locale={locale} short />, title: (x) => originLabel(x.origin, t, locale), sort: (x) => x.origin.kind },
  ];
  return (
    <div className="ol-result">
      <div className="ol-result-head" aria-label={t('result')}>
        <div className={`ol-grade ${r.passed ? 'ol-pass' : 'ol-fail'}`} data-grade={r.grade}>
          <span>{t('grade')}</span>
          <b>{fmtGrade(r.grade, r.step, locale)}</b>
        </div>
        <div className="ol-result-text">
          <div className="ol-result-line">
            <span className={`ou-badge ${r.passed ? 'ou-ok' : 'ou-error'}`}>{r.passed ? t('passed') : t('notPassed')}</span>
            <span>{t('pointsOf', { p: fmtNum(r.points, locale), m: fmtNum(r.max, locale) })}</span>
            <span>{t('correctOf', { c: r.items.filter((i) => i.correct).length, n: r.count })}</span>
            <span className="ol-muted">{fmtDateTime(r.finished, locale)} · {fmtClock(r.duration_ms)}</span>
          </div>
          <div className="ol-formula" aria-label={t('formula')}>
            <code>{t('gradeEq')} = {formulaText(r.points, r.max, r.raw, r.grade, r.step, locale)}</code>
            <span className="ol-muted">{t('formulaNote', { s: fmtNum(r.step, locale) })}</span>
          </div>
          {(r.timed_out || r.ai_items > 0 || r.count < r.requested) && (
            <div className="ol-result-notes">
              {r.timed_out && <span className="ou-badge ou-warn">{t('timedOut')}</span>}
              {r.ai_items > 0 && <span className="ol-ai-text"><span className="ou-badge ol-ai">{t('origin.aiShort')}</span> {t('aiItems', { n: r.ai_items, m: r.count })}</span>}
              {r.count < r.requested && <span className="ol-muted">{t('fewerDrawn', { n: r.count, m: r.requested })}</span>}
            </div>
          )}
        </div>
        <table className="ou-table ol-topic-table" aria-label={t('byTopic')}>
          <thead><tr><th>{t('colTopic')}</th><th className="ou-num">{t('colCorrect')}</th><th className="ou-num">{t('colPoints')}</th></tr></thead>
          <tbody>{r.topics.map((x) => <tr key={`${x.subject}/${x.topic}`}><td title={`${x.subject} / ${x.topic}`}>{x.topic}</td><td className="ou-num">{x.correct} / {x.count}</td><td className="ou-num">{fmtNum(x.points, locale)} / {fmtNum(x.max, locale)}</td></tr>)}</tbody>
        </table>
      </div>
      <div className="ol-split ol-result-body">
        <DataTable cols={cols} rows={rows} sel={sel} onSelect={setSel} label={t('resultItems')} empty={t('noMatches')} className="ol-result-table"
          rowClass={(x) => `${x.correct ? '' : 'ol-row-wrong'} ${x.origin.kind === 'ai' ? 'ol-row-ai' : ''}`} />
        <div {...detHandle} aria-label={t('resizeInspector')} />
        <aside className="ou-panel ol-inspector" style={{ flex: `0 0 ${detW}px` }} aria-label={t('itemDetails')}>
          <div className="ou-panel-head">{t('itemDetails')}</div>
          <div className="ou-panel-body">
            {cur && (
              <div className="ol-inspector-body">
                <AiNotice o={cur.origin} t={t} locale={locale} />
                <p className="ol-prompt">{cur.pos + 1}. {cur.prompt}</p>
                <div className="ou-props ol-props">
                  <span className="ou-key">{t('colYourAnswer')}</span><span className="ou-val">{cur.answered ? cur.response_display : t('noAnswer')}</span>
                  <span className="ou-key">{t('colCorrectAnswer')}</span><span className="ou-val">{cur.correct_display}</span>
                  <span className="ou-key">{t('colResult')}</span><span className="ou-val">{cur.correct ? t('right') : t('wrong')} ({fmtNum(cur.awarded, locale)} / {fmtNum(cur.points, locale)})</span>
                  <span className="ou-key">{t('subjectTopic')}</span><span className="ou-val">{cur.subject} / {cur.topic}</span>
                  <span className="ou-key">{t('origin')}</span><span className="ou-val">{originLabel(cur.origin, t, locale)}</span>
                  <span className="ou-key">{t('source')}</span><span className="ou-val">{cur.source || t('noSource')}</span>
                </div>
                <section className="ol-expl"><h4>{t('explanation')}</h4><p>{cur.explanation || <span className="ol-muted">{t('noExplanation')}</span>}</p></section>
              </div>
            )}
          </div>
        </aside>
      </div>
    </div>
  );
}

interface Running { exam: OpenExam; responses: Record<string, unknown>; idx: number }

export function ExamView(p: ViewProps & { confirm: (c: ConfirmSpec | null) => void; onSubmitted: () => void; resume: OpenExam | null }) {
  const { t, locale, settings } = p;
  const [subject, setSubject] = useState<number | null>(p.scope.subject_id);
  const [count, setCount] = useState(settings.examCount);
  const [limitOn, setLimitOn] = useState(settings.timeLimit !== null);
  const [minutes, setMinutes] = useState(settings.timeLimit ?? 30);
  const [step, setStep] = useState<Step>(settings.step);
  const [origin, setOrigin] = useState<OriginFilter>('all');
  const [weights, setWeights] = useState<Record<string, number>>({});
  const [plan, setPlan] = useState<ExamPlan | null>(null);
  const [run, setRun] = useState<Running | null>(null);
  const [result, setResult] = useState<ExamResult | null>(null);
  const [now, setNow] = useState(Date.now());
  const [busy, setBusy] = useState(false);
  const submitted = useRef(false);

  useEffect(() => { if (!run) setSubject(p.scope.subject_id); }, [p.scope.subject_id]);
  useEffect(() => { setCount(settings.examCount); setStep(settings.step); setLimitOn(settings.timeLimit !== null); if (settings.timeLimit) setMinutes(settings.timeLimit); }, [settings]);
  useEffect(() => { if (p.resume) { setRun({ exam: p.resume, responses: {}, idx: 0 }); setResult(null); submitted.current = false; } }, [p.resume]);

  const config: ExamConfig = { count, subject_id: subject, weights, origin, time_limit_min: limitOn ? minutes : null, step };
  useEffect(() => {
    if (!p.active || run) return;
    let live = true;
    const h = setTimeout(() => api.examPlan({ ...config, count: Math.max(1, Math.min(200, count || 1)) }).then((x) => live && setPlan(x), p.fail), 120);
    return () => { live = false; clearTimeout(h); };
  }, [p.active, subject, count, origin, JSON.stringify(weights), p.rev, run === null]);

  const deadline = run?.exam.time_limit_s ? run.exam.started + run.exam.time_limit_s * 1000 : null;
  useEffect(() => {
    if (!run || !deadline) return;
    const h = setInterval(() => setNow(Date.now()), 250);
    return () => clearInterval(h);
  }, [run?.exam.id, deadline]);

  const submit = async (r: Running) => {
    if (submitted.current) return;
    submitted.current = true;
    setBusy(true);
    try {
      const res = await api.examSubmit(r.exam.id, r.responses);
      setResult(res);
      setRun(null);
      p.onSubmitted();
    } catch (e) { submitted.current = false; p.fail(e); } finally { setBusy(false); }
  };
  useEffect(() => {
    if (run && deadline && now >= deadline) void submit(run);
  }, [now]);

  const start = async () => {
    setBusy(true);
    try {
      const e = await api.examStart(config);
      submitted.current = false;
      setRun({ exam: e, responses: {}, idx: 0 });
      setResult(null);
      setNow(Date.now());
    } catch (e) { p.fail(e); } finally { setBusy(false); }
  };

  if (run) {
    const qs = run.exam.questions;
    const cur = qs[run.idx];
    const answered = qs.filter((q) => isAnswered(q.answer.type, run.responses[String(q.pos)])).length;
    const left = deadline ? deadline - now : null;
    const go = (i: number) => setRun({ ...run, idx: Math.max(0, Math.min(qs.length - 1, i)) });
    const askSubmit = () => {
      const open = qs.length - answered;
      if (open === 0) { void submit(run); return; }
      p.confirm({ title: t('submitExam'), body: t('submitUnanswered', { n: open }), action: t('submit'), run: () => void submit(run) });
    };
    return (
      <div className="ol-viewcol" onKeyDown={(e) => {
        if (e.altKey && e.key === 'ArrowRight') { e.preventDefault(); go(run.idx + 1); }
        if (e.altKey && e.key === 'ArrowLeft') { e.preventDefault(); go(run.idx - 1); }
      }}>
        <div className="ol-viewhead">
          <div className="ol-viewtitle"><b>{t('examRunning')}</b><span>{t('answeredOf', { a: answered, n: qs.length })}</span></div>
          <span className="ou-grow" />
          {left !== null && <span className={`ol-timer ${left < 60000 ? 'ol-timer-low' : ''}`} role="timer" aria-label={t('timeLeft')}><Icon name="clock" />{t('timeLeft')} {fmtClock(left)}</span>}
          <button className="ou-btn ou-primary" disabled={busy} onClick={askSubmit}><Icon name="check" />{t('submit')}</button>
        </div>
        <div className="ol-exam">
          <nav className="ol-qnav" aria-label={t('questions')}>
            {qs.map((q, i) => (
              <button key={q.pos} aria-current={i === run.idx ? 'step' : undefined} className={isAnswered(q.answer.type, run.responses[String(q.pos)]) ? 'ol-done' : ''}
                title={q.origin.kind === 'ai' ? `${i + 1} · ${t('origin.aiShort')}` : String(i + 1)} onClick={() => go(i)}>
                {i + 1}{q.origin.kind === 'ai' && <span className="ol-ai-dot" aria-hidden="true" />}
              </button>
            ))}
          </nav>
          <div className="ou-panel-body ol-pad">
            <article className="ol-card" aria-label={t('question')}>
              <div className="ol-card-meta">
                <span>{t('questionOf', { i: run.idx + 1, n: qs.length })}</span>
                <span>{cur.subject} / {cur.topic}</span>
                <span>{t('pointsN', { n: fmtNum(cur.points, locale) })}</span>
                <span className="ou-grow" />
                <OriginBadge o={cur.origin} t={t} locale={locale} short />
              </div>
              <AiNotice o={cur.origin} t={t} locale={locale} />
              <p className="ol-prompt ol-prompt-lg">{cur.prompt}</p>
              <AnswerInput q={cur} value={run.responses[String(cur.pos)] ?? null} t={t}
                onChange={(v) => setRun((r) => r && { ...r, responses: { ...r.responses, [String(cur.pos)]: v } })}
                onEnter={() => go(run.idx + 1)} />
              <div className="ol-actions">
                <button className="ou-btn" disabled={run.idx === 0} onClick={() => go(run.idx - 1)}>{t('previous')}<kbd>Alt+←</kbd></button>
                <button className="ou-btn" disabled={run.idx === qs.length - 1} onClick={() => go(run.idx + 1)}>{t('next')}<kbd>Alt+→</kbd></button>
                <span className="ou-grow" />
                <span className="ol-muted">{t('noFeedback')}</span>
              </div>
            </article>
          </div>
        </div>
      </div>
    );
  }

  const drawn = plan?.drawn ?? 0;
  return (
    <div className="ol-viewcol">
      <div className="ol-viewhead">
        <div className="ol-viewtitle"><b>{result ? t('examResult') : t('view.exam')}</b><span>{result ? fmtDateTime(result.finished, locale) : t('examSetup')}</span></div>
        <span className="ou-grow" />
        {result && <button className="ou-btn" onClick={() => setResult(null)}><Icon name="undo" />{t('newExam')}</button>}
        {!result && <button className="ou-btn ou-primary" disabled={busy || !drawn} onClick={() => void start()}><Icon name="play" />{t('startExam')}</button>}
      </div>
      {result ? <ResultView r={result} t={t} locale={locale} /> : (
        <div className="ou-panel-body ol-pad">
          <div className="ol-setup">
            <div className="ou-props ol-props ol-form" aria-label={t('examSetup')}>
              <div className="ou-group">{t('examSetup')}</div>
              <label className="ou-key" htmlFor="ex-subject">{t('subject')}</label>
              <span className="ou-val"><select id="ex-subject" className="ou-select" value={subject ?? ''} onChange={(e) => { setSubject(e.target.value ? Number(e.target.value) : null); setWeights({}); }}>
                <option value="">{t('allSubjects')}</option>
                {p.tree.map((s) => <option key={s.id} value={s.id}>{s.name}</option>)}
              </select></span>
              <label className="ou-key" htmlFor="ex-count">{t('questionCount')}</label>
              <span className="ou-val"><input id="ex-count" className="ou-input ol-num-input" type="number" min={1} max={200} value={count} onChange={(e) => setCount(Math.round(Number(e.target.value) || 0))} /></span>
              <label className="ou-key" htmlFor="ex-limit">{t('timeLimit')}</label>
              <span className="ou-val ol-row-inline">
                <label className="ou-check"><input id="ex-limit" type="checkbox" checked={limitOn} onChange={(e) => setLimitOn(e.target.checked)} />{t('limitOn')}</label>
                <input className="ou-input ol-num-input" type="number" min={1} max={600} aria-label={t('minutes')} disabled={!limitOn} value={minutes} onChange={(e) => setMinutes(Math.max(1, Math.min(600, Math.round(Number(e.target.value) || 1))))} />
                <span className="ol-muted">{t('minutes')}</span>
              </span>
              <label className="ou-key" htmlFor="ex-step">{t('rounding')}</label>
              <span className="ou-val"><select id="ex-step" className="ou-select" value={step} onChange={(e) => setStep(Number(e.target.value) as Step)}>
                {[0.5, 0.25, 0.1].map((s) => <option key={s} value={s}>{fmtNum(s, locale)}</option>)}
              </select></span>
              <label className="ou-key" htmlFor="ex-origin">{t('origin')}</label>
              <span className="ou-val"><select id="ex-origin" className="ou-select" value={origin} onChange={(e) => setOrigin(e.target.value as OriginFilter)}>
                {(['all', 'not_ai', 'ai', 'user', 'imported'] as const).map((o) => <option key={o} value={o}>{t(`originFilter.${o}`)}</option>)}
              </select></span>
            </div>
            <section className="ol-weights" aria-label={t('topicWeights')}>
              <div className="ol-weights-head"><b>{t('topicWeights')}</b><span className="ol-muted">{t('weightsHint')}</span>
                <span className="ou-grow" /><button className="ou-btn ou-ghost" disabled={!Object.keys(weights).length} onClick={() => setWeights({})}>{t('resetWeights')}</button></div>
              <table className="ou-table ol-weights-table">
                <colgroup><col /><col style={{ width: 96 }} /><col style={{ width: 110 }} /><col style={{ width: 90 }} /></colgroup>
                <thead><tr><th>{t('colTopic')}</th><th className="ou-num">{t('available')}</th><th className="ou-num">{t('weight')}</th><th className="ou-num">{t('drawn')}</th></tr></thead>
                <tbody>
                  {plan?.topics.map((x) => (
                    <tr key={x.topic_id} className={x.weight === 0 ? 'ol-off' : undefined}>
                      <td title={x.name}>{x.name}</td>
                      <td className="ou-num">{x.available}</td>
                      <td className="ou-num"><input className="ou-input ol-weight" type="number" min={0} max={100} step={0.5} aria-label={`${t('weight')} ${x.name}`} value={weights[String(x.topic_id)] ?? x.weight}
                        onChange={(e) => setWeights((w) => ({ ...w, [String(x.topic_id)]: Math.max(0, Math.min(100, Number(e.target.value) || 0)) }))} /></td>
                      <td className="ou-num">{x.drawn}</td>
                    </tr>
                  ))}
                  {plan && !plan.topics.length && <tr><td colSpan={4} className="ol-muted">{t('noTopicsYet')}</td></tr>}
                </tbody>
                {plan && <tfoot><tr><td>{t('total')}</td><td className="ou-num">{plan.topics.filter((x) => x.weight > 0).reduce((a, x) => a + x.available, 0)}</td><td /><td className="ou-num" data-k="drawn">{drawn}</td></tr></tfoot>}
              </table>
              {plan && drawn > 0 && drawn < count && <div className="ou-inline-msg ol-msg" role="status"><Icon name="alert" /><span>{t('fewerAvailable', { n: drawn, m: count })}</span></div>}
              {plan && drawn === 0 && <div className="ou-inline-msg ou-error ol-msg" role="status"><Icon name="alert" /><span>{t('nothingToDraw')}</span></div>}
            </section>
            <section className="ol-help">
              <h4>{t('gradingTitle')}</h4>
              <p><code>{t('gradeEq')} = 1 + 5 × {t('points')} / {t('maxPoints')}</code></p>
              <p className="ol-muted">{t('gradingText', { s: fmtNum(step, locale) })}</p>
            </section>
          </div>
        </div>
      )}
    </div>
  );
}

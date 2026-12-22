import { memo, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { AnswerInput } from './answer';
import { api, type ExamConfig, type ExamPlan, type ExamResult, type Kind, type OpenExam, type OriginFilter, type ResultItem, type Step } from './api';
import { AiNotice, DataTable, OriginBadge, originLabel, type Col, type Tr } from './components';
import type { ViewProps } from './library';
import { Rich } from './math';
import { QImages, RefLine } from './media';
import { choiceLetter, fmtClock, fmtDateTime, fmtGrade, fmtNum, fmtTime, formulaText, isAnswered, shownOrder } from './model';
import { Icon, useSplitter, type ConfirmSpec } from './ui';

type Row = ResultItem & { id: number };

const verdict = (x: ResultItem) => (x.correct ? { key: 'right', cls: 'ou-ok', rank: 2 } as const : x.awarded > 0 ? { key: 'partly', cls: 'ou-warn', rank: 1 } as const : { key: 'wrong', cls: 'ou-error', rank: 0 } as const);

function ShownChoices({ x, t }: { x: ResultItem; t: Tr }) {
  const { choices } = x.answer;
  if (!choices) return null;
  const ticked = (i: number) => (Array.isArray(x.response) ? x.response.includes(i) : x.response === i);
  return (
    <ol className="ol-choices-view" aria-label={t('choices')}>
      {shownOrder(choices.length, x.order).map((i, at) => {
        const ok = !!x.correct_choices?.includes(i);
        return (
          <li key={i} className={ok ? 'ol-correct' : ticked(i) ? 'ol-incorrect' : undefined}>
            <span className="ol-letter">{choiceLetter(at)}</span><span><Rich text={choices[i]} /></span>
            {ticked(i) && <span className="ou-badge" data-k="ticked">{t('colYourAnswer')}</span>}
            {ok && <span className="ou-badge ou-ok">{t('correctAnswer')}</span>}
          </li>
        );
      })}
    </ol>
  );
}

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
    { key: 'res', label: t('colResult'), width: 92, render: (x) => <span className={`ou-badge ${verdict(x).cls}`}>{t(verdict(x).key)}</span>, sort: (x) => verdict(x).rank },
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
            <span className="ol-muted" title={t('timeUsedTip')}>{fmtDateTime(r.finished, locale)} · {fmtClock(r.duration_ms)}</span>
            {r.weighted && <span className="ou-badge" title={t('factorText')}>{t('weightedScore')}</span>}
            {r.partial && <span className="ou-badge" data-k="partial" title={t('partialText')}>{t('partialPoints')}</span>}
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
                <p className="ol-prompt">{cur.pos + 1}. <Rich text={cur.prompt} /></p>
                <QImages images={cur.images} t={t} small />
                <ShownChoices x={cur} t={t} />
                <div className="ou-props ol-props">
                  <span className="ou-key">{t('colYourAnswer')}</span><span className="ou-val">{cur.answered ? cur.response_display : t('noAnswer')}</span>
                  <span className="ou-key">{t('colCorrectAnswer')}</span><span className="ou-val">{cur.correct_display}</span>
                  <span className="ou-key">{t('colResult')}</span><span className="ou-val">{t(verdict(cur).key)} ({fmtNum(cur.awarded, locale)} / {fmtNum(cur.points, locale)})</span>
                  <span className="ou-key">{t('subjectTopic')}</span><span className="ou-val">{cur.subject} / {cur.topic}</span>
                  <span className="ou-key">{t('origin')}</span><span className="ou-val">{originLabel(cur.origin, t, locale)}</span>
                  <span className="ou-key">{t('source')}</span><span className="ou-val">{cur.source || t('noSource')}</span>
                  {cur.reference && <><span className="ou-key">{t('sourceDocument')}</span><span className="ou-val"><RefLine r={cur.reference} t={t} /></span></>}
                  {cur.factor !== 1 && <><span className="ou-key">{t('factor')}</span><span className="ou-val">× {fmtNum(cur.factor, locale)}</span></>}
                  <span className="ou-key">{t('timeOnQuestion')}</span><span className="ou-val">{cur.ms === null ? <span className="ol-muted">{t('notMeasured')}</span> : fmtClock(cur.ms)}</span>
                </div>
                <section className="ol-expl"><h4>{t('explanation')}</h4><p>{cur.explanation ? <Rich text={cur.explanation} /> : <span className="ol-muted">{t('noExplanation')}</span>}</p></section>
              </div>
            )}
          </div>
        </aside>
      </div>
    </div>
  );
}

type SaveState = 'saved' | 'saving' | 'error';

interface Running { exam: OpenExam; idx: number; local: Record<string, unknown>; saved: Record<string, unknown> }

const same = (a: unknown, b: unknown) => JSON.stringify(a ?? null) === JSON.stringify(b ?? null);

const ExamAnswer = memo(AnswerInput);

export function ExamView(p: ViewProps & { confirm: (c: ConfirmSpec | null) => void; onSubmitted: () => void; resume: OpenExam | null; onAbandon: (id: number) => void }) {
  const { t, locale, settings } = p;
  const [subject, setSubject] = useState<number | null>(p.scope.subject_id);
  const [count, setCount] = useState(settings.examCount);
  const [limitOn, setLimitOn] = useState(settings.timeLimit !== null);
  const [minutes, setMinutes] = useState(settings.timeLimit ?? 30);
  const [step, setStep] = useState<Step>(settings.step);
  const [origin, setOrigin] = useState<OriginFilter>('all');
  const [weights, setWeights] = useState<Record<string, number>>({});
  const [partial, setPartial] = useState(false);
  const [factors, setFactors] = useState<Record<string, number>>({});
  const [excluded, setExcluded] = useState<number[]>([]);
  const [plan, setPlan] = useState<ExamPlan | null>(null);
  const [run, setRun] = useState<Running | null>(null);
  const [result, setResult] = useState<ExamResult | null>(null);
  const [active, setActive] = useState<{ base: number; at: number }>({ base: 0, at: performance.now() });
  const [, setFrame] = useState(0);
  const [busy, setBusy] = useState(false);
  const [save, setSave] = useState<{ state: SaveState; error?: string; at?: number }>({ state: 'saved' });
  const submitted = useRef(false);
  const queue = useRef<{ exam: number; pending: Map<number, unknown>; inflight: boolean; waiters: (() => void)[] }>({ exam: 0, pending: new Map(), inflight: false, waiters: [] });
  const runRef = useRef<Running | null>(null);
  runRef.current = run;
  const shown = useRef<Running | null>(null);
  useLayoutEffect(() => { shown.current = run; });
  const pumpRef = useRef<() => void>(() => undefined);
  const goRef = useRef<(i: number) => void>(() => undefined);
  const answerShown = useCallback((v: unknown) => {
    const r = shown.current;
    if (!r) return;
    const cur = r.exam.questions[r.idx];
    const pos = cur.pos!;
    setRun((x) => x && x.exam.id === r.exam.id ? { ...x, local: { ...x.local, [String(pos)]: v } } : x);
    queue.current.pending.set(pos, isAnswered(cur.answer.type, v) ? v : null);
    pumpRef.current();
  }, []);
  const nextShown = useCallback(() => { const r = shown.current; if (r) goRef.current(r.idx + 1); }, []);

  useEffect(() => { if (!run) setSubject(p.scope.subject_id); }, [p.scope.subject_id]);
  useEffect(() => { setCount(settings.examCount); setStep(settings.step); setLimitOn(settings.timeLimit !== null); if (settings.timeLimit) setMinutes(settings.timeLimit); }, [settings]);

  const open = (e: OpenExam) => {
    queue.current = { exam: e.id, pending: new Map(), inflight: false, waiters: [] };
    submitted.current = false;
    setRun({ exam: e, idx: Math.max(0, Math.min(e.questions.length - 1, e.current_pos ?? 0)), local: { ...e.responses }, saved: { ...e.responses } });
    setActive({ base: e.active_ms ?? 0, at: performance.now() });
    setSave({ state: 'saved' });
    setResult(null);
  };
  useEffect(() => { if (p.resume) open(p.resume); }, [p.resume]);

  const topicIds = plan ? plan.topics.map((x) => x.topic_id).filter((id) => !excluded.includes(id)) : null;
  const config: ExamConfig = {
    count, subject_id: subject, weights, origin, time_limit_min: limitOn ? minutes : null, step,
    topic_ids: excluded.length && plan ? topicIds : null, factors, partial,
  };
  useEffect(() => {
    if (!p.active || run) return;
    let live = true;
    const h = setTimeout(() => api.examPlan({ ...config, topic_ids: null, count: Math.max(1, Math.min(200, count || 1)) }).then((x) => live && setPlan(x), p.fail), 120);
    return () => { live = false; clearTimeout(h); };
  }, [p.active, subject, count, origin, JSON.stringify(weights), p.rev, run === null]);

  const pump = () => {
    const q = queue.current;
    if (q.inflight) return;
    const next = q.pending.entries().next();
    if (next.done) {
      setSave((s) => (s.state === 'error' ? s : { state: 'saved', at: s.at }));
      q.waiters.splice(0).forEach((w) => w());
      return;
    }
    const [pos, value] = next.value;
    q.pending.delete(pos);
    q.inflight = true;
    setSave((s) => ({ state: 'saving', at: s.at }));
    const exam = q.exam;
    const view = runRef.current?.idx ?? pos;
    let ok = false;
    api.examAnswer(exam, pos, value, view).then((r) => {
      if (queue.current.exam !== exam) return;
      ok = true;
      setRun((cur) => cur && cur.exam.id === exam ? { ...cur, saved: { ...cur.saved, [String(pos)]: r.response ?? undefined } } : cur);
      setActive({ base: r.active_ms, at: performance.now() });
      setSave({ state: 'saved', at: r.saved_at });
    }, (e) => {
      if (queue.current.exam !== exam) return;
      if (!queue.current.pending.has(pos)) queue.current.pending.set(pos, value);
      setSave({ state: 'error', error: p.errText(e) });
      queue.current.waiters.splice(0).forEach((w) => w());
    }).finally(() => {
      if (queue.current.exam !== exam) return;
      queue.current.inflight = false;
      if (ok) pump();
    });
  };
  pumpRef.current = pump;
  const retry = () => { setSave({ state: 'saving' }); pump(); };
  const flush = () => new Promise<boolean>((resolve) => {
    const q = queue.current;
    if (!q.inflight && !q.pending.size) { resolve(true); return; }
    q.waiters.push(() => resolve(!queue.current.pending.size && !queue.current.inflight));
    if (!q.inflight) pump();
  });

  const limitMs = run?.exam.time_limit_s ? run.exam.time_limit_s * 1000 : null;
  const activeNow = active.base + (performance.now() - active.at);
  const left = limitMs !== null ? limitMs - activeNow : null;

  useEffect(() => {
    if (!run) return;
    const id = run.exam.id;
    const frame = setInterval(() => setFrame((n) => n + 1), 250);
    const beat = setInterval(() => {
      api.examTick(id, runRef.current?.idx ?? 0).then((k) => { if (k.state === 'in_progress') setActive({ base: k.active_ms, at: performance.now() }); }, () => undefined);
    }, 5000);
    return () => { clearInterval(frame); clearInterval(beat); };
  }, [run?.exam.id]);

  const submit = async (r: Running) => {
    if (submitted.current) return;
    submitted.current = true;
    setBusy(true);
    try {
      if (!(await flush())) throw new Error(t('notSavedYet'));
      const res = await api.examSubmit(r.exam.id);
      queue.current = { exam: 0, pending: new Map(), inflight: false, waiters: [] };
      setResult(res);
      setRun(null);
      p.onSubmitted();
    } catch (e) { submitted.current = false; p.fail(e); } finally { setBusy(false); }
  };
  useEffect(() => {
    if (run && left !== null && left <= 0) void submit(run);
  });

  const start = async () => {
    setBusy(true);
    try {
      const e = await api.examStart(config);
      open(e as OpenExam);
    } catch (e) { p.fail(e); } finally { setBusy(false); }
  };

  if (run) {
    const qs = run.exam.questions;
    const cur = qs[run.idx];
    const key = String(cur.pos);
    const answered = qs.filter((q) => isAnswered(q.answer.type, run.saved[String(q.pos)])).length;
    const go = (i: number) => {
      const idx = Math.max(0, Math.min(qs.length - 1, i));
      if (idx === run.idx) return;
      setRun((r) => (r ? { ...r, idx } : r));
      void api.examTick(run.exam.id, idx).then((k) => { if (k.state === 'in_progress') setActive({ base: k.active_ms, at: performance.now() }); }, () => undefined);
    };
    goRef.current = go;
    const askSubmit = () => {
      const missing = qs.length - answered;
      if (missing === 0) { void submit(run); return; }
      p.confirm({ title: t('submitExam'), body: t('submitUnanswered', { n: missing }), action: t('submit'), run: () => void submit(run) });
    };
    const askAbandon = () => p.confirm({
      title: t('abandonExam'), body: t('abandonBody'), action: t('abandon'), danger: true,
      run: () => {
        void flush().then(() => api.examAbandon(run.exam.id)).then(() => {
          queue.current = { exam: 0, pending: new Map(), inflight: false, waiters: [] };
          setRun(null);
          p.onAbandon(run.exam.id);
        }, p.fail);
      },
    });
    const unsaved = (q: { pos?: number; answer: { type: Kind } }) => {
      const k = String(q.pos);
      return !same(isAnswered(q.answer.type, run.local[k]) ? run.local[k] : null, isAnswered(q.answer.type, run.saved[k]) ? run.saved[k] : null);
    };
    return (
      <div className="ol-viewcol" onKeyDown={(e) => {
        if (e.altKey && e.key === 'ArrowRight') { e.preventDefault(); go(run.idx + 1); }
        if (e.altKey && e.key === 'ArrowLeft') { e.preventDefault(); go(run.idx - 1); }
      }}>
        <div className="ol-viewhead">
          <div className="ol-viewtitle"><b>{t('examRunning')}</b><span data-k="answered">{t('answeredOf', { a: answered, n: qs.length })}</span></div>
          <span className={`ol-save ol-save-${save.state}`} data-save={save.state} role="status" aria-live="polite" title={save.error}>
            <Icon name={save.state === 'error' ? 'alert' : save.state === 'saving' ? 'refresh' : 'check'} />
            {save.state === 'saving' ? t('saving') : save.state === 'error' ? t('saveFailed') : save.at ? t('savedAt', { time: fmtTime(save.at, locale) }) : t('allSaved')}
            {save.state === 'error' && <button className="ou-btn ou-ghost" onClick={retry}>{t('retry')}</button>}
          </span>
          <span className="ou-grow" />
          <span className="ol-muted" title={t('timeUsedTip')}>{t('timeUsed')} {fmtClock(activeNow)}</span>
          {left !== null && <span className={`ol-timer ${left < 60000 ? 'ol-timer-low' : ''}`} role="timer" aria-label={t('timeLeft')}><Icon name="clock" />{t('timeLeft')} {fmtClock(left)}</span>}
          <button className="ou-btn" disabled={busy} onClick={askAbandon}><Icon name="stop" />{t('abandon')}</button>
          <button className="ou-btn ou-primary" disabled={busy} onClick={askSubmit}><Icon name="check" />{t('submit')}</button>
        </div>
        <div className="ol-exam">
          <nav className="ol-qnav" aria-label={t('questions')}>
            {qs.map((q, i) => (
              <button key={q.pos} aria-current={i === run.idx ? 'step' : undefined}
                className={`${isAnswered(q.answer.type, run.saved[String(q.pos)]) ? 'ol-done' : ''} ${unsaved(q) ? 'ol-unsaved' : ''}`}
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
                <span>{t('pointsN', { n: fmtNum(cur.points * (cur.factor ?? 1), locale) })}{cur.factor && cur.factor !== 1 ? ` (× ${fmtNum(cur.factor, locale)})` : ''}</span>
                {run.exam.partial && cur.answer.type === 'multiple' && <span className="ou-badge" title={t('partialText')}>{t('partialPoints')}</span>}
                <span className="ou-grow" />
                <OriginBadge o={cur.origin} t={t} locale={locale} short />
              </div>
              <AiNotice o={cur.origin} t={t} locale={locale} />
              <p className="ol-prompt ol-prompt-lg"><Rich text={cur.prompt} /></p>
              <QImages images={cur.images} t={t} />
              <ExamAnswer q={cur} value={run.local[key] ?? null} t={t} onChange={answerShown} onEnter={nextShown} />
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
  const included = (id: number) => !excluded.includes(id);
  const allTopics = plan?.topics ?? [];
  return (
    <div className="ol-viewcol">
      <div className="ol-viewhead">
        <div className="ol-viewtitle"><b>{result ? t('examResult') : t('view.exam')}</b><span>{result ? fmtDateTime(result.finished, locale) : t('examSetup')}</span></div>
        <span className="ou-grow" />
        {result && <button className="ou-btn" onClick={() => setResult(null)}><Icon name="undo" />{t('newExam')}</button>}
        {!result && <button className="ou-btn ou-primary" disabled={busy || count < 1 || !drawn || (!!plan && allTopics.length > 0 && allTopics.every((x) => !included(x.topic_id)))} onClick={() => void start()}><Icon name="play" />{t('startExam')}</button>}
      </div>
      {result ? <ResultView r={result} t={t} locale={locale} /> : (
        <div className="ou-panel-body ol-pad">
          <div className="ol-setup">
            <div className="ou-props ol-props ol-form" aria-label={t('examSetup')}>
              <div className="ou-group">{t('examSetup')}</div>
              <label className="ou-key" htmlFor="ex-subject">{t('subject')}</label>
              <span className="ou-val"><select id="ex-subject" className="ou-select" value={subject ?? ''} onChange={(e) => { setSubject(e.target.value ? Number(e.target.value) : null); setWeights({}); setFactors({}); setExcluded([]); }}>
                <option value="">{t('allSubjects')}</option>
                {p.tree.map((s) => <option key={s.id} value={s.id}>{s.name}</option>)}
              </select></span>
              <label className="ou-key" htmlFor="ex-count">{t('questionCount')}</label>
              <span className="ou-val"><input id="ex-count" className="ou-input ol-num-input" type="number" min={1} max={200} value={count || ''} onChange={(e) => setCount(Math.round(Number(e.target.value) || 0))} /></span>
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
              <label className="ou-key" htmlFor="ex-partial">{t('partialPoints')}</label>
              <span className="ou-val"><label className="ou-check" title={t('partialText')}><input id="ex-partial" type="checkbox" checked={partial} onChange={(e) => setPartial(e.target.checked)} />{t('partialOn')}</label></span>
              <label className="ou-key" htmlFor="ex-origin">{t('origin')}</label>
              <span className="ou-val"><select id="ex-origin" className="ou-select" value={origin} onChange={(e) => setOrigin(e.target.value as OriginFilter)}>
                {(['all', 'not_ai', 'ai', 'user', 'imported'] as const).map((o) => <option key={o} value={o}>{t(`originFilter.${o}`)}</option>)}
              </select></span>
              <span className="ou-key">{t('timerRule')}</span>
              <span className="ou-val ol-muted ol-wrap">{t('timerRuleText')}</span>
            </div>
            <section className="ol-weights" aria-label={t('topicWeights')}>
              <div className="ol-weights-head"><b>{t('topicWeights')}</b><span className="ol-muted">{t('weightsHint')}</span>
                <span className="ou-grow" />
                <button className="ou-btn ou-ghost" disabled={!excluded.length} onClick={() => setExcluded([])}>{t('allTopics')}</button>
                <button className="ou-btn ou-ghost" disabled={!Object.keys(weights).length && !Object.keys(factors).length} onClick={() => { setWeights({}); setFactors({}); }}>{t('resetWeights')}</button></div>
              <table className="ou-table ol-weights-table">
                <colgroup><col style={{ width: 40 }} /><col /><col style={{ width: 90 }} /><col style={{ width: 100 }} /><col style={{ width: 110 }} /><col style={{ width: 80 }} /></colgroup>
                <thead><tr><th aria-label={t('include')} /><th>{t('colTopic')}</th><th className="ou-num">{t('available')}</th><th className="ou-num">{t('weight')}</th><th className="ou-num" title={t('factorHint')}>{t('factor')}</th><th className="ou-num">{t('drawn')}</th></tr></thead>
                <tbody>
                  {allTopics.map((x) => {
                    const on = included(x.topic_id);
                    const drawnHere = on ? x.drawn : 0;
                    return (
                      <tr key={x.topic_id} className={x.weight === 0 || !on ? 'ol-off' : undefined} data-topic-id={x.topic_id}>
                        <td><input type="checkbox" aria-label={`${t('include')} ${x.name}`} checked={on} onChange={(e) => setExcluded((l) => (e.target.checked ? l.filter((y) => y !== x.topic_id) : [...l, x.topic_id]))} /></td>
                        <td title={x.name}>{x.name}</td>
                        <td className="ou-num">{x.available}</td>
                        <td className="ou-num"><input className="ou-input ol-weight" type="number" min={0} max={100} step={0.5} aria-label={`${t('weight')} ${x.name}`} value={weights[String(x.topic_id)] ?? x.weight} disabled={!on}
                          onChange={(e) => setWeights((w) => ({ ...w, [String(x.topic_id)]: Math.max(0, Math.min(100, Number(e.target.value) || 0)) }))} /></td>
                        <td className="ou-num"><input className="ou-input ol-weight" type="number" min={0.1} max={10} step={0.1} aria-label={`${t('factor')} ${x.name}`} value={factors[String(x.topic_id)] ?? x.factor} disabled={!on}
                          onChange={(e) => setFactors((w) => ({ ...w, [String(x.topic_id)]: Math.max(0.1, Math.min(10, Number(e.target.value) || 1)) }))} /></td>
                        <td className="ou-num">{excluded.length ? '–' : drawnHere}</td>
                      </tr>
                    );
                  })}
                  {plan && !allTopics.length && <tr><td colSpan={6} className="ol-muted">{t('noTopicsYet')}</td></tr>}
                </tbody>
                {plan && <tfoot><tr><td /><td>{t('total')}</td><td className="ou-num">{allTopics.filter((x) => x.weight > 0 && included(x.topic_id)).reduce((a, x) => a + x.available, 0)}</td><td /><td /><td className="ou-num" data-k="drawn">{excluded.length ? '–' : drawn}</td></tr></tfoot>}
              </table>
              {excluded.length > 0 && <div className="ou-inline-msg ol-msg" role="status"><Icon name="filter" /><span>{t('topicsChosen', { n: allTopics.length - excluded.length, m: allTopics.length })}</span></div>}
              {plan && !excluded.length && drawn > 0 && drawn < count && <div className="ou-inline-msg ol-msg" role="status"><Icon name="alert" /><span>{t('fewerAvailable', { n: drawn, m: count })}</span></div>}
              {plan && drawn === 0 && <div className="ou-inline-msg ou-error ol-msg" role="status"><Icon name="alert" /><span>{t('nothingToDraw')}</span></div>}
            </section>
            <section className="ol-help">
              <h4>{t('gradingTitle')}</h4>
              <p><code>{t('gradeEq')} = 1 + 5 × {t('points')} / {t('maxPoints')}</code></p>
              <p className="ol-muted">{t('gradingText', { s: fmtNum(step, locale) })} {t(partial ? 'partialText' : 'allOrNothing')}</p>
              <p className="ol-muted">{t('factorText')}</p>
            </section>
          </div>
        </div>
      )}
    </div>
  );
}

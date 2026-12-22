import { useEffect, useMemo, useState } from 'react';
import { api, type Stats, type TopicStats, type Week } from './api';
import { DataTable, type Col, type Tr } from './components';
import type { ViewProps } from './library';
import { fmtDate, fmtGrade, fmtNum, fmtPct, fmtSeconds } from './model';
import { Icon } from './ui';

type Row = TopicStats & { id: number };

export function Trend({ weeks, t, locale, wide }: { weeks: Week[]; t: Tr; locale: string; wide?: boolean }) {
  const w = wide ? 240 : 96;
  const h = wide ? 48 : 18;
  const n = weeks.length;
  if (!weeks.some((x) => x.answers > 0)) return <span className="ol-muted" title={t('noAnswersYet')}>–</span>;
  const bw = w / Math.max(1, n);
  const tip = weeks.filter((x) => x.answers > 0).map((x) => `${fmtDate(x.start, locale)}: ${fmtPct(x.rate, locale)} (${x.correct}/${x.answers})`).join('\n');
  return (
    <svg className={`ol-trend ${wide ? 'ol-trend-wide' : ''}`} width={w} height={h} viewBox={`0 0 ${w} ${h}`} role="img" aria-label={t('trendLabel', { n })}>
      <title>{tip}</title>
      <line x1={0} x2={w} y1={h - 0.5} y2={h - 0.5} className="ol-trend-base" />
      {weeks.map((x, i) => x.answers > 0 && (
        <rect key={x.start} x={i * bw + 1} width={Math.max(1, bw - 2)} y={h - Math.max(1.5, (x.rate ?? 0) * (h - 1))} height={Math.max(1.5, (x.rate ?? 0) * (h - 1))}
          className={(x.rate ?? 0) < 0.7 ? 'ol-trend-low' : 'ol-trend-ok'} />
      ))}
    </svg>
  );
}

function TopicDetail({ x, s, t, locale }: { x: TopicStats; s: Stats; t: Tr; locale: string }) {
  const dash = (v: string | null) => v ?? <span className="ol-muted">{t('noAnswersYet')}</span>;
  return (
    <div className="ol-topic-detail" data-k="topic-detail">
      <div className="ou-props ol-props">
        <div className="ou-group">{x.subject} / {x.topic}</div>
        <span className="ou-key">{t('colQuestions')}</span><span className="ou-val">{t('questionsDetail', { n: x.questions, ai: x.ai, new: x.new })}</span>
        <span className="ou-key">{t('colDue')}</span><span className="ou-val">{x.due}</span>
        {s.scheduler === 'fsrs'
          ? <><span className="ou-key">{t('recallAvg')}</span><span className="ou-val">{x.recall === null ? <span className="ol-muted">{t('notPractised')}</span> : fmtPct(x.recall, locale)}</span></>
          : <><span className="ou-key">{t('colBoxes')}</span><span className="ou-val ol-mono" title={t('boxesTip')}>{x.boxes.join(' · ')}</span></>}
        <span className="ou-key">{t('colPractice')}</span><span className="ou-val">{x.practice ? `${fmtPct(x.practice_rate, locale)} (${x.practice})` : dash(null)}</span>
        <span className="ou-key">{t('colExam')}</span><span className="ou-val">{x.exam ? `${fmtPct(x.exam_rate, locale)} (${x.exam})` : dash(null)}</span>
        <span className="ou-key">{t('colAvgTime')}</span><span className="ou-val">{x.avg_ms === null ? <span className="ol-muted">{t('notMeasured')}</span> : `${fmtSeconds(x.avg_ms, locale)} (${t('timedN', { n: x.timed_answers })})`}</span>
        <span className="ou-key">{t('openMistakes')}</span><span className="ou-val">{x.mistakes}</span>
        <span className="ou-key">{t('examWeight')}</span><span className="ou-val">{fmtNum(x.weight, locale)}</span>
        <span className="ou-key">{t('scoreFactor')}</span><span className="ou-val">{fmtNum(x.factor, locale)}</span>
      </div>
      <h4>{t('weeklyAccuracy')}</h4>
      <Trend weeks={x.weeks} t={t} locale={locale} wide />
      <table className="ou-table ol-weeks">
        <thead><tr><th>{t('weekOf')}</th><th className="ou-num">{t('colAnswers')}</th><th className="ou-num">{t('colAccuracy')}</th></tr></thead>
        <tbody>
          {x.weeks.filter((w) => w.answers > 0).reverse().map((w) => (
            <tr key={w.start}><td>{fmtDate(w.start, locale)}</td><td className="ou-num">{w.answers}</td><td className="ou-num">{fmtPct(w.rate, locale)}</td></tr>
          ))}
          {!x.weeks.some((w) => w.answers > 0) && <tr><td colSpan={3} className="ol-muted">{t('noAnswers12w')}</td></tr>}
        </tbody>
      </table>
    </div>
  );
}

export function StatsView(p: ViewProps & { onPractise: (subject_id: number, topic_id: number) => void }) {
  const { t, locale } = p;
  const [s, setS] = useState<Stats | null>(null);
  const [sel, setSel] = useState<number | null>(null);
  useEffect(() => { if (p.active) api.stats().then(setS, p.fail); }, [p.active, p.rev]);

  const rows: Row[] = useMemo(() => (s?.topics ?? []).map((x) => ({ ...x, id: x.topic_id })), [s]);
  const cur = rows.find((r) => r.id === sel) ?? null;
  const cols: Col<Row>[] = useMemo(() => [
    { key: 'topic', label: t('colTopic'), render: (x) => <>{x.topic} <span className="ol-muted">· {x.subject}</span></>, title: (x) => `${x.subject} / ${x.topic}`, sort: (x) => `${x.subject} ${x.topic}` },
    { key: 'q', label: t('colQuestions'), width: 90, num: true, render: (x) => (x.ai ? <span title={t('nAi', { n: x.ai })}>{x.questions} <span className="ol-ai-text">({x.ai})</span></span> : x.questions), sort: (x) => x.questions },
    { key: 'due', label: t('colDue'), width: 56, num: true, render: (x) => x.due, sort: (x) => x.due },
    { key: 'answers', label: t('colAttempts'), width: 86, num: true, render: (x) => x.answers, sort: (x) => x.answers },
    { key: 'acc', label: t('colAccuracy'), width: 80, num: true, render: (x) => (x.accuracy === null ? <span className="ol-muted" title={t('noAnswersYet')}>–</span> : fmtPct(x.accuracy, locale)), sort: (x) => x.accuracy ?? -1 },
    { key: 'trend', label: t('colTrend'), width: 112, render: (x) => <Trend weeks={x.weeks} t={t} locale={locale} /> },
    { key: 'time', label: t('colAvgTime'), width: 80, num: true, render: (x) => (x.avg_ms === null ? <span className="ol-muted" title={t('notMeasured')}>–</span> : fmtSeconds(x.avg_ms, locale)), sort: (x) => x.avg_ms ?? -1 },
    s?.scheduler === 'leitner'
      ? { key: 'boxes', label: t('colBoxes'), width: 120, render: (x) => <span className="ol-mono" title={t('boxesTip')}>{x.boxes.join(' · ')}</span> }
      : { key: 'recall', label: t('colRecall'), width: 72, num: true, render: (x) => (x.recall === null ? <span className="ol-muted" title={t('notPractised')}>–</span> : fmtPct(x.recall, locale)), sort: (x) => x.recall ?? -1 },
    { key: 'mistakes', label: t('colMistakes'), width: 82, num: true, render: (x) => (x.mistakes ? <span className="ol-bad-text">{x.mistakes}</span> : 0), sort: (x) => x.mistakes },
    { key: 'weak', label: t('colWeak'), width: 96, render: (x) => (x.weak ? <span className="ou-badge ou-warn">{t('weak')}</span> : x.enough_data ? '' : <span className="ol-muted" title={t('notEnoughTip', { n: s?.weak_min_answers ?? 5 })}>{t('notEnoughData')}</span>), sort: (x) => (x.weak ? 2 : x.enough_data ? 1 : 0) },
  ], [t, locale, s]);

  return (
    <div className="ol-viewcol">
      <div className="ol-viewhead">
        <div className="ol-viewtitle"><b>{t('view.stats')}</b><span>{s ? t('statsLine', { q: s.questions, r: s.reviews, e: s.exams, p: s.exams_passed }) : ''}</span></div>
        <span className="ou-grow" />
        {s && <span className="ol-muted" data-k="avg-time">{t('colAvgTime')}: {s.avg_ms === null ? t('notMeasured') : fmtSeconds(s.avg_ms, locale)}</span>}
        {s && <span className="ol-muted">{t('averageGrade')}: {s.average_grade === null ? t('noExamsShort') : fmtGrade(s.average_grade, 0.1, locale)}</span>}
      </div>
      <div className="ol-split">
        <section className="ol-center">
          <DataTable cols={cols} rows={rows} sel={sel} onSelect={setSel} label={t('topicStats')} className="ol-stats-table"
            onOpen={(x) => p.onPractise(x.subject_id, x.topic_id)} rowClass={(x) => (x.weak ? 'ol-row-weak' : '')}
            empty={<><Icon name="filter" /><b>{t('noTopicsYet')}</b></>} />
          <p className="ol-note">{t('statsNote', { p: fmtPct(s?.weak_below ?? 0.7, locale) ?? '', n: s?.weak_min_answers ?? 5 })} {s && t('statsNote2', { a: s.algorithm })}</p>
        </section>
        <aside className="ou-panel ol-inspector ol-weakpanel" aria-label={t('details')}>
          <div className="ou-panel-head">{cur ? t('topicDetails') : t('overall')}</div>
          <div className="ou-panel-body">
            {cur && s ? <>
              <TopicDetail x={cur} s={s} t={t} locale={locale} />
              <button className="ou-btn" onClick={() => p.onPractise(cur.subject_id, cur.topic_id)}><Icon name="refresh" />{t('practise')}</button>
            </> : s && (
              <div className="ol-topic-detail" data-k="overall">
                <div className="ou-props ol-props">
                  <span className="ou-key">{t('colAttempts')}</span><span className="ou-val">{s.reviews}</span>
                  <span className="ou-key">{t('dueToday')}</span><span className="ou-val">{s.due}</span>
                  <span className="ou-key">{t('openMistakes')}</span><span className="ou-val">{s.mistakes}</span>
                  <span className="ou-key">{t('scheduler')}</span><span className="ou-val">{s.scheduler === 'fsrs' ? t('schedulerFsrs') : t('schedulerLeitner')}</span>
                </div>
                <h4>{t('weeklyAccuracy')}</h4>
                <Trend weeks={s.weeks} t={t} locale={locale} wide />
                <p className="ol-muted">{t('selectTopicStats')}</p>
              </div>
            )}
            <h4 className="ol-weak-head">{t('weakTopics')}</h4>
            {!s?.weak.length ? <p className="ol-side-note">{t('noWeak', { n: s?.weak_min_answers ?? 5, p: fmtPct(s?.weak_below ?? 0.7, locale) ?? '' })}</p> : (
              <ol className="ol-weaklist" aria-label={t('weakTopics')}>
                {s.weak.map((w) => (
                  <li key={w.topic_id}>
                    <div><b>{w.topic}</b><span className="ol-muted">{w.subject}</span></div>
                    <span className="ol-weak-rate">{fmtPct(w.accuracy, locale)}</span>
                    <span className="ol-muted">{t('ofAnswers', { n: w.answers })}</span>
                    <button className="ou-btn" onClick={() => p.onPractise(w.subject_id, w.topic_id)}>{t('practise')}</button>
                  </li>
                ))}
              </ol>
            )}
          </div>
        </aside>
      </div>
    </div>
  );
}

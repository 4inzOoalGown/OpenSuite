import { useEffect, useMemo, useState } from 'react';
import { api, type Stats, type TopicStats } from './api';
import { DataTable, type Col } from './components';
import type { ViewProps } from './library';
import { fmtGrade, fmtPct } from './model';
import { Icon } from './ui';

type Row = TopicStats & { id: number };

export function StatsView(p: ViewProps & { onPractise: (subject_id: number, topic_id: number) => void }) {
  const { t, locale } = p;
  const [s, setS] = useState<Stats | null>(null);
  const [sel, setSel] = useState<number | null>(null);
  useEffect(() => { if (p.active) api.stats().then(setS, p.fail); }, [p.active, p.rev]);

  const rows: Row[] = useMemo(() => (s?.topics ?? []).map((x) => ({ ...x, id: x.topic_id })), [s]);
  const pct = (r: number | null, n: number) => (n === 0 ? <span className="ol-muted" title={t('noAnswersYet')}>–</span> : `${fmtPct(r, locale)} (${n})`);
  const cols: Col<Row>[] = useMemo(() => [
    { key: 'topic', label: t('colTopic'), render: (x) => <>{x.topic} <span className="ol-muted">· {x.subject}</span></>, title: (x) => `${x.subject} / ${x.topic}`, sort: (x) => `${x.subject} ${x.topic}` },
    { key: 'q', label: t('colQuestions'), width: 84, num: true, render: (x) => x.questions, sort: (x) => x.questions },
    { key: 'ai', label: t('colAi'), width: 56, num: true, render: (x) => (x.ai ? <span className="ol-ai-text">{x.ai}</span> : 0), sort: (x) => x.ai },
    { key: 'new', label: t('colNew'), width: 60, num: true, render: (x) => x.new, sort: (x) => x.new },
    { key: 'due', label: t('colDue'), width: 64, num: true, render: (x) => x.due, sort: (x) => x.due },
    { key: 'boxes', label: t('colBoxes'), width: 128, render: (x) => <span className="ol-mono" title={t('boxesTip')}>{x.boxes.join(' · ')}</span> },
    { key: 'practice', label: t('colPractice'), width: 92, num: true, render: (x) => pct(x.practice_rate, x.practice), sort: (x) => x.practice_rate ?? -1 },
    { key: 'exam', label: t('colExam'), width: 92, num: true, render: (x) => pct(x.exam_rate, x.exam), sort: (x) => x.exam_rate ?? -1 },
    { key: 'acc', label: t('colAccuracy'), width: 84, num: true, render: (x) => (x.accuracy === null ? <span className="ol-muted" title={t('noAnswersYet')}>–</span> : fmtPct(x.accuracy, locale)), sort: (x) => x.accuracy ?? -1 },
    { key: 'weak', label: t('colWeak'), width: 104, render: (x) => (x.weak ? <span className="ou-badge ou-warn">{t('weak')}</span> : x.enough_data ? '' : <span className="ol-muted" title={t('notEnoughTip', { n: s?.weak_min_answers ?? 5 })}>{t('notEnoughData')}</span>), sort: (x) => (x.weak ? 2 : x.enough_data ? 1 : 0) },
  ], [t, locale, s]);

  return (
    <div className="ol-viewcol">
      <div className="ol-viewhead">
        <div className="ol-viewtitle"><b>{t('view.stats')}</b><span>{s ? t('statsLine', { q: s.questions, r: s.reviews, e: s.exams, p: s.exams_passed }) : ''}</span></div>
        <span className="ou-grow" />
        {s && <span className="ol-muted">{t('averageGrade')}: {s.average_grade === null ? t('noExamsShort') : fmtGrade(s.average_grade, 0.1, locale)}</span>}
      </div>
      <div className="ol-split">
        <section className="ol-center">
          <DataTable cols={cols} rows={rows} sel={sel} onSelect={setSel} label={t('topicStats')} className="ol-stats-table"
            onOpen={(x) => p.onPractise(x.subject_id, x.topic_id)} rowClass={(x) => (x.weak ? 'ol-row-weak' : '')}
            empty={<><Icon name="filter" /><b>{t('noTopicsYet')}</b></>} />
          <p className="ol-note">{t('statsNote', { p: fmtPct(s?.weak_below ?? 0.7, locale) ?? '', n: s?.weak_min_answers ?? 5 })}</p>
        </section>
        <aside className="ou-panel ol-inspector ol-weakpanel" aria-label={t('weakTopics')}>
          <div className="ou-panel-head">{t('weakTopics')}</div>
          <div className="ou-panel-body">
            {!s?.weak.length ? <p className="ol-side-note">{t('noWeak', { n: s?.weak_min_answers ?? 5, p: fmtPct(s?.weak_below ?? 0.7, locale) ?? '' })}</p> : (
              <ol className="ol-weaklist">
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

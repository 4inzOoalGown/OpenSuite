import { useEffect, useMemo, useState } from 'react';
import { api, type ExamResult, type ExamSummary, type OpenExam } from './api';
import { DataTable, type Col } from './components';
import { ResultView } from './exam';
import type { ViewProps } from './library';
import { fmtClock, fmtDateTime, fmtGrade, fmtNum } from './model';
import { Icon, type ConfirmSpec } from './ui';

export function HistoryView(p: ViewProps & { confirm: (c: ConfirmSpec | null) => void; onResume: (id: number) => void }) {
  const { t, locale } = p;
  const [rows, setRows] = useState<ExamSummary[]>([]);
  const [sel, setSel] = useState<number | null>(null);
  const [detail, setDetail] = useState<ExamResult | OpenExam | null>(null);
  const [loaded, setLoaded] = useState(false);

  const load = () => api.exams().then((r) => { setRows(r); setLoaded(true); setSel((s) => (r.some((x) => x.id === s) ? s : r[0]?.id ?? null)); }, p.fail);
  useEffect(() => { if (p.active) void load(); }, [p.active, p.rev]);
  useEffect(() => {
    if (sel === null) { setDetail(null); return; }
    let live = true;
    api.examGet(sel).then((d) => live && setDetail(d), p.fail);
    return () => { live = false; };
  }, [sel, p.rev]);

  const cols: Col<ExamSummary>[] = useMemo(() => [
    { key: 'date', label: t('colDate'), width: 150, render: (e) => fmtDateTime(e.started, locale), sort: (e) => e.started },
    { key: 'subjects', label: t('colSubjects'), render: (e) => e.subjects.split(',').join(', '), title: (e) => e.subjects, sort: (e) => e.subjects },
    { key: 'count', label: t('colQuestions'), width: 90, num: true, render: (e) => e.count, sort: (e) => e.count },
    { key: 'points', label: t('colPoints'), width: 100, num: true, render: (e) => (e.points === null ? '–' : `${fmtNum(e.points, locale)} / ${fmtNum(e.max ?? 0, locale)}`), sort: (e) => (e.max ? (e.points ?? 0) / e.max : -1) },
    { key: 'grade', label: t('grade'), width: 70, num: true, render: (e) => (e.grade === null ? '–' : fmtGrade(e.grade, e.step, locale)), sort: (e) => e.grade ?? -1 },
    { key: 'result', label: t('colResult'), width: 130, render: (e) => e.status === 'open'
      ? <span className="ou-badge ou-warn" title={t('answeredOf', { a: e.answered, n: e.count })}>{t('inProgress')}</span>
      : e.status === 'abandoned'
        ? <span className="ou-badge">{t('abandoned')}</span>
        : <span className={`ou-badge ${e.passed ? 'ou-ok' : 'ou-error'}`}>{e.passed ? t('passed') : t('notPassed')}</span>, sort: (e) => (e.status === 'submitted' ? Number(e.passed) : e.status === 'open' ? -1 : -2) },
    { key: 'time', label: t('colDuration'), width: 90, num: true, render: (e) => fmtClock(e.active_ms ?? 0), sort: (e) => e.active_ms ?? 0 },
    { key: 'ai', label: t('colAi'), width: 70, num: true, render: (e) => (e.ai_items ? <span className="ol-ai-text">{e.ai_items}</span> : 0), sort: (e) => e.ai_items },
  ], [t, locale]);

  const cur = rows.find((r) => r.id === sel) ?? null;
  const del = () => cur && p.confirm({
    title: t('deleteExam'), body: t('deleteExamBody', { d: fmtDateTime(cur.started, locale) }), action: t('delete'), danger: true,
    run: () => { void api.examDelete(cur.id).then(() => p.refresh(), p.fail); },
  });

  return (
    <div className="ol-viewcol">
      <div className="ol-viewhead">
        <div className="ol-viewtitle"><b>{t('view.history')}</b><span>{t('nExams', { n: rows.length })}</span></div>
        <span className="ou-grow" />
        {detail?.status === 'open' && <>
          <button className="ou-btn" onClick={() => p.confirm({ title: t('abandonExam'), body: t('abandonBody'), action: t('abandon'), danger: true, run: () => { void api.examAbandon(detail.id).then(() => p.refresh(), p.fail); } })}><Icon name="x" />{t('abandon')}</button>
          <button className="ou-btn ou-primary" onClick={() => p.onResume(detail.id)}><Icon name="play" />{t('resume')}</button>
        </>}
        <button className="ou-btn" disabled={!cur} onClick={del}><Icon name="trash" />{t('deleteExam')}</button>
      </div>
      <div className="ol-history">
        <DataTable cols={cols} rows={rows} sel={sel} onSelect={setSel} onDelete={() => del()} label={t('examList')} className="ol-history-table" initialSort={['date', 'desc']}
          empty={loaded ? <><Icon name="clock" /><b>{t('noExams')}</b><span>{t('noExamsText')}</span></> : null} />
        <div className="ol-history-detail">
          {detail?.status === 'submitted' && <ResultView r={detail} t={t} locale={locale} />}
          {detail?.status === 'open' && <div className="ou-empty" data-k="open-detail"><Icon name="clock" /><b>{t('inProgress')}</b><span>{t('openExamText', { n: detail.count })}</span><span>{t('answeredOf', { a: detail.answered, n: detail.count })} · {t('timeUsed')} {fmtClock(detail.active_ms)}</span></div>}
          {detail?.status === 'abandoned' && <div className="ou-empty"><Icon name="x" /><b>{t('abandoned')}</b><span>{t('abandonedText', { a: detail.answered, n: detail.count })}</span></div>}
        </div>
      </div>
    </div>
  );
}

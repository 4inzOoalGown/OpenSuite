import { useEffect, useMemo, useState, type RefObject } from 'react';
import { api, KINDS, type OriginFilter, type Question, type Subject } from './api';
import type { Scope } from './App';
import { AiNotice, DataTable, MenuList, OriginBadge, originLabel, type Col, type MenuItem, type Tr } from './components';
import type { Key } from './i18n';
import { Rich } from './math';
import { QImages, RefLine } from './media';
import { answerText, choiceLetter, fmtDate, fmtDateTime, fmtNum } from './model';
import type { Settings } from './settings';
import { Icon, useSplitter, type Toast } from './ui';

export interface ViewProps {
  t: Tr; lang: 'en' | 'de'; locale: string; toast: (x: Omit<Toast, 'id'>) => void; fail: (e: unknown) => void; errText: (e: unknown) => string;
  rev: number; refresh: () => Promise<void>; tree: Subject[]; scope: Scope; settings: Settings; active: boolean;
}

function Inspector({ q, t, locale }: { q: Question; t: Tr; locale: string }) {
  const a = q.answer;
  return (
    <div className="ol-inspector-body">
      <AiNotice o={q.origin} t={t} locale={locale} />
      <p className="ol-prompt"><Rich text={q.prompt} /></p>
      <QImages images={q.images} t={t} small />
      {(a.type === 'single' || a.type === 'multiple') && (
        <ol className="ol-choices-view" aria-label={t('choices')}>
          {a.choices.map((c, i) => {
            const ok = a.type === 'single' ? a.correct === i : a.correct.includes(i);
            return <li key={i} className={ok ? 'ol-correct' : undefined}><span className="ol-letter">{choiceLetter(i)}</span><span><Rich text={c} /></span>{ok && <span className="ou-badge ou-ok">{t('correctAnswer')}</span>}</li>;
          })}
        </ol>
      )}
      <div className="ou-props ol-props">
        <div className="ou-group">{t('answer')}</div>
        <span className="ou-key">{t('type')}</span><span className="ou-val">{t(`kind.${a.type}` as Key)}</span>
        <span className="ou-key">{t('solution')}</span><span className="ou-val">{answerText(a, t('true'), t('false'), locale)}</span>
        {a.type === 'numeric' && <><span className="ou-key">{t('tolerance')}</span><span className="ou-val">{a.tolerance > 0 ? `± ${fmtNum(a.tolerance, locale, 0, 6)} ${a.unit}` : t('exactValue')}</span></>}
        {a.type === 'text' && <><span className="ou-key">{t('matching')}</span><span className="ou-val">{t(`match.${a.match}` as Key)}</span></>}
        {q.keep_order && <><span className="ou-key">{t('choiceOrder')}</span><span className="ou-val">{t('choiceOrderKept')}</span></>}
        <span className="ou-key">{t('points')}</span><span className="ou-val">{fmtNum(q.points, locale)}</span>
        <div className="ou-group">{t('details')}</div>
        <span className="ou-key">{t('subjectTopic')}</span><span className="ou-val">{q.subject} / {q.topic}</span>
        <span className="ou-key">{t('origin')}</span><span className="ou-val">{originLabel(q.origin, t, locale)}</span>
        <span className="ou-key">{t('source')}</span><span className="ou-val">{q.source || <span className="ol-muted">{t('noSource')}</span>}</span>
        {q.reference && <><span className="ou-key">{t('sourceDocument')}</span><span className="ou-val"><RefLine r={q.reference} t={t} /></span></>}
        <span className="ou-key">{t('created')}</span><span className="ou-val">{fmtDateTime(q.created, locale)}</span>
        <span className="ou-key">{t('updated')}</span><span className="ou-val">{fmtDateTime(q.updated, locale)}</span>
        <div className="ou-group">{t('practiceState')}</div>
        <span className="ou-key">{t('box')}</span><span className="ou-val">{q.card && q.card.box > 0 ? t('boxN', { n: q.card.box }) : t('notPractised')}</span>
        {q.card?.stability != null && <><span className="ou-key">{t('stability')}</span><span className="ou-val">{t('days', { n: fmtNum(q.card.stability, locale, 0, 1) })}</span></>}
        {q.card?.retrievability != null && <><span className="ou-key">{t('recallNow')}</span><span className="ou-val">{fmtNum(q.card.retrievability * 100, locale, 0, 0)} %</span></>}
        <span className="ou-key">{t('nextDue')}</span><span className="ou-val">{q.card?.due ? fmtDate(q.card.due, locale) : t('notScheduled')}</span>
      </div>
      <section className="ol-expl">
        <h4>{t('explanation')}</h4>
        <p>{q.explanation ? <Rich text={q.explanation} /> : <span className="ol-muted">{t('noExplanation')}</span>}</p>
        {q.reference?.excerpt && q.reference.excerpt !== q.explanation && <blockquote className="ol-excerpt">{q.reference.excerpt}</blockquote>}
      </section>
    </div>
  );
}

export function LibraryView(p: ViewProps & { searchRef: RefObject<HTMLInputElement | null>; onEdit: (q: Question) => void; onNew: () => void; onDelete: (qs: Question[]) => void; onLoadExample: () => void; onImport: () => void }) {
  const { t, locale, scope } = p;
  const [rows, setRows] = useState<Question[]>([]);
  const [sel, setSel] = useState<number | null>(null);
  const [search, setSearch] = useState('');
  const [origin, setOrigin] = useState<OriginFilter>('all');
  const [kind, setKind] = useState('all');
  const [loaded, setLoaded] = useState(false);
  const [ctx, setCtx] = useState<{ x: number; y: number; items: MenuItem[] } | null>(null);
  const [detW, detHandle] = useSplitter(Math.round(Math.min(560, Math.max(320, window.innerWidth * 0.27))), 280, 900, 'after', 'openlearn.inspectorWidth');

  useEffect(() => {
    let live = true;
    const h = setTimeout(() => {
      api.questions({ subject_id: scope.subject_id, topic_id: scope.topic_id, origin, kind, search }).then((r) => {
        if (!live) return;
        setRows(r);
        setLoaded(true);
        setSel((s) => (r.some((q) => q.id === s) ? s : r[0]?.id ?? null));
      }, p.fail);
    }, search ? 150 : 0);
    return () => { live = false; clearTimeout(h); };
  }, [scope.subject_id, scope.topic_id, origin, kind, search, p.rev]);

  const selected = rows.find((q) => q.id === sel) ?? null;
  const ai = rows.filter((q) => q.origin.kind === 'ai').length;
  const cols: Col<Question>[] = useMemo(() => [
    { key: 'prompt', label: t('colQuestion'), render: (q) => q.prompt, sort: (q) => q.prompt, title: (q) => q.prompt },
    { key: 'type', label: t('colType'), width: 130, render: (q) => t(`kind.${q.answer.type}` as Key), sort: (q) => q.answer.type },
    { key: 'topic', label: t('colTopic'), width: 190, render: (q) => q.topic, sort: (q) => `${q.subject} ${q.topic}`, title: (q) => `${q.subject} / ${q.topic}` },
    { key: 'points', label: t('colPoints'), width: 70, num: true, render: (q) => fmtNum(q.points, locale), sort: (q) => q.points },
    { key: 'origin', label: t('colOrigin'), width: 150, render: (q) => <OriginBadge o={q.origin} t={t} locale={locale} short />, sort: (q) => q.origin.kind, title: (q) => originLabel(q.origin, t, locale) },
    { key: 'box', label: t('colBox'), width: 64, num: true, render: (q) => (q.card && q.card.box > 0 ? q.card.box : '–'), sort: (q) => q.card?.box ?? 0 },
    { key: 'due', label: t('colDue'), width: 100, render: (q) => (q.card?.due ? fmtDate(q.card.due, locale) : '–'), sort: (q) => q.card?.due ?? '9999' },
  ], [t, locale]);

  const empty = !loaded ? null : p.tree.length === 0 ? (
    <div className="ol-start">
      <Icon name="box" />
      <b>{t('emptyBankTitle')}</b>
      <span>{t('emptyBankText')}</span>
      <div className="ol-start-actions">
        <button className="ou-btn ou-primary" onClick={p.onLoadExample}>{t('loadExample')}</button>
        <button className="ou-btn" onClick={p.onImport}>{t('importQuestions')}</button>
      </div>
      <p className="ol-muted">{t('exampleNote')}</p>
    </div>
  ) : <><Icon name="filter" /><b>{t('noMatches')}</b></>;

  return (
    <div className="ol-split">
      <section className="ol-center" aria-label={t('view.library')}>
        <div className="ol-filterbar">
          <label className="ou-search ol-search">
            <Icon name="search" />
            <input ref={p.searchRef} className="ou-input" type="search" placeholder={t('searchPlaceholder')} aria-label={t('search')} value={search} onChange={(e) => setSearch(e.target.value)} />
          </label>
          <select className="ou-select" aria-label={t('filterOrigin')} value={origin} onChange={(e) => setOrigin(e.target.value as OriginFilter)}>
            {(['all', 'user', 'imported', 'ai', 'not_ai'] as const).map((o) => <option key={o} value={o}>{t(`originFilter.${o}`)}</option>)}
          </select>
          <select className="ou-select" aria-label={t('filterType')} value={kind} onChange={(e) => setKind(e.target.value)}>
            <option value="all">{t('allTypes')}</option>
            {KINDS.map((k) => <option key={k} value={k}>{t(`kind.${k}` as Key)}</option>)}
          </select>
          <span className="ou-grow" />
          <span className="ol-filtercount">{t('nQuestions', { n: rows.length })}{ai > 0 && <> · <span className="ol-ai-text">{t('nAi', { n: ai })}</span></>}</span>
        </div>
        <DataTable cols={cols} rows={rows} sel={sel} onSelect={setSel} onOpen={p.onEdit} onDelete={(q) => p.onDelete([q])} label={t('questionList')} empty={empty}
          className="ol-qtable" rowClass={(q) => (q.origin.kind === 'ai' ? 'ol-row-ai' : '')}
          onContext={(q, x, y) => setCtx({ x, y, items: [
            { label: t('editQuestion'), kbd: 'Enter', onClick: () => p.onEdit(q) },
            { label: t('newQuestion'), kbd: 'Ctrl+N', onClick: p.onNew },
            { label: t('resetPractice'), disabled: !q.card || q.card.box === 0, onClick: () => void api.resetCards([q.id]).then(() => p.refresh(), p.fail) },
            { sep: true },
            { label: t('deleteQuestion'), kbd: 'Del', onClick: () => p.onDelete([q]) },
          ] })} />
      </section>
      <div {...detHandle} aria-label={t('resizeInspector')} />
      <aside className="ou-panel ol-inspector" style={{ flex: `0 0 ${detW}px` }} aria-label={t('inspector')}>
        <div className="ou-panel-head">
          <span>{t('inspector')}</span>
          <span className="ou-grow" />
          {selected && <>
            <button className="ou-icon-btn" aria-label={t('editQuestion')} title={`${t('editQuestion')} (Enter)`} onClick={() => p.onEdit(selected)}><Icon name="file" /></button>
            <button className="ou-icon-btn" aria-label={t('deleteQuestion')} title={`${t('deleteQuestion')} (Del)`} onClick={() => p.onDelete([selected])}><Icon name="trash" /></button>
          </>}
        </div>
        <div className="ou-panel-body">
          {selected ? <Inspector q={selected} t={t} locale={locale} /> : <p className="ol-side-note">{t('selectQuestion')}</p>}
        </div>
      </aside>
      {ctx && <MenuList items={ctx.items} x={ctx.x} y={ctx.y} label={t('contextMenu')} onClose={() => setCtx(null)} />}
    </div>
  );
}

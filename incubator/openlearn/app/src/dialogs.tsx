import { useEffect, useMemo, useRef, useState } from 'react';
import { api, isDesktop, KINDS, type Answer, type DbSettings, type ImportPreview, type ImportResult, type Info, type Kind, type OriginFilter, type Question, type SchedulerName, type SourceRef, type Step, type Subject, type Unfinished } from './api';
import type { Scope } from './App';
import { Modal, OriginBadge, originLabel, type Tr } from './components';
import type { Key } from './i18n';
import { hasMath, Rich } from './math';
import { QImage, readAsDataUrl, RefLine } from './media';
import { blankAnswer, choiceLetter, convertAnswer, fmtClock, fmtDateTime, fmtNum, formatOf, parseLocalNumber, translateCore, type Lang } from './model';
import type { Settings } from './settings';
import { Icon } from './ui';

function ChoicesEditor({ a, set, t }: { a: Extract<Answer, { type: 'single' | 'multiple' }>; set: (a: Answer) => void; t: Tr }) {
  const multi = a.type === 'multiple';
  const isRight = (i: number) => (a.type === 'single' ? a.correct === i : a.correct.includes(i));
  const toggle = (i: number) => {
    if (a.type === 'single') set({ ...a, correct: i });
    else set({ ...a, correct: a.correct.includes(i) ? a.correct.filter((x) => x !== i) : [...a.correct, i].sort((x, y) => x - y) });
  };
  const remove = (i: number) => {
    const choices = a.choices.filter((_, j) => j !== i);
    if (a.type === 'single') set({ ...a, choices, correct: a.correct === i ? 0 : a.correct > i ? a.correct - 1 : a.correct });
    else set({ ...a, choices, correct: a.correct.filter((x) => x !== i).map((x) => (x > i ? x - 1 : x)) });
  };
  return (
    <div className="ol-choice-edit">
      <div className="ol-hint">{multi ? t('markAllCorrect') : t('markOneCorrect')}</div>
      {a.choices.map((c, i) => (
        <div key={i} className="ol-choice-row">
          <input type={multi ? 'checkbox' : 'radio'} name="ed-correct" aria-label={t('correctChoiceN', { l: choiceLetter(i) })} checked={isRight(i)} onChange={() => toggle(i)} />
          <span className="ol-letter">{choiceLetter(i)}</span>
          <input className="ou-input" aria-label={t('choiceN', { l: choiceLetter(i) })} value={c} onChange={(e) => set({ ...a, choices: a.choices.map((x, j) => (j === i ? e.target.value : x)) } as Answer)} />
          <button type="button" className="ou-icon-btn" aria-label={t('removeChoiceN', { l: choiceLetter(i) })} disabled={a.choices.length <= 2} onClick={() => remove(i)}><Icon name="x" /></button>
        </div>
      ))}
      <button type="button" className="ou-btn ou-ghost" disabled={a.choices.length >= 10} onClick={() => set({ ...a, choices: [...a.choices, ''] } as Answer)}><Icon name="plus" />{t('addChoice')}</button>
    </div>
  );
}

export interface QuestionDraft { topic_id?: number | null; prompt: string; explanation?: string; reference: SourceRef }

const MAX_IMAGES = 4;

export function QuestionEditor({ t, locale, tree, scope, q, draft, errText, onClose, onSaved }: {
  t: Tr; lang: Lang; locale: string; tree: Subject[]; scope: Scope; q: Question | null; draft?: QuestionDraft | null; errText: (e: unknown) => string;
  onClose: () => void; onSaved: (q: Question, isNew: boolean) => void;
}) {
  const firstTopic = scope.topic_id ?? tree.find((s) => s.id === scope.subject_id)?.topics[0]?.id ?? tree.find((s) => s.topics.length)?.topics[0]?.id ?? 0;
  const [topic, setTopic] = useState<number>(q?.topic_id ?? draft?.topic_id ?? firstTopic);
  const [prompt, setPrompt] = useState(q?.prompt ?? draft?.prompt ?? '');
  const [answer, setAnswer] = useState<Answer>(q?.answer ?? blankAnswer(draft ? 'text' : 'single'));
  const [explanation, setExplanation] = useState(q?.explanation ?? draft?.explanation ?? '');
  const [images, setImages] = useState<string[]>(q?.images ?? []);
  const [reference, setReference] = useState<SourceRef | null>(q?.reference ?? draft?.reference ?? null);
  const [keepOrder, setKeepOrder] = useState(q?.keep_order ?? false);
  const imgInput = useRef<HTMLInputElement>(null);
  const addImages = async (files: FileList | null) => {
    if (!files) return;
    setError(null);
    const add: string[] = [];
    for (const f of Array.from(files)) {
      if (images.length + add.length >= MAX_IMAGES) { setError(t('tooManyImages', { n: MAX_IMAGES })); break; }
      try {
        const a = await api.attachmentAdd(f.name, await readAsDataUrl(f));
        if (!images.includes(a.sha256) && !add.includes(a.sha256)) add.push(a.sha256);
      } catch (e) { setError(`${f.name}: ${errText(e)}`); }
    }
    if (add.length) setImages((l) => [...l, ...add]);
  };
  const [source, setSource] = useState(q?.source ?? '');
  const [points, setPoints] = useState(q ? fmtNum(q.points, 'en-GB', 0, 3) : '1');
  const [numText, setNumText] = useState(() => (answer.type === 'numeric' ? { v: String(answer.value), tol: String(answer.tolerance) } : { v: '', tol: '0' }));
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const save = async () => {
    let a = answer;
    if (a.type === 'numeric') {
      const v = parseLocalNumber(numText.v);
      const tol = numText.tol.trim() === '' ? 0 : parseLocalNumber(numText.tol);
      if (v === null) { setError(t('valueNotNumber')); return; }
      if (tol === null || tol < 0) { setError(t('toleranceInvalid')); return; }
      a = { ...a, value: v, tolerance: tol };
    }
    if (a.type === 'text') a = { ...a, accepted: a.accepted.map((x) => x.trim()).filter(Boolean) };
    const pts = parseLocalNumber(points);
    if (pts === null) { setError(t('pointsInvalid')); return; }
    setBusy(true);
    try {
      const r = await api.saveQuestion({ id: q?.id, topic_id: topic, prompt, answer: a, explanation, source, points: pts, images, reference, keep_order: keepOrder });
      onSaved(r, !q);
    } catch (e) { setError(errText(e)); } finally { setBusy(false); }
  };

  return (
    <Modal title={q ? t('editQuestion') : t('newQuestion')} className="ol-editor" onClose={onClose}
      footer={<>
        <span className="ol-editor-origin">{q ? <><OriginBadge o={q.origin} t={t} locale={locale} short /> <span className="ol-muted">{t('originKept')}</span></> : <span className="ol-muted">{t('newIsUser')}</span>}</span>
        <button className="ou-btn" onClick={onClose}>{t('cancel')}</button>
        <button className="ou-btn ou-primary" disabled={busy} onClick={() => void save()}>{t('save')}</button>
      </>}>
      <div className="ol-editor-grid" onKeyDown={(e) => { if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) { e.preventDefault(); void save(); } }}>
        <label htmlFor="ed-topic">{t('topic')}</label>
        <select id="ed-topic" className="ou-select" value={topic} onChange={(e) => setTopic(Number(e.target.value))}>
          {tree.map((s) => <optgroup key={s.id} label={s.name}>{s.topics.map((x) => <option key={x.id} value={x.id}>{x.name}</option>)}</optgroup>)}
        </select>
        <label htmlFor="ed-type">{t('type')}</label>
        <select id="ed-type" className="ou-select" value={answer.type} onChange={(e) => { const k = e.target.value as Kind; setAnswer((a) => convertAnswer(a, k)); setError(null); }}>
          {KINDS.map((k) => <option key={k} value={k}>{t(`kind.${k}` as Key)}</option>)}
        </select>
        <label htmlFor="ed-prompt">{t('questionText')}</label>
        <div className="ol-prompt-edit">
          <textarea id="ed-prompt" className="ou-textarea" rows={3} value={prompt} onChange={(e) => setPrompt(e.target.value)} autoFocus />
          {hasMath(prompt) ? <div className="ol-preview" aria-label={t('preview')}><span className="ol-hint">{t('preview')}</span><Rich text={prompt} /></div> : <span className="ol-hint">{t('mathHint')}</span>}
        </div>
        <span className="ol-label">{t('images')}</span>
        <div className="ol-image-edit">
          <input ref={imgInput} type="file" accept="image/png,image/jpeg,image/gif,image/webp" multiple hidden aria-label={t('addImage')} onChange={(e) => { void addImages(e.target.files); e.target.value = ''; }} />
          {images.map((h) => (
            <span key={h} className="ol-image-chip">
              <QImage sha={h} t={t} small />
              <button type="button" className="ou-icon-btn" aria-label={t('removeImage')} title={t('removeImage')} onClick={() => setImages((l) => l.filter((x) => x !== h))}><Icon name="x" /></button>
            </span>
          ))}
          <button type="button" className="ou-btn ou-ghost" disabled={images.length >= MAX_IMAGES} onClick={() => imgInput.current?.click()}><Icon name="plus" />{t('addImage')}</button>
          <span className="ol-hint">{t('imageHint', { n: MAX_IMAGES, mb: 5 })}</span>
        </div>
        <span className="ol-label">{t('answer')}</span>
        <div>
          {(answer.type === 'single' || answer.type === 'multiple') && (
            <div className="ol-text-edit">
              <ChoicesEditor a={answer} set={setAnswer} t={t} />
              <label className="ou-check"><input id="ed-keep-order" type="checkbox" checked={keepOrder} onChange={(e) => setKeepOrder(e.target.checked)} />{t('keepOrder')}</label>
              <span className="ol-hint">{t('keepOrderHint')}</span>
            </div>
          )}
          {answer.type === 'true_false' && (
            <div className="ol-row-inline" role="radiogroup" aria-label={t('solution')}>
              <label className="ou-check"><input type="radio" name="ed-tf" checked={answer.correct} onChange={() => setAnswer({ type: 'true_false', correct: true })} />{t('true')}</label>
              <label className="ou-check"><input type="radio" name="ed-tf" checked={!answer.correct} onChange={() => setAnswer({ type: 'true_false', correct: false })} />{t('false')}</label>
            </div>
          )}
          {answer.type === 'numeric' && (
            <div className="ol-row-inline">
              <label className="ol-inline">{t('value')}<input className="ou-input ol-num-wide" aria-label={t('value')} value={numText.v} onChange={(e) => setNumText({ ...numText, v: e.target.value })} /></label>
              <label className="ol-inline">± {t('tolerance')}<input className="ou-input ol-num-input" aria-label={t('tolerance')} value={numText.tol} onChange={(e) => setNumText({ ...numText, tol: e.target.value })} /></label>
              <label className="ol-inline">{t('unit')}<input className="ou-input ol-num-input" aria-label={t('unit')} value={answer.unit} onChange={(e) => setAnswer({ ...answer, unit: e.target.value })} /></label>
            </div>
          )}
          {answer.type === 'text' && (
            <div className="ol-text-edit">
              <textarea className="ou-textarea" rows={3} aria-label={t('acceptedAnswers')} placeholder={t('onePerLine')} value={answer.accepted.join('\n')} onChange={(e) => setAnswer({ ...answer, accepted: e.target.value.split('\n') })} />
              <label className="ol-inline">{t('matching')}
                <select className="ou-select" aria-label={t('matching')} value={answer.match} onChange={(e) => setAnswer({ ...answer, match: e.target.value as 'exact' | 'normalised' })}>
                  <option value="normalised">{t('match.normalised')}</option>
                  <option value="exact">{t('match.exact')}</option>
                </select>
              </label>
              <span className="ol-hint">{t(answer.match === 'exact' ? 'matchExactHint' : 'matchNormHint')}</span>
            </div>
          )}
        </div>
        <label htmlFor="ed-points">{t('points')}</label>
        <input id="ed-points" className="ou-input ol-num-input" value={points} onChange={(e) => setPoints(e.target.value)} />
        <label htmlFor="ed-expl">{t('explanation')}</label>
        <textarea id="ed-expl" className="ou-textarea" rows={3} value={explanation} onChange={(e) => setExplanation(e.target.value)} />
        <label htmlFor="ed-source">{t('source')}</label>
        <input id="ed-source" className="ou-input" placeholder={t('sourcePlaceholder')} value={source} onChange={(e) => setSource(e.target.value)} />
        {reference && <>
          <span className="ol-label">{t('sourceDocument')}</span>
          <div className="ol-ref-edit">
            <RefLine r={reference} t={t} />
            <button type="button" className="ou-btn ou-ghost" onClick={() => setReference(null)}><Icon name="x" />{t('removeReference')}</button>
            {reference.excerpt && <blockquote className="ol-excerpt">{reference.excerpt}</blockquote>}
          </div>
        </>}
        {q && <><span className="ol-label">{t('origin')}</span><span className="ol-origin-full">{originLabel(q.origin, t, locale)}</span></>}
      </div>
      {error && <div className="ou-inline-msg ou-error ol-msg" role="alert"><Icon name="alert" /><span>{error}</span></div>}
    </Modal>
  );
}

export function ImportDialog({ t, lang, locale, errText, onClose, onImported }: {
  t: Tr; lang: Lang; locale: string; errText: (e: unknown) => string; onClose: () => void; onImported: (r: ImportResult) => void;
}) {
  const [file, setFile] = useState<{ name: string; content: string } | null>(null);
  const [format, setFormat] = useState<'json' | 'csv'>('json');
  const [label, setLabel] = useState('');
  const [preview, setPreview] = useState<ImportPreview | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [onlyProblems, setOnlyProblems] = useState(false);
  const [skip, setSkip] = useState(false);
  const [busy, setBusy] = useState(false);
  const input = useRef<HTMLInputElement>(null);

  const check = async (f = file, fmt = format, l = label) => {
    if (!f) return;
    setError(null); setPreview(null); setSkip(false);
    try { setPreview(await api.importPreview(fmt, f.content, l || f.name)); } catch (e) { setError(errText(e)); }
  };
  const pick = async (fl: File | undefined) => {
    if (!fl) return;
    const content = await fl.text();
    const fmt = formatOf(fl.name) ?? 'json';
    const f = { name: fl.name, content };
    setFile(f); setFormat(fmt); setLabel(fl.name);
    await check(f, fmt, fl.name);
  };
  const commit = async () => {
    if (!file || !preview) return;
    setBusy(true);
    try { onImported(await api.importCommit(format, file.content, label || file.name, preview.invalid > 0)); } catch (e) { setError(errText(e)); } finally { setBusy(false); }
  };
  const rows = useMemo(() => (preview?.rows ?? []).filter((r) => !onlyProblems || r.status !== 'ok' || r.warnings.length), [preview, onlyProblems]);
  const can = !!preview && preview.valid > 0 && (preview.invalid === 0 || skip);

  return (
    <Modal title={t('importQuestions')} className="ol-import" onClose={onClose}
      footer={<>
        {preview && <span className="ol-muted ol-footnote">{t('nothingWritten')}</span>}
        <button className="ou-btn" onClick={onClose}>{t('cancel')}</button>
        <button className="ou-btn ou-primary" disabled={!can || busy} onClick={() => void commit()}>{t('importN', { n: preview?.valid ?? 0 })}</button>
      </>}>
      <div className="ol-import-top">
        <input ref={input} type="file" accept=".json,.csv,.txt,application/json,text/csv" hidden aria-label={t('chooseFile')} onChange={(e) => void pick(e.target.files?.[0])} />
        <button className="ou-btn" onClick={() => input.current?.click()}><Icon name="file" />{t('chooseFile')}</button>
        <span className="ol-filename" title={file?.name}>{file?.name ?? t('noFile')}</span>
        <label className="ol-inline">{t('format')}
          <select className="ou-select" aria-label={t('format')} value={format} disabled={!file} onChange={(e) => { const f = e.target.value as 'json' | 'csv'; setFormat(f); void check(file, f, label); }}>
            <option value="json">JSON</option><option value="csv">CSV</option>
          </select>
        </label>
        <label className="ol-inline ol-grow">{t('importSource')}
          <input className="ou-input" aria-label={t('importSource')} value={label} disabled={!file} onChange={(e) => setLabel(e.target.value)} onBlur={() => void check()} />
        </label>
      </div>
      {!file && <p className="ol-muted ol-import-help">{t('importHelp')}</p>}
      {error && <div className="ou-inline-msg ou-error ol-msg" role="alert"><Icon name="alert" /><span>{error}</span></div>}
      {preview && (
        <>
          <div className="ol-import-summary" aria-label={t('importSummary')}>
            <span>{t('rowsN', { n: preview.total })}</span>
            <span className="ol-good-text">{t('validN', { n: preview.valid })}</span>
            <span className={preview.invalid ? 'ol-bad-text' : undefined}>{t('invalidN', { n: preview.invalid })}</span>
            <span>{t('duplicatesN', { n: preview.duplicates })}</span>
            {preview.ai > 0 && <span className="ol-ai-text"><span className="ou-badge ol-ai">{t('origin.aiShort')}</span> {t('aiRowsN', { n: preview.ai })}</span>}
            <span className="ou-grow" />
            <label className="ou-check"><input type="checkbox" checked={onlyProblems} onChange={(e) => setOnlyProblems(e.target.checked)} />{t('onlyProblems')}</label>
          </div>
          {(preview.new_subjects.length > 0 || preview.new_topics.length > 0) && <p className="ol-muted ol-newnames">{t('willCreate', { s: preview.new_subjects.length, t: preview.new_topics.length })}: {preview.new_topics.join(', ')}</p>}
          <div className="ol-import-rows">
            <table className="ou-table ol-table">
              <colgroup><col style={{ width: 56 }} /><col style={{ width: 104 }} /><col style={{ width: 190 }} /><col style={{ width: 96 }} /><col /><col style={{ width: '38%' }} /></colgroup>
              <thead><tr><th className="ou-num">{t('colRow')}</th><th>{t('colStatus')}</th><th>{t('colTopic')}</th><th>{t('colType')}</th><th>{t('colQuestion')}</th><th>{t('colMessages')}</th></tr></thead>
              <tbody>
                {rows.map((r) => (
                  <tr key={r.row} className={`ol-imp-${r.status}`}>
                    <td className="ou-num">{r.row}</td>
                    <td><span className={`ou-badge ${r.status === 'ok' ? 'ou-ok' : r.status === 'error' ? 'ou-error' : 'ou-warn'}`}>{t(`rowStatus.${r.status}` as Key)}</span></td>
                    <td title={`${r.subject} / ${r.topic}`}>{r.subject}{r.topic ? ` / ${r.topic}` : ''}</td>
                    <td>{(KINDS as string[]).includes(r.type) ? t(`kind.${r.type}` as Key) : r.type}</td>
                    <td title={r.prompt}>{r.origin?.kind === 'ai' && <span className="ou-badge ol-ai" title={originLabel(r.origin, t, locale)}>{t('origin.aiShort')}</span>} {r.prompt}</td>
                    <td className="ol-messages" title={[...r.errors, ...r.warnings].map((m) => translateCore(m, lang)).join('\n')}>
                      {r.errors.map((m, i) => <div key={`e${i}`} className="ol-bad-text">{translateCore(m, lang)}</div>)}
                      {r.warnings.map((m, i) => <div key={`w${i}`} className="ol-muted">{translateCore(m, lang)}</div>)}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          {preview.invalid > 0 && preview.valid > 0 && (
            <label className="ou-check ol-skip"><input type="checkbox" checked={skip} onChange={(e) => setSkip(e.target.checked)} />{t('skipInvalid', { n: preview.invalid })}</label>
          )}
        </>
      )}
    </Modal>
  );
}

export function ExportDialog({ t, tree, scope, errText, onClose, onDone }: { t: Tr; tree: Subject[]; scope: Scope; errText: (e: unknown) => string; onClose: () => void; onDone: (text: string) => void }) {
  const [what, setWhat] = useState<'all' | 'subject' | 'topic'>(scope.topic_id !== null ? 'topic' : scope.subject_id !== null ? 'subject' : 'all');
  const [origin, setOrigin] = useState<OriginFilter>('all');
  const [format, setFormat] = useState<'json' | 'csv'>('json');
  const [error, setError] = useState<string | null>(null);
  const subject = tree.find((s) => s.id === scope.subject_id);
  const topic = subject?.topics.find((x) => x.id === scope.topic_id);
  const go = async () => {
    setError(null);
    try {
      const r = await api.exportQuestions(format, { subject_id: what !== 'all' ? scope.subject_id : null, topic_id: what === 'topic' ? scope.topic_id : null, origin });
      if (isDesktop()) {
        const path = await api.saveFile(r.filename, r.content);
        if (path) onDone(t('exportedTo', { n: r.count, p: path }));
      } else {
        const url = URL.createObjectURL(new Blob([r.content], { type: format === 'json' ? 'application/json' : 'text/csv' }));
        const a = document.createElement('a');
        a.href = url; a.download = r.filename; a.click();
        setTimeout(() => URL.revokeObjectURL(url), 1000);
        onDone(t('exportedTo', { n: r.count, p: r.filename }));
      }
    } catch (e) { setError(errText(e)); }
  };
  return (
    <Modal title={t('exportQuestions')} className="ol-small" onClose={onClose}
      footer={<><button className="ou-btn" onClick={onClose}>{t('cancel')}</button><button className="ou-btn ou-primary" onClick={() => void go()}>{t('export')}</button></>}>
      <div className="ou-settings">
        <div className="ou-setting"><div>{t('exportWhat')}</div>
          <select className="ou-select" aria-label={t('exportWhat')} value={what} onChange={(e) => setWhat(e.target.value as typeof what)}>
            <option value="all">{t('allSubjects')}</option>
            {subject && <option value="subject">{subject.name}</option>}
            {topic && <option value="topic">{subject!.name} / {topic.name}</option>}
          </select></div>
        <div className="ou-setting"><div>{t('origin')}</div>
          <select className="ou-select" aria-label={t('origin')} value={origin} onChange={(e) => setOrigin(e.target.value as OriginFilter)}>
            {(['all', 'not_ai', 'ai', 'user', 'imported'] as const).map((o) => <option key={o} value={o}>{t(`originFilter.${o}`)}</option>)}
          </select></div>
        <div className="ou-setting"><div>{t('format')}</div>
          <select className="ou-select" aria-label={t('format')} value={format} onChange={(e) => setFormat(e.target.value as 'json' | 'csv')}>
            <option value="json">JSON</option><option value="csv">CSV</option>
          </select></div>
      </div>
      <p className="ol-muted">{t('exportNote')}</p>
      {error && <div className="ou-inline-msg ou-error ol-msg" role="alert"><Icon name="alert" /><span>{error}</span></div>}
    </Modal>
  );
}

export interface NameSpec { kind: 'subject' | 'topic'; id?: number; subject_id?: number; name: string; weight?: number; factor?: number }

export function NameDialog({ t, spec, tree, onClose, onSave }: { t: Tr; spec: NameSpec; tree: Subject[]; onClose: () => void; onSave: (s: NameSpec) => Promise<string | null> }) {
  const [s, setS] = useState(spec);
  const [error, setError] = useState<string | null>(null);
  const save = async () => setError(await onSave(s));
  const title = spec.kind === 'subject' ? (spec.id ? t('renameSubject') : t('newSubject')) : spec.id ? t('editTopic') : t('newTopic');
  return (
    <Modal title={title} className="ol-small" onClose={onClose}
      footer={<><button className="ou-btn" onClick={onClose}>{t('cancel')}</button><button className="ou-btn ou-primary" onClick={() => void save()}>{t('save')}</button></>}>
      <div className="ou-settings" onKeyDown={(e) => { if (e.key === 'Enter') { e.preventDefault(); void save(); } }}>
        {s.kind === 'topic' && (
          <div className="ou-setting"><div>{t('subject')}</div>
            <select className="ou-select" aria-label={t('subject')} value={s.subject_id} onChange={(e) => setS({ ...s, subject_id: Number(e.target.value) })}>
              {tree.map((x) => <option key={x.id} value={x.id}>{x.name}</option>)}
            </select></div>
        )}
        <div className="ou-setting"><div>{t('name')}</div><input className="ou-input" aria-label={t('name')} autoFocus value={s.name} onChange={(e) => setS({ ...s, name: e.target.value })} /></div>
        {s.kind === 'topic' && (
          <div className="ou-setting"><div>{t('examWeight')}<div className="ol-hint">{t('examWeightHint')}</div></div>
            <input className="ou-input ol-num-input" type="number" min={0} max={100} step={0.5} aria-label={t('examWeight')} value={s.weight ?? 1} onChange={(e) => setS({ ...s, weight: Number(e.target.value) })} /></div>
        )}
        {s.kind === 'topic' && (
          <div className="ou-setting"><div>{t('scoreFactor')}<div className="ol-hint">{t('scoreFactorHint')}</div></div>
            <input className="ou-input ol-num-input" type="number" min={0.1} max={10} step={0.1} aria-label={t('scoreFactor')} value={s.factor ?? 1} onChange={(e) => setS({ ...s, factor: Number(e.target.value) })} /></div>
        )}
      </div>
      {error && <div className="ou-inline-msg ou-error ol-msg" role="alert"><Icon name="alert" /><span>{error}</span></div>}
    </Modal>
  );
}

export function SettingsDialog({ t, lang, setLang, theme, setTheme, settings, setSettings, info, errText, onClose, onDbSaved }: {
  t: Tr; lang: Lang; setLang: (l: Lang) => void; theme: string; setTheme: (t: string) => void; settings: Settings; setSettings: (s: Settings) => void; info: Info | null;
  errText: (e: unknown) => string; onClose: () => void; onDbSaved: () => void;
}) {
  const set = (x: Partial<Settings>) => setSettings({ ...settings, ...x });
  const [db, setDb] = useState<DbSettings | null>(null);
  const [dbError, setDbError] = useState<string | null>(null);
  useEffect(() => { api.settingsGet().then(setDb, (e) => setDbError(errText(e))); }, []);
  const setDbValue = async (x: Partial<Pick<DbSettings, 'scheduler' | 'retention' | 'repeat_target' | 'shuffle_choices'>>) => {
    setDbError(null);
    try { setDb(await api.settingsSet(x)); onDbSaved(); } catch (e) { setDbError(errText(e)); }
  };
  const locale = lang === 'de' ? 'de-CH' : 'en-GB';
  return (
    <Modal title={t('settings')} className="ol-settings" onClose={onClose} footer={<button className="ou-btn ou-primary" autoFocus onClick={onClose}>{t('ok')}</button>}>
      <div className="ou-settings">
        <div className="ou-setting"><div>{t('language')}</div><select className="ou-select" aria-label={t('language')} value={lang} onChange={(e) => setLang(e.target.value as Lang)}><option value="en">English</option><option value="de">Deutsch</option></select></div>
        <div className="ou-setting"><div>{t('theme')}</div><select className="ou-select" aria-label={t('theme')} value={theme} onChange={(e) => setTheme(e.target.value)}><option value="system">{t('theme.system')}</option><option value="light">{t('theme.light')}</option><option value="dark">{t('theme.dark')}</option></select></div>
        <div className="ou-setting"><div>{t('newPerSession')}<div className="ol-hint">{t('newPerSessionHint')}</div></div>
          <input className="ou-input ol-num-input" type="number" min={0} max={200} aria-label={t('newPerSession')} value={settings.newPerSession} onChange={(e) => set({ newPerSession: Math.max(0, Math.min(200, Math.round(Number(e.target.value) || 0))) })} /></div>
        <div className="ou-setting"><div>{t('practiceOriginDefault')}</div>
          <select className="ou-select" aria-label={t('practiceOriginDefault')} value={settings.practiceOrigin} onChange={(e) => set({ practiceOrigin: e.target.value as OriginFilter })}>
            {(['all', 'not_ai', 'ai', 'user', 'imported'] as const).map((o) => <option key={o} value={o}>{t(`originFilter.${o}`)}</option>)}
          </select></div>
        <div className="ou-setting"><div>{t('examCountDefault')}</div>
          <input className="ou-input ol-num-input" type="number" min={1} max={200} aria-label={t('examCountDefault')} value={settings.examCount} onChange={(e) => set({ examCount: Math.max(1, Math.min(200, Math.round(Number(e.target.value) || 25))) })} /></div>
        <div className="ou-setting"><div>{t('roundingDefault')}</div>
          <select className="ou-select" aria-label={t('roundingDefault')} value={settings.step} onChange={(e) => set({ step: Number(e.target.value) as Step })}>
            {[0.5, 0.25, 0.1].map((s) => <option key={s} value={s}>{fmtNum(s, lang === 'de' ? 'de-CH' : 'en-GB')}</option>)}
          </select></div>
        <div className="ou-setting"><div>{t('timeLimitDefault')}</div>
          <select className="ou-select" aria-label={t('timeLimitDefault')} value={settings.timeLimit ?? 0} onChange={(e) => set({ timeLimit: Number(e.target.value) || null })}>
            <option value={0}>{t('noLimit')}</option>
            {[10, 15, 20, 30, 45, 60, 90, 120].map((m) => <option key={m} value={m}>{t('minutesN', { n: m })}</option>)}
          </select></div>
        <div className="ou-setting"><div>{t('shuffleChoices')}<div className="ol-hint">{t('shuffleChoicesHint')}</div></div>
          <input type="checkbox" aria-label={t('shuffleChoices')} disabled={!db} checked={db?.shuffle_choices ?? true} onChange={(e) => void setDbValue({ shuffle_choices: e.target.checked })} /></div>
        <div className="ou-setting"><div>{t('scheduler')}<div className="ol-hint">{db?.scheduler === 'leitner' ? t('schedulerLeitnerHint') : t('schedulerFsrsHint')}</div></div>
          <select className="ou-select" aria-label={t('scheduler')} disabled={!db} value={db?.scheduler ?? 'fsrs'} onChange={(e) => void setDbValue({ scheduler: e.target.value as SchedulerName })}>
            <option value="fsrs">{t('schedulerFsrs')}</option>
            <option value="leitner">{t('schedulerLeitner')}</option>
          </select></div>
        <div className="ou-setting"><div>{t('retention')}<div className="ol-hint">{t('retentionHint')}</div></div>
          <select className="ou-select" aria-label={t('retention')} disabled={!db || db.scheduler !== 'fsrs'} value={db?.retention ?? 0.9} onChange={(e) => void setDbValue({ retention: Number(e.target.value) })}>
            {[0.8, 0.85, 0.9, 0.95].map((r) => <option key={r} value={r}>{fmtNum(r * 100, locale)} %</option>)}
            {db && ![0.8, 0.85, 0.9, 0.95].includes(db.retention) && <option value={db.retention}>{fmtNum(db.retention * 100, locale, 0, 1)} %</option>}
          </select></div>
        <div className="ou-setting"><div>{t('repeatTarget')}<div className="ol-hint">{t('repeatTargetHint')}</div></div>
          <input className="ou-input ol-num-input" type="number" min={1} max={10} aria-label={t('repeatTarget')} disabled={!db} value={db?.repeat_target ?? 2} onChange={(e) => { const n = Math.round(Number(e.target.value)); if (n >= 1 && n <= 10) void setDbValue({ repeat_target: n }); }} /></div>
        {info && <div className="ou-setting"><div>{t('dataFolder')}</div><code className="ol-path" title={info.db}>{info.data}</code></div>}
      </div>
      {db && <p className="ol-muted ol-footnote">{t('dbSettingsNote')}{db.migrated_from ? ` ${t('migratedFrom', { v: db.migrated_from })}` : ''}</p>}
      {dbError && <div className="ou-inline-msg ou-error ol-msg" role="alert"><Icon name="alert" /><span>{dbError}</span></div>}
    </Modal>
  );
}

export function AboutDialog({ t, info, onClose }: { t: Tr; info: Info | null; onClose: () => void }) {
  return (
    <Modal title={t('about')} className="ol-settings" onClose={onClose} footer={<button className="ou-btn ou-primary" autoFocus onClick={onClose}>{t('ok')}</button>}>
      <div className="ol-about">
        <p><b>OpenLearn {info?.version ?? ''}</b> · Apache-2.0</p>
        <p>{t('aboutText')}</p>
        <h4>{t('fsrsTitle')}</h4>
        <p>{t('fsrsText')}</p>
        {info?.fsrs && <p className="ol-muted">{info.fsrs}</p>}
        <h4>{t('algorithmTitle')}</h4>
        <p>{t('algorithmText')}</p>
        <h4>{t('timerRule')}</h4>
        <p>{t('timerRuleText')}</p>
        <h4>{t('gradingTitle')}</h4>
        <p><code>{t('gradeEq')} = 1 + 5 × {t('points')} / {t('maxPoints')}</code></p>
        <h4>{t('aiPolicyTitle')}</h4>
        <p>{t('aiPolicy')}</p>
        {info && <p className="ol-muted">{t('dataFolder')}: <code>{info.db}</code></p>}
      </div>
    </Modal>
  );
}

export function ResumeDialog({ t, locale, items, errText, onResume, onAbandoned, onClose }: {
  t: Tr; locale: string; items: Unfinished[]; errText: (e: unknown) => string; onResume: (id: number) => void; onAbandoned: (id: number) => void; onClose: () => void;
}) {
  const [asking, setAsking] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);
  const abandon = async (id: number) => {
    setError(null);
    try { await api.examAbandon(id); setAsking(null); onAbandoned(id); } catch (e) { setError(errText(e)); }
  };
  return (
    <Modal title={t('unfinishedTitle')} className="ol-resume" onClose={onClose} label={t('unfinishedTitle')}
      footer={<button className="ou-btn" onClick={onClose}>{t('later')}</button>}>
      <p>{t('unfinishedText', { n: items.length })}</p>
      <table className="ou-table ol-table ol-resume-table">
        <thead><tr><th>{t('colDate')}</th><th>{t('colSubjects')}</th><th className="ou-num">{t('answered')}</th><th className="ou-num">{t('timeUsed')}</th><th className="ou-num">{t('remaining')}</th><th /></tr></thead>
        <tbody>
          {items.map((x) => (
            <tr key={x.id} data-exam={x.id}>
              <td>{fmtDateTime(x.started, locale)}</td>
              <td title={x.subjects}><div className="ol-trunc ol-resume-subjects">{x.subjects.split(',').join(', ')}</div></td>
              <td className="ou-num">{t('answeredOf', { a: x.answered, n: x.count })}</td>
              <td className="ou-num">{fmtClock(x.active_ms)}</td>
              <td className="ou-num">{x.remaining_ms === null ? t('noLimit') : fmtClock(x.remaining_ms)}</td>
              <td className="ol-resume-actions">
                {asking === x.id ? <>
                  <span className="ol-bad-text">{t('abandonAsk')}</span>
                  <button className="ou-btn ou-danger" data-act="confirm-abandon" onClick={() => void abandon(x.id)}>{t('abandon')}</button>
                  <button className="ou-btn" onClick={() => setAsking(null)}>{t('cancel')}</button>
                </> : <>
                  <button className="ou-btn" data-act="abandon" onClick={() => setAsking(x.id)}>{t('abandon')}</button>
                  <button className="ou-btn ou-primary" data-act="resume" autoFocus={x === items[0]} onClick={() => onResume(x.id)}><Icon name="play" />{t('resume')}</button>
                </>}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
      <p className="ol-muted">{t('timerRuleText')}</p>
      {error && <div className="ou-inline-msg ou-error ol-msg" role="alert"><Icon name="alert" /><span>{error}</span></div>}
    </Modal>
  );
}

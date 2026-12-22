import { useMemo, useState, type ReactNode } from 'react';
import { api, isDesktop, parseError, type ApiError, type ClashTest, type Info, type Issue, type ModelEntry, type ModelSummary } from './api';
import type { Key, Lang, Tr } from './i18n';
import { catLabel, fmtCount, parseNum, type Locale } from './model';
import { Icon } from './ui';

export type Notify = (kind: 'ok' | 'warn' | 'error' | 'info', title: string, text?: string) => void;
export type TErr = (e: unknown) => string;
export interface C { t: Tr; tErr: TErr; locale: Locale; lang: Lang; toast: Notify; fail: (e: unknown) => void }

export const ISSUE_STATUSES = ['Open', 'In Progress', 'Resolved', 'Closed'];
export const ISSUE_PRIORITIES = ['Low', 'Normal', 'High', 'Critical'];
export const ISSUE_TYPES = ['Issue', 'Clash', 'Request', 'Remark', 'Fault'];

export function Modal({ id, title, onClose, children, footer, className = '', onSubmit }: {
  id: string; title: string; onClose: () => void; children: ReactNode; footer: ReactNode; className?: string; onSubmit?: () => void;
}) {
  const body = <div className="ou-dialog-body">{children}</div>;
  return (
    <dialog className={`ou-dialog ob-dialog ${className}`} ref={(d) => { if (d && !d.open) d.showModal(); }} onClose={onClose} aria-labelledby={`${id}-title`} data-dialog={id}>
      <header id={`${id}-title`}>{title}</header>
      {onSubmit ? (
        <form onSubmit={(e) => { e.preventDefault(); onSubmit(); }} noValidate>
          {body}
          <footer>{footer}</footer>
        </form>
      ) : (<>{body}<footer>{footer}</footer></>)}
    </dialog>
  );
}

export function Field({ label, error, children, wide, hint }: { label: string; error?: string; children: ReactNode; wide?: boolean; hint?: string }) {
  return (
    <label className={`ou-field ob-field${wide ? ' ob-wide' : ''}`}>
      <span className="ou-label">{label}</span>
      {children}
      {error ? <span className="ou-error-text" role="alert">{error}</span> : hint ? <span className="ou-hint">{hint}</span> : null}
    </label>
  );
}

export function PathInput({ value, onChange, placeholder, browse, label, t, testid, autoFocus }: {
  value: string; onChange: (v: string) => void; placeholder: string; browse: () => Promise<string | null>; label: string; t: Tr; testid: string; autoFocus?: boolean;
}) {
  return (
    <div className="ob-path">
      <input className="ou-input ou-mono" aria-label={label} placeholder={placeholder} value={value} spellCheck={false} data-testid={testid} autoFocus={autoFocus}
        onChange={(e) => onChange(e.target.value)} />
      {isDesktop() && <button type="button" className="ou-btn" onClick={() => void browse().then((p) => p && onChange(p))}><Icon name="folder" />{t('browse')}</button>}
    </div>
  );
}

const fieldError = (err: ApiError | null, field: string, tErr: TErr) => (err && err.params.key === field ? tErr(err) : undefined);

function Footer({ t, busy, ok, label, onClose, note }: { t: Tr; busy: boolean; ok: boolean; label: string; onClose: () => void; note?: string }) {
  return (
    <>
      {note && <span className="ob-foot-note">{note}</span>}
      <button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button>
      <button type="submit" className="ou-btn ou-primary" disabled={!ok || busy}>{busy && <span className="ou-spinner" />}{label}</button>
    </>
  );
}

function useBusy() {
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<ApiError | null>(null);
  const run = async (f: () => Promise<void>) => {
    if (busy) return;
    setBusy(true); setErr(null);
    try { await f(); } catch (e) { setErr(parseError(e)); } finally { setBusy(false); }
  };
  return { busy, err, run };
}

export function AddModelDialog({ c, info, onClose, onAdded }: { c: C; info: Info | null; onClose: () => void; onAdded: (e: ModelEntry, s: ModelSummary) => void }) {
  const { t } = c;
  const [path, setPath] = useState('');
  const [disc, setDisc] = useState('');
  const { busy, err, run } = useBusy();
  const save = () => run(async () => { const r = await api.addModel(path.trim(), disc || undefined); onAdded(r.entry, r.summary); });
  return (
    <Modal id="add-model" title={t('addModel')} onClose={onClose} onSubmit={() => void save()}
      footer={<Footer t={t} busy={busy} ok={path.trim() !== ''} label={t('add')} onClose={onClose} note={t('addModelNote')} />}>
      {err && err.params.key === undefined && <div className="ou-inline-msg ou-error" role="alert">{c.tErr(err)}</div>}
      <Field label={`${t('field.file')} *`} hint={t('addModelHint')} wide>
        <PathInput value={path} onChange={setPath} placeholder={t('ifcPlaceholder')} browse={() => api.pickFile('ifc')} label={t('field.file')} t={t} testid="add-path" autoFocus />
      </Field>
      <Field label={t('field.discipline')} error={fieldError(err, 'discipline', c.tErr)} hint={t('disciplineHint')} wide>
        <select className="ou-select" aria-label={t('field.discipline')} value={disc} onChange={(e) => setDisc(e.target.value)}>
          <option value="">{t('disc.auto')}</option>
          {(info?.disciplines ?? []).map((d) => <option key={d} value={d}>{t(`disc.${d}` as Key)}</option>)}
        </select>
      </Field>
    </Modal>
  );
}

function SetPicker({ c, label, models, summaries, value, onChange, testid }: {
  c: C; label: string; models: ModelEntry[]; summaries: Record<string, ModelSummary>; value: { models: string[]; categories: string[] }; onChange: (v: { models: string[]; categories: string[] }) => void; testid: string;
}) {
  const { t } = c;
  const cats = useMemo(() => {
    const m = new Map<string, number>();
    for (const id of value.models.length ? value.models : models.map((x) => x.id)) for (const [k, n] of Object.entries(summaries[id]?.categories ?? {})) m.set(k, (m.get(k) ?? 0) + n);
    return [...m.entries()].sort((a, b) => a[0].localeCompare(b[0]));
  }, [value.models, models, summaries]);
  const toggle = (l: string[], x: string) => (l.includes(x) ? l.filter((y) => y !== x) : [...l, x]);
  return (
    <fieldset className="ob-set" data-testid={testid}>
      <legend>{label}</legend>
      <span className="ou-label">{t('field.models')}</span>
      <div className="ob-checks">
        {models.map((m) => (
          <label key={m.id} className="ou-check"><input type="checkbox" checked={value.models.includes(m.id)} onChange={() => onChange({ ...value, models: toggle(value.models, m.id) })} />{m.name}</label>
        ))}
      </div>
      <span className="ou-hint">{value.models.length ? '' : t('allModelsHint')}</span>
      <span className="ou-label">{t('field.categories')}</span>
      <div className="ob-checks ob-cats">
        {cats.map(([k, n]) => (
          <label key={k} className="ou-check"><input type="checkbox" checked={value.categories.includes(k)} onChange={() => onChange({ ...value, categories: toggle(value.categories, k) })} />{catLabel(k)} <span className="ob-muted">{fmtCount(n, c.locale)}</span></label>
        ))}
      </div>
      <span className="ou-hint">{value.categories.length ? '' : t('allCategoriesHint')}</span>
    </fieldset>
  );
}

export function ClashTestDialog({ c, test, models, summaries, onClose, onSaved }: {
  c: C; test: ClashTest | null; models: ModelEntry[]; summaries: Record<string, ModelSummary>; onClose: () => void; onSaved: (t: ClashTest) => void;
}) {
  const { t } = c;
  const [name, setName] = useState(test?.name ?? '');
  const [a, setA] = useState(test?.a ?? { models: [], categories: [] });
  const [b, setB] = useState(test?.b ?? { models: [], categories: [] });
  const [tol, setTol] = useState(String((test?.tolerance ?? 0.001) * 1000));
  const [clr, setClr] = useState(String((test?.clearance ?? 0) * 1000));
  const { busy, err, run } = useBusy();
  const tolV = parseNum(tol), clrV = parseNum(clr);
  const ok = name.trim() !== '' && tolV !== null && clrV !== null;
  const save = () => run(async () => {
    const r = await api.saveClashTest({ id: test?.id ?? '', name: name.trim(), a, b, tolerance: (tolV ?? 0) / 1000, clearance: (clrV ?? 0) / 1000, last: null });
    onSaved(r);
  });
  return (
    <Modal id="clash-test" title={test ? t('editClashTest') : t('newClashTest')} onClose={onClose} className="ob-wide-dlg" onSubmit={() => void save()}
      footer={<Footer t={t} busy={busy} ok={ok} label={t('save')} onClose={onClose} note={t('clashTestNote')} />}>
      {err && !['name', 'tolerance'].includes(String(err.params.key)) && <div className="ou-inline-msg ou-error" role="alert">{c.tErr(err)}</div>}
      <div className="ob-form">
        <Field label={`${t('field.name')} *`} error={fieldError(err, 'name', c.tErr)} wide>
          <input className="ou-input" aria-label={t('field.name')} value={name} onChange={(e) => setName(e.target.value)} autoFocus placeholder={t('clashNamePlaceholder')} />
        </Field>
        <SetPicker c={c} label={t('setA')} models={models} summaries={summaries} value={a} onChange={setA} testid="set-a" />
        <SetPicker c={c} label={t('setB')} models={models} summaries={summaries} value={b} onChange={setB} testid="set-b" />
        <Field label={t('field.tolerance')} error={fieldError(err, 'tolerance', c.tErr) ?? (tolV === null ? t('notANumber') : undefined)} hint={t('toleranceHint', { v: '1' })}>
          <div className="ou-unit"><input className="ou-input" aria-label={t('field.tolerance')} inputMode="decimal" value={tol} onChange={(e) => setTol(e.target.value)} /><span>mm</span></div>
        </Field>
        <Field label={t('field.clearance')} error={clrV === null ? t('notANumber') : undefined} hint={t('clearanceHint')}>
          <div className="ou-unit"><input className="ou-input" aria-label={t('field.clearance')} inputMode="decimal" value={clr} onChange={(e) => setClr(e.target.value)} /><span>mm</span></div>
        </Field>
      </div>
      <p className="ob-side-note">{t('clashMethodNote')}</p>
    </Modal>
  );
}

export function IssueDialog({ c, issue, authorDefault, canCapture, onClose, onSaved, capture }: {
  c: C; issue: Issue | null; authorDefault: string; canCapture: boolean; onClose: () => void; onSaved: (i: Issue) => void; capture: () => Promise<Issue['viewpoints'][number]>;
}) {
  const { t } = c;
  const [f, setF] = useState(() => ({
    title: issue?.title ?? '', description: issue?.description ?? '', topic_type: issue?.topic_type || 'Issue', status: issue?.status || 'Open', priority: issue?.priority || 'Normal',
    assigned_to: issue?.assigned_to ?? '', due_date: issue?.due_date ?? '', labels: (issue?.labels ?? []).join(', '), stage: issue?.stage ?? '',
  }));
  const [withView, setWithView] = useState(!issue && canCapture);
  const { busy, err, run } = useBusy();
  const set = (k: keyof typeof f) => (e: { target: { value: string } }) => setF((x) => ({ ...x, [k]: e.target.value }));
  const save = () => run(async () => {
    const vps = [...(issue?.viewpoints ?? [])];
    if (withView) vps.push(await capture());
    const base: Issue = issue ?? {
      guid: '', title: '', description: '', topic_type: '', status: '', priority: '', labels: [], assigned_to: '', due_date: null, stage: '', creation_date: '', creation_author: authorDefault,
      modified_date: null, modified_author: null, reference_links: [], comments: [], viewpoints: [], ifc_files: [], clash: null,
    };
    const r = await api.saveIssue({
      ...base, title: f.title.trim(), description: f.description, topic_type: f.topic_type, status: f.status, priority: f.priority, assigned_to: f.assigned_to.trim(),
      due_date: f.due_date || null, labels: f.labels.split(',').map((x) => x.trim()).filter(Boolean), stage: f.stage.trim(), viewpoints: vps,
    });
    onSaved(r);
  });
  const opt = (l: string[], cur: string) => (l.includes(cur) ? l : [...l, cur]).map((x) => <option key={x} value={x}>{t(`iv.${x}` as Key) === `iv.${x}` ? x : t(`iv.${x}` as Key)}</option>);
  return (
    <Modal id="issue" title={issue ? t('editIssue') : t('newIssue')} onClose={onClose} className="ob-wide-dlg" onSubmit={() => void save()}
      footer={<Footer t={t} busy={busy} ok={f.title.trim() !== ''} label={t('save')} onClose={onClose} />}>
      {err && err.params.key !== 'title' && <div className="ou-inline-msg ou-error" role="alert">{c.tErr(err)}</div>}
      <div className="ob-form">
        <Field label={`${t('field.title')} *`} error={fieldError(err, 'title', c.tErr)} wide><input className="ou-input" aria-label={t('field.title')} value={f.title} onChange={set('title')} autoFocus /></Field>
        <Field label={t('field.type')}><select className="ou-select" aria-label={t('field.type')} value={f.topic_type} onChange={set('topic_type')}>{opt(ISSUE_TYPES, f.topic_type)}</select></Field>
        <Field label={t('field.status')}><select className="ou-select" aria-label={t('field.status')} value={f.status} onChange={set('status')}>{opt(ISSUE_STATUSES, f.status)}</select></Field>
        <Field label={t('field.priority')}><select className="ou-select" aria-label={t('field.priority')} value={f.priority} onChange={set('priority')}>{opt(ISSUE_PRIORITIES, f.priority)}</select></Field>
        <Field label={t('field.assigned')}><input className="ou-input" aria-label={t('field.assigned')} value={f.assigned_to} onChange={set('assigned_to')} placeholder="name@example.org" /></Field>
        <Field label={t('field.due')}><input className="ou-input" type="date" aria-label={t('field.due')} value={f.due_date.slice(0, 10)} onChange={set('due_date')} /></Field>
        <Field label={t('field.stage')}><input className="ou-input" aria-label={t('field.stage')} value={f.stage} onChange={set('stage')} /></Field>
        <Field label={t('field.labels')} hint={t('labelsHint')} wide><input className="ou-input" aria-label={t('field.labels')} value={f.labels} onChange={set('labels')} /></Field>
        <Field label={t('field.description')} wide><textarea className="ou-textarea" rows={4} aria-label={t('field.description')} value={f.description} onChange={set('description')} /></Field>
        <label className="ou-check ob-wide">
          <input type="checkbox" checked={withView} disabled={!canCapture} onChange={(e) => setWithView(e.target.checked)} data-testid="issue-with-view" />
          {issue ? t('addCurrentView') : t('attachCurrentView')}
        </label>
        {!canCapture && <span className="ou-hint ob-wide">{t('noViewToCapture')}</span>}
      </div>
    </Modal>
  );
}

export function BcfExportDialog({ c, count, selected, onClose, onDone }: { c: C; count: number; selected: string[]; onClose: () => void; onDone: (m: string) => void }) {
  const { t, locale } = c;
  const [path, setPath] = useState('');
  const [version, setVersion] = useState('3.0');
  const [only, setOnly] = useState(false);
  const { busy, err, run } = useBusy();
  const save = () => run(async () => {
    const r = await api.bcfExport(path.trim(), version, only ? selected : undefined);
    onDone(t('bcfExported', { n: fmtCount(r.topics, locale), v: r.version, p: r.path }));
  });
  return (
    <Modal id="bcf-export" title={t('bcfExport')} onClose={onClose} onSubmit={() => void save()}
      footer={<Footer t={t} busy={busy} ok={path.trim() !== '' && count > 0} label={t('export')} onClose={onClose} />}>
      {err && <div className="ou-inline-msg ou-error" role="alert">{c.tErr(err)}</div>}
      <p className="ob-side-note">{t('bcfExportHelp')}</p>
      <Field label={`${t('field.targetFile')} *`} hint={t('bcfFileHint')} wide>
        <PathInput value={path} onChange={setPath} placeholder={t('bcfPlaceholder')} browse={() => api.pickFile('bcf', true)} label={t('field.targetFile')} t={t} testid="bcf-export-path" autoFocus />
      </Field>
      <Field label={t('field.version')}>
        <select className="ou-select" aria-label={t('field.version')} value={version} onChange={(e) => setVersion(e.target.value)}>
          <option value="2.1">BCF 2.1</option><option value="3.0">BCF 3.0</option>
        </select>
      </Field>
      <label className="ou-check"><input type="checkbox" checked={only} disabled={!selected.length} onChange={(e) => setOnly(e.target.checked)} />{t('onlySelectedIssues', { n: selected.length })}</label>
      <p className="ob-side-note">{t('bcfDeviationNote')}</p>
    </Modal>
  );
}

export function BcfImportDialog({ c, onClose, onDone }: { c: C; onClose: () => void; onDone: (m: string, warnings: string[]) => void }) {
  const { t, locale } = c;
  const [path, setPath] = useState('');
  const { busy, err, run } = useBusy();
  const save = () => run(async () => {
    const r = await api.bcfImport(path.trim());
    onDone(t('bcfImported', { a: fmtCount(r.added, locale), u: fmtCount(r.updated, locale), v: r.report.version, w: r.report.warnings.length }), r.report.warnings);
  });
  return (
    <Modal id="bcf-import" title={t('bcfImport')} onClose={onClose} onSubmit={() => void save()}
      footer={<Footer t={t} busy={busy} ok={path.trim() !== ''} label={t('import')} onClose={onClose} />}>
      {err && <div className="ou-inline-msg ou-error" role="alert">{c.tErr(err)}</div>}
      <p className="ob-side-note">{t('bcfImportHelp')}</p>
      <Field label={`${t('field.file')} *`} wide>
        <PathInput value={path} onChange={setPath} placeholder={t('bcfPlaceholder')} browse={() => api.pickFile('bcf')} label={t('field.file')} t={t} testid="bcf-import-path" autoFocus />
      </Field>
    </Modal>
  );
}

export function ReportDialog({ c, models, onClose, onDone }: { c: C; models: ModelEntry[]; onClose: () => void; onDone: (m: string) => void }) {
  const { t, locale } = c;
  const [dir, setDir] = useState('');
  const [lang, setLang] = useState<string>(c.lang);
  const [old, setOld] = useState('');
  const [neu, setNeu] = useState('');
  const { busy, err, run } = useBusy();
  const save = () => run(async () => {
    const r = await api.report(dir.trim(), lang, old && neu ? old : undefined, old && neu ? neu : undefined);
    onDone(t('reportWritten', { n: r.files.length, c: fmtCount(r.clashes, locale), i: fmtCount(r.issues, locale), p: r.files.join(', ') }));
  });
  return (
    <Modal id="report" title={t('report')} onClose={onClose} onSubmit={() => void save()}
      footer={<Footer t={t} busy={busy} ok={dir.trim() !== '' && (!old === !neu) && (old === '' || old !== neu)} label={t('writeReport')} onClose={onClose} />}>
      {err && <div className="ou-inline-msg ou-error" role="alert">{c.tErr(err)}</div>}
      <p className="ob-side-note">{t('reportHelp')}</p>
      <Field label={`${t('field.folder')} *`} hint={t('reportFolderHint')} wide>
        <PathInput value={dir} onChange={setDir} placeholder={t('folderPlaceholder')} browse={() => api.pickFolder()} label={t('field.folder')} t={t} testid="report-dir" autoFocus />
      </Field>
      <div className="ob-form">
        <Field label={t('language')}>
          <select className="ou-select" aria-label={t('language')} value={lang} onChange={(e) => setLang(e.target.value)}>
            <option value="de">Deutsch (Schweiz)</option><option value="en">English (UK)</option>
          </select>
        </Field>
        <span />
        <Field label={t('compareOld')}>
          <select className="ou-select" aria-label={t('compareOld')} value={old} onChange={(e) => setOld(e.target.value)}>
            <option value="">{t('noComparison')}</option>{models.map((m) => <option key={m.id} value={m.id}>{m.name}</option>)}
          </select>
        </Field>
        <Field label={t('compareNew')}>
          <select className="ou-select" aria-label={t('compareNew')} value={neu} onChange={(e) => setNeu(e.target.value)}>
            <option value="">{t('noComparison')}</option>{models.map((m) => <option key={m.id} value={m.id}>{m.name}</option>)}
          </select>
        </Field>
      </div>
    </Modal>
  );
}

export function ExportTableDialog({ c, title, formats, note, write, onClose, onDone }: {
  c: C; title: string; formats: ('csv' | 'xlsx')[]; note: string; write: (path: string, format: string) => Promise<{ path: string; rows: number }>; onClose: () => void; onDone: (m: string) => void;
}) {
  const { t, locale } = c;
  const [path, setPath] = useState('');
  const [format, setFormat] = useState(formats[0]);
  const { busy, err, run } = useBusy();
  const save = () => run(async () => { const r = await write(path.trim(), format); onDone(t('tableWritten', { p: r.path, n: fmtCount(r.rows, locale) })); });
  return (
    <Modal id="export-table" title={title} onClose={onClose} onSubmit={() => void save()} footer={<Footer t={t} busy={busy} ok={path.trim() !== ''} label={t('export')} onClose={onClose} />}>
      {err && <div className="ou-inline-msg ou-error" role="alert">{c.tErr(err)}</div>}
      <p className="ob-side-note">{note}</p>
      {formats.length > 1 && (
        <Field label={t('field.format')} wide>
          <select className="ou-select" aria-label={t('field.format')} value={format} onChange={(e) => setFormat(e.target.value as typeof format)}>
            {formats.map((f) => <option key={f} value={f}>{t(`format.${f}` as Key)}</option>)}
          </select>
        </Field>
      )}
      <Field label={`${t('field.targetFile')} *`} hint={t('newFileOnly')} wide>
        <PathInput value={path} onChange={setPath} placeholder={t('tablePlaceholder')} browse={() => api.pickFile(format, true)} label={t('field.targetFile')} t={t} testid="table-path" autoFocus />
      </Field>
    </Modal>
  );
}

export function ExportCopyDialog({ c, model, onClose, onDone }: { c: C; model: ModelEntry; onClose: () => void; onDone: (m: string) => void }) {
  const { t, locale } = c;
  const [path, setPath] = useState('');
  const { busy, err, run } = useBusy();
  const save = () => run(async () => {
    const r = await api.exportCopy(model.id, path.trim());
    onDone(t('copyWritten', { p: r.path, n: fmtCount(r.placements, locale) }));
  });
  return (
    <Modal id="export-copy" title={t('exportCopyTitle', { n: model.name })} onClose={onClose} onSubmit={() => void save()}
      footer={<Footer t={t} busy={busy} ok={path.trim() !== ''} label={t('export')} onClose={onClose} />}>
      {err && <div className="ou-inline-msg ou-error" role="alert">{c.tErr(err)}</div>}
      <p className="ob-side-note">{t('exportCopyHelp')}</p>
      <Field label={`${t('field.targetFile')} *`} wide>
        <PathInput value={path} onChange={setPath} placeholder={t('ifcPlaceholder')} browse={() => api.pickFile('ifc', true)} label={t('field.targetFile')} t={t} testid="copy-path" autoFocus />
      </Field>
    </Modal>
  );
}

export function SettingsDialog({ c, info, theme, setTheme, setLang, project, onClose, onSaved }: {
  c: C; info: Info | null; theme: string; setTheme: (t: string) => void; setLang: (l: Lang) => void; project: { name: string; author: string } | null; onClose: () => void; onSaved: () => void;
}) {
  const { t } = c;
  const [name, setName] = useState(project?.name ?? '');
  const [author, setAuthor] = useState(project?.author ?? '');
  const { busy, err, run } = useBusy();
  const save = () => run(async () => { await api.setProject(name, author); onSaved(); });
  return (
    <Modal id="settings" title={t('settings')} onClose={onClose} onSubmit={() => void save()}
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('close')}</button><button type="submit" className="ou-btn ou-primary" disabled={busy}>{t('save')}</button></>}>
      {err && <div className="ou-inline-msg ou-error" role="alert">{c.tErr(err)}</div>}
      <div className="ob-form">
        <Field label={t('language')}>
          <select className="ou-select" aria-label={t('language')} value={c.lang} onChange={(e) => setLang(e.target.value as Lang)}>
            <option value="de">Deutsch (Schweiz)</option><option value="en">English (UK)</option>
          </select>
        </Field>
        <Field label={t('theme')}>
          <select className="ou-select" aria-label={t('theme')} value={theme} onChange={(e) => setTheme(e.target.value)}>
            <option value="system">{t('theme.system')}</option><option value="light">{t('theme.light')}</option><option value="dark">{t('theme.dark')}</option>
          </select>
        </Field>
        <Field label={t('field.projectName')}><input className="ou-input" aria-label={t('field.projectName')} value={name} onChange={(e) => setName(e.target.value)} /></Field>
        <Field label={t('field.author')} hint={t('authorHint')}><input className="ou-input" aria-label={t('field.author')} value={author} onChange={(e) => setAuthor(e.target.value)} /></Field>
      </div>
      <div className="ob-props-grid">
        <span>{t('dataFolder')}</span><code className="ou-mono">{info?.data ?? '–'}</code>
        <span>{t('projectFile')}</span><code className="ou-mono">{info?.project_file ?? '–'}</code>
        <span>{t('schemas')}</span><code>{(info?.schemas ?? []).join(', ')}</code>
        <span>{t('versionLabel')}</span><code>{info?.version ?? '–'}</code>
      </div>
    </Modal>
  );
}

import { useState, type ReactNode } from 'react';
import { api, isDesktop, parseError, type ApiError, type Exported, type ExportKind, type IfcData } from './api';
import { useApp, type ExportAsk } from './ctx';
import type { Key, Lang } from './i18n';
import { parseNumber } from './model';
import { Icon } from './ui';

export function Modal({ id, title, onClose, children, footer, className = '', onSubmit }: {
  id: string; title: string; onClose: () => void; children: ReactNode; footer: ReactNode; className?: string; onSubmit?: () => void;
}) {
  const body = <div className="ou-dialog-body">{children}</div>;
  return (
    <dialog className={`ou-dialog oc-dialog ${className}`} ref={(d) => { if (d && !d.open) d.showModal(); }} onClose={onClose} aria-labelledby={`${id}-title`} data-dialog={id}>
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

function Field({ label, children, hint }: { label: string; children: ReactNode; hint?: string }) {
  return (
    <label className="ou-field oc-field">
      <span className="ou-label">{label}</span>
      {children}
      {hint && <span className="ou-hint">{hint}</span>}
    </label>
  );
}

function PathInput({ value, onChange, placeholder, browse, label, testid, autoFocus }: {
  value: string; onChange: (v: string) => void; placeholder: string; browse: () => Promise<string | null>; label: string; testid: string; autoFocus?: boolean;
}) {
  const { t, fail } = useApp();
  return (
    <div className="oc-path">
      <input className="ou-input ou-mono" aria-label={label} placeholder={placeholder} value={value} spellCheck={false} data-testid={testid} autoFocus={autoFocus}
        onChange={(e) => onChange(e.target.value)} />
      {isDesktop() && <button type="button" className="ou-btn" onClick={() => void browse().then((p) => p && onChange(p), fail)}><Icon name="folder" />{t('browse')}</button>}
    </div>
  );
}

function Err({ e }: { e: ApiError | null }) {
  const { tErr } = useApp();
  return e ? <div className="ou-inline-msg ou-error" role="alert">{tErr(e)}</div> : null;
}

function Discard({ on, set }: { on: boolean; set: (v: boolean) => void }) {
  const { t, snap } = useApp();
  if (!snap.dirty) return null;
  return (
    <div className="ou-inline-msg ou-warn oc-discard">
      <label className="ou-check"><input type="checkbox" checked={on} onChange={(e) => set(e.target.checked)} data-testid="discard" />{t('discardChanges')}</label>
    </div>
  );
}

export const sepOf = (p: string) => (p.includes('\\') && !p.includes('/') ? '\\' : '/');
export const dirOf = (p: string) => { const i = Math.max(p.lastIndexOf('/'), p.lastIndexOf('\\')); return i > 0 ? p.slice(0, i) : ''; };
export const joinPath = (dir: string, name: string) => (dir ? `${dir.replace(/[\\/]+$/, '')}${sepOf(dir)}${name}` : name);
export const slug = (s: string) => s.trim().toLowerCase().replace(/[^a-z0-9äöüß]+/g, '-').replace(/^-+|-+$/g, '') || 'project';

export function NewDialog({ onClose, onDone }: { onClose: () => void; onDone: (sample: boolean) => void }) {
  const { t, snap } = useApp();
  const [name, setName] = useState('');
  const [sample, setSample] = useState(false);
  const [force, setForce] = useState(false);
  const [err, setErr] = useState<ApiError | null>(null);
  const ok = !snap.dirty || force;
  const go = async () => {
    if (!ok) return;
    try { await api.newProject(name.trim() || (sample ? t('sampleName') : t('untitled')), sample, force); onDone(sample); } catch (e) { setErr(parseError(e)); }
  };
  return (
    <Modal id="new" title={t('newProject')} onClose={onClose} onSubmit={() => void go()}
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button><button type="submit" className="ou-btn ou-primary" disabled={!ok}>{t('create')}</button></>}>
      <Err e={err} />
      <Field label={t('field.projectName')}><input className="ou-input" aria-label={t('field.projectName')} value={name} placeholder={sample ? t('sampleName') : t('untitled')} onChange={(e) => setName(e.target.value)} autoFocus /></Field>
      <label className="ou-check"><input type="checkbox" checked={sample} onChange={(e) => setSample(e.target.checked)} data-testid="with-sample" />{t('withSample')}</label>
      <p className="ou-hint oc-m0">{sample ? t('sampleExplain') : t('emptyExplain')}</p>
      <Discard on={force} set={setForce} />
    </Modal>
  );
}

export function OpenDialog({ onClose, onDone }: { onClose: () => void; onDone: (path: string) => void }) {
  const { t, snap, info } = useApp();
  const [path, setPath] = useState('');
  const [force, setForce] = useState(false);
  const [err, setErr] = useState<ApiError | null>(null);
  const ok = path.trim() !== '' && (!snap.dirty || force);
  const go = async (p = path) => {
    if (!p.trim() || (snap.dirty && !force)) return;
    try { await api.open(p.trim(), force); onDone(p.trim()); } catch (e) { setErr(parseError(e)); }
  };
  const recent = info?.recent ?? [];
  return (
    <Modal id="open" title={t('openProject')} onClose={onClose} onSubmit={() => void go()} className="oc-wide"
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button><button type="submit" className="ou-btn ou-primary" disabled={!ok}>{t('open')}</button></>}>
      <Err e={err} />
      <Field label={t('field.file')} hint={isDesktop() ? undefined : t('pathHintBrowser')}>
        <PathInput value={path} onChange={setPath} placeholder={t('projectPathPlaceholder')} browse={() => api.pickFile('project')} label={t('field.file')} testid="open-path" autoFocus />
      </Field>
      {recent.length > 0 && (
        <div className="oc-recent">
          <span className="ou-label">{t('recent')}</span>
          {recent.slice(0, 8).map((r) => <button key={r} type="button" className="oc-link ou-mono ou-trunc" title={r} onClick={() => setPath(r)} onDoubleClick={() => void go(r)}>{r}</button>)}
        </div>
      )}
      <Discard on={force} set={setForce} />
    </Modal>
  );
}

export function SaveAsDialog({ onClose, onDone }: { onClose: () => void; onDone: (path: string, backup: string | null) => void }) {
  const { t, snap, info } = useApp();
  const [path, setPath] = useState(() => snap.path ?? joinPath(info?.data ?? '', `${slug(snap.project.name)}.json`));
  const [err, setErr] = useState<ApiError | null>(null);
  const go = async () => {
    if (!path.trim()) return;
    try { const r = await api.save(path.trim()); onDone(r.path, r.backup); } catch (e) { setErr(parseError(e)); }
  };
  return (
    <Modal id="saveas" title={t('saveAs')} onClose={onClose} onSubmit={() => void go()} className="oc-wide"
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button><button type="submit" className="ou-btn ou-primary" disabled={!path.trim()}>{t('save')}</button></>}>
      <Err e={err} />
      <Field label={t('field.file')} hint={t('saveHint')}>
        <PathInput value={path} onChange={setPath} placeholder={t('projectPathPlaceholder')} browse={() => api.pickSave('project', `${slug(snap.project.name)}.json`)} label={t('field.file')} testid="save-path" autoFocus />
      </Field>
    </Modal>
  );
}

const EXT: Record<ExportKind, string> = { csv_cables: 'csv', csv_pulling: 'csv', csv_segments: 'csv', csv_materials: 'csv', csv_issues: 'csv', xlsx: 'xlsx', html: 'html', md: 'md', ifc: 'ifc',
  pdf_cutting: 'pdf', csv_cutting: 'csv', xlsx_cutting: 'xlsx', csv_progress: 'csv', pdf_labels: 'pdf', csv_labels: 'csv' };
const SUFFIX: Record<ExportKind, string> = { csv_cables: 'cables', csv_pulling: 'pulling', csv_segments: 'segments', csv_materials: 'materials', csv_issues: 'issues', xlsx: 'schedule', html: 'report', md: 'report', ifc: 'cables',
  pdf_cutting: 'cutting', csv_cutting: 'cutting', xlsx_cutting: 'cutting', csv_progress: 'progress', pdf_labels: 'labels', csv_labels: 'labels' };
export const EXPORT_KINDS = (Object.keys(EXT) as ExportKind[]).filter((k) => !k.endsWith('_labels'));

export function ExportDialog({ ask, onClose, onDone }: { ask: ExportAsk; onClose: () => void; onDone: (r: Exported) => void }) {
  const { t, snap, info, lang } = useApp();
  const kinds = ask.kinds ?? EXPORT_KINDS;
  const [kind, setKind] = useState<ExportKind>(ask.kinds?.[0] ?? 'xlsx');
  const dir = snap.path ? dirOf(snap.path) : info?.data ?? '';
  const name = (k: ExportKind) => `${slug(snap.project.name)}-${SUFFIX[k]}.${EXT[k]}`;
  const [path, setPath] = useState(() => joinPath(dir, name(kind)));
  const [olang, setOlang] = useState<string>(lang);
  const [delim, setDelim] = useState(lang === 'de' ? ';' : ',');
  const [err, setErr] = useState<ApiError | null>(null);
  const [exact, setExact] = useState(false);
  const [busy, setBusy] = useState(false);
  const pick = (k: ExportKind) => {
    setKind(k);
    const d = dirOf(path) || dir;
    setPath(joinPath(d, name(k)));
  };
  const go = async () => {
    if (!path.trim() || busy) return;
    setBusy(true);
    try { onDone(await api.exportTo(kind, path.trim(), olang, delim, { sheet: ask.sheet, exact: kind === 'csv_labels' && exact })); } catch (e) { setErr(parseError(e)); } finally { setBusy(false); }
  };
  const csv = kind.startsWith('csv');
  return (
    <Modal id="export" title={t('export')} onClose={onClose} onSubmit={() => void go()} className="oc-wide"
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button><button type="submit" className="ou-btn ou-primary" disabled={!path.trim() || busy}>{busy && <span className="ou-spinner" />}{t('export')}</button></>}>
      <Err e={err} />
      <Field label={t('field.format')}>
        <select className="ou-select" aria-label={t('field.format')} value={kind} onChange={(e) => pick(e.target.value as ExportKind)} data-testid="export-kind" autoFocus>
          {kinds.map((k) => <option key={k} value={k}>{t(`exp.${k}` as Key)}</option>)}
        </select>
      </Field>
      <p className="ou-hint oc-m0">{t(`expHint.${csv ? 'csv' : kind}` as Key)}</p>
      <Field label={t('field.file')}>
        <PathInput value={path} onChange={setPath} placeholder={t('exportPathPlaceholder')} browse={() => api.pickSave(EXT[kind], name(kind))} label={t('field.file')} testid="export-path" />
      </Field>
      <div className="oc-row oc-gap">
        {kind !== 'ifc' && (
          <Field label={t('field.outputLanguage')}>
            <select className="ou-select" aria-label={t('field.outputLanguage')} value={olang} onChange={(e) => setOlang(e.target.value)}><option value="en">English</option><option value="de">Deutsch</option></select>
          </Field>
        )}
        {csv && (
          <Field label={t('field.delimiter')}>
            <select className="ou-select" aria-label={t('field.delimiter')} value={delim} onChange={(e) => setDelim(e.target.value)}>
              <option value=";">{t('delim.semicolon')}</option><option value=",">{t('delim.comma')}</option><option value="tab">{t('delim.tab')}</option>
            </select>
          </Field>
        )}
      </div>
      {kind === 'csv_labels' && <label className="ou-check"><input type="checkbox" checked={exact} onChange={(e) => setExact(e.target.checked)} data-testid="export-exact" />{t('lab.exact')}</label>}
    </Modal>
  );
}

export function IfcDialog({ onClose, onDone }: { onClose: () => void; onDone: (msg: string) => void }) {
  const c = useApp();
  const { t, snap } = c;
  const [path, setPath] = useState('');
  const [tol, setTol] = useState(String(snap.project.settings.merge_tolerance_m));
  const [prev, setPrev] = useState<IfcData | null>(null);
  const [err, setErr] = useState<ApiError | null>(null);
  const [busy, setBusy] = useState(false);
  const read = async () => {
    if (!path.trim()) return;
    setBusy(true); setErr(null); setPrev(null);
    try { setPrev(await api.ifcPreview(path.trim())); } catch (e) { setErr(parseError(e)); } finally { setBusy(false); }
  };
  const tolN = parseNumber(tol);
  const go = async () => {
    if (!prev || tolN == null || busy) return;
    setBusy(true);
    try {
      const r = await api.ifcImport(path.trim(), tolN);
      const a = r.result;
      onDone(t('ifcResult', { s: a.segments_added, r: a.segments_replaced, n: a.nodes_added, e: a.equipment_added + a.equipment_updated, k: a.skipped }));
    } catch (e) { setErr(parseError(e)); } finally { setBusy(false); }
  };
  const kinds = prev ? Object.entries(prev.segments.reduce<Record<string, number>>((m, s) => { m[s.kind] = (m[s.kind] ?? 0) + 1; return m; }, {})) : [];
  return (
    <Modal id="ifc" title={t('importIfc')} onClose={onClose} onSubmit={() => void (prev ? go() : read())} className="oc-wide"
      footer={<><span className="oc-foot-note">{t('ifcFootNote')}</span><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button>
        {prev ? <button type="submit" className="ou-btn ou-primary" disabled={busy || tolN == null || (!prev.segments.length && !prev.equipment.length)}>{t('importN', { n: prev.segments.length + prev.equipment.length })}</button>
          : <button type="submit" className="ou-btn ou-primary" disabled={busy || !path.trim()}>{busy && <span className="ou-spinner" />}{t('readFile')}</button>}</>}>
      <Err e={err} />
      <Field label={t('field.file')} hint={isDesktop() ? undefined : t('pathHintBrowser')}>
        <PathInput value={path} onChange={(v) => { setPath(v); setPrev(null); }} placeholder={t('ifcPathPlaceholder')} browse={() => api.pickFile('ifc')} label={t('field.file')} testid="ifc-path" autoFocus />
      </Field>
      {prev && (
        <div className="oc-ifc-preview" data-testid="ifc-preview">
          <div className="ou-props oc-props">
            <span className="ou-key">{t('ifc.schema')}</span><span className="ou-val">{prev.schema || '–'}</span>
            <span className="ou-key">{t('ifc.unit')}</span><span className="ou-val">{c.num(prev.unit_m, 4)} m{prev.unit_assumed && <span className="ou-badge ou-warn oc-inline">{t('ifc.unitAssumed')}</span>}</span>
            <span className="ou-key">{t('ifc.entities')}</span><span className="ou-val">{c.num(prev.entities)}</span>
            <span className="ou-key">{t('ifc.segments')}</span><span className="ou-val" data-testid="ifc-segments">{c.num(prev.segments.length)}{kinds.length > 0 && <span className="oc-muted">&nbsp;({kinds.map(([k, n]) => `${n} × ${t(`kind.${k}` as Key)}`).join(', ')})</span>}</span>
            <span className="ou-key">{t('ifc.fittings')}</span><span className="ou-val">{c.num(prev.fittings.length)}</span>
            <span className="ou-key">{t('ifc.equipment')}</span><span className="ou-val">{c.num(prev.equipment.length)}</span>
            <span className="ou-key">{t('ifc.cableSegments')}</span><span className="ou-val">{c.num(prev.cable_segments)}</span>
            <span className="ou-key">{t('ifc.skipped')}</span><span className="ou-val">{c.num(prev.skipped.length)}</span>
          </div>
          {prev.skipped.length > 0 && (
            <ul className="oc-skipped">{prev.skipped.slice(0, 6).map((s) => <li key={s.entity}><span className="ou-mono">#{s.entity} {s.ifc_type}</span> {t(`skip.${s.reason}` as Key)}</li>)}</ul>
          )}
          <Field label={t('field.mergeTolerance')} hint={t('toleranceHint')}>
            <span className="oc-row"><input className={`ou-input oc-numin${tolN == null ? ' oc-bad' : ''}`} aria-label={t('field.mergeTolerance')} value={tol} onChange={(e) => setTol(e.target.value)} /><span className="ou-unit">m</span></span>
          </Field>
          <p className="ou-hint oc-m0">{t('ifcApplyNote')}</p>
        </div>
      )}
    </Modal>
  );
}

export function PrefsDialog({ lang, setLang, theme, setTheme, onClose }: { lang: Lang; setLang: (l: Lang) => void; theme: string; setTheme: (t: string) => void; onClose: () => void }) {
  const { t, info } = useApp();
  return (
    <Modal id="prefs" title={t('preferences')} onClose={onClose} footer={<button type="button" className="ou-btn ou-primary" onClick={onClose}>{t('close')}</button>}>
      <Field label={t('field.language')}>
        <select className="ou-select" aria-label={t('field.language')} value={lang} onChange={(e) => setLang(e.target.value as Lang)} data-testid="pref-lang">
          <option value="en">English (en-GB)</option><option value="de">Deutsch (de-CH)</option>
        </select>
      </Field>
      <Field label={t('field.theme')}>
        <select className="ou-select" aria-label={t('field.theme')} value={theme} onChange={(e) => setTheme(e.target.value)} data-testid="pref-theme">
          <option value="system">{t('theme.system')}</option><option value="light">{t('theme.light')}</option><option value="dark">{t('theme.dark')}</option>
        </select>
      </Field>
      {info && <p className="ou-hint oc-m0">{t('aboutLine', { v: info.version, d: info.data })}</p>}
    </Modal>
  );
}

const SHORTCUTS: [string, Key][] = [
  ['Ctrl+N', 'newProject'], ['Ctrl+O', 'openProject'], ['Ctrl+S', 'save'], ['Ctrl+Shift+S', 'saveAs'], ['Ctrl+Z', 'undo'], ['Ctrl+Y', 'redo'],
  ['Ctrl+F', 'searchCables'], ['Ctrl+E', 'export'], ['Ctrl+I', 'importIfc'], ['Alt+1 … 9', 'sc.views'], ['F2', 'sc.edit'], ['Del', 'delete'],
  ['V / N / S', 'sc.tools'], ['F / + / -', 'sc.zoom'], ['Esc', 'sc.escape'], ['F1', 'shortcuts'],
];

export function ShortcutsDialog({ onClose }: { onClose: () => void }) {
  const { t } = useApp();
  return (
    <Modal id="keys" title={t('shortcuts')} onClose={onClose} footer={<button type="button" className="ou-btn ou-primary" onClick={onClose}>{t('close')}</button>}>
      <table className="ou-table ou-dense"><tbody>{SHORTCUTS.map(([k, l]) => <tr key={k}><td><kbd>{k}</kbd></td><td>{t(l)}</td></tr>)}</tbody></table>
    </Modal>
  );
}

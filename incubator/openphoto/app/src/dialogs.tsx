import { useEffect, useMemo, useState } from 'react';
import { api, isDesktop, parseError, type ApiError, type ExportReport, type ExportSettings, type Failed, type ImportReport, type Info, type Photo, type ProgressEvent, type Target, type Edit } from './api';
import type { Key, Lang } from './i18n';
import { EXT, GROUPS, defaultExport, fileName, fitSize, fmtBytes, fmtCount, outputSize, templateError } from './model';
import { Field, Modal, PathInput, type UI } from './shared';

function Progress({ p, t }: { p: ProgressEvent | null; t: UI['t'] }) {
  if (!p) return <div className="ou-progress ou-indeterminate" role="progressbar" aria-label={t('working')}><span /></div>;
  const pct = p.total ? Math.round((p.done / p.total) * 100) : 0;
  return (
    <div className="op-progress" data-testid="progress">
      <div className="ou-progress" role="progressbar" aria-valuenow={pct} aria-valuemin={0} aria-valuemax={100}><span style={{ width: `${pct}%` }} /></div>
      <span className="op-muted ou-trunc">{t('progressN', { d: p.done, n: p.total })} {p.item}</span>
    </div>
  );
}

export function ImportDialog({ ui, progress, onClose, onDone }: { ui: UI; progress: ProgressEvent | null; onClose: () => void; onDone: (r: ImportReport) => void }) {
  const { t, tErr } = ui;
  const [path, setPath] = useState(() => localStorage.getItem('openphoto.lastImport') ?? '');
  const [recursive, setRecursive] = useState(true);
  const [readXmp, setReadXmp] = useState(true);
  const [err, setErr] = useState<ApiError | null>(null);
  const [job, setJob] = useState<string | null>(null);
  const run = async () => {
    const id = `import-${Date.now()}`;
    setJob(id);
    setErr(null);
    try {
      const r = await api.importFolder(path.trim(), recursive, readXmp, id);
      localStorage.setItem('openphoto.lastImport', path.trim());
      onDone(r);
    } catch (e) { setErr(parseError(e)); } finally { setJob(null); }
  };
  return (
    <Modal id="import" title={t('importTitle')} onClose={() => { if (job) void api.cancel(job); onClose(); }} onSubmit={() => void run()} className="op-import-dlg"
      footer={<>
        {job ? <button type="button" className="ou-btn" onClick={() => void api.cancel(job)}>{t('cancelJob')}</button> : <button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button>}
        <button type="submit" className="ou-btn ou-primary" disabled={!!job || !path.trim()}>{t('importNow')}</button>
      </>}>
      <p className="op-dlg-text">{t('importHelp')}</p>
      <Field label={t('field.folder')} error={err ? tErr(err) : undefined}>
        <PathInput value={path} onChange={setPath} placeholder={t('folderPlaceholder')} browse={api.pickFolder} label={t('field.folder')} t={t} testid="import-path" autoFocus />
      </Field>
      <label className="ou-check"><input type="checkbox" checked={recursive} onChange={(e) => setRecursive(e.target.checked)} />{t('includeSubfolders')}</label>
      <div>
        <label className="ou-check"><input type="checkbox" checked={readXmp} onChange={(e) => setReadXmp(e.target.checked)} aria-describedby="import-xmp-hint" data-testid="import-xmp" />{t('readSidecars')}</label>
        <p className="op-hint op-check-hint" id="import-xmp-hint">{t('readSidecarsHint')}</p>
      </div>
      {job && <Progress p={progress?.job === job ? progress : null} t={t} />}
    </Modal>
  );
}

export function FailedList({ ui, items }: { ui: UI; items: Failed[] }) {
  return <ul className="op-failed">{items.slice(0, 20).map((f, i) => <li key={i}><span className="ou-mono">{f.path}</span><span>{ui.tErr(f)}</span></li>)}</ul>;
}

export function ImportResult({ ui, r }: { ui: UI; r: ImportReport }) {
  const { t, locale } = ui;
  return (
    <div className="op-import-result">
      <p>{t('importSummary', { a: fmtCount(r.added.length, locale), k: fmtCount(r.known, locale), u: fmtCount(r.unsupported, locale), f: fmtCount(r.failed.length, locale) })}</p>
      {r.failed.length > 0 && <FailedList ui={ui} items={r.failed} />}
      {r.sidecars > 0 && <p data-testid="sidecars-read">{t('sidecarsRead', { n: fmtCount(r.sidecars, locale) })}</p>}
      {r.sidecar_issues.length > 0 && <><p>{t('sidecarIssues')}</p><FailedList ui={ui} items={r.sidecar_issues} /></>}
    </div>
  );
}

export function ExportDialog({ ui, photos, edits, progress, onClose, onDone }: {
  ui: UI; photos: Photo[]; edits: Record<number, Edit | undefined>; progress: ProgressEvent | null; onClose: () => void; onDone: (r: ExportReport) => void;
}) {
  const { t, tErr, locale } = ui;
  const [s, setS] = useState<ExportSettings>(() => ({ ...defaultExport(), ...JSON.parse(localStorage.getItem('openphoto.export') ?? '{}') }));
  const [err, setErr] = useState<ApiError | null>(null);
  const [conflicts, setConflicts] = useState<Target[] | null>(null);
  const [job, setJob] = useState<string | null>(null);
  const set = <K extends keyof ExportSettings>(k: K, v: ExportSettings[K]) => { setS((x) => ({ ...x, [k]: v })); setConflicts(null); setErr(null); };
  const tplErr = templateError(s.template);
  const ext = EXT[s.format];
  const first = photos[0];
  const preview = first ? fileName(s.template, first, s.start, ext) : '';
  const dims = useMemo(() => {
    if (!first) return null;
    const o = outputSize(first, edits[first.id] ?? { crop: { x: 0, y: 0, w: 1, h: 1 }, rotate: 0 } as Edit);
    return fitSize(o.w, o.h, s);
  }, [first, edits, s]);
  const run = async (onConflict: string) => {
    setErr(null);
    if (onConflict === 'ask') {
      try {
        const plan = await api.exportPlan(photos.map((p) => p.id), s);
        const c = plan.filter((x) => x.conflict);
        if (c.length) { setConflicts(c); return; }
      } catch (e) { setErr(parseError(e)); return; }
    }
    const id = `export-${Date.now()}`;
    setJob(id);
    localStorage.setItem('openphoto.export', JSON.stringify(s));
    try { onDone(await api.exportRun(photos.map((p) => p.id), s, onConflict === 'ask' ? 'ask' : onConflict, id)); } catch (e) { setErr(parseError(e)); } finally { setJob(null); }
  };
  const fe = (f: string) => (err && err.params.field === f ? tErr(err) : undefined);
  return (
    <Modal id="export" title={t('exportTitle', { n: photos.length })} onClose={() => { if (job) void api.cancel(job); onClose(); }} className="op-export-dlg" onSubmit={() => void run('ask')}
      footer={<>
        <span className="op-foot-note">{t('neverOverwrite')}</span>
        {job ? <button type="button" className="ou-btn" onClick={() => void api.cancel(job)} data-testid="export-cancel">{t('cancelJob')}</button> : <button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button>}
        <button type="submit" className="ou-btn ou-primary" disabled={!!job || !!tplErr || !s.dir.trim() || !!conflicts}>{t('exportNow')}</button>
      </>}>
      <div className="op-form">
        <Field label={t('field.targetFolder')} wide error={fe('dir') ?? (err && !err.params.field ? tErr(err) : undefined)}>
          <PathInput value={s.dir} onChange={(v) => set('dir', v)} placeholder={t('folderPlaceholder')} browse={api.pickFolder} label={t('field.targetFolder')} t={t} testid="export-dir" />
        </Field>
        <Field label={t('field.template')} wide error={tplErr ? t('badTemplate', { x: tplErr }) : fe('template')} hint={`${t('templateTokens')} · ${t('example')}: ${preview}`}>
          <input className="ou-input ou-mono" aria-label={t('field.template')} value={s.template} onChange={(e) => set('template', e.target.value)} spellCheck={false} />
        </Field>
        <Field label={t('field.format')}>
          <select className="ou-select" aria-label={t('field.format')} value={s.format} onChange={(e) => { const f = e.target.value as ExportSettings['format']; setS((x) => ({ ...x, format: f, bits: f === 'jpeg' ? 8 : x.bits })); setConflicts(null); }}>
            <option value="jpeg">JPEG</option><option value="png">PNG</option><option value="tiff">TIFF</option>
          </select>
        </Field>
        {s.format === 'jpeg' ? (
          <Field label={t('field.quality')}>
            <input className="ou-input" type="number" min={1} max={100} aria-label={t('field.quality')} value={s.quality} onChange={(e) => set('quality', Number(e.target.value))} />
          </Field>
        ) : (
          <Field label={t('field.bits')}>
            <select className="ou-select" aria-label={t('field.bits')} value={s.bits} onChange={(e) => set('bits', Number(e.target.value) as 8 | 16)}>
              <option value={8}>8</option><option value={16}>16</option>
            </select>
          </Field>
        )}
        <Field label={t('field.space')} hint={t('spaceHint')}>
          <select className="ou-select" aria-label={t('field.space')} value={s.space} onChange={(e) => set('space', e.target.value as ExportSettings['space'])}>
            <option value="srgb">sRGB IEC 61966-2.1</option><option value="display_p3">Display P3</option>
          </select>
        </Field>
        <Field label={t('field.resize')} hint={dims ? t('outputDims', { w: fmtCount(dims.w, locale), h: fmtCount(dims.h, locale) }) : undefined}>
          <select className="ou-select" aria-label={t('field.resize')} value={s.resize} onChange={(e) => set('resize', e.target.value as ExportSettings['resize'])}>
            <option value="none">{t('resize.none')}</option><option value="long_edge">{t('resize.long_edge')}</option><option value="fit">{t('resize.fit')}</option>
          </select>
        </Field>
        {s.resize === 'long_edge' && (
          <Field label={t('field.longEdge')} error={fe('long_edge')}>
            <input className="ou-input" type="number" aria-label={t('field.longEdge')} value={s.long_edge} onChange={(e) => set('long_edge', Number(e.target.value))} />
          </Field>
        )}
        {s.resize === 'fit' && (<>
          <Field label={t('field.maxW')} error={fe('max_w')}><input className="ou-input" type="number" aria-label={t('field.maxW')} value={s.max_w} onChange={(e) => set('max_w', Number(e.target.value))} /></Field>
          <Field label={t('field.maxH')}><input className="ou-input" type="number" aria-label={t('field.maxH')} value={s.max_h} onChange={(e) => set('max_h', Number(e.target.value))} /></Field>
        </>)}
        <Field label={t('field.outSharpen')}>
          <select className="ou-select" aria-label={t('field.outSharpen')} value={s.sharpen} onChange={(e) => set('sharpen', e.target.value as ExportSettings['sharpen'])}>
            {(['none', 'low', 'standard', 'high'] as const).map((k) => <option key={k} value={k}>{t(`sharpen.${k}` as Key)}</option>)}
          </select>
        </Field>
        <Field label={t('field.metadata')} hint={s.format === 'tiff' ? t('tiffNoExif') : s.metadata === 'all' ? t('xmpEmbedHint') : undefined}>
          <select className="ou-select" aria-label={t('field.metadata')} value={s.metadata} onChange={(e) => set('metadata', e.target.value as ExportSettings['metadata'])}>
            {(['all', 'copyright', 'none'] as const).map((k) => <option key={k} value={k}>{t(`meta.${k}` as Key)}</option>)}
          </select>
        </Field>
        <label className="ou-check op-wide"><input type="checkbox" checked={s.strip_location} disabled={s.metadata !== 'all'} onChange={(e) => set('strip_location', e.target.checked)} data-testid="strip-location" />{t('stripLocation')}</label>
      </div>
      {conflicts && (
        <div className="ou-inline-msg ou-warn op-conflicts" role="alert" data-testid="conflicts">
          <b>{t('conflictsN', { n: conflicts.length })}</b>
          <ul>{conflicts.slice(0, 6).map((c) => <li key={c.path} className="ou-mono">{c.path} · {t(`conflict.${c.conflict}` as Key)}</li>)}</ul>
          <div className="op-row-btns">
            <button type="button" className="ou-btn" onClick={() => void run('skip')}>{t('conflictSkip')}</button>
            <button type="button" className="ou-btn" onClick={() => void run('rename')}>{t('conflictRename')}</button>
            <button type="button" className="ou-btn ou-danger" onClick={() => void run('overwrite')}>{t('conflictOverwrite')}</button>
          </div>
        </div>
      )}
      {job && <Progress p={progress?.job === job ? progress : null} t={t} />}
    </Modal>
  );
}

export function ExportResult({ ui, r }: { ui: UI; r: ExportReport }) {
  const { t, locale } = ui;
  const bytes = r.written.reduce((a, w) => a + w.bytes, 0);
  return <span>{t('exportSummary', { w: fmtCount(r.written.length, locale), s: fmtCount(r.skipped.length, locale), f: fmtCount(r.failed.length, locale), b: fmtBytes(bytes, locale) })}</span>;
}

export function NameDialog({ ui, id, title, label, initial, action, onClose, onSave }: {
  ui: UI; id: string; title: string; label: string; initial: string; action: string; onClose: () => void; onSave: (name: string) => Promise<void>;
}) {
  const [name, setName] = useState(initial);
  const [err, setErr] = useState<ApiError | null>(null);
  return (
    <Modal id={id} title={title} onClose={onClose} onSubmit={() => void onSave(name).catch((e) => setErr(parseError(e)))}
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{ui.t('cancel')}</button><button type="submit" className="ou-btn ou-primary">{action}</button></>}>
      <Field label={label} error={err ? ui.tErr(err) : undefined}>
        <input className="ou-input" aria-label={label} value={name} onChange={(e) => setName(e.target.value)} autoFocus />
      </Field>
    </Modal>
  );
}

export function GroupsDialog({ ui, id, title, action, initial, withName, onClose, onSave }: {
  ui: UI; id: string; title: string; action: string; initial: string[]; withName?: boolean; onClose: () => void; onSave: (groups: string[], name: string) => Promise<void>;
}) {
  const { t, tErr } = ui;
  const [groups, setGroups] = useState<string[]>(initial);
  const [name, setName] = useState('');
  const [err, setErr] = useState<ApiError | null>(null);
  return (
    <Modal id={id} title={title} onClose={onClose} onSubmit={() => void onSave(groups, name).catch((e) => setErr(parseError(e)))}
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button><button type="submit" className="ou-btn ou-primary" disabled={!groups.length || (withName && !name.trim())}>{action}</button></>}>
      {withName && (
        <Field label={t('field.name')} error={err && err.params.field === 'name' ? tErr(err) : undefined}>
          <input className="ou-input" aria-label={t('field.name')} value={name} onChange={(e) => setName(e.target.value)} autoFocus />
        </Field>
      )}
      <fieldset className="op-groups">
        <legend>{t('settingsGroups')}</legend>
        {GROUPS.map((g) => (
          <label key={g} className="ou-check"><input type="checkbox" checked={groups.includes(g)} onChange={(e) => setGroups((x) => (e.target.checked ? [...x, g] : x.filter((y) => y !== g)))} />{t(`group.${g}` as Key)}</label>
        ))}
        <div className="op-row-btns">
          <button type="button" className="ou-btn op-small" onClick={() => setGroups([...GROUPS])}>{t('all')}</button>
          <button type="button" className="ou-btn op-small" onClick={() => setGroups([])}>{t('none')}</button>
        </div>
      </fieldset>
      {err && err.params.field !== 'name' && <p className="ou-error-text" role="alert">{tErr(err)}</p>}
    </Modal>
  );
}

export function PathDialog({ ui, id, title, label, action, kind, onClose, onSave }: {
  ui: UI; id: string; title: string; label: string; action: string; kind: 'file' | 'folder'; onClose: () => void; onSave: (path: string) => Promise<void>;
}) {
  const [path, setPath] = useState('');
  const [err, setErr] = useState<ApiError | null>(null);
  return (
    <Modal id={id} title={title} onClose={onClose} onSubmit={() => void onSave(path.trim()).catch((e) => setErr(parseError(e)))}
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{ui.t('cancel')}</button><button type="submit" className="ou-btn ou-primary" disabled={!path.trim()}>{action}</button></>}>
      <Field label={label} error={err ? ui.tErr(err) : undefined}>
        <PathInput value={path} onChange={setPath} placeholder={kind === 'file' ? ui.t('filePlaceholder') : ui.t('folderPlaceholder')} browse={kind === 'file' ? () => api.pickFile('preset') : api.pickFolder} label={label} t={ui.t} testid={`${id}-path`} autoFocus />
      </Field>
    </Modal>
  );
}

export function SettingsDialog({ ui, lang, setLang, theme, setTheme, info, onClose }: {
  ui: UI; lang: Lang; setLang: (l: Lang) => void; theme: string; setTheme: (t: string) => void; info: Info | null; onClose: () => void;
}) {
  const { t } = ui;
  const [desktop] = useState(isDesktop);
  useEffect(() => {}, []);
  return (
    <Modal id="settings" title={t('settings')} onClose={onClose} footer={<button type="button" className="ou-btn ou-primary" onClick={onClose}>{t('close')}</button>}>
      <div className="op-form">
        <Field label={t('field.language')}>
          <select className="ou-select" aria-label={t('field.language')} value={lang} onChange={(e) => setLang(e.target.value as Lang)}>
            <option value="en">English (UK)</option><option value="de">Deutsch (Schweiz)</option>
          </select>
        </Field>
        <Field label={t('field.theme')}>
          <select className="ou-select" aria-label={t('field.theme')} value={theme} onChange={(e) => setTheme(e.target.value)}>
            <option value="dark">{t('theme.dark')}</option><option value="light">{t('theme.light')}</option><option value="system">{t('theme.system')}</option>
          </select>
        </Field>
      </div>
      {info && (
        <div className="op-about">
          <div className="op-kv"><span>{t('field.version')}</span><span>{info.version}{desktop ? '' : ` · ${t('browserMode')}`}</span></div>
          <div className="op-kv"><span>{t('field.catalogue')}</span><span className="ou-mono">{info.catalog}</span></div>
          <div className="op-kv"><span>{t('field.rawDecoder')}</span><span>{info.raw_decoder ?? t('rawOff')}</span></div>
          <div className="op-kv"><span>{t('field.processing')}</span><span>{t('cpuThreads', { n: info.threads })}</span></div>
          <div className="op-kv"><span>{t('field.formats')}</span><span className="ou-mono">{[...info.raster, ...info.raw].join(' ')}</span></div>
          <p className="op-hint">{t('pipelineNote')}</p>
        </div>
      )}
    </Modal>
  );
}

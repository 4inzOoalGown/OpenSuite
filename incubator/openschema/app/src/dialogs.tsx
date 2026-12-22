import { useEffect, useRef, useState, type ReactNode } from 'react';
import { api, isDesktop, parseError, type Cable, type Component, type Device, type Numbering, type Tag } from './api';
import type { Tr } from './i18n';
import { tagFull } from './model';

export function Dialog({ name, title, children, footer, onClose, wide }: { name: string; title: string; children: ReactNode; footer: ReactNode; onClose: () => void; wide?: boolean }) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => { const d = ref.current; if (d && !d.open) d.showModal(); }, []);
  return (
    <dialog ref={ref} className={`ou-dialog${wide ? ' os-wide' : ''}`} data-dialog={name} onClose={onClose} onCancel={(e) => { e.preventDefault(); onClose(); }} aria-label={title}>
      <form method="dialog" onSubmit={(e) => e.preventDefault()}>
        <header>{title}</header>
        <div className="ou-dialog-body">{children}</div>
        <footer>{footer}</footer>
      </form>
    </dialog>
  );
}

export function Field({ label, children, hint }: { label: string; children: ReactNode; hint?: string }) {
  return (
    <label className="ou-field">
      <span className="ou-label">{label}</span>
      {children}
      {hint && <span className="ou-hint">{hint}</span>}
    </label>
  );
}

export type PathKind = 'open' | 'save' | 'pdf' | 'dxf' | 'csv' | 'changes' | 'state' | 'block_import' | 'block_export';
const PICK: Partial<Record<PathKind, string>> = { open: 'project', save: 'project', changes: 'pdf', state: 'pdf', block_import: 'block', block_export: 'block' };
const READS: PathKind[] = ['open', 'block_import'];

export function PathDialog({ t, kind, initial, onClose, onSubmit, csvKinds, pageScope }: {
  t: Tr; kind: PathKind; initial: string; onClose: () => void;
  onSubmit: (path: string, opts: { csv: string; scope: 'all' | 'page' }) => Promise<string | null>;
  csvKinds?: string[]; pageScope?: boolean;
}) {
  const [path, setPath] = useState(initial);
  const [csv, setCsv] = useState('wires');
  const [scope, setScope] = useState<'all' | 'page'>('all');
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const folder = kind === 'dxf';
  const browse = async () => {
    try {
      const p = folder ? await api.pickFolder() : await api.pickFile(PICK[kind] ?? kind, !READS.includes(kind));
      if (p) setPath(p);
    } catch (e) { setErr(parseError(e).message); }
  };
  const submit = async () => {
    setBusy(true);
    setErr(null);
    try { const e = await onSubmit(path.trim(), { csv, scope }); if (e) setErr(e); } finally { setBusy(false); }
  };
  return (
    <Dialog name={`path-${kind}`} title={t(`path.${kind}`)} onClose={onClose} footer={<>
      <button className="ou-btn" type="button" onClick={onClose}>{t('cancel')}</button>
      <button className="ou-btn ou-primary" type="submit" disabled={!path.trim() || busy} onClick={() => void submit()}>{busy && <span className="ou-spinner" />}{t(`pathAction.${kind}`)}</button>
    </>}>
      {kind === 'csv' && csvKinds && (
        <Field label={t('report')}>
          <select className="ou-select" value={csv} onChange={(e) => setCsv(e.target.value)} aria-label={t('report')}>
            {csvKinds.map((k) => <option key={k} value={k}>{t(`tab.${k}`)}</option>)}
          </select>
        </Field>
      )}
      {pageScope && (
        <Field label={t('pagesToExport')}>
          <select className="ou-select" value={scope} onChange={(e) => setScope(e.target.value as 'all' | 'page')} aria-label={t('pagesToExport')}>
            <option value="all">{t('allPages')}</option>
            <option value="page">{t('currentPage')}</option>
          </select>
        </Field>
      )}
      <Field label={folder ? t('folder') : t('file')} hint={t(`pathHint.${kind}`)}>
        <div className="os-pathrow">
          <input className="ou-input" data-testid="path-input" aria-label={folder ? t('folder') : t('file')} value={path} spellCheck={false} autoFocus onChange={(e) => setPath(e.target.value)} placeholder={t('absolutePath')} />
          {isDesktop() && <button className="ou-btn" type="button" onClick={() => void browse()}>{t('browse')}</button>}
        </div>
      </Field>
      {err && <p className="ou-inline-msg ou-error" role="alert">{err}</p>}
    </Dialog>
  );
}

export function NumberDialog({ t, numbering, onClose, onRun }: { t: Tr; numbering: Numbering; onClose: () => void; onRun: (n: Numbering, mode: 'all' | 'new') => Promise<void> }) {
  const [n, setN] = useState<Numbering>(numbering);
  const [mode, setMode] = useState<'all' | 'new'>('new');
  const [busy, setBusy] = useState(false);
  const example = n.scheme === 'page_column' ? `${n.prefix}3.4.1` : `${n.prefix}${String(n.start).padStart(n.digits, '0')}`;
  return (
    <Dialog name="number" title={t('numberTitle')} onClose={onClose} footer={<>
      <button className="ou-btn" type="button" onClick={onClose}>{t('cancel')}</button>
      <button className="ou-btn ou-primary" type="submit" disabled={busy} onClick={async () => { setBusy(true); try { await onRun(n, mode); } finally { setBusy(false); } }}>{t('numberRun')}</button>
    </>}>
      <p className="os-help">{t('numberHelp')}</p>
      <Field label={t('scheme')}>
        <select className="ou-select" aria-label={t('scheme')} value={n.scheme} onChange={(e) => setN({ ...n, scheme: e.target.value as Numbering['scheme'] })}>
          <option value="potential">{t('scheme.potential')}</option>
          <option value="page_column">{t('scheme.page_column')}</option>
          <option value="wire">{t('scheme.wire')}</option>
        </select>
      </Field>
      <div className="os-grid3">
        <Field label={t('prefix')}><input className="ou-input" aria-label={t('prefix')} value={n.prefix} onChange={(e) => setN({ ...n, prefix: e.target.value })} /></Field>
        <Field label={t('start')}><input className="ou-input" aria-label={t('start')} type="number" min={0} value={n.start} onChange={(e) => setN({ ...n, start: Math.max(0, Number(e.target.value) || 0) })} /></Field>
        <Field label={t('digits')}><input className="ou-input" aria-label={t('digits')} type="number" min={0} max={9} value={n.digits} onChange={(e) => setN({ ...n, digits: Math.min(9, Math.max(0, Number(e.target.value) || 0)) })} /></Field>
      </div>
      <label className="ou-check"><input type="checkbox" checked={n.potential_names} onChange={(e) => setN({ ...n, potential_names: e.target.checked })} />{t('potentialNames')}</label>
      <fieldset className="os-radios">
        <legend className="ou-label">{t('numberMode')}</legend>
        <label className="ou-check"><input type="radio" name="mode" checked={mode === 'new'} onChange={() => setMode('new')} />{t('mode.new')}</label>
        <label className="ou-check"><input type="radio" name="mode" checked={mode === 'all'} onChange={() => setMode('all')} />{t('mode.all')}</label>
      </fieldset>
      <p className="ou-hint">{t('numberExample', { x: example })}</p>
    </Dialog>
  );
}

export function DeviceDialog({ t, lang, components, device, suggest, onClose, onSave }: {
  t: Tr; lang: string; components: Component[]; device: Device | null; suggest: Tag; onClose: () => void; onSave: (tag: Tag, component: string, description: string) => string | null;
}) {
  const [tag, setTag] = useState<Tag>(device?.tag ?? suggest);
  const [component, setComponent] = useState(device?.component ?? '');
  const [desc, setDesc] = useState(device?.description ?? '');
  const [err, setErr] = useState<string | null>(null);
  return (
    <Dialog name="device" title={device ? t('editDevice', { t: tagFull(device.tag) }) : t('newDevice')} onClose={onClose} footer={<>
      <button className="ou-btn" type="button" onClick={onClose}>{t('cancel')}</button>
      <button className="ou-btn ou-primary" type="submit" disabled={!tag.product.trim()} onClick={() => setErr(onSave({ function: tag.function.trim(), location: tag.location.trim(), product: tag.product.trim() }, component, desc))}>{t('save')}</button>
    </>}>
      <p className="os-help">{t('tagHelp')}</p>
      <div className="os-grid3">
        <Field label={t('aspect.function')}><input className="ou-input" aria-label={t('aspect.function')} value={tag.function} onChange={(e) => setTag({ ...tag, function: e.target.value.replace(/[=+-]/g, '') })} /></Field>
        <Field label={t('aspect.location')}><input className="ou-input" aria-label={t('aspect.location')} value={tag.location} onChange={(e) => setTag({ ...tag, location: e.target.value.replace(/[=+-]/g, '') })} /></Field>
        <Field label={t('aspect.product')}><input className="ou-input" aria-label={t('aspect.product')} value={tag.product} autoFocus onChange={(e) => setTag({ ...tag, product: e.target.value.replace(/[=+-]/g, '') })} /></Field>
      </div>
      <p className="ou-hint">{t('tagPreview')}: <b className="ou-mono">{tagFull(tag) || '–'}</b></p>
      <Field label={t('component')} hint={t('genericNote')}>
        <select className="ou-select" aria-label={t('component')} value={component} onChange={(e) => setComponent(e.target.value)}>
          <option value="">{t('noComponent')}</option>
          {components.filter((c) => c.kind !== 'cable').map((c) => <option key={c.id} value={c.id}>{c.description[lang] ?? c.id}</option>)}
        </select>
      </Field>
      <Field label={t('description')}><input className="ou-input" aria-label={t('description')} value={desc} onChange={(e) => setDesc(e.target.value)} /></Field>
      {err && <p className="ou-inline-msg ou-error" role="alert">{err}</p>}
    </Dialog>
  );
}

export function CableDialog({ t, lang, components, cable, suggest, onClose, onSave }: {
  t: Tr; lang: string; components: Component[]; cable: Cable | null; suggest: Tag; onClose: () => void;
  onSave: (tag: Tag, component: string, cores: string[], length: number | null) => string | null;
}) {
  const cables = components.filter((c) => c.kind === 'cable');
  const [tag, setTag] = useState<Tag>(cable?.tag ?? suggest);
  const [component, setComponent] = useState(cable?.component ?? cables[0]?.id ?? '');
  const [cores, setCores] = useState((cable?.cores ?? cables[0]?.cores ?? []).join(', '));
  const [len, setLen] = useState(cable?.length_m != null ? String(cable.length_m) : '');
  const [err, setErr] = useState<string | null>(null);
  return (
    <Dialog name="cable" title={cable ? t('editCable', { t: tagFull(cable.tag) }) : t('newCable')} onClose={onClose} footer={<>
      <button className="ou-btn" type="button" onClick={onClose}>{t('cancel')}</button>
      <button className="ou-btn ou-primary" type="submit" disabled={!tag.product.trim()} onClick={() => {
        const list = cores.split(',').map((c) => c.trim()).filter(Boolean);
        const l = len.trim() ? Number(len.replace(',', '.')) : null;
        setErr(onSave(tag, component, list, l != null && Number.isFinite(l) ? l : null));
      }}>{t('save')}</button>
    </>}>
      <div className="os-grid3">
        <Field label={t('aspect.function')}><input className="ou-input" aria-label={t('aspect.function')} value={tag.function} onChange={(e) => setTag({ ...tag, function: e.target.value.replace(/[=+-]/g, '') })} /></Field>
        <Field label={t('aspect.location')}><input className="ou-input" aria-label={t('aspect.location')} value={tag.location} onChange={(e) => setTag({ ...tag, location: e.target.value.replace(/[=+-]/g, '') })} /></Field>
        <Field label={t('aspect.product')}><input className="ou-input" aria-label={t('aspect.product')} value={tag.product} onChange={(e) => setTag({ ...tag, product: e.target.value.replace(/[=+-]/g, '') })} /></Field>
      </div>
      <Field label={t('component')} hint={t('genericNote')}>
        <select className="ou-select" aria-label={t('component')} value={component} onChange={(e) => { setComponent(e.target.value); const c = cables.find((x) => x.id === e.target.value); if (c) setCores(c.cores.join(', ')); }}>
          {cables.map((c) => <option key={c.id} value={c.id}>{c.description[lang] ?? c.id}</option>)}
        </select>
      </Field>
      <Field label={t('cores')} hint={t('coresHint')}><input className="ou-input" aria-label={t('cores')} value={cores} onChange={(e) => setCores(e.target.value)} /></Field>
      <Field label={t('lengthM')}><input className="ou-input" aria-label={t('lengthM')} inputMode="decimal" value={len} onChange={(e) => setLen(e.target.value)} /></Field>
      {err && <p className="ou-inline-msg ou-error" role="alert">{err}</p>}
    </Dialog>
  );
}

export function SettingsDialog({ t, lang, setLang, theme, setTheme, version, onClose }: { t: Tr; lang: string; setLang: (l: 'en' | 'de') => void; theme: string; setTheme: (t: string) => void; version: string; onClose: () => void }) {
  return (
    <Dialog name="settings" title={t('settings')} onClose={onClose} footer={<button className="ou-btn ou-primary" type="button" onClick={onClose}>{t('close')}</button>}>
      <Field label={t('language')}>
        <select className="ou-select" aria-label={t('language')} value={lang} onChange={(e) => setLang(e.target.value as 'en' | 'de')}>
          <option value="en">English (en-GB)</option>
          <option value="de">Deutsch (de-CH)</option>
        </select>
      </Field>
      <Field label={t('theme')}>
        <select className="ou-select" aria-label={t('theme')} value={theme} onChange={(e) => setTheme(e.target.value)}>
          <option value="system">{t('theme.system')}</option>
          <option value="light">{t('theme.light')}</option>
          <option value="dark">{t('theme.dark')}</option>
        </select>
      </Field>
      <p className="ou-hint">{t('version', { v: version })}</p>
      <p className="ou-hint">{t('aboutNote')}</p>
    </Dialog>
  );
}

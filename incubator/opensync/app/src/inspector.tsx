import { useEffect, useState } from 'react';
import { api, parseError, type ApiError, type Conflict, type Device, type FileRow, type Folder, type Overview, type Session, type VersionRow } from './api';
import { Field, type Notify, type TErr } from './dialogs';
import { codeText, type Key, type Tr } from './i18n';
import { fmtBytes, fmtCount, fmtDate, fmtDateSec, fmtDuration, fmtRate, lines, rate, shortId, type Locale } from './model';
import { Icon } from './ui';

type P = { t: Tr; tErr: TErr; locale: Locale; toast: Notify; reload: () => Promise<void> };

const devName = (ov: Overview | null, id: string | null | undefined) => {
  if (!id) return '–';
  const d = ov?.devices.find((x) => x.id === id || x.id.startsWith(id));
  return d?.name || shortId(id);
};

export function FolderSettings({ f, ov, t, tErr, locale, toast, reload }: P & { f: Folder; ov: Overview }) {
  const init = () => ({
    label: f.label,
    ignore: f.ignore.join('\n'),
    include: f.include.join('\n'),
    keep: String(f.versioning.keep), days: String(f.versioning.days),
    pct: String(f.guard.max_percent), count: String(f.guard.max_count), min: String(f.guard.min_files),
    shares: Object.fromEntries(ov.devices.map((d) => {
      const s = f.shares.find((x) => x.device === d.id);
      return [d.id, { on: !!s, include: (s?.include ?? []).join(', ') }];
    })) as Record<string, { on: boolean; include: string }>,
  });
  const [s, setS] = useState(init);
  const [err, setErr] = useState<ApiError | null>(null);
  const [busy, setBusy] = useState(false);
  const key = JSON.stringify([f.id, f.label, f.ignore, f.include, f.versioning, f.guard, f.shares, ov.devices.map((d) => d.id)]);
  useEffect(() => { setS(init()); setErr(null); }, [key]);
  const dirty = JSON.stringify(s) !== JSON.stringify(init());
  const num = (x: string) => /^\d+$/.test(x.trim());
  const valid = s.label.trim() !== '' && [s.keep, s.days, s.pct, s.count, s.min].every(num) && Number(s.pct) <= 100;
  const save = async () => {
    setBusy(true);
    try {
      await api.updateFolder(f.id, {
        label: s.label, ignore: lines(s.ignore), include: lines(s.include),
        versioning: { keep: Number(s.keep), days: Number(s.days) },
        guard: { max_percent: Number(s.pct), max_count: Number(s.count), min_files: Number(s.min) },
        shares: Object.entries(s.shares).filter(([, v]) => v.on).map(([device, v]) => ({ device, include: v.include.split(',').map((x) => x.trim()).filter(Boolean) })),
      });
      toast('ok', t('folderSaved', { n: s.label }));
      setErr(null);
      await reload();
    } catch (e) { setErr(parseError(e)); } finally { setBusy(false); }
  };
  const c = f.counts;
  const r = f.last_report;
  return (
    <div className="os-insp" data-testid="folder-settings">
      <div className="ou-props os-props">
        <span className="ou-key">{t('field.folderId')}</span><span className="ou-val ou-mono">{f.id}</span>
        <span className="ou-key">{t('field.path')}</span><span className="ou-val ou-mono">{f.path}</span>
        <span className="ou-key">{t('field.files')}</span><span className="ou-val">{c ? t('filesSize', { n: fmtCount(c.files, locale), s: fmtBytes(c.bytes, locale) }) : <span className="os-muted">{t('notScanned')}</span>}</span>
        <span className="ou-key">{t('field.deletedEntries')}</span><span className="ou-val">{c ? fmtCount(c.deleted, locale) : '–'}</span>
        <span className="ou-key">{t('field.lastSync')}</span><span className="ou-val">{f.last_sync ? `${fmtDate(f.last_sync, locale)} · ${devName(ov, f.last_device)}` : <span className="os-muted">{t('never')}</span>}</span>
        {r && <><span className="ou-key">{t('field.lastResult')}</span><span className="ou-val">{t('reportLine', { i: fmtCount(r.files_in, locale), d: fmtCount(r.deleted, locale), c: fmtCount(r.conflicts, locale), b: fmtBytes(r.bytes_in, locale), u: fmtBytes(r.reused + r.resumed, locale) })}</span></>}
        {f.watch && <><span className="ou-key">{t('field.changes')}</span><span className={`ou-val${f.watch === 'active' ? '' : ' os-warn'}`} title={f.watch_error ?? undefined} data-testid="watch-state">{f.watch === 'active' ? t('watchActive') : t(`watch.${f.watch}` as Key, { n: ov.info.interval_secs })}</span></>}
        {r && r.failed.length > 0 && <><span className="ou-key">{t('field.failed')}</span><span className="ou-val os-warn">{r.failed.slice(0, 5).map((x) => `${x.path || '–'}: ${codeText(t, x.code, x.message)}`).join('\n')}</span></>}
      </div>
      {err && !err.params.field && <div className="ou-inline-msg ou-error" role="alert">{tErr(err)}</div>}
      <form className="os-form1" onSubmit={(e) => { e.preventDefault(); if (valid && dirty) void save(); }}>
        <Field label={t('field.label')}><input className="ou-input" aria-label={t('field.label')} value={s.label} onChange={(e) => setS({ ...s, label: e.target.value })} /></Field>
        <h4>{t('sharedWith')}</h4>
        {ov.devices.length === 0 && <p className="os-side-note">{t('noDevicesYet')}</p>}
        {ov.devices.map((d) => (
          <div key={d.id} className="os-share-row">
            <label className="ou-check"><input type="checkbox" aria-label={t('shareWithN', { n: d.name || shortId(d.id) })} checked={s.shares[d.id]?.on ?? false}
              onChange={(e) => setS({ ...s, shares: { ...s.shares, [d.id]: { on: e.target.checked, include: s.shares[d.id]?.include ?? '' } } })} />{d.name || shortId(d.id)}</label>
            <input className="ou-input" aria-label={t('onlySubfoldersFor', { n: d.name || shortId(d.id) })} placeholder={t('allSubfolders')} disabled={!s.shares[d.id]?.on}
              value={s.shares[d.id]?.include ?? ''} onChange={(e) => setS({ ...s, shares: { ...s.shares, [d.id]: { on: true, include: e.target.value } } })} />
          </div>
        ))}
        <h4>{t('selective')}</h4>
        <Field label={t('field.ignore')} hint={t('ignoreHint')} error={err?.code === 'bad_pattern' ? tErr(err) : undefined}>
          <textarea className="ou-textarea ou-mono os-area" aria-label={t('field.ignore')} data-testid="ignore" rows={3} spellCheck={false} value={s.ignore} onChange={(e) => setS({ ...s, ignore: e.target.value })} />
        </Field>
        <Field label={t('field.include')} hint={t('includeHint')} error={err?.code === 'bad_subfolder' ? tErr(err) : undefined}>
          <textarea className="ou-textarea ou-mono os-area" aria-label={t('field.include')} data-testid="include" rows={2} spellCheck={false} value={s.include} onChange={(e) => setS({ ...s, include: e.target.value })} />
        </Field>
        <h4>{t('versioning')}</h4>
        <div className="os-pair">
          <Field label={t('field.keep')} hint={t('keepHint')}><input className="ou-input" inputMode="numeric" aria-label={t('field.keep')} value={s.keep} onChange={(e) => setS({ ...s, keep: e.target.value })} /></Field>
          <Field label={t('field.days')} hint={t('daysHint')}><input className="ou-input" inputMode="numeric" aria-label={t('field.days')} value={s.days} onChange={(e) => setS({ ...s, days: e.target.value })} /></Field>
        </div>
        <h4>{t('guard')}</h4>
        <p className="os-side-note">{t('guardHelp')}</p>
        <div className="os-pair os-pair3">
          <Field label={t('field.pct')}><input className="ou-input" inputMode="numeric" aria-label={t('field.pct')} data-testid="guard-pct" value={s.pct} onChange={(e) => setS({ ...s, pct: e.target.value })} /></Field>
          <Field label={t('field.count')}><input className="ou-input" inputMode="numeric" aria-label={t('field.count')} value={s.count} onChange={(e) => setS({ ...s, count: e.target.value })} /></Field>
          <Field label={t('field.minFiles')}><input className="ou-input" inputMode="numeric" aria-label={t('field.minFiles')} value={s.min} onChange={(e) => setS({ ...s, min: e.target.value })} /></Field>
        </div>
        <div className="os-actions">
          <button type="submit" className="ou-btn ou-primary" disabled={!dirty || !valid || busy} data-testid="folder-save">{busy && <span className="ou-spinner" />}{t('save')}</button>
          <button type="button" className="ou-btn" disabled={!dirty || busy} onClick={() => setS(init())}>{t('revert')}</button>
        </div>
      </form>
    </div>
  );
}

export function DeviceSettings({ d, ov, t, tErr, locale, toast, reload, onRemove }: P & { d: Device; ov: Overview; onRemove: () => void }) {
  const [s, setS] = useState({ name: d.name, address: d.address });
  const [err, setErr] = useState<ApiError | null>(null);
  useEffect(() => { setS({ name: d.name, address: d.address }); setErr(null); }, [d.id, d.name, d.address]);
  const dirty = s.name !== d.name || s.address !== d.address;
  const save = async () => {
    try { await api.updateDevice(d.id, s); toast('ok', t('deviceSaved')); setErr(null); await reload(); } catch (e) { setErr(parseError(e)); }
  };
  const pause = async () => {
    try { await api.updateDevice(d.id, { paused: !d.paused }); await reload(); } catch (e) { toast('error', t('failed'), tErr(e)); }
  };
  return (
    <div className="os-insp" data-testid="device-settings">
      <div className="ou-props os-props">
        <span className="ou-key">{t('field.deviceId')}</span><span className="ou-val ou-mono os-id">{d.id_grouped}</span>
        <span className="ou-key">{t('field.state')}</span><span className="ou-val">{t(`dstate.${d.state}` as Key)}</span>
        <span className="ou-key">{t('field.lastSeen')}</span><span className="ou-val">{d.last_seen ? fmtDate(d.last_seen, locale) : <span className="os-muted">{t('never')}</span>}</span>
        <span className="ou-key">{t('field.lastAddress')}</span><span className="ou-val ou-mono">{d.last_address ?? <span className="os-muted">{t('unknown')}</span>}</span>
        {d.found.length > 0 && <><span className="ou-key">{t('field.found')}</span><span className="ou-val ou-mono" data-testid="found-address">{d.found.join('\n')}</span></>}
        <span className="ou-key">{t('field.sharedFolders')}</span><span className="ou-val">{d.folders.map((id) => ov.folders.find((f) => f.id === id)?.label ?? id).join(', ') || <span className="os-muted">{t('none')}</span>}</span>
        {d.error && <><span className="ou-key">{t('field.lastError')}</span><span className="ou-val os-warn">{d.error_code && codeText(t, d.error_code, '') ? `${codeText(t, d.error_code, '')}: ` : ''}{d.error}</span></>}
      </div>
      {err && !err.params.field && <div className="ou-inline-msg ou-error" role="alert">{tErr(err)}</div>}
      <form className="os-form1" onSubmit={(e) => { e.preventDefault(); if (dirty) void save(); }}>
        <Field label={t('field.name')}><input className="ou-input" aria-label={t('field.name')} value={s.name} onChange={(e) => setS({ ...s, name: e.target.value })} /></Field>
        <Field label={t('field.address')} hint={t('addressHint')} error={err?.params.field === 'address' ? tErr(err) : undefined}>
          <input className="ou-input ou-mono" aria-label={t('field.address')} value={s.address} spellCheck={false} onChange={(e) => setS({ ...s, address: e.target.value })} />
        </Field>
        {d.found.length > 0 && (
          <div className="os-found">
            <span className="ou-hint">{t('foundPairedHint')}</span>
            {!d.found.includes(s.address) && <button type="button" className="ou-btn os-small os-fit" data-testid="use-found" onClick={() => setS({ ...s, address: d.found[0] })}>{t('useAddress')}: <span className="ou-mono">{d.found[0]}</span></button>}
          </div>
        )}
        <div className="os-actions">
          <button type="submit" className="ou-btn ou-primary" disabled={!dirty}>{t('save')}</button>
          <button type="button" className="ou-btn" onClick={() => void pause()}><Icon name={d.paused ? 'play' : 'stop'} />{t(d.paused ? 'resumeDevice' : 'pauseDevice')}</button>
          <button type="button" className="ou-btn ou-danger" onClick={onRemove}><Icon name="trash" />{t('unpair')}</button>
        </div>
      </form>
    </div>
  );
}

export function FileDetails({ f, ov, t, locale }: { f: FileRow; ov: Overview; t: Tr; locale: Locale }) {
  return (
    <div className="os-insp" data-testid="file-details">
      <div className="os-dhead"><Icon name="file" /><b title={f.path}>{f.path.split('/').pop()}</b>{f.deleted && <span className="ou-badge">{t('deleted')}</span>}{f.conflict && <span className="ou-badge ou-warn">{t('conflictCopy')}</span>}</div>
      <div className="ou-props os-props">
        <span className="ou-key">{t('field.relPath')}</span><span className="ou-val ou-mono">{f.path}</span>
        <span className="ou-key">{t('field.size')}</span><span className="ou-val">{f.deleted ? '–' : `${fmtBytes(f.size, locale)} (${fmtCount(f.size, locale)} B)`}</span>
        <span className="ou-key">{t(f.deleted ? 'field.deletedAt' : 'field.modified')}</span><span className="ou-val">{fmtDateSec(f.mtime, locale)}</span>
        <span className="ou-key">{t('field.changedBy')}</span><span className="ou-val">{f.by === shortId(ov.info.id) ? t('thisDevice') : devName(ov, f.by)}</span>
        <span className="ou-key">{t('field.blocks')}</span><span className="ou-val">{fmtCount(f.blocks, locale)} × 128 KiB</span>
        <span className="ou-key">BLAKE3</span><span className="ou-val ou-mono os-hash">{f.hash || '–'}</span>
        <span className="ou-key">{t('field.version')}</span><span className="ou-val ou-mono">{f.version}</span>
      </div>
    </div>
  );
}

export function ConflictDetails({ c, t, locale, onKeep }: { c: Conflict; t: Tr; locale: Locale; onKeep: (keep: 'original' | 'conflict') => void }) {
  return (
    <div className="os-insp" data-testid="conflict-details">
      <div className="os-dhead"><Icon name="alert" /><b title={c.original}>{c.original}</b></div>
      <p className="os-side-note">{t('conflictHelp')}</p>
      <table className="ou-table ou-dense os-compare">
        <thead><tr><th /><th>{t('original')}</th><th>{t('conflictCopy')}</th></tr></thead>
        <tbody>
          <tr><td>{t('field.size')}</td><td>{c.original_size != null ? fmtBytes(c.original_size, locale) : '–'}</td><td>{fmtBytes(c.size, locale)}</td></tr>
          <tr><td>{t('field.modified')}</td><td>{c.original_mtime ? fmtDateSec(c.original_mtime, locale) : '–'}</td><td>{fmtDateSec(c.mtime, locale)}</td></tr>
          <tr><td>{t('field.device')}</td><td>–</td><td className="ou-mono">{c.device}</td></tr>
        </tbody>
      </table>
      {c.same && <p className="ou-inline-msg ou-info">{t('sameContent')}</p>}
      <div className="os-actions">
        <button className="ou-btn" data-testid="keep-original" disabled={!c.original_exists} onClick={() => onKeep('original')}>{t('keepOriginal')}</button>
        <button className="ou-btn ou-primary" data-testid="keep-conflict" onClick={() => onKeep('conflict')}>{t('keepConflict')}</button>
      </div>
      <p className="os-side-note">{t('resolveNote')}</p>
    </div>
  );
}

export function VersionDetails({ v, t, locale, onRestore }: { v: VersionRow; t: Tr; locale: Locale; onRestore: () => void }) {
  return (
    <div className="os-insp" data-testid="version-details">
      <div className="os-dhead"><Icon name="clock" /><b title={v.path}>{v.path}</b></div>
      <div className="ou-props os-props">
        <span className="ou-key">{t('field.archived')}</span><span className="ou-val">{fmtDateSec(v.at, locale)}</span>
        <span className="ou-key">{t('field.modified')}</span><span className="ou-val">{fmtDateSec(v.mtime, locale)}</span>
        <span className="ou-key">{t('field.size')}</span><span className="ou-val">{fmtBytes(v.size, locale)}</span>
        <span className="ou-key">{t('field.stored')}</span><span className="ou-val ou-mono">.opensync/versions/{v.id}</span>
      </div>
      <div className="os-actions"><button className="ou-btn ou-primary" data-testid="restore" onClick={onRestore}><Icon name="undo" />{t('restore')}</button></div>
      <p className="os-side-note">{t('restoreNote')}</p>
    </div>
  );
}

export function SessionDetails({ s, ov, t, locale }: { s: Session; ov: Overview; t: Tr; locale: Locale }) {
  const ms = Math.max(1, s.end - s.start);
  return (
    <div className="os-insp" data-testid="session-details">
      <div className="os-dhead"><b>{devName(ov, s.device) !== shortId(s.device) ? devName(ov, s.device) : s.device_name || shortId(s.device)}</b><span className={`ou-badge ${s.ok ? 'ou-ok' : 'ou-error'}`}>{t(s.ok ? 'resultOk' : 'resultFailed')}</span></div>
      <div className="ou-props os-props">
        <span className="ou-key">{t('field.started')}</span><span className="ou-val">{fmtDateSec(s.start, locale)}</span>
        <span className="ou-key">{t('field.duration')}</span><span className="ou-val">{fmtDuration(ms, locale)}</span>
        <span className="ou-key">{t('field.direction')}</span><span className="ou-val">{t(s.outgoing ? 'outgoing' : 'incoming')} · <span className="ou-mono">{s.address || '–'}</span></span>
        <span className="ou-key">{t('field.received')}</span><span className="ou-val">{fmtBytes(s.bytes_in, locale)} · {t('nFiles', { n: fmtCount(s.files_in, locale) })}</span>
        <span className="ou-key">{t('field.sent')}</span><span className="ou-val">{fmtBytes(s.bytes_out, locale)} · {t('nBlocks', { n: fmtCount(s.blocks_out, locale) })}</span>
        <span className="ou-key">{t('field.rate')}</span><span className="ou-val">{fmtRate(rate(s.bytes_in + s.bytes_out, ms), locale)}</span>
        {s.error && <><span className="ou-key">{t('field.error')}</span><span className="ou-val os-warn">{s.error}</span></>}
      </div>
      {s.folders.map((f) => (
        <div key={f.folder} className="os-freport">
          <h4>{ov.folders.find((x) => x.id === f.folder)?.label ?? f.folder} <span className="ou-badge">{t(`fstate.${f.state}` as Key)}</span></h4>
          <div className="ou-props os-props">
            <span className="ou-key">{t('field.filesIn')}</span><span className="ou-val">{fmtCount(f.files_in, locale)}</span>
            <span className="ou-key">{t('field.deleted')}</span><span className="ou-val">{fmtCount(f.deleted, locale)}</span>
            <span className="ou-key">{t('field.conflicts')}</span><span className="ou-val">{fmtCount(f.conflicts, locale)}</span>
            <span className="ou-key">{t('field.transferred')}</span><span className="ou-val">{fmtBytes(f.bytes_in, locale)}</span>
            <span className="ou-key">{t('field.reused')}</span><span className="ou-val">{fmtBytes(f.reused, locale)}</span>
            <span className="ou-key">{t('field.resumed')}</span><span className="ou-val">{fmtBytes(f.resumed, locale)}</span>
            {f.skipped_deletes > 0 && <><span className="ou-key">{t('field.heldBack')}</span><span className="ou-val os-warn">{fmtCount(f.skipped_deletes, locale)}</span></>}
          </div>
          {f.failed.length > 0 && <ul className="os-fails">{f.failed.slice(0, 50).map((x, i) => <li key={i}><span className="ou-mono">{x.path || '–'}</span><span>{codeText(t, x.code, x.message)}</span></li>)}</ul>}
        </div>
      ))}
    </div>
  );
}

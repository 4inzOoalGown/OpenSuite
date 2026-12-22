import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { api, parseError, type Conflict, type Device, type FileRow, type Folder, type Overview, type PendingFolder, type Session, type VersionRow } from './api';
import { DeviceDialog, FolderDialog, SettingsDialog, type Notify } from './dialogs';
import { initialLang, skipText, translate, translateError, type Key, type Lang, type Tr } from './i18n';
import { ConflictDetails, DeviceSettings, FileDetails, FolderSettings, SessionDetails, VersionDetails } from './inspector';
import { fmtBytes, fmtCount, fmtDate, fmtDateSec, fmtDuration, fmtRate, fmtTime, isEditable, rate, shortId, sortBy, splitPath, type Locale, type SortDir } from './model';
import { Confirm, Icon, Toasts, useSplitter, type ConfirmSpec, type Toast } from './ui';

type View = { k: 'me' } | { k: 'pending' } | { k: 'log' } | { k: 'folder'; id: string } | { k: 'device'; id: string };
type Tab = 'files' | 'conflicts' | 'versions' | 'deleted';
type Dlg = { k: 'device'; prefill?: { id: string; address?: string | null } } | { k: 'folder'; accept?: PendingFolder } | { k: 'settings' } | null;
type Sort = { key: string; dir: SortDir };
type Menu = { x: number; y: number; items: { label: string; run: () => void; disabled?: boolean }[] } | null;

function applyTheme(theme: string) {
  if (theme === 'system') document.documentElement.removeAttribute('data-theme');
  else document.documentElement.setAttribute('data-theme', theme);
}

function Brand() {
  return (
    <div className="os-brand">
      <svg viewBox="0 0 18 18" aria-hidden="true"><rect x="1.5" y="1.5" width="15" height="15" rx="3" fill="var(--ou-accent)" /><path d="M5 7.2a4.2 4.2 0 0 1 7.3-1.6M13 10.8a4.2 4.2 0 0 1-7.3 1.6" fill="none" stroke="var(--ou-accent-text)" strokeWidth="1.4" strokeLinecap="round" /><path d="M12.9 3.6v2.4h-2.4M5.1 14.4V12h2.4" fill="none" stroke="var(--ou-accent-text)" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" /></svg>
      OpenSync
    </div>
  );
}

const folderDot = (s: Folder['state']) => (s === 'synced' ? 'ou-ok' : s === 'syncing' || s === 'waiting' || s === 'unshared' || s === 'paused' ? '' : s === 'incomplete' || s === 'remote_unavailable' ? 'ou-warn' : 'ou-error');
const deviceDot = (s: Device['state']) => (s === 'ok' ? 'ou-ok' : s === 'error' ? 'ou-error' : s === 'syncing' ? 'ou-warn' : '');

function Th({ k, sort, setSort, children, num, className }: { k: string; sort: Sort; setSort: (s: Sort) => void; children: React.ReactNode; num?: boolean; className?: string }) {
  return (
    <th className={[num ? 'ou-num' : '', className ?? ''].join(' ').trim() || undefined} aria-sort={sort.key === k ? (sort.dir === 1 ? 'ascending' : 'descending') : 'none'}
      onClick={() => setSort({ key: k, dir: sort.key === k ? (-sort.dir as SortDir) : 1 })}>{children}</th>
  );
}

export function App() {
  const [lang, setLang] = useState<Lang>(initialLang);
  const [theme, setTheme] = useState(() => localStorage.getItem('opensync.theme') ?? 'system');
  const t = useCallback<Tr>((k, v) => translate(lang, k, v), [lang]);
  const locale: Locale = lang === 'de' ? 'de-CH' : 'en-GB';
  const tErr = useCallback((e: unknown) => translateError(lang, parseError(e), locale), [lang, locale]);

  const [ov, setOv] = useState<Overview | null>(null);
  const [loadErr, setLoadErr] = useState<string | null>(null);
  const [view, setView] = useState<View>({ k: 'me' });
  const [tab, setTab] = useState<Tab>('files');
  const [files, setFiles] = useState<{ total: number; files: FileRow[] } | null>(null);
  const [conflicts, setConflicts] = useState<Conflict[] | null>(null);
  const [versions, setVersions] = useState<VersionRow[] | null>(null);
  const [log, setLog] = useState<Session[] | null>(null);
  const [sel, setSel] = useState<string | null>(null);
  const [q, setQ] = useState('');
  const [sort, setSort] = useState<Sort>({ key: 'path', dir: 1 });
  const [busy, setBusy] = useState<string | null>(null);
  const [dlg, setDlg] = useState<Dlg>(null);
  const [confirm, setConfirm] = useState<ConfirmSpec | null>(null);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [menu, setMenu] = useState<Menu>(null);
  const [sideW, sideHandle] = useSplitter(230, 180, 380, 'before', 'opensync.sideWidth');
  const [detW, detHandle] = useSplitter(Math.round(Math.min(480, Math.max(360, window.innerWidth * 0.27))), 300, 900, 'after', 'opensync.detailsWidth');
  const searchRef = useRef<HTMLInputElement>(null);
  const tableRef = useRef<HTMLDivElement>(null);
  const viewKey = view.k === 'folder' || view.k === 'device' ? `${view.k}:${view.id}` : view.k;

  const toast = useCallback<Notify>((kind, title, text) => {
    const id = Date.now() + Math.random();
    setToasts((l) => [...l.slice(-2), { id, kind, title, text }]);
    setTimeout(() => setToasts((l) => l.filter((y) => y.id !== id)), kind === 'error' ? 9000 : 5000);
  }, []);
  const fail = useCallback((e: unknown) => toast('error', t('failed'), tErr(e)), [t, tErr, toast]);

  const load = useCallback(async () => {
    try { setOv(await api.overview()); setLoadErr(null); } catch (e) { setLoadErr(tErr(e)); }
  }, [tErr]);

  const folder = view.k === 'folder' ? ov?.folders.find((f) => f.id === view.id) ?? null : null;
  const device = view.k === 'device' ? ov?.devices.find((d) => d.id === view.id) ?? null : null;
  const folderStamp = folder ? `${folder.id}|${folder.last_sync}|${JSON.stringify(folder.counts)}|${folder.state}` : '';

  const loadTab = useCallback(async () => {
    if (view.k === 'log') { try { setLog(await api.log()); } catch (e) { fail(e); } return; }
    if (view.k === 'device') { try { setLog(await api.log()); } catch (e) { fail(e); } return; }
    if (view.k !== 'folder') return;
    try {
      if (tab === 'files' || tab === 'deleted') setFiles(await api.files(view.id, tab === 'deleted' ? 'deleted' : 'live'));
      else if (tab === 'conflicts') setConflicts(await api.conflicts(view.id));
      else setVersions(await api.versions(view.id));
    } catch (e) { setFiles(null); setConflicts(null); setVersions(null); fail(e); }
  }, [view, tab, fail]);

  useEffect(() => { void load(); }, []);
  useEffect(() => {
    const live = (ov?.live.length ?? 0) > 0 || busy === 'sync';
    const h = setInterval(() => { void load(); }, live ? 1000 : 2500);
    return () => clearInterval(h);
  }, [load, ov?.live.length, busy]);
  useEffect(() => { applyTheme(theme); localStorage.setItem('opensync.theme', theme); }, [theme]);
  useEffect(() => { document.documentElement.lang = lang === 'de' ? 'de-CH' : 'en-GB'; localStorage.setItem('opensync.lang', lang); }, [lang]);
  useEffect(() => { setSel(null); setFiles(null); setConflicts(null); setVersions(null); }, [viewKey, tab]);
  useEffect(() => { void loadTab(); }, [viewKey, tab, folderStamp, view.k === 'log' || view.k === 'device' ? ov?.devices.map((d) => d.last_sync).join() : '']);
  useEffect(() => {
    if (!ov) return;
    if (view.k === 'folder' && !ov.folders.some((f) => f.id === view.id)) setView({ k: 'me' });
    if (view.k === 'device' && !ov.devices.some((d) => d.id === view.id)) setView({ k: 'me' });
  }, [ov, view]);

  const go = (v: View) => { setView(v); setMenu(null); setQ(''); if (v.k === 'folder') setTab('files'); setSort({ key: v.k === 'log' ? 'start' : 'path', dir: v.k === 'log' ? -1 : 1 }); };

  const syncNow = async (deviceId?: string, folderId?: string) => {
    if (busy) return;
    setBusy('sync');
    try {
      const r = await api.sync(deviceId, folderId);
      if (!r.length) toast('warn', t('nothingToSync'), t('nothingToSyncHint'));
      for (const s of r) {
        const name = ov?.devices.find((d) => d.id === s.device)?.name || shortId(s.device);
        if (s.ok) toast('ok', t('syncedWith', { n: name }), t('syncSummary', { f: fmtCount(s.files_in, locale), i: fmtBytes(s.bytes_in, locale), o: fmtBytes(s.bytes_out, locale), d: fmtDuration(Math.max(1, s.end - s.start), locale) }));
        else toast(s.error ? 'error' : 'warn', t('syncProblem', { n: name }), s.error ? (s.error_code ? translateError(lang, { code: s.error_code, message: s.error, params: {} }, locale) : s.error) : t('seeLog'));
      }
    } catch (e) { fail(e); } finally { setBusy(null); await load(); await loadTab(); }
  };

  const rescan = async (id: string) => {
    setBusy('scan');
    try {
      const r = await api.scan(id);
      toast(r.skipped.length ? 'warn' : 'ok', t('scanned'), [t('scanSummary', { n: fmtCount(r.files, locale), a: fmtCount(r.added, locale), c: fmtCount(r.changed, locale), d: fmtCount(r.deleted, locale) }), ...r.skipped.slice(0, 3).map((x) => `${x.path}: ${skipText(t, x.reason)}`)].join('\n'));
    } catch (e) { fail(e); } finally { setBusy(null); await load(); await loadTab(); }
  };

  const verify = async (id: string) => {
    setBusy('verify');
    try {
      const r = await api.verify(id);
      if (r.mismatch.length || r.missing.length) toast('warn', t('verifyProblems', { n: r.mismatch.length + r.missing.length }), r.mismatch.concat(r.missing.map((p) => ({ path: p }))).slice(0, 5).map((m) => m.path).join(', '));
      else toast('ok', t('verifyOk', { n: fmtCount(r.ok, locale) }), t('verifyBytes', { b: fmtBytes(r.bytes, locale), d: fmtDuration(r.ms, locale) }));
    } catch (e) { fail(e); } finally { setBusy(null); }
  };

  const togglePause = async (f: Folder) => {
    try { await api.pauseFolder(f.id, !f.paused); await load(); } catch (e) { fail(e); }
  };

  const decide = (f: Folder, approve: boolean) => setConfirm({
    title: approve ? t('approveTitle', { n: fmtCount(f.paused?.deletes ?? 0, locale) }) : t('rejectTitle'),
    body: approve ? t('approveBody') : f.paused?.reason === 'local_mass_deletion' ? t('rejectLocalBody') : t('rejectBody'),
    action: approve ? t('approveAction') : t('rejectAction'), danger: approve,
    run: () => void (approve ? api.approveDeletions(f.id) : api.rejectDeletions(f.id)).then(() => { toast('ok', approve ? t('approved') : t('rejected')); return load(); }, fail),
  });

  const resolve = async (c: Conflict, keep: 'original' | 'conflict') => {
    if (!folder) return;
    try {
      await api.resolve(folder.id, c.path, keep);
      toast('ok', t('resolved'), keep === 'original' ? c.original : t('keptCopyAs', { n: c.original }));
      setSel(null);
      await load(); await loadTab();
    } catch (e) { fail(e); }
  };

  const restore = (v: VersionRow) => setConfirm({
    title: t('restoreTitle', { n: v.path }), body: t('restoreBody', { d: fmtDateSec(v.at, locale) }), action: t('restore'),
    run: () => void (folder ? api.restore(folder.id, v.id) : Promise.reject()).then(async () => { toast('ok', t('restored'), v.path); await load(); await loadTab(); }, fail),
  });

  const removeFolder = (f: Folder) => setConfirm({
    title: t('removeFolderTitle', { n: f.label }), body: t('removeFolderBody'), action: t('remove'), danger: true,
    run: () => void api.removeFolder(f.id).then(() => { toast('ok', t('folderRemoved', { n: f.label })); go({ k: 'me' }); return load(); }, fail),
  });
  const removeDevice = (d: Device) => setConfirm({
    title: t('unpairTitle', { n: d.name || shortId(d.id) }), body: t('unpairBody'), action: t('unpair'), danger: true,
    run: () => void api.removeDevice(d.id).then(() => { toast('ok', t('deviceRemoved')); go({ k: 'me' }); return load(); }, fail),
  });

  const ql = q.trim().toLowerCase();
  const fileRows = useMemo(() => {
    const r = (files?.files ?? []).filter((f) => !ql || f.path.toLowerCase().includes(ql));
    const k = sort.key as keyof FileRow;
    return sortBy(r, (x) => (k === 'path' || k === 'size' || k === 'mtime' || k === 'by' ? (x[k] as string | number) : x.path), sort.dir);
  }, [files, ql, sort]);
  const conflictRows = useMemo(() => (conflicts ?? []).filter((c) => !ql || c.path.toLowerCase().includes(ql)), [conflicts, ql]);
  const versionRows = useMemo(() => {
    const r = (versions ?? []).filter((v) => !ql || v.path.toLowerCase().includes(ql));
    return sortBy(r, (x) => (sort.key === 'at' ? x.at : sort.key === 'size' ? x.size : `${x.path}\u0000${9e15 - x.at}`), sort.dir);
  }, [versions, ql, sort]);
  const logRows = useMemo(() => {
    let r = log ?? [];
    if (view.k === 'device') r = r.filter((s) => s.device === view.id);
    if (ql) r = r.filter((s) => `${s.device_name} ${s.device} ${s.address} ${s.error ?? ''}`.toLowerCase().includes(ql));
    return sortBy(r, (x) => (sort.key === 'bytes' ? x.bytes_in + x.bytes_out : sort.key === 'files' ? x.files_in : sort.key === 'duration' ? x.end - x.start : x.start), sort.key === 'path' ? -1 : sort.dir);
  }, [log, ql, sort, view]);

  const rowKeys: string[] = view.k === 'folder'
    ? tab === 'conflicts' ? conflictRows.map((c) => c.path) : tab === 'versions' ? versionRows.map((v) => v.id) : fileRows.map((f) => f.path)
    : view.k === 'log' || view.k === 'device' ? logRows.map((s) => s.id) : [];

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && menu) { setMenu(null); return; }
      if (document.querySelector('dialog[open]')) return;
      const mod = e.ctrlKey || e.metaKey;
      if ((mod && e.key.toLowerCase() === 'f') || (e.key === '/' && !isEditable(document.activeElement))) { e.preventDefault(); searchRef.current?.focus(); searchRef.current?.select(); return; }
      if (e.key === 'F5' || (mod && e.key.toLowerCase() === 's' && !e.shiftKey)) { e.preventDefault(); void syncNow(view.k === 'device' ? view.id : undefined, view.k === 'folder' ? view.id : undefined); return; }
      if (mod && e.shiftKey && e.key.toLowerCase() === 'n') { e.preventDefault(); setDlg({ k: 'device' }); return; }
      if (mod && e.key.toLowerCase() === 'n') { e.preventDefault(); setDlg({ k: 'folder' }); return; }
      if (mod && e.key === ',') { e.preventDefault(); setDlg({ k: 'settings' }); return; }
      if (isEditable(document.activeElement)) return;
      if (e.key === 'Escape' && sel) { setSel(null); return; }
      if (view.k === 'folder' && !mod && ['1', '2', '3', '4'].includes(e.key)) { setTab((['files', 'conflicts', 'versions', 'deleted'] as Tab[])[Number(e.key) - 1]); }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  });

  useEffect(() => {
    if (!menu) return;
    const close = () => setMenu(null);
    window.addEventListener('click', close);
    window.addEventListener('blur', close);
    return () => { window.removeEventListener('click', close); window.removeEventListener('blur', close); };
  }, [menu]);

  const onTableKey = (e: React.KeyboardEvent) => {
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp' && e.key !== 'Home' && e.key !== 'End') return;
    e.preventDefault();
    const i = rowKeys.findIndex((k) => k === sel);
    const n = e.key === 'Home' ? 0 : e.key === 'End' ? rowKeys.length - 1 : Math.max(0, Math.min(rowKeys.length - 1, i + (e.key === 'ArrowDown' ? 1 : -1)));
    if (rowKeys[n] !== undefined) {
      setSel(rowKeys[n]);
      tableRef.current?.querySelector(`tr[data-key="${CSS.escape(rowKeys[n])}"]`)?.scrollIntoView({ block: 'nearest' });
    }
  };

  const ctx = (e: React.MouseEvent, key: string, items: NonNullable<Menu>['items']) => { e.preventDefault(); setSel(key); setMenu({ x: e.clientX, y: e.clientY, items }); };
  const copy = (s: string) => { void navigator.clipboard?.writeText(s).then(() => toast('ok', t('copied'), s), () => toast('warn', t('copyFailed'))); };

  const loading = (x: unknown) => x === null ? <div className="ou-empty"><span className="ou-spinner" /><b>{t('loading')}</b></div> : null;

  const filesTable = (deleted: boolean) => loading(files) ?? (fileRows.length === 0 ? (
    <div className="ou-empty"><Icon name="file" /><b>{ql ? t('noMatch') : deleted ? t('empty.deleted') : t('empty.files')}</b>{!ql && !deleted && <span>{t('empty.filesHint')}</span>}</div>
  ) : (
    <table className="ou-table os-files">
      <thead><tr>
        <Th k="path" sort={sort} setSort={setSort}>{t('col.path')}</Th>
        <Th k="size" sort={sort} setSort={setSort} num className="os-c-size">{t('col.size')}</Th>
        <Th k="mtime" sort={sort} setSort={setSort} className="os-c-date">{t(deleted ? 'col.deletedAt' : 'col.modified')}</Th>
        <Th k="by" sort={sort} setSort={setSort} className="os-c-dev">{t('col.by')}</Th>
        <th className="os-c-hash os-opt">{t('col.hash')}</th>
      </tr></thead>
      <tbody>{fileRows.map((f) => {
        const p = splitPath(f.path);
        return (
          <tr key={f.path} data-key={f.path} aria-selected={sel === f.path} onClick={() => setSel(f.path)}
            onContextMenu={(e) => ctx(e, f.path, [{ label: t('copyPath'), run: () => copy(f.path) }, { label: t('copyHash'), run: () => copy(f.hash), disabled: !f.hash }])}>
            <td title={f.path}>{f.conflict && <span className="ou-badge ou-warn os-inline">{t('conflictCopy')}</span>}{p.dir && <span className="os-dir">{p.dir}/</span>}{p.name}</td>
            <td className="ou-num">{deleted ? '–' : fmtBytes(f.size, locale)}</td>
            <td>{fmtDate(f.mtime, locale)}</td>
            <td title={f.by}>{ov && f.by === shortId(ov.info.id) ? <span className="os-muted">{t('thisDevice')}</span> : ov?.devices.find((d) => d.id.startsWith(f.by))?.name || <span className="ou-mono">{f.by}</span>}</td>
            <td className="ou-mono os-muted os-opt">{f.hash.slice(0, 12)}</td>
          </tr>
        );
      })}</tbody>
    </table>
  ));

  const conflictsTable = loading(conflicts) ?? (conflictRows.length === 0 ? (
    <div className="ou-empty"><Icon name="check" /><b>{ql ? t('noMatch') : t('empty.conflicts')}</b><span>{t('empty.conflictsHint')}</span></div>
  ) : (
    <table className="ou-table os-conflicts">
      <colgroup><col /><col className="os-c-orig" /><col className="os-c-n" /><col className="os-c-date" /><col className="os-c-n" /></colgroup>
      <thead><tr><th>{t('col.conflictCopy')}</th><th>{t('col.original')}</th><th className="ou-num">{t('col.size')}</th><th>{t('col.modified')}</th><th>{t('col.device')}</th></tr></thead>
      <tbody>{conflictRows.map((c) => (
        <tr key={c.path} data-key={c.path} aria-selected={sel === c.path} onClick={() => setSel(c.path)}
          onContextMenu={(e) => ctx(e, c.path, [{ label: t('keepConflict'), run: () => void resolve(c, 'conflict') }, { label: t('keepOriginal'), run: () => void resolve(c, 'original'), disabled: !c.original_exists }])}>
          <td title={c.path}>{c.path}</td><td title={c.original}>{c.original}{!c.original_exists && <span className="os-muted"> ({t('missing')})</span>}</td>
          <td className="ou-num">{fmtBytes(c.size, locale)}</td><td>{fmtDate(c.mtime, locale)}</td><td className="ou-mono">{c.device}</td>
        </tr>
      ))}</tbody>
    </table>
  ));

  const versionsTable = loading(versions) ?? (versionRows.length === 0 ? (
    <div className="ou-empty"><Icon name="clock" /><b>{ql ? t('noMatch') : t('empty.versions')}</b><span>{t('empty.versionsHint')}</span></div>
  ) : (
    <table className="ou-table os-versions">
      <colgroup><col /><col className="os-c-date" /><col className="os-c-size" /><col className="os-c-date" /></colgroup>
      <thead><tr>
        <Th k="path" sort={sort} setSort={setSort}>{t('col.path')}</Th>
        <Th k="at" sort={sort} setSort={setSort}>{t('col.archived')}</Th>
        <Th k="size" sort={sort} setSort={setSort} num>{t('col.size')}</Th>
        <th>{t('col.modified')}</th>
      </tr></thead>
      <tbody>{versionRows.map((v) => (
        <tr key={v.id} data-key={v.id} aria-selected={sel === v.id} onClick={() => setSel(v.id)} onDoubleClick={() => restore(v)}
          onContextMenu={(e) => ctx(e, v.id, [{ label: `${t('restore')}…`, run: () => restore(v) }, { label: t('copyPath'), run: () => copy(v.path) }])}>
          <td title={v.id}>{v.path}</td><td>{fmtDateSec(v.at, locale)}</td><td className="ou-num">{fmtBytes(v.size, locale)}</td><td>{fmtDate(v.mtime, locale)}</td>
        </tr>
      ))}</tbody>
    </table>
  ));

  const sessionsTable = loading(log) ?? (logRows.length === 0 ? (
    <div className="ou-empty"><Icon name="clock" /><b>{ql ? t('noMatch') : t('empty.log')}</b></div>
  ) : (
    <table className="ou-table os-log">
      <thead><tr>
        <Th k="start" sort={sort} setSort={setSort} className="os-c-date">{t('col.time')}</Th>
        <th>{t('col.device')}</th><th className="os-c-dir">{t('col.direction')}</th><th className="os-c-res">{t('col.result')}</th>
        <Th k="files" sort={sort} setSort={setSort} num className="os-c-n">{t('col.filesIn')}</Th>
        <Th k="bytes" sort={sort} setSort={setSort} num className="os-c-size">{t('col.in')}</Th>
        <th className="ou-num os-c-size os-opt">{t('col.out')}</th>
        <Th k="duration" sort={sort} setSort={setSort} num className="os-c-dur os-opt">{t('col.duration')}</Th>
        <th className="ou-num os-c-rate">{t('col.rate')}</th>
      </tr></thead>
      <tbody>{logRows.map((s) => {
        const ms = Math.max(1, s.end - s.start);
        const name = ov?.devices.find((d) => d.id === s.device)?.name || s.device_name || shortId(s.device);
        return (
          <tr key={s.id} data-key={s.id} aria-selected={sel === s.id} onClick={() => setSel(s.id)}>
            <td>{fmtDateSec(s.start, locale)}</td>
            <td title={s.device}>{name} <span className="os-muted ou-mono">{shortId(s.device)}</span></td>
            <td>{t(s.outgoing ? 'outgoing' : 'incoming')}</td>
            <td>{s.ok ? <span className="os-ok"><span className="ou-dot ou-ok" />{t('resultOk')}</span> : <span className="os-bad" title={s.error ?? ''}><span className="ou-dot ou-error" />{s.error ? t('resultFailed') : t('resultIncomplete')}</span>}</td>
            <td className="ou-num">{fmtCount(s.files_in, locale)}</td>
            <td className="ou-num">{fmtBytes(s.bytes_in, locale)}</td>
            <td className="ou-num os-opt">{fmtBytes(s.bytes_out, locale)}</td>
            <td className="ou-num os-opt">{fmtDuration(ms, locale)}</td>
            <td className="ou-num">{fmtRate(rate(s.bytes_in + s.bytes_out, ms), locale)}</td>
          </tr>
        );
      })}</tbody>
    </table>
  ));

  const pausedBanner = folder?.paused && folder.paused.reason !== 'user' ? (
    <div className="ou-inline-msg ou-warn os-banner" role="alert" data-testid="guard-banner">
      <div>
        <b>{t(folder.paused.reason === 'local_mass_deletion' ? 'guardLocalTitle' : 'guardTitle', { n: fmtCount(folder.paused.deletes, locale), m: fmtCount(folder.paused.total, locale), d: folder.paused.device ? (ov?.devices.find((d) => d.id === folder.paused?.device)?.name || shortId(folder.paused.device)) : '' })}</b>
        <span>{t('guardBody')}</span>
        {folder.paused.paths.length > 0 && <span className="ou-mono os-paths">{folder.paused.paths.slice(0, 6).map((p) => p.path).join(', ')}{folder.paused.deletes > 6 ? ', …' : ''}</span>}
      </div>
      <div className="os-banner-actions">
        <button className="ou-btn" data-testid="reject-deletions" onClick={() => decide(folder, false)}><Icon name="undo" />{t('rejectAction')}</button>
        <button className="ou-btn ou-danger" data-testid="approve-deletions" onClick={() => decide(folder, true)}><Icon name="trash" />{t('approveAction')}</button>
      </div>
    </div>
  ) : null;

  const watchBanner = ov && folder && (folder.watch === 'limit' || folder.watch === 'failed') ? (
    <div className="ou-inline-msg ou-warn os-banner" role="status" title={folder.watch_error ?? undefined} data-testid="watch-banner">{t(`watch.${folder.watch}` as Key, { n: ov.info.interval_secs })}</div>
  ) : null;

  let head: React.ReactNode = null;
  let main: React.ReactNode = null;
  if (!ov) {
    main = loadErr ? <div className="ou-empty"><Icon name="alert" /><b>{t('serviceDown')}</b><span>{loadErr}</span></div> : <div className="ou-empty"><span className="ou-spinner" /><b>{t('loading')}</b></div>;
  } else if (view.k === 'folder' && folder) {
    const c = folder.counts;
    head = (
      <div className="os-head">
        <div className="os-head-text"><b><span className={`ou-dot ${folderDot(folder.state)}`} />{folder.label}</b><span className="ou-mono" title={folder.path}>{folder.path}</span></div>
        <span className={`ou-badge os-state-${folder.state}`} data-testid="folder-state">{t(`state.${folder.state}` as Key)}</span>
        <button className="ou-btn" disabled={!!busy || !!folder.paused || folder.shares.length === 0} onClick={() => void syncNow(undefined, folder.id)} title={`${t('syncFolder')} (F5)`}><Icon name="refresh" /><span className="os-bl">{t('syncFolder')}</span></button>
        <button className="ou-btn" disabled={!!busy} title={t('rescan')} onClick={() => void rescan(folder.id)}><Icon name="search" /><span className="os-bl">{t('rescan')}</span></button>
        <button className="ou-btn" disabled={!!busy} title={t('verify')} onClick={() => void verify(folder.id)}><Icon name="shield" /><span className="os-bl">{t('verify')}</span></button>
        <button className="ou-btn" disabled={!!folder.paused && folder.paused.reason !== 'user'} title={t(folder.paused ? 'resume' : 'pause')} onClick={() => void togglePause(folder)}><Icon name={folder.paused ? 'play' : 'stop'} /><span className="os-bl">{t(folder.paused ? 'resume' : 'pause')}</span></button>
        <button className="ou-icon-btn" aria-label={t('removeFolder')} title={t('removeFolder')} onClick={() => removeFolder(folder)}><Icon name="trash" /></button>
      </div>
    );
    const tabs: { k: Tab; n?: number }[] = [{ k: 'files', n: c?.files }, { k: 'conflicts', n: c?.conflicts }, { k: 'versions' }, { k: 'deleted', n: c?.deleted }];
    main = (
      <>
        {pausedBanner}
        {watchBanner}
        <div className="ou-tabs" role="tablist" aria-label={t('folderViews')}>
          {tabs.map((x, i) => (
            <button key={x.k} role="tab" aria-selected={tab === x.k} title={String(i + 1)} onClick={() => setTab(x.k)}>
              {t(`tab.${x.k}` as Key)}{x.n !== undefined && <span className={`os-tabn${x.k === 'conflicts' && x.n ? ' os-warn' : ''}`}>{fmtCount(x.n, locale)}</span>}
            </button>
          ))}
        </div>
        <div className="ou-panel-body os-tablewrap" ref={tableRef} tabIndex={0} onKeyDown={onTableKey} aria-label={t(`tab.${tab}` as Key)}>
          {tab === 'files' ? filesTable(false) : tab === 'deleted' ? filesTable(true) : tab === 'conflicts' ? conflictsTable : versionsTable}
        </div>
        {(tab === 'files' || tab === 'deleted') && files && files.total > files.files.length && <p className="os-note">{t('truncated', { n: fmtCount(files.files.length, locale), m: fmtCount(files.total, locale) })}</p>}
      </>
    );
  } else if (view.k === 'device' && device) {
    head = (
      <div className="os-head">
        <div className="os-head-text"><b><span className={`ou-dot ${deviceDot(device.state)}`} />{device.name || shortId(device.id)}</b><span className="ou-mono">{device.id_grouped}</span></div>
        <span className="ou-badge">{t(`dstate.${device.state}` as Key)}</span>
        <button className="ou-btn" disabled={!!busy || device.paused} onClick={() => void syncNow(device.id)}><Icon name="refresh" />{t('syncDevice')}</button>
      </div>
    );
    const shared = ov.folders.filter((f) => f.shares.some((s) => s.device === device.id));
    main = (
      <div className="ou-panel-body os-tablewrap" ref={tableRef} tabIndex={0} onKeyDown={onTableKey}>
        <h3 className="os-section-h">{t('sharedFolders')}</h3>
        {shared.length === 0 ? <p className="os-side-note os-pad">{t('noSharedFolders')}</p> : (
          <table className="ou-table os-dev-folders">
            <thead><tr><th>{t('col.folder')}</th><th>{t('col.state')}</th><th>{t('col.subfolders')}</th><th>{t('col.lastSync')}</th></tr></thead>
            <tbody>{shared.map((f) => (
              <tr key={f.id} onClick={() => go({ k: 'folder', id: f.id })}>
                <td>{f.label} <span className="os-muted ou-mono">{f.id}</span></td><td>{t(`state.${f.state}` as Key)}</td>
                <td>{f.shares.find((s) => s.device === device.id)?.include.join(', ') || <span className="os-muted">{t('allSubfolders')}</span>}</td>
                <td>{f.last_sync ? fmtDate(f.last_sync, locale) : '–'}</td>
              </tr>
            ))}</tbody>
          </table>
        )}
        <h3 className="os-section-h">{t('recentSessions')}</h3>
        {sessionsTable}
      </div>
    );
  } else if (view.k === 'pending') {
    head = <div className="os-head"><div className="os-head-text"><b>{t('view.pending')}</b><span>{t('pendingSub')}</span></div></div>;
    main = (
      <div className="ou-panel-body os-tablewrap">
        <h3 className="os-section-h">{t('pendingDevices')}</h3>
        {ov.pending_devices.length === 0 ? <p className="os-side-note os-pad">{t('noPendingDevices')}</p> : (
          <table className="ou-table os-pending-dev">
            <thead><tr><th>{t('col.deviceId')}</th><th>{t('col.address')}</th><th className="ou-num">{t('col.attempts')}</th><th>{t('col.lastAttempt')}</th><th /></tr></thead>
            <tbody>{ov.pending_devices.map((p) => (
              <tr key={p.id} data-key={p.id}>
                <td className="ou-mono os-id">{(p.id.match(/.{1,4}/g) ?? []).join('-')}</td><td className="ou-mono">{p.address ?? '–'}</td>
                <td className="ou-num">{fmtCount(p.attempts, locale)}</td><td>{fmtDate(p.last, locale)}</td>
                <td className="os-row-actions">
                  <button className="ou-btn os-small ou-primary" onClick={() => setDlg({ k: 'device', prefill: { id: p.id, address: p.address } })}>{t('pairDots')}</button>
                  <button className="ou-btn os-small" onClick={() => void api.dismissDevice(p.id).then(load, fail)}>{t('dismiss')}</button>
                </td>
              </tr>
            ))}</tbody>
          </table>
        )}
        <h3 className="os-section-h">{t('pendingFolders')}</h3>
        {ov.pending_folders.length === 0 ? <p className="os-side-note os-pad">{t('noPendingFolders')}</p> : (
          <table className="ou-table os-pending-folders">
            <thead><tr><th>{t('col.folder')}</th><th>{t('col.folderId')}</th><th>{t('col.offeredBy')}</th><th>{t('col.time')}</th><th /></tr></thead>
            <tbody>{ov.pending_folders.map((p) => (
              <tr key={`${p.id}|${p.device}`} data-key={p.id}>
                <td>{p.label || p.id}</td><td className="ou-mono">{p.id}</td><td>{ov.devices.find((d) => d.id === p.device)?.name || shortId(p.device)}</td><td>{fmtDate(p.at, locale)}</td>
                <td className="os-row-actions">
                  <button className="ou-btn os-small ou-primary" onClick={() => setDlg({ k: 'folder', accept: p })}>{t('acceptDots')}</button>
                  <button className="ou-btn os-small" onClick={() => void api.dismissFolder(p.id, p.device).then(load, fail)}>{t('dismiss')}</button>
                </td>
              </tr>
            ))}</tbody>
          </table>
        )}
      </div>
    );
  } else if (view.k === 'log') {
    head = <div className="os-head"><div className="os-head-text"><b>{t('view.log')}</b><span>{t('logSub', { n: fmtCount(logRows.length, locale) })}</span></div></div>;
    main = <div className="ou-panel-body os-tablewrap" ref={tableRef} tabIndex={0} onKeyDown={onTableKey} aria-label={t('view.log')}>{sessionsTable}</div>;
  } else {
    const i = ov.info;
    head = <div className="os-head"><div className="os-head-text"><b>{t('view.me')}</b><span>{i.name}</span></div></div>;
    main = (
      <div className="ou-panel-body os-me">
        <section>
          <h3>{t('yourDeviceId')}</h3>
          <div className="os-idline"><code className="ou-mono os-bigid" data-testid="me-id">{i.id_grouped}</code><button className="ou-btn" onClick={() => copy(i.id_grouped)}><Icon name="copy" />{t('copy')}</button></div>
          <p className="os-side-note">{t('meHelp')}</p>
        </section>
        <section className="ou-props os-props os-me-props">
          <span className="ou-key">{t('field.deviceName')}</span><span className="ou-val">{i.name}</span>
          <span className="ou-key">{t('field.listening')}</span><span className="ou-val ou-mono">{i.listening ?? <span className="os-warn">{i.mode === 'oneshot' ? t('notListeningBrowser') : t('notListening')}</span>}</span>
          <span className="ou-key">{t('field.listen')}</span><span className="ou-val ou-mono">{i.listen}</span>
          <span className="ou-key">{t('field.limits')}</span><span className="ou-val">{t('limitsLine', { d: i.limits.down_kib ? `${fmtCount(i.limits.down_kib, locale)} KiB/s` : t('unlimited'), u: i.limits.up_kib ? `${fmtCount(i.limits.up_kib, locale)} KiB/s` : t('unlimited') })}</span>
          <span className="ou-key">{t('field.interval')}</span><span className="ou-val">{t('everyN', { n: i.interval_secs })}</span>
          <span className="ou-key">{t('field.watch')}</span><span className="ou-val" data-testid="me-watch">{t(i.watch ? 'on' : 'off')}</span>
          <span className="ou-key">{t('field.discovery')}</span><span className="ou-val" data-testid="me-discovery">{!i.discovery ? t('off') : ov.discovery.status.error ? <span className="os-warn">{t('discoveryError', { e: ov.discovery.status.error })}</span> : ov.discovery.status.running && !ov.discovery.status.announcing ? t('discoveryNotAnnounced') : t('on')}</span>
          <span className="ou-key">{t('field.data')}</span><span className="ou-val ou-mono">{i.data}</span>
          <span className="ou-key">{t('field.version')}</span><span className="ou-val">{i.version}</span>
        </section>
        <section>
          <h3>{t('howTitle')}</h3>
          <ol className="os-steps">
            <li>{t('how1')}</li><li>{t('how2')}</li><li>{t('how3')}</li><li>{t('how4')}</li>
          </ol>
          <div className="os-actions">
            <button className="ou-btn ou-primary" onClick={() => setDlg({ k: 'device' })}><Icon name="link" />{t('addDevice')}</button>
            <button className="ou-btn" onClick={() => setDlg({ k: 'folder' })}><Icon name="folder" />{t('addFolder')}</button>
          </div>
        </section>
      </div>
    );
  }

  let details: React.ReactNode = <p className="os-side-note os-pad">{t('selectSomething')}</p>;
  const p = { t, tErr, locale, toast, reload: load };
  if (ov && folder) {
    const f = tab === 'files' || tab === 'deleted' ? fileRows.find((x) => x.path === sel) : undefined;
    const c = tab === 'conflicts' ? conflictRows.find((x) => x.path === sel) : undefined;
    const v = tab === 'versions' ? versionRows.find((x) => x.id === sel) : undefined;
    details = f ? <FileDetails f={f} ov={ov} t={t} locale={locale} />
      : c ? <ConflictDetails c={c} t={t} locale={locale} onKeep={(k) => void resolve(c, k)} />
      : v ? <VersionDetails v={v} t={t} locale={locale} onRestore={() => restore(v)} />
      : <FolderSettings f={folder} ov={ov} {...p} />;
  } else if (ov && device) {
    const s = logRows.find((x) => x.id === sel);
    details = s ? <SessionDetails s={s} ov={ov} t={t} locale={locale} /> : <DeviceSettings d={device} ov={ov} {...p} onRemove={() => removeDevice(device)} />;
  } else if (ov && view.k === 'log') {
    const s = logRows.find((x) => x.id === sel);
    if (s) details = <SessionDetails s={s} ov={ov} t={t} locale={locale} />;
  } else if (ov && view.k === 'me') {
    details = <p className="os-side-note os-pad">{t('meDetails')}</p>;
  }
  const detailsTitle = folder ? (sel ? t('details') : t('folderSettings')) : device ? (sel ? t('details') : t('deviceSettings')) : t('details');

  const live = ov?.live ?? [];
  const pendingN = (ov?.pending_devices.length ?? 0) + (ov?.pending_folders.length ?? 0);
  const lastSync = ov?.folders.reduce<number | null>((m, f) => (f.last_sync && (!m || f.last_sync > m) ? f.last_sync : m), null) ?? null;

  return (
    <div className="ou-app os-app">
      <div className="ou-toolbar os-toolbar" role="toolbar" aria-label="OpenSync">
        <Brand />
        <span className="ou-sep" />
        <div className="ou-search os-search">
          <Icon name="search" />
          <input ref={searchRef} className="ou-input" type="search" aria-label={t('search')} placeholder={t('searchPlaceholder')} value={q} spellCheck={false}
            onChange={(e) => setQ(e.target.value)} onKeyDown={(e) => { if (e.key === 'Escape') setQ(''); if (e.key === 'Enter') tableRef.current?.focus(); }} />
          <kbd>Ctrl F</kbd>
        </div>
        <span className="ou-sep" />
        <button className="ou-btn ou-primary" data-testid="sync-now" disabled={!!busy} title={`${t('syncNow')} (F5)`} onClick={() => void syncNow(view.k === 'device' ? view.id : undefined, view.k === 'folder' ? view.id : undefined)}>
          {busy === 'sync' ? <span className="ou-spinner" /> : <Icon name="refresh" />}<span>{t('syncNow')}</span>
        </button>
        <button className="ou-btn" title={`${t('addDevice')} (Ctrl+Shift+N)`} aria-label={t('addDevice')} onClick={() => setDlg({ k: 'device' })}><Icon name="link" /><span>{t('addDevice')}</span></button>
        <button className="ou-btn" title={`${t('addFolder')} (Ctrl+N)`} aria-label={t('addFolder')} onClick={() => setDlg({ k: 'folder' })}><Icon name="plus" /><span>{t('addFolder')}</span></button>
        <span className="ou-grow" />
        <button className="ou-icon-btn" aria-label={t('settings')} title={`${t('settings')} (Ctrl+,)`} onClick={() => setDlg({ k: 'settings' })}><Icon name="gear" /></button>
      </div>
      <div className="ou-workspace">
        <aside className="ou-panel ou-side" style={{ flex: `0 0 ${sideW}px` }}>
          <div className="ou-panel-body">
            <nav className="ou-nav" aria-label={t('navigation')}>
              <button aria-current={view.k === 'me' ? 'page' : undefined} onClick={() => go({ k: 'me' })}>
                <Icon name="shield" /><span className="ou-trunc">{ov?.info.name ?? t('view.me')}</span><span className="ou-count ou-mono">{ov ? shortId(ov.info.id) : ''}</span>
              </button>
              <h4>{t('nav.folders')}</h4>
              {ov?.folders.length === 0 && <p className="os-nav-empty">{t('noFolders')}</p>}
              {ov?.folders.map((f) => (
                <button key={f.id} data-folder={f.id} aria-current={view.k === 'folder' && view.id === f.id ? 'page' : undefined} onClick={() => go({ k: 'folder', id: f.id })} title={`${f.path}\n${t(`state.${f.state}` as Key)}`}>
                  <span className={`ou-dot ${folderDot(f.state)} os-navdot`} /><span className="ou-trunc">{f.label}</span>
                  <span className="ou-count">{f.counts?.conflicts ? <span className="os-warn">{fmtCount(f.counts.conflicts, locale)}!</span> : f.counts ? fmtCount(f.counts.files, locale) : '–'}</span>
                </button>
              ))}
              <h4>{t('nav.devices')}</h4>
              {ov?.devices.length === 0 && <p className="os-nav-empty">{t('noDevices')}</p>}
              {ov?.devices.map((d) => (
                <button key={d.id} data-device={d.id} aria-current={view.k === 'device' && view.id === d.id ? 'page' : undefined} onClick={() => go({ k: 'device', id: d.id })} title={`${d.id_grouped}\n${t(`dstate.${d.state}` as Key)}`}>
                  <span className={`ou-dot ${deviceDot(d.state)} os-navdot`} /><span className="ou-trunc">{d.name || shortId(d.id)}</span><span className="ou-count ou-mono">{shortId(d.id)}</span>
                </button>
              ))}
              <h4>{t('nav.activity')}</h4>
              <button aria-current={view.k === 'pending' ? 'page' : undefined} onClick={() => go({ k: 'pending' })}>
                <Icon name="alert" /><span className="ou-trunc">{t('view.pending')}</span><span className="ou-count">{pendingN ? <span className="os-warn">{pendingN}</span> : '0'}</span>
              </button>
              <button aria-current={view.k === 'log' ? 'page' : undefined} onClick={() => go({ k: 'log' })}>
                <Icon name="clock" /><span className="ou-trunc">{t('view.log')}</span>
              </button>
            </nav>
          </div>
        </aside>
        <div {...sideHandle} aria-label={t('resizeNav')} />
        <main className="ou-panel os-main">
          {head}
          {main}
          <Toasts items={toasts} dismiss={(id) => setToasts((l) => l.filter((x) => x.id !== id))} closeLabel={t('close')} />
        </main>
        <div {...detHandle} aria-label={t('resizeDetails')} />
        <aside className="ou-panel os-details" style={{ flex: `0 0 ${detW}px` }} aria-label={detailsTitle}>
          <div className="ou-panel-head">{detailsTitle}{sel && (folder || device) && <button className="ou-icon-btn os-head-x" aria-label={t('close')} onClick={() => setSel(null)}><Icon name="x" /></button>}</div>
          <div className="ou-panel-body os-details-scroll">{details}</div>
        </aside>
      </div>
      <footer className="ou-statusbar">
        <span className="os-sb-item" data-testid="sb-device">{ov ? `${ov.info.name} · ${shortId(ov.info.id)}` : t('loading')}</span>
        <span className="os-sb-item">{ov ? (ov.info.listening ? t('sbListening', { a: ov.info.listening }) : t('sbNotListening')) : ''}</span>
        {ov && <span className="os-sb-item" data-testid="sb-counts">{t('sbCounts', { d: ov.devices.length, f: ov.folders.length })}</span>}
        {live.map((l) => (
          <span key={l.id} className="os-sb-item os-sb-live" data-testid="sb-live">
            <span className="ou-spinner" />{t('sbSyncing', { d: ov?.devices.find((d) => d.id === l.device)?.name || shortId(l.device), f: ov?.folders.find((f) => f.id === l.folder)?.label ?? l.folder, n: l.done_files, m: l.total_files })}
            {' '}{fmtRate(rate(l.bytes_in + l.bytes_out, Math.max(1, (ov?.now ?? Date.now()) - l.started)), locale)}
          </span>
        ))}
        <span className="ou-grow" />
        {ov && (ov.info.limits.down_kib > 0 || ov.info.limits.up_kib > 0) && <span className="os-sb-item">{t('sbLimits', { d: ov.info.limits.down_kib ? fmtCount(ov.info.limits.down_kib, locale) : '∞', u: ov.info.limits.up_kib ? fmtCount(ov.info.limits.up_kib, locale) : '∞' })}</span>}
        {lastSync && <span className="os-sb-item">{t('sbLast', { d: fmtTime(lastSync, locale) })}</span>}
        {ov && ov.info.mode === 'oneshot' && <span className="os-sb-item os-warn">{t('sbBrowser')}</span>}
      </footer>
      {menu && (
        <div className="ou-menu os-menu" role="menu" style={{ left: Math.min(menu.x, window.innerWidth - 240), top: Math.min(menu.y, window.innerHeight - 120) }} onClick={(e) => e.stopPropagation()}>
          {menu.items.map((m) => <button key={m.label} role="menuitem" disabled={m.disabled} onClick={() => { setMenu(null); m.run(); }}>{m.label}</button>)}
        </div>
      )}
      {dlg?.k === 'device' && <DeviceDialog t={t} tErr={tErr} info={ov?.info ?? null} discovery={ov?.discovery ?? null} prefill={dlg.prefill} onClose={() => setDlg(null)} onDone={(n) => { setDlg(null); toast('ok', t('devicePaired', { n })); void load(); }} />}
      {dlg?.k === 'folder' && <FolderDialog t={t} tErr={tErr} devices={ov?.devices ?? []} accept={dlg.accept} onClose={() => setDlg(null)} onDone={(id, label) => { setDlg(null); toast('ok', t('folderAdded', { n: label })); void load().then(() => go({ k: 'folder', id })); }} />}
      {dlg?.k === 'settings' && <SettingsDialog t={t} tErr={tErr} info={ov?.info ?? null} lang={lang} setLang={setLang} theme={theme} setTheme={setTheme} onClose={() => setDlg(null)} onSaved={() => { setDlg(null); toast('ok', t('settingsSaved')); void load(); }} />}
      <Confirm spec={confirm} cancelLabel={t('cancel')} onClose={() => setConfirm(null)} />
    </div>
  );
}

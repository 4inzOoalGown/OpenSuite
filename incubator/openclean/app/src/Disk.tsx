import { useCallback, useEffect, useState } from 'react';
import { api, isDesktop, type DiskLevel, type DiskNote, type DiskScan, type Progress } from './api';
import { reasonKey, type Key } from './i18n';
import { baseName, formatCount, formatShare, formatSize, formatTime, parentPath, share } from './model';
import { Icon } from './ui';

type T = (k: Key, v?: Record<string, string | number>) => string;
type Tab = 'levels' | 'largest' | 'types';
const TABS: [Tab, Key][] = [['levels', 'diskLevels'], ['largest', 'diskLargest'], ['types', 'diskTypes']];

export interface Disk {
  root: string;
  setRoot: (p: string) => void;
  scan: DiskScan | null;
  level: DiskLevel | null;
  tab: Tab;
  setTab: (t: Tab) => void;
  measure: () => Promise<void>;
  enter: (folder: number) => Promise<void>;
}

export function useDisk({ active, begin, end, stopped, fail }: { active: boolean; begin: () => void; end: () => void; stopped: () => void; fail: (e: unknown) => void }): Disk {
  const [root, setRoot] = useState(() => localStorage.getItem('openclean.diskRoot') ?? '');
  const [scan, setScan] = useState<DiskScan | null>(null);
  const [level, setLevel] = useState<DiskLevel | null>(null);
  const [tab, setTab] = useState<Tab>('levels');
  const [loaded, setLoaded] = useState(false);
  const show = useCallback(async (s: DiskScan) => {
    const l = await api.diskLevel(s.id, 0);
    setScan(s);
    setLevel(l);
  }, []);
  useEffect(() => { localStorage.setItem('openclean.diskRoot', root); }, [root]);
  useEffect(() => {
    if (!active || loaded) return;
    setLoaded(true);
    api.diskStatus().then((s) => { if (s) { setRoot((r) => r || s.root); return show(s); } }).catch(fail);
  }, [active, loaded, show, fail]);
  const measure = async () => {
    if (!root.trim()) return;
    begin();
    try {
      await show(await api.diskScan(root.trim()));
      setTab('levels');
    } catch (e) {
      if (String((e as Error).message ?? e) === 'cancelled') stopped();
      else fail(e);
    } finally { end(); }
  };
  const enter = async (folder: number) => {
    if (!scan) return;
    try { setLevel(await api.diskLevel(scan.id, folder)); } catch (e) { fail(e); }
  };
  return { root, setRoot, scan, level, tab, setTab, measure, enter };
}

function Share({ value, locale }: { value: number; locale: string }) {
  return <span className="oc-share"><span className="oc-bar" aria-hidden="true"><span style={{ width: `${value * 100}%` }} /></span><span className="oc-pct">{formatShare(value, locale)}</span></span>;
}

export function DiskView({ disk, t, locale, busy, measuring, progress, fail, onLarge }: { disk: Disk; t: T; locale: string; busy: boolean; measuring: boolean; progress: Progress | null; fail: (e: unknown) => void; onLarge: (path: string) => void }) {
  const { root, setRoot, scan, level, tab, setTab, measure, enter } = disk;
  const [notes, setNotes] = useState(false);
  const missed = scan ? scan.unreadable + scan.volumes + scan.limited : 0;
  const why = (n: DiskNote) => {
    if (n.kind !== 'unreadable') return t(`missed.${n.kind}` as Key);
    const k = reasonKey(n.reason);
    return k ? t(k) : n.reason;
  };
  const reasonOf = (r: string) => { const k = reasonKey(r); return k ? t(k) : r; };
  const actions = (path: string, folder: string, system: boolean) => (
    <td className="oc-actions">
      {isDesktop() && <button className="ou-icon-btn" aria-label={`${t('reveal')}: ${path}`} title={t('reveal')} onClick={() => api.reveal(path).catch(fail)}><Icon name="open" /></button>}
      <button className="ou-icon-btn" disabled={system} aria-label={`${t('diskLarge')}: ${folder}`} title={system ? t('diskLargeNo') : t('diskLarge')} onClick={() => onLarge(folder)}><Icon name="search" /></button>
    </td>
  );
  const rest = (key: string, label: string, r: { bytes: number; files: number; modified: number }) => level && (
    <tr key={key} className="oc-rest"><td>{label}</td><td className="ou-num">{formatSize(r.bytes, locale)}</td><td><Share value={share(r.bytes, level.bytes)} locale={locale} /></td><td className="ou-num">{formatCount(r.files, locale)}</td><td className="oc-when">{formatTime(r.modified, locale)}</td><td /></tr>
  );
  const systemBadge = <span className="ou-badge" title={t('diskSystemHint')}>{t('diskSystem')}</span>;

  return (
    <>
      <div className="oc-head oc-disk-head">
        <div className="oc-head-text"><b>{t('disk')}</b><span>{t('diskHint')}</span></div>
        <form className="oc-disk-form" onSubmit={(e) => { e.preventDefault(); if (!busy) void measure(); }}>
          <input className="ou-input ou-mono" aria-label={t('diskFolder')} placeholder={t('diskFolder')} value={root} onChange={(e) => setRoot(e.target.value)} />
          {isDesktop() && <button type="button" className="ou-btn" onClick={() => api.pickFolder().then((p) => p && setRoot(p), fail)}><Icon name="folder" />{t('browse')}</button>}
          {measuring
            ? <button type="button" className="ou-btn" onClick={() => void api.cancel()}><Icon name="stop" />{t('stop')}</button>
            : <button className="ou-btn ou-primary" disabled={busy || !root.trim()}>{t('diskMeasure')}</button>}
        </form>
      </div>
      {measuring && <div className="ou-inline-msg oc-banner oc-disk-progress" role="status"><span className="ou-spinner" /><div>{progress?.phase === 'disk' ? t('diskMeasuring', { n: formatCount(progress.count, locale), size: formatSize(progress.bytes ?? 0, locale) }) : t('diskStart')}</div></div>}
      {!scan || !level ? !measuring && <div className="ou-empty"><Icon name="tree" /><b>{t('diskNone')}</b><span>{t('diskNoneHint')}</span></div> : <>
        <div className="oc-disk-sum">
          <div><b>{t('diskSum', { size: formatSize(scan.bytes, locale), files: formatCount(scan.files, locale), folders: formatCount(scan.folders, locale) })}</b> <span className="ou-mono oc-disk-root" title={scan.root}>{scan.root}</span></div>
          <span>{t('diskWhen', { d: formatTime(scan.created, locale), ms: formatCount(scan.duration_ms, locale) })} · {t('diskSkipped', { l: formatCount(scan.links, locale), o: formatCount(scan.placeholders, locale), size: formatSize(scan.placeholder_bytes, locale), s: formatCount(scan.special, locale) })}</span>
          <span>{t('diskSizes')}</span>
        </div>
        {scan.hard_links_over && <div className="ou-inline-msg ou-warn oc-banner"><Icon name="alert" /><div>{t('diskOver')}</div></div>}
        {missed > 0 && (
          <div className="ou-inline-msg ou-warn oc-banner oc-disk-missed">
            <Icon name="alert" />
            <div>{t('diskMissedSum', { u: formatCount(scan.unreadable, locale), v: formatCount(scan.volumes, locale), l: formatCount(scan.limited, locale) })}
              {notes && <ul>
                {scan.notes.map((n, i) => <li key={i}><span className="ou-mono">{n.path}</span> – <span title={n.reason}>{why(n)}</span></li>)}
                {missed > scan.notes.length && <li>{t('diskNotesMore', { n: formatCount(missed - scan.notes.length, locale) })}</li>}
              </ul>}
            </div>
            <button className="ou-btn ou-ghost oc-mini" aria-expanded={notes} onClick={() => setNotes(!notes)}>{notes ? t('diskHide') : t('diskShow')}</button>
          </div>
        )}
        <div className="ou-tabs oc-disk-tabs" role="tablist" aria-label={t('disk')}>
          {TABS.map(([k, label]) => <button key={k} role="tab" aria-selected={tab === k} onClick={() => setTab(k)}>{t(label)}</button>)}
        </div>
        {tab === 'levels' && <>
          <nav className="oc-crumbs" aria-label={t('diskPath')}>
            {level.crumbs.map((c, i) => i === level.crumbs.length - 1
              ? <span key={c.folder} aria-current="location" title={level.path}>{c.name}</span>
              : <span key={c.folder}><button className="oc-link" onClick={() => void enter(c.folder)}>{c.name}</button><Icon name="chev" /></span>)}
            <span className="oc-crumb-sum">{formatSize(level.bytes, locale)}</span>
          </nav>
          {level.problem && <div className="ou-inline-msg ou-warn oc-banner"><Icon name="alert" /><div>{t('diskProblem', { reason: reasonOf(level.problem) })}</div></div>}
          {level.changed && <div className="ou-inline-msg oc-banner oc-disk-changed"><Icon name="refresh" /><div>{t('diskChanged')}</div></div>}
          {level.entries.length === 0 && !level.folded ? <div className="ou-empty"><Icon name="folder" /><b>{t('diskEmpty')}</b></div> : (
            <div className="ou-panel-body oc-tablewrap">
              <table className="ou-table ou-dense oc-disk" aria-label={t('diskLevels')}>
                <colgroup><col /><col className="oc-c-size" /><col className="oc-c-share" /><col className="oc-c-files" /><col className="oc-c-date" /><col className="oc-c-act" /></colgroup>
                <thead><tr><th>{t('name')}</th><th className="ou-num">{t('size')}</th><th>{t('diskShare')}</th><th className="ou-num">{t('files')}</th><th className="oc-when">{t('modified')}</th><th /></tr></thead>
                <tbody>
                  {level.entries.map((e) => (
                    <tr key={`${e.folder ?? 'f'}/${e.name}`} onDoubleClick={() => { if (e.folder !== null) void enter(e.folder); }}>
                      <td title={e.path}><div className="oc-name">
                        <Icon name={e.folder !== null ? 'folder' : 'file'} />
                        {e.folder !== null ? <button className="oc-link" onClick={() => void enter(e.folder!)}>{e.name}</button> : <span className="oc-plain">{e.name}</span>}
                        {e.system && systemBadge}
                        {e.linked && <span className="ou-badge" title={t('diskLinkedHint')}>{t('diskLinked')}</span>}
                        {e.missed > 0 && <span className="ou-badge ou-warn" title={t('diskMissedHint')}>{t('diskMissed', { n: formatCount(e.missed, locale) })}</span>}
                      </div></td>
                      <td className="ou-num">{formatSize(e.bytes, locale)}</td>
                      <td><Share value={share(e.bytes, level.bytes)} locale={locale} /></td>
                      <td className="ou-num">{formatCount(e.files, locale)}</td>
                      <td className="oc-when">{formatTime(e.modified, locale)}</td>
                      {actions(e.path, e.folder !== null ? e.path : level.path, e.folder !== null ? e.system : level.system)}
                    </tr>
                  ))}
                  {level.more && rest('more', t('diskMore', { n: formatCount(level.more.count, locale) }), level.more)}
                  {level.folded && rest('folded', t('diskFolded', { n: formatCount(level.folded.count, locale) }), level.folded)}
                </tbody>
              </table>
            </div>
          )}
        </>}
        {tab === 'largest' && (
          <div className="ou-panel-body oc-tablewrap">
            <table className="ou-table ou-dense oc-disk" aria-label={t('diskLargest')}>
              <colgroup><col /><col className="oc-c-size" /><col className="oc-c-share" /><col className="oc-c-date" /><col className="oc-c-act" /></colgroup>
              <thead><tr><th>{t('name')}</th><th className="ou-num">{t('size')}</th><th>{t('diskShare')}</th><th className="oc-when">{t('modified')}</th><th /></tr></thead>
              <tbody>
                {scan.largest.map((f) => (
                  <tr key={f.path}>
                    <td title={f.path}><div className="oc-name"><Icon name="file" /><span className="oc-base">{baseName(f.path)}</span><span className="oc-dir ou-mono"><bdi>{parentPath(f.path)}</bdi></span>{f.system && systemBadge}</div></td>
                    <td className="ou-num">{formatSize(f.bytes, locale)}</td>
                    <td><Share value={share(f.bytes, scan.bytes)} locale={locale} /></td>
                    <td className="oc-when">{formatTime(f.modified, locale)}</td>
                    {actions(f.path, parentPath(f.path), f.system)}
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
        {tab === 'types' && (
          <div className="ou-panel-body oc-tablewrap">
            <table className="ou-table ou-dense oc-disk oc-types" aria-label={t('diskTypes')}>
              <colgroup><col /><col className="oc-c-size" /><col className="oc-c-share" /><col className="oc-c-files" /></colgroup>
              <thead><tr><th>{t('diskType')}</th><th className="ou-num">{t('size')}</th><th>{t('diskShare')}</th><th className="ou-num">{t('files')}</th></tr></thead>
              <tbody>
                {scan.types.map((k) => <tr key={k.kind}><td>{t(`type.${k.kind}` as Key)}</td><td className="ou-num">{formatSize(k.bytes, locale)}</td><td><Share value={share(k.bytes, scan.bytes)} locale={locale} /></td><td className="ou-num">{formatCount(k.files, locale)}</td></tr>)}
              </tbody>
            </table>
          </div>
        )}
      </>}
    </>
  );
}

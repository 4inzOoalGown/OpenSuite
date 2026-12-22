import { Fragment, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import type { ChangeKind, Comparison, CompareRow, Exported, FoundVersion, Profile, RepoInfo, SearchResult, SnapshotRow } from './api';
import { Inspector, type Layout, type Ops } from './App';
import { PathField, Row, useUi } from './common';
import { filterRows, formatBytes, formatCount, formatNs, formatTime, groupByFolder, newestFirst, predecessor, sameProfile, shortId } from './model';
import { Icon } from './ui';

const PAGE = 500;

export interface SearchState { repo: string; q: string; r: SearchResult | null }

function Msg({ kind, children }: { kind: 'warn' | 'error'; children: ReactNode }) {
  return <div className={`ou-inline-msg ou-${kind} ob-msg`} role={kind === 'error' ? 'alert' : 'status'}><Icon name="alert" /><span>{children}</span></div>;
}

function Blank({ layout, icon, title, text }: { layout: Layout; icon: string; title: string; text: string }) {
  const { t } = useUi();
  return (
    <>
      <main className="ou-panel ob-main"><div className="ou-empty"><Icon name={icon} /><b>{title}</b><span>{text}</span></div></main>
      <Inspector layout={layout} title={t('details')}><p className="ob-side-note">{text}</p></Inspector>
    </>
  );
}

const versionKey = (g: number, v: number) => `${g}:${v}`;

export function SearchView({ layout, info, state, setState, ops, busy }: {
  layout: Layout; info: RepoInfo | null; state: SearchState; setState: (q: string, r: SearchResult) => void; ops: Ops; busy: boolean;
}) {
  const { t, locale } = useUi();
  const [q, setQ] = useState(state.q);
  const [sel, setSel] = useState<string | null>(null);
  const [shown, setShown] = useState(PAGE);
  const wrap = useRef<HTMLDivElement>(null);
  const r = state.r;
  const flat = useMemo(() => (r?.groups ?? []).slice(0, shown).flatMap((g, i) => g.versions.map((v, j) => ({ key: versionKey(i, j), g, v }))), [r, shown]);
  const cur = flat.find((x) => x.key === sel) ?? null;
  if (!info) return <Blank layout={layout} icon="search" title={t('nav.search')} text={t('noRepo')} />;

  const go = async () => {
    if (!q.trim() || busy) return;
    const found = await ops.scan<SearchResult>('search', 'search_files', { query: q.trim() });
    if (!found) return;
    setShown(PAGE);
    setSel(found.groups.length ? versionKey(0, 0) : null);
    setState(q.trim(), found);
  };
  const restore = (path: string, v: FoundVersion) => ops.openRestore(v.last.id, { path, type: v.type, size: v.size, mtime_ns: v.mtime_ns, changed: v.changed });
  const seriesName = (n: number) => { const s = r!.series[n]; return `${s.profile ?? t('noProfile')} · ${s.host} · ${s.source}`; };
  const onKey = (e: React.KeyboardEvent) => {
    if (e.key === 'Enter' && cur && !busy) { e.preventDefault(); restore(cur.g.path, cur.v); return; }
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
    e.preventDefault();
    const n = flat[Math.max(0, Math.min(flat.length - 1, flat.findIndex((x) => x.key === sel) + (e.key === 'ArrowDown' ? 1 : -1)))];
    if (n) { setSel(n.key); wrap.current?.querySelector(`tr[data-key="${n.key}"]`)?.scrollIntoView({ block: 'nearest' }); }
  };

  return (
    <>
      <main className="ou-panel ob-main ob-find">
        <div className="ob-head">
          <form className="ob-findform" onSubmit={(e) => { e.preventDefault(); void go(); }}>
            <div className="ou-search ob-findbox"><Icon name="search" /><input className="ou-input" autoFocus maxLength={256} spellCheck={false} aria-label={t('findLabel')} placeholder={t('findPlaceholder')} value={q} onChange={(e) => setQ(e.target.value)} /></div>
            <button type="submit" className="ou-btn ou-primary" disabled={busy || !q.trim()}>{t('findGo')}</button>
          </form>
        </div>
        {r && <div className="ob-crumbs ob-findsum" role="status">{t('findSummary', { q: r.query, p: formatCount(r.groups.length, locale), v: formatCount(r.groups.reduce((a, g) => a + g.versions.length, 0), locale), s: formatCount(r.snapshots, locale) })}</div>}
        {r?.truncated && <Msg kind="warn">{t('findLimited', { n: formatCount(r.groups.length, locale) })}</Msg>}
        {!!r?.unreadable_total && <Msg kind="error"><span title={r.unreadable.map((u) => u.message).join('\n')}>{t('findUnreadable', { n: formatCount(r.unreadable_total, locale) })}</span></Msg>}
        {!!r?.skipped && <Msg kind="warn">{t('skippedEntries', { n: formatCount(r.skipped, locale) })}</Msg>}
        <div className="ou-panel-body ob-tablewrap" ref={wrap} tabIndex={0} onKeyDown={onKey} aria-label={t('findResults')}>
          {!r ? <div className="ou-empty"><Icon name="search" /><b>{t('nav.search')}</b><span>{t('findHint')}</span></div>
            : !r.groups.length ? <div className="ou-empty"><Icon name="search" /><b>{t('findNone')}</b><span>{t('findHint')}</span></div> : (
              <table className="ou-table ob-table ob-versions">
                <colgroup><col className="ob-c-when" /><col className="ob-c-size" /><col /><col /><col className="ob-c-num" /></colgroup>
                <thead><tr><th>{t('colModified')}</th><th className="ou-num">{t('colSize')}</th><th>{t('colFirst')}</th><th>{t('colLast')}</th><th className="ou-num">{t('colIn')}</th></tr></thead>
                <tbody>
                  {r.groups.slice(0, shown).map((g, i) => (
                    <Fragment key={`${g.series}:${g.path}`}>
                      <tr className="ob-group"><td colSpan={5} title={g.path}>
                        <span className="ob-fname">
                          <Icon name={g.versions[0].type === 'symlink' ? 'link' : 'file'} /><b className="ou-trunc">{g.path}</b>
                          {g.deleted_since && <span className="ou-badge ou-warn" title={t('deletedTitle')}>{t('deletedSince', { t: formatTime(g.deleted_since.time, locale) })}</span>}
                          {r.series.length > 1 && <span className="ob-muted ou-trunc" title={seriesName(g.series)}>{r.series[g.series].profile ?? r.series[g.series].source}</span>}
                        </span>
                      </td></tr>
                      {g.versions.map((v, j) => {
                        const key = versionKey(i, j);
                        return (
                          <tr key={key} data-key={key} aria-selected={key === sel} onClick={() => setSel(key)} onDoubleClick={() => !busy && restore(g.path, v)}>
                            <td className="ob-indent">{formatNs(v.mtime_ns, locale)}</td><td className="ou-num">{v.type === 'symlink' ? '' : formatBytes(v.size, locale)}</td>
                            <td>{formatTime(v.first.time, locale)}</td><td>{formatTime(v.last.time, locale)}</td><td className="ou-num">{formatCount(v.snapshots, locale)}</td>
                          </tr>
                        );
                      })}
                    </Fragment>
                  ))}
                </tbody>
              </table>
            )}
          {r && r.groups.length > shown && <button className="ou-btn ob-moreres" onClick={() => setShown(shown + PAGE)}>{t('showMore', { n: formatCount(r.groups.length - shown, locale) })}</button>}
        </div>
      </main>
      <Inspector layout={layout} title={cur ? cur.g.path.split('/').pop() ?? '' : t('details')}>
        {!cur ? <p className="ob-side-note">{t('findSelect')}</p> : (
          <div className="ob-insp">
            <div className="ob-formbar"><button className="ou-btn ou-primary ob-restore-version" disabled={busy} onClick={() => restore(cur.g.path, cur.v)}><Icon name="undo" />{t('restoreVersion')}</button></div>
            {cur.g.deleted_since && <div className="ou-inline-msg ou-warn" role="status"><Icon name="alert" /><span>{t('deletedSince', { t: formatTime(cur.g.deleted_since.time, locale) })}. {t('deletedTitle')}</span></div>}
            {cur.v.changed && <div className="ou-inline-msg ou-warn" role="status"><Icon name="alert" /><span>{t('changedInSnapshot')}</span></div>}
            <div className="ou-props ob-props">
              <Row k={t('repo.path')}><span className="ou-mono">{cur.g.path}</span></Row>
              <Row k={t('colType')}>{t(`type.${cur.v.type}`)}</Row>
              {cur.v.target && <Row k={t('linkTarget')}><span className="ou-mono">{cur.v.target}</span></Row>}
              {cur.v.type === 'file' && <Row k={t('colSize')}>{formatBytes(cur.v.size, locale)}</Row>}
              <Row k={t('colModified')}>{formatNs(cur.v.mtime_ns, locale)}</Row>
              <Row k={t('colFirst')}>{`${formatTime(cur.v.first.time, locale)} · ${shortId(cur.v.first.id)}`}</Row>
              <Row k={t('colLast')}>{`${formatTime(cur.v.last.time, locale)} · ${shortId(cur.v.last.id)}`}</Row>
              <Row k={t('colIn')}>{formatCount(cur.v.snapshots, locale)}</Row>
              <Row k={t('profile')}>{r!.series[cur.g.series].profile ?? '–'}</Row>
              <Row k={t('snapSource')}><span className="ou-mono">{r!.series[cur.g.series].source}</span></Row>
              <Row k={t('snapHost')}>{r!.series[cur.g.series].host}</Row>
            </div>
            <p className="ob-muted">{t('restoreVersionNote')}</p>
          </div>
        )}
      </Inspector>
    </>
  );
}

const KINDS: ChangeKind[] = ['added', 'removed', 'changed', 'renamed'];
const tone = (k: ChangeKind) => (k === 'added' ? 'ou-ok' : k === 'removed' ? 'ou-error' : k === 'changed' ? 'ou-warn' : 'ou-info');

export function CompareView({ layout, info, profile, snaps, snapsErr, initial, ops, busy }: {
  layout: Layout; info: RepoInfo | null; profile: Profile | null; snaps: SnapshotRow[] | null; snapsErr: string | null; initial: string | null; ops: Ops; busy: boolean;
}) {
  const { t, locale, toast } = useUi();
  const rows = useMemo(() => newestFirst((snaps ?? []).filter((s) => !s.error)), [snaps]);
  const [newer, setNewer] = useState<string | null>(initial);
  const [older, setOlder] = useState<string | null>(null);
  const [res, setRes] = useState<Comparison | null>(null);
  const [kind, setKind] = useState<ChangeKind | 'all'>('all');
  const [text, setText] = useState('');
  const [grouped, setGrouped] = useState(true);
  const [closed, setClosed] = useState(new Set<string>());
  const [shown, setShown] = useState(PAGE);
  const [folder, setFolder] = useState(() => localStorage.getItem('openbackup.exportFolder') ?? '');
  const auto = useRef(!initial);

  const n = rows.find((r) => r.id === newer) ?? rows.find((r) => r.profile === profile?.name) ?? rows[0] ?? null;
  const olderRows = n ? rows.slice(rows.indexOf(n) + 1).filter((r) => sameProfile(r, n)) : [];
  const o = olderRows.find((r) => r.id === older) ?? (n ? predecessor(rows, n.id) : null);
  const list = useMemo(() => filterRows(res?.rows ?? [], kind, text), [res, kind, text]);
  const visible = useMemo(() => list.slice(0, shown), [list, shown]);
  const page = useMemo(() => groupByFolder(visible), [visible]);
  useEffect(() => { localStorage.setItem('openbackup.exportFolder', folder); }, [folder]);
  useEffect(() => { setShown(PAGE); }, [res, kind, text]);
  const go = async () => {
    if (!n || !o) return;
    setRes(null);
    setClosed(new Set());
    setRes(await ops.scan<Comparison>('compare', 'compare_snapshots', { older: o.id, newer: n.id }));
  };
  useEffect(() => { if (!auto.current && n && o) { auto.current = true; void go(); } }, [rows]);
  if (!info) return <Blank layout={layout} icon="copy" title={t('compareTitle')} text={t('noRepo')} />;

  const many = new Set(rows.map((r) => `${r.host}\n${r.profile ?? r.source}`)).size > 1;
  const name = (r: SnapshotRow) => `${formatTime(r.time ?? 0, locale)} · ${shortId(r.id)}${many ? ` · ${r.profile ?? r.source ?? ''}` : ''}`;
  const save = async () => {
    const x = await ops.scan<Exported>('compare', 'compare_export', { older: res!.older.id, newer: res!.newer.id, change: kind === 'all' ? null : kind, text, folder: folder.trim(), lang: locale.slice(0, 2) });
    if (x) toast({ kind: 'ok', title: t('csvSaved', { n: formatCount(x.rows, locale) }), text: x.path });
  };
  const size = (r: CompareRow) => {
    const s = (x: CompareRow['old']) => (x && x.type === 'file' ? formatBytes(x.size, locale) : '–');
    return r.change === 'changed' ? `${s(r.old)} → ${s(r.new)}` : s(r.new ?? r.old);
  };
  const line = (r: CompareRow) => (
    <tr key={`${r.change}:${r.path}`} data-change={r.change}>
      <td><span className={`ou-badge ${tone(r.change)}`}>{t(`change.${r.change}`)}</span></td>
      <td title={r.from ? `${r.from} → ${r.path}` : r.path}>{grouped ? r.path.split('/').pop() : r.path}{r.from && <span className="ob-muted"> ← {r.from}</span>}</td>
      <td className="ou-num">{size(r)}</td>
      <td>{formatNs((r.new ?? r.old)!.mtime_ns, locale)}</td>
    </tr>
  );
  const flip = (f: string) => setClosed((c) => { const x = new Set(c); if (x.has(f)) x.delete(f); else x.add(f); return x; });
  const s = res?.totals;

  return (
    <>
      <main className="ou-panel ob-main ob-compare">
        <div className="ob-head"><div className="ob-head-text"><b>{t('compareTitle')}</b></div></div>
        <div className="ob-actions">
          <label className="ob-pick"><span>{t('compareNewer')}</span>
            <select className="ou-select" aria-label={t('compareNewer')} value={n?.id ?? ''} disabled={busy} onChange={(e) => { setNewer(e.target.value); setOlder(null); setRes(null); }}>
              {!rows.length && <option value="">{t('chooseSnapshot')}</option>}
              {rows.map((r) => <option key={r.id} value={r.id}>{name(r)}</option>)}
            </select></label>
          <label className="ob-pick"><span>{t('compareOlder')}</span>
            <select className="ou-select" aria-label={t('compareOlder')} value={o?.id ?? ''} disabled={busy || !olderRows.length} onChange={(e) => { setOlder(e.target.value); setRes(null); }}>
              {!olderRows.length && <option value="">{t('compareNoOlder')}</option>}
              {olderRows.map((r) => <option key={r.id} value={r.id}>{name(r)}</option>)}
            </select></label>
          <button className="ou-btn ou-primary ob-compare-go" disabled={busy || !n || !o} onClick={() => void go()}>{t('compareGo')}</button>
        </div>
        {snapsErr && <Msg kind="error">{snapsErr}</Msg>}
        {res && s && (
          <>
            <div className="ob-actions ob-totals" role="status">
              {KINDS.map((k) => <span key={k} className={`ou-badge ${s[k] ? tone(k) : ''}`} data-total={k}>{t(`change.${k}`)}: {formatCount(s[k], locale)}</span>)}
              <span className="ou-grow" />
              <input className="ou-input ob-filter" aria-label={t('compareFilter')} placeholder={t('compareFilter')} value={text} onChange={(e) => setText(e.target.value)} />
              <select className="ou-select ob-kind" aria-label={t('compareKind')} value={kind} onChange={(e) => setKind(e.target.value as ChangeKind | 'all')}>
                <option value="all">{t('compareAll')}</option>
                {KINDS.map((k) => <option key={k} value={k}>{t(`change.${k}`)}</option>)}
              </select>
              <label className="ou-check"><input type="checkbox" checked={grouped} onChange={(e) => setGrouped(e.target.checked)} />{t('compareGroup')}</label>
            </div>
            {res.rows_total > res.rows.length && <Msg kind="warn">{t(info.encrypted ? 'compareLimited' : 'compareLimitedCsv', { n: formatCount(res.rows.length, locale), a: formatCount(res.rows_total, locale) })}</Msg>}
            {!!res.skipped && <Msg kind="warn">{t('skippedEntries', { n: formatCount(res.skipped, locale) })}</Msg>}
          </>
        )}
        <div className="ou-panel-body ob-tablewrap" tabIndex={0} aria-label={t('compareTitle')}>
          {!res ? <div className="ou-empty">{busy || (!snaps && !snapsErr) ? <span className="ou-spinner" /> : <><Icon name="copy" /><b>{t('compareTitle')}</b><span>{n && !o ? t('compareNoOlder') : t('compareHint')}</span></>}</div>
            : !list.length ? <div className="ou-empty"><Icon name="check" /><b>{t(res.rows_total ? 'compareNoMatch' : 'compareSame')}</b></div> : (
              <table className="ou-table ob-table ob-changes">
                <colgroup><col className="ob-c-op" /><col /><col className="ob-c-sizes" /><col className="ob-c-time" /></colgroup>
                <thead><tr><th>{t('colChange')}</th><th>{t('colName')}</th><th className="ou-num">{t('colSize')}</th><th>{t('colModified')}</th></tr></thead>
                <tbody>
                  {!grouped ? visible.map(line) : page.map((g) => (
                    <Fragment key={g.folder}>
                      <tr className="ob-group"><td colSpan={4} title={g.folder}>
                        <button className="ob-linkbtn ob-fname" aria-expanded={!closed.has(g.folder)} onClick={() => flip(g.folder)}><Icon name="chev" className={`ou-icon ob-fold ${closed.has(g.folder) ? '' : 'ob-open'}`} /><Icon name="folder" /><b className="ou-trunc">{g.folder || t('root')}</b><span className="ob-muted">{formatCount(g.rows.length, locale)}</span></button>
                      </td></tr>
                      {!closed.has(g.folder) && g.rows.map(line)}
                    </Fragment>
                  ))}
                </tbody>
              </table>
            )}
          {list.length > shown && <button className="ou-btn ob-moreres" onClick={() => setShown(shown + PAGE)}>{t('showMore', { n: formatCount(list.length - shown, locale) })}</button>}
        </div>
      </main>
      <Inspector layout={layout} title={t('details')}>
        {!res || !s ? <p className="ob-side-note">{t('compareHint')}</p> : (
          <div className="ob-insp">
            <div className="ou-props ob-props">
              <div className="ou-group">{t('compareTotals')}</div>
              <Row k={t('change.added')}>{`${formatCount(s.added, locale)} · ${formatBytes(s.added_bytes, locale)}`}</Row>
              <Row k={t('change.removed')}>{`${formatCount(s.removed, locale)} · ${formatBytes(s.removed_bytes, locale)}`}</Row>
              <Row k={t('change.changed')}>{formatCount(s.changed, locale)}</Row>
              <Row k={t('change.renamed')}>{formatCount(s.renamed, locale)}</Row>
              <Row k={t('compareUnchanged')}>{formatCount(s.unchanged, locale)}</Row>
              <Row k={t('compareAttributes')}>{formatCount(s.attributes_only, locale)}</Row>
              <Row k={t('compareDirs')}>{`+${formatCount(s.dirs_added, locale)} / −${formatCount(s.dirs_removed, locale)}`}</Row>
              {([['compareNewer', res.newer], ['compareOlder', res.older]] as const).map(([k, x]) => (
                <Fragment key={k}>
                  <div className="ou-group">{t(k)}</div>
                  <Row k={t('colTime')}>{`${formatTime(x.time, locale)} · ${shortId(x.id)}`}</Row>
                  <Row k={t('colFiles')}>{`${formatCount(x.files, locale)} · ${formatBytes(x.bytes, locale)}`}</Row>
                  <Row k={t('snapSource')}><span className="ou-mono">{x.source}</span></Row>
                </Fragment>
              ))}
            </div>
            <p className="ob-muted">{t('compareRenameNote')}</p>
            <fieldset className="ob-fieldset" aria-label={t('csvTitle')}>
              <legend className="ob-legend">{t('csvTitle')}</legend>
              {info.encrypted ? <p className="ob-muted ob-csv-off">{t('csvEncrypted')}</p> : (
                <>
                  <PathField label={t('csvFolder')} value={folder} onChange={setFolder} info={t('csvNote')} />
                  <div className="ob-formbar"><button className="ou-btn ob-csv" disabled={busy || !folder.trim() || !list.length} onClick={() => void save()}><Icon name="file" />{t('csvSave')}</button></div>
                </>
              )}
            </fieldset>
          </div>
        )}
      </Inspector>
    </>
  );
}

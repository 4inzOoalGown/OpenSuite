import { useCallback, useEffect, useMemo, useState } from 'react';
import type { Child, Conflict, Decision, Found, Listing, Plan, RepoInfo, SnapshotRow } from './api';
import { Inspector, type Layout, type Ops, type Settings } from './App';
import { errText, PathField, useMenu, useUi } from './common';
import { crumbs, formatBytes, formatCount, formatNs, formatTime, isCovered, newestFirst, parentOf, partly, selectionTotals, shortId, sortChildren, toggleSelection } from './model';
import { Icon } from './ui';

function TreeNode({ path, name, depth, open, toggle, load, cache, cur, go }: {
  path: string; name: string; depth: number; open: Set<string>; toggle: (p: string) => void; load: (p: string) => void; cache: Map<string, Child[]>; cur: string; go: (p: string) => void;
}) {
  const kids = cache.get(path)?.filter((c) => c.type === 'dir');
  const isOpen = open.has(path);
  return (
    <li role="treeitem" aria-expanded={kids && kids.length === 0 ? undefined : isOpen} aria-selected={cur === path} aria-level={depth + 1} tabIndex={cur === path ? 0 : -1}
      onKeyDown={(e) => {
        if (e.target !== e.currentTarget) return;
        if (e.key === 'ArrowRight' && !isOpen) { e.preventDefault(); load(path); toggle(path); }
        if (e.key === 'ArrowLeft' && isOpen) { e.preventDefault(); toggle(path); }
        if (e.key === 'Enter') { e.preventDefault(); go(path); }
      }}>
      <div className="ou-row" onClick={() => { go(path); if (!isOpen) { load(path); toggle(path); } }}>
        <span onClick={(e) => { e.stopPropagation(); load(path); toggle(path); }} className="ob-twisty-hit"><Icon name="chev" className="ou-twisty" /></span>
        <Icon name="folder" />
        <span className="ou-trunc">{name}</span>
      </div>
      {isOpen && kids && kids.length > 0 && (
        <ul role="group">
          {kids.map((k) => <TreeNode key={k.path} path={k.path} name={k.name} depth={depth + 1} open={open} toggle={toggle} load={load} cache={cache} cur={cur} go={go} />)}
        </ul>
      )}
    </li>
  );
}

export function RestoreView({ layout, info, snaps, snapsErr, initial, file, ops, busy, settings }: {
  layout: Layout; info: RepoInfo | null; snaps: SnapshotRow[] | null; snapsErr: string | null; initial: string | null; file: Found | null; ops: Ops; busy: boolean; settings: Settings;
}) {
  const { t, locale, fail } = useUi();
  const rows = useMemo(() => newestFirst((snaps ?? []).filter((s) => !s.error)), [snaps]);
  const [snap, setSnap] = useState<string | null>(initial);
  const [dir, setDir] = useState('');
  const [cache, setCache] = useState(new Map<string, Child[]>());
  const [open, setOpen] = useState(new Set<string>(['']));
  const [known] = useState(new Map<string, Child>());
  const [selection, setSelection] = useState<string[]>([]);
  const [sort, setSort] = useState<{ key: 'name' | 'size' | 'mtime'; dir: 1 | -1 }>({ key: 'name', dir: 1 });
  const [q, setQ] = useState('');
  const [found, setFound] = useState<Found[] | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [target, setTarget] = useState(() => localStorage.getItem('openbackup.restoreTarget') ?? '');
  const [conflict, setConflict] = useState<Conflict>(settings.conflict);
  const [plan, setPlan] = useState<Plan | null>(null);
  const [decisions, setDecisions] = useState<Record<string, Decision>>({});
  const [checking, setChecking] = useState(false);
  const [openMenu, menuNode] = useMenu();

  useEffect(() => { if (initial) setSnap(initial); }, [initial]);
  useEffect(() => { if (!snap && rows.length) setSnap(rows[0].id); }, [rows, snap]);
  useEffect(() => { localStorage.setItem('openbackup.restoreTarget', target); }, [target]);
  useEffect(() => {
    setDir(''); setCache(new Map()); setOpen(new Set([''])); setFound(null); setPlan(null); setErr(null); known.clear();
    const f = snap === initial ? file : null;
    if (f) known.set(f.path, { ...f, name: f.path, files: f.type === 'file' ? 1 : 0 });
    setSelection(f ? [f.path] : []);
  }, [snap]);

  const load = useCallback(async (path: string) => {
    if (!snap || cache.has(path)) return;
    try {
      const l = await ops.repoCall<Listing>('snapshot_ls', { snapshot: snap, path });
      for (const c of l.children) known.set(c.path, c);
      setCache((m) => new Map(m).set(path, l.children));
      setErr(null);
    } catch (e) { setErr(errText(e)); }
  }, [snap, cache, ops, known]);
  useEffect(() => { void load(dir); }, [dir, snap, load]);
  useEffect(() => { setPlan(null); }, [selection, target, conflict]);

  const children = useMemo(() => sortChildren(cache.get(dir) ?? [], sort.key, sort.dir), [cache, dir, sort]);
  const totals = selectionTotals(selection, known);
  const snapRow = rows.find((r) => r.id === snap);
  const toggle = (p: string) => setOpen((s) => { const n = new Set(s); if (n.has(p)) n.delete(p); else n.add(p); return n; });
  const go = (p: string) => { setDir(p); setFound(null); };
  const allHere = children.length > 0 && children.every((c) => isCovered(c.path, selection));
  const search = async () => {
    if (!q.trim() || !snap) { setFound(null); return; }
    try { setFound(await ops.repoCall<Found[]>('snapshot_find', { snapshot: snap, query: q.trim(), limit: 500 })); } catch (e) { fail(e); }
  };
  const check = async (): Promise<Plan | null> => {
    if (!snap) return null;
    setChecking(true);
    try {
      const p = await ops.repoCall<Plan>('restore_plan', { snapshot: snap, target: target.trim(), paths: selection, conflict });
      setPlan(p);
      setDecisions(Object.fromEntries(p.conflicts.map((c) => [c.path, 'skip' as Decision])));
      return p;
    } catch (e) { fail(e); return null; } finally { setChecking(false); }
  };
  const restore = async () => {
    let p = plan;
    if (!p) {
      p = await check();
      if (!p || (conflict === 'ask' && p.conflicts_total > 0) || !p.enough_space) return;
    }
    const r = await ops.run('restore', { snapshot: snap, target: target.trim(), paths: selection, conflict, decisions: conflict === 'ask' ? decisions : {} });
    if (r) setPlan(null);
  };
  const rowMenu = (c: Child) => [
    { label: isCovered(c.path, selection) ? t('clearSelection') : t('selected'), run: () => setSelection((s) => toggleSelection(s, c.path)), disabled: isCovered(c.path, selection) && !selection.includes(c.path) },
    { label: `${t('restore')}: ${c.name}`, run: () => { setSelection([c.path]); }, disabled: busy },
  ];

  if (!info) return (<><main className="ou-panel ob-main"><div className="ou-empty"><Icon name="undo" /><b>{t('nav.restore')}</b><span>{t('noRepo')}</span></div></main><Inspector layout={layout} title={t('details')}><p className="ob-side-note">{t('noRepo')}</p></Inspector></>);

  return (
    <>
      <main className="ou-panel ob-main ob-restore">
        <div className="ob-head">
          <label className="ob-snapsel"><span>{t('snapshot')}</span>
            <select className="ou-select" aria-label={t('snapshot')} value={snap ?? ''} onChange={(e) => setSnap(e.target.value)}>
              {!rows.length && <option value="">{t('chooseSnapshot')}</option>}
              {rows.map((r) => <option key={r.id} value={r.id}>{`${formatTime(r.time ?? 0, locale)} · ${shortId(r.id)} · ${formatCount(r.summary?.files ?? 0, locale)} ${t('colFiles')}`}</option>)}
            </select>
          </label>
          <span className="ou-grow" />
          <div className="ou-search ob-search">
            <Icon name="search" />
            <input className="ou-input" aria-label={t('search')} placeholder={t('search')} value={q} onChange={(e) => { setQ(e.target.value); if (!e.target.value) setFound(null); }} onKeyDown={(e) => { if (e.key === 'Enter') void search(); }} />
          </div>
        </div>
        {(snapsErr || err) && <div className="ou-inline-msg ou-error ob-msg" role="alert"><Icon name="alert" /><span>{snapsErr ?? err}</span></div>}
        <div className="ob-browser">
          <div className="ob-tree ou-panel-body" aria-label={t('folders')}>
            <ul className="ou-tree" role="tree" aria-label={t('folders')}>
              {snap && <TreeNode path="" name={snapRow?.source?.split(/[\\/]/).filter(Boolean).pop() ?? t('root')} depth={0} open={open} toggle={toggle} load={(p) => void load(p)} cache={cache} cur={dir} go={go} />}
            </ul>
          </div>
          <div className="ob-list">
            <div className="ob-crumbs">
              <button className="ou-btn ob-up" disabled={!dir || !!found} aria-label={t('up')} title={t('up')} onClick={() => go(parentOf(dir))}><Icon name="up" /></button>
              {found ? <span>{t('searchResults', { n: formatCount(found.length, locale) })}</span> : (
                <>
                  <button className="ob-crumb" onClick={() => go('')}>{snapRow?.source ?? t('root')}</button>
                  {crumbs(dir).map((c) => <span key={c.path}><span className="ob-crumb-sep">/</span><button className="ob-crumb" onClick={() => go(c.path)}>{c.name}</button></span>)}
                </>
              )}
            </div>
            <div className="ou-panel-body ob-tablewrap">
              <table className="ou-table ob-table ob-files">
                <colgroup><col className="ob-c-check" /><col /><col className="ob-c-type" /><col className="ob-c-size" /><col className="ob-c-time" /></colgroup>
                <thead><tr>
                  <th><input type="checkbox" aria-label={t('selectAll')} title={t('selectAll')} disabled={!!found || !children.length} checked={allHere} onChange={() => setSelection((s) => allHere ? s.filter((x) => !children.some((c) => c.path === x)) : children.reduce((a, c) => (isCovered(c.path, a) ? a : toggleSelection(a, c.path)), s))} /></th>
                  {([['name', t('colName')], ['type', t('colType')], ['size', t('colSize')], ['mtime', t('colModified')]] as const).map(([k, l]) => (
                    <th key={k} className={k === 'size' ? 'ou-num' : undefined} aria-sort={sort.key === k ? (sort.dir === 1 ? 'ascending' : 'descending') : undefined}
                      onClick={() => k !== 'type' && setSort((s) => ({ key: k, dir: s.key === k ? (s.dir === 1 ? -1 : 1) : 1 }))}>{l}</th>
                  ))}
                </tr></thead>
                <tbody>
                  {(found ?? children).map((c) => {
                    const name = found ? c.path : (c as Child).name;
                    const covered = isCovered(c.path, selection);
                    const ch = c as Child;
                    return (
                      <tr key={c.path} aria-selected={covered} onDoubleClick={() => c.type === 'dir' && go(c.path)} onContextMenu={(e) => { if (!found) openMenu(e, rowMenu(ch)); }}>
                        <td><input type="checkbox" aria-label={c.path} checked={covered} disabled={covered && !selection.includes(c.path)} ref={(el) => { if (el) el.indeterminate = !covered && partly(c.path, selection); }}
                          onChange={() => { if (found) known.set(c.path, { name: c.path, path: c.path, type: c.type, size: c.size, files: c.type === 'file' ? 1 : 0, mtime_ns: c.mtime_ns, changed: c.changed }); setSelection((s) => toggleSelection(s, c.path)); }} /></td>
                        <td title={c.path}>
                          <span className="ob-fname">
                            <Icon name={c.type === 'dir' ? 'folder' : c.type === 'symlink' ? 'link' : 'file'} />
                            {c.type === 'dir' ? <button className="ob-linkbtn" onClick={() => go(c.path)}>{name}</button> : <span className="ou-trunc">{name}</span>}
                            {c.type === 'symlink' && ch.target && <span className="ob-muted ou-trunc">→ {ch.target}</span>}
                            {c.changed && <span className="ou-badge ou-warn" title={t('changedInSnapshot')}>!</span>}
                          </span>
                        </td>
                        <td>{t(`type.${c.type}`)}</td>
                        <td className="ou-num" title={c.type === 'dir' && !found ? `${formatCount(ch.files, locale)} ${t('colFiles')}` : undefined}>{c.type === 'symlink' ? '' : formatBytes(c.size, locale)}</td>
                        <td>{c.mtime_ns ? formatNs(c.mtime_ns, locale) : ''}</td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            </div>
          </div>
        </div>
      </main>
      <Inspector layout={layout} title={t('nav.restore')}>
        <div className="ob-insp ob-restore-panel">
          <div className="ob-field">
            <span className="ou-label">{t('selected')}</span>
            {!selection.length ? <p className="ob-muted ob-tight">{t('selectionEmpty')}</p> : (
              <>
                <p className="ob-tight ob-selsum">{t('selectionSummary', { n: selection.length, f: formatCount(totals.files, locale), b: formatBytes(totals.bytes, locale) })}</p>
                <ul className="ob-sellist">{selection.slice(0, 50).map((s) => <li key={s} className="ou-mono" title={s}><span className="ou-trunc">{s}</span><button className="ou-icon-btn" aria-label={`${t('remove')}: ${s}`} onClick={() => setSelection((x) => x.filter((y) => y !== s))}><Icon name="x" /></button></li>)}</ul>
                <button className="ou-btn" onClick={() => setSelection([])}>{t('clearSelection')}</button>
              </>
            )}
          </div>
          <PathField label={t('target')} value={target} placeholder={t('targetPlaceholder')} onChange={setTarget} />
          <div className="ob-field">
            <label className="ou-label" htmlFor="rs-conflict">{t('conflictPolicy')}</label>
            <select id="rs-conflict" className="ou-select" value={conflict} onChange={(e) => setConflict(e.target.value as Conflict)}>
              {(['skip', 'rename', 'ask'] as const).map((c) => <option key={c} value={c}>{t(`conflict.${c}`)}</option>)}
            </select>
          </div>
          <div className="ob-formbar">
            <button className="ou-btn" disabled={!snap || !target.trim() || checking || busy} onClick={() => void check()}>{checking ? <span className="ou-spinner" /> : <Icon name="search" />}{t('checkRestore')}</button>
            <button className="ou-btn ou-primary ob-restore-go" disabled={!snap || !target.trim() || busy || (plan !== null && !plan.enough_space)} onClick={() => void restore()}><Icon name="undo" />{t('restore')}</button>
          </div>
          {plan && (
            <section className="ob-plan" aria-label={t('planTitle')}>
              <h4 className="ob-h4">{t('planTitle')}</h4>
              <p className="ob-tight">{t('planSummary', { f: formatCount(plan.files, locale), d: formatCount(plan.dirs, locale), l: formatCount(plan.symlinks, locale), b: formatBytes(plan.bytes, locale) })}</p>
              <p className={`ob-tight ${plan.enough_space ? '' : 'ob-bad'}`}>{t('planSpace', { n: formatBytes(plan.needed, locale), f: formatBytes(plan.free, locale) })}{plan.enough_space ? '' : ` · ${t('planNoSpace')}`}</p>
              {plan.leftovers.length > 0 && <p className="ob-tight ob-warn">{t('planLeftovers', { n: plan.leftovers.length })}</p>}
              {plan.blocked.length > 0 && <p className="ob-tight ob-warn" title={plan.blocked.map((b) => `${b.path}: ${b.reason}`).join('\n')}>{t('planBlocked', { n: plan.blocked.length })}</p>}
              {!plan.conflicts_total ? <p className="ob-tight ob-good">{t('planOk')}</p> : (
                <>
                  <p className="ob-tight ob-warn">{t('planConflicts', { n: formatCount(plan.conflicts_total, locale) })}</p>
                  <table className="ou-table ou-dense ob-conflicts">
                    <colgroup><col /><col className="ob-c-cmp" /><col className="ob-c-cmp" />{conflict === 'ask' && <col className="ob-c-dec" />}</colgroup>
                    <thead><tr><th>{t('colName')}</th><th>{t('colExisting')}</th><th>{t('colInSnapshot')}</th>{conflict === 'ask' && <th>{t('colDecision')}</th>}</tr></thead>
                    <tbody>{plan.conflicts.slice(0, 300).map((c) => (
                      <tr key={c.path}>
                        <td title={c.dest}>{c.path.split('/').pop()}</td>
                        <td title={formatNs(c.existing_mtime_ns, locale)}>{formatBytes(c.existing_size, locale)}</td>
                        <td title={formatNs(c.mtime_ns, locale)}>{formatBytes(c.size, locale)}</td>
                        {conflict === 'ask' && <td><select className="ou-select" aria-label={`${t('colDecision')}: ${c.path}`} value={decisions[c.path] ?? 'skip'} onChange={(e) => setDecisions({ ...decisions, [c.path]: e.target.value as Decision })}>
                          {(['skip', 'rename', 'overwrite'] as const).map((d) => <option key={d} value={d}>{t(`decision.${d}`)}</option>)}
                        </select></td>}
                      </tr>
                    ))}</tbody>
                  </table>
                </>
              )}
            </section>
          )}
          <p className="ob-muted">{t('restoreNote')}</p>
        </div>
      </Inspector>
      {menuNode}
    </>
  );
}

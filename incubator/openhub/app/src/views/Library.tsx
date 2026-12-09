import { useEffect, useRef, useState } from 'react';
import type { AppView, Overview } from '../api';
import { useT, type Key } from '../i18n';
import { appState, formatDate, formatSize, formatVersions, publisherText, signatureText, stateVersions } from '../model';
import { Icon } from '../ui';

export interface Actions {
  install: (a: AppView, version?: string) => void;
  uninstall: (a: AppView) => void;
  rollback: (a: AppView) => void;
  launch: (a: AppView) => void;
}

export function AppTable({ apps, selected, onSelect, busy, actions, emptyKind }: {
  apps: AppView[];
  selected: string | null;
  onSelect: (id: string) => void;
  busy: string | null;
  actions: Actions;
  emptyKind: 'catalog' | 'match';
}) {
  const t = useT();
  const body = useRef<HTMLTableSectionElement>(null);
  useEffect(() => {
    body.current?.querySelector<HTMLElement>('tr[aria-selected="true"]')?.scrollIntoView({ block: 'nearest' });
  }, [selected]);
  if (!apps.length)
    return (
      <div className="ou-empty">
        <Icon name="box" />
        <b>{t(emptyKind === 'catalog' ? 'emptyCatalog' : 'noMatch')}</b>
        <span>{t(emptyKind === 'catalog' ? 'emptyCatalogHint' : 'noMatchHint')}</span>
      </div>
    );
  const onKey = (e: React.KeyboardEvent) => {
    const i = apps.findIndex((a) => a.id === selected);
    if (e.key === 'ArrowDown') onSelect(apps[Math.min(apps.length - 1, i + 1)].id);
    else if (e.key === 'ArrowUp') onSelect(apps[Math.max(0, i - 1)].id);
    else if (e.key === 'Home') onSelect(apps[0].id);
    else if (e.key === 'End') onSelect(apps[apps.length - 1].id);
    else if (e.key === 'Enter' && i >= 0) {
      const a = apps[i];
      if (a.update || (!a.installed && a.latest)) actions.install(a);
      else if (a.can_launch) actions.launch(a);
    } else return;
    e.preventDefault();
  };
  return (
    <table className="ou-table hub-table" aria-label={t('all')}>
      <thead>
        <tr>
          <th>{t('name')}</th>
          <th>{t('category')}</th>
          <th>{t('installed')}</th>
          <th>{t('available')}</th>
          <th className="ou-num">{t('size')}</th>
          <th>{t('status')}</th>
          <th><span className="ou-sr-only">Action</span></th>
        </tr>
      </thead>
      <tbody ref={body} tabIndex={0} onKeyDown={onKey}>
        {apps.map((a) => {
          const st = appState(a);
          const working = busy === a.id;
          return (
            <tr key={a.id} aria-selected={a.id === selected} onClick={() => onSelect(a.id)} onDoubleClick={() => a.can_launch && actions.launch(a)}>
              <td title={a.summary}><div className="hub-namecell">
                <span className="hub-name"><i className="hub-cat" style={{ background: `var(--ou-cat-${a.category}, var(--ou-text-3))` }} />{a.name}</span>
                <span className="hub-summary">{a.summary}</span>
              </div></td>
              <td>{t(`cat.${a.category}` as Key) ?? a.category}</td>
              <td>{a.installed?.version ?? '–'}</td>
              <td>{a.latest?.version ?? '–'}{a.latest?.channel === 'experimental' && <span className="ou-badge ou-warn" style={{ marginLeft: 6 }}>{t('experimental')}</span>}</td>
              <td className="ou-num">{formatSize(a.latest?.size, t.locale)}</td>
              <td>
                {st === 'update' && <span className="ou-badge ou-info">{t('state.update', { v: a.latest!.version })}</span>}
                {st === 'installed' && <span className="ou-badge ou-ok">{t('state.installed')}</span>}
                {st === 'available' && <span className="ou-muted">{t('state.available')}</span>}
                {st === 'unavailable' && <span className="ou-muted">{t('state.unavailable')}</span>}
                {st === 'otherChannel' && <span className="ou-muted" title={t('channelHint')}>{t('state.otherChannel')}</span>}
              </td>
              <td className="hub-act" onClick={(e) => e.stopPropagation()}>
                {working ? <span className="ou-spinner" aria-label="busy" /> :
                  st === 'update' ? <button className="ou-btn ou-primary hub-row-btn" disabled={!!busy} onClick={() => actions.install(a)}>{t('update')}</button> :
                  st === 'available' ? <button className="ou-btn hub-row-btn" disabled={!!busy} onClick={() => actions.install(a)}>{t('install')}</button> :
                  st === 'installed' && a.can_launch ? <button className="ou-btn hub-row-btn" onClick={() => actions.launch(a)}>{t('launch')}</button> : null}
              </td>
            </tr>
          );
        })}
      </tbody>
    </table>
  );
}

export function Details({ app, overview, busy, progress, actions, onCancel }: {
  app: AppView | null;
  overview: Overview;
  busy: string | null;
  progress: { done: number; total: number } | null;
  actions: Actions;
  onCancel: () => void;
}) {
  const t = useT();
  const [tab, setTab] = useState<'overview' | 'versions' | 'integrity'>('overview');
  if (!app)
    return (
      <div className="ou-empty">
        <b>{t('noSelection')}</b>
        <span>{t('noSelectionHint')}</span>
      </div>
    );
  const st = appState(app);
  const working = busy === app.id;
  const tabs: [typeof tab, Key][] = [['overview', 'overview'], ['versions', 'versions'], ['integrity', 'integrity']];
  const onTabKey = (e: React.KeyboardEvent) => {
    const i = tabs.findIndex(([k]) => k === tab);
    const n = e.key === 'ArrowRight' ? (i + 1) % tabs.length : e.key === 'ArrowLeft' ? (i + tabs.length - 1) % tabs.length : -1;
    if (n >= 0) { setTab(tabs[n][0]); (e.currentTarget.children[n] as HTMLElement).focus(); }
  };
  return (
    <div className="hub-details">
      <div className="hub-dhead">
        <div className="hub-dtitle">
          <h2>{app.name}</h2>
          <span className="ou-badge" style={{ color: `var(--ou-cat-${app.category})` }}>{t(`cat.${app.category}` as Key)}</span>
        </div>
        <p>{app.summary}</p>
        <div className="hub-actions">
          {st === 'update' && <button className="ou-btn ou-primary" disabled={!!busy} onClick={() => actions.install(app)}><Icon name="up" />{t('update')} {app.latest!.version}</button>}
          {st === 'available' && <button className="ou-btn ou-primary" disabled={!!busy} onClick={() => actions.install(app)}><Icon name="download" />{t('install')}</button>}
          {app.can_launch && <button className="ou-btn" onClick={() => actions.launch(app)}><Icon name="play" />{t('launch')}</button>}
          {app.can_rollback && <button className="ou-btn" disabled={!!busy} onClick={() => actions.rollback(app)}><Icon name="undo" />{t('rollback')}</button>}
          {app.installed && <button className="ou-btn ou-danger" disabled={!!busy} onClick={() => actions.uninstall(app)}><Icon name="trash" />{t('uninstall')}</button>}
        </div>
        {working && (
          <div className="hub-progress">
            <div className="ou-progress" role="progressbar" aria-valuemin={0} aria-valuemax={100} aria-valuenow={progress ? Math.round((progress.done / Math.max(1, progress.total)) * 100) : undefined}>
              <span style={{ width: progress ? `${(progress.done / Math.max(1, progress.total)) * 100}%` : '100%' }} />
            </div>
            <div className="hub-progress-row">
              <small>{progress ? `${formatSize(progress.done, t.locale)} / ${formatSize(progress.total, t.locale)}` : t('verifying', { name: app.name })}</small>
              <button className="ou-btn ou-ghost hub-row-btn" onClick={onCancel}>{t('stop')}</button>
            </div>
          </div>
        )}
      </div>
      <div className="ou-tabs" role="tablist" onKeyDown={onTabKey}>
        {tabs.map(([k, label]) => (
          <button key={k} role="tab" aria-selected={tab === k} tabIndex={tab === k ? 0 : -1} onClick={() => setTab(k)}>{t(label)}</button>
        ))}
      </div>
      <div className="hub-dbody" role="tabpanel">
        {tab === 'overview' && (
          <>
            <div className="ou-props">
              <span className="ou-key">{t('installed')}</span><div className="ou-val">{app.installed ? `${app.installed.version} · ${formatDate(app.installed.installed_at, t.locale)}` : '–'}</div>
              <span className="ou-key">{t('available')}</span><div className="ou-val">{app.latest ? `${app.latest.version} · ${formatDate(app.latest.published, t.locale)}` : '–'}</div>
              <span className="ou-key">{t('channel')}</span><div className="ou-val">{app.latest ? t(app.latest.channel) : '–'}</div>
              <span className="ou-key">{t('licence')}</span><div className="ou-val">{app.license || '–'}</div>
              <span className="ou-key">{t('homepage')}</span><div className="ou-val ou-mono" title={app.homepage}><span className="ou-trunc">{app.homepage || '–'}</span></div>
              <span className="ou-key">{t('kept')}</span><div className="ou-val">{app.installed?.previous.length ? app.installed.previous.join(', ') : t('none')}</div>
            </div>
            {app.latest?.notes && (
              <section className="hub-notes">
                <h3>{t('releaseNotes')} {app.latest.version}</h3>
                <p>{app.latest.notes}</p>
              </section>
            )}
          </>
        )}
        {tab === 'versions' && (
          <table className="ou-table ou-dense">
            <thead><tr><th>{t('version')}</th><th>{t('channel')}</th><th>{t('published')}</th><th className="ou-num">{t('size')}</th><th /></tr></thead>
            <tbody>
              {app.releases.map((r) => {
                const isCur = app.installed?.version === r.version;
                return (
                  <tr key={r.version} title={r.notes}>
                    <td>{r.version}{isCur && <span className="ou-badge ou-ok" style={{ marginLeft: 6 }}>{t('installed')}</span>}</td>
                    <td>{t(r.channel)}</td>
                    <td>{formatDate(r.published, t.locale)}</td>
                    <td className="ou-num">{formatSize(r.size, t.locale)}</td>
                    <td style={{ textAlign: 'right' }}>
                      {r.available && !isCur && <button className="ou-btn ou-ghost hub-row-btn" disabled={!!busy} onClick={() => actions.install(app, r.version)}>{t('installVersion')}</button>}
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        )}
        {tab === 'integrity' && <Integrity app={app} overview={overview} />}
      </div>
    </div>
  );
}

export function Integrity({ app, overview }: { app: AppView; overview: Overview }) {
  const t = useT();
  const inst = app.installed;
  const rec = inst ? inst.artifacts?.[inst.version] : undefined;
  const avail = app.latest;
  const listed = !!inst && app.releases.some((r) => r.version === inst.version);
  const mono = (v: string | null | undefined) => <span className="ou-mono hub-hash">{v || '–'}</span>;
  const rows: [string, React.ReactNode, React.ReactNode][] = [
    [t('version'), inst?.version ?? '–', avail?.version ?? '–'],
    [t('artifact'), rec ? rec.kind.toUpperCase() : '–', avail?.kind?.toUpperCase() ?? '–'],
    [t('platform'), rec?.platform ?? '–', avail ? overview.platform : '–'],
    [t('size'), rec ? formatSize(rec.size, t.locale) : '–', formatSize(avail?.size, t.locale)],
    [t('checksum'), mono(rec?.sha256), mono(avail?.sha256)],
    [t('pkgCheck'),
      !inst ? t('notInstalled') : rec ? `${t('verifiedOk')}${listed ? '' : ` · ${t('notInCatalog2')}`}` : t('noRecord'),
      avail ? t('checkedOnDownload') : t('noBuild')],
    [t('metaCheck'),
      rec ? (rec.metadata ? t('meta.tuf', { v: formatVersions(rec.metadata) }) : t('meta.signed', { n: rec.sequence })) : '–',
      overview.error ? t('catalogError') : overview.format === 'tuf' && overview.tuf ? t('meta.tuf', { v: formatVersions(stateVersions(overview.tuf)) }) : overview.sequence !== null ? t('meta.signed', { n: overview.sequence }) : '–'],
    [t('signedBy'), mono(rec?.key_ids.join(', ')), mono(overview.signed_by.join(', '))],
    [t('exeSig'), rec ? (rec.authenticode ? signatureText(t, rec.authenticode) : rec.publisher ? t('exe.none') : t('notRecorded')) : '–', avail ? t('checkedOnDownload') : '–'],
    [t('publisherRow'),
      rec ? (rec.publisher ? publisherText(t, rec.publisher) : t('notRecorded')) : '–',
      avail ? (avail.publisher ? t('pub.expected', { name: avail.publisher }) : t('pub.unconfigured')) : '–'],
    [t('verifiedAt'), rec ? formatDate(rec.verified_at, t.locale, true) : '–', avail ? `${t('published')} ${formatDate(avail.published, t.locale)}` : '–'],
  ];
  return (
    <>
      <table className="ou-table ou-dense hub-integrity" aria-label={t('integrity')}>
        <thead><tr><th /><th>{t('installed')}</th><th>{t('available')}</th></tr></thead>
        <tbody>
          {rows.map(([k, a, b]) => {
            const differs = [t('version'), t('artifact'), t('platform'), t('size'), t('checksum'), t('metaCheck')].includes(k) && inst && avail && typeof a === 'string' && typeof b === 'string' && a !== b && a !== '–' && b !== '–';
            return <tr key={k} className={differs ? 'hub-diff' : undefined}><th scope="row">{k}</th><td>{a}</td><td>{b}</td></tr>;
          })}
        </tbody>
      </table>
      <p className="ou-muted hub-integrity-note">{t('validUntil', { d: formatDate(overview.expires, t.locale) })}{overview.format === 'tuf' && overview.tuf ? ` · ${t('keysOf', { k: overview.tuf.targets.threshold, n: overview.tuf.targets.keys.length })} ${t('role.targets')}` : ` · ${t('threshold')}: ${overview.threshold}`}</p>
      <div className="ou-inline-msg" style={{ margin: 12 }}><Icon name="shield" /><div>{t('verifyNote')}</div></div>
    </>
  );
}

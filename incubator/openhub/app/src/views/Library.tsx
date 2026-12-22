import { useEffect, useRef, useState } from 'react';
import type { AppView, External as ExternalInfo, FileCheck, Overview, Progress } from '../api';
import { categoryLabel, useT, type Key } from '../i18n';
import { appState, filesText, filesTone, formatDate, formatSize, formatVersions, publisherText, releaseInfo, signatureText, stagePercent, stateVersions, trustItems, updateLabel } from '../model';
import { Icon, StageSteps } from '../ui';

export interface Actions {
  install: (a: AppView, version?: string) => void;
  uninstall: (a: AppView) => void;
  rollback: (a: AppView) => void;
  launch: (a: AppView) => void;
  queue: (a: AppView, version?: string) => void;
  verifyFiles: (a: AppView) => void;
  openFolder: () => void;
}

const filesBad = (f: FileCheck | null) => !!f && (f.state === 'changed' || f.state === 'tampered' || f.state === 'missing');

export function AppTable({ apps, selected, onSelect, busy, actions, emptyKind, blocked }: {
  apps: AppView[];
  selected: string | null;
  onSelect: (id: string) => void;
  busy: string | null;
  actions: Actions;
  emptyKind: 'catalog' | 'match';
  blocked: string | null;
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
      if (!blocked && (a.update || (!a.installed && a.latest))) actions.install(a);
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
              <td>{categoryLabel(t.lang, a.category)}</td>
              <td>{a.installed?.version ?? '–'}</td>
              <td>{a.latest?.version ?? '–'}{a.latest?.channel === 'experimental' && <span className="ou-badge ou-warn" style={{ marginLeft: 6 }}>{t('experimental')}</span>}</td>
              <td className="ou-num">{formatSize(a.latest?.size, t.locale)}</td>
              <td>
                {filesBad(a.files) ? <span className="ou-badge ou-error hub-files-badge" title={a.files!.detail}>{t('files.badge')}</span> : <>
                {st === 'update' && <span className="ou-badge ou-info hub-update-badge" title={t('updateAvail', { from: a.installed!.version, to: a.latest!.version })}>{t('state.update', { v: a.latest!.version })}</span>}
                {st === 'installed' && <span className="ou-badge ou-ok">{t('state.installed')}</span>}</>}
                {st === 'available' && <span className="ou-muted">{t('state.available')}</span>}
                {st === 'unavailable' && <span className="ou-muted">{t('state.unavailable')}</span>}
                {st === 'otherChannel' && <span className="ou-muted" title={t('channelHint')}>{t('state.otherChannel')}</span>}
                {!a.in_catalog && a.installed && !blocked && <span className="ou-muted" title={t('notInCatalog2')}> · {t('notInCatalog2')}</span>}
              </td>
              <td className="hub-act" onClick={(e) => e.stopPropagation()}>
                {working ? <span className="ou-spinner" aria-label="busy" /> :
                  st === 'update' ? <button className="ou-btn ou-primary hub-row-btn" disabled={!!busy || !!blocked} title={blocked ?? undefined} onClick={() => actions.install(a)}>{t('update')}</button> :
                  st === 'available' ? <button className="ou-btn hub-row-btn" disabled={!!busy || !!blocked} title={blocked ?? undefined} onClick={() => actions.install(a)}>{t('install')}</button> :
                  st === 'installed' && a.can_launch ? <button className="ou-btn hub-row-btn" onClick={() => actions.launch(a)}>{t('launch')}</button> : null}
              </td>
            </tr>
          );
        })}
      </tbody>
    </table>
  );
}

export function Details({ app, overview, busy, progress, actions, onCancel, blocked, check }: {
  app: AppView | null;
  overview: Overview;
  busy: string | null;
  progress: Progress | null;
  actions: Actions;
  onCancel: () => void;
  blocked: string | null;
  check: FileCheck | null;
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
  const pct = progress ? stagePercent(progress.stage, progress.done, progress.total) : null;
  const upd = updateLabel(app);
  const installerKind = !!app.installed && ['msi', 'nsis'].includes(app.installed.artifacts?.[app.installed.version]?.kind ?? '')
    || (!app.installed && (app.latest?.kind === 'msi' || app.latest?.kind === 'nsis'));
  const ext = overview.external.apps.find((x) => x.id === app.id);
  const trust = trustItems(t, app, overview, t.locale);
  const files = check ?? app.files;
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
          {app.category && <span className="ou-badge" style={{ color: `var(--ou-cat-${app.category})` }}>{categoryLabel(t.lang, app.category)}</span>}
        </div>
        <p>{app.summary}</p>
        <div className="hub-actions">
          {st === 'update' && <button className="ou-btn ou-primary" disabled={!!busy || !!blocked} title={blocked ?? undefined} onClick={() => actions.install(app)}><Icon name="up" />{t('update')} {app.latest!.version}</button>}
          {st === 'available' && <button className="ou-btn ou-primary" disabled={!!busy || !!blocked} title={blocked ?? undefined} onClick={() => actions.install(app)}><Icon name="download" />{t('install')}</button>}
          {(st === 'update' || st === 'available') && <button className="ou-btn hub-queue-btn" disabled={!!blocked} title={blocked ?? undefined} onClick={() => actions.queue(app)}><Icon name="plus" />{t('q.add')}</button>}
          {installerKind && <button className="ou-btn" onClick={actions.openFolder} title={t('installerOnly')}><Icon name="folder" />{t('openFolder')}</button>}
          {app.can_launch && <button className="ou-btn" onClick={() => actions.launch(app)}><Icon name="play" />{t('launch')}</button>}
          {app.can_rollback && <button className="ou-btn" disabled={!!busy} onClick={() => actions.rollback(app)}><Icon name="undo" />{t('rollback')}</button>}
          {app.installed && <button className="ou-btn ou-danger" disabled={!!busy} onClick={() => actions.uninstall(app)}><Icon name="trash" />{t('uninstall')}</button>}
        </div>
        {blocked && (st === 'update' || st === 'available') && <div className="ou-inline-msg ou-warn hub-blocked"><Icon name="alert" /><div>{t('installBlocked', { reason: blocked })}</div></div>}
        {working && (
          <div className="hub-progress">
            <StageSteps stage={progress?.stage ?? 'download'} />
            <div className="ou-progress" role="progressbar" aria-valuemin={0} aria-valuemax={100} aria-valuenow={pct ?? undefined}>
              <span style={{ width: pct !== null ? `${pct}%` : '100%' }} />
            </div>
            <div className="hub-progress-row">
              <small>{progress && progress.total > 0 ? `${formatSize(progress.done, t.locale)} / ${formatSize(progress.total, t.locale)}` : t('verifying', { name: app.name })}</small>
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
            {upd && <div className="ou-inline-msg ou-info hub-update-line"><Icon name="up" /><div>{t('updateAvail', { from: app.installed!.version, to: app.latest!.version })}</div></div>}
            {ext && <div className="ou-inline-msg hub-ext-line"><Icon name="box" /><div>{t('ext.found', { name: ext.display_name, v: ext.version ?? '–' })}</div></div>}
            {app.latest && <ReleaseBlock app={app} overview={overview} />}
            <section className="hub-trust" aria-label={t('trust.title')}>
              <h3>{t('trust.title')}</h3>
              {trust.map((x) => (
                <div key={x.kind} className={`hub-trust-item hub-trust-${x.kind}`}>
                  <div className="hub-trust-head"><span className={`ou-dot ou-${x.tone}`} /><b>{t(x.kind === 'package' ? 'trust.pkg' : x.kind === 'catalogue' ? 'trust.cat' : 'trust.exe')}</b></div>
                  <p className="hub-trust-status">{x.status}</p>
                  <p className="ou-muted"><span className="hub-trust-label">{t('trust.proves')}:</span> {t(x.proves)}</p>
                  <p className="ou-muted"><span className="hub-trust-label">{t('trust.notProves')}:</span> {t(x.notProves)}</p>
                </div>
              ))}
            </section>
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
        {tab === 'integrity' && <Integrity app={app} overview={overview} files={files} onVerify={() => actions.verifyFiles(app)} busy={!!busy} blocked={!!blocked} />}
      </div>
    </div>
  );
}

function ReleaseBlock({ app, overview }: { app: AppView; overview: Overview }) {
  const t = useT();
  const r = releaseInfo(app.latest!, overview);
  return (
    <section className="hub-release" aria-label={t('releaseInfo')}>
      <h3>{t('releaseInfo')}</h3>
      <div className="ou-props">
        <span className="ou-key">{t('version')}</span><div className="ou-val">{r.version} · {t(r.channel as Key)}</div>
        <span className="ou-key">{t('published')}</span><div className="ou-val">{formatDate(r.published, t.locale)}</div>
        <span className="ou-key">{t('size')}</span><div className="ou-val">{formatSize(r.size, t.locale)}{r.kind ? ` · ${r.kind.toUpperCase()}` : ''}</div>
        <span className="ou-key">{t('sha256')}</span><div className="ou-val ou-mono hub-hash">{r.sha256 ?? '–'}</div>
        <span className="ou-key">{t('signedBy')}</span><div className="ou-val ou-mono hub-hash">{r.signers.join(', ') || '–'}</div>
      </div>
      <h4>{t('releaseNotes')}</h4>
      <p className="hub-notes-text">{r.notes || t('noNotes')}</p>
    </section>
  );
}

export function Integrity({ app, overview, files, onVerify, busy, blocked }: { app: AppView; overview: Overview; files: FileCheck | null; onVerify: () => void; busy: boolean; blocked: boolean }) {
  const t = useT();
  const inst = app.installed;
  const rec = inst ? inst.artifacts?.[inst.version] : undefined;
  const avail = app.latest;
  const listed = blocked || (!!inst && app.releases.some((r) => r.version === inst.version));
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
    [t('files'), inst ? <span className={`hub-files hub-files-${files?.state ?? 'none'}`} title={files?.detail}><span className={`ou-dot ou-${filesTone(files)}`} /> {filesText(t, files, t.locale)}</span> : '–', '–'],
  ];
  const lists: [Key, string[]][] = files ? [['files.listMissing', files.missing], ['files.listModified', files.modified], ['files.listAdded', files.added]] : [];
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
      {inst && (
        <div className="hub-files-check">
          <button className="ou-btn" disabled={busy} onClick={onVerify}><Icon name="shield" />{t('files.check')}</button>
          {lists.filter(([, l]) => l.length).map(([k, l]) => (
            <div key={k} className="hub-files-list"><b>{t(k)}</b> <span className="ou-mono">{l.join(', ')}</span></div>
          ))}
        </div>
      )}
      <p className="ou-muted hub-integrity-note">{t('validUntil', { d: formatDate(overview.expires, t.locale) })}{overview.format === 'tuf' && overview.tuf ? ` · ${t('keysOf', { k: overview.tuf.targets.threshold, n: overview.tuf.targets.keys.length })} ${t('role.targets')}` : ` · ${t('threshold')}: ${overview.threshold}`}</p>
      <div className="ou-inline-msg" style={{ margin: 12 }}><Icon name="shield" /><div>{t('verifyNote')}</div></div>
    </>
  );
}

export function External({ external }: { external: ExternalInfo }) {
  const t = useT();
  return (
    <section className="hub-external" aria-label={t('ext.title')}>
      <h3>{t('ext.title')}</h3>
      {!external.supported ? <p className="ou-muted hub-ext-off">{t('ext.unsupported', { reason: external.reason ?? '–' })}</p> : (
        <>
          <p className="ou-muted">{t('ext.hint')}</p>
          {!external.apps.length ? <p className="ou-muted">{t('ext.none')}</p> : (
            <table className="ou-table ou-dense hub-ext-table">
              <thead><tr><th>{t('name')}</th><th>{t('version')}</th><th>{t('ext.publisher')}</th><th>{t('ext.scope')}</th><th>{t('ext.location')}</th><th>{t('status')}</th></tr></thead>
              <tbody>
                {external.apps.map((x) => (
                  <tr key={`${x.scope}-${x.display_name}`}>
                    <td>{x.display_name}</td>
                    <td>{x.version ?? '–'}</td>
                    <td>{x.publisher ?? '–'}</td>
                    <td>{x.scope}</td>
                    <td className="ou-mono" title={x.location ?? undefined}><span className="ou-trunc">{x.location ?? '–'}</span></td>
                    <td><span className="ou-badge ou-warn">{t('ext.badge')}</span></td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </>
      )}
    </section>
  );
}

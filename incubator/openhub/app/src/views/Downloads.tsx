import type { ErrorInfo, Queue, QueueItem } from '../api';
import { useT } from '../i18n';
import { canCancel, canRetry, formatDate, formatSize, queueCounts, stagePercent } from '../model';
import { Icon, StageSteps } from '../ui';

export interface QueueActions {
  start: () => void;
  pause: () => void;
  cancel: (i: QueueItem) => void;
  retry: (i: QueueItem) => void;
  clear: () => void;
  details: (info: ErrorInfo, action: string) => void;
  openFolder: () => void;
}

export function Downloads({ queue, notices, actions }: {
  queue: Queue | null;
  notices: string[];
  actions: QueueActions;
}) {
  const t = useT();
  const c = queueCounts(queue);
  const items = queue ? [...queue.items].sort((a, b) => b.item - a.item) : [];
  return (
    <div className="hub-queue">
      <div className="hub-queue-bar">
        {queue?.paused
          ? <button className="ou-btn ou-primary hub-q-start" onClick={actions.start} disabled={c.waiting === 0}><Icon name="play" />{t('q.start')}</button>
          : <button className="ou-btn hub-q-pause" onClick={actions.pause} title={t('q.pauseHint')}><Icon name="stop" />{t('q.pause')}</button>}
        <button className="ou-btn" onClick={actions.clear} disabled={c.finished === 0}><Icon name="trash" />{t('q.clear')}</button>
        <span className="ou-grow" />
        <span className="ou-muted hub-queue-summary">{t('q.summary', { r: c.running, w: c.waiting })}</span>
      </div>
      {notices.map((n) => <div key={n} className="ou-inline-msg ou-warn hub-banner hub-queue-notice"><Icon name="alert" /><div>{n}</div></div>)}
      {queue?.paused && <div className="ou-inline-msg hub-banner hub-queue-paused"><Icon name="clock" /><div>{t('q.paused')}</div></div>}
      {!items.length ? (
        <div className="ou-empty"><Icon name="download" /><b>{t('q.empty')}</b><span>{t('q.emptyHint')}</span></div>
      ) : (
        <table className="ou-table hub-queue-table" aria-label={t('downloads')}>
          <thead>
            <tr><th>{t('name')}</th><th>{t('version')}</th><th className="ou-num">{t('size')}</th><th>{t('status')}</th><th style={{ width: '34%' }}>{t('q.progress')}</th><th>{t('q.addedCol')}</th><th><span className="ou-sr-only">Action</span></th></tr>
          </thead>
          <tbody>
            {items.map((i) => {
              const pct = stagePercent(i.stage, i.done, i.total);
              return (
                <tr key={i.item} data-state={i.state}>
                  <td><span className="hub-name">{i.name}</span></td>
                  <td>{i.version}</td>
                  <td className="ou-num">{formatSize(i.size, t.locale)}</td>
                  <td>
                    <span className={`ou-badge hub-q-${i.state} ${i.state === 'done' ? 'ou-ok' : i.state === 'failed' || i.state === 'interrupted' ? 'ou-error' : i.state === 'running' ? 'ou-info' : ''}`}>{t(`q.state.${i.state}`)}</span>
                    {i.cancel && i.state === 'running' && <span className="ou-muted"> {t('q.cancelling')}</span>}
                  </td>
                  <td className="hub-q-progress">
                    {i.state === 'running' && (
                      <>
                        <StageSteps stage={i.stage} />
                        <div className="ou-progress" role="progressbar" aria-valuemin={0} aria-valuemax={100} aria-valuenow={pct ?? undefined}><span style={{ width: `${pct ?? 0}%` }} /></div>
                      </>
                    )}
                    {i.error && (
                      <div className="hub-q-error">
                        <span className="hub-q-msg" title={i.error.message}><span className="ou-mono">{i.error.code}</span> {i.error.message}</span>
                        <button className="ou-btn ou-ghost hub-row-btn" onClick={() => actions.details(i.error!, `${i.name} ${i.version}`)}>{t('errDetails')}</button>
                      </div>
                    )}
                    {i.state === 'done' && i.result && <span className="ou-muted hub-q-result" title={i.result}>{i.kind === 'zip' ? i.result : t('installerOnly')}</span>}
                  </td>
                  <td>{formatDate(i.added, t.locale, true)}</td>
                  <td className="hub-act">
                    {canCancel(i) && <button className="ou-btn ou-ghost hub-row-btn" onClick={() => actions.cancel(i)}>{t('q.cancel')}</button>}
                    {i.state === 'done' && i.kind !== 'zip' && <button className="ou-btn ou-ghost hub-row-btn" onClick={actions.openFolder}>{t('openFolder')}</button>}
                    {canRetry(i) && <button className="ou-btn ou-ghost hub-row-btn" onClick={() => actions.retry(i)}>{t('q.retry')}</button>}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      )}
    </div>
  );
}

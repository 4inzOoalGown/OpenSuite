import { useEffect, useRef, useState } from 'react';
import type { ErrorInfo, Stage } from './api';
import { useT } from './i18n';
import { errorExplanation, errorReport, STAGES, stageIndex } from './model';
import { Icon } from '@openui/react';

export * from '@openui/react';

export interface HubToast {
  id: number;
  kind: 'ok' | 'warn' | 'error' | 'info';
  title: string;
  text?: string;
  error?: ErrorDetail;
  folder?: string;
}

export interface ErrorDetail {
  info: ErrorInfo;
  action: string;
  at: Date;
}

export function HubToasts({ items, dismiss, details, openFolder }: {
  items: HubToast[];
  dismiss: (id: number) => void;
  details: (d: ErrorDetail) => void;
  openFolder: (path: string) => void;
}) {
  const t = useT();
  return (
    <div className="ou-toasts" aria-live="polite">
      {items.map((x) => (
        <div key={x.id} className={`ou-toast ou-${x.kind} hub-toast`} role={x.kind === 'error' ? 'alert' : 'status'}>
          <span className={`ou-dot ou-${x.kind}`} style={{ marginTop: 5 }} />
          <div>
            <b>{x.title}</b>
            {x.text && <p>{x.text}</p>}
          </div>
          <button className="ou-icon-btn hub-toast-close" style={{ width: 20, height: 20 }} aria-label={t('close')} onClick={() => dismiss(x.id)}>×</button>
          {(x.error || x.folder) && (
            <div className="hub-toast-actions">
              {x.error && <button className="ou-btn ou-ghost hub-row-btn" onClick={() => details(x.error!)}>{t('errDetails')}</button>}
              {x.folder && <button className="ou-btn ou-ghost hub-row-btn" onClick={() => openFolder(x.folder!)}><Icon name="folder" />{t('openFolder')}</button>}
            </div>
          )}
        </div>
      ))}
    </div>
  );
}

export function ErrorDialog({ detail, version, onClose }: { detail: ErrorDetail | null; version: string; onClose: () => void }) {
  const t = useT();
  const ref = useRef<HTMLDialogElement>(null);
  const [copied, setCopied] = useState(false);
  useEffect(() => {
    const d = ref.current;
    if (!d) return;
    if (detail && !d.open) { setCopied(false); d.showModal(); }
    if (!detail && d.open) d.close();
  }, [detail]);
  const report = detail ? errorReport(t, detail.info, detail.action, detail.at, version) : '';
  const copy = async () => {
    try { await navigator.clipboard.writeText(report); setCopied(true); } catch {
      const pre = ref.current?.querySelector('pre');
      if (pre) { const r = document.createRange(); r.selectNodeContents(pre); getSelection()?.removeAllRanges(); getSelection()?.addRange(r); }
    }
  };
  return (
    <dialog className="ou-dialog hub-errdlg" ref={ref} onClose={onClose} aria-labelledby="err-title">
      {detail && (
        <>
          <header id="err-title">{t('errTitle')}</header>
          <div className="ou-dialog-body">
            <div className="ou-props">
              <span className="ou-key">{t('errAction')}</span><div className="ou-val">{detail.action}</div>
              <span className="ou-key">{t('errCode')}</span><div className="ou-val ou-mono hub-err-code">{detail.info.code || '–'}</div>
              <span className="ou-key">{t('errMeaning')}</span><div className="ou-val">{errorExplanation(t, detail.info)}</div>
              <span className="ou-key">{t('errMessage')}</span><div className="ou-val hub-err-msg">{detail.info.message}</div>
              <span className="ou-key">{t('errRetry')}</span><div className="ou-val">{t(detail.info.retryable ? 'yes' : 'no')}</div>
            </div>
            <pre className="ou-mono hub-err-report" aria-label={t('errDetails')}>{report}</pre>
            <small className="ou-muted">{t('errNoSecrets')}</small>
          </div>
          <footer>
            {copied && <span className="ou-muted" role="status">{t('copied')}</span>}
            <button className="ou-btn" onClick={() => void copy()}><Icon name="copy" />{t('copy')}</button>
            <button className="ou-btn ou-primary" onClick={onClose} autoFocus>{t('close')}</button>
          </footer>
        </>
      )}
    </dialog>
  );
}

export function StageSteps({ stage }: { stage: Stage | null | undefined }) {
  const t = useT();
  const cur = stageIndex(stage);
  return (
    <ol className="hub-stages" aria-label={cur >= 0 ? t('stageOf', { i: cur + 1, s: t(`stage.${STAGES[cur]}`) }) : undefined}>
      {STAGES.map((s, i) => (
        <li key={s} data-state={i < cur ? 'done' : i === cur ? 'current' : 'todo'} aria-current={i === cur ? 'step' : undefined}>{t(`stage.${s}`)}</li>
      ))}
    </ol>
  );
}

import { useCallback, useContext, useEffect, useMemo, useState } from 'react';
import registry from '@registry';
import { api, type LocalApps } from '../api';
import { categoryLabel, LangCtx, useT } from '../i18n';
import { Icon } from '../ui';

const categories: Record<string, string> = Object.fromEntries(
  (registry as { projects: { name: string; category: string }[] }).projects.map((p) => [p.name, p.category]),
);

export function Local({ q, onLaunch, onLoaded }: { q: string; onLaunch: (name: string) => Promise<void>; onLoaded?: (n: number) => void }) {
  const t = useT();
  const lang = useContext(LangCtx);
  const [data, setData] = useState<LocalApps | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [starting, setStarting] = useState<string | null>(null);
  const load = useCallback(async () => {
    try { const d = await api.localApps(); setData(d); setErr(null); onLoaded?.(d.apps.length); } catch (e) { setErr(String((e as Error).message ?? e)); }
  }, [onLoaded]);
  useEffect(() => { void load(); }, [load]);
  const shown = useMemo(() => (data?.apps ?? []).filter((a) => !q || a.name.toLowerCase().includes(q.toLowerCase())), [data, q]);

  const start = async (name: string) => {
    setStarting(name);
    try { await onLaunch(name); } finally { setStarting(null); }
  };

  return (
    <section className="hub-local" aria-label={t('local.title')}>
      <div className="hub-local-head">
        <p className="hub-lead">{t('local.lead')}</p>
        <button className="ou-btn" onClick={() => void load()}><Icon name="refresh" />{t('local.reload')}</button>
      </div>
      {data?.test_data && <div className="ou-inline-msg ou-warn hub-banner" data-testid="local-test-data"><Icon name="alert" /><div>{t('local.testData')}</div></div>}
      {err && <div className="ou-inline-msg ou-error hub-banner" role="alert"><Icon name="alert" /><div>{err}</div></div>}
      {!data && !err && <div className="ou-empty"><span className="ou-spinner" /></div>}
      {data && !data.supported && (
        <div className="ou-empty" data-testid="local-unsupported"><Icon name="box" /><b>{t('local.unsupported')}</b><span>{data.reason}</span></div>
      )}
      {data?.supported && !data.apps.length && (
        <div className="ou-empty" data-testid="local-empty"><Icon name="apps" /><b>{t('local.none')}</b><span>{t('local.noneHint')}</span></div>
      )}
      {data?.supported && data.apps.length > 0 && !shown.length && (
        <div className="ou-empty"><Icon name="search" /><b>{t('noMatch')}</b></div>
      )}
      {shown.length > 0 && (
        <ul className="hub-local-grid" data-testid="local-apps">
          {shown.map((a) => (
            <li key={a.name} className="hub-local-card" data-app={a.name}>
              <div className="hub-local-icon" aria-hidden="true">{a.name.replace(/^Open/, '').slice(0, 2)}</div>
              <div className="hub-local-body">
                <b>{a.name}</b>
                <span className="ou-muted">{[a.version, categories[a.name] ? categoryLabel(lang, categories[a.name]) : null].filter(Boolean).join(' · ')}</span>
                <span className="ou-mono ou-muted hub-local-path" title={a.exe}>{a.folder}</span>
              </div>
              <button className="ou-btn ou-primary" disabled={starting !== null} onClick={() => void start(a.name)} aria-label={t('local.startNamed', { name: a.name })}>
                {starting === a.name ? <span className="ou-spinner" /> : <Icon name="play" />}{t('launch')}
              </button>
            </li>
          ))}
        </ul>
      )}
      {data?.supported && <p className="ou-muted hub-local-note"><Icon name="shield" /> {t('local.notVerified')}</p>}
      {data && data.skipped.length > 0 && (
        <details className="hub-local-skipped" data-testid="local-skipped">
          <summary>{t('local.skipped', { n: data.skipped.length })}</summary>
          <ul>{data.skipped.map((s) => <li key={s.name}><b>{s.name}</b>: {s.reason}</li>)}</ul>
        </details>
      )}
    </section>
  );
}

import { useEffect, useState } from 'react';
import { api, type Channel, type HistoryEntry, type Overview } from '../api';
import { useT, type Key, type Lang } from '../i18n';
import { formatDate } from '../model';
import { Icon } from '../ui';

export function History({ names, stamp }: { names: Record<string, string>; stamp: number }) {
  const t = useT();
  const [rows, setRows] = useState<HistoryEntry[] | null>(null);
  const [err, setErr] = useState<string | null>(null);
  useEffect(() => { api.history().then((h) => setRows([...h].reverse()), (e) => setErr(String(e.message ?? e))); }, [stamp]);
  if (err) return <div className="ou-inline-msg ou-error" style={{ margin: 16 }}>{err}</div>;
  if (!rows) return null;
  if (!rows.length) return <div className="ou-empty"><b>{t('emptyHistory')}</b></div>;
  return (
    <table className="ou-table">
      <thead><tr><th>{t('h.at')}</th><th>{t('h.action')}</th><th>{t('h.app')}</th><th>{t('version')}</th><th>{t('h.result')}</th><th style={{ width: '40%' }} /></tr></thead>
      <tbody>
        {rows.map((r, i) => (
          <tr key={i}>
            <td>{formatDate(r.at, t.locale, true)}</td>
            <td>{t(`a.${r.action}` as Key) ?? r.action}</td>
            <td>{names[r.app] ?? r.app}</td>
            <td>{r.from && r.version ? `${r.from} → ${r.version}` : r.version ?? r.from ?? '–'}</td>
            <td>{r.ok ? <span className="ou-badge ou-ok">{t('ok')}</span> : <span className="ou-badge ou-error">{t('error')}</span>}</td>
            <td className="ou-muted" title={r.detail}>{r.detail}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

export function Settings({ overview, root, lang, setLang, theme, setTheme, setChannel }: {
  overview: Overview;
  root: string;
  lang: Lang;
  setLang: (l: Lang) => void;
  theme: string;
  setTheme: (t: string) => void;
  setChannel: (c: Channel) => void;
}) {
  const t = useT();
  return (
    <div className="ou-settings" style={{ padding: '4px 24px 24px' }}>
      <section>
        <h3>{t('settings')}</h3>
        <div className="ou-setting"><div>{t('language')}</div>
          <select className="ou-select" value={lang} onChange={(e) => setLang(e.target.value as Lang)} aria-label={t('language')}>
            <option value="de">Deutsch (Schweiz)</option><option value="en">English</option>
          </select></div>
        <div className="ou-setting"><div>{t('theme')}</div>
          <select className="ou-select" value={theme} onChange={(e) => setTheme(e.target.value)} aria-label={t('theme')}>
            <option value="system">{t('theme.system')}</option><option value="light">{t('theme.light')}</option><option value="dark">{t('theme.dark')}</option>
          </select></div>
      </section>
      <section>
        <h3>{t('updates')}</h3>
        <div className="ou-setting"><div>{t('channel')}<p>{t('channelHint')}</p></div>
          <select className="ou-select" value={overview.channel} onChange={(e) => setChannel(e.target.value as Channel)} aria-label={t('channel')}>
            <option value="stable">{t('stable')}</option><option value="experimental">{t('experimental')}</option>
          </select></div>
        <div className="ou-setting"><div>{t('sources')}<p>{t('sourcesHint')}</p></div><div className="ou-mono" style={{ textAlign: 'right' }}>{overview.sources.map((s) => <div key={s}>{s}</div>)}</div></div>
        <div className="ou-setting"><div>{t('trusted')}</div><div className="ou-mono">{overview.key_ids.join(', ')}</div></div>
      </section>
      <section>
        <h3>{t('platform')}</h3>
        <div className="ou-setting"><div>{t('platform')}</div><div className="ou-mono">{overview.platform}</div></div>
        <div className="ou-setting"><div>{t('dataFolder')}</div><div className="ou-mono" style={{ maxWidth: 420, overflow: 'hidden', textOverflow: 'ellipsis' }} title={root}>{root}</div></div>
      </section>
    </div>
  );
}

export function Setup({ root, onDone }: { root: string; onDone: (source: string, key: string, channel: Channel) => Promise<void> }) {
  const t = useT();
  const [source, setSource] = useState('');
  const [key, setKey] = useState('');
  const [channel, setChannel] = useState<Channel>('stable');
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setBusy(true);
    setErr(null);
    try { await onDone(source.trim(), key.trim(), channel); } catch (x) { setErr(String((x as Error).message ?? x)); } finally { setBusy(false); }
  };
  return (
    <form className="hub-setup" onSubmit={submit}>
      <h2><Icon name="shield" /> {t('setupTitle')}</h2>
      <p className="ou-muted">{t('setupLead')}</p>
      <div className="ou-field"><label htmlFor="s-src">{t('source')}</label><input id="s-src" className="ou-input" value={source} onChange={(e) => setSource(e.target.value)} required placeholder="https://github.com/…/catalog.json" /></div>
      <div className="ou-field">
        <label htmlFor="s-key">{t('publicKey')}</label>
        <textarea id="s-key" className="ou-textarea ou-mono" rows={5} value={key} onChange={(e) => setKey(e.target.value)} required placeholder='{"key_id": "…", "public_key": "…"}' />
        <label className="ou-btn" style={{ justifySelf: 'start' }}>{t('loadFile')}<input type="file" accept=".json,.pub" hidden onChange={async (e) => { const f = e.target.files?.[0]; if (f) setKey(await f.text()); }} /></label>
      </div>
      <div className="ou-field"><label htmlFor="s-ch">{t('channel')}</label><select id="s-ch" className="ou-select" value={channel} onChange={(e) => setChannel(e.target.value as Channel)}><option value="stable">{t('stable')}</option><option value="experimental">{t('experimental')}</option></select></div>
      {err && <div className="ou-inline-msg ou-error"><Icon name="alert" /><div>{err}</div></div>}
      <div><button className="ou-btn ou-primary" disabled={busy}>{busy && <span className="ou-spinner" />}{t('save')}</button></div>
      <small className="ou-muted ou-mono">{root}</small>
    </form>
  );
}

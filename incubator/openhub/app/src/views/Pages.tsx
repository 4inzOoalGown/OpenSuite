import { useEffect, useState } from 'react';
import { api, type Channel, type HistoryEntry, type Overview, type SetupArgs, type Settings as HubSettings } from '../api';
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

export function Settings({ overview, root, lang, setLang, theme, setTheme, scale, setScale, configure, removeKey }: {
  overview: Overview;
  root: string;
  lang: Lang;
  setLang: (l: Lang) => void;
  theme: string;
  setTheme: (t: string) => void;
  scale: number;
  setScale: (n: number) => void;
  configure: (s: HubSettings) => void;
  removeKey: (id: string) => void;
}) {
  const [customProxy, setCustomProxy] = useState(false);
  const t = useT();
  const nKeys = overview.key_ids.length;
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
        <div className="ou-setting"><div>{t('scale')}<p>{t('scaleHint')}</p></div>
          <select className="ou-select" value={scale} onChange={(e) => setScale(Number(e.target.value))} aria-label={t('scale')}>
            {[90, 100, 110, 125, 150, 175, 200].map((n) => <option key={n} value={n}>{n} %</option>)}
          </select></div>
      </section>
      <section>
        <h3>{t('updates')}</h3>
        <div className="ou-setting"><div>{t('channel')}<p>{t('channelHint')}</p></div>
          <select className="ou-select" value={overview.channel} onChange={(e) => configure({ channel: e.target.value as Channel })} aria-label={t('channel')}>
            <option value="stable">{t('stable')}</option><option value="experimental">{t('experimental')}</option>
          </select></div>
        <div className="ou-setting"><div>{t('sources')}<p>{t('sourcesHint')}</p></div><div className="ou-mono" style={{ textAlign: 'right' }}>{overview.sources.map((s) => <div key={s}>{s}</div>)}</div></div>
        <div className="ou-setting"><div>{t('keepInstallers')}<p>{t('keepHint')}</p></div>
          <input className="ou-input ou-num" type="number" min={1} max={50} style={{ width: 80 }} defaultValue={overview.keep_installers} key={overview.keep_installers} aria-label={t('keepInstallers')}
            onBlur={(e) => { const n = Number(e.target.value); if (n !== overview.keep_installers) configure({ keep_installers: n }); }} /></div>
        {overview.start_menu_supported && <div className="ou-setting"><div>{t('startMenu')}<p>{t('startMenuHint')}</p></div>
          <input type="checkbox" checked={overview.start_menu} onChange={(e) => configure({ start_menu: e.target.checked })} aria-label={t('startMenu')} /></div>}
      </section>
      <section>
        <h3>{t('network')}</h3>
        <div className="ou-setting"><div>{t('proxy')}<p>{t('proxyHint', { p: overview.proxy_in_use })}</p></div>
          <div className="hub-proxy">
            <select className="ou-select" aria-label={t('proxy')} value={overview.proxy === 'system' || overview.proxy === 'off' ? overview.proxy : 'custom'}
              onChange={(e) => { const v = e.target.value; setCustomProxy(v === 'custom'); if (v !== 'custom') configure({ proxy: v }); }}>
              <option value="system">{t('proxy.system')}</option><option value="off">{t('proxy.off')}</option><option value="custom">{t('proxy.custom')}</option>
            </select>
            {(customProxy || !['system', 'off'].includes(overview.proxy)) &&
              <input className="ou-input ou-mono" style={{ width: 220 }} placeholder="http://proxy:3128" aria-label={t('proxy.custom')}
                defaultValue={['system', 'off'].includes(overview.proxy) ? '' : overview.proxy} key={overview.proxy}
                onBlur={(e) => { const v = e.target.value.trim(); if (v && v !== overview.proxy) configure({ proxy: v }); }} />}
          </div></div>
        <div className="ou-setting"><div>{t('roots')}<p>{t('rootsHint')}</p></div>
          <select className="ou-select" value={overview.roots} onChange={(e) => configure({ roots: e.target.value as 'mozilla' | 'system' })} aria-label={t('roots')} disabled={!!overview.ca_file}>
            <option value="mozilla">{t('roots.mozilla')}</option><option value="system">{t('roots.system')}</option>
          </select></div>
        {overview.ca_file && <div className="ou-setting"><div>{t('caFile')}<p>{t('caFileHint')}</p></div><div className="ou-mono">{overview.ca_file}</div></div>}
      </section>
      <section>
        <h3>{t('trusted')}</h3>
        <table className="ou-table ou-dense hub-keys">
          <tbody>
            {overview.key_ids.map((k) => (
              <tr key={k}>
                <td className="ou-mono">{k}</td>
                <td>{overview.signed_by.includes(k) && <span className="ou-badge ou-ok">{t('verifiedOk')}</span>}</td>
                <td style={{ textAlign: 'right' }}><button className="ou-btn ou-ghost hub-row-btn" disabled={nKeys <= overview.threshold} onClick={() => removeKey(k)}>{t('removeKey')}</button></td>
              </tr>
            ))}
          </tbody>
        </table>
        <div className="ou-setting"><div>{t('threshold')}<p>{t('thresholdHint')}</p></div>
          <select className="ou-select" value={overview.threshold} onChange={(e) => configure({ threshold: Number(e.target.value) })} aria-label={t('threshold')}>
            {Array.from({ length: nKeys }, (_, i) => i + 1).map((n) => <option key={n} value={n}>{n} / {nKeys}</option>)}
          </select></div>
        <div className="ou-setting"><div />
          <label className="ou-btn">{t('addKey')}<input type="file" accept=".json,.pub" hidden onChange={async (e) => { const f = e.target.files?.[0]; e.target.value = ''; if (f) configure({ add_key: await f.text() }); }} /></label></div>
      </section>
      <section>
        <h3>{t('platform')}</h3>
        <div className="ou-setting"><div>{t('platform')}</div><div className="ou-mono">{overview.platform}</div></div>
        <div className="ou-setting"><div>{t('dataFolder')}</div><div className="ou-mono" style={{ maxWidth: 420, overflow: 'hidden', textOverflow: 'ellipsis' }} title={root}>{root}</div></div>
      </section>
    </div>
  );
}

export function Setup({ root, onDone }: { root: string; onDone: (a: SetupArgs) => Promise<void> }) {
  const t = useT();
  const [source, setSource] = useState('');
  const [keys, setKeys] = useState<string[]>(['']);
  const [threshold, setThreshold] = useState(1);
  const [channel, setChannel] = useState<Channel>('stable');
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const filled = keys.map((k) => k.trim()).filter(Boolean);
  const setKey = (i: number, v: string) => setKeys((l) => l.map((x, j) => (j === i ? v : x)));
  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setBusy(true);
    setErr(null);
    try { await onDone({ source: source.trim(), keys: filled, threshold: Math.min(threshold, Math.max(1, filled.length)), channel }); }
    catch (x) { setErr(String((x as Error).message ?? x)); } finally { setBusy(false); }
  };
  return (
    <form className="hub-setup" onSubmit={submit}>
      <h2><Icon name="shield" /> {t('setupTitle')}</h2>
      <p className="ou-muted">{t('setupLead')}</p>
      <div className="ou-field"><label htmlFor="s-src">{t('source')}</label><input id="s-src" className="ou-input" value={source} onChange={(e) => setSource(e.target.value)} required placeholder="https://github.com/…/catalog.json" /></div>
      {keys.map((k, i) => (
        <div className="ou-field" key={i}>
          <label htmlFor={`s-key-${i}`}>{t('publicKey')}{keys.length > 1 ? ` ${i + 1}` : ''}</label>
          <textarea id={`s-key-${i}`} className="ou-textarea ou-mono" rows={4} value={k} onChange={(e) => setKey(i, e.target.value)} required={i === 0} placeholder='{"key_id": "…", "public_key": "…"}' />
          <div style={{ display: 'flex', gap: 8 }}>
            <label className="ou-btn">{t('loadFile')}<input type="file" accept=".json,.pub" hidden onChange={async (e) => { const f = e.target.files?.[0]; if (f) setKey(i, await f.text()); }} /></label>
            {i > 0 && <button type="button" className="ou-btn ou-ghost" onClick={() => setKeys((l) => l.filter((_, j) => j !== i))}>{t('removeKey')}</button>}
          </div>
        </div>
      ))}
      <div><button type="button" className="ou-btn ou-ghost" onClick={() => setKeys((l) => [...l, ''])}>{t('moreKey')}</button></div>
      {filled.length > 1 && (
        <div className="ou-field"><label htmlFor="s-th">{t('threshold')}</label>
          <select id="s-th" className="ou-select" value={Math.min(threshold, filled.length)} onChange={(e) => setThreshold(Number(e.target.value))}>
            {filled.map((_, i) => <option key={i} value={i + 1}>{i + 1} / {filled.length}</option>)}
          </select></div>
      )}
      <div className="ou-field"><label htmlFor="s-ch">{t('channel')}</label><select id="s-ch" className="ou-select" value={channel} onChange={(e) => setChannel(e.target.value as Channel)}><option value="stable">{t('stable')}</option><option value="experimental">{t('experimental')}</option></select></div>
      {err && <div className="ou-inline-msg ou-error"><Icon name="alert" /><div>{err}</div></div>}
      <div><button className="ou-btn ou-primary" disabled={busy}>{busy && <span className="ou-spinner" />}{t('save')}</button></div>
      <small className="ou-muted ou-mono">{root}</small>
    </form>
  );
}

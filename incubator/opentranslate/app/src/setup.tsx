import { useEffect, useState } from 'react';
import { api, ENGINES, parseError, type EngineId, type EngineStatus } from './api';
import type { Key, Lang } from './i18n';
import { fmtNumber } from './model';
import { Icon } from './ui';
import { engineName, Field, isCloud, Layout, PathInput, rowKeys, useCtx } from './widgets';

export function reasonText(t: (k: Key, v?: Record<string, string | number>) => string, s: EngineStatus) {
  return s.available ? t('ready') : t(`reason.${s.reason ?? 'unknown'}` as Key);
}

function KeyBox({ s }: { s: EngineStatus }) {
  const { t, tErr, ask, toast, reloadEngines, fail } = useCtx();
  const [key, setKey] = useState('');
  const [err, setErr] = useState('');
  const store = async (plain = false): Promise<void> => {
    setErr('');
    try {
      const r = await api.setKey(s.id, key, plain);
      setKey('');
      toast(r.stored === 'file' ? 'warn' : 'ok', t(r.stored === 'file' ? 'keyStoredFile' : 'keyStored'));
      await reloadEngines();
    } catch (e) {
      const x = parseError(e);
      if (x.code === 'keychain_unavailable' && !plain) {
        if (await ask({ title: t('plainTitle'), body: t('plainText', { detail: String(x.params.detail ?? '') }), action: t('plainAction'), danger: true, testid: 'plaintext' })) return store(true);
        return;
      }
      setErr(tErr(x));
    }
  };
  const remove = async () => {
    try { await api.deleteKey(s.id); toast('ok', t('keyRemoved')); await reloadEngines(); } catch (e) { fail(e); }
  };
  return (
    <div className="ot-section">
      <h4>{t('apiKey')}</h4>
      <p className="ot-side-note">{s.key ? t(s.key === 'file' ? 'keyInFile' : 'keyInKeychain') : t('noKeyYet')}</p>
      <form className="ot-path" onSubmit={(e) => { e.preventDefault(); void store(); }}>
        <input className="ou-input ou-mono" type="password" autoComplete="off" spellCheck={false} aria-label={t('apiKey')} placeholder={t('keyPlaceholder')} value={key} data-testid="api-key" onChange={(e) => setKey(e.target.value)} />
        <button className="ou-btn" disabled={!key.trim()} data-testid="save-key">{t('saveKey')}</button>
      </form>
      {err && <span className="ou-error-text" role="alert">{err}</span>}
      {s.key && <div className="ot-actions"><button className="ou-btn ou-danger" onClick={() => void remove()}><Icon name="trash" />{t('removeKey')}</button></div>}
    </div>
  );
}

function EngineConfig({ s }: { s: EngineStatus }) {
  const { t, tErr, settings, saveSettings, ask, toast, locale } = useCtx();
  const e = settings.engines;
  const [url, setUrl] = useState(e.libre_url);
  const [prog, setProg] = useState(e.command.program);
  const [args, setArgs] = useState(e.command.args.join('\n'));
  const [timeout, setTimeoutS] = useState(String(e.command.timeout_s));
  const [test, setTest] = useState<{ ok: boolean; text: string } | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => { setUrl(e.libre_url); setProg(e.command.program); setArgs(e.command.args.join('\n')); setTimeoutS(String(e.command.timeout_s)); setTest(null); }, [s.id, e.libre_url, e.command]);
  const runTest = async () => {
    let allow = false;
    if (isCloud(s.id)) {
      allow = await ask({ title: t('cloudTitle', { engine: engineName(t, s.id) }), body: t('cloudTestText', { host: s.host ?? '' }), action: t('sendOnline'), testid: 'cloud-test' });
      if (!allow) return;
    }
    setBusy(true);
    setTest(null);
    try {
      const r = await api.engineTest(s.id, allow);
      setTest({ ok: true, text: r.languages ? t('testLangs', { n: fmtNumber(r.languages.length, locale), ms: fmtNumber(r.ms, locale) }) : t('testSample', { s: r.sample ?? '', ms: fmtNumber(r.ms, locale) }) });
    } catch (x) { setTest({ ok: false, text: tErr(x) }); } finally { setBusy(false); }
  };
  const save = async (patch: Partial<typeof e>) => {
    if (await saveSettings({ ...settings, engines: { ...e, ...patch } })) toast('ok', t('engineSaved'));
  };
  const status = (
    <div className={`ou-inline-msg ${s.available ? 'ou-ok' : 'ou-warn'}`} data-testid="engine-state">
      <span className={`ou-dot ${s.available ? 'ou-ok' : 'ou-warn'}`} style={{ marginTop: 5 }} />
      <div><b>{s.available ? t('ready') : t('notReady')}</b>{!s.available && <div>{reasonText(t, s)}</div>}{s.detail && <div className="ou-mono ot-break">{s.detail}</div>}</div>
    </div>
  );
  return (
    <div className="ot-insp-pad">
      <div className="ot-dhead"><b>{engineName(t, s.id)}</b><span className={`ou-badge ${s.kind === 'cloud' ? 'ou-warn' : s.kind === 'local' ? 'ou-info' : 'ou-ok'}`}>{t(`kind.${s.kind}` as Key)}</span></div>
      {status}
      <p className="ot-side-note">{t(`engineHelp.${s.id}` as Key)}</p>
      {s.id === 'libre' && (
        <form className="ot-section" onSubmit={(x) => { x.preventDefault(); void save({ libre_url: url.trim() }); }}>
          <Field label={t('libreUrl')} hint={t('libreUrlHint')}><input className="ou-input ou-mono" value={url} placeholder="http://127.0.0.1:5000" spellCheck={false} data-testid="libre-url" onChange={(x) => setUrl(x.target.value)} /></Field>
          <div className="ot-actions"><button className="ou-btn ou-primary" data-testid="libre-save" disabled={url === e.libre_url}>{t('save')}</button></div>
        </form>
      )}
      {s.id === 'command' && (
        <form className="ot-section" onSubmit={(x) => { x.preventDefault(); void save({ command: { program: prog.trim(), args: args.split('\n').map((a) => a.trim()).filter((a) => a !== ''), timeout_s: Math.max(1, Math.min(600, Number(timeout) || 60)) } }); }}>
          <Field label={t('program')} hint={t('programHint')}>
            <PathInput value={prog} onChange={setProg} placeholder={t('programPlaceholder')} label={t('program')} testid="cmd-program" browse={async () => (await api.pickFiles('program'))[0] ?? null} />
          </Field>
          <Field label={t('arguments')} hint={t('argumentsHint')}><textarea className="ou-textarea ou-mono" rows={4} value={args} spellCheck={false} data-testid="cmd-args" onChange={(x) => setArgs(x.target.value)} /></Field>
          <Field label={t('timeoutS')}><input className="ou-input ot-num-input" type="number" min={1} max={600} value={timeout} data-testid="cmd-timeout" onChange={(x) => setTimeoutS(x.target.value)} /></Field>
          <div className="ot-actions"><button className="ou-btn ou-primary" data-testid="cmd-save">{t('save')}</button></div>
        </form>
      )}
      {isCloud(s.id) && (
        <div className="ot-section">
          <p className="ou-inline-msg ou-warn"><Icon name="alert" />{t('cloudWarn', { host: s.host ?? '' })}</p>
          <label className="ou-check"><input type="checkbox" className="ou-switch" checked={s.id === 'deepl' ? e.deepl_enabled : e.google_enabled} data-testid="cloud-enable"
            onChange={(x) => void save(s.id === 'deepl' ? { deepl_enabled: x.target.checked } : { google_enabled: x.target.checked })} />{t('cloudEnable')}</label>
        </div>
      )}
      {(isCloud(s.id) || s.id === 'libre') && <KeyBox s={s} />}
      {s.id !== 'builtin' && (
        <div className="ot-section">
          <div className="ot-actions"><button className="ou-btn" disabled={busy} data-testid="engine-test" onClick={() => void runTest()}>{busy ? <span className="ou-spinner" /> : <Icon name="refresh" />}{t('testEngine')}</button></div>
          {test && <p className={`ou-inline-msg ${test.ok ? 'ou-ok' : 'ou-error'}`} data-testid="test-result">{test.text}</p>}
        </div>
      )}
    </div>
  );
}

export function EnginesView() {
  const { t, engines, settings, saveSettings } = useCtx();
  const [sel, setSel] = useState<EngineId>(settings.engine);
  const s = engines.find((x) => x.id === sel);
  return (
    <Layout inspectorTitle={t('engineSettings')} wide inspector={s ? <EngineConfig s={s} /> : null} head={<>
      <div className="ot-head-text"><b>{t('nav.engines')}</b><span>{t('enginesSub')}</span></div>
      <button className="ou-btn" disabled={!s?.available || settings.engine === sel} data-testid="use-engine" onClick={() => void saveSettings({ ...settings, engine: sel })}><Icon name="check" />{t('useEngine')}</button>
    </>}>
      <div className="ot-tablewrap" tabIndex={0} aria-label={t('nav.engines')} data-testid="engines" onKeyDown={(e) => rowKeys(e, ENGINES.map((_, i) => i), ENGINES.indexOf(sel), (i) => setSel(ENGINES[i]))}>
        <table className="ou-table ot-table">
          <colgroup><col className="ot-c-eng" /><col className="ot-c-kind" /><col /><col className="ot-c-host" /><col className="ot-c-key" /></colgroup>
          <thead><tr><th>{t('engine')}</th><th>{t('kind')}</th><th>{t('col.status')}</th><th>{t('server')}</th><th>{t('apiKey')}</th></tr></thead>
          <tbody>{engines.map((x) => (
            <tr key={x.id} data-engine={x.id} aria-selected={sel === x.id} onClick={() => setSel(x.id)} onDoubleClick={() => x.available && void saveSettings({ ...settings, engine: x.id })}>
              <td>{engineName(t, x.id)}{settings.engine === x.id && <span className="ou-badge ou-info ot-inline-badge">{t('inUse')}</span>}</td>
              <td>{t(`kind.${x.kind}` as Key)}</td>
              <td className="ot-break" title={reasonText(t, x)}><span className={`ou-dot ${x.available ? 'ou-ok' : 'ou-warn'} ot-dot-inline`} />{reasonText(t, x)}</td>
              <td className="ou-mono">{x.host ?? (x.kind === 'offline' ? t('thisComputer') : '–')}</td>
              <td>{x.key ? t(x.key === 'file' ? 'keyFileShort' : 'keyKeychainShort') : x.id === 'libre' || isCloud(x.id) ? <span className="ot-muted">{t('none')}</span> : ''}</td>
            </tr>
          ))}</tbody>
        </table>
      </div>
      <p className="ot-note">{t('enginesNote')}</p>
    </Layout>
  );
}

export function SettingsView() {
  const { t, lang, setLang, theme, setTheme, settings, saveSettings, info, locale } = useCtx();
  const [fuzzy, setFuzzy] = useState(String(settings.fuzzy_min));
  useEffect(() => setFuzzy(String(settings.fuzzy_min)), [settings.fuzzy_min]);
  const keys: [string, Key][] = [
    ['Ctrl+1 … Ctrl+8', 'key.nav'], ['Ctrl+Enter', 'key.translate'], ['Ctrl+Enter', 'key.approve'], ['Ctrl+S', 'key.save'], ['Ctrl+Insert', 'key.copySource'],
    ['Alt+↑ / Alt+↓', 'key.move'], ['F2', 'key.edit'], ['Ctrl+F', 'key.search'], ['Ctrl+Shift+C', 'key.copyResult'], ['Ctrl+O', 'key.open'], ['Ctrl+E', 'key.export'], ['Ctrl+Z', 'key.undo'], ['Ctrl+Shift+K', 'key.quality'],
  ];
  return (
    <Layout head={<div className="ot-head-text"><b>{t('nav.settings')}</b><span>{t('settingsSub')}</span></div>}>
      <div className="ou-panel-body ot-settings-scroll">
        <div className="ou-settings ot-settings">
          <section>
            <h3>{t('appearance')}</h3>
            <div className="ou-setting"><div><b>{t('uiLanguage')}</b><p>{t('uiLanguageHint')}</p></div>
              <select className="ou-select" aria-label={t('uiLanguage')} value={lang} data-testid="ui-lang" onChange={(e) => setLang(e.target.value as Lang)}><option value="en">English (en-GB)</option><option value="de">Deutsch (de-CH)</option></select></div>
            <div className="ou-setting"><div><b>{t('theme')}</b></div>
              <select className="ou-select" aria-label={t('theme')} value={theme} data-testid="theme" onChange={(e) => setTheme(e.target.value)}><option value="system">{t('theme.system')}</option><option value="light">{t('theme.light')}</option><option value="dark">{t('theme.dark')}</option></select></div>
          </section>
          <section>
            <h3>{t('translation')}</h3>
            <div className="ou-setting"><div><b>{t('fuzzyMin')}</b><p>{t('fuzzyMinHint')}</p></div>
              <span className="ot-path"><input className="ou-input ot-num-input" type="number" min={50} max={99} value={fuzzy} aria-label={t('fuzzyMin')} data-testid="fuzzy" onChange={(e) => setFuzzy(e.target.value)}
                onBlur={() => { const n = Math.max(50, Math.min(99, Math.round(Number(fuzzy)) || 75)); setFuzzy(String(n)); if (n !== settings.fuzzy_min) void saveSettings({ ...settings, fuzzy_min: n }); }} /> %</span></div>
            <div className="ou-setting"><div><b>{t('tmFirst')}</b><p>{t('tmFirstHint')}</p></div>
              <input type="checkbox" className="ou-switch" aria-label={t('tmFirst')} checked={settings.tm_first} onChange={(e) => void saveSettings({ ...settings, tm_first: e.target.checked })} /></div>
          </section>
          <section>
            <h3>{t('data')}</h3>
            <div className="ot-kv">
              <span>{t('dataFolder')}</span><span className="ou-mono">{info?.data ?? '–'}</span>
              <span>{t('database')}</span><span className="ou-mono">{info?.db ?? '–'}</span>
              <span>{t('tab.tm')}</span><span>{fmtNumber(info?.counts.tm ?? 0, locale)}</span>
              <span>{t('nav.terms')}</span><span>{fmtNumber(info?.counts.terms ?? 0, locale)}</span>
              <span>{t('nav.history')}</span><span>{fmtNumber(info?.counts.history ?? 0, locale)}</span>
              <span>{t('nav.documents')}</span><span>{fmtNumber(info?.counts.docs ?? 0, locale)}</span>
              <span>{t('version')}</span><span>{info?.version ?? '–'}</span>
            </div>
            {info?.plaintext_keys && <p className="ou-inline-msg ou-warn"><Icon name="alert" />{t('plainKeysWarn')}</p>}
            {info?.test_cloud_base && <p className="ou-inline-msg ou-warn"><Icon name="alert" />{t('testBaseWarn')}</p>}
          </section>
          <section>
            <h3>{t('formats')}</h3>
            <p className="ot-side-note">{t('formatsHint')}</p>
            <table className="ou-table ou-dense ot-table ot-formats" data-testid="formats">
              <colgroup><col className="ot-c-fmt2" /><col className="ot-c-ext" /><col /><col /></colgroup>
              <thead><tr><th>{t('col.format')}</th><th>{t('extensions')}</th><th>{t('keeps')}</th><th>{t('notKept')}</th></tr></thead>
              <tbody>{(info?.formats ?? []).map((f) => (
                <tr key={f.format}>
                  <td>{t(`fmt.${f.format}` as Key)}</td><td className="ou-mono">{f.extensions.map((x) => `.${x}`).join(' ')}</td>
                  <td title={f.keeps.map((k) => t(`keep.${k}` as Key)).join(', ')}>{f.keeps.map((k) => t(`keep.${k}` as Key)).join(', ')}</td>
                  <td title={f.not.map((k) => t(`keep.${k}` as Key)).join(', ')} className="ot-muted">{f.not.map((k) => t(`keep.${k}` as Key)).join(', ')}</td>
                </tr>
              ))}</tbody>
            </table>
          </section>
          <section>
            <h3>{t('shortcuts')}</h3>
            <table className="ou-table ou-dense ot-table ot-keys"><tbody>{keys.map(([k, d], i) => <tr key={i}><td><kbd className="ou-kbd">{k}</kbd></td><td>{t(d)}</td></tr>)}</tbody></table>
          </section>
        </div>
      </div>
    </Layout>
  );
}

import { useEffect, useState, type ReactNode } from 'react';
import { parseError, type ApiError, type BlockMode, type Config, type LogMode } from './api';
import { Check, Field, fieldError, Head, Layout, type Ctx } from './common';
import type { Key, Lang } from './i18n';
import { clone, linesToList } from './model';
import { Icon } from './ui';

type Sec = 'listen' | 'exposure' | 'cache' | 'blocking' | 'privacy' | 'limits' | 'updates';

function Section({ id, title, children, note }: { id: string; title: string; children: ReactNode; note?: ReactNode }) {
  return (
    <section className="od-set" id={`set-${id}`} aria-labelledby={`set-${id}-h`}>
      <h3 id={`set-${id}-h`}>{title}</h3>
      <div className="od-form">{children}</div>
      {note}
    </section>
  );
}

export function Settings({ ctx }: { ctx: Ctx }) {
  const { t, info } = ctx;
  const [d, setD] = useState<Config | null>(ctx.config ? clone(ctx.config) : null);
  const [clients, setClients] = useState('');
  const [err, setErr] = useState<ApiError | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    if (!ctx.config) return;
    setD(clone(ctx.config));
    setClients(ctx.config.exposure.allowed_clients.join('\n'));
    setErr(null);
  }, [ctx.config?.revision]);
  if (!d || !ctx.config) return <Layout ctx={ctx} head={<Head title={t('page.settings')} sub={t('loading')} />} body={<div className="ou-panel-body" />} />;
  const merged = (): Config => ({ ...d, exposure: { ...d.exposure, allowed_clients: linesToList(clients) } });
  const dirty = JSON.stringify(merged()) !== JSON.stringify(ctx.config);
  const set = <S extends Sec>(s: S, k: keyof Config[S], v: unknown) => setD({ ...d, [s]: { ...d[s], [k]: v } });
  const num = (s: Sec, k: string, min = 0) => (e: React.ChangeEvent<HTMLInputElement>) => set(s, k as never, e.target.value === '' ? min : Math.max(min, Math.floor(Number(e.target.value))));
  const fe = (...f: string[]) => fieldError(err, f, ctx.tErr);
  const save = async () => {
    setBusy(true);
    try {
      await ctx.saveWhole(merged());
      setErr(null);
      ctx.toast('ok', t('settingsSaved'));
    } catch (e) {
      const x = parseError(e);
      setErr(x);
      ctx.fail(x);
      const f = typeof x.params.field === 'string' ? x.params.field.split('.')[0] : '';
      document.getElementById(`set-${f}`)?.scrollIntoView({ block: 'nearest' });
    } finally { setBusy(false); }
  };
  const listenChanged = d.listen.address !== ctx.config.listen.address || d.listen.port !== ctx.config.listen.port || d.listen.tcp !== ctx.config.listen.tcp;
  const running = ctx.status?.mode === 'in_process' || ctx.status?.mode === 'external';
  const head = (
    <Head title={t('page.settings')} sub={dirty ? t('unsaved') : t('settingsSub')}>
      <button className="ou-btn" disabled={!dirty || busy} onClick={() => { setD(clone(ctx.config!)); setClients(ctx.config!.exposure.allowed_clients.join('\n')); setErr(null); }}><Icon name="undo" />{t('revert')}</button>
      <button className="ou-btn ou-primary" data-testid="settings-save" disabled={!dirty || busy} onClick={() => void save()} title="Ctrl+S">{busy ? <span className="ou-spinner" /> : null}{t('save')}</button>
    </Head>
  );
  const body = (
    <div className="ou-panel-body od-scroll" tabIndex={-1}>
      <form className="od-settings" onSubmit={(e) => { e.preventDefault(); void save(); }} noValidate onKeyDown={(e) => { if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 's') { e.preventDefault(); if (dirty) void save(); } }}>
        <Section id="listen" title={t('set.network')} note={
          <>
            {listenChanged && running && <p className="ou-inline-msg ou-info">{t('listenRestart')}</p>}
            <p className="od-side-note">{t('port53Note')}</p>
          </>
        }>
          <Field label={t('field.listenAddress')} error={fe('listen.address')} hint={t('listenAddressHint')}><input className="ou-input ou-mono" aria-label={t('field.listenAddress')} data-testid="listen-address" value={d.listen.address} spellCheck={false} onChange={(e) => set('listen', 'address', e.target.value)} /></Field>
          <Field label={t('field.port')} error={fe('listen.port')} hint={t('portHint')}><input className="ou-input" type="number" min={1} max={65535} aria-label={t('field.port')} data-testid="listen-port" value={d.listen.port} onChange={num('listen', 'port', 1)} /></Field>
          <div className="od-wide"><Check label={t('field.tcp')} checked={d.listen.tcp} onChange={(v) => set('listen', 'tcp', v)} /></div>
        </Section>
        <Section id="exposure" title={t('set.exposure')} note={<p className="od-side-note">{t('exposureHelp')}</p>}>
          <Field wide label={t('field.allowedClients')} error={fe('exposure.allowed_clients')} hint={t('allowedClientsHint')}>
            <textarea className="ou-textarea ou-mono od-ta" aria-label={t('field.allowedClients')} data-testid="allowed-clients-input" value={clients} spellCheck={false} onChange={(e) => setClients(e.target.value)} />
          </Field>
          <div className="od-wide">
            <Check label={t('field.confirmPublic')} checked={d.exposure.confirm_public} onChange={(v) => set('exposure', 'confirm_public', v)} testid="confirm-public" />
            {d.exposure.confirm_public && <p className="ou-inline-msg ou-warn">{t('confirmPublicWarn')}</p>}
            {err && ['public_bind', 'public_clients', 'no_lan_clients', 'open_resolver', 'no_clients', 'bad_cidr'].includes(err.code) && !fe('exposure.allowed_clients', 'listen.address') && <p className="ou-inline-msg ou-error">{ctx.tErr(err)}</p>}
          </div>
        </Section>
        <Section id="cache" title={t('set.cache')}>
          <div className="od-wide"><Check label={t('field.cacheEnabled')} checked={d.cache.enabled} onChange={(v) => set('cache', 'enabled', v)} /></div>
          <Field label={t('field.maxEntries')} error={fe('cache.max_entries')}><input className="ou-input" type="number" min={0} aria-label={t('field.maxEntries')} value={d.cache.max_entries} disabled={!d.cache.enabled} onChange={num('cache', 'max_entries')} /></Field>
          <Field label={t('field.negativeMaxTtl')} hint={t('seconds')}><input className="ou-input" type="number" min={0} aria-label={t('field.negativeMaxTtl')} value={d.cache.negative_max_ttl} disabled={!d.cache.enabled} onChange={num('cache', 'negative_max_ttl')} /></Field>
          <Field label={t('field.minTtl')} error={fe('cache.min_ttl')} hint={t('seconds')}><input className="ou-input" type="number" min={0} aria-label={t('field.minTtl')} value={d.cache.min_ttl} disabled={!d.cache.enabled} onChange={num('cache', 'min_ttl')} /></Field>
          <Field label={t('field.maxTtl')} hint={t('seconds')}><input className="ou-input" type="number" min={0} aria-label={t('field.maxTtl')} value={d.cache.max_ttl} disabled={!d.cache.enabled} onChange={num('cache', 'max_ttl')} /></Field>
        </Section>
        <Section id="blocking" title={t('set.blocking')}>
          <div className="od-wide"><Check label={t('field.blockingEnabled')} checked={d.blocking.enabled} onChange={(v) => set('blocking', 'enabled', v)} testid="blocking-enabled" /></div>
          <Field label={t('field.blockMode')} hint={t(`blockModeHint.${d.blocking.mode}` as Key)}>
            <select className="ou-select" aria-label={t('field.blockMode')} value={d.blocking.mode} onChange={(e) => set('blocking', 'mode', e.target.value as BlockMode)}>
              {(['null_ip', 'nxdomain', 'refused'] as BlockMode[]).map((m) => <option key={m} value={m}>{t(`blockMode.${m}` as Key)}</option>)}
            </select>
          </Field>
          <Field label={t('field.blockedTtl')} hint={t('seconds')}><input className="ou-input" type="number" min={0} aria-label={t('field.blockedTtl')} value={d.blocking.blocked_ttl} onChange={num('blocking', 'blocked_ttl')} /></Field>
          <div className="od-wide"><Check label={t('field.cnameInspection')} checked={d.blocking.cname_inspection} onChange={(v) => set('blocking', 'cname_inspection', v)} /><span className="ou-hint od-check-hint">{t('cnameInspectionHint')}</span></div>
        </Section>
        <Section id="privacy" title={t('set.privacy')} note={<p className="od-side-note">{t('privacyHelp')}</p>}>
          <Field label={t('field.logMode')} hint={t(`logModeHint.${d.privacy.log_mode}` as Key)}>
            <select className="ou-select" aria-label={t('field.logMode')} data-testid="log-mode" value={d.privacy.log_mode} onChange={(e) => set('privacy', 'log_mode', e.target.value as LogMode)}>
              {(['off', 'anonymised', 'full'] as LogMode[]).map((m) => <option key={m} value={m}>{t(`logmode.${m}` as Key)}</option>)}
            </select>
          </Field>
          <Field label={t('field.logRetention')} error={fe('privacy.log_retention_days')} hint={t('days')}><input className="ou-input" type="number" min={1} max={365} aria-label={t('field.logRetention')} value={d.privacy.log_retention_days} disabled={d.privacy.log_mode === 'off'} onChange={num('privacy', 'log_retention_days', 1)} /></Field>
          <Field label={t('field.maxLogRows')}><input className="ou-input" type="number" min={0} aria-label={t('field.maxLogRows')} value={d.privacy.max_log_rows} disabled={d.privacy.log_mode === 'off'} onChange={num('privacy', 'max_log_rows')} /></Field>
          <Field label={t('field.ipv4Prefix')} error={fe('privacy.ipv4_prefix')} hint={t('prefixHint4')}><input className="ou-input" type="number" min={0} max={32} aria-label={t('field.ipv4Prefix')} value={d.privacy.ipv4_prefix} disabled={d.privacy.log_mode !== 'anonymised'} onChange={num('privacy', 'ipv4_prefix')} /></Field>
          <Field label={t('field.ipv6Prefix')} hint={t('prefixHint6')}><input className="ou-input" type="number" min={0} max={128} aria-label={t('field.ipv6Prefix')} value={d.privacy.ipv6_prefix} disabled={d.privacy.log_mode !== 'anonymised'} onChange={num('privacy', 'ipv6_prefix')} /></Field>
          <div className="od-wide"><Check label={t('field.statsEnabled')} checked={d.privacy.stats} onChange={(v) => set('privacy', 'stats', v)} /></div>
          <Field label={t('field.statsRetention')} error={fe('privacy.stats_retention_days')} hint={t('days')}><input className="ou-input" type="number" min={1} max={730} aria-label={t('field.statsRetention')} value={d.privacy.stats_retention_days} disabled={!d.privacy.stats} onChange={num('privacy', 'stats_retention_days', 1)} /></Field>
        </Section>
        <Section id="limits" title={t('set.limits')}>
          <Field label={t('field.rateQps')} hint={t('rateHint')}><input className="ou-input" type="number" min={0} aria-label={t('field.rateQps')} value={d.limits.rate_qps} onChange={num('limits', 'rate_qps')} /></Field>
          <Field label={t('field.rateBurst')}><input className="ou-input" type="number" min={0} aria-label={t('field.rateBurst')} value={d.limits.rate_burst} onChange={num('limits', 'rate_burst')} /></Field>
          <Field label={t('field.udpMaxSize')} error={fe('limits.udp_max_size')} hint={t('udpMaxHint')}><input className="ou-input" type="number" min={512} max={4096} aria-label={t('field.udpMaxSize')} value={d.limits.udp_max_size} onChange={num('limits', 'udp_max_size', 512)} /></Field>
          <Field label={t('field.anyQueries')}>
            <select className="ou-select" aria-label={t('field.anyQueries')} value={d.limits.any} onChange={(e) => set('limits', 'any', e.target.value)}>
              <option value="minimal">{t('any.minimal')}</option><option value="refuse">{t('any.refuse')}</option>
            </select>
          </Field>
          <Field label={t('field.upstreamTimeout')} error={fe('limits.upstream_timeout_ms')} hint={t('msHint')}><input className="ou-input" type="number" min={100} max={30000} aria-label={t('field.upstreamTimeout')} value={d.limits.upstream_timeout_ms} onChange={num('limits', 'upstream_timeout_ms', 100)} /></Field>
          <Field label={t('field.maxTcpClients')} error={fe('limits.max_tcp_clients')}><input className="ou-input" type="number" min={1} aria-label={t('field.maxTcpClients')} value={d.limits.max_tcp_clients} onChange={num('limits', 'max_tcp_clients', 1)} /></Field>
        </Section>
        <Section id="updates" title={t('set.updates')} note={<p className="od-side-note">{t('updatesHelp')}</p>}>
          <div className="od-wide"><Check label={t('field.autoUpdate')} checked={d.updates.enabled} onChange={(v) => set('updates', 'enabled', v)} /></div>
          <Field label={t('field.interval')} error={fe('updates.interval_hours')} hint={t('hours')}><input className="ou-input" type="number" min={1} max={720} aria-label={t('field.interval')} value={d.updates.interval_hours} disabled={!d.updates.enabled} onChange={num('updates', 'interval_hours', 1)} /></Field>
          <Field label={t('field.maxListSize')} error={fe('updates.max_list_mib')} hint="MiB"><input className="ou-input" type="number" min={1} max={256} aria-label={t('field.maxListSize')} value={d.updates.max_list_mib} onChange={num('updates', 'max_list_mib', 1)} /></Field>
        </Section>
        <Section id="appearance" title={t('set.appearance')} note={<p className="od-side-note">{t('appearanceNote')}</p>}>
          <Field label={t('field.language')}>
            <select className="ou-select" aria-label={t('field.language')} data-testid="lang" value={ctx.lang} onChange={(e) => ctx.setLang(e.target.value as Lang)}>
              <option value="en">English</option><option value="de">Deutsch (Schweiz)</option>
            </select>
          </Field>
          <Field label={t('field.theme')}>
            <select className="ou-select" aria-label={t('field.theme')} data-testid="theme" value={ctx.theme} onChange={(e) => ctx.setTheme(e.target.value)}>
              <option value="system">{t('theme.system')}</option><option value="light">{t('theme.light')}</option><option value="dark">{t('theme.dark')}</option>
            </select>
          </Field>
        </Section>
        <section className="od-set" id="set-about">
          <h3>{t('set.about')}</h3>
          <div className="ou-props od-props">
            <span className="ou-key">{t('field.version')}</span><span className="ou-val">{info?.version ?? '–'}</span>
            <span className="ou-key">{t('field.dataFolder')}</span><span className="ou-val ou-mono od-wrap">{info?.data ?? '–'}</span>
            <span className="ou-key">{t('field.configFile')}</span><span className="ou-val ou-mono od-wrap">{info?.config_file ?? '–'}</span>
            <span className="ou-key">{t('field.roots')}</span><span className="ou-val">{info ? t(`roots.${info.roots}` as Key) : '–'}</span>
            <span className="ou-key">{t('field.revision')}</span><span className="ou-val">{ctx.config.revision}</span>
          </div>
        </section>
      </form>
    </div>
  );
  return <Layout ctx={ctx} head={head} body={body} />;
}

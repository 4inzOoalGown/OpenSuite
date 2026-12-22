import { useCallback, useEffect, useRef, useState } from 'react';
import { api, CATEGORIES, isDesktop, parseError, type ApiError, type Category, type Config, type Explain, type FilterList, type Group, type ListRow, type LocalRecord, type Lookup, type Presets, type Upstream, type UpstreamKind } from './api';
import { Check, Field, fieldError, Head, Layout, Modal, type Ctx } from './common';
import type { Key } from './i18n';
import { clone, fmtBytes, fmtCount, fmtDate, fmtMs, linesToList, move, slug } from './model';
import { Icon } from './ui';
import { explainText, groupName, RecentBlocked, RuleActions, Steps } from './why';

function useDraft<T>(source: T | null, key: string) {
  const [d, setD] = useState<T | null>(source ? clone(source) : null);
  const [err, setErr] = useState<ApiError | null>(null);
  const [k, setK] = useState(key);
  if (k !== key) {
    setK(key);
    setD(source ? clone(source) : null);
    setErr(null);
  }
  return [d, setD, err, setErr] as const;
}

function useDeleteKey(fn: (() => void) | null) {
  useEffect(() => {
    if (!fn) return;
    const k = (e: KeyboardEvent) => {
      const el = document.activeElement;
      if (e.key === 'Delete' && !document.querySelector('dialog[open]') && !(el && ['INPUT', 'TEXTAREA', 'SELECT'].includes(el.tagName))) { e.preventDefault(); fn(); }
    };
    window.addEventListener('keydown', k);
    return () => window.removeEventListener('keydown', k);
  }, [fn]);
}

async function trySave(ctx: Ctx, mutate: (c: Config) => void, setErr: (e: ApiError | null) => void, ok: string) {
  if (!ctx.config) return false;
  const c = clone(ctx.config);
  mutate(c);
  try {
    await ctx.saveWhole(c);
    setErr(null);
    ctx.toast('ok', ok);
    return true;
  } catch (e) {
    const err = parseError(e);
    setErr(err);
    ctx.fail(err);
    return false;
  }
}

export function Lists({ ctx }: { ctx: Ctx }) {
  const { t, locale } = ctx;
  const [rows, setRows] = useState<ListRow[] | null>(null);
  const [sel, setSel] = useState<string | null>(null);
  const [isNew, setIsNew] = useState(false);
  const [busy, setBusy] = useState<string | null>(null);
  const [presets, setPresets] = useState<Presets | null>(null);
  const load = useCallback(() => { api.lists().then((r) => setRows(r.lists), ctx.fail); }, []);
  useEffect(load, [load, ctx.config?.revision]);
  const blank: FilterList = { id: '', name: '', kind: 'block', category: 'ads', source: 'url', url: 'https://', path: '', enabled: true };
  const row = rows?.find((r) => r.list.id === sel) ?? null;
  const [d, setD, err, setErr] = useDraft<FilterList>(isNew ? blank : row?.list ?? null, isNew ? '#new' : sel ?? '');
  const update = async (id?: string) => {
    setBusy(id ?? '*');
    try {
      const r = await api.updateLists(id);
      const failed = r.results.filter((x) => x.outcome === 'failed');
      if (failed.length) ctx.toast('warn', t('updateFailed', { n: failed.length }), failed.map((f) => `${f.id}: ${f.error_code ? ctx.tErr({ code: f.error_code, message: f.error ?? '', params: {} }) : f.error}`).join('\n'));
      else ctx.toast('ok', t('updateDone', { n: r.results.length }));
      load();
      void ctx.refreshStatus();
    } catch (e) { ctx.fail(e); } finally { setBusy(null); }
  };
  const save = async () => {
    if (!d || !ctx.config) return;
    const item = { ...d, name: d.name.trim(), url: d.url.trim(), path: d.path.trim() };
    if (isNew) item.id = slug(item.name || 'list', ctx.config.lists.map((l) => l.id));
    const ok = await trySave(ctx, (c) => {
      const i = c.lists.findIndex((l) => l.id === item.id);
      if (i >= 0) c.lists[i] = item; else c.lists.push(item);
    }, setErr, t('saved', { n: item.name }));
    if (ok) { setIsNew(false); setSel(item.id); }
  };
  const remove = (l: FilterList) => ctx.confirm({
    title: t('removeTitle', { n: l.name }), body: t('removeListBody'), action: t('remove'), danger: true,
    run: () => void trySave(ctx, (c) => { c.lists = c.lists.filter((x) => x.id !== l.id); }, setErr, t('removed', { n: l.name })).then((ok) => ok && setSel(null)),
  });
  useDeleteKey(row && !isNew ? () => remove(row.list) : null);
  const toggle = (l: FilterList) => void trySave(ctx, (c) => { const x = c.lists.find((y) => y.id === l.id); if (x) x.enabled = !x.enabled; }, setErr, t(l.enabled ? 'listDisabled' : 'listEnabled', { n: l.name }));
  const addPreset = async (p: Presets['lists'][number]) => {
    if (!ctx.config) return;
    const id = slug(p.id, ctx.config.lists.map((l) => l.id));
    const ok = await trySave(ctx, (c) => { c.lists.push({ id, name: p.name, kind: 'block', category: p.category, source: 'url', url: p.url, path: '', enabled: true }); }, setErr, t('presetAdded', { n: p.name }));
    if (ok) { setPresets(null); setIsNew(false); setSel(id); }
  };
  const head = (
    <Head title={t('page.lists')} sub={rows ? t('listsSub', { n: rows.length, e: fmtCount(rows.reduce((a, r) => a + (r.list.enabled ? r.state.entries ?? 0 : 0), 0), locale) }) : t('loading')}>
      <button className="ou-btn ou-primary" onClick={() => { setIsNew(true); setSel(null); }}><Icon name="plus" />{t('addList')}</button>
      <button className="ou-btn" onClick={() => api.presets().then(setPresets, ctx.fail)}><Icon name="star" />{t('suggestedLists')}</button>
      <button className="ou-btn" disabled={!!busy || !rows?.length} onClick={() => void update()} title="Ctrl+U">{busy === '*' ? <span className="ou-spinner" /> : <Icon name="download" />}{t('updateAll')}</button>
    </Head>
  );
  const body = (
    <div className="ou-panel-body od-tablewrap" tabIndex={0} aria-label={t('page.lists')}>
      {rows && !rows.length ? (
        <div className="ou-empty"><Icon name="shield" /><b>{t('noLists')}</b><span>{t('noListsHint')}</span>
          <div className="od-empty-actions"><button className="ou-btn ou-primary" onClick={() => api.presets().then(setPresets, ctx.fail)}><Icon name="star" />{t('suggestedLists')}</button><button className="ou-btn" onClick={() => setIsNew(true)}><Icon name="plus" />{t('addList')}</button></div>
        </div>
      ) : (
        <table className="ou-table od-lists">
          <colgroup><col className="od-c-on" /><col /><col className="od-c-kind" /><col className="od-c-cat" /><col className="od-c-n" /><col className="od-c-upd" /><col className="od-c-status" /></colgroup>
          <thead><tr><th aria-label={t('col.enabled')} /><th>{t('col.name')}</th><th>{t('col.kind')}</th><th>{t('col.category')}</th><th className="ou-num">{t('col.entries')}</th><th>{t('col.updated')}</th><th>{t('col.status')}</th></tr></thead>
          <tbody>{(rows ?? []).map(({ list: l, state: s, stored }) => (
            <tr key={l.id} data-id={l.id} aria-selected={l.id === sel && !isNew} onClick={() => { setIsNew(false); setSel(l.id); }}>
              <td><input type="checkbox" className="ou-check" aria-label={t('col.enabled')} checked={l.enabled} onClick={(e) => e.stopPropagation()} onChange={() => toggle(l)} /></td>
              <td className="od-trunc" title={l.source === 'url' ? l.url : l.path}>{l.name}</td>
              <td>{t(`kind.${l.kind}` as Key)}</td>
              <td>{t(`cat.${l.category}` as Key)}</td>
              <td className="ou-num">{fmtCount(s.entries, locale)}</td>
              <td>{s.updated_at ? fmtDate(s.updated_at, locale) : <span className="od-muted">{t('never')}</span>}</td>
              <td className="od-trunc" title={s.error ?? ''}>{s.error ? <span className="od-err">{t('lastFailed')}</span> : !stored ? <span className="od-warn">{t('notDownloaded')}</span> : !l.enabled ? <span className="od-muted">{t('disabled')}</span> : <span className="od-ok">{t('active')}</span>}</td>
            </tr>
          ))}</tbody>
        </table>
      )}
    </div>
  );
  const s = row?.state;
  const details = d ? (
    <form className="od-details-body" onSubmit={(e) => { e.preventDefault(); void save(); }} noValidate data-form="list">
      <div className="od-dhead"><b>{isNew ? t('newList') : d.name}</b></div>
      <Field label={t('field.name')} error={fieldError(err, ['list.name'], ctx.tErr)}><input className="ou-input" aria-label={t('field.name')} value={d.name} onChange={(e) => setD({ ...d, name: e.target.value })} autoFocus={isNew} /></Field>
      <div className="od-form2">
        <Field label={t('col.kind')}><select className="ou-select" value={d.kind} onChange={(e) => setD({ ...d, kind: e.target.value as FilterList['kind'] })}><option value="block">{t('kind.block')}</option><option value="allow">{t('kind.allow')}</option></select></Field>
        <Field label={t('col.category')}><select className="ou-select" value={d.category} onChange={(e) => setD({ ...d, category: e.target.value as Category })}>{CATEGORIES.map((c) => <option key={c} value={c}>{t(`cat.${c}` as Key)}</option>)}</select></Field>
      </div>
      <Field label={t('field.source')}><select className="ou-select" value={d.source} onChange={(e) => setD({ ...d, source: e.target.value as FilterList['source'] })}><option value="url">{t('source.url')}</option><option value="file">{t('source.file')}</option></select></Field>
      {d.source === 'url' ? (
        <Field label={t('field.url')} error={fieldError(err, ['list.url'], ctx.tErr)} hint={t('urlHint')}><input className="ou-input ou-mono" aria-label={t('field.url')} value={d.url} spellCheck={false} onChange={(e) => setD({ ...d, url: e.target.value })} /></Field>
      ) : (
        <Field label={t('field.path')} error={fieldError(err, ['list.path'], ctx.tErr)} hint={t('pathHint')}>
          <div className="od-path">
            <input className="ou-input ou-mono" aria-label={t('field.path')} value={d.path} spellCheck={false} onChange={(e) => setD({ ...d, path: e.target.value })} />
            {isDesktop() && <button type="button" className="ou-btn" onClick={() => void api.pickFile().then((p) => p && setD({ ...d, path: p }), ctx.fail)}><Icon name="folder" />{t('browse')}</button>}
          </div>
        </Field>
      )}
      <Check label={t('enabled')} checked={d.enabled} onChange={(v) => setD({ ...d, enabled: v })} />
      <div className="od-actions">
        <button type="submit" className="ou-btn ou-primary">{t('save')}</button>
        {!isNew && <button type="button" className="ou-btn" disabled={!!busy} data-testid="update-one" onClick={() => void update(d.id)}>{busy === d.id ? <span className="ou-spinner" /> : <Icon name="download" />}{t('updateNow')}</button>}
        {!isNew && row && <button type="button" className="ou-btn ou-danger" onClick={() => remove(row.list)}><Icon name="trash" />{t('remove')}</button>}
        {isNew && <button type="button" className="ou-btn" onClick={() => setIsNew(false)}>{t('cancel')}</button>}
      </div>
      {s && !isNew && (
        <>
          <h4>{t('lastUpdate')}</h4>
          <div className="ou-props od-props">
            <span className="ou-key">{t('col.updated')}</span><span className="ou-val">{s.updated_at ? fmtDate(s.updated_at, locale) : t('never')}</span>
            <span className="ou-key">{t('field.checked')}</span><span className="ou-val">{s.checked_at ? fmtDate(s.checked_at, locale) : t('never')}</span>
            <span className="ou-key">{t('col.entries')}</span><span className="ou-val">{fmtCount(s.entries, locale)}</span>
            <span className="ou-key">{t('field.exceptions')}</span><span className="ou-val">{fmtCount(s.exceptions, locale)}</span>
            <span className="ou-key">{t('field.unsupported')}</span><span className="ou-val">{fmtCount(s.unsupported, locale)}</span>
            <span className="ou-key">{t('field.invalid')}</span><span className="ou-val">{fmtCount(s.invalid, locale)}</span>
            <span className="ou-key">{t('field.size')}</span><span className="ou-val">{fmtBytes(s.bytes, locale)}</span>
            {s.etag && <><span className="ou-key">ETag</span><span className="ou-val ou-mono">{s.etag}</span></>}
          </div>
          {s.error && <p className="ou-inline-msg ou-error" data-testid="list-error">{s.error_code ? ctx.tErr({ code: s.error_code, message: s.error, params: {} }) : s.error}{row?.stored ? ` ${t('keptPrevious')}` : ''}</p>}
        </>
      )}
      <p className="od-side-note">{t('formatsHelp')}</p>
    </form>
  ) : <p className="od-side-note od-pad">{t('selectList')}</p>;
  return (
    <>
      <Layout ctx={ctx} head={head} body={body} details={details} note={<p className="od-note">{ctx.config?.updates.enabled ? t('autoUpdateOn', { h: ctx.config.updates.interval_hours }) : t('autoUpdateOff')}</p>} />
      {presets && (
        <Modal id="presets" title={t('suggestedLists')} onClose={() => setPresets(null)} className="od-wide-dlg" footer={<button className="ou-btn" onClick={() => setPresets(null)}>{t('close')}</button>}>
          <p className="od-dlg-text">{t('presetsIntro')}</p>
          <table className="ou-table ou-dense od-presets">
            <thead><tr><th>{t('col.name')}</th><th>{t('col.category')}</th><th>{t('col.format')}</th><th>{t('col.licence')}</th><th /></tr></thead>
            <tbody>{presets.lists.map((p) => {
              const have = ctx.config?.lists.some((l) => l.url === p.url);
              return (
                <tr key={p.id} title={p.url}>
                  <td>{p.name}<div className="od-muted ou-mono od-trunc">{p.url}</div></td>
                  <td>{t(`cat.${p.category}` as Key)}</td>
                  <td>{p.format}</td>
                  <td>{p.licence}</td>
                  <td className="ou-num"><button className="ou-btn od-small" disabled={have} onClick={() => void addPreset(p)}>{have ? t('added') : t('add')}</button></td>
                </tr>
              );
            })}</tbody>
          </table>
          <p className="od-side-note">{t('presetsNote')}</p>
        </Modal>
      )}
    </>
  );
}

function RuleTable({ ctx, kind, testid }: { ctx: Ctx; kind: 'block' | 'allow'; testid: string }) {
  const { t } = ctx;
  const [v, setV] = useState('');
  const [err, setErr] = useState<string | null>(null);
  const [q, setQ] = useState('');
  const rules = ctx.config?.rules[kind] ?? [];
  const shown = rules.filter((r) => r.includes(q.trim().toLowerCase()));
  const add = async () => {
    const r = v.trim();
    if (!r) return;
    try { await api.addRule(kind, r); setV(''); setErr(null); await ctx.reloadConfig(); ctx.toast('ok', t(kind === 'block' ? 'ruleBlocked' : 'ruleAllowed', { n: r })); } catch (e) { setErr(ctx.tErr(e)); }
  };
  const remove = async (r: string) => {
    try { await api.removeRule(kind, r); await ctx.reloadConfig(); ctx.toast('ok', t('ruleRemoved', { n: r })); } catch (e) { ctx.fail(e); }
  };
  return (
    <section className="od-rules" data-testid={testid}>
      <div className="od-rules-head">
        <b>{t(kind === 'allow' ? 'allowedDomains' : 'blockedDomains')}</b>
        <span className="od-muted">{fmtCount(rules.length, ctx.locale)}</span>
        <span className="ou-grow" />
        <input className="ou-input od-filter" type="search" aria-label={t('filterRules')} placeholder={t('filterRules')} value={q} onChange={(e) => setQ(e.target.value)} />
      </div>
      <form className="od-rule-add" onSubmit={(e) => { e.preventDefault(); void add(); }}>
        <input className="ou-input ou-mono" aria-label={t(kind === 'allow' ? 'addAllow' : 'addBlock')} placeholder={t('rulePlaceholder')} value={v} spellCheck={false} onChange={(e) => { setV(e.target.value); setErr(null); }} />
        <button type="submit" className="ou-btn">{t('add')}</button>
      </form>
      {err && <span className="ou-error-text od-pad-x" role="alert">{err}</span>}
      <div className="od-rules-list">
        {shown.length ? (
          <table className="ou-table ou-dense">
            <tbody>{shown.map((r) => (
              <tr key={r} data-rule={r}><td className="ou-mono od-trunc" title={r}>{r}</td><td className="od-c-x"><button className="ou-icon-btn od-x" aria-label={t('removeRule', { n: r })} title={t('remove')} onClick={() => void remove(r)}><Icon name="x" /></button></td></tr>
            ))}</tbody>
          </table>
        ) : <p className="od-side-note od-pad">{q ? t('noMatch') : t(kind === 'allow' ? 'noAllow' : 'noBlock')}</p>}
      </div>
    </section>
  );
}

export function Rules({ ctx, initial, group }: { ctx: Ctx; initial: string; group: string }) {
  const { t } = ctx;
  const head = <Head title={t('page.rules')} sub={t('rulesSub')} />;
  const body = (
    <div className="ou-panel-body od-scroll">
      <div className="od-rules-grid">
        <RuleTable ctx={ctx} kind="allow" testid="allow-rules" />
        <RuleTable ctx={ctx} kind="block" testid="block-rules" />
      </div>
    </div>
  );
  return <Layout ctx={ctx} head={head} body={body} details={<DomainTest ctx={ctx} initial={initial} initialGroup={group} />} detailsTitle={t('testDomain')} note={<p className="od-note">{t('rulesNote')}</p>} />;
}

export function DomainTest({ ctx, initial, initialGroup }: { ctx: Ctx; initial: string; initialGroup: string }) {
  const { t, locale } = ctx;
  const [name, setName] = useState(initial);
  const [client, setClient] = useState('');
  const [group, setGroup] = useState(initialGroup);
  const [asked, setAsked] = useState({ name: initial, group: initialGroup, client: '' });
  const [ex, setEx] = useState<Explain | null>(null);
  const [lk, setLk] = useState<Lookup | null>(null);
  const [lkErr, setLkErr] = useState<string | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const ref = useRef<HTMLInputElement>(null);
  const seq = useRef(0);
  const explain = async (a = asked) => {
    const n = ++seq.current;
    if (!a.name) return;
    try {
      const e = await api.explain(a.name, a.client, a.group);
      if (n === seq.current) { setEx(e); setErr(null); }
    } catch (e) { if (n === seq.current) { setEx(null); setErr(ctx.tErr(e)); } }
  };
  const run = (n = name, g = group) => {
    setErr(null); setLk(null); setLkErr(null);
    setAsked({ name: n.trim(), group: g, client: g ? '' : client.trim() });
  };
  const askLive = async () => {
    setLk(null); setLkErr(null);
    try { setLk(await api.lookup(asked.name, 'A')); } catch (e) { setLkErr(ctx.tErr(e)); }
    await explain();
  };
  useEffect(() => { ref.current?.focus(); }, []);
  useEffect(() => { void explain(); }, [asked, ctx.config?.revision, ctx.status?.pauses.length]);
  return (
    <form className="od-details-body" onSubmit={(e) => { e.preventDefault(); run(); }} data-form="test">
      <Field label={t('field.domain')} error={err ?? undefined}><input ref={ref} className="ou-input ou-mono" aria-label={t('field.domain')} data-testid="test-domain" value={name} spellCheck={false} onChange={(e) => setName(e.target.value)} placeholder="ads.example.com" /></Field>
      <div className="od-form2">
        <Field label={t('col.group')}>
          <select className="ou-select" aria-label={t('col.group')} data-testid="test-group" value={group} onChange={(e) => setGroup(e.target.value)}>
            <option value="">{t('groupByClient')}</option>
            {['default', ...(ctx.config?.groups ?? []).map((g) => g.id)].map((g) => <option key={g} value={g}>{groupName(g, ctx)}</option>)}
          </select>
        </Field>
        <Field label={t('field.clientIp')}><input className="ou-input ou-mono" aria-label={t('field.clientIp')} disabled={!!group} value={client} spellCheck={false} onChange={(e) => setClient(e.target.value)} placeholder="127.0.0.1" /></Field>
      </div>
      <div className="od-actions"><button type="submit" className="ou-btn ou-primary"><Icon name="search" />{t('check')}</button></div>
      {ex && (
        <>
          <h4>{t('policy')}</h4>
          <p className={`ou-inline-msg ${ex.decision.decision === 'blocked' || !ex.allowed_client ? 'ou-warn' : 'ou-info'}`} data-testid="explain-result">{explainText(ex, ctx)}</p>
          <Steps ex={ex} ctx={ctx} />
          <div className="ou-props od-props">
            <span className="ou-key">{t('col.group')}</span><span className="ou-val">{ex.group === 'default' ? t('defaultGroup') : ex.group}</span>
            <span className="ou-key">{t('field.filtering')}</span><span className="ou-val">{ex.blocking ? ex.categories.map((c) => t(`cat.${c}` as Key)).join(', ') || t('ownRulesOnly') : t('off')}</span>
          </div>
          <div className="od-actions">
            <RuleActions name={ex.name} group={asked.group} client={asked.client} ctx={ctx} />
            <button type="button" className="ou-btn" data-testid="ask-live" title={t('askLiveHint')} onClick={() => void askLive()}><Icon name="link" />{t('askLive')}</button>
          </div>
        </>
      )}
      {(lk || lkErr) && <h4>{t('liveAnswer')}</h4>}
      {lkErr && <p className="od-side-note">{lkErr}</p>}
      {lk && (
        <div data-testid="lookup-result">
          <p className="od-side-note">{t('lookupFrom', { s: lk.server, r: lk.rcode, ms: fmtMs(lk.elapsed_ms, locale) })}</p>
          {lk.answers.length ? (
            <table className="ou-table ou-dense"><tbody>{lk.answers.map((a, i) => <tr key={i}><td>{a.type}</td><td className="ou-mono od-trunc">{a.data}</td><td className="ou-num">{a.ttl} s</td></tr>)}</tbody></table>
          ) : <p className="od-side-note">{t('noAnswers')}</p>}
        </div>
      )}
      <RecentBlocked ctx={ctx} onPick={(n, g) => { const known = g === 'default' || !!ctx.config?.groups.some((x) => x.id === g); setName(n); setGroup(known ? g : ''); run(n, known ? g : ''); }} />
    </form>
  );
}

export function Groups({ ctx }: { ctx: Ctx }) {
  const { t } = ctx;
  const groups = ctx.config?.groups ?? [];
  const [sel, setSel] = useState<string | null>(null);
  const [isNew, setIsNew] = useState(false);
  const blank: Group = { id: '', name: '', clients: [], blocking: true, categories: [...CATEGORIES] };
  const def: Group | null = ctx.config ? { id: 'default', name: t('defaultGroup'), clients: [], ...ctx.config.default_group } : null;
  const cur = isNew ? blank : sel === 'default' ? def : groups.find((g) => g.id === sel) ?? null;
  const [d, setD, err, setErr] = useDraft<Group & { clientsText?: string }>(cur ? { ...cur, clientsText: cur.clients.join('\n') } : null, isNew ? '#new' : `${sel}:${ctx.config?.revision}`);
  const save = async () => {
    if (!d || !ctx.config) return;
    if (d.id === 'default' && !isNew) {
      await trySave(ctx, (c) => { c.default_group = { blocking: d.blocking, categories: d.categories }; }, setErr, t('saved', { n: t('defaultGroup') }));
      return;
    }
    const g: Group = { id: isNew ? slug(d.name || 'group', [...groups.map((x) => x.id), 'default']) : d.id, name: d.name.trim(), clients: linesToList(d.clientsText ?? ''), blocking: d.blocking, categories: d.categories };
    const ok = await trySave(ctx, (c) => { const i = c.groups.findIndex((x) => x.id === g.id); if (i >= 0) c.groups[i] = g; else c.groups.push(g); }, setErr, t('saved', { n: g.name }));
    if (ok) { setIsNew(false); setSel(g.id); }
  };
  const remove = (g: Group) => ctx.confirm({
    title: t('removeTitle', { n: g.name }), body: t('removeGroupBody'), action: t('remove'), danger: true,
    run: () => void trySave(ctx, (c) => { c.groups = c.groups.filter((x) => x.id !== g.id); }, setErr, t('removed', { n: g.name })).then((ok) => ok && setSel(null)),
  });
  const selected = groups.find((g) => g.id === sel);
  useDeleteKey(selected && !isNew ? () => remove(selected) : null);
  const policy = (b: boolean, cats: Category[]) => (b ? (cats.length ? cats.map((c) => t(`cat.${c}` as Key)).join(', ') : t('ownRulesOnly')) : t('noFiltering'));
  const head = (
    <Head title={t('page.groups')} sub={t('groupsSub', { n: groups.length })}>
      <button className="ou-btn ou-primary" onClick={() => { setIsNew(true); setSel(null); }}><Icon name="plus" />{t('addGroup')}</button>
    </Head>
  );
  const body = (
    <div className="ou-panel-body od-tablewrap" tabIndex={0} aria-label={t('page.groups')}>
      <table className="ou-table od-groups">
        <colgroup><col className="od-c-gname" /><col /><col className="od-c-policy" /></colgroup>
        <thead><tr><th>{t('col.name')}</th><th>{t('col.clients')}</th><th>{t('col.policy')}</th></tr></thead>
        <tbody>
          {groups.map((g) => (
            <tr key={g.id} data-id={g.id} aria-selected={g.id === sel && !isNew} onClick={() => { setIsNew(false); setSel(g.id); }}>
              <td>{g.name}</td><td className="ou-mono od-trunc" title={g.clients.join(', ')}>{g.clients.join(', ')}</td><td className="od-trunc">{policy(g.blocking, g.categories)}</td>
            </tr>
          ))}
          {def && (
            <tr data-id="default" aria-selected={sel === 'default' && !isNew} onClick={() => { setIsNew(false); setSel('default'); }}>
              <td>{t('defaultGroup')}</td><td className="od-muted">{t('allOtherClients')}</td><td className="od-trunc">{policy(def.blocking, def.categories)}</td>
            </tr>
          )}
        </tbody>
      </table>
    </div>
  );
  const isDefault = d?.id === 'default' && !isNew;
  const details = d ? (
    <form className="od-details-body" onSubmit={(e) => { e.preventDefault(); void save(); }} noValidate data-form="group">
      <div className="od-dhead"><b>{isNew ? t('newGroup') : isDefault ? t('defaultGroup') : d.name}</b></div>
      {isDefault ? <p className="od-side-note">{t('defaultGroupHelp')}</p> : (
        <>
          <Field label={t('field.name')} error={fieldError(err, ['group.name'], ctx.tErr)}><input className="ou-input" aria-label={t('field.name')} value={d.name} autoFocus={isNew} onChange={(e) => setD({ ...d, name: e.target.value })} /></Field>
          <Field label={t('col.clients')} error={fieldError(err, ['group.clients'], ctx.tErr)} hint={t('clientsHint')}><textarea className="ou-textarea ou-mono od-ta" aria-label={t('col.clients')} value={d.clientsText} spellCheck={false} onChange={(e) => setD({ ...d, clientsText: e.target.value })} /></Field>
        </>
      )}
      <Check label={t('filterForGroup')} checked={d.blocking} onChange={(v) => setD({ ...d, blocking: v })} testid="group-blocking" />
      <fieldset className="od-cats" disabled={!d.blocking}>
        <legend>{t('blockedCategories')}</legend>
        {CATEGORIES.map((c) => <Check key={c} label={t(`cat.${c}` as Key)} checked={d.categories.includes(c)} onChange={(v) => setD({ ...d, categories: v ? CATEGORIES.filter((x) => x === c || d.categories.includes(x)) : d.categories.filter((x) => x !== c) })} />)}
      </fieldset>
      <p className="od-side-note">{t('groupRulesNote')}</p>
      <div className="od-actions">
        <button type="submit" className="ou-btn ou-primary">{t('save')}</button>
        {selected && !isNew && <button type="button" className="ou-btn ou-danger" onClick={() => remove(selected)}><Icon name="trash" />{t('remove')}</button>}
        {isNew && <button type="button" className="ou-btn" onClick={() => setIsNew(false)}>{t('cancel')}</button>}
      </div>
    </form>
  ) : <p className="od-side-note od-pad">{t('selectGroup')}</p>;
  return <Layout ctx={ctx} head={head} body={body} details={details} note={<p className="od-note">{t('groupsNote')}</p>} />;
}

export function Records({ ctx }: { ctx: Ctx }) {
  const { t } = ctx;
  const records = ctx.config?.records ?? [];
  const [sel, setSel] = useState<number | null>(null);
  const [isNew, setIsNew] = useState(false);
  const blank: LocalRecord = { name: '', type: 'A', value: '', ttl: 300 };
  const cur = isNew ? blank : sel != null ? records[sel] ?? null : null;
  const [d, setD, err, setErr] = useDraft<LocalRecord>(cur, isNew ? '#new' : `${sel}:${ctx.config?.revision}`);
  const save = async () => {
    if (!d) return;
    const r = { ...d, name: d.name.trim(), value: d.value.trim(), ttl: Number(d.ttl) || 0 };
    const at = isNew ? records.length : sel!;
    const ok = await trySave(ctx, (c) => { if (isNew) c.records.push(r); else c.records[at] = r; }, setErr, t('saved', { n: r.name }));
    if (ok) { setIsNew(false); setSel(at); }
  };
  const remove = (i: number) => ctx.confirm({
    title: t('removeTitle', { n: records[i].name }), body: t('removeRecordBody'), action: t('remove'), danger: true,
    run: () => void trySave(ctx, (c) => { c.records.splice(i, 1); }, setErr, t('removed', { n: records[i].name })).then((ok) => ok && setSel(null)),
  });
  useDeleteKey(sel != null && !isNew && records[sel] ? () => remove(sel) : null);
  const head = (
    <Head title={t('page.records')} sub={t('recordsSub', { n: records.length })}>
      <button className="ou-btn ou-primary" onClick={() => { setIsNew(true); setSel(null); }}><Icon name="plus" />{t('addRecord')}</button>
    </Head>
  );
  const body = (
    <div className="ou-panel-body od-tablewrap" tabIndex={0} aria-label={t('page.records')}>
      {!records.length ? (
        <div className="ou-empty"><Icon name="file" /><b>{t('noRecords')}</b><span>{t('noRecordsHint')}</span><div className="od-empty-actions"><button className="ou-btn ou-primary" onClick={() => setIsNew(true)}><Icon name="plus" />{t('addRecord')}</button></div></div>
      ) : (
        <table className="ou-table od-records">
          <colgroup><col /><col className="od-c-type" /><col /><col className="od-c-n" /></colgroup>
          <thead><tr><th>{t('col.name')}</th><th>{t('col.type')}</th><th>{t('col.value')}</th><th className="ou-num">TTL</th></tr></thead>
          <tbody>{records.map((r, i) => (
            <tr key={i} data-name={r.name} aria-selected={i === sel && !isNew} onClick={() => { setIsNew(false); setSel(i); }}>
              <td className="ou-mono od-trunc">{r.name}</td><td>{r.type}</td><td className="ou-mono od-trunc">{r.value}</td><td className="ou-num">{r.ttl}</td>
            </tr>
          ))}</tbody>
        </table>
      )}
    </div>
  );
  const details = d ? (
    <form className="od-details-body" onSubmit={(e) => { e.preventDefault(); void save(); }} noValidate data-form="record">
      <div className="od-dhead"><b>{isNew ? t('newRecord') : d.name}</b></div>
      <Field label={t('field.name')} error={fieldError(err, ['record.name'], ctx.tErr)} hint={t('recordNameHint')}><input className="ou-input ou-mono" aria-label={t('field.name')} value={d.name} spellCheck={false} autoFocus={isNew} onChange={(e) => setD({ ...d, name: e.target.value })} /></Field>
      <div className="od-form2">
        <Field label={t('col.type')}><select className="ou-select" aria-label={t('col.type')} value={d.type} onChange={(e) => setD({ ...d, type: e.target.value as LocalRecord['type'] })}><option>A</option><option>AAAA</option><option>CNAME</option></select></Field>
        <Field label="TTL" error={fieldError(err, ['record.ttl'], ctx.tErr)}><input className="ou-input" type="number" min={0} aria-label="TTL" value={d.ttl} onChange={(e) => setD({ ...d, ttl: Number(e.target.value) })} /></Field>
      </div>
      <Field label={t('col.value')} error={fieldError(err, ['record.value'], ctx.tErr) ?? (err?.code === 'cname_conflict' ? ctx.tErr(err) : undefined)} hint={t(`valueHint.${d.type}` as Key)}><input className="ou-input ou-mono" aria-label={t('col.value')} value={d.value} spellCheck={false} onChange={(e) => setD({ ...d, value: e.target.value })} /></Field>
      <div className="od-actions">
        <button type="submit" className="ou-btn ou-primary">{t('save')}</button>
        {!isNew && sel != null && <button type="button" className="ou-btn ou-danger" onClick={() => remove(sel)}><Icon name="trash" />{t('remove')}</button>}
        {isNew && <button type="button" className="ou-btn" onClick={() => setIsNew(false)}>{t('cancel')}</button>}
      </div>
      <p className="od-side-note">{t('recordsHelp')}</p>
    </form>
  ) : <p className="od-side-note od-pad">{t('selectRecord')}</p>;
  return <Layout ctx={ctx} head={head} body={body} details={details} />;
}

export function Upstreams({ ctx }: { ctx: Ctx }) {
  const { t, locale } = ctx;
  const ups = ctx.config?.upstreams ?? [];
  const [sel, setSel] = useState<string | null>(null);
  const [isNew, setIsNew] = useState(false);
  const [presets, setPresets] = useState<Presets | null>(null);
  useEffect(() => { api.presets().then(setPresets, () => setPresets(null)); }, []);
  const blank: Upstream = { id: '', name: '', kind: 'tls', address: '', server_name: '', url: 'https://', bootstrap: '', enabled: true };
  const cur = isNew ? blank : ups.find((u) => u.id === sel) ?? null;
  const [d, setD, err, setErr] = useDraft<Upstream>(cur, isNew ? '#new' : `${sel}:${ctx.config?.revision}`);
  const health = (id: string) => ctx.status?.server?.upstreams.find((h) => h.id === id);
  const save = async () => {
    if (!d || !ctx.config) return;
    const u = { ...d, name: d.name.trim(), address: d.address.trim(), server_name: d.server_name.trim(), url: d.url.trim(), bootstrap: d.bootstrap.trim() };
    if (isNew) u.id = slug(u.name || u.kind, ups.map((x) => x.id));
    const ok = await trySave(ctx, (c) => { const i = c.upstreams.findIndex((x) => x.id === u.id); if (i >= 0) c.upstreams[i] = u; else c.upstreams.push(u); }, setErr, t('saved', { n: u.name || u.id }));
    if (ok) { setIsNew(false); setSel(u.id); }
  };
  const addPreset = async (id: string) => {
    const p = presets?.upstreams.find((x) => x.id === id);
    if (!p || !ctx.config) return;
    const u: Upstream = { ...blank, url: '', ...p, id: slug(p.id, ups.map((x) => x.id)) };
    if (await trySave(ctx, (c) => { c.upstreams.push(u); }, setErr, t('saved', { n: u.name }))) { setIsNew(false); setSel(u.id); }
  };
  const remove = (u: Upstream) => ctx.confirm({
    title: t('removeTitle', { n: u.name || u.id }), body: t('removeUpstreamBody'), action: t('remove'), danger: true,
    run: () => void trySave(ctx, (c) => { c.upstreams = c.upstreams.filter((x) => x.id !== u.id); }, setErr, t('removed', { n: u.name || u.id })).then((ok) => ok && setSel(null)),
  });
  const selected = ups.find((u) => u.id === sel);
  useDeleteKey(selected && !isNew ? () => remove(selected) : null);
  const shift = (id: string, dir: number) => void trySave(ctx, (c) => { const i = c.upstreams.findIndex((x) => x.id === id); c.upstreams = move(c.upstreams, i, dir); }, setErr, t('orderSaved'));
  const target = (u: Upstream) => (u.kind === 'https' ? u.url : u.kind === 'tls' ? `${u.address} · ${u.server_name}` : u.address);
  const head = (
    <Head title={t('page.upstreams')} sub={t('upstreamsSub', { n: ups.filter((u) => u.enabled).length })}>
      <select className="ou-select" aria-label={t('addPreset')} value="" onChange={(e) => void addPreset(e.target.value)} disabled={!presets}>
        <option value="">{t('addPreset')}</option>
        {presets?.upstreams.map((p) => <option key={p.id} value={p.id}>{p.name}</option>)}
      </select>
      <button className="ou-btn ou-primary" onClick={() => { setIsNew(true); setSel(null); }}><Icon name="plus" />{t('addUpstream')}</button>
    </Head>
  );
  const body = (
    <div className="ou-panel-body od-tablewrap" tabIndex={0} aria-label={t('page.upstreams')}>
      {!ups.length ? <div className="ou-empty"><Icon name="alert" /><b>{t('noUpstreams')}</b><span>{t('noUpstreamsHint')}</span></div> : (
        <table className="ou-table od-ups">
          <colgroup><col className="od-c-on" /><col className="od-c-uname" /><col className="od-c-proto" /><col /><col className="od-c-status" /><col className="od-c-ms" /></colgroup>
          <thead><tr><th aria-label={t('col.enabled')} /><th>{t('col.name')}</th><th>{t('col.protocol')}</th><th>{t('col.target')}</th><th>{t('col.status')}</th><th className="ou-num">{t('col.rtt')}</th></tr></thead>
          <tbody>{ups.map((u) => {
            const h = health(u.id);
            const bad = h && h.fail > 0 && (h.last_fail ?? 0) > (h.last_ok ?? 0);
            return (
              <tr key={u.id} data-id={u.id} aria-selected={u.id === sel && !isNew} onClick={() => { setIsNew(false); setSel(u.id); }}>
                <td><input type="checkbox" className="ou-check" aria-label={t('col.enabled')} checked={u.enabled} onClick={(e) => e.stopPropagation()} onChange={() => void trySave(ctx, (c) => { const x = c.upstreams.find((y) => y.id === u.id); if (x) x.enabled = !x.enabled; }, setErr, t('saved', { n: u.name || u.id }))} /></td>
                <td className="od-trunc">{u.name || u.id}</td>
                <td>{t(`proto.${u.kind}` as Key)}</td>
                <td className="ou-mono od-trunc" title={target(u)}>{target(u)}</td>
                <td title={h?.last_error ?? ''}>{!u.enabled ? <span className="od-muted">{t('disabled')}</span> : !h ? <span className="od-muted">{t('notRunningShort')}</span> : bad ? <span className="od-err">{t('failing')}</span> : h.ok ? <span className="od-ok">{t('answering')}</span> : <span className="od-muted">{t('unused')}</span>}</td>
                <td className="ou-num">{fmtMs(h?.last_rtt_ms, locale)}</td>
              </tr>
            );
          })}</tbody>
        </table>
      )}
    </div>
  );
  const h = d && !isNew ? health(d.id) : undefined;
  const fe = (f: string[]) => fieldError(err, f, ctx.tErr);
  const details = d ? (
    <form className="od-details-body" onSubmit={(e) => { e.preventDefault(); void save(); }} noValidate data-form="upstream">
      <div className="od-dhead"><b>{isNew ? t('newUpstream') : d.name || d.id}</b></div>
      <Field label={t('field.name')}><input className="ou-input" aria-label={t('field.name')} value={d.name} autoFocus={isNew} onChange={(e) => setD({ ...d, name: e.target.value })} /></Field>
      <Field label={t('col.protocol')}><select className="ou-select" aria-label={t('col.protocol')} value={d.kind} onChange={(e) => setD({ ...d, kind: e.target.value as UpstreamKind })}>{(['tls', 'https', 'udp', 'tcp'] as UpstreamKind[]).map((k) => <option key={k} value={k}>{t(`proto.${k}` as Key)}</option>)}</select></Field>
      {d.kind !== 'https' && <Field label={t('field.address')} error={fe(['upstream.address'])} hint={t(d.kind === 'tls' ? 'addressHintTls' : 'addressHint')}><input className="ou-input ou-mono" aria-label={t('field.address')} value={d.address} spellCheck={false} onChange={(e) => setD({ ...d, address: e.target.value })} /></Field>}
      {d.kind === 'tls' && <Field label={t('field.serverName')} error={fe(['upstream.server_name'])} hint={t('serverNameHint')}><input className="ou-input ou-mono" aria-label={t('field.serverName')} value={d.server_name} spellCheck={false} onChange={(e) => setD({ ...d, server_name: e.target.value })} /></Field>}
      {d.kind === 'https' && <Field label={t('field.url')} error={fe(['upstream.url'])}><input className="ou-input ou-mono" aria-label={t('field.url')} value={d.url} spellCheck={false} onChange={(e) => setD({ ...d, url: e.target.value })} /></Field>}
      {d.kind === 'https' && <Field label={t('field.bootstrap')} error={fe(['upstream.bootstrap'])} hint={t('bootstrapHint')}><input className="ou-input ou-mono" aria-label={t('field.bootstrap')} value={d.bootstrap} spellCheck={false} onChange={(e) => setD({ ...d, bootstrap: e.target.value })} /></Field>}
      <Check label={t('enabled')} checked={d.enabled} onChange={(v) => setD({ ...d, enabled: v })} />
      {(d.kind === 'udp' || d.kind === 'tcp') && <p className="ou-inline-msg ou-warn">{t('plainWarning')}</p>}
      <div className="od-actions">
        <button type="submit" className="ou-btn ou-primary">{t('save')}</button>
        {selected && !isNew && <button type="button" className="ou-btn" aria-label={t('moveUp')} title={t('moveUp')} onClick={() => shift(selected.id, -1)}><Icon name="up" /></button>}
        {selected && !isNew && <button type="button" className="ou-btn" aria-label={t('moveDown')} title={t('moveDown')} onClick={() => shift(selected.id, 1)}><span className="od-flip"><Icon name="up" /></span></button>}
        {selected && !isNew && <button type="button" className="ou-btn ou-danger" onClick={() => remove(selected)}><Icon name="trash" />{t('remove')}</button>}
        {isNew && <button type="button" className="ou-btn" onClick={() => setIsNew(false)}>{t('cancel')}</button>}
      </div>
      {h && (
        <>
          <h4>{t('health')}</h4>
          <div className="ou-props od-props">
            <span className="ou-key">{t('col.ok')}</span><span className="ou-val">{fmtCount(h.ok, locale)}</span>
            <span className="ou-key">{t('col.failed')}</span><span className="ou-val">{fmtCount(h.fail, locale)}</span>
            <span className="ou-key">{t('col.rtt')}</span><span className="ou-val">{fmtMs(h.last_rtt_ms, locale)}</span>
            <span className="ou-key">{t('field.lastOk')}</span><span className="ou-val">{h.last_ok ? fmtDate(h.last_ok, locale) : t('never')}</span>
            {h.last_error && <><span className="ou-key">{t('col.lastError')}</span><span className="ou-val od-wrap">{h.last_error}</span></>}
          </div>
        </>
      )}
      <p className="od-side-note">{t('upstreamsHelp')}</p>
    </form>
  ) : <p className="od-side-note od-pad">{t('selectUpstream')}</p>;
  return <Layout ctx={ctx} head={head} body={body} details={details} note={<p className="od-note">{t('upstreamsNote')}</p>} />;
}

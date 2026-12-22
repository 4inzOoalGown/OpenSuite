import { useCallback, useEffect, useState } from 'react';
import { api, parseError, type Dict, type DictEntry, type History, type Term, type TmEntry } from './api';
import { fmtDate, fmtDay, fmtNumber } from './model';
import { Icon } from './ui';
import { copyText, Empty, engineName, Field, langName, Layout, LangSelect, Modal, originName, PathInput, rowKeys, useCtx, useMenu } from './widgets';

function Search({ value, onChange, label }: { value: string; onChange: (v: string) => void; label: string }) {
  return (
    <div className="ou-search ot-search">
      <Icon name="search" />
      <input className="ou-input" type="search" data-search aria-label={label} placeholder={label} value={value} onChange={(e) => onChange(e.target.value)} onKeyDown={(e) => { if (e.key === 'Escape') onChange(''); }} />
    </div>
  );
}

function useDebounced<T>(v: T, ms = 200) {
  const [d, setD] = useState(v);
  useEffect(() => { const h = setTimeout(() => setD(v), ms); return () => clearTimeout(h); }, [v, ms]);
  return d;
}

export function PathDialog({ id, title, label, hint, action, kind, save, initial, onClose, run, children }: {
  id: string; title: string; label: string; hint?: string; action: string; kind?: string; save?: boolean; initial?: string; onClose: () => void;
  run: (path: string, overwrite: boolean) => Promise<string | null>; children?: React.ReactNode;
}) {
  const { t, tErr, ask } = useCtx();
  const [path, setPath] = useState(initial ?? '');
  const [err, setErr] = useState('');
  const [busy, setBusy] = useState(false);
  const submit = async (overwrite = false): Promise<void> => {
    setBusy(true);
    setErr('');
    try {
      const msg = await run(path.trim(), overwrite);
      if (msg !== null) onClose();
    } catch (e) {
      const x = parseError(e);
      if (x.code === 'exists' && save && !overwrite) {
        setBusy(false);
        if (await ask({ title: t('overwriteTitle'), body: t('overwriteText', { p: path.trim() }), action: t('overwrite'), danger: true, testid: 'overwrite' })) return submit(true);
        return;
      }
      setErr(tErr(x));
    } finally { setBusy(false); }
  };
  return (
    <Modal id={id} title={title} onClose={onClose} onSubmit={() => void submit()} className="ot-wide-dlg"
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button><button className="ou-btn ou-primary" disabled={busy || !path.trim()} data-testid={`${id}-ok`}>{action}</button></>}>
      <Field label={label} error={err} hint={hint}>
        <PathInput value={path} onChange={setPath} placeholder={t('pathPlaceholder')} label={label} testid={`${id}-path`} autoFocus
          browse={async () => (save ? api.pickSave(path || initial || '') : (await api.pickFiles(kind ?? 'any'))[0] ?? null)} />
      </Field>
      {children}
    </Modal>
  );
}

export function HistoryView() {
  const { t, fail, toast, ask, locale, lang, openHistory, reloadInfo, settings } = useCtx();
  const [tab, setTab] = useState<'history' | 'tm'>(() => (localStorage.getItem('opentranslate.histTab') === 'tm' ? 'tm' : 'history'));
  const [q, setQ] = useState('');
  const dq = useDebounced(q);
  const [items, setItems] = useState<History[] | null>(null);
  const [total, setTotal] = useState(0);
  const [sel, setSel] = useState<number | null>(null);
  const [tm, setTm] = useState<TmEntry[] | null>(null);
  const [tmTotal, setTmTotal] = useState(0);
  const [selTm, setSelTm] = useState<number | null>(null);
  const [dlg, setDlg] = useState<'import' | 'export' | 'add' | null>(null);
  const [openMenu, menuNode] = useMenu();
  useEffect(() => { localStorage.setItem('opentranslate.histTab', tab); }, [tab]);

  const load = useCallback(async () => {
    try {
      if (tab === 'history') { const r = await api.history(dq); setItems(r.items); setTotal(r.total); }
      else { const r = await api.tm(settings.src, settings.tgt, dq); setTm(r.items); setTmTotal(r.total); }
    } catch (e) { fail(e); }
  }, [tab, dq, fail, settings.src, settings.tgt]);
  useEffect(() => { void load(); }, [load]);

  const del = async (h: History) => {
    try { await api.deleteHistory(h.id); setSel(null); await load(); void reloadInfo(); } catch (e) { fail(e); }
  };
  const delAll = async () => {
    if (!(await ask({ title: t('clearHistoryTitle'), body: t('clearHistoryText'), action: t('deleteAll'), danger: true }))) return;
    try { const r = await api.deleteHistory(null); toast('ok', t('deletedN', { n: r.deleted })); setSel(null); await load(); void reloadInfo(); } catch (e) { fail(e); }
  };
  const delTm = async (e: TmEntry) => {
    try { await api.tmDelete(e.id); setSelTm(null); await load(); void reloadInfo(); } catch (x) { fail(x); }
  };
  const h = items?.find((x) => x.id === sel) ?? null;
  const m = tm?.find((x) => x.id === selTm) ?? null;
  const hMenu = (x: History) => [
    { label: t('openInTranslate'), kbd: 'Enter', run: () => openHistory(x.id) },
    { label: t('copyResult'), run: () => void copyText(x.target).then(() => toast('ok', t('copied'))).catch(fail) },
    'sep' as const,
    { label: t('delete'), kbd: 'Del', danger: true, run: () => void del(x) },
  ];

  const tabs = (
    <div className="ou-tabs" role="tablist">
      <button role="tab" aria-selected={tab === 'history'} onClick={() => { setTab('history'); setQ(''); }}>{t('tab.history')}</button>
      <button role="tab" aria-selected={tab === 'tm'} data-testid="tab-tm" onClick={() => { setTab('tm'); setQ(''); }}>{t('tab.tm')}</button>
    </div>
  );

  if (tab === 'tm') {
    return (
      <Layout inspectorTitle={t('details')} head={<>
        <div className="ot-head-text"><b>{t('tab.tm')}</b><span>{t('tmSub', { src: langName(settings.src, lang), tgt: langName(settings.tgt, lang), n: fmtNumber(tmTotal, locale) })}</span></div>
        <Search value={q} onChange={setQ} label={t('searchTm')} />
        <button className="ou-btn" onClick={() => setDlg('add')}><Icon name="plus" /><span>{t('addEntry')}</span></button>
        <button className="ou-btn" data-testid="tmx-import" onClick={() => setDlg('import')}><Icon name="download" /><span>{t('importTmx')}</span></button>
        <button className="ou-btn" data-testid="tmx-export" onClick={() => setDlg('export')}><Icon name="open" /><span>{t('exportTmx')}</span></button>
      </>} inspector={m ? (
        <div className="ot-insp-pad">
          <div className="ot-kv">
            <span>{t('col.source')}</span><span>{m.source}</span>
            <span>{t('col.target')}</span><span>{m.target}</span>
            <span>{t('col.origin')}</span><span>{originName(t, m.origin)}</span>
            <span>{t('changed')}</span><span>{fmtDate(m.updated, locale)}</span>
          </div>
          <div className="ot-actions"><button className="ou-btn ou-danger" onClick={() => void delTm(m)}><Icon name="trash" />{t('delete')}</button></div>
        </div>
      ) : <p className="ot-side-note ot-pad">{t('tmHelp')}</p>}>
        {tabs}
        {tm && tm.length === 0 ? <Empty title={q ? t('noMatch') : t('noTm')} text={q ? undefined : t('noTmHint')} /> : (
          <div className="ot-tablewrap" tabIndex={0} aria-label={t('tab.tm')} data-testid="tm-table" onKeyDown={(e) => { if (e.key === 'Delete' && m) void delTm(m); else rowKeys(e, (tm ?? []).map((x) => x.id), selTm, setSelTm); }}>
            <table className="ou-table ot-table">
              <colgroup><col /><col /><col className="ot-c-origin" /><col className="ot-c-day" /></colgroup>
              <thead><tr><th>{t('col.source')}</th><th>{t('col.target')}</th><th>{t('col.origin')}</th><th>{t('changed')}</th></tr></thead>
              <tbody>{(tm ?? []).map((x) => (
                <tr key={x.id} aria-selected={selTm === x.id} onClick={() => setSelTm(x.id)} onContextMenu={(e) => { setSelTm(x.id); openMenu(e, [{ label: t('delete'), kbd: 'Del', danger: true, run: () => void delTm(x) }]); }}>
                  <td title={x.source}>{x.source}</td><td title={x.target}>{x.target}</td><td className="ot-muted">{originName(t, x.origin)}</td><td>{fmtDay(x.updated, locale)}</td>
                </tr>
              ))}</tbody>
            </table>
          </div>
        )}
        {dlg === 'import' && <PathDialog id="tmx-in" title={t('importTmx')} label={t('file')} hint={t('tmxImportHint', { src: settings.src, tgt: settings.tgt })} action={t('import')} kind="tmx" onClose={() => setDlg(null)}
          run={async (p) => { const r = await api.tmImport(p, settings.src, settings.tgt); toast('ok', t('tmxImported', { n: fmtNumber(r.added, locale) }), t('tmxImportedText', { u: fmtNumber(r.units, locale), s: fmtNumber(r.skipped, locale) })); await load(); void reloadInfo(); return ''; }} />}
        {dlg === 'export' && <PathDialog id="tmx-out" title={t('exportTmx')} label={t('saveAs')} action={t('export')} save initial={`opentranslate-${settings.src}-${settings.tgt}.tmx`} onClose={() => setDlg(null)}
          run={async (p, o) => { const r = await api.tmExport(p, settings.src, settings.tgt, o); toast('ok', t('exportedTo', { p: r.path }), t('entriesN', { n: fmtNumber(r.entries, locale) })); return ''; }} />}
        {dlg === 'add' && <PairDialog title={t('addEntry')} onClose={() => setDlg(null)} save={async (s, x) => { await api.tmAdd(settings.src, settings.tgt, s, x); await load(); void reloadInfo(); }} />}
        {menuNode}
      </Layout>
    );
  }

  return (
    <Layout inspectorTitle={t('details')} head={<>
      <div className="ot-head-text"><b>{t('nav.history')}</b><span>{t('historySub', { n: fmtNumber(total, locale) })}</span></div>
      <Search value={q} onChange={setQ} label={t('searchHistory')} />
      <button className="ou-btn ou-danger" disabled={!total} onClick={() => void delAll()}><Icon name="trash" /><span>{t('deleteAll')}</span></button>
    </>} inspector={h ? (
      <div className="ot-insp-pad">
        <div className="ot-kv">
          <span>{t('date')}</span><span>{fmtDate(h.at, locale)}</span>
          <span>{t('pair')}</span><span>{langName(h.src, lang)} → {langName(h.tgt, lang)}</span>
          <span>{t('engine')}</span><span>{engineName(t, h.engine)}</span>
          <span>{t('segments')}</span><span>{t('segCounts', { n: fmtNumber(h.segments, locale), d: fmtNumber(h.translated, locale) })}</span>
        </div>
        <h4>{t('sourceText')}</h4>
        <div className="ot-textbox" lang={h.src}>{h.source}</div>
        <h4>{t('result')}</h4>
        <div className="ot-textbox" lang={h.tgt}>{h.target}</div>
        <div className="ot-actions">
          <button className="ou-btn ou-primary" onClick={() => openHistory(h.id)}>{t('openInTranslate')}</button>
          <button className="ou-btn" onClick={() => void copyText(h.target).then(() => toast('ok', t('copied'))).catch(fail)}><Icon name="copy" />{t('copyResult')}</button>
          <button className="ou-btn ou-danger" onClick={() => void del(h)}><Icon name="trash" />{t('delete')}</button>
        </div>
      </div>
    ) : <p className="ot-side-note ot-pad">{t('historyHelp')}</p>}>
      {tabs}
      {items && items.length === 0 ? <Empty title={q ? t('noMatch') : t('noHistory')} text={q ? undefined : t('noHistoryHint')} /> : (
        <div className="ot-tablewrap" tabIndex={0} aria-label={t('nav.history')} data-testid="history"
          onKeyDown={(e) => { if (e.key === 'Delete' && h) void del(h); else rowKeys(e, (items ?? []).map((x) => x.id), sel, setSel, () => sel != null && openHistory(sel)); }}>
          <table className="ou-table ot-table">
            <colgroup><col className="ot-c-date" /><col className="ot-c-pair" /><col className="ot-c-origin" /><col /><col /><col className="ot-c-num" /></colgroup>
            <thead><tr><th>{t('date')}</th><th>{t('pair')}</th><th>{t('engine')}</th><th>{t('col.source')}</th><th>{t('col.target')}</th><th className="ou-num">{t('segments')}</th></tr></thead>
            <tbody>{(items ?? []).map((x) => (
              <tr key={x.id} aria-selected={sel === x.id} onClick={() => setSel(x.id)} onDoubleClick={() => openHistory(x.id)} onContextMenu={(e) => { setSel(x.id); openMenu(e, hMenu(x)); }}>
                <td>{fmtDate(x.at, locale)}</td><td>{x.src} → {x.tgt}</td><td className="ot-muted">{engineName(t, x.engine)}</td>
                <td title={x.source}>{x.source}</td><td title={x.target}>{x.target}</td>
                <td className="ou-num">{fmtNumber(x.translated, locale)}/{fmtNumber(x.segments, locale)}</td>
              </tr>
            ))}</tbody>
          </table>
        </div>
      )}
      {menuNode}
    </Layout>
  );
}

function PairDialog({ title, onClose, save, initial }: { title: string; onClose: () => void; save: (s: string, t: string) => Promise<void>; initial?: [string, string] }) {
  const { t, tErr } = useCtx();
  const [s, setS] = useState(initial?.[0] ?? '');
  const [x, setX] = useState(initial?.[1] ?? '');
  const [err, setErr] = useState('');
  const submit = async () => { try { await save(s, x); onClose(); } catch (e) { setErr(tErr(e)); } };
  return (
    <Modal id="pair" title={title} onClose={onClose} onSubmit={() => void submit()}
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button><button className="ou-btn ou-primary" disabled={!s.trim() || !x.trim()} data-testid="pair-ok">{t('save')}</button></>}>
      <Field label={t('col.source')}><input className="ou-input" value={s} autoFocus data-testid="pair-source" onChange={(e) => setS(e.target.value)} /></Field>
      <Field label={t('col.target')} error={err}><input className="ou-input" value={x} data-testid="pair-target" onChange={(e) => setX(e.target.value)} /></Field>
    </Modal>
  );
}

export function TermsView() {
  const { t, fail, toast, locale, lang, settings, reloadInfo, ask } = useCtx();
  const [q, setQ] = useState('');
  const dq = useDebounced(q);
  const [terms, setTerms] = useState<Term[] | null>(null);
  const [sel, setSel] = useState<number | null>(null);
  const [form, setForm] = useState<Partial<Term> | null>(null);
  const [err, setErr] = useState('');
  const [dlg, setDlg] = useState<'import' | 'csv' | 'tbx' | null>(null);
  const [openMenu, menuNode] = useMenu();
  const { tErr } = useCtx();
  const load = useCallback(async () => { try { setTerms(await api.terms(settings.src, settings.tgt, dq)); } catch (e) { fail(e); } }, [dq, fail, settings.src, settings.tgt]);
  useEffect(() => { void load(); }, [load]);
  const cur = terms?.find((x) => x.id === sel) ?? null;
  useEffect(() => { setForm(cur ? { ...cur } : null); setErr(''); }, [cur]);
  const blank = () => { setSel(null); setForm({ source: '', target: '', note: '', case_sensitive: false }); setErr(''); };
  const save = async () => {
    if (!form) return;
    try {
      const r = await api.termSave({ ...form, src: settings.src, tgt: settings.tgt });
      toast('ok', t(r.created ? 'termAdded' : 'termSaved', { n: form.source ?? '' }));
      await load();
      setSel(r.id);
      void reloadInfo();
    } catch (e) { setErr(tErr(e)); }
  };
  const del = async (x: Term) => {
    if (!(await ask({ title: t('deleteTermTitle'), body: t('deleteTermText', { n: `${x.source} → ${x.target}` }), action: t('delete'), danger: true }))) return;
    try { await api.termDelete(x.id); setSel(null); setForm(null); await load(); void reloadInfo(); } catch (e) { fail(e); }
  };
  const set = (k: keyof Term) => (v: string | boolean) => setForm((f) => ({ ...f, [k]: v }));
  return (
    <Layout inspectorTitle={form?.id ? t('editTerm') : t('newTerm')} head={<>
      <div className="ot-head-text"><b>{t('nav.terms')}</b><span>{t('termsSub', { src: langName(settings.src, lang), tgt: langName(settings.tgt, lang), n: fmtNumber(terms?.length ?? 0, locale) })}</span></div>
      <Search value={q} onChange={setQ} label={t('searchTerms')} />
      <button className="ou-btn ou-primary" data-testid="new-term" onClick={blank}><Icon name="plus" /><span>{t('newTerm')}</span></button>
      <button className="ou-btn" data-testid="terms-import" onClick={() => setDlg('import')}><Icon name="download" /><span>{t('import')}</span></button>
      <button className="ou-btn" data-testid="terms-csv" onClick={() => setDlg('csv')}><Icon name="open" /><span>CSV</span></button>
      <button className="ou-btn" data-testid="terms-tbx" onClick={() => setDlg('tbx')}><Icon name="open" /><span>TBX</span></button>
    </>} inspector={form ? (
      <form className="ot-insp-pad ot-form" onSubmit={(e) => { e.preventDefault(); void save(); }} noValidate>
        <Field label={t('termSource', { l: langName(settings.src, lang) })}><input className="ou-input" value={form.source ?? ''} data-testid="term-source" autoFocus={!form.id} onChange={(e) => set('source')(e.target.value)} /></Field>
        <Field label={t('termTarget', { l: langName(settings.tgt, lang) })}><input className="ou-input" value={form.target ?? ''} data-testid="term-target" onChange={(e) => set('target')(e.target.value)} /></Field>
        <Field label={t('note')}><textarea className="ou-textarea" rows={3} value={form.note ?? ''} onChange={(e) => set('note')(e.target.value)} /></Field>
        <label className="ou-check"><input type="checkbox" checked={!!form.case_sensitive} onChange={(e) => set('case_sensitive')(e.target.checked)} />{t('caseSensitive')}</label>
        {err && <span className="ou-error-text" role="alert">{err}</span>}
        <div className="ot-actions">
          <button className="ou-btn ou-primary" data-testid="term-save" disabled={!form.source?.trim() || !form.target?.trim()}>{t('save')}</button>
          {form.id && <button type="button" className="ou-btn ou-danger" onClick={() => cur && void del(cur)}><Icon name="trash" />{t('delete')}</button>}
        </div>
        <p className="ot-side-note">{t('termsHelp')}</p>
      </form>
    ) : <p className="ot-side-note ot-pad">{t('termsHelp')}</p>}>
      {terms && terms.length === 0 ? <Empty title={q ? t('noMatch') : t('noTermsYet')} text={q ? undefined : t('noTermsHint')} /> : (
        <div className="ot-tablewrap" tabIndex={0} aria-label={t('nav.terms')} data-testid="terms"
          onKeyDown={(e) => { if (e.key === 'Delete' && cur) void del(cur); else rowKeys(e, (terms ?? []).map((x) => x.id), sel, setSel); }}>
          <table className="ou-table ot-table">
            <colgroup><col /><col /><col /><col className="ot-c-case" /><col className="ot-c-day" /></colgroup>
            <thead><tr><th>{t('col.source')}</th><th>{t('col.target')}</th><th>{t('note')}</th><th>{t('caseShort')}</th><th>{t('changed')}</th></tr></thead>
            <tbody>{(terms ?? []).map((x) => (
              <tr key={x.id} aria-selected={sel === x.id} onClick={() => setSel(x.id)} onContextMenu={(e) => { setSel(x.id); openMenu(e, [{ label: t('delete'), kbd: 'Del', danger: true, run: () => void del(x) }]); }}>
                <td>{x.source}</td><td>{x.target}</td><td className="ot-muted" title={x.note}>{x.note}</td><td>{x.case_sensitive ? t('yes') : ''}</td><td>{fmtDay(x.updated, locale)}</td>
              </tr>
            ))}</tbody>
          </table>
        </div>
      )}
      {dlg === 'import' && <PathDialog id="terms-in" title={t('importTerms')} label={t('file')} hint={t('termsImportHint')} action={t('import')} kind="glossary" onClose={() => setDlg(null)}
        run={async (p) => { const r = await api.termsImport(p, settings.src, settings.tgt); toast('ok', t('termsImported', { a: fmtNumber(r.added, locale), u: fmtNumber(r.updated, locale) }), r.skipped ? t('skippedN', { n: r.skipped }) : undefined); await load(); void reloadInfo(); return ''; }} />}
      {(dlg === 'csv' || dlg === 'tbx') && <PathDialog id="terms-out" title={t('exportTerms', { f: dlg.toUpperCase() })} label={t('saveAs')} action={t('export')} save initial={`glossary-${settings.src}-${settings.tgt}.${dlg}`} onClose={() => setDlg(null)}
        run={async (p, o) => { const r = await api.termsExport(p, settings.src, settings.tgt, dlg, o); toast('ok', t('exportedTo', { p: r.path }), t('termsN', { n: fmtNumber(r.terms, locale) })); return ''; }} />}
      {menuNode}
    </Layout>
  );
}

export function DictsView() {
  const { t, fail, toast, locale, lang, settings, reloadInfo, ask, tErr } = useCtx();
  const [dicts, setDicts] = useState<Dict[] | null>(null);
  const [sel, setSel] = useState<number | null>(null);
  const [q, setQ] = useState('');
  const dq = useDebounced(q);
  const [entries, setEntries] = useState<DictEntry[] | null>(null);
  const [total, setTotal] = useState(0);
  const [selE, setSelE] = useState<number | null>(null);
  const [dlg, setDlg] = useState<'new' | 'import' | 'entry' | null>(null);
  const [name, setName] = useState('');
  const [nameErr, setNameErr] = useState('');
  const [openMenu, menuNode] = useMenu();
  const loadDicts = useCallback(async () => { try { const d = await api.dicts(); setDicts(d); setSel((s) => s ?? d[0]?.id ?? null); } catch (e) { fail(e); } }, [fail]);
  const loadEntries = useCallback(async () => {
    if (sel == null) { setEntries(null); return; }
    try { const r = await api.dictEntries(sel, dq); setEntries(r.items); setTotal(r.total); } catch (e) { fail(e); }
  }, [sel, dq, fail]);
  useEffect(() => { void loadDicts(); }, [loadDicts]);
  useEffect(() => { void loadEntries(); }, [loadEntries]);
  const d = dicts?.find((x) => x.id === sel) ?? null;
  useEffect(() => { setName(d?.name ?? ''); setNameErr(''); }, [d]);
  const saveDict = async (patch: Partial<Dict>) => {
    if (!d) return;
    try { await api.dictSave({ id: d.id, name: patch.name ?? d.name, enabled: patch.enabled ?? d.enabled }); await loadDicts(); } catch (e) { setNameErr(tErr(e)); }
  };
  const delDict = async () => {
    if (!d || !(await ask({ title: t('deleteDictTitle'), body: t('deleteDictText', { n: d.name, m: fmtNumber(d.entries, locale) }), action: t('delete'), danger: true }))) return;
    try { await api.dictDelete(d.id); setSel(null); await loadDicts(); void reloadInfo(); } catch (e) { fail(e); }
  };
  const delEntry = async (e: DictEntry) => {
    try { await api.dictEntryDelete(e.id); setSelE(null); await loadEntries(); await loadDicts(); } catch (x) { fail(x); }
  };
  return (
    <Layout inspectorTitle={t('dictionary')} head={<>
      <div className="ot-head-text"><b>{t('nav.dicts')}</b><span>{t('dictsSub')}</span></div>
      <button className="ou-btn ou-primary" data-testid="new-dict" onClick={() => setDlg('new')}><Icon name="plus" /><span>{t('newDict')}</span></button>
    </>} inspector={d ? (
      <div className="ot-insp-pad">
        <Field label={t('col.name')} error={nameErr}>
          <div className="ot-path"><input className="ou-input" value={name} onChange={(e) => setName(e.target.value)} /><button className="ou-btn" disabled={name === d.name || !name.trim()} onClick={() => void saveDict({ name })}>{t('rename')}</button></div>
        </Field>
        <div className="ot-kv">
          <span>{t('pair')}</span><span>{langName(d.src, lang)} → {langName(d.tgt, lang)}</span>
          <span>{t('entries')}</span><span>{fmtNumber(d.entries, locale)}</span>
        </div>
        <label className="ou-check"><input type="checkbox" className="ou-switch" checked={d.enabled} data-testid="dict-enabled" onChange={(e) => void saveDict({ enabled: e.target.checked })} />{t('dictEnabled')}</label>
        <div className="ot-actions">
          <button className="ou-btn" data-testid="dict-add" onClick={() => setDlg('entry')}><Icon name="plus" />{t('addEntry')}</button>
          <button className="ou-btn" data-testid="dict-import" onClick={() => setDlg('import')}><Icon name="download" />{t('importCsv')}</button>
          <button className="ou-btn ou-danger" onClick={() => void delDict()}><Icon name="trash" />{t('delete')}</button>
        </div>
        <p className="ot-side-note">{t('dictHelp')}</p>
      </div>
    ) : <p className="ot-side-note ot-pad">{t('dictHelp')}</p>}>
      {dicts && dicts.length === 0 ? <Empty title={t('noDicts')} text={t('noDictsHint')}><button className="ou-btn ou-primary" onClick={() => setDlg('new')}>{t('newDict')}</button></Empty> : (
        <div className="ot-dicts">
          <div className="ot-tablewrap ot-dict-list" tabIndex={0} aria-label={t('nav.dicts')} data-testid="dicts" onKeyDown={(e) => rowKeys(e, (dicts ?? []).map((x) => x.id), sel, setSel)}>
            <table className="ou-table ot-table">
              <colgroup><col /><col className="ot-c-pair" /><col className="ot-c-num" /><col className="ot-c-st" /></colgroup>
              <thead><tr><th>{t('col.name')}</th><th>{t('pair')}</th><th className="ou-num">{t('entries')}</th><th>{t('col.status')}</th></tr></thead>
              <tbody>{(dicts ?? []).map((x) => (
                <tr key={x.id} aria-selected={sel === x.id} onClick={() => setSel(x.id)}>
                  <td>{x.name}</td><td>{x.src} → {x.tgt}</td><td className="ou-num">{fmtNumber(x.entries, locale)}</td>
                  <td>{x.enabled ? <span className="ou-badge ou-ok">{t('on')}</span> : <span className="ou-badge">{t('off')}</span>}</td>
                </tr>
              ))}</tbody>
            </table>
          </div>
          <div className="ot-filterbar">
            <b>{d ? d.name : ''}</b>
            <Search value={q} onChange={setQ} label={t('searchEntries')} />
            <span className="ot-muted">{t('shownOf', { n: fmtNumber(entries?.length ?? 0, locale), m: fmtNumber(total, locale) })}</span>
          </div>
          <div className="ot-tablewrap" tabIndex={0} aria-label={t('entries')} data-testid="dict-entries" onKeyDown={(e) => { const x = entries?.find((y) => y.id === selE); if (e.key === 'Delete' && x) void delEntry(x); else rowKeys(e, (entries ?? []).map((y) => y.id), selE, setSelE); }}>
            <table className="ou-table ot-table">
              <thead><tr><th>{t('col.source')}</th><th>{t('col.target')}</th></tr></thead>
              <tbody>{(entries ?? []).map((x) => (
                <tr key={x.id} aria-selected={selE === x.id} onClick={() => setSelE(x.id)} onContextMenu={(e) => { setSelE(x.id); openMenu(e, [{ label: t('delete'), kbd: 'Del', danger: true, run: () => void delEntry(x) }]); }}>
                  <td>{x.source}</td><td>{x.target}</td>
                </tr>
              ))}</tbody>
            </table>
          </div>
        </div>
      )}
      {dlg === 'new' && <NewDictDialog onClose={() => setDlg(null)} onSaved={(id) => { setDlg(null); setSel(id); void loadDicts(); void reloadInfo(); }} src={settings.src} tgt={settings.tgt} />}
      {dlg === 'entry' && d && <PairDialog title={t('addEntry')} onClose={() => setDlg(null)} save={async (s, x) => { const r = await api.dictEntrySave(d.id, s, x); if (!r.added) toast('info', t('entryExists')); await loadEntries(); await loadDicts(); }} />}
      {dlg === 'import' && d && <PathDialog id="dict-in" title={t('importCsv')} label={t('file')} hint={t('dictImportHint')} action={t('import')} kind="csv" onClose={() => setDlg(null)}
        run={async (p) => { const r = await api.dictImport(d.id, p); toast('ok', t('dictImported', { n: fmtNumber(r.added, locale) }), t('dictImportedText', { d: fmtNumber(r.duplicates, locale), s: fmtNumber(r.skipped, locale) })); await loadEntries(); await loadDicts(); return ''; }} />}
      {menuNode}
    </Layout>
  );
}

function NewDictDialog({ onClose, onSaved, src, tgt }: { onClose: () => void; onSaved: (id: number) => void; src: string; tgt: string }) {
  const { t, tErr } = useCtx();
  const [name, setName] = useState('');
  const [s, setS] = useState(src);
  const [g, setG] = useState(tgt);
  const [err, setErr] = useState('');
  const submit = async () => { try { onSaved((await api.dictSave({ name, src: s, tgt: g })).id); } catch (e) { setErr(tErr(e)); } };
  return (
    <Modal id="new-dict" title={t('newDict')} onClose={onClose} onSubmit={() => void submit()}
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button><button className="ou-btn ou-primary" disabled={!name.trim()} data-testid="new-dict-ok">{t('create')}</button></>}>
      <Field label={t('col.name')} error={err}><input className="ou-input" value={name} autoFocus data-testid="dict-name" onChange={(e) => setName(e.target.value)} /></Field>
      <div className="ot-form2">
        <Field label={t('sourceLang')}><LangSelect value={s} onChange={setS} label={t('sourceLang')} exclude={g} /></Field>
        <Field label={t('targetLang')}><LangSelect value={g} onChange={setG} label={t('targetLang')} exclude={s} /></Field>
      </div>
    </Modal>
  );
}

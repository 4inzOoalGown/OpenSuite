import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { api, GROUPS, isDesktop, parseError, type Answer, type DocInfo, type Filters, type Folder, type Group, type Info, type Mode, type Preview, type Progress, type Results, type Span } from './api';
import { AddFolderDialog, Field, FolderFields, folderInput, SendDialog, SettingsDialog, type FolderForm, type Notify } from './dialogs';
import { initialLang, translate, translateError, type Key, type Lang, type Tr } from './i18n';
import { citeText, dayEnd, dayStart, fmtBytes, fmtDate, fmtDay, fmtNumber, pct, segLabel, splitMark, type CiteWords, type Locale } from './model';
import { Confirm, Icon, Toasts, useSplitter, type ConfirmSpec, type Toast } from './ui';

type View = 'search' | 'ask' | 'folders' | 'problems' | 'indexing';
const VIEWS: { v: View; icon: string }[] = [
  { v: 'search', icon: 'search' }, { v: 'ask', icon: 'file' }, { v: 'folders', icon: 'folder' }, { v: 'problems', icon: 'alert' }, { v: 'indexing', icon: 'refresh' },
];
type Target = { doc: number; chunk?: number | null; seg?: number | null } | null;
type Dlg = { k: 'add' } | { k: 'settings' } | { k: 'send'; params: Record<string, unknown>; question: string } | null;

function applyTheme(theme: string) {
  if (theme === 'system') document.documentElement.removeAttribute('data-theme');
  else document.documentElement.setAttribute('data-theme', theme);
}

function Brand() {
  return (
    <div className="oi-brand">
      <svg viewBox="0 0 18 18" aria-hidden="true"><rect x="1.5" y="1.5" width="15" height="15" rx="3" fill="var(--ou-accent)" /><path d="M5 4h5l3 3v7H5z" fill="none" stroke="var(--ou-accent-text)" strokeWidth="1.1" /><circle cx="10" cy="10.5" r="1.8" fill="none" stroke="var(--ou-accent-text)" strokeWidth="1.1" /><path d="m11.3 11.8 1.6 1.6" stroke="var(--ou-accent-text)" strokeWidth="1.1" strokeLinecap="round" /></svg>
      OpenIndex
    </div>
  );
}

function Snip({ s }: { s: Span[] }) {
  return <>{s.map((x, i) => (x.hl ? <mark key={i}>{x.text}</mark> : <span key={i}>{x.text}</span>))}</>;
}

const emptyFilters: Filters = { folders: [], groups: [], from: null, to: null };

export function App() {
  const [lang, setLang] = useState<Lang>(initialLang);
  const [theme, setTheme] = useState(() => localStorage.getItem('openindex.theme') ?? 'system');
  const t = useCallback<Tr>((k, v) => translate(lang, k, v), [lang]);
  const locale: Locale = lang === 'de' ? 'de-CH' : 'en-GB';
  const tErr = useCallback((e: unknown) => translateError(lang, parseError(e), locale), [lang, locale]);
  const words: CiteWords = useMemo(() => ({ page: t('cite.page'), sheet: t('cite.sheet'), slide: t('cite.slide'), line: t('cite.line'), row: t('cite.row'), paragraph: t('cite.paragraph'), whole: t('cite.whole'), chapter: t('cite.chapter'), notes: t('cite.notes'), attachment: t('cite.attachment') }), [t]);
  const capWords: CiteWords = useMemo(() => ({ ...words, page: t('citeCap.page'), sheet: t('citeCap.sheet'), slide: t('citeCap.slide'), line: t('citeCap.line'), row: t('citeCap.row'), chapter: t('citeCap.chapter'), notes: t('citeCap.notes'), attachment: t('citeCap.attachment') }), [t, words]);

  const [view, setView] = useState<View>('search');
  const [info, setInfo] = useState<Info | null>(null);
  const [folders, setFolders] = useState<Folder[]>([]);
  const [status, setStatus] = useState<Progress | null>(null);
  const [problems, setProblems] = useState<{ total: number; documents: DocInfo[] } | null>(null);
  const [q, setQ] = useState('');
  const [mode, setMode] = useState<Mode>(() => (localStorage.getItem('openindex.mode') as Mode) || 'hybrid');
  const [filters, setFilters] = useState<Filters>(emptyFilters);
  const [fromDay, setFromDay] = useState('');
  const [toDay, setToDay] = useState('');
  const [results, setResults] = useState<Results | null>(null);
  const [searching, setSearching] = useState(false);
  const [selIdx, setSelIdx] = useState(0);
  const [target, setTarget] = useState<Target>(null);
  const [preview, setPreview] = useState<Preview | null>(null);
  const [question, setQuestion] = useState('');
  const [generate, setGenerate] = useState(false);
  const [answer, setAnswer] = useState<Answer | null>(null);
  const [asking, setAsking] = useState(false);
  const [selFolder, setSelFolder] = useState<number | null>(null);
  const [folderForm, setFolderForm] = useState<FolderForm | null>(null);
  const [folderErr, setFolderErr] = useState<ReturnType<typeof parseError> | null>(null);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [confirm, setConfirm] = useState<ConfirmSpec | null>(null);
  const [dlg, setDlg] = useState<Dlg>(null);
  const [sideW, sideHandle] = useSplitter(220, 180, 360, 'before', 'openindex.sideWidth');
  const [preW, preHandle] = useSplitter(Math.round(Math.min(640, Math.max(400, window.innerWidth * 0.36))), 300, 1200, 'after', 'openindex.previewWidth');
  const searchRef = useRef<HTMLInputElement>(null);
  const askRef = useRef<HTMLInputElement>(null);
  const markRef = useRef<HTMLElement>(null);
  const wasRunning = useRef(false);
  const lastRun = useRef<number | null>(null);

  const toast = useCallback<Notify>((kind, title, text) => {
    const id = Date.now() + Math.random();
    setToasts((l) => [...l.slice(-2), { id, kind, title, text }]);
    setTimeout(() => setToasts((l) => l.filter((y) => y.id !== id)), kind === 'error' ? 9000 : 5000);
  }, []);
  const fail = useCallback((e: unknown) => toast('error', t('failed'), tErr(e)), [t, tErr, toast]);

  const refresh = useCallback(async () => {
    try {
      const [i, f, p] = await Promise.all([api.info(), api.folders(), api.problems()]);
      setInfo(i); setFolders(f); setProblems(p);
    } catch (e) { fail(e); }
  }, [fail]);

  const searchSeq = useRef(0);
  const runSearch = useCallback(async (text = q, m = mode, f = filters, keep?: number) => {
    const seq = ++searchSeq.current;
    if (!text.trim()) { setResults(null); return; }
    setSearching(true);
    try {
      const r = await api.search(text, m, f);
      if (seq !== searchSeq.current) return;
      setResults(r);
      if (keep !== undefined) { setSelIdx(Math.max(0, r.results.findIndex((x) => x.doc.id === keep))); return; }
      setSelIdx(0);
      const first = r.results[0];
      setTarget(first ? { doc: first.doc.id, chunk: first.passages[0]?.chunk } : null);
    } catch (e) { if (seq === searchSeq.current) fail(e); } finally { if (seq === searchSeq.current) setSearching(false); }
  }, [q, mode, filters, fail]);

  const onStatus = useCallback((p: Progress) => {
    setStatus(p);
    const autoDone = p.auto && !p.running && p.run !== null && p.run !== lastRun.current;
    if (!p.running) lastRun.current = p.run;
    if (autoDone) {
      if (p.state === 'failed') toast('error', t('indexFailed'), p.error ?? '');
      void refresh();
      if (results && q.trim() === results.query.trim()) void runSearch(q, mode, filters, results.results[selIdx]?.doc.id ?? -1);
    } else if (wasRunning.current && !p.running) {
      if (p.state === 'failed') toast('error', t('indexFailed'), p.error ?? '');
      else toast('ok', t('indexFinished'), `${t('count.added')}: ${p.added} · ${t('count.updated')}: ${p.updated} · ${t('count.removed')}: ${p.removed}`);
      void refresh();
      if (q.trim()) void runSearch();
    }
    wasRunning.current = p.running;
  }, [refresh, runSearch, q, mode, filters, results, selIdx, t, toast]);

  useEffect(() => { void refresh(); api.status().then((p) => { wasRunning.current = p.running; if (!p.running) lastRun.current = p.run; setStatus(p); }, fail); }, []);
  useEffect(() => { applyTheme(theme); localStorage.setItem('openindex.theme', theme); }, [theme]);
  useEffect(() => { document.documentElement.lang = lang; localStorage.setItem('openindex.lang', lang); }, [lang]);
  useEffect(() => { localStorage.setItem('openindex.mode', mode); }, [mode]);
  useEffect(() => {
    if (!status?.running) return;
    const h = setInterval(() => { api.status().then(onStatus, () => undefined); }, 400);
    return () => clearInterval(h);
  }, [status?.running, onStatus]);
  const watched = folders.some((f) => f.watch);
  useEffect(() => {
    if (!watched || status?.running) return;
    const h = setInterval(() => { api.status().then(onStatus, () => undefined); }, 3000);
    return () => clearInterval(h);
  }, [watched, status?.running, onStatus]);

  useEffect(() => {
    if (!target) { setPreview(null); return; }
    let live = true;
    api.preview(target.doc, target.seg, target.chunk).then((p) => { if (live) setPreview(p); }, (e) => { if (live) { setPreview(null); fail(e); } });
    return () => { live = false; };
  }, [target]);
  useEffect(() => { markRef.current?.scrollIntoView({ block: 'center' }); }, [preview]);

  const folderKey = JSON.stringify(folders.filter((x) => x.id === selFolder).map((x) => [x.include, x.exclude, x.max_mb, x.hidden, x.watch]));
  useEffect(() => {
    const f = folders.find((x) => x.id === selFolder);
    setFolderErr(null);
    setFolderForm(f ? { include: f.include.join('\n'), exclude: f.exclude.join('\n'), max_mb: String(f.max_mb), hidden: f.hidden, watch: f.watch } : null);
  }, [selFolder, folderKey]);

  const startIndex = useCallback(async (folder?: number) => {
    try {
      const p = await api.indexStart(folder);
      wasRunning.current = true;
      onStatus(p);
    } catch (e) { fail(e); }
  }, [fail, onStatus]);

  const control = async (fn: () => Promise<Progress>) => { try { setStatus(await fn()); } catch (e) { fail(e); } };

  const setFilter = (f: Filters) => { setFilters(f); if (q.trim()) void runSearch(q, mode, f); };
  const toggleGroup = (g: Group) => setFilter({ ...filters, groups: filters.groups.includes(g) ? filters.groups.filter((x) => x !== g) : [...filters.groups, g] });
  const filtersActive = filters.groups.length > 0 || filters.folders.length > 0 || filters.from != null || filters.to != null;

  const doAsk = async (confirmFp?: string, text = question) => {
    if (!text.trim()) return;
    setAsking(true);
    try {
      setAnswer(await api.ask(text, filters, generate, confirmFp));
    } catch (e) {
      const err = parseError(e);
      if (err.code === 'confirm_required') setDlg({ k: 'send', params: err.params, question: text });
      else fail(err);
    } finally { setAsking(false); }
  };

  const go = (v: View) => { setView(v); if (v === 'search') setTimeout(() => searchRef.current?.focus()); if (v === 'ask') setTimeout(() => askRef.current?.focus()); };

  const removeFolder = (f: Folder) => setConfirm({
    title: t('removeTitle', { p: f.path }), body: t('removeBody', { n: fmtNumber(f.counts.docs, locale) }), action: t('removeFolder'), danger: true,
    run: async () => {
      try {
        const r = await api.removeFolder(f.id);
        toast('ok', t('removed', { n: r.documents }));
        setSelFolder(null);
        setTarget(null);
        await refresh();
        if (q.trim()) await runSearch();
      } catch (e) { fail(e); }
    },
  });

  const saveFolder = async () => {
    if (!folderForm || selFolder == null) return;
    try {
      await api.updateFolder({ id: selFolder, ...folderInput(folderForm) });
      setFolderErr(null);
      toast('ok', t(folderForm.watch ? 'folderSavedWatch' : 'folderSaved'));
      await refresh();
      setTimeout(() => void refresh(), 1500);
    } catch (e) { setFolderErr(parseError(e)); }
  };

  const list = results?.results ?? [];
  const select = (i: number) => {
    const r = list[i];
    if (!r) return;
    setSelIdx(i);
    setTarget({ doc: r.doc.id, chunk: r.passages[0]?.chunk });
    document.querySelector(`[data-result="${i}"]`)?.scrollIntoView({ block: 'nearest' });
  };

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const tag = (e.target as HTMLElement)?.tagName;
      const typing = tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT';
      if (document.querySelector('dialog[open]')) return;
      if ((e.ctrlKey || e.metaKey) && (e.key === 'k' || e.key === 'f')) { e.preventDefault(); go('search'); return; }
      if ((e.ctrlKey || e.metaKey) && /^[1-5]$/.test(e.key)) { e.preventDefault(); go(VIEWS[Number(e.key) - 1].v); return; }
      if (e.key === 'F5') { e.preventDefault(); if (!status?.running) void startIndex(); return; }
      if (preview && (e.key === 'PageDown' || e.key === 'PageUp') && !typing) {
        const i = preview.segments.findIndex((s) => s.n === preview.seg);
        const n = preview.segments[i + (e.key === 'PageDown' ? 1 : -1)];
        if (n) { e.preventDefault(); setTarget({ doc: preview.doc.id, seg: n.n }); }
        return;
      }
      if (view === 'search' && (e.key === 'ArrowDown' || e.key === 'ArrowUp') && (!typing || e.target === searchRef.current) && list.length) {
        e.preventDefault();
        select(Math.max(0, Math.min(list.length - 1, selIdx + (e.key === 'ArrowDown' ? 1 : -1))));
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  });

  const count = (v: View) => v === 'folders' ? folders.length : v === 'problems' ? problems?.total ?? 0 : v === 'search' ? results?.total_docs ?? null : null;
  const running = status?.running ?? false;
  const groupName = (g: string) => t(`group.${g}` as Key);
  const statusName = (s: string) => t(`status.${s}` as Key);
  const watchFail = (f: Folder) => (f.watch && (f.watch_state === 'limit' || f.watch_state === 'failed') ? f.watch_state : null);
  const empty = info != null && info.counts.docs === 0 && folders.length === 0;

  const head = (title: string, sub?: string, extra?: React.ReactNode) => (
    <div className="oi-head">
      <div className="oi-head-text"><b>{title}</b>{sub && <span>{sub}</span>}</div>
      {extra}
    </div>
  );

  let main: React.ReactNode = null;
  if (view === 'search') {
    main = (
      <>
        {head(results ? t('resultsHead', { n: fmtNumber(results.total_docs, locale) }) : t('view.search'),
          results ? t('resultsSub', { k: results.keyword_hits, s: results.semantic_hits, ms: results.took_ms }) : t(`modeHelp.${mode}` as Key))}
        <div className="ou-panel-body oi-scroll" aria-label={t('view.search')}>
          {empty ? (
            <div className="ou-empty"><Icon name="folder" /><b>{t('emptyIndex')}</b><span>{t('emptyIndexHint')}</span>
              <div className="oi-row"><button className="ou-btn ou-primary" onClick={() => setDlg({ k: 'add' })}><Icon name="plus" />{t('addFolder')}</button></div></div>
          ) : searching && !results ? <div className="ou-empty"><span className="ou-spinner" /></div>
            : !results ? <div className="ou-empty"><Icon name="search" /><b>{t('noQuery')}</b><span>{t(`modeHelp.${mode}` as Key)}</span></div>
            : !list.length ? <div className="ou-empty"><Icon name="search" /><b>{t('noResults')}</b><span>{t('noResultsHint')}</span></div>
            : (
              <ol className="oi-results" role="listbox" aria-label={t('view.search')}>
                {list.map((r, i) => (
                  <li key={r.doc.id} data-result={i} role="option" aria-selected={i === selIdx} className={i === selIdx ? 'oi-sel' : undefined} onClick={() => select(i)}>
                    <div className="oi-rhead">
                      <span className={`oi-fmt oi-g-${r.doc.group}`}>{r.doc.format.toUpperCase()}</span>
                      <b className="oi-ellipsis" title={r.doc.path}>{r.doc.title || r.doc.rel.split('/').pop()}</b>
                      <span className="oi-muted oi-nowrap">{fmtDay(r.doc.mtime, locale)}</span>
                    </div>
                    <div className="oi-rpath ou-mono oi-ellipsis" title={r.doc.path}>{r.doc.path}</div>
                    {r.passages.map((p) => (
                      <button key={p.chunk} className={`oi-passage${target?.chunk === p.chunk ? ' oi-on' : ''}`} onClick={(e) => { e.stopPropagation(); setSelIdx(i); setTarget({ doc: r.doc.id, chunk: p.chunk }); }}
                        title={[p.keyword_rank != null ? t('rankKeyword', { n: p.keyword_rank + 1 }) : '', p.semantic_rank != null ? t('rankSemantic', { n: p.semantic_rank + 1 }) : ''].filter(Boolean).join(' · ')}>
                        <span className="oi-cite">{citeText(p.cite, words)}</span>
                        <span className="oi-snip"><Snip s={p.snippet} /></span>
                      </button>
                    ))}
                    {r.more > 0 && <span className="oi-more">{t('morePassages', { n: r.more })}</span>}
                  </li>
                ))}
              </ol>
            )}
        </div>
      </>
    );
  } else if (view === 'ask') {
    const gen = info?.generation;
    const genOk = !!gen?.enabled && !!gen.endpoint;
    main = (
      <>
        <form className="oi-askbar" onSubmit={(e) => { e.preventDefault(); void doAsk(undefined, askRef.current?.value ?? question); }}>
          <input ref={askRef} className="ou-input" aria-label={t('view.ask')} placeholder={t('askPlaceholder')} value={question} onChange={(e) => setQuestion(e.target.value)} spellCheck={false} />
          <button type="submit" className="ou-btn ou-primary" disabled={!question.trim() || asking}>{asking ? <span className="ou-spinner" /> : <Icon name="search" />}{t('ask')}</button>
        </form>
        <label className={`oi-check oi-genopt${genOk ? '' : ' oi-disabled'}`} title={genOk ? gen?.endpoint : t('generateOff')}>
          <input type="checkbox" data-testid="generate" disabled={!genOk} checked={genOk && generate} onChange={(e) => setGenerate(e.target.checked)} />
          {genOk ? t('generate') : t('generateOff')}
        </label>
        <div className="ou-panel-body oi-scroll oi-answer">
          {!answer ? <p className="oi-side-note oi-pad">{t('askHint')}</p> : (
            <>
              {answer.generated && (
                <section className="oi-box oi-gen" data-testid="generated">
                  <div className="oi-boxhead"><b>{t('generatedTitle')}</b><span className="ou-badge ou-warn">{t('generatedBadge', { m: answer.generated.model || answer.generated.endpoint })}</span></div>
                  <p className="oi-gentext">{answer.generated.text}</p>
                  <p className="oi-muted oi-small-text">{t('generatedWarn')} {t('sentInfo', { n: answer.generated.sent.length, c: fmtNumber(answer.generated.sent_chars, locale), e: answer.generated.endpoint })}</p>
                </section>
              )}
              <section className="oi-box" data-testid="extract">
                <div className="oi-boxhead"><b>{t('extractTitle')}</b><span className="ou-badge ou-info">{t('extractBadge')}</span></div>
                {answer.extract.length ? (
                  <ul className="oi-extract">{answer.extract.map((s, i) => {
                    const src = answer.passages[s.n - 1];
                    return <li key={i}>“{s.text}” <button className="oi-ref" onClick={() => setTarget({ doc: src.doc.id, chunk: src.passage.chunk })}>[{s.n}]</button></li>;
                  })}</ul>
                ) : <p className="oi-muted">{answer.passages.length ? t('extractNone') : t('noSources')}</p>}
              </section>
              {answer.passages.length > 0 && <h4 className="oi-h4">{t('sources')}</h4>}
              <ol className="oi-sources">
                {answer.passages.map((p) => (
                  <li key={p.passage.chunk}>
                    <button className={`oi-passage${target?.chunk === p.passage.chunk ? ' oi-on' : ''}`} onClick={() => setTarget({ doc: p.doc.id, chunk: p.passage.chunk })}>
                      <span className="oi-cite">[{p.n}] {p.doc.rel} · {citeText(p.passage.cite, words)}</span>
                      <span className="oi-snip"><Snip s={p.passage.snippet} /></span>
                    </button>
                  </li>
                ))}
              </ol>
            </>
          )}
        </div>
      </>
    );
  } else if (view === 'folders') {
    main = (
      <>
        {head(t('view.folders'), info ? t('sbDocs', { n: fmtNumber(info.counts.indexed, locale) }) : undefined,
          <><button className="ou-btn" onClick={() => setDlg({ k: 'add' })}><Icon name="plus" />{t('addFolder')}</button></>)}
        <div className="ou-panel-body oi-scroll">
          {!folders.length ? <div className="ou-empty"><Icon name="folder" /><b>{t('emptyIndex')}</b><span>{t('emptyIndexHint')}</span></div> : (
            <table className="ou-table oi-folders">
              <thead><tr><th>{t('col.path')}</th><th className="ou-num">{t('col.docs')}</th><th className="ou-num">{t('col.problems')}</th><th className="ou-num">{t('col.size')}</th><th>{t('col.lastIndexed')}</th><th>{t('col.status')}</th></tr></thead>
              <tbody>{folders.map((f) => (
                <tr key={f.id} aria-selected={f.id === selFolder} onClick={() => setSelFolder(f.id)} data-folder={f.id}>
                  <td className="ou-mono oi-ellipsis" title={f.path}>{f.path}</td>
                  <td className="ou-num">{fmtNumber(f.counts.indexed, locale)}</td>
                  <td className="ou-num">{f.counts.problems ? <button className="oi-link" onClick={() => go('problems')}>{fmtNumber(f.counts.problems, locale)}</button> : 0}</td>
                  <td className="ou-num">{fmtBytes(f.counts.bytes, locale)}</td>
                  <td>{f.indexed_at ? fmtDate(f.indexed_at, locale) : <span className="oi-muted">{t('never')}</span>}</td>
                  <td>{watchFail(f) ? null : f.available ? <span className="ou-badge ou-ok">{t('available')}</span> : <span className="ou-badge ou-warn">{t('unavailable')}</span>}{watchFail(f) && <span className="ou-badge ou-warn" title={t(`watch.${watchFail(f)}` as Key)}>{t('watchFailed')}</span>}</td>
                </tr>
              ))}</tbody>
            </table>
          )}
        </div>
      </>
    );
  } else if (view === 'problems') {
    const docs = problems?.documents ?? [];
    main = (
      <>
        {head(t('problemsHead', { n: fmtNumber(problems?.total ?? 0, locale) }), t('problemsNote'))}
        <div className="ou-panel-body oi-scroll">
          {!docs.length ? <div className="ou-empty"><Icon name="check" /><b>{t('problemsNone')}</b></div> : (
            <table className="ou-table oi-problems">
              <thead><tr><th className="oi-c-status">{t('col.status')}</th><th>{t('col.file')}</th><th>{t('col.reason')}</th><th className="ou-num oi-c-size">{t('col.size')}</th></tr></thead>
              <tbody>{docs.map((d) => (
                <tr key={d.id} data-status={d.status}>
                  <td><span className={`ou-badge ${d.status === 'unsupported' || d.status === 'no_text' ? 'ou-info' : 'ou-warn'}`}>{statusName(d.status)}</span></td>
                  <td className="ou-mono oi-ellipsis" title={d.path}>{d.rel || d.path}</td>
                  <td className="oi-ellipsis" title={d.detail ?? ''}>{d.detail}</td>
                  <td className="ou-num">{d.size ? fmtBytes(d.size, locale) : '–'}</td>
                </tr>
              ))}</tbody>
            </table>
          )}
        </div>
      </>
    );
  } else {
    const p = status;
    main = (
      <>
        {head(t('view.indexing'), p ? t(`state.${p.state}` as Key) : undefined)}
        <div className="ou-panel-body oi-scroll oi-pad-body">
          {p && (
            <div className="oi-progress-block" data-state={p.state}>
              <div className="oi-row">
                <b className="oi-state">{t(`state.${p.state}` as Key)}</b>
                {p.auto && <span className="oi-muted" data-testid="auto-run">{t('autoRun')}</span>}
                {p.total > 0 && <span className="oi-muted">{t('progressOf', { d: fmtNumber(p.done, locale), t: fmtNumber(p.total, locale) })}</span>}
                <span className="ou-grow" />
                {p.running && p.state !== 'paused' && <button className="ou-btn" onClick={() => void control(api.pause)}><Icon name="stop" />{t('pause')}</button>}
                {p.running && p.state === 'paused' && <button className="ou-btn" onClick={() => void control(api.resume)}><Icon name="play" />{t('resume')}</button>}
                {p.running && <button className="ou-btn ou-danger" onClick={() => void control(api.cancel)}><Icon name="x" />{t('cancel')}</button>}
                {!p.running && <button className="ou-btn ou-primary" onClick={() => void startIndex()} disabled={!folders.length}><Icon name="refresh" />{t('indexNow')}</button>}
              </div>
              <div className="ou-progress" role="progressbar" aria-valuenow={pct(p.done, p.total)} aria-valuemin={0} aria-valuemax={100}><span style={{ width: `${p.running ? pct(p.done, p.total) : p.total ? 100 : 0}%` }} /></div>
              {p.state === 'interrupted' && <p className="ou-inline-msg ou-warn">{t('interruptedNote')}</p>}
              {p.error && <p className="ou-inline-msg ou-error">{p.error}</p>}
              <div className="ou-props oi-props">
                {p.current && <><span className="ou-key">{t('currentFile')}</span><span className="ou-val ou-mono">{p.current}</span></>}
                {p.started && <><span className="ou-key">{t('startedAt')}</span><span className="ou-val">{fmtDate(p.started, locale)}</span></>}
                {p.finished && <><span className="ou-key">{t('finishedAt')}</span><span className="ou-val">{fmtDate(p.finished, locale)}</span></>}
                {(['added', 'updated', 'renamed', 'removed', 'unchanged', 'failed', 'excluded'] as const).map((k) => (
                  <span key={k} className="oi-contents"><span className="ou-key">{t(`count.${k}` as Key)}</span><span className="ou-val ou-num" data-count={k}>{fmtNumber(p[k], locale)}</span></span>
                ))}
              </div>
              {p.folder_errors.length > 0 && (
                <>
                  <h4 className="oi-h4">{t('folderErrors')}</h4>
                  <ul className="oi-errors">{p.folder_errors.map((e) => <li key={e.path}><span className="ou-mono">{e.path}</span><span>{e.detail}</span></li>)}</ul>
                </>
              )}
              <p className="oi-side-note">{t('indexingHelp')}</p>
            </div>
          )}
        </div>
      </>
    );
  }

  let side: React.ReactNode;
  if (view === 'folders') {
    const f = folders.find((x) => x.id === selFolder);
    side = f && folderForm ? (
      <div className="oi-details-body">
        <div className="oi-dhead"><b className="ou-mono" title={f.path}>{f.path}</b></div>
        <div className="oi-actions">
          <button className="ou-btn" disabled={running} onClick={() => void startIndex(f.id)}><Icon name="refresh" />{t('indexFolder')}</button>
          <button className="ou-btn ou-danger" onClick={() => removeFolder(f)}><Icon name="trash" />{t('removeFolder')}</button>
        </div>
        {watchFail(f) && <p className="ou-inline-msg ou-warn oi-watch-msg" role="status" title={f.watch_error ?? undefined} data-testid="watch-fail">{t(`watch.${watchFail(f)}` as Key)}</p>}
        <form className="oi-form" onSubmit={(e) => { e.preventDefault(); void saveFolder(); }}>
          <FolderFields f={folderForm} set={setFolderForm} err={folderErr} tErr={tErr} t={t} />
          {folderErr && !['include', 'exclude', 'max_mb'].includes(String(folderErr.params.field ?? '')) && <p className="ou-inline-msg ou-error oi-wide">{tErr(folderErr)}</p>}
          <div className="oi-wide"><button type="submit" className="ou-btn ou-primary">{t('save')}</button></div>
        </form>
        <div className="ou-props oi-props">
          <span className="ou-key">{t('col.docs')}</span><span className="ou-val">{fmtNumber(f.counts.indexed, locale)}</span>
          <span className="ou-key">{t('col.problems')}</span><span className="ou-val">{fmtNumber(f.counts.problems, locale)}</span>
          <span className="ou-key">{t('col.size')}</span><span className="ou-val">{fmtBytes(f.counts.bytes, locale)}</span>
          <span className="ou-key">{t('col.lastIndexed')}</span><span className="ou-val">{f.indexed_at ? fmtDate(f.indexed_at, locale) : t('never')}</span>
          <span className="ou-key">{t('watch')}</span><span className="ou-val" data-testid="watch-state">{!f.watch ? t('watchOff') : watchFail(f) ? t('watchFailed') : f.watch_state === 'active' ? t('watchActive') : t('watchWaiting')}</span>
        </div>
      </div>
    ) : <p className="oi-side-note oi-pad">{t('selectFolder')}</p>;
  } else if (preview) {
    const d = preview.doc;
    const [a, m, b] = splitMark(preview.text, preview.mark);
    const idx = preview.segments.findIndex((s) => s.n === preview.seg);
    side = (
      <div className="oi-preview">
        <div className="oi-details-body oi-prehead">
          <div className="oi-dhead"><span className={`oi-fmt oi-g-${d.group}`}>{d.format.toUpperCase()}</span><b title={d.path}>{d.title || d.rel.split('/').pop()}</b></div>
          <div className="oi-rpath ou-mono" title={d.path}>{d.path}</div>
          <div className="oi-actions">
            {preview.segments.length > 1 && (
              <>
                <button className="ou-icon-btn oi-prev" aria-label={t('prevSeg')} title={`${t('prevSeg')} (PgUp)`} disabled={idx <= 0} onClick={() => setTarget({ doc: d.id, seg: preview.segments[idx - 1].n })}><Icon name="chev" /></button>
                <select className="ou-select oi-segsel" aria-label={t('segment')} value={preview.seg} onChange={(e) => setTarget({ doc: d.id, seg: Number(e.target.value) })}>
                  {preview.segments.map((s) => <option key={s.n} value={s.n}>{segLabel(s.kind, s.label, s.n, s.base, capWords)}</option>)}
                </select>
                <button className="ou-icon-btn" aria-label={t('nextSeg')} title={`${t('nextSeg')} (PgDn)`} disabled={idx >= preview.segments.length - 1} onClick={() => setTarget({ doc: d.id, seg: preview.segments[idx + 1].n })}><Icon name="chev" /></button>
              </>
            )}
            <span className="ou-grow" />
            <button className="ou-btn" disabled={!isDesktop()} title={isDesktop() ? undefined : t('desktopOnly')} onClick={() => void api.openDocument(d.id, false).catch(fail)}><Icon name="open" />{t('openApp')}</button>
            <button className="ou-icon-btn" aria-label={t('showFolder')} title={isDesktop() ? t('showFolder') : t('desktopOnly')} disabled={!isDesktop()} onClick={() => void api.openDocument(d.id, true).catch(fail)}><Icon name="folder" /></button>
          </div>
          {preview.cite && <div className="oi-citeline" data-testid="preview-cite">{citeText(preview.cite, words)}</div>}
        </div>
        <div className="oi-pretext-wrap">
          {d.format === 'pdf' && <p className="oi-note">{t('previewPdfNote')}</p>}
          {preview.truncated && <p className="oi-note">{t('truncated')}</p>}
          {preview.text ? <pre className="oi-pretext" data-testid="preview-text">{a}{m && <mark ref={markRef}>{m}</mark>}{b}</pre> : <p className="oi-side-note oi-pad">{t('emptySeg')}</p>}
        </div>
        <div className="ou-props oi-props oi-docprops">
          <span className="ou-key">{t('field.modified')}</span><span className="ou-val">{fmtDate(d.mtime, locale)}</span>
          <span className="ou-key">{t('field.size')}</span><span className="ou-val">{fmtBytes(d.size, locale)}</span>
          <span className="ou-key">{t('field.lang')}</span><span className="ou-val">{d.lang ? t(`lang.${d.lang}` as Key) : '–'}</span>
          {d.detail && <><span className="ou-key">{t('col.reason')}</span><span className="ou-val">{d.detail}</span></>}
        </div>
      </div>
    );
  } else {
    side = <p className="oi-side-note oi-pad">{t('selectResult')}</p>;
  }

  const gen = info?.generation;
  return (
    <div className="ou-app oi-app">
      <div className="ou-toolbar oi-toolbar" role="toolbar" aria-label="OpenIndex">
        <Brand />
        <span className="ou-sep" />
        <form className="oi-searchform" onSubmit={(e) => { e.preventDefault(); setView('search'); void runSearch(searchRef.current?.value ?? q); }}>
          <div className="ou-search oi-search">
            <Icon name="search" />
            <input ref={searchRef} className="ou-input" type="search" aria-label={t('search')} placeholder={t('searchPlaceholder')} value={q} spellCheck={false}
              onChange={(e) => setQ(e.target.value)} onKeyDown={(e) => { if (e.key === 'Escape') { searchSeq.current++; setSearching(false); setQ(''); setResults(null); } }} />
            <kbd>Ctrl K</kbd>
          </div>
          <div className="oi-seg" role="radiogroup" aria-label={t('mode')}>
            {(['hybrid', 'keyword', 'semantic'] as Mode[]).map((m) => (
              <button key={m} type="button" role="radio" aria-checked={mode === m} title={t(`modeHelp.${m}` as Key)} className={mode === m ? 'oi-on' : undefined}
                onClick={() => { setMode(m); if (q.trim()) { setView('search'); void runSearch(q, m); } }}>{t(`mode.${m}` as Key)}</button>
            ))}
          </div>
        </form>
        <span className="ou-sep" />
        <button className="ou-btn" title={`${t('indexNow')} (F5)`} aria-label={t('indexNow')} disabled={running || !folders.length} onClick={() => void startIndex()}><Icon name="refresh" /><span>{t('indexNow')}</span></button>
        {running && (status?.state === 'paused'
          ? <button className="ou-btn" aria-label={t('resume')} onClick={() => void control(api.resume)}><Icon name="play" /><span>{t('resume')}</span></button>
          : <button className="ou-btn" aria-label={t('pause')} onClick={() => void control(api.pause)}><Icon name="stop" /><span>{t('pause')}</span></button>)}
        <span className="ou-grow" />
        <button className="ou-btn" aria-label={t('addFolder')} onClick={() => setDlg({ k: 'add' })}><Icon name="plus" /><span>{t('addFolder')}</span></button>
        <button className="ou-icon-btn" aria-label={t('settings')} title={t('settings')} onClick={() => setDlg({ k: 'settings' })}><Icon name="gear" /></button>
      </div>
      <div className="ou-workspace">
        <aside className="ou-panel ou-side" style={{ flex: `0 0 ${sideW}px` }}>
          <div className="ou-panel-body">
            <nav className="ou-nav" aria-label={t('navigation')}>
              <h4>{t('nav.find')}</h4>
              {VIEWS.slice(0, 2).map((n, i) => (
                <button key={n.v} aria-current={view === n.v ? 'page' : undefined} onClick={() => go(n.v)} title={`Ctrl+${i + 1}`}>
                  <Icon name={n.icon} /><span className="ou-trunc">{t(`view.${n.v}` as Key)}</span>
                  {count(n.v) != null && <span className="ou-count">{fmtNumber(count(n.v) ?? 0, locale)}</span>}
                </button>
              ))}
              <h4>{t('nav.index')}</h4>
              {VIEWS.slice(2).map((n, i) => (
                <button key={n.v} aria-current={view === n.v ? 'page' : undefined} onClick={() => go(n.v)} title={`Ctrl+${i + 3}`}>
                  <Icon name={n.icon} /><span className="ou-trunc">{t(`view.${n.v}` as Key)}</span>
                  {n.v === 'indexing' && running ? <span className="ou-spinner oi-navspin" /> : count(n.v) != null && <span className="ou-count">{fmtNumber(count(n.v) ?? 0, locale)}</span>}
                </button>
              ))}
            </nav>
            {(view === 'search' || view === 'ask') && (
              <div className="oi-filters" aria-label={t('nav.filters')}>
                <h4>{t('nav.filters')}</h4>
                {GROUPS.map((g) => (
                  <label key={g} className="oi-check"><input type="checkbox" checked={filters.groups.includes(g)} onChange={() => toggleGroup(g)} />{groupName(g)}</label>
                ))}
                <Field label={t('filterFolder')}>
                  <select className="ou-select" aria-label={t('filterFolder')} value={filters.folders[0] ?? ''} onChange={(e) => setFilter({ ...filters, folders: e.target.value ? [Number(e.target.value)] : [] })}>
                    <option value="">{t('allFolders')}</option>
                    {folders.map((f) => <option key={f.id} value={f.id}>{f.path.split(/[\\/]/).filter(Boolean).pop() ?? f.path}</option>)}
                  </select>
                </Field>
                <Field label={t('modifiedFrom')}>
                  <input className="ou-input" type="date" aria-label={t('modifiedFrom')} value={fromDay} onChange={(e) => { setFromDay(e.target.value); setFilter({ ...filters, from: dayStart(e.target.value) }); }} />
                </Field>
                <Field label={t('modifiedTo')}>
                  <input className="ou-input" type="date" aria-label={t('modifiedTo')} value={toDay} onChange={(e) => { setToDay(e.target.value); setFilter({ ...filters, to: dayEnd(e.target.value) }); }} />
                </Field>
                {filtersActive && <button className="ou-btn oi-small" onClick={() => { setFromDay(''); setToDay(''); setFilter(emptyFilters); }}>{t('clearFilters')}</button>}
              </div>
            )}
          </div>
        </aside>
        <div {...sideHandle} aria-label={t('resizeNav')} />
        <main className="ou-panel oi-main">
          {main}
          <Toasts items={toasts} dismiss={(id) => setToasts((l) => l.filter((x) => x.id !== id))} closeLabel={t('close')} />
        </main>
        <div {...preHandle} aria-label={t('resizePreview')} />
        <aside className="ou-panel oi-side-r" style={{ flex: `0 0 ${preW}px` }} aria-label={view === 'folders' ? t('folderSettings') : t('preview')}>
          <div className="ou-panel-head">{view === 'folders' ? t('folderSettings') : t('preview')}</div>
          <div className="ou-panel-body oi-side-scroll">{side}</div>
        </aside>
      </div>
      <footer className="ou-statusbar">
        <span className="oi-sb-item">{info ? t('sbDocs', { n: fmtNumber(info.counts.indexed, locale) }) : ''}</span>
        {info && <span className="oi-sb-item">{t('sbPassages', { n: fmtNumber(info.counts.chunks, locale) })}</span>}
        {running && <span className="oi-sb-item oi-sb-run"><span className="ou-dot ou-info" />{status?.state === 'paused' ? t('sbPaused') : t('sbIndexing', { d: fmtNumber(status?.done ?? 0, locale), t: fmtNumber(status?.total ?? 0, locale) })}</span>}
        <span className="ou-grow" />
        <span className="oi-sb-item" title={info ? t('similarityBody', { m: info.embedding.method, d: info.embedding.dims }) : ''}>{t('sbMethod')}</span>
        <span className="oi-sb-item" data-testid="sb-net">{gen?.enabled && gen.endpoint ? t(gen.loopback ? 'sbNetLocal' : 'sbNetRemote', { h: gen.endpoint }) : t('sbNetOff')}</span>
        {info && <span className="oi-sb-path" title={`${info.index_file} — ${t('indexWarning')}`}>{t('sbIndex', { s: `${fmtBytes(info.index_bytes, locale)} · ${info.data}` })}</span>}
      </footer>
      {dlg?.k === 'add' && <AddFolderDialog t={t} tErr={tErr} onClose={() => setDlg(null)} onAdded={(id) => { setDlg(null); toast('ok', t('folderAdded')); setSelFolder(id); void refresh().then(() => startIndex(id)); }} />}
      {dlg?.k === 'settings' && <SettingsDialog t={t} tErr={tErr} lang={lang} setLang={setLang} theme={theme} setTheme={setTheme} info={info} locale={locale} toast={toast}
        onClose={() => setDlg(null)} onSaved={() => { setDlg(null); toast('ok', t('settingsSaved')); void refresh(); }} />}
      {dlg?.k === 'send' && <SendDialog t={t} locale={locale} params={dlg.params} onClose={() => { setDlg(null); toast('info', t('sendCancelled')); }}
        onSend={() => { const fp = String(dlg.params.fingerprint ?? ''); const qq = dlg.question; setDlg(null); void doAsk(fp, qq); }} />}
      <Confirm spec={confirm} cancelLabel={t('cancel')} onClose={() => setConfirm(null)} />
    </div>
  );
}

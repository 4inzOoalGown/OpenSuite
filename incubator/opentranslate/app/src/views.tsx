import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { api, onProgress, parseError, type BatchRow, type DocFull, type DocRow, type EngineId, type QualityCounts, type Seg, type SegStatus, type TextResult } from './api';
import type { Key } from './i18n';
import { baseName, canJoin, counts, filterSegs, fmtBytes, fmtDate, fmtNumber, fmtPercent, linesToPaths, renderParts, SEG_FILTERS, splitPoints, type SegFilter } from './model';
import { QualityPanel, SplitDialog } from './quality';
import { SegEditor, SegTable, segMenu, type StructOps } from './segments';
import { Icon } from './ui';
import { copyText, Empty, engineName, Field, isCloud, langName, Layout, Modal, pasteText, PathInput, rowKeys, useCtx, useMenu } from './widgets';

function useCloudConsent() {
  const { t, ask, engines, settings, locale } = useCtx();
  return useCallback(async (engine: EngineId, chars: number) => {
    if (!isCloud(engine)) return true;
    const host = engines.find((e) => e.id === engine)?.host ?? '';
    return ask({
      title: t('cloudTitle', { engine: engineName(t, engine) }), action: t('sendOnline'), testid: 'cloud-notice',
      body: (
        <div className="ot-cloud">
          <p className="ou-inline-msg ou-warn"><Icon name="alert" />{t('cloudText', { host, n: fmtNumber(chars, locale) })}</p>
          <p className="ot-dlg-text">{t('cloudPair', { src: settings.src, tgt: settings.tgt })}</p>
          <p className="ot-dlg-text ot-muted">{t('cloudNoLog')}</p>
        </div>
      ),
    });
  }, [ask, engines, locale, settings.src, settings.tgt, t]);
}

async function withConfirm<T>(run: (confirm: string | null) => Promise<T>, confirm: (p: Record<string, unknown>) => Promise<boolean>): Promise<T | null> {
  try {
    return await run(null);
  } catch (e) {
    const err = parseError(e);
    if (err.code !== 'confirm_required') throw err;
    if (!(await confirm(err.params))) return null;
    return run(String(err.params.fingerprint));
  }
}

function useConfirmDocs() {
  const { t, ask, locale } = useCtx();
  return useCallback((p: Record<string, unknown>) => ask({
    title: t('cloudTitle', { engine: engineName(t, String(p.engine)) }), action: t('sendOnline'), testid: 'cloud-confirm',
    body: (
      <div className="ot-cloud">
        <p className="ou-inline-msg ou-warn"><Icon name="alert" />{t('cloudDocText', { host: String(p.host ?? '') })}</p>
        <div className="ot-kv">
          {p.name != null && <><span>{t('document')}</span><b>{String(p.name)}</b></>}
          {p.files != null && <><span>{t('files')}</span><b>{fmtNumber(Number(p.files), locale)}</b></>}
          {p.segments != null && <><span>{t('segmentsToSend')}</span><b>{fmtNumber(Number(p.segments), locale)}</b></>}
          <span>{t('chars')}</span><b data-testid="cloud-chars">{fmtNumber(Number(p.chars ?? 0), locale)}</b>
          <span>{t('server')}</span><b className="ou-mono">{String(p.host ?? '')}</b>
        </div>
        <p className="ot-dlg-text ot-muted">{t('cloudConfirmOnce')}</p>
      </div>
    ),
  }), [ask, locale, t]);
}

export function TranslateView() {
  const { t, settings, toast, fail, setCounts, reloadInfo, pending, clearPending, locale } = useCtx();
  const [text, setText] = useState('');
  const [res, setRes] = useState<(TextResult & { source: string; src: string; tgt: string }) | null>(null);
  const [sel, setSel] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);
  const [openMenu, menuNode] = useMenu();
  const srcRef = useRef<HTMLTextAreaElement>(null);
  const edRef = useRef<HTMLTextAreaElement>(null);
  const tableRef = useRef<HTMLDivElement>(null);
  const consent = useCloudConsent();
  const langNameFor = useLangName();

  useEffect(() => {
    if (pending?.view !== 'translate') return;
    clearPending();
    api.historyItem(pending.id).then((h) => {
      setText(h.item.source);
      setRes({ segments: h.segments, target: h.item.target, engine: h.item.engine as EngineId, history_id: h.item.id, translated: h.item.translated, ms: 0, source: h.item.source, src: h.item.src, tgt: h.item.tgt });
      setSel(h.segments[0]?.n ?? null);
    }).catch(fail);
  }, [pending, clearPending, fail]);

  useEffect(() => {
    if (!res) { setCounts(null); return; }
    const c = counts(res.segments);
    setCounts({ total: c.total, done: c.translated + c.approved + c.draft, approved: c.approved, issues: c.issues });
  }, [res, setCounts]);
  useEffect(() => () => setCounts(null), [setCounts]);

  const run = async () => {
    if (!text.trim() || busy) return;
    const engine = settings.engine;
    if (!(await consent(engine, text.length))) return;
    setBusy(true);
    try {
      const r = await api.translate(text, settings.src, settings.tgt, engine, isCloud(engine));
      setRes({ ...r, source: text, src: settings.src, tgt: settings.tgt });
      setSel(r.segments[0]?.n ?? null);
      const open = r.segments.length - r.translated;
      if (open > 0) toast('warn', t('someUntranslated', { n: open }), engine === 'builtin' ? t('builtinHint') : undefined);
      void reloadInfo();
    } catch (e) { fail(e); } finally { setBusy(false); }
  };
  const copy = async () => {
    if (!res) return;
    try { await copyText(res.target); toast('ok', t('copied')); } catch (e) { fail(e); }
  };
  const paste = async () => {
    try { const s = await pasteText(); setText(s); srcRef.current?.focus(); } catch { toast('info', t('pasteBlocked')); srcRef.current?.focus(); }
  };
  const saveSeg = async (n: number, target: string, status: SegStatus) => {
    if (!res?.history_id) return false;
    const r = await api.updateHistory(res.history_id, [{ n, target, status }]);
    setRes({ ...res, segments: r.segments, target: r.target, translated: r.translated });
    if (status === 'approved') void reloadInfo();
    return true;
  };
  const act = (s: Seg) => (a: SegStatus | 'copySource' | 'clear' | 'copySrcClip' | 'copyTgtClip') => {
    if (a === 'copySrcClip') void copyText(s.source).catch(fail);
    else if (a === 'copyTgtClip') void copyText(s.target).catch(fail);
    else if (a === 'copySource') void saveSeg(s.n, s.source, 'draft').catch(fail);
    else if (a === 'clear') void saveSeg(s.n, '', 'new').catch(fail);
    else void saveSeg(s.n, s.target, a).catch(fail);
  };
  const parts = useMemo(() => (res ? renderParts(res.source, res.segments) : []), [res]);
  const segs = res?.segments ?? [];
  const cur = segs.find((s) => s.n === sel) ?? null;
  const idx = cur ? segs.indexOf(cur) : -1;
  const stale = !!res && res.source !== text;

  const inspector = cur && res ? (
    <SegEditor key={`${res.history_id}:${cur.n}`} seg={cur} src={res.src} tgt={res.tgt} total={segs.length} editorRef={edRef}
      onSave={(target, status) => saveSeg(cur.n, target, status)}
      onMove={(d) => { const s = segs[idx + d]; if (s) setSel(s.n); }} />
  ) : <p className="ot-side-note ot-pad">{res ? t('selectSegment') : t('translateFirst')}</p>;

  return (
    <Layout inspector={inspector} inspectorTitle={t('segment')} head={<>
      <div className="ot-head-text"><b>{t('nav.translate')}</b><span>{langNameFor(settings.src)} → {langNameFor(settings.tgt)} · {t('chars')}: {fmtNumber(text.length, locale)}</span></div>
      <button className="ou-btn ou-primary" disabled={busy || !text.trim()} title="Ctrl+Enter" data-testid="translate" onClick={() => void run()}>{busy ? <span className="ou-spinner" /> : <Icon name="play" />}{t('translate')}</button>
      <button className="ou-btn" onClick={() => void paste()} title={t('pasteHint')}><Icon name="download" /><span>{t('paste')}</span></button>
      <button className="ou-btn" disabled={!res} onClick={() => void copy()} title="Ctrl+Shift+C" data-testid="copy-result"><Icon name="copy" /><span>{t('copyResult')}</span></button>
      <button className="ou-btn" disabled={!text && !res} onClick={() => { setText(''); setRes(null); setSel(null); srcRef.current?.focus(); }}><Icon name="x" /><span>{t('clear')}</span></button>
    </>}>
      <div className="ot-tx">
        <div className="ot-tx-panes" onKeyDown={(e) => { if (e.key.toLowerCase() === 'c' && e.ctrlKey && e.shiftKey) { e.preventDefault(); void copy(); } }}>
          <div className="ot-pane">
            <div className="ot-pane-head">{t('sourceText')} · {langNameFor(settings.src)}</div>
            <textarea ref={srcRef} className="ot-tx-src" lang={settings.src} aria-label={t('sourceText')} data-testid="source-text" value={text} spellCheck={false}
              placeholder={t('sourcePlaceholder')} onChange={(e) => setText(e.target.value)}
              onKeyDown={(e) => { if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) { e.preventDefault(); void run(); } }} />
          </div>
          <div className="ot-pane">
            <div className="ot-pane-head">{t('result')}{res ? ` · ${langNameFor(res.tgt)} · ${engineName(t, res.engine)}` : ''}{stale && <span className="ot-warn"> · {t('stale')}</span>}</div>
            <div className="ot-tx-out" lang={res?.tgt} data-testid="result" aria-label={t('result')} tabIndex={0}>
              {res ? parts.map((p, i) => p.kind === 'fixed' ? <span key={i}>{p.text}</span>
                : <span key={i} className={`ot-part ${p.kind === 'untranslated' ? 'ot-untr-part' : ''}${p.n === sel ? ' ot-part-sel' : ''}`} title={p.kind === 'untranslated' ? t('untranslatedHint') : undefined} onClick={() => setSel(p.n ?? null)}>{p.text}</span>)
                : <span className="ot-muted">{t('resultPlaceholder')}</span>}
            </div>
          </div>
        </div>
        <div className="ot-sub-head">
          <b>{t('segments')}</b>
          {res && <span className="ot-muted">{t('segCounts', { n: fmtNumber(segs.length, locale), d: fmtNumber(res.translated, locale) })}</span>}
          {res && res.translated < segs.length && <span className="ot-legend"><span className="ot-untr-part">{t('untranslated')}</span>{t('untranslatedLegend')}</span>}
        </div>
        <div ref={tableRef} className="ot-tx-table">
          {res ? <SegTable segs={segs} sel={sel} setSel={setSel} label={t('segments')} onOpen={() => edRef.current?.focus()}
            onMenu={(e, s) => openMenu(e, segMenu(t, s, act(s)))} /> : <Empty title={t('noResult')} text={settings.engine === 'builtin' ? t('noResultHint') : t('noResultHintOther')} />}
        </div>
      </div>
      {menuNode}
    </Layout>
  );
}

function useLangName() {
  const { lang } = useCtx();
  return (c: string) => langName(c, lang);
}

function OpenDialog({ onClose, onOpened }: { onClose: () => void; onOpened: (d: DocRow) => void }) {
  const langNameCtx = useLangName();
  const { t, tErr, settings } = useCtx();
  const [path, setPath] = useState('');
  const [err, setErr] = useState('');
  const [busy, setBusy] = useState(false);
  const submit = async () => {
    setBusy(true);
    setErr('');
    try { onOpened(await api.openDocument(path.trim(), settings.src, settings.tgt)); } catch (e) { setErr(tErr(e)); } finally { setBusy(false); }
  };
  return (
    <Modal id="open-doc" title={t('openDocument')} onClose={onClose} onSubmit={() => void submit()} className="ot-wide-dlg"
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button><button className="ou-btn ou-primary" disabled={busy || !path.trim()} data-testid="open-doc-ok">{t('open')}</button></>}>
      <Field label={t('file')} error={err} hint={t('openHint')}>
        <PathInput value={path} onChange={setPath} placeholder={t('pathPlaceholder')} label={t('file')} testid="open-path" autoFocus
          browse={async () => (await api.pickFiles('document'))[0] ?? null} />
      </Field>
      <p className="ot-dlg-text">{t('openPair', { src: langNameCtx(settings.src), tgt: langNameCtx(settings.tgt) })}</p>
    </Modal>
  );
}

function ExportDialog({ full, onClose, onDone, onShow }: { full: DocFull; onClose: () => void; onDone: (path: string, untranslated: number, quality: QualityCounts | null) => void; onShow: () => void }) {
  const { t, tErr, ask, locale } = useCtx();
  const [q, setQ] = useState<QualityCounts | null>(null);
  useEffect(() => {
    let live = true;
    api.quality(full.doc.id).then((x) => live && setQ(x.counts)).catch(() => {});
    return () => { live = false; };
  }, [full.doc.id]);
  const [path, setPath] = useState(full.suggested);
  const [err, setErr] = useState('');
  const [busy, setBusy] = useState(false);
  const open = full.segments.filter((s) => s.status === 'new').length;
  const submit = async (overwrite = false) => {
    setBusy(true);
    setErr('');
    try {
      const r = await api.exportDocument(full.doc.id, path.trim(), overwrite);
      onDone(r.path, r.untranslated, r.quality);
    } catch (e) {
      const x = parseError(e);
      if (x.code === 'exists' && !overwrite) {
        setBusy(false);
        if (await ask({ title: t('overwriteTitle'), body: t('overwriteText', { p: path.trim() }), action: t('overwrite'), danger: true, testid: 'overwrite' })) return submit(true);
        return;
      }
      setErr(tErr(x));
    } finally { setBusy(false); }
  };
  return (
    <Modal id="export-doc" title={t('exportDocument')} onClose={onClose} onSubmit={() => void submit()} className="ot-wide-dlg"
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button><button className="ou-btn ou-primary" disabled={busy || !path.trim()} data-testid="export-ok">{t('export')}</button></>}>
      <Field label={t('saveAs')} error={err} hint={t('exportHint')}>
        <PathInput value={path} onChange={setPath} placeholder={t('pathPlaceholder')} label={t('saveAs')} testid="export-path" autoFocus browse={() => api.pickSave(path || full.suggested)} />
      </Field>
      {path.trim() === full.suggested && full.suggested_exists && <p className="ou-inline-msg ou-warn"><Icon name="alert" />{t('existsWarn')}</p>}
      {open > 0 && <p className="ou-inline-msg ou-warn" data-testid="export-open"><Icon name="alert" />{t('exportOpen', { n: fmtNumber(open, locale) })}</p>}
      {q && q.errors + q.hints > 0 && <p className="ou-inline-msg ou-warn" data-testid="export-quality"><Icon name="alert" /><span>{t('exportQuality', { e: fmtNumber(q.errors, locale), h: fmtNumber(q.hints, locale) })}</span><span className="ou-grow" /><button type="button" className="ou-btn ot-small" data-testid="export-show" onClick={onShow}>{t('showThem')}</button></p>}
    </Modal>
  );
}

export function DocumentsView() {
  const langNameCtx = useLangName();
  const { t, settings, fail, toast, setCounts, reloadInfo, locale, ask, pending, clearPending, engines } = useCtx();
  const [docs, setDocs] = useState<DocRow[] | null>(null);
  const [selDoc, setSelDoc] = useState<number | null>(null);
  const [full, setFull] = useState<DocFull | null>(null);
  const [filter, setFilter] = useState<SegFilter>('all');
  const [q, setQ] = useState('');
  const [sel, setSel] = useState<number | null>(null);
  const [dlg, setDlg] = useState<'open' | 'export' | 'split' | null>(null);
  const [quality, setQuality] = useState(false);
  const [busy, setBusy] = useState(false);
  const [prog, setProg] = useState<{ done: number; total: number } | null>(null);
  const [redo, setRedo] = useState(false);
  const [openMenu, menuNode] = useMenu();
  const edRef = useRef<HTMLTextAreaElement>(null);
  const confirmDocs = useConfirmDocs();

  const loadDocs = useCallback(async () => { try { setDocs(await api.documents()); } catch (e) { fail(e); } }, [fail]);
  const openDoc = useCallback(async (id: number) => {
    setQuality(false);
    try {
      const f = await api.document(id);
      setFull(f);
      setSel(f.segments[0]?.n ?? null);
      setFilter('all');
      setQ('');
    } catch (e) { fail(e); }
  }, [fail]);
  useEffect(() => { void loadDocs(); }, [loadDocs]);
  useEffect(() => {
    if (pending?.view !== 'documents') return;
    clearPending();
    if (pending.id < 0) setDlg('open');
    else void openDoc(pending.id);
  }, [pending, clearPending, openDoc]);
  useEffect(() => {
    if (!full) { setCounts(null); return; }
    const c = counts(full.segments);
    setCounts({ total: c.total, done: c.translated + c.approved, approved: c.approved, issues: c.issues });
  }, [full, setCounts]);
  useEffect(() => () => setCounts(null), [setCounts]);

  const shown = useMemo(() => (full ? filterSegs(full.segments, filter, q) : []), [full, filter, q]);
  const cur = full?.segments.find((s) => s.n === sel) ?? null;

  const replaceSeg = (s: Seg) => setFull((f) => (f ? { ...f, segments: f.segments.map((x) => (x.n === s.n ? s : x)) } : f));
  const saveSeg = async (n: number, target: string, status: SegStatus, force = false) => {
    if (!full) return false;
    const s = await api.updateSegment(full.doc.id, n, target, status, force);
    replaceSeg(s);
    if (status === 'approved') void reloadInfo();
    return true;
  };
  const act = (s: Seg) => (a: SegStatus | 'copySource' | 'clear' | 'copySrcClip' | 'copyTgtClip') => {
    if (a === 'copySrcClip') void copyText(s.source).catch(fail);
    else if (a === 'copyTgtClip') void copyText(s.target).catch(fail);
    else if (a === 'copySource') void saveSeg(s.n, s.source, 'draft').catch(fail);
    else if (a === 'clear') void saveSeg(s.n, '', 'new').catch(fail);
    else void saveSeg(s.n, s.target, a).catch(fail);
  };
  const reload = async (id: number, n: number) => {
    const f = await api.document(id);
    setFull(f);
    setSel(f.segments.some((s) => s.n === n) ? n : f.segments[0]?.n ?? null);
  };
  const splitSeg = async (n: number, at: number, target: number | null) => {
    if (!full) return;
    try {
      await api.splitSegment(full.doc.id, n, at, target);
      setDlg(null);
      await reload(full.doc.id, n);
      toast('ok', t('splitDone', { n }));
    } catch (e) { fail(e); }
  };
  const joinSeg = async (n: number) => {
    if (!full || busy) return;
    setBusy(true);
    try {
      await api.joinSegments(full.doc.id, n);
      await reload(full.doc.id, n);
      toast('ok', t('joinDone', { n, m: n + 1 }));
    } catch (e) { fail(e); } finally { setBusy(false); }
  };
  const undo = async () => {
    if (!full?.undo || busy) return;
    const id = full.doc.id;
    const run = async (force: boolean) => { const u = await api.undoSegments(id, force); await reload(id, u.n); };
    setBusy(true);
    try { await run(false); } catch (e) {
      if (parseError(e).code !== 'undo_changed') { fail(e); return; }
      if (!(await ask({ title: t('undoChangedTitle'), body: t('undoChangedText'), action: t('undoShort'), danger: true, testid: 'undo-changed' }))) return;
      try { await run(true); } catch (x) { fail(x); }
    } finally { setBusy(false); }
  };
  const struct = (s: Seg): StructOps => ({
    split: splitPoints(s.source).length > 0, join: canJoin(full?.segments ?? [], s.n),
    run: (op, n) => { setSel(n); if (op === 'split') setDlg('split'); else void joinSeg(n); },
  });
  const jump = (n: number) => {
    if (!shown.some((s) => s.n === n)) { setFilter('all'); setQ(''); }
    setSel(n);
    setTimeout(() => document.querySelector(`[data-testid="segments"] tr[data-n="${n}"]`)?.scrollIntoView({ block: 'nearest' }), 0);
  };
  const pretranslate = async () => {
    if (!full) return;
    const engine = settings.engine;
    setBusy(true);
    setProg(null);
    const off = await onProgress((p) => { if (p.kind === 'pretranslate') setProg({ done: p.done, total: p.total }); });
    try {
      const r = await withConfirm((c) => api.pretranslate(full.doc.id, engine, c, redo), confirmDocs);
      if (r) {
        toast(r.untranslated ? 'warn' : 'ok', t('pretranslated', { n: fmtNumber(r.translated, locale), m: fmtNumber(r.segments, locale) }), r.untranslated ? t('stillOpen', { n: fmtNumber(r.untranslated, locale) }) : undefined);
        await openDoc(full.doc.id);
        void loadDocs();
      }
    } catch (e) { fail(e); } finally { off(); setBusy(false); setProg(null); }
  };
  const remove = async (d: DocRow) => {
    if (!(await ask({ title: t('deleteDocTitle'), body: t('deleteDocText', { n: d.name }), action: t('delete'), danger: true }))) return;
    try { await api.deleteDocument(d.id); if (full?.doc.id === d.id) setFull(null); setSelDoc(null); await loadDocs(); void reloadInfo(); } catch (e) { fail(e); }
  };

  const docMenu = (d: DocRow) => [
    { label: t('open'), kbd: 'Enter', run: () => void openDoc(d.id) },
    { label: t('copyPath'), run: () => void copyText(d.path).catch(fail) },
    'sep' as const,
    { label: `${t('delete')}…`, kbd: 'Del', danger: true, run: () => void remove(d) },
  ];

  if (!full) {
    const d = docs?.find((x) => x.id === selDoc) ?? null;
    return (
      <Layout inspectorTitle={t('details')} head={<>
        <div className="ot-head-text"><b>{t('nav.documents')}</b><span>{t('docsSub')}</span></div>
        <button className="ou-btn ou-primary" data-testid="open-doc" title="Ctrl+O" onClick={() => setDlg('open')}><Icon name="file" />{t('openDocument')}</button>
      </>} inspector={d ? (
        <div className="ot-insp-pad">
          <div className="ot-dhead"><b title={d.name}>{d.name}</b><span className="ou-badge">{d.format}</span></div>
          <div className="ot-kv">
            <span>{t('path')}</span><span className="ou-mono">{d.path}</span>
            <span>{t('pair')}</span><span>{langNameCtx(d.src)} → {langNameCtx(d.tgt)}</span>
            <span>{t('size')}</span><span>{fmtBytes(d.bytes, locale)}</span>
            <span>{t('segments')}</span><span>{fmtNumber(d.segments, locale)}</span>
            <span>{t('progress')}</span><span>{t('progressText', { d: fmtNumber(d.done, locale), a: fmtNumber(d.approved, locale) })}</span>
            <span>{t('added')}</span><span>{fmtDate(d.created, locale)}</span>
            <span>{t('changed')}</span><span>{fmtDate(d.updated, locale)}</span>
            <span>{t('exported')}</span><span className="ou-mono">{d.exported ?? <span className="ot-muted">{t('never')}</span>}</span>
          </div>
          <div className="ot-actions">
            <button className="ou-btn ou-primary" onClick={() => void openDoc(d.id)}>{t('open')}</button>
            <button className="ou-btn ou-danger" onClick={() => void remove(d)}><Icon name="trash" />{t('delete')}</button>
          </div>
          <p className="ot-side-note">{t('docCopyNote')}</p>
        </div>
      ) : <p className="ot-side-note ot-pad">{t('selectDoc')}</p>}>
        {docs && docs.length === 0 ? (
          <Empty title={t('noDocs')} text={t('noDocsHint')}><button className="ou-btn ou-primary" onClick={() => setDlg('open')}>{t('openDocument')}</button></Empty>
        ) : (
          <div className="ot-tablewrap" tabIndex={0} aria-label={t('nav.documents')} data-testid="docs"
            onKeyDown={(e) => { if (e.key === 'Delete' && d) void remove(d); else rowKeys(e, (docs ?? []).map((x) => x.id), selDoc, setSelDoc, () => selDoc != null && void openDoc(selDoc)); }}>
            <table className="ou-table ot-table">
              <colgroup><col /><col className="ot-c-fmt" /><col className="ot-c-pair" /><col className="ot-c-num" /><col className="ot-c-prog" /><col className="ot-c-date" /></colgroup>
              <thead><tr><th>{t('col.name')}</th><th>{t('col.format')}</th><th>{t('pair')}</th><th className="ou-num">{t('segments')}</th><th>{t('progress')}</th><th>{t('changed')}</th></tr></thead>
              <tbody>{(docs ?? []).map((x) => (
                <tr key={x.id} aria-selected={selDoc === x.id} onClick={() => setSelDoc(x.id)} onDoubleClick={() => void openDoc(x.id)} onContextMenu={(e) => { setSelDoc(x.id); openMenu(e, docMenu(x)); }}>
                  <td title={x.path}>{x.name}</td>
                  <td><span className="ou-badge">{x.format}</span></td>
                  <td>{x.src} → {x.tgt}</td>
                  <td className="ou-num">{fmtNumber(x.segments, locale)}</td>
                  <td><div className="ot-prog"><div className="ou-progress"><span style={{ width: `${x.segments ? (x.done * 100) / x.segments : 0}%` }} /></div><span>{fmtPercent(x.done, x.segments, locale)}</span></div></td>
                  <td>{fmtDate(x.updated, locale)}</td>
                </tr>
              ))}</tbody>
            </table>
          </div>
        )}
        {dlg === 'open' && <OpenDialog onClose={() => setDlg(null)} onOpened={(x) => { setDlg(null); toast('ok', t('opened', { n: x.name }), t('openedText', { n: fmtNumber(x.segments, locale) })); void loadDocs(); void reloadInfo(); void openDoc(x.id); }} />}
        {menuNode}
      </Layout>
    );
  }

  const doc = full.doc;
  const c = counts(full.segments);
  const engineOk = engines.find((e) => e.id === settings.engine)?.available ?? false;
  return (
    <Layout inspectorTitle={t('segment')} wide inspector={cur ? (
      <SegEditor key={`${doc.id}:${cur.n}`} seg={cur} src={doc.src} tgt={doc.tgt} total={full.segments.length} editorRef={edRef} struct={busy ? { ...struct(cur), split: false, join: false } : struct(cur)}
        onSave={(target, status, force) => saveSeg(cur.n, target, status, force)}
        onMove={(d) => { const i = shown.findIndex((s) => s.n === cur.n); const s = shown[i + d]; if (s) setSel(s.n); }} />
    ) : <p className="ot-side-note ot-pad">{t('selectSegment')}</p>} head={<>
      <button className="ou-icon-btn" aria-label={t('backToDocs')} title={t('backToDocs')} onClick={() => { setFull(null); void loadDocs(); }}><Icon name="chev" className="ou-icon ot-back" /></button>
      <div className="ot-head-text"><b title={doc.path} data-testid="doc-name">{doc.name}</b><span>{doc.format} · {langNameCtx(doc.src)} → {langNameCtx(doc.tgt)} · {t('progressText', { d: fmtNumber(c.translated + c.approved, locale), a: fmtNumber(c.approved, locale) })}</span></div>
      <button className="ou-btn ou-primary" disabled={busy || !engineOk} title={engineOk ? t('pretranslateHint', { e: engineName(t, settings.engine) }) : t('engineNotReady')} data-testid="pretranslate" onClick={() => void pretranslate()}>
        {busy ? <span className="ou-spinner" /> : <Icon name="play" />}{t('pretranslate')}{prog ? ` ${prog.done}/${prog.total}` : ''}
      </button>
      <label className="ou-check ot-redo" title={t('redoDraftsHint')}><input type="checkbox" checked={redo} onChange={(e) => setRedo(e.target.checked)} />{t('redoDrafts')}</label>
      <button className="ou-btn" data-testid="quality" title={`${t('quality')}: ${t('qualityHint')} (Ctrl+Shift+K)`} aria-label={t('quality')} aria-pressed={quality} onClick={() => setQuality((x) => !x)}><Icon name="check" /><span>{t('quality')}</span></button>
      <button className="ou-btn" data-testid="export" title="Ctrl+E" onClick={() => setDlg('export')}><Icon name="open" /><span>{t('export')}</span></button>
    </>}>
      <div className="ot-filterbar">
        <select className="ou-select" aria-label={t('filter')} value={filter} data-testid="seg-filter" onChange={(e) => setFilter(e.target.value as SegFilter)}>
          {SEG_FILTERS.map((f) => <option key={f} value={f}>{t(`filter.${f}` as Key)}</option>)}
        </select>
        <div className="ou-search ot-search">
          <Icon name="search" />
          <input className="ou-input" type="search" data-search aria-label={t('searchSegments')} placeholder={t('searchSegments')} value={q} onChange={(e) => setQ(e.target.value)} onKeyDown={(e) => { if (e.key === 'Escape') setQ(''); }} />
        </div>
        <span className="ot-muted">{t('shownOf', { n: fmtNumber(shown.length, locale), m: fmtNumber(full.segments.length, locale) })}</span>
        <button className="ou-icon-btn" data-testid="undo" disabled={busy || !full.undo} aria-label={t('undoShort')} title={full.undo ? `${t(`undo.${full.undo.kind}` as Key, { n: full.undo.n })} (Ctrl+Z)` : t('undoNothing')} onClick={() => void undo()}><Icon name="undo" /></button>
        <span className="ou-grow" />
        <span className="ot-chips">
          <span className="ou-badge" title={t('status.new')}>{t('status.new')} {fmtNumber(c.new, locale)}</span>
          <span className="ou-badge ou-warn">{t('status.draft')} {fmtNumber(c.draft, locale)}</span>
          <span className="ou-badge ou-info">{t('status.translated')} {fmtNumber(c.translated, locale)}</span>
          <span className="ou-badge ou-ok">{t('status.approved')} {fmtNumber(c.approved, locale)}</span>
        </span>
      </div>
      {shown.length ? <SegTable segs={shown} sel={sel} setSel={setSel} label={t('segments')} onOpen={() => edRef.current?.focus()} onMenu={(e, s) => openMenu(e, segMenu(t, s, act(s), struct(s)))} />
        : <Empty title={t('noSegMatch')} />}
      {quality && <QualityPanel key={doc.id} doc={doc.id} segs={full.segments} onJump={jump} onClose={() => setQuality(false)} />}
      {dlg === 'split' && cur && <SplitDialog key={cur.n} seg={cur} onClose={() => setDlg(null)} onSplit={(at, target) => splitSeg(cur.n, at, target)} />}
      {dlg === 'export' && <ExportDialog full={full} onClose={() => setDlg(null)} onShow={() => { setDlg(null); setQuality(true); }} onDone={(p, u, q) => {
        const notes = [u ? t('exportedOpen', { n: fmtNumber(u, locale) }) : '', q && q.errors + q.hints > 0 ? t('exportedQuality', { e: fmtNumber(q.errors, locale), h: fmtNumber(q.hints, locale) }) : ''].filter(Boolean);
        setDlg(null);
        toast(notes.length ? 'warn' : 'ok', t('exportedTo', { p }), notes.join(' · ') || undefined); void api.document(doc.id).then(setFull); }} />}
      {menuNode}
      <GlobalKeys onExport={() => setDlg('export')} onQuality={() => setQuality((x) => !x)} onUndo={() => void undo()} />
    </Layout>
  );
}

function GlobalKeys({ onExport, onQuality, onUndo }: { onExport: () => void; onQuality: () => void; onUndo: () => void }) {
  useEffect(() => {
    const k = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey) || document.querySelector('dialog[open]')) return;
      const key = e.key.toLowerCase();
      const typing = (e.target as HTMLElement | null)?.closest?.('input, textarea, select');
      if (key === 'e' && !e.shiftKey) { e.preventDefault(); onExport(); }
      else if (key === 'k' && e.shiftKey) { e.preventDefault(); onQuality(); }
      else if (key === 'z' && !e.shiftKey && !typing) { e.preventDefault(); onUndo(); }
    };
    window.addEventListener('keydown', k);
    return () => window.removeEventListener('keydown', k);
  }, [onExport, onQuality, onUndo]);
  return null;
}

export function BatchView() {
  const langNameCtx = useLangName();
  const { t, settings, fail, toast, locale, reloadInfo, engines } = useCtx();
  const [paths, setPaths] = useState('');
  const [out, setOut] = useState('');
  const [overwrite, setOverwrite] = useState(false);
  const [busy, setBusy] = useState(false);
  const [prog, setProg] = useState<{ done: number; total: number } | null>(null);
  const [rows, setRows] = useState<BatchRow[] | null>(null);
  const [selRow, setSelRow] = useState<number | null>(null);
  const confirmDocs = useConfirmDocs();
  const list = linesToPaths(paths);
  const engineOk = engines.find((e) => e.id === settings.engine)?.available ?? false;
  const run = async () => {
    setBusy(true);
    setRows(null);
    const off = await onProgress((p) => { if (p.kind === 'batch') setProg({ done: p.done, total: p.total }); });
    try {
      const r = await withConfirm((confirm) => api.batch({ paths: list, src: settings.src, tgt: settings.tgt, engine: settings.engine, out_dir: out.trim(), overwrite, confirm }), confirmDocs);
      if (r) {
        setRows(r.results);
        const bad = r.results.filter((x) => !x.ok).length;
        toast(bad ? 'warn' : 'ok', t('batchDone', { n: fmtNumber(r.results.length - bad, locale), m: fmtNumber(r.results.length, locale) }), bad ? t('batchFailed', { n: bad }) : undefined);
        void reloadInfo();
      }
    } catch (e) { fail(e); } finally { off(); setBusy(false); setProg(null); }
  };
  const { tErr } = useCtx();
  const r = selRow != null ? rows?.[selRow] : undefined;
  return (
    <Layout inspectorTitle={t('details')} inspector={r ? (
      <div className="ot-insp-pad">
        <div className="ot-dhead"><b>{baseName(r.path)}</b>{r.ok ? <span className="ou-badge ou-ok">{t('ok')}</span> : <span className="ou-badge ou-error">{t('failed')}</span>}</div>
        <div className="ot-kv">
          <span>{t('file')}</span><span className="ou-mono">{r.path}</span>
          {r.output && <><span>{t('output')}</span><span className="ou-mono">{r.output}</span></>}
          {r.format && <><span>{t('col.format')}</span><span>{r.format}</span></>}
          {r.segments != null && <><span>{t('segments')}</span><span>{fmtNumber(r.segments, locale)}</span></>}
          {r.untranslated != null && <><span>{t('status.new')}</span><span>{fmtNumber(r.untranslated, locale)}</span></>}
          {r.error && <><span>{t('problem')}</span><span className="ot-warn">{tErr(r.error)}</span></>}
        </div>
        {r.doc != null && <p className="ot-side-note">{t('batchDocNote')}</p>}
      </div>
    ) : <p className="ot-side-note ot-pad">{t('batchHelp')}</p>} head={<>
      <div className="ot-head-text"><b>{t('nav.batch')}</b><span>{t('batchSub', { src: langNameCtx(settings.src), tgt: langNameCtx(settings.tgt), e: engineName(t, settings.engine) })}</span></div>
      <button className="ou-btn ou-primary" disabled={busy || !list.length || !out.trim() || !engineOk} title={engineOk ? undefined : t('engineNotReady')} data-testid="batch-run" onClick={() => void run()}>
        {busy ? <span className="ou-spinner" /> : <Icon name="play" />}{t('runBatch')}{prog ? ` ${prog.done}/${prog.total}` : ''}
      </button>
    </>}>
      <div className="ot-batch">
        <Field label={t('batchFiles', { n: list.length })} hint={t('batchFilesHint')} wide>
          <textarea className="ou-textarea ou-mono ot-batch-files" rows={6} value={paths} spellCheck={false} data-testid="batch-paths" aria-label={t('batchFiles', { n: list.length })} placeholder={t('batchPlaceholder')} onChange={(e) => setPaths(e.target.value)} />
        </Field>
        <div className="ot-actions">
          <AddFiles onAdd={(p) => setPaths((x) => [...linesToPaths(x), ...p].join('\n'))} />
        </div>
        <Field label={t('outDir')} hint={t('outDirHint')} wide>
          <PathInput value={out} onChange={setOut} placeholder={t('folderPlaceholder')} label={t('outDir')} testid="batch-out" browse={() => api.pickFolder()} />
        </Field>
        <label className="ou-check"><input type="checkbox" checked={overwrite} data-testid="batch-overwrite" onChange={(e) => setOverwrite(e.target.checked)} />{t('overwriteExisting')}</label>
      </div>
      {rows && (
        <div className="ot-tablewrap ot-batch-res" tabIndex={0} aria-label={t('results')} data-testid="batch-results" onKeyDown={(e) => rowKeys(e, rows.map((_, i) => i), selRow, setSelRow)}>
          <table className="ou-table ot-table">
            <colgroup><col /><col className="ot-c-st" /><col className="ot-c-num" /><col className="ot-c-num" /><col /></colgroup>
            <thead><tr><th>{t('file')}</th><th>{t('col.status')}</th><th className="ou-num">{t('segments')}</th><th className="ou-num">{t('status.new')}</th><th>{t('output')}</th></tr></thead>
            <tbody>{rows.map((x, i) => (
              <tr key={i} aria-selected={selRow === i} onClick={() => setSelRow(i)}>
                <td title={x.path}>{baseName(x.path)}</td>
                <td>{x.ok ? <span className="ou-badge ou-ok">{t('ok')}</span> : <span className="ou-badge ou-error" title={x.error ? tErr(x.error) : ''}>{t('failed')}</span>}</td>
                <td className="ou-num">{x.segments != null ? fmtNumber(x.segments, locale) : ''}</td>
                <td className="ou-num">{x.untranslated != null ? fmtNumber(x.untranslated, locale) : ''}</td>
                <td className="ou-mono" title={x.output ?? (x.error ? tErr(x.error) : '')}>{x.output ?? (x.error ? <span className="ot-warn">{tErr(x.error)}</span> : '')}</td>
              </tr>
            ))}</tbody>
          </table>
        </div>
      )}
    </Layout>
  );
}

function AddFiles({ onAdd }: { onAdd: (p: string[]) => void }) {
  const { t, fail } = useCtx();
  if (!('__TAURI_INTERNALS__' in window)) return <span className="ot-side-note">{t('typePaths')}</span>;
  return <button className="ou-btn" onClick={() => void api.pickFiles('document', true).then((p) => p.length && onAdd(p)).catch(fail)}><Icon name="plus" />{t('addFiles')}</button>;
}

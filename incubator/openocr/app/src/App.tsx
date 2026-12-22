import { Fragment, useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  api, parseError, type Doc, type DocDetail, type DocOptions, type Engine, type ExportFormat, type ImageView, type Info, type Jobs, type PageImage, type PageView, type Settings, type Word,
} from './api';
import { localTime, pickImage, readClipboardImage, toBase64 } from './clipboard';
import { AddDialog, ExportDialog, LangChecks, SettingsDialog, type Notify } from './dialogs';
import { initialLang, noteText, translate, translateError, type Key, type Lang, type Tr } from './i18n';
import { ACTIVE, confLevel, filterDocs, fmtBytes, fmtConf, fmtCount, fmtDate, fmtMs, fmtNumber, isEditable, nextLow, PSM, wordBox, type Locale } from './model';
import { Confirm, Icon, Toasts, useSplitter, type ConfirmSpec, type Toast } from './ui';

type Dlg = { k: 'add' } | { k: 'export'; format: ExportFormat } | { k: 'settings' } | null;
type Menu = { x: number; y: number; d: Doc } | null;
type Point = { x: number; y: number };

function applyTheme(theme: string) {
  if (theme === 'system') document.documentElement.removeAttribute('data-theme');
  else document.documentElement.setAttribute('data-theme', theme);
}

function Brand() {
  return (
    <div className="oc-brand">
      <svg viewBox="0 0 18 18" aria-hidden="true"><rect x="1" y="1" width="16" height="16" rx="3" fill="var(--ou-accent)" /><path d="M6 4h4.5L12.5 6v8H6z" fill="var(--ou-accent-text)" /><path d="M7.3 8h4M7.3 10h4M7.3 12h2.6" stroke="var(--ou-accent)" strokeWidth=".9" /><path d="M3.6 5.6V3.6h2M14.4 5.6V3.6h-2M3.6 12.4v2h2M14.4 12.4v2h-2" fill="none" stroke="var(--ou-accent-text)" strokeWidth=".9" /></svg>
      OpenOCR
    </div>
  );
}

function PasteIcon() {
  return <svg className="ou-icon" viewBox="0 0 16 16" aria-hidden="true"><path d="M5.5 3H3v11h10V3h-2.5" /><path d="M5.5 1.8h5v2.7h-5z" /><path d="m4.8 12 2.4-3 1.6 1.8 1.2-1.2 1.4 2.4" /></svg>;
}

function StatusBadge({ d, t }: { d: Doc; t: Tr }) {
  const cls = d.status === 'done' ? 'ou-ok' : d.status === 'failed' || d.status === 'interrupted' ? 'ou-error' : d.status === 'partial' || d.status === 'cancelled' ? 'ou-warn' : d.status === 'running' || d.status === 'queued' ? 'ou-info' : '';
  return <span className={`ou-badge ${cls}`} data-status={d.status}>{t(`status.${d.status}` as Key)}</span>;
}

export function App() {
  const [lang, setLang] = useState<Lang>(initialLang);
  const [theme, setTheme] = useState(() => localStorage.getItem('openocr.theme') ?? 'system');
  const t = useCallback<Tr>((k, v) => translate(lang, k, v), [lang]);
  const locale: Locale = lang === 'de' ? 'de-CH' : 'en-GB';
  const tErr = useCallback((e: unknown) => translateError(lang, parseError(e), locale), [lang, locale]);

  const [info, setInfo] = useState<Info | null>(null);
  const [engine, setEngine] = useState<Engine | null>(null);
  const [settings, setSettings] = useState<Settings | null>(null);
  const [docs, setDocs] = useState<Doc[] | null>(null);
  const [jobs, setJobs] = useState<Jobs>({ current: null, queued: [] });
  const [q, setQ] = useState('');
  const [textHits, setTextHits] = useState<Set<number> | null>(null);
  const [statusFilter, setStatusFilter] = useState('');
  const [sel, setSel] = useState<number | null>(null);
  const [detail, setDetail] = useState<DocDetail | null>(null);
  const [pageIdx, setPageIdx] = useState(0);
  const [pv, setPv] = useState<PageView | null>(null);
  const [view, setView] = useState<ImageView>('aligned');
  const [img, setImg] = useState<PageImage | null>(null);
  const [imgErr, setImgErr] = useState<string | null>(null);
  const [zoom, setZoom] = useState<number | 'fit'>('fit');
  const [boxes, setBoxes] = useState(true);
  const [selWord, setSelWord] = useState<number | null>(null);
  const [editing, setEditing] = useState<number | null>(null);
  const [editText, setEditText] = useState('');
  const [tab, setTab] = useState<'text' | 'props'>('text');
  const [opts, setOpts] = useState<DocOptions | null>(null);
  const [busy, setBusy] = useState<number | null>(null);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [confirm, setConfirm] = useState<ConfirmSpec | null>(null);
  const [menu, setMenu] = useState<Menu>(null);
  const [copyMenu, setCopyMenu] = useState<Point | null>(null);
  const [pasting, setPasting] = useState(false);
  const [dlg, setDlg] = useState<Dlg>(null);
  const [canvasW, setCanvasW] = useState(800);
  const [sideW, sideHandle] = useSplitter(340, 220, 560, 'before', 'openocr.sideWidth');
  const [textW, textHandle] = useSplitter(Math.round(Math.min(560, Math.max(360, window.innerWidth * 0.3))), 300, 900, 'after', 'openocr.textWidth');
  const searchRef = useRef<HTMLInputElement>(null);
  const tableRef = useRef<HTMLDivElement>(null);
  const canvasRef = useRef<HTMLDivElement>(null);
  const textRef = useRef<HTMLDivElement>(null);
  const pastingRef = useRef(false);

  const toast = useCallback<Notify>((kind, title, text) => {
    const id = Date.now() + Math.random();
    setToasts((l) => [...l.slice(-2), { id, kind, title, text }]);
    setTimeout(() => setToasts((l) => l.filter((y) => y.id !== id)), kind === 'error' ? 9000 : 5000);
  }, []);
  const fail = useCallback((e: unknown) => toast('error', t('failed'), tErr(e)), [t, tErr, toast]);

  const loadDocs = useCallback(async () => {
    try { setDocs(await api.documents()); } catch (e) { fail(e); }
  }, [fail]);
  const loadDetail = useCallback(async (id: number | null) => {
    if (id == null) { setDetail(null); return; }
    try { setDetail(await api.document(id)); } catch (e) { setDetail(null); fail(e); }
  }, [fail]);

  useEffect(() => {
    api.info().then(setInfo, fail);
    api.engine().then(setEngine, fail);
    api.settings().then(setSettings, fail);
    void loadDocs();
  }, []);
  useEffect(() => { applyTheme(theme); localStorage.setItem('openocr.theme', theme); }, [theme]);
  useEffect(() => { document.documentElement.lang = lang; localStorage.setItem('openocr.lang', lang); }, [lang]);
  useEffect(() => { setPageIdx(0); setSelWord(null); setEditing(null); void loadDetail(sel); }, [sel]);
  useEffect(() => { if (detail) setOpts(detail.doc.options); }, [detail?.doc.id, detail?.doc.status]);

  useEffect(() => {
    const s = q.trim();
    if (!s) { setTextHits(null); return; }
    let live = true;
    const h = setTimeout(() => api.documents(s).then((l) => { if (live) setTextHits(new Set(l.map((d) => d.id))); }, () => {}), 200);
    return () => { live = false; clearTimeout(h); };
  }, [q, docs]);

  const page = detail?.pages[pageIdx] ?? null;
  const recognised = page?.status === 'done' && !!page.prep;
  const shownView: ImageView = recognised ? view : 'original';

  const pvKey = detail && page ? `${detail.doc.id}:${page.idx}:${page.status}:${detail.doc.finished_at ?? ''}` : '';
  const pvFor = useRef('');
  useEffect(() => {
    if (!detail || !page) { setPv(null); return; }
    if (pvFor.current !== pvKey) { pvFor.current = pvKey; setPv(null); }
    let live = true;
    api.page(detail.doc.id, page.idx).then((v) => { if (live) setPv(v); }, (e) => { if (live) { setPv(null); fail(e); } });
    return () => { live = false; };
  }, [detail, pageIdx]);

  useEffect(() => {
    if (!detail || !page) { setImg(null); return; }
    if (page.unsupported) { setImg(null); setImgErr(noteText(lang, page.unsupported)); return; }
    let live = true;
    setImgErr(null);
    api.pageImage(detail.doc.id, page.idx, shownView, 2000).then((i) => { if (live) setImg(i); }, (e) => { if (live) { setImg(null); setImgErr(tErr(e)); } });
    return () => { live = false; };
  }, [detail?.doc.id, detail?.doc.finished_at, page?.idx, page?.status, shownView]);

  useEffect(() => {
    const el = canvasRef.current;
    if (!el) return;
    const ro = new ResizeObserver(() => setCanvasW(el.clientWidth));
    ro.observe(el);
    setCanvasW(el.clientWidth);
    return () => ro.disconnect();
  }, [detail?.doc.id]);

  const active = (docs ?? []).some((d) => ACTIVE.includes(d.status)) || !!jobs.current || busy != null;
  const sig = useRef('');
  useEffect(() => {
    if (!active || !info?.background) return;
    const h = setInterval(async () => {
      try {
        const j = await api.jobs();
        setJobs(j);
        const list = await api.documents();
        setDocs(list);
        const s = list.map((d) => `${d.id}:${d.status}:${d.pages_done}`).join(',');
        if (s !== sig.current) {
          sig.current = s;
          if (sel != null) {
            const d = list.find((x) => x.id === sel);
            if (d && (d.status !== detail?.doc.status || d.pages_done !== detail?.doc.pages_done)) await loadDetail(sel);
          }
        }
      } catch { /* next tick */ }
    }, 500);
    return () => clearInterval(h);
  }, [active, info?.background, sel, detail, loadDetail]);

  const selDoc = detail?.doc ?? null;
  const canExport = !!selDoc && selDoc.pages_done > 0 && !ACTIVE.includes(selDoc.status);
  const shown = useMemo(() => filterDocs(docs ?? [], q, statusFilter, textHits), [docs, q, statusFilter, textHits]);
  const threshold = pv?.low_conf ?? settings?.low_conf ?? 60;
  const words = pv?.words ?? [];
  const scale = img ? (zoom === 'fit' ? Math.max(0.05, (canvasW - 24) / img.width) : zoom) : 1;

  const recognise = useCallback(async (d: Doc, o?: DocOptions | null) => {
    if (!engine?.found) { toast('warn', t('engineMissingTitle'), t('engineMissingShort')); return; }
    setBusy(d.id);
    try {
      const r = await api.recognize(d.id, o ?? undefined);
      if (!info?.background) toast(r.doc.status === 'done' ? 'ok' : 'warn', t('recognisedTitle', { n: d.name }), t(`status.${r.doc.status}` as Key));
      await loadDocs();
      if (sel === d.id) await loadDetail(d.id);
      setJobs(await api.jobs());
    } catch (e) { fail(e); } finally { setBusy(null); }
  }, [engine, info, loadDocs, loadDetail, sel, fail, t, toast]);

  const cancel = useCallback(async (d: Doc) => {
    try {
      const r = await api.cancel(d.id);
      toast('info', t(r.result === 'not_running' ? 'notRunning' : 'cancelRequested', { n: d.name }));
      await loadDocs();
    } catch (e) { fail(e); }
  }, [fail, loadDocs, t, toast]);

  const remove = (d: Doc) => setConfirm({
    title: t('removeTitle', { n: d.name }), body: t(d.clipboard ? 'removeBodyClipboard' : 'removeBody'), action: t('remove'), danger: true,
    run: () => void api.remove(d.id).then((r) => { toast(r.stored_copy === 'kept' ? 'warn' : 'ok', t('removed', { n: d.name }), r.stored_copy === 'kept' ? t('storedCopyKept', { p: r.path }) : undefined); if (sel === d.id) setSel(null); return loadDocs(); }, fail),
  });

  const pasteImage = async (blob: Blob | null) => {
    if (!blob) { toast('info', t('pasteNoImage')); return; }
    if (pastingRef.current) return;
    pastingRef.current = true;
    setPasting(true);
    try {
      const r = await api.importImage(await toBase64(blob), localTime(new Date()), lang, !!engine?.found);
      if (r.existing) toast('info', t('pasteExisting'));
      else toast('ok', t('pasted'), r.run ? (r.run.background ? t('queuedHint') : undefined) : t('engineMissingShort'));
      await loadDocs();
      setSel(r.id);
      void loadDetail(r.id);
      setJobs(await api.jobs());
    } catch (e) { fail(e); } finally { pastingRef.current = false; setPasting(false); }
  };

  const pasteFromButton = () => void readClipboardImage().then(pasteImage, () => toast('info', t('pasteBlocked'), t('pasteHint')));

  const writeText = async (text: string, title: string, note?: string) => {
    if (!text.trim()) { toast('info', t('nothingToCopy')); return; }
    await navigator.clipboard.writeText(text);
    toast('ok', title, note);
  };

  const copyPage = () => {
    if (!pv || !recognised) { toast('info', t('nothingToCopy')); return; }
    void writeText(pv.text, t('copiedPage', { p: pageIdx + 1 })).catch(fail);
  };

  const copyDoc = async (d: Doc) => {
    try {
      const r = await api.text(d.id);
      await writeText(r.text, t('copiedDoc', { n: d.name }), r.recognised < r.pages ? t('pagesDone', { d: r.recognised, n: r.pages }) : undefined);
    } catch (e) { fail(e); }
  };

  const doExport = async (format: ExportFormat, dir: string) => {
    if (!selDoc) return;
    const r = await api.exportDoc(selDoc.id, format, dir);
    setDlg(null);
    toast('ok', t('exported', { f: t(`fmt.${format}` as Key) }), r.path);
  };

  const saveWord = async (w: Word, text: string | null) => {
    if (!selDoc || !page) return;
    try {
      setPv(await api.saveWord(selDoc.id, page.idx, w.id, text));
      setEditing(null);
      void loadDocs();
    } catch (e) { fail(e); }
  };

  const startEdit = (w: Word) => { setSelWord(w.id); setEditing(w.id); setEditText(w.text); };

  const selectWord = (id: number | null, from: 'image' | 'text') => {
    setSelWord(id);
    if (id == null) return;
    if (from === 'image') textRef.current?.querySelector(`[data-word="${id}"]`)?.scrollIntoView({ block: 'nearest' });
    if (from === 'text' && img && canvasRef.current) {
      const w = words.find((x) => x.id === id);
      if (!w) return;
      const b = wordBox(w, shownView);
      const c = canvasRef.current;
      const x = b.x * scale;
      const y = b.y * scale;
      if (y < c.scrollTop || y + b.h * scale > c.scrollTop + c.clientHeight) c.scrollTo({ top: Math.max(0, y - c.clientHeight / 3) });
      if (x < c.scrollLeft || x + b.w * scale > c.scrollLeft + c.clientWidth) c.scrollTo({ left: Math.max(0, x - 40) });
    }
  };

  const goPage = (n: number) => {
    if (!detail) return;
    const i = Math.max(0, Math.min(detail.pages.length - 1, n));
    setPageIdx(i);
    setSelWord(null);
    setEditing(null);
  };

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && (menu || copyMenu)) { setMenu(null); setCopyMenu(null); return; }
      if (document.querySelector('dialog[open]')) return;
      const mod = e.ctrlKey || e.metaKey;
      const k = e.key.toLowerCase();
      if (mod && e.shiftKey && !e.altKey && k === 'c') { e.preventDefault(); copyPage(); return; }
      if (mod && e.shiftKey && !e.altKey && k === 'd') { e.preventDefault(); if (canExport) void copyDoc(selDoc); return; }
      if (mod && k === 'o') { e.preventDefault(); setDlg({ k: 'add' }); return; }
      if (mod && k === 'f') { e.preventDefault(); searchRef.current?.focus(); searchRef.current?.select(); return; }
      if (mod && k === 'e' && selDoc && selDoc.pages_done > 0) { e.preventDefault(); setDlg({ k: 'export', format: 'pdf' }); return; }
      if (e.key === 'F5' && selDoc) { e.preventDefault(); if (!ACTIVE.includes(selDoc.status)) void recognise(selDoc, opts); return; }
      if (isEditable(document.activeElement)) return;
      if (e.key === 'Escape' && selDoc && ACTIVE.includes(selDoc.status)) { e.preventDefault(); void cancel(selDoc); return; }
      if (e.key === 'PageDown') { e.preventDefault(); goPage(pageIdx + 1); return; }
      if (e.key === 'PageUp') { e.preventDefault(); goPage(pageIdx - 1); return; }
      if (e.key === 'F8') { e.preventDefault(); selectWord(nextLow(words, selWord, e.shiftKey ? -1 : 1), 'text'); return; }
      if ((e.key === 'F2' || e.key === 'Enter') && selWord != null && document.activeElement?.closest('.oc-text, .oc-canvas')) {
        const w = words.find((x) => x.id === selWord);
        if (w) { e.preventDefault(); startEdit(w); }
        return;
      }
      if (mod && (e.key === '+' || e.key === '=')) { e.preventDefault(); setZoom(Math.min(4, scale * 1.25)); return; }
      if (mod && e.key === '-') { e.preventDefault(); setZoom(Math.max(0.05, scale / 1.25)); return; }
      if (mod && e.key === '0') { e.preventDefault(); setZoom('fit'); return; }
      if (e.key === 'Delete' && selDoc && document.activeElement?.closest('.oc-docs')) { e.preventDefault(); remove(selDoc); }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [menu, copyMenu, selDoc, opts, pageIdx, pv, words, selWord, scale, recognise, cancel]);

  useEffect(() => {
    const onPaste = (e: ClipboardEvent) => {
      if (!e.clipboardData || document.querySelector('dialog[open]')) return;
      const file = pickImage(e.clipboardData.files);
      if (isEditable(document.activeElement) && (!file || e.clipboardData.types.includes('text/plain'))) return;
      e.preventDefault();
      void pasteImage(file);
    };
    window.addEventListener('paste', onPaste);
    return () => window.removeEventListener('paste', onPaste);
  });

  useEffect(() => {
    if (!menu && !copyMenu) return;
    const close = () => { setMenu(null); setCopyMenu(null); };
    window.addEventListener('click', close);
    window.addEventListener('blur', close);
    return () => { window.removeEventListener('click', close); window.removeEventListener('blur', close); };
  }, [menu, copyMenu]);

  const onTableKey = (e: React.KeyboardEvent) => {
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp' && e.key !== 'Home' && e.key !== 'End') return;
    e.preventDefault();
    const i = shown.findIndex((d) => d.id === sel);
    const n = e.key === 'Home' ? 0 : e.key === 'End' ? shown.length - 1 : Math.max(0, Math.min(shown.length - 1, i + (e.key === 'ArrowDown' ? 1 : -1)));
    if (shown[n]) {
      setSel(shown[n].id);
      tableRef.current?.querySelector(`tr[data-id="${shown[n].id}"]`)?.scrollIntoView({ block: 'nearest' });
    }
  };

  const running = jobs.current;
  const runningSel = running && selDoc && running.doc === selDoc.id ? running : null;

  const docTable = (
    <table className="ou-table oc-doctable">
      <colgroup><col /><col className="oc-c-n" /><col className="oc-c-status" /><col className="oc-c-conf" /></colgroup>
      <thead><tr><th>{t('col.name')}</th><th className="ou-num">{t('col.pages')}</th><th>{t('col.status')}</th><th className="ou-num">{t('col.conf')}</th></tr></thead>
      <tbody>
        {shown.map((d) => (
          <tr key={d.id} data-id={d.id} aria-selected={d.id === sel} onClick={() => setSel(d.id)} onDoubleClick={() => { if (!ACTIVE.includes(d.status)) void recognise(d); }}
            onContextMenu={(e) => { e.preventDefault(); setSel(d.id); setCopyMenu(null); setMenu({ x: e.clientX, y: e.clientY, d }); }} title={d.path}>
            <td className="oc-name"><Icon name="file" /><span className="ou-trunc">{d.name}</span></td>
            <td className="ou-num">{fmtCount(d.page_count, locale)}</td>
            <td>{running?.doc === d.id ? <span className="ou-badge ou-info" data-status="running">{t('pageOf', { p: running.page + 1, n: running.pages })}</span> : <StatusBadge d={d} t={t} />}</td>
            <td className={`ou-num${d.mean_conf != null && d.mean_conf < threshold ? ' oc-warn' : ''}`}>{fmtConf(d.mean_conf, locale)}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );

  const engineBanner = engine && !engine.found && (
    <div className="ou-inline-msg ou-warn oc-engine-banner" role="alert" data-testid="engine-missing">
      <Icon name="alert" />
      <div>
        <b>{t('engineMissingTitle')}</b>
        <p>{t(`problem.${(engine.problem ?? 'not_installed').split(':')[0]}` as Key)}</p>
        <p>{t(`install.${info?.os ?? 'linux'}` as Key)}</p>
        {engine.searched.length > 0 && <details><summary>{t('searchedN', { n: engine.searched.length })}</summary><ul className="oc-searched">{engine.searched.map((s) => <li key={s.path} className="ou-mono">{s.path}</li>)}</ul></details>}
        <div className="oc-actions">
          <button className="ou-btn" onClick={() => setDlg({ k: 'settings' })}><Icon name="gear" />{t('setPath')}</button>
          <button className="ou-btn" onClick={() => void api.engine(true).then(setEngine, fail)}><Icon name="refresh" />{t('detectAgain')}</button>
        </div>
      </div>
    </div>
  );

  let viewer: React.ReactNode;
  if (!selDoc) {
    viewer = (
      <div className="ou-empty">
        <Icon name="file" />
        <b>{docs?.length ? t('selectDoc') : t('emptyTitle')}</b>
        <span>{t('emptyHint')}</span>
        <button className="ou-btn ou-primary" onClick={() => setDlg({ k: 'add' })}><Icon name="plus" />{t('addDocs')}</button>
      </div>
    );
  } else if (!page) {
    viewer = <div className="ou-empty"><b>{t('noPages')}</b></div>;
  } else {
    const hasWords = recognised && words.length > 0;
    viewer = (
      <div className="oc-canvas" ref={canvasRef} tabIndex={0} aria-label={t('pageImage')} onClick={(e) => { if (e.target === e.currentTarget) setSelWord(null); }}>
        {img ? (
          <div className="oc-sheet" style={{ width: img.width * scale, height: img.height * scale }}>
            <img src={img.data} alt={t('pageAlt', { p: pageIdx + 1 })} width={img.width * scale} height={img.height * scale} draggable={false} />
            {hasWords && (
              <svg className="oc-overlay" viewBox={`0 0 ${img.width} ${img.height}`} width={img.width * scale} height={img.height * scale} data-testid="overlay">
                {words.map((w) => {
                  const b = wordBox(w, shownView);
                  const cls = ['oc-box', w.id === selWord ? 'oc-sel' : '', w.low ? 'oc-low' : '', boxes || w.id === selWord ? '' : 'oc-hidden'].join(' ');
                  return <polygon key={w.id} points={b.points} className={cls} data-word={w.id} onClick={(e) => { e.stopPropagation(); selectWord(w.id, 'image'); }}><title>{`${w.text} · ${fmtConf(w.conf, locale)}`}</title></polygon>;
                })}
              </svg>
            )}
          </div>
        ) : imgErr ? <div className="ou-empty"><Icon name="alert" /><b>{t('imageUnavailable')}</b><span>{imgErr}</span></div> : <div className="ou-empty"><span className="ou-spinner" /></div>}
      </div>
    );
  }

  const viewHead = selDoc && (
    <div className="oc-head" role="toolbar" aria-label={t('viewer')}>
      <button className="ou-icon-btn" aria-label={t('prevPage')} title={`${t('prevPage')} (PgUp)`} disabled={pageIdx === 0} onClick={() => goPage(pageIdx - 1)}><Icon name="chev" className="ou-icon oc-flip" /></button>
      <span className="oc-pageno" data-testid="page-no">{t('pageOf', { p: pageIdx + 1, n: detail?.pages.length ?? 0 })}</span>
      <button className="ou-icon-btn" aria-label={t('nextPage')} title={`${t('nextPage')} (PgDn)`} disabled={!detail || pageIdx >= detail.pages.length - 1} onClick={() => goPage(pageIdx + 1)}><Icon name="chev" /></button>
      <span className="ou-sep" />
      <div className="oc-seg" role="radiogroup" aria-label={t('imageView')}>
        {(['original', 'aligned', 'ocr'] as const).map((v) => (
          <button key={v} role="radio" aria-checked={shownView === v} disabled={v !== 'original' && !recognised} title={t(`viewHint.${v}` as Key)} onClick={() => setView(v)}>{t(`view.${v}` as Key)}</button>
        ))}
      </div>
      <span className="ou-sep" />
      <button className="ou-icon-btn oc-zoombtn" aria-label={t('zoomOut')} title={`${t('zoomOut')} (Ctrl −)`} onClick={() => setZoom(Math.max(0.05, scale / 1.25))}>−</button>
      <span className="oc-zoom">{fmtNumber(Math.round(scale * 100), locale)} %</span>
      <button className="ou-icon-btn oc-zoombtn" aria-label={t('zoomIn')} title={`${t('zoomIn')} (Ctrl +)`} onClick={() => setZoom(Math.min(4, scale * 1.25))}>+</button>
      <button className={`ou-btn oc-small${zoom === 'fit' ? ' oc-pressed' : ''}`} aria-pressed={zoom === 'fit'} title="Ctrl 0" onClick={() => setZoom('fit')}>{t('fit')}</button>
      <label className="ou-check oc-boxes" title={t('showBoxes')}><input type="checkbox" aria-label={t('showBoxes')} checked={boxes} onChange={(e) => setBoxes(e.target.checked)} /><span className="oc-boxlabel">{t('showBoxes')}</span></label>
      <span className="ou-grow" />
      {page?.prep && <span className="oc-muted oc-headinfo">{t('prepShort', { r: page.prep.rotation * 90, s: page.prep.skew != null ? fmtNumber(page.prep.skew, locale, 2) : '–' })}</span>}
    </div>
  );

  const lowWords = words.filter((w) => w.low).length;
  const editedWords = words.filter((w) => w.edited).length;
  const paragraphs: { key: string; lines: Word[][] }[] = [];
  if (pv) {
    for (const l of pv.lines) {
      const key = `${l.block}:${l.par}`;
      const ws = l.words.map((i) => words[i]).filter(Boolean);
      const last = paragraphs[paragraphs.length - 1];
      if (last && last.key === key) last.lines.push(ws);
      else paragraphs.push({ key, lines: [ws] });
    }
  }

  const textPane = (
    <div className="oc-textpane">
      {recognised && !pv ? <div className="ou-empty oc-notext"><span className="ou-spinner" /></div> : pv && recognised ? (
        <>
          <div className="oc-pagestats" data-testid="page-stats">
            <span className={`oc-conf oc-${confLevel(pv.page.mean_conf ?? 0, threshold)}`} title={t('confHint')}>{t('pageConf', { c: fmtConf(pv.page.mean_conf, locale) })}</span>
            <span>{t('wordsN', { n: fmtCount(words.length, locale) })}</span>
            <span className={lowWords ? 'oc-warn' : ''} title={t('lowHint', { c: fmtNumber(threshold, locale) })}>{t('lowN', { n: fmtCount(lowWords, locale) })}</span>
            {editedWords > 0 && <span>{t('editedN', { n: fmtCount(editedWords, locale) })}</span>}
          </div>
          <div className="oc-text" ref={textRef} tabIndex={0} aria-label={t('recognisedText')} data-testid="text">
            {!words.length && <p className="oc-muted">{t('noText')}</p>}
            {paragraphs.map((p, pi) => (
              <p key={pi}>
                {p.lines.map((ln, li) => (
                  <span key={li} className="oc-line">
                    {ln.map((w, wi) => <Fragment key={w.id}>{wi > 0 && ' '}{editing === w.id ? (
                      <input className="ou-input oc-wedit" autoFocus value={editText} aria-label={t('editWord')} style={{ width: `${Math.max(4, editText.length + 2)}ch` }}
                        onChange={(e) => setEditText(e.target.value)}
                        onKeyDown={(e) => {
                          if (e.key === 'Enter') { e.preventDefault(); void saveWord(w, editText); }
                          if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); setEditing(null); }
                        }}
                        onBlur={() => setEditing(null)} />
                    ) : (
                      <span data-word={w.id}
                        className={['oc-w', `oc-${confLevel(w.conf, threshold)}`, w.edited ? 'oc-edited' : '', w.id === selWord ? 'oc-sel' : '', w.text === '' ? 'oc-deleted' : ''].join(' ')}
                        title={t('wordTip', { c: fmtConf(w.conf, locale), o: w.ocr_text })}
                        onClick={() => selectWord(w.id, 'text')} onDoubleClick={() => startEdit(w)}>{w.text || w.ocr_text}</span>
                    )}</Fragment>)}
                  </span>
                ))}
              </p>
            ))}
          </div>
          <div className="oc-textfoot">
            <span className="oc-muted">{t('editHelp')}</span>
            <span className="ou-grow" />
            {selWord != null && words[selWord]?.edited && <button className="ou-btn oc-small" onClick={() => void saveWord(words[selWord], null)}>{t('revertWord')}</button>}
            <button className="ou-btn oc-small" disabled={!editedWords} onClick={() => selDoc && page && void api.revertPage(selDoc.id, page.idx).then(setPv, fail)}>{t('revertPage')}</button>
            <button className="ou-btn oc-small" title={`${t('copyPage')} (Ctrl+Shift+C)`} onClick={copyPage}><Icon name="copy" />{t('copyText')}</button>
          </div>
        </>
      ) : (
        <div className="ou-empty oc-notext">
          {runningSel ? <><span className="ou-spinner" /><b>{t('stage', { s: t(`stage.${runningSel.stage}` as Key), p: runningSel.page + 1, n: runningSel.pages })}</b></> : page?.status === 'failed' ? <><Icon name="alert" /><b>{t('pageFailed')}</b><span>{page.error ? tErr(page.error) : ''}</span></>
            : page?.unsupported ? <><Icon name="alert" /><b>{t('pageUnsupported')}</b><span>{noteText(lang, page.unsupported)}</span></>
            : selDoc ? <><b>{t('notRecognised')}</b><span>{engine?.found ? t('notRecognisedHint') : t('engineMissingShort')}</span></> : <span>{t('selectDoc')}</span>}
        </div>
      )}
    </div>
  );

  const propsPane = selDoc && (
    <div className="oc-props-scroll">
      <div className="ou-props">
        <div className="ou-group">{t('document')}</div>
        <span className="ou-key">{t('field.file')}</span><span className="ou-val ou-mono" title={selDoc.path}>{selDoc.path}</span>
        <span className="ou-key">{t('field.kind')}</span><span className="ou-val">{selDoc.kind.toUpperCase()} · {fmtBytes(selDoc.size, locale)}</span>
        <span className="ou-key">{t('field.pages')}</span><span className="ou-val">{t('pagesDone', { d: selDoc.pages_done, n: selDoc.page_count })}</span>
        <span className="ou-key">{t('field.added')}</span><span className="ou-val">{fmtDate(selDoc.added_at, locale)}</span>
        <span className="ou-key">{t('field.status')}</span><span className="ou-val"><StatusBadge d={selDoc} t={t} />{selDoc.error && <span className="oc-muted ou-trunc" title={tErr(selDoc.error)}>{tErr(selDoc.error)}</span>}</span>
        <span className="ou-key">{t('field.duration')}</span><span className="ou-val">{fmtMs(selDoc.duration_ms, locale)}</span>
        <span className="ou-key">{t('field.engine')}</span><span className="ou-val">{selDoc.engine ?? '–'}</span>
        <span className="ou-key">{t('field.conf')}</span><span className="ou-val">{fmtConf(selDoc.mean_conf, locale)} · {t('lowN', { n: fmtCount(selDoc.low_words, locale) })}</span>
        {page && <>
          <div className="ou-group">{t('pageN', { p: pageIdx + 1 })}</div>
          <span className="ou-key">{t('field.size')}</span><span className="ou-val">{page.width} × {page.height} px</span>
          <span className="ou-key">{t('field.dpi')}</span><span className="ou-val">{page.dpi != null ? fmtNumber(page.dpi, locale) : '–'} {page.dpi_source === 'assumed' ? <span className="oc-muted">({t('dpiAssumed')})</span> : page.dpi_source === 'file' ? <span className="oc-muted">({t('dpiFile')})</span> : null}</span>
          <span className="ou-key">{t('field.pageStatus')}</span><span className="ou-val">{t(`pstatus.${page.status}` as Key)}</span>
          {page.prep && <>
            <span className="ou-key">{t('field.rotation')}</span><span className="ou-val">{page.prep.rotation * 90}°</span>
            <span className="ou-key">{t('field.osd')}</span><span className="ou-val">{page.prep.osd_rotation != null ? t('osdResult', { r: page.prep.osd_rotation * 90, c: fmtConf(page.prep.osd_confidence, locale) }) : page.prep.osd_note ? noteText(lang, page.prep.osd_note) : t('off')}</span>
            <span className="ou-key">{t('field.skew')}</span><span className="ou-val">{page.prep.skew != null ? `${fmtNumber(page.prep.skew, locale, 2)}°` : t('off')}</span>
            <span className="ou-key">{t('field.threshold')}</span><span className="ou-val">{page.prep.threshold ?? t('off')}</span>
            {page.prep.specks_removed != null && <><span className="ou-key">{t('field.specks')}</span><span className="ou-val">{fmtCount(page.prep.specks_removed, locale)}</span></>}
            <span className="ou-key">{t('field.recSize')}</span><span className="ou-val">{page.prep.width} × {page.prep.height} px</span>
            <span className="ou-key">{t('field.duration')}</span><span className="ou-val">{fmtMs(page.duration_ms, locale)}</span>
          </>}
          {page.notes.length > 0 && <><span className="ou-key">{t('field.notes')}</span><span className="ou-val oc-wrap">{page.notes.map((n) => noteText(lang, n)).join(' · ')}</span></>}
        </>}
      </div>
      {opts && (
        <div className="oc-opts">
          <h4 className="oc-h">{t('recOptions')}</h4>
          <LangChecks all={engine?.langs ?? opts.langs} value={opts.langs} onChange={(v) => setOpts({ ...opts, langs: v })} lang={lang} t={t} />
          <div className="oc-grid2">
            <label className="ou-field oc-field"><span className="ou-label">{t('psm')}</span>
              <select className="ou-select" aria-label={t('psm')} value={opts.psm} onChange={(e) => setOpts({ ...opts, psm: Number(e.target.value) })}>{PSM.map((p) => <option key={p} value={p}>{t(`psm.${p}` as Key)}</option>)}</select>
            </label>
            <label className="ou-field oc-field"><span className="ou-label">{t('rotateBy')}</span>
              <select className="ou-select" aria-label={t('rotateBy')} value={opts.prep.rotate} onChange={(e) => setOpts({ ...opts, prep: { ...opts.prep, rotate: Number(e.target.value) } })}>{[0, 1, 2, 3].map((r) => <option key={r} value={r}>{r * 90}°</option>)}</select>
            </label>
          </div>
          <div className="oc-langs">
            {(['auto_rotate', 'deskew', 'binarize', 'despeckle'] as const).map((k) => (
              <label key={k} className="ou-check"><input type="checkbox" checked={opts.prep[k]} disabled={k === 'auto_rotate' && !engine?.osd} onChange={(e) => setOpts({ ...opts, prep: { ...opts.prep, [k]: e.target.checked } })} />{t(`prep.${k}` as Key)}</label>
            ))}
          </div>
          {!engine?.osd && engine?.found && <p className="oc-muted">{t('osdMissing')}</p>}
          <button className="ou-btn ou-primary" disabled={!engine?.found || ACTIVE.includes(selDoc.status) || busy != null || !opts.langs.length} onClick={() => void recognise(selDoc, opts)}><Icon name="play" />{selDoc.status === 'new' ? t('recognise') : t('recogniseAgain')}</button>
          {selDoc.edited_words > 0 && <p className="oc-muted">{t('rerunLosesEdits')}</p>}
        </div>
      )}
    </div>
  );

  return (
    <div className="ou-app oc-app">
      <div className="ou-toolbar oc-toolbar" role="toolbar" aria-label="OpenOCR">
        <Brand />
        <span className="ou-sep" />
        <button className="ou-btn" title={`${t('addDocs')} (Ctrl+O)`} aria-label={t('addDocs')} onClick={() => setDlg({ k: 'add' })}><Icon name="plus" /><span>{t('addDocs')}</span></button>
        <button className="ou-btn" title={`${t('pasteImage')} (Ctrl+V)`} aria-label={t('pasteImage')} disabled={pasting} onClick={pasteFromButton}>{pasting ? <span className="ou-spinner" /> : <PasteIcon />}<span>{t('pasteImage')}</span></button>
        <button className="ou-btn ou-primary" aria-label={t('recognise')} title={engine?.found ? `${t('recognise')} (F5)` : t('engineMissingShort')} disabled={!selDoc || !engine?.found || ACTIVE.includes(selDoc.status) || busy != null} onClick={() => selDoc && void recognise(selDoc, opts)}>
          {busy != null && busy === selDoc?.id ? <span className="ou-spinner" /> : <Icon name="play" />}<span>{t('recognise')}</span>
        </button>
        <button className="ou-btn" aria-label={t('cancel')} title={`${t('cancelRec')} (Esc)`} disabled={!selDoc || !ACTIVE.includes(selDoc.status)} onClick={() => selDoc && void cancel(selDoc)}><Icon name="stop" /><span>{t('cancel')}</span></button>
        <span className="ou-sep" />
        <button className="ou-btn" aria-label={t('export')} title={`${t('export')} (Ctrl+E)`} disabled={!canExport} onClick={() => setDlg({ k: 'export', format: 'pdf' })}><Icon name="download" /><span>{t('export')}</span></button>
        <button className="ou-btn" aria-label={t('copyText')} title={`${t('copyText')} (Ctrl+Shift+C)`} disabled={!canExport} aria-haspopup={selDoc && selDoc.page_count > 1 ? 'menu' : undefined} aria-expanded={selDoc && selDoc.page_count > 1 ? !!copyMenu : undefined}
          onClick={(e) => {
            if (selDoc?.page_count === 1) { copyPage(); return; }
            e.stopPropagation();
            setMenu(null);
            const r = e.currentTarget.getBoundingClientRect();
            setCopyMenu(copyMenu ? null : { x: r.left, y: r.bottom + 2 });
          }}><Icon name="copy" /><span>{t('copyText')}</span></button>
        <span className="ou-grow" />
        <div className="ou-search oc-search">
          <Icon name="search" />
          <input ref={searchRef} className="ou-input" type="search" aria-label={t('search')} placeholder={t('searchPlaceholder')} value={q} spellCheck={false} onChange={(e) => setQ(e.target.value)} onKeyDown={(e) => { if (e.key === 'Escape') setQ(''); }} />
          <kbd>Ctrl F</kbd>
        </div>
        <button className="ou-icon-btn" aria-label={t('settings')} title={t('settings')} onClick={() => setDlg({ k: 'settings' })}><Icon name="gear" /></button>
      </div>
      <div className="ou-workspace">
        <aside className="ou-panel ou-side oc-docs" style={{ flex: `0 0 ${sideW}px` }} aria-label={t('documents')}>
          <div className="ou-panel-head oc-sidehead">
            <span>{t('documents')}</span>
            <span className="ou-grow" />
            <select className="ou-select oc-filter" aria-label={t('filterStatus')} value={statusFilter} onChange={(e) => setStatusFilter(e.target.value)}>
              <option value="">{t('allStatus')}</option>
              {(['new', 'queued', 'running', 'done', 'partial', 'failed', 'cancelled', 'interrupted'] as const).map((s) => <option key={s} value={s}>{t(`status.${s}` as Key)}</option>)}
            </select>
          </div>
          <div className="ou-panel-body oc-tablewrap" ref={tableRef} tabIndex={0} onKeyDown={onTableKey} aria-label={t('documents')}>
            {!docs ? <div className="ou-empty"><span className="ou-spinner" /></div> : shown.length ? docTable : (
              <div className="ou-empty"><b>{docs.length ? t('noMatch') : t('noDocs')}</b></div>
            )}
          </div>
          {jobs.queued.length > 0 && <div className="oc-queue" data-testid="queue">{t('queuedN', { n: jobs.queued.length })}</div>}
        </aside>
        <div {...sideHandle} aria-label={t('resizeDocs')} />
        <main className="ou-panel oc-main">
          {engineBanner}
          {viewHead}
          {viewer}
          <Toasts items={toasts} dismiss={(id) => setToasts((l) => l.filter((x) => x.id !== id))} closeLabel={t('close')} />
        </main>
        <div {...textHandle} aria-label={t('resizeText')} />
        <aside className="ou-panel oc-right" style={{ flex: `0 0 ${textW}px` }} aria-label={t('details')}>
          <div className="ou-tabs" role="tablist">
            <button role="tab" aria-selected={tab === 'text'} onClick={() => setTab('text')}>{t('tab.text')}</button>
            <button role="tab" aria-selected={tab === 'props'} onClick={() => setTab('props')}>{t('tab.props')}</button>
          </div>
          {tab === 'text' ? textPane : propsPane ?? <p className="oc-muted oc-pad">{t('selectDoc')}</p>}
        </aside>
      </div>
      <footer className="ou-statusbar">
        <span className={`oc-sb-item${engine && !engine.found ? ' oc-warn' : ''}`} data-testid="sb-engine" title={engine?.path ?? ''}>
          {!engine ? t('detecting') : engine.found ? t('sbEngine', { v: engine.version ?? '', l: engine.langs.join(', '), o: engine.osd ? ' · OSD' : '' }) : t('sbNoEngine')}
        </span>
        {running && (
          <span className="oc-sb-item oc-sb-run" data-testid="sb-progress">
            <span className="ou-progress oc-sb-bar"><span style={{ width: `${Math.round(((running.page + (running.stage === 'recognize' ? 0.5 : 0.1)) / Math.max(1, running.pages)) * 100)}%` }} /></span>
            {t('sbRunning', { n: running.name, p: running.page + 1, c: running.pages, s: t(`stage.${running.stage}` as Key) })}
          </span>
        )}
        <span className="oc-sb-item">{docs ? t('sbDocs', { n: fmtCount(docs.length, locale) }) : ''}</span>
        <span className="ou-grow" />
        <span className="oc-sb-path" title={info?.db ?? ''}>{info ? t('sbData', { p: info.data }) : ''}</span>
      </footer>
      {menu && (
        <div className="ou-menu oc-menu" role="menu" style={{ left: Math.min(menu.x, window.innerWidth - 240), top: Math.min(menu.y, window.innerHeight - 310) }} onClick={(e) => e.stopPropagation()}>
          <button role="menuitem" disabled={!engine?.found || ACTIVE.includes(menu.d.status)} onClick={() => { setMenu(null); void recognise(menu.d); }}>{t('recognise')}<kbd>F5</kbd></button>
          <button role="menuitem" disabled={!ACTIVE.includes(menu.d.status)} onClick={() => { setMenu(null); void cancel(menu.d); }}>{t('cancelRec')}<kbd>Esc</kbd></button>
          <hr />
          {(['pdf', 'docx', 'txt', 'json'] as const).map((f) => (
            <button key={f} role="menuitem" disabled={menu.d.pages_done === 0 || ACTIVE.includes(menu.d.status)} onClick={() => { setMenu(null); setDlg({ k: 'export', format: f }); }}>{t('exportAs', { f: t(`fmt.${f}` as Key) })}</button>
          ))}
          <hr />
          <button role="menuitem" disabled={menu.d.pages_done === 0 || ACTIVE.includes(menu.d.status)} onClick={() => { setMenu(null); void copyDoc(menu.d); }}>{t('copyText')}<kbd>Ctrl+Shift+D</kbd></button>
          <button role="menuitem" onClick={() => { setMenu(null); void navigator.clipboard.writeText(menu.d.path).then(() => toast('ok', t('copied'), menu.d.path), fail); }}>{t('copyPath')}</button>
          <hr />
          <button role="menuitem" disabled={menu.d.status === 'running'} onClick={() => { setMenu(null); remove(menu.d); }}>{t('removeFromHistory')}<kbd>Del</kbd></button>
        </div>
      )}
      {copyMenu && selDoc && (
        <div className="ou-menu oc-menu" role="menu" aria-label={t('copyText')} data-testid="copy-menu" style={{ left: copyMenu.x, top: copyMenu.y }} onClick={(e) => e.stopPropagation()}>
          <button role="menuitem" autoFocus disabled={!recognised} onClick={() => { setCopyMenu(null); copyPage(); }}>{t('copyPage')}<kbd>Ctrl+Shift+C</kbd></button>
          <button role="menuitem" onClick={() => { setCopyMenu(null); void copyDoc(selDoc); }}>{t('copyDoc')}<kbd>Ctrl+Shift+D</kbd></button>
        </div>
      )}
      {dlg?.k === 'add' && (
        <AddDialog t={t} tErr={tErr} lang={lang} engine={engine} settings={settings} onClose={() => setDlg(null)}
          onDone={(r) => {
            setDlg(null);
            toast('ok', t('addedTitle', { n: r.added.length + r.existing.length }), [r.existing.length ? t('alreadyN', { n: r.existing.length }) : '', r.rejected ? t('rejectedN', { n: r.rejected }) : '', r.queued ? t('queuedHint') : ''].filter(Boolean).join(' '));
            const first = r.added[0] ?? r.existing[0];
            void loadDocs().then(() => { if (first != null) { setSel(first); void loadDetail(first); } });
            void api.jobs().then(setJobs);
          }} />
      )}
      {dlg?.k === 'export' && selDoc && <ExportDialog t={t} tErr={tErr} name={selDoc.name} initial={dlg.format} onClose={() => setDlg(null)} onDone={doExport} />}
      {dlg?.k === 'settings' && (
        <SettingsDialog t={t} tErr={tErr} lang={lang} setLang={setLang} theme={theme} setTheme={setTheme} info={info} engine={engine} settings={settings} onClose={() => setDlg(null)}
          onSaved={(s, e) => { setSettings(s); setEngine(e); setDlg(null); toast('ok', t('settingsSaved')); void loadDocs(); if (sel != null) void loadDetail(sel); }} />
      )}
      <Confirm spec={confirm} cancelLabel={t('cancel')} onClose={() => setConfirm(null)} />
    </div>
  );
}


import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  api, parseError, type Article, type ArticleDetail, type Info, type Label, type LabelCode, type Location, type MoveKind, type Movement, type Order, type OrderDetail,
  type OrderStatus, type Sheet, type Supplier, type SupplierArticle, type Template, type Verification,
} from './api';
import { ArticleDialog, BackupDialog, ExportDialog, ImportDialog, LocationDialog, MoveDialog, SettingsDialog, SupplierDialog, type Notify } from './dialogs';
import { initialLang, translate, translateError, type Key, type Lang, type Tr } from './i18n';
import { LabelsBody, LabelsHead, LabelsSide, sheetPng, TemplateDialog, type QueueItem } from './labels';
import {
  fmtCount, fmtDate, fmtDay, fmtDelta, fmtMoney, fmtNumber, fmtQty, isEditable, isOpenOrder, nextSort, orderAllows, ORDER_STATUSES, place, ScanBuffer, shortfall, sortArticles,
  stockValue, svgDataUrl, type Locale, type Sort, type SortKey,
} from './model';
import { usePicks, type WorkCtx } from './picking';
import { FilesTab, OnOrder, SuppliersTab } from './panels';
import { LineDialog, LinesTable, OrderDialog, ReceiveDialog, StatusBadge, SupplierArticleDialog } from './purchasing';
import { ReportBody, ReportHead, ReportSide, useReportState } from './reports';
import { useStocktakes } from './stocktake';
import { Confirm, Icon, Toasts, useSplitter, type ConfirmSpec, type Toast } from './ui';

type View = 'articles' | 'low' | 'movements' | 'archived' | 'locations' | 'suppliers' | 'orders' | 'reports' | 'labels' | 'picks' | 'stocktakes';
type Tab = 'details' | 'stock' | 'history' | 'suppliers' | 'files' | 'label';
type Printing = { svgs: string[]; page?: [number, number] };
type Menu = { x: number; y: number; a: Article } | null;

const MAX_ROWS = 2000;

function applyTheme(theme: string) {
  if (theme === 'system') document.documentElement.removeAttribute('data-theme');
  else document.documentElement.setAttribute('data-theme', theme);
}

function Brand() {
  return (
    <div className="op-brand">
      <svg viewBox="0 0 18 18" aria-hidden="true"><rect x="1.5" y="1.5" width="15" height="15" rx="3" fill="var(--ou-accent)" /><path d="M5 6.5 9 4.5l4 2v5l-4 2-4-2z" fill="none" stroke="var(--ou-accent-text)" strokeWidth="1.3" strokeLinejoin="round" /><path d="M5 6.5 9 8.5l4-2M9 8.5v5" fill="none" stroke="var(--ou-accent-text)" strokeWidth="1.3" strokeLinejoin="round" /></svg>
      OpenParts
    </div>
  );
}

function KindBadge({ k, t }: { k: MoveKind; t: Tr }) {
  return <span className={`ou-badge op-k-${k}`}>{t(`kind.${k}` as Key)}</span>;
}

function SortTh({ k, sort, setSort, children, num }: { k: SortKey; sort: Sort; setSort: (s: Sort) => void; children: React.ReactNode; num?: boolean }) {
  return (
    <th className={num ? 'ou-num' : undefined} aria-sort={sort.key === k ? (sort.dir === 1 ? 'ascending' : 'descending') : 'none'} onClick={() => setSort(nextSort(sort, k))}>{children}</th>
  );
}

export function App() {
  const [lang, setLang] = useState<Lang>(initialLang);
  const [theme, setTheme] = useState(() => localStorage.getItem('openparts.theme') ?? 'system');
  const [delimiter, setDelimiter] = useState(() => localStorage.getItem('openparts.delimiter') ?? (initialLang() === 'de' ? ';' : ','));
  const [labelSize, setLabelSize] = useState(() => localStorage.getItem('openparts.labelSize') ?? '62x29');
  const [labelCode, setLabelCode] = useState<LabelCode>(() => localStorage.getItem('openparts.labelCode') === 'qr_code128' ? 'qr_code128' : 'qr');
  const t = useCallback<Tr>((k, v) => translate(lang, k, v), [lang]);
  const locale: Locale = lang === 'de' ? 'de-CH' : 'en-GB';
  const tErr = useCallback((e: unknown) => translateError(lang, parseError(e), locale), [lang, locale]);

  const [view, setView] = useState<View>('articles');
  const [q, setQ] = useState('');
  const [category, setCategory] = useState<string | null>(null);
  const [locFilter, setLocFilter] = useState<number | null>(null);
  const [sort, setSort] = useState<Sort>({ key: 'number', dir: 1 });
  const [articles, setArticles] = useState<Article[]>([]);
  const [loaded, setLoaded] = useState(false);
  const [locations, setLocations] = useState<Location[]>([]);
  const [suppliers, setSuppliers] = useState<Supplier[]>([]);
  const [categories, setCategories] = useState<{ name: string; count: number }[]>([]);
  const [info, setInfo] = useState<Info | null>(null);
  const [check, setCheck] = useState<Verification | null>(null);
  const [movements, setMovements] = useState<Movement[]>([]);
  const [kindFilter, setKindFilter] = useState<MoveKind | null>(null);
  const [sel, setSel] = useState<number | null>(null);
  const [detail, setDetail] = useState<ArticleDetail | null>(null);
  const [tab, setTab] = useState<Tab>('details');
  const [selLoc, setSelLoc] = useState<number | null>(null);
  const [selSup, setSelSup] = useState<number | null>(null);
  const [related, setRelated] = useState<Article[]>([]);
  const [label, setLabel] = useState<(Label & { id: number }) | null>(null);
  const [labelDir, setLabelDir] = useState(() => localStorage.getItem('openparts.labelDir') ?? '');
  const [printing, setPrinting] = useState<Printing>({ svgs: [] });
  const [orders, setOrders] = useState<Order[]>([]);
  const [orderFilter, setOrderFilter] = useState<OrderStatus | 'open' | ''>('');
  const [selOrder, setSelOrder] = useState<number | null>(null);
  const [orderDetail, setOrderDetail] = useState<OrderDetail | null>(null);
  const [allArticles, setAllArticles] = useState<Article[]>([]);
  const [version, setVersion] = useState(0);
  const report = useReportState();
  const [outDir, setOutDir] = useState(() => localStorage.getItem('openparts.outDir') ?? '');
  const [templates, setTemplates] = useState<Template[]>([]);
  const [tid, setTid] = useState<number | null>(() => Number(localStorage.getItem('openparts.template')) || null);
  const [skip, setSkip] = useState('0');
  const [queue, setQueue] = useState<QueueItem[]>([]);
  const [sheet, setSheet] = useState<Sheet | null>(null);
  const [sheetErr, setSheetErr] = useState<unknown>(null);
  const [sheetBusy, setSheetBusy] = useState(false);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [confirm, setConfirm] = useState<ConfirmSpec | null>(null);
  const [menu, setMenu] = useState<Menu>(null);
  const [dlg, setDlg] = useState<
    | { k: 'article'; a: Article | null; number?: string }
    | { k: 'move'; kind: MoveKind }
    | { k: 'location'; l: Location | null }
    | { k: 'supplier'; s: Supplier | null }
    | { k: 'import' } | { k: 'export' } | { k: 'backup' } | { k: 'settings' }
    | { k: 'order' } | { k: 'line' } | { k: 'receive' } | { k: 'supplierArticle'; item: SupplierArticle | null } | { k: 'template'; tpl: Template | null }
    | null
  >(null);
  const [sideW, sideHandle] = useSplitter(200, 160, 360, 'before', 'openparts.sideWidth');
  const [detW, detHandle] = useSplitter(Math.round(Math.min(560, Math.max(400, window.innerWidth * 0.28))), 300, 900, 'after', 'openparts.detailsWidth');
  const searchRef = useRef<HTMLInputElement>(null);
  const tableRef = useRef<HTMLDivElement>(null);
  const scan = useRef(new ScanBuffer());
  const scanTo = useRef<((code: string) => void) | null>(null);

  const toast = useCallback<Notify>((kind, title, text) => {
    const id = Date.now() + Math.random();
    setToasts((l) => [...l.slice(-2), { id, kind, title, text }]);
    setTimeout(() => setToasts((l) => l.filter((y) => y.id !== id)), kind === 'error' ? 9000 : 5000);
  }, []);
  const fail = useCallback((e: unknown) => toast('error', t('failed'), tErr(e)), [t, tErr, toast]);

  const isArticleView = view === 'articles' || view === 'low' || view === 'archived';

  const loadArticles = useCallback(async () => {
    if (!isArticleView) return;
    try {
      setArticles(await api.articles({ q, category, location_id: locFilter, low: view === 'low', archived: view === 'archived' }));
      setLoaded(true);
    } catch (e) { fail(e); }
  }, [isArticleView, q, category, locFilter, view, fail]);

  const loadMeta = useCallback(async () => {
    try {
      const [i, l, s, c] = await Promise.all([api.info(), api.locations(), api.suppliers(), api.categories()]);
      setInfo(i); setLocations(l); setSuppliers(s); setCategories(c);
    } catch (e) { fail(e); }
  }, [fail]);

  const loadDetail = useCallback(async (id: number | null) => {
    if (id == null) { setDetail(null); return; }
    try { setDetail(await api.article(id)); } catch (e) { setDetail(null); fail(e); }
  }, [fail]);

  const loadMovements = useCallback(async () => {
    try { setMovements(await api.movements({ kind: kindFilter, limit: MAX_ROWS })); } catch (e) { fail(e); }
  }, [kindFilter, fail]);

  const runCheck = useCallback(async (announce = false) => {
    try {
      const v = await api.verify();
      setCheck(v);
      if (announce) toast(v.ok ? 'ok' : 'error', v.ok ? t('checkOk') : t('checkBad'), t('checkDetail', { m: v.movements, d: v.differences.length, i: v.integrity.length }));
    } catch (e) { fail(e); }
  }, [fail, t, toast]);

  const loadOrders = useCallback(async () => {
    try { setOrders(await api.orders(orderFilter === 'open' ? { open: true } : { status: orderFilter || null })); } catch (e) { fail(e); }
  }, [orderFilter, fail]);

  const loadOrder = useCallback(async (id: number | null) => {
    if (id == null) { setOrderDetail(null); return; }
    try { setOrderDetail(await api.order(id)); } catch (e) { setOrderDetail(null); fail(e); }
  }, [fail]);

  const loadTemplates = useCallback(async () => {
    try {
      const l = await api.templates();
      setTemplates(l);
      setTid((x) => (x != null && l.some((y) => y.id === x) ? x : l[0]?.id ?? null));
    } catch (e) { fail(e); }
  }, [fail]);

  const refresh = useCallback(async () => {
    setVersion((v) => v + 1);
    await Promise.all([loadMeta(), loadArticles(), view === 'movements' ? loadMovements() : null, view === 'orders' ? loadOrders() : null, view === 'orders' ? loadOrder(selOrder) : null, loadDetail(sel)]);
  }, [loadMeta, loadArticles, loadMovements, loadOrders, loadOrder, loadDetail, view, sel, selOrder]);

  useEffect(() => { void loadMeta(); void runCheck(); }, []);
  useEffect(() => { const h = setTimeout(() => void loadArticles(), q ? 150 : 0); return () => clearTimeout(h); }, [loadArticles]);
  useEffect(() => { if (view === 'movements') void loadMovements(); }, [view, loadMovements]);
  useEffect(() => { if (view === 'orders') void loadOrders(); }, [view, loadOrders]);
  useEffect(() => { void loadOrder(selOrder); }, [selOrder]);
  useEffect(() => { if (view === 'labels') void loadTemplates(); }, [view]);
  useEffect(() => {
    if (view !== 'orders' && view !== 'labels' && view !== 'picks') return;
    let live = true;
    api.articles({}).then((l) => live && setAllArticles(l), () => undefined);
    return () => { live = false; };
  }, [view, version]);
  useEffect(() => { localStorage.setItem('openparts.outDir', outDir); }, [outDir]);
  useEffect(() => { if (tid != null) localStorage.setItem('openparts.template', String(tid)); }, [tid]);
  const skipN = Math.max(0, Math.floor(Number(skip) || 0));
  const queueKey = JSON.stringify(queue.map((x) => [x.id, x.copies]));
  useEffect(() => {
    if (view !== 'labels' || tid == null) return;
    const items = queue.filter((x) => x.copies > 0).map((x) => ({ id: x.id, copies: x.copies }));
    if (!items.length) { setSheet(null); setSheetErr(null); return; }
    let live = true;
    const h = setTimeout(() => {
      api.renderLabels(tid, items, skipN, lang).then((r) => { if (live) { setSheet(r); setSheetErr(null); } }, (e) => { if (live) { setSheet(null); setSheetErr(e); } });
    }, 120);
    return () => { live = false; clearTimeout(h); };
  }, [view, tid, queueKey, skipN, lang, version]);
  useEffect(() => { void loadDetail(sel); }, [sel]);
  useEffect(() => { applyTheme(theme); localStorage.setItem('openparts.theme', theme); }, [theme]);
  useEffect(() => { document.documentElement.lang = lang; localStorage.setItem('openparts.lang', lang); }, [lang]);
  useEffect(() => { localStorage.setItem('openparts.delimiter', delimiter); }, [delimiter]);
  useEffect(() => { localStorage.setItem('openparts.labelSize', labelSize); }, [labelSize]);
  useEffect(() => { localStorage.setItem('openparts.labelDir', labelDir); }, [labelDir]);
  useEffect(() => { localStorage.setItem('openparts.labelCode', labelCode); }, [labelCode]);
  useEffect(() => {
    if (tab !== 'label' || !detail) return;
    let live = true;
    api.label(detail.article.id, labelSize, labelCode).then((l) => live && setLabel({ id: detail.article.id, ...l }), (e) => live && fail(e));
    return () => { live = false; };
  }, [tab, detail?.article.id, detail?.article.updated_at, labelSize, labelCode]);
  useEffect(() => {
    let live = true;
    const f = view === 'locations' && selLoc != null ? api.articles({ location_id: selLoc }) : view === 'suppliers' && selSup != null ? api.articles({ supplier_id: selSup }) : null;
    if (!f) { setRelated([]); return; }
    f.then((r) => live && setRelated(r), (e) => live && fail(e));
    return () => { live = false; };
  }, [view, selLoc, selSup, locations, suppliers]);
  useEffect(() => {
    if (!printing.svgs.length) return;
    const done = () => setPrinting({ svgs: [] });
    window.addEventListener('afterprint', done, { once: true });
    const h = setTimeout(() => window.print(), 50);
    return () => { clearTimeout(h); window.removeEventListener('afterprint', done); };
  }, [printing]);

  const shown = useMemo(() => sortArticles(articles, sort).slice(0, MAX_ROWS), [articles, sort]);
  const article = detail?.article ?? null;

  const select = (a: Article | null) => { setSel(a?.id ?? null); if (!a) setDetail(null); };

  const onScan = useCallback(async (code: string) => {
    try {
      const a = await api.scan(code);
      if (!a) { toast('warn', t('scanNotFound', { c: code })); return; }
      setView(a.archived ? 'archived' : 'articles'); setQ(''); setCategory(null); setLocFilter(null);
      setSel(a.id); setTab('details');
      toast('info', t('scanFound', { n: a.number }), a.name);
      setTimeout(() => tableRef.current?.querySelector(`tr[data-id="${a.id}"]`)?.scrollIntoView({ block: 'nearest' }), 200);
    } catch (e) { fail(e); }
  }, [fail, t, toast]);

  const openMove = (kind: MoveKind, a?: Article) => {
    if (a && a.id !== sel) { setSel(a.id); }
    setDlg({ k: 'move', kind });
  };

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const anyDialog = !!document.querySelector('dialog[open]');
      if (e.key === 'Escape' && menu) { setMenu(null); return; }
      if (anyDialog) return;
      const mod = e.ctrlKey || e.metaKey;
      if ((mod && e.key.toLowerCase() === 'f') || (e.key === '/' && !isEditable(document.activeElement))) {
        e.preventDefault(); searchRef.current?.focus(); searchRef.current?.select(); return;
      }
      if (mod && e.key.toLowerCase() === 'n') { e.preventDefault(); setDlg({ k: 'article', a: null }); return; }
      if (e.altKey && !mod && article && !article.archived) {
        const k = ({ r: 'receipt', i: 'issue', a: 'adjustment', t: 'transfer' } as Record<string, MoveKind>)[e.key.toLowerCase()];
        if (k) { e.preventDefault(); openMove(k); return; }
      }
      if (e.key === 'F2' && article) { e.preventDefault(); setDlg({ k: 'article', a: article }); return; }
      if (isEditable(document.activeElement) || mod || e.altKey) { scan.current.reset(); return; }
      const code = scan.current.key(e.key, e.timeStamp || performance.now());
      if (code) { e.preventDefault(); void (scanTo.current ?? onScan)(code); }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [article, menu, onScan]);

  useEffect(() => {
    if (!menu) return;
    const close = () => setMenu(null);
    window.addEventListener('click', close);
    window.addEventListener('blur', close);
    return () => { window.removeEventListener('click', close); window.removeEventListener('blur', close); };
  }, [menu]);

  const onTableKey = (e: React.KeyboardEvent) => {
    if (e.key === 'Enter' && article) { e.preventDefault(); setDlg({ k: 'article', a: article }); return; }
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp' && e.key !== 'Home' && e.key !== 'End') return;
    e.preventDefault();
    const i = shown.findIndex((a) => a.id === sel);
    const n = e.key === 'Home' ? 0 : e.key === 'End' ? shown.length - 1 : Math.max(0, Math.min(shown.length - 1, i + (e.key === 'ArrowDown' ? 1 : -1)));
    if (shown[n]) {
      setSel(shown[n].id);
      tableRef.current?.querySelector(`tr[data-id="${shown[n].id}"]`)?.scrollIntoView({ block: 'nearest' });
    }
  };

  const archive = async (a: Article, archived: boolean) => {
    try { await api.setArchived(a.id, archived); toast('ok', t(archived ? 'archivedMsg' : 'unarchivedMsg', { n: a.number })); select(null); await refresh(); } catch (e) { fail(e); }
  };
  const remove = (a: Article) => setConfirm({
    title: t('deleteArticleTitle', { n: a.number }), body: t('deleteArticleBody'), action: t('delete'), danger: true,
    run: () => void api.deleteArticle(a.id).then(() => { toast('ok', t('deletedMsg', { n: a.number })); select(null); return refresh(); }, fail),
  });

  const saveLabel = async (format: 'svg' | 'png' | 'code128_png' | 'ean_png') => {
    if (!article) return;
    try { const r = await api.saveLabel(article.id, labelSize, format, labelDir.trim(), labelCode); toast('ok', t('labelSaved'), r.path); } catch (e) { fail(e); }
  };
  const printLabels = async (list: Article[]) => {
    try {
      const svgs = [];
      const missing: string[] = [];
      for (const a of list.slice(0, 200)) {
        const l = await api.label(a.id, labelSize, labelCode);
        if (l.code128_error) missing.push(a.number);
        svgs.push(l.svg);
      }
      if (missing.length) toast('warn', t('code128Missing', { n: missing.length }), missing.slice(0, 10).join(', ') + (missing.length > 10 ? ', …' : ''));
      setPrinting({ svgs });
    } catch (e) { fail(e); }
  };

  const addToQueue = (a: Article) => {
    setQueue((q) => (q.some((x) => x.id === a.id) ? q.map((x) => (x.id === a.id ? { ...x, copies: x.copies + 1 } : x)) : [...q, { id: a.id, number: a.number, name: a.name, copies: 1 }]));
    toast('info', t('addedToQueue', { n: a.number }));
  };
  const queueItems = () => queue.filter((x) => x.copies > 0).map((x) => ({ id: x.id, copies: x.copies }));
  const sheetPdf = async () => {
    if (tid == null || !outDir.trim()) return;
    setSheetBusy(true);
    try {
      const r = await api.exportLabels(tid, queueItems(), skipN, lang, outDir.trim());
      toast('ok', t('labelsPdfWritten', { n: r.labels }), r.path);
    } catch (e) { fail(e); } finally { setSheetBusy(false); }
  };
  const sheetPngs = async () => {
    if (!sheet || !outDir.trim()) return;
    setSheetBusy(true);
    try {
      const paths: string[] = [];
      const dpi = Math.min(sheet.template.dpi, 300);
      for (let i = 0; i < sheet.pages.length; i++) {
        const data = await sheetPng(sheet.pages[i], sheet.page_mm[0], sheet.page_mm[1], dpi);
        paths.push((await api.savePng(outDir.trim(), `openparts-labels-p${i + 1}`, data)).path);
      }
      toast('ok', t('labelsPngWritten', { n: paths.length, d: dpi }), paths.join('\n'));
    } catch (e) { fail(e); } finally { setSheetBusy(false); }
  };
  const orderStatus = (o: Order, status: 'ordered' | 'cancelled') => {
    const go = () => void api.orderStatus(o.id, status).then(() => { toast('ok', t(status === 'ordered' ? 'orderSent' : 'orderCancelled', { o: o.number })); return refresh(); }, fail);
    if (status === 'ordered') go();
    else setConfirm({ title: t('cancelOrderTitle', { o: o.number }), body: t('cancelOrderBody'), action: t('cancelOrder'), danger: true, run: go });
  };
  const openOrder = (id: number) => { setView('orders'); setOrderFilter(''); setSelOrder(id); };

  const doRestore = (path: string) => setConfirm({
    title: t('restoreConfirmTitle'), body: t('restoreConfirmBody', { p: path }), action: t('restore'), danger: true,
    run: () => void api.restore(path).then(async (r) => {
      toast('ok', t('restored', { a: fmtCount(r.articles, locale), m: fmtCount(r.movements, locale) }), `${t('restoredFiles', { n: r.attachments, w: r.attachments_written })} ${t('safetyCopy', { p: r.safety_copy })}`);
      setDlg(null); select(null);
      await refresh(); await runCheck();
    }, fail),
  });

  const workCtx: WorkCtx = {
    t, tErr, locale, lang, version, delimiter, dir: outDir, setDir: setOutDir, toast, fail, confirm: setConfirm, articles: allArticles, locations, scanTo, active: view === 'picks',
    changed: () => { void refresh(); void runCheck(); },
  };
  const picks = usePicks(workCtx);
  const stocktakes = useStocktakes({ ...workCtx, active: view === 'stocktakes', categories });

  const totals = info?.totals;
  const nav: { v: View; icon: string; n?: number }[] = [
    { v: 'articles', icon: 'box', n: totals?.articles },
    { v: 'low', icon: 'alert', n: totals?.low },
    { v: 'movements', icon: 'clock', n: totals?.movements },
    { v: 'archived', icon: 'trash', n: totals?.archived },
  ];
  const master: { v: View; icon: string; n?: number }[] = [
    { v: 'locations', icon: 'tree', n: totals?.locations },
    { v: 'suppliers', icon: 'link', n: totals?.suppliers },
  ];
  const work: { v: View; icon: string; n?: number }[] = [
    { v: 'orders', icon: 'download', n: totals?.open_orders },
    { v: 'reports', icon: 'apps' },
    { v: 'labels', icon: 'copy', n: queue.length || undefined },
  ];
  const warehouse: { v: View; icon: string; n?: number }[] = [
    { v: 'picks', icon: 'check', n: totals?.open_picks },
    { v: 'stocktakes', icon: 'refresh', n: totals?.open_stocktakes },
  ];
  const go = (v: View) => { setView(v); setMenu(null); if (v !== view) { setSelLoc(null); setSelSup(null); } };
  const order = orderDetail && orderDetail.order.id === selOrder ? orderDetail : null;
  const tpl = templates.find((x) => x.id === tid) ?? null;
  const queueLabels = queue.reduce((n, x) => n + x.copies, 0);
  const location = locations.find((l) => l.id === selLoc) ?? null;
  const supplier = suppliers.find((s) => s.id === selSup) ?? null;
  const canMove = !!article && !article.archived && isArticleView;

  const articleTable = (
    <table className="ou-table op-articles">
      <colgroup><col className="op-c-num" /><col /><col className="op-c-cat" /><col className="op-c-place" /><col className="op-c-qty" /><col className="op-c-qty" />{view === 'low' && <col className="op-c-qty" />}<col className="op-c-unit" /><col className="op-c-price" /><col className="op-c-sup" /></colgroup>
      <thead><tr>
        <SortTh k="number" sort={sort} setSort={setSort}>{t('col.number')}</SortTh>
        <SortTh k="name" sort={sort} setSort={setSort}>{t('col.name')}</SortTh>
        <SortTh k="category" sort={sort} setSort={setSort}>{t('col.category')}</SortTh>
        <SortTh k="location" sort={sort} setSort={setSort}>{t('col.place')}</SortTh>
        <SortTh k="stock" sort={sort} setSort={setSort} num>{t('col.stock')}</SortTh>
        <SortTh k="min_stock" sort={sort} setSort={setSort} num>{t('col.min')}</SortTh>
        {view === 'low' && <SortTh k="shortfall" sort={sort} setSort={setSort} num>{t('col.shortfall')}</SortTh>}
        <th>{t('col.unit')}</th>
        <SortTh k="price" sort={sort} setSort={setSort} num>{t('col.price')}</SortTh>
        <SortTh k="supplier" sort={sort} setSort={setSort}>{t('col.supplier')}</SortTh>
      </tr></thead>
      <tbody>
        {shown.map((a) => (
          <tr key={a.id} data-id={a.id} aria-selected={a.id === sel} className={a.low ? 'op-low' : undefined}
            onClick={() => setSel(a.id)} onDoubleClick={() => setDlg({ k: 'article', a })}
            onContextMenu={(e) => { e.preventDefault(); setSel(a.id); setMenu({ x: e.clientX, y: e.clientY, a }); }}>
            <td className="ou-mono">{a.number}</td>
            <td title={a.name}>{a.name}</td>
            <td>{a.category}</td>
            <td title={place(a)}>{place(a)}</td>
            <td className="ou-num">{a.low && <span className="ou-dot ou-warn op-lowdot" title={t('belowMin')} />}{fmtQty(a.stock, locale)}</td>
            <td className="ou-num">{a.min_stock ? fmtQty(a.min_stock, locale) : ''}</td>
            {view === 'low' && <td className="ou-num op-short">{fmtQty(shortfall(a), locale)}</td>}
            <td>{a.unit}</td>
            <td className="ou-num">{a.price == null ? '' : fmtMoney(a.price, a.currency, locale)}</td>
            <td title={a.supplier ?? ''}>{a.supplier ?? ''}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );

  const head = (title: string, sub: string, extra?: React.ReactNode) => (
    <div className="op-head">
      <div className="op-head-text"><b>{title}</b><span>{sub}</span></div>
      {extra}
    </div>
  );

  let mainContent: React.ReactNode;
  if (isArticleView) {
    mainContent = (
      <>
        {head(t(`view.${view}` as Key), t('countOf', { n: fmtCount(articles.length, locale) }), (
          <>
            <select className="ou-select" aria-label={t('filterCategory')} value={category ?? ''} onChange={(e) => setCategory(e.target.value || null)}>
              <option value="">{t('allCategories')}</option>
              {categories.map((c) => <option key={c.name} value={c.name}>{c.name} ({c.count})</option>)}
            </select>
            <select className="ou-select" aria-label={t('filterLocation')} value={locFilter ?? ''} onChange={(e) => setLocFilter(e.target.value ? Number(e.target.value) : null)}>
              <option value="">{t('allLocations')}</option>
              {locations.map((l) => <option key={l.id} value={l.id}>{l.code}</option>)}
            </select>
            <button className="ou-btn" disabled={!shown.length} title={t('printListHint')} onClick={() => void printLabels(shown)}><Icon name="copy" />{t('printLabels')}</button>
          </>
        ))}
        <div className="ou-panel-body op-tablewrap" ref={tableRef} tabIndex={0} onKeyDown={onTableKey} aria-label={t(`view.${view}` as Key)}>
          {!loaded ? null : !shown.length ? (
            <div className="ou-empty">
              <Icon name={view === 'low' ? 'check' : 'box'} />
              <b>{q || category || locFilter ? t('noMatch') : t(`empty.${view}` as Key)}</b>
              {view === 'articles' && !q && !category && !locFilter && <span>{t('emptyArticlesHint')}</span>}
              {view === 'articles' && !q && !category && !locFilter && (
                <div className="op-empty-actions">
                  <button className="ou-btn ou-primary" onClick={() => setDlg({ k: 'article', a: null })}><Icon name="plus" />{t('newArticle')}</button>
                  <button className="ou-btn" onClick={() => setDlg({ k: 'import' })}><Icon name="download" />{t('importCsv')}</button>
                </div>
              )}
            </div>
          ) : articleTable}
        </div>
        {articles.length > MAX_ROWS && <p className="op-note">{t('truncated', { n: MAX_ROWS })}</p>}
      </>
    );
  } else if (view === 'movements') {
    mainContent = (
      <>
        {head(t('view.movements'), t('journalNote'), (
          <select className="ou-select" aria-label={t('filterKind')} value={kindFilter ?? ''} onChange={(e) => setKindFilter((e.target.value || null) as MoveKind | null)}>
            <option value="">{t('allKinds')}</option>
            {(['receipt', 'issue', 'adjustment', 'transfer'] as MoveKind[]).map((k) => <option key={k} value={k}>{t(`kind.${k}` as Key)}</option>)}
          </select>
        ))}
        <div className="ou-panel-body op-tablewrap" tabIndex={0} aria-label={t('view.movements')}>
          {!movements.length ? <div className="ou-empty"><Icon name="clock" /><b>{t('empty.movements')}</b></div> : (
            <table className="ou-table op-journal">
              <colgroup><col className="op-c-time" /><col className="op-c-kind" /><col className="op-c-num" /><col /><col className="op-c-qty" /><col className="op-c-loc" /><col className="op-c-loc" /><col className="op-c-reason" /></colgroup>
              <thead><tr><th>{t('col.time')}</th><th>{t('col.kind')}</th><th>{t('col.number')}</th><th>{t('col.name')}</th><th className="ou-num">{t('col.qty')}</th><th>{t('col.from')}</th><th>{t('col.to')}</th><th>{t('col.reasonRef')}</th></tr></thead>
              <tbody>
                {movements.map((m) => (
                  <tr key={m.id} data-id={m.id} aria-selected={m.article_id === sel} onClick={() => setSel(m.article_id)}>
                    <td>{fmtDate(m.at, locale)}</td>
                    <td><KindBadge k={m.kind} t={t} /></td>
                    <td className="ou-mono">{m.number}</td>
                    <td title={m.name}>{m.name}</td>
                    <td className="ou-num">{m.kind === 'transfer' ? fmtQty(m.qty, locale) : fmtDelta(m.delta, locale)} {m.unit}</td>
                    <td>{m.from ?? ''}</td>
                    <td>{m.to ?? ''}</td>
                    <td title={[m.reason, m.reference, m.note].filter(Boolean).join(' · ')}>{[m.reason, m.reference, m.note].filter(Boolean).join(' · ')}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </div>
      </>
    );
  } else if (view === 'locations') {
    mainContent = (
      <>
        {head(t('view.locations'), t('countOf', { n: fmtCount(locations.length, locale) }), <button className="ou-btn" onClick={() => setDlg({ k: 'location', l: null })}><Icon name="plus" />{t('newLocation')}</button>)}
        <div className="ou-panel-body op-tablewrap" tabIndex={0} aria-label={t('view.locations')}>
          {!locations.length ? <div className="ou-empty"><Icon name="tree" /><b>{t('empty.locations')}</b><span>{t('emptyLocationsHint')}</span></div> : (
            <table className="ou-table op-locations">
              <thead><tr><th>{t('field.code')}</th><th>{t('field.description')}</th><th className="ou-num">{t('col.withStock')}</th><th className="ou-num">{t('col.movements')}</th></tr></thead>
              <tbody>{locations.map((l) => (
                <tr key={l.id} aria-selected={l.id === selLoc} onClick={() => setSelLoc(l.id)} onDoubleClick={() => setDlg({ k: 'location', l })}>
                  <td className="ou-mono">{l.code}</td><td>{l.name}</td><td className="ou-num">{fmtCount(l.articles, locale)}</td><td className="ou-num">{fmtCount(l.movements, locale)}</td>
                </tr>
              ))}</tbody>
            </table>
          )}
        </div>
      </>
    );
  } else if (view === 'orders') {
    mainContent = (
      <>
        {head(t('view.orders'), t('countOf', { n: fmtCount(orders.length, locale) }), (
          <>
            <select className="ou-select" aria-label={t('filterStatus')} value={orderFilter} onChange={(e) => setOrderFilter(e.target.value as OrderStatus | 'open' | '')}>
              <option value="">{t('allStatuses')}</option>
              <option value="open">{t('openOrders')}</option>
              {ORDER_STATUSES.map((x) => <option key={x} value={x}>{t(`status.${x}` as Key)}</option>)}
            </select>
            <button className="ou-btn" onClick={() => setDlg({ k: 'order' })}><Icon name="plus" />{t('newOrder')}</button>
          </>
        ))}
        <div className="ou-panel-body op-tablewrap" tabIndex={0} aria-label={t('view.orders')}>
          {!orders.length ? <div className="ou-empty"><Icon name="download" /><b>{orderFilter ? t('noOrdersMatch') : t('empty.orders')}</b>{!orderFilter && <span>{t('emptyOrdersHint')}</span>}</div> : (
            <table className="ou-table op-orders">
              <colgroup><col className="op-c-po" /><col /><col className="op-c-status" /><col className="op-c-date" /><col className="op-c-date" /><col className="op-c-lines" /><col className="op-c-qty" /><col className="op-c-price" /></colgroup>
              <thead><tr><th>{t('col.order')}</th><th>{t('field.supplier')}</th><th>{t('col.status')}</th><th>{t('col.created')}</th><th>{t('col.orderedAt')}</th><th className="ou-num">{t('col.lines')}</th><th className="ou-num">{t('col.openQty')}</th><th className="ou-num">{t('col.total')}</th></tr></thead>
              <tbody>{orders.map((o) => (
                <tr key={o.id} data-order={o.number} aria-selected={o.id === selOrder} onClick={() => setSelOrder(o.id)}>
                  <td className="ou-mono">{o.number}</td>
                  <td title={o.reference ? `${o.supplier} · ${o.reference}` : o.supplier}>{o.supplier}{o.reference && <span className="op-dim"> · {o.reference}</span>}</td>
                  <td><StatusBadge s={o.status} t={t} /></td>
                  <td>{fmtDay(o.created_at, locale)}</td>
                  <td>{o.ordered_at ? fmtDay(o.ordered_at, locale) : ''}</td>
                  <td className="ou-num">{fmtCount(o.lines, locale)}</td>
                  <td className="ou-num">{isOpenOrder(o.status) ? fmtQty(o.open_qty, locale) : ''}</td>
                  <td className="ou-num" title={o.unpriced ? t('unpricedLines', { n: o.unpriced }) : undefined}>{fmtMoney(o.total, o.currency, locale)}{o.unpriced ? ' *' : ''}</td>
                </tr>
              ))}</tbody>
            </table>
          )}
        </div>
      </>
    );
  } else if (view === 'picks') {
    mainContent = picks.main;
  } else if (view === 'stocktakes') {
    mainContent = stocktakes.main;
  } else if (view === 'reports') {
    mainContent = (
      <>
        <ReportHead t={t} s={report} />
        <div className="ou-panel-body op-tablewrap" tabIndex={0} aria-label={t('view.reports')}>
          <ReportBody t={t} tErr={tErr} locale={locale} lang={lang} s={report} version={version} onArticle={(id) => { setView('articles'); setSel(id); }} />
        </div>
      </>
    );
  } else if (view === 'labels') {
    mainContent = (
      <>
        <LabelsHead t={t} templates={templates} tid={tid} setTid={setTid} skip={skip} setSkip={setSkip} sheet={sheet} busy={sheetBusy} canSave={!!outDir.trim()}
          onPrint={() => sheet && setPrinting({ svgs: sheet.pages, page: sheet.page_mm })} onPdf={() => void sheetPdf()} onPng={() => void sheetPngs()} />
        <div className="ou-panel-body op-tablewrap op-sheetwrap" tabIndex={0} aria-label={t('view.labels')}>
          <LabelsBody t={t} tErr={tErr} locale={locale} sheet={sheet} error={sheetErr} />
        </div>
      </>
    );
  } else {
    mainContent = (
      <>
        {head(t('view.suppliers'), t('countOf', { n: fmtCount(suppliers.length, locale) }), <button className="ou-btn" onClick={() => setDlg({ k: 'supplier', s: null })}><Icon name="plus" />{t('newSupplier')}</button>)}
        <div className="ou-panel-body op-tablewrap" tabIndex={0} aria-label={t('view.suppliers')}>
          {!suppliers.length ? <div className="ou-empty"><Icon name="link" /><b>{t('empty.suppliers')}</b></div> : (
            <table className="ou-table op-suppliers">
              <thead><tr><th>{t('field.name')}</th><th>{t('field.contact')}</th><th>{t('field.customer_number')}</th><th>{t('field.phone')}</th><th className="ou-num">{t('col.articles')}</th><th className="ou-num">{t('col.orders')}</th></tr></thead>
              <tbody>{suppliers.map((s) => (
                <tr key={s.id} aria-selected={s.id === selSup} onClick={() => setSelSup(s.id)} onDoubleClick={() => setDlg({ k: 'supplier', s })}>
                  <td>{s.name}</td><td>{s.contact}</td><td className="ou-mono">{s.customer_number}</td><td>{s.phone}</td><td className="ou-num">{fmtCount(s.articles, locale)}</td><td className="ou-num">{fmtCount(s.orders, locale)}</td>
                </tr>
              ))}</tbody>
            </table>
          )}
        </div>
      </>
    );
  }

  const relatedList = (
    <table className="ou-table ou-dense op-related">
      <thead><tr><th>{t('col.number')}</th><th>{t('col.name')}</th><th className="ou-num">{t('col.stock')}</th></tr></thead>
      <tbody>{related.map((a) => (
        <tr key={a.id} onClick={() => { setView(a.archived ? 'archived' : 'articles'); setSel(a.id); }}><td className="ou-mono">{a.number}</td><td>{a.name}</td><td className="ou-num">{fmtQty(a.stock, locale)} {a.unit}</td></tr>
      ))}</tbody>
    </table>
  );

  let details: React.ReactNode = <p className="op-side-note">{t('selectArticle')}</p>;
  if (view === 'locations') {
    details = location ? (
      <div className="op-details-body">
        <div className="op-dhead"><b className="ou-mono">{location.code}</b><span>{location.name}</span></div>
        <div className="op-actions">
          <button className="ou-btn" onClick={() => setDlg({ k: 'location', l: location })}>{t('edit')}</button>
          <button className="ou-btn ou-danger" onClick={() => setConfirm({ title: t('deleteLocationTitle', { c: location.code }), body: t('deleteLocationBody'), action: t('delete'), danger: true, run: () => void api.deleteLocation(location.id).then(() => { setSelLoc(null); return refresh(); }, fail) })}>{t('delete')}</button>
        </div>
        {location.notes && <p className="op-notes">{location.notes}</p>}
        <h4>{t('articlesHere')}</h4>
        {related.length ? relatedList : <p className="op-side-note">{t('nothingHere')}</p>}
      </div>
    ) : <p className="op-side-note">{t('selectLocation')}</p>;
  } else if (view === 'orders') {
    details = order ? (
      <div className="op-details-body" data-order-detail={order.order.number}>
        <div className="op-dhead"><b className="ou-mono">{order.order.number}</b><span>{order.order.supplier}</span><StatusBadge s={order.order.status} t={t} /></div>
        <div className="op-actions" role="toolbar" aria-label={t('orderActions')}>
          {orderAllows(order.order.status, 'edit') && <button className="ou-btn" onClick={() => setDlg({ k: 'line' })}><Icon name="plus" />{t('addLine')}</button>}
          {orderAllows(order.order.status, 'order') && <button className="ou-btn ou-primary" disabled={!order.lines.length} title={order.lines.length ? undefined : t('err.order_empty', { number: order.order.number })} onClick={() => orderStatus(order.order, 'ordered')}>{t('markOrdered')}</button>}
          {orderAllows(order.order.status, 'receive') && <button className="ou-btn ou-primary" onClick={() => setDlg({ k: 'receive' })}>{t('receiveGoods')}</button>}
          {orderAllows(order.order.status, 'cancel') && <button className="ou-btn ou-danger" onClick={() => orderStatus(order.order, 'cancelled')}>{t('cancelOrder')}</button>}
        </div>
        <div className="ou-props op-props">
          <span className="ou-key">{t('field.customer_number')}</span><span className="ou-val ou-mono">{order.order.customer_number || '–'}</span>
          <span className="ou-key">{t('field.reference')}</span><span className="ou-val">{order.order.reference || '–'}</span>
          <span className="ou-key">{t('col.created')}</span><span className="ou-val">{fmtDate(order.order.created_at, locale)}</span>
          <span className="ou-key">{t('col.orderedAt')}</span><span className="ou-val">{order.order.ordered_at ? fmtDate(order.order.ordered_at, locale) : '–'}</span>
          {order.order.closed_at && <><span className="ou-key">{t('col.closedAt')}</span><span className="ou-val">{fmtDate(order.order.closed_at, locale)}</span></>}
          <span className="ou-key">{t('col.total')}</span><span className="ou-val">{fmtMoney(order.order.total, order.order.currency, locale)}{order.order.unpriced ? ` (${t('unpricedLines', { n: order.order.unpriced })})` : ''}</span>
        </div>
        {order.order.notes && <p className="op-notes">{order.order.notes}</p>}
        <h4>{t('orderLines')}</h4>
        {order.lines.length ? (
          <LinesTable t={t} locale={locale} lines={order.lines} currency={order.order.currency}
            onDelete={orderAllows(order.order.status, 'edit') ? (l) => void api.deleteOrderLine(l.id).then(refresh, fail) : undefined} />
        ) : <p className="op-side-note">{t('noLines')}</p>}
        {order.receipts.length > 0 && (
          <>
            <h4>{t('receipts')}</h4>
            <table className="ou-table ou-dense op-receipts">
              <tbody>{order.receipts.map((m) => (
                <tr key={m.id} title={[m.reference, m.note].filter(Boolean).join(' · ')}><td>{fmtDay(m.at, locale)}</td><td className="ou-mono">{m.number}</td><td className="ou-num">{fmtQty(m.qty, locale)} {m.unit}</td><td>{m.to}</td></tr>
              ))}</tbody>
            </table>
          </>
        )}
        <h4>{t('orderHistory')}</h4>
        <ol className="op-events">
          {order.events.map((e) => <li key={e.id} data-event={e.kind}><span>{fmtDate(e.at, locale)}</span> <b>{t(`event.${e.kind}` as Key)}</b>{e.note && <span className="op-dim"> · {e.note}</span>}</li>)}
        </ol>
      </div>
    ) : <p className="op-side-note">{t('selectOrder')}</p>;
  } else if (view === 'picks') {
    details = picks.side;
  } else if (view === 'stocktakes') {
    details = stocktakes.side;
  } else if (view === 'reports') {
    details = <ReportSide t={t} tErr={tErr} lang={lang} s={report} delimiter={delimiter} dir={outDir} setDir={setOutDir} toast={toast} />;
  } else if (view === 'labels') {
    details = (
      <LabelsSide t={t} tErr={tErr} locale={locale} templates={templates} tid={tid} queue={queue} setQueue={setQueue} articles={allArticles} dir={outDir} setDir={setOutDir}
        onEdit={(x) => setDlg({ k: 'template', tpl: x })} perPage={tpl ? (tpl.sheet === 'a4' ? tpl.cols * tpl.rows : 1) : 1} labels={queueLabels} skip={skipN} toast={toast}
        onDelete={(x) => setConfirm({ title: t('deleteTemplateTitle', { n: x.name }), body: t('deleteTemplateBody'), action: t('delete'), danger: true, run: () => void api.deleteTemplate(x.id).then(loadTemplates, fail) })} />
    );
  } else if (view === 'suppliers') {
    details = supplier ? (
      <div className="op-details-body">
        <div className="op-dhead"><b>{supplier.name}</b><span>{supplier.contact}</span></div>
        <div className="op-actions">
          <button className="ou-btn" onClick={() => setDlg({ k: 'supplier', s: supplier })}>{t('edit')}</button>
          <button className="ou-btn ou-danger" onClick={() => setConfirm({ title: t('deleteSupplierTitle', { n: supplier.name }), body: t('deleteSupplierBody'), action: t('delete'), danger: true, run: () => void api.deleteSupplier(supplier.id).then(() => { setSelSup(null); return refresh(); }, fail) })}>{t('delete')}</button>
        </div>
        <div className="ou-props op-props">
          <span className="ou-key">{t('field.customer_number')}</span><span className="ou-val ou-mono">{supplier.customer_number || '–'}</span>
          <span className="ou-key">{t('field.phone')}</span><span className="ou-val">{supplier.phone || '–'}</span>
          <span className="ou-key">{t('field.email')}</span><span className="ou-val">{supplier.email || '–'}</span>
          <span className="ou-key">{t('field.website')}</span><span className="ou-val">{supplier.website || '–'}</span>
        </div>
        {supplier.notes && <p className="op-notes">{supplier.notes}</p>}
        <h4>{t('articlesFromSupplier')}</h4>
        {related.length ? relatedList : <p className="op-side-note">{t('nothingHere')}</p>}
      </div>
    ) : <p className="op-side-note">{t('selectSupplier')}</p>;
  } else if (article && detail) {
    const value = stockValue(article);
    details = (
      <div className="op-detail">
        <div className="op-dhead">
          <b className="ou-mono">{article.number}</b>
          <span title={article.name}>{article.name}</span>
          {article.archived ? <span className="ou-badge">{t('archived')}</span> : article.low ? <span className="ou-badge ou-warn">{t('belowMin')}</span> : null}
        </div>
        <div className="op-actions" role="toolbar" aria-label={t('stockActions')}>
          {article.archived ? (
            <button className="ou-btn" onClick={() => void archive(article, false)}><Icon name="undo" />{t('unarchive')}</button>
          ) : (['receipt', 'issue', 'adjustment', 'transfer'] as MoveKind[]).map((k) => (
            <button key={k} className="ou-btn" title={t(`keys.${k}` as Key)} onClick={() => openMove(k)}>{t(`kind.${k}` as Key)}</button>
          ))}
          <button className="ou-btn op-edit" aria-label={t('edit')} title={`${t('edit')} (F2)`} onClick={() => setDlg({ k: 'article', a: article })}><Icon name="pencil" /></button>
        </div>
        <div className="ou-tabs" role="tablist" aria-label={t('details')}>
          {(['details', 'stock', 'history', 'suppliers', 'files', 'label'] as Tab[]).map((x) => (
            <button key={x} role="tab" aria-selected={tab === x} onClick={() => setTab(x)}>{t(`tab.${x}` as Key)}{x === 'history' ? ` (${detail.history.length})` : x === 'files' && article.attachments ? ` (${article.attachments})` : ''}</button>
          ))}
        </div>
        <div className="ou-panel-body op-tabbody">
          {tab === 'details' && (
            <div className="ou-props op-props">
              <span className="ou-key">{t('col.stock')}</span><span className="ou-val"><b>{fmtQty(article.stock, locale)} {article.unit}</b></span>
              <span className="ou-key">{t('field.min_stock')}</span><span className="ou-val">{article.min_stock ? `${fmtQty(article.min_stock, locale)} ${article.unit}` : t('notSet')}</span>
              <span className="ou-key">{t('col.onOrder')}</span><span className="ou-val" data-testid="on-order"><OnOrder t={t} locale={locale} a={article} /></span>
              <span className="ou-key">{t('field.category')}</span><span className="ou-val">{article.category || '–'}</span>
              <span className="ou-key">{t('field.location')}</span><span className="ou-val">{place(article) || '–'}</span>
              <span className="ou-key">{t('field.manufacturer')}</span><span className="ou-val">{[article.manufacturer, article.manufacturer_number].filter(Boolean).join(' · ') || '–'}</span>
              <span className="ou-key">{t('field.supplier')}</span><span className="ou-val">{[article.supplier, article.supplier_number].filter(Boolean).join(' · ') || '–'}</span>
              <span className="ou-key">{t('field.price')}</span><span className="ou-val">{article.price == null ? t('notSet') : `${fmtMoney(article.price, article.currency, locale)} / ${article.unit}`}</span>
              <span className="ou-key">{t('stockValue')}</span><span className="ou-val">{value == null ? t('noPrice') : fmtMoney(value, article.currency, locale)}</span>
              <span className="ou-key">{t('field.gtin')}</span><span className="ou-val ou-mono" data-testid="gtin">{article.gtin || '–'}</span>
              <span className="ou-key">{t('field.barcode')}</span><span className="ou-val ou-mono">{article.barcode || '–'}</span>
              <span className="ou-key">{t('changed')}</span><span className="ou-val">{fmtDate(article.updated_at, locale)}</span>
              {article.notes && <><span className="ou-key">{t('field.notes')}</span><span className="ou-val op-multiline">{article.notes}</span></>}
            </div>
          )}
          {tab === 'details' && (
            <div className="op-actions op-secondary">
              {article.archived
                ? <button className="ou-btn ou-danger" onClick={() => remove(article)}><Icon name="trash" />{t('delete')}</button>
                : <button className="ou-btn" onClick={() => void archive(article, true)}><Icon name="trash" />{t('archive')}</button>}
            </div>
          )}
          {tab === 'stock' && (detail.stock.length ? (
            <table className="ou-table ou-dense op-stock">
              <thead><tr><th>{t('field.location')}</th><th>{t('field.description')}</th><th className="ou-num">{t('col.qty')}</th></tr></thead>
              <tbody>{detail.stock.map((s) => <tr key={s.location_id}><td className="ou-mono">{s.code}</td><td>{s.name}</td><td className="ou-num">{fmtQty(s.qty, locale)} {article.unit}</td></tr>)}</tbody>
              <tfoot><tr><td colSpan={2}>{t('total')}</td><td className="ou-num">{fmtQty(article.stock, locale)} {article.unit}</td></tr></tfoot>
            </table>
          ) : <p className="op-side-note">{t('noStock')}</p>)}
          {tab === 'history' && (detail.history.length ? (
            <table className="ou-table ou-dense op-history">
              <colgroup><col className="op-c-day" /><col className="op-c-kind" /><col className="op-c-hq" /><col className="op-c-hq" /><col /></colgroup>
              <thead><tr><th>{t('col.time')}</th><th>{t('col.kind')}</th><th className="ou-num">{t('col.change')}</th><th className="ou-num">{t('col.balance')}</th><th>{t('col.where')}</th></tr></thead>
              <tbody>{detail.history.map((m) => (
                <tr key={m.id} title={[fmtDate(m.at, locale), m.reason, m.reference, m.note].filter(Boolean).join(' · ')}>
                  <td>{fmtDay(m.at, locale)}</td>
                  <td><KindBadge k={m.kind} t={t} /></td>
                  <td className="ou-num">{m.kind === 'transfer' ? '±0' : fmtDelta(m.delta, locale)}</td>
                  <td className="ou-num">{fmtQty(m.balance ?? 0, locale)}</td>
                  <td className="op-where">{m.from && m.to ? `${m.from} → ${m.to}` : m.from ?? m.to}{m.reason || m.reference ? ` · ${[m.reason, m.reference].filter(Boolean).join(' · ')}` : ''}</td>
                </tr>
              ))}</tbody>
            </table>
          ) : <p className="op-side-note">{t('noHistory')}</p>)}
          {tab === 'suppliers' && (
            <SuppliersTab t={t} tErr={tErr} locale={locale} article={article} version={version} onEdit={(item) => setDlg({ k: 'supplierArticle', item })} onOpenOrder={openOrder}
              confirm={setConfirm} toast={toast} />
          )}
          {tab === 'files' && <FilesTab t={t} tErr={tErr} locale={locale} article={article} onChanged={() => void refresh()} confirm={setConfirm} toast={toast} />}
          {tab === 'label' && (
            <div className="op-label">
              <div className="op-label-bar">
                <select className="ou-select" aria-label={t('labelSize')} value={labelSize} onChange={(e) => setLabelSize(e.target.value)}>
                  {(info?.label_sizes ?? []).map((s) => <option key={s.id} value={s.id}>{s.w} × {s.h} mm</option>)}
                </select>
                <select className="ou-select" aria-label={t('labelCode')} value={labelCode} onChange={(e) => setLabelCode(e.target.value as LabelCode)}>
                  {(['qr', 'qr_code128'] as LabelCode[]).map((c) => <option key={c} value={c}>{t(`code.${c}` as Key)}</option>)}
                </select>
                <button className="ou-btn" onClick={() => void printLabels([article])}><Icon name="copy" />{t('print')}</button>
                <button className="ou-btn" onClick={() => addToQueue(article)} title={t('addToSheetHint')}><Icon name="plus" />{t('addToSheet')}</button>
              </div>
              {label && label.id === article.id ? (
                <>
                  <img className="op-label-svg" src={svgDataUrl(label.svg)} alt={t('labelAlt', { n: article.number })} />
                  <p className="op-side-note op-label-note">{t('labelNote', { c: article.number })}</p>
                  {label.code128 && (
                    <p className="op-side-note op-label-note" data-code128={label.code128.check}>
                      {t('code128Info', { s: label.code128.set, c: label.code128.text, k: label.code128.check, n: label.code128.modules, m: fmtNumber(label.code128.module_mm, locale, 2, 3) })} {t('code128Untested')}
                    </p>
                  )}
                  {label.code128?.narrow && <p className="op-side-note op-label-warn">{t('code128Narrow')}</p>}
                  {article.gtin && <p className="op-side-note op-label-note" data-ean={article.gtin}>{t('eanInfo', { c: article.gtin, k: article.gtin.length === 8 ? 'EAN-8' : 'EAN-13', d: article.gtin[article.gtin.length - 1] })}</p>}
                  {label.code128_error && <p className="op-side-note op-label-warn" data-code128-error>{t('code128Unavailable', { r: tErr(label.code128_error) })}</p>}
                  <div className="op-label-save">
                    <input className="ou-input ou-mono" aria-label={t('labelFolder')} placeholder={t('labelFolder')} value={labelDir} onChange={(e) => setLabelDir(e.target.value)} spellCheck={false} />
                    <button className="ou-btn" disabled={!labelDir.trim()} onClick={() => void saveLabel('svg')}>{t('saveSvg')}</button>
                    <button className="ou-btn" disabled={!labelDir.trim()} onClick={() => void saveLabel('png')}>{t('savePng')}</button>
                    {label.code128 && <button className="ou-btn" disabled={!labelDir.trim()} onClick={() => void saveLabel('code128_png')}>{t('saveCode128Png')}</button>}
                    {article.gtin && <button className="ou-btn" disabled={!labelDir.trim()} onClick={() => void saveLabel('ean_png')}>{t('saveEanPng')}</button>}
                  </div>
                  <img className="op-label-png" src={label.png} alt={t('qrAlt', { n: article.number })} />
                </>
              ) : <span className="ou-spinner" />}
            </div>
          )}
        </div>
      </div>
    );
  }

  const valueText = totals ? (totals.value.length ? totals.value.map(([c, v]) => fmtMoney(v, c, locale)).join(' · ') : t('noValue')) : '';

  return (
    <div className="ou-app op-app">
      <div className="ou-toolbar op-toolbar" role="toolbar" aria-label="OpenParts">
        <Brand />
        <span className="ou-sep" />
        <div className="ou-search op-search">
          <Icon name="search" />
          <input ref={searchRef} className="ou-input" type="search" aria-label={t('search')} placeholder={t('searchPlaceholder')} value={q} spellCheck={false}
            onChange={(e) => { setQ(e.target.value); if (!isArticleView) setView('articles'); }}
            onKeyDown={(e) => { if (e.key === 'Enter' && q.trim()) { e.preventDefault(); void onScan(q.trim()); } if (e.key === 'Escape') setQ(''); }} />
          <kbd>Ctrl F</kbd>
        </div>
        <span className="ou-sep" />
        <button className="ou-btn" title={`${t('newArticle')} (Ctrl+N)`} aria-label={t('newArticle')} onClick={() => setDlg({ k: 'article', a: null })}><Icon name="plus" /><span>{t('newArticle')}</span></button>
        {(['receipt', 'issue', 'adjustment', 'transfer'] as MoveKind[]).map((k) => (
          <button key={k} className="ou-btn op-tb-move" disabled={!canMove} title={canMove ? t(`keys.${k}` as Key) : t('selectArticleFirst')} onClick={() => openMove(k)}>{t(`kind.${k}` as Key)}</button>
        ))}
        <span className="ou-grow" />
        <button className="ou-btn" title={t('import')} aria-label={t('import')} onClick={() => setDlg({ k: 'import' })}><Icon name="download" /><span>{t('import')}</span></button>
        <button className="ou-btn" title={t('export')} aria-label={t('export')} onClick={() => setDlg({ k: 'export' })}><Icon name="open" /><span>{t('export')}</span></button>
        <button className="ou-btn" title={t('backup')} aria-label={t('backup')} onClick={() => setDlg({ k: 'backup' })}><Icon name="shield" /><span>{t('backup')}</span></button>
        <button className="ou-icon-btn" aria-label={t('settings')} title={t('settings')} onClick={() => setDlg({ k: 'settings' })}><Icon name="gear" /></button>
      </div>
      <div className="ou-workspace">
        <aside className="ou-panel ou-side" style={{ flex: `0 0 ${sideW}px` }}>
          <div className="ou-panel-body">
            <nav className="ou-nav" aria-label={t('navigation')}>
              <h4>{t('nav.inventory')}</h4>
              {nav.map((n) => (
                <button key={n.v} aria-current={view === n.v ? 'page' : undefined} onClick={() => go(n.v)}>
                  <Icon name={n.icon} /><span className="ou-trunc">{t(`view.${n.v}` as Key)}</span>
                  {n.n != null && <span className={`ou-count${n.v === 'low' && n.n > 0 ? ' op-count-warn' : ''}`}>{fmtCount(n.n, locale)}</span>}
                </button>
              ))}
              <h4>{t('nav.warehouse')}</h4>
              {warehouse.map((n) => (
                <button key={n.v} aria-current={view === n.v ? 'page' : undefined} onClick={() => go(n.v)}>
                  <Icon name={n.icon} /><span className="ou-trunc">{t(`view.${n.v}` as Key)}</span>
                  {n.n != null && n.n > 0 && <span className="ou-count">{fmtCount(n.n, locale)}</span>}
                </button>
              ))}
              <h4>{t('nav.master')}</h4>
              {master.map((n) => (
                <button key={n.v} aria-current={view === n.v ? 'page' : undefined} onClick={() => go(n.v)}>
                  <Icon name={n.icon} /><span className="ou-trunc">{t(`view.${n.v}` as Key)}</span>
                  {n.n != null && <span className="ou-count">{fmtCount(n.n, locale)}</span>}
                </button>
              ))}
              <h4>{t('nav.work')}</h4>
              {work.map((n) => (
                <button key={n.v} aria-current={view === n.v ? 'page' : undefined} onClick={() => go(n.v)}>
                  <Icon name={n.icon} /><span className="ou-trunc">{t(`view.${n.v}` as Key)}</span>
                  {n.n != null && n.n > 0 && <span className="ou-count">{fmtCount(n.n, locale)}</span>}
                </button>
              ))}
              {categories.length > 0 && <h4>{t('nav.categories')}</h4>}
              {categories.map((c) => (
                <button key={c.name} className="op-cat" aria-current={isArticleView && category === c.name ? 'page' : undefined} onClick={() => { if (!isArticleView || view === 'archived') setView('articles'); setCategory(category === c.name ? null : c.name); }}>
                  <span className="ou-trunc">{c.name}</span><span className="ou-count">{fmtCount(c.count, locale)}</span>
                </button>
              ))}
            </nav>
          </div>
        </aside>
        <div {...sideHandle} aria-label={t('resizeNav')} />
        <main className="ou-panel op-main">
          {mainContent}
          <Toasts items={toasts} dismiss={(id) => setToasts((l) => l.filter((x) => x.id !== id))} />
        </main>
        <div {...detHandle} aria-label={t('resizeDetails')} />
        <aside className="ou-panel op-details" style={{ flex: `0 0 ${detW}px` }} aria-label={t('details')}>
          <div className="ou-panel-head">{t('details')}</div>
          <div className="ou-panel-body op-details-scroll">{details}</div>
        </aside>
      </div>
      <footer className="ou-statusbar">
        <span className="op-sb-db" title={info?.database ?? ''}>{info ? t('sbDatabase', { p: info.database }) : t('sbLoading')}</span>
        {totals && <span className="op-sb-item">{t('sbArticles', { n: fmtCount(totals.articles, locale) })}</span>}
        {totals && <span className={`op-sb-item${totals.low ? ' op-warn' : ''}`}>{t('sbLow', { n: fmtCount(totals.low, locale) })}</span>}
        {totals && <span className="op-sb-item op-sb-value" title={totals.unpriced ? t('unpriced', { n: totals.unpriced }) : undefined}>{t('sbValue', { v: valueText })}{totals.unpriced ? ` (${t('unpriced', { n: totals.unpriced })})` : ''}</span>}
        <span className="ou-grow" />
        <button className={`op-sb-check${check && !check.ok ? ' op-bad' : ''}`} onClick={() => void runCheck(true)} title={t('checkHint')}>
          {!check ? t('checkPending') : check.ok ? t('checkOkAt', { d: fmtDate(check.checked_at, locale) }) : t('checkBadShort', { d: check.differences.length + check.integrity.length + check.negative_steps })}
        </button>
      </footer>
      {menu && (
        <div className="ou-menu op-menu" role="menu" style={{ left: Math.min(menu.x, window.innerWidth - 240), top: Math.min(menu.y, window.innerHeight - 300) }} onClick={(e) => e.stopPropagation()}>
          {!menu.a.archived && (['receipt', 'issue', 'adjustment', 'transfer'] as MoveKind[]).map((k) => (
            <button key={k} role="menuitem" onClick={() => { setMenu(null); openMove(k, menu.a); }}>{t(`kind.${k}` as Key)}…<kbd>{t(`keys.${k}` as Key)}</kbd></button>
          ))}
          {!menu.a.archived && <hr />}
          <button role="menuitem" onClick={() => { setMenu(null); setDlg({ k: 'article', a: menu.a }); }}>{t('edit')}…<kbd>F2</kbd></button>
          <button role="menuitem" onClick={() => { setMenu(null); setSel(menu.a.id); setTab('label'); }}>{t('showLabel')}</button>
          <button role="menuitem" onClick={() => { setMenu(null); setSel(menu.a.id); setTab('history'); }}>{t('showHistory')}</button>
          <button role="menuitem" onClick={() => { setMenu(null); addToQueue(menu.a); }}>{t('addToSheet')}</button>
          <hr />
          {menu.a.archived
            ? <button role="menuitem" onClick={() => { setMenu(null); void archive(menu.a, false); }}>{t('unarchive')}</button>
            : <button role="menuitem" onClick={() => { setMenu(null); void archive(menu.a, true); }}>{t('archive')}</button>}
        </div>
      )}
      {dlg?.k === 'article' && (
        <ArticleDialog t={t} tErr={tErr} article={dlg.a} initialNumber={dlg.number} locations={locations} suppliers={suppliers} categories={categories.map((c) => c.name)}
          onClose={() => setDlg(null)} onSaved={(a) => { setDlg(null); toast('ok', t('savedArticle', { n: a.number })); if (!isArticleView || a.archived !== (view === 'archived')) setView('articles'); setSel(a.id); void refresh(); void loadDetail(a.id); }} />
      )}
      {dlg?.k === 'move' && article && detail && (
        <MoveDialog key={article.id} t={t} tErr={tErr} locale={locale} kind={dlg.kind} article={article} stock={detail.stock} locations={locations}
          onClose={() => setDlg(null)} onDone={(m) => { setDlg(null); toast('ok', t('booked'), m); void refresh(); }} />
      )}
      {dlg?.k === 'location' && <LocationDialog t={t} tErr={tErr} location={dlg.l} onClose={() => setDlg(null)} onSaved={(id) => { setDlg(null); setSelLoc(id); void refresh(); }} />}
      {dlg?.k === 'supplier' && <SupplierDialog t={t} tErr={tErr} supplier={dlg.s} onClose={() => setDlg(null)} onSaved={(id) => { setDlg(null); setSelSup(id); void refresh(); }} />}
      {dlg?.k === 'import' && <ImportDialog t={t} tErr={tErr} locale={locale} onClose={() => setDlg(null)} onImported={(m) => { setDlg(null); toast('ok', t('importedTitle'), m); void refresh(); void runCheck(); }} />}
      {dlg?.k === 'export' && <ExportDialog t={t} tErr={tErr} delimiter={delimiter} onClose={() => setDlg(null)} onDone={(title, p) => { setDlg(null); toast('ok', title, p); }} />}
      {dlg?.k === 'backup' && <BackupDialog t={t} tErr={tErr} locale={locale} onClose={() => setDlg(null)} onBackup={(m) => toast('ok', t('backupCreated'), m)} onRestore={doRestore} />}
      {dlg?.k === 'settings' && (
        <SettingsDialog t={t} lang={lang} setLang={setLang} theme={theme} setTheme={setTheme} delimiter={delimiter} setDelimiter={setDelimiter}
          labelSize={labelSize} setLabelSize={setLabelSize} sizes={info?.label_sizes ?? []} info={info} onClose={() => setDlg(null)} />
      )}
      {dlg?.k === 'order' && <OrderDialog t={t} tErr={tErr} suppliers={suppliers} onClose={() => setDlg(null)} onSaved={(id) => { setDlg(null); setOrderFilter(''); setSelOrder(id); void refresh(); }} />}
      {dlg?.k === 'line' && order && <LineDialog t={t} tErr={tErr} locale={locale} order={order.order} articles={allArticles} onClose={() => setDlg(null)} onSaved={() => { setDlg(null); void refresh(); }} />}
      {dlg?.k === 'receive' && order && (
        <ReceiveDialog t={t} tErr={tErr} locale={locale} detail={order} locations={locations} onClose={() => setDlg(null)}
          onDone={(m) => { setDlg(null); toast('ok', t('booked'), m); void refresh(); void runCheck(); }} />
      )}
      {dlg?.k === 'supplierArticle' && article && (
        <SupplierArticleDialog t={t} tErr={tErr} article={article} item={dlg.item} suppliers={suppliers} onClose={() => setDlg(null)} onSaved={() => { setDlg(null); void refresh(); }} />
      )}
      {dlg?.k === 'template' && <TemplateDialog t={t} tErr={tErr} template={dlg.tpl} onClose={() => setDlg(null)} onSaved={(x) => { setDlg(null); setTid(x.id); void loadTemplates(); setVersion((v) => v + 1); }} />}
      <Confirm spec={confirm} cancelLabel={t('cancel')} onClose={() => setConfirm(null)} />
      {printing.svgs.length > 0 && (
        <div className={`op-print${printing.page ? ' op-print-sheet' : ''}`} aria-hidden="true">
          {printing.page && <style>{`@page { size: ${printing.page[0]}mm ${printing.page[1]}mm; margin: 0; }`}</style>}
          {printing.svgs.map((s, i) => <img key={i} src={svgDataUrl(s)} alt="" style={printing.page ? { width: `${printing.page[0]}mm`, height: `${printing.page[1]}mm` } : undefined} />)}
        </div>
      )}
    </div>
  );
}

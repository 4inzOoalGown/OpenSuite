import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { Icon, Toasts, useSplitter, type Toast } from '@openui/react';
import { api, isDesktop, type Defaults, type Device, type Flag, type Format, type Inventory, type Module, type Source, type Status, type What } from './api';
import { DataTable, Menubar, MenuList, Modal, type Col, type Menu, type MenuItem } from './components';
import { initialLang, translate, type Key, type Lang } from './i18n';
import { PAGES, STATUSES, VIEWS, changesName, classCounts, exportName, filterDevices, filterModules, flagTone, fmtDate, fmtDateTime, fmtInt, fmtKib, joinPath, statusTone, viewCounts, type Page, type View } from './model';
import { ChangeInspector, ChangesMain, ComputerMain, SnapshotsDialog, useChanges, useComputer, type Loaded } from './pages';

type Tr = (k: Key, v?: Record<string, string | number>) => string;
type Theme = 'system' | 'light' | 'dark';
type ModRow = Module & { id: string };

const VIEW_ICON: Record<View, string> = { all: 'apps', problem: 'alert', unsigned: 'shield', no_driver: 'x', not_present: 'stop', tainted: 'alert', modules: 'box' };

const PAGE_ICON: Record<Page, string> = { devices: 'apps', changes: 'undo', computer: 'file' };
const AUTO_KEY = 'opendriver.autoSnapshot';

const errText = (e: unknown) => String((e as Error)?.message ?? e);

function applyTheme(theme: Theme) {
  if (theme === 'system') document.documentElement.removeAttribute('data-theme');
  else document.documentElement.setAttribute('data-theme', theme);
}

function Brand() {
  return (
    <div className="od-brand">
      <svg viewBox="0 0 18 18" aria-hidden="true"><rect x="1" y="1" width="16" height="16" rx="3.5" fill="var(--ou-accent)" /><rect x="5.5" y="5.5" width="7" height="7" rx="1" fill="none" stroke="var(--ou-accent-text)" strokeWidth="1.2" /><rect x="7.6" y="7.6" width="2.8" height="2.8" fill="var(--ou-accent-text)" /><path d="M7.5 5.5V3.6M10.5 5.5V3.6M7.5 14.4v-1.9M10.5 14.4v-1.9M5.5 7.5H3.6M5.5 10.5H3.6M14.4 7.5h-1.9M14.4 10.5h-1.9" stroke="var(--ou-accent-text)" strokeWidth="1.1" strokeLinecap="round" /></svg>
      OpenDriver
    </div>
  );
}

function StatusBadge({ s, t }: { s: Status | null; t: Tr }) {
  const k = s ?? 'unknown';
  return <span className={`ou-badge ${statusTone(s)}`} data-status={k}>{t(`status.${k}` as Key)}</span>;
}

function FlagBadge({ f, t }: { f: Flag; t: Tr }) {
  return <span className={`ou-badge ${flagTone(f)}`} data-flag={f}>{t(`flag.${f}` as Key)}</span>;
}

function Props({ rows, t }: { rows: [Key, ReactNode][]; t: Tr }) {
  return (
    <table className="ou-table od-props">
      <tbody>
        {rows.map(([k, v]) => (
          <tr key={k} data-prop={k.slice(2)}>
            <th>{t(k)}</th>
            <td>{v == null || v === '' ? <span className="ou-muted od-na">{t('notReported')}</span> : v}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

const mono = (s: string | null | undefined) => (s ? <code className="ou-mono">{s}</code> : null);
const yesNo = (b: boolean | null, t: Tr) => (b == null ? null : b ? t('yes') : t('no'));

function DeviceInspector({ d, lang, linux, t }: { d: Device; lang: Lang; linux: boolean; t: Tr }) {
  const rows: [Key, ReactNode][] = linux
    ? [['p.class', d.class], ['p.bus', d.bus], ['p.manufacturer', d.manufacturer], ['p.driver', mono(d.driver)], ['p.module', mono(d.module)],
      ['p.builtin', d.builtin == null ? null : d.builtin ? t('builtin') : t('loadable')], ['p.version', d.version], ['p.taint', mono(d.taint)],
      ['p.signed', yesNo(d.signed, t)], ['p.modalias', mono(d.modalias)], ['p.path', mono(d.path)], ['p.id', mono(d.id)]]
    : [['p.class', d.class], ['p.manufacturer', d.manufacturer], ['p.status_text', d.status_text], ['p.driver', mono(d.driver)], ['p.provider', d.provider],
      ['p.version', d.version], ['p.date', d.date ? fmtDate(d.date, lang) : null], ['p.inf', mono(d.inf)], ['p.signed', yesNo(d.signed, t)],
      ['p.signer', d.signer], ['p.id', mono(d.id)]];
  if (d.class_reported) rows.splice(1, 0, ['p.class_reported', d.class_reported]);
  return (
    <div className="od-insp">
      <div className="od-insp-head">
        <b>{d.name}</b>
        <div className="od-insp-tags"><StatusBadge s={d.status} t={t} />{d.flags.filter((f) => f !== d.status).map((f) => <FlagBadge key={f} f={f} t={t} />)}</div>
      </div>
      {d.problem && (
        <div className={`ou-inline-msg ${d.problem.code === 45 ? '' : 'ou-error'} od-problem`} data-problem={d.problem.code}>
          <Icon name="alert" /><span><b>{t('problemCode', { c: d.problem.code })}:</b> {d.problem.meaning}</span>
        </div>
      )}
      <section><h4>{t('properties')}</h4><Props rows={rows} t={t} /></section>
      <section>
        <h4>{t('hardwareIds')}</h4>
        {d.hardware_ids.length ? <ul className="od-ids">{d.hardware_ids.map((h) => <li key={h}><code className="ou-mono">{h}</code></li>)}</ul>
          : <p className="ou-muted od-na">{t('notReported')}</p>}
      </section>
    </div>
  );
}

function ModuleInspector({ m, devices, lang, t, onDevice }: { m: Module; devices: Device[]; lang: Lang; t: Tr; onDevice: (id: string) => void }) {
  const bound = devices.filter((d) => d.module === m.name);
  return (
    <div className="od-insp">
      <div className="od-insp-head">
        <b className="ou-mono">{m.name}</b>
        {m.taint && <div className="od-insp-tags"><FlagBadge f="tainted" t={t} /></div>}
      </div>
      <section><h4>{t('properties')}</h4><Props t={t} rows={[
        ['p.size', m.size == null ? null : `${fmtKib(m.size, lang)} (${fmtInt(m.size, lang)} B)`], ['p.refcount', m.refcount == null ? null : fmtInt(m.refcount, lang)],
        ['p.state', m.state], ['p.modversion', m.version], ['p.srcversion', mono(m.srcversion)], ['p.taint', mono(m.taint)], ['p.devices', fmtInt(m.devices, lang)],
      ]} /></section>
      {m.taint_meaning.length > 0 && <section><h4>{t('taintMeaning')}</h4><ul className="od-ids">{m.taint_meaning.map((x) => <li key={x}>{x}</li>)}</ul></section>}
      <section><h4>{t('usedBy')}</h4>{m.used_by.length ? <ul className="od-ids">{m.used_by.map((x) => <li key={x}><code className="ou-mono">{x}</code></li>)}</ul> : <p className="ou-muted">{t('none')}</p>}</section>
      <section>
        <h4>{t('devicesUsing')}</h4>
        {bound.length ? <ul className="od-ids">{bound.map((d) => <li key={d.id}><button className="od-link" onClick={() => onDevice(d.id)}>{d.name}</button></li>)}</ul> : <p className="ou-muted">{t('none')}</p>}
      </section>
    </div>
  );
}

export function App() {
  const [lang, setLang] = useState<Lang>(initialLang);
  const [theme, setTheme] = useState<Theme>(() => (localStorage.getItem('opendriver.theme') as Theme) ?? 'system');
  const t = useCallback<Tr>((k, v) => translate(lang, k, v), [lang]);
  const [src, setSrc] = useState<Source>({ example: false, fixture: null });
  const [inv, setInv] = useState<Inventory | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [defaults, setDefaults] = useState<Defaults | null>(null);
  const [loaded, setLoaded] = useState<Loaded | null>(null);
  const [page, setPage] = useState<Page>('devices');
  const [what, setWhat] = useState<What | 'all'>('all');
  const [changeSel, setChangeSel] = useState<string | null>(null);
  const [manage, setManage] = useState(false);
  const [view, setView] = useState<View>('all');
  const [cls, setCls] = useState<string | null>(null);
  const [statusFilter, setStatusFilter] = useState<Status | 'all'>('all');
  const [q, setQ] = useState('');
  const [sel, setSel] = useState<string | null>(null);
  const [modSel, setModSel] = useState<string | null>(null);
  const [showErrors, setShowErrors] = useState(false);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [exp, setExp] = useState<{ what: 'inventory' | 'changes'; format: Format; path: string; overwrite: boolean; busy: boolean; done: { path: string; bytes: number } | null; err: string | null } | null>(null);
  const [about, setAbout] = useState(false);
  const [ctx, setCtx] = useState<{ x: number; y: number; items: MenuItem[] } | null>(null);
  const [sideW, sideHandle] = useSplitter(190, 150, 360, 'before', 'opendriver.sideWidth');
  const [insW, insHandle] = useSplitter(Math.round(Math.min(560, Math.max(320, window.innerWidth * 0.25))), 300, 900, 'after', 'opendriver.inspectorWidth');
  const searchRef = useRef<HTMLInputElement>(null);
  const mainRef = useRef<HTMLElement>(null);
  const [mainW, setMainW] = useState(1000);

  const toast = useCallback((x: Omit<Toast, 'id'>) => {
    const id = Date.now() + Math.random();
    setToasts((l) => [...l.slice(-2), { ...x, id }]);
    setTimeout(() => setToasts((l) => l.filter((y) => y.id !== id)), x.kind === 'error' ? 9000 : 4000);
  }, []);

  const loadSeq = useRef(0);
  const load = useCallback(async (s: Source, l: Lang, notify = false) => {
    const n = ++loadSeq.current;
    const auto = !s.example && !s.fixture && !sessionStorage.getItem(AUTO_KEY);
    if (auto) sessionStorage.setItem(AUTO_KEY, '1');
    setLoading(true);
    try {
      const r = await api.inventory(l, s, auto);
      if (r.auto_snapshot?.state === 'failed') toast({ kind: 'error', title: t('snapshotFailed'), text: r.auto_snapshot.error ?? '' });
      if (n !== loadSeq.current) return;
      setInv(r);
      setError(null);
      setSel((cur) => (cur && r.devices.some((d) => d.id === cur) ? cur : r.devices[0]?.id ?? null));
      setModSel((cur) => (cur && r.modules.some((m) => m.name === cur) ? cur : r.modules[0]?.name ?? null));
      if (notify) toast({ kind: 'ok', title: t('refreshed') });
    } catch (e) {
      if (n === loadSeq.current) setError(errText(e));
    } finally {
      if (n === loadSeq.current) {
        setLoading(false);
        setLoaded({ src: s, lang: l });
      }
    }
  }, [t, toast]);

  useEffect(() => { api.defaults().then(setDefaults).catch((e) => setError(errText(e))); }, []);
  useEffect(() => { void load(src, lang); }, [src, lang]);
  useEffect(() => { applyTheme(theme); localStorage.setItem('opendriver.theme', theme); }, [theme]);
  useEffect(() => { document.documentElement.lang = lang; localStorage.setItem('opendriver.lang', lang); }, [lang]);
  useEffect(() => { setCls(null); setView('all'); setShowErrors(false); }, [src]);
  useEffect(() => {
    const el = mainRef.current;
    if (!el) return;
    const ro = new ResizeObserver(() => setMainW(el.clientWidth));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const ch = useChanges(page === 'changes', loaded, t, toast);
  const computer = useComputer(page === 'computer', loaded);
  const change = ch.cmp?.changes.find((c) => c.key === changeSel) ?? null;
  const canExportChanges = page === 'changes' && !!ch.sides && !ch.busy;

  const devices = inv?.devices ?? [];
  const modules = inv?.modules ?? [];
  const linux = inv?.platform === 'linux';
  const showModules = view === 'modules';
  const shown = useMemo(() => filterDevices(devices, view, cls, statusFilter, q), [devices, view, cls, statusFilter, q]);
  const shownMods: ModRow[] = useMemo(() => filterModules(modules, q).map((m) => ({ ...m, id: m.name })), [modules, q]);
  const counts = useMemo(() => viewCounts(devices, modules), [devices, modules]);
  const classes = useMemo(() => classCounts(devices), [devices]);
  const dev = devices.find((d) => d.id === sel) ?? null;
  const mod = modules.find((m) => m.name === modSel) ?? null;
  const navViews = VIEWS.filter((v) => (v === 'tainted' || v === 'modules' ? linux : v !== 'not_present' || !linux));

  const openExport = (format: Format) => {
    const dir = defaults?.exports ?? '';
    setExp({ what: 'inventory', format, path: dir ? joinPath(dir, exportName(Math.floor(Date.now() / 1000), format)) : '', overwrite: false, busy: false, done: null, err: null });
  };
  const openChangesExport = () => {
    const dir = defaults?.exports ?? '';
    setExp({ what: 'changes', format: 'csv', path: dir ? joinPath(dir, changesName(Math.floor(Date.now() / 1000))) : '', overwrite: false, busy: false, done: null, err: null });
  };
  const exportPage = () => { if (page !== 'changes') openExport('csv'); else if (canExportChanges) openChangesExport(); };
  const runExport = async () => {
    if (!exp) return;
    setExp({ ...exp, busy: true, err: null });
    try {
      const path = exp.path.trim() || null;
      const r = exp.what === 'changes' && ch.sides ? await api.exportChanges(lang, src, ch.sides[0], ch.sides[1], path, exp.overwrite)
        : await api.exportReport(lang, src, exp.format, path, exp.overwrite);
      setExp({ ...exp, busy: false, done: { path: r.path, bytes: r.bytes }, err: null });
      toast({ kind: 'ok', title: t(exp.what === 'changes' ? 'changesExported' : 'exported'), text: r.path });
    } catch (e) {
      setExp({ ...exp, busy: false, err: errText(e) });
    }
  };
  const browseExport = async () => {
    if (!exp) return;
    try {
      const p = await api.pickSave(exp.path.split(/[\\/]/).pop() ?? exportName(Math.floor(Date.now() / 1000), exp.format), exp.format);
      if (p) setExp({ ...exp, path: p, overwrite: true, err: null });
    } catch (e) { setExp({ ...exp, err: errText(e) }); }
  };
  const openFixture = async () => {
    try {
      const p = await api.pickFixture();
      if (p) setSrc({ example: false, fixture: p });
    } catch (e) { toast({ kind: 'error', title: t('failed'), text: errText(e) }); }
  };
  const copy = (text: string) => { void navigator.clipboard?.writeText(text).then(() => toast({ kind: 'info', title: t('copied') }), () => {}); };
  const copyComputer = async (text: string) => {
    try {
      await navigator.clipboard.writeText(text);
      toast({ kind: 'info', title: t('copied') });
    } catch { toast({ kind: 'error', title: t('copyFailed') }); }
  };
  const pickView = (v: View) => { setPage('devices'); setView(v); setCls(null); };
  const gotoDevice = (id: string) => { setView('all'); setCls(null); setStatusFilter('all'); setQ(''); setSel(id); };

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (document.querySelector('dialog[open]')) return;
      if (e.key === 'F5') { e.preventDefault(); void load(src, lang, true); }
      else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'f') { e.preventDefault(); searchRef.current?.focus(); }
      else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'e') { e.preventDefault(); exportPage(); }
      else if ((e.ctrlKey || e.metaKey) && (e.key === '8' || e.key === '9')) { e.preventDefault(); setPage(PAGES[Number(e.key) - 8]); }
      else if ((e.ctrlKey || e.metaKey) && /^[1-9]$/.test(e.key)) { const v = navViews[Number(e.key) - 1]; if (v) { e.preventDefault(); pickView(v); } }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  });

  const srcKey = src.fixture ? 'fixture' : src.example ? 'example' : 'live';
  const menus: Menu[] = [
    { label: t('menu.file'), items: [
      { id: 'refresh', label: t('refresh'), kbd: 'F5', onClick: () => void load(src, lang, true) },
      { sep: true },
      { id: 'export-csv', label: t('exportCsv'), kbd: 'Ctrl+E', onClick: () => openExport('csv') },
      { id: 'export-json', label: t('exportJson'), onClick: () => openExport('json') },
      { id: 'export-changes', label: t('exportChangesCsv'), disabled: !canExportChanges, onClick: openChangesExport },
      { sep: true },
      { id: 'src-live', label: t('data.live'), checked: srcKey === 'live', onClick: () => setSrc({ example: false, fixture: null }) },
      { id: 'src-example', label: t('data.example'), checked: srcKey === 'example', onClick: () => setSrc({ example: true, fixture: null }) },
      { id: 'open-fixture', label: t('openFixture'), disabled: !isDesktop(), onClick: () => void openFixture() },
    ] },
    { label: t('menu.view'), items: [
      ...navViews.map((v, i) => ({ id: `view-${v}`, label: t(`view.${v}` as Key), kbd: `Ctrl+${i + 1}`, checked: page === 'devices' && view === v, onClick: () => pickView(v) })),
      { sep: true },
      ...PAGES.map((x, i) => ({ id: `page-${x}`, label: t(`page.${x}` as Key), kbd: `Ctrl+${i + 8}`, checked: page === x, onClick: () => setPage(x) })),
      { sep: true },
      ...(['system', 'light', 'dark'] as Theme[]).map((x) => ({ id: `theme-${x}`, label: t(`theme.${x}` as Key), checked: theme === x, onClick: () => setTheme(x) })),
      { sep: true },
      ...(['en', 'de'] as Lang[]).map((x) => ({ id: `lang-${x}`, label: t(`lang.${x}` as Key), checked: lang === x, onClick: () => setLang(x) })),
    ] },
    { label: t('menu.help'), items: [{ id: 'about', label: t('about'), onClick: () => setAbout(true) }] },
  ];

  const narrow = mainW < 900;
  const signedCell = (d: Device) => d.signed == null ? <span className="ou-muted">–</span>
    : d.signed ? t('yes') : <span className="ou-badge ou-warn" data-flag="unsigned">{t('no')}</span>;
  const allDevCols: Col<Device>[] = [
    { key: 'name', label: t('colName'), min: 140, render: (d) => d.name, title: (d) => d.name, sort: (d) => d.name.toLowerCase() },
    { key: 'class', label: t('colClass'), width: narrow ? 92 : 130, render: (d) => d.class ?? '', title: (d) => d.class ?? '', sort: (d) => d.class?.toLowerCase() },
    { key: 'status', label: t('colStatus'), width: 110, render: (d) => <StatusBadge s={d.status} t={t} />, title: (d) => d.problem ? `${d.problem.code}: ${d.problem.meaning}` : '', sort: (d) => STATUSES.indexOf(d.status ?? 'unknown') },
    { key: 'driver', label: t('colDriver'), width: narrow ? 100 : 130, render: (d) => <span className="ou-mono">{d.driver ?? ''}</span>, title: (d) => d.driver ?? '', sort: (d) => d.driver?.toLowerCase() },
    linux
      ? { key: 'module', label: t('colModule'), width: narrow ? 104 : 150, render: (d) => <span className="ou-mono">{d.module ?? ''}</span>, sort: (d) => d.module }
      : { key: 'provider', label: t('colProvider'), width: 170, render: (d) => d.provider ?? '', title: (d) => d.provider ?? '', sort: (d) => d.provider?.toLowerCase() },
    { key: 'version', label: t('colVersion'), width: narrow ? 104 : 150, render: (d) => d.version ?? '', title: (d) => d.version ?? '', sort: (d) => d.version },
    linux
      ? { key: 'bus', label: t('colBus'), width: 80, render: (d) => d.bus ?? '', sort: (d) => d.bus }
      : { key: 'date', label: t('colDate'), width: 112, render: (d) => (d.date ? fmtDate(d.date, lang) : ''), sort: (d) => d.date },
    { key: 'signed', label: t('colSigned'), width: 76, render: signedCell, sort: (d) => (d.signed == null ? null : d.signed ? 1 : 0) },
  ];
  const devCols = allDevCols.filter((c) => !narrow || (c.key !== 'provider' && c.key !== 'bus'));
  const modCols: Col<ModRow>[] = [
    { key: 'name', label: t('colModName'), min: 150, render: (m) => <span className="ou-mono">{m.name}</span>, sort: (m) => m.name },
    { key: 'size', label: t('colSize'), width: 110, num: true, render: (m) => fmtKib(m.size, lang), sort: (m) => m.size },
    { key: 'refs', label: t('colRefs'), width: 56, num: true, render: (m) => (m.refcount == null ? '' : fmtInt(m.refcount, lang)), sort: (m) => m.refcount },
    { key: 'devices', label: t('colDevices'), width: 72, num: true, render: (m) => fmtInt(m.devices, lang), sort: (m) => m.devices },
    { key: 'used', label: t('colUsedBy'), min: 140, render: (m) => <span className="ou-mono">{m.used_by.join(', ')}</span>, title: (m) => m.used_by.join(', ') },
    { key: 'version', label: t('colVersion'), width: 110, render: (m) => m.version ?? '', sort: (m) => m.version },
    { key: 'taint', label: t('colTaint'), width: 70, render: (m) => (m.taint ? <span className="ou-badge ou-warn" data-flag="tainted">{m.taint}</span> : ''), title: (m) => m.taint_meaning.join('\n'), sort: (m) => m.taint },
  ];

  const devMenu = (d: Device, x: number, y: number) => setCtx({ x, y, items: [
    { id: 'copy-name', label: t('copyName'), onClick: () => copy(d.name) },
    { id: 'copy-id', label: t('copyId'), onClick: () => copy(d.id) },
    { id: 'copy-hwid', label: t('copyHwid'), disabled: !d.hardware_ids.length, onClick: () => copy(d.hardware_ids[0]) },
    { id: 'copy-driver', label: t('copyDriver'), disabled: !d.driver, onClick: () => copy(d.driver ?? '') },
  ] });
  const modMenu = (m: ModRow, x: number, y: number) => setCtx({ x, y, items: [{ id: 'copy-name', label: t('copyName'), onClick: () => copy(m.name) }] });

  const problems = counts.problem;
  const unsigned = counts.unsigned;

  return (
    <div className="ou-app od-app">
      <Menubar menus={menus} />
      <div className="ou-toolbar od-toolbar" role="toolbar" aria-label="OpenDriver">
        <Brand />
        <span className="ou-sep" />
        <button className="ou-btn" data-act="refresh" onClick={() => void load(src, lang, true)} disabled={loading} title="F5"><Icon name="refresh" />{t('refresh')}</button>
        <button className="ou-btn" data-act="export" onClick={exportPage} disabled={page === 'changes' ? !canExportChanges : !inv} title="Ctrl+E"><Icon name="download" />{t('export')}</button>
        <span className="ou-sep" />
        <label className="od-data">
          <span>{t('data')}</span>
          <select className="ou-select" aria-label={t('data')} value={srcKey} onChange={(e) => setSrc({ example: e.target.value === 'example', fixture: e.target.value === 'fixture' ? src.fixture : null })}>
            <option value="live">{t('data.live')}</option>
            <option value="example">{t('data.example')}</option>
            {src.fixture && <option value="fixture">{t('data.fixture')}</option>}
          </select>
        </label>
        <span className="ou-grow" />
        <label className="ou-search od-search">
          <Icon name="search" />
          <input ref={searchRef} className="ou-input" type="search" aria-label={t('search')} placeholder={t('searchShort')} value={q} disabled={page === 'computer'} onChange={(e) => setQ(e.target.value)} />
          <kbd>Ctrl+F</kbd>
        </label>
        <select className="ou-select od-statusfilter" aria-label={t('filterStatus')} value={statusFilter} disabled={showModules || page !== 'devices'} onChange={(e) => setStatusFilter(e.target.value as Status | 'all')}>
          <option value="all">{t('allStatuses')}</option>
          {STATUSES.map((s) => <option key={s} value={s}>{t(`status.${s}` as Key)}</option>)}
        </select>
      </div>
      <div className="od-banner">
        <div className="od-ro" data-banner="read-only"><Icon name="shield" /><span>{inv?.read_only ?? t('aboutNone')}</span></div>
        {inv?.notice && (
          <div className="ou-inline-msg ou-warn od-msg" data-banner="notice" role="status">
            <Icon name="alert" /><span>{inv.notice}</span>
            <button className="ou-btn" data-act="show-example" onClick={() => setSrc({ example: true, fixture: null })}>{t('showExample')}</button>
          </div>
        )}
        {inv?.origin === 'fixture' && (
          <div className="ou-inline-msg ou-warn od-msg" data-banner="fixture" role="status">
            <Icon name="alert" /><span>{t('fixtureTag')}: {inv.fixture}</span>
            {(src.example || src.fixture) && <button className="ou-btn" data-act="back-live" onClick={() => setSrc({ example: false, fixture: null })}>{t('backToLive')}</button>}
          </div>
        )}
        {!!inv?.errors.length && (
          <div className="ou-inline-msg ou-warn od-msg" data-banner="errors" role="status">
            <Icon name="alert" />
            <span>{showErrors ? inv.errors.map((e) => <span key={e} className="od-err">{e}</span>) : <><b>{t('readErrors', { n: inv.errors.length })}:</b> {inv.errors[0]}</>}</span>
            {inv.errors.length > 1 && <button className="ou-btn" onClick={() => setShowErrors(!showErrors)}>{showErrors ? '−' : '+'}</button>}
          </div>
        )}
        {error && <div className="ou-inline-msg ou-error od-msg" role="alert"><Icon name="alert" /><span>{error}</span></div>}
      </div>
      <div className="ou-workspace">
        <aside className="ou-panel ou-side" style={{ flex: `0 0 ${sideW}px` }}>
          <div className="ou-panel-body">
            <nav className="ou-nav od-nav" aria-label={t('views')}>
              {navViews.map((v, i) => (
                <button key={v} data-view={v} aria-current={page === 'devices' && view === v && cls == null ? 'page' : undefined} onClick={() => pickView(v)} title={`${t(`view.${v}` as Key)} (Ctrl+${i + 1})`}
                  disabled={v !== 'all' && !counts[v]}>
                  <Icon name={VIEW_ICON[v]} />
                  <span className="od-navlabel">{t(`view.${v}` as Key)}</span><span className={`ou-count ${(v === 'problem' || v === 'unsigned') && counts[v] ? 'od-count-warn' : ''}`}>{counts[v]}</span>
                </button>
              ))}
              <h4>{t('overview')}</h4>
              {PAGES.map((x, i) => (
                <button key={x} data-page={x} aria-current={page === x ? 'page' : undefined} onClick={() => setPage(x)} title={`${t(`page.${x}` as Key)} (Ctrl+${i + 8})`}>
                  <Icon name={PAGE_ICON[x]} /><span className="od-navlabel">{t(`page.${x}` as Key)}</span>
                </button>
              ))}
              {classes.length > 0 && <h4>{t('classes')}</h4>}
              {classes.map(([c, n]) => (
                <button key={c || '-'} data-class={c} title={c || t('noClass')} aria-current={page === 'devices' && cls === c && view === 'all' ? 'page' : undefined} onClick={() => { setPage('devices'); setView('all'); setCls(c); }}>
                  <span className="od-navlabel">{c || t('noClass')}</span><span className="ou-count">{n}</span>
                </button>
              ))}
            </nav>
          </div>
        </aside>
        <div {...sideHandle} aria-label="Resize views" />
        <main className="ou-panel od-main" ref={mainRef}>
          {page === 'changes' ? (
            <ChangesMain ch={ch} q={q} what={what} setWhat={setWhat} sel={changeSel} onSelect={setChangeSel} onManage={() => setManage(true)} narrow={narrow} lang={lang} t={t} />
          ) : page === 'computer' ? (
            <ComputerMain data={computer.data} error={computer.error} onCopy={(x) => void copyComputer(x)} t={t} />
          ) : !inv && loading ? <div className="ou-empty"><span className="ou-spinner" /><b>{t('loading')}</b></div> : showModules ? (
            <DataTable key="modules" label={t('modules')} cols={modCols} rows={shownMods} sel={modSel} onSelect={setModSel} onContext={modMenu}
              empty={modules.length ? t('noMatches') : t('noModules')} className="od-modtable" initialSort={['name', 'asc']} />
          ) : (
            <DataTable key="devices" label={t('devices')} cols={devCols} rows={shown} sel={sel} onSelect={setSel} onContext={devMenu}
              rowClass={(d) => (d.flags.includes('problem') ? 'od-row-problem' : d.status === 'not_present' ? 'od-row-absent' : '')}
              empty={devices.length ? t('noMatches') : t('noDevices')} className="od-devtable" />
          )}
          <Toasts items={toasts} dismiss={(id) => setToasts((l) => l.filter((x) => x.id !== id))} />
        </main>
        <div {...insHandle} aria-label="Resize details" />
        <aside className="ou-panel od-inspector" style={{ flex: `0 0 ${insW}px` }} aria-label={t('details')}>
          <div className="ou-panel-head">{page === 'computer' ? t('supportText') : t('details')}</div>
          <div className="ou-panel-body">
            {page === 'changes' ? (change ? <ChangeInspector c={change} lang={lang} t={t} /> : <p className="od-side-note">{t('selectChange')}</p>)
              : page === 'computer' ? <pre className="od-support ou-mono" tabIndex={0}>{computer.data?.text ?? ''}</pre>
              : showModules ? (mod ? <ModuleInspector m={mod} devices={devices} lang={lang} t={t} onDevice={gotoDevice} /> : <p className="od-side-note">{t('selectRow')}</p>)
              : dev ? <DeviceInspector d={dev} lang={lang} linux={linux} t={t} /> : <p className="od-side-note">{t('selectRow')}</p>}
          </div>
        </aside>
      </div>
      <footer className="ou-statusbar">
        <span data-sb="platform">{t('sbPlatform', { p: t(`platform.${inv?.platform ?? 'none'}` as Key) })}</span>
        <span data-sb="origin" className={inv?.origin === 'fixture' ? 'od-sb-fixture' : ''}>{t('sbOrigin', { o: t(`origin.${inv?.origin ?? 'live'}` as Key) })}</span>
        {inv && <span data-sb="source" className="od-sb-source" title={inv.source}>{t('source')}: {inv.source}</span>}
        {inv && <span data-sb="time">{t('sbRead', { t: fmtDateTime(inv.collected_at, lang) })}</span>}
        <span data-sb="count">{t('sbCount', { n: fmtInt(devices.length, lang), p: fmtInt(problems, lang), u: fmtInt(unsigned, lang), m: fmtInt(modules.length, lang) })}</span>
        <span className="ou-grow" />
        {loading && <span className="ou-spinner od-sb-spin" aria-label={t('loading')} />}
        <span className="od-sb-ro" title={t('readOnly')}><Icon name="shield" />{t('readOnly')}</span>
      </footer>
      {ctx && <MenuList items={ctx.items} x={ctx.x} y={ctx.y} label={t('copyName')} onClose={() => setCtx(null)} />}
      {exp && (
        <Modal id="export" title={t(exp.what === 'changes' ? 'exportChanges' : 'exportTitle')} onClose={() => setExp(null)} className="od-export"
          footer={exp.done ? <button className="ou-btn ou-primary" autoFocus onClick={() => setExp(null)}>{t('close')}</button> : <>
            <button className="ou-btn" onClick={() => setExp(null)}>{t('cancel')}</button>
            <button className="ou-btn ou-primary" disabled={exp.busy || !exp.path.trim()} onClick={() => void runExport()}>{t('save')}</button>
          </>}>
          {exp.done ? (
            <div className="od-export-done">
              <div className="ou-inline-msg ou-ok"><Icon name="check" /><span>{t(exp.what === 'changes' ? 'changesExported' : 'exported')} · {t('bytes', { n: fmtInt(exp.done.bytes, lang) })}</span></div>
              <span className="od-label">{t('exportedTo')}</span>
              <code className="ou-mono od-export-path">{exp.done.path}</code>
            </div>
          ) : (
            <div className="od-form">
              <div className="od-field">
                <span className="od-label">{t('format')}</span>
                <div className="od-radios" role="radiogroup" aria-label={t('format')}>
                  {(exp.what === 'changes' ? ['csv'] as const : ['csv', 'json'] as const).map((f) => (
                    <label key={f} className="ou-check"><input type="radio" name="fmt" value={f} checked={exp.format === f}
                      onChange={() => setExp({ ...exp, format: f, path: exp.path.replace(/\.(json|csv)$/i, `.${f}`) })} />{f.toUpperCase()}</label>
                  ))}
                </div>
              </div>
              <div className="od-field">
                <label className="od-label" htmlFor="exp-path">{t('file')}</label>
                <div className="od-pathrow">
                  <input id="exp-path" className="ou-input ou-mono" value={exp.path} spellCheck={false} onChange={(e) => setExp({ ...exp, path: e.target.value, overwrite: false })} />
                  <button className="ou-btn" disabled={!isDesktop()} title={isDesktop() ? '' : t('desktopOnly')} onClick={() => void browseExport()}>{t('browse')}</button>
                </div>
              </div>
              <p className="ou-hint">{t(exp.what === 'changes' ? 'exportChangesHint' : 'exportHint')}</p>
              {exp.err && <div className="ou-inline-msg ou-error" role="alert"><Icon name="alert" /><span>{exp.err}</span></div>}
            </div>
          )}
        </Modal>
      )}
      {manage && <SnapshotsDialog ch={ch} onClose={() => setManage(false)} lang={lang} t={t} />}
      {about && (
        <Modal id="about" title={t('about')} onClose={() => setAbout(false)} footer={<button className="ou-btn ou-primary" autoFocus onClick={() => setAbout(false)}>{t('close')}</button>}>
          <div className="od-about"><p>{t('aboutText', { v: defaults?.version ?? '' })}</p><p><b>{t('aboutNone')}</b></p></div>
        </Modal>
      )}
    </div>
  );
}

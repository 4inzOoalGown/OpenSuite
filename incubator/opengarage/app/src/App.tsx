import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import {
  api, isDesktop, parseError, type Consumption, type Cost, type CostData, type Currency, type Doc, type Diagnostic, type DocCheck, type ExportResult, type Fuel, type Info, type Item,
  type ItemHistory, type Odometer, type Part, type Reading, type Readings, type Reminder, type Service, type Settings, type TimelineRow, type VehicleSummary, type VerifyReport,
} from './api';
import { Bars, DataDetails, DataTable, LineChart, MenuList, Menubar, Modal, StackedBars, type Col, type Menu, type MenuItem } from './components';
import { BackupDialog, DocumentDialog, DoneDialog, PdfDialog, PostponeDialog, RecordDialog, RestoreDialog, TemplateDialog, VehicleDialog, VerifyBackupDialog } from './dialogs';
import { AssignDialog, DiagBadge, diagRows, diagText, faultCodes, resultText } from './diagnose';
import { fmtBytes, fmtDate, fmtKm, fmtMoney, fmtMonth, fmtNum, fmtQty, parseIntStrict, shortHash, todayIso, type Lang } from './format';
import { has, initialLang, translate, type Key, type Tr } from './i18n';
import {
  CHART_GROUPS, categoryRows, consumptionPoints, DOC_CATEGORIES, emptyVehicle, expiryState, EXPORTS, filterDocs, groupOf, groupValues, matches, monthBars, statusClass, trendPoints,
  type DocFilter, type FormKind,
} from './model';
import { Confirm, Icon, Toasts, useSplitter, type ConfirmSpec, type Toast } from './ui';

type Tab = 'overview' | 'timeline' | 'fuel' | 'services' | 'maintenance' | 'costs' | 'parts' | 'odometer' | 'documents' | 'analysis' | 'diagnose';
const TABS: Tab[] = ['overview', 'timeline', 'fuel', 'services', 'maintenance', 'costs', 'parts', 'odometer', 'documents', 'analysis', 'diagnose'];
const TAB_KIND: Partial<Record<Tab, FormKind>> = { fuel: 'fuel', services: 'service', maintenance: 'item', costs: 'cost', parts: 'part', odometer: 'odometer' };
const GROUP_COLORS: Record<string, string> = {
  fuel: 'var(--og-c1)', service: 'var(--og-c2)', repair: 'var(--og-c3)', parts: 'var(--og-c4)', insurance: 'var(--og-c5)', fees: 'var(--og-c6)', other: 'var(--og-c7)',
};

interface VData {
  fuel: Fuel[]; services: Service[]; costs: Cost[]; parts: Part[]; items: Item[]; odometer: Odometer[]; documents: Doc[];
  readings: Readings; consumption: Consumption; costData: CostData; reminders: Reminder[]; timeline: TimelineRow[]; checks: DocCheck[]; diagnostics: Diagnostic[];
}

type OdoRow = Reading & { id: number; rid: number };

async function loadVehicle(id: number, today: string): Promise<VData> {
  const [fuel, services, costs, parts, items, odometer, documents, readings, consumption, costData, reminders, timeline, checks, diagnostics] = await Promise.all([
    api.list<Fuel>('fuel', id), api.list<Service>('service', id), api.list<Cost>('cost', id), api.list<Part>('part', id), api.list<Item>('item', id),
    api.list<Odometer>('odometer', id), api.list<Doc>('document', id), api.readings(id), api.consumption(id), api.costs(id), api.reminders(today, id),
    api.timeline(id, today), api.checkDocuments(id), api.diagnostics(id),
  ]);
  return { fuel, services, costs, parts, items, odometer, documents, readings, consumption, costData, reminders, timeline, checks, diagnostics };
}

function applyTheme(theme: string) {
  if (theme === 'system') document.documentElement.removeAttribute('data-theme');
  else document.documentElement.setAttribute('data-theme', theme);
}

function Brand() {
  return (
    <div className="og-brand">
      <svg viewBox="0 0 18 18" aria-hidden="true"><rect x="1.5" y="1.5" width="15" height="15" rx="3" fill="var(--ou-accent)" /><path d="M4 11.5V9.2l1.3-2.7h7.4L14 9.2v2.3z" fill="none" stroke="var(--ou-accent-text)" strokeWidth="1.3" strokeLinejoin="round" /><circle cx="6.2" cy="11.8" r="1.2" fill="var(--ou-accent-text)" /><circle cx="11.8" cy="11.8" r="1.2" fill="var(--ou-accent-text)" /></svg>
      OpenGarage
    </div>
  );
}

function Props({ rows, label }: { rows: [string, ReactNode][]; label?: string }) {
  return (
    <div className="ou-props og-props" aria-label={label}>
      {label && <div className="ou-group">{label}</div>}
      {rows.map(([k, v], i) => <FragmentRow key={i} k={k} v={v} />)}
    </div>
  );
}

function FragmentRow({ k, v }: { k: string; v: ReactNode }) {
  return <><span className="ou-key" title={k}>{k}</span><span className="ou-val"><span className="ou-trunc" title={typeof v === 'string' ? v : undefined}>{v}</span></span></>;
}

function Badge({ status, t, estimated }: { status: Reminder['status']; t: Tr; estimated?: boolean }) {
  return <span className={`ou-badge ${statusClass(status)}`}>{t(`status.${status}` as Key)}{estimated ? ` (${t('estimated')})` : ''}</span>;
}

export function App() {
  const [lang, setLangState] = useState<Lang>(initialLang);
  const [theme, setThemeState] = useState(() => localStorage.getItem('opengarage.theme') ?? 'system');
  const t: Tr = useCallback((k, v) => translate(lang, k, v), [lang]);
  const [today] = useState(todayIso);
  const [info, setInfo] = useState<Info | null>(null);
  const [vehicles, setVehicles] = useState<VehicleSummary[]>([]);
  const [view, setView] = useState<{ kind: 'vehicle'; id: number } | { kind: 'reminders' } | null>(null);
  const [tab, setTab] = useState<Tab>('overview');
  const [data, setData] = useState<VData | null>(null);
  const [allRem, setAllRem] = useState<Reminder[]>([]);
  const [sel, setSel] = useState<Partial<Record<Tab | 'reminders', number | null>>>({});
  const [query, setQuery] = useState('');
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [confirm, setConfirm] = useState<ConfirmSpec | null>(null);
  const [dialog, setDialog] = useState<ReactNode>(null);
  const [ctx, setCtx] = useState<{ x: number; y: number } | null>(null);
  const [anYear, setAnYear] = useState('');
  const [anCur, setAnCur] = useState<Currency | ''>('');
  const [loadErr, setLoadErr] = useState<string | null>(null);
  const [settings, setSettings] = useState<Settings | null>(null);
  const [docFilter, setDocFilter] = useState<Omit<DocFilter, 'within'>>({ category: '', expiry: 'all', linked: 'all' });
  const [history, setHistory] = useState<ItemHistory | null>(null);
  const [openReadings, setOpenReadings] = useState<Diagnostic[]>([]);
  const syncing = useRef<Promise<Diagnostic[]> | null>(null);
  const badFiles = useRef(0);
  const searchRef = useRef<HTMLInputElement>(null);
  const [sideW, sideHandle] = useSplitter(210, 170, 420, 'before', 'opengarage.side');
  const [insW, insHandle] = useSplitter(290, 240, 560, 'after', 'opengarage.inspector');

  const setLang = (l: Lang) => { setLangState(l); localStorage.setItem('opengarage.lang', l); };
  const setTheme = (x: string) => { setThemeState(x); localStorage.setItem('opengarage.theme', x); };
  useEffect(() => { applyTheme(theme); }, [theme]);
  useEffect(() => { document.documentElement.lang = lang === 'de' ? 'de-CH' : 'en-GB'; }, [lang]);

  const toast = useCallback((kind: Toast['kind'], title: string, text?: string) => {
    const id = Date.now() + Math.random();
    setToasts((l) => [...l.slice(-3), { id, kind, title, text }]);
    setTimeout(() => setToasts((l) => l.filter((x) => x.id !== id)), kind === 'error' ? 9000 : 4000);
  }, []);

  const errText = useCallback((e: unknown) => {
    const pe = parseError(e);
    const key = `e.${pe.code}`;
    if (!has(key)) return pe.msg;
    const p: Record<string, string | number> = {};
    for (const [k, v] of Object.entries(pe.params)) {
      if (k === 'km' || k === 'prev_km') p[k] = fmtNum(Number(v), 0, lang);
      else if (k === 'date' || k === 'prev_date') p[k] = fmtDate(String(v), lang);
      else if (k === 'prev_src' || k === 'src') p[k] = t(`src.${v}` as Key);
      else if (typeof v === 'string' || typeof v === 'number') p[k] = v;
    }
    const base = t(key as Key, p);
    const problems = pe.params.problems as string[] | undefined;
    if (problems?.length) return `${base} ${problems.join('; ')}`;
    return ['db', 'io', 'invalid'].includes(pe.code) ? `${base} (${pe.msg})` : base;
  }, [lang, t]);

  const fail = useCallback((e: unknown) => toast('error', t('failed'), errText(e)), [toast, t, errText]);

  const vid = view?.kind === 'vehicle' ? view.id : null;
  const current = vehicles.find((v) => v.vehicle.id === vid) ?? null;
  const vehicle = current?.vehicle ?? null;

  const [changes, setChanges] = useState(0);
  const sync = useCallback((): Promise<Diagnostic[]> => {
    syncing.current ??= api.obdSync().then((r) => {
      setOpenReadings(r.open);
      if (r.added) toast('ok', t('obd.added', { n: r.added }));
      if (r.failed > badFiles.current) toast('error', t('obd.failed', { n: r.failed }));
      badFiles.current = r.failed;
      if (r.added || r.claimed) setChanges((n) => n + 1);
      return r.open;
    }).finally(() => { syncing.current = null; });
    return syncing.current;
  }, [toast, t]);

  const refresh = useCallback(async (keepView = true) => {
    try {
      await sync().catch(fail);
      const [vs, rem, inf, st] = await Promise.all([api.vehicles(today), api.reminders(today), api.info(), api.settings()]);
      setVehicles(vs);
      setAllRem(rem);
      setInfo(inf);
      setSettings(st);
      setLoadErr(null);
      setView((v) => {
        if (keepView && v?.kind === 'reminders') return v;
        if (keepView && v?.kind === 'vehicle' && vs.some((x) => x.vehicle.id === v.id)) return v;
        return vs.length ? { kind: 'vehicle', id: vs[0].vehicle.id! } : null;
      });
    } catch (e) {
      setLoadErr(errText(e));
    }
  }, [today, errText, sync, fail]);

  useEffect(() => { void refresh(); }, [refresh]);

  const reloadVehicle = useCallback(async () => {
    if (vid == null) { setData(null); return; }
    try { setData(await loadVehicle(vid, today)); } catch (e) { fail(e); }
  }, [vid, today, fail]);
  useEffect(() => { setData(null); void reloadVehicle(); }, [reloadVehicle]);

  const reloadAll = useCallback(async () => { await refresh(); await reloadVehicle(); }, [refresh, reloadVehicle]);

  useEffect(() => {
    const onFocus = () => void sync().catch(() => {});
    window.addEventListener('focus', onFocus);
    return () => window.removeEventListener('focus', onFocus);
  }, [sync]);
  const reload = useRef(reloadAll);
  reload.current = reloadAll;
  useEffect(() => { if (changes) void reload.current(); }, [changes]);

  useEffect(() => { document.querySelector(`.og-tabs [data-tab="${tab}"]`)?.scrollIntoView({ block: 'nearest', inline: 'nearest' }); }, [tab, vid, !vehicle, !data]);

  const kind = TAB_KIND[tab];
  const selId = sel[view?.kind === 'reminders' ? 'reminders' : tab] ?? null;
  const select = (id: number | null) => setSel((s) => ({ ...s, [view?.kind === 'reminders' ? 'reminders' : tab]: id }));

  useEffect(() => {
    setHistory(null);
    if (tab !== 'maintenance' || selId == null || vid == null || !data) return;
    let live = true;
    api.itemHistory(selId, today).then((h) => { if (live) setHistory(h); }).catch(() => { if (live) setHistory(null); });
    return () => { live = false; };
  }, [tab, selId, vid, data, today]);

  const recordFor = (k: FormKind, id: number): Record<string, unknown> | null => {
    if (!data) return null;
    const list: { id: number }[] = { fuel: data.fuel, service: data.services, cost: data.costs, part: data.parts, item: data.items, odometer: data.odometer }[k];
    return (list.find((r) => r.id === id) as unknown as Record<string, unknown>) ?? null;
  };

  const openRecord = (k: FormKind, rec: Record<string, unknown> | null) => {
    if (!vehicle || !data) return;
    setDialog(
      <RecordDialog kind={k} record={rec} vehicle={vehicle} items={data.items} services={data.services} t={t} lang={lang} today={today} errText={errText}
        onClose={() => setDialog(null)}
        onSaved={(r) => { setDialog(null); toast('ok', t('saved')); void reloadAll().then(() => select(Number(r.id))); }} />,
    );
  };

  const newVehicle = () => setDialog(
    <VehicleDialog initial={emptyVehicle()} t={t} lang={lang} errText={errText} onClose={() => setDialog(null)}
      onSaved={(v) => { setDialog(null); toast('ok', t('saved')); setView({ kind: 'vehicle', id: v.id! }); setTab('overview'); void refresh(); }} />,
  );
  const editVehicle = () => vehicle && setDialog(
    <VehicleDialog initial={vehicle} t={t} lang={lang} errText={errText} onClose={() => setDialog(null)}
      onSaved={() => { setDialog(null); toast('ok', t('saved')); void reloadAll(); }} />,
  );
  const deleteVehicle = () => vehicle && setConfirm({
    title: t('confirmDeleteVehicle', { name: vehicle.name }), body: t('confirmDeleteVehicleText'), action: t('delete'), danger: true,
    run: () => void api.deleteVehicle(vehicle.id!).then(() => { toast('ok', t('deleted')); void refresh(false); }).catch(fail),
  });
  const addDocument = () => vehicle && data && setDialog(
    <DocumentDialog vehicle={vehicle} services={data.services} costs={data.costs} parts={data.parts} t={t} lang={lang} today={today} errText={errText} onClose={() => setDialog(null)}
      onSaved={(d) => { setDialog(null); toast('ok', t('doc.added'), d.name); setTab('documents'); void reloadAll().then(() => setSel((s) => ({ ...s, documents: d.id }))); }} />,
  );
  const editDocument = (d: Doc) => vehicle && data && setDialog(
    <DocumentDialog vehicle={vehicle} doc={d} services={data.services} costs={data.costs} parts={data.parts} t={t} lang={lang} today={today} errText={errText} onClose={() => setDialog(null)}
      onSaved={() => { setDialog(null); toast('ok', t('saved')); void reloadAll(); }} />,
  );
  const showTemplates = () => vehicle && setDialog(
    <TemplateDialog vehicle={vehicle} t={t} lang={lang} errText={errText} onClose={() => setDialog(null)}
      onDone={(n, skipped) => { setDialog(null); toast('ok', t('tpl.done', { n }), skipped.length ? t('tpl.skipped', { names: skipped.join(', ') }) : undefined); setTab('maintenance'); void reloadAll(); }} />,
  );
  const newFromReading = (d: Diagnostic) => setDialog(
    <VehicleDialog initial={{ ...emptyVehicle(), name: d.name ?? '', vin: d.vin }} t={t} lang={lang} errText={errText} onClose={() => setDialog(null)}
      onSaved={(v) => {
        const done = async () => {
          if (!d.vin || v.vin !== d.vin) await api.assignDiagnostic(d.id, v.id!);
          setView({ kind: 'vehicle', id: v.id! }); setTab('diagnose');
          await reloadAll();
          setDialog(<TemplateDialog vehicle={v} t={t} lang={lang} errText={errText} onClose={() => setDialog(null)}
            onDone={(n) => { setDialog(null); toast('ok', t('tpl.done', { n })); setTab('maintenance'); setChanges((x) => x + 1); }} />);
        };
        setDialog(null); toast('ok', t('saved')); void done().catch(fail);
      }} />,
  );
  const showAssign = (list = openReadings) => setDialog(
    <AssignDialog open={list} vehicles={vehicles} t={t} lang={lang} errText={errText} onClose={() => setDialog(null)} onNew={newFromReading}
      onAssigned={async (name) => { toast('ok', name ? t('obd.assigned', { name }) : t('deleted')); const rest = await sync(); setChanges((n) => n + 1); return rest; }} />,
  );
  const importReading = async () => {
    try {
      const p = await api.pickFile();
      if (!p) return;
      const r = await api.obdImport(p);
      toast(r.added ? 'ok' : 'info', r.added ? t('obd.added', { n: 1 }) : t('obd.known'));
      await reloadAll();
      if (r.diagnostic.vehicle_id == null) showAssign([r.diagnostic]);
      else { setView({ kind: 'vehicle', id: r.diagnostic.vehicle_id }); setTab('diagnose'); }
    } catch (e) { fail(e); }
  };
  const markDone = (r: Reminder) => {
    const v = vehicles.find((x) => x.vehicle.id === r.vehicle_id)?.vehicle;
    if (!v || r.source !== 'item') return;
    setDialog(<DoneDialog r={r} vehicle={v} t={t} lang={lang} today={today} errText={errText} onClose={() => setDialog(null)}
      onSaved={(s) => { setDialog(null); toast('ok', t('done.saved'), `${s.title} · ${fmtDate(s.date, lang)}`); void reloadAll().then(() => setHistory(null)); }} />);
  };
  const postpone = (r: Reminder) => r.source === 'item' && setDialog(
    <PostponeDialog r={r} t={t} lang={lang} today={today} errText={errText} onClose={() => setDialog(null)}
      onSaved={() => { setDialog(null); toast('ok', t('pp.saved'), r.item); void reloadAll().then(() => setHistory(null)); }} />,
  );
  const cancelPostponement = (r: Reminder) => r.postponed && setConfirm({
    title: t('m.cancelPostpone'), body: t('m.cancelPostponeText', { item: r.item }), action: t('m.cancelPostpone'),
    run: () => void api.cancelPostponement(r.postponed!.event_id, today).then(() => { toast('ok', t('saved')); void reloadAll().then(() => setHistory(null)); }).catch(fail),
  });
  const verifyDocuments = async () => {
    try {
      const r = await api.verifyDocuments(vehicle?.id ?? null);
      setDialog(<DocVerifyDialog r={r} t={t} lang={lang} onClose={() => setDialog(null)} />);
      if (vehicle) void reloadVehicle();
    } catch (e) { fail(e); }
  };

  const newEntry = () => {
    if (!vehicle) return;
    if (tab === 'documents') return addDocument();
    openRecord(kind ?? 'fuel', null);
  };

  const odoRows: OdoRow[] = useMemo(() => (data?.readings.readings ?? []).map((r, i) => ({ ...r, rid: r.id, id: i + 1 })), [data]);

  const remFor = (id: number) => data?.reminders.find((r) => r.source === 'item' && r.item_id === id);
  const lead = settings?.lead ?? { days: 30, km: 1000 };
  const selRem: Reminder | undefined = view?.kind === 'reminders' ? (selId != null ? allRem[selId - 1] : undefined) : tab === 'maintenance' && selId != null ? remFor(selId) : undefined;
  const itemRem = selRem?.source === 'item' ? selRem : undefined;

  const editSelected = () => {
    if (selId == null || !data) return;
    if (tab === 'odometer') {
      const r = odoRows.find((x) => x.id === selId);
      if (r?.src === 'odometer') openRecord('odometer', recordFor('odometer', r.rid));
      else if (r?.src === 'fuel') openRecord('fuel', recordFor('fuel', r.rid));
      else if (r?.src === 'service') openRecord('service', recordFor('service', r.rid));
      else if (r?.src === 'part') openRecord('part', recordFor('part', r.rid));
      else if (r?.src === 'purchase') editVehicle();
      return;
    }
    if (tab === 'documents') {
      const d = data.documents.find((x) => x.id === selId);
      if (d) void api.openDocument(d.id).catch(fail);
      return;
    }
    if (kind) openRecord(kind, recordFor(kind, selId));
  };

  const deleteSelected = () => {
    if (selId == null || !data) return;
    let k: FormKind | 'document' | 'diagnostic' | undefined = kind;
    let id = selId;
    if (tab === 'documents') k = 'document';
    if (tab === 'diagnose') k = 'diagnostic';
    if (tab === 'odometer') {
      const r = odoRows.find((x) => x.id === selId);
      if (!r || r.src === 'purchase') return;
      k = r.src;
      id = r.rid;
    }
    if (!k) return;
    const what = t(`rec.${k}` as Key);
    const kk = k;
    setConfirm({
      title: t('confirmDelete'), body: t('confirmDeleteText', { what }), action: t('delete'), danger: true,
      run: () => void (kk === 'document' ? api.deleteDocument(id) : kk === 'diagnostic' ? api.deleteDiagnostic(id) : api.remove(kk, id)).then(() => { toast('ok', t('deleted')); select(null); void reloadAll(); }).catch(fail),
    });
  };

  const showExport = (k: string, r: ExportResult, period?: { from: string | null; to: string | null }) => vehicle && setDialog(
    <ExportDialog res={r} t={t} lang={lang} onClose={() => setDialog(null)} fail={fail}
      saveCopy={async () => {
        const ext = k === 'report' ? 'html' : k === 'pdf' ? 'pdf' : 'csv';
        const p = await api.pickSave(r.path.split(/[\\/]/).pop() ?? `export.${ext}`, ext).catch(fail);
        if (p) await api.exportData(vehicle.id!, k, lang, today, p, period).then((x) => toast('ok', t('ex.done'), x.path)).catch(fail);
      }} />,
  );
  const exportData = async (k: string) => {
    if (!vehicle) return;
    try { showExport(k, await api.exportData(vehicle.id!, k, lang, today)); } catch (e) { fail(e); }
  };
  const showPdf = () => vehicle && setDialog(
    <PdfDialog vehicle={vehicle} t={t} lang={lang} today={today} errText={errText} onClose={() => setDialog(null)} onDone={(r) => showExport('pdf', r)} />,
  );

  const showBackup = () => setDialog(<BackupDialog t={t} lang={lang} today={today} errText={errText} onClose={() => { setDialog(null); void refresh(); }} />);
  const showVerify = () => setDialog(<VerifyBackupDialog t={t} lang={lang} errText={errText} onClose={() => setDialog(null)} onVerified={() => void refresh()} />);
  const showRestore = () => setDialog(<RestoreDialog t={t} lang={lang} errText={errText} onClose={() => setDialog(null)} onRestored={() => { setData(null); void refresh(false).then(() => reloadVehicle()); }} />);
  const showSettings = () => setDialog(<SettingsDialog t={t} lang={lang} setLang={setLang} theme={theme} setTheme={setTheme} info={info} settings={settings} errText={errText}
    onLead={() => { toast('ok', t('saved')); void reloadAll(); }} onClose={() => setDialog(null)} />);

  const can = { entry: !!vehicle && tab !== 'overview' && tab !== 'timeline' && tab !== 'analysis' && tab !== 'diagnose', row: selId != null && !!vehicle && view?.kind === 'vehicle', edit: selId != null && !!vehicle && view?.kind === 'vehicle' && tab !== 'diagnose' };
  const menus: Menu[] = [
    { label: t('menu.file'), items: [
      { label: t('newVehicle'), kbd: 'Ctrl+Shift+N', onClick: newVehicle, id: 'new-vehicle' },
      { label: t('addDocument'), disabled: !vehicle, onClick: addDocument, id: 'add-document' },
      { label: t('obd.import'), onClick: () => void importReading(), id: 'obd-import' },
      { sep: true },
      { label: t('backup'), onClick: showBackup, id: 'backup' },
      { label: t('restore'), onClick: showRestore, id: 'restore' },
      { label: t('verifyBackup'), onClick: showVerify, id: 'verify-backup' },
      { label: t('verifyDocs'), onClick: () => void verifyDocuments(), id: 'verify-docs' },
      { sep: true },
      { label: t('settings'), kbd: 'Ctrl+,', onClick: showSettings, id: 'settings' },
    ] },
    { label: t('menu.edit'), items: [
      { label: t('addEntry'), kbd: 'Ctrl+N', disabled: !can.entry, onClick: newEntry, id: 'new-entry' },
      { label: tab === 'documents' ? t('open') : t('edit'), kbd: 'Enter', disabled: !can.edit, onClick: editSelected, id: 'edit' },
      { label: t('delete'), kbd: 'Del', disabled: !can.row, onClick: deleteSelected, id: 'delete' },
      { sep: true },
      { label: t('m.templates'), disabled: !vehicle, onClick: showTemplates, id: 'templates' },
      { label: t('m.done'), disabled: !itemRem, onClick: () => itemRem && markDone(itemRem), id: 'mark-done' },
      { label: t('m.postpone'), disabled: !itemRem, onClick: () => itemRem && postpone(itemRem), id: 'postpone' },
      { label: t('doc.editDetails'), disabled: !(tab === 'documents' && can.row), onClick: () => { const d = data?.documents.find((x) => x.id === selId); if (d) editDocument(d); }, id: 'edit-document' },
      { sep: true },
      { label: t('editVehicle'), disabled: !vehicle, onClick: editVehicle, id: 'edit-vehicle' },
      { label: t('deleteVehicle'), disabled: !vehicle, onClick: deleteVehicle, id: 'delete-vehicle' },
    ] },
    { label: t('menu.view'), items: [
      ...(['system', 'light', 'dark'] as const).map((x) => ({ label: t(`theme.${x}`), checked: theme === x, onClick: () => setTheme(x), id: `theme-${x}` })),
      { sep: true },
      { label: 'English', checked: lang === 'en', onClick: () => setLang('en'), id: 'lang-en' },
      { label: 'Deutsch', checked: lang === 'de', onClick: () => setLang('de'), id: 'lang-de' },
    ] },
    { label: t('menu.export'), items: [
      ...EXPORTS.map((x) => ({ label: t('exportCsv', { what: t(`exp.${x}` as Key) }), disabled: !vehicle, onClick: () => void exportData(x), id: `export-${x}` })),
      { sep: true },
      { label: t('report'), disabled: !vehicle, onClick: () => void exportData('report'), id: 'export-report' },
      { label: t('reportPdf'), disabled: !vehicle, onClick: showPdf, id: 'export-pdf' },
    ] },
  ];

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (dialog || confirm || ctx) return;
      const mod = e.ctrlKey || e.metaKey;
      if (mod && e.shiftKey && e.key.toLowerCase() === 'n') { e.preventDefault(); newVehicle(); }
      else if (mod && !e.shiftKey && e.key.toLowerCase() === 'n') { e.preventDefault(); if (can.entry) newEntry(); }
      else if (mod && e.key.toLowerCase() === 'f') { e.preventDefault(); searchRef.current?.focus(); }
      else if (mod && e.key === ',') { e.preventDefault(); showSettings(); }
      else if (e.altKey && /^[0-9]$/.test(e.key) && vehicle) { e.preventDefault(); const i = (Number(e.key) + 9) % 10; if (TABS[i]) setTab(TABS[i]); }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  });

  const rowMenu = (x: number, y: number) => setCtx({ x, y });
  const rowItems = (): MenuItem[] => [
    ...(can.edit ? [{ label: tab === 'documents' ? t('open') : t('edit'), onClick: editSelected, id: 'ctx-edit' }] : []),
    ...(tab === 'documents' ? [{ label: t('doc.editDetails'), onClick: () => { const d = data?.documents.find((x) => x.id === selId); if (d) editDocument(d); }, id: 'ctx-edit-document' }] : []),
    ...(itemRem ? [{ label: t('m.done'), onClick: () => markDone(itemRem), id: 'ctx-done' }, { label: t('m.postpone'), onClick: () => postpone(itemRem), id: 'ctx-postpone' }] : []),
    ...(can.edit ? [{ sep: true } as MenuItem] : []),
    { label: t('delete'), onClick: deleteSelected, id: 'ctx-delete' },
  ];

  const L = lang;
  const money = (a: number | null | undefined, c: Currency | null | undefined) => fmtMoney(a, c, L);
  const sortFirst: [string, 'desc'] = ['date', 'desc'];

  const filtered = <T,>(rows: T[], f: (r: T) => (string | number | null | undefined)[]) => rows.filter((r) => matches(query, ...f(r)));

  const fillFor = (id: number) => data?.consumption.fills.find((f) => f.id === id);
  const itemNames = (ids: number[]) => ids.map((i) => data?.items.find((x) => x.id === i)?.name).filter(Boolean).join(', ');
  const consUnit = (u: string) => (u === 'kwh' ? 'kWh/100 km' : 'l/100 km');
  const interval = (km: number | null, months: number | null) => [km != null ? t('everyKm', { n: fmtNum(km, 0, L) }) : null, months != null ? t('everyMonths', { n: months }) : null].filter(Boolean).join(` ${t('or')} `) || '–';
  const remName = (r: Reminder) => (r.source === 'document' ? `${r.item} (${t('rem.expires')})` : r.item);
  const reasonText = (r: Reminder) => r.reasons.map((x) => t(`reason.${x}` as Key)).join('; ');
  const docLinks = (d: Doc) => {
    if (!data) return '';
    const s = data.services.find((x) => x.id === d.service_id);
    const c = data.costs.find((x) => x.id === d.cost_id);
    const p = data.parts.find((x) => x.id === d.part_id);
    return [s ? `${t('df.link.service')}: ${fmtDate(s.date, L)} ${s.title}` : null, c ? `${t('df.link.cost')}: ${t(`cat.${c.category}` as Key)} ${money(c.amount, c.currency)}` : null, p ? `${t('df.link.part')}: ${p.name}` : null].filter(Boolean).join(' · ');
  };
  const openReminder = (r: Reminder) => {
    setView({ kind: 'vehicle', id: r.vehicle_id });
    if (r.source === 'document') { setTab('documents'); setDocFilter({ category: '', expiry: 'all', linked: 'all' }); setSel((s) => ({ ...s, documents: r.document_id })); }
    else { setTab('maintenance'); setSel((s) => ({ ...s, maintenance: r.item_id })); }
  };

  const tableFor = (): ReactNode => {
    if (!data || !vehicle) return null;
    const common = { sel: selId, onSelect: (id: number) => select(id), onOpen: () => editSelected(), onDelete: () => deleteSelected(), onContext: (_: unknown, x: number, y: number) => rowMenu(x, y), empty: query ? t('noMatch') : t('noRows') };
    switch (tab) {
      case 'fuel': {
        const cols: Col<Fuel>[] = [
          { key: 'date', label: t('f.date'), width: 108, render: (r) => fmtDate(r.date, L), sort: (r) => r.date + String(r.km).padStart(9, '0') },
          { key: 'km', label: t('col.km'), num: true, width: 110, render: (r) => fmtKm(r.km, L), sort: (r) => r.km },
          { key: 'quantity', label: t('f.quantity'), num: true, width: 100, render: (r) => fmtQty(r.quantity, r.unit, L), sort: (r) => r.quantity },
          { key: 'full', label: t('col.full'), width: 70, render: (r) => (r.full ? t('yes') : t('no')) + (r.missed ? ' *' : ''), title: (r) => (r.missed ? t('f.missed') : '') },
          { key: 'amount', label: t('f.amount'), num: true, width: 120, render: (r) => money(r.amount, r.currency), sort: (r) => r.amount },
          { key: 'price', label: t('col.price'), num: true, width: 110, render: (r) => { const f = fillFor(r.id); return f?.price_per_unit != null ? `${fmtNum(f.price_per_unit / 100, 3, L)}` : '–'; } },
          { key: 'cons', label: t('col.consumption'), num: true, width: 130, render: (r) => { const f = fillFor(r.id); return f?.consumption != null ? `${fmtNum(f.consumption, 2, L)} ${consUnit(r.unit)}` : <span className="ou-muted">{f?.reason ? t(`fillS.${f.reason}` as Key) : '–'}</span>; }, title: (r) => { const f = fillFor(r.id); return f?.reason ? t(`fill.${f.reason}` as Key) : ''; }, sort: (r) => fillFor(r.id)?.consumption },
          { key: 'station', label: t('f.station'), render: (r) => r.station, sort: (r) => r.station },
        ];
        return <DataTable key={tab} {...common} label={t('tab.fuel')} cols={cols} rows={filtered(data.fuel, (r) => [r.date, fmtDate(r.date, L), r.km, r.station, r.note])} initialSort={sortFirst} />;
      }
      case 'services': {
        const cols: Col<Service>[] = [
          { key: 'date', label: t('f.date'), width: 108, render: (r) => fmtDate(r.date, L), sort: (r) => r.date },
          { key: 'kind', label: t('f.kind'), width: 130, render: (r) => t(`svc.${r.kind}` as Key), sort: (r) => r.kind },
          { key: 'km', label: t('col.km'), num: true, width: 110, render: (r) => fmtKm(r.km, L), sort: (r) => r.km },
          { key: 'title', label: t('f.title'), render: (r) => r.title, sort: (r) => r.title.toLowerCase() },
          { key: 'workshop', label: t('f.workshop'), width: 150, render: (r) => r.workshop, sort: (r) => r.workshop },
          { key: 'items', label: t('f.items'), width: 160, render: (r) => itemNames(r.items) },
          { key: 'amount', label: t('f.amount'), num: true, width: 120, render: (r) => money(r.amount, r.currency), sort: (r) => r.amount },
        ];
        return <DataTable key={tab} {...common} label={t('tab.services')} cols={cols} rows={filtered(data.services, (r) => [r.date, fmtDate(r.date, L), r.title, r.workshop, r.note, t(`svc.${r.kind}` as Key)])} initialSort={sortFirst} />;
      }
      case 'maintenance': {
        const cols: Col<Item>[] = [
          { key: 'name', label: t('f.name'), render: (r) => r.name, sort: (r) => r.name.toLowerCase() },
          { key: 'status', label: t('col.status'), width: 130, render: (r) => { const m = remFor(r.id); return m ? <Badge status={m.status} t={t} estimated={m.estimated} /> : '–'; }, title: (r) => { const m = remFor(r.id); return m ? [reasonText(m), m.postponed ? `${t('m.postponed')}: ${m.postponed.reason}` : ''].filter(Boolean).join(' · ') : ''; }, sort: (r) => remFor(r.id)?.next_date },
          { key: 'next', label: t('col.next'), width: 108, render: (r) => fmtDate(remFor(r.id)?.next_date, L), sort: (r) => remFor(r.id)?.next_date },
          { key: 'interval', label: t('col.interval'), width: 196, render: (r) => interval(r.interval_km, r.interval_months) },
          { key: 'last', label: t('col.lastDone'), width: 180, render: (r) => { const m = remFor(r.id); return m?.last_date || m?.last_km != null ? [m.last_date ? fmtDate(m.last_date, L) : null, m.last_km != null ? fmtKm(m.last_km, L) : null].filter(Boolean).join(' · ') : '–'; } },
          { key: 'due_date', label: t('col.dueDate'), width: 108, render: (r) => fmtDate(remFor(r.id)?.due_date, L), sort: (r) => remFor(r.id)?.due_date },
          { key: 'due_km', label: t('col.dueKm'), num: true, width: 104, render: (r) => fmtKm(remFor(r.id)?.due_km, L), sort: (r) => remFor(r.id)?.due_km },
          { key: 'proj', label: t('col.projected'), width: 116, render: (r) => fmtDate(remFor(r.id)?.projected_date, L), sort: (r) => remFor(r.id)?.projected_date },
        ];
        return <DataTable key={tab} {...common} label={t('tab.maintenance')} cols={cols} rows={filtered(data.items, (r) => [r.name, r.note])} rowClass={(r) => `og-st-${remFor(r.id)?.status ?? ''}`} initialSort={['next', 'asc']} />;
      }
      case 'costs': {
        const cols: Col<Cost>[] = [
          { key: 'date', label: t('f.date'), width: 108, render: (r) => fmtDate(r.date, L), sort: (r) => r.date },
          { key: 'category', label: t('f.category'), width: 150, render: (r) => t(`cat.${r.category}` as Key), sort: (r) => r.category },
          { key: 'amount', label: t('f.amount'), num: true, width: 130, render: (r) => money(r.amount, r.currency), sort: (r) => r.amount },
          { key: 'period', label: t('col.period'), width: 222, render: (r) => (r.period_from || r.period_to ? `${fmtDate(r.period_from, L)} – ${fmtDate(r.period_to, L)}` : '–') },
          { key: 'note', label: t('f.note'), render: (r) => r.note },
        ];
        return <DataTable key={tab} {...common} label={t('tab.costs')} cols={cols} rows={filtered(data.costs, (r) => [r.date, fmtDate(r.date, L), r.note, t(`cat.${r.category}` as Key)])} initialSort={sortFirst} />;
      }
      case 'parts': {
        const cols: Col<Part>[] = [
          { key: 'date', label: t('f.date'), width: 108, render: (r) => fmtDate(r.date, L), sort: (r) => r.date },
          { key: 'name', label: t('f.name'), render: (r) => r.name, sort: (r) => r.name.toLowerCase() },
          { key: 'pn', label: t('f.part_number'), width: 130, render: (r) => <span className="ou-mono">{r.part_number}</span>, sort: (r) => r.part_number },
          { key: 'brand', label: t('f.brand'), width: 110, render: (r) => r.brand, sort: (r) => r.brand },
          { key: 'qty', label: t('f.quantity'), num: true, width: 70, render: (r) => fmtNum(r.quantity, 0, L) },
          { key: 'amount', label: t('f.amount'), num: true, width: 120, render: (r) => money(r.amount, r.currency), sort: (r) => r.amount },
          { key: 'km', label: t('col.km'), num: true, width: 110, render: (r) => fmtKm(r.km, L), sort: (r) => r.km },
          { key: 'warranty', label: t('f.warranty_until'), width: 110, render: (r) => fmtDate(r.warranty_until, L), sort: (r) => r.warranty_until },
        ];
        return <DataTable key={tab} {...common} label={t('tab.parts')} cols={cols} rows={filtered(data.parts, (r) => [r.date, fmtDate(r.date, L), r.name, r.part_number, r.brand, r.note])} initialSort={sortFirst} />;
      }
      case 'odometer': {
        const cols: Col<OdoRow>[] = [
          { key: 'date', label: t('f.date'), width: 110, render: (r) => fmtDate(r.date, L), sort: (r) => r.date + String(r.effective).padStart(10, '0') },
          { key: 'km', label: t('col.km'), num: true, width: 130, render: (r) => fmtKm(r.km, L), sort: (r) => r.km },
          { key: 'eff', label: t('col.effective'), num: true, width: 130, render: (r) => fmtKm(r.effective, L), sort: (r) => r.effective },
          { key: 'src', label: t('col.source'), width: 150, render: (r) => t(`src.${r.src}` as Key), sort: (r) => r.src },
          { key: 'rep', label: t('col.replaced'), render: (r) => (r.replaced ? `${t('yes')}${r.old_final != null ? ` · ${fmtKm(r.old_final, L)}` : ''}` : '') },
        ];
        return <DataTable key={tab} {...common} label={t('tab.odometer')} cols={cols} rows={filtered(odoRows, (r) => [r.date, fmtDate(r.date, L), r.km, t(`src.${r.src}` as Key)])} initialSort={sortFirst} />;
      }
      case 'diagnose': {
        const cols: Col<Diagnostic>[] = [
          { key: 'date', label: t('f.date'), width: 108, render: (r) => fmtDate(r.date, L), sort: (r) => r.read_at },
          { key: 'kind', label: t('col.type'), width: 140, render: (r) => t(`obd.${r.kind}` as Key), sort: (r) => r.kind },
          { key: 'result', label: t('obd.col'), width: 210, render: (r) => <DiagBadge d={r} t={t} lang={L} /> },
          { key: 'codes', label: t('obd.obd'), render: (r) => <span className="ou-mono">{faultCodes(r).join(', ')}</span>, title: (r) => faultCodes(r).join(', ') },
          { key: 'km', label: t('col.km'), num: true, width: 120, render: (r) => fmtKm(r.km, L), sort: (r) => r.km },
        ];
        return <DataTable key={tab} {...common} empty={query ? t('noMatch') : t('obd.empty')} label={t('tab.diagnose')} cols={cols} initialSort={sortFirst}
          rows={filtered(data.diagnostics, (r) => [r.date, fmtDate(r.date, L), t(`obd.${r.kind}` as Key), ...faultCodes(r)])} />;
      }
      case 'documents': {
        const chk = (id: number) => data.checks.find((c) => c.id === id);
        const cols: Col<Doc>[] = [
          { key: 'name', label: t('f.name'), render: (r) => r.name, sort: (r) => r.name.toLowerCase() },
          { key: 'category', label: t('f.category'), width: 140, render: (r) => t(`doccat.${r.category}` as Key), sort: (r) => r.category },
          { key: 'expires', label: t('col.expires'), width: 150, render: (r) => { const st = expiryState(r, today, lead.days); return st ? <><span className={`ou-badge ${st === 'expired' ? 'ou-error' : st === 'expiring' ? 'ou-warn' : 'ou-ok'}`}>{t(`doc.${st}` as Key)}</span> {fmtDate(r.expires, L)}</> : '–'; }, sort: (r) => r.expires },
          { key: 'links', label: t('col.links'), width: 170, render: (r) => docLinks(r) || '–', title: (r) => docLinks(r) },
          { key: 'added', label: t('col.added'), width: 108, render: (r) => fmtDate(r.added, L), sort: (r) => r.added },
          { key: 'size', label: t('col.size'), num: true, width: 90, render: (r) => fmtBytes(r.size, L), sort: (r) => r.size },
          { key: 'sha', label: t('col.sha'), width: 140, render: (r) => <span className="ou-mono">{shortHash(r.sha256)}</span>, title: (r) => r.sha256 },
          { key: 'check', label: t('col.check'), width: 110, render: (r) => { const c = chk(r.id); return c ? <span className={`ou-badge ${c.ok ? 'ou-ok' : 'ou-error'}`}>{t(c.ok ? 'doc.ok' : `doc.${c.problem}` as Key)}</span> : '–'; } },
        ];
        const docs = filterDocs(data.documents, { ...docFilter, within: lead.days }, today);
        return <DataTable key={tab} {...common} empty={query || docs.length < data.documents.length ? t('noMatch') : t('noRows')} label={t('tab.documents')} cols={cols} rows={filtered(docs, (r) => [r.name, r.original_name, r.note, t(`doccat.${r.category}` as Key), docLinks(r)])} rowClass={(r) => { const st = expiryState(r, today, lead.days); return st === 'expired' ? 'og-st-overdue' : st === 'expiring' ? 'og-st-soon' : ''; }} />;
      }
      default:
        return null;
    }
  };

  const inspector = (): ReactNode => {
    if (view?.kind === 'reminders') {
      const r = selRem;
      if (!r) return <p className="og-side-note">{t('selectHint')}</p>;
      return <>
        <div className="og-insp-actions">
          {r.source === 'item' && <button className="ou-btn" data-act="done" onClick={() => markDone(r)}><Icon name="check" />{t('m.done')}</button>}
          {r.source === 'item' && <button className="ou-btn" data-act="postpone" onClick={() => postpone(r)}>{t('m.postpone')}</button>}
          <button className="ou-btn" onClick={() => openReminder(r)}>{t('open')}</button>
        </div>
        <ReminderProps r={r} t={t} lang={L} />
      </>;
    }
    if (!vehicle || !data) return null;
    const actions = (extra?: ReactNode) => (
      <div className="og-insp-actions">
        {extra}
        <button className="ou-btn" onClick={editSelected}>{tab === 'documents' ? t('open') : t('edit')}</button>
        <button className="ou-btn ou-danger" onClick={deleteSelected}><Icon name="trash" />{t('delete')}</button>
      </div>
    );
    if (selId != null) {
      switch (tab) {
        case 'fuel': {
          const r = data.fuel.find((x) => x.id === selId); const f = fillFor(selId);
          if (r) return <>{actions()}<Props label={t('rec.fuel')} rows={[
            [t('f.date'), fmtDate(r.date, L)], [t('f.km'), fmtKm(r.km, L)], [t('col.effective'), fmtKm(f?.effective_km, L)], [t('f.quantity'), fmtQty(r.quantity, r.unit, L)],
            [t('f.amount'), money(r.amount, r.currency)], [t('col.price'), f?.price_per_unit != null ? `${r.currency} ${fmtNum(f.price_per_unit / 100, 3, L)} / ${r.unit === 'kwh' ? 'kWh' : 'l'}` : '–'],
            [t('f.full'), r.full ? t('yes') : t('no')], [t('f.missed'), r.missed ? t('yes') : t('no')],
            [t('col.distance'), f?.distance != null ? fmtKm(f.distance, L) : '–'], [t('col.consumption'), f?.consumption != null ? `${fmtNum(f.consumption, 2, L)} ${consUnit(r.unit)}` : (f?.reason ? t(`fill.${f.reason}` as Key) : '–')],
            [t('f.station'), r.station || '–'], [t('f.note'), r.note || '–'],
          ]} /></>;
          break;
        }
        case 'services': {
          const r = data.services.find((x) => x.id === selId);
          if (r) {
            const docs = data.documents.filter((d) => d.service_id === r.id).map((d) => d.name).join(', ');
            const parts = data.parts.filter((p) => p.service_id === r.id).map((p) => p.name).join(', ');
            return <>{actions()}<Props label={t(`svc.${r.kind}` as Key)} rows={[
              [t('f.date'), fmtDate(r.date, L)], [t('f.km'), fmtKm(r.km, L)], [t('f.title'), r.title], [t('f.workshop'), r.workshop || '–'], [t('f.amount'), money(r.amount, r.currency)],
              [t('f.items'), itemNames(r.items) || '–'], [t('tab.parts'), parts || '–'], [t('tab.documents'), docs || '–'], [t('f.note'), r.note || '–'],
            ]} /></>;
          }
          break;
        }
        case 'maintenance': {
          const it = data.items.find((x) => x.id === selId); const m = remFor(selId);
          if (it && m) return <>
            {actions(<>
              <button className="ou-btn" data-act="done" onClick={() => markDone(m)}><Icon name="check" />{t('m.done')}</button>
              <button className="ou-btn" data-act="postpone" onClick={() => postpone(m)}>{t('m.postpone')}</button>
              {m.postponed && <button className="ou-btn" data-act="cancel-postpone" onClick={() => cancelPostponement(m)}>{t('m.cancelPostpone')}</button>}
            </>)}
            <ReminderProps r={m} t={t} lang={L} />
            {it.note && <Props rows={[[t('f.note'), it.note]]} />}
            <HistoryList h={history?.item.id === it.id ? history : null} t={t} lang={L} />
          </>;
          break;
        }
        case 'costs': {
          const r = data.costs.find((x) => x.id === selId);
          if (r) return <>{actions()}<Props label={t(`cat.${r.category}` as Key)} rows={[
            [t('f.date'), fmtDate(r.date, L)], [t('f.amount'), money(r.amount, r.currency)], [t('f.period_from'), fmtDate(r.period_from, L)], [t('f.period_to'), fmtDate(r.period_to, L)], [t('f.note'), r.note || '–'],
          ]} /></>;
          break;
        }
        case 'parts': {
          const r = data.parts.find((x) => x.id === selId);
          if (r) {
            const s = data.services.find((x) => x.id === r.service_id);
            return <>{actions()}<Props label={r.name} rows={[
              [t('f.date'), fmtDate(r.date, L)], [t('f.part_number'), r.part_number || '–'], [t('f.brand'), r.brand || '–'], [t('f.quantity'), fmtNum(r.quantity, 0, L)], [t('f.amount'), money(r.amount, r.currency)],
              [t('f.km'), fmtKm(r.km, L)], [t('f.service_id'), s ? `${fmtDate(s.date, L)} · ${s.title}` : '–'], [t('f.warranty_until'), fmtDate(r.warranty_until, L)], [t('f.note'), r.note || '–'],
            ]} /></>;
          }
          break;
        }
        case 'odometer': {
          const r = odoRows.find((x) => x.id === selId);
          if (r) return <>{r.src !== 'purchase' && actions()}<Props label={t(`src.${r.src}` as Key)} rows={[
            [t('f.date'), fmtDate(r.date, L)], [t('f.km'), fmtKm(r.km, L)], [t('col.effective'), fmtKm(r.effective, L)], [t('f.replaced'), r.replaced ? t('yes') : t('no')],
            ...(r.replaced ? [[t('f.old_final_km'), fmtKm(r.old_final, L)] as [string, ReactNode]] : []),
          ]} /></>;
          break;
        }
        case 'diagnose': {
          const r = data.diagnostics.find((x) => x.id === selId);
          if (r) return <>
            <div className="og-insp-actions"><button className="ou-btn ou-danger" onClick={deleteSelected}><Icon name="trash" />{t('delete')}</button></div>
            <Props label={t(`obd.${r.kind}` as Key)} rows={diagRows(r, t, L)} />
          </>;
          break;
        }
        case 'documents': {
          const d = data.documents.find((x) => x.id === selId); const c = data.checks.find((x) => x.id === selId);
          if (d) {
            const s = data.services.find((x) => x.id === d.service_id);
            const co = data.costs.find((x) => x.id === d.cost_id);
            const pa = data.parts.find((x) => x.id === d.part_id);
            const st = expiryState(d, today, lead.days);
            return <>{actions(<button className="ou-btn" data-act="edit-document" onClick={() => editDocument(d)}>{t('doc.editDetails')}</button>)}<Props label={d.name} rows={[
              [t('f.category'), t(`doccat.${d.category}` as Key)], [t('doc.file'), d.original_name], [t('col.added'), fmtDate(d.added, L)], [t('col.size'), fmtBytes(d.size, L)],
              [t('f.expires'), d.expires ? `${fmtDate(d.expires, L)}${st ? ` · ${t(`doc.${st}` as Key)}` : ''}` : '–'],
              [t('col.check'), c ? t(c.ok ? 'doc.ok' : `doc.${c.problem}` as Key) : '–'], [t('f.service_id_doc'), s ? `${fmtDate(s.date, L)} · ${s.title}` : '–'],
              [t('f.cost_id'), co ? `${fmtDate(co.date, L)} · ${t(`cat.${co.category}` as Key)} · ${money(co.amount, co.currency)}` : '–'], [t('f.part_id'), pa ? `${fmtDate(pa.date, L)} · ${pa.name}` : '–'],
              [t('f.note'), d.note || '–'],
            ]} /><div className="og-hash"><span className="ou-label">{t('col.sha')}</span><code className="ou-mono">{d.sha256}</code></div></>;
          }
          break;
        }
      }
    }
    const v = vehicle;
    return (
      <>
        <div className="og-insp-actions">
          <button className="ou-btn" onClick={editVehicle}>{t('editVehicle')}</button>
          <button className="ou-btn ou-danger" onClick={deleteVehicle}><Icon name="trash" />{t('delete')}</button>
        </div>
        <Props label={t('rec.vehicle')} rows={[
          [t('v.kind'), t(`kind.${v.kind}` as Key)], [t('v.name'), v.name], [t('v.make'), v.make || '–'], [t('v.model'), v.model || '–'], [t('v.year'), v.year != null ? String(v.year) : '–'],
          [t(v.id_kind === 'frame' ? 'idk.frame' : 'insp.vin'), v.vin ? <span className="ou-mono">{v.vin}</span> : '–'], [t('v.plate'), v.plate || '–'], [t('v.fuel'), t(`fuel.${v.fuel}` as Key)],
          [t('v.currency'), v.currency], [t('v.purchase_date'), fmtDate(v.purchase_date, L)], [t('v.purchase_price'), money(v.purchase_price, v.currency)], [t('v.purchase_km'), fmtKm(v.purchase_km, L)],
          [t('v.notes'), v.notes || '–'],
        ]} />
      </>
    );
  };

  const year = today.slice(0, 4);

  const overview = (): ReactNode => {
    if (!data || !vehicle || !current) return null;
    const cd = data.costData.report;
    const yr = cd.years.find((p) => p.key === year);
    const perCur = (tot: Partial<Record<Currency, number>> | undefined) => {
      const e = Object.entries(tot ?? {});
      return e.length ? e.map(([c, a]) => money(a, c as Currency)).join(' · ') : `${t('unavailable')}: ${t('why.costs')}`;
    };
    const perKm = Object.entries(cd.all.per_km);
    const rate = data.readings.rate;
    const units = data.consumption.units;
    const lastDiag = data.diagnostics.find((d) => d.kind !== 'coding');
    return (
      <div className="ou-panel-body og-overview">
        <div className="og-ov-grid">
        <div>
        <Props label={t('ov.figures')} rows={[
          [t('ov.current'), current.current_km != null ? `${fmtKm(current.current_km, L)} (${fmtDate(current.current_date, L)})` : `${t('unavailable')}: ${t('reason.no_readings')}`],
          [t('ov.rate'), rate ? t('ov.rateVal', { v: fmtNum(rate.km_per_day, 1, L) }) : `${t('unavailable')}: ${t('why.readings')}`],
          ...(units.length ? units.map((u) => [`${t('ov.consumption')} (${t(`unit.${u.unit}` as Key)})`, u.average != null ? t('fuelAvg', { v: fmtNum(u.average, 2, L), unit: u.unit === 'kwh' ? 'kWh' : 'l', km: fmtKm(u.distance, L), n: u.segments }) : `${t('unavailable')}: ${t('why.full')}`] as [string, ReactNode])
            : [[t('ov.consumption'), `${t('unavailable')}: ${t('why.full')}`] as [string, ReactNode]]),
          [t('ov.costsYear', { year }), perCur(yr?.totals)],
          [t('ov.costsAll'), perCur(cd.all.totals)],
          [t('ov.perKm'), perKm.length ? perKm.map(([c, v]) => `${c} ${fmtNum(v / 100, 3, L)}/km`).join(' · ') : `${t('unavailable')}: ${Object.keys(cd.all.totals).length ? t('why.distance') : t('why.costs')}`],
          [t('ov.next'), current.next ? `${remName(current.next)} · ${fmtDate(current.next.next_date, L)} · ${t(`status.${current.next.status}` as Key)}` : '–'],
          ...(lastDiag ? [[t('ov.diagnosis'), `${fmtDate(lastDiag.date, L)} · ${t(`obd.${lastDiag.kind}` as Key)} · ${diagText(lastDiag, t, L)}`] as [string, ReactNode]] : []),
          [t('ov.records'), t('ov.recordsVal', { fuel: data.fuel.length, services: data.services.length, costs: data.costs.length, docs: data.documents.length })],
        ]} />
        </div>
        <div>
        <div className="ou-props og-props"><div className="ou-group">{t('ov.reminders')}</div></div>
        {!data.reminders.length ? <p className="og-side-note">{t('rem.none')}</p> : (
          <table className="ou-table og-table og-mini">
            <thead><tr><th>{t('f.name')}</th><th>{t('col.next')}</th><th>{t('col.dueBy')}</th><th className="ou-num">{t('col.left')}</th><th>{t('col.status')}</th></tr></thead>
            <tbody>{data.reminders.map((r, i) => (
              <tr key={i} data-source={r.source} onDoubleClick={() => openReminder(r)}>
                <td>{remName(r)}</td><td>{fmtDate(r.next_date, L)}</td><td>{r.due_by ? t(`dueBy.${r.due_by}` as Key) : '–'}</td>
                <td className="ou-num">{remaining(r, t, L)}</td><td><Badge status={r.status} t={t} estimated={r.estimated} /></td>
              </tr>
            ))}</tbody>
          </table>
        )}
        </div>
        </div>
      </div>
    );
  };

  const timeline = (): ReactNode => {
    if (!data) return null;
    const all = data.timeline.map((r) => (r.type === 'diagnostic' ? { ...r, title: t(`obd.${r.title}` as Key), detail: resultText(r.title, r.count ?? 0, t, L) } : r));
    const rows = all.filter((r) => matches(query, r.title, r.detail, r.when, ...r.items));
    const future = rows.filter((r) => r.future);
    const past = rows.filter((r) => !r.future);
    const row = (r: TimelineRow, i: number) => (
      <tr key={`${r.type}-${r.id}-${i}`} className={r.future ? 'og-future' : ''} onDoubleClick={() => {
        if (r.type === 'due') { setTab('maintenance'); setSel((s) => ({ ...s, maintenance: r.id })); }
        else if (r.type === 'expiry') { setTab('documents'); setSel((s) => ({ ...s, documents: r.id })); }
        else if (r.type === 'diagnostic') { setTab('diagnose'); setSel((s) => ({ ...s, diagnose: r.id })); }
        else if (r.type === 'part') { setTab('parts'); setSel((s) => ({ ...s, parts: r.id })); }
        else { setTab('services'); setSel((s) => ({ ...s, services: r.id })); }
      }}>
        <td><span className={`og-tl-dot og-tl-${r.type}`} />{fmtDate(r.when, L)}</td>
        <td className="ou-num">{r.km != null ? fmtKm(r.km, L) : '–'}</td>
        <td>{r.type === 'due' || r.type === 'expiry' ? <Badge status={r.status ?? 'unknown'} t={t} estimated={r.estimated} /> : r.type === 'part' ? t('tl.part') : r.type === 'diagnostic' ? t('tl.diagnostic') : t(`svc.${r.type}` as Key)}</td>
        <td>{r.type === 'expiry' ? `${r.title} (${t('rem.expires')})` : r.title}</td>
        <td className="ou-muted">{r.type === 'expiry' ? '' : r.type === 'due' ? (r.detail ? `${t('col.dueBy')}: ${t(`dueBy.${r.detail}` as Key)}` : '') : [r.detail, r.items.join(', ')].filter(Boolean).join(' · ')}</td>
        <td className="ou-num">{money(r.amount, r.currency)}</td>
      </tr>
    );
    return (
      <div className="ou-panel-body og-tablewrap">
        {!rows.length ? <div className="ou-empty og-empty-small"><span>{query ? t('noMatch') : t('noRows')}</span></div> : (
          <table className="ou-table og-table og-timeline" style={{ minWidth: 760 }}>
            <colgroup><col style={{ width: 134 }} /><col style={{ width: 112 }} /><col style={{ width: 120 }} /><col /><col /><col style={{ width: 110 }} /></colgroup>
            <thead><tr><th>{t('f.date')}</th><th className="ou-num">{t('col.km')}</th><th>{t('col.type')}</th><th>{t('f.title')}</th><th>{t('f.note')}</th><th className="ou-num">{t('f.amount')}</th></tr></thead>
            <tbody>
              {future.length > 0 && <tr className="og-tl-sep"><td colSpan={6}>{t('tl.upcoming')}</td></tr>}
              {future.map(row)}
              <tr className="og-tl-sep og-tl-today"><td colSpan={6}>{t('tl.today')} · {fmtDate(today, L)}</td></tr>
              {past.map(row)}
            </tbody>
          </table>
        )}
      </div>
    );
  };

  const analysis = (): ReactNode => {
    if (!data || !vehicle) return null;
    const rep = data.costData.report;
    const curs = rep.currencies.length ? rep.currencies : [vehicle.currency];
    const cur: Currency = anCur && curs.includes(anCur) ? anCur : curs.includes(vehicle.currency) ? vehicle.currency : curs[0];
    const years = rep.years.map((p) => p.key);
    const yr = anYear === 'all' ? 'all' : anYear && years.includes(anYear) ? anYear : years.includes(year) ? year : years[years.length - 1] ?? year;
    const fmtShort = (v: number) => fmtNum(v / 100, 0, L);
    const period = yr === 'all' ? rep.all : rep.years.find((p) => p.key === yr);
    const cats = categoryRows(period, cur);
    const series = CHART_GROUPS.map((g) => ({ key: g, label: t(`grp.${g}` as Key), color: GROUP_COLORS[g] }));
    const bars = yr === 'all'
      ? rep.years.map((p) => ({ label: p.key, values: groupValues(p, cur) as Record<string, number> }))
      : monthBars(data.costData, yr, cur).map((m) => ({ label: fmtMonth(m.month, L).slice(0, 2), values: m.values as Record<string, number> }));
    const perKmYears = rep.years;
    const mainSummary = data.consumption.units.find((u) => u.unit === (vehicle.fuel === 'electric' ? 'kwh' : 'l')) ?? data.consumption.units[0];
    const mainUnit = mainSummary?.unit;
    const pts = consumptionPoints(data.consumption.fills, mainUnit);
    const consFills = data.consumption.fills.filter((f) => f.unit === mainUnit && f.consumption != null);
    const trend = trendPoints(rep.trend, cur);
    const trendRows = rep.trend.filter((p) => p.currency === cur);
    const tick = (d: string) => (d.slice(5, 7) === '01' ? d.slice(0, 4) : fmtMonth(d.slice(0, 7), L));
    const range = (xs: { x: string }[]) => (xs.length ? t('an.desc', { n: xs.length, from: fmtDate(xs[0].x, L), to: fmtDate(xs[xs.length - 1].x, L) }) : '');
    const usedGroups = CHART_GROUPS.filter((g) => bars.some((b) => (b.values[g] ?? 0) !== 0));
    const hasData = period && (period.totals[cur] ?? 0) !== 0;
    return (
      <div className="ou-panel-body og-analysis">
        <div className="og-an-bar">
          <label>{t('an.year')} <select className="ou-select" aria-label={t('an.year')} value={yr} onChange={(e) => setAnYear(e.target.value)}>
            {years.map((y) => <option key={y} value={y}>{y}</option>)}{!years.includes(yr) && yr !== 'all' && <option value={yr}>{yr}</option>}<option value="all">{t('an.allYears')}</option>
          </select></label>
          <label>{t('an.currency')} <select className="ou-select" aria-label={t('an.currency')} value={cur} onChange={(e) => setAnCur(e.target.value as Currency)}>{curs.map((c) => <option key={c}>{c}</option>)}</select></label>
          <span className="ou-hint og-an-note">{t('an.note')}</span>
        </div>
        <div className="og-an-grid">
        <section className="og-an-sec" aria-label={t('an.monthly', { year: yr === 'all' ? t('an.allYears') : yr })}>
          <h3>{yr === 'all' ? t('an.yearly') : t('an.monthly', { year: yr })} <span className="ou-muted">({cur})</span></h3>
          {hasData ? <>
            <StackedBars label={yr === 'all' ? t('an.yearly') : t('an.monthly', { year: yr })} desc={t('an.descBars', { cur })} labels={bars.map((b) => b.label)} series={series} values={bars.map((b) => b.values)} fmt={fmtShort} />
            <DataDetails testId="table-monthly" summary={t('an.table')} head={[{ label: yr === 'all' ? t('col.year') : t('col.month') }, ...usedGroups.map((g) => ({ label: t(`grp.${g}` as Key), num: true })), { label: t('col.total'), num: true }]}
              rows={bars.map((b, i) => [yr === 'all' ? b.label : fmtMonth(`${yr}-${String(i + 1).padStart(2, '0')}`, L), ...usedGroups.map((g) => money(b.values[g] ?? 0, cur)), money(usedGroups.reduce((sum, g) => sum + (b.values[g] ?? 0), 0), cur)])} />
          </> : <p className="og-side-note">{t('an.noData', { year: yr === 'all' ? t('an.allYears') : yr, cur })}</p>}
        </section>
        <section className="og-an-sec">
          <h3>{t('an.byCategory', { year: yr === 'all' ? t('an.allYears') : yr })} <span className="ou-muted">({cur})</span></h3>
          {cats.length ? (
            <table className="ou-table og-table og-cats">
              <colgroup><col /><col style={{ width: 140 }} /><col style={{ width: '40%' }} /></colgroup>
              <thead><tr><th>{t('f.category')}</th><th className="ou-num">{t('f.amount')}</th><th>{t('col.share')}</th></tr></thead>
              <tbody>{cats.map((c) => (
                <tr key={c.category} data-cat={c.category}><td>{t(`cat.${c.category}` as Key)}</td><td className="ou-num">{money(c.amount, cur)}</td>
                  <td><span className="og-share"><i style={{ width: `${Math.round(c.share * 100)}%`, background: GROUP_COLORS[groupOf(c.category)] }} /><span>{fmtNum(c.share * 100, 1, L)} %</span></span></td></tr>
              ))}</tbody>
              <tfoot><tr><td>{t('col.total')}</td><td className="ou-num">{money(period?.totals[cur] ?? 0, cur)}</td><td /></tr></tfoot>
            </table>
          ) : <p className="og-side-note">{t('an.noData', { year: yr === 'all' ? t('an.allYears') : yr, cur })}</p>}
        </section>
        <section className="og-an-sec" data-testid="trend">
          <h3>{t('an.trend', { n: rep.trend_months })} <span className="ou-muted">({cur}/km)</span></h3>
          {trend.length ? <>
            <LineChart testId="chart-trend" zero label={t('an.trend', { n: rep.trend_months })} desc={range(trend)} points={trend} fmt={(v) => fmtNum(v, 3, L)} fmtX={(x) => fmtDate(x, L)} fmtTick={tick} />
            <p className="ou-hint">{t('an.trendNote', { n: rep.trend_months })}</p>
            <DataDetails testId="table-trend" summary={t('an.table')} head={[{ label: t('col.period') }, { label: t('col.costs'), num: true }, { label: t('col.distance'), num: true }, { label: t('col.perKm'), num: true }]}
              rows={trendRows.map((p) => [`${fmtDate(p.from, L)} – ${fmtDate(p.to, L)}`, money(p.cost, cur), p.distance != null ? `${fmtKm(p.distance, L)}${p.complete ? '' : ' *'}` : <span className="ou-muted">{t('unavailable')}</span>,
                p.per_km != null && p.distance ? `${cur} ${fmtNum(p.per_km / 100, 3, L)}` : <span className="ou-muted" title={t('why.distance')}>{t('unavailable')}</span>])} />
          </> : <p className="og-side-note">{t('an.noTrend')}</p>}
        </section>
        <section className="og-an-sec">
          <h3>{t('an.perKm')} <span className="ou-muted">({cur}/km)</span></h3>
          {perKmYears.length ? <>
            <Bars label={t('an.perKm')} labels={perKmYears.map((p) => p.key)} values={perKmYears.map((p) => (p.per_km[cur] != null ? p.per_km[cur]! / 100 : null))}
              notes={perKmYears.map((p) => (p.distance != null && !p.distance_complete ? t('an.partial') : null))} fmt={(v) => fmtNum(v, 3, L)} />
            <table className="ou-table og-table og-peryear">
              <thead><tr><th>{t('col.year')}</th><th className="ou-num">{t('col.total')}</th><th className="ou-num">{t('col.distance')}</th><th className="ou-num">{t('col.perKm')}</th></tr></thead>
              <tbody>{[...perKmYears, rep.all].map((p) => (
                <tr key={p.key} data-year={p.key}><td>{p.key === 'all' ? t('an.allYears') : p.key}</td><td className="ou-num">{money(p.totals[cur] ?? 0, cur)}</td>
                  <td className="ou-num">{p.distance != null ? `${fmtKm(p.distance, L)}${p.distance_complete ? '' : ' *'}` : <span className="ou-muted" title={t('why.distance')}>{t('unavailable')}</span>}</td>
                  <td className="ou-num">{p.per_km[cur] != null ? `${cur} ${fmtNum(p.per_km[cur]! / 100, 3, L)}` : <span className="ou-muted" title={t('why.distance')}>{t('unavailable')}</span>}</td></tr>
              ))}</tbody>
            </table>
            {perKmYears.some((p) => p.distance != null && !p.distance_complete) && <p className="ou-hint">* {t('an.partial')}</p>}
          </> : <p className="og-side-note">{t('why.costs')}</p>}
        </section>
        <section className="og-an-sec">
          <h3>{t('an.consumption')} {mainUnit && <span className="ou-muted">({consUnit(mainUnit)})</span>}</h3>
          {pts.length ? <>
            <LineChart testId="chart-consumption" label={t('an.consumption')} desc={range(pts)} points={pts} fmt={(v) => fmtNum(v, 1, L)} fmtX={(x) => fmtDate(x, L)} fmtTick={tick}
              avg={mainSummary?.average ?? null} avgLabel={mainSummary?.average != null ? t('an.avgLine', { v: fmtNum(mainSummary.average, 2, L) }) : undefined} />
            <DataDetails testId="table-consumption" summary={t('an.table')} head={[{ label: t('f.date') }, { label: t('col.km'), num: true }, { label: t('col.distance'), num: true }, { label: t('col.consumption'), num: true }]}
              rows={consFills.map((f) => [fmtDate(f.date, L), fmtKm(f.km, L), fmtKm(f.distance, L), `${fmtNum(f.consumption!, 2, L)} ${consUnit(f.unit)}`])} />
          </> : <p className="og-side-note">{t('an.noConsumption')}</p>}
          {data.consumption.mixed && <p className="ou-hint">{t('mixedNote')}</p>}
        </section>
        </div>
      </div>
    );
  };

  const remindersView = (): ReactNode => {
    const cols: Col<Reminder & { id: number }>[] = [
      { key: 'vehicle', label: t('col.vehicle'), width: 160, render: (r) => r.vehicle, sort: (r) => r.vehicle.toLowerCase() },
      { key: 'item', label: t('f.name'), render: (r) => remName(r), sort: (r) => r.item.toLowerCase() },
      { key: 'status', label: t('col.status'), width: 150, render: (r) => <Badge status={r.status} t={t} estimated={r.estimated} />, title: (r) => [reasonText(r), r.postponed ? `${t('m.postponed')}: ${r.postponed.reason}` : ''].filter(Boolean).join(' · '), sort: (r) => ['overdue', 'due', 'soon', 'ok', 'unknown'].indexOf(r.status) },
      { key: 'next', label: t('col.next'), width: 108, render: (r) => fmtDate(r.next_date, L), sort: (r) => r.next_date },
      { key: 'interval', label: t('col.interval'), width: 196, render: (r) => (r.source === 'document' ? t(`doccat.${r.category ?? 'other'}` as Key) : interval(r.interval_km, r.interval_months)) },
      { key: 'due_date', label: t('col.dueDate'), width: 108, render: (r) => fmtDate(r.due_date, L), sort: (r) => r.due_date },
      { key: 'due_km', label: t('col.dueKm'), num: true, width: 104, render: (r) => fmtKm(r.due_km, L), sort: (r) => r.due_km },
      { key: 'proj', label: t('col.projected'), width: 116, render: (r) => fmtDate(r.projected_date, L), sort: (r) => r.projected_date },
    ];
    const rows = allRem.map((r, i) => ({ ...r, id: i + 1 })).filter((r) => matches(query, r.vehicle, r.item));
    return (
      <>
        <div className="og-head"><div className="og-head-text"><b>{t('nav.reminders')}</b><span>{t('rem.rule', { days: lead.days, km: fmtNum(lead.km, 0, L) })}</span></div></div>
        <DataTable label={t('nav.reminders')} cols={cols} rows={rows} sel={selId} onSelect={(id) => select(id)} empty={allRem.length ? t('noMatch') : t('rem.none')}
          onContext={(_, x, y) => rowMenu(x, y)} onOpen={(r) => openReminder(r)} rowClass={(r) => `og-st-${r.status}`} />
      </>
    );
  };

  const overdueTotal = vehicles.reduce((s, v) => s + v.overdue, 0);
  const dueTotal = vehicles.reduce((s, v) => s + v.due, 0);
  const soonTotal = vehicles.reduce((s, v) => s + v.soon, 0);
  const urgentTotal = overdueTotal + dueTotal;

  return (
    <div className="ou-app og-app">
      <Menubar menus={menus} />
      <div className="ou-toolbar og-toolbar" role="toolbar" aria-label="OpenGarage">
        <Brand />
        <span className="ou-sep" />
        <button className="ou-btn" onClick={newVehicle} data-act="new-vehicle"><Icon name="plus" />{t('newVehicle')}</button>
        <span className="ou-sep" />
        <button className="ou-btn" disabled={!can.entry} onClick={newEntry} data-act="new-entry" title="Ctrl+N"><Icon name="plus" />{kind ? t('dlgNew', { what: t(`rec.${kind}` as Key) }) : tab === 'documents' ? t('addDocument') : t('addEntry')}</button>
        <button className="ou-btn" disabled={!can.edit} onClick={editSelected} data-act="edit">{tab === 'documents' && <Icon name="open" />}{tab === 'documents' ? t('open') : t('edit')}</button>
        <button className="ou-btn" disabled={!can.row} onClick={deleteSelected} data-act="delete"><Icon name="trash" />{t('delete')}</button>
        <span className="ou-grow" />
        <label className="ou-search og-search">
          <Icon name="search" />
          <input ref={searchRef} className="ou-input" type="search" aria-label={t('search')} placeholder={t('searchPlaceholder')} value={query} onChange={(e) => setQuery(e.target.value)} />
          <kbd>Ctrl+F</kbd>
        </label>
        <button className="ou-icon-btn" aria-label={t('backup')} title={t('backup')} onClick={showBackup}><Icon name="download" /></button>
        <button className="ou-icon-btn" aria-label={t('settings')} title={t('settings')} onClick={showSettings}><Icon name="gear" /></button>
      </div>
      <div className="ou-workspace">
        <aside className="ou-panel ou-side" style={{ flex: `0 0 ${sideW}px` }}>
          <div className="ou-panel-body">
            <nav className="ou-nav og-nav" aria-label={t('nav.vehicles')}>
              <button className="og-nav-rem" aria-current={view?.kind === 'reminders' ? 'page' : undefined} onClick={() => setView({ kind: 'reminders' })}>
                <Icon name="clock" /><span>{t('nav.reminders')}</span>
                {urgentTotal > 0 ? <span className="ou-badge ou-error og-count">{urgentTotal}</span> : soonTotal > 0 ? <span className="ou-badge ou-warn og-count">{soonTotal}</span> : null}
              </button>
              <h4>{t('nav.vehicles')}</h4>
              {!vehicles.length && <p className="og-side-note">{t('noVehicles')}</p>}
              {vehicles.map((v) => (
                <button key={v.vehicle.id} className={`og-veh ${v.vehicle.archived ? 'og-archived' : ''}`} aria-current={vid === v.vehicle.id ? 'page' : undefined} data-vehicle={v.vehicle.id}
                  onClick={() => { setView({ kind: 'vehicle', id: v.vehicle.id! }); }}>
                  <span className="og-veh-text">
                    <b>{v.vehicle.name}</b>
                    <span>{[t(`kind.${v.vehicle.kind}` as Key), v.vehicle.plate, v.current_km != null ? fmtKm(v.current_km, L) : null, v.vehicle.archived ? t('archived') : null].filter(Boolean).join(' · ')}</span>
                  </span>
                  {v.overdue + v.due > 0 ? <span className="ou-dot ou-error" title={[v.overdue ? t('sb.overdue', { n: v.overdue }) : '', v.due ? t('sb.due', { n: v.due }) : ''].filter(Boolean).join(' · ')} /> : v.soon > 0 ? <span className="ou-dot ou-warn" title={t('sb.soon', { n: v.soon })} /> : null}
                </button>
              ))}
            </nav>
          </div>
        </aside>
        <div {...sideHandle} aria-label="Resize vehicles" />
        <main className="ou-panel og-main">
          {loadErr && <div className="ou-inline-msg ou-error og-msg" role="alert"><Icon name="alert" /><span>{loadErr}</span></div>}
          {openReadings.length > 0 && (
            <div className="ou-inline-msg ou-warn og-msg og-open" role="status" data-testid="open-readings">
              <Icon name="alert" /><span>{t('obd.open', { n: openReadings.length })}</span><button className="ou-btn" data-act="show-assign" onClick={() => showAssign()}>{t('obd.assign')}</button>
            </div>
          )}
          {view?.kind === 'reminders' ? remindersView() : !vehicle ? (
            <div className="ou-empty og-intro">
              <Icon name="box" />
              <b>{t('emptyTitle')}</b>
              <span>{t('emptyText')}</span>
              <button className="ou-btn ou-primary" onClick={newVehicle}><Icon name="plus" />{t('newVehicle')}</button>
            </div>
          ) : (
            <>
              <div className="og-head">
                <div className="og-head-text">
                  <b>{vehicle.name}</b>
                  <span>{[t(`kind.${vehicle.kind}` as Key), [vehicle.make, vehicle.model].filter(Boolean).join(' '), vehicle.year, vehicle.plate, current?.current_km != null ? fmtKm(current.current_km, L) : null].filter(Boolean).join(' · ')}</span>
                </div>
              </div>
              <div className="ou-tabs og-tabs" role="tablist" aria-label={vehicle.name}>
                {TABS.map((x, i) => (
                  <button key={x} role="tab" aria-selected={tab === x} data-tab={x} title={i < 10 ? `Alt+${(i + 1) % 10}` : undefined} onClick={() => setTab(x)}>{t(`tab.${x}` as Key)}
                    {x === 'maintenance' && current && current.overdue + current.due + current.soon > 0 && <span className={`ou-dot ${current.overdue + current.due ? 'ou-error' : 'ou-warn'} og-tabdot`} />}
                  </button>
                ))}
              </div>
              {tab === 'fuel' && data && (
                <div className="og-sub">
                  {data.consumption.units.length ? data.consumption.units.map((u) => (
                    <span key={u.unit} className="og-sub-item">{u.average != null ? t('fuelAvg', { v: fmtNum(u.average, 2, L), unit: u.unit === 'kwh' ? 'kWh' : 'l', km: fmtKm(u.distance, L), n: u.segments }) : t('fuelNone', { why: t('why.full') })}</span>
                  )) : <span className="og-sub-item ou-muted">{t('fuelNone', { why: t('why.full') })}</span>}
                </div>
              )}
              {tab === 'maintenance' && data && (
                <div className="og-sub">
                  <span className="og-sub-item">{t('m.leadInfo', { days: lead.days, km: fmtKm(lead.km, L) })}</span>
                  <span className="og-sub-act">
                    <button className="ou-btn" data-act="templates" onClick={showTemplates}>{t('m.templates')}</button>
                  </span>
                </div>
              )}
              {tab === 'documents' && data && (
                <div className="og-sub og-docbar">
                  <label>{t('f.category')} <select className="ou-select" name="doc-category" value={docFilter.category} onChange={(e) => setDocFilter((f) => ({ ...f, category: e.target.value }))}>
                    <option value="">{t('df.all')}</option>{DOC_CATEGORIES.map((c) => <option key={c} value={c}>{t(`doccat.${c}` as Key)}</option>)}
                  </select></label>
                  <label>{t('df.expiry')} <select className="ou-select" name="doc-expiry" value={docFilter.expiry} onChange={(e) => setDocFilter((f) => ({ ...f, expiry: e.target.value as DocFilter['expiry'] }))}>
                    {(['all', 'expiring', 'expired', 'none'] as const).map((x) => <option key={x} value={x}>{t(`df.exp.${x}` as Key, { days: lead.days })}</option>)}
                  </select></label>
                  <label>{t('df.linked')} <select className="ou-select" name="doc-linked" value={docFilter.linked} onChange={(e) => setDocFilter((f) => ({ ...f, linked: e.target.value as DocFilter['linked'] }))}>
                    {(['all', 'service', 'cost', 'part', 'none'] as const).map((x) => <option key={x} value={x}>{t(`df.link.${x}` as Key)}</option>)}
                  </select></label>
                  <span className="og-sub-act"><button className="ou-btn" data-act="verify-docs" onClick={() => void verifyDocuments()}>{t('verifyDocs')}</button></span>
                </div>
              )}
              {!data ? <div className="ou-empty"><span className="ou-spinner" /></div>
                : tab === 'overview' ? overview() : tab === 'timeline' ? timeline() : tab === 'analysis' ? analysis() : tableFor()}
            </>
          )}
          <Toasts items={toasts} dismiss={(id) => setToasts((l) => l.filter((x) => x.id !== id))} />
        </main>
        <div {...insHandle} aria-label="Resize details" />
        <aside className="ou-panel og-inspector" style={{ flex: `0 0 ${insW}px` }} aria-label={t('details')}>
          <div className="ou-panel-head">{t('details')}</div>
          <div className="ou-panel-body">{inspector()}</div>
        </aside>
      </div>
      <footer className="ou-statusbar">
        <span className="og-sb-path" title={info?.data}>{info ? t('sb.data', { path: info.data }) : ''}</span>
        <span>{t('sb.vehicles', { n: vehicles.length })}</span>
        {overdueTotal > 0 && <span className="og-sb-due" data-sb="overdue">{t('sb.overdue', { n: overdueTotal })}</span>}
        {dueTotal > 0 && <span className="og-sb-due" data-sb="due">{t('sb.due', { n: dueTotal })}</span>}
        {soonTotal > 0 && <span className="og-sb-soon">{t('sb.soon', { n: soonTotal })}</span>}
        <span className="ou-grow" />
        <span>{t('sb.today', { date: fmtDate(today, L) })}</span>
        {info && <span>{t('version', { v: info.version })}</span>}
      </footer>
      {dialog}
      <Confirm spec={confirm} cancelLabel={t('cancel')} onClose={() => setConfirm(null)} />
      {ctx && <MenuList items={rowItems()} x={ctx.x} y={ctx.y} label={t('details')} onClose={() => setCtx(null)} />}
    </div>
  );
}

function ReminderProps({ r, t, lang }: { r: Reminder; t: Tr; lang: Lang }) {
  if (r.source === 'document') {
    return (
      <Props label={`${r.item} · ${r.vehicle}`} rows={[
        [t('col.status'), <Badge key="b" status={r.status} t={t} />],
        [t('f.category'), t(`doccat.${r.category ?? 'other'}` as Key)],
        [t('f.expires'), fmtDate(r.due_date, lang)],
        [t('col.left'), remaining(r, t, lang)],
        [t('m.lead'), t('daysN', { n: r.lead_days })],
      ]} />
    );
  }
  const interval = [r.interval_km != null ? t('everyKm', { n: fmtNum(r.interval_km, 0, lang) }) : null, r.interval_months != null ? t('everyMonths', { n: r.interval_months }) : null].filter(Boolean).join(` ${t('or')} `);
  const un = (why: string | undefined) => `${t('unavailable')}${why ? `: ${why}` : ''}`;
  const reason = (k: string) => (r.reasons.includes(k) ? t(`reason.${k}` as Key) : undefined);
  return (
    <Props label={`${r.item} · ${r.vehicle}`} rows={[
      [t('col.status'), <Badge key="b" status={r.status} t={t} estimated={r.estimated} />],
      [t('col.interval'), interval || '–'],
      [t('col.lastDone'), r.last_from ? `${[r.last_date ? fmtDate(r.last_date, lang) : null, r.last_km != null ? fmtKm(r.last_km, lang) : null].filter(Boolean).join(' · ')} (${t(`from.${r.last_from}` as Key)})` : un(reason('no_baseline'))],
      [t('col.dueDate'), r.interval_months == null ? '–' : r.due_date ? fmtDate(r.due_date, lang) : un(reason('no_date_baseline') ?? reason('no_baseline'))],
      [t('col.dueKm'), r.interval_km == null ? '–' : r.due_km != null ? fmtKm(r.due_km, lang) : un(reason('no_km_baseline') ?? reason('no_baseline'))],
      [t('col.left'), remaining(r, t, lang)],
      [t('ov.current'), r.current_km != null ? `${fmtKm(r.current_km, lang)} (${fmtDate(r.current_date, lang)})` : un(t('reason.no_readings'))],
      [t('ov.rate'), r.km_per_day != null ? t('perDay', { v: fmtNum(r.km_per_day, 1, lang) }) : un(t('why.readings'))],
      [t('col.projected'), r.interval_km == null ? '–' : r.projected_date ? fmtDate(r.projected_date, lang) : r.km_left != null && r.km_left <= 0 ? '–' : un(reason('no_rate') ?? reason('no_distance') ?? reason('no_readings'))],
      [t('col.next'), r.next_date ? `${fmtDate(r.next_date, lang)}${r.due_by ? ` (${t(`dueBy.${r.due_by}` as Key)})` : ''}` : '–'],
      [t('m.basis'), r.interval_km == null ? '–' : r.rate ? t('m.basisVal', { v: fmtNum(r.rate.km_per_day, 1, lang), km: fmtKm(r.rate.km, lang), days: fmtNum(r.rate.days, 0, lang), from: fmtDate(r.rate.from, lang), to: fmtDate(r.rate.to, lang) }) : un(t('why.readings'))],
      [t('m.lead'), [t('daysN', { n: fmtNum(r.lead_days, 0, lang) }), r.lead_km != null ? fmtKm(r.lead_km, lang) : null].filter(Boolean).join(' · ')],
      ...(r.postponed ? [
        [t('m.postponed'), `${[r.postponed.until_date ? fmtDate(r.postponed.until_date, lang) : null, r.postponed.until_km != null ? fmtKm(r.postponed.until_km, lang) : null].filter(Boolean).join(' · ')} · ${r.postponed.reason}`] as [string, ReactNode],
        [t('m.original'), [r.postponed.original_due_date ? fmtDate(r.postponed.original_due_date, lang) : null, r.postponed.original_due_km != null ? fmtKm(r.postponed.original_due_km, lang) : null].filter(Boolean).join(' · ') || '–'] as [string, ReactNode],
      ] : []),
    ]} />
  );
}

function remaining(r: Reminder, t: Tr, lang: Lang): string {
  const parts = [(r.interval_months != null || r.source === 'document') && r.days_left != null ? t('daysN', { n: fmtNum(r.days_left, 0, lang) }) : null, r.km_left != null ? fmtKm(r.km_left, lang) : null].filter(Boolean);
  return parts.length ? parts.join(' · ') : '–';
}

function ExportDialog({ res, t, lang, onClose, fail, saveCopy }: { res: ExportResult; t: Tr; lang: Lang; onClose: () => void; fail: (e: unknown) => void; saveCopy: () => Promise<void> }) {
  return (
    <Modal id="export" title={t('ex.done')} onClose={onClose}
      footer={<>
        {isDesktop() && <button className="ou-btn" onClick={() => void saveCopy()}>{t('browse')}</button>}
        {isDesktop() && <button className="ou-btn" onClick={() => void api.openExport(res.path).catch(fail)}><Icon name="open" />{t('open')}</button>}
        <button className="ou-btn ou-primary" onClick={onClose}>{t('close')}</button>
      </>}>
      <Props rows={[[t('doc.file'), <span key="p" className="ou-mono og-export-path">{res.path}</span>], [t('col.size'), fmtBytes(res.bytes, lang)], [t('col.sha'), <span key="s" className="ou-mono">{shortHash(res.sha256)}</span>]]} />
    </Modal>
  );
}

function SettingsDialog({ t, lang, setLang, theme, setTheme, info, settings, errText, onLead, onClose }: {
  t: Tr; lang: Lang; setLang: (l: Lang) => void; theme: string; setTheme: (x: string) => void; info: Info | null; settings: Settings | null; errText: (e: unknown) => string; onLead: () => void; onClose: () => void;
}) {
  const [days, setDays] = useState(String(settings?.lead.days ?? 30));
  const [km, setKm] = useState(String(settings?.lead.km ?? 1000));
  const [err, setErr] = useState<string | null>(null);
  const saveLead = async () => {
    const d = parseIntStrict(days), k = parseIntStrict(km);
    if (d == null || d < 0 || d > 3650 || k == null || k < 0) { setErr(t('e.lead_range')); return; }
    setErr(null);
    try { await api.setLead({ days: d, km: k }); onLead(); } catch (e) { setErr(errText(e)); }
  };
  const lv = settings?.last_verified_backup;
  return (
    <Modal id="settings" title={t('settings').replace('…', '')} onClose={onClose} footer={<button className="ou-btn ou-primary" autoFocus onClick={onClose}>{t('ok')}</button>}>
      <div className="ou-settings og-settings">
        <div className="ou-setting"><div>{t('language')}</div><select className="ou-select" aria-label={t('language')} value={lang} onChange={(e) => setLang(e.target.value as Lang)}><option value="en">English</option><option value="de">Deutsch</option></select></div>
        <div className="ou-setting"><div>{t('theme')}</div><select className="ou-select" aria-label={t('theme')} value={theme} onChange={(e) => setTheme(e.target.value)}><option value="system">{t('theme.system')}</option><option value="light">{t('theme.light')}</option><option value="dark">{t('theme.dark')}</option></select></div>
        <div className="ou-setting"><div>{t('set.lead')}<p>{t('set.leadNote')}</p>
          <div className="og-lead">
            <label>{t('set.leadDays')} <input className="ou-input og-num" name="lead-days" inputMode="numeric" value={days} onChange={(e) => setDays(e.target.value)} /></label>
            <label>{t('set.leadKm')} <input className="ou-input og-num" name="lead-km" inputMode="numeric" value={km} onChange={(e) => setKm(e.target.value)} /></label>
            <button className="ou-btn" data-act="save-lead" onClick={() => void saveLead()}>{t('save')}</button>
          </div>
          {err && <p className="ou-error-text" role="alert">{err}</p>}
        </div></div>
        <div className="ou-setting"><div>{t('set.lastVerified')}
          {lv ? <><p className="ou-mono" data-testid="last-verified">{lv.path}</p><p>{t('set.lastVerifiedVal', { date: fmtDate(new Date(lv.verified_at * 1000).toISOString().slice(0, 10), lang), size: fmtBytes(lv.size, lang), sha: shortHash(lv.sha256) })}</p></>
            : <p data-testid="last-verified">{t('set.lastVerifiedNone')}</p>}
        </div></div>
        {info && <div className="ou-setting"><div>{t('dataFolder')}<p className="ou-mono">{info.data}</p><p>{t('version', { v: info.version })} · {t('schema', { v: info.schema_version })}</p></div></div>}
      </div>
    </Modal>
  );
}

function HistoryList({ h, t, lang }: { h: ItemHistory | null; t: Tr; lang: Lang }) {
  return (
    <div className="og-history" data-testid="history">
      <div className="ou-props og-props"><div className="ou-group">{t('m.history')}</div></div>
      {!h ? <div className="og-busy"><span className="ou-spinner" /></div> : !h.entries.length ? <p className="og-side-note">{t('h.none')}</p> : (
        <ul className="og-hist">{h.entries.map((e, i) => {
          if (e.type === 'done') {
            const since = [e.days_since != null ? t('daysN', { n: fmtNum(e.days_since, 0, lang) }) : null, e.km_since != null ? fmtKm(e.km_since, lang) : null].filter(Boolean).join(' · ');
            return <li key={i} className="og-h-done" data-type="done"><b>{fmtDate(e.date, lang)} · {t('h.done')}{e.km != null ? ` · ${fmtKm(e.km, lang)}` : ''}</b>
              <span>{[e.title, e.workshop, e.amount != null ? fmtMoney(e.amount, e.currency, lang) : null].filter(Boolean).join(' · ')}</span>
              {since && <span>{t('h.since', { what: since })}</span>}{e.from_reminder && <span>{t('h.fromReminder')}</span>}</li>;
          }
          if (e.type === 'postponed') {
            const to = [e.until_date ? fmtDate(e.until_date, lang) : null, e.until_km != null ? fmtKm(e.until_km, lang) : null].filter(Boolean).join(' · ');
            return <li key={i} className="og-h-postponed" data-type="postponed"><b>{fmtDate(e.date, lang)} · {t('h.postponed')}</b><span>{t('h.until', { what: to })}</span><span>{t('h.reason', { r: e.reason })}</span>{e.ended && <span>{t('h.ended', { date: fmtDate(e.ended, lang) })}</span>}</li>;
          }
          return <li key={i} data-type="base"><b>{e.date ? fmtDate(e.date, lang) : '–'} · {t('h.base')}</b>{e.km != null && <span>{fmtKm(e.km, lang)}</span>}</li>;
        })}</ul>
      )}
    </div>
  );
}

function DocVerifyDialog({ r, t, lang, onClose }: { r: VerifyReport; t: Tr; lang: Lang; onClose: () => void }) {
  const bad = r.documents.filter((d) => !d.ok);
  return (
    <Modal id="verify-docs" className="og-form-dialog og-wide-dialog" title={t('dv.title')} onClose={onClose} footer={<button className="ou-btn ou-primary" autoFocus onClick={onClose}>{t('close')}</button>}>
      <div className={`ou-inline-msg ${bad.length ? 'ou-error' : 'ou-ok'} og-insp`} role="status" data-testid="doc-verify" data-problems={bad.length}>
        <Icon name={bad.length ? 'alert' : 'check'} />
        <div><b>{bad.length ? t('dv.problems', { n: bad.length }) : t('dv.allOk')}</b>
          <p>{t('dv.summary', { n: r.checked, ok: r.ok, missing: r.missing, changed: r.changed, files: r.files, size: fmtBytes(r.bytes, lang) })}</p></div>
      </div>
      {bad.length > 0 && (
        <table className="ou-table og-table og-steps">
          <colgroup><col /><col style={{ width: 110 }} /><col style={{ width: 200 }} /></colgroup>
          <thead><tr><th scope="col">{t('f.name')}</th><th scope="col">{t('col.status')}</th><th scope="col">{t('col.sha')}</th></tr></thead>
          <tbody>{bad.map((d) => (
            <tr key={d.id} data-doc={d.id}><td>{d.name}</td><td><span className="ou-badge ou-error">{t(`doc.${d.problem}` as Key)}</span></td>
              <td className="og-step-detail"><span className="ou-mono" title={d.expected_sha256}>{t('dv.expected', { sha: shortHash(d.expected_sha256) })}</span>{d.actual_sha256 && <><br /><span className="ou-mono" title={d.actual_sha256}>{t('dv.actual', { sha: shortHash(d.actual_sha256) })}</span></>}</td></tr>
          ))}</tbody>
        </table>
      )}
      <p className="ou-hint">{t('dv.note')}</p>
    </Modal>
  );
}

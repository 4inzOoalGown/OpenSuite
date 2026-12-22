import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import {
  api, parseError, type ClearPrep, type CodingInfo, type FaultScan, type CodingProgress, type ConnectArgs, type Dtc, type Info, type LiveRead, type LogInfo, type PidDef, type Port, type Profile,
  type ReportInfo, type Sample, type SourceKind, type Status, type Trace,
} from './api';
import { LineChart } from './chart';
import { CodingDetails, CodingMain } from './coding';
import { FaultsDetails, FaultsMain, faultRows } from './faults';
import { ClearDialog, ExportDialog, Field, ReportDialog, SettingsDialog, localeOf, type Notify } from './dialogs';
import { has, initialLang, translate, translateError, type Key, type Lang, type Tr } from './i18n';
import {
  appendSamples, channelDecimals, channelUnit, dtcKey, filterDtcs, fmtDate, fmtDuration, fmtNumber, fmtTime, hex2, parsePids, pidName, series,
  VIEWS, type DtcFilter, type View,
} from './model';
import { Confirm, Icon, Toasts, useSplitter, type ConfirmSpec, type Toast } from './ui';

interface ConnForm { kind: SourceKind; port: string; baud: number; address: string; protocol: number; scenario: string; engine: boolean }
const CONN_DEFAULT: ConnForm = { kind: 'simulator', port: '', baud: 38400, address: '192.168.0.10:35000', protocol: 0, scenario: 'can11', engine: true };
const BAUDS = [9600, 38400, 57600, 115200, 230400, 500000];
const WINDOWS = [30, 60, 120, 300];
type MenuItem = { label: string; kbd?: string; run: () => void; disabled?: boolean };
type Menu = { x: number; y: number; items: MenuItem[] } | null;
type Dlg =
  | { k: 'settings' } | { k: 'clear'; prep: ClearPrep } | { k: 'report' }
  | { k: 'exportReport'; id: number } | { k: 'exportLog'; id: number } | { k: 'exportCoding'; id: number } | { k: 'exportFaults' }
  | null;
type ReportBody = {
  created: number; notes: string; source: { kind: string; target: string; simulated: boolean };
  vehicle: { vin: string | null; mil: boolean; distance_since_clear_km: number | null };
  dtcs: { dtcs: Dtc[] }; snapshot: { pid: number; key: string; value: number; unit: string }[];
};

function loadConn(): ConnForm {
  try { return { ...CONN_DEFAULT, ...JSON.parse(localStorage.getItem('openobd.conn') ?? '{}') }; } catch { return CONN_DEFAULT; }
}

function applyTheme(theme: string) {
  if (theme === 'system') document.documentElement.removeAttribute('data-theme');
  else document.documentElement.setAttribute('data-theme', theme);
}

const isEditable = (el: Element | null) => !!el && (el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement || el instanceof HTMLSelectElement || (el as HTMLElement).isContentEditable);

function Brand() {
  return (
    <div className="ob-brand">
      <svg viewBox="0 0 18 18" aria-hidden="true">
        <rect x="1.5" y="1.5" width="15" height="15" rx="3" fill="var(--ou-accent)" />
        <path d="M4.2 6h9.6l-1.2 5.6H5.4z" fill="none" stroke="var(--ou-accent-text)" strokeWidth="1.2" strokeLinejoin="round" />
        <path d="M6.6 8.2h.1M9 8.2h.1M11.4 8.2h.1M7.8 9.9h.1M10.2 9.9h.1" stroke="var(--ou-accent-text)" strokeWidth="1.3" strokeLinecap="round" />
      </svg>
      OpenOBD
    </div>
  );
}

function Na({ text }: { text: string }) {
  return <span className="ob-na">{text}</span>;
}

function Props({ children }: { children: ReactNode }) {
  return <div className="ou-props ob-props">{children}</div>;
}

function Row({ k, children, mono }: { k: string; children: ReactNode; mono?: boolean }) {
  return <><span className="ou-key" title={k}>{k}</span><span className={`ou-val${mono ? ' ou-mono' : ''}`}>{children}</span></>;
}

export function App() {
  const [lang, setLang] = useState<Lang>(initialLang);
  const [theme, setTheme] = useState(() => localStorage.getItem('openobd.theme') ?? 'system');
  const t = useCallback<Tr>((k, v) => translate(lang, k, v), [lang]);
  const tk = useCallback((k: string, fallback: string, v?: Record<string, string | number>) => (has(k) ? translate(lang, k, v) : fallback), [lang]);
  const locale = localeOf(lang);
  const tErr = useCallback((e: unknown) => translateError(lang, parseError(e), locale), [lang, locale]);
  const num = useCallback((n: number, d = 0) => fmtNumber(n, locale, d), [locale]);

  const [info, setInfo] = useState<Info | null>(null);
  const [status, setStatus] = useState<Status | null>(null);
  const [defs, setDefs] = useState<PidDef[]>([]);
  const [view, setView] = useState<View>('connection');
  const [q, setQ] = useState('');
  const [busy, setBusy] = useState<string | null>(null);
  const [form, setForm] = useState<ConnForm>(loadConn);
  const [connErr, setConnErr] = useState('');
  const [ports, setPorts] = useState<Port[] | null>(null);
  const [trace, setTrace] = useState<Trace[]>([]);
  const [live, setLive] = useState<LiveRead | null>(null);
  const [samples, setSamples] = useState<Sample[]>([]);
  const [selPids, setSelPids] = useState<string[]>(() => parsePids(localStorage.getItem('openobd.pids')));
  const [supportedOnly, setSupportedOnly] = useState(true);
  const [selCh, setSelCh] = useState<string | null>(null);
  const [win, setWin] = useState(60);
  const [kind, setKind] = useState<DtcFilter>('all');
  const [selDtc, setSelDtc] = useState<string | null>(null);
  const [logs, setLogs] = useState<LogInfo[] | null>(null);
  const [selLog, setSelLog] = useState<number | null>(null);
  const [logPreview, setLogPreview] = useState<{ id: number; samples: Sample[]; total: number } | null>(null);
  const [reports, setReports] = useState<ReportInfo[] | null>(null);
  const [selReport, setSelReport] = useState<number | null>(null);
  const [reportBody, setReportBody] = useState<{ id: number; body: ReportBody } | null>(null);
  const [profiles, setProfiles] = useState<Profile[] | null>(null);
  const [selProfile, setSelProfile] = useState<string | null>(null);
  const [draft, setDraft] = useState<Profile | null>(null);
  const [codings, setCodings] = useState<CodingInfo[] | null>(null);
  const [selCoding, setSelCoding] = useState<number | null>(null);
  const [coding, setCoding] = useState<CodingProgress | null>(null);
  const [faults, setFaults] = useState<FaultScan | null>(null);
  const [selFault, setSelFault] = useState<string | null>(null);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [confirm, setConfirm] = useState<ConfirmSpec | null>(null);
  const [menu, setMenu] = useState<Menu>(null);
  const [dlg, setDlg] = useState<Dlg>(null);
  const [sideW, sideHandle] = useSplitter(200, 160, 340, 'before', 'openobd.sideWidth');
  const [detW, detHandle] = useSplitter(Math.round(Math.min(460, Math.max(330, window.innerWidth * 0.26))), 280, 820, 'after', 'openobd.detailsWidth');
  const searchRef = useRef<HTMLInputElement>(null);
  const mainRef = useRef<HTMLDivElement>(null);
  const seqRef = useRef(0);

  const toast = useCallback<Notify>((k, title, text) => {
    const id = Date.now() + Math.random();
    setToasts((l) => [...l.slice(-2), { id, kind: k, title, text }]);
    setTimeout(() => setToasts((l) => l.filter((y) => y.id !== id)), k === 'error' ? 9000 : 5000);
  }, []);
  const fail = useCallback((e: unknown) => toast('error', t('failed'), tErr(e)), [t, tErr, toast]);

  const connected = !!status?.connected;
  const settings = status?.settings ?? null;
  const vehicle = status?.vehicle ?? null;
  const scan = status?.dtcs ?? null;
  const running = !!live?.running;
  const activeLog = live?.log ?? null;
  const defOf = useCallback((pid: number) => defs.find((d) => d.pid === pid), [defs]);
  const chName = useCallback((ch: string) => {
    if (ch === 'fuel_lph') return t('ch.fuel_lph');
    if (ch === 'fuel_l100') return t('ch.fuel_l100');
    return pidName(defs.find((d) => hex2(d.pid) === ch), lang) || `PID ${ch}`;
  }, [defs, lang, t]);

  const refreshStatus = useCallback(async () => { try { setStatus(await api.status()); } catch (e) { fail(e); } }, [fail]);
  const refreshPids = useCallback(async () => { try { setDefs(await api.pids()); } catch (e) { fail(e); } }, [fail]);
  const refreshTrace = useCallback(async () => { try { setTrace(await api.trace()); } catch { setTrace([]); } }, []);
  const refreshLive = useCallback(async () => {
    try {
      const r = await api.liveRead(seqRef.current);
      if (r.samples.length) seqRef.current = r.samples[r.samples.length - 1].seq;
      setSamples((p) => appendSamples(p, r.samples));
      setLive(r);
      return r;
    } catch (e) { fail(e); return null; }
  }, [fail]);
  const loadPorts = useCallback(async () => { try { setPorts(await api.ports()); } catch (e) { setPorts([]); fail(e); } }, [fail]);
  const loadLogs = useCallback(async () => { try { setLogs(await api.logs()); } catch (e) { fail(e); } }, [fail]);
  const loadReports = useCallback(async () => { try { setReports(await api.reports()); } catch (e) { fail(e); } }, [fail]);
  const loadProfiles = useCallback(async () => { try { setProfiles(await api.profiles()); } catch (e) { fail(e); } }, [fail]);

  const loadFaults = useCallback(async () => { try { const f = await api.faults(); setFaults(f); return f; } catch (e) { fail(e); return null; } }, [fail]);
  const loadCodings = useCallback(async () => { try { setCodings(await api.codings()); } catch (e) { fail(e); } }, [fail]);

  useEffect(() => {
    api.codingStatus().then((p) => { if (p.running) setCoding(p); }, () => {});
    api.info().then(setInfo, fail);
    void (async () => {
      try {
        const s = await api.status();
        setStatus(s);
        await refreshPids();
        if (s.connected) { setView('vehicle'); await refreshTrace(); }
        if (s.live.running) { seqRef.current = 0; await refreshLive(); }
      } catch (e) { fail(e); }
    })();
  }, []);
  useEffect(() => { applyTheme(theme); localStorage.setItem('openobd.theme', theme); }, [theme]);
  useEffect(() => { document.documentElement.lang = lang === 'de' ? 'de-CH' : 'en-GB'; localStorage.setItem('openobd.lang', lang); }, [lang]);
  useEffect(() => { localStorage.setItem('openobd.conn', JSON.stringify(form)); }, [form]);
  useEffect(() => { localStorage.setItem('openobd.pids', selPids.join(',')); }, [selPids]);
  useEffect(() => { if (form.kind === 'serial' && ports === null) void loadPorts(); }, [form.kind]);
  useEffect(() => {
    if (view === 'logs') void loadLogs();
    if (view === 'reports') void loadReports();
    if (view === 'profiles') void loadProfiles();
    if (view === 'coding') void loadCodings();
    if (view === 'faults') void loadFaults();
    if (view === 'connection' && connected) void refreshTrace();
  }, [view]);

  useEffect(() => {
    if (!running) return;
    let stopped = false;
    const h = setInterval(async () => {
      const r = await refreshLive();
      if (stopped || !r) return;
      if (!r.running && r.stopped) {
        toast('error', t('liveStoppedErr', { e: tErr(r.stopped) }));
        void refreshStatus();
      }
    }, 500);
    return () => { stopped = true; clearInterval(h); };
  }, [running]);

  const reading = !!coding?.running;
  const codingEnd = (p: CodingProgress) => {
    setCoding(p);
    if (p.kind === 'faults') {
      void refreshStatus();
      setSelFault(null);
      void loadFaults().then((f) => {
        if (!f || p.error) return;
        toast(p.complete ? 'ok' : 'info', t(p.complete ? 'faultsDone' : 'faultsStopped'), t('faultsDoneText', { n: f.units.reduce((n, u) => n + u.faults.length, 0), u: f.units.length }));
      });
      return;
    }
    void loadCodings(); void refreshStatus();
    if (p.result !== null) {
      setSelCoding(p.result);
      toast(p.complete ? 'ok' : 'info', t(p.complete ? 'codingSaved' : 'codingSavedPart'), t('codingN', { n: p.result }));
    }
  };
  useEffect(() => {
    if (!reading) return;
    let stopped = false;
    const h = setInterval(async () => {
      try {
        const p = await api.codingStatus();
        if (stopped) return;
        if (p.running) setCoding(p);
        else { stopped = true; codingEnd(p); }
      } catch { /* next poll */ }
    }, 400);
    return () => { stopped = true; clearInterval(h); };
  }, [reading]);
  const startCoding = async (profile: string, deep: boolean) => {
    try { setLive(null); setCoding(await api.codingStart(profile, deep)); } catch (e) { fail(e); }
  };
  const startFaults = async () => {
    try { setLive(null); setFaults(null); setSelFault(null); setCoding(await api.faultsStart()); } catch (e) { fail(e); void loadFaults(); }
  };
  const stopCoding = async () => { try { codingEnd(await api.codingStop()); } catch (e) { fail(e); } };

  useEffect(() => {
    if (view !== 'connection' || !connected) return;
    const h = setInterval(() => void refreshTrace(), running ? 1000 : 3000);
    return () => clearInterval(h);
  }, [view, connected, running]);

  useEffect(() => {
    if (selLog == null) { setLogPreview(null); return; }
    api.logSamples(selLog, 600).then((r) => setLogPreview({ id: selLog, samples: r.samples, total: r.total }), fail);
  }, [selLog, logs]);
  useEffect(() => {
    if (selReport == null) { setReportBody(null); return; }
    api.reportGet(selReport).then((b) => setReportBody({ id: selReport, body: b as unknown as ReportBody }), fail);
  }, [selReport]);
  useEffect(() => {
    setDraft(profiles?.find((p) => p.vin === selProfile) ?? null);
  }, [selProfile, profiles]);

  const sourceText = (s: Status | null) => {
    const src = s?.source;
    if (!src) return t('sbOff');
    if (src.kind === 'simulator') return t('src.simulator', { s: tk(`scenario.${src.scenario}`, src.scenario ?? '') });
    if (src.kind === 'serial') return t('src.serial', { p: src.target, b: src.baud != null ? num(src.baud) : '' });
    return t(src.simulated ? 'src.tcpSim' : 'src.tcp', { a: src.target });
  };

  const connect = async () => {
    setBusy('connect'); setConnErr('');
    try {
      const a: ConnectArgs = { kind: form.kind, protocol: form.protocol };
      if (form.kind === 'simulator') { a.scenario = form.scenario; a.engine_running = form.engine; }
      if (form.kind === 'serial') { a.port = form.port.trim(); a.baud = form.baud; }
      if (form.kind === 'tcp') a.address = form.address.trim();
      const s = await api.connect(a);
      setStatus(s); setLive(null); setSamples([]); seqRef.current = 0; setSelDtc(null);
      toast('ok', t('connected'), sourceText(s));
      await Promise.all([refreshPids(), refreshTrace()]);
    } catch (e) {
      setConnErr(tErr(e));
      await refreshStatus();
    } finally { setBusy(null); }
  };

  const disconnect = async () => {
    setBusy('connect');
    try {
      setStatus(await api.disconnect());
      setLive(null); setTrace([]);
      await refreshPids();
      toast('info', t('disconnected'));
    } catch (e) { fail(e); } finally { setBusy(null); }
  };

  const readCodes = async () => {
    setBusy('dtcs');
    try {
      const d = await api.dtcs();
      setStatus((s) => (s ? { ...s, dtcs: d } : s));
      toast('ok', t('codesRead'), t('codesReadText', { n: d.dtcs.length }));
    } catch (e) { fail(e); } finally { setBusy(null); }
  };

  const rereadVehicle = async () => {
    setBusy('vehicle');
    try { await api.vehicle(); await refreshStatus(); } catch (e) { fail(e); } finally { setBusy(null); }
  };

  const startLive = async (list = selPids) => {
    if (!list.length) { toast('warn', t('noLiveSel')); return; }
    setBusy('live');
    try {
      const r = await api.liveStart(list, settings?.poll_interval_ms ?? 500);
      seqRef.current = r.seq;
      setSamples([]);
      setLive(r);
    } catch (e) { fail(e); } finally { setBusy(null); }
  };
  const stopLive = async () => {
    try { const r = await api.liveStop(); setLive(r); if (activeLog) void loadLogs(); } catch (e) { fail(e); }
  };

  const toggleRecord = async () => {
    try {
      if (activeLog) {
        const l = await api.logStop();
        toast('ok', t('logStopped'), t('logStoppedText', { n: num(l?.rows ?? 0) }));
        void loadLogs();
      } else {
        await api.logStart('');
        toast('ok', t('logStarted'), t('logRate', { i: num(settings?.log_interval_ms ?? 1000) }));
      }
      await refreshLive();
    } catch (e) { fail(e); }
  };

  const togglePid = (pid: string) => {
    const next = selPids.includes(pid) ? selPids.filter((x) => x !== pid) : [...selPids, pid];
    if (next.length > 16) { toast('warn', t('tooMany')); return; }
    setSelPids(next);
    if (running && next.length) void startLive(next);
    if (running && !next.length) void stopLive();
  };

  const startClear = async () => {
    setBusy('clear');
    try {
      const prep = await api.clearPrepare();
      await refreshLive();
      setDlg({ k: 'clear', prep });
    } catch (e) { fail(e); await refreshLive(); } finally { setBusy(null); }
  };

  const removeLog = (l: LogInfo) => setConfirm({
    title: t('deleteLogTitle', { n: l.name }), body: t('deleteLogBody'), action: t('delete'), danger: true,
    run: () => void api.logDelete(l.id).then(() => { setSelLog(null); return loadLogs(); }, fail),
  });
  const removeReport = (r: ReportInfo) => setConfirm({
    title: t('deleteReportTitle', { n: `#${r.id}` }), body: t('deleteReportBody'), action: t('delete'), danger: true,
    run: () => void api.reportDelete(r.id).then(() => { setSelReport(null); return loadReports(); }, fail),
  });
  const removeCoding = (c: CodingInfo) => setConfirm({
    title: t('codingDeleteTitle', { n: `#${c.id}` }), body: t('codingDeleteBody'), action: t('delete'), danger: true,
    run: () => void api.codingDelete(c.id).then(() => { setSelCoding(null); return loadCodings(); }, fail),
  });
  const removeProfile = (p: Profile) => setConfirm({
    title: t('deleteProfileTitle', { n: p.name || p.vin }), body: t('deleteProfileBody'), action: t('delete'), danger: true,
    run: () => void api.profileDelete(p.vin).then(() => { setSelProfile(null); return loadProfiles(); }, fail),
  });
  const saveProfile = async () => {
    if (!draft) return;
    try {
      const p = await api.profileSave(draft);
      await loadProfiles();
      await refreshStatus();
      toast('ok', t('saved', { n: p.name || p.vin }));
    } catch (e) { fail(e); }
  };
  const copy = async (text: string) => {
    try { await navigator.clipboard.writeText(text); toast('ok', t('copied'), text); } catch (e) { fail(e); }
  };

  const dtcs = useMemo(() => filterDtcs(scan?.dtcs ?? [], kind, q), [scan, kind, q]);
  const dtc = (scan?.dtcs ?? []).find((d) => dtcKey(d) === selDtc) ?? null;
  const pidRows = useMemo(() => {
    const s = q.trim().toLowerCase();
    return defs
      .filter((d) => d.pid !== 0x01 && d.pid !== 0x03 && d.pid !== 0x1C && d.pid !== 0x51)
      .filter((d) => !supportedOnly || !connected || d.supported)
      .filter((d) => !s || [hex2(d.pid), d.en, d.de, d.key].some((x) => x.toLowerCase().includes(s)));
  }, [defs, supportedOnly, connected, q]);
  const shownLogs = useMemo(() => (logs ?? []).filter((l) => !q || [l.name, l.vin ?? '', l.source].some((x) => x.toLowerCase().includes(q.toLowerCase()))), [logs, q]);
  const shownReports = useMemo(() => (reports ?? []).filter((r) => !q || [r.vin ?? '', r.source, `#${r.id}`].some((x) => x.toLowerCase().includes(q.toLowerCase()))), [reports, q]);
  const shownProfiles = useMemo(() => (profiles ?? []).filter((p) => !q || [p.vin, p.name, p.notes].some((x) => x.toLowerCase().includes(q.toLowerCase()))), [profiles, q]);
  const shownTrace = useMemo(() => {
    const s = q.trim().toLowerCase();
    return trace.filter((x) => !s || x.text.toLowerCase().includes(s)).slice(-300).reverse();
  }, [trace, q]);

  const listKey = <T,>(items: T[], key: (x: T) => string | number, sel: string | number | null, set: (k: never) => void) => (e: React.KeyboardEvent) => {
    if (!['ArrowDown', 'ArrowUp', 'Home', 'End'].includes(e.key) || !items.length) return;
    e.preventDefault();
    const i = items.findIndex((x) => key(x) === sel);
    const n = e.key === 'Home' ? 0 : e.key === 'End' ? items.length - 1 : Math.max(0, Math.min(items.length - 1, i + (e.key === 'ArrowDown' ? 1 : -1)));
    const k = key(items[n]);
    (set as (k: string | number) => void)(k);
    mainRef.current?.querySelector(`tr[data-key="${CSS.escape(String(k))}"]`)?.scrollIntoView({ block: 'nearest' });
  };

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && menu) { setMenu(null); return; }
      if (document.querySelector('dialog[open]')) return;
      const mod = e.ctrlKey || e.metaKey;
      if ((mod && e.key.toLowerCase() === 'f') || (e.key === '/' && !isEditable(document.activeElement))) {
        e.preventDefault(); searchRef.current?.focus(); searchRef.current?.select(); return;
      }
      if (mod && /^[1-9]$/.test(e.key)) {
        e.preventDefault();
        setView(VIEWS[Number(e.key) - 1]);
        return;
      }
      if (mod && e.key === ',') { e.preventDefault(); setDlg({ k: 'settings' }); return; }
      if (e.key === 'F5') {
        e.preventDefault();
        if (view === 'dtcs' && connected) void readCodes();
        else if (view === 'vehicle' && connected) void rereadVehicle();
        else if (view === 'logs') void loadLogs();
        else if (view === 'reports') void loadReports();
        else if (view === 'profiles') void loadProfiles();
        else if (view === 'coding') void loadCodings();
        else if (view === 'faults' && connected && !reading && !busy) void startFaults();
        else if (view === 'connection') void refreshTrace();
        return;
      }
      if (mod && e.key.toLowerCase() === 'l' && connected) { e.preventDefault(); void (running ? stopLive() : startLive()); return; }
      if (isEditable(document.activeElement)) return;
      if (e.key === 'Delete') {
        const l = view === 'logs' ? logs?.find((x) => x.id === selLog) : undefined;
        const r = view === 'reports' ? reports?.find((x) => x.id === selReport) : undefined;
        const p = view === 'profiles' ? profiles?.find((x) => x.vin === selProfile) : undefined;
        if (l && l.id !== activeLog?.id) { e.preventDefault(); removeLog(l); }
        if (r) { e.preventDefault(); removeReport(r); }
        if (p) { e.preventDefault(); removeProfile(p); }
        const c = view === 'coding' ? codings?.find((x) => x.id === selCoding) : undefined;
        if (c) { e.preventDefault(); removeCoding(c); }
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  });

  useEffect(() => {
    if (!menu) return;
    const close = () => setMenu(null);
    window.addEventListener('click', close);
    window.addEventListener('blur', close);
    return () => { window.removeEventListener('click', close); window.removeEventListener('blur', close); };
  }, [menu]);
  const openMenu = (e: React.MouseEvent, items: MenuItem[]) => { e.preventDefault(); setMenu({ x: e.clientX, y: e.clientY, items }); };

  const go = (v: View) => { setView(v); setMenu(null); };

  const notConnected = (
    <div className="ou-empty">
      <Icon name="link" />
      <b>{t('notConnected')}</b>
      <span>{t('notConnectedHint')}</span>
      <button className="ou-btn ou-primary" onClick={() => go('connection')}>{t('goConnect')}</button>
    </div>
  );

  const head = (title: string, sub: string, tools?: ReactNode) => (
    <div className="ob-head">
      <div className="ob-head-text"><b>{title}</b><span data-testid="view-sub">{sub}</span></div>
      {tools}
    </div>
  );

  const yesNo = (b: boolean) => t(b ? 'yes' : 'no');
  const km = (v: number | null | undefined) => (v == null ? <Na text={t('notSupported')} /> : `${num(v)} km`);
  const fuelTypeText = (k: string | null, n: number | null) => {
    if (!k) return n == null ? null : t('ftCode', { n });
    const m = /^(bifuel|hybrid)_(.+)$/.exec(k);
    if (m) return t(m[1] === 'bifuel' ? 'ft.bifuel' : 'ft.hybrid', { f: tk(`ft.${m[2]}`, m[2]) });
    return tk(`ft.${k}`, k);
  };
  const stdText = (s: string | null) => {
    if (!s || lang !== 'de') return s;
    return s.replace('not OBD compliant', 'nicht OBD-konform').replace('(Europe)', '(Europa)').replace(' and ', ' und ').replace(' and ', ' und ');
  };

  const connectionView = (
    <>
      {head(t('view.connection'), connected ? sourceText(status) : t('conn.sub.off'))}
      <div className="ou-panel-body ob-scroll">
        <div className="ob-conn">
          <section className="ob-section" aria-label={t('view.connection')}>
            <div className="ob-form">
              <Field label={t('field.kind')} wide>
                <select className="ou-select" aria-label={t('field.kind')} value={form.kind} disabled={connected} onChange={(e) => { const v = e.target.value as SourceKind; setForm((f) => ({ ...f, kind: v })); }}>
                  <option value="simulator">{t('kind.simulator')}</option>
                  <option value="serial">{t('kind.serial')}</option>
                  <option value="tcp">{t('kind.tcp')}</option>
                </select>
              </Field>
              {form.kind === 'simulator' && (
                <>
                  <Field label={t('field.scenario')} wide>
                    <select className="ou-select" aria-label={t('field.scenario')} value={form.scenario} disabled={connected} onChange={(e) => { const v = e.target.value; setForm((f) => ({ ...f, scenario: v })); }}>
                      {(info?.scenarios ?? ['can11', 'can29', 'iso9141', 'no_vehicle']).map((s) => <option key={s} value={s}>{tk(`scenario.${s}`, s)}</option>)}
                    </select>
                  </Field>
                  <div className="ou-setting ob-wide">
                    <div>{t('field.engine')}<p>{t('engineHint')}</p></div>
                    <input type="checkbox" className="ou-switch" aria-label={t('field.engine')} checked={form.engine} disabled={connected} onChange={(e) => { const v = e.target.checked; setForm((f) => ({ ...f, engine: v })); }} />
                  </div>
                </>
              )}
              {form.kind === 'serial' && (
                <>
                  <Field label={t('field.port')} hint={ports && !ports.length ? t('noPorts') : t('portsFound', { n: ports?.length ?? 0 })}>
                    <div className="ob-path">
                      <input className="ou-input ou-mono" list="ob-ports" aria-label={t('field.port')} placeholder={t('portPlaceholder')} value={form.port} disabled={connected} spellCheck={false}
                        onChange={(e) => { const v = e.target.value; setForm((f) => ({ ...f, port: v })); }} />
                      <button type="button" className="ou-icon-btn" aria-label={t('refreshPorts')} title={t('refreshPorts')} disabled={connected} onClick={() => void loadPorts()}><Icon name="refresh" /></button>
                    </div>
                    <datalist id="ob-ports">{(ports ?? []).map((p) => <option key={p.name} value={p.name}>{p.detail ?? p.kind}</option>)}</datalist>
                  </Field>
                  <Field label={t('field.baud')} hint={t('baudHint')}>
                    <select className="ou-select" aria-label={t('field.baud')} value={form.baud} disabled={connected} onChange={(e) => { const v = Number(e.target.value); setForm((f) => ({ ...f, baud: v })); }}>
                      {BAUDS.map((b) => <option key={b} value={b}>{num(b)}</option>)}
                    </select>
                  </Field>
                  <p className="ob-note ob-wide">{t('btNote')}</p>
                </>
              )}
              {form.kind === 'tcp' && (
                <Field label={t('field.address')} hint={t('addressHint')} wide>
                  <input className="ou-input ou-mono" aria-label={t('field.address')} value={form.address} disabled={connected} spellCheck={false} onChange={(e) => { const v = e.target.value; setForm((f) => ({ ...f, address: v })); }} />
                </Field>
              )}
              <Field label={t('field.protocol')} wide>
                <select className="ou-select" aria-label={t('field.protocol')} value={form.protocol} disabled={connected} onChange={(e) => { const v = Number(e.target.value); setForm((f) => ({ ...f, protocol: v })); }}>
                  <option value={0}>{t('protocol.auto')}</option>
                  {(info?.protocols ?? []).map((p) => <option key={p.id} value={p.id}>{p.id} · {p.name}</option>)}
                </select>
              </Field>
            </div>
            <div className="ob-actions">
              {connected
                ? <button className="ou-btn" onClick={() => void disconnect()} disabled={busy === 'connect'}><Icon name="x" />{t('disconnect')}</button>
                : <button className="ou-btn ou-primary" data-testid="connect" onClick={() => void connect()} disabled={busy === 'connect'}>{busy === 'connect' ? <span className="ou-spinner" /> : <Icon name="link" />}{busy === 'connect' ? t('connecting') : t('connect')}</button>}
            </div>
            {connErr && <div className="ou-inline-msg ou-error" role="alert" data-testid="conn-error">{connErr}</div>}
            <p className={`ou-inline-msg ${form.kind === 'simulator' ? 'ou-info' : 'ou-warn'}`}>{form.kind === 'simulator' ? t('simNote') : t('realNote')}</p>
          </section>
          <section className="ob-section">
            <h3>{t('adapter')}</h3>
            {status?.adapter ? (
              <Props>
                <Row k={t('adapter.id')}>{status.adapter.id}</Row>
                <Row k={t('adapter.device')}>{status.adapter.device ?? <Na text={t('notReported')} />}</Row>
                <Row k={t('adapter.stn')}>{status.adapter.stn ?? <Na text={t('notReported')} />}</Row>
                <Row k={t('adapter.voltage')}>{status.adapter.voltage != null ? `${num(status.adapter.voltage, 1)} V` : <Na text={t('notReported')} />}</Row>
                <Row k={t('adapter.protocol')}><span data-testid="protocol">{status.adapter.protocol_name}</span>{status.adapter.auto && <span className="ob-muted">{t('autoDetected')}</span>}</Row>
                <Row k={t('adapter.ecus')} mono>{status.adapter.ecus.join(', ') || '–'}</Row>
                <Row k={t('adapter.requests')}>{num(status.requests ?? 0)} · {t('adapter.timeouts')} {num(status.timeouts ?? 0)}</Row>
                <Row k={t('connectedSince')}>{status.connected_at ? fmtDate(status.connected_at, locale) : '–'}</Row>
              </Props>
            ) : <p className="ob-note">{t('conn.sub.off')}</p>}
            <p className="ob-note">{t('atUsed', { list: (info?.at_commands ?? []).join(', ') })}</p>
          </section>
        </div>
        <section className="ob-section ob-trace">
          <h3>{t('commLog')}</h3>
          {shownTrace.length ? (
            <table className="ou-table ou-dense ob-trace-table" data-testid="trace">
              <colgroup><col className="ob-c-time" /><col className="ob-c-dir" /><col /></colgroup>
              <thead><tr><th>{t('col.time')}</th><th>{t('col.dir')}</th><th>{t('col.text')}</th></tr></thead>
              <tbody>{shownTrace.map((x, i) => (
                <tr key={`${x.t}-${i}`} className={x.dir === 'tx' ? 'ob-tx' : 'ob-rx'}>
                  <td className="ou-mono">{fmtTime(x.t, locale, true)}</td>
                  <td>{t(x.dir)}</td>
                  <td className="ou-mono ob-wrap">{x.text}</td>
                </tr>
              ))}</tbody>
            </table>
          ) : <p className="ob-note">{t('noTrace')}</p>}
        </section>
      </div>
    </>
  );

  const vi = vehicle?.vin_info ?? null;
  const vehicleView = !connected || !vehicle ? <>{head(t('view.vehicle'), t('conn.sub.off'))}{notConnected}</> : (
    <>
      {head(t('view.vehicle'), status?.profile?.name || vehicle.vin || t('vinNoneShort'),
        <button className="ou-btn" onClick={() => void rereadVehicle()} disabled={!!busy} title="F5">{busy === 'vehicle' ? <span className="ou-spinner" /> : <Icon name="refresh" />}{t('refresh')}</button>)}
      <div className="ou-panel-body ob-scroll">
        <div className="ob-cols">
          <section className="ob-section">
            <h3>{t('identification')}</h3>
            <Props>
              <Row k={t('vin')} mono><span data-testid="vin">{vehicle.vin ?? ''}</span>{!vehicle.vin && <Na text={t('vinNone')} />}</Row>
              {vi && !vi.valid && <Row k={t('checkDigit')}><span className="ob-warn">{t('vinProblem', { p: tk(`vinp.${vi.problem}`, vi.problem ?? '') })}</span></Row>}
              {vi?.valid && (
                <>
                  <Row k={t('wmi')}><span className="ou-mono">{vi.wmi}</span>{vi.small_manufacturer && <span className="ob-muted">{t('smallMfr')}</span>}</Row>
                  <Row k={t('manufacturer')}>{vi.manufacturer ?? <Na text={t('manufacturerNa')} />}</Row>
                  <Row k={t('region')}>{vi.region ? tk(`region.${vi.region}`, vi.region) : <Na text={t('notAvailable')} />}</Row>
                  <Row k={t('modelYear')}>
                    {vi.model_years.length === 0 ? <Na text={t('notAvailable')} />
                      : vi.model_years.length === 1 ? (vi.north_american ? t('modelYearNa', { a: vi.model_years[0] }) : String(vi.model_years[0]))
                        : t('modelYearAmbiguous', { a: vi.model_years[0], b: vi.model_years[1] })}
                  </Row>
                  <Row k={t('checkDigit')}><span className={vi.check_digit === 'invalid' ? 'ob-warn' : ''} data-testid="check-digit">{t(`check.${vi.check_digit}` as Key, { c: vi.check_expected ?? '' })}</span></Row>
                </>
              )}
              <Row k={t('profile')}>
                <button className="ob-link" disabled={!vehicle.vin} onClick={() => { setSelProfile(vehicle.vin); go('profiles'); }}>{status?.profile?.name || t('unnamed')}</button>
              </Row>
            </Props>
            <h3>{t('obdData')}</h3>
            <Props>
              <Row k={t('standard')}>{stdText(vehicle.obd_standard_name) ?? <Na text={t('notSupported')} />}</Row>
              <Row k={t('fuelType')}>{fuelTypeText(vehicle.fuel_type_key, vehicle.fuel_type) ?? <Na text={t('notSupported')} />}</Row>
              <Row k={t('fuelSystem')}>{vehicle.fuel_system ? tk(`fs.${vehicle.fuel_system}`, vehicle.fuel_system) : <Na text={t('notSupported')} />}</Row>
              <Row k={t('mil')}><span className={vehicle.mil ? 'ob-mil-on' : ''} data-testid="mil">{t(vehicle.mil ? 'milOn' : 'milOff')}</span></Row>
              <Row k={t('distMil')}>{km(vehicle.distance_mil_km)}</Row>
              <Row k={t('distClr')}>{km(vehicle.distance_since_clear_km)}</Row>
              <Row k={t('warmups')}>{vehicle.warmups_since_clear != null ? num(vehicle.warmups_since_clear) : <Na text={t('notSupported')} />}</Row>
              <Row k={t('timeClr')}>{vehicle.time_since_clear_min != null ? fmtDuration(vehicle.time_since_clear_min * 60000) : <Na text={t('notSupported')} />}</Row>
              <Row k={t('odometer')}>{km(vehicle.odometer_km)}</Row>
            </Props>
          </section>
          <section className="ob-section">
            <h3>{t('readiness')}</h3>
            {vehicle.readiness.length ? vehicle.readiness.map((r) => (
              <table key={r.ecu} className="ou-table ou-dense ob-ready" data-testid="readiness">
                <caption>{t('readinessFor', { e: r.ecu, n: r.dtc_count })}{r.compression ? ` · ${t('compression')}` : ` · ${t('spark')}`}</caption>
                <thead><tr><th>{t('col.monitor')}</th><th>{t('col.available')}</th><th>{t('col.status')}</th></tr></thead>
                <tbody>{r.monitors.map((m) => (
                  <tr key={m.key}>
                    <td>{tk(`monitor.${m.key}`, m.key)}</td>
                    <td>{yesNo(m.available)}</td>
                    <td>{m.available ? <span className={m.complete ? 'ob-ok' : 'ob-warn'}>{t(m.complete ? 'complete' : 'incomplete')}</span> : <span className="ob-muted">–</span>}</td>
                  </tr>
                ))}</tbody>
              </table>
            )) : <p className="ob-note">{t('readinessNone')}</p>}
          </section>
        </div>
        <section className="ob-section">
          <h3>{t('ecus')}</h3>
          <table className="ou-table ou-dense ob-ecus" data-testid="ecus">
            <thead><tr><th>{t('col.ecu')}</th><th>{t('col.name')}</th><th>{t('col.calid')}</th><th>{t('col.cvn')}</th><th className="ou-num">{t('col.pids')}</th></tr></thead>
            <tbody>{vehicle.ecus.map((e) => (
              <tr key={e.id}>
                <td className="ou-mono">{e.id}</td>
                <td>{e.name ?? <Na text={t('notReported')} />}</td>
                <td className="ou-mono">{e.calibration_ids.join(', ') || <Na text={t('notReported')} />}</td>
                <td className="ou-mono">{e.cvns.join(', ') || <Na text={t('notReported')} />}</td>
                <td className="ou-num">{num(e.pids)}</td>
              </tr>
            ))}</tbody>
          </table>
        </section>
      </div>
    </>
  );

  const clearAllowed = !!settings?.allow_clear_dtc;
  const dtcsView = !connected ? <>{head(t('view.dtcs'), t('conn.sub.off'))}{notConnected}</> : (
    <>
      {head(t('view.dtcs'), scan ? t('dtcsSub', { n: scan.dtcs.length, d: fmtTime(scan.at, locale, true) }) : t('notRead'),
        <>
          <select className="ou-select" aria-label={t('col.kind')} value={kind} onChange={(e) => setKind(e.target.value as DtcFilter)}>
            {(['all', 'stored', 'pending', 'permanent'] as const).map((k) => <option key={k} value={k}>{t(`kind.${k}`)}</option>)}
          </select>
          <button className="ou-btn" onClick={() => void readCodes()} disabled={!!busy} title="F5">{busy === 'dtcs' ? <span className="ou-spinner" /> : <Icon name="refresh" />}{t('readCodes')}</button>
          <button className="ou-btn ou-danger" data-testid="clear-codes" onClick={() => void startClear()} disabled={!clearAllowed || !!busy} title={clearAllowed ? undefined : t('clearOff')}>
            {busy === 'clear' ? <span className="ou-spinner" /> : <Icon name="trash" />}{t('clearCodes')}
          </button>
        </>)}
      {!clearAllowed && (
        <div className="ob-banner"><Icon name="shield" /><span>{t('clearOff')}</span><button className="ob-link" onClick={() => setDlg({ k: 'settings' })}>{t('openSettings')}</button></div>
      )}
      <div className="ou-panel-body ob-tablewrap" ref={mainRef} tabIndex={0} onKeyDown={listKey(dtcs, dtcKey, selDtc, setSelDtc as (k: never) => void)} aria-label={t('view.dtcs')}>
        {!scan ? <div className="ou-empty"><b>{t('notRead')}</b></div> : !dtcs.length ? (
          <div className="ou-empty"><Icon name="check" /><b>{q ? t('noMatch') : t('noDtcs')}</b>{!q && <span>{t('noDtcsHint')}</span>}</div>
        ) : (
          <table className="ou-table ob-dtcs" data-testid="dtc-table">
            <colgroup><col className="ob-c-code" /><col className="ob-c-kind" /><col className="ob-c-ecu" /><col className="ob-c-sys" /><col /></colgroup>
            <thead><tr><th>{t('col.code')}</th><th>{t('col.kind')}</th><th>{t('col.ecu')}</th><th>{t('col.system')}</th><th>{t('col.description')}</th></tr></thead>
            <tbody>{dtcs.map((d) => (
              <tr key={dtcKey(d)} data-key={dtcKey(d)} data-code={d.code} aria-selected={dtcKey(d) === selDtc} onClick={() => setSelDtc(dtcKey(d))}
                onContextMenu={(e) => { setSelDtc(dtcKey(d)); openMenu(e, [{ label: t('copyCode'), run: () => void copy(d.code) }]); }}>
                <td className="ou-mono ob-code">{d.code}{scan.freeze.some((f) => f.dtc === d.code && f.ecu === d.ecu) && <span className="ou-badge ob-ff" title={t('freeze')}>FF</span>}</td>
                <td><span className={`ou-badge ob-k-${d.kind}`}>{t(`kind.${d.kind}`)}</span></td>
                <td className="ou-mono">{d.ecu}</td>
                <td>{tk(`system.${d.system}`, d.system)}</td>
                <td>{d.description ?? <Na text={t('noDesc')} />}</td>
              </tr>
            ))}</tbody>
          </table>
        )}
      </div>
      {scan && scan.unsupported.length > 0 && <p className="ob-foot">{t('unsupportedModes', { m: scan.unsupported.join(', ') })}</p>}
    </>
  );

  const fuel = live?.fuel ?? null;
  const fuelValue = (ch: string) => {
    if (!fuel) return null;
    return ch === 'fuel_lph' ? fuel.l_per_h : fuel.l_per_100km;
  };
  const fuelReason = (ch: string) => {
    if (!fuel) return t('noValue');
    if (!fuel.available) return tk(`reason.${fuel.reason}`, fuel.reason ?? '');
    if (ch === 'fuel_l100' && fuel.l_per_100km == null) return fuel.reason ? tk(`reason.${fuel.reason}`, fuel.reason) : t('belowSpeed');
    return '';
  };
  const liveView = !connected ? <>{head(t('view.live'), t('conn.sub.off'))}{notConnected}</> : (
    <>
      {head(t('view.live'), running ? t('liveRunning', { n: live?.pids.length ?? 0, i: num(live?.interval_ms ?? 0), c: num(live?.cycle_ms ?? 0) }) : t('liveStopped'),
        <>
          <span className="ob-count" data-testid="sel-count">{t('selectedN', { n: selPids.length })}</span>
          <label className="ou-check"><input type="checkbox" checked={supportedOnly} onChange={(e) => setSupportedOnly(e.target.checked)} />{t('supportedOnly')}</label>
        </>)}
      <div className="ou-panel-body ob-tablewrap" ref={mainRef} tabIndex={0} aria-label={t('view.live')}
        onKeyDown={listKey([{ k: 'fuel_lph' }, { k: 'fuel_l100' }, ...pidRows.map((d) => ({ k: hex2(d.pid) }))], (x) => x.k, selCh, setSelCh as (k: never) => void)}>
        <table className="ou-table ob-live" data-testid="live-table">
          <colgroup><col className="ob-c-show" /><col className="ob-c-pid" /><col /><col className="ob-c-val" /><col className="ob-c-unit" /><col className="ob-c-mm" /><col className="ob-c-mm" /><col className="ob-c-lecu" /></colgroup>
          <thead><tr><th aria-label={t('col.show')} /><th>{t('col.pid')}</th><th>{t('col.name')}</th><th className="ou-num">{t('col.value')}</th><th>{t('col.unit')}</th><th className="ou-num">{t('col.min')}</th><th className="ou-num">{t('col.max')}</th><th>{t('col.ecu')}</th></tr></thead>
          <tbody>
            {(['fuel_lph', 'fuel_l100'] as const).map((ch) => {
              const v = fuelValue(ch);
              return (
                <tr key={ch} data-key={ch} data-ch={ch} className="ob-calc" aria-selected={selCh === ch} onClick={() => setSelCh(ch)}>
                  <td />
                  <td className="ob-muted" title={t('calc')}>=</td>
                  <td>{chName(ch)} <span className="ou-badge ob-est">{fuel?.method === 'ecu_fuel_rate' ? t('reportedEcu') : t('estimate')}</span></td>
                  <td className="ou-num ou-mono ob-value">{v != null ? num(v, 1) : <Na text={running ? fuelReason(ch) : '–'} />}</td>
                  <td>{channelUnit(ch, defs)}</td>
                  <td /><td /><td />
                </tr>
              );
            })}
            {pidRows.map((d) => {
              const ch = hex2(d.pid);
              const l = live?.latest[ch];
              const err = live?.errors[ch];
              const on = selPids.includes(ch);
              const polled = running && live?.pids.includes(d.pid);
              const sup = d.supported !== false;
              return (
                <tr key={ch} data-key={ch} data-ch={ch} aria-selected={selCh === ch} className={sup ? undefined : 'ob-unsup'} onClick={() => setSelCh(ch)}
                  onContextMenu={(e) => { setSelCh(ch); openMenu(e, [
                    { label: t(on ? 'hideValue' : 'showValue'), run: () => togglePid(ch), disabled: !sup || !!activeLog },
                    { label: t('copyValue'), run: () => l && void copy(`${num(l.value, d.decimals)} ${d.unit}`), disabled: !l },
                  ]); }}>
                  <td><input type="checkbox" aria-label={t('showN', { n: pidName(d, lang) })} checked={on} disabled={!sup || !!activeLog} title={activeLog ? t('err.log_active') : undefined}
                    onClick={(e) => e.stopPropagation()} onChange={() => togglePid(ch)} /></td>
                  <td className="ou-mono">{ch}</td>
                  <td className="ob-trunc" title={pidName(d, lang)}>{pidName(d, lang)}{!sup && <span className="ob-muted"> · {t('notSupportedShort')}</span>}</td>
                  <td className="ou-num ou-mono ob-value">{l && polled ? num(l.value, d.decimals) : err && polled ? <Na text={tErr(err)} /> : polled ? <span className="ou-spinner ob-mini" /> : '–'}</td>
                  <td>{d.unit}</td>
                  <td className="ou-num ou-mono">{l && polled ? num(l.min, d.decimals) : ''}</td>
                  <td className="ou-num ou-mono">{l && polled ? num(l.max, d.decimals) : ''}</td>
                  <td className="ou-mono">{l && polled ? l.ecu : ''}</td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
      {activeLog && <p className="ob-foot ob-rec"><span className="ob-rec-dot" />{t('sbLog', { n: num(activeLog.rows) })} · {t('logRate', { i: num(activeLog.interval_ms) })}</p>}
    </>
  );

  const lastT = samples.length ? samples[samples.length - 1].t : Date.now();
  const graphChannels = useMemo(() => {
    const list = (live?.pids ?? []).map(hex2);
    if (samples.some((s) => s.v.fuel_lph != null)) list.push('fuel_lph');
    if (samples.some((s) => s.v.fuel_l100 != null)) list.push('fuel_l100');
    return list.filter((ch) => !q || chName(ch).toLowerCase().includes(q.toLowerCase()) || ch.toLowerCase().includes(q.toLowerCase()));
  }, [live?.pids, samples, q, chName]);
  const graphsView = !connected ? <>{head(t('view.graphs'), t('conn.sub.off'))}{notConnected}</> : (
    <>
      {head(t('view.graphs'), t('graphsSub', { s: win }),
        <select className="ou-select" aria-label={t('window')} value={win} onChange={(e) => setWin(Number(e.target.value))}>
          {WINDOWS.map((w) => <option key={w} value={w}>{t('seconds', { n: w })}</option>)}
        </select>)}
      <div className="ou-panel-body ob-scroll">
        {!live?.pids.length ? (
          <div className="ou-empty"><Icon name="up" /><b>{t('noGraph')}</b><button className="ou-btn ou-primary" onClick={() => void startLive()}><Icon name="play" />{t('startLive')}</button></div>
        ) : (
          <div className="ob-charts" data-testid="charts">
            {graphChannels.map((ch) => (
              <LineChart key={ch} points={series(samples, ch, lastT - win * 1000)} from={lastT - win * 1000} to={lastT} title={`${chName(ch)}${ch.startsWith('fuel') ? ` (${t('estimate')})` : ''}`}
                unit={channelUnit(ch, defs)} decimals={channelDecimals(ch, defs)} locale={locale} empty={t('noPoints')} />
            ))}
          </div>
        )}
      </div>
    </>
  );

  const logsView = (
    <>
      {head(t('view.logs'), t('logsSub', { n: shownLogs.length }),
        <button className="ou-btn" onClick={() => void loadLogs()} title="F5"><Icon name="refresh" />{t('refresh')}</button>)}
      <div className="ou-panel-body ob-tablewrap" ref={mainRef} tabIndex={0} onKeyDown={listKey(shownLogs, (l) => l.id, selLog, setSelLog as (k: never) => void)} aria-label={t('view.logs')}>
        {logs && !shownLogs.length ? (
          <div className="ou-empty"><Icon name="file" /><b>{q ? t('noMatch') : t('noLogs')}</b>{!q && <span>{t('noLogsHint')}</span>}</div>
        ) : (
          <table className="ou-table ob-logs" data-testid="log-table">
            <colgroup><col /><col className="ob-c-date" /><col className="ob-c-dur" /><col className="ob-c-n" /><col className="ob-c-src" /></colgroup>
            <thead><tr><th>{t('col.name')}</th><th>{t('col.started')}</th><th className="ou-num">{t('col.duration')}</th><th className="ou-num">{t('col.rows')}</th><th>{t('col.source')}</th></tr></thead>
            <tbody>{shownLogs.map((l) => (
              <tr key={l.id} data-key={l.id} aria-selected={l.id === selLog} onClick={() => setSelLog(l.id)}
                onContextMenu={(e) => { setSelLog(l.id); openMenu(e, [
                  { label: t('exportCsv'), run: () => setDlg({ k: 'exportLog', id: l.id }) },
                  { label: `${t('delete')}…`, kbd: 'Del', run: () => removeLog(l), disabled: l.id === activeLog?.id },
                ]); }}>
                <td className="ob-trunc" title={l.name}>{l.name}{l.id === activeLog?.id && <span className="ou-badge ou-error ob-inline">{t('recordingNow')}</span>}{l.truncated && <span className="ou-badge ou-warn ob-inline">{t('truncated')}</span>}</td>
                <td>{fmtDate(l.started, locale)}</td>
                <td className="ou-num">{l.ended ? fmtDuration(l.ended - l.started) : '–'}</td>
                <td className="ou-num">{num(l.id === activeLog?.id ? activeLog.rows : l.rows)}</td>
                <td>{l.simulated ? <span className="ou-badge ou-info">{t('simulator')}</span> : <span className="ob-trunc">{l.source}</span>}</td>
              </tr>
            ))}</tbody>
          </table>
        )}
      </div>
    </>
  );

  const reportsView = (
    <>
      {head(t('view.reports'), t('reportsSub', { n: shownReports.length }),
        <button className="ou-btn ou-primary" disabled={!connected} title={connected ? undefined : t('notConnectedHint')} onClick={() => setDlg({ k: 'report' })}><Icon name="file" />{t('createReport')}</button>)}
      <div className="ou-panel-body ob-tablewrap" ref={mainRef} tabIndex={0} onKeyDown={listKey(shownReports, (r) => r.id, selReport, setSelReport as (k: never) => void)} aria-label={t('view.reports')}>
        {reports && !shownReports.length ? (
          <div className="ou-empty"><Icon name="file" /><b>{q ? t('noMatch') : t('noReports')}</b>{!q && <span>{t('noReportsHint')}</span>}</div>
        ) : (
          <table className="ou-table ob-reports" data-testid="report-table">
            <colgroup><col className="ob-c-id" /><col className="ob-c-date" /><col /><col className="ob-c-n" /><col className="ob-c-mil" /><col className="ob-c-src" /></colgroup>
            <thead><tr><th className="ou-num">#</th><th>{t('col.created')}</th><th>{t('vin')}</th><th className="ou-num">{t('col.codes')}</th><th>{t('col.mil')}</th><th>{t('col.source')}</th></tr></thead>
            <tbody>{shownReports.map((r) => (
              <tr key={r.id} data-key={r.id} aria-selected={r.id === selReport} onClick={() => setSelReport(r.id)}
                onContextMenu={(e) => { setSelReport(r.id); openMenu(e, [
                  { label: t('export'), run: () => setDlg({ k: 'exportReport', id: r.id }) },
                  { label: `${t('delete')}…`, kbd: 'Del', run: () => removeReport(r) },
                ]); }}>
                <td className="ou-num">{r.id}</td>
                <td>{fmtDate(r.created, locale)}</td>
                <td className="ou-mono">{r.vin ?? <Na text={t('vinNoneShort')} />}</td>
                <td className="ou-num">{num(r.dtcs)}</td>
                <td>{r.mil ? <span className="ob-mil-on">{t('milOn')}</span> : t('milOff')}</td>
                <td>{r.simulated ? <span className="ou-badge ou-info">{t('simulator')}</span> : <span className="ob-trunc">{r.source}</span>}</td>
              </tr>
            ))}</tbody>
          </table>
        )}
      </div>
    </>
  );

  const profilesView = (
    <>
      {head(t('view.profiles'), t('profilesSub', { n: shownProfiles.length }))}
      <div className="ou-panel-body ob-tablewrap" ref={mainRef} tabIndex={0} onKeyDown={listKey(shownProfiles, (p) => p.vin, selProfile, setSelProfile as (k: never) => void)} aria-label={t('view.profiles')}>
        {profiles && !shownProfiles.length ? (
          <div className="ou-empty"><Icon name="box" /><b>{q ? t('noMatch') : t('noProfiles')}</b>{!q && <span>{t('noProfilesHint')}</span>}</div>
        ) : (
          <table className="ou-table ob-profiles" data-testid="profile-table">
            <colgroup><col /><col className="ob-c-vin" /><col className="ob-c-fuel" /><col className="ob-c-date" /></colgroup>
            <thead><tr><th>{t('field.name')}</th><th>{t('vin')}</th><th>{t('field.fuel')}</th><th>{t('lastSeen')}</th></tr></thead>
            <tbody>{shownProfiles.map((p) => (
              <tr key={p.vin} data-key={p.vin} aria-selected={p.vin === selProfile} onClick={() => setSelProfile(p.vin)}
                onContextMenu={(e) => { setSelProfile(p.vin); openMenu(e, [
                  { label: t('copyVin'), run: () => void copy(p.vin) },
                  { label: `${t('delete')}…`, kbd: 'Del', run: () => removeProfile(p) },
                ]); }}>
                <td className="ob-trunc">{p.name || <span className="ob-muted">{t('unnamed')}</span>}{vehicle?.vin === p.vin && <span className="ou-badge ou-ok ob-inline">{t('current')}</span>}</td>
                <td className="ou-mono">{p.vin}</td>
                <td>{t(`fuel.${p.fuel}`)}</td>
                <td>{p.last_seen ? fmtDate(p.last_seen, locale) : t('never')}</td>
              </tr>
            ))}</tbody>
          </table>
        )}
      </div>
    </>
  );

  const shownCodings = (codings ?? []).filter((c) => !q || [c.vin ?? '', `#${c.id}`].some((x) => x.toLowerCase().includes(q.toLowerCase())));
  const codingView = (
    <CodingMain t={t} tErr={tErr} locale={locale} head={head} connected={connected} progress={coding?.kind === 'faults' ? null : coding} list={shownCodings} sel={selCoding} setSel={setSelCoding}
      onStart={(p, d) => void startCoding(p, d)} onStop={() => void stopCoding()} goConnect={() => go('connection')}
      onKeyDown={listKey(shownCodings, (c) => c.id, selCoding, setSelCoding as (k: never) => void)} />
  );

  const shownFaults = faultRows(faults, q, (u) => tk(`unit.${u.name}`, ''));
  const faultsView = (
    <FaultsMain t={t} tk={tk} tErr={tErr} locale={locale} head={head} connected={connected} busy={!!busy || reading} progress={coding} scan={faults} rows={shownFaults} q={q}
      sel={selFault} setSel={setSelFault} onStart={() => void startFaults()} onStop={() => void stopCoding()} onExport={() => setDlg({ k: 'exportFaults' })} goConnect={() => go('connection')}
      onKeyDown={listKey(shownFaults, (r) => r.key, selFault, setSelFault as (k: never) => void)} />
  );

  const main: Record<View, ReactNode> = {
    connection: connectionView, vehicle: vehicleView, dtcs: dtcsView, live: liveView, graphs: graphsView, logs: logsView, reports: reportsView, profiles: profilesView, coding: codingView, faults: faultsView,
  };

  let details: ReactNode = null;
  if (view === 'dtcs') {
    if (!dtc) details = <p className="ob-note ob-pad">{t('selectDtc')}</p>;
    else {
      const ff = scan?.freeze.find((f) => f.dtc === dtc.code && f.ecu === dtc.ecu);
      details = (
        <div className="ob-details-body" data-testid="dtc-details">
          <div className="ob-dhead"><b className="ou-mono">{dtc.code}</b><span className={`ou-badge ob-k-${dtc.kind}`}>{t(`kind.${dtc.kind}`)}</span></div>
          <p className="ob-note">{t(`kindHelp.${dtc.kind}`)}</p>
          <Props>
            <Row k={t('col.ecu')} mono>{dtc.ecu}</Row>
            <Row k={t('col.system')}>{tk(`system.${dtc.system}`, dtc.system)}</Row>
            <Row k={t('col.scope')}>{tk(`scope.${dtc.scope}`, dtc.scope)}</Row>
            <Row k={t('group')}>{dtc.group ? tk(`group.${dtc.group}`, dtc.group) : <Na text={t('notAvailable')} />}</Row>
            <Row k={t('rawBytes')} mono>{dtc.raw}</Row>
          </Props>
          <h4>{t('col.description')}</h4>
          {dtc.description ? <p>{dtc.description}</p> : <p className="ob-note"><b>{t('noDesc')}.</b> {t('noDescHint')}</p>}
          <h4>{t('freezeFor', { c: dtc.code })}</h4>
          {ff ? (
            <table className="ou-table ou-dense ob-freeze" data-testid="freeze">
              <thead><tr><th>{t('col.pid')}</th><th>{t('col.name')}</th><th className="ou-num">{t('col.value')}</th></tr></thead>
              <tbody>{ff.values.map((v) => {
                const d = defOf(v.pid);
                return (
                  <tr key={v.pid}>
                    <td className="ou-mono">{hex2(v.pid)}</td>
                    <td className="ob-trunc" title={pidName(d, lang) || v.key}>{pidName(d, lang) || v.key}</td>
                    <td className="ou-num ou-mono" title={`${t('col.raw')}: ${v.raw}`}>{num(v.value, d?.decimals ?? 1)} {v.unit}</td>
                  </tr>
                );
              })}</tbody>
            </table>
          ) : <p className="ob-note">{t('noFreeze')}</p>}
        </div>
      );
    }
  } else if (view === 'live' || view === 'graphs') {
    const ch = selCh;
    if (ch === 'fuel_lph' || ch === 'fuel_l100' || view === 'graphs') {
      details = (
        <div className="ob-details-body" data-testid="fuel-details">
          <div className="ob-dhead"><b>{t('fuelEstimate')}</b></div>
          <Props>
            <Row k={t('ch.fuel_lph')}>{fuel?.l_per_h != null ? `${num(fuel.l_per_h, 1)} L/h` : <Na text={fuelReason('fuel_lph') || t('noValue')} />}</Row>
            <Row k={t('ch.fuel_l100')}>{fuel?.l_per_100km != null ? `${num(fuel.l_per_100km, 1)} L/100 km` : <Na text={fuelReason('fuel_l100') || t('noValue')} />}</Row>
            <Row k={t('method')}>{fuel?.method ? tk(`method.${fuel.method}`, fuel.method) : <Na text={t('notAvailable')} />}</Row>
            {fuel?.air_g_s != null && <Row k={t('airFlow')}>{num(fuel.air_g_s, 2)} g/s</Row>}
            {fuel?.afr != null && <Row k="AFR">{num(fuel.afr, 2)}</Row>}
            <Row k={t('field.fuel')}>{live ? t(`fuel.${live.params.fuel}`) : '–'}</Row>
            <Row k={t('field.displacement')}>{live?.params.displacement_l != null ? `${num(live.params.displacement_l, 2)} L` : <Na text={t('notSet')} />}</Row>
          </Props>
          <h4>{t('formula')}</h4>
          <p className="ob-formula">{t('fuelFormula')}</p>
          <p className="ob-formula">{t('sdFormula')}</p>
          <p className="ob-note">{t('fuelAssumptions')}</p>
        </div>
      );
    } else if (ch) {
      const d = defs.find((x) => hex2(x.pid) === ch);
      const l = live?.latest[ch];
      const err = live?.errors[ch];
      details = d ? (
        <div className="ob-details-body" data-testid="pid-details">
          <div className="ob-dhead"><b>{pidName(d, lang)}</b><span className="ou-mono">PID {ch}</span></div>
          <Props>
            <Row k={t('col.value')}>{l ? `${num(l.value, d.decimals)} ${d.unit}` : err ? <Na text={tErr(err)} /> : <Na text={t('noValue')} />}</Row>
            <Row k={t('range')}>{num(d.min, Number.isInteger(d.min) ? 0 : 2)} … {num(d.max, Number.isInteger(d.max) ? 0 : 2)} {d.unit}</Row>
            <Row k={t('lastRaw')} mono>{l?.raw ?? '–'}</Row>
            <Row k={t('ecu')} mono>{l?.ecu ?? '–'}</Row>
            <Row k={t('supportedQ')}>{d.supported == null ? '–' : yesNo(d.supported)}</Row>
          </Props>
          <h4>{t('formula')}</h4>
          <p className="ob-formula ou-mono">{d.formula}</p>
          <p className="ob-note">{t('formulaNote')}</p>
        </div>
      ) : null;
    } else details = <p className="ob-note ob-pad">{t('selectPid')}</p>;
  } else if (view === 'logs') {
    const l = logs?.find((x) => x.id === selLog);
    details = !l ? <p className="ob-note ob-pad">{t('selectLog')}</p> : (
      <div className="ob-details-body" data-testid="log-details">
        <div className="ob-dhead"><b title={l.name}>{l.name}</b>{l.simulated && <span className="ou-badge ou-info">{t('simulator')}</span>}</div>
        <div className="ob-actions">
          <button className="ou-btn" onClick={() => setDlg({ k: 'exportLog', id: l.id })}><Icon name="download" />{t('exportCsv')}</button>
          <button className="ou-btn ou-danger" disabled={l.id === activeLog?.id} onClick={() => removeLog(l)}><Icon name="trash" />{t('delete')}</button>
        </div>
        <Props>
          <Row k={t('col.started')}>{fmtDate(l.started, locale)}</Row>
          <Row k={t('col.duration')}>{l.ended ? fmtDuration(l.ended - l.started) : t('recordingNow')}</Row>
          <Row k={t('col.rows')}>{num(l.id === activeLog?.id ? activeLog.rows : l.rows)}{l.truncated && <span className="ob-warn">{t('truncated')}</span>}</Row>
          <Row k={t('interval')}>{num(l.interval_ms)} ms</Row>
          <Row k={t('vin')} mono>{l.vin ?? '–'}</Row>
          <Row k={t('col.source')}>{l.source}</Row>
        </Props>
        <h4>{t('preview')}</h4>
        {logPreview?.id === l.id && logPreview.samples.length ? (
          <div className="ob-charts ob-charts-1">
            {l.channels.filter((c) => logPreview.samples.some((s) => s.v[c] != null)).map((c) => {
              const from = logPreview.samples[0].t;
              const to = logPreview.samples[logPreview.samples.length - 1].t;
              return <LineChart key={c} points={series(logPreview.samples, c, 0)} from={from} to={to} title={chName(c)} unit={channelUnit(c, defs)} decimals={channelDecimals(c, defs)} locale={locale} empty={t('noPoints')} />;
            })}
          </div>
        ) : <p className="ob-note">{t('noPoints')}</p>}
      </div>
    );
  } else if (view === 'reports') {
    const r = reports?.find((x) => x.id === selReport);
    const b = reportBody?.id === selReport ? reportBody.body : null;
    details = !r ? <p className="ob-note ob-pad">{t('selectReport')}</p> : (
      <div className="ob-details-body" data-testid="report-details">
        <div className="ob-dhead"><b>{t('reportN', { n: r.id })}</b>{r.simulated && <span className="ou-badge ou-info">{t('simulator')}</span>}</div>
        <div className="ob-actions">
          <button className="ou-btn ou-primary" onClick={() => setDlg({ k: 'exportReport', id: r.id })}><Icon name="download" />{t('export')}</button>
          <button className="ou-btn ou-danger" onClick={() => removeReport(r)}><Icon name="trash" />{t('delete')}</button>
        </div>
        {!r.simulated && <p className="ou-inline-msg ou-warn">{t('realNote')}</p>}
        <Props>
          <Row k={t('col.created')}>{fmtDate(r.created, locale)}</Row>
          <Row k={t('vin')} mono>{r.vin ?? '–'}</Row>
          <Row k={t('mil')}>{t(r.mil ? 'milOn' : 'milOff')}</Row>
          <Row k={t('col.source')}>{r.source}</Row>
          {b && <Row k={t('distClr')}>{km(b.vehicle.distance_since_clear_km)}</Row>}
        </Props>
        {b && (
          <>
            <h4>{t('view.dtcs')}</h4>
            {b.dtcs.dtcs.length ? (
              <table className="ou-table ou-dense"><tbody>{b.dtcs.dtcs.map((d) => (
                <tr key={dtcKey(d)}><td className="ou-mono">{d.code}</td><td>{t(`kind.${d.kind}`)}</td><td className="ou-mono">{d.ecu}</td></tr>
              ))}</tbody></table>
            ) : <p className="ob-note">{t('noDtcs')}</p>}
            <h4>{t('snapshot')}</h4>
            {b.snapshot.length ? (
              <table className="ou-table ou-dense"><tbody>{b.snapshot.map((s) => {
                const d = defOf(s.pid);
                return <tr key={s.pid}><td className="ob-trunc">{pidName(d, lang) || s.key}</td><td className="ou-num ou-mono">{num(s.value, d?.decimals ?? 1)} {s.unit}</td></tr>;
              })}</tbody></table>
            ) : <p className="ob-note">{t('noValue')}</p>}
            {b.notes && <><h4>{t('notes')}</h4><p className="ob-pre">{b.notes}</p></>}
          </>
        )}
      </div>
    );
  } else if (view === 'faults') {
    details = <FaultsDetails t={t} tk={tk} scan={faults} row={shownFaults.find((r) => r.key === selFault) ?? null} copy={(s) => void copy(s)} />;
  } else if (view === 'coding') {
    details = <CodingDetails t={t} fail={fail} locale={locale} id={selCoding} list={codings ?? []} onExport={(id) => setDlg({ k: 'exportCoding', id })} onDelete={removeCoding} />;
  } else if (view === 'profiles') {
    details = !draft ? <p className="ob-note ob-pad">{t('selectProfile')}</p> : (
      <form className="ob-details-body" data-testid="profile-form" noValidate onSubmit={(e) => { e.preventDefault(); void saveProfile(); }}>
        <div className="ob-dhead"><b className="ou-mono">{draft.vin}</b>{vehicle?.vin === draft.vin && <span className="ou-badge ou-ok">{t('current')}</span>}</div>
        <Field label={t('field.name')}>
          <input className="ou-input" aria-label={t('field.name')} value={draft.name} maxLength={80} onChange={(e) => setDraft({ ...draft, name: e.target.value })} />
        </Field>
        <Field label={t('field.fuel')}>
          <select className="ou-select" aria-label={t('field.fuel')} value={draft.fuel} onChange={(e) => setDraft({ ...draft, fuel: e.target.value as Profile['fuel'] })}>
            {(['petrol', 'diesel', 'other'] as const).map((f) => <option key={f} value={f}>{t(`fuel.${f}`)}</option>)}
          </select>
        </Field>
        <Field label={t('field.displacement')}>
          <input className="ou-input" type="number" min={0.05} max={20} step="any" aria-label={t('field.displacement')} value={draft.displacement_l ?? ''}
            onChange={(e) => setDraft({ ...draft, displacement_l: e.target.value === '' ? null : Number(e.target.value) })} />
        </Field>
        <Field label={t('field.ve')} hint={t('veHint')}>
          <input className="ou-input" type="number" min={0.3} max={1.2} step="any" aria-label={t('field.ve')} value={draft.volumetric_efficiency}
            onChange={(e) => setDraft({ ...draft, volumetric_efficiency: Number(e.target.value) })} />
        </Field>
        <Field label={t('field.notes')}>
          <textarea className="ou-textarea" rows={5} aria-label={t('field.notes')} value={draft.notes} maxLength={4000} onChange={(e) => setDraft({ ...draft, notes: e.target.value })} />
        </Field>
        <div className="ob-actions">
          <button type="submit" className="ou-btn ou-primary"><Icon name="check" />{t('save')}</button>
          <button type="button" className="ou-btn ou-danger" onClick={() => removeProfile(draft)}><Icon name="trash" />{t('delete')}</button>
        </div>
        <Props>
          <Row k={t('col.created')}>{fmtDate(draft.created, locale)}</Row>
          <Row k={t('lastSeen')}>{draft.last_seen ? fmtDate(draft.last_seen, locale) : t('never')}</Row>
        </Props>
      </form>
    );
  } else if (view === 'vehicle' || view === 'connection') {
    details = !connected ? (
      <div className="ob-details-body">
        <p className="ob-note">{t('realNote')}</p>
        <p className="ob-note">{t('shortcuts')}</p>
      </div>
    ) : (
      <div className="ob-details-body">
        <div className="ob-dhead"><b>{status?.profile?.name || t('unnamed')}</b>{status?.source?.simulated ? <span className="ou-badge ou-info">{t('simulator')}</span> : <span className="ou-badge ou-warn">{t('notVerified')}</span>}</div>
        <Props>
          <Row k={t('vin')} mono>{vehicle?.vin ?? '–'}</Row>
          <Row k={t('mil')}>{t(vehicle?.mil ? 'milOn' : 'milOff')}</Row>
          <Row k={t('view.dtcs')}>{scan ? num(scan.dtcs.length) : '–'}</Row>
          <Row k={t('field.fuel')}>{status?.profile ? t(`fuel.${status.profile.fuel}`) : '–'}</Row>
          <Row k={t('field.displacement')}>{status?.profile?.displacement_l != null ? `${num(status.profile.displacement_l, 2)} L` : <Na text={t('notSet')} />}</Row>
        </Props>
        {status?.profile?.notes && <><h4>{t('field.notes')}</h4><p className="ob-pre">{status.profile.notes}</p></>}
        <div className="ob-actions">
          <button className="ou-btn" onClick={() => go('dtcs')}>{t('view.dtcs')}</button>
          <button className="ou-btn" disabled={!vehicle?.vin} onClick={() => { setSelProfile(vehicle?.vin ?? null); go('profiles'); }}>{t('editProfile')}</button>
        </div>
        <p className="ob-note">{status?.source?.simulated ? t('simNote') : t('realNote')}</p>
      </div>
    );
  }

  const nav: { group: Key; items: { v: View; icon: string; count?: string }[] }[] = [
    { group: 'nav.diagnosis', items: [
      { v: 'connection', icon: 'link' }, { v: 'vehicle', icon: 'box' }, { v: 'dtcs', icon: 'alert', count: scan ? num(scan.dtcs.length) : undefined },
      { v: 'faults', icon: 'alert', count: reading && coding?.kind === 'faults' ? '…' : faults ? num(faults.units.reduce((n, u) => n + u.faults.length, 0)) : undefined },
      { v: 'live', icon: 'clock', count: running ? num(live?.pids.length ?? 0) : undefined }, { v: 'graphs', icon: 'up' },
      { v: 'coding', icon: 'gear', count: reading && coding?.kind !== 'faults' ? '…' : codings ? num(codings.length) : undefined },
    ] },
    { group: 'nav.data', items: [
      { v: 'logs', icon: 'file', count: logs ? num(logs.length) : undefined }, { v: 'reports', icon: 'copy', count: reports ? num(reports.length) : undefined },
      { v: 'profiles', icon: 'star', count: profiles ? num(profiles.length) : undefined },
    ] },
  ];

  const sim = status?.source?.simulated;
  return (
    <div className="ou-app ob-app">
      <div className="ou-toolbar ob-toolbar" role="toolbar" aria-label="OpenOBD">
        <Brand />
        <span className="ou-sep" />
        {connected
          ? <button className="ou-btn" onClick={() => void disconnect()} disabled={busy === 'connect'} title={t('disconnect')}><Icon name="x" /><span>{t('disconnect')}</span></button>
          : <button className="ou-btn ou-primary" onClick={() => { if (view !== 'connection') go('connection'); else void connect(); }} disabled={busy === 'connect'} title={t('connect')}><Icon name="link" /><span>{t('connect')}</span></button>}
        <button className="ou-btn" disabled={!connected || !!busy || reading} onClick={() => { go('dtcs'); void readCodes(); }} title={t('readCodes')}><Icon name="alert" /><span>{t('readCodes')}</span></button>
        {running
          ? <button className="ou-btn" data-testid="live-toggle" onClick={() => void stopLive()} title={`${t('stopLive')} (Ctrl+L)`}><Icon name="stop" /><span>{t('stopLive')}</span></button>
          : <button className="ou-btn" data-testid="live-toggle" disabled={!connected || !!busy || reading} onClick={() => void startLive()} title={`${t('startLive')} (Ctrl+L)`}><Icon name="play" /><span>{t('startLive')}</span></button>}
        <button className={`ou-btn${activeLog ? ' ob-recording' : ''}`} data-testid="record" disabled={!running && !activeLog} onClick={() => void toggleRecord()} title={running ? undefined : t('err.live_not_running')}>
          <span className={activeLog ? 'ob-rec-dot' : 'ob-rec-ring'} /><span>{activeLog ? t('stopRecord') : t('record')}</span>
        </button>
        <button className="ou-btn" disabled={!connected || !!busy || reading} onClick={() => setDlg({ k: 'report' })} title={t('createReport')}><Icon name="file" /><span>{t('createReport')}</span></button>
        <span className="ou-grow" />
        {connected && <span className={`ou-badge ${sim ? 'ou-info' : 'ou-warn'} ob-srcbadge`} data-testid="source-badge">{sim ? t('simulator') : t('notVerified')}</span>}
        <div className="ou-search ob-search">
          <Icon name="search" />
          <input ref={searchRef} className="ou-input" type="search" aria-label={t('filter')} placeholder={t('filterPlaceholder')} value={q} spellCheck={false}
            onChange={(e) => setQ(e.target.value)} onKeyDown={(e) => { if (e.key === 'Escape') setQ(''); }} />
          <kbd>Ctrl F</kbd>
        </div>
        <button className="ou-icon-btn" aria-label={t('settings')} title={`${t('settings')} (Ctrl+,)`} onClick={() => setDlg({ k: 'settings' })}><Icon name="gear" /></button>
      </div>
      <div className="ou-workspace">
        <aside className="ou-panel ou-side" style={{ flex: `0 0 ${sideW}px` }}>
          <div className="ou-panel-body">
            <nav className="ou-nav" aria-label={t('navigation')}>
              {nav.map((g) => (
                <div key={g.group}>
                  <h4>{t(g.group)}</h4>
                  {g.items.map((n) => (
                    <button key={n.v} data-view={n.v} aria-current={view === n.v ? 'page' : undefined} onClick={() => go(n.v)}>
                      <Icon name={n.icon} /><span className="ou-trunc">{t(`view.${n.v}` as Key)}</span>
                      {n.count != null && <span className="ou-count">{n.count}</span>}
                    </button>
                  ))}
                </div>
              ))}
            </nav>
          </div>
        </aside>
        <div {...sideHandle} aria-label={t('resizeNav')} />
        <main className="ou-panel ob-main" data-view={view}>
          {main[view]}
          <Toasts items={toasts} dismiss={(id) => setToasts((l) => l.filter((x) => x.id !== id))} closeLabel={t('close')} />
        </main>
        <div {...detHandle} aria-label={t('resizeDetails')} />
        <aside className="ou-panel ob-details" style={{ flex: `0 0 ${detW}px` }} aria-label={t('details')}>
          <div className="ou-panel-head">{t('details')}</div>
          <div className="ou-panel-body ob-details-scroll">{details}</div>
        </aside>
      </div>
      <footer className="ou-statusbar" data-testid="statusbar">
        <span className="ob-sb-item"><span className={`ou-dot ${connected ? 'ou-ok' : ''}`} />{connected ? sourceText(status) : t('sbOff')}</span>
        {connected && (sim ? <span className="ob-sb-item ob-sb-sim">{t('simulator')}</span> : <span className="ob-sb-item ob-warn">{t('sbUnverified')}</span>)}
        {status?.adapter && <span className="ob-sb-item">{status.adapter.protocol_name}</span>}
        {status?.adapter?.voltage != null && <span className="ob-sb-item">{t('sbVoltage', { v: num(status.adapter.voltage, 1) })}</span>}
        {scan && <span className="ob-sb-item">{t('sbCodes', { n: num(scan.dtcs.length) })}</span>}
        {vehicle?.mil && <span className="ob-sb-item ob-mil-on">{t('sbMil')}</span>}
        {running && <span className="ob-sb-item">{t('sbLive', { c: num(live?.cycle_ms ?? 0) })}</span>}
        {activeLog && <span className="ob-sb-item ob-rec"><span className="ob-rec-dot" />{t('sbLog', { n: num(activeLog.rows) })}</span>}
        <span className="ou-grow" />
        <span className="ob-sb-path" title={info?.db ?? ''}>{info ? t('sbData', { p: info.data }) : ''}</span>
      </footer>
      {menu && (
        <div className="ou-menu ob-menu" role="menu" style={{ left: Math.min(menu.x, window.innerWidth - 230), top: Math.min(menu.y, window.innerHeight - 120) }} onClick={(e) => e.stopPropagation()}>
          {menu.items.map((m) => <button key={m.label} role="menuitem" disabled={m.disabled} onClick={() => { setMenu(null); m.run(); }}>{m.label}{m.kbd && <kbd>{m.kbd}</kbd>}</button>)}
        </div>
      )}
      {dlg?.k === 'settings' && (
        <SettingsDialog t={t} tErr={tErr} lang={lang} setLang={setLang} theme={theme} setTheme={setTheme} info={info} onClose={() => setDlg(null)}
          onSaved={(s) => { setDlg(null); setStatus((x) => (x ? { ...x, settings: s } : x)); toast('ok', t('settingsSaved')); }} />
      )}
      {dlg?.k === 'clear' && (
        <ClearDialog t={t} tErr={tErr} prep={dlg.prep} onClose={() => setDlg(null)}
          onDone={(ecus) => { setDlg(null); toast('ok', t('cleared'), t('clearedText', { e: ecus.join(', ') })); void refreshStatus(); }} />
      )}
      {dlg?.k === 'report' && (
        <ReportDialog t={t} tErr={tErr} onClose={() => setDlg(null)}
          onDone={(id) => { setDlg(null); toast('ok', t('reportCreated'), t('reportN', { n: id })); setSelReport(id); go('reports'); void loadReports(); void refreshStatus(); }} />
      )}
      {dlg?.k === 'exportReport' && (
        <ExportDialog t={t} tErr={tErr} kind="report" lang={lang} onClose={() => setDlg(null)}
          onDone={(p) => { setDlg(null); toast('ok', t('exported', { n: p.length }), p.join('\n')); }}
          run={async (dir, formats, l) => {
            const out: string[] = [];
            const std = formats.filter((f) => f !== 'garage');
            if (std.length) out.push(...(await api.reportExport(dlg.id, dir, std, l)).paths);
            if (formats.includes('garage')) out.push((await api.garageExport(dlg.id, dir)).path);
            return out;
          }} />
      )}
      {dlg?.k === 'exportLog' && (
        <ExportDialog t={t} tErr={tErr} kind="log" lang={lang} onClose={() => setDlg(null)}
          onDone={(p) => { setDlg(null); toast('ok', t('exported', { n: p.length }), p.join('\n')); }}
          run={async (dir) => [(await api.logExport(dlg.id, dir)).path]} />
      )}
      {dlg?.k === 'exportFaults' && (
        <ExportDialog t={t} tErr={tErr} kind="log" lang={lang} onClose={() => setDlg(null)}
          onDone={(p) => { setDlg(null); toast('ok', t('exported', { n: p.length }), p.join('\n')); }}
          run={async (dir) => [(await api.faultsExport(dir)).path]} />
      )}
      {dlg?.k === 'exportCoding' && (
        <ExportDialog t={t} tErr={tErr} kind="log" lang={lang} onClose={() => setDlg(null)}
          onDone={(p) => { setDlg(null); toast('ok', t('exported', { n: p.length }), p.join('\n')); }}
          run={async (dir) => [(await api.codingExport(dlg.id, dir)).path]} />
      )}
      <Confirm spec={confirm} cancelLabel={t('cancel')} onClose={() => setConfirm(null)} />
    </div>
  );
}

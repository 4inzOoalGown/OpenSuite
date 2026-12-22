import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { api, parseError, type Info, type Link, type LogEvent, type Offer, type Peer, type Settings, type State, type TextView, type Transfer } from './api';
import { LinkDialog, OfferDialog, PairConfirmDialog, PairDialog, PeerDialog, SendDialog, SendTextDialog, SettingsDialog, type TErr } from './dialogs';
import { initialLang, translate, translateError, type Key, type Lang, type Tr } from './i18n';
import {
  ACTIVE, eta, fileState, filterEvents, filterPeers, filterTransfers, fmtBytes, fmtCount, fmtDate, fmtDuration, fmtRate, fmtStamp, groupHash, itemsLabel, merge,
  progress, SECURITY_EVENTS, shortFp, statusKind, textFileName, type Locale, type View,
} from './model';
import { Confirm, Icon, Toasts, useSplitter, type ConfirmSpec, type Toast } from './ui';

type Dlg =
  | { k: 'send'; peer?: string; paths?: string[] }
  | { k: 'text'; peer?: string }
  | { k: 'link'; id: string; link: Link }
  | { k: 'pair' }
  | { k: 'settings' }
  | { k: 'peer'; peer: Peer; field: 'name' | 'address' }
  | null;
type Menu = { x: number; y: number; kind: 'transfer'; t: Transfer } | { x: number; y: number; kind: 'peer'; p: Peer } | null;

function applyTheme(theme: string) {
  if (theme === 'system') document.documentElement.removeAttribute('data-theme');
  else document.documentElement.setAttribute('data-theme', theme);
}

function Brand() {
  return (
    <div className="ot-brand">
      <svg viewBox="0 0 18 18" aria-hidden="true"><rect x="1.5" y="1.5" width="15" height="15" rx="3" fill="var(--ou-accent)" /><path d="M5 7.2h7.2M10 5l2.3 2.2L10 9.4M13 10.8H5.8M8 8.6l-2.3 2.2L8 13" fill="none" stroke="var(--ou-accent-text)" strokeWidth="1.3" strokeLinecap="round" strokeLinejoin="round" /></svg>
      OpenTransfer
    </div>
  );
}

function Status({ s, t }: { s: string; t: Tr }) {
  return <span className={`ou-badge ot-st-${statusKind(s)}`}>{t(`status.${s}` as Key)}</span>;
}

function Bar({ v, kind }: { v: number; kind: string }) {
  return <span className={`ot-bar ot-bar-${kind}`} role="progressbar" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(v * 100)}><span style={{ width: `${(v * 100).toFixed(1)}%` }} /></span>;
}

function ReceivedText({ id, t, tErr, onCopy, onLink, onSave }: { id: string; t: Tr; tErr: TErr; onCopy: (v: TextView) => void; onLink: (l: Link) => void; onSave: () => void }) {
  const [v, setV] = useState<TextView | null>(null);
  const [err, setErr] = useState<string | null>(null);
  useEffect(() => {
    let stop = false;
    api.text(id).then((x) => { if (!stop) setV(x); }).catch((e) => { if (!stop) setErr(tErr(e)); });
    return () => { stop = true; };
  }, [id, tErr]);
  if (err) return <p className="ou-inline-msg ou-error" role="alert">{err}</p>;
  if (!v) return null;
  return (
    <>
      <pre className="ot-text" data-testid="received-text" tabIndex={0} aria-label={t('receivedText')}>{v.shown}</pre>
      {v.hidden > 0 && <p className="ot-side-note ot-warn" data-testid="hidden-note">{t('hiddenNote', { n: v.hidden })}</p>}
      <div className="ot-actions" role="toolbar" aria-label={t('receivedText')}>
        <button className="ou-btn" onClick={() => onCopy(v)}><Icon name="copy" />{t('copy')}</button>
        {v.link && <button className="ou-btn" onClick={() => onLink(v.link!)}><Icon name="open" />{t('openLink')}…</button>}
        <button className="ou-btn" onClick={onSave}><Icon name="download" />{t('saveAsFile')}</button>
      </div>
      <p className="ot-side-note">{t('textKept')}</p>
    </>
  );
}

export function App() {
  const [lang, setLangS] = useState<Lang>(initialLang);
  const locale: Locale = lang === 'de' ? 'de-CH' : 'en-GB';
  const t: Tr = useCallback((k, v) => translate(lang, k, v), [lang]);
  const tErr = useCallback((e: unknown) => translateError(lang, parseError(e), locale), [lang, locale]);
  const [theme, setThemeS] = useState(() => localStorage.getItem('opentransfer.theme') ?? 'system');
  const setLang = (l: Lang) => { localStorage.setItem('opentransfer.lang', l); setLangS(l); };
  const setTheme = (x: string) => { localStorage.setItem('opentransfer.theme', x); setThemeS(x); };
  useEffect(() => applyTheme(theme), [theme]);
  useEffect(() => { document.documentElement.lang = lang; }, [lang]);

  const [info, setInfo] = useState<Info | null>(null);
  const [settings, setSettings] = useState<Settings | null>(null);
  const [st, setSt] = useState<State | null>(null);
  const [history, setHistory] = useState<Transfer[]>([]);
  const [peers, setPeers] = useState<Peer[]>([]);
  const [events, setEvents] = useState<LogEvent[]>([]);
  const [offline, setOffline] = useState<string | null>(null);
  const [view, setView] = useState<View>('all');
  const [peerFilter, setPeerFilter] = useState<string | null>(null);
  const [q, setQ] = useState('');
  const [sel, setSel] = useState<string | null>(null);
  const [dlg, setDlg] = useState<Dlg>(null);
  const [menu, setMenu] = useState<Menu>(null);
  const [confirm, setConfirm] = useState<ConfirmSpec | null>(null);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [deferred, setDeferred] = useState<Set<string>>(new Set());
  const [busyReceive, setBusyReceive] = useState(false);
  const searchRef = useRef<HTMLInputElement>(null);
  const tableRef = useRef<HTMLDivElement>(null);
  const liveSig = useRef('');
  const first = useRef(true);
  const want = useRef<{ id: string; until: number } | null>(null);
  const pairSig = useRef('');
  const offerSeen = useRef(new Set<string>());
  const [sideW, sideHandle] = useSplitter(220, 170, 360, 'before', 'opentransfer.side');
  const [detW, detHandle] = useSplitter(360, 300, 640, 'after', 'opentransfer.details');

  const toast = useCallback((kind: Toast['kind'], title: string, text?: string) => {
    const id = Date.now() + Math.random();
    setToasts((l) => [...l.slice(-3), { id, kind, title, text }]);
    setTimeout(() => setToasts((l) => l.filter((x) => x.id !== id)), kind === 'error' ? 9000 : 5000);
  }, []);

  const loadHistory = useCallback(() => api.history().then(setHistory).catch(() => {}), []);
  const loadPeers = useCallback(() => api.peers().then(setPeers).catch(() => {}), []);
  const loadEvents = useCallback(() => api.events().then(setEvents).catch(() => {}), []);
  const loadSettings = useCallback(() => api.settings().then(setSettings).catch(() => {}), []);

  useEffect(() => {
    api.info().then(setInfo).catch((e) => setOffline(tErr(e)));
    void loadSettings();
    void loadPeers();
    void loadHistory();
    void loadEvents();
  }, [loadHistory, loadPeers, loadEvents, loadSettings, tErr]);

  useEffect(() => {
    let stop = false;
    const tick = async () => {
      try {
        const s = await api.state();
        if (stop) return;
        setSt(s);
        setOffline(null);
        const sig = s.transfers.map((x) => `${x.id}:${x.status}`).sort().join('|');
        if (sig !== liveSig.current) { liveSig.current = sig; void loadHistory(); void loadEvents(); }
        const ps = s.pairings.map((p) => `${p.id}:${p.status}`).join('|');
        if (first.current) { first.current = false; pairSig.current = ps; void loadEvents(); }
        if (ps !== pairSig.current) {
          const before = pairSig.current;
          pairSig.current = ps;
          void loadEvents();
          for (const p of s.pairings) {
            if (p.status === 'paired' && !before.includes(`${p.id}:paired`)) { void loadPeers(); toast('ok', t('pairedWith', { n: p.peer_name })); }
          }
        }
        for (const o of s.offers) {
          if (!offerSeen.current.has(o.id)) { offerSeen.current.add(o.id); toast('info', t(o.kind === 'text' ? 'offerTextToast' : 'offerToast', { n: o.peer_name })); }
        }
      } catch (e) {
        if (!stop) setOffline(tErr(e));
      }
    };
    void tick();
    const h = setInterval(() => void tick(), 500);
    return () => { stop = true; clearInterval(h); };
  }, [loadHistory, loadEvents, loadPeers, t, tErr, toast]);

  const transfers = useMemo(() => merge(st?.transfers ?? [], history), [st, history]);
  const names = useMemo(() => new Map(peers.map((p) => [p.fingerprint, p.name])), [peers]);
  const isTransferView = ['all', 'active', 'requests', 'done', 'problems'].includes(view);
  const shownTransfers = useMemo(() => filterTransfers(transfers, view, q, peerFilter), [transfers, view, q, peerFilter]);
  const shownPeers = useMemo(() => filterPeers(peers, q), [peers, q]);
  const shownEvents = useMemo(() => filterEvents(events, q, names), [events, q, names]);
  const devices = st?.discovery.devices ?? [];
  const offers = st?.offers ?? [];
  const offerFor = (id: string) => offers.find((o) => o.id === id);
  const activeOffer: Offer | undefined = offers.find((o) => !deferred.has(o.id));
  const pendingPair = (st?.pairings ?? []).find((p) => p.status === 'confirm' && p.local == null && !deferred.has(p.id));

  const rows: string[] = isTransferView ? shownTransfers.map((x) => x.id) : view === 'devices' ? shownPeers.map((p) => p.fingerprint) : view === 'log' ? shownEvents.map((e) => String(e.id)) : devices.map((d) => d.fingerprint);
  useEffect(() => {
    if (sel && rows.includes(sel)) return;
    if (want.current && want.current.id === sel && Date.now() < want.current.until) return;
    setSel(rows[0] ?? null);
  }, [rows.join('|'), sel]);
  const select = (id: string) => { want.current = { id, until: Date.now() + 5000 }; setSel(id); };

  const go = (v: View, peer: string | null = null) => { setView(v); setPeerFilter(peer); setSel(null); if (v === 'log') void loadEvents(); };

  const toggleReceive = async () => {
    if (!st || busyReceive) return;
    setBusyReceive(true);
    try {
      const s = await api.setReceive(!st.receive);
      setSt(s);
      toast(s.receive ? 'ok' : 'info', s.receive ? t('receiveOnToast', { a: s.listening ?? '' }) : t('receiveOffToast'));
    } catch (e) {
      toast('error', t('receiveFailed'), tErr(e));
    } finally { setBusyReceive(false); }
  };

  const cancelTransfer = (x: Transfer) => setConfirm({
    title: t('cancelTitle'), body: x.kind === 'text' ? t('cancelBodyText') : x.direction === 'in' ? t('cancelBodyIn') : t('cancelBodyOut'), action: t('cancelTransfer'), danger: true,
    run: () => void api.cancel(x.id).catch((e) => toast('error', t('failed'), tErr(e))),
  });
  const decide = async (o: Offer, accept: boolean) => {
    try {
      await api.offerDecide(o.id, accept);
      toast(accept ? 'ok' : 'info', accept ? t('acceptedToast', { n: o.peer_name }) : t('declinedToast', { n: o.peer_name }));
      if (accept && o.kind === 'text') { setView('all'); setPeerFilter(null); setQ(''); }
      select(o.id);
    } catch (e) { toast('error', t('failed'), tErr(e)); }
  };
  const unpair = (p: Peer) => setConfirm({
    title: t('unpairTitle', { n: p.name }), body: t('unpairBody'), action: t('unpair'), danger: true,
    run: () => void api.unpair(p.fingerprint).then(() => { toast('ok', t('unpaired', { n: p.name })); void loadPeers(); void loadEvents(); }).catch((e) => toast('error', t('failed'), tErr(e))),
  });
  const copyText = (v: TextView) => void navigator.clipboard.writeText(v.clean).then(() => toast('ok', t('copied'), v.hidden > 0 ? t('copiedClean', { n: v.hidden }) : undefined)).catch(() => toast('error', t('copyFailed')));
  const saveText = (x: Transfer) => void api.textSave(x.id, textFileName(x.started)).then((r) => { toast('ok', t('textSaved'), r.path); void loadHistory(); }).catch((e) => toast('error', t('failed'), tErr(e)));
  const openLink = (id: string) => { setDlg(null); void api.openLink(id).catch((e) => toast('error', t('failed'), tErr(e))); };
  const onSent = (ids: string[], names: string) => { setDlg(null); toast('info', t('sendingToast', { n: names })); setView('all'); setPeerFilter(null); select(ids[0]); };
  const copy = (s: string) => void navigator.clipboard?.writeText(s).then(() => toast('ok', t('copied')), () => {});

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const inField = (e.target as HTMLElement)?.closest?.('input, textarea, select, dialog');
      if (e.ctrlKey && e.key.toLowerCase() === 'f') { e.preventDefault(); searchRef.current?.focus(); return; }
      if (document.querySelector('dialog[open]')) return;
      if (e.ctrlKey && e.key.toLowerCase() === 'o') { e.preventDefault(); setDlg({ k: 'send' }); return; }
      if (e.ctrlKey && e.shiftKey && e.key.toLowerCase() === 'p') { e.preventDefault(); setDlg({ k: 'pair' }); return; }
      if (e.ctrlKey && e.key === ',') { e.preventDefault(); setDlg({ k: 'settings' }); return; }
      if (inField) return;
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
        if (!rows.length) return;
        e.preventDefault();
        const i = sel ? rows.indexOf(sel) : -1;
        setSel(rows[Math.max(0, Math.min(rows.length - 1, i + (e.key === 'ArrowDown' ? 1 : -1)))]);
      }
      if (e.key === 'Delete' && sel) {
        const x = transfers.find((y) => y.id === sel);
        if (isTransferView && x && ACTIVE.includes(x.status)) cancelTransfer(x);
        const p = peers.find((y) => y.fingerprint === sel);
        if (view === 'devices' && p) unpair(p);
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

  const count = (v: View) => filterTransfers(transfers, v, '', null).length;
  const activeList = st?.transfers ?? [];
  const totalRate = activeList.reduce((a, x) => a + (x.status === 'running' ? x.rate ?? 0 : 0), 0);

  const head = (() => {
    if (isTransferView) {
      const pn = peerFilter ? names.get(peerFilter) ?? shortFp(peerFilter) : null;
      return { title: pn ? t('transfersWith', { n: pn }) : t(`view.${view}` as Key), sub: t('nTransfers', { n: fmtCount(shownTransfers.length, locale) }) };
    }
    if (view === 'devices') return { title: t('view.devices'), sub: t('devicesSub', { n: fmtCount(peers.length, locale) }) };
    if (view === 'nearby') return { title: t('view.nearby'), sub: st?.discovery.enabled ? t('nearbySub', { n: devices.length }) : t('discoveryOffShort') };
    return { title: t('view.log'), sub: t('logSub') };
  })();

  const transferTable = (
    <div className="ou-panel-body ot-tablewrap" ref={tableRef} tabIndex={0} aria-label={head.title}>
      {shownTransfers.length === 0 ? (
        <div className="ou-empty">
          <b>{t(`empty.${view}` as Key)}</b>
          <span>{view === 'requests' ? (st?.receive ? t('emptyRequestsOn') : t('emptyRequestsOff')) : t('emptyHint')}</span>
          <div className="ot-empty-actions">
            <button className="ou-btn ou-primary" onClick={() => setDlg({ k: 'send' })} disabled={peers.length === 0}><Icon name="open" />{t('sendFiles')}</button>
            <button className="ou-btn" onClick={() => setDlg({ k: 'text' })} disabled={peers.length === 0}><Icon name="pencil" />{t('sendText')}</button>
            {peers.length === 0 && <button className="ou-btn" onClick={() => setDlg({ k: 'pair' })}><Icon name="link" />{t('pairDevice')}</button>}
          </div>
        </div>
      ) : (
        <table className="ou-table ot-transfers">
          <colgroup><col className="ot-c-dir" /><col className="ot-c-dev" /><col /><col className="ot-c-size" /><col className="ot-c-prog" /><col className="ot-c-status" /><col className="ot-c-time" /></colgroup>
          <thead><tr><th>{t('col.direction')}</th><th>{t('col.device')}</th><th>{t('col.items')}</th><th className="ou-num">{t('col.size')}</th><th>{t('col.progress')}</th><th>{t('col.status')}</th><th>{t('col.started')}</th></tr></thead>
          <tbody>
            {shownTransfers.map((x) => {
              const it = itemsLabel(x);
              const p = progress(x);
              return (
                <tr key={x.id} data-id={x.id} aria-selected={sel === x.id} onClick={() => setSel(x.id)} onContextMenu={(e) => { e.preventDefault(); setSel(x.id); setMenu({ x: e.clientX, y: e.clientY, kind: 'transfer', t: x }); }}>
                  <td><span className={`ot-dir ot-dir-${x.direction}`}><Icon name={x.direction === 'in' ? 'download' : 'up'} />{t(x.direction === 'in' ? 'dir.in' : 'dir.out')}</span></td>
                  <td className="ou-trunc" title={x.peer_fp}>{x.peer_name}</td>
                  <td className="ou-trunc" title={x.files.map((f) => f.path).join('\n')}>{x.kind === 'text' ? t('textItem') : it.first || <span className="ot-muted">{t('noFiles')}</span>}{it.more > 0 && <span className="ot-muted"> {t('andMore', { n: it.more })}</span>}</td>
                  <td className="ou-num">{fmtBytes(x.total_bytes, locale)}</td>
                  <td>
                    <div className="ot-prog">
                      <Bar v={p} kind={statusKind(x.status)} />
                      <span className="ot-pct">{x.status === 'running' && x.rate ? fmtRate(x.rate, locale) : `${Math.floor(p * 100)} %`}</span>
                    </div>
                  </td>
                  <td><Status s={x.status} t={t} /></td>
                  <td className="ou-trunc">{fmtDate(x.started, locale)}</td>
                </tr>
              );
            })}
          </tbody>
        </table>
      )}
    </div>
  );

  const peerTable = (
    <div className="ou-panel-body ot-tablewrap" tabIndex={0} aria-label={head.title}>
      {shownPeers.length === 0 ? (
        <div className="ou-empty">
          <b>{t('empty.devices')}</b>
          <span>{t('emptyDevicesHint')}</span>
          <div className="ot-empty-actions"><button className="ou-btn ou-primary" onClick={() => setDlg({ k: 'pair' })}><Icon name="link" />{t('pairDevice')}</button></div>
        </div>
      ) : (
        <table className="ou-table ot-peers">
          <colgroup><col /><col className="ot-c-addr" /><col className="ot-c-sas" /><col className="ot-c-fp" /><col className="ot-c-time" /></colgroup>
          <thead><tr><th>{t('col.name')}</th><th>{t('col.address')}</th><th>{t('col.check')}</th><th>{t('col.fingerprint')}</th><th>{t('col.lastSeen')}</th></tr></thead>
          <tbody>
            {shownPeers.map((p) => (
              <tr key={p.fingerprint} data-fp={p.fingerprint} aria-selected={sel === p.fingerprint} onClick={() => setSel(p.fingerprint)} onDoubleClick={() => setDlg({ k: 'send', peer: p.fingerprint })}
                onContextMenu={(e) => { e.preventDefault(); setSel(p.fingerprint); setMenu({ x: e.clientX, y: e.clientY, kind: 'peer', p }); }}>
                <td className="ou-trunc">{p.name}</td>
                <td className="ou-mono ou-trunc">{p.address}</td>
                <td className="ou-mono">{p.sas}</td>
                <td className="ou-mono ou-trunc" title={p.fingerprint}>{p.short}</td>
                <td>{p.last_seen ? fmtDate(p.last_seen, locale) : <span className="ot-muted">{t('never')}</span>}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </div>
  );

  const nearbyTable = (
    <div className="ou-panel-body ot-tablewrap" tabIndex={0} aria-label={head.title}>
      {!st?.discovery.enabled ? (
        <div className="ou-empty">
          <b>{t('discoveryOff')}</b>
          <span>{t('discoveryOffHint')}</span>
          <div className="ot-empty-actions"><button className="ou-btn" onClick={() => setDlg({ k: 'settings' })}><Icon name="gear" />{t('openSettings')}</button></div>
        </div>
      ) : devices.length === 0 ? (
        <div className="ou-empty"><b>{t('nearbyEmpty')}</b><span>{st.discovery.error ? t('discoveryError', { e: st.discovery.error }) : t('nearbyEmptyHint')}</span></div>
      ) : (
        <table className="ou-table ot-nearby">
          <thead><tr><th>{t('col.name')}</th><th>{t('col.addresses')}</th><th>{t('col.fingerprint')}</th><th>{t('col.paired')}</th></tr></thead>
          <tbody>
            {devices.map((d) => {
              const p = peers.find((x) => x.fingerprint === d.fingerprint);
              return (
                <tr key={d.fingerprint} aria-selected={sel === d.fingerprint} onClick={() => setSel(d.fingerprint)}>
                  <td className="ou-trunc">{d.name}</td>
                  <td className="ou-mono ou-trunc">{d.addresses.join(', ')}</td>
                  <td className="ou-mono">{shortFp(d.fingerprint)}</td>
                  <td>{p ? <span className="ou-badge ot-st-ok">{t('yes')}</span> : <span className="ot-muted">{t('no')}</span>}</td>
                </tr>
              );
            })}
          </tbody>
        </table>
      )}
    </div>
  );

  const eventText = (e: LogEvent) => {
    const d = e.detail as Record<string, unknown>;
    const parts: string[] = [];
    if (typeof d.reason === 'string') parts.push(t(`reason.${d.reason}` as Key));
    if (typeof d.status === 'string') parts.push(t(`${e.kind === 'pair_not_stored' ? 'pairShort' : 'status'}.${d.status}` as Key));
    if (typeof d.name === 'string') parts.push(d.name);
    if (typeof d.address === 'string') parts.push(d.address);
    if (typeof d.expected === 'string') parts.push(t('expectedKey', { k: shortFp(d.expected) }));
    if (typeof d.actual === 'string') parts.push(t('actualKey', { k: shortFp(d.actual) }));
    if (typeof d.text === 'number') parts.push(t('textOf', { s: fmtBytes(d.text, locale) }));
    if (typeof d.files === 'number') parts.push(t('nFiles', { n: fmtCount(d.files, locale) }));
    if (typeof d.error === 'string' && !d.reason) parts.push(d.error);
    const params = d.params as Record<string, unknown> | undefined;
    if (params && typeof params.path === 'string') parts.push(params.path || t('emptyPath'));
    return parts.join(' · ');
  };
  const logTable = (
    <div className="ou-panel-body ot-tablewrap" tabIndex={0} aria-label={head.title}>
      {shownEvents.length === 0 ? <div className="ou-empty"><b>{t('logEmpty')}</b></div> : (
        <table className="ou-table ot-log">
          <colgroup><col className="ot-c-time" /><col className="ot-c-event" /><col className="ot-c-dev" /><col /></colgroup>
          <thead><tr><th>{t('col.time')}</th><th>{t('col.event')}</th><th>{t('col.device')}</th><th>{t('col.details')}</th></tr></thead>
          <tbody>
            {shownEvents.map((e) => (
              <tr key={e.id} data-kind={e.kind} aria-selected={sel === String(e.id)} onClick={() => setSel(String(e.id))} className={SECURITY_EVENTS.includes(e.kind) ? 'ot-sec' : undefined}>
                <td>{fmtDate(e.ts, locale)}</td>
                <td className="ou-trunc">{SECURITY_EVENTS.includes(e.kind) && <Icon name="alert" />}{t(`ev.${e.kind}` as Key)}</td>
                <td className="ou-trunc" title={e.peer ?? ''}>{e.peer ? names.get(e.peer) ?? shortFp(e.peer) : '–'}</td>
                <td className="ou-trunc" title={eventText(e)}>{eventText(e)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </div>
  );

  let details: React.ReactNode = <p className="ot-side-note ot-pad">{t('selectHint')}</p>;
  const selT = isTransferView ? transfers.find((x) => x.id === sel) : undefined;
  const selP = view === 'devices' ? peers.find((p) => p.fingerprint === sel) : undefined;
  const selE = view === 'log' ? events.find((e) => String(e.id) === sel) : undefined;
  const selD = view === 'nearby' ? devices.find((d) => d.fingerprint === sel) : undefined;
  if (selT) {
    const x = selT;
    const isText = x.kind === 'text';
    const o = x.status === 'pending' ? offerFor(x.id) : undefined;
    const peer = peers.find((p) => p.fingerprint === x.peer_fp);
    const p = progress(x);
    const left = eta(x);
    details = (
      <div className="ot-details-body">
        <div className="ot-dhead">
          <b>{t(x.direction === 'in' ? 'fromDevice' : 'toDevice', { n: x.peer_name })}</b>
          <Status s={x.status} t={t} />
        </div>
        {ACTIVE.includes(x.status) && (
          <div className="ot-live">
            <Bar v={p} kind={statusKind(x.status)} />
            <span>{x.status === 'hashing' ? t('hashingProgress', { d: fmtBytes(x.done_bytes, locale), n: fmtBytes(x.total_bytes, locale) }) : t('progressOf', { d: fmtBytes(x.done_bytes, locale), n: fmtBytes(x.total_bytes, locale), p: Math.floor(p * 100) })}</span>
            {x.status === 'running' && x.rate != null && <span className="ot-muted">{fmtRate(x.rate, locale)}{left != null ? ` · ${t('remaining', { d: fmtDuration(left) })}` : ''}</span>}
            <span className="ot-muted">{t(isText && x.status === 'pending' ? 'offerTextNote' : `statusHelp.${x.status}` as Key)}</span>
          </div>
        )}
        <div className="ot-actions" role="toolbar" aria-label={t('actions')}>
          {o && <button className="ou-btn ou-primary" onClick={() => setDeferred((s) => { const n = new Set(s); n.delete(o.id); return n; })}><Icon name="check" />{t('reviewRequest')}</button>}
          {ACTIVE.includes(x.status) && !o && <button className="ou-btn ou-danger" onClick={() => cancelTransfer(x)}><Icon name="stop" />{t('cancelTransfer')}</button>}
          {isText && x.direction === 'out' && !ACTIVE.includes(x.status) && peer && <button className="ou-btn" onClick={() => setDlg({ k: 'text', peer: peer.fingerprint })}><Icon name="pencil" />{t('sendText')}</button>}
          {!isText && x.direction === 'out' && !ACTIVE.includes(x.status) && peer && <button className="ou-btn" onClick={() => setDlg({ k: 'send', peer: peer.fingerprint })}><Icon name="open" />{t('sendAgain')}</button>}
          {x.checksum && <button className="ou-btn" onClick={() => copy(x.checksum!)}><Icon name="copy" />{t('copyChecksum')}</button>}
        </div>
        {x.error && <p className={`ou-inline-msg ${x.status === 'failed' || x.status === 'refused' ? 'ou-error' : 'ou-warn'}`} role="status">{tErr(x.error)}</p>}
        {isText && (x.direction === 'in' && st?.texts.includes(x.id)
          ? <ReceivedText key={x.id} id={x.id} t={t} tErr={tErr} onCopy={copyText} onLink={(link) => setDlg({ k: 'link', id: x.id, link })} onSave={() => saveText(x)} />
          : x.status === 'completed' && <p className="ot-side-note">{t('textNotKept')}</p>)}
        {!isText && x.status === 'interrupted' && <p className="ot-side-note">{x.direction === 'in' ? t('interruptedIn') : t('interruptedOut')}</p>}
        <div className="ou-props ot-props">
          <span className="ou-key">{t('field.device')}</span><span className="ou-val">{x.peer_name}</span>
          <span className="ou-key">{t('field.fingerprint')}</span><span className="ou-val ou-mono" title={x.peer_fp}>{shortFp(x.peer_fp)}</span>
          <span className="ou-key">{t('field.direction')}</span><span className="ou-val">{t(x.direction === 'in' ? 'dir.inLong' : 'dir.outLong')}</span>
          {(!isText || x.dest) && <><span className="ou-key">{t(x.direction === 'out' ? 'field.address' : isText ? 'col.savedAs' : 'field.destination')}</span><span className="ou-val ou-mono" data-testid="dest">{x.dest ?? '–'}</span></>}
          <span className="ou-key">{t(isText ? 'field.length' : 'field.size')}</span><span className="ou-val">{isText ? fmtBytes(x.total_bytes, locale) : t('sizeFiles', { s: fmtBytes(x.total_bytes, locale), n: fmtCount(x.file_count, locale) })}</span>
          <span className="ou-key">{t('field.started')}</span><span className="ou-val">{fmtDate(x.started, locale)}</span>
          <span className="ou-key">{t('field.finished')}</span><span className="ou-val">{x.finished ? `${fmtDate(x.finished, locale)} (${fmtDuration(x.finished - x.started)})` : <span className="ot-muted">{t('notFinished')}</span>}</span>
          {!isText && <><span className="ou-key">{t('field.checksum')}</span>
          <span className={`ou-val ot-hash${x.checksum ? ' ou-mono' : ''}`} data-testid="checksum">{x.checksum ? groupHash(x.checksum) : <span className="ot-muted">{x.status === 'completed' ? t('checksumNone') : ACTIVE.includes(x.status) ? t('checksumPending') : t('checksumUnavailable')}</span>}</span></>}
        </div>
        {!isText && <><h4>{t('filesN', { n: fmtCount(x.file_count, locale) })}</h4>
        <table className="ou-table ou-dense ot-files">
          <thead><tr><th>{t('col.file')}</th><th className="ou-num">{t('col.size')}</th><th>{t('col.state')}</th></tr></thead>
          <tbody>
            {x.files.slice(0, 300).map((f) => (
              <tr key={f.path} title={[f.dest, f.hash && `BLAKE3 ${f.hash}`, f.received_hash && f.received_hash !== f.hash ? `${t('received')} ${f.received_hash}` : ''].filter(Boolean).join('\n')}>
                <td className="ou-trunc">{f.path}{f.offset > 0 && f.status !== 'already' && <span className="ot-muted"> · {t('resumedAt', { d: fmtBytes(f.offset, locale) })}</span>}</td>
                <td className="ou-num">{fmtBytes(f.size, locale)}</td>
                <td><span className={`ot-fst ot-fst-${fileState(x, f.status)}`}>{t(`file.${fileState(x, f.status)}` as Key)}</span></td>
              </tr>
            ))}
          </tbody>
        </table>
        {x.files.length > 300 && <p className="ot-side-note">{t('moreFiles', { n: fmtCount(x.files.length - 300, locale) })}</p>}
        </>}
        {x.files.length > 0 && x.files.length <= 20 && x.files.some((f) => f.hash) && (
          <>
            <h4>{t('fileHashes')}</h4>
            <ul className="ot-hashes">{x.files.map((f) => <li key={f.path}><span className="ou-trunc">{f.path}</span><code className="ou-mono">{(x.direction === 'in' ? f.received_hash : f.hash) ?? t('notVerified')}</code></li>)}</ul>
          </>
        )}
      </div>
    );
  } else if (selP) {
    const p = selP;
    const n = transfers.filter((x) => x.peer_fp === p.fingerprint).length;
    details = (
      <div className="ot-details-body">
        <div className="ot-dhead"><b>{p.name}</b><span className="ou-badge ot-st-ok">{t('pairedBadge')}</span></div>
        <div className="ot-actions" role="toolbar" aria-label={t('actions')}>
          <button className="ou-btn ou-primary" onClick={() => setDlg({ k: 'send', peer: p.fingerprint })}><Icon name="open" />{t('sendFiles')}</button>
          <button className="ou-btn" onClick={() => setDlg({ k: 'text', peer: p.fingerprint })}><Icon name="pencil" />{t('sendText')}</button>
          <button className="ou-btn" onClick={() => setDlg({ k: 'peer', peer: p, field: 'name' })}><Icon name="pencil" />{t('rename')}</button>
          <button className="ou-btn" onClick={() => setDlg({ k: 'peer', peer: p, field: 'address' })}><Icon name="link" />{t('changeAddress')}</button>
          <button className="ou-btn ou-danger" onClick={() => unpair(p)}><Icon name="trash" />{t('unpair')}</button>
        </div>
        <div className="ou-props ot-props">
          <span className="ou-key">{t('field.address')}</span><span className="ou-val ou-mono">{p.address}</span>
          <span className="ou-key">{t('field.check')}</span><span className="ou-val ou-mono ot-sas-small">{p.sas}</span>
          <span className="ou-key">{t('field.fingerprint')}</span><span className="ou-val ou-mono ot-hash">{groupHash(p.fingerprint)}</span>
          <span className="ou-key">{t('field.paired')}</span><span className="ou-val">{fmtDate(p.paired_at, locale)}</span>
          <span className="ou-key">{t('field.lastSeen')}</span><span className="ou-val">{p.last_seen ? fmtDate(p.last_seen, locale) : t('never')}</span>
          <span className="ou-key">{t('field.transfers')}</span><span className="ou-val"><button className="ot-link" onClick={() => go('all', p.fingerprint)}>{t('nTransfers', { n: fmtCount(n, locale) })}</button></span>
        </div>
        <p className="ot-side-note">{t('peerNote')}</p>
      </div>
    );
  } else if (selE) {
    details = (
      <div className="ot-details-body">
        <div className="ot-dhead"><b>{t(`ev.${selE.kind}` as Key)}</b></div>
        <p className="ot-side-note">{t(`evHelp.${selE.kind}` as Key)}</p>
        <div className="ou-props ot-props">
          <span className="ou-key">{t('col.time')}</span><span className="ou-val">{fmtStamp(selE.ts, locale)}</span>
          <span className="ou-key">{t('field.device')}</span><span className="ou-val">{selE.peer ? names.get(selE.peer) ?? t('unknownDevice') : '–'}</span>
          {selE.peer && <><span className="ou-key">{t('field.fingerprint')}</span><span className="ou-val ou-mono ot-hash">{groupHash(selE.peer)}</span></>}
          <span className="ou-key">{t('col.details')}</span><span className="ou-val">{eventText(selE) || '–'}</span>
        </div>
      </div>
    );
  } else if (selD) {
    const p = peers.find((x) => x.fingerprint === selD.fingerprint);
    const addr = selD.addresses[0];
    details = (
      <div className="ot-details-body">
        <div className="ot-dhead"><b>{selD.name}</b>{p && <span className="ou-badge ot-st-ok">{t('pairedBadge')}</span>}</div>
        <div className="ou-props ot-props">
          <span className="ou-key">{t('field.fingerprint')}</span><span className="ou-val ou-mono ot-hash">{groupHash(selD.fingerprint)}</span>
          <span className="ou-key">{t('col.addresses')}</span><span className="ou-val ou-mono">{selD.addresses.join('\n') || '–'}</span>
          <span className="ou-key">{t('field.seen')}</span><span className="ou-val">{fmtDate(selD.seen, locale)}</span>
        </div>
        {p && addr && addr !== p.address && (
          <div className="ot-actions"><button className="ou-btn" onClick={() => void api.peerUpdate(p.fingerprint, { address: addr }).then(() => { toast('ok', t('addressUpdated', { n: p.name })); void loadPeers(); }).catch((e) => toast('error', t('failed'), tErr(e)))}><Icon name="link" />{t('useAddress', { a: addr })}</button></div>
        )}
        <p className="ot-side-note">{p ? t('nearbyPairedNote') : t('nearbyUnpairedNote')}</p>
      </div>
    );
  }

  const nav: { v: View; icon: string }[] = [
    { v: 'all', icon: 'apps' }, { v: 'active', icon: 'refresh' }, { v: 'requests', icon: 'download' }, { v: 'done', icon: 'check' }, { v: 'problems', icon: 'alert' },
  ];
  const sb = st;
  return (
    <div className="ou-app ot-app">
      <div className="ou-toolbar ot-toolbar" role="toolbar" aria-label="OpenTransfer">
        <Brand />
        <span className="ou-sep" />
        <button className={`ou-btn ot-receive${st?.receive ? ' ot-on' : ''}`} aria-pressed={!!st?.receive} disabled={!st || busyReceive} onClick={() => void toggleReceive()} title={t('receiveHelp')}>
          <span className={`ou-dot ${st?.receive ? 'ou-ok' : ''}`} />{st?.receive ? t('receiveOn') : t('receiveOff')}
        </button>
        <button className="ou-btn ou-primary" title={`${t('sendFiles')} (Ctrl+O)`} aria-label={t('sendFiles')} disabled={peers.length === 0} onClick={() => setDlg({ k: 'send' })}><Icon name="open" /><span>{t('sendFiles')}</span></button>
        <button className="ou-btn" title={t('sendText')} aria-label={t('sendText')} disabled={peers.length === 0} onClick={() => setDlg({ k: 'text' })}><Icon name="pencil" /><span>{t('sendText')}</span></button>
        <button className="ou-btn" title={`${t('pairDevice')} (Ctrl+Shift+P)`} aria-label={t('pairDevice')} onClick={() => setDlg({ k: 'pair' })}><Icon name="link" /><span>{t('pairDevice')}</span></button>
        <span className="ou-sep" />
        <div className="ou-search ot-search">
          <Icon name="search" />
          <input ref={searchRef} className="ou-input" type="search" aria-label={t('search')} placeholder={t('searchPlaceholder')} value={q} spellCheck={false}
            onChange={(e) => setQ(e.target.value)} onKeyDown={(e) => { if (e.key === 'Escape') setQ(''); if (e.key === 'Enter') tableRef.current?.focus(); }} />
          <kbd>Ctrl F</kbd>
        </div>
        <span className="ou-grow" />
        <button className="ou-icon-btn" aria-label={t('settings')} title={`${t('settings')} (Ctrl+,)`} onClick={() => setDlg({ k: 'settings' })}><Icon name="gear" /></button>
      </div>
      <div className="ou-workspace">
        <aside className="ou-panel ou-side" style={{ flex: `0 0 ${sideW}px` }}>
          <div className="ou-panel-body">
            <nav className="ou-nav" aria-label={t('navigation')}>
              <h4>{t('nav.transfers')}</h4>
              {nav.map((n) => (
                <button key={n.v} aria-current={view === n.v && !peerFilter ? 'page' : undefined} onClick={() => go(n.v)} className={n.v === 'requests' && offers.length > 0 ? 'ot-attn' : undefined}>
                  <Icon name={n.icon} /><span className="ou-trunc">{t(`view.${n.v}` as Key)}</span>
                  <span className="ou-count">{fmtCount(count(n.v), locale)}</span>
                </button>
              ))}
              <h4>{t('nav.devices')}</h4>
              <button aria-current={view === 'devices' ? 'page' : undefined} onClick={() => go('devices')}><Icon name="shield" /><span className="ou-trunc">{t('view.devices')}</span><span className="ou-count">{fmtCount(peers.length, locale)}</span></button>
              {peers.map((p) => (
                <button key={p.fingerprint} className="ot-peernav" aria-current={peerFilter === p.fingerprint ? 'page' : undefined} onClick={() => go('all', p.fingerprint)} title={t('transfersWith', { n: p.name })}>
                  <span className="ou-trunc">{p.name}</span><span className="ou-count">{fmtCount(transfers.filter((x) => x.peer_fp === p.fingerprint).length, locale)}</span>
                </button>
              ))}
              <button aria-current={view === 'nearby' ? 'page' : undefined} onClick={() => go('nearby')}><Icon name="search" /><span className="ou-trunc">{t('view.nearby')}</span><span className="ou-count">{st?.discovery.enabled ? fmtCount(devices.length, locale) : t('offShort')}</span></button>
              <h4>{t('nav.security')}</h4>
              <button aria-current={view === 'log' ? 'page' : undefined} onClick={() => go('log')}><Icon name="file" /><span className="ou-trunc">{t('view.log')}</span><span className="ou-count">{fmtCount(events.filter((e) => SECURITY_EVENTS.includes(e.kind)).length, locale)}</span></button>
            </nav>
          </div>
        </aside>
        <div {...sideHandle} aria-label={t('resizeNav')} />
        <main className="ou-panel ot-main">
          <div className="ot-head">
            <div className="ot-head-text"><b>{head.title}</b><span>{head.sub}</span></div>
            {peerFilter && <button className="ou-btn" onClick={() => go(view)}><Icon name="x" />{t('allDevices')}</button>}
            {view === 'log' && <button className="ou-btn" onClick={() => void loadEvents()}><Icon name="refresh" />{t('refresh')}</button>}
            {isTransferView && view !== 'active' && view !== 'requests' && history.length > 0 && (
              <button className="ou-btn" onClick={() => setConfirm({ title: t('clearHistoryTitle'), body: t('clearHistoryBody'), action: t('clearHistory'), danger: true, run: () => void api.clearHistory().then(() => { void loadHistory(); toast('ok', t('historyCleared')); }) })}><Icon name="trash" />{t('clearHistory')}</button>
            )}
          </div>
          {offline && <p className="ou-inline-msg ou-error ot-pad" role="alert">{offline}</p>}
          {isTransferView ? transferTable : view === 'devices' ? peerTable : view === 'nearby' ? nearbyTable : logTable}
          <Toasts items={toasts} dismiss={(id) => setToasts((l) => l.filter((x) => x.id !== id))} closeLabel={t('close')} />
        </main>
        <div {...detHandle} aria-label={t('resizeDetails')} />
        <aside className="ou-panel ot-details" style={{ flex: `0 0 ${detW}px` }} aria-label={t('details')}>
          <div className="ou-panel-head">{t('details')}</div>
          <div className="ou-panel-body ot-details-scroll">{details}</div>
        </aside>
      </div>
      <footer className="ou-statusbar">
        <span className={`ot-sb-item ${sb?.receive ? '' : 'ot-muted'}`}><span className={`ou-dot ${sb?.receive ? 'ou-ok' : ''}`} />{sb ? (sb.receive ? t('sbReceiving', { a: sb.listening ?? '' }) : t('sbNotReceiving')) : t('loading')}</span>
        {sb?.server_error && <span className="ot-sb-item ot-warn">{tErr(sb.server_error)}</span>}
        {activeList.length > 0 && <span className="ot-sb-item">{t('sbActive', { n: activeList.length })}{totalRate > 0 ? ` · ${fmtRate(totalRate, locale)}` : ''}</span>}
        {offers.length > 0 && <span className="ot-sb-item ot-warn">{t('sbRequests', { n: offers.length })}</span>}
        <span className="ot-sb-item">{sb?.discovery.enabled ? t('sbDiscoveryOn') : t('sbDiscoveryOff')}</span>
        <span className="ou-grow" />
        {info && <span className="ot-sb-item" title={info.fingerprint}>{t('sbDevice', { n: info.name, f: info.short })}</span>}
        {settings && <span className="ot-sb-path" title={settings.download_dir}>{t('sbDownloads', { p: settings.download_dir })}</span>}
      </footer>
      {menu && (
        <div className="ou-menu ot-menu" role="menu" style={{ left: Math.min(menu.x, window.innerWidth - 250), top: Math.min(menu.y, window.innerHeight - 200) }} onClick={(e) => e.stopPropagation()}>
          {menu.kind === 'transfer' && (
            <>
              <button role="menuitem" disabled={!ACTIVE.includes(menu.t.status) || menu.t.status === 'pending'} onClick={() => { setMenu(null); cancelTransfer(menu.t); }}>{t('cancelTransfer')}<kbd>Del</kbd></button>
              <button role="menuitem" disabled={!menu.t.checksum} onClick={() => { setMenu(null); copy(menu.t.checksum!); }}>{t('copyChecksum')}</button>
              <button role="menuitem" onClick={() => { setMenu(null); go('all', menu.t.peer_fp); }}>{t('showDeviceTransfers')}</button>
            </>
          )}
          {menu.kind === 'peer' && (
            <>
              <button role="menuitem" onClick={() => { setMenu(null); setDlg({ k: 'send', peer: menu.p.fingerprint }); }}>{t('sendFiles')}…</button>
              <button role="menuitem" onClick={() => { setMenu(null); setDlg({ k: 'text', peer: menu.p.fingerprint }); }}>{t('sendText')}…</button>
              <button role="menuitem" onClick={() => { setMenu(null); setDlg({ k: 'peer', peer: menu.p, field: 'name' }); }}>{t('rename')}…</button>
              <button role="menuitem" onClick={() => { setMenu(null); setDlg({ k: 'peer', peer: menu.p, field: 'address' }); }}>{t('changeAddress')}…</button>
              <button role="menuitem" onClick={() => { setMenu(null); copy(menu.p.fingerprint); }}>{t('copyFingerprint')}</button>
              <hr />
              <button role="menuitem" onClick={() => { setMenu(null); unpair(menu.p); }}>{t('unpair')}…<kbd>Del</kbd></button>
            </>
          )}
        </div>
      )}
      {activeOffer && (
        <OfferDialog key={activeOffer.id} t={t} locale={locale} offer={activeOffer} peer={peers.find((p) => p.fingerprint === activeOffer.peer_fp)}
          onDecide={(a) => void decide(activeOffer, a)} onLater={() => setDeferred((s) => new Set(s).add(activeOffer.id))} />
      )}
      {!activeOffer && pendingPair && (
        <PairConfirmDialog key={pendingPair.id} t={t} p={pendingPair} onDecide={(a) => void api.pairDecide(pendingPair.id, a).catch((e) => toast('error', t('failed'), tErr(e)))}
          onLater={() => setDeferred((s) => new Set(s).add(pendingPair.id))} />
      )}
      {dlg?.k === 'send' && (
        <SendDialog t={t} tErr={tErr} locale={locale} peers={peers} initialPeer={dlg.peer} onClose={() => setDlg(null)} onSent={onSent} />
      )}
      {dlg?.k === 'text' && <SendTextDialog t={t} tErr={tErr} locale={locale} peers={peers} initialPeer={dlg.peer} onClose={() => setDlg(null)} onSent={onSent} />}
      {dlg?.k === 'link' && <LinkDialog t={t} link={dlg.link} onClose={() => setDlg(null)} onOpen={() => openLink(dlg.id)} />}
      {dlg?.k === 'pair' && <PairDialog t={t} tErr={tErr} locale={locale} st={st} onClose={() => setDlg(null)} />}
      {dlg?.k === 'peer' && <PeerDialog t={t} tErr={tErr} peer={dlg.peer} field={dlg.field} onClose={() => setDlg(null)} onSaved={() => { setDlg(null); void loadPeers(); toast('ok', t('savedDevice')); }} />}
      {dlg?.k === 'settings' && (
        <SettingsDialog t={t} tErr={tErr} info={info} lang={lang} setLang={setLang} theme={theme} setTheme={setTheme} onClose={() => setDlg(null)}
          onSaved={(s) => { setSettings(s); setDlg(null); toast('ok', t('settingsSaved')); void api.info().then(setInfo); }} />
      )}
      <Confirm spec={confirm} cancelLabel={t('back')} onClose={() => setConfirm(null)} />
    </div>
  );
}

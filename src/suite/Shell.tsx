import { Component, Suspense, useEffect, useMemo, useState, useSyncExternalStore, type ReactNode } from 'react';
import { GROUPS, MODULES, type Group, type SuiteModule } from './modules';
import { Icon } from './icons';
import { applyTheme, getSettings, setSettings, useSettings } from './settings';
import { desktop, isDesktop, type ProgramState, type UpdateInfo } from './platform';
import { dumpLocalStorage, restoreLocalStorage } from './backup';

declare const __APP_VERSION__: string;
const VERSION = __APP_VERSION__;
const errText = (e: any) => String(e?.message || e).replace(/^Error invoking remote method '[^']+': (Error: )?/, '');

// Update-Zustand, geteilt zwischen dem Hinweis beim Start und den Einstellungen
type Upd = { info: UpdateInfo | null; checking: boolean; busy: { stage: string; pct: number } | null; err: string; later: boolean };
let upd: Upd = { info: null, checking: false, busy: null, err: '', later: false };
const updSubs = new Set<() => void>();
const setUpd = (p: Partial<Upd>) => { upd = { ...upd, ...p }; updSubs.forEach((f) => f()); };
const useUpd = () => useSyncExternalStore((f) => { updSubs.add(f); return () => { updSubs.delete(f); }; }, () => upd);
async function checkUpdate() {
  if (!desktop || upd.checking) return;
  setUpd({ checking: true, err: '' });
  try { setUpd({ info: await desktop.updateCheck() }); } catch (e) { setUpd({ err: errText(e) }); } finally { setUpd({ checking: false }); }
}
async function installUpdate() {
  setUpd({ busy: { stage: 'Verbinden', pct: -1 }, err: '' });
  const off = desktop!.onUpdateProgress((b) => setUpd({ busy: b }));
  try { await desktop!.updateInstall(); } catch (e) { setUpd({ err: errText(e), busy: null }); off(); }
}
const notesText = (t = '') => t.replace(/\*\*/g, '').replace(/`/g, '').replace(/\r/g, '').trim();

function useRoute(): [string, (r: string) => void] {
  const read = () => location.hash.replace(/^#\/?/, '') || 'home';
  const [r, setR] = useState(read);
  useEffect(() => {
    const f = () => setR(read());
    addEventListener('hashchange', f);
    return () => removeEventListener('hashchange', f);
  }, []);
  return [r, (x) => { location.hash = '/' + x; }];
}

/** Laufende/verfügbare Programme der Desktop-App (Browser: leer) */
function usePrograms(): ProgramState[] | null {
  const [list, setList] = useState<ProgramState[] | null>(null);
  useEffect(() => {
    if (!desktop) return;
    desktop.programs().then(setList);
    return desktop.onProgramsChanged(setList);
  }, []);
  return list;
}

const phone = matchMedia('(max-width: 720px), (max-height: 480px) and (pointer: coarse)');
const usePhone = () => useSyncExternalStore((f) => { phone.addEventListener('change', f); return () => phone.removeEventListener('change', f); }, () => phone.matches && !isDesktop);
const runs = (m: SuiteModule) => !isDesktop && (!!m.component || !!m.web);

type Avail = 'bereit' | 'läuft' | 'geplant' | 'nur-desktop';
function availability(m: SuiteModule, progs: ProgramState[] | null): Avail {
  const p = progs?.find((x) => x.id === m.id);
  if (p?.running) return 'läuft';
  if (m.web && !isDesktop) return 'bereit';
  if (m.external) return p ? 'bereit' : isDesktop ? 'geplant' : 'nur-desktop';
  if (m.desktopOnly && !isDesktop) return 'nur-desktop';
  if (m.page) return 'bereit';
  return m.component ? 'bereit' : 'geplant';
}

export function Shell() {
  const s = useSettings();
  const [route, go] = useRoute();
  useEffect(() => {
    applyTheme(s.theme);
    const mq = matchMedia('(prefers-color-scheme: dark)');
    const f = () => applyTheme(s.theme);
    mq.addEventListener('change', f);
    return () => mq.removeEventListener('change', f);
  }, [s.theme]);

  // eigenes Programmfenster (Desktop): #/app/<id> ohne Launcher-Leiste
  const standalone = route.startsWith('app/') ? MODULES.find((m) => m.id === route.slice(4)) : undefined;
  const mod = standalone || MODULES.find((m) => m.id === route);
  useEffect(() => { document.title = mod ? `${mod.title} – OpenSuite` : 'OpenSuite'; }, [mod]);

  if (standalone?.component) {
    const C = standalone.component;
    return (
      <main className="page solo">
        <Top title={standalone.title} sub={standalone.blurb}>
          {isDesktop && <button className="btn ghost sm" onClick={() => desktop!.showLauncher()} title="Launcher zeigen"><Icon name="home" />Launcher</button>}
        </Top>
        <div className="body"><Guard><Suspense fallback={<div className="empty">Wird geladen …</div>}><C /></Suspense></Guard></div>
      </main>
    );
  }

  return (
    <div className={'suite' + (s.navCollapsed ? ' collapsed' : '') + (mod?.web && runs(mod) ? ' webapp' : '')}>
      <nav className="nav">
        <div className="brand" onClick={() => go('home')} title="Bibliothek">
          <img src="./icon.svg" alt="" />
          <div><b>OpenSuite</b><small>{isDesktop ? 'Launcher' : 'Browser-Version'} {VERSION}</small></div>
        </div>
        <button className={'nl' + (route === 'home' ? ' on' : '')} onClick={() => go('home')}><Icon name="grid" /><span>Bibliothek</span></button>
        {mod && runs(mod) && <button className="nl on" onClick={() => go(mod.id)}><Icon name={mod.icon} /><span>{mod.title}</span></button>}
        <Recent go={go} />
        <div className="grow" />
        <button className={'nl' + (route === 'settings' ? ' on' : '')} onClick={() => go('settings')}><Icon name="settings" /><span>Einstellungen</span></button>
        <button className="nl fold-nav" onClick={() => setSettings({ navCollapsed: !s.navCollapsed })} title="Leiste ein-/ausklappen"><Icon name="menu" /><span>Leiste einklappen</span></button>
        <div style={{ height: 10 }} />
      </nav>
      <div className="toasts"><UpdateAsk /><AdminAsk /></div>
      <main className="page">
        {route === 'settings' ? <SettingsPage /> : mod && runs(mod) ? <ModulePage m={mod} back={() => go('home')} /> : <Library go={go} />}
      </main>
    </div>
  );
}

/** beim Start: neuere Version auf GitHub? */
function UpdateAsk() {
  const s = useSettings();
  const u = useUpd();
  const [updated, setUpdated] = useState('');
  useEffect(() => {
    if (!desktop) return;
    const last = getSettings().lastVersion;
    if (last !== VERSION) { if (last) setUpdated(VERSION); setSettings({ lastVersion: VERSION }); }
    if (getSettings().updateCheck) checkUpdate();
  }, []);
  if (updated) return (
    <div className="admin-ask card">
      <b>OpenSuite ist jetzt auf Version {updated}.</b>
      <div className="row"><button className="btn sm" onClick={() => setUpdated('')}>OK</button></div>
    </div>
  );
  const i = u.info;
  if (u.busy) return <div className="admin-ask card"><UpdateBusy /></div>;
  if (!i?.newer || u.later || i.version === s.skipVersion) return null;
  return (
    <div className="admin-ask card">
      <b>Update verfügbar: Version {i.version}</b>
      <p>Du hast {i.current}.{i.asset ? ` Download ${Math.round(i.asset.size / 1048576)} MB, danach startet OpenSuite neu. Offene Programme werden geschlossen, der Ordner „Daten“ bleibt.` : ''}</p>
      {i.notes && <details><summary>Was ist neu</summary><p className="upd-notes">{notesText(i.notes)}</p></details>}
      {u.err && <p className="bad">{u.err}</p>}
      <div className="row">
        {i.canInstall ? <button className="btn sm pri" onClick={installUpdate}>Jetzt aktualisieren</button>
          : <button className="btn sm pri" onClick={() => window.open(i.page)}>Download-Seite öffnen</button>}
        <button className="btn sm" onClick={() => setUpd({ later: true })}>Später</button>
        <button className="btn sm ghost" onClick={() => setSettings({ skipVersion: i.version || '' })}>Auslassen</button>
      </div>
    </div>
  );
}

function UpdateBusy() {
  const u = useUpd();
  if (!u.busy) return null;
  const dl = u.busy.pct >= 0 && u.busy.pct < 1;
  return (<>
    <b>{u.busy.stage}</b>
    <div className="prog"><div style={{ width: u.busy.pct >= 0 ? `${Math.max(3, u.busy.pct * 100)}%` : '100%', opacity: u.busy.pct >= 0 ? 1 : 0.4 }} /></div>
    <p>Danach kopiert ein kleines Fenster die neuen Dateien. Den Stick erst abziehen, wenn OpenSuite wieder offen ist.</p>
    {dl && <div className="row"><button className="btn sm" onClick={() => desktop!.updateCancel()}>Abbrechen</button></div>}
  </>);
}

function UpdateCard() {
  const s = useSettings();
  const u = useUpd();
  if (!desktop) return null;
  const i = u.info;
  return (
    <div className="card">
      <h3>Updates</h3>
      <label className="chk"><input type="checkbox" checked={s.updateCheck} onChange={(e) => setSettings({ updateCheck: e.target.checked })} /> Beim Start nachsehen, ob es eine neue Version gibt</label>
      <p className="muted" style={{ margin: 0, fontSize: 12.5 }}>Fragt nur GitHub nach der neuesten Versionsnummer, es werden keine Daten gesendet. Ohne Internet passiert nichts.</p>
      <div className="row">
        <button className="btn sm" disabled={u.checking || !!u.busy} onClick={() => { setUpd({ later: false }); checkUpdate(); }}>{u.checking ? 'Suche …' : 'Jetzt suchen'}</button>
        <span className="muted" style={{ fontSize: 13 }}>Installiert: {VERSION}</span>
      </div>
      {u.busy ? <UpdateBusy /> : i && !u.checking && (i.newer
        ? <div className="row"><b style={{ fontSize: 13 }}>Version {i.version} ist da.</b>
            {i.canInstall ? <button className="btn sm pri" onClick={installUpdate}>Jetzt aktualisieren</button> : <button className="btn sm" onClick={() => window.open(i.page)}>Download-Seite öffnen</button>}
            {!i.canInstall && i.asset && <small className="muted">Hier nicht automatisch möglich (Entwicklerversion oder schreibgeschützter Ordner).</small>}</div>
        : <p className="hint" style={{ margin: 0 }}>{i.reason ? `Keine Prüfung: ${i.reason}.` : `Du hast die neueste Version (${i.current}).`}</p>)}
      {u.err && <p className="bad" style={{ margin: 0 }}>{u.err}</p>}
    </div>
  );
}

/** kleine Frage unten rechts: mit Administratorrechten neu starten? */
function AdminAsk() {
  const s = useSettings();
  const [show, setShow] = useState(false);
  useEffect(() => { if (desktop && s.adminAsk) desktop.sysAdmin().then((a) => setShow(!a)); }, []);
  if (!show) return null;
  return (
    <div className="admin-ask card">
      <b>Mit Administratorrechten neu starten?</b>
      <p>Für Temperaturen, SSD-Zustand und andere geschützte Werte. Windows fragt danach nochmals nach.</p>
      <div className="row">
        <button className="btn sm pri" onClick={async () => { const ok = await desktop!.relaunchAdmin(); if (!ok) setShow(false); }}>Ja</button>
        <button className="btn sm" onClick={() => setShow(false)}>Nein</button>
        <button className="btn sm ghost" onClick={() => { setSettings({ adminAsk: false }); setShow(false); }}>Nicht mehr fragen</button>
      </div>
    </div>
  );
}

function BackupCard() {
  const [info, setInfo] = useState<{ scansMB: number; libKB: number } | null>(null);
  const [scans, setScans] = useState(false);
  const [msg, setMsg] = useState('');
  const [busy, setBusy] = useState(false);
  useEffect(() => { desktop?.backupInfo().then(setInfo); }, []);
  if (!desktop) return null;
  const err = (e: any) => String(e?.message || e).replace(/^Error invoking remote method '[^']+': (Error: )?/, '');
  return (
    <div className="card">
      <h3>Daten sichern</h3>
      <p className="muted" style={{ margin: 0, fontSize: 12.5 }}>Einstellungen, Notizen, Checklisten, Vorlagen, NAS-Zugänge (verschlüsselt) und die Leuchtenbibliothek als eine ZIP-Datei. Aufs NAS direkt: im Programm „NAS & Daten“.</p>
      <label className="chk"><input type="checkbox" checked={scans} onChange={(e) => setScans(e.target.checked)} /> 3D-Scans mitsichern {info ? `(${info.scansMB} MB)` : ''}</label>
      <div className="row">
        <button className="btn sm pri" disabled={busy} onClick={async () => { const dir = await desktop!.chooseFolder(); if (!dir) return; setBusy(true); try { const z = await desktop!.backupCreate(dumpLocalStorage(), { scans, dir }); setMsg(`Gesichert: ${z}`); } catch (e) { setMsg(err(e)); } finally { setBusy(false); } }}>In Ordner sichern …</button>
        <button className="btn sm" disabled={busy} onClick={async () => {
          const z = await desktop!.chooseFile([{ name: 'OpenSuite-Sicherung', extensions: ['zip'] }]); if (!z) return;
          if (!confirm('Die aktuellen Daten auf diesem Stick werden durch die Sicherung ersetzt. Fortfahren?')) return;
          setBusy(true); try { restoreLocalStorage(await desktop!.backupRestore(z)); setMsg('Wiederhergestellt. OpenSuite startet neu …'); setTimeout(() => desktop!.relaunch(), 800); } catch (e) { setMsg(err(e)); setBusy(false); }
        }}>Aus Sicherung wiederherstellen …</button>
      </div>
      {msg && <p className="hint" style={{ margin: 0 }}>{msg}</p>}
    </div>
  );
}

function UsbCard() {
  const [u, setU] = useState<Awaited<ReturnType<NonNullable<typeof desktop>['usbInfo']>> | null>(null);
  const [msg, setMsg] = useState('');
  const load = () => desktop?.usbInfo().then(setU);
  useEffect(() => { load(); }, []);
  if (!desktop || !u) return null;
  const err = (e: any) => String(e?.message || e).replace(/^Error invoking remote method '[^']+': (Error: )?/, '');
  return (
    <div className="card">
      <h3>USB-Stick</h3>
      {u.removable ? <p className="muted" style={{ margin: 0, fontSize: 12.5 }}>OpenSuite läuft vom Stick {u.drive} {u.name ? `(${u.name})` : ''}.</p>
        : <p className="muted" style={{ margin: 0, fontSize: 12.5 }}>OpenSuite läuft gerade nicht von einem USB-Stick. Diese Einstellungen gibt es, sobald du OpenSuite vom Stick startest.</p>}
      <div className="srow"><div>Stick einrichten<p>Name „OpenSuite“ und Symbol im Explorer, dazu „OpenSuite starten“ ganz oben auf dem Stick (Doppelklick).</p></div>
        <button className="btn sm" disabled={!u.removable || !u.packaged} onClick={async () => { try { await desktop!.usbSetup(); setMsg('Stick eingerichtet. Neu einstecken, dann erscheinen Name und Symbol.'); load(); } catch (e) { setMsg(err(e)); } }}>{u.autorun ? 'Erneut einrichten' : 'Einrichten'}</button>
      </div>
      <div className="srow"><div>Auf diesem PC beim Einstecken automatisch starten<p>Nur für diesen Stick (Seriennummer {u.serial || '–'}). Läuft im Benutzerkonto, ohne Administratorrechte, jederzeit abschaltbar. Auf fremden PCs startet nichts von selbst; das verhindert Windows absichtlich.</p></div>
        <label className="chk"><input type="checkbox" disabled={!u.removable} checked={u.autostart} onChange={async (e) => { try { await desktop!.usbAutostart(e.target.checked); setMsg(e.target.checked ? 'Ab jetzt startet OpenSuite auf diesem PC, sobald dieser Stick eingesteckt wird.' : 'Automatischer Start auf diesem PC ausgeschaltet.'); load(); } catch (er) { setMsg(err(er)); } }} />{u.autostart ? 'an' : 'aus'}</label>
      </div>
      {msg && <p className="hint" style={{ margin: 0 }}>{msg}</p>}
    </div>
  );
}

function Top({ title, sub, children }: { title: string; sub?: string; children?: React.ReactNode }) {
  return <header className="top"><div><h1>{title}</h1>{sub && <p>{sub}</p>}</div><div className="sp" />{children}<ThemeToggle /></header>;
}

function ThemeToggle() {
  const { theme } = useSettings();
  const dark = theme === 'dunkel' || (theme === 'system' && matchMedia('(prefers-color-scheme: dark)').matches);
  return <button className="btn ghost sm" title="Hell / Dunkel" onClick={() => setSettings({ theme: dark ? 'hell' : 'dunkel' })}><Icon name={dark ? 'sun' : 'moon'} /></button>;
}

/** Fehlermeldung statt leerem Fenster */
class Guard extends Component<{ children: ReactNode }, { error: string }> {
  state = { error: '' };
  static getDerivedStateFromError(e: unknown) { return { error: String((e as Error)?.message || e) }; }
  render() {
    if (!this.state.error) return this.props.children;
    return (
      <div className="empty">
        <p>Dieses Programm hat einen Fehler. Deine gespeicherten Daten sind nicht betroffen.</p>
        <p className="muted">{this.state.error}</p>
        <button className="btn" onClick={() => location.reload()}>Neu laden</button>
      </div>
    );
  }
}

/** Open-App im Browser */
function WebApp({ m }: { m: SuiteModule }) {
  const { theme } = useSettings();
  const mode = { system: 'system', hell: 'light', dunkel: 'dark' }[theme];
  if (localStorage.getItem(`${m.id}.theme`) !== mode) localStorage.setItem(`${m.id}.theme`, mode);
  return <iframe className="webapp-frame" title={m.title} src={`./apps/${m.id}/index.html`} allow="clipboard-write; web-share" />;
}

/** Browser: Programm in der Seite */
function ModulePage({ m, back }: { m: SuiteModule; back: () => void }) {
  if (m.web) return (<>
    <Top title={m.title}><button className="btn ghost sm" onClick={back}><Icon name="grid" />Bibliothek</button></Top>
    <WebApp m={m} key={m.id} />
  </>);
  const C = m.component!;
  return (<>
    <Top title={m.title} sub={m.blurb}><button className="btn ghost sm" onClick={back}><Icon name="grid" />Bibliothek</button></Top>
    <div className="body"><Guard><Suspense fallback={<div className="empty">Wird geladen …</div>}><C /></Suspense></Guard></div>
  </>);
}

// Bereich → Aderfarbe (L1 braun, L2 schwarz, L3 grau, N blau, PE grün-gelb)
const GKEY: Record<Group, string> = { 'Dateien': 'd', 'Planen & Bauen': 'p', 'Technik': 't', 'Alltag': 'a', '3D': 'x' };
const gcls = (g: Group) => 'g-' + GKEY[g];
const when = (iso?: string) => {
  if (!iso) return 'noch nie gestartet';
  const d = new Date(iso), now = new Date();
  const t = d.toLocaleTimeString('de-CH', { hour: '2-digit', minute: '2-digit' });
  if (d.toDateString() === now.toDateString()) return `zuletzt heute, ${t}`;
  return `zuletzt ${d.toLocaleDateString('de-CH')}, ${t}`;
};

async function startProgram(m: SuiteModule, progs: ProgramState[] | null, go: (r: string) => void) {
  const a = availability(m, progs);
  if (a === 'geplant' || a === 'nur-desktop') return;
  setSettings({ selected: m.id, launched: { ...getSettings().launched, [m.id]: new Date().toISOString() } });
  if (desktop) await desktop.launch(m.id, getSettings().theme);
  else if (m.page) window.open(m.page, '_blank');
  else go(m.id);
}

/** Seitenleiste: zuletzt gestartet */
function Recent({ go }: { go: (r: string) => void }) {
  const s = useSettings();
  const progs = usePrograms();
  const list = MODULES.filter((m) => s.launched[m.id] && ['bereit', 'läuft'].includes(availability(m, progs)))
    .sort((a, b) => s.launched[b.id].localeCompare(s.launched[a.id])).slice(0, 8);
  if (!list.length) return null;
  return (<>
    <h4>Zuletzt benutzt</h4>
    {list.map((m) => (
      <button key={m.id} className={'nl ' + gcls(m.group)} title={`${m.title} starten`} onClick={() => startProgram(m, progs, go)}>
        <div className="dot"><Icon name={m.icon} /></div><span>{m.title}</span>{availability(m, progs) === 'läuft' && <div className="run" title="läuft" />}
      </button>
    ))}
  </>);
}

const focusStill = (el: HTMLButtonElement | null) => el?.focus({ preventScroll: true });

function Library({ go }: { go: (r: string) => void }) {
  const s = useSettings();
  const progs = usePrograms();
  const [filter, setFilter] = useState<Group | 'Alle' | 'Bereit'>('Alle');
  const [q, setQ] = useState('');
  const [info, setInfo] = useState<{ portable: string | null } | null>(null);
  useEffect(() => { desktop?.info().then(setInfo); }, []);
  const [picked, setPicked] = useState(false);
  const small = usePhone();
  const [pc, setPc] = useState(false);

  // im Browser nicht mit einem Programm beginnen, das nur in der Desktop-App läuft
  const usable = (m: SuiteModule) => availability(m, progs) !== 'nur-desktop';
  const sel0 = MODULES.find((m) => m.id === s.selected) || MODULES[0];
  const sel = !isDesktop && !usable(sel0) && !picked ? MODULES.find(usable) || sel0 : sel0;
  const hidden = isDesktop ? 0 : MODULES.filter((m) => !usable(m)).length;
  const list = useMemo(() => MODULES
    .filter((m) => isDesktop || pc || availability(m, progs) !== 'nur-desktop')
    .filter((m) => filter === 'Alle' || (filter === 'Bereit' ? availability(m, progs) !== 'geplant' : m.group === filter))
    .filter((m) => !q || `${m.title} ${m.name} ${m.blurb}`.toLowerCase().includes(q.toLowerCase()))
    .sort((a, b) => Number(availability(a, progs) === 'geplant') - Number(availability(b, progs) === 'geplant')), [filter, q, progs, pc]);

  const start = (m: SuiteModule) => startProgram(m, progs, go);

  const a = availability(sel, progs);
  const ver = progs?.find((p) => p.id === sel.id)?.version;
  const ready = MODULES.filter((m) => ['bereit', 'läuft'].includes(availability(m, progs))).length;
  const recent = small && !q && filter === 'Alle' ? MODULES.filter((m) => s.launched[m.id] && availability(m, progs) === 'bereit').sort((x, y) => s.launched[y.id].localeCompare(s.launched[x.id])).slice(0, 4) : [];
  const rails = GROUPS.filter((g) => list.some((m) => m.group === g));
  const stand = a === 'geplant' ? 'In Entwicklung, kommt in einer nächsten Version' : a === 'nur-desktop' ? 'Nur in der Desktop-App (USB-Stick)' : [ver ? `Version ${ver}` : '', when(s.launched[sel.id])].filter(Boolean).join(', ');

  return (<>
    <Top title="Bibliothek" sub={isDesktop ? `${MODULES.length} Programme, ${ready} davon hier bereit${info?.portable ? ', läuft vom Stick' : ''}` : `${ready} Programme laufen hier, ${hidden} weitere in der PC-Version`} />
    <div className="body lib">
      {recent.length > 0 && <div className="quick">{recent.map((m) => <button key={m.id} className={gcls(m.group)} onClick={() => start(m)}><span className="art"><Icon name={m.icon} /></span>{m.title}</button>)}</div>}
      {!small && <section className={'plate ' + gcls(sel.group)} aria-label={`Ausgewählt: ${sel.title}`}>
        <div className="plate-head">
          <div className="pic"><Icon name={sel.icon} /></div>
          <div>
            <h2>{sel.title}</h2>
            <p className="blurb">{sel.blurb}</p>
          </div>
        </div>
        <div className="plate-act">
          {a === 'bereit' && <button className="btn play" onClick={() => start(sel)} ref={focusStill}><Icon name="play" />Starten</button>}
          {a === 'läuft' && <button className="btn play run" onClick={() => start(sel)}><Icon name="win" />Zum Fenster</button>}
          {a === 'geplant' && <button className="btn play" disabled>In Entwicklung</button>}
          {a === 'nur-desktop' && <button className="btn play" disabled>Nur in der Desktop-App</button>}
          <span className="meta">{a === 'läuft' ? 'Läuft bereits' : a === 'bereit' ? stand : ''}</span>
        </div>
        <ul className="plate-info">{(sel.features || sel.planned || []).map((f) => <li key={f}>{f}</li>)}</ul>
      </section>}

      <div className="libbar">
        <div className="chips2">
          {(isDesktop ? ['Alle', 'Bereit', ...GROUPS] as const : ['Alle', ...GROUPS] as const).map((g) => (
            <button key={g} className={(filter === g ? 'on ' : '') + (GROUPS.includes(g as Group) ? gcls(g as Group) : '')} onClick={() => setFilter(g)}>
              {GROUPS.includes(g as Group) && <i aria-hidden="true" />}{g}
            </button>
          ))}
        </div>
        <input className="search" placeholder="Programm suchen" aria-label="Programm suchen" value={q} onChange={(e) => setQ(e.target.value)} />
      </div>

      <div className="rails">
        {rails.map((g) => {
          const items = list.filter((m) => m.group === g);
          return (
            <section key={g} className={'rail ' + gcls(g)}>
              <div className="rail-head"><h3>{g}</h3><span className="wire" aria-hidden="true" /><small>{items.length === 1 ? '1 Programm' : `${items.length} Programme`}</small></div>
              <div className="covers">
                {items.map((m) => {
                  const av = availability(m, progs);
                  return (
                    <button
                      key={m.id}
                      className={'cov ' + gcls(m.group) + (m.id === sel.id && !small ? ' sel' : '') + (av === 'geplant' || av === 'nur-desktop' ? ' off' : '')}
                      onClick={() => { if (small) return void start(m); setPicked(true); setSettings({ selected: m.id }); }}
                      onDoubleClick={() => { if (!small) start(m); }}
                      title={av === 'bereit' || av === 'läuft' ? 'Doppelklick startet' : m.blurb}
                    >
                      <span className="art"><Icon name={m.icon} /></span>
                      <b>{m.title}</b>
                      <small>{m.blurb}</small>
                      <span className={'st ' + av.replace('-', '')}>{av === 'läuft' ? 'läuft' : av === 'geplant' ? 'geplant' : av === 'nur-desktop' ? 'nur Desktop' : ''}</span>
                    </button>
                  );
                })}
              </div>
            </section>
          );
        })}
        {hidden > 0 && <button className="btn pc-more" onClick={() => setPc(!pc)}>{pc ? 'PC-Programme ausblenden' : `${hidden} Programme nur für den PC zeigen`}</button>}
        {!list.length && <p className="muted">Kein Programm gefunden. Suchbegriff ändern oder Filter auf „Alle“ stellen.</p>}
      </div>
    </div>
  </>);
}

function SettingsPage() {
  const s = useSettings();
  const [info, setInfo] = useState<{ portable: string | null; dataDir: string } | null>(null);
  useEffect(() => { desktop?.info().then(setInfo); }, []);
  return (<>
    <Top title="Einstellungen" sub="Gelten für alle Programme" />
    <div className="body">
      <div className="settings">
        <div className="card">
          <h3>Darstellung</h3>
          <div className="srow"><div>Farbschema<p>„System“ folgt der Einstellung des Geräts.</p></div>
            <div className="seg">{(['system', 'hell', 'dunkel'] as const).map((t) => <button key={t} className={s.theme === t ? 'on' : ''} onClick={() => setSettings({ theme: t })}>{t[0].toUpperCase() + t.slice(1)}</button>)}</div>
          </div>
        </div>
        <div className="card">
          <h3>Speichern</h3>
          {isDesktop ? (<>
            <div className="srow"><div>Zielordner im Dateikonverter<p>{s.outDir || 'Jedes Mal fragen'}</p></div>
              <div style={{ display: 'flex', gap: 6 }}>
                <button className="btn sm" onClick={async () => { const d = await desktop!.chooseFolder(); if (d) setSettings({ outDir: d }); }}>Ordner wählen …</button>
                {s.outDir && <button className="btn sm" onClick={() => setSettings({ outDir: '' })}>Jedes Mal fragen</button>}
              </div>
            </div>
            <label className="chk"><input type="checkbox" checked={s.openAfterSave} onChange={(e) => setSettings({ openAfterSave: e.target.checked })} /> Ordner nach dem Speichern öffnen</label>
          </>) : <p className="muted" style={{ margin: 0 }}>Im Browser landen fertige Dateien im Download-Ordner des Browsers. In der Desktop-App kannst du einen festen Zielordner wählen.</p>}
        </div>
        <UsbCard />
        <BackupCard />
        <UpdateCard />
        {isDesktop && (
          <div className="card">
            <h3>Start</h3>
            <label className="chk"><input type="checkbox" checked={s.adminAsk} onChange={(e) => setSettings({ adminAsk: e.target.checked })} /> Beim Start fragen, ob mit Administratorrechten neu gestartet werden soll</label>
          </div>
        )}
        {isDesktop && info && (
          <div className="card">
            <h3>Daten</h3>
            <div className="srow"><div>{info.portable ? 'Portabel: alle Daten liegen neben OpenSuite.exe' : 'Datenordner'}<p>{info.dataDir}</p></div>
              <button className="btn sm" onClick={() => desktop!.openPath(info.dataDir)}><Icon name="folder" />Öffnen</button>
            </div>
            <p className="muted" style={{ margin: 0, fontSize: 12.5 }}>Einstellungen, Leuchtenbibliothek des Lichtplaners und Programmdaten. Den ganzen Ordner OpenSuite auf einen USB-Stick kopieren, und alles ist dabei.</p>
          </div>
        )}
        <div className="card">
          <h3>Über</h3>
          <p className="muted" style={{ margin: 0 }}>OpenSuite {VERSION} · {isDesktop ? `Desktop-App (${desktop!.version})` : 'Browser-Version'} · Lizenz GPL-3.0. Dateien werden nur auf diesem Gerät verarbeitet und nirgends hochgeladen.</p>
          {!isDesktop && <p className="muted" style={{ margin: 0, fontSize: 12.5 }}>
            Als App installieren: im Browser-Menü „Zum Startbildschirm“ (Handy) bzw. „App installieren“ (Chrome, Edge). Danach läuft OpenSuite auch ohne Internet.
            Garage und Teilelager speichern ihre Daten auf diesem Gerät. Sie lassen sich in der App als Datei sichern und am PC in derselben App wiederherstellen, und umgekehrt.
            Alle Programme (Lichtplaner, Fotos → 3D, Sprache zu Text …) gibt es in der <a href="https://github.com/4inzOoalGown/OpenSuite/releases/latest" target="_blank" rel="noreferrer">Desktop-Version für den USB-Stick</a>.
          </p>}
        </div>
      </div>
    </div>
  </>);
}

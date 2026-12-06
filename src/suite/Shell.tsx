import { Suspense, useEffect, useMemo, useState } from 'react';
import { GROUPS, MODULES, type Group, type SuiteModule } from './modules';
import { Icon } from './icons';
import { applyTheme, getSettings, setSettings, useSettings } from './settings';
import { desktop, isDesktop, type ProgramState } from './platform';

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

type Avail = 'bereit' | 'läuft' | 'geplant' | 'nur-desktop';
function availability(m: SuiteModule, progs: ProgramState[] | null): Avail {
  const p = progs?.find((x) => x.id === m.id);
  if (p?.running) return 'läuft';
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
        <Top title={standalone.title} sub={standalone.name}>
          {isDesktop && <button className="btn ghost sm" onClick={() => desktop!.showLauncher()} title="Launcher zeigen"><Icon name="home" />Launcher</button>}
        </Top>
        <div className="body"><Suspense fallback={<div className="empty">Wird geladen …</div>}><C /></Suspense></div>
      </main>
    );
  }

  return (
    <div className={'suite' + (s.navCollapsed ? ' collapsed' : '')}>
      <nav className="nav">
        <div className="brand" onClick={() => go('home')} title="Bibliothek">
          <img src="./icon.svg" alt="" />
          <div><b>OpenSuite</b><small>{isDesktop ? 'Launcher' : 'Browser'} · v0.5</small></div>
        </div>
        <button className={'nl' + (route === 'home' ? ' on' : '')} onClick={() => go('home')}><Icon name="grid" /><span>Bibliothek</span></button>
        {!isDesktop && mod?.component && <button className="nl on" onClick={() => go(mod.id)}><Icon name={mod.icon} /><span>{mod.title}</span></button>}
        <div className="grow" />
        <button className={'nl' + (route === 'settings' ? ' on' : '')} onClick={() => go('settings')}><Icon name="settings" /><span>Einstellungen</span></button>
        <button className="nl" onClick={() => setSettings({ navCollapsed: !s.navCollapsed })} title="Leiste ein-/ausklappen"><Icon name="menu" /><span>Leiste einklappen</span></button>
        <div style={{ height: 10 }} />
      </nav>
      <main className="page">
        {route === 'settings' ? <SettingsPage /> : mod?.component && !isDesktop ? <ModulePage m={mod} back={() => go('home')} /> : <Library go={go} />}
      </main>
    </div>
  );
}

function Top({ title, sub, children }: { title: string; sub?: string; children?: React.ReactNode }) {
  return <header className="top"><div><h1>{title}</h1>{sub && <p>{sub}</p>}</div><div className="sp" />{children}<ThemeToggle /></header>;
}

function ThemeToggle() {
  useSettings();
  const dark = document.documentElement.dataset.theme === 'dark';
  return <button className="btn ghost sm" title="Hell / Dunkel" onClick={() => setSettings({ theme: dark ? 'hell' : 'dunkel' })}><Icon name={dark ? 'sun' : 'moon'} /></button>;
}

/** Browser: Programm in der Seite */
function ModulePage({ m, back }: { m: SuiteModule; back: () => void }) {
  const C = m.component!;
  return (<>
    <Top title={m.title} sub={`${m.name} · ${m.blurb}`}><button className="btn ghost sm" onClick={back}><Icon name="grid" />Bibliothek</button></Top>
    <div className="body"><Suspense fallback={<div className="empty">Wird geladen …</div>}><C /></Suspense></div>
  </>);
}

const cover = (m: SuiteModule) => ({ '--h': String(m.hue) } as React.CSSProperties);
const when = (iso?: string) => {
  if (!iso) return 'noch nie gestartet';
  const d = new Date(iso), now = new Date();
  const t = d.toLocaleTimeString('de-CH', { hour: '2-digit', minute: '2-digit' });
  if (d.toDateString() === now.toDateString()) return `zuletzt heute, ${t}`;
  return `zuletzt ${d.toLocaleDateString('de-CH')}, ${t}`;
};

function Library({ go }: { go: (r: string) => void }) {
  const s = useSettings();
  const progs = usePrograms();
  const [filter, setFilter] = useState<Group | 'Alle' | 'Bereit'>('Alle');
  const [q, setQ] = useState('');
  const [info, setInfo] = useState<{ portable: string | null } | null>(null);
  useEffect(() => { desktop?.info().then(setInfo); }, []);

  const sel = MODULES.find((m) => m.id === s.selected) || MODULES[0];
  const list = useMemo(() => MODULES
    .filter((m) => filter === 'Alle' || (filter === 'Bereit' ? availability(m, progs) !== 'geplant' : m.group === filter))
    .filter((m) => !q || `${m.title} ${m.name} ${m.blurb}`.toLowerCase().includes(q.toLowerCase()))
    .sort((a, b) => Number(availability(a, progs) === 'geplant') - Number(availability(b, progs) === 'geplant')), [filter, q, progs]);

  async function start(m: SuiteModule) {
    const a = availability(m, progs);
    if (a === 'geplant' || a === 'nur-desktop') return;
    setSettings({ selected: m.id, launched: { ...getSettings().launched, [m.id]: new Date().toISOString() } });
    if (desktop) await desktop.launch(m.id);
    else if (m.page) window.open(m.page, '_blank');
    else go(m.id);
  }

  const a = availability(sel, progs);
  const ver = progs?.find((p) => p.id === sel.id)?.version;
  const ready = MODULES.filter((m) => ['bereit', 'läuft'].includes(availability(m, progs))).length;

  return (<>
    <Top title="Bibliothek" sub={`${MODULES.length} Programme · ${ready} bereit${info?.portable ? ' · portabel' : ''}`} />
    <div className="body lib">
      <section className="hero2" style={cover(sel)}>
        <div className="hero-art"><Icon name={sel.icon} /></div>
        <div className="hero-txt">
          <span className="kick">{sel.group} · {sel.name}</span>
          <h2>{sel.title}</h2>
          <p>{sel.blurb}</p>
          {(sel.features || sel.planned) && <ul>{(sel.features || sel.planned)!.slice(0, 4).map((f) => <li key={f}>{f}</li>)}</ul>}
          <div className="hero-act">
            {a === 'bereit' && <button className="btn play" onClick={() => start(sel)} autoFocus><Icon name="play" />Starten</button>}
            {a === 'läuft' && <button className="btn play run" onClick={() => start(sel)}><Icon name="win" />Läuft – zum Fenster</button>}
            {a === 'geplant' && <button className="btn play" disabled>In Entwicklung</button>}
            {a === 'nur-desktop' && <button className="btn play" disabled>Nur in der Desktop-App</button>}
            <span className="meta">
              {a === 'geplant' ? 'Kommt in einer nächsten Version' : a === 'nur-desktop' ? 'Im Browser noch nicht verfügbar' : <>{ver ? `Version ${ver} · ` : ''}{when(s.launched[sel.id])}</>}
            </span>
          </div>
        </div>
      </section>

      <div className="libbar">
        <div className="chips2">
          {(['Alle', 'Bereit', ...GROUPS] as const).map((g) => <button key={g} className={filter === g ? 'on' : ''} onClick={() => setFilter(g)}>{g}</button>)}
        </div>
        <input className="search" placeholder="Suchen …" value={q} onChange={(e) => setQ(e.target.value)} />
      </div>

      <div className="covers">
        {list.map((m) => {
          const av = availability(m, progs);
          return (
            <button
              key={m.id}
              className={'cov' + (m.id === sel.id ? ' sel' : '') + (av === 'geplant' || av === 'nur-desktop' ? ' off' : '')}
              onClick={() => setSettings({ selected: m.id })}
              onDoubleClick={() => start(m)}
              title={av === 'bereit' || av === 'läuft' ? 'Doppelklick startet' : m.blurb}
            >
              <div className="art" style={cover(m)}><Icon name={m.icon} /><span className={'st ' + av.replace('-', '')}>{av === 'bereit' ? 'Bereit' : av === 'läuft' ? 'Läuft' : av === 'geplant' ? 'Geplant' : 'Desktop'}</span></div>
              <b>{m.title}</b>
              <small>{m.name}</small>
            </button>
          );
        })}
        {!list.length && <p className="muted">Nichts gefunden.</p>}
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
          <div className="srow"><div>Farbschema<p>„System“ folgt der Windows-Einstellung.</p></div>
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
          <p className="muted" style={{ margin: 0 }}>OpenSuite 0.5 · {isDesktop ? `Desktop-App (${desktop!.version})` : 'Browser-Version'} · Lizenz GPL-3.0. Dateien werden nur auf diesem Gerät verarbeitet und nirgends hochgeladen.</p>
        </div>
      </div>
    </div>
  </>);
}

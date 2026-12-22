import { Fragment, useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { api, parseError, type Change, type Info, type Snapshot } from './api';
import { AppCtx, type Ctx, type ExportAsk, type Notify } from './ctx';
import { ExportDialog, IfcDialog, NewDialog, OpenDialog, PrefsDialog, SaveAsDialog, ShortcutsDialog } from './dialogs';
import { initialLang, translate, translateError, type Key, type Lang, type Tr } from './i18n';
import { Inspector } from './inspector';
import { fmtDate, fmtNumber, index, isEditable, VIEW_GROUPS, VIEWS, type Locale, type Sel, type View } from './model';
import { PlanView } from './plan';
import { DrumsView, LabelsView, ProgressView } from './site';
import { Confirm, Icon, Toasts, useSplitter, type ConfirmSpec, type Toast } from './ui';
import { CablesView, EquipmentView, issueText, IssuesView, MaterialsView, NetworkView, PullingView, RulesView, TypesView } from './views';

type Dlg = 'new' | 'open' | 'saveas' | 'export' | 'ifc' | 'prefs' | 'keys' | null;

function applyTheme(theme: string) {
  if (theme === 'system') document.documentElement.removeAttribute('data-theme');
  else document.documentElement.setAttribute('data-theme', theme);
}

function Brand() {
  return (
    <div className="oc-brand">
      <svg viewBox="0 0 18 18" aria-hidden="true"><rect x="1.5" y="1.5" width="15" height="15" rx="3" fill="var(--ou-accent)" /><path d="M4 6.5h10M4 11.5h10" stroke="var(--ou-accent-text)" strokeWidth="1.3" /><path d="M6 4.5v9M12 4.5v9" stroke="var(--ou-accent-text)" strokeWidth="1.3" strokeDasharray="1.6 1.4" /></svg>
      OpenCable
    </div>
  );
}

const ICONS: Record<View, string> = { plan: 'route', cables: 'cable', types: 'list', equipment: 'plug', network: 'layers', pulling: 'ruler', materials: 'box', rules: 'shield', issues: 'alert', drums: 'drum', progress: 'check', labels: 'tag' };
const actKey = (l: string) => `act.${l.replace(/ /g, '_')}` as Key;

export function App() {
  const [lang, setLang] = useState<Lang>(initialLang);
  const [theme, setTheme] = useState(() => localStorage.getItem('opencable.theme') ?? 'system');
  const t = useCallback<Tr>((k, v) => translate(lang, k, v), [lang]);
  const locale: Locale = lang === 'de' ? 'de-CH' : 'en-GB';
  const tErr = useCallback((e: unknown) => translateError(lang, parseError(e), locale), [lang, locale]);
  const num = useCallback((n: number, d = 0) => fmtNumber(n, locale, d, d), [locale]);

  const [snap, setSnap] = useState<Snapshot | null>(null);
  const [loadErr, setLoadErr] = useState<string | null>(null);
  const [info, setInfo] = useState<Info | null>(null);
  const [view, setView] = useState<View>(() => (VIEWS.includes(localStorage.getItem('opencable.view') as View) ? (localStorage.getItem('opencable.view') as View) : 'plan'));
  const [sel, setSel] = useState<Sel>(null);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [confirmSpec, setConfirm] = useState<ConfirmSpec | null>(null);
  const [dlg, setDlg] = useState<Dlg>(null);
  const [ask, setAsk] = useState<ExportAsk>({});
  const [cursor, setCursor] = useState<{ x: number; y: number } | null>(null);
  const [savedAt, setSavedAt] = useState<number | null>(null);
  const [navW, navHandle] = useSplitter(184, 140, 320, 'before', 'opencable.navWidth');
  const [insW, insHandle] = useSplitter(Math.round(Math.min(420, Math.max(320, window.innerWidth * 0.24))), 260, 720, 'after', 'opencable.inspectorWidth');
  const searchRef = useRef<HTMLInputElement>(null);

  const toast = useCallback<Notify>((kind, title, text) => {
    const id = Date.now() + Math.random();
    setToasts((l) => [...l.slice(-2), { id, kind, title, text }]);
    setTimeout(() => setToasts((l) => l.filter((y) => y.id !== id)), kind === 'error' ? 9000 : 4500);
  }, []);
  const fail = useCallback((e: unknown) => toast('error', t('failed'), tErr(e)), [t, tErr, toast]);

  const reload = useCallback(async () => {
    try { setSnap(await api.snapshot()); setLoadErr(null); } catch (e) { setLoadErr(tErr(e)); }
  }, [tErr]);
  const reloadInfo = useCallback(() => api.info().then(setInfo, () => undefined), []);

  useEffect(() => { void reload(); void reloadInfo(); }, []);
  useEffect(() => { applyTheme(theme); localStorage.setItem('opencable.theme', theme); }, [theme]);
  useEffect(() => { document.documentElement.lang = lang === 'de' ? 'de-CH' : 'en-GB'; localStorage.setItem('opencable.lang', lang); }, [lang]);
  useEffect(() => { localStorage.setItem('opencable.view', view); }, [view]);
  useEffect(() => { if (snap) document.title = `${snap.dirty ? '• ' : ''}${snap.project.name} – OpenCable`; }, [snap?.dirty, snap?.project.name]);

  const run = useCallback(async <T,>(p: Promise<Change<T>>, done?: string): Promise<Change<T> | null> => {
    try {
      const r = await p;
      await reload();
      if (done) toast('ok', done);
      return r;
    } catch (e) { fail(e); await reload(); return null; }
  }, [reload, toast, fail]);

  const go = useCallback((v: View, s?: Sel) => { setView(v); if (s !== undefined) setSel(s); }, []);

  const ix = useMemo(() => (snap ? index(snap.project, snap.analysis) : null), [snap]);

  const save = useCallback(async () => {
    if (!snap) return;
    if (!snap.path) { setDlg('saveas'); return; }
    try {
      const r = await api.save();
      setSavedAt(Date.now());
      toast('ok', t('savedTo', { p: r.path }), r.backup ? t('backupKept', { p: r.backup }) : undefined);
      await reload();
      void reloadInfo();
    } catch (e) { fail(e); }
  }, [snap, toast, t, reload, reloadInfo, fail]);

  const undoRedo = useCallback(async (redo: boolean) => {
    try {
      const r = redo ? await api.redo() : await api.undo();
      await reload();
      toast('info', t(redo ? 'redone' : 'undone', { a: translateAct(t, r.label) }));
    } catch (e) {
      if (parseError(e).code === 'nothing_to_undo') toast('info', t(redo ? 'nothingToRedo' : 'nothingToUndo'));
      else fail(e);
    }
  }, [reload, toast, t, fail]);

  useEffect(() => {
    const h = (e: KeyboardEvent) => {
      if (document.querySelector('dialog[open]')) return;
      const mod = e.ctrlKey || e.metaKey;
      const k = e.key.toLowerCase();
      if (mod && !e.altKey) {
        if (k === 'n') { e.preventDefault(); setDlg('new'); }
        else if (k === 'o') { e.preventDefault(); setDlg('open'); }
        else if (k === 's' && e.shiftKey) { e.preventDefault(); setDlg('saveas'); }
        else if (k === 's') { e.preventDefault(); void save(); }
        else if (k === 'z' && !e.shiftKey) { if (isEditable(document.activeElement)) return; e.preventDefault(); void undoRedo(false); }
        else if (k === 'y' || (k === 'z' && e.shiftKey)) { if (isEditable(document.activeElement)) return; e.preventDefault(); void undoRedo(true); }
        else if (k === 'f') { e.preventDefault(); setView('cables'); setTimeout(() => searchRef.current?.focus(), 0); }
        else if (k === 'e') { e.preventDefault(); setAsk({}); setDlg('export'); }
        else if (k === 'i') { e.preventDefault(); setDlg('ifc'); }
        return;
      }
      if (e.altKey && !mod && /^[1-9]$/.test(e.key)) { e.preventDefault(); setView(VIEWS[Number(e.key) - 1]); return; }
      if (e.key === 'F1') { e.preventDefault(); setDlg('keys'); }
    };
    window.addEventListener('keydown', h);
    return () => window.removeEventListener('keydown', h);
  }, [save, undoRedo]);

  if (!snap || !ix) {
    return (
      <div className="ou-app oc-app">
        <div className="ou-empty oc-loading">
          {loadErr ? <><Icon name="alert" /><b>{t('serviceDown')}</b><span>{loadErr}</span><button className="ou-btn" onClick={() => void reload()}>{t('retry')}</button></> : <><span className="ou-spinner" /><b>{t('loading')}</b></>}
        </div>
      </div>
    );
  }

  const ctx: Ctx = {
    t, lang, locale, snap, ix, sel, setSel, go, run, toast, fail, num, tErr, info,
    openExport: (x) => { setAsk(x); setDlg('export'); },
    confirm: setConfirm, issueText: (i) => issueText(t, i, num, new Map(snap.project.categories.map((x) => [x.id, x.name || x.id]))),
  };
  const p = snap.project;
  const tt = snap.analysis.totals;
  const problems = tt.no_route + tt.invalid + tt.unconnected;
  const errors = snap.analysis.issues.filter((i) => i.severity === 'error').length;
  const counts: Partial<Record<View, number>> = {
    cables: p.cables.length, types: p.cable_types.length, equipment: p.equipment.length, network: p.segments.length, issues: snap.analysis.issues.length,
  };
  if (p.drums?.length) counts.drums = p.drums.reduce((n, d) => n + d.count, 0);
  const affectedTags = snap.affected.map((id) => ix.tags.get(id) ?? id);

  let main: React.ReactNode;
  switch (view) {
    case 'plan': main = <PlanView cable={sel?.kind === 'cable' ? sel.id : null} onCursor={setCursor} />; break;
    case 'cables': main = <CablesView searchRef={searchRef} />; break;
    case 'types': main = <TypesView />; break;
    case 'equipment': main = <EquipmentView />; break;
    case 'network': main = <NetworkView />; break;
    case 'pulling': main = <PullingView />; break;
    case 'materials': main = <MaterialsView />; break;
    case 'rules': main = <RulesView />; break;
    case 'issues': main = <IssuesView />; break;
    case 'drums': main = <DrumsView />; break;
    case 'progress': main = <ProgressView />; break;
    case 'labels': main = <LabelsView />; break;
  }

  return (
    <AppCtx.Provider value={ctx}>
      <div className="ou-app oc-app">
        <div className="ou-toolbar oc-toolbar" role="toolbar" aria-label="OpenCable">
          <Brand />
          <span className="ou-sep" />
          <button className="ou-icon-btn" aria-label={t('newProject')} title={`${t('newProject')} (Ctrl+N)`} onClick={() => setDlg('new')}><Icon name="file" /></button>
          <button className="ou-icon-btn" aria-label={t('openProject')} title={`${t('openProject')} (Ctrl+O)`} onClick={() => setDlg('open')}><Icon name="folder" /></button>
          <button className="ou-icon-btn" aria-label={t('save')} title={`${t('save')} (Ctrl+S)`} onClick={() => void save()}><Icon name="save" /></button>
          <button className="ou-btn ou-ghost" title={`${t('saveAs')} (Ctrl+Shift+S)`} onClick={() => setDlg('saveas')}>{t('saveAs')}</button>
          <span className="ou-sep" />
          <button className="ou-icon-btn" aria-label={t('undo')} disabled={!snap.undo} title={snap.undo ? `${t('undoX', { a: translateAct(t, snap.undo) })} (Ctrl+Z)` : t('nothingToUndo')} onClick={() => void undoRedo(false)}><Icon name="undo" /></button>
          <button className="ou-icon-btn" aria-label={t('redo')} disabled={!snap.redo} title={snap.redo ? `${t('redoX', { a: translateAct(t, snap.redo) })} (Ctrl+Y)` : t('nothingToRedo')} onClick={() => void undoRedo(true)}><Icon name="redo" /></button>
          <span className="ou-sep" />
          <button className="ou-btn" title={`${t('importIfc')} (Ctrl+I)`} onClick={() => setDlg('ifc')}><Icon name="download" />{t('importIfc')}</button>
          <button className="ou-btn" title={`${t('export')} (Ctrl+E)`} onClick={() => { setAsk({}); setDlg('export'); }}><Icon name="open" />{t('export')}</button>
          <span className="ou-grow" />
          <span className="oc-docname" title={snap.path ?? t('notSaved')} data-testid="doc-name">{p.name}{snap.dirty && <span className="oc-dirty" aria-label={t('unsaved')} title={t('unsaved')}>●</span>}</span>
          <span className="ou-sep" />
          <button className="ou-icon-btn" aria-label={t('shortcuts')} title={`${t('shortcuts')} (F1)`} onClick={() => setDlg('keys')}><span className="oc-qm">?</span></button>
          <button className="ou-icon-btn" aria-label={t('preferences')} title={t('preferences')} onClick={() => setDlg('prefs')}><Icon name="gear" /></button>
        </div>
        <div className="ou-workspace">
          <aside className="ou-panel ou-side" style={{ flex: `0 0 ${navW}px` }}>
            <div className="ou-panel-body">
              <nav className="ou-nav" aria-label={t('navigation')}>
                {VIEW_GROUPS.map((g) => (
                  <Fragment key={g.title}>
                    <h4>{t(g.title)}</h4>
                    {g.views.map((v) => {
                      const key = VIEWS.indexOf(v) + 1;
                      return (
                        <button key={v} aria-current={view === v ? 'page' : undefined} title={key < 10 ? `Alt+${key}` : undefined} onClick={() => setView(v)} data-view={v}>
                          <Icon name={ICONS[v]} /><span className="ou-trunc">{t(`view.${v}` as Key)}</span>
                          {counts[v] != null && (v !== 'issues' || counts.issues) ? <span className={`ou-count${v === 'issues' && errors ? ' oc-count-err' : ''}`}>{num(counts[v]!)}</span> : null}
                        </button>
                      );
                    })}
                  </Fragment>
                ))}
              </nav>
            </div>
          </aside>
          <div {...navHandle} aria-label={t('resizeNav')} />
          <main className="ou-panel oc-main" data-view={view}>
            {main}
            <Toasts items={toasts} dismiss={(id) => setToasts((l) => l.filter((x) => x.id !== id))} closeLabel={t('close')} />
          </main>
          <div {...insHandle} aria-label={t('resizeInspector')} />
          <Inspector width={insW} />
        </div>
        <footer className="ou-statusbar oc-statusbar">
          <span data-testid="sb-cables">{t('sb.cables', { n: num(tt.cables), r: num(tt.routed + tt.locked) })}</span>
          {problems > 0 && <button className="oc-sb-link oc-sb-err" onClick={() => setView('issues')}>{t('sb.problems', { n: num(problems) })}</button>}
          {tt.segments_over > 0 && <button className="oc-sb-link oc-sb-err" onClick={() => setView('issues')}>{t('sb.over', { n: num(tt.segments_over) })}</button>}
          {tt.separation > 0 && <button className="oc-sb-link oc-sb-err" onClick={() => setView('issues')} data-testid="sb-separation">{t('sb.separation', { n: num(tt.separation) })}</button>}
          {tt.segments_warn > 0 && <span className="oc-sb-warn">{t('sb.warn', { n: num(tt.segments_warn) })}</span>}
          <span>{t('sb.length', { c: num(tt.cable_length_m, 1), t: num(tt.tray_length_m, 1) })}</span>
          {snap.affected.length > 0 && <span title={affectedTags.join(', ')} data-testid="sb-affected">{t('sb.affected', { n: num(snap.affected.length) })}</span>}
          <span className="ou-grow" />
          {view === 'plan' && cursor && <span className="oc-sb-cursor">x {num(cursor.x, 2)} · y {num(cursor.y, 2)} m</span>}
          <span title={t('sb.analysisHint')}>{t('sb.analysis', { ms: num(snap.analysis.ms, 1) })}</span>
          <span className="oc-sb-path" title={snap.path ?? ''}><bdi dir="ltr">{snap.path ?? t('notSaved')}</bdi></span>
          {savedAt && <span>{t('sb.saved', { d: fmtDate(savedAt, locale) })}</span>}
        </footer>
        {dlg === 'new' && <NewDialog onClose={() => setDlg(null)} onDone={(sample) => { setDlg(null); setSel(null); setSavedAt(null); void reload(); toast('ok', t(sample ? 'sampleCreated' : 'projectCreated')); }} />}
        {dlg === 'open' && <OpenDialog onClose={() => setDlg(null)} onDone={(path) => { setDlg(null); setSel(null); setSavedAt(null); void reload(); void reloadInfo(); toast('ok', t('opened', { p: path })); }} />}
        {dlg === 'saveas' && <SaveAsDialog onClose={() => setDlg(null)} onDone={(path, backup) => { setDlg(null); setSavedAt(Date.now()); void reload(); void reloadInfo(); toast('ok', t('savedTo', { p: path }), backup ? t('backupKept', { p: backup }) : undefined); }} />}
        {dlg === 'export' && <ExportDialog ask={ask} onClose={() => setDlg(null)} onDone={(r) => {
          setDlg(null);
          toast('ok', t('exported', { p: r.path }), t('bytesWritten', { n: num(r.bytes) }));
          if (r.shortened) toast('warn', t('lab.shortened', { n: num(r.shortened) }));
          if (r.replaced) toast('warn', t('lab.replaced', { n: num(r.replaced) }));
        }} />}
        {dlg === 'ifc' && <IfcDialog onClose={() => setDlg(null)} onDone={(m) => { setDlg(null); void reload(); toast('ok', t('ifcImported'), m); setView('network'); }} />}
        {dlg === 'prefs' && <PrefsDialog lang={lang} setLang={setLang} theme={theme} setTheme={setTheme} onClose={() => setDlg(null)} />}
        {dlg === 'keys' && <ShortcutsDialog onClose={() => setDlg(null)} />}
        <Confirm spec={confirmSpec} cancelLabel={t('cancel')} onClose={() => setConfirm(null)} />
      </div>
    </AppCtx.Provider>
  );
}

function translateAct(t: Tr, label: string) {
  const k = actKey(label);
  const s = t(k);
  return s === k ? label : s;
}

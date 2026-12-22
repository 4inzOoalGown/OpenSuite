import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { api, isDesktop, type Catalog, type Comparison, type Entry, type Lang, type Outcome, type Project, type ProjectList } from './api';
import { ComparePane } from './Compare';
import { InputForm } from './Form';
import { initialLang, translate, type Key } from './i18n';
import {
  cmpSnapshot, emptyValues, exampleValues, fieldErrors, filterCatalog, flatCalcs, formatBytes, formatDate, formatDateTime, isEmpty, joinPath, mergeValues, openedComparison, safeFileName, shortcut, snapshot,
  type Action, type CmpDraft, type Form,
} from './model';
import { ResultPane } from './Result';
import { WhatIfPane } from './WhatIf';
import { Confirm, Icon, Toasts, useSplitter, type ConfirmSpec, type Toast } from './ui';

type Tr = (k: Key, v?: Record<string, string | number>) => string;
interface Cur { form: Form; saved: string | null }
type Tab = 'steps' | 'whatif' | 'compare';
const TABS: [Tab, Key][] = [['steps', 'tabSteps'], ['whatif', 'tabWhatIf'], ['compare', 'tabCompare']];
type Dialog =
  | { kind: 'settings' }
  | { kind: 'help' }
  | { kind: 'export' }
  | { kind: 'prompt'; title: string; label: string; value: string; action: string; run: (v: string) => void };

const errText = (e: unknown) => String((e as Error)?.message ?? e);

function applyTheme(theme: string) {
  if (theme === 'system') document.documentElement.removeAttribute('data-theme');
  else document.documentElement.setAttribute('data-theme', theme);
}

const LI: Record<string, React.ReactNode> = {
  save: <><path d="M2.5 2.5h9l2 2v9h-11z" /><path d="M5 2.5v3.5h5V2.5M5 13.5V9.5h6v4" /></>,
  pdf: <><path d="M3.5 1.5h6l3 3v10h-9z" /><path d="M9.5 1.5v3h3M5.5 8.5h5M5.5 11h3.5" /></>,
  panel: <><rect x="1.5" y="2.5" width="13" height="11" /><path d="M10 2.5v11" /></>,
  help: <><circle cx="8" cy="8" r="6" /><path d="M6.3 6.3a1.8 1.8 0 1 1 2.4 1.7c-.5.2-.7.6-.7 1.1v.4M8 11.5v.1" /></>,
  example: <><path d="M6 1.5h4M6.5 1.5v4L2.8 12.6a1.2 1.2 0 0 0 1 1.9h8.4a1.2 1.2 0 0 0 1-1.9L9.5 5.5v-4" /><path d="M4.5 10h7" /></>,
  edit: <><path d="M10.5 2.5l3 3-8 8h-3v-3z" /></>,
};

function LIcon({ name }: { name: string }) {
  return <svg className="ou-icon" viewBox="0 0 16 16" aria-hidden="true">{LI[name]}</svg>;
}

function Brand() {
  return (
    <div className="oc-brand">
      <svg viewBox="0 0 18 18" aria-hidden="true"><rect x="1.5" y="1.5" width="15" height="15" rx="3" fill="var(--ou-accent)" /><path d="M5 5.5h8M5 9h3M10 9h3M5 12.5h3M10 12.5h3" stroke="var(--ou-accent-text)" strokeWidth="1.4" strokeLinecap="round" /></svg>
      OpenCalc
    </div>
  );
}

function Prompt({ d, t, close }: { d: Extract<Dialog, { kind: 'prompt' }>; t: Tr; close: () => void }) {
  const [v, setV] = useState(d.value);
  return (
    <dialog className="ou-dialog oc-prompt" ref={(el) => { if (el && !el.open) el.showModal(); }} onClose={close} aria-labelledby="prompt-title">
      <form method="dialog" onSubmit={(e) => { e.preventDefault(); if (v.trim()) { d.run(v.trim()); close(); } }}>
        <header id="prompt-title">{d.title}</header>
        <div className="ou-dialog-body">
          <label className="ou-field"><span className="ou-label">{d.label}</span>
            <input className="ou-input" autoFocus value={v} maxLength={200} onChange={(e) => setV(e.target.value)} /></label>
        </div>
        <footer>
          <button type="button" className="ou-btn" onClick={close}>{t('cancel')}</button>
          <button type="submit" className="ou-btn ou-primary" disabled={!v.trim()}>{d.action}</button>
        </footer>
      </form>
    </dialog>
  );
}

const SHORTCUTS: [string, Key][] = [
  ['Ctrl+K, /', 'sc.search'], ['Alt+↑ / Alt+↓', 'sc.prevnext'], ['Ctrl+S', 'sc.save'], ['Ctrl+Shift+S', 'sc.saveAs'], ['Ctrl+D', 'sc.duplicate'],
  ['Ctrl+E', 'sc.export'], ['Ctrl+Shift+E', 'sc.example'], ['Ctrl+Alt+N', 'sc.newProject'], ['Ctrl+Shift+B', 'sc.toggleProject'], ['Ctrl+,', 'sc.settings'], ['F1', 'sc.help'],
];

function ExportDialog({ t, lang, digits, project, entry, comparison, dirty, fail, toast, ask, close }: {
  t: Tr; lang: Lang; digits: number; project: Project; entry: Entry | null; comparison: Comparison | null; dirty: boolean;
  fail: (e: unknown) => void; toast: (x: Omit<Toast, 'id'>) => void; ask: (c: ConfirmSpec) => void; close: () => void;
}) {
  const [scope, setScope] = useState<'project' | 'entry' | 'comparison'>(comparison ? 'comparison' : entry ? 'entry' : 'project');
  const [plang, setPlang] = useState<Lang>(lang);
  const [dir, setDir] = useState<string | null>(null);
  const [path, setPath] = useState('');
  const [busy, setBusy] = useState(false);
  const part = scope === 'entry' ? entry : scope === 'comparison' ? comparison : null;
  const name = `${safeFileName(part ? `${project.name} - ${part.name}` : project.name)}.pdf`;
  useEffect(() => { api.exportDir().then((d) => setDir(d ?? ''), () => setDir('')); }, []);
  useEffect(() => { if (dir !== null) setPath(joinPath(dir, name)); }, [dir, name]);
  const run = async (overwrite = false) => {
    setBusy(true);
    try {
      const r = await api.exportPdf({ project: project.id, entry: scope === 'entry' ? entry?.id : null, comparison: scope === 'comparison' ? comparison?.id : null, path, lang: plang, digits, overwrite });
      toast({ kind: 'ok', title: t('exported'), text: t('exportedText', { path: r.path, pages: r.pages, size: formatBytes(r.bytes, lang) }) });
      close();
    } catch (e) {
      const m = errText(e);
      if (m.startsWith('exists:') && !overwrite) ask({ title: t('overwriteTitle'), body: t('overwriteBody', { path }), action: t('replace'), run: () => void run(true) });
      else fail(e);
    } finally { setBusy(false); }
  };
  const browse = async () => {
    try { const p = await api.pickPdf(name, dir); if (p) setPath(p); } catch { toast({ kind: 'info', title: t('desktopOnly') }); }
  };
  return (
    <dialog className="ou-dialog oc-export" ref={(el) => { if (el && !el.open) el.showModal(); }} onClose={close} aria-labelledby="export-title">
      <header id="export-title">{t('exportTitle')}</header>
      <div className="ou-dialog-body">
        <fieldset className="oc-scope">
          <legend className="ou-label">{t('scope')}</legend>
          <label className="ou-check"><input type="radio" name="scope" checked={scope === 'project'} onChange={() => setScope('project')} />{t('scopeProject', { n: project.entries.length })}</label>
          <label className="ou-check"><input type="radio" name="scope" disabled={!entry} checked={scope === 'entry'} onChange={() => setScope('entry')} />{t('scopeEntry')}{entry ? `: ${entry.name}` : ''}</label>
          {comparison && <label className="ou-check"><input type="radio" name="scope" checked={scope === 'comparison'} onChange={() => setScope('comparison')} />{t('scopeComparison')}: {comparison.name}</label>}
        </fieldset>
        <div className="ou-setting"><div>{t('exportLang')}</div>
          <select className="ou-select" aria-label={t('exportLang')} value={plang} onChange={(e) => setPlang(e.target.value as Lang)}><option value="en">English</option><option value="de">Deutsch</option></select></div>
        <label className="ou-field"><span className="ou-label">{t('file')}</span>
          <span className="oc-path-row">
            <input className="ou-input ou-mono oc-export-path" aria-label={t('file')} value={path} spellCheck={false} onChange={(e) => setPath(e.target.value)} />
            {isDesktop() && <button type="button" className="ou-btn" onClick={() => void browse()}><Icon name="folder" />{t('browse')}</button>}
          </span>
        </label>
        {dirty && <p className="ou-inline-msg ou-warn oc-unsaved-note"><Icon name="alert" />{t('exportUnsaved')}</p>}
      </div>
      <footer>
        <button className="ou-btn" onClick={close}>{t('cancel')}</button>
        <button className="ou-btn ou-primary oc-do-export" disabled={busy || !path.trim()} onClick={() => void run()}><LIcon name="pdf" />{t('export')}</button>
      </footer>
    </dialog>
  );
}

export function App() {
  const [lang, setLang] = useState<Lang>(initialLang);
  const [theme, setTheme] = useState(() => localStorage.getItem('opencalc.theme') ?? 'system');
  const [digits, setDigits] = useState(() => Math.min(8, Math.max(2, Number(localStorage.getItem('opencalc.digits')) || 4)));
  const t = useCallback<Tr>((k, v) => translate(lang, k, v), [lang]);
  const [catalog, setCatalog] = useState<Catalog | null>(null);
  const [query, setQuery] = useState('');
  const [cur, setCur] = useState<Cur>(() => ({ form: { calc: localStorage.getItem('opencalc.calc') || 'ohm', mode: '', values: {}, name: '', notes: '', entryId: null }, saved: null }));
  const drafts = useRef<Record<string, Cur>>({});
  const [outcome, setOutcome] = useState<Outcome | null>(null);
  const [plist, setPlist] = useState<ProjectList>({ projects: [], broken: [] });
  const [project, setProject] = useState<Project | null>(null);
  const [pnotes, setPnotes] = useState('');
  const projectOps = useRef<Promise<unknown>>(Promise.resolve());
  const inOrder = <T,>(fn: () => Promise<T>): Promise<T> => {
    const p = projectOps.current.then(fn, fn);
    projectOps.current = p.catch(() => undefined);
    return p;
  };
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [dialog, setDialog] = useState<Dialog | null>(null);
  const [confirm, setConfirm] = useState<ConfirmSpec | null>(null);
  const [menu, setMenu] = useState<{ x: number; y: number; entry?: Entry; comparison?: Comparison } | null>(null);
  const [tab, setTab] = useState<Tab>('steps');
  const [cmps, setCmps] = useState<Record<string, CmpDraft>>({});
  const [showProject, setShowProject] = useState(() => localStorage.getItem('opencalc.projectPanel') !== '0');
  const [catW, catHandle] = useSplitter(230, 180, 420, 'before', 'opencalc.catalogWidth');
  const [formW, formHandle] = useSplitter(Math.round(Math.min(420, Math.max(330, window.innerWidth * 0.22))), 300, 640, 'before', 'opencalc.formWidth');
  const [projW, projHandle] = useSplitter(Math.round(Math.min(420, Math.max(300, window.innerWidth * 0.2))), 220, 640, 'after', 'opencalc.projectWidth');
  const searchRef = useRef<HTMLInputElement>(null);
  const seq = useRef(0);

  const form = cur.form;
  const allCalcs = useMemo(() => (catalog ? flatCalcs(catalog.groups) : []), [catalog]);
  const def = allCalcs.find((c) => c.id === form.calc);
  const groups = useMemo(() => (catalog ? filterCatalog(catalog, query) : []), [catalog, query]);
  const shown = useMemo(() => flatCalcs(groups), [groups]);
  const errs = useMemo(() => fieldErrors(outcome && outcome.calc === form.calc ? outcome : null), [outcome, form.calc]);
  const empty = def ? isEmpty(def, form.mode, form.values) : true;
  const entry = project?.entries.find((e) => e.id === form.entryId) ?? null;
  const dirty = def ? (cur.saved === null ? !empty || !!form.name.trim() || !!form.notes.trim() : snapshot(form, def) !== cur.saved) : false;

  const comparisons = project?.comparisons ?? [];
  const cmp = useMemo<CmpDraft | null>(() => {
    if (!def || !form.mode) return null;
    return cmps[def.id] ?? {
      id: null, calc: def.id, mode: form.mode, name: '', notes: '', saved: null,
      variants: [1, 2].map((n) => ({ name: t('variantN', { n }), values: form.values })),
    };
  }, [cmps, def, form.mode, form.values, t]);
  const cmpDirty = (c: CmpDraft | undefined | null) => !!c && !!cmps[c.calc] && cmpSnapshot(c) !== c.saved;
  const savedCmp = comparisons.find((c) => c.id === cmp?.id) ?? null;
  const comparing = tab === 'compare';
  const exportable = !!project && project.entries.length + comparisons.length > 0;

  const toast = useCallback((x: Omit<Toast, 'id'>) => {
    const id = Date.now() + Math.random();
    setToasts((l) => [...l.slice(-2), { ...x, id }]);
    setTimeout(() => setToasts((l) => l.filter((y) => y.id !== id)), x.kind === 'error' ? 9000 : 5000);
  }, []);
  const fail = useCallback((e: unknown) => toast({ kind: 'error', title: t('failed'), text: errText(e) }), [t, toast]);

  const setForm = useCallback((f: (x: Form) => Form) => setCur((c) => ({ ...c, form: f(c.form) })), []);

  useEffect(() => { applyTheme(theme); localStorage.setItem('opencalc.theme', theme); }, [theme]);
  useEffect(() => { document.documentElement.lang = lang; localStorage.setItem('opencalc.lang', lang); }, [lang]);
  useEffect(() => { localStorage.setItem('opencalc.digits', String(digits)); }, [digits]);
  useEffect(() => { localStorage.setItem('opencalc.projectPanel', showProject ? '1' : '0'); }, [showProject]);
  useEffect(() => { localStorage.setItem('opencalc.calc', form.calc); }, [form.calc]);
  useEffect(() => { api.catalog(lang).then(setCatalog, fail); }, [lang, fail]);

  useEffect(() => {
    if (!def || form.mode) return;
    setCur({ form: { ...form, mode: def.modes[0].id, values: emptyValues(def) }, saved: null });
  }, [def, form]);

  useEffect(() => {
    if (!def || !form.mode) return;
    const n = ++seq.current;
    const h = setTimeout(() => {
      api.calculate(form.calc, form.mode, form.values, lang, digits).then((o) => { if (n === seq.current) setOutcome(o); }, (e) => { if (n === seq.current) fail(e); });
    }, 90);
    return () => clearTimeout(h);
  }, [def, form.calc, form.mode, form.values, lang, digits, fail]);

  const refreshProjects = useCallback(async () => {
    try { const l = await api.projects(); setPlist(l); return l; } catch (e) { fail(e); return null; }
  }, [fail]);

  const loadProject = useCallback(async (id: string | null) => {
    if (!id) { setProject(null); setPnotes(''); localStorage.removeItem('opencalc.project'); return; }
    try { const p = await api.getProject(id); setProject(p); setPnotes(p.notes); localStorage.setItem('opencalc.project', p.id); } catch (e) { fail(e); setProject(null); }
  }, [fail]);

  useEffect(() => {
    void refreshProjects().then((l) => {
      const want = localStorage.getItem('opencalc.project');
      if (l && want && l.projects.some((p) => p.id === want)) void loadProject(want);
    });
  }, []);

  const guard = (go: () => void) => {
    if (!dirty) { go(); return; }
    setConfirm({ title: t('discardTitle'), body: t('discardBody'), action: t('discard'), danger: true, run: go });
  };

  const switchCalc = (id: string) => {
    if (id === form.calc || !catalog) return;
    drafts.current[form.calc] = cur;
    const d = drafts.current[id];
    setCur(d ?? { form: { calc: id, mode: '', values: {}, name: '', notes: '', entryId: null }, saved: null });
    setOutcome(null);
  };

  const openEntry = (e: Entry) => {
    const d = allCalcs.find((c) => c.id === e.calc);
    if (!d) { fail(`unknown calculation ${e.calc}`); return; }
    const go = () => {
      setTab('steps');
      const f: Form = { calc: e.calc, mode: d.modes.some((m) => m.id === e.mode) ? e.mode : d.modes[0].id, values: mergeValues(d, e.inputs), name: e.name, notes: e.notes, entryId: e.id };
      const next = { form: f, saved: snapshot(f, d) };
      drafts.current[form.calc] = cur;
      drafts.current[e.calc] = next;
      setCur(next);
      setOutcome(null);
    };
    if (e.id === form.entryId) { setTab('steps'); return; }
    guard(go);
  };

  const newProject = (then?: (p: Project) => void) => {
    setDialog({
      kind: 'prompt', title: t('newProject'), label: t('projectName'), value: '', action: t('create'),
      run: async (name) => {
        try { const p = await api.createProject(name); setProject(p); setPnotes(''); localStorage.setItem('opencalc.project', p.id); await refreshProjects(); then?.(p); } catch (e) { fail(e); }
      },
    });
  };

  const save = async (asNew = false, target?: Project) => {
    if (!def) return;
    const p = target ?? project;
    if (!p) { newProject((np) => void save(asNew, np)); return; }
    const name = form.name.trim() || def.title;
    const inputs = Object.fromEntries(def.inputs.map((i) => [i.key, form.values[i.key]]));
    const id = !asNew && p.entries.some((e) => e.id === form.entryId) ? form.entryId : null;
    try {
      const r = await api.saveEntry(p.id, { id, name, calc: form.calc, mode: form.mode, inputs, notes: form.notes });
      setProject(r.project);
      const f = { ...form, name, entryId: r.id };
      const next = { form: f, saved: snapshot(f, def) };
      setCur(next);
      drafts.current[f.calc] = next;
      toast({ kind: 'ok', title: t('saved'), text: t('savedTo', { project: p.name }) });
      void refreshProjects();
    } catch (e) { fail(e); }
  };

  const setCmp = (c: CmpDraft) => setCmps((m) => ({ ...m, [c.calc]: c }));
  const dropCmp = (calc: string) => setCmps((m) => Object.fromEntries(Object.entries(m).filter(([k]) => k !== calc)));
  const guardCmp = (calc: string, go: () => void) => {
    if (!cmpDirty(cmps[calc])) { go(); return; }
    setConfirm({ title: t('discardTitle'), body: t('discardComparison'), action: t('discard'), danger: true, run: go });
  };

  const openComparison = (c: Comparison) => {
    const d = allCalcs.find((x) => x.id === c.calc);
    if (!d) { fail(`unknown calculation ${c.calc}`); return; }
    const show = () => { switchCalc(c.calc); setTab('compare'); };
    if (cmps[c.calc]?.id === c.id) { show(); return; }
    guardCmp(c.calc, () => { setCmp(openedComparison(d, c)); show(); });
  };

  const saveComparison = async (asNew = false, target?: Project) => {
    if (!def || !cmp) return;
    const p = target ?? project;
    if (!p) { newProject((np) => void saveComparison(asNew, np)); return; }
    const name = cmp.name.trim() || t('comparisonDefault', { name: def.title });
    const variants = cmp.variants.map((v, i) => ({ ...v, name: v.name.trim() || t('variantN', { n: i + 1 }) }));
    const id = !asNew && p.comparisons?.some((c) => c.id === cmp.id) ? cmp.id : null;
    try {
      const r = await api.saveComparison(p.id, { id, name, calc: cmp.calc, mode: cmp.mode, notes: cmp.notes, variants: variants.map((v) => ({ name: v.name, inputs: v.values })) });
      setProject(r.project);
      const next = { ...cmp, id: r.id, name, variants };
      setCmp({ ...next, saved: cmpSnapshot(next) });
      toast({ kind: 'ok', title: t('saved'), text: t('savedTo', { project: p.name }) });
    } catch (e) { fail(e); }
  };

  const deleteComparison = (c: Comparison) => {
    if (!project) return;
    setConfirm({
      title: t('deleteComparisonTitle'), body: t('deleteEntryBody', { name: c.name }), action: t('delete'), danger: true,
      run: async () => {
        try {
          setProject(await api.deleteComparison(project.id, c.id));
          const open = cmps[c.calc];
          if (open?.id === c.id) setCmp({ ...open, id: null, saved: null });
        } catch (err) { fail(err); }
      },
    });
  };

  const duplicateEntry = async (e: Entry | null = entry) => {
    if (!project || !e) return;
    try {
      const r = await api.duplicateEntry(project.id, e.id, t('copyOf', { name: e.name }));
      setProject(r.project);
      const ne = r.project.entries.find((x) => x.id === r.id);
      if (ne) {
        const d = allCalcs.find((c) => c.id === ne.calc);
        if (d) {
          const f: Form = { calc: ne.calc, mode: ne.mode || d.modes[0].id, values: mergeValues(d, ne.inputs), name: ne.name, notes: ne.notes, entryId: ne.id };
          const next = { form: f, saved: snapshot(f, d) };
          drafts.current[form.calc] = cur;
          drafts.current[f.calc] = next;
          setCur(next);
        }
      }
      void refreshProjects();
    } catch (err) { fail(err); }
  };

  const deleteEntry = (e: Entry) => {
    if (!project) return;
    setConfirm({
      title: t('deleteEntryTitle'), body: t('deleteEntryBody', { name: e.name }), action: t('delete'), danger: true,
      run: async () => {
        try {
          const p = await api.deleteEntry(project.id, e.id);
          setProject(p);
          if (form.entryId === e.id) setCur((c) => ({ form: { ...c.form, entryId: null }, saved: null }));
          void refreshProjects();
        } catch (err) { fail(err); }
      },
    });
  };

  const renameProject = () => {
    if (!project) return;
    setDialog({ kind: 'prompt', title: t('renameProject'), label: t('projectName'), value: project.name, action: t('ok'),
      run: async (name) => { try { setProject(await inOrder(() => api.updateProject(project.id, { name }))); void refreshProjects(); } catch (e) { fail(e); } } });
  };

  const duplicateProject = () => {
    if (!project) return;
    setDialog({ kind: 'prompt', title: t('duplicateProject'), label: t('projectName'), value: t('copyOf', { name: project.name }), action: t('duplicate'),
      run: async (name) => { try { const p = await inOrder(() => api.duplicateProject(project.id, name)); await refreshProjects(); await loadProject(p.id); } catch (e) { fail(e); } } });
  };

  const deleteProject = () => {
    if (!project) return;
    setConfirm({ title: t('deleteProjectTitle'), body: t('deleteProjectBody', { name: project.name, n: project.entries.length }), action: t('delete'), danger: true,
      run: async () => {
        try {
          await api.deleteProject(project.id);
          setProject(null); setPnotes(''); localStorage.removeItem('opencalc.project');
          setCur((c) => ({ form: { ...c.form, entryId: null }, saved: null }));
          await refreshProjects();
        } catch (e) { fail(e); }
      } });
  };

  const saveProjectNotes = async () => {
    if (!project || pnotes === project.notes) return;
    try { setProject(await inOrder(() => api.updateProject(project.id, { notes: pnotes }))); } catch (e) { fail(e); }
  };

  const step = (d: number) => {
    if (!shown.length) return;
    const i = shown.findIndex((c) => c.id === form.calc);
    const n = shown[(i + d + shown.length) % shown.length];
    if (n) switchCalc(n.id);
  };

  const fillExample = () => def && setForm((f) => ({ ...f, values: exampleValues(def, f.values) }));
  const clearValues = () => def && setForm((f) => ({ ...f, values: emptyValues(def) }));

  const act = (a: Action) => {
    switch (a) {
      case 'search': searchRef.current?.focus(); searchRef.current?.select(); break;
      case 'save': void (comparing ? saveComparison() : save()); break;
      case 'saveAs': void (comparing ? saveComparison(true) : save(true)); break;
      case 'export': if (exportable) setDialog({ kind: 'export' }); else toast({ kind: 'info', title: t('exportNeedsProject') }); break;
      case 'duplicate': if (!comparing) void duplicateEntry(); break;
      case 'newProject': newProject(); break;
      case 'prev': step(-1); break;
      case 'next': step(1); break;
      case 'example': if (!comparing) fillExample(); break;
      case 'help': setDialog({ kind: 'help' }); break;
      case 'settings': setDialog({ kind: 'settings' }); break;
      case 'toggleProject': setShowProject((s) => !s); break;
    }
  };
  const actRef = useRef(act);
  actRef.current = act;

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (document.querySelector('dialog[open]')) return;
      const el = e.target as HTMLElement | null;
      const typing = !!el && (el.tagName === 'INPUT' || el.tagName === 'TEXTAREA' || el.tagName === 'SELECT' || el.isContentEditable);
      const a = shortcut(e, typing);
      if (a) { e.preventDefault(); actRef.current(a); }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);

  useEffect(() => {
    if (!menu) return;
    const close = () => setMenu(null);
    const onKey = (e: KeyboardEvent) => { if (e.key === 'Escape') close(); };
    window.addEventListener('click', close);
    window.addEventListener('keydown', onKey);
    return () => { window.removeEventListener('click', close); window.removeEventListener('keydown', onKey); };
  }, [menu]);

  const onSearchKey = (e: React.KeyboardEvent) => {
    if (e.key === 'Enter' && shown[0]) { e.preventDefault(); switchCalc(shown[0].id); }
    if (e.key === 'ArrowDown') { e.preventDefault(); (document.querySelector('.oc-catalog button[data-calc]') as HTMLElement | null)?.focus(); }
    if (e.key === 'Escape') setQuery('');
  };
  const onNavKey = (e: React.KeyboardEvent) => {
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
    e.preventDefault();
    const btns = [...document.querySelectorAll<HTMLElement>('.oc-catalog button[data-calc]')];
    const i = btns.indexOf(document.activeElement as HTMLElement);
    if (e.key === 'ArrowUp' && i <= 0) { searchRef.current?.focus(); return; }
    btns[Math.max(0, Math.min(btns.length - 1, i + (e.key === 'ArrowDown' ? 1 : -1)))]?.focus();
  };

  const onTabKey = (e: React.KeyboardEvent) => {
    const d = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0;
    if (!d) return;
    e.preventDefault();
    const n = TABS[(TABS.findIndex(([id]) => id === tab) + d + TABS.length) % TABS.length][0];
    setTab(n);
    (e.currentTarget.querySelector(`[data-tab="${n}"]`) as HTMLElement | null)?.focus();
  };

  const calcTitle = (id: string) => allCalcs.find((c) => c.id === id)?.title ?? id;
  const cmpText = cmp && savedCmp ? (cmpDirty(cmp) ? t('unsaved') : t('saved')) : cmpDirty(cmp) ? t('notSaved') : '';
  const stateText = !def ? '' : comparing ? cmpText : entry ? (dirty ? t('unsaved') : t('saved')) : dirty ? t('notSaved') : '';

  return (
    <div className="ou-app oc-app">
      <div className="ou-toolbar oc-toolbar" role="toolbar" aria-label="OpenCalc">
        <Brand />
        <span className="ou-sep" />
        <button className="ou-btn ou-ghost" title={`${t('newProject')} (Ctrl+Alt+N)`} onClick={() => newProject()}><Icon name="plus" /><span>{t('newProject')}</span></button>
        <button className="ou-btn ou-ghost oc-save" title={`${t('save')} (Ctrl+S)`} disabled={!def} onClick={() => act('save')}><LIcon name="save" /><span>{t('save')}</span></button>
        <button className="ou-btn ou-ghost" title={`${t('saveAs')} (Ctrl+Shift+S)`} disabled={!def || !project} onClick={() => act('saveAs')}><Icon name="copy" /><span>{t('saveAs')}</span></button>
        <button className="ou-btn ou-ghost oc-export-btn" title={exportable ? `${t('exportPdf')} (Ctrl+E)` : t('exportNeedsProject')} disabled={!exportable} onClick={() => act('export')}><LIcon name="pdf" /><span>{t('exportPdf')}</span></button>
        <span className="ou-sep" />
        <button className="ou-btn ou-ghost oc-example" title={`${t('example')} (Ctrl+Shift+E)`} disabled={!def || comparing} onClick={fillExample}><LIcon name="example" /><span>{t('example')}</span></button>
        <button className="ou-btn ou-ghost" title={t('clear')} disabled={!def || empty || comparing} onClick={clearValues}><Icon name="x" /><span>{t('clear')}</span></button>
        <span className="ou-grow" />
        <button className="ou-icon-btn" aria-pressed={showProject} aria-label={t('projectPanel')} title={`${t('projectPanel')} (Ctrl+Shift+B)`} onClick={() => setShowProject((s) => !s)}><LIcon name="panel" /></button>
        <button className="ou-icon-btn" aria-label={t('shortcuts')} title={`${t('shortcuts')} (F1)`} onClick={() => setDialog({ kind: 'help' })}><LIcon name="help" /></button>
        <button className="ou-icon-btn" aria-label={t('settings')} title={`${t('settings')} (Ctrl+,)`} onClick={() => setDialog({ kind: 'settings' })}><Icon name="gear" /></button>
      </div>
      <div className="ou-workspace">
        <aside className="ou-panel ou-side oc-catalog" style={{ flex: `0 0 ${catW}px` }} aria-label={t('catalogue')}>
          <div className="oc-search-wrap">
            <div className="ou-search">
              <Icon name="search" />
              <input ref={searchRef} className="ou-input" type="search" aria-label={t('search')} title={`${t('search')} (Ctrl+K)`} placeholder={t('search')} value={query} onChange={(e) => setQuery(e.target.value)} onKeyDown={onSearchKey} />
            </div>
          </div>
          <div className="ou-panel-body">
            <nav className="ou-nav" aria-label={t('catalogue')} onKeyDown={onNavKey}>
              {groups.map((g) => (
                <div key={g.id} role="group" aria-label={g.label}>
                  <h4>{g.label}</h4>
                  {g.calcs.map((c) => (
                    <button key={c.id} data-calc={c.id} aria-current={c.id === form.calc ? 'page' : undefined} title={c.desc} onClick={() => switchCalc(c.id)}>
                      <span className="ou-trunc">{c.title}</span>
                    </button>
                  ))}
                </div>
              ))}
              {catalog && !groups.length && <p className="oc-side-note">{t('noMatch')}</p>}
            </nav>
            {catalog && (
              <div className="oc-na">
                <b>{catalog.not_available_title}</b>
                <ul>{catalog.not_available.map((x) => <li key={x}><span className="ou-badge">{x}</span></li>)}</ul>
              </div>
            )}
          </div>
        </aside>
        <div {...catHandle} aria-label="Resize catalogue" />
        {!comparing && <section className="ou-panel oc-form" style={{ flex: `0 0 ${formW}px` }} aria-label={t('inputs')}>
          <div className="ou-panel-body">
            {def && form.mode && <InputForm def={def} form={form} set={setForm} errs={errs} t={t} listMin={catalog?.list.min ?? 2} listMax={catalog?.list.max ?? 20} />}
          </div>
        </section>}
        {!comparing && <div {...formHandle} aria-label="Resize inputs" />}
        <main className="ou-panel oc-result" aria-label={t('result')}>
          <div className="ou-tabs oc-tabs" role="tablist" aria-label={t('views')} onKeyDown={onTabKey}>
            {TABS.map(([id, k]) => (
              <button key={id} type="button" role="tab" data-tab={id} aria-selected={tab === id} tabIndex={tab === id ? 0 : -1} onClick={() => setTab(id)}>{t(k)}</button>
            ))}
          </div>
          <div className="ou-panel-body oc-result-scroll" role="tabpanel" aria-label={t(TABS.find(([id]) => id === tab)![1])}>
            {tab === 'steps' && <ResultPane o={outcome && outcome.calc === form.calc ? outcome : null} empty={empty} t={t} />}
            {tab === 'whatif' && def && form.mode && catalog && (
              <WhatIfPane key={`${def.id}.${form.mode}`} def={def} form={form} lang={lang} digits={digits} points={catalog.points} t={t} fail={fail} toast={toast} />
            )}
            {comparing && def && cmp && catalog && (
              <ComparePane def={def} cmp={cmp} form={form} set={setCmp} lang={lang} digits={digits} limits={catalog.variants} listMax={catalog.list.max} listMin={catalog.list.min} t={t} fail={fail}
                save={() => void saveComparison()} reset={() => guardCmp(def.id, () => dropCmp(def.id))} />
            )}
          </div>
          {catalog && <footer className="oc-disclaimer" role="note"><Icon name="alert" /><span>{catalog.disclaimer}</span></footer>}
          <Toasts items={toasts} dismiss={(id) => setToasts((l) => l.filter((x) => x.id !== id))} />
        </main>
        {showProject && <div {...projHandle} aria-label="Resize project" />}
        {showProject && (
          <aside className="ou-panel oc-project" style={{ flex: `0 0 ${projW}px` }} aria-label={t('project')}>
            <div className="ou-panel-head">{t('project')}<span className="ou-grow" />
              <button className="ou-icon-btn" aria-label={t('newProject')} title={t('newProject')} onClick={() => newProject()}><Icon name="plus" /></button>
              <button className="ou-icon-btn" aria-label={t('renameProject')} title={t('renameProject')} disabled={!project} onClick={renameProject}><LIcon name="edit" /></button>
              <button className="ou-icon-btn" aria-label={t('duplicateProject')} title={t('duplicateProject')} disabled={!project} onClick={duplicateProject}><Icon name="copy" /></button>
              <button className="ou-icon-btn" aria-label={t('deleteProject')} title={t('deleteProject')} disabled={!project} onClick={deleteProject}><Icon name="trash" /></button>
            </div>
            <div className="oc-project-pick">
              <select className="ou-select" aria-label={t('project')} value={project?.id ?? ''} onChange={(e) => void loadProject(e.target.value || null)}>
                <option value="">{t('noProject')}</option>
                {plist.projects.map((p) => <option key={p.id} value={p.id}>{p.name} ({p.entries})</option>)}
              </select>
            </div>
            <div className="ou-panel-body">
              {!project ? (
                <div className="ou-empty oc-project-empty">
                  <Icon name="folder" />
                  <span>{plist.projects.length ? t('noProject') : t('noProjects')}</span>
                  <button className="ou-btn" onClick={() => newProject()}><Icon name="plus" />{t('newProject')}</button>
                </div>
              ) : (
                <>
                  <h4 className="oc-sub">{t('entries')}</h4>
                  {!project.entries.length ? <p className="oc-side-note">{t('noEntries')}</p> : (
                    <table className="ou-table oc-entries">
                      <thead><tr><th>{t('colName')}</th><th>{t('colCalc')}</th><th>{t('colModified')}</th></tr></thead>
                      <tbody>
                        {project.entries.map((e) => (
                          <tr key={e.id} data-entry={e.id} tabIndex={0} aria-selected={e.id === form.entryId} onClick={() => openEntry(e)}
                            onKeyDown={(ev) => { if (ev.key === 'Enter') openEntry(e); if (ev.key === 'Delete') deleteEntry(e); }}
                            onContextMenu={(ev) => { ev.preventDefault(); ev.stopPropagation(); setMenu({ x: ev.clientX, y: ev.clientY, entry: e }); }}>
                            <td title={e.name}>{e.name}</td>
                            <td title={calcTitle(e.calc)}>{calcTitle(e.calc)}</td>
                            <td title={formatDateTime(e.modified, lang)}>{formatDate(e.modified, lang)}</td>
                          </tr>
                        ))}
                      </tbody>
                    </table>
                  )}
                  {comparisons.length > 0 && (
                    <>
                      <h4 className="oc-sub">{t('comparisons')}</h4>
                      <table className="ou-table oc-entries oc-comparisons">
                        <thead><tr><th>{t('colName')}</th><th>{t('colCalc')}</th><th>{t('colModified')}</th></tr></thead>
                        <tbody>
                          {comparisons.map((c) => (
                            <tr key={c.id} data-comparison={c.id} tabIndex={0} aria-selected={comparing && c.id === cmp?.id} onClick={() => openComparison(c)}
                              onKeyDown={(ev) => { if (ev.key === 'Enter') openComparison(c); if (ev.key === 'Delete') deleteComparison(c); }}
                              onContextMenu={(ev) => { ev.preventDefault(); ev.stopPropagation(); setMenu({ x: ev.clientX, y: ev.clientY, comparison: c }); }}>
                              <td title={c.name}>{c.name}</td>
                              <td title={calcTitle(c.calc)}>{calcTitle(c.calc)}</td>
                              <td title={formatDateTime(c.modified, lang)}>{formatDate(c.modified, lang)}</td>
                            </tr>
                          ))}
                        </tbody>
                      </table>
                    </>
                  )}
                  <label className="ou-field oc-pnotes">
                    <span className="ou-label">{t('projectNotes')}</span>
                    <textarea className="ou-textarea" rows={5} value={pnotes} placeholder={t('projectNotesPlaceholder')} onChange={(e) => setPnotes(e.target.value)} onBlur={() => void saveProjectNotes()} />
                  </label>
                </>
              )}
            </div>
          </aside>
        )}
      </div>
      <footer className="ou-statusbar">
        <span className="oc-sb-project">{project ? `${t('project')}: ${project.name}` : t('noProject')}</span>
        {def && <span className="oc-sb-entry">{comparing ? cmp?.name || def.title : entry ? entry.name : def.title}</span>}
        {stateText && <span className={`oc-sb-state ${(comparing ? cmpDirty(cmp) : dirty) ? 'oc-dirty' : ''}`}>{stateText}</span>}
        {plist.broken.length > 0 && <span className="oc-bad" title={plist.broken.map((b) => `${b.file}: ${b.error}`).join('\n')}>{t('brokenProjects', { n: plist.broken.length })}</span>}
        <span className="ou-grow" />
        <span>{t('status', { n: allCalcs.length })}</span>
        <span>{lang === 'de' ? 'de-CH' : 'en-GB'} · {digits}</span>
      </footer>
      {menu?.entry && (
        <div className="ou-menu" role="menu" style={{ left: Math.min(menu.x, window.innerWidth - 230), top: Math.min(menu.y, window.innerHeight - 160) }} onClick={(e) => e.stopPropagation()}>
          <button role="menuitem" onClick={() => { openEntry(menu.entry!); setMenu(null); }}>{t('open')}</button>
          <button role="menuitem" onClick={() => { void duplicateEntry(menu.entry!); setMenu(null); }}>{t('duplicate')}<kbd>Ctrl+D</kbd></button>
          <button role="menuitem" onClick={() => { setMenu(null); setDialog({ kind: 'export' }); }}>{t('exportPdf')}<kbd>Ctrl+E</kbd></button>
          <hr />
          <button role="menuitem" onClick={() => { deleteEntry(menu.entry!); setMenu(null); }}>{t('delete')}<kbd>Del</kbd></button>
        </div>
      )}
      {menu?.comparison && (
        <div className="ou-menu" role="menu" style={{ left: Math.min(menu.x, window.innerWidth - 230), top: Math.min(menu.y, window.innerHeight - 90) }} onClick={(e) => e.stopPropagation()}>
          <button role="menuitem" onClick={() => { openComparison(menu.comparison!); setMenu(null); }}>{t('open')}</button>
          <hr />
          <button role="menuitem" onClick={() => { deleteComparison(menu.comparison!); setMenu(null); }}>{t('delete')}<kbd>Del</kbd></button>
        </div>
      )}
      {dialog?.kind === 'prompt' && <Prompt key={dialog.title} d={dialog} t={t} close={() => setDialog(null)} />}
      {dialog?.kind === 'export' && project && (
        <ExportDialog t={t} lang={lang} digits={digits} project={project} entry={entry} comparison={comparing ? savedCmp : null} dirty={comparing ? cmpDirty(cmp) : dirty} fail={fail} toast={toast} ask={setConfirm} close={() => setDialog(null)} />
      )}
      {dialog?.kind === 'help' && (
        <dialog className="ou-dialog oc-help" ref={(d) => { if (d && !d.open) d.showModal(); }} onClose={() => setDialog(null)} aria-labelledby="help-title">
          <header id="help-title">{t('shortcuts')}</header>
          <div className="ou-dialog-body">
            <table className="ou-table ou-dense oc-keys"><tbody>{SHORTCUTS.map(([k, d]) => <tr key={k}><td><kbd>{k}</kbd></td><td>{t(d)}</td></tr>)}</tbody></table>
          </div>
          <footer><button className="ou-btn ou-primary" autoFocus onClick={() => setDialog(null)}>{t('close')}</button></footer>
        </dialog>
      )}
      {dialog?.kind === 'settings' && (
        <dialog className="ou-dialog oc-settings" ref={(d) => { if (d && !d.open) d.showModal(); }} onClose={() => setDialog(null)} aria-labelledby="set-title">
          <header id="set-title">{t('settings')}</header>
          <div className="ou-dialog-body ou-settings">
            <div className="ou-setting"><div>{t('language')}</div><select className="ou-select" aria-label={t('language')} value={lang} onChange={(e) => setLang(e.target.value as Lang)}><option value="en">English</option><option value="de">Deutsch</option></select></div>
            <div className="ou-setting"><div>{t('theme')}</div><select className="ou-select" aria-label={t('theme')} value={theme} onChange={(e) => setTheme(e.target.value)}><option value="system">{t('theme.system')}</option><option value="light">{t('theme.light')}</option><option value="dark">{t('theme.dark')}</option></select></div>
            <div className="ou-setting"><div>{t('digits')}<p>{t('digitsHint')}</p></div>
              <select className="ou-select" aria-label={t('digits')} value={digits} onChange={(e) => setDigits(Number(e.target.value))}>{[2, 3, 4, 5, 6, 7, 8].map((d) => <option key={d} value={d}>{d}</option>)}</select></div>
          </div>
          <footer><button className="ou-btn ou-primary" autoFocus onClick={() => setDialog(null)}>{t('ok')}</button></footer>
        </dialog>
      )}
      <Confirm spec={confirm} cancelLabel={t('cancel')} onClose={() => setConfirm(null)} />
      <span className="ou-sr-only" aria-live="polite">{outcome?.ok ? outcome.results.map((r) => `${r.label} ${r.text}`).join(', ') : ''}</span>
    </div>
  );
}

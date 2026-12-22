import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  api, onProgress, parseError,
  type AcceptItem, type AcceptView, type AdvisoryInfo, type Baseline, type BaselineMeta, type CatalogEntry, type Category, type Comparison, type DepReport, type Finding, type Info, type Rule, type Run, type RunMeta, type Settings, type Status, type Summary,
} from './api';
import { AcceptDialog, AddRuleDialog, ExportDialog, NameDialog, PathDialog, SettingsDialog, type Notify } from './dialogs';
import { initialLang, translate, translateError, type Key, type Lang, type Tr } from './i18n';
import { fmtCount, fmtDate, isAccepted, isEditable, VIEWS, type FindingFilter, type Locale, type Sort, type View } from './model';
import type { Recheck, TodoActions } from './todo';
import { Confirm, Icon, Toasts, useSplitter, type ConfirmSpec, type Toast } from './ui';
import {
  BaselinesView, DepDetail, DepsOverview, DepsSide, DepsTable, depKey, FindingDetail, FindingsHead, FindingsTable, HistoryView, Overview, RuleEditor, SoftwareView, useFindings, useRowKeys,
  type Ctx,
} from './views';

type Menu = { x: number; y: number; f: Finding } | null;
type Dlg =
  | { k: 'export' } | { k: 'settings' } | { k: 'importBaseline' } | { k: 'exportBaseline' } | { k: 'duplicate' } | { k: 'addRule' }
  | { k: 'advisories' } | { k: 'project' } | { k: 'accept'; f: Finding }
  | null;

function applyTheme(theme: string) {
  if (theme === 'system') document.documentElement.removeAttribute('data-theme');
  else document.documentElement.setAttribute('data-theme', theme);
}

function Brand() {
  return (
    <div className="oa-brand">
      <svg viewBox="0 0 18 18" aria-hidden="true"><rect x="1.5" y="1.5" width="15" height="15" rx="3" fill="var(--ou-accent)" /><path d="M9 3.6 4.6 5.2v3.2c0 2.6 1.9 4.7 4.4 5.6 2.5-.9 4.4-3 4.4-5.6V5.2z" fill="none" stroke="var(--ou-accent-text)" strokeWidth="1.2" strokeLinejoin="round" /><path d="M7 8.6h4M7 10.4h2.6" stroke="var(--ou-accent-text)" strokeWidth="1.2" strokeLinecap="round" /></svg>
      OpenAudit
    </div>
  );
}

const NAV: { v: View; icon: string }[] = [
  { v: 'overview', icon: 'shield' }, { v: 'findings', icon: 'alert' }, { v: 'software', icon: 'box' }, { v: 'dependencies', icon: 'tree' }, { v: 'baselines', icon: 'filter' }, { v: 'history', icon: 'clock' },
];

const sameRules = (a: Baseline | null, b: Baseline | null) => JSON.stringify(a) === JSON.stringify(b);

export function App() {
  const [lang, setLang] = useState<Lang>(initialLang);
  const [theme, setTheme] = useState(() => localStorage.getItem('openaudit.theme') ?? 'system');
  const t = useCallback<Tr>((k, v) => translate(lang, k, v), [lang]);
  const locale: Locale = lang === 'de' ? 'de-CH' : 'en-GB';
  const tErr = useCallback((e: unknown) => translateError(lang, parseError(e), locale), [lang, locale]);
  const c: Ctx = useMemo(() => ({ t, lang, locale }), [t, lang, locale]);

  const [info, setInfo] = useState<Info | null>(null);
  const [settings, setSettings] = useState<Settings | null>(null);
  const [catalog, setCatalog] = useState<CatalogEntry[]>([]);
  const [runs, setRuns] = useState<RunMeta[]>([]);
  const [run, setRun] = useState<Run | null>(null);
  const [loaded, setLoaded] = useState(false);
  const [busy, setBusy] = useState(false);
  const [step, setStep] = useState('');
  const [view, setView] = useState<View>('overview');
  const [q, setQ] = useState('');
  const [filter, setFilter] = useState<Omit<FindingFilter, 'q' | 'lang'>>({ status: '', severity: '', category: '' });
  const [sort, setSort] = useState<Sort>({ key: 'priority', dir: 1 });
  const [sel, setSel] = useState<string | null>(null);
  const [depSel, setDepSel] = useState<string | null>(null);
  const [scan, setScan] = useState<DepReport | null>(null);
  const [adv, setAdv] = useState<AdvisoryInfo | null>(null);
  const [bls, setBls] = useState<BaselineMeta[]>([]);
  const [blSel, setBlSel] = useState<string | null>(null);
  const [blOrig, setBlOrig] = useState<Baseline | null>(null);
  const [bl, setBl] = useState<Baseline | null>(null);
  const [ruleSel, setRuleSel] = useState<string | null>(null);
  const [evalRes, setEvalRes] = useState<{ summary: Summary; differs: number } | null>(null);
  const [cmpA, setCmpA] = useState('');
  const [cmpB, setCmpB] = useState('');
  const [cmp, setCmp] = useState<Comparison | null>(null);
  const [acc, setAcc] = useState<{ id: string; view: AcceptView | null } | null>(null);
  const [since, setSince] = useState<Comparison | null>(null);
  const [builtin, setBuiltin] = useState<Rule[]>([]);
  const [rechecks, setRechecks] = useState<Record<string, Recheck>>({});
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [confirm, setConfirm] = useState<ConfirmSpec | null>(null);
  const [menu, setMenu] = useState<Menu>(null);
  const [dlg, setDlg] = useState<Dlg>(null);
  const [sideW, sideHandle] = useSplitter(200, 160, 320, 'before', 'openaudit.sideWidth');
  const [detW, detHandle] = useSplitter(Math.round(Math.min(560, Math.max(380, window.innerWidth * 0.3))), 300, 900, 'after', 'openaudit.detailsWidth');
  const searchRef = useRef<HTMLInputElement>(null);

  const toast = useCallback<Notify>((kind, title, text) => {
    const id = Date.now() + Math.random();
    setToasts((l) => [...l.slice(-2), { id, kind, title, text }]);
    setTimeout(() => setToasts((l) => l.filter((y) => y.id !== id)), kind === 'error' ? 9000 : 5000);
  }, []);
  const fail = useCallback((e: unknown) => toast('error', t('failed'), tErr(e)), [t, tErr, toast]);

  const loadRuns = useCallback(async () => {
    const r = await api.runs();
    setRuns(r);
    return r;
  }, []);
  const loadBaselines = useCallback(async () => setBls(await api.baselines()), []);

  useEffect(() => {
    (async () => {
      try {
        const [i, s, cat] = await Promise.all([api.info(), api.settings(), api.catalog()]);
        setInfo(i); setSettings(s); setCatalog(cat);
        const r = await loadRuns();
        if (r.length) setRun(await api.run(r[0].id));
        await loadBaselines();
        setBuiltin((await api.baseline('builtin-default')).rules);
        setAdv(await api.advisoryInfo());
      } catch (e) { fail(e); } finally { setLoaded(true); }
    })();
  }, []);
  useEffect(() => { applyTheme(theme); localStorage.setItem('openaudit.theme', theme); }, [theme]);
  useEffect(() => { document.documentElement.lang = lang === 'de' ? 'de-CH' : 'en-GB'; localStorage.setItem('openaudit.lang', lang); }, [lang]);
  useEffect(() => { if (runs.length) { setCmpB(runs[0].id); setCmpA(runs[Math.min(1, runs.length - 1)].id); } }, [runs.length, runs[0]?.id]);

  const runId = run?.id ?? null;
  const shownRun = useRef(runId);
  shownRun.current = runId;
  const prevId = run ? runs.find((r) => r.started < run.started && r.host.name === run.host.name && !r.host.fixture === !run.host.fixture)?.id ?? null : null;
  useEffect(() => {
    setRechecks({});
    if (!runId) return;
    let live = true;
    api.acceptances(runId).then((v) => { if (live) setAcc({ id: runId, view: v }); }, (e) => { if (live) { setAcc({ id: runId, view: null }); fail(e); } });
    return () => { live = false; };
  }, [runId]);
  useEffect(() => {
    setSince(null);
    if (!runId || !prevId) return;
    let live = true;
    api.compare(prevId, runId).then((x) => { if (live) setSince(x); }, (e) => { if (live) fail(e); });
    return () => { live = false; };
  }, [runId, prevId]);

  const runAudit = useCallback(async () => {
    if (busy) return;
    setBusy(true); setStep('');
    const off = await onProgress(setStep);
    try {
      const r = await api.runAudit();
      setRun(r); setScan(null); setSel(null); setEvalRes(null); setView('overview');
      await loadRuns();
      toast(r.summary.fail ? 'warn' : 'ok', t('auditDone', { s: r.summary.score ?? '–' }), t('summaryLine', { f: r.summary.fail, p: r.summary.pass, u: r.summary.unknown, a: r.summary.needs_admin }));
    } catch (e) { fail(e); } finally { off(); setBusy(false); setStep(''); }
  }, [busy, fail, loadRuns, t, toast]);

  const findings = useFindings(run, { ...filter, q: view === 'findings' ? q : '', lang }, sort, lang);
  const finding = run?.findings.find((f) => f.rule === sel) ?? null;
  const keys = useRowKeys(findings, (f) => f.rule, sel, setSel);
  const deps = scan ?? run?.dependencies ?? null;
  const dep = deps?.findings.find((d) => depKey(d) === depSel) ?? null;
  const rule = bl?.rules.find((r) => r.id === ruleSel) ?? null;
  const dirty = !!bl && !bl.builtin && !sameRules(bl, blOrig);

  const go = (v: View) => { setView(v); setMenu(null); };
  const openRule = (rule: string) => { setFilter({ status: '', severity: '', category: '' }); setQ(''); setSel(rule); go('findings'); };
  const openStatus = (s: Status | 'open', category?: Category) => { setFilter({ status: s, severity: '', category: category ?? '' }); setQ(''); setSel(null); go('findings'); };

  const copy = async (s: string) => {
    try { await navigator.clipboard.writeText(s); toast('ok', t('copied'), s); } catch { toast('warn', t('copyFailed'), s); }
  };

  const selectBaseline = useCallback(async (id: string, rule: string | null = null) => {
    if (dirty && id !== blSel) { toast('warn', t('unsaved'), t('unsavedHint')); return; }
    try {
      const b = await api.baseline(id);
      setBlSel(id); setBl(b); setBlOrig(b); setRuleSel(rule ?? b.rules[0]?.id ?? null); setEvalRes(null);
    } catch (e) { fail(e); }
  }, [dirty, blSel, fail, t, toast]);
  useEffect(() => { if (view === 'baselines' && !blSel && settings) void selectBaseline(settings.active_baseline); }, [view, settings]);

  const toBaseline = (r: string) => { go('baselines'); void selectBaseline(run?.baseline.id ?? settings?.active_baseline ?? 'builtin-default', r); };

  const saveBaseline = async () => {
    if (!bl || !dirty) return;
    try {
      const r = await api.saveBaseline(bl);
      setBl(r.baseline); setBlOrig(r.baseline);
      await loadBaselines();
      toast(r.unknown_checks.length ? 'warn' : 'ok', t('baselineSaved', { n: r.baseline.name }), r.unknown_checks.length ? t('unknownChecks', { r: r.unknown_checks.join(', ') }) : undefined);
    } catch (e) { fail(e); }
  };
  const useBaseline = async () => {
    if (!bl) return;
    try { setSettings(await api.saveSettings({ active_baseline: bl.id })); await loadBaselines(); toast('ok', t('baselineActive', { n: bl.name }), t('baselineActiveHint')); } catch (e) { fail(e); }
  };
  const deleteBaseline = () => bl && setConfirm({
    title: t('deleteBaselineTitle', { n: bl.name }), body: t('deleteBaselineBody'), action: t('delete'), danger: true,
    run: () => void api.deleteBaseline(bl.id).then(async () => {
      toast('ok', t('deleted', { n: bl.name }));
      setSettings(await api.settings()); await loadBaselines(); setBlSel(null); setBl(null); setBlOrig(null);
      void selectBaseline('builtin-default');
    }, fail),
  });
  const evaluate = async () => {
    if (!bl || !run) return;
    try {
      const r = await api.evaluate(run.id, bl.id);
      const before = new Map(run.findings.map((f) => [f.rule, f.status]));
      setEvalRes({ summary: r.summary, differs: r.findings.filter((f) => before.get(f.rule) !== f.status).length + run.findings.filter((f) => !r.findings.some((x) => x.rule === f.rule)).length });
    } catch (e) { fail(e); }
  };
  const deleteRule = () => bl && rule && setConfirm({
    title: t('deleteRuleTitle', { r: rule.id }), body: t('deleteRuleBody'), action: t('delete'), danger: true,
    run: () => { setBl({ ...bl, rules: bl.rules.filter((x) => x.id !== rule.id) }); setRuleSel(null); },
  });

  const scanDeps = async () => {
    try { setScan(await api.scanDependencies()); setDepSel(null); } catch (e) { fail(e); }
  };
  const saveProjects = async (projects: string[]) => {
    const s = await api.saveSettings({ projects });
    setSettings(s);
    setScan(await api.scanDependencies());
  };
  const clearDb = () => setConfirm({
    title: t('clearDbTitle'), body: t('clearDbBody'), action: t('clearDb'), danger: true,
    run: () => void api.advisoryClear().then(async () => { setAdv(null); toast('ok', t('dbCleared')); await scanDeps(); }, fail),
  });

  const openRun = async (id: string) => {
    try { setRun(await api.run(id)); setScan(null); setSel(null); go('overview'); } catch (e) { fail(e); }
  };
  const deleteRun = (id: string) => setConfirm({
    title: t('deleteRunTitle'), body: t('deleteRunBody', { d: fmtDate(runs.find((r) => r.id === id)?.started ?? 0, locale) }), action: t('delete'), danger: true,
    run: () => void api.deleteRun(id).then(async () => {
      const r = await loadRuns();
      setCmp(null);
      if (run?.id === id) setRun(r.length ? await api.run(r[0].id) : null);
      toast('ok', t('runDeleted'));
    }, fail),
  });
  const compare = async () => {
    try { setCmp(await api.compare(cmpA, cmpB)); } catch (e) { fail(e); }
  };

  const accView = acc && acc.id === runId ? acc.view : null;
  const act: TodoActions = {
    openPage: (p) => void api.openSettingsPage(p).catch(fail),
    recheck: (rule) => {
      if (!runId) return;
      setRechecks((m) => ({ ...m, [rule]: { busy: true } }));
      api.recheck(runId, rule).then(
        (r) => { if (shownRun.current === runId) setRechecks((m) => ({ ...m, [rule]: { busy: false, ...r } })); },
        (e) => { if (shownRun.current === runId) setRechecks(({ [rule]: _, ...m }) => m); fail(e); },
      );
    },
    accept: (f) => setDlg({ k: 'accept', f }),
    revoke: (i: AcceptItem) => runId && setConfirm({
      title: t(i.state === 'active' ? 'revokeTitle' : 'removeEntryTitle'), body: t(i.state === 'active' ? 'revokeBody' : 'removeEntryBody'), action: t(i.state === 'active' ? 'revoke' : 'removeEntry'), danger: true,
      run: () => void api.revokeAcceptance(runId, i.rule, i.check).then((v) => { setAcc({ id: runId, view: v }); toast('ok', t('revoked')); }, fail),
    }),
    details: openRule,
    showFails: () => openStatus('fail'),
  };

  const runMeta = runs.find((r) => r.id === run?.id) ?? null;

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && menu) { setMenu(null); return; }
      if (document.querySelector('dialog[open]')) return;
      const mod = e.ctrlKey || e.metaKey;
      const k = e.key.toLowerCase();
      if ((mod && k === 'f') || (e.key === '/' && !isEditable(document.activeElement))) { e.preventDefault(); searchRef.current?.focus(); searchRef.current?.select(); return; }
      if (e.key === 'F5' || (mod && k === 'r')) { e.preventDefault(); void runAudit(); return; }
      if (mod && k === 'e') { e.preventDefault(); if (runMeta) setDlg({ k: 'export' }); return; }
      if (mod && k === 's') { e.preventDefault(); if (view === 'baselines') void saveBaseline(); return; }
      if (mod && /^[1-6]$/.test(e.key)) { e.preventDefault(); go(VIEWS[Number(e.key) - 1]); return; }
      if (isEditable(document.activeElement)) return;
      if (view === 'findings' && finding && ((e.shiftKey && e.key === 'F10') || e.key === 'ContextMenu')) {
        e.preventDefault();
        const row = document.querySelector(`tr[data-key="${CSS.escape(finding.rule)}"]`)?.getBoundingClientRect();
        setMenu({ x: (row?.left ?? 200) + 40, y: (row?.bottom ?? 200), f: finding });
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [menu, view, finding, runAudit, runMeta, bl, dirty]);

  useEffect(() => {
    if (!menu) return;
    const close = () => setMenu(null);
    window.addEventListener('click', close);
    window.addEventListener('blur', close);
    return () => { window.removeEventListener('click', close); window.removeEventListener('blur', close); };
  }, [menu]);

  const count = (v: View) => {
    if (!run) return null;
    if (v === 'findings') return run.summary.fail;
    if (v === 'software') return run.software.length;
    if (v === 'dependencies') return deps?.findings.length ?? 0;
    if (v === 'history') return runs.length;
    if (v === 'baselines') return bls.length;
    return null;
  };

  let main: React.ReactNode;
  let details: React.ReactNode = null;
  if (view === 'overview') {
    main = <Overview c={c} run={run} acc={acc} since={since} builtin={builtin} canOpen={!!info?.can_open_settings} rechecks={rechecks} act={act} open={openRule} openStatus={openStatus} runAudit={() => void runAudit()} busy={busy} />;
  } else if (view === 'findings') {
    main = (
      <>
        <FindingsHead c={c} filter={{ ...filter, q, lang }} setFilter={(f) => setFilter({ status: f.status, severity: f.severity, category: f.category })} shown={findings.length} total={run?.findings.length ?? 0} />
        {!run ? <div className="ou-panel-body"><div className="ou-empty"><Icon name="shield" /><b>{t('noRunYet')}</b></div></div>
          : !findings.length ? <div className="ou-panel-body"><div className="ou-empty"><Icon name="filter" /><b>{t('noMatch')}</b></div></div>
          : <FindingsTable c={c} acc={accView} list={findings} sel={sel} setSel={setSel} sort={sort} setSort={setSort} keys={keys} onMenu={(e, f) => setMenu({ x: e.clientX, y: e.clientY, f })} />}
      </>
    );
    details = finding ? <FindingDetail c={c} f={finding} item={isAccepted(finding, accView) ? accView!.items.find((i) => i.rule === finding.rule && i.check === finding.check) ?? null : null} onAccept={act.accept} onRevoke={act.revoke} copy={(s) => void copy(s)} toBaseline={toBaseline} /> : <p className="oa-side-note oa-pad">{t('selectFinding')}</p>;
  } else if (view === 'software') {
    main = <SoftwareView c={c} run={run} q={q} />;
  } else if (view === 'dependencies') {
    main = (
      <>
        <DepsOverview c={c} deps={deps} info={adv} projects={settings?.projects ?? []} fromRun={!scan && run ? fmtDate(run.started, locale) : null} actions={<>
          <button className="ou-btn" onClick={() => setDlg({ k: 'advisories' })} data-testid="import-advisories"><Icon name="download" />{t('importDb')}</button>
          {adv && <button className="ou-btn" onClick={clearDb}><Icon name="trash" />{t('clearDb')}</button>}
          <button className="ou-btn" onClick={() => setDlg({ k: 'project' })} data-testid="add-project"><Icon name="folder" />{t('addProject')}</button>
          <button className="ou-btn ou-primary" onClick={() => void scanDeps()} data-testid="scan-deps"><Icon name="refresh" />{t('scanNow')}</button>
        </>} />
        <DepsTable c={c} deps={deps} sel={depSel} setSel={setDepSel} q={q} />
      </>
    );
    details = <>{dep && <DepDetail c={c} d={dep} />}<DepsSide c={c} deps={deps} projects={settings?.projects ?? []} removeProject={(p) => void saveProjects((settings?.projects ?? []).filter((x) => x !== p)).catch(fail)} /></>;
  } else if (view === 'baselines') {
    main = (
      <BaselinesView c={c} list={bls} active={settings?.active_baseline ?? ''} sel={blSel} setSel={(id) => void selectBaseline(id)} b={bl} setB={setBl} dirty={dirty} ruleSel={ruleSel} setRuleSel={setRuleSel} catalog={catalog}
        onUse={() => void useBaseline()} onDuplicate={() => setDlg({ k: 'duplicate' })} onDelete={deleteBaseline} onImport={() => setDlg({ k: 'importBaseline' })} onExport={() => setDlg({ k: 'exportBaseline' })}
        onSave={() => void saveBaseline()} onRevert={() => setBl(blOrig)} onAddRule={() => setDlg({ k: 'addRule' })} evalResult={evalRes} onEvaluate={() => void evaluate()} hasRun={!!run} />
    );
    details = rule && bl ? <RuleEditor key={`${bl.id}|${rule.id}`} c={c} r={rule} ro={bl.builtin} catalog={catalog} onChange={(r) => setBl({ ...bl, rules: bl.rules.map((x) => (x.id === r.id ? r : x)) })} onDelete={deleteRule} />
      : <p className="oa-side-note oa-pad">{t('selectRule')}</p>;
  } else {
    main = <HistoryView c={c} runs={runs} current={run?.id ?? null} a={cmpA} b={cmpB} setA={setCmpA} setB={setCmpB} cmp={cmp} onCompare={() => void compare()} onOpen={(id) => void openRun(id)} onDelete={deleteRun} />;
  }

  const searchable = view === 'findings' || view === 'software' || view === 'dependencies';

  return (
    <div className="ou-app oa-app">
      <div className="ou-toolbar oa-toolbar" role="toolbar" aria-label="OpenAudit">
        <Brand />
        <span className="ou-sep" />
        <div className="ou-search oa-search">
          <Icon name="search" />
          <input ref={searchRef} className="ou-input" type="search" aria-label={t('search')} placeholder={t('searchPlaceholder')} value={q} spellCheck={false} data-testid="search"
            onChange={(e) => { setQ(e.target.value); if (!searchable) setView('findings'); }} onKeyDown={(e) => { if (e.key === 'Escape') setQ(''); }} />
          <kbd>Ctrl F</kbd>
        </div>
        <span className="ou-sep" />
        <button className="ou-btn ou-primary" disabled={busy || !loaded} title={`${t('runAudit')} (F5)`} onClick={() => void runAudit()} data-testid="run-audit">{busy ? <span className="ou-spinner" /> : <Icon name="play" />}<span>{busy ? t('running') : t('runAudit')}</span></button>
        <button className="ou-btn" disabled={!runMeta} title={`${t('exportReport')} (Ctrl+E)`} aria-label={t('exportReport')} onClick={() => setDlg({ k: 'export' })} data-testid="export"><Icon name="open" /><span>{t('exportReport')}</span></button>
        <span className="ou-grow" />
        <span className="oa-ro" title={t('readOnlyHint')}><Icon name="shield" />{t('readOnly')}</span>
        <button className="ou-icon-btn" aria-label={t('settings')} title={t('settings')} onClick={() => setDlg({ k: 'settings' })} data-testid="settings"><Icon name="gear" /></button>
      </div>
      {info?.fixture && <div className="oa-fixture" role="note" data-testid="fixture-banner"><b>{t('fixtureMode')}</b> {t('fixtureText', { p: info.fixture })}</div>}
      <div className="ou-workspace">
        <aside className="ou-panel ou-side" style={{ flex: `0 0 ${sideW}px` }}>
          <div className="ou-panel-body">
            <nav className="ou-nav" aria-label={t('navigation')}>
              <h4>{t('nav.audit')}</h4>
              {NAV.slice(0, 4).map((n, i) => (
                <button key={n.v} aria-current={view === n.v ? 'page' : undefined} onClick={() => go(n.v)} title={`Ctrl+${i + 1}`} data-view={n.v}>
                  <Icon name={n.icon} /><span className="ou-trunc">{t(`view.${n.v}` as Key)}</span>
                  {count(n.v) != null && <span className={`ou-count${n.v === 'findings' && count(n.v) ? ' oa-count-bad' : ''}`}>{fmtCount(count(n.v)!, locale)}</span>}
                </button>
              ))}
              <h4>{t('nav.manage')}</h4>
              {NAV.slice(4).map((n, i) => (
                <button key={n.v} aria-current={view === n.v ? 'page' : undefined} onClick={() => go(n.v)} title={`Ctrl+${i + 5}`} data-view={n.v}>
                  <Icon name={n.icon} /><span className="ou-trunc">{t(`view.${n.v}` as Key)}</span>
                  {count(n.v) != null && <span className="ou-count">{fmtCount(count(n.v)!, locale)}</span>}
                </button>
              ))}
            </nav>
          </div>
        </aside>
        <div {...sideHandle} aria-label={t('resizeNav')} />
        <main className="ou-panel oa-main" data-testid={`view-${view}`}>
          {main}
          <Toasts items={toasts} dismiss={(id) => setToasts((l) => l.filter((x) => x.id !== id))} closeLabel={t('close')} />
        </main>
        {details && <div {...detHandle} aria-label={t('resizeDetails')} />}
        {details && (
          <aside className="ou-panel oa-details" style={{ flex: `0 0 ${detW}px` }} aria-label={t('details')}>
            <div className="ou-panel-head">{view === 'baselines' ? t('ruleDetails') : view === 'dependencies' ? t('depDetails') : t('details')}</div>
            <div className="ou-panel-body oa-details-scroll">{details}</div>
          </aside>
        )}
      </div>
      <footer className="ou-statusbar">
        {busy ? <span className="oa-sb-item"><span className="ou-spinner" />{step ? t('runningStep', { s: t(`group.${step}` as Key) }) : t('runningChecks')}</span>
          : <span className="oa-sb-item" data-testid="sb-run">{run ? t('sbRun', { d: fmtDate(run.started, locale), h: run.host.name, s: run.summary.score ?? '–' }) : loaded ? t('sbNoRun') : t('loading')}</span>}
        {run && <span className="oa-sb-item">{t('sbBaseline', { n: run.baseline.name })}</span>}
        {info?.fixture && <span className="oa-sb-item oa-warn">{t('fixtureMode')}</span>}
        <span className="ou-grow" />
        {info && <span className="oa-sb-path" title={info.data}>{t('sbData', { p: info.data })}</span>}
        {info && <span className="oa-sb-item">OpenAudit {info.version}</span>}
      </footer>
      {menu && (
        <div className="ou-menu oa-menu" role="menu" style={{ left: Math.min(menu.x, window.innerWidth - 260), top: Math.min(menu.y, window.innerHeight - 200) }} onClick={(e) => e.stopPropagation()}>
          <button role="menuitem" autoFocus disabled={!menu.f.remediation.command} onClick={() => { setMenu(null); void copy(menu.f.remediation.command ?? ''); }}>{t('copyCommand')}</button>
          <button role="menuitem" onClick={() => { setMenu(null); void copy(menu.f.rule); }}>{t('copyRule')}</button>
          <button role="menuitem" onClick={() => { setMenu(null); void copy(`${menu.f.source}\n${menu.f.raw}`); }}>{t('copySource')}</button>
          <hr />
          <button role="menuitem" onClick={() => { setMenu(null); setFilter({ ...filter, category: menu.f.category }); }}>{t('filterCategoryOf', { c: t(`cat.${menu.f.category}` as Key) })}</button>
          <button role="menuitem" onClick={() => { setMenu(null); toBaseline(menu.f.rule); }}>{t('editRule')}</button>
        </div>
      )}
      {dlg?.k === 'export' && runMeta && (
        <ExportDialog t={t} tErr={tErr} run={runMeta} lang={lang} hideDefault={settings?.hide_host ?? false} locale={locale} onClose={() => setDlg(null)} onDone={(p) => { setDlg(null); toast('ok', t('exported'), p); }} />
      )}
      {dlg?.k === 'accept' && runId && (
        <AcceptDialog t={t} tErr={tErr} lang={lang} runId={runId} f={dlg.f} onClose={() => setDlg(null)} onDone={(v) => { setAcc({ id: runId, view: v }); setDlg(null); toast('ok', t('acceptDone'), t('acceptDoneHint')); }} />
      )}
      {dlg?.k === 'settings' && (
        <SettingsDialog t={t} tErr={tErr} lang={lang} setLang={setLang} theme={theme} setTheme={setTheme} info={info} settings={settings} onClose={() => setDlg(null)} onSaved={(s) => { setSettings(s); setDlg(null); toast('ok', t('settingsSaved')); }} />
      )}
      {dlg?.k === 'importBaseline' && (
        <PathDialog id="import-baseline" t={t} title={t('importBaseline')} help={t('importBaselineHelp')} label={t('file')} kind="json" action={t('import')} onClose={() => setDlg(null)}
          run={async (p) => {
            try {
              const r = await api.importBaseline(p);
              setDlg(null); await loadBaselines(); await selectBaseline(r.baseline.id);
              toast(r.unknown_checks.length ? 'warn' : 'ok', t('baselineImported', { n: r.baseline.name }), r.unknown_checks.length ? t('unknownChecks', { r: r.unknown_checks.join(', ') }) : undefined);
            } catch (e) { throw new Error(tErr(e)); }
          }} />
      )}
      {dlg?.k === 'exportBaseline' && bl && (
        <PathDialog id="export-baseline" t={t} title={t('exportBaselineTitle', { n: bl.name })} help={t('exportBaselineHelp')} label={t('targetFolder')} kind="folder" action={t('export')} onClose={() => setDlg(null)}
          run={async (p) => { try { const r = await api.exportBaseline(bl.id, p); setDlg(null); toast('ok', t('exported'), r.path); } catch (e) { throw new Error(tErr(e)); } }} />
      )}
      {dlg?.k === 'duplicate' && bl && (
        <NameDialog id="duplicate" t={t} title={t('duplicateTitle')} label={t('baselineName')} initial={t('copyOf', { n: bl.name })} action={t('duplicate')} onClose={() => setDlg(null)}
          run={async (n) => {
            if (dirty) { toast('warn', t('unsaved'), t('unsavedHint')); return; }
            try { const b = await api.duplicateBaseline(bl.id, n); setDlg(null); await loadBaselines(); setBlSel(null); await selectBaseline(b.id, ruleSel); toast('ok', t('baselineCreated', { n: b.name })); } catch (e) { throw new Error(tErr(e)); }
          }} />
      )}
      {dlg?.k === 'addRule' && bl && (
        <AddRuleDialog t={t} catalog={catalog} lang={lang} os={info?.os ?? 'linux'} existing={bl.rules.map((r) => r.id)} onClose={() => setDlg(null)}
          onAdd={(id, check) => {
            setBl({ ...bl, rules: [...bl.rules, { id, check, enabled: true, op: 'info', expected: null, severity: 'medium', exposure: 'local', rationale: { en: '' }, remediation: { text: { en: '' }, risk: { en: '' } }, references: [] }] });
            setRuleSel(id); setDlg(null);
          }} />
      )}
      {dlg?.k === 'advisories' && (
        <PathDialog id="advisories" t={t} title={t('importDb')} help={t('importDbHelp')} label={t('folderOrFile')} kind="folder" action={t('import')} onClose={() => setDlg(null)}
          run={async (p) => {
            try {
              const r = await api.advisoryImport(p);
              setAdv(r); setDlg(null);
              toast(r.problem_count ? 'warn' : 'ok', t('dbImported', { n: fmtCount(r.advisories, locale) }), r.problem_count ? t('dbProblems', { n: r.problem_count }) : undefined);
              await scanDeps();
            } catch (e) { throw new Error(tErr(e)); }
          }} />
      )}
      {dlg?.k === 'project' && (
        <PathDialog id="project" t={t} title={t('addProject')} help={t('addProjectHelp')} label={t('folder')} kind="folder" action={t('add')} onClose={() => setDlg(null)}
          run={async (p) => { try { await saveProjects([...(settings?.projects ?? []), p]); setDlg(null); } catch (e) { throw new Error(tErr(e)); } }} />
      )}
      <Confirm spec={confirm} cancelLabel={t('cancel')} onClose={() => setConfirm(null)} />
    </div>
  );
}

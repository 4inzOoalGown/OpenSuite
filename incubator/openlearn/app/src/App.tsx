import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { api, type Info, type OpenExam, type Question, type Subject, type Topic, type Unfinished } from './api';
import { Menubar, MenuList, type MenuItem, type Tr } from './components';
import { AboutDialog, ExportDialog, ImportDialog, NameDialog, QuestionEditor, ResumeDialog, SettingsDialog, type NameSpec, type QuestionDraft } from './dialogs';
import { ExamView } from './exam';
import { HistoryView } from './history';
import { initialLang, translate } from './i18n';
import { LibraryView } from './library';
import { MaterialView } from './material';
import { localeOf, translateCore, type Lang } from './model';
import { PracticeView } from './practice';
import { loadSettings, saveSettings, type Settings } from './settings';
import { StatsView } from './stats';
import { Confirm, Icon, Toasts, useSplitter, type ConfirmSpec, type Toast } from './ui';

export type View = 'library' | 'practice' | 'exam' | 'history' | 'stats' | 'material';
export interface Scope { subject_id: number | null; topic_id: number | null }
export const VIEWS: View[] = ['library', 'practice', 'exam', 'history', 'stats', 'material'];

function applyTheme(theme: string) {
  if (theme === 'system') document.documentElement.removeAttribute('data-theme');
  else document.documentElement.setAttribute('data-theme', theme);
}

function Brand() {
  return (
    <div className="ol-brand">
      <svg viewBox="0 0 18 18" aria-hidden="true"><rect x="1" y="1" width="16" height="16" rx="3" fill="var(--ou-accent)" /><path d="M9 5.2C7.7 4.3 5.8 4 4 4.2v7.4c1.8-.2 3.7.1 5 1 1.3-.9 3.2-1.2 5-1V4.2c-1.8-.2-3.7.1-5 1zM9 5.2v7.4" fill="none" stroke="var(--ou-accent-text)" strokeWidth="1.2" strokeLinejoin="round" /></svg>
      OpenLearn
    </div>
  );
}

export function App() {
  const [lang, setLang] = useState<Lang>(initialLang);
  const [theme, setTheme] = useState(() => localStorage.getItem('openlearn.theme') ?? 'system');
  const t = useCallback<Tr>((k, v) => translate(lang, k, v), [lang]);
  const locale = localeOf(lang);
  const [settings, setSettings] = useState<Settings>(loadSettings);
  const [info, setInfo] = useState<Info | null>(null);
  const [tree, setTree] = useState<Subject[]>([]);
  const [scope, setScope] = useState<Scope>({ subject_id: null, topic_id: null });
  const [view, setView] = useState<View>(() => (VIEWS.includes(localStorage.getItem('openlearn.view') as View) ? localStorage.getItem('openlearn.view') as View : 'library'));
  const [rev, setRev] = useState(0);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [confirm, setConfirm] = useState<ConfirmSpec | null>(null);
  const [editor, setEditor] = useState<Question | 'new' | QuestionDraft | null>(null);
  const [unfinished, setUnfinished] = useState<Unfinished[] | null>(null);
  const [scheduler, setScheduler] = useState<string | null>(null);
  const [importing, setImporting] = useState(false);
  const [exporting, setExporting] = useState(false);
  const [showSettings, setShowSettings] = useState(false);
  const [about, setAbout] = useState(false);
  const [nameSpec, setNameSpec] = useState<NameSpec | null>(null);
  const [ctx, setCtx] = useState<{ x: number; y: number; items: MenuItem[] } | null>(null);
  const [collapsed, setCollapsed] = useState<number[]>([]);
  const [resume, setResume] = useState<OpenExam | null>(null);
  const [practiceTopic, setPracticeTopic] = useState<{ subject_id: number; topic_id: number; n: number } | null>(null);
  const [sideW, sideHandle] = useSplitter(250, 190, 440, 'before', 'openlearn.sideWidth');
  const searchRef = useRef<HTMLInputElement>(null);

  const toast = useCallback((x: Omit<Toast, 'id'>) => {
    const id = Date.now() + Math.random();
    setToasts((l) => [...l.slice(-2), { ...x, id }]);
    setTimeout(() => setToasts((l) => l.filter((y) => y.id !== id)), x.kind === 'error' ? 9000 : 5000);
  }, []);
  const errText = useCallback((e: unknown) => translateCore(String((e as Error)?.message ?? e), lang), [lang]);
  const fail = useCallback((e: unknown) => toast({ kind: 'error', title: t('failed'), text: errText(e) }), [t, toast, errText]);

  const refresh = useCallback(async () => {
    try { setTree(await api.tree()); } catch (e) { fail(e); }
    setRev((r) => r + 1);
  }, [fail]);

  useEffect(() => {
    api.info().then(setInfo).catch(fail);
    void refresh();
    api.examsUnfinished().then((l) => { if (l.length) setUnfinished(l); }, fail);
  }, []);
  useEffect(() => { api.settingsGet().then((s) => setScheduler(s.scheduler), () => setScheduler(null)); }, [rev]);
  const resumeExam = useCallback(async (id: number) => {
    try {
      const e = await api.examResume(id);
      if (e.status !== 'open') { setView('history'); void refresh(); return true; }
      setResume(e);
      setView('exam');
      return true;
    } catch (e) { fail(e); return false; }
  }, [fail]);
  useEffect(() => { applyTheme(theme); localStorage.setItem('openlearn.theme', theme); }, [theme]);
  useEffect(() => { document.documentElement.lang = lang; localStorage.setItem('openlearn.lang', lang); }, [lang]);
  useEffect(() => { localStorage.setItem('openlearn.view', view); }, [view]);
  useEffect(() => { saveSettings(settings); }, [settings]);
  useEffect(() => {
    if (scope.subject_id !== null && !tree.some((s) => s.id === scope.subject_id)) setScope({ subject_id: null, topic_id: null });
    else if (scope.topic_id !== null && !tree.some((s) => s.topics.some((x) => x.id === scope.topic_id))) setScope({ subject_id: scope.subject_id, topic_id: null });
  }, [tree]);

  const topics = useMemo(() => tree.flatMap((s) => s.topics.map((x) => ({ ...x, subject: s.name }))), [tree]);
  const totals = useMemo(() => topics.reduce((a, x) => ({ q: a.q + x.questions, ai: a.ai + x.ai, due: a.due + x.due }), { q: 0, ai: 0, due: 0 }), [topics]);
  const scopeName = scope.topic_id !== null
    ? (() => { const x = topics.find((y) => y.id === scope.topic_id); return x ? `${x.subject} / ${x.name}` : ''; })()
    : scope.subject_id !== null ? tree.find((s) => s.id === scope.subject_id)?.name ?? '' : t('allSubjects');

  const loadExample = async () => {
    try {
      const r = await api.loadExample();
      toast({ kind: 'ok', title: t('exampleLoaded'), text: t('exampleLoadedText', { n: r.imported }) });
      await refresh();
    } catch (e) { fail(e); }
  };

  const deleteQuestions = (qs: Question[]) => {
    if (!qs.length) return;
    setConfirm({
      title: t('deleteQuestionTitle'),
      body: qs.length === 1 ? t('deleteQuestionBody', { q: qs[0].prompt.slice(0, 120) }) : t('deleteQuestionsBody', { n: qs.length }),
      action: t('delete'), danger: true,
      run: () => { void api.deleteQuestions(qs.map((q) => q.id)).then(() => { toast({ kind: 'ok', title: t('deleted') }); return refresh(); }, fail); },
    });
  };

  const newSubject = () => setNameSpec({ kind: 'subject', name: '' });
  const newTopic = (subject_id?: number) => {
    const sid = subject_id ?? scope.subject_id ?? tree[0]?.id;
    if (sid === undefined || sid === null) { toast({ kind: 'warn', title: t('needSubject') }); return; }
    setNameSpec({ kind: 'topic', subject_id: sid, name: '', weight: 1, factor: 1 });
  };
  const saveName = async (s: NameSpec) => {
    try {
      if (s.kind === 'subject') {
        const id = await api.saveSubject(s.name, s.id);
        setScope({ subject_id: id, topic_id: null });
      } else {
        const id = await api.saveTopic(s.subject_id!, s.name, s.weight ?? 1, s.id, s.factor ?? 1);
        setScope({ subject_id: s.subject_id!, topic_id: id });
      }
      setNameSpec(null);
      await refresh();
    } catch (e) { return errText(e); }
    return null;
  };
  const subjectMenu = (s: Subject, x: number, y: number) => setCtx({ x, y, items: [
    { label: t('newTopic'), onClick: () => newTopic(s.id) },
    { label: t('rename'), onClick: () => setNameSpec({ kind: 'subject', id: s.id, name: s.name }) },
    { sep: true },
    { label: t('deleteSubject'), onClick: () => setConfirm({ title: t('deleteSubject'), body: t('deleteSubjectBody', { name: s.name, n: s.topics.reduce((a, x) => a + x.questions, 0) }), action: t('delete'), danger: true, run: () => { void api.deleteSubject(s.id).then(refresh, fail); } }) },
  ] });
  const topicMenu = (s: Subject, x0: Topic, x: number, y: number) => setCtx({ x, y, items: [
    { label: t('practiseTopic'), onClick: () => { setScope({ subject_id: s.id, topic_id: x0.id }); setView('practice'); } },
    { label: t('editTopic'), onClick: () => setNameSpec({ kind: 'topic', id: x0.id, subject_id: s.id, name: x0.name, weight: x0.weight, factor: x0.factor }) },
    { sep: true },
    { label: t('deleteTopic'), onClick: () => setConfirm({ title: t('deleteTopic'), body: t('deleteTopicBody', { name: x0.name, n: x0.questions }), action: t('delete'), danger: true, run: () => { void api.deleteTopic(x0.id).then(refresh, fail); } }) },
  ] });

  const menus = [
    { label: t('menu.file'), items: [
      { label: t('importQuestions'), kbd: 'Ctrl+I', onClick: () => setImporting(true) },
      { label: t('exportQuestions'), kbd: 'Ctrl+E', onClick: () => setExporting(true), disabled: totals.q === 0 },
      { sep: true },
      { label: t('loadExample'), onClick: () => void loadExample() },
      { sep: true },
      { label: t('settings'), kbd: 'Ctrl+,', onClick: () => setShowSettings(true) },
    ] },
    { label: t('menu.edit'), items: [
      { label: t('newQuestion'), kbd: 'Ctrl+N', onClick: () => setEditor('new'), disabled: !topics.length },
      { sep: true },
      { label: t('newSubject'), onClick: newSubject },
      { label: t('newTopic'), onClick: () => newTopic(), disabled: !tree.length },
    ] },
    { label: t('menu.view'), items: [
      ...VIEWS.map((v, i) => ({ label: t(`view.${v}`), kbd: `Ctrl+${i + 1}`, checked: view === v, onClick: () => setView(v) })),
      { sep: true },
      { label: t('theme.system'), checked: theme === 'system', onClick: () => setTheme('system') },
      { label: t('theme.light'), checked: theme === 'light', onClick: () => setTheme('light') },
      { label: t('theme.dark'), checked: theme === 'dark', onClick: () => setTheme('dark') },
      { sep: true },
      { label: 'English', checked: lang === 'en', onClick: () => setLang('en') },
      { label: 'Deutsch', checked: lang === 'de', onClick: () => setLang('de') },
    ] },
    { label: t('menu.help'), items: [{ label: t('about'), kbd: 'F1', onClick: () => setAbout(true) }] },
  ];

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (document.querySelector('dialog[open]')) return;
      const mod = e.ctrlKey || e.metaKey;
      if (mod && /^[1-6]$/.test(e.key)) { e.preventDefault(); setView(VIEWS[Number(e.key) - 1]); }
      else if (mod && e.key.toLowerCase() === 'n' && topics.length) { e.preventDefault(); setEditor('new'); }
      else if (mod && e.key.toLowerCase() === 'i') { e.preventDefault(); setImporting(true); }
      else if (mod && e.key.toLowerCase() === 'e' && totals.q) { e.preventDefault(); setExporting(true); }
      else if (mod && e.key === ',') { e.preventDefault(); setShowSettings(true); }
      else if (mod && e.key.toLowerCase() === 'f') { e.preventDefault(); setView('library'); setTimeout(() => searchRef.current?.focus(), 0); }
      else if (e.key === 'F1') { e.preventDefault(); setAbout(true); }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [topics.length, totals.q]);

  const common = { t, lang, locale, toast, fail, errText, rev, refresh, tree, scope, settings };

  return (
    <div className="ou-app ol-app">
      <Menubar menus={menus} />
      <div className="ou-toolbar ol-toolbar" role="toolbar" aria-label={t('toolbar')}>
        <Brand />
        <span className="ou-sep" />
        <button className="ou-btn" onClick={() => setEditor('new')} disabled={!topics.length} title={`${t('newQuestion')} (Ctrl+N)`}><Icon name="plus" /><span>{t('newQuestion')}</span></button>
        <button className="ou-btn" onClick={() => setImporting(true)} title={`${t('importQuestions')} (Ctrl+I)`}><Icon name="download" /><span>{t('import')}</span></button>
        <button className="ou-btn" onClick={() => setExporting(true)} disabled={!totals.q} title={`${t('exportQuestions')} (Ctrl+E)`}><Icon name="open" /><span>{t('export')}</span></button>
        <span className="ou-sep" />
        <button className="ou-btn" onClick={() => setView('practice')} title={`${t('view.practice')} (Ctrl+2)`}><Icon name="refresh" /><span>{t('view.practice')}</span>{totals.due > 0 && <span className="ol-count">{totals.due}</span>}</button>
        <button className="ou-btn" onClick={() => setView('exam')} title={`${t('view.exam')} (Ctrl+3)`}><Icon name="clock" /><span>{t('view.exam')}</span></button>
        <span className="ou-grow" />
        <span className="ol-scope" title={scopeName}>{t('scope')}: <b>{scopeName}</b></span>
        <button className="ou-icon-btn" aria-label={t('settings')} title={`${t('settings')} (Ctrl+,)`} onClick={() => setShowSettings(true)}><Icon name="gear" /></button>
      </div>
      <div className="ou-workspace">
        <aside className="ou-panel ou-side ol-side" style={{ flex: `0 0 ${sideW}px` }}>
          <div className="ou-panel-body">
            <nav className="ou-nav" aria-label={t('views')}>
              {VIEWS.map((v, i) => (
                <button key={v} aria-current={view === v ? 'page' : undefined} onClick={() => setView(v)} title={`Ctrl+${i + 1}`} data-view={v}>
                  <Icon name={({ library: 'box', practice: 'refresh', exam: 'clock', history: 'undo', stats: 'filter', material: 'open' } as const)[v]} />
                  <span>{t(`view.${v}`)}</span>
                  {v === 'library' && <span className="ou-count">{totals.q}</span>}
                  {v === 'practice' && totals.due > 0 && <span className="ou-count">{t('dueN', { n: totals.due })}</span>}
                </button>
              ))}
            </nav>
            <div className="ol-tree-head">
              <h4>{t('subjects')}</h4>
              <button className="ou-icon-btn" aria-label={t('newSubject')} title={t('newSubject')} onClick={newSubject}><Icon name="plus" /></button>
            </div>
            <ul className="ol-tree" role="tree" aria-label={t('subjects')}>
              <li role="treeitem" aria-selected={scope.subject_id === null}>
                <button className="ol-row" onClick={() => setScope({ subject_id: null, topic_id: null })}>
                  <span className="ol-twisty" /><span className="ol-name">{t('allSubjects')}</span><span className="ou-count">{totals.q}</span>
                </button>
              </li>
              {tree.map((s) => {
                const open = !collapsed.includes(s.id);
                const n = s.topics.reduce((a, x) => a + x.questions, 0);
                return (
                  <li key={s.id} role="treeitem" aria-expanded={open} aria-selected={scope.subject_id === s.id && scope.topic_id === null}>
                    <button className="ol-row" data-subject={s.name} onClick={() => setScope({ subject_id: s.id, topic_id: null })} onContextMenu={(e) => { e.preventDefault(); subjectMenu(s, e.clientX, e.clientY); }}>
                      <span className="ol-twisty" onClick={(e) => { e.stopPropagation(); setCollapsed((c) => (open ? [...c, s.id] : c.filter((x) => x !== s.id))); }}>
                        <Icon name="chev" className={`ou-icon ${open ? 'ol-open' : ''}`} />
                      </span>
                      <span className="ol-name" title={s.name}>{s.name}</span><span className="ou-count">{n}</span>
                    </button>
                    {open && (
                      <ul role="group">
                        {s.topics.map((x) => (
                          <li key={x.id} role="treeitem" aria-selected={scope.topic_id === x.id}>
                            <button className="ol-row ol-topic" data-topic={x.name} onClick={() => setScope({ subject_id: s.id, topic_id: x.id })} onContextMenu={(e) => { e.preventDefault(); topicMenu(s, x, e.clientX, e.clientY); }}
                              title={`${x.name}\n${t('topicTip', { n: x.questions, ai: x.ai, due: x.due, w: x.weight })}`}>
                              <span className="ol-name">{x.name}</span>
                              {x.due > 0 && <span className="ol-due" title={t('dueN', { n: x.due })}>{x.due}</span>}
                              <span className="ou-count">{x.questions}</span>
                            </button>
                          </li>
                        ))}
                        {!s.topics.length && <li className="ol-side-note">{t('noTopics')}</li>}
                      </ul>
                    )}
                  </li>
                );
              })}
            </ul>
            {!tree.length && (
              <div className="ol-side-note">
                <p>{t('noSubjects')}</p>
                <button className="ou-btn" onClick={() => void loadExample()}>{t('loadExample')}</button>
              </div>
            )}
          </div>
        </aside>
        <div {...sideHandle} aria-label={t('resizeSide')} />
        <main className="ou-panel ol-main">
          <div className="ol-view" hidden={view !== 'library'}>
            <LibraryView {...common} active={view === 'library'} searchRef={searchRef} onEdit={(q) => setEditor(q)} onNew={() => setEditor('new')} onDelete={deleteQuestions} onLoadExample={() => void loadExample()} onImport={() => setImporting(true)} />
          </div>
          <div className="ol-view" hidden={view !== 'practice'}>
            <PracticeView {...common} active={view === 'practice'} pick={practiceTopic} />
          </div>
          <div className="ol-view" hidden={view !== 'exam'}>
            <ExamView {...common} active={view === 'exam'} confirm={setConfirm} resume={resume} onSubmitted={() => { setResume(null); void refresh(); }} onAbandon={() => { setResume(null); toast({ kind: 'ok', title: t('examAbandoned') }); void refresh(); }} />
          </div>
          <div className="ol-view" hidden={view !== 'history'}>
            <HistoryView {...common} active={view === 'history'} confirm={setConfirm} onResume={(id) => void resumeExam(id)} />
          </div>
          <div className="ol-view" hidden={view !== 'stats'}>
            <StatsView {...common} active={view === 'stats'} onPractise={(subject_id, topic_id) => { setScope({ subject_id, topic_id }); setPracticeTopic({ subject_id, topic_id, n: Date.now() }); setView('practice'); }} />
          </div>
          <div className="ol-view" hidden={view !== 'material'}>
            <MaterialView {...common} active={view === 'material'} confirm={setConfirm} onCreate={(d) => setEditor(d)} />
          </div>
          <Toasts items={toasts} dismiss={(id) => setToasts((l) => l.filter((x) => x.id !== id))} />
        </main>
      </div>
      <footer className="ou-statusbar">
        <span>{t('sbQuestions', { n: totals.q })}</span>
        <span className={totals.ai ? 'ol-sb-ai' : undefined}>{t('sbAi', { n: totals.ai })}</span>
        <span>{t('sbDue', { n: totals.due })}</span>
        <span className="ou-grow" />
        {info && <span className="ol-sb-path" title={info.db}>{t('sbDb', { p: info.db })}</span>}
        {scheduler && <span data-k="scheduler">{scheduler === 'fsrs' ? t('sbFsrs') : t('sbAlgorithm')}</span>}
      </footer>
      {ctx && <MenuList items={ctx.items} x={ctx.x} y={ctx.y} label={t('contextMenu')} onClose={() => setCtx(null)} />}
      <Confirm spec={confirm} cancelLabel={t('cancel')} onClose={() => setConfirm(null)} />
      {editor && <QuestionEditor t={t} lang={lang} locale={locale} tree={tree} scope={scope} q={editor === 'new' || !('id' in editor) ? null : editor} draft={editor !== 'new' && !('id' in editor) ? editor : null} errText={errText}
        onClose={() => setEditor(null)} onSaved={(q, isNew) => { setEditor(null); toast({ kind: 'ok', title: isNew ? t('questionCreated') : t('questionSaved'), text: q.prompt.slice(0, 80) }); void refresh(); }} />}
      {importing && <ImportDialog t={t} lang={lang} locale={locale} errText={errText} onClose={() => setImporting(false)} onImported={(r) => { setImporting(false); toast({ kind: 'ok', title: t('imported'), text: t('importedText', { n: r.imported, d: r.skipped_duplicates, e: r.skipped_invalid }) }); void refresh(); }} />}
      {exporting && <ExportDialog t={t} tree={tree} scope={scope} errText={errText} onClose={() => setExporting(false)} onDone={(text) => { setExporting(false); toast({ kind: 'ok', title: t('exported'), text }); }} />}
      {showSettings && <SettingsDialog t={t} lang={lang} setLang={setLang} theme={theme} setTheme={setTheme} settings={settings} setSettings={setSettings} info={info} errText={errText} onClose={() => setShowSettings(false)} onDbSaved={() => void refresh()} />}
      {unfinished && <ResumeDialog t={t} locale={locale} items={unfinished} errText={errText}
        onResume={(id) => { void resumeExam(id).then((ok) => ok && setUnfinished(null)); }}
        onAbandoned={(id) => { setUnfinished((l) => { const r = (l ?? []).filter((x) => x.id !== id); return r.length ? r : null; }); toast({ kind: 'ok', title: t('examAbandoned') }); void refresh(); }}
        onClose={() => setUnfinished(null)} />}
      {about && <AboutDialog t={t} info={info} onClose={() => setAbout(false)} />}
      {nameSpec && <NameDialog t={t} spec={nameSpec} tree={tree} onClose={() => setNameSpec(null)} onSave={saveName} />}
    </div>
  );
}

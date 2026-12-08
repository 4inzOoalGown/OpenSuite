// OpenFile: Dateimanager mit zwei Bereichen, Tabs, Vorschau, Aufträgen und Werkzeugen
import { useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import './filemanager.css';
import { I } from './icons';
import {
  browserCopy, browserFile, browserMkdir, browserNewFile, browserRemove, browserRename, browserRoots, browserWrite, cleanErr, fm, forgetBrowserRoot, hasFm, hasFsAccess,
  listBrowser, listDav, listLocal, listSftp, onEvent, pickBrowserRoot, remoteJoin, restoreBrowserRoots, runJob, walkBrowser, type InitInfo, type OpSnap, type SftpConn,
} from './api';
import { baseName, extOf, filterEntries, formatDate, formatSize, joinPath, nameProblem, parentPath, sortEntries, stemOf, toolsFor, type Entry, type SortKey } from './logic';
import { archiveChildren, canWrite, EMPTY, HOME, isLocalish, locKey, locTitle, newId, newTab, parentLoc, sameLoc, type Loc, type PaneState, type Tab, type TabData } from './model';
import { addrText, Pane, type PaneApi } from './Pane';
import { Preview, type PreviewSource } from './Preview';
import { AnalyzeTool, ChecksumTool, CompareTool, DupesTool, FileCompareTool, HistoryTool, IndexTool, RenameTool, type ToolEnv } from './tools';
import { NetTool, saveModule, type Vault } from './net';
import { CompressDialog, ConflictDialog, Palette, PropsDialog, SEARCH_DEFAULTS, searchArgs, SearchDialog, type Cmd, type SearchQ } from './dialogs';
import { confirmDlg, ContextMenu, DialogHost, Progress, promptDlg, Splitter, type MenuItem } from './ui';
import { desktop } from '../../suite/platform';
import { moduleSettings } from '../../suite/settings';

interface Fav { name: string; loc: Loc }
interface Saved {
  panes: { tabs: { loc: Loc; sort: SortKey; desc: boolean; view: 'details' | 'tiles' }[]; active: number }[]; activePane: number; dual: boolean; showHidden: boolean;
  preview: boolean; previewW: number; sideW: number; favorites: Fav[]; recent: Loc[]; sftp: SftpConn[]; verify: boolean; searchQ: SearchQ;
}
const START: Loc = hasFm ? HOME : { kind: 'browser', path: '/' };
const DEFAULTS: Saved = { panes: [{ tabs: [{ loc: START, sort: 'name', desc: false, view: 'details' }], active: 0 }, { tabs: [{ loc: START, sort: 'name', desc: false, view: 'details' }], active: 0 }], activePane: 0, dual: true, showHidden: false, preview: true, previewW: 340, sideW: 210, favorites: [], recent: [], sftp: [], verify: false, searchQ: SEARCH_DEFAULTS };
const MEDIA_EXT = /\.(mp3|wav|ogg|oga|opus|flac|m4a|aac|weba|mp4|m4v|webm|mkv|mov|ogv)$/i;
const ARCHIVE_EXT = /\.(zip|7z|tar|tgz|tbz2|txz|gz|bz2|xz|rar|jar|cab|iso)$/i;
const okLoc = (l: Loc) => (hasFm ? l.kind !== 'browser' : l.kind === 'browser') && l.kind !== 'search';

function loadSaved(): Saved {
  const s = moduleSettings<Saved>('filemanager', DEFAULTS);
  const panes = [0, 1].map((i) => {
    const p = s.panes?.[i] || DEFAULTS.panes[i];
    const tabs = (p.tabs || []).filter((t) => t && t.loc && okLoc(t.loc)).map((t) => newTab(t.loc, t));
    return tabs.length ? { tabs, active: Math.min(p.active || 0, tabs.length - 1) } : { tabs: [newTab(START)], active: 0 };
  });
  return { ...DEFAULTS, ...s, panes: panes as any, favorites: (s.favorites || []).filter((f) => okLoc(f.loc)), recent: (s.recent || []).filter(okLoc) };
}

interface Lister { cancel: () => void; done: Promise<{ total: number; ms: number; note?: string }> }

export default function FileManagerModule() {
  const saved = useMemo(loadSaved, []);
  const [info, setInfo] = useState<InitInfo | null>(null);
  const [initErr, setInitErr] = useState('');
  const [panes, setPanes] = useState<PaneState[]>(saved.panes as unknown as PaneState[]);
  const [ap, setAp] = useState(saved.activePane === 1 && saved.dual ? 1 : 0);
  const [dual, setDual] = useState(saved.dual);
  const [showHidden, setShowHidden] = useState(saved.showHidden);
  const [preview, setPreview] = useState(saved.preview);
  const [previewW, setPreviewW] = useState(saved.previewW);
  const [sideW, setSideW] = useState(saved.sideW);
  const [favs, setFavs] = useState<Fav[]>(saved.favorites);
  const [recent, setRecent] = useState<Loc[]>(saved.recent);
  const [sftp, setSftp] = useState<SftpConn[]>(saved.sftp);
  const [verify, setVerify] = useState(saved.verify);
  const [searchQ, setSearchQ] = useState<SearchQ>({ ...SEARCH_DEFAULTS, ...saved.searchQ });
  const [data, setData] = useState<Record<string, TabData>>({});
  const [ops, setOps] = useState<OpSnap[]>([]);
  const [queueOpen, setQueueOpen] = useState(false);
  const [clip, setClip] = useState<{ cut: boolean; loc: Loc; items: Entry[] } | null>(null);
  const [vault, setVault] = useState<Vault | null>(null);
  const [menu, setMenu] = useState<{ x: number; y: number; items: MenuItem[] } | null>(null);
  const [dlg, setDlg] = useState<ReactNode>(null);
  const [palette, setPalette] = useState(false);
  const [toasts, setToasts] = useState<{ id: string; msg: string; bad?: boolean }[]>([]);
  const [sig, setSig] = useState({ addr: 0, filter: 0, list: 0 });
  const [roots, setRoots] = useState<string[]>([]);
  const [indexOk, setIndexOk] = useState(false);
  const [pv, setPv] = useState<PreviewSource | null>(null);
  const [netOpen, setNetOpen] = useState(false);

  const loaders = useRef(new Map<string, { key: string; cancel: () => void }>());
  const pendingFocus = useRef(new Map<string, string>());
  const archives = useRef(new Map<string, any[]>());
  const afterOp = useRef(new Map<string, (status: string) => void>());
  const drag = useRef<{ loc: Loc; items: Entry[] } | null>(null);
  const typeahead = useRef({ s: '', t: 0 });
  const S = useRef<any>({});

  const tabOf = (p: number) => panes[p].tabs[panes[p].active];
  const dataOf = (p: number) => data[tabOf(p).id] || EMPTY;
  const t0 = tabOf(0), t1 = tabOf(1);
  const d0 = data[t0.id] || EMPTY, d1 = data[t1.id] || EMPTY;
  const sorted0 = useMemo(() => t0.loc.kind === 'home' ? d0.entries : sortEntries(d0.entries, t0.sort, t0.desc), [d0.entries, t0.sort, t0.desc, t0.loc.kind]);
  const sorted1 = useMemo(() => t1.loc.kind === 'home' ? d1.entries : sortEntries(d1.entries, t1.sort, t1.desc), [d1.entries, t1.sort, t1.desc, t1.loc.kind]);
  const items0 = useMemo(() => filterEntries(sorted0, t0.filter, showHidden), [sorted0, t0.filter, showHidden]);
  const items1 = useMemo(() => filterEntries(sorted1, t1.filter, showHidden), [sorted1, t1.filter, showHidden]);
  const itemsOf = (p: number) => (p === 0 ? items0 : items1);
  const fIdx0 = useMemo(() => (d0.focus ? items0.findIndex((e) => e.path === d0.focus) : -1), [items0, d0.focus]);
  const fIdx1 = useMemo(() => (d1.focus ? items1.findIndex((e) => e.path === d1.focus) : -1), [items1, d1.focus]);
  const fIdxOf = (p: number) => (p === 0 ? fIdx0 : fIdx1);
  const sel0 = useMemo(() => d0.sel.size ? items0.filter((e) => d0.sel.has(e.path)) : [], [items0, d0.sel]);
  const sel1 = useMemo(() => d1.sel.size ? items1.filter((e) => d1.sel.has(e.path)) : [], [items1, d1.sel]);
  const selOf = (p: number) => (p === 0 ? sel0 : sel1);
  const focusedOf = (p: number) => itemsOf(p)[fIdxOf(p)] || null;
  const other = dual ? 1 - ap : -1;
  S.current = { panes, ap, data };

  const note = (msg: string, bad = false) => { const id = newId(); setToasts((t) => [...t.slice(-3), { id, msg, bad }]); setTimeout(() => setToasts((t) => t.filter((x) => x.id !== id)), bad ? 9000 : 4500); };
  const connName = (id: string) => vault?.conns.find((c) => c.id === id)?.name || sftp.find((c) => c.id === id)?.name || 'Verbindung';
  const davConn = (id?: string) => { const c = vault?.conns.find((x) => x.id === id); if (!c) throw new Error('Tresor gesperrt oder Verbindung gelöscht: Netzwerk öffnen und Master-Passwort eingeben'); return c; };
  const sftpConn = (id?: string) => { const c = sftp.find((x) => x.id === id); if (!c) throw new Error('SFTP-Verbindung gibt es nicht mehr'); return c; };
  const rel = (p: string) => p.replace(/^\/+/, '');

  // Start
  useEffect(() => {
    if (hasFm) {
      fm.init().then((i) => { setInfo(i); setOps(i.ops); }, (e) => setInitErr(cleanErr(e)));
      fm.indexList().then((l) => setIndexOk(l.length > 0), () => {});
    } else if (hasFsAccess) restoreBrowserRoots().then(setRoots);
    const off = onEvent((m) => {
      if (m.type === 'op') setOps((o) => { const i = o.findIndex((x) => x.id === m.op.id); if (i < 0) return [...o, m.op]; const n = o.slice(); n[i] = m.op; return n; });
      else if (m.type === 'ops') setOps(m.ops);
      else if (m.type === 'op-done') {
        const cb = afterOp.current.get(m.id); if (cb) { afterOp.current.delete(m.id); cb(m.status); }
        if (m.status === 'fehler') note('Auftrag mit Fehlern beendet, siehe Aufträge', true);
        S.current.reload(true);
      }
    });
    const iv = hasFm ? setInterval(() => { if (document.visibilityState === 'visible') fm.drives().then((d) => setInfo((i) => (i && JSON.stringify(i.drives) !== JSON.stringify(d) ? { ...i, drives: d } : i)), () => {}); }, 8000) : 0;
    let lastFocus = Date.now();
    const onFocus = () => { if (Date.now() - lastFocus > 2000) S.current.reload(true, true); lastFocus = Date.now(); };
    addEventListener('focus', onFocus);
    const endDrag = () => { drag.current = null; };
    addEventListener('dragend', endDrag);
    return () => { off(); clearInterval(iv); removeEventListener('focus', onFocus); removeEventListener('dragend', endDrag); loaders.current.forEach((l) => l.cancel()); };
  }, []);

  // Einstellungen speichern
  const savedJson = JSON.stringify({
    panes: panes.map((p) => { const tabs = p.tabs.filter((t) => t.loc.kind !== 'search'); return { tabs: (tabs.length ? tabs : [newTab(START)]).map((t) => ({ loc: t.loc, sort: t.sort, desc: t.desc, view: t.view })), active: Math.max(0, tabs.indexOf(p.tabs[p.active])) }; }),
    activePane: ap, dual, showHidden, preview, previewW, sideW, favorites: favs, recent, sftp, verify, searchQ,
  } satisfies Saved);
  useEffect(() => {
    const t = setTimeout(() => saveModule('filemanager', JSON.parse(savedJson)), 500);
    return () => clearTimeout(t);
  }, [savedJson]);

  const patch = (id: string, f: (d: TabData) => TabData) => setData((all) => ({ ...all, [id]: f(all[id] || EMPTY) }));

  function homeEntries(): Entry[] {
    if (!info) return [];
    const sp = info.special.map((s) => ({ name: s.name, path: s.path, dir: true, size: 0, mtime: 0, where: s.path }));
    const dr = info.drives.map((d) => ({ name: d.name || d.path, path: d.path, dir: true, size: d.size, mtime: 0, where: d.size ? `${formatSize(d.free)} frei von ${formatSize(d.size)}` : d.remote || '' }));
    const seen = new Set<string>();
    return [...sp, ...dr].filter((e) => !seen.has(e.path) && !!seen.add(e.path));
  }

  function listLoc(loc: Loc, onChunk: (e: Entry[]) => void, onCount: (n: number) => void): Lister {
    const t0 = performance.now();
    const flag = { aborted: false };
    const simple = (f: () => Promise<Entry[] | number>, note?: () => string): Lister => ({ cancel: () => { flag.aborted = true; }, done: f().then((r) => { if (Array.isArray(r)) { onChunk(r); return { total: r.length, ms: performance.now() - t0, note: note?.() }; } return { total: r, ms: performance.now() - t0, note: note?.() }; }) });
    switch (loc.kind) {
      case 'home': return simple(async () => homeEntries());
      case 'local': return listLocal(loc.path, onChunk);
      case 'browser': return loc.path === '/' ? simple(async () => browserRoots().map((k) => ({ name: k, path: '/' + k, dir: true, size: 0, mtime: 0 }))) : simple(() => listBrowser(loc.path, (e) => { if (!flag.aborted) onChunk(e); }));
      case 'dav': return simple(() => listDav(davConn(loc.conn), loc.path || '/'));
      case 'sftp': return simple(() => listSftp(sftpConn(loc.conn), loc.path || '/'));
      case 'archive': return simple(async () => {
        let all = archives.current.get(loc.path);
        if (!all) { all = (await fm.archiveList(loc.path)).entries; archives.current.set(loc.path, all); if (archives.current.size > 8) archives.current.delete(archives.current.keys().next().value!); }
        return archiveChildren(all, loc.sub || '');
      });
      case 'search': {
        const q = loc.q!;
        const toE = (x: any): Entry => ({ name: x.name, path: x.path, dir: x.dir, link: x.link, size: x.size, mtime: x.mtime, where: parentPath(x.path) || '' });
        let scanned = 0, hits = 0;
        if (!hasFm) return simple(async () => {
          const a = searchArgs(q);
          const words = q.name.toLowerCase().split(/\s+/).filter(Boolean);
          const re = q.regex && q.name ? new RegExp(q.name, q.caseSensitive ? '' : 'i') : /[*?]/.test(q.name) ? new RegExp('^(' + q.name.split(/\s*;\s*/).map((g) => g.replace(/[.+^${}()|[\]\\]/g, '\\$&').replace(/\*/g, '.*').replace(/\?/g, '.')).join('|') + ')$', 'i') : null;
          let n = 0, found = 0, batch: Entry[] = [];
          for (const root of loc.roots || []) for await (const e of walkBrowser(root, flag)) {
            n++; if (n % 500 === 0) onCount(n);
            if (a.type === 'file' && e.dir) continue;
            if (a.type === 'dir' && !e.dir) continue;
            if (re ? !re.test(e.name) : !words.every((w) => e.name.toLowerCase().includes(w))) continue;
            if (a.exts.length && (e.dir || !a.exts.includes(extOf(e.name)))) continue;
            if (!e.dir && ((a.minSize != null && e.size < a.minSize) || (a.maxSize != null && e.size > a.maxSize))) continue;
            if ((a.after && e.mtime < a.after) || (a.before && e.mtime > a.before)) continue;
            if (a.text && (e.dir || !e.file || e.size > 20 * 1048576 || !(await e.file.text()).toLowerCase().includes(a.text.toLowerCase()))) continue;
            batch.push({ ...toE(e), where: parentPath(e.path) || '' }); found++;
            if (batch.length >= 100) { onChunk(batch); batch = []; }
          }
          onChunk(batch);
          scanned = n; hits = found;
          return found;
        }, () => `${hits.toLocaleString('de-CH')} Treffer in ${scanned.toLocaleString('de-CH')} Einträgen`);
        const j = loc.index ? runJob<any>('queryIndex', { q: searchArgs(q) }, { onPartial: (x) => onChunk(x.map(toE)) }) : runJob<any>('search', { ...searchArgs(q), roots: loc.roots }, { onPartial: (x) => onChunk(x.map(toE)), onProgress: (p) => p.count && onCount(p.count) });
        return { cancel: j.cancel, done: j.done.then((r) => ({ total: r.count ?? r.found, ms: r.ms, note: `${r.found.toLocaleString('de-CH')} Treffer${r.count ? ` in ${r.count.toLocaleString('de-CH')} Einträgen` : ''}, ${(r.ms / 1000).toFixed(1)} s${r.limited ? ' (Höchstzahl erreicht, Suche eingrenzen)' : ''}${r.errorCount ? `, ${r.errorCount} nicht lesbar` : ''}` })) };
      }
    }
  }

  function load(tab: Tab, keep = false) {
    const key = locKey(tab.loc);
    loaders.current.get(tab.id)?.cancel();
    if (keep && tab.loc.kind === 'archive') archives.current.delete(tab.loc.path);
    let cancelled = false, timer: any = 0;
    const buf: Entry[] = [];
    const prev = S.current.data[tab.id] as TabData | undefined;
    const progressive = !(keep && prev && prev.key === key);
    patch(tab.id, (d) => (progressive ? { ...EMPTY, sel: new Set(), key, loading: true } : { ...d, loading: true, error: '' }));
    const flush = () => { timer = 0; if (cancelled || !buf.length) return; const add = buf.splice(0); patch(tab.id, (d) => (d.key === key ? { ...d, entries: d.entries.concat(add) } : d)); };
    const finishFocus = (d: TabData, entries: Entry[]): TabData => {
      const pf = pendingFocus.current.get(tab.id);
      if (pf) { pendingFocus.current.delete(tab.id); if (entries.some((e) => e.path === pf)) return { ...d, focus: pf, anchor: pf, sel: new Set([pf]) }; }
      return d;
    };
    const lister = listLoc(tab.loc, (chunk) => {
      if (cancelled) return;
      for (const e of chunk) buf.push(e);
      if (progressive && !timer) timer = setTimeout(flush, 120);
    }, (n) => { if (!cancelled) patch(tab.id, (d) => (d.key === key ? { ...d, total: n } : d)); });
    loaders.current.set(tab.id, { key, cancel: () => { cancelled = true; clearTimeout(timer); lister.cancel(); } });
    lister.done.then((r) => {
      if (cancelled) return;
      clearTimeout(timer);
      if (progressive) {
        const add = buf.splice(0);
        patch(tab.id, (d) => { if (d.key !== key) return d; const entries = add.length ? d.entries.concat(add) : d.entries; return finishFocus({ ...d, entries, loading: false, error: '', ms: r.ms, total: r.total, note: r.note }, entries); });
      } else {
        const all = buf.splice(0);
        patch(tab.id, (d) => {
          const names = new Set(all.map((e) => e.path));
          const sel = new Set([...d.sel].filter((p) => names.has(p)));
          return finishFocus({ ...d, key, entries: all, loading: false, error: '', ms: r.ms, total: r.total, note: r.note, sel, focus: names.has(d.focus) ? d.focus : '' }, all);
        });
      }
    }, (e) => {
      if (cancelled) return;
      clearTimeout(timer); flush();
      patch(tab.id, (d) => ({ ...d, key, loading: false, error: cleanErr(e), entries: progressive ? d.entries : [] }));
    });
  }

  const visible = [t0, ...(dual ? [t1] : [])];
  const visKey = visible.map((t) => t.id + '§' + locKey(t.loc)).join('\n');
  useEffect(() => {
    if (hasFm && !info) return;
    for (const t of visible) { const l = loaders.current.get(t.id); if (!l || l.key !== locKey(t.loc) || S.current.data[t.id]?.error) load(t); }
  }, [visKey, !!info]);
  useEffect(() => { if (vault) for (const t of visible) if (t.loc.kind === 'dav') load(t); }, [vault]);
  const drivesSeen = useRef<unknown>(null);
  useEffect(() => { if (!info) return; const first = !drivesSeen.current; drivesSeen.current = info.drives; if (!first) for (const t of visible) if (t.loc.kind === 'home') load(t, true); }, [info?.drives]);

  S.current.reload = reloadVisible;
  function reloadVisible(keep = true, onlyLocal = false) {
    const { panes: ps } = S.current;
    const vis = [ps[0].tabs[ps[0].active], ...(dualRef.current ? [ps[1].tabs[ps[1].active]] : [])] as Tab[];
    for (const t of vis) if (t.loc.kind !== 'search' && (!onlyLocal || t.loc.kind === 'local')) load(t, keep);
  }
  const dualRef = useRef(dual); dualRef.current = dual;

  // Navigation
  const updTab = (p: number, f: (t: Tab) => Tab) => setPanes((ps) => ps.map((pn, i) => (i !== p ? pn : { ...pn, tabs: pn.tabs.map((t, k) => (k === pn.active ? f(t) : t)) })));
  function addRecent(loc: Loc) {
    if (loc.kind === 'search' || loc.kind === 'home' || loc.kind === 'archive') return;
    setRecent((r) => [loc, ...r.filter((x) => !sameLoc(x, loc))].slice(0, 15));
  }
  function navigate(p: number, loc: Loc) {
    updTab(p, (t) => (sameLoc(t.loc, loc) ? t : { ...t, loc, back: [...t.back, t.loc].slice(-60), fwd: [], filter: '' }));
    addRecent(loc);
    if (sameLoc(tabOf(p).loc, loc)) load(tabOf(p), true);
  }
  function goUp(p: number) {
    const t = tabOf(p), up = parentLoc(t.loc);
    if (!up) return;
    if (t.loc.kind === 'local' || t.loc.kind === 'browser' || t.loc.kind === 'dav' || t.loc.kind === 'sftp') pendingFocus.current.set(t.id, t.loc.path);
    else if (t.loc.kind === 'archive') pendingFocus.current.set(t.id, t.loc.sub || t.loc.path);
    navigate(p, up);
  }
  function goBack(p: number) { updTab(p, (t) => (t.back.length ? { ...t, loc: t.back[t.back.length - 1], back: t.back.slice(0, -1), fwd: [t.loc, ...t.fwd] } : t)); }
  function goFwd(p: number) { updTab(p, (t) => (t.fwd.length ? { ...t, loc: t.fwd[0], fwd: t.fwd.slice(1), back: [...t.back, t.loc] } : t)); }
  function openTab(p: number, loc: Loc, focus = true) {
    setPanes((ps) => ps.map((pn, i) => (i !== p ? pn : { tabs: [...pn.tabs.slice(0, pn.active + 1), newTab(loc, pn.tabs[pn.active]), ...pn.tabs.slice(pn.active + 1)], active: focus ? pn.active + 1 : pn.active })));
    if (!dual && p === 1) setDual(true);
    setAp(p);
  }
  function closeTab(p: number, i: number) {
    const pn = panes[p];
    if (pn.tabs.length === 1) return;
    loaders.current.get(pn.tabs[i].id)?.cancel(); loaders.current.delete(pn.tabs[i].id);
    setData((d) => { const n = { ...d }; delete n[pn.tabs[i].id]; return n; });
    setPanes((ps) => ps.map((x, k) => (k !== p ? x : { tabs: x.tabs.filter((_, j) => j !== i), active: Math.max(0, x.active > i || x.active === x.tabs.length - 1 ? x.active - 1 : x.active) })));
  }
  function entryLoc(loc: Loc, e: Entry): Loc | null {
    if (!e.dir) return null;
    switch (loc.kind) {
      case 'home': case 'local': case 'search': return { kind: 'local', path: e.path };
      case 'browser': return { kind: 'browser', path: e.path };
      case 'dav': case 'sftp': return { ...loc, path: e.path };
      case 'archive': return { ...loc, sub: e.path };
    }
  }
  function navText(p: number, text: string) {
    const t = text.trim().replace(/^"(.*)"$/, '$1');
    if (!t) return;
    const cur = tabOf(p).loc;
    if ((cur.kind === 'dav' || cur.kind === 'sftp') && !/^[A-Za-z]:|^\\\\/.test(t)) { const m = t.match(/^[^:/]+:(\/.*)$/); navigate(p, { ...cur, path: m ? m[1] : t.startsWith('/') ? t : '/' + t }); return; }
    if (!hasFm) { navigate(p, { kind: 'browser', path: t.startsWith('/') ? t : '/' + t }); return; }
    if (/^dieser pc$/i.test(t)) { navigate(p, HOME); return; }
    const home = info?.home || '';
    const path = t === '~' ? home : t.startsWith('~') ? joinPath(home, t.slice(2)) : t;
    if (!/^([A-Za-z]:|\\\\|\/)/.test(path)) { note('Bitte einen vollständigen Pfad eingeben, z. B. C:\\Daten', true); return; }
    navigate(p, { kind: 'local', path: /^[A-Za-z]:$/.test(path) ? path + '\\' : path });
  }

  // Auswahl
  const setSel = (p: number, f: (d: TabData) => Partial<TabData>) => patch(tabOf(p).id, (d) => ({ ...d, ...f(d) }));
  function rowDown(p: number, ev: React.MouseEvent, i: number) {
    if (ap !== p) setAp(p);
    const items = itemsOf(p), e = items[i];
    if (!e) return;
    if (ev.button === 2) { setSel(p, (d) => (d.sel.has(e.path) ? { focus: e.path } : { sel: new Set([e.path]), focus: e.path, anchor: e.path })); return; }
    if (ev.button !== 0) return;
    if (ev.shiftKey) {
      setSel(p, (d) => { const a = Math.max(0, items.findIndex((x) => x.path === d.anchor)); const [lo, hi] = a < i ? [a, i] : [i, a]; const s = ev.ctrlKey ? new Set(d.sel) : new Set<string>(); for (let k = lo; k <= hi; k++) s.add(items[k].path); return { sel: s, focus: e.path }; });
    } else if (ev.ctrlKey || ev.metaKey) {
      setSel(p, (d) => { const s = new Set(d.sel); s.has(e.path) ? s.delete(e.path) : s.add(e.path); return { sel: s, focus: e.path, anchor: e.path }; });
    } else setSel(p, (d) => (d.sel.has(e.path) && d.sel.size > 1 ? { focus: e.path, anchor: e.path } : { sel: new Set([e.path]), focus: e.path, anchor: e.path }));
  }
  function moveFocus(p: number, ni: number, ev: { shiftKey: boolean; ctrlKey: boolean }) {
    const items = itemsOf(p);
    if (!items.length) return;
    ni = Math.max(0, Math.min(items.length - 1, ni));
    const e = items[ni];
    if (ev.shiftKey) setSel(p, (d) => { const a = Math.max(0, items.findIndex((x) => x.path === (d.anchor || d.focus))); const [lo, hi] = a < ni ? [a, ni] : [ni, a]; const s = new Set<string>(); for (let k = lo; k <= hi; k++) s.add(items[k].path); return { sel: s, focus: e.path, anchor: d.anchor || d.focus }; });
    else if (ev.ctrlKey) setSel(p, () => ({ focus: e.path }));
    else setSel(p, () => ({ sel: new Set([e.path]), focus: e.path, anchor: e.path }));
  }
  function listKey(p: number, ev: React.KeyboardEvent) {
    const items = itemsOf(p), i = fIdxOf(p), cols = (ev as any).cols || 1;
    const page = Math.max(1, Math.floor(((ev.currentTarget as HTMLElement).clientHeight || 500) / (cols > 1 ? 128 : 26)) - 1) * cols;
    const k = ev.key;
    const nav = (n: number) => { ev.preventDefault(); moveFocus(p, n, ev); };
    if (ev.altKey) return;
    if (k === 'ArrowDown') nav(i < 0 ? 0 : i + cols);
    else if (k === 'ArrowUp') nav(i < 0 ? 0 : i - cols);
    else if (k === 'ArrowRight' && cols > 1) nav(i + 1);
    else if (k === 'ArrowLeft' && cols > 1) nav(i - 1);
    else if (k === 'PageDown') nav(i + page);
    else if (k === 'PageUp') nav(i - page);
    else if (k === 'Home') nav(0);
    else if (k === 'End') nav(items.length - 1);
    else if (k === 'Enter' && !ev.ctrlKey && !ev.shiftKey) { ev.preventDefault(); const e = items[i]; if (e) openEntry(p, e); }
    else if (k === 'Backspace') { ev.preventDefault(); goUp(p); }
    else if (k === ' ' && ev.ctrlKey) { ev.preventDefault(); const e = items[i]; if (e) setSel(p, (d) => { const s = new Set(d.sel); s.has(e.path) ? s.delete(e.path) : s.add(e.path); return { sel: s }; }); }
    else if (k === ' ') { ev.preventDefault(); setPreview((x) => !x); }
    else if (k === 'Escape') { setSel(p, () => ({ sel: new Set() })); }
    else if (k.length === 1 && !ev.ctrlKey && !ev.metaKey) {
      const ta = typeahead.current, now = Date.now();
      ta.s = now - ta.t > 900 ? k.toLowerCase() : ta.s + k.toLowerCase(); ta.t = now;
      const start = ta.s.length === 1 ? i + 1 : Math.max(0, i);
      const n = items.length;
      for (let x = 0; x < n; x++) { const j = (start + x) % n; if (items[j].name.toLowerCase().startsWith(ta.s)) { moveFocus(p, j, { shiftKey: false, ctrlKey: false }); break; } }
    }
  }

  // Öffnen
  async function tempDir() {
    if (!info) throw new Error('Noch nicht bereit');
    const name = 'OpenFile-Vorschau';
    const p = joinPath(info.temp, name);
    try { await fm.props(p); } catch { await fm.mkdir(info.temp, name); }
    return p;
  }
  function whenDone(id: string, f: () => void) { afterOp.current.set(id, (st) => { if (st === 'fertig') f(); else note('Konnte nicht geholt werden, siehe Aufträge', true); }); }
  async function openEntry(p: number, e: Entry) {
    const loc = tabOf(p).loc;
    const dl = entryLoc(loc, e);
    if (dl) { navigate(p, dl); return; }
    try {
      if (isLocalish(loc) || loc.kind === 'home') {
        if (hasFm && ARCHIVE_EXT.test(e.name) && (extOf(e.name) === 'zip' || info?.archive['7z'].read || info?.archive.tar.read)) { navigate(p, { kind: 'archive', path: e.path, sub: '' }); return; }
        await fm.openDefault(e.path);
      } else if (loc.kind === 'browser') {
        const f = await browserFile(e.path); const u = URL.createObjectURL(f); window.open(u, '_blank'); setTimeout(() => URL.revokeObjectURL(u), 60000);
      } else if (loc.kind === 'archive') {
        const dir = await tempDir();
        const id = await fm.extract(loc.path, dir, { entries: [e.path], policy: 'overwrite', stripPrefix: loc.sub ? loc.sub + '/' : '' });
        whenDone(id, () => fm.openDefault(joinPath(dir, e.name)).catch((x) => note(cleanErr(x), true)));
      } else if (loc.kind === 'dav' || loc.kind === 'sftp') {
        const dir = await tempDir();
        const it = [{ path: loc.kind === 'dav' ? rel(e.path) : e.path, name: e.name, size: e.size }];
        const id = loc.kind === 'dav' ? await fm.davDownload(davConn(loc.conn), it, dir, { policy: 'overwrite' }) : await fm.sftpDownload(sftpConn(loc.conn), it, dir, { policy: 'overwrite' });
        note('Wird heruntergeladen und dann geöffnet …');
        whenDone(id, () => fm.openDefault(joinPath(dir, e.name)).catch((x) => note(cleanErr(x), true)));
      }
    } catch (x) { note(cleanErr(x), true); }
  }

  // Übertragen
  const driveOf = (p: string) => (/^[A-Za-z]:/.test(p) ? p.slice(0, 2).toUpperCase() : p.startsWith('\\\\') ? p.split('\\').slice(0, 4).join('\\').toLowerCase() : (info?.drives.filter((d) => p.startsWith(d.path)).sort((a, b) => b.path.length - a.path.length)[0]?.path || '/'));
  async function transfer(src: Loc, items: Entry[], dst: Loc, move: boolean): Promise<boolean> {
    if (!items.length) return false;
    const sk = src.kind === 'search' || src.kind === 'home' ? 'local' : src.kind;
    const o = { policy: 'ask', verify };
    try {
      if (!canWrite(dst)) throw new Error(dst.kind === 'archive' ? 'In ein Archiv kann nicht direkt geschrieben werden. Zum Ergänzen neu packen.' : 'Hier kann nichts abgelegt werden');
      if (sk === 'local' && dst.kind === 'local') {
        if (items.some((e) => dst.path === e.path || dst.path.startsWith(e.path + (info?.sep || '/')))) throw new Error('Ein Ordner kann nicht in sich selbst kopiert werden');
        await (move ? fm.move : fm.copy)(items.map((e) => e.path), dst.path, o);
      } else if (sk === 'local' && (dst.kind === 'dav' || dst.kind === 'sftp')) {
        const files = items.filter((e) => !e.dir);
        if (files.length < items.length) note('Ordner werden nicht hochgeladen, nur Dateien.', true);
        if (!files.length) return false;
        if (dst.kind === 'dav') await fm.davUpload(davConn(dst.conn), rel(dst.path), files.map((e) => e.path), { policy: 'ask' });
        else await fm.sftpUpload(sftpConn(dst.conn), dst.path || '/', files.map((e) => e.path), { policy: 'ask' });
        if (move) note('Hochladen kopiert. Die Originale bleiben, bis der Upload geprüft ist.');
      } else if ((sk === 'dav' || sk === 'sftp') && dst.kind === 'local') {
        const files = items.filter((e) => !e.dir);
        if (files.length < items.length) note('Ordner werden nicht heruntergeladen, nur Dateien.', true);
        if (!files.length) return false;
        const it = files.map((e) => ({ path: sk === 'dav' ? rel(e.path) : e.path, name: e.name, size: e.size }));
        if (sk === 'dav') await fm.davDownload(davConn(src.conn), it, dst.path, { policy: 'ask' }); else await fm.sftpDownload(sftpConn(src.conn), it, dst.path, { policy: 'ask' });
        if (move) note('Heruntergeladen. Auf dem Server wurde nichts gelöscht.');
      } else if (sk === dst.kind && (sk === 'dav' || sk === 'sftp') && src.conn === dst.conn) {
        if (!move) throw new Error('Kopieren auf dem Server selbst geht nicht. Herunterladen und wieder hochladen, oder verschieben.');
        for (const e of items) {
          const to = remoteJoin(dst.path || '/', e.name);
          if (sk === 'dav') await desktop!.davMove(davConn(src.conn), rel(e.path), rel(to)); else await fm.sftpRename(sftpConn(src.conn), e.path, to);
        }
        reloadVisible();
      } else if (sk === 'archive' && dst.kind === 'local') {
        await fm.extract(src.path, dst.path, { entries: items.map((e) => e.path), policy: 'ask', stripPrefix: src.sub ? src.sub + '/' : '' });
      } else if (sk === 'browser' && dst.kind === 'browser') {
        let n = 0;
        for (const e of items) { n += await browserCopy(e.path, dst.path); if (move) await browserRemove(e.path); }
        note(`${n} Dateien ${move ? 'verschoben' : 'kopiert'}`); reloadVisible();
      } else throw new Error('Zwischen diesen Orten geht das nicht direkt. Zuerst in einen Ordner auf dem PC kopieren.');
      return true;
    } catch (e) { note(cleanErr(e), true); return false; }
  }
  const defaultMove = (src: Loc, dst: Loc, items: Entry[]) => (src.kind === 'local' || src.kind === 'search') && dst.kind === 'local' ? items.every((e) => driveOf(e.path) === driveOf(dst.path)) : src.kind === dst.kind && src.kind !== 'local' && src.conn === dst.conn;
  async function toOther(move: boolean) {
    if (!dual) { setDual(true); note('Zweiter Bereich geöffnet: Ziel wählen und nochmals F5/F6 drücken'); return; }
    const items = selOf(ap);
    if (!items.length) return note('Nichts ausgewählt', true);
    const dst = tabOf(other).loc;
    if (!(await confirmDlg(move ? 'Verschieben' : 'Kopieren', <>{items.length === 1 ? <b>{items[0].name}</b> : `${items.length} Einträge`} {move ? 'verschieben' : 'kopieren'} nach<br /><b>{addrText(dst, connName)}</b></>, { ok: move ? 'Verschieben' : 'Kopieren' }))) return;
    if (await transfer(tabOf(ap).loc, items, dst, move) && move) setSel(ap, () => ({ sel: new Set() }));
  }
  function copyClip(cut: boolean) {
    const items = selOf(ap);
    if (!items.length) return;
    setClip({ cut, loc: tabOf(ap).loc, items });
    if (isLocalish(tabOf(ap).loc)) navigator.clipboard?.writeText(items.map((e) => e.path).join('\n')).catch(() => {});
    note(`${items.length} ${cut ? 'ausgeschnitten' : 'kopiert'}`);
  }
  async function paste(p = ap, into?: Loc) {
    if (!clip) {
      if (hasFm && navigator.clipboard) {
        const t = await navigator.clipboard.readText().catch(() => '');
        const paths = t.split(/\r?\n/).map((x) => x.trim().replace(/^"(.*)"$/, '$1')).filter((x) => /^([A-Za-z]:\\|\\\\|\/)/.test(x));
        if (paths.length && paths.length === t.split(/\r?\n/).filter((x) => x.trim()).length) { await transfer({ kind: 'local', path: '' }, paths.map((x) => ({ name: baseName(x), path: x, dir: false, size: 0, mtime: 0 })), into || tabOf(p).loc, false); return; }
      }
      return note('Zwischenablage ist leer', true);
    }
    const ok = await transfer(clip.loc, clip.items, into || tabOf(p).loc, clip.cut);
    if (ok && clip.cut) setClip(null);
  }

  // Ändern
  async function newFolder(p = ap) {
    const loc = tabOf(p).loc;
    if (!canWrite(loc)) return note('Hier kann kein Ordner angelegt werden', true);
    const names = new Set(dataOf(p).entries.map((e) => e.name.toLowerCase()));
    let def = 'Neuer Ordner', i = 2; while (names.has(def.toLowerCase())) def = `Neuer Ordner (${i++})`;
    const name = await promptDlg('Neuer Ordner', def, { ok: 'Anlegen', validate: (v) => nameProblem(v.trim()) || (names.has(v.trim().toLowerCase()) ? 'Gibt es schon' : '') });
    if (!name) return;
    const n = name.trim();
    try {
      if (loc.kind === 'local') await fm.mkdir(loc.path, n);
      else if (loc.kind === 'browser') await browserMkdir(loc.path, n);
      else if (loc.kind === 'dav') await desktop!.davMkdir(davConn(loc.conn), rel(remoteJoin(loc.path || '/', n)));
      else if (loc.kind === 'sftp') await fm.sftpMkdir(sftpConn(loc.conn), remoteJoin(loc.path || '/', n));
      pendingFocus.current.set(tabOf(p).id, loc.kind === 'local' ? joinPath(loc.path, n) : remoteJoin(loc.path || '/', n));
      load(tabOf(p), true);
    } catch (e) { note(cleanErr(e), true); }
  }
  async function newFile(p = ap) {
    const loc = tabOf(p).loc;
    if (loc.kind !== 'local' && loc.kind !== 'browser') return note('Neue Datei geht nur in Ordnern auf dem PC', true);
    const names = new Set(dataOf(p).entries.map((e) => e.name.toLowerCase()));
    const name = await promptDlg('Neue Datei', 'Neue Datei.txt', { ok: 'Anlegen', select: [0, 10], validate: (v) => nameProblem(v.trim()) || (names.has(v.trim().toLowerCase()) ? 'Gibt es schon' : '') });
    if (!name) return;
    try {
      if (loc.kind === 'local') await fm.newFile(loc.path, name.trim()); else await browserNewFile(loc.path, name.trim());
      pendingFocus.current.set(tabOf(p).id, loc.kind === 'local' ? joinPath(loc.path, name.trim()) : remoteJoin(loc.path, name.trim()));
      load(tabOf(p), true);
    } catch (e) { note(cleanErr(e), true); }
  }
  async function rename(p = ap) {
    const loc = tabOf(p).loc, items = selOf(p);
    if (!items.length) return;
    if (!canWrite(loc) && loc.kind !== 'search') return note('Hier kann nicht umbenannt werden', true);
    if (items.length > 1) {
      if (loc.kind !== 'local' && loc.kind !== 'browser') return note('Mehrfach umbenennen geht nur auf dem PC', true);
      setDlg(<RenameTool items={items} siblings={dataOf(p).entries.map((e) => e.name)} onClose={() => setDlg(null)} apply={async (pairs) => {
        if (loc.kind === 'local') { await fm.renameMany(pairs); }
        else {
          const tag = `.~of${Date.now().toString(36)}`, done: { tmp: string; from: string }[] = [];
          try { for (const [i, x] of pairs.entries()) { const tmp = `${tag}${i}`; await browserRename(x.from, tmp); done.push({ tmp: remoteJoin(parentPath(x.from) || '/', tmp), from: x.from }); } }
          catch (err) { for (const d of done.reverse()) await browserRename(d.tmp, baseName(d.from)).catch(() => {}); throw err; }
          for (const [i, x] of pairs.entries()) await browserRename(done[i].tmp, x.to);
        }
        load(tabOf(p), true); note(`${pairs.length} umbenannt`);
      }} />);
      return;
    }
    const e = items[0];
    const stem = e.dir ? e.name.length : stemOf(e.name).length;
    const siblings = new Set(dataOf(p).entries.filter((x) => x.path !== e.path).map((x) => x.name.toLowerCase()));
    const name = await promptDlg('Umbenennen', e.name, { ok: 'Umbenennen', select: [0, stem], validate: (v) => nameProblem(v.trim()) || (siblings.has(v.trim().toLowerCase()) ? 'Gibt es schon' : '') });
    if (!name || name.trim() === e.name) return;
    const n = name.trim();
    if (!e.dir && extOf(n) !== extOf(e.name) && !(await confirmDlg('Endung ändern?', `Die Endung ändert sich von „.${extOf(e.name)}“ zu „.${extOf(n)}“. Danach öffnet die Datei eventuell ein anderes Programm.`, { ok: 'Trotzdem ändern' }))) return;
    try {
      let np = '';
      if (loc.kind === 'local' || loc.kind === 'search') np = await fm.rename(e.path, n);
      else if (loc.kind === 'browser') { await browserRename(e.path, n); np = remoteJoin(parentPath(e.path) || '/', n); }
      else if (loc.kind === 'dav') { np = remoteJoin(parentPath(e.path) || '/', n); await desktop!.davMove(davConn(loc.conn), rel(e.path), rel(np)); }
      else if (loc.kind === 'sftp') { np = remoteJoin(parentPath(e.path) || '/', n); await fm.sftpRename(sftpConn(loc.conn), e.path, np); }
      if (loc.kind === 'search') { patch(tabOf(p).id, (d) => ({ ...d, entries: d.entries.map((x) => (x.path === e.path ? { ...x, name: n, path: np } : x)), focus: np, anchor: np, sel: new Set([np]) })); return; }
      if (np) pendingFocus.current.set(tabOf(p).id, np);
      load(tabOf(p), true);
    } catch (x) { note(cleanErr(x), true); }
  }
  const dropFromTab = (p: number, items: Entry[]) => { const gone = new Set(items.map((e) => e.path)); patch(tabOf(p).id, (d) => ({ ...d, entries: d.entries.filter((e) => !gone.has(e.path)) })); };
  async function trash(p = ap, permanent = false) {
    const loc = tabOf(p).loc, items = selOf(p);
    if (!items.length) return;
    const what = items.length === 1 ? <b>„{items[0].name}“</b> : <>{items.length} Einträge</>;
    const list = <ul className="of-pathlist">{items.slice(0, 6).map((e) => <li key={e.path}>{e.name}</li>)}{items.length > 6 && <li>… und {items.length - 6} weitere</li>}</ul>;
    try {
      if (isLocalish(loc) && !permanent) {
        if (!(await confirmDlg('In den Papierkorb', <>{what} in den Papierkorb verschieben?{list}</>, { ok: 'In den Papierkorb', danger: true }))) return;
        await fm.trash(items.map((e) => e.path));
        if (loc.kind === 'search') dropFromTab(p, items);
      } else if (isLocalish(loc)) {
        if (!(await confirmDlg('Endgültig löschen', <>{what} <b>endgültig</b> löschen? Das geht nicht rückgängig, es gibt keinen Papierkorb.{list}</>, { ok: 'Endgültig löschen', danger: true }))) return;
        await fm.remove(items.map((e) => e.path));
        if (loc.kind === 'search') dropFromTab(p, items);
      } else if (loc.kind === 'browser' || loc.kind === 'dav' || loc.kind === 'sftp') {
        if (loc.kind === 'browser' && loc.path === '/') { items.forEach((e) => forgetBrowserRoot(e.name)); setRoots(browserRoots()); load(tabOf(p), true); return; }
        if (!(await confirmDlg('Endgültig löschen', <>{what} {loc.kind === 'browser' ? 'löschen? Im Browser gibt es keinen Papierkorb.' : 'auf dem Server löschen? Ob es dort einen Papierkorb gibt, hängt vom Server ab.'}{list}</>, { ok: 'Löschen', danger: true }))) return;
        for (const e of items) {
          if (loc.kind === 'browser') await browserRemove(e.path);
          else if (loc.kind === 'dav') await desktop!.davDelete(davConn(loc.conn), rel(e.path));
          else await fm.sftpRemove(sftpConn(loc.conn), e.path, e.dir);
        }
        load(tabOf(p), true);
      } else return note('Hier kann nicht gelöscht werden', true);
      setSel(p, () => ({ sel: new Set() }));
    } catch (x) { note(cleanErr(x), true); load(tabOf(p), true); }
  }
  async function undo() {
    if (!hasFm) return;
    try { const r = await fm.undo(); note(r.errors.length ? `Teilweise rückgängig: ${r.errors[0]}` : `Rückgängig: ${r.title}`, !!r.errors.length); reloadVisible(); }
    catch (e) { note(cleanErr(e), true); }
  }
  function compress(p = ap) {
    const loc = tabOf(p).loc, items = selOf(p);
    if (!items.length || !isLocalish(loc)) return note('Packen geht für Dateien auf dem PC', true);
    const dir = loc.kind === 'local' ? loc.path : parentPath(items[0].path)!;
    setDlg(<CompressDialog entries={items} info={info} onClose={() => setDlg(null)} onOk={async (name, format, level) => {
      try { await fm.compress(items.map((e) => e.path), joinPath(dir, name), { format, level }); pendingFocus.current.set(tabOf(p).id, joinPath(dir, name)); } catch (e) { note(cleanErr(e), true); }
    }} />);
  }
  async function extract(p: number, e: Entry, toOtherPane: boolean) {
    const base = toOtherPane && dual && tabOf(1 - p).loc.kind === 'local' ? tabOf(1 - p).loc.path : parentPath(e.path)!;
    const def = stemOf(e.name).replace(/\.tar$/i, '');
    const name = toOtherPane ? '' : await promptDlg('Entpacken in Ordner', def, { text: <>In {base}. Leer lassen, um direkt hierhin zu entpacken.</>, ok: 'Entpacken', validate: (v) => (v.trim() ? nameProblem(v.trim()) : '') });
    if (name === null) return;
    try {
      let dest = base;
      if (name && name.trim()) { dest = joinPath(base, name.trim()); try { await fm.props(dest); } catch { await fm.mkdir(base, name.trim()); } }
      await fm.extract(e.path, dest, { policy: 'ask' });
    } catch (x) { note(cleanErr(x), true); }
  }

  // Favoriten
  const isFav = (l: Loc) => favs.some((f) => sameLoc(f.loc, l));
  function toggleFav(p = ap) {
    const l = tabOf(p).loc;
    if (l.kind === 'search' || l.kind === 'home') return;
    if (isFav(l)) setFavs((f) => f.filter((x) => !sameLoc(x.loc, l)));
    else { setFavs((f) => [...f, { name: locTitle(l, connName), loc: l }]); note('Zu Favoriten hinzugefügt'); }
  }

  // Suche
  function startSearch(q: SearchQ) {
    setSearchQ(q);
    const here = tabOf(ap).loc;
    const roots = q.scope === 'both' && dual ? [here, tabOf(other).loc] : [here];
    const rp = [...new Set(roots.filter((l) => l.kind === 'local' || l.kind === 'browser').map((l) => l.path))];
    if (q.scope !== 'index' && !rp.length) return note('Suchen geht in Ordnern auf dem PC. Für Netzwerk-Ordner: Netzlaufwerk verbinden.', true);
    openTab(ap, { kind: 'search', path: newId(), q, roots: q.scope === 'index' ? [] : rp, index: q.scope === 'index' });
  }

  // Werkzeuge
  const env: ToolEnv = {
    open: (path) => navigate(ap, { kind: 'local', path }),
    reveal: (path) => { const t = tabOf(ap); pendingFocus.current.set(t.id, path); navigate(ap, { kind: 'local', path: parentPath(path) || path }); },
    refresh: () => reloadVisible(),
    note,
  };
  const localDir = (p: number) => { const l = tabOf(p).loc; return l.kind === 'local' ? l.path : ''; };
  const readEntry = (loc: Loc) => async (e: Entry, max: number) => {
    if (loc.kind === 'browser') { const f = await browserFile(e.path); return { data: new Uint8Array(await f.slice(0, max).arrayBuffer()), truncated: f.size > max, size: f.size }; }
    if (loc.kind === 'archive') return fm.archiveRead(loc.path, e.path, max);
    if (loc.kind === 'dav' || loc.kind === 'sftp') throw new Error('Für die Vorschau zuerst herunterladen. Doppelklick lädt die Datei und öffnet sie.');
    return fm.read(e.path, { max });
  };
  const tools = {
    analyze: () => { const d = localDir(ap) || (selOf(ap)[0]?.dir && isLocalish(tabOf(ap).loc) ? selOf(ap)[0].path : ''); if (!d) return note('Zuerst einen Ordner auf dem PC öffnen', true); setDlg(<AnalyzeTool root={d} env={env} onClose={() => setDlg(null)} />); },
    dupes: () => { const r = [localDir(ap), dual ? localDir(other) : ''].filter(Boolean); const roots = [...new Set(r)].filter((x, _, a) => !a.some((y) => y !== x && x.startsWith(y + (info?.sep || '/')))); if (!roots.length) return note('Zuerst einen Ordner auf dem PC öffnen', true); setDlg(<DupesTool roots={roots} env={env} onClose={() => setDlg(null)} />); },
    compareDirs: () => { const sel = selOf(ap).filter((e) => e.dir); const [a, b] = sel.length === 2 ? [sel[0].path, sel[1].path] : [localDir(0), dual ? localDir(1) : '']; if (!a || !b) return note('Zwei Ordner auf dem PC nötig: links und rechts öffnen (oder zwei Ordner auswählen)', true); setDlg(<CompareTool left={a} right={b} sep={info?.sep || '/'} env={env} onClose={() => setDlg(null)} />); },
    compareFiles: () => {
      const a = selOf(ap).filter((e) => !e.dir), b = dual ? selOf(other).filter((e) => !e.dir) : [];
      const pair = a.length === 2 ? [a[0], a[1], tabOf(ap).loc, tabOf(ap).loc] : a.length === 1 && b.length === 1 ? [a[0], b[0], tabOf(ap).loc, tabOf(other).loc] : null;
      if (!pair) return note('Zwei Dateien wählen (oder je eine links und rechts)', true);
      const [x, y, lx, ly] = pair as [Entry, Entry, Loc, Loc];
      setDlg(<FileCompareTool a={x} b={y} local={isLocalish(lx) && isLocalish(ly)} read={(e, max) => readEntry(e === x ? lx : ly)(e, max)} onClose={() => setDlg(null)} />);
    },
    checksums: () => { const f = selOf(ap).filter((e) => !e.dir); if (!f.length || !isLocalish(tabOf(ap).loc)) return note('Dateien auf dem PC wählen', true); setDlg(<ChecksumTool files={f} dir={localDir(ap) || parentPath(f[0].path)!} env={env} onClose={() => setDlg(null)} />); },
    index: () => setDlg(<IndexTool current={localDir(ap)} env={{ ...env, note: (m, b) => { note(m, b); fm.indexList().then((l) => setIndexOk(l.length > 0), () => {}); } }} onClose={() => { setDlg(null); fm.indexList().then((l) => setIndexOk(l.length > 0), () => {}); }} />),
    history: () => setDlg(<HistoryTool env={env} onClose={() => setDlg(null)} />),
    net: () => setNetOpen(true),
    search: () => setDlg(<SearchDialog init={searchQ} where={addrText(tabOf(ap).loc, connName)} other={dual && tabOf(other).loc.kind === tabOf(ap).loc.kind ? addrText(tabOf(other).loc, connName) : null} indexOk={indexOk} onSearch={startSearch} onClose={() => setDlg(null)} />),
    props: (p = ap) => { const items = selOf(p); const loc = tabOf(p).loc; const list = items.length ? items : loc.kind === 'local' ? [{ name: baseName(loc.path) || loc.path, path: loc.path, dir: true, size: 0, mtime: 0 }] : []; if (!list.length) return; setDlg(<PropsDialog entries={list} local={isLocalish(loc) || loc.kind === 'home'} onClose={() => setDlg(null)} onOpenSystem={info?.platform === 'win32' && list.length === 1 ? () => fm.winProperties(list[0].path).catch((e) => note(cleanErr(e), true)) : undefined} />); },
  };
  function openInTool(id: string, title: string, e: Entry) {
    if (!desktop) return;
    navigator.clipboard?.writeText(e.path).catch(() => {});
    desktop.launch(id).then(() => note(`${title} geöffnet. Pfad ist in der Zwischenablage: dort „Öffnen“ wählen und Ctrl+V.`), (x) => note(cleanErr(x), true));
  }

  // Kontextmenü
  function contextMenu(p: number, ev: React.MouseEvent, e: Entry | null) {
    ev.preventDefault(); ev.stopPropagation();
    if (ap !== p) setAp(p);
    const loc = tabOf(p).loc;
    const items = e ? (dataOf(p).sel.has(e.path) ? selOf(p) : [e]) : [];
    const local = isLocalish(loc) || loc.kind === 'home';
    const win = info?.platform === 'win32';
    const m: MenuItem[] = [];
    if (e) {
      const one = items.length === 1 ? items[0] : null;
      m.push({ label: 'Öffnen', icon: 'open', key: 'Enter', run: () => openEntry(p, e) });
      if (one?.dir) { m.push({ label: 'In neuem Tab öffnen', icon: 'plus', run: () => openTab(p, entryLoc(loc, one)!, false) }); m.push({ label: 'Im anderen Bereich öffnen', icon: 'dual', run: () => { if (!dual) setDual(true); navigate(1 - p, entryLoc(loc, one)!); } }); }
      if (one && !one.dir && local && hasFm) {
        if (win) m.push({ label: 'Öffnen mit …', icon: 'external', run: () => fm.openWith(one.path).catch((x) => note(cleanErr(x), true)) });
        const tl = toolsFor(one.name);
        if (tl.length && desktop) m.push({ label: 'In OpenSuite öffnen', icon: 'cmd', sub: tl.map((t) => ({ label: t.title, run: () => openInTool(t.id, t.title, one) })) });
      }
      if (one && !one.dir && local && hasFm && ARCHIVE_EXT.test(one.name)) m.push({ label: 'Entpacken', icon: 'extract', sub: [{ label: 'Hierhin …', run: () => extract(p, one, false) }, { label: 'In den anderen Bereich', disabled: !dual || tabOf(1 - p).loc.kind !== 'local', run: () => extract(p, one, true) }, { label: 'Inhalt ansehen', run: () => navigate(p, { kind: 'archive', path: one.path, sub: '' }) }] });
      m.push({ sep: true });
      m.push({ label: 'Ausschneiden', icon: 'cut', key: 'Ctrl+X', disabled: !canWrite(loc) && loc.kind !== 'search', run: () => copyClip(true) });
      m.push({ label: 'Kopieren', icon: 'copy', key: 'Ctrl+C', run: () => copyClip(false) });
      if (one?.dir && clip) m.push({ label: 'Hier hinein einfügen', icon: 'paste', run: () => paste(p, entryLoc(loc, one)!) });
      if (dual) { m.push({ label: 'In anderen Bereich kopieren', icon: 'copy', key: 'F5', run: () => toOther(false) }); m.push({ label: 'In anderen Bereich verschieben', icon: 'cut', key: 'F6', disabled: !canWrite(loc) && loc.kind !== 'search', run: () => toOther(true) }); }
      m.push({ sep: true });
      m.push({ label: items.length > 1 ? 'Umbenennen (mehrere) …' : 'Umbenennen', icon: 'rename', key: 'F2', disabled: !canWrite(loc) && loc.kind !== 'search', run: () => rename(p) });
      m.push({ label: local ? 'In den Papierkorb' : 'Löschen', icon: 'trash', key: 'Entf', danger: true, disabled: loc.kind === 'archive' || loc.kind === 'home', run: () => trash(p) });
      if (local) m.push({ label: 'Endgültig löschen', icon: 'trash', key: 'Shift+Entf', danger: true, disabled: loc.kind === 'home', run: () => trash(p, true) });
      m.push({ sep: true });
      if (local && hasFm) {
        m.push({ label: 'Packen (ZIP, 7z) …', icon: 'pack', disabled: loc.kind === 'home', run: () => compress(p) });
        m.push({ label: 'Werkzeuge', icon: 'hash', sub: [
          { label: 'Prüfsummen', icon: 'hash', disabled: items.every((x) => x.dir), run: tools.checksums },
          { label: 'Dateien vergleichen', icon: 'compare', disabled: !(items.length === 2 && items.every((x) => !x.dir)) && !(items.length === 1 && dual && selOf(1 - p).length === 1), run: tools.compareFiles },
          { label: 'Ordner vergleichen', icon: 'compare', disabled: !(items.length === 2 && items.every((x) => x.dir)), run: tools.compareDirs },
          { label: 'Speicherplatz analysieren', icon: 'pie', disabled: !one?.dir, run: () => one && setDlg(<AnalyzeTool root={one.path} env={env} onClose={() => setDlg(null)} />) },
        ] });
      }
      m.push({ label: 'Pfad kopieren', icon: 'copy', run: () => navigator.clipboard.writeText(items.map((x) => (loc.kind === 'dav' || loc.kind === 'sftp' ? `${connName(loc.conn || '')}:${x.path}` : x.path)).join('\n')).then(() => note('Pfad kopiert')) });
      if (local && hasFm) m.push({ label: win ? 'Im Explorer zeigen' : 'Im System zeigen', icon: 'folder', run: () => fm.showInSystem(e.path) });
      if (loc.kind === 'search') m.push({ label: 'Speicherort öffnen', icon: 'open', run: () => env.reveal(e.path) });
      m.push({ label: 'Eigenschaften', icon: 'props', key: 'Alt+Enter', run: () => tools.props(p) });
    } else {
      m.push({ label: 'Neuer Ordner', icon: 'newfolder', key: 'Ctrl+Shift+N', disabled: !canWrite(loc), run: () => newFolder(p) });
      m.push({ label: 'Neue Datei', icon: 'newfile', key: 'Ctrl+Alt+N', disabled: loc.kind !== 'local' && !(loc.kind === 'browser' && loc.path !== '/'), run: () => newFile(p) });
      m.push({ label: 'Einfügen', icon: 'paste', key: 'Ctrl+V', disabled: !canWrite(loc), run: () => paste(p) });
      m.push({ sep: true });
      m.push({ label: 'Ansicht', icon: 'list', sub: [{ label: 'Details', run: () => updTab(p, (t) => ({ ...t, view: 'details' })) }, { label: 'Kacheln mit Vorschaubild', run: () => updTab(p, (t) => ({ ...t, view: 'tiles' })) }] });
      m.push({ label: 'Sortieren nach', icon: 'filter', sub: (['name', 'mtime', 'size', 'type'] as SortKey[]).map((k) => ({ label: { name: 'Name', mtime: 'Datum', size: 'Grösse', type: 'Art' }[k] + (tabOf(p).sort === k ? (tabOf(p).desc ? ' ▼' : ' ▲') : ''), run: () => setSort(p, k) })) });
      m.push({ label: showHidden ? 'Versteckte ausblenden' : 'Versteckte zeigen', icon: showHidden ? 'eyeoff' : 'eye', key: 'Ctrl+H', run: () => setShowHidden(!showHidden) });
      m.push({ label: 'Neu einlesen', icon: 'refresh', key: 'Ctrl+R', run: () => load(tabOf(p), true) });
      if (loc.kind === 'local' && hasFm) {
        m.push({ sep: true });
        m.push({ label: win ? 'Im Explorer öffnen' : 'Im System öffnen', icon: 'folder', run: () => fm.openDefault(loc.path) });
        m.push({ label: 'Terminal hier', icon: 'terminal', run: () => fm.terminalHere(loc.path).catch((x) => note(cleanErr(x), true)) });
        m.push({ label: 'Speicherplatz analysieren', icon: 'pie', run: tools.analyze });
        m.push({ label: 'Eigenschaften', icon: 'props', run: () => tools.props(p) });
      }
    }
    setMenu({ x: ev.clientX, y: ev.clientY, items: m });
  }
  function setSort(p: number, k: SortKey) { updTab(p, (t) => ({ ...t, sort: k, desc: t.sort === k ? !t.desc : k === 'mtime' || k === 'size' })); }

  // Ziehen und Ablegen
  function dragStart(p: number, ev: React.DragEvent, e: Entry) {
    if (tabOf(p).loc.kind === 'home') { ev.preventDefault(); return; }
    const d = dataOf(p);
    const items = d.sel.has(e.path) ? selOf(p) : [e];
    if (!d.sel.has(e.path)) setSel(p, () => ({ sel: new Set([e.path]), focus: e.path, anchor: e.path }));
    drag.current = { loc: tabOf(p).loc, items };
    ev.dataTransfer.setData('application/x-openfile', String(p));
    if (isLocalish(tabOf(p).loc)) ev.dataTransfer.setData('text/plain', items.map((x) => x.path).join('\n'));
    ev.dataTransfer.effectAllowed = 'copyMove';
  }
  function canDrop(p: number, target: Entry | null) {
    const dst = target ? entryLoc(tabOf(p).loc, target) : tabOf(p).loc;
    if (!dst || !canWrite(dst)) return false;
    const dg = drag.current;
    if (dg && target && dg.items.some((x) => x.path === target.path)) return false;
    if (dg && !target && sameLoc(dg.loc, dst)) return false;
    return true;
  }
  async function drop(p: number, ev: React.DragEvent, target: Entry | null) {
    const dst = target ? entryLoc(tabOf(p).loc, target) : tabOf(p).loc;
    setAp(p);
    if (!dst) return;
    const internal = ev.dataTransfer.types.includes('application/x-openfile') && drag.current;
    if (internal) {
      const dg = drag.current!; drag.current = null;
      if (!target && sameLoc(dg.loc, dst)) return;
      const move = ev.shiftKey ? true : ev.ctrlKey ? false : defaultMove(dg.loc, dst, dg.items);
      await transfer(dg.loc, dg.items, dst, move);
      return;
    }
    const files = Array.from(ev.dataTransfer.files || []);
    if (!files.length) return;
    if (hasFm && desktop) {
      const paths = files.map((f) => { try { return desktop!.pathForFile(f); } catch { return ''; } }).filter(Boolean);
      if (!paths.length) return note('Diese Dateien kommen nicht von einem Laufwerk', true);
      await transfer({ kind: 'local', path: '' }, paths.map((x) => ({ name: baseName(x), path: x, dir: false, size: 0, mtime: 0 })), dst, ev.shiftKey);
    } else if (dst.kind === 'browser') {
      let n = 0;
      for (const f of files) { try { await browserWrite(dst.path, f.name, f); n++; } catch (x) { note(`${f.name}: ${cleanErr(x)}`, true); } }
      note(`${n} Dateien abgelegt`); load(tabOf(p), true);
    }
  }

  // Tastatur
  useEffect(() => {
    const onKey = (ev: KeyboardEvent) => {
      if (palette || menu || netOpen || document.querySelector('.of-modal-bg')) return;
      const tg = ev.target as HTMLElement;
      const typing = tg && (tg.tagName === 'INPUT' || tg.tagName === 'TEXTAREA' || tg.tagName === 'SELECT' || tg.isContentEditable);
      const c = ev.ctrlKey || ev.metaKey, k = ev.key, K = k.length === 1 ? k.toLowerCase() : k;
      const run = (f: () => void) => { ev.preventDefault(); ev.stopPropagation(); f(); };
      if (c && ev.shiftKey && K === 'p' || K === 'F1' || (c && K === 'p')) return run(() => setPalette(true));
      if (c && ev.shiftKey && K === 'f') return run(tools.search);
      if (c && K === 'l' || (ev.altKey && K === 'd')) return run(() => setSig((s) => ({ ...s, addr: s.addr + 1 })));
      if (c && K === 'f') return run(() => setSig((s) => ({ ...s, filter: s.filter + 1 })));
      if (typing) return;
      const inPane = !tg || tg === document.body || !!tg.closest?.('.of-pane');
      const sel = getSelection();
      if (c && (K === 'c' || K === 'a') && sel && !sel.isCollapsed && !sel.anchorNode?.parentElement?.closest('.of-pane')) return;
      if (ev.altKey && K === 'ArrowLeft') return run(() => goBack(ap));
      if (ev.altKey && K === 'ArrowRight') return run(() => goFwd(ap));
      if (ev.altKey && K === 'ArrowUp') return run(() => goUp(ap));
      if (ev.altKey && K === 'Enter') return run(() => tools.props());
      if (c && ev.shiftKey && K === 'n') return run(() => newFolder());
      if (c && ev.altKey && K === 'n') return run(() => newFile());
      if (c && K === 't') return run(() => openTab(ap, tabOf(ap).loc));
      if (c && K === 'w') return run(() => closeTab(ap, panes[ap].active));
      if (c && K === 'Tab') return run(() => setPanes((ps) => ps.map((pn, i) => (i !== ap ? pn : { ...pn, active: (pn.active + (ev.shiftKey ? pn.tabs.length - 1 : 1)) % pn.tabs.length }))));
      if (K === 'Tab' && dual && inPane && !c && !ev.altKey) return run(() => { setAp(1 - ap); setSig((s) => ({ ...s, list: s.list + 1 })); });
      if (c && K === 'a') return run(() => setSel(ap, () => ({ sel: new Set(itemsOf(ap).map((e) => e.path)) })));
      if (c && K === 'i') return run(() => setSel(ap, (d) => ({ sel: new Set(itemsOf(ap).filter((e) => !d.sel.has(e.path)).map((e) => e.path)) })));
      if (c && K === 'c') return run(() => copyClip(false));
      if (c && K === 'x') return run(() => copyClip(true));
      if (c && K === 'v') return run(() => paste());
      if (c && K === 'z') return run(undo);
      if (c && K === 'h') return run(() => setShowHidden((x) => !x));
      if (c && K === 'd') return run(() => setDual((x) => { if (x) setAp(0); return !x; }));
      if (c && K === 'b') return run(() => toggleFav());
      if (c && K === 'r') return run(() => load(tabOf(ap), true));
      if (c && K === 'j') return run(() => setQueueOpen((x) => !x));
      if (c && K === '1') return run(() => updTab(ap, (t) => ({ ...t, view: 'details' })));
      if (c && K === '2') return run(() => updTab(ap, (t) => ({ ...t, view: 'tiles' })));
      if (K === 'F2') return run(() => rename());
      if (K === 'F3') return run(() => setPreview((x) => !x));
      if (K === 'F5') return run(() => toOther(false));
      if (K === 'F6') return run(() => toOther(true));
      if (K === 'F7') return run(() => newFolder());
      if (K === 'Delete') return run(() => trash(ap, ev.shiftKey));
    };
    addEventListener('keydown', onKey);
    return () => removeEventListener('keydown', onKey);
  });

  // Vorschau der fokussierten Datei
  const focused = focusedOf(ap);
  const fLoc = tabOf(ap).loc;
  useEffect(() => {
    if (!preview || !focused || fLoc.kind === 'home') { setPv(null); return; }
    const t = setTimeout(() => {
      const e = focused;
      const local = isLocalish(fLoc);
      setPv({ entry: { ...e, where: e.where || (fLoc.kind === 'archive' ? `${fLoc.path} › ${e.path}` : fLoc.kind === 'dav' || fLoc.kind === 'sftp' ? `${connName(fLoc.conn || '')}:${e.path}` : e.path) }, where: locKey(fLoc),
        read: (max) => readEntry(fLoc)(e, max) as Promise<{ data: Uint8Array; size: number; truncated: boolean }>,
        media: e.dir || !MEDIA_EXT.test(e.name) ? undefined
          : local && hasFm ? () => fm.mediaUrl(e.path).then((url) => ({ url, drop: () => { fm.mediaDrop(url).catch(() => {}); } }))
          : fLoc.kind === 'browser' ? () => browserFile(e.path).then((f) => { const url = URL.createObjectURL(f); return { url, drop: () => URL.revokeObjectURL(url) }; })
          : undefined,
        listArchive: local && hasFm && ARCHIVE_EXT.test(e.name) ? () => fm.archiveList(e.path).then((r) => r.entries) : undefined });
    }, 140);
    return () => clearTimeout(t);
  }, [preview, focused?.path, focused?.mtime, locKey(fLoc)]);

  // Befehle
  const sel = selOf(ap);
  const cmds: Cmd[] = [
    { id: 'nf', label: 'Neuer Ordner', key: 'Ctrl+Shift+N', icon: 'newfolder', run: () => newFolder(), group: 'Datei' },
    { id: 'nfi', label: 'Neue Datei', key: 'Ctrl+Alt+N', icon: 'newfile', run: () => newFile(), group: 'Datei' },
    { id: 'ren', label: 'Umbenennen', key: 'F2', icon: 'rename', run: () => rename(), disabled: !sel.length, group: 'Datei' },
    { id: 'cp', label: 'Kopieren', key: 'Ctrl+C', icon: 'copy', run: () => copyClip(false), disabled: !sel.length, group: 'Datei' },
    { id: 'ct', label: 'Ausschneiden', key: 'Ctrl+X', icon: 'cut', run: () => copyClip(true), disabled: !sel.length, group: 'Datei' },
    { id: 'pa', label: 'Einfügen', key: 'Ctrl+V', icon: 'paste', run: () => paste(), group: 'Datei' },
    { id: 'co', label: 'In anderen Bereich kopieren', key: 'F5', icon: 'copy', run: () => toOther(false), disabled: !sel.length, group: 'Datei' },
    { id: 'mo', label: 'In anderen Bereich verschieben', key: 'F6', icon: 'cut', run: () => toOther(true), disabled: !sel.length, group: 'Datei' },
    { id: 'tr', label: 'In den Papierkorb', key: 'Entf', icon: 'trash', run: () => trash(), disabled: !sel.length, group: 'Datei' },
    { id: 'del', label: 'Endgültig löschen', key: 'Shift+Entf', icon: 'trash', run: () => trash(ap, true), disabled: !sel.length, group: 'Datei' },
    { id: 'un', label: 'Rückgängig', key: 'Ctrl+Z', icon: 'undo', run: undo, disabled: !hasFm, group: 'Datei' },
    { id: 'pk', label: 'Packen (ZIP, 7z)', icon: 'pack', run: () => compress(), disabled: !sel.length || !hasFm, group: 'Datei' },
    { id: 'pr', label: 'Eigenschaften', key: 'Alt+Enter', icon: 'props', run: () => tools.props(), group: 'Datei' },
    { id: 'sa', label: 'Alles auswählen', key: 'Ctrl+A', icon: 'check', run: () => setSel(ap, () => ({ sel: new Set(itemsOf(ap).map((e) => e.path)) })), group: 'Auswahl' },
    { id: 'si', label: 'Auswahl umkehren', key: 'Ctrl+I', icon: 'check', run: () => setSel(ap, (d) => ({ sel: new Set(itemsOf(ap).filter((e) => !d.sel.has(e.path)).map((e) => e.path)) })), group: 'Auswahl' },
    { id: 'bk', label: 'Zurück', key: 'Alt+←', icon: 'back', run: () => goBack(ap), group: 'Gehe zu' },
    { id: 'fw', label: 'Vorwärts', key: 'Alt+→', icon: 'fwd', run: () => goFwd(ap), group: 'Gehe zu' },
    { id: 'up', label: 'Übergeordneter Ordner', key: 'Alt+↑', icon: 'up', run: () => goUp(ap), group: 'Gehe zu' },
    { id: 'ad', label: 'Adresse eingeben', key: 'Ctrl+L', icon: 'folder', run: () => setSig((s) => ({ ...s, addr: s.addr + 1 })), group: 'Gehe zu' },
    { id: 'hm', label: 'Dieser PC', icon: 'desktop', run: () => navigate(ap, START), group: 'Gehe zu' },
    ...favs.map((f, i) => ({ id: 'fav' + i, label: f.name, icon: 'star', run: () => navigate(ap, f.loc), group: 'Favorit' })),
    ...(info?.special || []).map((s) => ({ id: 'sp' + s.path, label: s.name, icon: s.icon, run: () => navigate(ap, { kind: 'local', path: s.path }), group: 'Ort' })),
    ...(info?.drives || []).map((d) => ({ id: 'dr' + d.path, label: `${d.name} (${d.path})`, icon: 'drive', run: () => navigate(ap, { kind: 'local', path: d.path }), group: 'Laufwerk' })),
    { id: 'nt', label: 'Neuer Tab', key: 'Ctrl+T', icon: 'plus', run: () => openTab(ap, tabOf(ap).loc), group: 'Ansicht' },
    { id: 'cl', label: 'Tab schliessen', key: 'Ctrl+W', icon: 'x', run: () => closeTab(ap, panes[ap].active), group: 'Ansicht' },
    { id: 'du', label: dual ? 'Ein Bereich' : 'Zwei Bereiche', key: 'Ctrl+D', icon: 'dual', run: () => setDual(!dual), group: 'Ansicht' },
    { id: 'pv', label: preview ? 'Vorschau ausblenden' : 'Vorschau zeigen', key: 'F3', icon: 'panel', run: () => setPreview(!preview), group: 'Ansicht' },
    { id: 'hi', label: showHidden ? 'Versteckte ausblenden' : 'Versteckte zeigen', key: 'Ctrl+H', icon: 'eye', run: () => setShowHidden(!showHidden), group: 'Ansicht' },
    { id: 'vd', label: 'Details', key: 'Ctrl+1', icon: 'list', run: () => updTab(ap, (t) => ({ ...t, view: 'details' })), group: 'Ansicht' },
    { id: 'vt', label: 'Kacheln', key: 'Ctrl+2', icon: 'tiles', run: () => updTab(ap, (t) => ({ ...t, view: 'tiles' })), group: 'Ansicht' },
    { id: 'rf', label: 'Neu einlesen', key: 'Ctrl+R', icon: 'refresh', run: () => load(tabOf(ap), true), group: 'Ansicht' },
    { id: 'fi', label: 'Filtern', key: 'Ctrl+F', icon: 'filter', run: () => setSig((s) => ({ ...s, filter: s.filter + 1 })), group: 'Ansicht' },
    { id: 'fv', label: isFav(tabOf(ap).loc) ? 'Aus Favoriten entfernen' : 'Zu Favoriten', key: 'Ctrl+B', icon: 'star', run: () => toggleFav(), group: 'Ansicht' },
    { id: 'q', label: 'Aufträge', key: 'Ctrl+J', icon: 'queue', run: () => setQueueOpen(!queueOpen), group: 'Ansicht' },
    { id: 'se', label: 'Suchen', key: 'Ctrl+Shift+F', icon: 'search', run: tools.search, group: 'Werkzeuge' },
    { id: 'an', label: 'Speicherplatz analysieren', icon: 'pie', run: tools.analyze, disabled: !hasFm, group: 'Werkzeuge' },
    { id: 'dp', label: 'Doppelte Dateien finden', icon: 'dupe', run: tools.dupes, disabled: !hasFm, group: 'Werkzeuge' },
    { id: 'cd', label: 'Ordner vergleichen', icon: 'compare', run: tools.compareDirs, disabled: !hasFm, group: 'Werkzeuge' },
    { id: 'cf', label: 'Dateien vergleichen', icon: 'compare', run: tools.compareFiles, group: 'Werkzeuge' },
    { id: 'ck', label: 'Prüfsummen', icon: 'hash', run: tools.checksums, disabled: !hasFm, group: 'Werkzeuge' },
    { id: 'br', label: 'Mehrfach umbenennen', icon: 'rename', run: () => rename(), disabled: sel.length < 2, group: 'Werkzeuge' },
    { id: 'ix', label: 'Suchindex', icon: 'index', run: tools.index, disabled: !hasFm, group: 'Werkzeuge' },
    { id: 'hs', label: 'Verlauf', icon: 'history', run: tools.history, disabled: !hasFm, group: 'Werkzeuge' },
    { id: 'nw', label: 'Netzwerk und NAS', icon: 'network', run: tools.net, disabled: !hasFm, group: 'Werkzeuge' },
    { id: 'vf', label: verify ? 'Kopien nicht mehr prüfen' : 'Kopien prüfen (SHA-256)', icon: 'check', run: () => setVerify(!verify), disabled: !hasFm, group: 'Einstellungen' },
    ...(hasFm && tabOf(ap).loc.kind === 'local' ? [{ id: 'tm', label: 'Terminal hier', icon: 'terminal', run: () => { fm.terminalHere(tabOf(ap).loc.path).catch((x) => note(cleanErr(x), true)); }, group: 'Werkzeuge' }] : []),
  ];

  // Anzeige
  const mkApi = (p: number): PaneApi => ({
    activate: () => { if (ap !== p) setAp(p); }, selectTab: (i) => { setAp(p); setPanes((ps) => ps.map((x, k) => (k === p ? { ...x, active: i } : x))); }, closeTab: (i) => closeTab(p, i), newTab: () => openTab(p, tabOf(p).loc),
    navigate: (l) => navigate(p, l), navText: (t) => navText(p, t), up: () => goUp(p), back: () => goBack(p), fwd: () => goFwd(p), reload: () => load(tabOf(p), true),
    setFilter: (q) => updTab(p, (t) => ({ ...t, filter: q })), setSort: (k) => setSort(p, k), open: (e) => openEntry(p, e),
    rowDown: (ev, i) => rowDown(p, ev, i), rowClick: (ev, i) => { const e = itemsOf(p)[i]; if (e && !ev.shiftKey && !ev.ctrlKey && !ev.metaKey && ev.button === 0) setSel(p, (d) => (d.sel.size > 1 ? { sel: new Set([e.path]) } : {})); }, clearSel: () => setSel(p, () => ({ sel: new Set() })), keyDown: (ev) => listKey(p, ev),
    context: (ev, e) => contextMenu(p, ev, e), dragStart: (ev, e) => dragStart(p, ev, e), drop: (ev, t) => drop(p, ev, t), canDrop: (t) => canDrop(p, t), openNet: tools.net,
    toggleFav: () => toggleFav(p), connName,
    tabDragged: (ev, to) => {
      const src = JSON.parse(ev.dataTransfer.getData('application/x-openfile-tab') || 'null');
      if (!src) return;
      setPanes((ps) => {
        const n = ps.map((x) => ({ ...x, tabs: [...x.tabs] }));
        const [t] = n[src.pane].tabs.splice(src.i, 1);
        if (!n[src.pane].tabs.length) n[src.pane].tabs.push(newTab(START));
        if (src.i < n[src.pane].active) n[src.pane].active--;
        n[src.pane].active = Math.max(0, Math.min(n[src.pane].active, n[src.pane].tabs.length - 1));
        n[p].tabs.splice(Math.min(to, n[p].tabs.length), 0, t);
        n[p].active = n[p].tabs.indexOf(t);
        return n;
      });
    },
  });

  const running = ops.filter((o) => o.status === 'läuft' || o.status === 'wartet' || o.status === 'wartet auf Entscheidung');
  const conflictOp = ops.find((o) => o.status === 'wartet auf Entscheidung' && o.conflict);
  const liveApi = useRef<PaneApi[]>([]);
  liveApi.current = [mkApi(0), mkApi(1)];
  const stableApi = useMemo(() => [0, 1].map((p) => new Proxy({} as PaneApi, { get: (_t, k) => (liveApi.current[p] as any)[k] })), []);
  const connKey = useMemo(() => [...(vault?.conns || []), ...sftp].map((c) => c.id + '=' + c.name).join('|'), [vault, sftp]);
  const cutSet = useMemo(() => new Set(clip?.cut ? clip.items.map((e) => e.path) : []), [clip]);
  const aD = ap === 0 ? d0 : d1, aItems = itemsOf(ap), aLoc = tabOf(ap).loc;
  const selSize = sel.reduce((a, e) => a + (e.dir ? 0 : e.size), 0);
  const drive = aLoc.kind === 'local' ? info?.drives.filter((d) => aLoc.path.toLowerCase().startsWith(d.path.toLowerCase())).sort((a, b) => b.path.length - a.path.length)[0] : undefined;
  const totalBytes = running.reduce((a, o) => a + o.bytes, 0), doneBytes = running.reduce((a, o) => a + o.bytesDone, 0);

  if (initErr) return <div className="card" style={{ padding: 20 }}><p className="bad">OpenFile konnte nicht starten: {initErr}</p></div>;
  if (!hasFm && !hasFsAccess) return (
    <div className="card of-nofs"><h2>OpenFile braucht die Desktop-App</h2><p className="muted">Dieser Browser kann keine Ordner auf dem PC öffnen (File System Access API fehlt, z. B. in Firefox und Safari). In Chrome oder Edge geht es eingeschränkt, in der Desktop-App vollständig.</p></div>
  );

  const side = (
    <nav className="of-side" style={{ width: sideW }} aria-label="Orte">
      {hasFm ? <>
        <div className="of-sh">Orte</div>
        <SideBtn icon="desktop" label="Dieser PC" on={aLoc.kind === 'home'} onClick={() => navigate(ap, HOME)} />
        {info?.special.map((s) => <SideBtn key={s.path} icon={s.icon} label={s.name} title={s.path} on={aLoc.kind === 'local' && aLoc.path === s.path} onClick={() => navigate(ap, { kind: 'local', path: s.path })} onMiddle={() => openTab(ap, { kind: 'local', path: s.path })} />)}
        <div className="of-sh">Laufwerke</div>
        {info?.drives.map((d) => <SideBtn key={d.path} icon={d.kind === 'usb' ? 'usb' : d.kind === 'net' ? 'netdrive' : 'drive'} label={`${d.name || d.path}${d.letter ? ` (${d.letter})` : ''}`} title={`${d.path}${d.size ? ` · ${formatSize(d.free)} frei von ${formatSize(d.size)}` : ''}`} on={aLoc.kind === 'local' && aLoc.path === d.path} onClick={() => navigate(ap, { kind: 'local', path: d.path })} onMiddle={() => openTab(ap, { kind: 'local', path: d.path })} bar={d.size ? 1 - d.free / d.size : undefined} />)}
      </> : <>
        <div className="of-sh">Freigegebene Ordner</div>
        {roots.map((r) => <SideBtn key={r} icon="folder" label={r} on={aLoc.kind === 'browser' && (aLoc.path === '/' + r || aLoc.path.startsWith('/' + r + '/'))} onClick={() => navigate(ap, { kind: 'browser', path: '/' + r })} />)}
        <button className="of-sb add" onClick={async () => { const r = await pickBrowserRoot(); if (r) { setRoots(browserRoots()); navigate(ap, { kind: 'browser', path: r }); } }}><I name="plus" /><span>Ordner öffnen …</span></button>
        <p className="hint of-sidehint">Browser-Version: Ordner muss einmal freigegeben werden. Papierkorb, Netzwerk, Packen und die meisten Werkzeuge gibt es nur in der Desktop-App.</p>
      </>}
      {favs.length > 0 && <><div className="of-sh">Favoriten</div>{favs.map((f, i) => <SideBtn key={i} icon="star" label={f.name} title={addrText(f.loc, connName)} on={sameLoc(aLoc, f.loc)} onClick={() => navigate(ap, f.loc)} onMiddle={() => openTab(ap, f.loc)}
        onContext={(ev) => { ev.preventDefault(); setMenu({ x: ev.clientX, y: ev.clientY, items: [
          { label: 'Öffnen', run: () => navigate(ap, f.loc) }, { label: 'In neuem Tab', run: () => openTab(ap, f.loc) },
          { label: 'Umbenennen', run: async () => { const n = await promptDlg('Favorit umbenennen', f.name); if (n) setFavs((x) => x.map((y, k) => (k === i ? { ...y, name: n } : y))); } },
          { label: 'Nach oben', disabled: i === 0, run: () => setFavs((x) => { const n = [...x]; [n[i - 1], n[i]] = [n[i], n[i - 1]]; return n; }) },
          { label: 'Entfernen', danger: true, run: () => setFavs((x) => x.filter((_, k) => k !== i)) },
        ] }); }} />)}</>}
      {hasFm && <>
        <div className="of-sh">Netzwerk</div>
        {vault?.conns.filter((c) => c.kind === 'webdav').map((c) => <SideBtn key={c.id} icon="network" label={c.name} on={aLoc.kind === 'dav' && aLoc.conn === c.id} onClick={() => navigate(ap, { kind: 'dav', conn: c.id, path: '/' })} />)}
        {sftp.map((c) => <SideBtn key={c.id} icon="terminal" label={c.name} title={`SFTP ${c.host}`} on={aLoc.kind === 'sftp' && aLoc.conn === c.id} onClick={() => navigate(ap, { kind: 'sftp', conn: c.id, path: '/' })} />)}
        <SideBtn icon={vault ? 'plug' : 'lock'} label={vault ? 'Verbindungen …' : 'NAS und Server …'} onClick={tools.net} />
      </>}
      {recent.length > 0 && <details className="of-recent"><summary className="of-sh">Zuletzt</summary>{recent.slice(0, 10).map((l, i) => <SideBtn key={i} icon="clock" label={locTitle(l, connName)} title={addrText(l, connName)} onClick={() => navigate(ap, l)} />)}</details>}
    </nav>
  );

  return (
    <div className="of">
      <div className="of-bar" role="toolbar" aria-label="Befehle">
        <Tb icon="newfolder" label="Neuer Ordner (Ctrl+Shift+N)" onClick={() => newFolder()} disabled={!canWrite(aLoc)} />
        <Tb icon="newfile" label="Neue Datei (Ctrl+Alt+N)" onClick={() => newFile()} disabled={aLoc.kind !== 'local' && !(aLoc.kind === 'browser' && aLoc.path !== '/')} />
        <i className="sep" />
        <Tb icon="cut" label="Ausschneiden (Ctrl+X)" onClick={() => copyClip(true)} disabled={!sel.length || (!canWrite(aLoc) && aLoc.kind !== 'search')} />
        <Tb icon="copy" label="Kopieren (Ctrl+C)" onClick={() => copyClip(false)} disabled={!sel.length} />
        <Tb icon="paste" label="Einfügen (Ctrl+V)" onClick={() => paste()} disabled={!canWrite(aLoc)} />
        <Tb icon="rename" label="Umbenennen (F2)" onClick={() => rename()} disabled={!sel.length || (!canWrite(aLoc) && aLoc.kind !== 'search')} />
        <Tb icon="trash" label={isLocalish(aLoc) ? 'In den Papierkorb (Entf)' : 'Löschen (Entf)'} onClick={() => trash()} disabled={!sel.length || aLoc.kind === 'archive' || aLoc.kind === 'home'} />
        {hasFm && <Tb icon="undo" label="Rückgängig (Ctrl+Z)" onClick={undo} />}
        <i className="sep" />
        {dual && <><Tb icon="copy" text="F5" label="In anderen Bereich kopieren (F5)" onClick={() => toOther(false)} disabled={!sel.length} /><Tb icon="cut" text="F6" label="In anderen Bereich verschieben (F6)" onClick={() => toOther(true)} disabled={!sel.length} /><i className="sep" /></>}
        <Tb icon="search" label="Suchen (Ctrl+Shift+F)" onClick={tools.search} />
        {hasFm && <ToolMenu items={[
          { label: 'Speicherplatz analysieren', icon: 'pie', run: tools.analyze },
          { label: 'Doppelte Dateien finden', icon: 'dupe', run: tools.dupes },
          { label: 'Ordner vergleichen', icon: 'compare', run: tools.compareDirs },
          { label: 'Dateien vergleichen', icon: 'compare', run: tools.compareFiles },
          { label: 'Mehrfach umbenennen', icon: 'rename', run: () => rename(), disabled: sel.length < 2 },
          { label: 'Prüfsummen', icon: 'hash', run: tools.checksums },
          { label: 'Packen', icon: 'pack', run: () => compress(), disabled: !sel.length },
          { sep: true },
          { label: 'Suchindex', icon: 'index', run: tools.index },
          { label: 'Verlauf', icon: 'history', run: tools.history },
          { label: 'Netzwerk und NAS', icon: 'network', run: tools.net },
          { sep: true },
          { label: verify ? '✓ Kopien prüfen (SHA-256)' : 'Kopien prüfen (SHA-256)', icon: 'check', run: () => setVerify(!verify) },
        ]} setMenu={setMenu} />}
        {!hasFm && <Tb icon="compare" label="Dateien vergleichen" onClick={tools.compareFiles} />}
        <span className="grow" />
        <Tb icon={tabOf(ap).view === 'tiles' ? 'list' : 'tiles'} label={tabOf(ap).view === 'tiles' ? 'Details (Ctrl+1)' : 'Kacheln (Ctrl+2)'} onClick={() => updTab(ap, (t) => ({ ...t, view: t.view === 'tiles' ? 'details' : 'tiles' }))} />
        <Tb icon={showHidden ? 'eye' : 'eyeoff'} label={showHidden ? 'Versteckte ausblenden (Ctrl+H)' : 'Versteckte zeigen (Ctrl+H)'} onClick={() => setShowHidden(!showHidden)} on={showHidden} />
        <Tb icon="dual" label={dual ? 'Ein Bereich (Ctrl+D)' : 'Zwei Bereiche (Ctrl+D)'} onClick={() => { if (dual) setAp(0); setDual(!dual); }} on={dual} />
        <Tb icon="panel" label="Vorschau (F3)" onClick={() => setPreview(!preview)} on={preview} />
        <Tb icon="cmd" label="Alle Befehle (Ctrl+P)" onClick={() => setPalette(true)} />
      </div>
      <div className="of-main">
        {side}
        <Splitter onDrag={(dx) => setSideW((w) => Math.max(150, Math.min(380, w + dx)))} />
        <div className={'of-panes' + (dual ? ' dual' : '')}>
          {[0, ...(dual ? [1] : [])].map((p) => (
            <Pane key={p} idx={p} pane={panes[p]} active={ap === p} data={p === 0 ? d0 : d1} items={itemsOf(p)} focusIdx={fIdxOf(p)} showHidden={showHidden} cut={cutSet} api={stableApi[p]} fav={isFav(tabOf(p).loc)} connKey={connKey}
              platform={info?.platform || ''} editAddr={sig.addr} focusFilter={sig.filter} focusList={sig.list} dual={dual} />
          ))}
        </div>
        {preview && <>
          <Splitter onDrag={(dx) => setPreviewW((w) => Math.max(220, Math.min(900, w - dx)))} />
          <aside className="of-preview" style={{ width: previewW }} aria-label="Vorschau">
            <Preview src={pv} actions={pv && <>
              <button className="btn sm" onClick={() => focused && openEntry(ap, focused)}><I name="open" />Öffnen</button>
              {desktop && isLocalish(fLoc) && focused && !focused.dir && toolsFor(focused.name).slice(0, 3).map((t) => <button key={t.id} className="btn sm ghost" onClick={() => openInTool(t.id, t.title, focused)} title={`In ${t.title} öffnen`}>{t.title}</button>)}
            </>} />
          </aside>
        </>}
      </div>
      {queueOpen && <OpsDrawer ops={ops} onClose={() => setQueueOpen(false)} onOpen={(d) => navigate(ap, { kind: 'local', path: d })} note={note} />}
      <footer className="of-status" aria-live="polite">
        <span>{aD.loading ? `Wird gelesen … ${aD.entries.length.toLocaleString('de-CH')}` : `${aItems.length.toLocaleString('de-CH')} Einträge`}{!showHidden && aD.entries.length > aItems.length && !tabOf(ap).filter ? ` (${(aD.entries.length - aItems.length).toLocaleString('de-CH')} versteckt)` : ''}{tabOf(ap).filter ? ` gefiltert von ${aD.entries.length.toLocaleString('de-CH')}` : ''}</span>
        {sel.length > 0 && <span>{sel.length.toLocaleString('de-CH')} gewählt{selSize ? ` · ${formatSize(selSize)}` : ''}</span>}
        {aD.ms > 0 && !aD.loading && <span className="muted" title="Zeit zum Einlesen">{aD.ms < 1000 ? `${Math.round(aD.ms)} ms` : `${(aD.ms / 1000).toFixed(1)} s`}</span>}
        {clip && <span className="muted">{clip.items.length} in der Zwischenablage ({clip.cut ? 'ausgeschnitten' : 'kopiert'})</span>}
        {verify && <span className="tag">Kopien werden geprüft</span>}
        <span className="grow" />
        {drive?.size ? <span className="muted">{drive.path}: {formatSize(drive.free)} frei</span> : null}
        {hasFm && <button className={'of-opsbtn' + (running.length ? ' run' : '') + (ops.some((o) => o.status === 'fehler') ? ' err' : '')} onClick={() => setQueueOpen(!queueOpen)} title="Aufträge (Ctrl+J)">
          <I name="queue" />{running.length ? <>{running.length} läuft{totalBytes ? ` · ${Math.round((doneBytes / totalBytes) * 100)} %` : ''}<span className="mini"><Progress value={totalBytes ? doneBytes / totalBytes : -1} /></span></> : ops.length ? `${ops.length} Aufträge` : 'Aufträge'}
        </button>}
      </footer>
      {toasts.length > 0 && <div className="of-toasts">{toasts.map((t) => <div key={t.id} className={'of-toast card' + (t.bad ? ' bad' : '')} role={t.bad ? 'alert' : 'status'}>{t.msg}<button className="x" onClick={() => setToasts((x) => x.filter((y) => y.id !== t.id))} aria-label="Schliessen"><I name="x" /></button></div>)}</div>}
      {menu && <ContextMenu x={menu.x} y={menu.y} items={menu.items} onClose={() => setMenu(null)} />}
      {palette && <Palette cmds={cmds} onClose={() => setPalette(false)} />}
      {conflictOp && <ConflictDialog key={conflictOp.id + conflictOp.conflict!.dst} op={conflictOp} onDecide={(a, all) => fm.opDecide(conflictOp.id, a, all).catch((e) => note(cleanErr(e), true))} onCancel={() => fm.opCancel(conflictOp.id)} />}
      {dlg}
      {netOpen && <NetTool vault={vault} setVault={setVault} sftp={sftp} setSftp={setSftp} onClose={() => setNetOpen(false)}
        openDav={(c) => navigate(ap, { kind: 'dav', conn: c.id, path: '/' })} openSftp={(c) => navigate(ap, { kind: 'sftp', conn: c.id, path: '/' })}
        openPath={(p) => { navigate(ap, { kind: 'local', path: p }); fm.drives().then((d) => setInfo((i) => i && { ...i, drives: d }), () => {}); }} />}
      <DialogHost />
    </div>
  );
}

function SideBtn({ icon, label, title, on, onClick, onMiddle, onContext, bar }: { icon: string; label: string; title?: string; on?: boolean; onClick: () => void; onMiddle?: () => void; onContext?: (e: React.MouseEvent) => void; bar?: number }) {
  return (
    <button className={'of-sb' + (on ? ' on' : '')} title={title || label} onClick={onClick} onAuxClick={(e) => { if (e.button === 1 && onMiddle) { e.preventDefault(); onMiddle(); } }} onContextMenu={onContext}>
      <I name={icon} /><span>{label}</span>{bar != null && <i className={'bar' + (bar > 0.9 ? ' full' : '')}><b style={{ width: `${Math.round(bar * 100)}%` }} /></i>}
    </button>
  );
}

function Tb({ icon, label, onClick, disabled, on, text }: { icon: string; label: string; onClick: () => void; disabled?: boolean; on?: boolean; text?: string }) {
  return <button className={'btn ghost sm of-tb' + (on ? ' on' : '')} onClick={onClick} disabled={disabled} title={label} aria-label={label} aria-pressed={on}><I name={icon} />{text && <span>{text}</span>}</button>;
}

function ToolMenu({ items, setMenu }: { items: MenuItem[]; setMenu: (m: { x: number; y: number; items: MenuItem[] }) => void }) {
  return <button className="btn ghost sm of-tb" title="Werkzeuge" aria-haspopup="menu" onClick={(e) => { const r = (e.currentTarget as HTMLElement).getBoundingClientRect(); setMenu({ x: r.left, y: r.bottom + 2, items }); }}><I name="pie" /><span>Werkzeuge</span></button>;
}

function OpsDrawer({ ops, onClose, onOpen, note }: { ops: OpSnap[]; onClose: () => void; onOpen: (dir: string) => void; note: (m: string, bad?: boolean) => void }) {
  const done = ops.filter((o) => ['fertig', 'fehler', 'abgebrochen'].includes(o.status)).length;
  return (
    <section className="of-ops card" aria-label="Aufträge">
      <header><b>Aufträge</b><span className="muted of-small">{ops.length ? `${ops.length - done} offen, ${done} beendet` : ''}</span><span className="grow" />
        <button className="btn sm ghost" disabled={!done} onClick={() => fm.opClear()}>Beendete entfernen</button><button className="btn sm ghost" onClick={onClose} aria-label="Schliessen"><I name="x" /></button></header>
      <div className="of-ops-list">
        {[...ops].reverse().map((o) => {
          const pct = o.bytes ? o.bytesDone / o.bytes : o.files ? o.filesDone / o.files : -1;
          const active = o.status === 'läuft' || o.status === 'wartet' || o.status === 'wartet auf Entscheidung';
          return (
            <div key={o.id} className={'of-op st-' + o.status.replace(/\s+/g, '-')}>
              <div className="row"><b className="ti" title={o.title}>{o.title}</b><span className="grow" /><span className={o.status === 'fehler' ? 'bad' : o.status === 'fertig' ? 'ok' : 'muted'}>{o.status}</span>
                {active && <button className="btn sm ghost" onClick={() => fm.opCancel(o.id)}>Abbrechen</button>}
                {o.canRetry && !active && o.errorCount > 0 && <button className="btn sm" onClick={() => fm.opRetry(o.id).catch((e) => note(cleanErr(e), true))}>Fehlgeschlagene wiederholen</button>}
                {o.dest && o.status === 'fertig' && <button className="btn sm ghost" onClick={() => onOpen(o.dest!)}>Ziel öffnen</button>}
              </div>
              {active && <Progress value={pct} />}
              <div className="of-small muted">
                {o.files ? `${o.filesDone.toLocaleString('de-CH')} von ${o.files.toLocaleString('de-CH')} Dateien` : ''}{o.bytes ? ` · ${formatSize(o.bytesDone)} von ${formatSize(o.bytes)}` : ''}{o.speed ? ` · ${formatSize(o.speed)}/s` : ''}
                {active && o.current ? <> · <span className="of-cur" title={o.current}>{o.current}</span></> : ''}
                {!active && o.ended ? ` · ${formatDate(o.ended)} (${Math.max(1, Math.round((o.ended - o.started) / 1000))} s)` : ''}
              </div>
              {o.errorCount > 0 && <details><summary className="bad of-small">{o.errorCount} Fehler</summary><ul className="of-errlist">{o.errors.map((e, i) => <li key={i}><b>{baseName(e.path)}</b>: {e.msg}</li>)}</ul></details>}
            </div>
          );
        })}
        {!ops.length && <p className="empty">Keine Aufträge. Kopieren, Verschieben, Packen und Übertragungen erscheinen hier mit Fortschritt.</p>}
      </div>
    </section>
  );
}


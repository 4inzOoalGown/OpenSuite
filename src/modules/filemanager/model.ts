// OpenFile: Orte, Tabs, Bereiche
import { remoteParent } from './api';
import { baseName, parentPath, type Entry, type SortKey } from './logic';
import type { SearchQ } from './dialogs';

export type LocKind = 'home' | 'local' | 'browser' | 'dav' | 'sftp' | 'archive' | 'search';
export interface Loc { kind: LocKind; path: string; conn?: string; sub?: string; q?: SearchQ; roots?: string[]; index?: boolean }
export interface Tab { id: string; loc: Loc; back: Loc[]; fwd: Loc[]; sort: SortKey; desc: boolean; view: 'details' | 'tiles'; filter: string }
export interface PaneState { tabs: Tab[]; active: number }
export interface TabData { key: string; entries: Entry[]; loading: boolean; error: string; sel: Set<string>; focus: string; anchor: string; ms: number; total: number; note?: string }

export const newId = () => Math.random().toString(36).slice(2, 10);
export const HOME: Loc = { kind: 'home', path: '' };
export const newTab = (loc: Loc, from?: Partial<Tab>): Tab => ({ id: newId(), loc, back: [], fwd: [], sort: from?.sort || 'name', desc: from?.desc || false, view: from?.view || 'details', filter: '' });
export const EMPTY: TabData = { key: '', entries: [], loading: false, error: '', sel: new Set(), focus: '', anchor: '', ms: 0, total: 0 };

export const locKey = (l: Loc) => `${l.kind}|${l.conn || ''}|${l.path}|${l.sub || ''}|${l.q ? JSON.stringify(l.q) + (l.roots || []).join(';') : ''}`;
export const sameLoc = (a: Loc, b: Loc) => locKey(a) === locKey(b);
export const isLocalish = (l: Loc) => l.kind === 'local' || l.kind === 'search';
export const canWrite = (l: Loc) => l.kind === 'local' || l.kind === 'browser' && l.path !== '/' || l.kind === 'dav' || l.kind === 'sftp';

export function locTitle(l: Loc, connName?: (id: string) => string): string {
  switch (l.kind) {
    case 'home': return 'Dieser PC';
    case 'local': return baseName(l.path) || l.path;
    case 'browser': return l.path === '/' ? 'Freigegebene Ordner' : baseName(l.path);
    case 'dav': case 'sftp': { const c = connName?.(l.conn || '') || 'Netzwerk'; return l.path === '/' || !l.path ? c : `${baseName(l.path)} (${c})`; }
    case 'archive': return l.sub ? baseName(l.sub) : baseName(l.path);
    case 'search': return `Suche: ${l.q?.name || l.q?.text || 'alles'}`;
  }
}

export function parentLoc(l: Loc): Loc | null {
  switch (l.kind) {
    case 'home': case 'search': return null;
    case 'local': { const p = parentPath(l.path); return p ? { kind: 'local', path: p } : HOME; }
    case 'browser': { const p = remoteParent(l.path); return p ? { kind: 'browser', path: p } : null; }
    case 'dav': case 'sftp': { const p = remoteParent(l.path || '/'); return p ? { ...l, path: p } : null; }
    case 'archive': {
      if (l.sub) { const i = l.sub.lastIndexOf('/'); return { ...l, sub: i > 0 ? l.sub.slice(0, i) : '' }; }
      const p = parentPath(l.path); return p ? { kind: 'local', path: p } : HOME;
    }
  }
}

export function archiveChildren(all: { name: string; dir: boolean; size: number; mtime: number; encrypted?: boolean; link?: boolean }[], sub: string): Entry[] {
  const pre = sub ? sub.replace(/\/+$/, '') + '/' : '';
  const out = new Map<string, Entry>();
  for (const e of all) {
    const n = e.name.replace(/\\/g, '/').replace(/^\/+/, '');
    if (!n.startsWith(pre)) continue;
    const rest = n.slice(pre.length).replace(/\/+$/, '');
    if (!rest) continue;
    const i = rest.indexOf('/');
    if (i >= 0) {
      const d = rest.slice(0, i);
      if (!out.has(d)) out.set(d, { name: d, path: pre + d, dir: true, size: 0, mtime: 0 });
    } else {
      const ex = out.get(rest);
      if (ex && ex.dir && !e.dir) continue;
      out.set(rest, { name: rest, path: pre + rest, dir: e.dir, size: e.size, mtime: e.mtime, link: e.link, err: e.encrypted ? 'verschlüsselt' : undefined });
    }
  }
  return [...out.values()];
}

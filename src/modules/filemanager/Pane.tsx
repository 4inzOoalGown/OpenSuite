// OpenFile: ein Bereich mit Tabs, Adresszeile und Liste
import { memo, useEffect, useLayoutEffect, useRef, useState } from 'react';
import { I, KIND_ICON } from './icons';
import { browserFile, fm, hasFm } from './api';
import { crumbs, formatDate, formatSize, KIND_LABEL, kindOf, type Entry, type SortKey } from './logic';
import { locTitle, type Loc, type PaneState, type Tab, type TabData } from './model';
import { describeQ } from './dialogs';
import { VirtualList } from './ui';

export interface PaneApi {
  activate: () => void; selectTab: (i: number) => void; closeTab: (i: number) => void; newTab: () => void; moveTab: (from: number, to: number) => void;
  navigate: (loc: Loc) => void; navText: (text: string) => void; up: () => void; back: () => void; fwd: () => void; reload: () => void;
  setFilter: (q: string) => void; setSort: (k: SortKey) => void; open: (e: Entry) => void;
  rowDown: (ev: React.MouseEvent, i: number) => void; rowClick: (ev: React.MouseEvent, i: number) => void; clearSel: () => void; keyDown: (ev: React.KeyboardEvent) => void;
  context: (ev: React.MouseEvent, e: Entry | null) => void; dragStart: (ev: React.DragEvent, e: Entry) => void; drop: (ev: React.DragEvent, target: Entry | null) => void;
  canDrop: (target: Entry | null) => boolean; openNet: () => void; toggleFav: () => void; isFav: boolean; connName: (id: string) => string; tabDragged: (ev: React.DragEvent, i: number) => void;
}

const thumbCache = new Map<string, string | null>();
const thumbQ: (() => Promise<void>)[] = [];
let thumbRunning = 0;
function pumpThumbs() {
  while (thumbRunning < 3 && thumbQ.length) { const f = thumbQ.pop()!; thumbRunning++; f().finally(() => { thumbRunning--; pumpThumbs(); }); }
}
async function makeThumb(blob: Blob): Promise<string | null> {
  const bmp = await createImageBitmap(blob, { resizeWidth: 192, resizeQuality: 'medium' } as ImageBitmapOptions);
  const c = document.createElement('canvas'); c.width = bmp.width; c.height = bmp.height;
  c.getContext('2d')!.drawImage(bmp, 0, 0); bmp.close();
  return c.toDataURL('image/jpeg', 0.8);
}
function Thumb({ e, loc, platform }: { e: Entry; loc: Loc; platform: string }) {
  const kind = kindOf(e);
  const key = `${loc.kind}|${e.path}|${e.mtime}|${e.size}`;
  const want = !e.dir && (kind === 'bild' || (hasFm && /win32|darwin/.test(platform) && (kind === 'pdf' || kind === 'video'))) && (loc.kind === 'local' || loc.kind === 'search' || loc.kind === 'browser') && e.size < 60 * 1048576;
  const [url, setUrl] = useState<string | null | undefined>(thumbCache.get(key));
  useEffect(() => {
    if (!want || thumbCache.has(key)) { setUrl(thumbCache.get(key)); return; }
    let alive = true;
    thumbQ.push(async () => {
      if (!alive) return;
      let u: string | null = null;
      try {
        if (loc.kind === 'browser') u = await makeThumb(await browserFile(e.path));
        else {
          if (/win32|darwin/.test(platform)) u = await fm.thumb(e.path, 192).catch(() => null);
          if (!u && kind === 'bild' && !/\.(tiff?|heic|heif)$/i.test(e.name) && e.size < 25 * 1048576) { const r = await fm.read(e.path, { max: 25 * 1048576 }); u = await makeThumb(new Blob([r.data as BlobPart])); }
        }
      } catch { u = null; }
      if (thumbCache.size > 800) thumbCache.delete(thumbCache.keys().next().value!);
      thumbCache.set(key, u);
      if (alive) setUrl(u);
    });
    pumpThumbs();
    return () => { alive = false; };
  }, [key, want]);
  if (url) return <img src={url} alt="" draggable={false} />;
  return <span className={'of-bigicon k-' + kind}><I name={KIND_ICON[kind] || 'file'} /></span>;
}

const Row = memo(function Row({ e, i, sel, foc, cut, where, drop, api, now }: { e: Entry; i: number; sel: boolean; foc: boolean; cut: boolean; where: boolean; drop: boolean; api: PaneApi; now: number }) {
  const kind = kindOf(e);
  return (
    <div className={'of-row' + (sel ? ' sel' : '') + (foc ? ' foc' : '') + (cut ? ' cut' : '') + (e.hidden ? ' hid' : '') + (drop ? ' drop' : '') + (e.broken || e.err ? ' broken' : '')} role="option" aria-selected={sel}
      draggable onDragStart={(ev) => api.dragStart(ev, e)} onMouseDown={(ev) => api.rowDown(ev, i)} onClick={(ev) => api.rowClick(ev, i)} onDoubleClick={() => api.open(e)} onContextMenu={(ev) => api.context(ev, e)} title={e.err || (e.broken ? 'Verknüpfung ohne Ziel' : undefined)}
      data-i={i}>
      <span className="nm"><span className={'ic k-' + kind}><I name={e.link ? 'link' : KIND_ICON[kind] || 'file'} /></span><span className="t">{e.name}</span></span>
      {where ? <span className="wh" title={e.where}>{e.where}</span> : <span className="ty">{e.err ? e.err : KIND_LABEL[kind]}</span>}
      <span className="dt">{e.mtime ? (now - e.mtime < 86400000 && now >= e.mtime ? 'heute ' + new Date(e.mtime).toLocaleTimeString('de-CH', { hour: '2-digit', minute: '2-digit' }) : formatDate(e.mtime)) : ''}</span>
      <span className="sz">{e.dir ? (e.size ? formatSize(e.size) : '') : formatSize(e.size)}</span>
    </div>
  );
});

export function Pane({ idx, pane, active, data, items, focusIdx, showHidden, cut, api, platform, editAddr, focusFilter, focusList, dual }: {
  idx: number; pane: PaneState; active: boolean; data: TabData; items: Entry[]; focusIdx: number; showHidden: boolean; cut: Set<string>; api: PaneApi; platform: string;
  editAddr: number; focusFilter: number; focusList: number; dual: boolean;
}) {
  const tab = pane.tabs[pane.active];
  const [editing, setEditing] = useState(false);
  const [addr, setAddr] = useState('');
  const [dropOn, setDropOn] = useState<string | null>(null);
  const filterRef = useRef<HTMLInputElement>(null);
  const boxRef = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(600);
  useEffect(() => { if (editAddr && active) { setAddr(addrText(tab.loc, api.connName)); setEditing(true); } }, [editAddr]);
  useEffect(() => { if (focusFilter && active) filterRef.current?.focus(); }, [focusFilter]);
  useEffect(() => { if (focusList && active) boxRef.current?.querySelector<HTMLElement>('.of-vlist')?.focus({ preventScroll: true }); }, [focusList, tab.id]);
  useLayoutEffect(() => {
    const el = boxRef.current!;
    const ro = new ResizeObserver(() => setWidth(el.clientWidth));
    ro.observe(el); setWidth(el.clientWidth);
    return () => ro.disconnect();
  }, []);
  const where = tab.loc.kind === 'search';
  const hiddenCount = data.entries.length - (showHidden ? data.entries.length : data.entries.filter((e) => !e.hidden).length);
  const now = Date.now();
  const onDragOverList = (ev: React.DragEvent) => {
    const row = (ev.target as HTMLElement).closest('.of-row,.of-tile') as HTMLElement | null;
    const e = row ? items[+row.dataset.i!] : null;
    const target = e && e.dir ? e : null;
    if (!api.canDrop(target)) { ev.dataTransfer.dropEffect = 'none'; setDropOn(null); return; }
    ev.preventDefault();
    ev.dataTransfer.dropEffect = ev.shiftKey ? 'move' : ev.ctrlKey ? 'copy' : (ev.dataTransfer.effectAllowed === 'copy' ? 'copy' : 'move');
    setDropOn(target ? target.path : '');
  };
  const onDropList = (ev: React.DragEvent) => {
    ev.preventDefault();
    const row = (ev.target as HTMLElement).closest('.of-row,.of-tile') as HTMLElement | null;
    const e = row ? items[+row.dataset.i!] : null;
    setDropOn(null);
    api.drop(ev, e && e.dir ? e : null);
  };
  const cols = Math.max(1, Math.floor((width - 8) / 124));
  const rowsOfTiles = tab.view === 'tiles' ? Array.from({ length: Math.ceil(items.length / cols) }, (_, r) => r) : [];
  const empty = (
    <div className="of-empty">
      {data.loading ? <p>Wird gelesen …</p> : data.error ? <>
        <I name="warn" /><p className="bad">{data.error}</p>
        <div className="row" style={{ justifyContent: 'center' }}>{/Tresor/.test(data.error) && <button className="btn sm pri" onClick={api.openNet}>Tresor entsperren</button>}<button className="btn sm" onClick={api.reload}>Erneut versuchen</button>{tab.back.length > 0 && <button className="btn sm" onClick={api.back}>Zurück</button>}</div>
      </> : tab.filter ? <><p>Nichts passt zu „{tab.filter}“.</p><button className="btn sm" onClick={() => api.setFilter('')}>Filter löschen</button></>
        : hiddenCount ? <p>Nur versteckte Einträge ({hiddenCount}). Ctrl+H zeigt sie.</p>
        : tab.loc.kind === 'search' ? <p>Keine Treffer.</p>
        : tab.loc.kind === 'browser' && tab.loc.path === '/' ? <><I name="folder" /><p>Noch kein Ordner freigegeben.</p><p className="of-small muted">Links „Ordner öffnen …“ wählen. Der Browser fragt einmal nach der Erlaubnis.</p></>
        : <><I name="folder" /><p>Dieser Ordner ist leer.</p><p className="of-small muted">Dateien hierher ziehen, Ctrl+V zum Einfügen oder Ctrl+Shift+N für einen neuen Ordner.</p></>}
    </div>
  );
  return (
    <section className={'of-pane' + (active ? ' act' : '')} onMouseDown={api.activate} aria-label={`Bereich ${idx + 1}`}>
      <div className="of-tabs" role="tablist" onDoubleClick={(e) => { if (e.target === e.currentTarget) api.newTab(); }}>
        {pane.tabs.map((t, i) => (
          <div key={t.id} role="tab" aria-selected={i === pane.active} className={'of-tab' + (i === pane.active ? ' on' : '')} title={addrText(t.loc, api.connName)}
            draggable onDragStart={(e) => { e.dataTransfer.setData('application/x-openfile-tab', JSON.stringify({ pane: idx, i })); e.dataTransfer.effectAllowed = 'move'; }}
            onDragOver={(e) => { if (e.dataTransfer.types.includes('application/x-openfile-tab')) e.preventDefault(); }}
            onDrop={(e) => { if (e.dataTransfer.types.includes('application/x-openfile-tab')) { e.preventDefault(); e.stopPropagation(); api.tabDragged(e, i); } }}
            onMouseDown={(e) => { if (e.button === 1) { e.preventDefault(); api.closeTab(i); } else api.selectTab(i); }}>
            <I name={tabIcon(t.loc)} /><span>{locTitle(t.loc, api.connName)}</span>
            {pane.tabs.length > 1 && <button className="x" aria-label="Tab schliessen" title="Tab schliessen (Ctrl+W)" onMouseDown={(e) => e.stopPropagation()} onClick={() => api.closeTab(i)}><I name="x" /></button>}
          </div>
        ))}
        <button className="of-tab-add" onClick={api.newTab} title="Neuer Tab (Ctrl+T)" aria-label="Neuer Tab"><I name="plus" /></button>
      </div>
      <div className="of-addr">
        <button className="btn ghost sm" disabled={!tab.back.length} onClick={api.back} title="Zurück (Alt+←)" aria-label="Zurück"><I name="back" /></button>
        <button className="btn ghost sm" disabled={!tab.fwd.length} onClick={api.fwd} title="Vorwärts (Alt+→)" aria-label="Vorwärts"><I name="fwd" /></button>
        <button className="btn ghost sm" onClick={api.up} disabled={tab.loc.kind === 'home' || tab.loc.kind === 'search' || (tab.loc.kind === 'browser' && tab.loc.path === '/')} title="Übergeordneter Ordner (Alt+↑)" aria-label="Übergeordneter Ordner"><I name="up" /></button>
        <button className="btn ghost sm" onClick={api.reload} title="Neu einlesen (Ctrl+R)" aria-label="Neu einlesen"><I name={data.loading ? 'clock' : 'refresh'} /></button>
        {editing ? (
          <input className="of-addr-in" autoFocus value={addr} spellCheck={false} aria-label="Adresse" onChange={(e) => setAddr(e.target.value)} onFocus={(e) => e.target.select()}
            onBlur={() => setEditing(false)} onKeyDown={(e) => { if (e.key === 'Enter') { setEditing(false); api.navText(addr); } if (e.key === 'Escape') setEditing(false); }} />
        ) : (
          <div className="of-crumbs" onClick={(e) => { if (e.target === e.currentTarget) { setAddr(addrText(tab.loc, api.connName)); setEditing(true); } }} title="Klicken zum Eintippen (Ctrl+L)">
            {crumbList(tab.loc, api.connName).map((c, i, a) => <span key={i} className="c">{i > 0 && <span className="sep">›</span>}<button onClick={() => api.navigate(c.loc)} disabled={i === a.length - 1 && false}>{c.label}</button></span>)}
          </div>
        )}
        <button className={'btn ghost sm' + (api.isFav ? ' fav' : '')} onClick={api.toggleFav} disabled={tab.loc.kind === 'search' || tab.loc.kind === 'home'} title={api.isFav ? 'Aus Favoriten entfernen (Ctrl+B)' : 'Zu Favoriten (Ctrl+B)'} aria-label="Favorit"><I name="star" /></button>
        <div className="of-filter"><I name="filter" /><input ref={filterRef} value={tab.filter} onChange={(e) => api.setFilter(e.target.value)} placeholder="Filtern" aria-label="Filtern (Ctrl+F)" spellCheck={false}
          onKeyDown={(e) => { if (e.key === 'Escape') { api.setFilter(''); boxRef.current?.querySelector<HTMLElement>('.of-vlist')?.focus(); } if (e.key === 'ArrowDown' || e.key === 'Enter') { e.preventDefault(); boxRef.current?.querySelector<HTMLElement>('.of-vlist')?.focus(); } }} />{tab.filter && <button className="x" onClick={() => api.setFilter('')} aria-label="Filter löschen"><I name="x" /></button>}</div>
      </div>
      {tab.loc.kind === 'search' && <div className="of-searchbar">{data.loading ? <I name="clock" /> : <I name="search" />}<span>{describeQ(tab.loc.q!)} {tab.loc.index ? 'im Index' : `in ${(tab.loc.roots || []).join(', ')}`}</span><span className="muted">{data.loading ? `${data.total.toLocaleString('de-CH')} geprüft …` : data.note || ''}</span></div>}
      <div ref={boxRef} className={'of-listbox' + (dropOn === '' ? ' drop' : '')} onDragOver={onDragOverList} onDragLeave={(e) => { if (!e.currentTarget.contains(e.relatedTarget as Node)) setDropOn(null); }} onDrop={onDropList}>
        {tab.view === 'details' && <div className={'of-head' + (where ? ' where' : '')} role="row">
          {([['name', 'Name'], [where ? null : 'type', where ? 'Ort' : 'Art'], ['mtime', 'Geändert'], ['size', 'Grösse']] as [SortKey | null, string][]).map(([k, l]) => (
            <button key={l} className={k && tab.sort === k ? 'on' : ''} disabled={!k} onClick={() => k && api.setSort(k)}>{l}{k && tab.sort === k && <span className="arr">{tab.desc ? '▼' : '▲'}</span>}</button>
          ))}
        </div>}
        {tab.view === 'details' ? (
          <VirtualList items={items} rowHeight={26} keyOf={(e) => e.path} focusIndex={focusIdx} label={locTitle(tab.loc, api.connName)} className={where ? 'where' : ''}
            onKeyDown={api.keyDown} onContextMenu={(e) => { if (!(e.target as HTMLElement).closest('.of-row')) api.context(e, null); }} onBackground={api.clearSel} empty={empty}
            render={(e, i) => <Row e={e} i={i} sel={data.sel.has(e.path)} foc={i === focusIdx && active} cut={cut.has(e.path)} where={where} drop={dropOn === e.path} api={api} now={now} />} />
        ) : (
          <VirtualList items={rowsOfTiles} rowHeight={128} keyOf={(r) => String(r)} focusIndex={Math.floor(focusIdx / cols)} label={locTitle(tab.loc, api.connName)} className="tiles"
            onKeyDown={(ev) => api.keyDown(Object.assign(ev, { cols }) as any)} onContextMenu={(e) => { if (!(e.target as HTMLElement).closest('.of-tile')) api.context(e, null); }} onBackground={api.clearSel} empty={empty}
            render={(r) => <div className="of-tilerow">{items.slice(r * cols, r * cols + cols).map((e, k) => { const i = r * cols + k; return (
              <div key={e.path} data-i={i} className={'of-tile' + (data.sel.has(e.path) ? ' sel' : '') + (i === focusIdx && active ? ' foc' : '') + (cut.has(e.path) ? ' cut' : '') + (e.hidden ? ' hid' : '') + (dropOn === e.path ? ' drop' : '')}
                draggable onDragStart={(ev) => api.dragStart(ev, e)} onMouseDown={(ev) => api.rowDown(ev, i)} onClick={(ev) => api.rowClick(ev, i)} onDoubleClick={() => api.open(e)} onContextMenu={(ev) => api.context(ev, e)} title={`${e.name}\n${e.dir ? 'Ordner' : formatSize(e.size)}${e.mtime ? ' · ' + formatDate(e.mtime) : ''}`}>
                <div className="th"><Thumb e={e} loc={tab.loc} platform={platform} /></div><span className="t">{e.name}</span>
              </div>); })}</div>} />
        )}
      </div>
      {dual && !active && <div className="of-pane-dim" />}
    </section>
  );
}

function tabIcon(l: Loc) { return l.kind === 'home' ? 'desktop' : l.kind === 'search' ? 'search' : l.kind === 'dav' || l.kind === 'sftp' ? 'network' : l.kind === 'archive' ? 'zip' : 'folder'; }

export function addrText(l: Loc, connName: (id: string) => string): string {
  switch (l.kind) {
    case 'home': return 'Dieser PC';
    case 'local': case 'browser': return l.path;
    case 'dav': case 'sftp': return `${connName(l.conn || '')}:${l.path || '/'}`;
    case 'archive': return l.path + (l.sub ? ' › ' + l.sub : '');
    case 'search': return describeQ(l.q!);
  }
}

function crumbList(l: Loc, connName: (id: string) => string): { label: string; loc: Loc }[] {
  const remote = (base: Loc, label: string) => {
    const parts = (l.path || '/').split('/').filter(Boolean);
    return [{ label, loc: { ...base, path: '/' } }, ...parts.map((p, i) => ({ label: p, loc: { ...base, path: '/' + parts.slice(0, i + 1).join('/') } }))];
  };
  switch (l.kind) {
    case 'home': return [{ label: 'Dieser PC', loc: l }];
    case 'local': return [{ label: 'Dieser PC', loc: { kind: 'home', path: '' } }, ...crumbs(l.path).map((c) => ({ label: c.label, loc: { kind: 'local' as const, path: c.path } }))];
    case 'browser': return remote({ kind: 'browser', path: '/' }, 'Freigegeben');
    case 'dav': case 'sftp': return remote({ kind: l.kind, path: '/', conn: l.conn }, connName(l.conn || ''));
    case 'archive': {
      const parts = (l.sub || '').split('/').filter(Boolean);
      return [...crumbs(l.path).map((c) => ({ label: c.label, loc: c.path === l.path ? { ...l, sub: '' } : { kind: 'local' as const, path: c.path } })), ...parts.map((p, i) => ({ label: p, loc: { ...l, sub: parts.slice(0, i + 1).join('/') } }))];
    }
    case 'search': return [{ label: 'Suchergebnis', loc: l }];
  }
}

export const sortTitle: Record<SortKey, string> = { name: 'Name', size: 'Grösse', mtime: 'Datum', type: 'Art' };
export type { Tab };

import { useEffect, useState } from 'react';
import { api, type Detail, type Library, type Photo } from './api';
import type { Key, Tr } from './i18n';
import { LABEL_COLOURS, LABELS, fmtBytes, fmtCaptured, fmtCount, fmtDate, fmtNumber, type View } from './model';
import { FlagMark, LabelDot, Stars, Thumb, type UI } from './shared';
import { Icon } from './ui';

export type ThumbMap = Record<number, string | null | undefined>;

export function Nav({ ui, lib, view, go, onNewCollection, onMenu }: {
  ui: UI; lib: Library | null; view: View; go: (v: View) => void; onNewCollection: () => void;
  onMenu: (e: React.MouseEvent, kind: 'folder' | 'collection', id: number) => void;
}) {
  const { t, locale } = ui;
  const c = lib?.counts;
  const item = (v: View, icon: string, label: string, n?: number, extra?: string) => (
    <button key={v} aria-current={view === v ? 'page' : undefined} onClick={() => go(v)} title={extra ?? label}>
      <Icon name={icon} /><span className="ou-trunc">{label}</span>{n !== undefined && <span className="ou-count">{fmtCount(n, locale)}</span>}
    </button>
  );
  return (
    <nav className="ou-nav op-nav" aria-label={t('navigation')}>
      <h4>{t('nav.catalogue')}</h4>
      {item('all', 'apps', t('view.all'), c?.all)}
      {item('picks', 'check', t('view.picks'), c?.picks)}
      {item('rejects', 'x', t('view.rejects'), c?.rejects)}
      {item('edited', 'pencil', t('view.edited'), c?.edited)}
      {item('raw', 'file', t('view.raw'), c?.raw)}
      <h4>{t('nav.folders')}</h4>
      {(lib?.folders ?? []).map((f) => (
        <button key={f.id} aria-current={view === `folder:${f.id}` ? 'page' : undefined} onClick={() => go(`folder:${f.id}`)} title={f.online ? f.path : t('folderOffline', { p: f.path })}
          onContextMenu={(e) => onMenu(e, 'folder', f.id)} className={f.online ? undefined : 'op-offline'}>
          <Icon name="folder" /><span className="ou-trunc">{f.path.split(/[\\/]/).filter(Boolean).pop() ?? f.path}</span><span className="ou-count">{fmtCount(f.photos, locale)}</span>
        </button>
      ))}
      {lib && lib.folders.length === 0 && <p className="op-empty-note">{t('noFolders')}</p>}
      <h4 className="op-nav-h">{t('nav.collections')}<button type="button" className="ou-icon-btn op-nav-add" aria-label={t('newCollection')} title={t('newCollection')} onClick={onNewCollection}><Icon name="plus" /></button></h4>
      {(lib?.collections ?? []).map((x) => (
        <button key={x.id} aria-current={view === `collection:${x.id}` ? 'page' : undefined} onClick={() => go(`collection:${x.id}`)} onContextMenu={(e) => onMenu(e, 'collection', x.id)}>
          <Icon name="box" /><span className="ou-trunc">{x.name}</span><span className="ou-count">{fmtCount(x.photos, locale)}</span>
        </button>
      ))}
      {(lib?.keywords.length ?? 0) > 0 && <h4>{t('nav.keywords')}</h4>}
      {(lib?.keywords ?? []).map((k) => (
        <button key={k.name} className="op-kwnav" aria-current={view === `keyword:${k.name}` ? 'page' : undefined} onClick={() => go(`keyword:${k.name}`)}>
          <span className="ou-trunc">{k.name}</span><span className="ou-count">{fmtCount(k.count, locale)}</span>
        </button>
      ))}
    </nav>
  );
}

export function Grid({ t, photos, thumbs, loadThumb, sel, active, onPick, onOpen, onMenu, size }: {
  t: Tr; photos: Photo[]; thumbs: ThumbMap; loadThumb: (id: number) => void; sel: Set<number>; active: number | null;
  onPick: (id: number, e: React.MouseEvent) => void; onOpen: (id: number) => void; onMenu: (e: React.MouseEvent, id: number) => void; size: number;
}) {
  return (
    <div className="op-grid" role="listbox" aria-multiselectable="true" aria-label={t('photos')} style={{ '--cell': `${size}px` } as React.CSSProperties} data-testid="grid">
      {photos.map((p) => (
        <div key={p.id} role="option" aria-selected={sel.has(p.id)} data-id={p.id} className={`op-cell${p.id === active ? ' op-active' : ''}${p.flag < 0 ? ' op-dim' : ''}`}
          onClick={(e) => onPick(p.id, e)} onDoubleClick={() => onOpen(p.id)} onContextMenu={(e) => onMenu(e, p.id)} title={p.path}>
          <Thumb url={thumbs[p.id]} load={() => loadThumb(p.id)} alt={p.name} />
          <div className="op-cell-foot">
            <span className="ou-trunc op-cell-name">{p.name}{p.copy_name && <span className="op-copy"> · {p.copy_name}</span>}</span>
            <LabelDot label={p.label} t={t} />
          </div>
          <div className="op-cell-meta">
            <Stars value={p.rating} t={t} small />
            <span className="ou-grow" />
            {p.edited && <span className="op-badge-edit" title={t('edited')}>±</span>}
            {p.raw && <span className="op-badge-raw">RAW</span>}
            <FlagMark flag={p.flag} t={t} />
          </div>
        </div>
      ))}
    </div>
  );
}

export function ListTable({ ui, photos, sel, active, onPick, onOpen, onMenu }: {
  ui: UI; photos: Photo[]; sel: Set<number>; active: number | null; onPick: (id: number, e: React.MouseEvent) => void; onOpen: (id: number) => void; onMenu: (e: React.MouseEvent, id: number) => void;
}) {
  const { t, locale } = ui;
  return (
    <table className="ou-table op-list-table" data-testid="list">
      <thead><tr><th>{t('col.name')}</th><th>{t('col.captured')}</th><th>{t('col.rating')}</th><th>{t('col.label')}</th><th>{t('col.flag')}</th><th>{t('col.camera')}</th><th className="ou-num">{t('col.dims')}</th><th className="ou-num">{t('col.size')}</th></tr></thead>
      <tbody>
        {photos.map((p) => (
          <tr key={p.id} data-id={p.id} aria-selected={sel.has(p.id)} className={p.id === active ? 'op-active' : undefined} onClick={(e) => onPick(p.id, e)} onDoubleClick={() => onOpen(p.id)} onContextMenu={(e) => onMenu(e, p.id)}>
            <td className="ou-trunc">{p.name}{p.copy_name && <span className="op-copy"> · {p.copy_name}</span>}</td>
            <td>{fmtCaptured(p.captured, locale) ?? <span className="op-muted">{t('noDate')}</span>}</td>
            <td><Stars value={p.rating} t={t} small /></td>
            <td><LabelDot label={p.label} t={t} />{p.label ? ` ${t(`label.${p.label}` as Key)}` : ''}</td>
            <td><FlagMark flag={p.flag} t={t} /></td>
            <td className="ou-trunc">{[p.make, p.model].filter(Boolean).join(' ') || <span className="op-muted">{t('unavailable')}</span>}</td>
            <td className="ou-num">{fmtCount(p.width, locale)} × {fmtCount(p.height, locale)}</td>
            <td className="ou-num">{fmtBytes(p.size, locale)}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

export function Filmstrip({ t, photos, thumbs, loadThumb, sel, active, onPick, onOpen }: {
  t: Tr; photos: Photo[]; thumbs: ThumbMap; loadThumb: (id: number) => void; sel: Set<number>; active: number | null; onPick: (id: number, e: React.MouseEvent) => void; onOpen: (id: number) => void;
}) {
  useEffect(() => {
    if (active != null) document.querySelector(`.op-film [data-id="${active}"]`)?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  }, [active]);
  return (
    <div className="op-film" role="listbox" aria-label={t('filmstrip')} data-testid="filmstrip">
      {photos.map((p) => (
        <div key={p.id} role="option" data-id={p.id} aria-selected={sel.has(p.id)} className={`op-film-cell${p.id === active ? ' op-active' : ''}`} onClick={(e) => onPick(p.id, e)} onDoubleClick={() => onOpen(p.id)} title={p.name}>
          <Thumb url={thumbs[p.id]} load={() => loadThumb(p.id)} alt={p.name} />
          {p.rating > 0 && <span className="op-film-stars">{'★'.repeat(p.rating)}</span>}
        </div>
      ))}
    </div>
  );
}

export function Inspector({ ui, detail, selCount, lib, onMeta, onKeywords, onCollection, onXmp, onReadXmp }: {
  ui: UI; detail: Detail | null; selCount: number; lib: Library | null;
  onMeta: (v: Partial<Pick<Photo, 'rating' | 'label' | 'flag' | 'title' | 'caption'>>) => void;
  onKeywords: (add: string[], remove: string[]) => void; onCollection: (id: number, add: boolean) => void; onXmp: () => void; onReadXmp: () => void;
}) {
  const { t, locale } = ui;
  const [kw, setKw] = useState('');
  const [title, setTitle] = useState('');
  const [caption, setCaption] = useState('');
  const [showAll, setShowAll] = useState(false);
  const p = detail?.photo;
  useEffect(() => { setTitle(p?.title ?? ''); setCaption(p?.caption ?? ''); }, [p?.id, p?.title, p?.caption]);
  if (!detail || !p) return <p className="op-empty-note op-pad">{t('selectPhoto')}</p>;
  const na = <span className="op-muted">{t('unavailable')}</span>;
  const row = (k: string, v: React.ReactNode) => (<><span className="ou-key">{k}</span><span className="ou-val">{v ?? na}</span></>);
  return (
    <div className="op-inspector" data-testid="inspector">
      {selCount > 1 && <p className="ou-inline-msg ou-info op-multi">{t('applyToN', { n: selCount })}</p>}
      <div className="ou-props op-props">
        <div className="ou-group">{t('grp.catalogue')}</div>
        {row(t('field.rating'), <Stars value={p.rating} onChange={(v) => onMeta({ rating: v })} t={t} />)}
        {row(t('field.label'), (
          <span className="op-labels" role="radiogroup" aria-label={t('field.label')}>
            {LABELS.map((l) => <button key={l} type="button" role="radio" aria-checked={p.label === l} aria-label={t(`label.${l}` as Key)} title={t(`label.${l}` as Key)} style={{ background: LABEL_COLOURS[l] }} onClick={() => onMeta({ label: p.label === l ? '' : l })} />)}
          </span>
        ))}
        {row(t('field.flag'), (
          <span className="op-seg op-seg-sm" role="group" aria-label={t('field.flag')}>
            {[[1, 'flag.pick'], [0, 'flag.none'], [-1, 'flag.reject']].map(([v, k]) => <button key={v} type="button" aria-pressed={p.flag === v} onClick={() => onMeta({ flag: v as number })}>{t(k as Key)}</button>)}
          </span>
        ))}
        {row(t('field.title'), <input className="ou-input" aria-label={t('field.title')} value={title} onChange={(e) => setTitle(e.target.value)} onBlur={() => title !== p.title && onMeta({ title })} onKeyDown={(e) => e.key === 'Enter' && (e.target as HTMLInputElement).blur()} />)}
        <span className="ou-key op-key-top">{t('field.caption')}</span>
        <span className="ou-val op-val-tall"><textarea className="ou-textarea" aria-label={t('field.caption')} rows={2} value={caption} onChange={(e) => setCaption(e.target.value)} onBlur={() => caption !== p.caption && onMeta({ caption })} /></span>
        <span className="ou-key op-key-top">{t('field.keywords')}</span>
        <span className="ou-val op-val-tall">
          <span className="op-tags">
            {p.keywords.map((k) => <span key={k} className="op-tag">{k}<button type="button" aria-label={t('removeKeyword', { k })} onClick={() => onKeywords([], [k])}><Icon name="x" /></button></span>)}
            <input className="ou-input op-kw-input" aria-label={t('addKeyword')} placeholder={t('addKeyword')} value={kw} list="op-kwlist" onChange={(e) => setKw(e.target.value)}
              onKeyDown={(e) => { if (e.key === 'Enter' && kw.trim()) { e.preventDefault(); onKeywords(kw.split(',').map((s) => s.trim()).filter(Boolean), []); setKw(''); } }} />
            <datalist id="op-kwlist">{(lib?.keywords ?? []).map((k) => <option key={k.name} value={k.name} />)}</datalist>
          </span>
        </span>
        {(lib?.collections.length ?? 0) > 0 && (<>
          <span className="ou-key op-key-top">{t('nav.collections')}</span>
          <span className="ou-val op-val-tall op-colls">
            {lib!.collections.map((c) => <label key={c.id} className="ou-check"><input type="checkbox" checked={detail.collections.includes(c.id)} onChange={(e) => onCollection(c.id, e.target.checked)} />{c.name}</label>)}
          </span>
        </>)}
        <div className="ou-group">{t('grp.file')}</div>
        {row(t('field.name'), <span className="ou-trunc" title={p.name}>{p.name}{p.copy_name ? ` (${p.copy_name})` : ''}</span>)}
        {row(t('field.path'), <span className="ou-trunc ou-mono" title={p.path}>{p.path}</span>)}
        {row(t('field.status'), detail.exists ? t('fileOk') : <span className="op-warn">{t('fileMissing')}</span>)}
        {row(t('field.format'), `${p.ext.toUpperCase()}${p.raw ? ' (RAW)' : ''} · ${t('bitsN', { n: p.bits })}`)}
        {row(t('field.dims'), `${fmtCount(p.width, locale)} × ${fmtCount(p.height, locale)} px · ${fmtNumber((p.width * p.height) / 1e6, locale, 1, 1)} MP`)}
        {row(t('field.size'), fmtBytes(p.size, locale))}
        {row(t('field.imported'), fmtDate(p.imported_at, locale))}
        {row(t('field.sidecar'), detail.sidecar ? t('sidecarYes') : t('sidecarNo'))}
        <div className="ou-group">{t('grp.camera')}</div>
        {row(t('field.captured'), fmtCaptured(p.captured, locale))}
        {row(t('field.camera'), [p.make, p.model].filter(Boolean).join(' ') || null)}
        {row(t('field.lens'), p.lens)}
        {row(t('field.shutter'), p.exposure ? `${p.exposure} s` : null)}
        {row(t('field.aperture'), p.fnumber ? `f/${fmtNumber(p.fnumber, locale, 1, 1)}` : null)}
        {row(t('field.iso'), p.iso ? fmtCount(p.iso, locale) : null)}
        {row(t('field.focal'), p.focal ? `${fmtNumber(p.focal, locale, 0, 1)} mm` : null)}
        {row(t('field.location'), p.gps_lat != null && p.gps_lon != null ? `${fmtNumber(p.gps_lat, locale, 5, 5)}, ${fmtNumber(p.gps_lon, locale, 5, 5)}` : null)}
        {row(t('field.artist'), p.artist)}
        {row(t('field.copyright'), p.copyright)}
      </div>
      <div className="op-insp-actions">
        <button type="button" className="ou-btn" onClick={onXmp} disabled={!detail.exists}>{t('writeXmp')}</button>
        <button type="button" className="ou-btn" onClick={onReadXmp} disabled={selCount < 2 && !detail.sidecar}>{t('readXmp')}</button>
        <button type="button" className="ou-btn" aria-expanded={showAll} onClick={() => setShowAll(!showAll)}>{t('allExif', { n: detail.exif.length })}</button>
      </div>
      <p className="op-hint op-pad-x">{t('xmpNote')}</p>
      {showAll && (
        <table className="ou-table ou-dense op-exif" data-testid="exif">
          <tbody>{detail.exif.map(([k, v]) => <tr key={k}><td>{k}</td><td className="ou-mono">{v}</td></tr>)}</tbody>
        </table>
      )}
      {detail.exif.length === 0 && <p className="op-empty-note op-pad">{t('noExif')}</p>}
    </div>
  );
}

export async function loadThumbs(ids: number[]) {
  const out: Record<number, string | null> = {};
  for (let i = 0; i < ids.length; i += 60) {
    const r = await api.thumbs(ids.slice(i, i + 60));
    for (const [k, v] of Object.entries(r)) out[Number(k)] = v;
  }
  return out;
}

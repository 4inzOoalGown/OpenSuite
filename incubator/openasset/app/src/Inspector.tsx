import { useEffect, useState } from 'react';
import type { Asset, Detail, Group, GroupKind } from './api';
import type { Key, Tr } from './i18n';
import { fmtBytes, fmtDate, fmtDuration, fmtNumber, isSafeUrl, parseTags, type Locale } from './model';
import { Icon } from './ui';
import { PreviewPane } from './Viewer';

export interface Actions {
  tag: (ids: number[], add: string[], remove?: string[]) => Promise<void>;
  rate: (ids: number[], r: number) => Promise<void>;
  texture: (ids: number[], v: boolean | null) => Promise<void>;
  link: (kind: GroupKind, gid: number, ids: number[], add: boolean) => Promise<void>;
  newGroup: (kind: GroupKind, ids: number[]) => void;
  licence: (id: number, l: string, u: string, a: string) => Promise<boolean>;
  showDuplicates: (hash: string) => void;
  select: (id: number) => void;
  removeMissing: (ids: number[]) => void;
  openPreview: (a: Asset) => void;
  findSimilar: (a: Asset) => void;
  copyColor: (hex: string) => void;
}

export const LICENCES = ['CC0-1.0', 'CC-BY-4.0', 'CC-BY-SA-4.0', 'CC-BY-NC-4.0', 'MIT', 'Apache-2.0', 'OFL-1.1', 'Public domain', 'Proprietary'];

export function Stars({ value, onSet, t, label }: { value: number; onSet: (r: number) => void; t: Tr; label: string }) {
  return (
    <span className="oa-stars" role="radiogroup" aria-label={label}>
      {[1, 2, 3, 4, 5].map((r) => (
        <button key={r} role="radio" aria-checked={value === r} aria-label={t('ratingN', { n: r })} title={t('ratingN', { n: r })} className={r <= value ? 'oa-on' : undefined}
          onClick={() => onSet(value === r ? 0 : r)}><Icon name="star" /></button>
      ))}
      {value > 0 && <button className="oa-clear" aria-label={t('ratingClear')} title={t('ratingClear')} onClick={() => onSet(0)}><Icon name="x" /></button>}
    </span>
  );
}

function TagEditor({ tags, all, onAdd, onRemove, t }: { tags: string[]; all: string[]; onAdd: (x: string[]) => void; onRemove?: (x: string) => void; t: Tr }) {
  const [v, setV] = useState('');
  const submit = () => { const x = parseTags(v); if (x.length) onAdd(x); setV(''); };
  return (
    <div className="oa-tagedit">
      {tags.map((x) => (
        <span key={x} className="oa-tag oa-tag-x">{x}{onRemove && <button aria-label={t('removeTag', { t: x })} onClick={() => onRemove(x)}><Icon name="x" /></button>}</span>
      ))}
      <input className="ou-input" data-testid="tag-input" aria-label={t('addTag')} placeholder={t('addTagHint')} value={v} list="oa-taglist" onChange={(e) => setV(e.target.value)}
        onKeyDown={(e) => { if (e.key === 'Enter') { e.preventDefault(); submit(); } }} />
      <datalist id="oa-taglist">{all.map((x) => <option key={x} value={x} />)}</datalist>
    </div>
  );
}

function GroupEditor({ kind, mine, all, ids, a, t }: { kind: GroupKind; mine: Group[]; all: Group[]; ids: number[]; a: Actions; t: Tr }) {
  const rest = all.filter((g) => !mine.some((m) => m.id === g.id));
  return (
    <div className="oa-tagedit">
      {mine.map((g) => (
        <span key={g.id} className="oa-tag oa-tag-x">{g.name}<button aria-label={t('removeFrom', { n: g.name })} onClick={() => void a.link(kind, g.id, ids, false)}><Icon name="x" /></button></span>
      ))}
      <select className="ou-select" aria-label={t(kind === 'collection' ? 'addToCollection' : 'addToProject')} value=""
        onChange={(e) => { const v = e.target.value; if (v === 'new') a.newGroup(kind, ids); else if (v) void a.link(kind, Number(v), ids, true); }}>
        <option value="">{t(kind === 'collection' ? 'addToCollection' : 'addToProject')}…</option>
        {rest.map((g) => <option key={g.id} value={g.id}>{g.name}</option>)}
        <option value="new">{t(kind === 'collection' ? 'newCollection' : 'newProject')}…</option>
      </select>
    </div>
  );
}

function LicenceForm({ d, a, t }: { d: Detail; a: Actions; t: Tr }) {
  const [l, setL] = useState(d.licence);
  const [u, setU] = useState(d.source_url);
  const [at, setAt] = useState(d.attribution);
  useEffect(() => { setL(d.licence); setU(d.source_url); setAt(d.attribution); }, [d.asset.id, d.licence, d.source_url, d.attribution]);
  const dirty = l !== d.licence || u !== d.source_url || at !== d.attribution;
  const badUrl = u.trim() !== '' && !isSafeUrl(u);
  return (
    <form className="oa-licence" onSubmit={(e) => { e.preventDefault(); if (!badUrl) void a.licence(d.asset.id, l, u, at); }}>
      <label className="ou-field"><span className="ou-label">{t('field.licence')}</span>
        <input className="ou-input" data-testid="licence" list="oa-licences" value={l} onChange={(e) => setL(e.target.value)} placeholder={t('licenceHint')} />
      </label>
      <datalist id="oa-licences">{LICENCES.map((x) => <option key={x} value={x} />)}</datalist>
      <label className="ou-field"><span className="ou-label">{t('field.source_url')}</span>
        <input className="ou-input" data-testid="source-url" type="url" value={u} aria-invalid={badUrl} onChange={(e) => setU(e.target.value)} placeholder="https://…" />
        {badUrl && <span className="ou-error-text">{t('err.bad_url')}</span>}
      </label>
      <label className="ou-field"><span className="ou-label">{t('field.attribution')}</span>
        <textarea className="ou-textarea" data-testid="attribution" rows={2} value={at} onChange={(e) => setAt(e.target.value)} placeholder={t('attributionHint')} />
      </label>
      <div className="oa-actions">
        <button className="ou-btn ou-primary" type="submit" disabled={!dirty || badUrl}>{t('saveLicence')}</button>
        {dirty && <button className="ou-btn" type="button" onClick={() => { setL(d.licence); setU(d.source_url); setAt(d.attribution); }}>{t('reset')}</button>}
      </div>
    </form>
  );
}

function Prop({ k, children, mono }: { k: string; children: React.ReactNode; mono?: boolean }) {
  return <><span className="ou-key" title={k}>{k}</span><span className={`ou-val${mono ? ' ou-mono' : ''}`}>{children}</span></>;
}

function refList(list: { uri: string; exists: boolean | null }[] | undefined, t: Tr) {
  if (!list || !list.length) return <span className="ou-muted">{t('none')}</span>;
  return (
    <ul className="oa-reflist">
      {list.map((r, i) => (
        <li key={i} className={r.exists === false ? 'oa-warn' : undefined}>
          <span className="ou-mono">{r.uri}</span>
          {r.exists === false && <span className="ou-badge ou-warn">{t('refMissing')}</span>}
          {r.exists === null && <span className="ou-badge ou-warn">{t('refOutside')}</span>}
        </li>
      ))}
    </ul>
  );
}

export function SingleInspector({ d, thumb, t, tErr, locale, a, allTags, collections, projects }: {
  d: Detail; thumb?: string; t: Tr; tErr: (e: unknown) => string; locale: Locale; a: Actions; allTags: string[]; collections: Group[]; projects: Group[];
}) {
  const x = d.asset;
  const m = d.meta ?? {};
  const n = (v: number | null | undefined) => (v == null ? '–' : fmtNumber(v, locale));
  const exif = m.exif ? Object.entries(m.exif) : [];
  const audioTags = m.tags ? Object.entries(m.tags) : [];
  return (
    <div className="oa-insp" data-testid="inspector">
      <div className="oa-ihead">
        <b title={x.name}>{x.name}</b>
        <span className="ou-badge">{x.format.toUpperCase()}</span>
        {x.status !== 'ok' && <span className={`ou-badge ${x.status === 'missing' ? 'ou-warn' : 'ou-error'}`}>{t(`status.${x.status}` as Key)}</span>}
        {x.texture && <span className="ou-badge ou-info">{t('texture')}</span>}
      </div>
      <div className={`oa-ipreview oa-pk-${x.kind}`}>
        <PreviewPane asset={x} t={t} tErr={tErr} locale={locale} thumb={thumb} />
      </div>
      <div className="oa-actions">
        <button className="ou-btn" onClick={() => a.openPreview(x)} disabled={x.status === 'missing'} title="Space"><Icon name="open" />{t('openPreview')}</button>
        <button className="ou-btn" onClick={() => void navigator.clipboard?.writeText(x.path)}><Icon name="copy" />{t('copyPath')}</button>
        {x.kind === 'image' && x.status === 'ok' && <button className="ou-btn" onClick={() => a.findSimilar(x)}><Icon name="search" />{t('findSimilar')}</button>}
        {x.status === 'missing' && <button className="ou-btn ou-danger" onClick={() => a.removeMissing([x.id])}><Icon name="trash" />{t('removeFromCatalogue')}</button>}
      </div>
      {x.error && <p className="ou-inline-msg ou-error" data-testid="asset-error">{t(x.status === 'unreadable' ? 'unreadableReason' : 'parseReason', { e: x.error })}</p>}
      {d.thumb_error && !x.error && <p className="ou-inline-msg ou-warn">{t('thumbReason', { e: d.thumb_error })}</p>}
      <h4>{t('rating')}</h4>
      <Stars value={x.rating} onSet={(r) => void a.rate([x.id], r)} t={t} label={t('rating')} />
      <h4>{t('tags')}</h4>
      <TagEditor tags={x.tags} all={allTags} t={t} onAdd={(v) => void a.tag([x.id], v)} onRemove={(v) => void a.tag([x.id], [], [v])} />
      <h4>{t('properties')}</h4>
      <div className="ou-props oa-props">
        <Prop k={t('field.path')} mono><span className="oa-wrap" title={x.path}>{x.path}</span></Prop>
        <Prop k={t('field.size')}>{fmtBytes(x.size, locale)} <span className="ou-muted">({n(x.size)} B)</span></Prop>
        <Prop k={t('field.modified')}>{fmtDate(x.mtime, locale)}</Prop>
        <Prop k={t('field.type')}>{t(`kind.${x.kind}` as Key)} · {x.format.toUpperCase()}{m.content_format ? ` (${t('contentIs', { f: m.content_format.toUpperCase() })})` : ''}</Prop>
        {x.kind === 'image' && <>
          <Prop k={t('field.dimensions')}>{x.width != null ? `${n(x.width)} × ${n(x.height)} px` : '–'}</Prop>
          {m.color && <Prop k={t('field.color')}>{m.color}</Prop>}
          <Prop k={t('texture')}>
            <select className="ou-select" aria-label={t('texture')} value={x.texture_manual == null ? 'auto' : x.texture_manual ? 'yes' : 'no'}
              onChange={(e) => void a.texture([x.id], e.target.value === 'auto' ? null : e.target.value === 'yes')}>
              <option value="auto">{t(x.texture_auto ? 'texAutoYes' : 'texAutoNo')}</option>
              <option value="yes">{t('texYes')}</option>
              <option value="no">{t('texNo')}</option>
            </select>
          </Prop>
        </>}
        {x.kind === 'audio' && <>
          <Prop k={t('field.duration')}>{x.duration_ms != null ? fmtDuration(x.duration_ms, locale) : '–'}</Prop>
          <Prop k={t('field.sampleRate')}>{x.sample_rate != null ? `${n(x.sample_rate)} Hz` : '–'}</Prop>
          <Prop k={t('field.channels')}>{n(x.channels)}</Prop>
          {m.codec && <Prop k={t('field.codec')}>{m.codec}{m.bits_per_sample ? ` · ${m.bits_per_sample} bit` : ''}</Prop>}
        </>}
        {x.kind === 'model' && <>
          <Prop k={t('field.vertices')}>{n(x.vertices)}</Prop>
          <Prop k={t('field.triangles')}>{n(x.triangles)}</Prop>
          {m.bbox && <Prop k={t('field.bbox')}>{m.bbox.size.map((v) => fmtNumber(v, locale, 0, 3)).join(' × ')}</Prop>}
          {m.encoding && <Prop k={t('field.encoding')}>{m.encoding}</Prop>}
          {m.generator && <Prop k={t('field.generator')}>{m.generator}</Prop>}
        </>}
        <Prop k={t('field.hash')} mono><span title={x.hash ?? ''}>{x.hash ? `${x.hash.slice(0, 16)}…` : t('notHashed')}</span></Prop>
      </div>
      {x.kind === 'image' && d.colors.length > 0 && <>
        <h4>{t('mainColors')}</h4>
        <div className="oa-swatches" data-testid="swatches">
          {d.colors.map((c) => (
            <button key={c.hex} className="oa-swatch" title={t('copyColor', { c: c.hex, n: t(`color.${c.name}` as Key) })} aria-label={t('copyColor', { c: c.hex, n: t(`color.${c.name}` as Key) })} onClick={() => a.copyColor(c.hex)}>
              <span style={{ background: c.hex }} /><code>{c.hex}</code><small>{fmtNumber(c.share * 100, locale)} %</small>
            </button>
          ))}
        </div>
      </>}
      {x.kind === 'model' && <>
        <h4>{t('materials')}</h4>
        {m.materials?.length ? <ul className="oa-reflist">{m.materials.map((v) => <li key={v}>{v}</li>)}</ul> : <span className="ou-muted">{t('none')}</span>}
        <h4>{t('texturesReferenced')}</h4>
        {refList(m.textures, t)}
        {m.buffers && <><h4>{t('buffers')}</h4>{refList(m.buffers, t)}</>}
        {m.missing_libraries && <><h4>{t('mtlMissing')}</h4>{refList(m.missing_libraries, t)}</>}
      </>}
      {exif.length > 0 && <>
        <h4>EXIF</h4>
        <div className="ou-props oa-props">{exif.map(([k, v]) => <Prop key={k} k={k}>{v}</Prop>)}</div>
      </>}
      {audioTags.length > 0 && <>
        <h4>{t('audioTags')}</h4>
        <div className="ou-props oa-props">{audioTags.map(([k, v]) => <Prop key={k} k={k}>{v}</Prop>)}</div>
      </>}
      <h4>{t('collections')}</h4>
      <GroupEditor kind="collection" mine={d.collections} all={collections} ids={[x.id]} a={a} t={t} />
      <h4>{t('projects')}</h4>
      <GroupEditor kind="project" mine={d.projects} all={projects} ids={[x.id]} a={a} t={t} />
      <h4>{t('licence')}</h4>
      <LicenceForm d={d} a={a} t={t} />
      <h4>{t('view.duplicates')}</h4>
      {d.duplicates.length ? (
        <>
          <span className="ou-muted">{t('duplicatesN', { n: d.duplicates.length })}</span>
          <ul className="oa-reflist">{d.duplicates.map((o) => <li key={o.id}><button className="oa-link" onClick={() => a.select(o.id)}>{o.path}</button></li>)}</ul>
          <div className="oa-actions"><button className="ou-btn" onClick={() => x.hash && a.showDuplicates(x.hash)}>{t('showGroup')}</button></div>
        </>
      ) : <span className="ou-muted">{x.hash ? t('noDuplicates') : t('notHashed')}</span>}
    </div>
  );
}

export function MultiInspector({ items, t, locale, a, allTags, collections, projects }: {
  items: Asset[]; t: Tr; locale: Locale; a: Actions; allTags: string[]; collections: Group[]; projects: Group[];
}) {
  const ids = items.map((x) => x.id);
  const bytes = items.reduce((s, x) => s + x.size, 0);
  const common = items.length ? items[0].tags.filter((tg) => items.every((x) => x.tags.includes(tg))) : [];
  const images = items.filter((x) => x.kind === 'image').map((x) => x.id);
  const missing = items.filter((x) => x.status === 'missing').map((x) => x.id);
  return (
    <div className="oa-insp" data-testid="inspector-multi">
      <div className="oa-ihead"><b>{t('selectedN', { n: fmtNumber(items.length, locale) })}</b><span className="ou-muted">{fmtBytes(bytes, locale)}</span></div>
      <h4>{t('rating')}</h4>
      <Stars value={items.every((x) => x.rating === items[0].rating) ? items[0].rating : 0} onSet={(r) => void a.rate(ids, r)} t={t} label={t('rating')} />
      <h4>{t('tagsCommon')}</h4>
      <TagEditor tags={common} all={allTags} t={t} onAdd={(v) => void a.tag(ids, v)} onRemove={(v) => void a.tag(ids, [], [v])} />
      <h4>{t('collections')}</h4>
      <GroupEditor kind="collection" mine={[]} all={collections} ids={ids} a={a} t={t} />
      <h4>{t('projects')}</h4>
      <GroupEditor kind="project" mine={[]} all={projects} ids={ids} a={a} t={t} />
      {images.length > 0 && <>
        <h4>{t('texture')}</h4>
        <div className="oa-actions">
          <button className="ou-btn" onClick={() => void a.texture(images, true)}>{t('texYes')}</button>
          <button className="ou-btn" onClick={() => void a.texture(images, false)}>{t('texNo')}</button>
          <button className="ou-btn" onClick={() => void a.texture(images, null)}>{t('texAuto')}</button>
        </div>
      </>}
      {missing.length > 0 && <div className="oa-actions"><button className="ou-btn ou-danger" onClick={() => a.removeMissing(missing)}><Icon name="trash" />{t('removeMissingN', { n: missing.length })}</button></div>}
    </div>
  );
}

import { useEffect, useMemo, useState } from 'react';
import { api, type ClashRow, type ClashTest, type Diff, type ElementDetail, type Info, type Issue, type ModelEntry, type ModelState, type ModelSummary, type Transform, type V3, type Viewpoint } from './api';
import type { C } from './dialogs';
import type { Key } from './i18n';
import {
  buildTree, catColor, catLabel, collectElements, fmtCount, fmtDate, fmtLen, fmtMm, fmtMs, fmtNumber, fmtBytes, groupClashes, parseNum,
  type ClashGroup, type TreeNode,
} from './model';
import type { Measure, Section } from './viewer';
import { Icon } from './ui';

export interface Sel { model: string; index: number }
export type Ctx = (e: React.MouseEvent, items: Sel[], model?: string) => void;
const rgb = (c: V3) => `rgb(${Math.round(c[0] * 255)},${Math.round(c[1] * 255)},${Math.round(c[2] * 255)})`;
const SPATIAL: Record<string, Key> = { IFCPROJECT: 'sp.project', IFCSITE: 'sp.site', IFCBUILDING: 'sp.building', IFCBUILDINGSTOREY: 'sp.storey', IFCSPACE: 'sp.space' };
const spatialLabel = (t: C['t'], ty: string) => (SPATIAL[ty] ? t(SPATIAL[ty]) : ty.replace(/^IFC/, ''));

export const noteText = (t: C['t'], code: string) => { const k = `note.${code}` as Key; const r = t(k); return r === k ? code : r; };

export function Unavailable({ text }: { text: string }) {
  return <span className="ob-na">{text}</span>;
}

interface Row {
  key: string; depth: number; kind: 'model' | 'node' | 'group' | 'el' | 'more' | 'err'; label: string; sub?: string; count?: number; open?: boolean;
  model: string; items?: number[]; index?: number; color?: string; entry?: ModelEntry; state?: ModelState; node?: TreeNode;
}

export function ModelTree({ c, models, summaries, sel, q, onSelect, onModel, onVisible, onContext }: {
  c: C; models: { entry: ModelEntry; state: ModelState }[]; summaries: Record<string, ModelSummary>; sel: Sel[]; q: string;
  onSelect: (items: Sel[], add: boolean, node?: { model: string; node: TreeNode }) => void; onModel: (id: string) => void; onVisible: (id: string, v: boolean) => void; onContext: Ctx;
}) {
  const { t, locale } = c;
  const [toggled, setToggled] = useState<Set<string>>(new Set());
  const [cursor, setCursor] = useState<string | null>(null);
  const trees = useMemo(() => Object.fromEntries(Object.entries(summaries).map(([id, s]) => [id, buildTree(s, id)])), [summaries]);
  const selKeys = useMemo(() => new Set(sel.map((s) => `${s.model}#${s.index}`)), [sel]);
  const isOpen = (key: string, def: boolean) => def !== toggled.has(key);
  const toggle = (key: string) => setToggled((s) => { const n = new Set(s); if (n.has(key)) n.delete(key); else n.add(key); return n; });

  const rows = useMemo(() => {
    const out: Row[] = [];
    const LIMIT = 400;
    const qq = q.trim().toLowerCase();
    for (const { entry, state } of models) {
      const s = summaries[entry.id];
      const mopen = isOpen(entry.id, true);
      out.push({ key: entry.id, depth: 0, kind: 'model', label: entry.name, sub: t(`disc.${entry.discipline}` as Key), count: s?.elements.length, open: mopen, model: entry.id, entry, state });
      if (!state.ok) { out.push({ key: `${entry.id}:err`, depth: 1, kind: 'err', label: state.error ? c.tErr(state.error) : t('notLoaded'), model: entry.id }); continue; }
      if (!mopen || !s) continue;
      if (qq) {
        let n = 0;
        for (let i = 0; i < s.elements.length && n < LIMIT; i++) {
          const e = s.elements[i];
          if (e[2].toLowerCase().includes(qq) || e[0].toLowerCase().includes(qq) || catLabel(e[1]).toLowerCase().includes(qq) || e[6].toLowerCase().includes(qq)) {
            out.push({ key: `${entry.id}#${i}`, depth: 1, kind: 'el', label: e[2] || catLabel(e[1]), sub: catLabel(e[1]), model: entry.id, index: i, color: rgb(catColor(e[1], entry.discipline)) });
            n++;
          }
        }
        if (n >= LIMIT) out.push({ key: `${entry.id}:more`, depth: 1, kind: 'more', label: t('moreResults', { n: LIMIT }), model: entry.id });
        continue;
      }
      const tr = trees[entry.id];
      const walk = (node: TreeNode, depth: number) => {
        const open = isOpen(node.key, true);
        const elev = node.elevation !== null && node.ty === 'IFCBUILDINGSTOREY' ? `${fmtNumber(node.elevation, locale, 2)} m` : undefined;
        out.push({ key: node.key, depth, kind: 'node', label: node.name || spatialLabel(t, node.ty), sub: [spatialLabel(t, node.ty), elev].filter(Boolean).join(' · '), count: node.count, open, model: entry.id, node, items: collectElements(node) });
        if (!open) return;
        for (const k of node.children) walk(k, depth + 1);
        for (const g of node.groups) groupRows(g.key, g.category, g.elements, depth + 1);
      };
      const groupRows = (key: string, cat: string, els: number[], depth: number) => {
        const open = isOpen(key, false);
        out.push({ key, depth, kind: 'group', label: catLabel(cat), count: els.length, open, model: entry.id, items: els, color: rgb(catColor(cat, entry.discipline)) });
        if (!open) return;
        for (const i of els.slice(0, LIMIT)) {
          const e = s.elements[i];
          out.push({ key: `${entry.id}#${i}`, depth: depth + 1, kind: 'el', label: e[2] || catLabel(e[1]), sub: e[5] === 'mesh' ? undefined : t(`gk.${e[5]}` as Key), model: entry.id, index: i });
        }
        if (els.length > LIMIT) out.push({ key: `${key}:more`, depth: depth + 1, kind: 'more', label: t('moreInGroup', { n: fmtCount(els.length - LIMIT, locale) }), model: entry.id });
      };
      for (const r of tr.roots) walk(r, 1);
      for (const g of tr.unplaced) groupRows(g.key, g.category, g.elements, 1);
    }
    return out;
  }, [models, summaries, trees, toggled, q, locale, t]);

  const activate = (r: Row, add = false) => {
    setCursor(r.key);
    if (r.kind === 'model') onModel(r.model);
    else if (r.kind === 'el') onSelect([{ model: r.model, index: r.index! }], add);
    else if (r.kind === 'node' || r.kind === 'group') onSelect((r.items ?? []).map((index) => ({ model: r.model, index })), add, r.node ? { model: r.model, node: r.node } : undefined);
  };
  const onKey = (e: React.KeyboardEvent) => {
    const i = rows.findIndex((r) => r.key === cursor);
    const r = rows[i];
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      const n = rows[Math.max(0, Math.min(rows.length - 1, i + (e.key === 'ArrowDown' ? 1 : -1)))];
      if (n) { setCursor(n.key); document.querySelector(`[data-tkey="${CSS.escape(n.key)}"]`)?.scrollIntoView({ block: 'nearest' }); }
    } else if (r && (e.key === 'ArrowRight' || e.key === 'ArrowLeft') && r.open !== undefined) {
      e.preventDefault();
      if ((e.key === 'ArrowRight') !== r.open) toggle(r.key);
    } else if (r && (e.key === 'Enter' || e.key === ' ')) { e.preventDefault(); activate(r, e.ctrlKey || e.metaKey); }
  };

  if (!models.length) return <div className="ou-empty ob-tree-empty"><Icon name="box" /><b>{t('noModels')}</b><span>{t('noModelsHint')}</span></div>;
  return (
    <div className="ob-tree" role="tree" aria-label={t('modelTree')} tabIndex={0} onKeyDown={onKey} aria-activedescendant={cursor ? `t-${cursor}` : undefined}>
      {rows.map((r) => {
        const selected = r.kind === 'el' ? selKeys.has(r.key) : false;
        return (
          <div key={r.key} id={`t-${r.key}`} data-tkey={r.key} data-kind={r.kind} role="treeitem" aria-level={r.depth + 1} aria-expanded={r.open} aria-selected={selected}
            className={`ob-trow${r.key === cursor ? ' ob-cursor' : ''}${r.kind === 'model' ? ' ob-tmodel' : ''}`} style={{ paddingLeft: 4 + r.depth * 14 }}
            onClick={(e) => activate(r, e.ctrlKey || e.metaKey)}
            onContextMenu={(e) => { if (r.kind === 'more' || r.kind === 'err') return; e.preventDefault(); onContext(e, r.kind === 'el' ? [{ model: r.model, index: r.index! }] : (r.items ?? []).map((index) => ({ model: r.model, index })), r.kind === 'model' ? r.model : undefined); }}>
            {r.open !== undefined ? <button className="ob-twisty" tabIndex={-1} aria-hidden="true" onClick={(e) => { e.stopPropagation(); toggle(r.key); }}><Icon name="chev" /></button> : <span className="ob-twisty" />}
            {r.kind === 'model' && <input type="checkbox" className="ob-vis" checked={r.entry!.visible} aria-label={t('visibleIn', { n: r.label })} title={t('visibility')} onClick={(e) => e.stopPropagation()} onChange={(e) => onVisible(r.model, e.target.checked)} />}
            {r.kind === 'model' && <span className={`ob-disc ob-d-${r.entry!.discipline}`} />}
            {r.color && <span className="ob-swatch" style={{ background: r.color }} />}
            {r.kind === 'err' && <span className="ou-dot ou-error" />}
            <span className={`ob-tlabel${r.kind === 'more' || r.kind === 'err' ? ' ob-muted' : ''}`} title={r.label}>{r.label}</span>
            {r.sub && <span className="ob-tsub">{r.sub}</span>}
            {r.count !== undefined && <span className="ob-tcount">{fmtCount(r.count, locale)}</span>}
          </div>
        );
      })}
    </div>
  );
}

function Props({ rows }: { rows: [string, React.ReactNode][] }) {
  return <div className="ou-props ob-props">{rows.map(([k, v], i) => [<span key={`k${i}`} className="ou-key">{k}</span>, <span key={`v${i}`} className="ou-val">{v}</span>])}</div>;
}

const v3 = (p: V3 | null | undefined, locale: C['locale'], dec = 3) => (p ? p.map((x) => fmtNumber(x, locale, dec)).join(' / ') : null);

export function ElementInspector({ c, d, entry, onSelect }: { c: C; d: ElementDetail; entry: ModelEntry | undefined; onSelect: (s: Sel) => void }) {
  const { t, locale } = c;
  const e = d.element;
  const g = e.geom;
  const sets = useMemo(() => {
    const m = new Map<string, typeof d.props>();
    for (const p of d.props) { const l = m.get(p.set) ?? []; l.push(p); m.set(p.set, l); }
    return [...m.entries()];
  }, [d]);
  const na = (r: string) => <Unavailable text={r} />;
  return (
    <div className="ob-insp" data-testid="element-inspector">
      <div className="ob-ihead">
        <span className="ob-swatch" style={{ background: rgb(catColor(e.category, e.discipline)) }} />
        <b title={e.name}>{e.name || catLabel(e.category)}</b>
        <span className="ou-badge">{catLabel(e.category)}</span>
      </div>
      <Props rows={[
        [t('field.globalId'), <code className="ou-mono" data-testid="guid">{e.guid}</code>],
        [t('field.entity'), <span className="ou-mono">{e.ty}{e.predefined ? ` · ${e.predefined}` : ''}</span>],
        [t('field.expressId'), <span className="ou-mono">#{d.express_id}</span>],
        [t('field.model'), entry?.name ?? d.model],
        [t('field.discipline'), t(`disc.${e.discipline}` as Key)],
        [t('field.objectType'), e.object_type ?? na(t('na.notSet'))],
        [t('field.typeName'), e.type_name ?? na(t('na.noType'))],
        [t('field.tag'), e.tag ?? na(t('na.notSet'))],
        [t('field.location'), d.path.length ? d.path.map((p) => p.name || spatialLabel(t, p.ty)).join(' › ') : na(t('na.notContained'))],
        [t('field.host'), d.host ? <button className="ob-link" onClick={() => onSelect({ model: d.model, index: d.host!.index })}>{d.host.name || d.host.guid}</button> : na(t('na.noHost'))],
        [t('field.materials'), d.materials.length ? d.materials.join(', ') : na(t('na.noMaterial'))],
        [t('field.placement'), v3(d.placement, locale) ?? na(t('na.noPlacement'))],
        [t('field.worldBox'), d.world_bbox ? <span>{v3(d.world_bbox.min, locale)}<br />{v3(d.world_bbox.max, locale)}</span> : na(t('na.noGeometry'))],
      ]} />
      <h4>{t('geometry')}</h4>
      <Props rows={[
        [t('field.geomKind'), <span className={g.kind === 'mesh' ? '' : 'ob-warn'} data-testid="geom-kind">{t(`gk.${g.kind}` as Key)}</span>],
        [t('field.triangles'), fmtCount(g.triangles, locale)],
        [t('field.items'), g.items.length ? g.items.join(', ') : na(t('na.noRepresentation'))],
        ...(g.unsupported.length ? [[t('field.unsupported'), <span className="ob-warn">{g.unsupported.join(', ')}</span>] as [string, React.ReactNode]] : []),
        ...(g.notes.length ? [[t('field.notes'), <span>{g.notes.map((n) => noteText(t, n)).join('; ')}</span>] as [string, React.ReactNode]] : []),
      ]} />
      {g.kind !== 'mesh' && <p className="ob-side-note">{t(`gkHelp.${g.kind}` as Key)}</p>}
      {sets.length === 0 && <p className="ob-side-note">{t('noProps')}</p>}
      {sets.map(([name, props]) => (
        <details key={name} className="ob-pset" open>
          <summary>{name}<span className="ob-tcount">{props.length}</span></summary>
          <Props rows={props.map((p) => [p.name, p.value === '' ? na(t('na.empty')) : <span title={p.kind}>{p.value}</span>])} />
        </details>
      ))}
    </div>
  );
}

export function NodeInspector({ c, s, node, count }: { c: C; s: ModelSummary; node: TreeNode; count: number }) {
  const { t, locale } = c;
  const n = s.spatial[node.index];
  return (
    <div className="ob-insp">
      <div className="ob-ihead"><b>{n.name || spatialLabel(t, n.ty)}</b><span className="ou-badge">{spatialLabel(t, n.ty)}</span></div>
      <Props rows={[
        [t('field.globalId'), <code className="ou-mono">{n.guid}</code>],
        [t('field.entity'), n.ty],
        [t('field.longName'), n.long_name ?? <Unavailable text={t('na.notSet')} />],
        [t('field.elevation'), n.elevation !== null ? fmtLen(n.elevation, locale) : <Unavailable text={t('na.notSet')} />],
        [t('field.elements'), fmtCount(count, locale)],
      ]} />
    </div>
  );
}

const ident = (t: Transform) => t.tx === 0 && t.ty === 0 && t.tz === 0 && t.rz_deg === 0;

export function ModelInspector({ c, entry, state, s, models, info, onUpdate, onAlign, onExport, onRemove, onFit }: {
  c: C; entry: ModelEntry; state: ModelState; s: ModelSummary | undefined; models: { entry: ModelEntry; state: ModelState }[]; info: Info | null;
  onUpdate: (patch: Parameters<typeof api.updateModel>[1]) => Promise<void>; onAlign: (ref: string) => Promise<string[]>; onExport: () => void; onRemove: () => void; onFit: () => void;
}) {
  const { t, locale } = c;
  const tr = entry.transform;
  const [f, setF] = useState({ tx: '', ty: '', tz: '', rz: '' });
  const [ref, setRef] = useState('');
  const [notes, setNotes] = useState<string[]>([]);
  useEffect(() => {
    setF({ tx: fmtNumber(tr.tx, 'en-GB', 3).replace(/,/g, ''), ty: fmtNumber(tr.ty, 'en-GB', 3).replace(/,/g, ''), tz: fmtNumber(tr.tz, 'en-GB', 3).replace(/,/g, ''), rz: fmtNumber(tr.rz_deg, 'en-GB', 3).replace(/,/g, '') });
  }, [entry.id, tr.tx, tr.ty, tr.tz, tr.rz_deg]);
  useEffect(() => { setNotes([]); setRef(models.find((m) => m.entry.id !== entry.id && m.state.has_map_conversion)?.entry.id ?? ''); }, [entry.id]);
  const vals = { tx: parseNum(f.tx), ty: parseNum(f.ty), tz: parseNum(f.tz), rz: parseNum(f.rz) };
  const valid = Object.values(vals).every((v) => v !== null);
  const na = (r: string) => <Unavailable text={r} />;
  const crs = s?.crs;
  const mc = crs?.map_conversion;
  const pc = crs?.projected_crs;
  const set = (k: keyof typeof f) => (e: React.ChangeEvent<HTMLInputElement>) => setF((x) => ({ ...x, [k]: e.target.value }));
  return (
    <div className="ob-insp" data-testid="model-inspector">
      <div className="ob-ihead"><span className={`ob-disc ob-d-${entry.discipline}`} /><b title={entry.name}>{entry.name}</b>{s && <span className={`ou-badge${s.schema_supported ? '' : ' ou-warn'}`}>{s.schema}</span>}</div>
      <div className="ob-actions">
        <button className="ou-btn" onClick={onFit} disabled={!state.ok}><Icon name="search" />{t('fit')}</button>
        <button className="ou-btn" onClick={onExport} disabled={!state.ok}><Icon name="download" />{t('exportCopy')}</button>
        <button className="ou-btn ou-danger" onClick={onRemove}><Icon name="trash" />{t('removeModel')}</button>
      </div>
      {!state.ok && <div className="ou-inline-msg ou-error">{state.error ? c.tErr(state.error) : t('notLoaded')}</div>}
      <Props rows={[
        [t('field.file'), <code className="ou-mono">{entry.path}</code>],
        [t('field.discipline'), (
          <select className="ou-select ob-small" aria-label={t('field.discipline')} value={entry.discipline} onChange={(e) => void onUpdate({ discipline: e.target.value })}>
            {(info?.disciplines ?? [entry.discipline]).map((d) => <option key={d} value={d}>{t(`disc.${d}` as Key)}</option>)}
          </select>
        )],
        [t('field.added'), fmtDate(entry.added_at, locale)],
        ...(s ? [
          [t('field.schema'), s.schema_supported ? s.schema : <span className="ob-warn">{t('schemaUnsupported', { s: s.schema })}</span>],
          [t('field.originatingSystem'), s.header.originating_system || na(t('na.notInHeader'))],
          [t('field.timeStamp'), s.header.time_stamp || na(t('na.notInHeader'))],
          [t('field.unit'), `${s.unit.name} (× ${fmtNumber(s.unit.scale, locale, 0, 6)} m)`],
          [t('field.size'), `${fmtBytes(s.bytes, locale)} · ${t('entities', { n: fmtCount(s.entities, locale) })}`],
          [t('field.elements'), fmtCount(s.elements.length, locale)],
          [t('field.loadTime'), t('loadTimes', { p: fmtMs(s.parse_ms, locale), m: fmtMs(s.mesh_ms, locale) })],
          [t('field.geometry'), Object.entries(s.geometry.kinds).map(([k, n]) => `${t(`gk.${k}` as Key)}: ${fmtCount(n, locale)}`).join(' · ')],
          ...(Object.keys(s.geometry.unsupported).length ? [[t('field.unsupported'), <span className="ob-warn" data-testid="unsupported">{Object.entries(s.geometry.unsupported).map(([k, n]) => `${k} (${n})`).join(', ')}</span>]] : []),
          ...(Object.keys(s.geometry.notes).length ? [[t('field.notes'), <span>{Object.entries(s.geometry.notes).map(([k, n]) => `${noteText(t, k)} (${n})`).join('; ')}</span>]] : []),
          ...(s.warnings.length ? [[t('field.warnings'), <span className="ob-warn">{s.warnings.slice(0, 5).join('; ')}{s.warnings.length > 5 ? ` (+${s.warnings.length - 5})` : ''}</span>]] : []),
        ] as [string, React.ReactNode][] : []),
      ]} />
      {s && (
        <>
          <h4>{t('crs')}</h4>
          <Props rows={[
            [t('field.mapConversion'), mc ? <span data-testid="mapconv">E {fmtNumber(mc.eastings, locale, 3)} · N {fmtNumber(mc.northings, locale, 3)} · H {fmtNumber(mc.orthogonal_height, locale, 3)}</span> : na(t('na.noMapConversion'))],
            [t('field.gridRotation'), mc ? `${fmtNumber(mc.rotation_deg, locale, 4)}°` : na(t('na.noMapConversion'))],
            [t('field.scale'), mc ? (mc.scale !== null ? fmtNumber(mc.scale, locale, 0, 6) : t('scaleDefault')) : na(t('na.noMapConversion'))],
            [t('field.projectedCrs'), pc ? `${pc.name}${pc.description ? ` – ${pc.description}` : ''}` : na(t('na.noCrs'))],
            [t('field.datum'), pc?.geodetic_datum ?? na(pc ? t('na.notSet') : t('na.noCrs'))],
            [t('field.siteRef'), crs?.site_ref_latitude != null && crs.site_ref_longitude != null ? `${fmtNumber(crs.site_ref_latitude, locale, 6)}°, ${fmtNumber(crs.site_ref_longitude, locale, 6)}°${crs.site_ref_elevation != null ? `, ${fmtLen(crs.site_ref_elevation, locale, 2)}` : ''}` : na(t('na.noSiteRef'))],
            [t('field.trueNorth'), crs?.true_north_deg != null ? `${fmtNumber(crs.true_north_deg, locale, 3)}°` : na(t('na.noTrueNorth'))],
            [t('field.precision'), crs?.context_precision != null ? fmtNumber(crs.context_precision, locale, 0, 8) : na(t('na.notSet'))],
            [t('field.sitePlacement'), v3(crs?.site_placement, locale) ?? na(t('na.noPlacement'))],
            [t('field.bbox'), s.bbox ? <span>{v3(s.bbox.min, locale, 2)}<br />{v3(s.bbox.max, locale, 2)}</span> : na(t('na.noGeometry'))],
          ]} />
          {(crs?.notes ?? []).map((n) => <p key={n} className="ob-side-note">{noteText(t, n)}</p>)}
        </>
      )}
      <h4>{t('transform')}</h4>
      <p className="ob-side-note">{t('transformHelp')}</p>
      <form className="ob-tform" onSubmit={(e) => { e.preventDefault(); if (valid) void onUpdate({ transform: { tx: vals.tx!, ty: vals.ty!, tz: vals.tz!, rz_deg: vals.rz! } }); }}>
        {(['tx', 'ty', 'tz', 'rz'] as const).map((k) => (
          <label key={k} className="ou-field">
            <span className="ou-label">{t(`field.${k}` as Key)}</span>
            <div className="ou-unit"><input className={`ou-input${vals[k] === null ? ' ob-bad' : ''}`} aria-label={t(`field.${k}` as Key)} inputMode="decimal" value={f[k]} onChange={set(k)} data-testid={`tf-${k}`} /><span>{k === 'rz' ? '°' : 'm'}</span></div>
          </label>
        ))}
        <div className="ob-actions ob-span">
          <button type="submit" className="ou-btn ou-primary" disabled={!valid} data-testid="tf-apply">{t('apply')}</button>
          <button type="button" className="ou-btn" disabled={ident(tr)} onClick={() => void onUpdate({ transform: { tx: 0, ty: 0, tz: 0, rz_deg: 0 } })}>{t('reset')}</button>
        </div>
        <span className="ob-side-note ob-span">{t('pivotNote', { p: v3(tr.pivot, locale, 2) ?? '' })}</span>
      </form>
      <h4>{t('alignTitle')}</h4>
      <p className="ob-side-note">{t('alignHelp')}</p>
      <div className="ob-actions">
        <select className="ou-select" aria-label={t('alignReference')} value={ref} onChange={(e) => setRef(e.target.value)} data-testid="align-ref">
          <option value="">{t('alignReference')}</option>
          {models.filter((m) => m.entry.id !== entry.id).map((m) => <option key={m.entry.id} value={m.entry.id} disabled={!m.state.has_map_conversion}>{m.entry.name}{m.state.has_map_conversion ? '' : ` (${t('na.noMapConversion')})`}</option>)}
        </select>
        <button className="ou-btn" disabled={!ref || !mc} title={!mc ? t('na.noMapConversion') : undefined} onClick={() => void onAlign(ref).then(setNotes)} data-testid="align-btn">{t('align')}</button>
      </div>
      {!mc && <p className="ob-side-note">{t('alignNeedsMap')}</p>}
      {notes.map((n) => <p key={n} className="ob-side-note">{n}</p>)}
    </div>
  );
}

export const groupLabel = (g: string) => g.split(' × ').map(catLabel).join(' × ');

export function ClashInspector({ c, row, test, statuses, onStatus, onIssue, onZoom, onIsolate, onSelect, onOpenIssue }: {
  c: C; row: ClashRow; test: ClashTest; statuses: string[]; onStatus: (s: string) => void; onIssue: () => void; onZoom: () => void; onIsolate: () => void; onSelect: (s: Sel) => void; onOpenIssue: (g: string) => void;
}) {
  const { t, locale } = c;
  return (
    <div className="ob-insp" data-testid="clash-inspector">
      <div className="ob-ihead"><b>{t('clashN', { n: row.id.slice(0, 8) })}</b><span className={`ou-badge ob-st-${row.status}`}>{t(`status.${row.status}` as Key)}</span></div>
      <div className="ob-actions">
        <button className="ou-btn" onClick={onZoom}><Icon name="search" />{t('zoom')}</button>
        <button className="ou-btn" onClick={onIsolate}><Icon name="filter" />{t('isolate')}</button>
        {row.issue ? <button className="ou-btn" onClick={() => onOpenIssue(row.issue!)}><Icon name="link" />{t('openIssue')}</button> : <button className="ou-btn" onClick={onIssue}><Icon name="plus" />{t('createIssue')}</button>}
        <select className="ou-select ob-small" aria-label={t('field.status')} value={row.status} onChange={(e) => onStatus(e.target.value)}>
          {statuses.map((s) => <option key={s} value={s}>{t(`status.${s}` as Key)}</option>)}
        </select>
      </div>
      <Props rows={[
        [t('field.test'), test.name],
        [t('field.kind'), t(`kind.${row.kind}` as Key)],
        [row.kind === 'hard' ? t('field.penetration') : t('field.distance'), row.kind === 'hard' && row.contained ? `${fmtMm(row.value, locale)} · ${t('contained')}` : fmtMm(row.value, locale)],
        [t('field.point'), v3(row.point, locale)],
        [t('field.group'), groupLabel(row.group)],
        [t('field.storey'), row.storey || <Unavailable text={t('na.notContained')} />],
        [t('field.firstSeen'), fmtDate(row.first_seen, locale)],
      ]} />
      {(['a', 'b'] as const).map((k) => (
        <div key={k}>
          <h4><span className={`ob-ab ob-ab-${k}`} />{k === 'a' ? t('elementA') : t('elementB')}</h4>
          <Props rows={[
            [t('field.name'), <button className="ob-link" onClick={() => onSelect({ model: row[k].model, index: row[k].index })}>{row[k].name || catLabel(row[k].category)}</button>],
            [t('field.category'), catLabel(row[k].category)],
            [t('field.globalId'), <code className="ou-mono">{row[k].guid}</code>],
          ]} />
        </div>
      ))}
      <p className="ob-side-note">{row.kind === 'hard' ? t('penetrationHelp') : t('clearanceHelp')}</p>
    </div>
  );
}

export function IssueInspector({ c, issue, onEdit, onDelete, onComment, onApply }: {
  c: C; issue: Issue; onEdit: () => void; onDelete: () => void; onComment: (text: string) => Promise<void>; onApply: (v: Viewpoint) => void;
}) {
  const { t, locale } = c;
  const [text, setText] = useState('');
  const [snaps, setSnaps] = useState<Record<string, string>>({});
  useEffect(() => {
    let live = true;
    for (const v of issue.viewpoints) if (v.snapshot && !snaps[v.snapshot]) api.snapshot(v.snapshot).then((d) => { if (live) setSnaps((s) => ({ ...s, [v.snapshot!]: d })); }, () => undefined);
    return () => { live = false; };
  }, [issue.guid, issue.viewpoints.length]);
  const iv = (x: string) => (t(`iv.${x}` as Key) === `iv.${x}` ? x : t(`iv.${x}` as Key));
  return (
    <div className="ob-insp" data-testid="issue-inspector">
      <div className="ob-ihead"><b title={issue.title}>{issue.title}</b><span className="ou-badge">{iv(issue.status)}</span></div>
      <div className="ob-actions">
        <button className="ou-btn" onClick={onEdit}><Icon name="pencil" />{t('edit')}</button>
        <button className="ou-btn ou-danger" onClick={onDelete}><Icon name="trash" />{t('delete')}</button>
      </div>
      <Props rows={[
        [t('field.type'), iv(issue.topic_type)], [t('field.priority'), iv(issue.priority) || <Unavailable text={t('na.notSet')} />],
        [t('field.assigned'), issue.assigned_to || <Unavailable text={t('na.notSet')} />], [t('field.due'), issue.due_date ? fmtDate(issue.due_date, locale).slice(0, 10) : <Unavailable text={t('na.notSet')} />],
        [t('field.stage'), issue.stage || <Unavailable text={t('na.notSet')} />], [t('field.labels'), issue.labels.join(', ') || <Unavailable text={t('na.notSet')} />],
        [t('field.created'), `${fmtDate(issue.creation_date, locale)} · ${issue.creation_author}`],
        [t('field.modified'), issue.modified_date ? `${fmtDate(issue.modified_date, locale)} · ${issue.modified_author ?? ''}` : <Unavailable text={t('na.neverModified')} />],
        [t('field.files'), issue.ifc_files.join(', ') || <Unavailable text={t('na.notSet')} />],
        [t('field.guid'), <code className="ou-mono">{issue.guid}</code>],
      ]} />
      {issue.description && <p className="ob-desc">{issue.description}</p>}
      <h4>{t('viewpoints')} <span className="ob-tcount">{issue.viewpoints.length}</span></h4>
      {!issue.viewpoints.length && <p className="ob-side-note">{t('noViewpoints')}</p>}
      <div className="ob-vps">
        {issue.viewpoints.map((v, i) => (
          <button key={v.guid || i} className="ob-vp" onClick={() => onApply(v)} title={t('applyViewpoint')} data-testid="viewpoint">
            {v.snapshot && snaps[v.snapshot] ? <img src={snaps[v.snapshot]} alt={t('snapshotN', { n: i + 1 })} /> : <span className="ob-vp-none">{v.snapshot ? '…' : t('noSnapshot')}</span>}
            <span>{t('viewpointN', { n: i + 1 })}{v.camera ? '' : ` · ${t('noCamera')}`} · {t('selectedN', { n: v.selection.length })}{v.clipping.length ? ` · ${t('planesN', { n: v.clipping.length })}` : ''}</span>
          </button>
        ))}
      </div>
      <h4>{t('comments')} <span className="ob-tcount">{issue.comments.length}</span></h4>
      <ul className="ob-comments">
        {issue.comments.map((cm) => <li key={cm.guid}><span className="ob-muted">{fmtDate(cm.date, locale)} · {cm.author}</span><span>{cm.text}</span></li>)}
      </ul>
      <form className="ob-comment-form" onSubmit={(e) => { e.preventDefault(); if (text.trim()) void onComment(text).then(() => setText('')); }}>
        <textarea className="ou-textarea" rows={2} aria-label={t('addComment')} placeholder={t('addComment')} value={text} onChange={(e) => setText(e.target.value)} />
        <button type="submit" className="ou-btn" disabled={!text.trim()}>{t('addComment')}</button>
      </form>
    </div>
  );
}

export function ClashPanel({ c, tests, active, setActive, models, sel, setSel, onRow, onNew, onEdit, onDelete, onRun, running, onStatus, onContext }: {
  c: C; tests: ClashTest[]; active: ClashTest | null; setActive: (id: string) => void; models: ModelEntry[]; sel: string[]; setSel: (ids: string[]) => void; onRow: (r: ClashRow) => void;
  onNew: () => void; onEdit: () => void; onDelete: () => void; onRun: () => void; running: boolean; onStatus: (ids: string[], s: string) => void; onContext: (e: React.MouseEvent, r: ClashRow) => void;
}) {
  const { t, locale } = c;
  const [by, setBy] = useState<'group' | 'storey' | 'status'>('group');
  const [status, setStatus] = useState('');
  const [q, setQ] = useState('');
  const [closed, setClosed] = useState<Set<string>>(new Set());
  const last = active?.last ?? null;
  const groups: ClashGroup[] = useMemo(() => (last ? groupClashes(last.clashes, by, { status, q }) : []), [last, by, status, q]);
  const flat = useMemo(() => groups.flatMap((g) => (closed.has(g.key) ? [] : g.rows)), [groups, closed]);
  const name = (id: string) => models.find((m) => m.id === id)?.name ?? id;
  const setSpec = (s: ClashTest['a']) => `${s.models.length ? s.models.map(name).join(', ') : t('allModels')} · ${s.categories.length ? s.categories.map(catLabel).join(', ') : t('allCategories')}`;
  const onKey = (e: React.KeyboardEvent) => {
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
    e.preventDefault();
    const i = flat.findIndex((r) => r.id === sel[0]);
    const n = flat[Math.max(0, Math.min(flat.length - 1, i + (e.key === 'ArrowDown' ? 1 : -1)))];
    if (n) { setSel([n.id]); onRow(n); document.querySelector(`tr[data-clash="${n.id}"]`)?.scrollIntoView({ block: 'nearest' }); }
  };
  const click = (e: React.MouseEvent, r: ClashRow) => {
    if (e.ctrlKey || e.metaKey) setSel(sel.includes(r.id) ? sel.filter((x) => x !== r.id) : [...sel, r.id]);
    else if (e.shiftKey && sel.length) {
      const a = flat.findIndex((x) => x.id === sel[0]), b = flat.findIndex((x) => x.id === r.id);
      setSel(flat.slice(Math.min(a, b), Math.max(a, b) + 1).map((x) => x.id));
    } else { setSel([r.id]); onRow(r); }
  };
  return (
    <div className="ob-tab" data-testid="clash-panel">
      <div className="ob-tabbar">
        <select className="ou-select" aria-label={t('clashTest')} value={active?.id ?? ''} onChange={(e) => setActive(e.target.value)} data-testid="clash-test-select">
          {!tests.length && <option value="">{t('noClashTests')}</option>}
          {tests.map((x) => <option key={x.id} value={x.id}>{x.name}</option>)}
        </select>
        <button className="ou-btn ou-primary" disabled={!active || running} onClick={onRun} data-testid="run-clash">{running ? <span className="ou-spinner" /> : <Icon name="play" />}{t('run')}</button>
        <button className="ou-btn" onClick={onNew} disabled={!models.length}><Icon name="plus" />{t('newTest')}</button>
        <button className="ou-icon-btn" onClick={onEdit} disabled={!active} aria-label={t('editTest')} title={t('editTest')}><Icon name="pencil" /></button>
        <button className="ou-icon-btn" onClick={onDelete} disabled={!active} aria-label={t('deleteTest')} title={t('deleteTest')}><Icon name="trash" /></button>
        <span className="ou-sep" />
        <select className="ou-select" aria-label={t('groupBy')} value={by} onChange={(e) => setBy(e.target.value as typeof by)}>
          <option value="group">{t('groupBy.group')}</option><option value="storey">{t('groupBy.storey')}</option><option value="status">{t('groupBy.status')}</option>
        </select>
        <select className="ou-select" aria-label={t('filterStatus')} value={status} onChange={(e) => setStatus(e.target.value)}>
          <option value="">{t('allStatuses')}</option>
          {['new', 'active', 'reviewed', 'approved', 'resolved'].map((s) => <option key={s} value={s}>{t(`status.${s}` as Key)}</option>)}
        </select>
        <div className="ou-search ob-fsearch"><Icon name="search" /><input className="ou-input" type="search" aria-label={t('filterClashes')} placeholder={t('filterClashes')} value={q} onChange={(e) => setQ(e.target.value)} /></div>
        {sel.length > 1 && (
          <select className="ou-select" aria-label={t('setStatusN', { n: sel.length })} value="" onChange={(e) => e.target.value && onStatus(sel, e.target.value)}>
            <option value="">{t('setStatusN', { n: sel.length })}</option>
            {['new', 'active', 'reviewed', 'approved', 'resolved'].map((s) => <option key={s} value={s}>{t(`status.${s}` as Key)}</option>)}
          </select>
        )}
      </div>
      {active && (
        <div className="ob-summary" data-testid="clash-summary">
          <span title={`A: ${setSpec(active.a)}\nB: ${setSpec(active.b)}`}>A: {setSpec(active.a)} — B: {setSpec(active.b)}</span>
          <span>{t('tolClr', { t: fmtMm(active.tolerance, locale), c: fmtMm(active.clearance, locale) })}</span>
          {last ? (
            <span>
              {t('lastRun', { d: fmtDate(last.at, locale), n: fmtCount(last.clashes.length, locale), ms: fmtMs(last.ms, locale) })}
              {' · '}{t('runStats', { c: fmtCount(last.stats.candidates, locale), x: fmtCount(last.suppressed_openings, locale), h: fmtCount(last.skipped_hosted, locale) })}
              {last.missing_models.length > 0 && <span className="ob-warn"> · {t('missingModels', { n: last.missing_models.length })}</span>}
            </span>
          ) : <span className="ob-muted">{t('notRunYet')}</span>}
        </div>
      )}
      <div className="ob-tablewrap" tabIndex={0} onKeyDown={onKey} aria-label={t('clashes')}>
        {!active ? <div className="ou-empty"><Icon name="alert" /><b>{t('noClashTests')}</b><span>{t('noClashTestsHint')}</span></div>
          : !last ? <div className="ou-empty"><Icon name="play" /><b>{t('notRunYet')}</b></div>
          : !last.clashes.length ? <div className="ou-empty"><Icon name="check" /><b>{t('noClashes')}</b></div>
          : (
            <table className="ou-table ob-clashes">
              <colgroup><col className="ob-c-n" /><col className="ob-c-st" /><col className="ob-c-kind" /><col /><col /><col className="ob-c-val" /><col className="ob-c-storey" /><col className="ob-c-iss" /></colgroup>
              <thead><tr><th>#</th><th>{t('col.status')}</th><th>{t('col.kind')}</th><th>{t('elementA')}</th><th>{t('elementB')}</th><th className="ou-num">{t('col.value')}</th><th>{t('col.storey')}</th><th>{t('col.issue')}</th></tr></thead>
              <tbody>
                {groups.map((g) => [
                  <tr key={`g-${g.key}`} className="ob-grow" onClick={() => setClosed((s) => { const n = new Set(s); if (n.has(g.key)) n.delete(g.key); else n.add(g.key); return n; })}>
                    <td colSpan={8}><span className={`ob-gtw${closed.has(g.key) ? '' : ' ob-open'}`}><Icon name="chev" /></span>{by === 'status' ? t(`status.${g.key}` as Key) : by === 'group' ? groupLabel(g.key) : g.key || t('na.notContained')}<span className="ob-tcount">{t('groupCount', { n: fmtCount(g.rows.length, locale), o: fmtCount(g.open, locale) })}</span></td>
                  </tr>,
                  ...(closed.has(g.key) ? [] : g.rows.map((r) => (
                    <tr key={r.id} data-clash={r.id} aria-selected={sel.includes(r.id)} onClick={(e) => click(e, r)} onContextMenu={(e) => { e.preventDefault(); if (!sel.includes(r.id)) setSel([r.id]); onContext(e, r); }}>
                      <td className="ou-mono ob-muted">{r.id.slice(0, 6)}</td>
                      <td><span className={`ob-st ob-st-${r.status}`}>{t(`status.${r.status}` as Key)}</span></td>
                      <td>{t(`kind.${r.kind}` as Key)}</td>
                      <td title={r.a.guid}><span className="ob-ab ob-ab-a" />{r.a.name || catLabel(r.a.category)} <span className="ob-muted">{catLabel(r.a.category)}</span></td>
                      <td title={r.b.guid}><span className="ob-ab ob-ab-b" />{r.b.name || catLabel(r.b.category)} <span className="ob-muted">{catLabel(r.b.category)}</span></td>
                      <td className="ou-num">{fmtMm(r.value, locale)}</td>
                      <td>{r.storey || '–'}</td>
                      <td>{r.issue ? <Icon name="link" /> : ''}</td>
                    </tr>
                  ))),
                ])}
              </tbody>
            </table>
          )}
      </div>
    </div>
  );
}

export function IssuesPanel({ c, issues, sel, setSel, onNew, onImport, onExport, canNew }: {
  c: C; issues: Issue[]; sel: string[]; setSel: (g: string[]) => void; onNew: () => void; onImport: () => void; onExport: () => void; canNew: boolean;
}) {
  const { t, locale } = c;
  const [status, setStatus] = useState('');
  const [q, setQ] = useState('');
  const iv = (x: string) => (t(`iv.${x}` as Key) === `iv.${x}` ? x : t(`iv.${x}` as Key));
  const shown = useMemo(() => {
    const qq = q.trim().toLowerCase();
    return issues.filter((i) => (!status || i.status === status) && (!qq || [i.title, i.description, i.assigned_to, ...i.labels].some((x) => x.toLowerCase().includes(qq))))
      .sort((a, b) => (b.modified_date ?? b.creation_date).localeCompare(a.modified_date ?? a.creation_date));
  }, [issues, status, q]);
  const statuses = useMemo(() => [...new Set(issues.map((i) => i.status))].sort(), [issues]);
  return (
    <div className="ob-tab" data-testid="issues-panel">
      <div className="ob-tabbar">
        <button className="ou-btn ou-primary" onClick={onNew} disabled={!canNew}><Icon name="plus" />{t('newIssue')}</button>
        <button className="ou-btn" onClick={onImport}><Icon name="download" />{t('bcfImport')}</button>
        <button className="ou-btn" onClick={onExport} disabled={!issues.length}><Icon name="open" />{t('bcfExport')}</button>
        <span className="ou-sep" />
        <select className="ou-select" aria-label={t('filterStatus')} value={status} onChange={(e) => setStatus(e.target.value)}>
          <option value="">{t('allStatuses')}</option>{statuses.map((s) => <option key={s} value={s}>{iv(s)}</option>)}
        </select>
        <div className="ou-search ob-fsearch"><Icon name="search" /><input className="ou-input" type="search" aria-label={t('filterIssues')} placeholder={t('filterIssues')} value={q} onChange={(e) => setQ(e.target.value)} /></div>
        <span className="ou-grow" />
        <span className="ob-muted">{t('issuesN', { n: fmtCount(shown.length, locale) })}</span>
      </div>
      <div className="ob-tablewrap" tabIndex={0} aria-label={t('issues')}>
        {!shown.length ? <div className="ou-empty"><Icon name="file" /><b>{issues.length ? t('noMatch') : t('noIssues')}</b>{!issues.length && <span>{t('noIssuesHint')}</span>}</div> : (
          <table className="ou-table ob-issues">
            <colgroup><col /><col className="ob-c-st" /><col className="ob-c-st" /><col className="ob-c-st" /><col className="ob-c-who" /><col className="ob-c-date" /><col className="ob-c-date" /><col className="ob-c-n" /><col className="ob-c-n" /></colgroup>
            <thead><tr><th>{t('field.title')}</th><th>{t('col.status')}</th><th>{t('field.priority')}</th><th>{t('field.type')}</th><th>{t('field.assigned')}</th><th>{t('field.due')}</th><th>{t('field.modified')}</th><th className="ou-num" title={t('comments')}>{t('col.comments')}</th><th className="ou-num" title={t('viewpoints')}>{t('col.views')}</th></tr></thead>
            <tbody>
              {shown.map((i) => (
                <tr key={i.guid} data-issue={i.guid} aria-selected={sel.includes(i.guid)} onClick={(e) => setSel(e.ctrlKey || e.metaKey ? (sel.includes(i.guid) ? sel.filter((x) => x !== i.guid) : [...sel, i.guid]) : [i.guid])}>
                  <td title={i.title}>{i.title}</td><td>{iv(i.status)}</td><td>{iv(i.priority)}</td><td>{iv(i.topic_type)}</td><td>{i.assigned_to || '–'}</td>
                  <td>{i.due_date ? fmtDate(i.due_date, locale).slice(0, 10) : '–'}</td><td>{fmtDate(i.modified_date ?? i.creation_date, locale)}</td>
                  <td className="ou-num">{i.comments.length}</td><td className="ou-num">{i.viewpoints.length}</td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </div>
    </div>
  );
}

export type CompareRow = { k: 'added' | 'removed' | 'changed'; guid: string; name: string; category: string; model: string; index: number; detail: string };

export function ComparePanel({ c, models, diff, pair, setPair, onRun, running, onRow, colored, setColored }: {
  c: C; models: ModelEntry[]; diff: Diff | null; pair: { old: string; neu: string }; setPair: (p: { old: string; neu: string }) => void; onRun: () => void; running: boolean;
  onRow: (r: CompareRow) => void; colored: boolean; setColored: (v: boolean) => void;
}) {
  const { t, locale } = c;
  const [filter, setFilter] = useState('');
  const rows: CompareRow[] = useMemo(() => {
    if (!diff) return [];
    const r: CompareRow[] = [
      ...diff.added.map((x) => ({ k: 'added' as const, guid: x.guid, name: x.name, category: x.category, model: pair.neu, index: x.index, detail: '' })),
      ...diff.removed.map((x) => ({ k: 'removed' as const, guid: x.guid, name: x.name, category: x.category, model: pair.old, index: x.index, detail: '' })),
      ...diff.changed.map((x) => ({
        k: 'changed' as const, guid: x.guid, name: x.name, category: x.category, model: pair.neu, index: x.new_index,
        detail: [x.moved !== null ? t('movedBy', { d: fmtLen(x.moved, locale) }) : x.geometry ? t('geometryChanged') : '', ...x.changes.map((ch) => `${ch.field}: ${ch.old || '∅'} → ${ch.new || '∅'}`)].filter(Boolean).join('; '),
      })),
    ];
    return filter ? r.filter((x) => x.k === filter) : r;
  }, [diff, pair, filter, locale, t]);
  return (
    <div className="ob-tab" data-testid="compare-panel">
      <div className="ob-tabbar">
        <label className="ob-inl">{t('compareOld')}
          <select className="ou-select" aria-label={t('compareOld')} value={pair.old} onChange={(e) => setPair({ ...pair, old: e.target.value })} data-testid="cmp-old">
            <option value="">–</option>{models.map((m) => <option key={m.id} value={m.id}>{m.name}</option>)}
          </select>
        </label>
        <label className="ob-inl">{t('compareNew')}
          <select className="ou-select" aria-label={t('compareNew')} value={pair.neu} onChange={(e) => setPair({ ...pair, neu: e.target.value })} data-testid="cmp-new">
            <option value="">–</option>{models.map((m) => <option key={m.id} value={m.id}>{m.name}</option>)}
          </select>
        </label>
        <button className="ou-btn ou-primary" disabled={!pair.old || !pair.neu || pair.old === pair.neu || running} onClick={onRun} data-testid="cmp-run">{running ? <span className="ou-spinner" /> : <Icon name="refresh" />}{t('compare')}</button>
        <span className="ou-sep" />
        <select className="ou-select" aria-label={t('filterChange')} value={filter} onChange={(e) => setFilter(e.target.value)}>
          <option value="">{t('allChanges')}</option><option value="added">{t('chg.added')}</option><option value="removed">{t('chg.removed')}</option><option value="changed">{t('chg.changed')}</option>
        </select>
        <label className="ou-check"><input type="checkbox" checked={colored} disabled={!diff} onChange={(e) => setColored(e.target.checked)} />{t('colourChanges')}</label>
      </div>
      {diff && (
        <div className="ob-summary" data-testid="cmp-summary">
          <span><span className="ob-chg ob-chg-added" />{t('chg.added')}: {fmtCount(diff.added.length, locale)}</span>
          <span><span className="ob-chg ob-chg-removed" />{t('chg.removed')}: {fmtCount(diff.removed.length, locale)}</span>
          <span><span className="ob-chg ob-chg-changed" />{t('chg.changed')}: {fmtCount(diff.changed.length, locale)}</span>
          <span>{t('unchanged')}: {fmtCount(diff.unchanged, locale)}</span>
          <span className="ob-muted">{fmtMs(diff.ms, locale)}</span>
          {(diff.duplicate_guids_old.length > 0 || diff.duplicate_guids_new.length > 0) && <span className="ob-warn">{t('dupGuids', { n: diff.duplicate_guids_old.length + diff.duplicate_guids_new.length })}</span>}
        </div>
      )}
      <div className="ob-tablewrap" tabIndex={0} aria-label={t('compare')}>
        {!diff ? <div className="ou-empty"><Icon name="refresh" /><b>{t('compareHint')}</b><span>{t('compareHelp')}</span></div> : !rows.length ? <div className="ou-empty"><Icon name="check" /><b>{t('noChanges')}</b></div> : (
          <table className="ou-table ob-cmp">
            <colgroup><col className="ob-c-st" /><col /><col className="ob-c-storey" /><col className="ob-c-guid" /><col /></colgroup>
            <thead><tr><th>{t('col.change')}</th><th>{t('field.name')}</th><th>{t('field.category')}</th><th>{t('field.globalId')}</th><th>{t('col.detail')}</th></tr></thead>
            <tbody>
              {rows.map((r) => (
                <tr key={`${r.k}${r.guid}`} data-change={r.k} onClick={() => onRow(r)}>
                  <td><span className={`ob-chg ob-chg-${r.k}`} />{t(`chg.${r.k}` as Key)}</td><td>{r.name || '–'}</td><td>{catLabel(r.category)}</td><td className="ou-mono">{r.guid}</td><td title={r.detail}>{r.detail}</td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </div>
    </div>
  );
}

export function MeasurePanel({ c, measures, measuring, pending, onToggle, onRemove, onClear }: {
  c: C; measures: Measure[]; measuring: boolean; pending: boolean; onToggle: () => void; onRemove: (id: number) => void; onClear: () => void;
}) {
  const { t, locale } = c;
  return (
    <div className="ob-tab" data-testid="measure-panel">
      <div className="ob-tabbar">
        <button className={`ou-btn${measuring ? ' ou-primary' : ''}`} aria-pressed={measuring} onClick={onToggle}><Icon name="plus" />{t('measureTool')}<kbd>M</kbd></button>
        <button className="ou-btn" disabled={!measures.length} onClick={onClear}><Icon name="trash" />{t('clearAll')}</button>
        <span className="ob-muted">{measuring ? (pending ? t('measureSecond') : t('measureFirst')) : t('measureHelp')}</span>
      </div>
      <div className="ob-tablewrap" tabIndex={0} aria-label={t('measurements')}>
        {!measures.length ? <div className="ou-empty"><Icon name="plus" /><b>{t('noMeasures')}</b></div> : (
          <table className="ou-table ob-measures">
            <thead><tr><th>#</th><th className="ou-num">{t('col.distance')}</th><th className="ou-num">ΔX</th><th className="ou-num">ΔY</th><th className="ou-num">ΔZ</th><th>{t('col.from')}</th><th>{t('col.to')}</th><th /></tr></thead>
            <tbody>
              {measures.map((m, i) => (
                <tr key={m.id} data-measure={m.id}>
                  <td>{i + 1}</td><td className="ou-num" data-testid="distance">{fmtLen(Math.hypot(m.b[0] - m.a[0], m.b[1] - m.a[1], m.b[2] - m.a[2]), locale)}</td>
                  {[0, 1, 2].map((k) => <td key={k} className="ou-num">{fmtNumber(m.b[k] - m.a[k], locale, 3)}</td>)}
                  <td className="ou-mono">{v3(m.a, locale)}</td><td className="ou-mono">{v3(m.b, locale)}</td>
                  <td><button className="ou-icon-btn ob-small-icon" aria-label={t('remove')} title={t('remove')} onClick={() => onRemove(m.id)}><Icon name="x" /></button></td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </div>
      <p className="ob-note">{t('measureNote')}</p>
    </div>
  );
}

export function SectionPanel({ c, sections, box, onAdd, onChange, onRemove, onClear }: {
  c: C; sections: Section[]; box: { min: V3; max: V3 } | null; onAdd: (axis: Section['axis']) => void; onChange: (s: Section) => void; onRemove: (id: number) => void; onClear: () => void;
}) {
  const { t, locale } = c;
  const k = (a: Section['axis']) => (a === 'x' ? 0 : a === 'y' ? 1 : 2);
  return (
    <div className="ob-tab" data-testid="section-panel">
      <div className="ob-tabbar">
        {(['x', 'y', 'z'] as const).map((a) => <button key={a} className="ou-btn" disabled={!box || sections.length >= 6} onClick={() => onAdd(a)} data-testid={`add-section-${a}`}><Icon name="plus" />{t(`section.${a}` as Key)}</button>)}
        <button className="ou-btn" disabled={!sections.length} onClick={onClear}><Icon name="trash" />{t('clearAll')}</button>
        <span className="ob-muted">{t('sectionHelp')}</span>
      </div>
      <div className="ob-tablewrap" tabIndex={0} aria-label={t('sections')}>
        {!sections.length ? <div className="ou-empty"><Icon name="box" /><b>{t('noSections')}</b></div> : (
          <table className="ou-table ob-sections">
            <colgroup><col className="ob-c-n" /><col className="ob-c-val" /><col /><col className="ob-c-st" /><col className="ob-c-n" /></colgroup>
            <thead><tr><th>{t('col.axis')}</th><th className="ou-num">{t('col.position')}</th><th /><th>{t('col.keep')}</th><th /></tr></thead>
            <tbody>
              {sections.map((s) => {
                const lo = box ? box.min[k(s.axis)] : s.value - 10, hi = box ? box.max[k(s.axis)] : s.value + 10;
                return (
                  <tr key={s.id} data-section={s.id}>
                    <td>{s.axis.toUpperCase()}</td>
                    <td className="ou-num">{fmtLen(s.value, locale, 2)}</td>
                    <td><input type="range" className="ob-range" aria-label={t('sectionPos', { a: s.axis.toUpperCase() })} min={lo} max={hi} step={(hi - lo) / 400 || 0.01} value={s.value} onChange={(e) => onChange({ ...s, value: Number(e.target.value) })} /></td>
                    <td><select className="ou-select ob-small" aria-label={t('col.keep')} value={s.flip ? '1' : '0'} onChange={(e) => onChange({ ...s, flip: e.target.value === '1' })}><option value="0">{t('keepBelow')}</option><option value="1">{t('keepAbove')}</option></select></td>
                    <td><button className="ou-icon-btn ob-small-icon" aria-label={t('remove')} title={t('remove')} onClick={() => onRemove(s.id)}><Icon name="x" /></button></td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        )}
      </div>
    </div>
  );
}

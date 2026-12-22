import { useEffect, useState } from 'react';
import { api, KINDS, STATUSES, type Cable, type Compartment, type Equipment, type Node, type Segment } from './api';
import { useApp } from './ctx';
import type { Key } from './i18n';
import { NumField, TextField } from './table';
import { StepRows } from './site';
import { Icon } from './ui';
import { FillBadge, StateBadge, useDeleteCable, useSetStatus } from './views';

function Row({ k, children, title }: { k: string; children: React.ReactNode; title?: string }) {
  return <><span className="ou-key" title={title ?? k}>{k}</span><span className="ou-val">{children}</span></>;
}

function Group({ children }: { children: React.ReactNode }) {
  return <div className="ou-group">{children}</div>;
}

function CatChips({ value, onChange, label }: { value: string[]; onChange: (v: string[]) => void; label: string }) {
  const { snap, t } = useApp();
  const cats = snap.project.categories;
  return (
    <div className="oc-chips" role="group" aria-label={label}>
      {cats.map((c) => {
        const on = value.includes(c.id);
        return (
          <button key={c.id} type="button" className={`oc-chip${on ? ' oc-on' : ''}`} aria-pressed={on} title={on ? t('allowedOn') : t('allowedOff')}
            onClick={() => onChange(on ? value.filter((x) => x !== c.id) : [...value, c.id])}>
            <i style={{ background: c.color || 'var(--ou-text-3)' }} />{c.name || c.id}
          </button>
        );
      })}
      {!value.length && <span className="oc-muted oc-chip-note">{t('allAllowed')}</span>}
    </div>
  );
}

function CableInspector({ cab }: { cab: Cable }) {
  const c = useApp();
  const { t, snap, ix } = c;
  const p = snap.project;
  const r = ix.routes.get(cab.id);
  const del = useDeleteCable();
  const setStatus = useSetStatus();
  const [wp, setWp] = useState('');
  const save = (patch: Partial<Cable>) => void c.run(api.upsertCable({ ...cab, ...patch }));
  const type = p.cable_types.find((x) => x.id === cab.type_id);
  const segName = (id: string) => { const s = p.segments.find((x) => x.id === id); return s?.name || id; };
  const compName = (sid: string, i: number) => { const s = p.segments.find((x) => x.id === sid); return s && s.compartments.length ? s.compartments[i]?.name ?? '' : ''; };
  const locked = cab.status !== 'planned' && !!cab.route;
  return (
    <>
      <div className="oc-ihead">
        <Icon name="cable" /><b className="ou-trunc" title={cab.tag}>{cab.tag}</b>
        {r && <StateBadge state={r.state} over={r.over_capacity} />}
      </div>
      <div className="oc-iactions">
        <button className="ou-btn" onClick={() => c.go('plan', { kind: 'cable', id: cab.id })}><Icon name="route" />{t('showOnPlan')}</button>
        <button className="ou-btn" onClick={() => void c.run(api.duplicateCable(cab.id), t('duplicated')).then((x) => { if (x) c.setSel({ kind: 'cable', id: x.result.id }); })}><Icon name="copy" />{t('duplicate')}</button>
        <button className="ou-btn ou-danger" onClick={() => del(cab)}><Icon name="trash" />{t('delete')}</button>
      </div>
      {r && r.state !== 'routed' && r.state !== 'locked' && r.reason && <p className="ou-inline-msg ou-error oc-imsg">{t(`reason.${r.reason}` as Key)}</p>}
      {r?.state === 'routed' && r.over_capacity && <p className="ou-inline-msg ou-warn oc-imsg">{t('overCapacityHint')}</p>}
      {locked && <p className="ou-inline-msg ou-info oc-imsg">{t('lockedHint')}</p>}
      <div className="ou-props oc-props">
        <Group>{t('grp.cable')}</Group>
        <Row k={t('col.tag')}><TextField label={t('col.tag')} value={cab.tag} onCommit={(v) => save({ tag: v })} mono /></Row>
        <Row k={t('col.type')}>
          <select className="ou-select" aria-label={t('col.type')} value={cab.type_id} onChange={(e) => save({ type_id: e.target.value })}>
            {p.cable_types.map((x) => <option key={x.id} value={x.id}>{x.name}</option>)}
            {!type && <option value={cab.type_id}>{cab.type_id}</option>}
          </select>
        </Row>
        <Row k={t('col.from')}>
          <select className="ou-select" aria-label={t('col.from')} value={cab.from} onChange={(e) => save({ from: e.target.value })}>
            {p.equipment.map((x) => <option key={x.id} value={x.id}>{x.tag}{x.name ? ` · ${x.name}` : ''}</option>)}
          </select>
        </Row>
        <Row k={t('col.to')}>
          <select className="ou-select" aria-label={t('col.to')} value={cab.to} onChange={(e) => save({ to: e.target.value })}>
            {p.equipment.map((x) => <option key={x.id} value={x.id}>{x.tag}{x.name ? ` · ${x.name}` : ''}</option>)}
          </select>
        </Row>
        <Row k={t('col.system')}><TextField label={t('col.system')} value={cab.system} onCommit={(v) => save({ system: v })} /></Row>
        <Row k={t('col.status')}>
          <select className="ou-select" aria-label={t('col.status')} value={cab.status} onChange={(e) => setStatus(cab, e.target.value as Cable['status'])}>
            {STATUSES.map((s) => <option key={s} value={s}>{t(`status.${s}` as Key)}</option>)}
          </select>
        </Row>
        <Row k={t('col.drum')}><TextField label={t('col.drum')} value={cab.drum} onCommit={(v) => save({ drum: v })} /></Row>
        <Row k={t('field.extraReserve')}><NumField label={t('field.extraReserve')} value={cab.extra_reserve_m} unit="m" invalid={t('invalidNumber')} onCommit={(v) => save({ extra_reserve_m: v ?? 0 })} /></Row>
        <Row k={t('field.notes')}><TextField label={t('field.notes')} value={cab.notes} onCommit={(v) => save({ notes: v })} /></Row>
        {type && <><Row k={t('col.od')}>{c.num(type.outer_diameter_mm, 1)} mm</Row><Row k={t('col.category')}>{p.categories.find((x) => x.id === type.category)?.name ?? type.category}</Row></>}
        <Group>{t('view.progress')}</Group>
        <StepRows cab={cab} />
        <Group>{t('grp.waypoints')}</Group>
      </div>
      <div className="oc-waypoints">
        {cab.waypoints.length ? (
          <ol>
            {cab.waypoints.map((w, i) => (
              <li key={`${w}-${i}`}>
                <span className="ou-trunc">{ix.nodes.get(w)?.name || w}</span>
                <button className="ou-icon-btn oc-mini" aria-label={t('removeWaypoint', { n: ix.nodes.get(w)?.name || w })} onClick={() => save({ waypoints: cab.waypoints.filter((_, j) => j !== i) })}><Icon name="x" /></button>
              </li>
            ))}
          </ol>
        ) : <p className="oc-muted">{t('noWaypoints')}</p>}
        <div className="oc-row">
          <select className="ou-select" aria-label={t('addWaypoint')} value={wp} onChange={(e) => setWp(e.target.value)}>
            <option value="">{t('chooseNode')}</option>
            {p.nodes.map((n) => <option key={n.id} value={n.id}>{n.name ? `${n.name} (${n.id})` : n.id}</option>)}
          </select>
          <button className="ou-btn" disabled={!wp} onClick={() => { save({ waypoints: [...cab.waypoints, wp] }); setWp(''); }}><Icon name="plus" />{t('addWaypoint')}</button>
        </div>
      </div>
      <div className="ou-props oc-props">
        <Group>{t('grp.length')}</Group>
        {r && (r.state === 'routed' || r.state === 'locked') ? (
          <>
            <Row k={t('len.path')}><span className="oc-r">{c.num(r.path_m, 2)} m</span></Row>
            <Row k={t('len.dropFrom')}><span className="oc-r">{c.num(r.drop_from_m, 2)} m</span></Row>
            <Row k={t('len.dropTo')}><span className="oc-r">{c.num(r.drop_to_m, 2)} m</span></Row>
            <Row k={t('len.reserve')}><span className="oc-r">{c.num(r.reserve_m, 2)} m</span></Row>
            <Row k={t('len.total')}><b className="oc-r" data-testid="cable-length">{c.num(r.length_m, 2)} m</b></Row>
          </>
        ) : <><span className="ou-key">{t('len.total')}</span><span className="ou-val oc-muted" data-testid="cable-length">{t('lengthUnavailable')}</span></>}
      </div>
      {r && r.steps.length > 0 && (
        <table className="ou-table ou-dense oc-steps">
          <thead><tr><th>#</th><th>{t('col.segment')}</th><th>{t('col.compartment')}</th><th className="ou-num">{t('col.fill')}</th></tr></thead>
          <tbody>
            {r.steps.map((st, i) => {
              const l = ix.loads.get(st.segment);
              return (
                <tr key={i} onClick={() => c.setSel({ kind: 'segment', id: st.segment })}>
                  <td>{i + 1}</td><td>{segName(st.segment)}</td><td>{compName(st.segment, st.compartment) || '–'}</td>
                  <td className="ou-num">{l ? `${c.num(l.compartments[st.compartment]?.fill_percent ?? l.fill_percent, 1)}%` : '–'}</td>
                </tr>
              );
            })}
          </tbody>
        </table>
      )}
    </>
  );
}

function CompEditor({ seg }: { seg: Segment }) {
  const c = useApp();
  const { t } = c;
  const [comps, setComps] = useState<Compartment[]>(seg.compartments);
  useEffect(() => setComps(seg.compartments), [seg]);
  const changed = JSON.stringify(comps) !== JSON.stringify(seg.compartments);
  const sum = comps.reduce((s, x) => s + (Number(x.width_mm) || 0), 0);
  if (seg.kind === 'conduit') return <p className="oc-muted oc-pad">{t('conduitNoComp')}</p>;
  return (
    <div className="oc-comps">
      {comps.length ? comps.map((x, i) => (
        <div key={i} className="oc-comp">
          <div className="oc-row">
            <input className="ou-input oc-comp-name" aria-label={t('compName', { n: i + 1 })} value={x.name} onChange={(e) => setComps(comps.map((y, j) => (j === i ? { ...y, name: e.target.value } : y)))} />
            <input className="ou-input oc-numin" aria-label={t('compWidth', { n: i + 1 })} value={String(x.width_mm)} inputMode="decimal"
              onChange={(e) => setComps(comps.map((y, j) => (j === i ? { ...y, width_mm: Number(e.target.value.replace(',', '.')) } : y)))} />
            <span className="ou-unit">mm</span>
            <button className="ou-icon-btn oc-mini" aria-label={t('removeCompartment', { n: x.name || i + 1 })} onClick={() => setComps(comps.filter((_, j) => j !== i))}><Icon name="x" /></button>
          </div>
          <CatChips value={x.allowed} label={t('compAllowed', { n: x.name || i + 1 })} onChange={(v) => setComps(comps.map((y, j) => (j === i ? { ...y, allowed: v } : y)))} />
        </div>
      )) : <p className="oc-muted">{t('noCompartments')}</p>}
      <div className="oc-row">
        <button className="ou-btn oc-small" onClick={() => setComps([...comps, { name: String.fromCharCode(65 + comps.length), width_mm: Math.max(1, Math.round((seg.width_mm - sum) || seg.width_mm / 2)), allowed: [] }])}><Icon name="plus" />{t('addCompartment')}</button>
        <span className="ou-grow" />
        {comps.length > 0 && <span className={sum > seg.width_mm ? 'oc-err-text' : 'oc-muted'}>{t('compSum', { s: c.num(sum), w: c.num(seg.width_mm) })}</span>}
      </div>
      {changed && (
        <div className="oc-row">
          <button className="ou-btn" onClick={() => setComps(seg.compartments)}>{t('reset')}</button>
          <button className="ou-btn ou-primary" onClick={() => void c.run(api.upsertSegment({ ...seg, compartments: comps }), t('compartmentsApplied'))}>{t('apply')}</button>
        </div>
      )}
    </div>
  );
}

function SegmentInspector({ seg }: { seg: Segment }) {
  const c = useApp();
  const { t, snap, ix } = c;
  const p = snap.project;
  const l = ix.loads.get(seg.id);
  const save = (patch: Partial<Segment>) => void c.run(api.upsertSegment({ ...seg, ...patch }));
  const cables = (ix.cableBySegment.get(seg.id) ?? []).map((id) => p.cables.find((x) => x.id === id)).filter((x): x is Cable => !!x);
  const issues = snap.analysis.issues.filter((i) => i.segment === seg.id);
  const del = () => c.confirm({ title: t('deleteTitle', { n: seg.name || seg.id }), body: t('deleteSegmentBody', { n: cables.length }), action: t('delete'), danger: true,
    run: () => void c.run(api.deleteSegment(seg.id), t('deleted', { n: seg.name || seg.id })).then((r) => { if (r) c.setSel(null); }) });
  const nodeName = (id: string) => ix.nodes.get(id)?.name || id;
  return (
    <>
      <div className="oc-ihead">
        <Icon name="layers" /><b className="ou-trunc">{seg.name || seg.id}</b>
        {l && <FillBadge state={l.state} />}
        {l?.conflict && <span className="ou-badge ou-error">{t('conflict')}</span>}
      </div>
      <div className="oc-iactions">
        <button className="ou-btn" onClick={() => c.go('plan', { kind: 'segment', id: seg.id })}><Icon name="route" />{t('showOnPlan')}</button>
        <button className="ou-btn ou-danger" onClick={del}><Icon name="trash" />{t('delete')}</button>
      </div>
      {issues.map((i, k) => <p key={k} className={`ou-inline-msg ${i.severity === 'error' ? 'ou-error' : 'ou-warn'} oc-imsg`}>{c.issueText(i)}</p>)}
      <div className="ou-props oc-props">
        <Group>{t('grp.segment')}</Group>
        <Row k={t('col.id')}><span className="ou-mono">{seg.id}</span></Row>
        <Row k={t('col.name')}><TextField label={t('col.name')} value={seg.name} onCommit={(v) => save({ name: v })} /></Row>
        <Row k={t('col.kind')}>
          <select className="ou-select" aria-label={t('col.kind')} value={seg.kind} onChange={(e) => save({ kind: e.target.value as Segment['kind'], compartments: e.target.value === 'conduit' ? [] : seg.compartments })}>
            {KINDS.map((k) => <option key={k} value={k}>{t(`kind.${k}` as Key)}</option>)}
          </select>
        </Row>
        <Row k={t('col.fromNode')}><button className="oc-link" onClick={() => c.setSel({ kind: 'node', id: seg.from })}>{nodeName(seg.from)}</button></Row>
        <Row k={t('col.toNode')}><button className="oc-link" onClick={() => c.setSel({ kind: 'node', id: seg.to })}>{nodeName(seg.to)}</button></Row>
        <Row k={t('col.lengthM')}><span className="oc-r">{c.num(l?.length_m ?? 0, 2)} m</span></Row>
        <Row k={seg.kind === 'conduit' ? t('field.diameter') : t('col.width')}><NumField label={t('col.width')} value={seg.width_mm} unit="mm" invalid={t('invalidNumber')} onCommit={(v) => v != null && save({ width_mm: v })} /></Row>
        {seg.kind !== 'conduit' && <Row k={t('col.height')}><NumField label={t('col.height')} value={seg.height_mm} unit="mm" invalid={t('invalidNumber')} onCommit={(v) => v != null && save({ height_mm: v })} /></Row>}
        <Row k={t('field.maxFillOverride')} title={t('maxFillOverrideHint')}>
          <NumField label={t('field.maxFillOverride')} value={seg.max_fill_percent} unit="%" allowEmpty invalid={t('invalidNumber')} onCommit={(v) => save({ max_fill_percent: v })} />
        </Row>
        {seg.ifc_guid && <Row k="IFC GUID"><span className="ou-mono ou-trunc">{seg.ifc_guid}</span></Row>}
        <Group>{t('grp.allowed')}</Group>
      </div>
      <div className="oc-pad"><CatChips value={seg.allowed} label={t('grp.allowed')} onChange={(v) => save({ allowed: v })} /></div>
      <div className="ou-props oc-props"><Group>{t('grp.fill')}</Group></div>
      {l ? (
        <div className="oc-fills">
          {l.compartments.map((x, i) => (
            <div key={i} className="oc-fillrow" data-testid={`fill-${i}`}>
              <div className="oc-row"><b>{x.name || t('wholeSegment')}</b><span className="ou-grow" /><span>{c.num(x.fill_percent, 1)}% / {c.num(l.max_percent, 0)}%</span></div>
              <span className={`oc-fillbar oc-big oc-fill-${x.fill_percent > l.max_percent ? 'over' : x.fill_percent > snap.project.settings.warn_fill_percent ? 'warn' : x.cables ? 'ok' : 'empty'}`}>
                <span style={{ width: `${Math.min(100, x.fill_percent)}%` }} /><i style={{ left: `${Math.min(100, l.max_percent)}%` }} />
              </span>
              <div className="oc-row oc-small-text">
                <span>{t('cablesN', { n: x.cables })}</span><span className="ou-grow" />
                <span title={t('reserveHint')}>{t('reserveMm2', { v: c.num(x.reserve_mm2, 0) })}</span>
                <span className="oc-muted">{t('areaMm2', { u: c.num(x.used_mm2, 0), a: c.num(x.area_mm2, 0) })}</span>
              </div>
            </div>
          ))}
        </div>
      ) : <p className="oc-muted oc-pad">–</p>}
      <div className="ou-props oc-props"><Group>{t('grp.compartments')}</Group></div>
      <CompEditor seg={seg} />
      <div className="ou-props oc-props"><Group>{t('grp.cablesIn', { n: cables.length })}</Group></div>
      {cables.length ? (
        <table className="ou-table ou-dense oc-steps">
          <tbody>{cables.map((x) => (
            <tr key={x.id} onClick={() => c.setSel({ kind: 'cable', id: x.id })}>
              <td>{x.tag}</td><td className="oc-muted">{p.cable_types.find((y) => y.id === x.type_id)?.name ?? x.type_id}</td><td>{t(`status.${x.status}` as Key)}</td>
            </tr>
          ))}</tbody>
        </table>
      ) : <p className="oc-muted oc-pad">{t('noCablesInSegment')}</p>}
    </>
  );
}

function NodeInspector({ n }: { n: Node }) {
  const c = useApp();
  const { t, snap } = c;
  const p = snap.project;
  const segs = p.segments.filter((s) => s.from === n.id || s.to === n.id);
  const save = (patch: Partial<Node>) => void c.run(api.upsertNode({ ...n, ...patch }));
  const del = () => c.confirm({
    title: t('deleteTitle', { n: n.name || n.id }), body: segs.length ? t('deleteNodeCascade', { n: segs.length }) : t('deleteNodeBody'), action: t('delete'), danger: true,
    run: () => void c.run(api.deleteNode(n.id, true), t('deleted', { n: n.name || n.id })).then((r) => { if (r) c.setSel(null); }),
  });
  return (
    <>
      <div className="oc-ihead"><Icon name="nodeadd" /><b className="ou-trunc">{n.name || n.id}</b>{n.source === 'ifc' && <span className="ou-badge ou-info">IFC</span>}</div>
      <div className="oc-iactions">
        <button className="ou-btn" onClick={() => c.go('plan', { kind: 'node', id: n.id })}><Icon name="route" />{t('showOnPlan')}</button>
        <button className="ou-btn ou-danger" onClick={del}><Icon name="trash" />{t('delete')}</button>
      </div>
      <div className="ou-props oc-props">
        <Group>{t('grp.node')}</Group>
        <Row k={t('col.id')}><span className="ou-mono">{n.id}</span></Row>
        <Row k={t('col.name')}><TextField label={t('col.name')} value={n.name} onCommit={(v) => save({ name: v })} /></Row>
        {(['x', 'y', 'z'] as const).map((k) => <Row key={k} k={t(`col.${k}` as Key)}><NumField label={t(`col.${k}` as Key)} value={n[k]} unit="m" invalid={t('invalidNumber')} onCommit={(v) => v != null && save({ [k]: v })} /></Row>)}
        <Group>{t('grp.connected', { n: segs.length })}</Group>
        {segs.map((s) => <Row key={s.id} k={s.name || s.id}><button className="oc-link" onClick={() => c.setSel({ kind: 'segment', id: s.id })}>{t(`kind.${s.kind}` as Key)} · {c.num(s.width_mm)} mm</button></Row>)}
      </div>
    </>
  );
}

function EquipmentInspector({ e }: { e: Equipment }) {
  const c = useApp();
  const { t, snap, ix } = c;
  const p = snap.project;
  const cables = p.cables.filter((x) => x.from === e.id || x.to === e.id);
  const save = (patch: Partial<Equipment>) => void c.run(api.upsertEquipment({ ...e, ...patch }));
  const del = () => c.confirm({ title: t('deleteTitle', { n: e.tag }), body: t('deleteEquipmentBody'), action: t('delete'), danger: true,
    run: () => void c.run(api.deleteEquipment(e.id), t('deleted', { n: e.tag })).then((r) => { if (r) c.setSel(null); }) });
  return (
    <>
      <div className="oc-ihead"><Icon name="plug" /><b className="ou-trunc">{e.tag}</b><span className="oc-muted ou-trunc">{e.name}</span></div>
      <div className="oc-iactions">
        <button className="ou-btn" onClick={() => c.go('plan', { kind: 'equipment', id: e.id })}><Icon name="route" />{t('showOnPlan')}</button>
        <button className="ou-btn ou-danger" disabled={cables.length > 0} title={cables.length ? t('inUseHint', { n: cables.length }) : undefined} onClick={del}><Icon name="trash" />{t('delete')}</button>
      </div>
      <div className="ou-props oc-props">
        <Group>{t('grp.equipment')}</Group>
        <Row k={t('col.tag')}><TextField label={t('col.tag')} value={e.tag} onCommit={(v) => save({ tag: v })} mono /></Row>
        <Row k={t('col.name')}><TextField label={t('col.name')} value={e.name} onCommit={(v) => save({ name: v })} /></Row>
        <Row k={t('col.location')}><TextField label={t('col.location')} value={e.location} onCommit={(v) => save({ location: v })} /></Row>
        {(['x', 'y', 'z'] as const).map((k) => <Row key={k} k={t(`col.${k}` as Key)}><NumField label={t(`col.${k}` as Key)} value={e[k]} unit="m" invalid={t('invalidNumber')} onCommit={(v) => v != null && save({ [k]: v })} /></Row>)}
        <Row k={t('col.node')} title={t('nodeHint')}>
          <select className="ou-select" aria-label={t('col.node')} value={e.node ?? ''} onChange={(x) => save({ node: x.target.value || null })}>
            <option value="">{t('nearestNode')}</option>
            {p.nodes.map((n) => <option key={n.id} value={n.id}>{n.name ? `${n.name} (${n.id})` : n.id}</option>)}
          </select>
        </Row>
        {e.ifc_guid && <Row k="IFC GUID"><span className="ou-mono ou-trunc">{e.ifc_guid}</span></Row>}
        <Group>{t('grp.cablesAt', { n: cables.length })}</Group>
      </div>
      {cables.length > 0 && (
        <table className="ou-table ou-dense oc-steps">
          <tbody>{cables.map((x) => {
            const other = x.from === e.id ? x.to : x.from;
            return <tr key={x.id} onClick={() => c.setSel({ kind: 'cable', id: x.id })}><td>{x.tag}</td><td>{x.from === e.id ? '→' : '←'} {ix.equipment.get(other)?.tag ?? other}</td><td className="ou-num">{ix.routes.get(x.id)?.length_m != null && ix.routes.get(x.id)!.state !== 'no_route' ? `${c.num(ix.routes.get(x.id)!.length_m, 1)} m` : '–'}</td></tr>;
          })}</tbody>
        </table>
      )}
    </>
  );
}

function ProjectSummary() {
  const c = useApp();
  const { t, snap } = c;
  const p = snap.project;
  const tt = snap.analysis.totals;
  return (
    <>
      <div className="oc-ihead"><Icon name="file" /><b className="ou-trunc" title={p.name}>{p.name}</b>{snap.dirty && <span className="ou-badge ou-warn">{t('unsaved')}</span>}</div>
      <div className="ou-props oc-props">
        <Group>{t('grp.project')}</Group>
        <Row k={t('field.file')}><span className="ou-mono ou-trunc" title={snap.path ?? ''}>{snap.path ?? <span className="oc-muted">{t('notSaved')}</span>}</span></Row>
        <Row k={t('view.cables')}><span className="oc-r">{c.num(tt.cables)}</span></Row>
        <Row k={t('state.routed')}><span className="oc-r">{c.num(tt.routed)}</span></Row>
        <Row k={t('state.locked')}><span className="oc-r">{c.num(tt.locked)}</span></Row>
        <Row k={t('state.no_route')}><span className="oc-r">{c.num(tt.no_route + tt.invalid + tt.unconnected)}</span></Row>
        <Row k={t('sum.overCapacity')}><span className="oc-r">{c.num(tt.over_capacity)}</span></Row>
        <Row k={t('tab.segments')}><span className="oc-r">{c.num(tt.segments)}</span></Row>
        <Row k={t('fill.over')}><span className="oc-r">{c.num(tt.segments_over)}</span></Row>
        <Row k={t('fill.warn')}><span className="oc-r">{c.num(tt.segments_warn)}</span></Row>
        <Row k={t('issue.separation_short')}><span className="oc-r">{c.num(tt.separation)}</span></Row>
        <Row k={t('totalCable')}><span className="oc-r">{c.num(tt.cable_length_m, 1)} m</span></Row>
        <Row k={t('totalTray')}><span className="oc-r">{c.num(tt.tray_length_m, 1)} m</span></Row>
      </div>
      <p className="oc-muted oc-pad">{t('selectHint')}</p>
    </>
  );
}

export function Inspector({ width }: { width: number }) {
  const c = useApp();
  const { sel, snap, t } = c;
  const p = snap.project;
  let body: React.ReactNode = null;
  if (sel?.kind === 'cable') { const x = p.cables.find((y) => y.id === sel.id); if (x) body = <CableInspector key={x.id} cab={x} />; }
  else if (sel?.kind === 'segment') { const x = p.segments.find((y) => y.id === sel.id); if (x) body = <SegmentInspector key={x.id} seg={x} />; }
  else if (sel?.kind === 'node') { const x = p.nodes.find((y) => y.id === sel.id); if (x) body = <NodeInspector key={x.id} n={x} />; }
  else if (sel?.kind === 'equipment') { const x = p.equipment.find((y) => y.id === sel.id); if (x) body = <EquipmentInspector key={x.id} e={x} />; }
  else if (sel?.kind === 'type') {
    const x = p.cable_types.find((y) => y.id === sel.id);
    if (x) body = (
      <>
        <div className="oc-ihead"><Icon name="cable" /><b className="ou-trunc">{x.name}</b>{x.sample && <span className="ou-badge">{t('sample')}</span>}</div>
        <div className="ou-props oc-props">
          <Group>{t('grp.type')}</Group>
          <Row k={t('col.conductors')}>{x.conductors || '–'}</Row>
          <Row k={t('col.cross')}>{c.num(x.cross_section_mm2, 1)}</Row>
          <Row k={t('col.od')}>{c.num(x.outer_diameter_mm, 1)}</Row>
          <Row k={t('field.area')}>{c.num(p.settings.area_method === 'square' ? x.outer_diameter_mm ** 2 : (Math.PI * x.outer_diameter_mm ** 2) / 4, 1)} mm²</Row>
          <Row k={t('col.weight')}>{c.num(x.weight_kg_per_m, 2)}</Row>
          <Row k={t('col.bend')}>{x.min_bend_factor ? `${c.num(x.min_bend_factor, 1)} × d = ${c.num(x.min_bend_factor * x.outer_diameter_mm, 0)} mm` : <span className="oc-muted">{t('bendUnavailable')}</span>}</Row>
          <Row k={t('col.voltage')}>{x.voltage || '–'}</Row>
          <Row k={t('col.used')}>{c.num(p.cables.filter((y) => y.type_id === x.id).length)}</Row>
        </div>
        {x.sample && <p className="oc-muted oc-pad">{t('sampleHint')}</p>}
      </>
    );
  }
  return (
    <aside className="ou-panel oc-inspector" style={{ flex: `0 0 ${width}px` }} aria-label={t('inspector')}>
      <div className="ou-panel-head">{t('inspector')}</div>
      <div className="ou-panel-body oc-iscroll">{body ?? <ProjectSummary />}</div>
    </aside>
  );
}

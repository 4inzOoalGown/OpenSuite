import { useEffect, useMemo, useRef, useState } from 'react';
import { api, KINDS, STATUSES, type Cable, type CableType, type Category, type Equipment, type Issue, type Materials, type Node, type PullItem, type Rule, type Segment, type Settings, type Status } from './api';
import { useApp } from './ctx';
import type { Key } from './i18n';
import { cableRows, losesRecords, type CableSortKey, type Sort } from './model';
import { DataTable, type Col } from './table';
import { Icon } from './ui';

export function StateBadge({ state, over }: { state: string; over?: boolean }) {
  const { t } = useApp();
  const cls = state === 'routed' ? (over ? 'ou-warn' : 'ou-ok') : state === 'locked' ? 'ou-info' : 'ou-error';
  return <span className={`ou-badge ${cls}`}>{t(`state.${state}` as Key)}{over ? ` · ${t('overCapacity')}` : ''}</span>;
}

export function FillBadge({ state }: { state: string }) {
  const { t } = useApp();
  const cls = state === 'over' ? 'ou-error' : state === 'warn' ? 'ou-warn' : state === 'ok' ? 'ou-ok' : '';
  return <span className={`ou-badge ${cls}`}>{t(`fill.${state}` as Key)}</span>;
}

export type Menu = { x: number; y: number; items: { label: string; kbd?: string; danger?: boolean; disabled?: boolean; run: () => void }[] } | null;

export function ContextMenu({ menu, close }: { menu: Menu; close: () => void }) {
  useEffect(() => {
    if (!menu) return;
    const h = () => close();
    const k = (e: KeyboardEvent) => { if (e.key === 'Escape') close(); };
    window.addEventListener('click', h);
    window.addEventListener('blur', h);
    window.addEventListener('keydown', k);
    return () => { window.removeEventListener('click', h); window.removeEventListener('blur', h); window.removeEventListener('keydown', k); };
  }, [menu, close]);
  if (!menu) return null;
  return (
    <div className="ou-menu oc-menu" role="menu" style={{ left: Math.min(menu.x, window.innerWidth - 250), top: Math.min(menu.y, window.innerHeight - 30 * menu.items.length - 20) }} onClick={(e) => e.stopPropagation()}>
      {menu.items.map((it, i) => it.label === '-' ? <hr key={i} /> : (
        <button key={i} role="menuitem" disabled={it.disabled} className={it.danger ? 'oc-danger-item' : undefined} onClick={() => { close(); it.run(); }}>{it.label}{it.kbd && <kbd>{it.kbd}</kbd>}</button>
      ))}
    </div>
  );
}

export function Head({ title, sub, children }: { title: string; sub?: string; children?: React.ReactNode }) {
  return (
    <div className="oc-head">
      <div className="oc-head-text"><b>{title}</b>{sub && <span>{sub}</span>}</div>
      {children}
    </div>
  );
}

export function Search({ value, set, label, inputRef }: { value: string; set: (v: string) => void; label: string; inputRef?: React.Ref<HTMLInputElement> }) {
  return (
    <div className="ou-search oc-search">
      <Icon name="search" />
      <input ref={inputRef} className="ou-input" type="search" aria-label={label} placeholder={label} value={value} spellCheck={false}
        onChange={(e) => set(e.target.value)} onKeyDown={(e) => { if (e.key === 'Escape') set(''); }} />
    </div>
  );
}

export function useDeleteCable() {
  const c = useApp();
  return (cab: Cable) => c.confirm({
    title: c.t('deleteCableTitle', { n: cab.tag }), body: c.t('deleteCableBody'), action: c.t('delete'), danger: true,
    run: () => void c.run(api.deleteCables([cab.id]), c.t('deleted', { n: cab.tag })).then((r) => { if (r) c.setSel(null); }),
  });
}

export function useSetStatus() {
  const c = useApp();
  return (cab: Cable, status: Status) => {
    const run = () => void c.run(api.setCableField([cab.id], 'status', status));
    if (!losesRecords(cab, status)) { run(); return; }
    c.confirm({ title: c.t('inst.loseTitle', { n: cab.tag }), body: c.t('inst.loseBody'), action: c.t('apply'), danger: true, run });
  };
}

export function CablesView({ searchRef }: { searchRef: React.Ref<HTMLInputElement> }) {
  const c = useApp();
  const { t, snap, ix } = c;
  const p = snap.project;
  const [q, setQ] = useState('');
  const [status, setStatus] = useState('');
  const [state, setState] = useState('');
  const [sort, setSort] = useState<Sort<CableSortKey>>({ key: 'tag', dir: 1 });
  const [menu, setMenu] = useState<Menu>(null);
  const del = useDeleteCable();
  const setCableStatus = useSetStatus();
  const rows = useMemo(() => cableRows(p, ix, { q, status, state }, sort), [p, ix, q, status, state, sort]);
  type R = (typeof rows)[number];
  const save = (cab: Cable, patch: Partial<Cable>) => void c.run(api.upsertCable({ ...cab, ...patch }));
  const typeOpts = p.cable_types.map((x) => ({ value: x.id, label: x.name }));
  const eqOpts = p.equipment.map((x) => ({ value: x.id, label: `${x.tag}${x.name ? ` · ${x.name}` : ''}` }));
  const cols: Col<R>[] = [
    { key: 'tag', label: t('col.tag'), width: 96, get: (r) => r.c.tag, edit: { kind: 'text', value: (r) => r.c.tag, commit: (r, v) => save(r.c, { tag: v }) } },
    { key: 'type', label: t('col.type'), width: 170, get: (r) => r.type, edit: { kind: 'select', options: typeOpts, value: (r) => r.c.type_id, commit: (r, v) => save(r.c, { type_id: v }) } },
    { key: 'from', label: t('col.from'), width: 92, get: (r) => r.from, edit: { kind: 'select', options: eqOpts, value: (r) => r.c.from, commit: (r, v) => save(r.c, { from: v }) } },
    { key: 'to', label: t('col.to'), width: 92, get: (r) => r.to, edit: { kind: 'select', options: eqOpts, value: (r) => r.c.to, commit: (r, v) => save(r.c, { to: v }) } },
    { key: 'system', label: t('col.system'), width: 70, get: (r) => r.c.system, edit: { kind: 'text', value: (r) => r.c.system, commit: (r, v) => save(r.c, { system: v }) } },
    { key: 'status', label: t('col.status'), width: 104, get: (r) => t(`status.${r.c.status}` as Key), edit: { kind: 'select', options: STATUSES.map((s) => ({ value: s, label: t(`status.${s}` as Key) })), value: (r) => r.c.status, commit: (r, v) => setCableStatus(r.c, v as Status) } },
    { key: 'length', label: t('col.length'), width: 84, num: true, get: (r) => r.length, render: (r) => r.length == null ? <span className="oc-muted" title={t('lengthUnavailable')}>–</span> : c.num(r.length, 1) },
    { key: 'state', label: t('col.route'), width: 132, get: (r) => r.state, render: (r) => <StateBadge state={r.state} over={r.over} /> },
    { key: 'drum', label: t('col.drum'), width: 76, get: (r) => r.c.drum, edit: { kind: 'text', value: (r) => r.c.drum, commit: (r, v) => save(r.c, { drum: v }) } },
  ];
  const add = async () => {
    const type = p.cable_types[0];
    const [a, b] = p.equipment;
    if (!type || !a || !b) { c.toast('warn', t('cannotAddCable'), t('cannotAddCableHint')); return; }
    const r = await c.run(api.upsertCable({ id: '', tag: '', type_id: type.id, from: a.id, to: b.id, system: '', status: 'planned', extra_reserve_m: 0, waypoints: [], drum: '', notes: '' }), t('cableAdded'));
    if (r) c.setSel({ kind: 'cable', id: (r.result as { id: string }).id });
  };
  const renumber = () => c.confirm({
    title: t('renumberTitle'), body: t('renumberBody', { p: p.settings.numbering.pattern }), action: t('renumber'),
    run: () => void c.run(api.renumber()).then((r) => { if (r) c.toast('ok', t('renumbered', { n: (r.result as unknown[]).length })); }),
  });
  const selected = c.sel?.kind === 'cable' ? p.cables.find((x) => x.id === c.sel!.id) : undefined;
  return (
    <>
      <Head title={t('view.cables')} sub={t('cablesSub', { n: c.num(rows.length), m: c.num(p.cables.length) })}>
        <Search value={q} set={setQ} label={t('searchCables')} inputRef={searchRef} />
        <select className="ou-select" aria-label={t('filterStatus')} value={status} onChange={(e) => setStatus(e.target.value)}>
          <option value="">{t('allStatuses')}</option>
          {STATUSES.map((s) => <option key={s} value={s}>{t(`status.${s}` as Key)}</option>)}
        </select>
        <select className="ou-select" aria-label={t('filterRoute')} value={state} onChange={(e) => setState(e.target.value)}>
          <option value="">{t('allRoutes')}</option>
          <option value="problems">{t('onlyProblems')}</option>
          {(['routed', 'locked', 'no_route', 'invalid', 'unconnected'] as const).map((s) => <option key={s} value={s}>{t(`state.${s}` as Key)}</option>)}
        </select>
        <button className="ou-btn" onClick={renumber} title={t('renumberHint')}>{t('renumber')}</button>
        <button className="ou-btn ou-primary" onClick={() => void add()}><Icon name="plus" />{t('addCable')}</button>
      </Head>
      <DataTable<R> rows={rows} cols={cols} rowKey={(r) => r.c.id} label={t('view.cables')} className="oc-cables" selected={c.sel?.kind === 'cable' ? c.sel.id : null}
        sort={sort} onSort={(s) => setSort(s as Sort<CableSortKey>)} invalidNumber={t('invalidNumber')}
        onSelect={(r) => c.setSel({ kind: 'cable', id: r.c.id })} onActivate={(r) => c.go('plan', { kind: 'cable', id: r.c.id })}
        rowClass={(r) => (r.state === 'no_route' || r.state === 'invalid' || r.state === 'unconnected' ? 'oc-row-bad' : undefined)}
        onKeyDown={(e) => { if (e.key === 'Delete' && selected) { e.preventDefault(); del(selected); return true; } return false; }}
        onContextMenu={(r, e) => setMenu({ x: e.clientX, y: e.clientY, items: [
          { label: t('showOnPlan'), kbd: 'Enter', run: () => c.go('plan', { kind: 'cable', id: r.c.id }) },
          { label: t('duplicate'), run: () => void c.run(api.duplicateCable(r.c.id), t('duplicated')).then((x) => { if (x) c.setSel({ kind: 'cable', id: (x.result as { id: string }).id }); }) },
          { label: '-', run: () => undefined },
          ...STATUSES.map((s) => ({ label: t('setStatus', { s: t(`status.${s}` as Key) }), disabled: r.c.status === s, run: () => setCableStatus(r.c, s) })),
          { label: '-', run: () => undefined },
          { label: `${t('delete')}…`, kbd: 'Del', danger: true, run: () => del(r.c) },
        ] })}
        empty={<div className="ou-empty"><Icon name="cable" /><b>{p.cables.length ? t('noMatch') : t('noCables')}</b>{!p.cables.length && <span>{t('noCablesHint')}</span>}</div>} />
      <ContextMenu menu={menu} close={() => setMenu(null)} />
    </>
  );
}

export function TypesView() {
  const c = useApp();
  const { t, snap } = c;
  const p = snap.project;
  const used = useMemo(() => { const m = new Map<string, number>(); p.cables.forEach((x) => m.set(x.type_id, (m.get(x.type_id) ?? 0) + 1)); return m; }, [p.cables]);
  const save = (x: CableType, patch: Partial<CableType>) => void c.run(api.upsertType({ ...x, ...patch, sample: patch.sample ?? (Object.keys(patch).length ? false : x.sample) }));
  const num = (k: keyof CableType, label: string, d: number, width = 96): Col<CableType> => ({
    key: k, label, num: true, width, get: (r) => r[k] as number, render: (r) => c.num(r[k] as number, d),
    edit: { kind: 'number', value: (r) => String(r[k]), commit: (r, v) => save(r, { [k]: Number(v) } as Partial<CableType>) },
  });
  const cols: Col<CableType>[] = [
    { key: 'name', label: t('col.name'), get: (r) => r.name, render: (r) => <>{r.name}{r.sample && <span className="ou-badge oc-inline" title={t('sampleHint')}>{t('sample')}</span>}</>, edit: { kind: 'text', value: (r) => r.name, commit: (r, v) => save(r, { name: v }) } },
    { key: 'conductors', label: t('col.conductors'), width: 110, get: (r) => r.conductors, edit: { kind: 'text', value: (r) => r.conductors, commit: (r, v) => save(r, { conductors: v }) } },
    num('cross_section_mm2', t('col.cross'), 1, 100),
    num('outer_diameter_mm', t('col.od'), 1),
    num('weight_kg_per_m', t('col.weight'), 2, 100),
    num('min_bend_factor', t('col.bend'), 1),
    { key: 'voltage', label: t('col.voltage'), width: 90, get: (r) => r.voltage, edit: { kind: 'text', value: (r) => r.voltage, commit: (r, v) => save(r, { voltage: v }) } },
    { key: 'category', label: t('col.category'), width: 150, get: (r) => p.categories.find((x) => x.id === r.category)?.name ?? r.category, edit: { kind: 'select', options: p.categories.map((x) => ({ value: x.id, label: x.name })), value: (r) => r.category, commit: (r, v) => save(r, { category: v }) } },
    { key: 'used', label: t('col.used'), width: 70, num: true, get: (r) => used.get(r.id) ?? 0 },
  ];
  const add = async () => {
    const cat = p.categories[0];
    if (!cat) { c.toast('warn', t('needCategory')); return; }
    const r = await c.run(api.upsertType({ id: '', name: t('newType'), conductors: '', cross_section_mm2: 0, outer_diameter_mm: 10, weight_kg_per_m: 0, min_bend_factor: 0, voltage: '', category: cat.id, sample: false }), t('typeAdded'));
    if (r) c.setSel({ kind: 'type', id: r.result as string });
  };
  const sel = c.sel?.kind === 'type' ? p.cable_types.find((x) => x.id === c.sel!.id) : undefined;
  const del = (x: CableType) => c.confirm({ title: t('deleteTitle', { n: x.name }), body: t('deleteTypeBody'), action: t('delete'), danger: true, run: () => void c.run(api.deleteType(x.id), t('deleted', { n: x.name })).then((r) => { if (r) c.setSel(null); }) });
  return (
    <>
      <Head title={t('view.types')} sub={t('typesSub', { n: p.cable_types.length })}>
        {sel && <button className="ou-btn ou-danger" onClick={() => del(sel)}><Icon name="trash" />{t('delete')}</button>}
        <button className="ou-btn ou-primary" onClick={() => void add()}><Icon name="plus" />{t('addType')}</button>
      </Head>
      <DataTable<CableType> rows={p.cable_types} cols={cols} rowKey={(r) => r.id} label={t('view.types')} className="oc-types" selected={c.sel?.kind === 'type' ? c.sel.id : null}
        onSelect={(r) => c.setSel({ kind: 'type', id: r.id })} invalidNumber={t('invalidNumber')}
        onKeyDown={(e) => { if (e.key === 'Delete' && sel) { e.preventDefault(); del(sel); return true; } return false; }}
        empty={<div className="ou-empty"><b>{t('noTypes')}</b></div>} />
      <p className="oc-note">{t('sampleNote')}</p>
    </>
  );
}

export function EquipmentView() {
  const c = useApp();
  const { t, snap } = c;
  const p = snap.project;
  const used = useMemo(() => { const m = new Map<string, number>(); p.cables.forEach((x) => { m.set(x.from, (m.get(x.from) ?? 0) + 1); m.set(x.to, (m.get(x.to) ?? 0) + 1); }); return m; }, [p.cables]);
  const save = (x: Equipment, patch: Partial<Equipment>) => void c.run(api.upsertEquipment({ ...x, ...patch }));
  const coord = (k: 'x' | 'y' | 'z'): Col<Equipment> => ({ key: k, label: t(`col.${k}` as Key), width: 80, num: true, get: (r) => r[k], render: (r) => c.num(r[k], 2), edit: { kind: 'number', value: (r) => String(r[k]), commit: (r, v) => save(r, { [k]: Number(v) }) } });
  const cols: Col<Equipment>[] = [
    { key: 'tag', label: t('col.tag'), width: 110, get: (r) => r.tag, edit: { kind: 'text', value: (r) => r.tag, commit: (r, v) => save(r, { tag: v }) } },
    { key: 'name', label: t('col.name'), get: (r) => r.name, edit: { kind: 'text', value: (r) => r.name, commit: (r, v) => save(r, { name: v }) } },
    { key: 'location', label: t('col.location'), width: 140, get: (r) => r.location, edit: { kind: 'text', value: (r) => r.location, commit: (r, v) => save(r, { location: v }) } },
    coord('x'), coord('y'), coord('z'),
    { key: 'node', label: t('col.node'), width: 130, get: (r) => r.node ?? '', render: (r) => r.node ? (snap.project.nodes.find((n) => n.id === r.node)?.name || r.node) : <span className="oc-muted">{t('nearestNode')}</span>,
      edit: { kind: 'select', options: [{ value: '', label: t('nearestNode') }, ...p.nodes.map((n) => ({ value: n.id, label: n.name ? `${n.name} (${n.id})` : n.id }))], value: (r) => r.node ?? '', commit: (r, v) => save(r, { node: v || null }) } },
    { key: 'cables', label: t('col.cables'), width: 70, num: true, get: (r) => used.get(r.id) ?? 0 },
  ];
  const add = async () => {
    const r = await c.run(api.upsertEquipment({ id: '', tag: `=NEW${p.equipment.length + 1}`, name: '', location: '', x: 0, y: 0, z: 0, node: null }), t('equipmentAdded'));
    if (r) c.setSel({ kind: 'equipment', id: r.result as string });
  };
  const sel = c.sel?.kind === 'equipment' ? p.equipment.find((x) => x.id === c.sel!.id) : undefined;
  const del = (x: Equipment) => c.confirm({ title: t('deleteTitle', { n: x.tag }), body: t('deleteEquipmentBody'), action: t('delete'), danger: true, run: () => void c.run(api.deleteEquipment(x.id), t('deleted', { n: x.tag })).then((r) => { if (r) c.setSel(null); }) });
  return (
    <>
      <Head title={t('view.equipment')} sub={t('equipmentSub', { n: p.equipment.length })}>
        {sel && <button className="ou-btn ou-danger" onClick={() => del(sel)}><Icon name="trash" />{t('delete')}</button>}
        <button className="ou-btn ou-primary" onClick={() => void add()}><Icon name="plus" />{t('addEquipment')}</button>
      </Head>
      <DataTable<Equipment> rows={p.equipment} cols={cols} rowKey={(r) => r.id} label={t('view.equipment')} className="oc-equipment" selected={c.sel?.kind === 'equipment' ? c.sel.id : null}
        onSelect={(r) => c.setSel({ kind: 'equipment', id: r.id })} onActivate={(r) => c.go('plan', { kind: 'equipment', id: r.id })} invalidNumber={t('invalidNumber')}
        onKeyDown={(e) => { if (e.key === 'Delete' && sel) { e.preventDefault(); del(sel); return true; } return false; }}
        empty={<div className="ou-empty"><b>{t('noEquipment')}</b><span>{t('noEquipmentHint')}</span></div>} />
    </>
  );
}

export function NetworkView() {
  const c = useApp();
  const { t, snap, ix } = c;
  const p = snap.project;
  const [tab, setTab] = useState<'segments' | 'nodes'>(c.sel?.kind === 'node' ? 'nodes' : 'segments');
  const saveSeg = (x: Segment, patch: Partial<Segment>) => void c.run(api.upsertSegment({ ...x, ...patch }));
  const saveNode = (x: Node, patch: Partial<Node>) => void c.run(api.upsertNode({ ...x, ...patch }));
  const nodeName = (id: string) => ix.nodes.get(id)?.name || id;
  const segCols: Col<Segment>[] = [
    { key: 'id', label: t('col.id'), width: 70, get: (r) => r.id },
    { key: 'name', label: t('col.name'), get: (r) => r.name, edit: { kind: 'text', value: (r) => r.name, commit: (r, v) => saveSeg(r, { name: v }) } },
    { key: 'from', label: t('col.fromNode'), width: 110, get: (r) => nodeName(r.from) },
    { key: 'to', label: t('col.toNode'), width: 110, get: (r) => nodeName(r.to) },
    { key: 'kind', label: t('col.kind'), width: 110, get: (r) => t(`kind.${r.kind}` as Key), edit: { kind: 'select', options: KINDS.map((k) => ({ value: k, label: t(`kind.${k}` as Key) })), value: (r) => r.kind, commit: (r, v) => saveSeg(r, { kind: v as Segment['kind'], compartments: v === 'conduit' ? [] : r.compartments }) } },
    { key: 'width', label: t('col.width'), width: 84, num: true, get: (r) => r.width_mm, render: (r) => c.num(r.width_mm), edit: { kind: 'number', value: (r) => String(r.width_mm), commit: (r, v) => saveSeg(r, { width_mm: Number(v) }) } },
    { key: 'height', label: t('col.height'), width: 84, num: true, get: (r) => r.height_mm, render: (r) => r.kind === 'conduit' ? '–' : c.num(r.height_mm), edit: { kind: 'number', value: (r) => String(r.height_mm), commit: (r, v) => saveSeg(r, { height_mm: Number(v) }) } },
    { key: 'length', label: t('col.lengthM'), width: 84, num: true, get: (r) => ix.loads.get(r.id)?.length_m ?? 0, render: (r) => c.num(ix.loads.get(r.id)?.length_m ?? 0, 2) },
    { key: 'cables', label: t('col.cables'), width: 64, num: true, get: (r) => ix.loads.get(r.id)?.cables ?? 0 },
    { key: 'fill', label: t('col.fill'), width: 130, num: true, get: (r) => ix.loads.get(r.id)?.fill_percent ?? 0, render: (r) => { const l = ix.loads.get(r.id); return l ? <FillCell pct={l.fill_percent} max={l.max_percent} state={l.state} /> : '–'; } },
    { key: 'state', label: t('col.state'), width: 120, get: (r) => ix.loads.get(r.id)?.state ?? 'empty', render: (r) => { const l = ix.loads.get(r.id); return <>{l && <FillBadge state={l.state} />}{l?.conflict && <span className="ou-badge ou-error oc-inline">{t('conflict')}</span>}</>; } },
  ];
  const degree = useMemo(() => { const m = new Map<string, number>(); p.segments.forEach((s) => { m.set(s.from, (m.get(s.from) ?? 0) + 1); m.set(s.to, (m.get(s.to) ?? 0) + 1); }); return m; }, [p.segments]);
  const coord = (k: 'x' | 'y' | 'z'): Col<Node> => ({ key: k, label: t(`col.${k}` as Key), width: 90, num: true, get: (r) => r[k], render: (r) => c.num(r[k], 2), edit: { kind: 'number', value: (r) => String(r[k]), commit: (r, v) => saveNode(r, { [k]: Number(v) }) } });
  const nodeCols: Col<Node>[] = [
    { key: 'id', label: t('col.id'), width: 80, get: (r) => r.id },
    { key: 'name', label: t('col.name'), get: (r) => r.name, edit: { kind: 'text', value: (r) => r.name, commit: (r, v) => saveNode(r, { name: v }) } },
    coord('x'), coord('y'), coord('z'),
    { key: 'deg', label: t('col.segments'), width: 90, num: true, get: (r) => degree.get(r.id) ?? 0 },
    { key: 'src', label: t('col.source'), width: 90, get: (r) => r.source === 'ifc' ? 'IFC' : '' },
  ];
  return (
    <>
      <Head title={t('view.network')} sub={t('networkSub', { s: p.segments.length, n: p.nodes.length, l: c.num(snap.analysis.totals.tray_length_m, 1) })}>
        <span className="oc-hint">{t('networkHint')}</span>
      </Head>
      <div className="ou-tabs" role="tablist">
        <button role="tab" aria-selected={tab === 'segments'} onClick={() => setTab('segments')}>{t('tab.segments')}</button>
        <button role="tab" aria-selected={tab === 'nodes'} onClick={() => setTab('nodes')}>{t('tab.nodes')}</button>
      </div>
      {tab === 'segments' ? (
        <DataTable<Segment> key="s" rows={p.segments} cols={segCols} rowKey={(r) => r.id} label={t('tab.segments')} className="oc-segments" selected={c.sel?.kind === 'segment' ? c.sel.id : null}
          onSelect={(r) => c.setSel({ kind: 'segment', id: r.id })} onActivate={(r) => c.go('plan', { kind: 'segment', id: r.id })} invalidNumber={t('invalidNumber')}
          rowClass={(r) => (ix.loads.get(r.id)?.state === 'over' || ix.loads.get(r.id)?.conflict ? 'oc-row-bad' : undefined)}
          empty={<div className="ou-empty"><b>{t('noSegments')}</b><span>{t('noSegmentsHint')}</span></div>} />
      ) : (
        <DataTable<Node> key="n" rows={p.nodes} cols={nodeCols} rowKey={(r) => r.id} label={t('tab.nodes')} className="oc-nodes" selected={c.sel?.kind === 'node' ? c.sel.id : null}
          onSelect={(r) => c.setSel({ kind: 'node', id: r.id })} onActivate={(r) => c.go('plan', { kind: 'node', id: r.id })} invalidNumber={t('invalidNumber')}
          empty={<div className="ou-empty"><b>{t('noNodes')}</b></div>} />
      )}
    </>
  );
}

export function FillCell({ pct, max, state }: { pct: number; max: number; state: string }) {
  const { num } = useApp();
  return (
    <span className="oc-fillcell">
      <span className={`oc-fillbar oc-fill-${state}`}><span style={{ width: `${Math.min(100, (pct / Math.max(max, 1)) * 100)}%` }} /></span>
      {num(pct, 1)}%
    </span>
  );
}

export function useLoad<T>(fn: () => Promise<T>, rev: number): T | null {
  const [v, setV] = useState<T | null>(null);
  const c = useApp();
  const f = useRef(fn);
  f.current = fn;
  useEffect(() => { let live = true; f.current().then((x) => { if (live) setV(x); }, c.fail); return () => { live = false; }; }, [rev]);
  return v;
}

export function PullingView() {
  const c = useApp();
  const { t, snap } = c;
  const items = useLoad(api.pulling, snap.revision);
  const [q, setQ] = useState('');
  const rows = (items ?? []).filter((x) => !q || [x.tag, x.drum, x.type_name, x.from, x.to].some((s) => s.toLowerCase().includes(q.toLowerCase())));
  const total = rows.reduce((s, x) => s + x.length_m, 0);
  const cols: Col<PullItem>[] = [
    { key: 'drum', label: t('col.drum'), width: 90, get: (r) => r.drum, render: (r) => r.drum || <span className="oc-muted">{t('noDrum')}</span> },
    { key: 'tag', label: t('col.tag'), width: 110, get: (r) => r.tag },
    { key: 'type', label: t('col.type'), width: 180, get: (r) => r.type_name },
    { key: 'from', label: t('col.from'), width: 100, get: (r) => r.from },
    { key: 'to', label: t('col.to'), width: 100, get: (r) => r.to },
    { key: 'length', label: t('col.length'), width: 90, num: true, get: (r) => r.length_m, render: (r) => c.num(r.length_m, 1) },
    { key: 'route', label: t('col.routeVia'), get: (r) => r.route.join(' › ') },
    { key: 'bend', label: t('col.bendRadius'), width: 110, num: true, get: (r) => r.bend_radius_mm, render: (r) => r.bend_radius_mm == null ? <span className="oc-muted" title={t('bendUnavailable')}>–</span> : c.num(r.bend_radius_mm, 0) },
    { key: 'weight', label: t('col.weightKg'), width: 90, num: true, get: (r) => r.weight_kg, render: (r) => c.num(r.weight_kg, 1) },
    { key: 'status', label: t('col.status'), width: 110, get: (r) => t(`status.${r.status}` as Key) },
  ];
  return (
    <>
      <Head title={t('view.pulling')} sub={t('pullingSub', { n: c.num(rows.length), l: c.num(total, 1) })}>
        <Search value={q} set={setQ} label={t('searchPulling')} />
      </Head>
      <DataTable<PullItem> rows={rows} cols={cols} rowKey={(r) => r.cable} label={t('view.pulling')} className="oc-pulling" sort={undefined} selected={c.sel?.kind === 'cable' ? c.sel.id : null}
        onSelect={(r) => c.setSel({ kind: 'cable', id: r.cable })} onActivate={(r) => c.go('plan', { kind: 'cable', id: r.cable })}
        empty={<div className="ou-empty">{items ? <b>{t('noPulling')}</b> : <span className="ou-spinner" />}</div>} />
      <p className="oc-note">{t('pullingNote')}</p>
    </>
  );
}

export function MaterialsView() {
  const c = useApp();
  const { t, snap } = c;
  const m = useLoad<Materials>(api.materials, snap.revision);
  if (!m) return <div className="ou-empty"><span className="ou-spinner" /></div>;
  const size = (k: string, w: number, h: number) => (k === 'conduit' ? `Ø ${c.num(w)}` : `${c.num(w)} × ${c.num(h)}`);
  return (
    <>
      <Head title={t('view.materials')} sub={t('materialsSub')} />
      <div className="ou-panel-body oc-materials">
        <section>
          <h3>{t('mat.trays')}</h3>
          <table className="ou-table ou-dense">
            <thead><tr><th>{t('col.kind')}</th><th>{t('col.size')}</th><th className="ou-num">{t('col.lengthM')}</th><th className="ou-num">{t('col.pieces')}</th><th className="ou-num">{t('col.supports')}</th></tr></thead>
            <tbody>{m.trays.map((x, i) => <tr key={i}><td>{t(`kind.${x.kind}` as Key)}</td><td>{size(x.kind, x.width_mm, x.height_mm)}</td><td className="ou-num">{c.num(x.length_m, 2)}</td><td className="ou-num">{c.num(x.pieces_est)}</td><td className="ou-num">{x.kind === 'conduit' ? '–' : c.num(x.supports_est)}</td></tr>)}</tbody>
          </table>
          <p className="oc-note-inline">{t('estimateNote', { p: c.num(snap.project.settings.tray_piece_length_m, 1), s: c.num(snap.project.settings.support_spacing_m, 1) })}</p>
        </section>
        <section>
          <h3>{t('mat.fittings')} <span className="ou-badge ou-warn">{t('estimate')}</span></h3>
          {m.fittings.length ? (
            <table className="ou-table ou-dense">
              <thead><tr><th>{t('col.fitting')}</th><th>{t('col.width')}</th><th className="ou-num">{t('col.count')}</th></tr></thead>
              <tbody>{m.fittings.map((x, i) => <tr key={i}><td>{t(`fit.${x.kind}` as Key)}</td><td>{c.num(x.width_mm)}</td><td className="ou-num">{c.num(x.count)}</td></tr>)}</tbody>
            </table>
          ) : <p className="oc-muted">–</p>}
          <p className="oc-note-inline">{t('fittingsNote')}</p>
        </section>
        <section>
          <h3>{t('mat.cables')}</h3>
          <table className="ou-table ou-dense">
            <thead><tr><th>{t('col.type')}</th><th className="ou-num">{t('col.cables')}</th><th className="ou-num">{t('col.lengthM')}</th><th className="ou-num">{t('col.weightKg')}</th></tr></thead>
            <tbody>{m.cables.map((x) => <tr key={x.type_id}><td>{x.name}</td><td className="ou-num">{c.num(x.cables)}</td><td className="ou-num">{c.num(x.length_m, 1)}</td><td className="ou-num">{c.num(x.weight_kg, 1)}</td></tr>)}</tbody>
          </table>
          {m.unrouted_cables > 0 && <p className="ou-inline-msg ou-warn">{t('unroutedNote', { n: m.unrouted_cables })}</p>}
        </section>
        <section>
          <h3>{t('mat.drums')}</h3>
          {m.drums.length ? (
            <table className="ou-table ou-dense">
              <thead><tr><th>{t('col.drum')}</th><th>{t('col.type')}</th><th className="ou-num">{t('col.cables')}</th><th className="ou-num">{t('col.lengthM')}</th></tr></thead>
              <tbody>{m.drums.map((x) => <tr key={`${x.drum}|${x.type_id}`}><td>{x.drum}</td><td>{x.name}</td><td className="ou-num">{c.num(x.cables)}</td><td className="ou-num">{c.num(x.length_m, 1)}</td></tr>)}</tbody>
            </table>
          ) : <p className="oc-muted">{t('noDrums')}</p>}
        </section>
      </div>
    </>
  );
}

export function issueText(t: ReturnType<typeof useApp>['t'], i: Issue, num: (n: number, d?: number) => string, names: Map<string, string> = new Map()) {
  const p = i.params as Record<string, string | number>;
  const v: Record<string, string | number> = {};
  for (const [k, x] of Object.entries(p)) v[k] = typeof x === 'number' ? num(x, Number.isInteger(x) ? 0 : 1) : (k === 'a' || k === 'b' || k === 'category') ? names.get(x) ?? x : x;
  if (typeof p.reason === 'string') v.reason = t(`reason.${p.reason}` as Key);
  return t(`issue.${i.kind}` as Key, v);
}

export function IssuesView() {
  const c = useApp();
  const { t, snap, ix } = c;
  const issues = snap.analysis.issues.map((x, i) => ({ ...x, i }));
  type R = (typeof issues)[number];
  const cols: Col<R>[] = [
    { key: 'severity', label: t('col.severity'), width: 100, get: (r) => (r.severity === 'error' ? 0 : 1), render: (r) => <span className={`ou-badge ${r.severity === 'error' ? 'ou-error' : 'ou-warn'}`}>{t(`sev.${r.severity}` as Key)}</span> },
    { key: 'text', label: t('col.problem'), get: (r) => c.issueText(r) },
    { key: 'segment', label: t('col.segment'), width: 100, get: (r) => r.segment ?? '' },
    { key: 'cables', label: t('col.cables'), width: 260, get: (r) => r.cables.map((x) => ix.tags.get(x) ?? x).join(', ') },
  ];
  const pick = (r: R, go: boolean) => {
    const s = r.segment ? { kind: 'segment' as const, id: r.segment } : r.cables[0] ? { kind: 'cable' as const, id: r.cables[0] } : null;
    if (go) c.go('plan', s); else c.setSel(s);
  };
  const [selI, setSelI] = useState<number | null>(null);
  return (
    <>
      <Head title={t('view.issues')} sub={t('issuesSub', { e: issues.filter((x) => x.severity === 'error').length, w: issues.filter((x) => x.severity === 'warning').length })} />
      <DataTable<R> rows={issues} cols={cols} rowKey={(r) => String(r.i)} label={t('view.issues')} className="oc-issues" selected={selI == null ? null : String(selI)}
        onSelect={(r) => { setSelI(r.i); pick(r, false); }} onActivate={(r) => pick(r, true)}
        empty={<div className="ou-empty"><Icon name="check" /><b>{t('noIssues')}</b></div>} />
      <p className="oc-note">{t('issuesNote')}</p>
    </>
  );
}

const sToN = (s: string) => Number(s.replace(/[’'\s]/g, '').replace(',', '.'));

export function RulesView() {
  const c = useApp();
  const { t, snap } = c;
  const p = snap.project;
  const [d, setD] = useState<Record<string, string>>({});
  const [cats, setCats] = useState<Category[]>(p.categories);
  const [rules, setRules] = useState<Rule[]>(p.rules);
  const [name, setName] = useState(p.name);
  const [preview, setPreview] = useState('');
  const st = p.settings;
  const base: Record<string, string> = {
    max: String(st.max_fill_percent), warn: String(st.warn_fill_percent), reserve: String(st.reserve_per_end_m), piece: String(st.tray_piece_length_m),
    support: String(st.support_spacing_m), tol: String(st.merge_tolerance_m), pattern: st.numbering.pattern, start: String(st.numbering.start),
  };
  const v = (k: string) => d[k] ?? base[k];
  const set = (k: string) => (e: React.ChangeEvent<HTMLInputElement>) => setD({ ...d, [k]: e.target.value });
  useEffect(() => { setCats(p.categories); setRules(p.rules); setName(p.name); setD({}); }, [snap.revision]);
  useEffect(() => { const h = setTimeout(() => { api.previewTag(v('pattern')).then(setPreview, () => setPreview('')); }, 200); return () => clearTimeout(h); }, [v('pattern')]);
  const [area, setArea] = useState(st.area_method);
  const [cap, setCap] = useState(st.capacity_routing);
  useEffect(() => { setArea(st.area_method); setCap(st.capacity_routing); }, [st.area_method, st.capacity_routing]);
  const apply = () => {
    const n: Settings = {
      max_fill_percent: sToN(v('max')), warn_fill_percent: sToN(v('warn')), reserve_per_end_m: sToN(v('reserve')), area_method: area, capacity_routing: cap,
      numbering: { pattern: v('pattern'), start: Math.max(0, Math.round(sToN(v('start')))) }, tray_piece_length_m: sToN(v('piece')), support_spacing_m: sToN(v('support')), merge_tolerance_m: sToN(v('tol')),
    };
    if (Object.values(n).some((x) => typeof x === 'number' && !Number.isFinite(x)) || !Number.isFinite(n.numbering.start)) { c.toast('error', t('invalidNumber')); return; }
    void c.run(api.setSettings(n), t('settingsApplied'));
  };
  const field = (k: string, label: string, unit?: string) => (
    <label className="oc-form-row"><span>{label}</span><span className="oc-form-val"><input className="ou-input" aria-label={label} value={v(k)} onChange={set(k)} spellCheck={false} />{unit && <span className="ou-unit">{unit}</span>}</span></label>
  );
  const catOpts = cats.map((x) => <option key={x.id} value={x.id}>{x.name || x.id}</option>);
  return (
    <>
      <Head title={t('view.rules')} sub={t('rulesSub')} />
      <div className="ou-panel-body oc-rules">
        <p className="ou-inline-msg ou-info oc-normative">{t('normativeNote')}</p>
        <section>
          <h3>{t('rules.project')}</h3>
          <label className="oc-form-row"><span>{t('field.projectName')}</span><span className="oc-form-val"><input className="ou-input" aria-label={t('field.projectName')} value={name} onChange={(e) => setName(e.target.value)} onBlur={() => { if (name.trim() && name !== p.name) void c.run(api.setName(name)); }} /></span></label>
        </section>
        <section>
          <h3>{t('rules.fill')}</h3>
          {field('max', t('field.maxFill'), '%')}
          {field('warn', t('field.warnFill'), '%')}
          <label className="oc-form-row"><span>{t('field.areaMethod')}</span><span className="oc-form-val"><select className="ou-select" aria-label={t('field.areaMethod')} value={area} onChange={(e) => setArea(e.target.value as Settings['area_method'])}><option value="circle">{t('area.circle')}</option><option value="square">{t('area.square')}</option></select></span></label>
          <label className="oc-form-row"><span>{t('field.capacityRouting')}</span><span className="oc-form-val"><input type="checkbox" className="ou-switch" aria-label={t('field.capacityRouting')} checked={cap} onChange={(e) => setCap(e.target.checked)} /></span></label>
          {field('reserve', t('field.reservePerEnd'), 'm')}
          <p className="oc-note-inline">{t('fillHelp')}</p>
        </section>
        <section>
          <h3>{t('rules.numbering')}</h3>
          {field('pattern', t('field.pattern'))}
          {field('start', t('field.start'))}
          <p className="oc-note-inline">{t('patternHelp')} <span className="ou-mono" data-testid="tag-preview">{preview}</span></p>
        </section>
        <section>
          <h3>{t('rules.estimates')}</h3>
          {field('piece', t('field.pieceLength'), 'm')}
          {field('support', t('field.supportSpacing'), 'm')}
          {field('tol', t('field.mergeTolerance'), 'm')}
        </section>
        <div className="oc-actions"><button className="ou-btn ou-primary" onClick={apply}>{t('applySettings')}</button></div>
        <section>
          <h3>{t('rules.categories')}</h3>
          <table className="ou-table ou-dense oc-edit-table">
            <thead><tr><th>{t('col.id')}</th><th>{t('col.name')}</th><th>{t('col.colour')}</th><th /></tr></thead>
            <tbody>{cats.map((x, i) => (
              <tr key={i}>
                <td><input className="ou-input ou-mono" aria-label={`${t('col.id')} ${i + 1}`} value={x.id} onChange={(e) => setCats(cats.map((y, j) => (j === i ? { ...y, id: e.target.value } : y)))} /></td>
                <td><input className="ou-input" aria-label={`${t('col.name')} ${i + 1}`} value={x.name} onChange={(e) => setCats(cats.map((y, j) => (j === i ? { ...y, name: e.target.value } : y)))} /></td>
                <td><input type="color" aria-label={`${t('col.colour')} ${i + 1}`} value={x.color || '#888888'} onChange={(e) => setCats(cats.map((y, j) => (j === i ? { ...y, color: e.target.value } : y)))} /></td>
                <td><button className="ou-icon-btn" aria-label={t('remove')} onClick={() => setCats(cats.filter((_, j) => j !== i))}><Icon name="x" /></button></td>
              </tr>
            ))}</tbody>
          </table>
          <button className="ou-btn oc-small" onClick={() => setCats([...cats, { id: `cat${cats.length + 1}`, name: '', color: '#888888' }])}><Icon name="plus" />{t('addCategory')}</button>
        </section>
        <section>
          <h3>{t('rules.separation')}</h3>
          <table className="ou-table ou-dense oc-edit-table oc-rules-table">
            <thead><tr><th>{t('col.catA')}</th><th>{t('col.catB')}</th><th>{t('col.requirement')}</th><th>{t('col.note')}</th><th /></tr></thead>
            <tbody>{rules.map((r, i) => (
              <tr key={i}>
                <td><select className="ou-select" aria-label={`${t('col.catA')} ${i + 1}`} value={r.a} onChange={(e) => setRules(rules.map((y, j) => (j === i ? { ...y, a: e.target.value } : y)))}>{catOpts}</select></td>
                <td><select className="ou-select" aria-label={`${t('col.catB')} ${i + 1}`} value={r.b} onChange={(e) => setRules(rules.map((y, j) => (j === i ? { ...y, b: e.target.value } : y)))}>{catOpts}</select></td>
                <td><select className="ou-select" aria-label={`${t('col.requirement')} ${i + 1}`} value={r.kind} onChange={(e) => setRules(rules.map((y, j) => (j === i ? { ...y, kind: e.target.value as Rule['kind'] } : y)))}>
                  <option value="separate_compartment">{t('rule.separate_compartment')}</option><option value="separate_segment">{t('rule.separate_segment')}</option></select></td>
                <td><input className="ou-input" aria-label={`${t('col.note')} ${i + 1}`} value={r.note} onChange={(e) => setRules(rules.map((y, j) => (j === i ? { ...y, note: e.target.value } : y)))} /></td>
                <td><button className="ou-icon-btn" aria-label={t('remove')} onClick={() => setRules(rules.filter((_, j) => j !== i))}><Icon name="x" /></button></td>
              </tr>
            ))}</tbody>
          </table>
          <button className="ou-btn oc-small" disabled={cats.length < 2} onClick={() => setRules([...rules, { id: '', a: cats[0].id, b: cats[1].id, kind: 'separate_compartment', note: '' }])}><Icon name="plus" />{t('addRule')}</button>
          <p className="oc-note-inline">{t('rulesHelp')}</p>
        </section>
        <div className="oc-actions"><button className="ou-btn ou-primary" onClick={() => void c.run(api.setCategories(cats, rules), t('rulesApplied'))}>{t('applyRules')}</button></div>
      </div>
    </>
  );
}

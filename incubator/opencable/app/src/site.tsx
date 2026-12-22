import { useEffect, useMemo, useState, type ReactNode } from 'react';
import { api, STATUSES, STEPS, type Cable, type Cut, type Drum, type DrumOrder, type DrumUse, type LabelPreview, type ProgressGroup, type ProgressRow, type Sheet, type StepKind } from './api';
import { useApp } from './ctx';
import type { Key } from './i18n';
import { fmtDay, naturalCmp, parseNumber, stepsOf } from './model';
import { DataTable, DateField, NumField, TextField, type Col } from './table';
import { Icon } from './ui';
import { ContextMenu, Head, Search, useLoad, type Menu } from './views';

function Tabs<T extends string>({ tabs, value, set }: { tabs: [T, string][]; value: T; set: (v: T) => void }) {
  return (
    <div className="ou-tabs" role="tablist">
      {tabs.map(([k, l]) => <button key={k} role="tab" aria-selected={value === k} data-tab={k} onClick={() => set(k)}>{l}</button>)}
    </div>
  );
}

function Wait() {
  return <div className="ou-empty"><span className="ou-spinner" /></div>;
}

type CutRow = Cut & { drum: string; known: boolean; no: number; type_id: string };
type DrumTab = 'stock' | 'use' | 'cuts' | 'order';

function DrumForm({ preferred }: { preferred?: string }) {
  const c = useApp();
  const { t, snap } = c;
  const types = snap.project.cable_types;
  const [type, setType] = useState('');
  const [name, setName] = useState('');
  const [len, setLen] = useState('');
  const [count, setCount] = useState('1');
  const ty = type || preferred || types[0]?.id || '';
  const next = useMemo(() => {
    const used = new Set((snap.project.drums ?? []).map((d) => d.name.toLowerCase()));
    let i = 1;
    while (used.has(`d${i}`)) i++;
    return `D${i}`;
  }, [snap.project.drums]);
  const l = parseNumber(len);
  const n = parseNumber(count);
  const ok = !!ty && l != null && l > 0 && n != null && Number.isInteger(n) && n > 0;
  const add = async () => {
    if (!ok) return;
    const r = await c.run(api.upsertDrum({ id: '', name: name.trim() || next, type_id: ty, length_m: l, count: n }), t('dr.added'));
    if (r) { setName(''); setLen(''); setCount('1'); }
  };
  return (
    <form className="oc-bar" onSubmit={(e) => { e.preventDefault(); void add(); }}>
      <select className="ou-select oc-w-type" aria-label={t('col.type')} value={ty} onChange={(e) => setType(e.target.value)}>
        {types.map((x) => <option key={x.id} value={x.id}>{x.name}</option>)}
      </select>
      <span className="oc-unitin"><input className="ou-input oc-w-num" aria-label={t('dr.length')} placeholder={t('dr.length')} title={t('dr.length')} value={len} inputMode="decimal" onChange={(e) => setLen(e.target.value)} /><span className="ou-unit">m</span></span>
      <span className="oc-unitin"><input className="ou-input oc-w-small" aria-label={t('dr.count')} title={t('dr.count')} value={count} inputMode="numeric" onChange={(e) => setCount(e.target.value)} /><span className="ou-unit">×</span></span>
      <input className="ou-input oc-w-num" aria-label={t('dr.name')} title={t('dr.name')} placeholder={next} value={name} spellCheck={false} onChange={(e) => setName(e.target.value)} />
      <button type="submit" className="ou-btn" disabled={!ok}><Icon name="plus" />{t('dr.add')}</button>
    </form>
  );
}

export function DrumsView() {
  const c = useApp();
  const { t, snap, num } = c;
  const p = snap.project;
  const plan = useLoad(api.drumPlan, snap.revision);
  const [tab, setTab] = useState<DrumTab>('stock');
  const [sel, setSel] = useState<string | null>(null);
  const [q, setQ] = useState('');
  const [menu, setMenu] = useState<Menu>(null);
  const cuts = useMemo<CutRow[]>(() => {
    if (!plan) return [];
    const types = new Map(p.cables.map((x) => [x.id, x.type_id]));
    const row = (x: Cut, drum: string, known: boolean, no: number): CutRow => ({ ...x, drum, known, no, type_id: types.get(x.cable) ?? '' });
    return [...plan.drums.flatMap((d) => d.cuts.map((x, i) => row(x, d.drum, d.known, i + 1))), ...plan.unassigned.map((x) => row(x, '', false, 0))];
  }, [plan, p.cables]);
  const byType = useMemo(() => {
    const m = new Map<string, DrumUse[]>();
    plan?.drums.forEach((d) => { if (d.known) m.set(d.type_id, [...(m.get(d.type_id) ?? []), d]); });
    return m;
  }, [plan]);
  if (!plan) return <Wait />;

  const known = plan.drums.filter((d) => d.known);
  const over = known.filter((d) => d.over).length;
  const wrong = known.reduce((n, d) => n + d.cuts.filter((x) => x.wrong_type).length, 0);
  const typeOpts = p.cable_types.map((x) => ({ value: x.id, label: x.name }));
  const typeName = (id: string) => p.cable_types.find((x) => x.id === id)?.name ?? id;
  const len = (v: number | null) => (v == null ? <span className="oc-muted">–</span> : num(v, 2));
  const save = (d: Drum, patch: Partial<Drum>) => void c.run(api.upsertDrum({ ...d, ...patch }));
  const stock = p.drums ?? [];
  const del = (d: Drum) => c.confirm({ title: t('deleteTitle', { n: d.name }), body: t('dr.deleteBody'), action: t('delete'), danger: true, run: () => void c.run(api.deleteDrum(d.id), t('deleted', { n: d.name })) });
  const assign = async () => {
    const r = await c.run(api.assignDrums());
    if (!r) return;
    c.toast('ok', t('dr.assigned', { n: num(r.result.assigned) }));
    if (r.result.missing) c.toast('warn', t('dr.missing', { n: num(r.result.missing) }));
    setTab('cuts');
  };
  const options = (r: CutRow) => {
    const l = [{ value: '', label: t('dr.noDrum') }, ...(byType.get(r.type_id) ?? []).map((d) => ({ value: d.drum, label: `${d.drum} (${num(d.rest_m ?? 0, 1)} m)` }))];
    if (!l.some((x) => x.value === r.drum)) l.push({ value: r.drum, label: r.drum });
    return l;
  };

  const stockCols: Col<Drum>[] = [
    { key: 'name', label: t('col.name'), width: 120, get: (r) => r.name, edit: { kind: 'text', value: (r) => r.name, commit: (r, v) => save(r, { name: v }) } },
    { key: 'type', label: t('col.type'), width: 190, get: (r) => typeName(r.type_id), edit: { kind: 'select', options: typeOpts, value: (r) => r.type_id, commit: (r, v) => save(r, { type_id: v }) } },
    { key: 'length', label: t('col.lengthM'), width: 100, num: true, get: (r) => r.length_m, render: (r) => num(r.length_m, 2), edit: { kind: 'number', value: (r) => String(r.length_m), commit: (r, v) => save(r, { length_m: Number(v) }) } },
    { key: 'count', label: t('col.count'), width: 80, num: true, get: (r) => r.count, render: (r) => num(r.count), edit: { kind: 'number', value: (r) => String(r.count), commit: (r, v) => save(r, { count: Math.min(Math.max(0, Math.round(Number(v))), 1e6) }) } },
  ];
  const useCols: Col<DrumUse>[] = [
    { key: 'drum', label: t('col.drum'), width: 110, get: (r) => r.drum },
    { key: 'type', label: t('col.type'), width: 180, get: (r) => r.type_name },
    { key: 'length', label: t('col.lengthM'), width: 90, num: true, get: (r) => r.length_m, render: (r) => len(r.length_m) },
    { key: 'used', label: t('col.used_m'), width: 150, num: true, get: (r) => r.used_m, render: (r) => (
      <span className="oc-fillcell">{r.length_m != null && <span className={`oc-fillbar oc-fill-${r.over ? 'over' : 'ok'}`}><span style={{ width: `${Math.min(100, (r.used_m / r.length_m) * 100)}%` }} /></span>}{num(r.used_m, 2)}</span>
    ) },
    { key: 'rest', label: t('col.rest'), width: 90, num: true, get: (r) => r.rest_m, render: (r) => len(r.rest_m) },
    { key: 'cables', label: t('col.cables'), width: 70, num: true, get: (r) => r.cuts.length },
    { key: 'note', label: t('col.note'), width: 140, get: (r) => (r.over ? 'a' : r.known ? '' : 'b'), render: (r) => r.over ? <span className="ou-badge ou-error">{t('dr.tooShort')}</span> : r.known ? null : <span className="ou-badge ou-warn">{t('dr.noLength')}</span> },
  ];
  const cutCols: Col<CutRow>[] = [
    { key: 'drum', label: t('col.drum'), width: 110, get: (r) => r.drum, render: (r) => r.drum || <span className="oc-muted">{t('dr.noDrum')}</span>,
      edit: { kind: 'select', value: (r) => r.drum, commit: (r, v) => void c.run(api.setCableField([r.cable], 'drum', v)), optionsFor: options } },
    { key: 'no', label: t('col.no'), width: 46, num: true, get: (r) => r.no || null },
    { key: 'tag', label: t('col.tag'), width: 100, get: (r) => r.tag },
    { key: 'type', label: t('col.type'), width: 160, get: (r) => r.type_name },
    { key: 'from', label: t('col.from'), width: 90, get: (r) => r.from },
    { key: 'to', label: t('col.to'), width: 90, get: (r) => r.to },
    { key: 'length', label: t('col.lengthM'), width: 84, num: true, get: (r) => r.length_m, render: (r) => len(r.length_m) },
    { key: 'rest', label: t('col.rest'), width: 84, num: true, get: (r) => r.rest_m, render: (r) => len(r.rest_m) },
    { key: 'status', label: t('col.status'), width: 104, get: (r) => t(`status.${r.status}` as Key) },
    { key: 'assignment', label: t('col.assignment'), width: 170, get: (r) => (r.drum ? (r.fixed ? 'a' : 'b') : 'c'), render: (r) => (
      <>
        {r.drum && <span className={`ou-badge ${r.fixed ? 'ou-info' : ''}`}>{t(r.fixed ? 'dr.fixed' : 'dr.auto')}</span>}
        {r.measured && <span className="ou-badge oc-inline">{t('dr.measured')}</span>}
        {r.wrong_type && <span className="ou-badge ou-error oc-inline">{t('dr.wrongType')}</span>}
      </>
    ) },
  ];
  const orderCols: Col<DrumOrder>[] = [
    { key: 'type', label: t('col.type'), width: 190, get: (r) => r.type_name },
    { key: 'cables', label: t('col.cables'), width: 70, num: true, get: (r) => r.cables, render: (r) => num(r.cables) },
    { key: 'length', label: t('col.missing'), width: 100, num: true, get: (r) => r.length_m, render: (r) => num(r.length_m, 2) },
    { key: 'longest', label: t('col.longest'), width: 100, num: true, get: (r) => r.longest_m, render: (r) => num(r.longest_m, 2) },
    { key: 'size', label: t('col.drumLength'), width: 100, num: true, get: (r) => r.drum_length_m, render: (r) => len(r.drum_length_m) },
    { key: 'drums', label: t('col.toOrder'), width: 90, num: true, get: (r) => (r.drum_length_m == null ? null : r.drums), render: (r) => r.drum_length_m == null ? <span className="oc-muted">–</span> : <b>{num(r.drums)}</b> },
    { key: 'long', label: t('col.tooLong'), width: 140, num: true, get: (r) => (r.drum_length_m == null ? null : r.too_long), render: (r) => r.drum_length_m == null ? <span className="oc-muted">–</span> : num(r.too_long) },
  ];
  const find = q.trim().toLowerCase();
  const shown = find ? cuts.filter((x) => [x.drum, x.tag, x.type_name, x.from, x.to].some((s) => s.toLowerCase().includes(find))) : cuts;
  const messages: [string, string, boolean][] = [
    ['warn', t('dr.pending', { n: num(plan.pending) }), plan.pending > 0],
    ['error', t('dr.over', { n: num(over) }), over > 0],
    ['error', t('dr.wrong', { n: num(wrong) }), wrong > 0],
    ['info', t('dr.unrouted', { n: num(plan.unrouted) }), plan.unrouted > 0],
    ['info', t('dr.pulledNone', { n: num(plan.pulled_without_drum) }), plan.pulled_without_drum > 0 && known.length > 0],
  ];
  const picked = stock.find((d) => d.id === sel);
  return (
    <>
      <Head title={t('dr.title')} sub={t('drumsSub', { n: num(known.length), l: num(known.reduce((n, d) => n + Math.max(0, d.rest_m ?? 0), 0), 1) })}>
        <button className="ou-btn" onClick={() => c.openExport({ kinds: ['pdf_cutting', 'xlsx_cutting', 'csv_cutting'] })}>{t('export')}</button>
        <button className="ou-btn ou-primary" disabled={!known.length} title={t('dr.assignHint')} onClick={() => void assign()}>{t('dr.assign')}</button>
      </Head>
      <Tabs<DrumTab> value={tab} set={setTab} tabs={[['stock', t('dr.tab.stock')], ['use', t('dr.tab.use')], ['cuts', t('dr.tab.cuts')], ['order', t('dr.tab.order')]]} />
      {messages.some((m) => m[2]) && <div className="oc-msgs">{messages.map(([k, s, on]) => on && <span key={s} className={`oc-msg oc-msg-${k}`}>{s}</span>)}</div>}
      {tab === 'stock' && (
        <>
          <DrumForm preferred={plan.order[0]?.type_id} />
          <DataTable<Drum> key="stock" rows={stock} cols={stockCols} rowKey={(r) => r.id} label={t('dr.tab.stock')} className="oc-drumstock" selected={sel} invalidNumber={t('invalidNumber')} onSelect={(r) => setSel(r.id)}
            onKeyDown={(e) => { if (e.key === 'Delete' && picked) { e.preventDefault(); del(picked); return true; } return false; }}
            onContextMenu={(r, e) => setMenu({ x: e.clientX, y: e.clientY, items: [{ label: `${t('delete')}…`, kbd: 'Del', danger: true, run: () => del(r) }] })}
            empty={<div className="ou-empty"><Icon name="drum" /><b>{t('dr.none')}</b><span>{t('dr.noneHint')}</span></div>} />
        </>
      )}
      {tab === 'use' && <DataTable<DrumUse> key="use" rows={plan.drums} cols={useCols} rowKey={(r) => r.drum.toLowerCase()} label={t('dr.tab.use')} className="oc-drumuse" selected={sel} onSelect={(r) => setSel(r.drum.toLowerCase())}
        onActivate={(r) => { setQ(r.drum); setTab('cuts'); }} rowClass={(r) => (r.over ? 'oc-row-bad' : undefined)} empty={<div className="ou-empty"><b>{t('dr.none')}</b></div>} />}
      {tab === 'cuts' && (
        <>
          <div className="oc-bar">
            <Search value={q} set={setQ} label={t('searchCables')} />
            <button className="ou-btn" title={t('dr.clearHint')} disabled={!cuts.some((x) => x.drum && !x.fixed)} onClick={() => void c.run(api.clearDrums()).then((r) => { if (r) c.toast('ok', t('dr.cleared', { n: num(r.result.changed) })); })}>{t('dr.clear')}</button>
          </div>
          <DataTable<CutRow> key="cuts" rows={shown} cols={cutCols} rowKey={(r) => r.cable} label={t('dr.tab.cuts')} className="oc-cuts" selected={c.sel?.kind === 'cable' ? c.sel.id : null}
            firstSort={null} onSelect={(r) => c.setSel({ kind: 'cable', id: r.cable })}
            onContextMenu={(r, e) => setMenu({ x: e.clientX, y: e.clientY, items: [
              { label: t('dr.fix'), disabled: !r.drum || r.fixed, run: () => void c.run(api.fixDrum([r.cable], true)) },
              { label: t('dr.unfix'), disabled: !r.drum || !r.fixed || r.status !== 'planned', run: () => void c.run(api.fixDrum([r.cable], false)) },
            ] })}
            empty={<div className="ou-empty"><b>{t('dr.noCuts')}</b></div>} />
        </>
      )}
      {tab === 'order' && <DataTable<DrumOrder> key="order" rows={plan.order} cols={orderCols} rowKey={(r) => r.type_id} label={t('dr.tab.order')} className="oc-order"
        empty={<div className="ou-empty"><Icon name="check" /><b>{t('dr.noOrder')}</b></div>} />}
      <p className="oc-note">{t('dr.method')}</p>
      <ContextMenu menu={menu} close={() => setMenu(null)} />
    </>
  );
}

function useClearStep() {
  const c = useApp();
  return (cab: Cable, step: StepKind) => {
    const run = () => void c.run(api.setStep([cab.id], step, false));
    const i = cab.install;
    if (step !== 'pulled' || !(cab.status === 'connected' || i?.end_a || i?.end_b || i?.tested || i?.length_m != null)) { run(); return; }
    c.confirm({ title: c.t('inst.loseTitle', { n: cab.tag }), body: c.t('inst.loseBody'), action: c.t('apply'), danger: true, run });
  };
}

function Share({ n, of }: { n: number; of: number }) {
  const { num } = useApp();
  return (
    <span className="oc-fillcell">
      <span className="oc-fillbar oc-fill-ok"><span style={{ width: `${of ? (n / of) * 100 : 0}%` }} /></span>
      {num(n)}
    </span>
  );
}

type ProgressTab = 'cables' | 'systems' | 'categories';

export function matchesShow(r: Pick<ProgressRow, 'steps' | 'diff_m'>, show: string) {
  if (!show) return true;
  if (show === 'todo') return r.steps.some((s) => !s);
  if (show === 'diff') return r.diff_m != null && Math.abs(r.diff_m) >= 0.005;
  return !r.steps[STEPS.indexOf(show as StepKind)];
}

export function ProgressView() {
  const c = useApp();
  const { t, snap, num, locale } = c;
  const data = useLoad(api.progress, snap.revision);
  const [tab, setTab] = useState<ProgressTab>('cables');
  const [q, setQ] = useState('');
  const [show, setShow] = useState('');
  const [system, setSystem] = useState('*');
  const [category, setCategory] = useState('*');
  const [step, setStep] = useState<StepKind>('pulled');
  const [date, setDate] = useState('');
  const [by, setBy] = useState('');
  const [menu, setMenu] = useState<Menu>(null);
  const clear = useClearStep();
  const rows = useMemo(() => {
    const f = q.trim().toLowerCase();
    return (data?.rows ?? []).filter((r) => matchesShow(r, show) && (system === '*' || r.system === system) && (category === '*' || r.category === category)
      && (!f || [r.tag, r.type_name, r.from, r.to, r.system].some((s) => s.toLowerCase().includes(f))));
  }, [data, q, show, system, category]);
  if (!data) return <Wait />;
  const openRows = rows.filter((r) => !r.steps[STEPS.indexOf(step)]);
  const open = openRows.map((r) => r.cable);
  const unpulled = step === 'pulled' ? 0 : openRows.filter((r) => !r.steps[0]).length;
  const mark = () => c.confirm({
    title: t('inst.markTitle', { n: num(open.length), s: t(`step.${step}` as Key) }), body: `${unpulled ? `${t('inst.alsoPulled', { n: num(unpulled) })} ` : ''}${t('inst.markBody')}`, action: t('inst.mark', { n: num(open.length) }),
    run: () => void c.run(api.setStep(open, step, true, date, by)),
  });
  const signed = (v: number) => `${v > 0 ? '+' : ''}${num(v, 2)}`;
  const today = () => { const d = new Date(); setDate(`${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`); };
  const cols: Col<ProgressRow>[] = [
    { key: 'tag', label: t('col.tag'), width: 96, get: (r) => r.tag },
    ...STEPS.map((k, i): Col<ProgressRow> => ({
      key: k, label: t(`step.${k}` as Key), width: 126, get: (r) => (r.steps[i] ? r.steps[i]!.date || '0' : ''), title: (r) => r.steps[i]?.by || undefined,
      render: (r) => { const s = r.steps[i]; return s ? <span className="oc-done"><Icon name="check" />{s.date ? fmtDay(s.date, locale) : <span className="oc-muted">{t('inst.noDate')}</span>}</span> : <span className="oc-muted">–</span>; },
    })),
    { key: 'planned', label: t('col.planned'), width: 90, num: true, get: (r) => r.planned_m, render: (r) => r.planned_m == null ? <span className="oc-muted">–</span> : num(r.planned_m, 2) },
    { key: 'actual', label: t('col.actual'), width: 100, num: true, get: (r) => r.actual_m, title: (r) => (r.status === 'planned' ? t('inst.needPulled') : undefined), render: (r) => r.actual_m == null ? <span className="oc-muted">–</span> : num(r.actual_m, 2),
      edit: { kind: 'number', value: (r) => (r.actual_m == null ? '' : String(r.actual_m)), commit: (r, v) => void c.run(api.setActual(r.cable, v.trim() ? Number(v) : null)) } },
    { key: 'diff', label: t('col.diff'), width: 108, num: true, get: (r) => r.diff_m, render: (r) => r.diff_m == null ? <span className="oc-muted">–</span> : signed(r.diff_m) },
    { key: 'type', label: t('col.type'), width: 160, get: (r) => r.type_name },
    { key: 'system', label: t('col.system'), width: 76, get: (r) => r.system },
    { key: 'category', label: t('col.category'), width: 140, get: (r) => r.category },
    { key: 'from', label: t('col.from'), width: 90, get: (r) => r.from },
    { key: 'to', label: t('col.to'), width: 90, get: (r) => r.to },
  ];
  const groupCols: Col<ProgressGroup>[] = [
    { key: 'key', label: t(tab === 'systems' ? 'col.system' : 'col.category'), width: 160, get: (r) => r.key || t('inst.noSystem') },
    { key: 'cables', label: t('col.cables'), width: 70, num: true, get: (r) => r.cables, render: (r) => num(r.cables) },
    ...STEPS.map((k, i): Col<ProgressGroup> => ({ key: k, label: t(`step.${k}` as Key), width: 124, num: true, get: (r) => r.done[i] / Math.max(1, r.cables), render: (r) => <Share n={r.done[i]} of={r.cables} /> })),
    { key: 'finished', label: t('col.finished'), width: 110, num: true, get: (r) => r.finished / Math.max(1, r.cables), render: (r) => <Share n={r.finished} of={r.cables} /> },
    { key: 'planned', label: t('col.planned'), width: 100, num: true, get: (r) => r.planned_m, render: (r) => num(r.planned_m, 1) },
    { key: 'diff', label: t('col.diff'), width: 108, num: true, get: (r) => r.diff_m, render: (r) => r.measured ? signed(r.diff_m) : <span className="oc-muted">–</span> },
  ];
  const tt = data.total;
  return (
    <>
      <Head title={t('view.progress')} sub={t('progressSub', { n: num(tt.finished), m: num(tt.cables) })}>
        <button className="ou-btn" onClick={() => c.openExport({ kinds: ['csv_progress'] })}>{t('export')}</button>
      </Head>
      <div className="oc-total" data-testid="progress-total">
        {STEPS.map((k, i) => (
          <div key={k}><span className="ou-trunc">{t(`step.${k}` as Key)}</span><b>{num(tt.done[i])} / {num(tt.cables)}</b><span className="oc-fillbar oc-fill-ok"><span style={{ width: `${tt.cables ? (tt.done[i] / tt.cables) * 100 : 0}%` }} /></span></div>
        ))}
      </div>
      <Tabs<ProgressTab> value={tab} set={setTab} tabs={[['cables', t('inst.tab.cables')], ['systems', t('inst.tab.systems')], ['categories', t('inst.tab.categories')]]} />
      {tab !== 'cables' ? (
        <DataTable<ProgressGroup> key={tab} rows={data[tab]} cols={groupCols} rowKey={(r) => r.key} label={t(tab === 'systems' ? 'inst.tab.systems' : 'inst.tab.categories')} className="oc-groups"
          onActivate={(r) => { setSystem(tab === 'systems' ? r.key : '*'); setCategory(tab === 'categories' ? r.key : '*'); setTab('cables'); }} empty={<div className="ou-empty"><b>{t('noCables')}</b></div>} />
      ) : (
        <>
          <div className="oc-bar">
            <Search value={q} set={setQ} label={t('searchProgress')} />
            <select className="ou-select" aria-label={t('inst.show')} value={show} onChange={(e) => setShow(e.target.value)}>
              <option value="">{t('inst.all')}</option><option value="todo">{t('inst.todo')}</option>
              {STEPS.map((s) => <option key={s} value={s}>{t(`inst.todo.${s}` as Key)}</option>)}
              <option value="diff">{t('inst.diff')}</option>
            </select>
            <select className="ou-select" aria-label={t('col.system')} value={system} onChange={(e) => setSystem(e.target.value)}>
              <option value="*">{t('inst.allSystems')}</option>{data.systems.map((g) => <option key={g.key} value={g.key}>{g.key || t('inst.noSystem')}</option>)}
            </select>
            <select className="ou-select" aria-label={t('col.category')} value={category} onChange={(e) => setCategory(e.target.value)}>
              <option value="*">{t('inst.allCategories')}</option>{data.categories.map((g) => <option key={g.key} value={g.key}>{g.key}</option>)}
            </select>
          </div>
          <div className="oc-bar">
            <select className="ou-select" aria-label={t('inst.step')} value={step} onChange={(e) => setStep(e.target.value as StepKind)}>{STEPS.map((s) => <option key={s} value={s}>{t(`step.${s}` as Key)}</option>)}</select>
            <DateField label={t('inst.date')} value={date} onCommit={setDate} placeholder={t('inst.dateHint')} invalid={t('inst.badDate')} locale={locale} live />
            <button className="ou-btn" onClick={today}>{t('inst.today')}</button>
            <input className="ou-input oc-w-name" aria-label={t('inst.by')} placeholder={t('inst.by')} value={by} maxLength={80} onChange={(e) => setBy(e.target.value)} />
            <button className="ou-btn ou-primary" disabled={!open.length} onClick={mark}>{t('inst.mark', { n: num(open.length) })}</button>
          </div>
          <DataTable<ProgressRow> key="cables" rows={rows} cols={cols} rowKey={(r) => r.cable} label={t('view.progress')} className="oc-progress" selected={c.sel?.kind === 'cable' ? c.sel.id : null} invalidNumber={t('invalidNumber')}
            onSelect={(r) => c.setSel({ kind: 'cable', id: r.cable })}
            onContextMenu={(r, e) => setMenu({ x: e.clientX, y: e.clientY, items: STEPS.map((k, i) => ({
              label: t(r.steps[i] ? 'inst.openOne' : 'inst.markOne', { s: t(`step.${k}` as Key) }), run: () => { if (r.steps[i]) clear(snap.project.cables.find((x) => x.id === r.cable)!, k); else void c.run(api.setStep([r.cable], k, true, date, by)); },
            })) })}
            empty={<div className="ou-empty"><b>{t('inst.none')}</b></div>} />
        </>
      )}
      <p className="oc-note">{t('inst.note')}</p>
      <ContextMenu menu={menu} close={() => setMenu(null)} />
    </>
  );
}

export function StepRows({ cab }: { cab: Cable }) {
  const c = useApp();
  const { t, locale, num } = c;
  const clear = useClearStep();
  const steps = stepsOf(cab);
  const r = c.ix.routes.get(cab.id);
  const planned = r && (r.state === 'routed' || r.state === 'locked') ? r.length_m : null;
  const actual = cab.status === 'planned' ? null : cab.install?.length_m ?? null;
  return (
    <>
      {STEPS.map((k, i) => {
        const s = steps[i];
        const label = t(`step.${k}` as Key);
        const set = (date: string, by: string) => void c.run(api.setStep([cab.id], k, true, date, by));
        return [
          <span key={`${k}k`} className="ou-key" title={label}><label className="ou-check oc-stepcheck"><input type="checkbox" checked={!!s} onChange={() => { if (s) clear(cab, k); else set('', ''); }} data-step={k} /><span className="ou-trunc">{label}</span></label></span>,
          <span key={`${k}v`} className="ou-val oc-stepval">
            {s ? (
              <>
                <DateField label={t('inst.dateOf', { s: label })} value={s.date ?? ''} onCommit={(v) => set(v, s.by ?? '')} placeholder={t('inst.dateHint')} invalid={t('inst.badDate')} locale={locale} />
                <TextField label={t('inst.byOf', { s: label })} value={s.by ?? ''} onCommit={(v) => set(s.date ?? '', v)} placeholder={t('inst.by')} />
              </>
            ) : <span className="oc-muted">–</span>}
          </span>,
        ];
      })}
      <span className="ou-key" title={t('inst.actual')}>{t('inst.actual')}</span>
      <span className="ou-val">{cab.status === 'planned' ? <span className="oc-muted ou-trunc" title={t('inst.needPulled')}>{t('inst.needPulled')}</span>
        : <NumField label={t('inst.actual')} value={actual} unit="m" allowEmpty invalid={t('invalidNumber')} onCommit={(v) => void c.run(api.setActual(cab.id, v))} />}</span>
      {actual != null && planned != null && <><span className="ou-key">{t('inst.diffLabel')}</span><span className="ou-val"><span className="oc-r" data-testid="length-diff">{actual > planned ? '+' : ''}{num(actual - planned, 2)} m</span></span></>}
    </>
  );
}

const SHEET: Sheet = {
  page_width_mm: 210, page_height_mm: 297, cols: 3, rows: 10, top_mm: 12, right_mm: 6, bottom_mm: 12, left_mm: 6, gap_x_mm: 0, gap_y_mm: 0,
  start: 1, order: 'cable', qr: true, frame: false, system: null, status: null,
};

export function loadSheet(raw: string | null): Sheet {
  try {
    const v = JSON.parse(raw ?? '{}') as Record<string, unknown>;
    const out: Record<string, unknown> = { ...SHEET };
    for (const k of Object.keys(SHEET)) if (k !== 'system' && k !== 'status' && typeof v?.[k] === typeof out[k]) out[k] = v[k];
    if (out.order !== 'walk') out.order = 'cable';
    return out as unknown as Sheet;
  } catch { return { ...SHEET }; }
}

type NumKey = { [K in keyof Sheet]: Sheet[K] extends number ? K : never }[keyof Sheet];
const FIELDS: [NumKey, Key, string][] = [
  ['page_width_mm', 'lab.pageW', 'mm'], ['page_height_mm', 'lab.pageH', 'mm'], ['cols', 'lab.cols', ''], ['rows', 'lab.rows', ''],
  ['top_mm', 'lab.top', 'mm'], ['bottom_mm', 'lab.bottom', 'mm'], ['left_mm', 'lab.left', 'mm'], ['right_mm', 'lab.right', 'mm'], ['gap_x_mm', 'lab.gapX', 'mm'], ['gap_y_mm', 'lab.gapY', 'mm'],
  ['start', 'lab.start', ''],
];
const PT = 25.4 / 72;

function SheetPreview({ s, v, onStart }: { s: Sheet; v: LabelPreview; onStart: (n: number) => void }) {
  const { t } = useApp();
  const pad = Math.min(1.5, v.height_mm * 0.08);
  const cells: ReactNode[] = [];
  const total = Math.min(s.cols * s.rows, 1000);
  for (let i = 0; i < total; i++) {
    const l = v.first[i - s.start + 1];
    const x = s.left_mm + (i % s.cols) * (v.width_mm + s.gap_x_mm);
    const y = s.top_mm + Math.floor(i / s.cols) * (v.height_mm + s.gap_y_mm);
    let line = pad + v.tag_pt * PT * 1.15;
    cells.push(
      <svg key={i} x={x} y={y} width={v.width_mm} height={v.height_mm} className={`oc-label${l ? '' : ' oc-label-free'}`} data-label={i + 1} onClick={() => onStart(i + 1)}>
        <rect width={v.width_mm} height={v.height_mm} />
        {l && (
          <>
            <text x={pad} y={pad + v.tag_pt * PT * 0.85} fontSize={v.tag_pt * PT} fontWeight="700">{l.tag}</text>
            {l.lines.map((k, j) => { line += j ? v.small_pt * PT * 1.2 : v.small_pt * PT; return <text key={j} x={pad} y={line} fontSize={v.small_pt * PT} fontWeight={k.bold ? 700 : 400}>{k.text}</text>; })}
            {v.qr_mm > 0 && <><rect className="oc-label-bg" x={v.width_mm - pad - v.qr_mm} y={0.3} width={v.qr_mm + pad - 0.3} height={v.height_mm - 0.6} /><g transform={`translate(${v.width_mm - pad - v.qr_mm * 0.88} ${(v.height_mm - v.qr_mm) / 2 + v.qr_mm * 0.12}) scale(${(v.qr_mm * 0.76) / 7})`}><path className="oc-label-qr" d="M0 0h3v3h-3zM4 0h3v3h-3zM0 4h3v3h-3zM4 4h1v1h-1zM6 4h1v1h-1zM5 5h1v1h-1zM4 6h1v1h-1zM6 6h1v1h-1z" /></g></>}
          </>
        )}
      </svg>,
    );
  }
  return (
    <svg className="oc-sheet" viewBox={`0 0 ${s.page_width_mm} ${s.page_height_mm}`} role="img" aria-label={t('lab.preview')}>
      <rect className="oc-paper" width={s.page_width_mm} height={s.page_height_mm} />{cells}
    </svg>
  );
}

export function LabelsView() {
  const c = useApp();
  const { t, snap, num, lang } = c;
  const [s, setS] = useState<Sheet>(() => loadSheet(localStorage.getItem('opencable.labels')));
  const [view, setView] = useState<{ v: LabelPreview; s: Sheet } | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const systems = useMemo(() => [...new Set(snap.project.cables.map((x) => x.system))].sort(naturalCmp), [snap.project.cables]);
  useEffect(() => {
    localStorage.setItem('opencable.labels', JSON.stringify(s));
    let live = true;
    const h = setTimeout(() => {
      api.labels(s, lang).then((v) => { if (live) { setView({ v, s }); setErr(null); } }, (e) => { if (live) setErr(c.tErr(e)); });
    }, 150);
    return () => { live = false; clearTimeout(h); };
  }, [s, lang, snap.revision]);
  const set = (patch: Partial<Sheet>) => setS((x) => ({ ...x, ...patch }));
  const n = view?.v.labels ?? 0;
  const whole = new Set<NumKey>(['cols', 'rows', 'start']);
  const ask = (kind: 'pdf_labels' | 'csv_labels') => c.openExport({ kinds: [kind], sheet: s });
  return (
    <>
      <Head title={t('view.labels')} sub={t('labelsSub', { n: num(n), p: num(view?.v.pages ?? 0) })}>
        <button className="ou-btn" disabled={!!err || !n} title={t('lab.csv')} onClick={() => ask('csv_labels')}>CSV</button>
        <button className="ou-btn ou-primary" disabled={!!err || !n} title={t('lab.pdf')} onClick={() => ask('pdf_labels')}>PDF</button>
      </Head>
      <div className="ou-panel-body oc-labels">
        <div className="oc-labelform">
          <h3>{t('lab.content')}</h3>
          <label className="oc-lf"><span>{t('col.system')}</span><select className="ou-select" aria-label={t('col.system')} value={s.system ?? '*'} onChange={(e) => set({ system: e.target.value === '*' ? null : e.target.value })}>
            <option value="*">{t('inst.allSystems')}</option>{systems.map((x) => <option key={x} value={x}>{x || t('inst.noSystem')}</option>)}</select></label>
          <label className="oc-lf"><span>{t('col.status')}</span><select className="ou-select" aria-label={t('col.status')} value={s.status ?? ''} onChange={(e) => set({ status: (e.target.value || null) as Sheet['status'] })}>
            <option value="">{t('allStatuses')}</option>{STATUSES.map((x) => <option key={x} value={x}>{t(`status.${x}` as Key)}</option>)}</select></label>
          <label className="oc-lf"><span>{t('lab.order')}</span><select className="ou-select" aria-label={t('lab.order')} value={s.order} onChange={(e) => set({ order: e.target.value as Sheet['order'] })}>
            <option value="cable">{t('lab.order.cable')}</option><option value="walk">{t('lab.order.walk')}</option></select></label>
          {s.order === 'walk' && <p className="oc-note-inline">{t('lab.walkHint')}</p>}
          <label className="ou-check"><input type="checkbox" checked={s.qr} onChange={(e) => set({ qr: e.target.checked })} data-testid="label-qr" />{t('lab.qr')}</label>
          <label className="ou-check"><input type="checkbox" checked={s.frame} onChange={(e) => set({ frame: e.target.checked })} />{t('lab.frame')}</label>
          <h3>{t('lab.sheet')}</h3>
          {FIELDS.map(([k, l, unit]) => (
            <div className="oc-lf" key={k}><span>{t(l)}</span><span className="oc-form-val"><NumField label={t(l)} value={s[k]} unit={unit} invalid={t('invalidNumber')} onCommit={(v) => set({ [k]: whole.has(k) ? Math.min(Math.max(0, Math.round(v ?? 0)), 1e6) : v ?? 0 })} /></span></div>
          ))}
          <div className="oc-actions"><button className="ou-btn oc-small" onClick={() => setS({ ...SHEET })}>{t('reset')}</button></div>
        </div>
        <div className="oc-labelprev">
          {err ? <p className="ou-inline-msg ou-error" role="alert">{err}</p> : view && (
            <>
              <p className="oc-note-inline">{n ? `${t('lab.size', { w: num(view.v.width_mm, 1), h: num(view.v.height_mm, 1) })} · ${t('lab.startHint')}` : t('lab.none')}</p>
              <SheetPreview s={view.s} v={view.v} onStart={(x) => set({ start: x })} />
              <p className="oc-note-inline">{t('lab.printHint')}</p>
            </>
          )}
        </div>
      </div>
    </>
  );
}

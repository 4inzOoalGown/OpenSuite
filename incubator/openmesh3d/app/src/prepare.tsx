import { useEffect, useState } from 'react';
import type { ArrangeResult, MaterialOpts, MaterialResult, ObjectSummary, PinOpts, SplitPlan, SplitResult, V3 } from './api';
import { centredSection, fmtCount, fmtNumber, fmtV3, fmtValue, sectionNormal, sectionRange, unitAbbr, type SectionAxis, type SectionState } from './model';
import { NumField, type C } from './panels';
import { Icon } from './ui';

export const DEFAULT_PINS: PinOpts = { count: 2, diameter_mm: 5, length_mm: 8, clearance_mm: 0.2 };
export const DEFAULT_MATERIAL: MaterialOpts = { kind: 'pla', density: 1.24, infill_percent: 15, wall_mm: 1.2 };
const DENSITY: Record<string, number> = { pla: 1.24, petg: 1.27, abs: 1.04, tpu: 1.21 };

export function PlaneFields({ c, o, section, setSection }: { c: C; o: ObjectSummary; section: SectionState; setSection: (s: SectionState) => void }) {
  const { t, locale } = c;
  const [lo, hi] = o.bbox ? sectionRange(section, o.bbox) : [0, 1];
  const centred = (s: SectionState) => setSection(o.bbox ? centredSection(s, o.bbox) : s);
  return (
    <>
      <label>{t('axis')}</label>
      <select className="ou-select" aria-label={t('axis')} value={section.axis} onChange={(e) => centred({ ...section, axis: e.target.value as SectionAxis })} data-testid="section-axis">
        <option value="x">X</option><option value="y">Y</option><option value="z">Z</option><option value="free">{t('axisFree')}</option>
      </select>
      {section.axis === 'free' && (
        <>
          <label>{t('direction')}</label>
          <span className="om-col3">{[0, 1, 2].map((i) => <NumField key={i} label={`${t('direction')} ${'XYZ'[i]}`} locale={locale} value={section.normal[i]} step={0.1} testid={`section-n${'xyz'[i]}`}
            onChange={(v) => centred({ ...section, normal: section.normal.map((x, k) => (k === i ? v : x)) as V3 })} />)}</span>
        </>
      )}
      <label>{t('position')}</label>
      <span className="om-col">
        <input type="range" aria-label={t('position')} min={lo} max={hi} step={(hi - lo) / 200 || 0.01} value={section.pos} onChange={(e) => setSection({ ...section, pos: Number(e.target.value) })} />
        <NumField label={t('position')} locale={locale} value={section.pos} onChange={(v) => setSection({ ...section, pos: v })} unit={unitAbbr(o.unit)} testid="section-pos" />
      </span>
    </>
  );
}

export function SplitPanel({ c, o, busy, section, setSection, pins, setPins, usePins, setUsePins, build, plan, onPlan, onSplit, onFit, result }: {
  c: C; o: ObjectSummary; busy: boolean; section: SectionState; setSection: (s: SectionState) => void; pins: PinOpts; setPins: (p: PinOpts) => void; usePins: boolean; setUsePins: (on: boolean) => void;
  build: V3; plan: SplitPlan | null; onPlan: () => void; onSplit: () => void; onFit: () => void; result: SplitResult | null;
}) {
  const { t, locale } = c;
  const parts = plan ? plan.parts[0] * plan.parts[1] * plan.parts[2] : 0;
  return (
    <div className="om-section" data-testid="split">
      <div className="om-actions"><h4>{t('split')}</h4><span className="ou-grow" />
        <label className="ou-check"><input type="checkbox" checked={section.on} onChange={(e) => setSection({ ...section, on: e.target.checked })} data-testid="split-plane-on" />{t('splitPlane')}</label></div>
      <p className="om-hint">{t('splitHint')}</p>
      <div className="om-form">
        {section.on && <PlaneFields c={c} o={o} section={section} setSection={setSection} />}
        <label className="ou-check om-wide"><input type="checkbox" checked={usePins} onChange={(e) => setUsePins(e.target.checked)} data-testid="split-pins" />{t('pins')}</label>
        {usePins && (
          <>
            <label>{t('pinCount')}</label><NumField label={t('pinCount')} locale={locale} value={pins.count} min={1} max={20} int onChange={(v) => setPins({ ...pins, count: v })} testid="pin-count" />
            <label>{t('pinDiameter')}</label><NumField label={t('pinDiameter')} locale={locale} value={pins.diameter_mm} min={0.1} max={1000} onChange={(v) => setPins({ ...pins, diameter_mm: v })} unit="mm" testid="pin-diameter" />
            <label>{t('pinLength')}</label><NumField label={t('pinLength')} locale={locale} value={pins.length_mm} min={0.1} max={1000} onChange={(v) => setPins({ ...pins, length_mm: v })} unit="mm" testid="pin-length" />
            <label>{t('pinClearance')}</label><NumField label={t('pinClearance')} locale={locale} value={pins.clearance_mm} min={0} max={10} onChange={(v) => setPins({ ...pins, clearance_mm: v })} unit="mm" testid="pin-clearance" />
          </>
        )}
      </div>
      <div className="om-actions">
        <button className="ou-btn" disabled={busy} onClick={onPlan} data-testid="split-plan">{t('splitFit')}</button>
        <span className="ou-grow" />
        <button className="ou-btn ou-primary" disabled={busy || !section.on || !sectionNormal(section)} onClick={onSplit} data-testid="run-split">{t('splitRun')}</button>
      </div>
      {plan && (
        <div className="om-change" data-testid="split-plan-result">
          <div>{t('planSize', { s: fmtV3(plan.size_mm, locale), b: fmtV3(build, locale) })}</div>
          {plan.cuts.length === 0 ? <b>{t('planFits')}</b> : (
            <>
              <b>{t('planCuts', { n: fmtCount(parts, locale), c: plan.cuts.length })}</b>
              <div className="om-actions">{plan.cuts.map((x, i) => (
                <button key={i} className="ou-btn om-small" title={t('planShow')} onClick={() => setSection({ ...section, on: true, axis: (['x', 'y', 'z'] as const)[x.axis], pos: x.at })}>{'XYZ'[x.axis]} {fmtValue(x.at, locale)}</button>
              ))}</div>
              <div className="om-actions"><span className="ou-grow" /><button className="ou-btn ou-primary" disabled={busy} onClick={onFit} data-testid="run-split-fit">{t('planRun', { n: fmtCount(parts, locale) })}</button></div>
            </>
          )}
        </div>
      )}
      {result && result.created.includes(o.id) && (
        <div className="om-change" data-testid="split-result">
          <div>{splitText(c, result)}</div>
          {result.pins && result.pins.placed < result.pins.wanted && <div className="om-note"><Icon name="alert" />{t('pinsFewer', { a: result.pins.placed, b: result.pins.wanted })}</div>}
        </div>
      )}
    </div>
  );
}

export function splitText({ t, locale }: C, r: SplitResult) {
  const dev = r.volume ? (100 * Math.abs(r.parts_volume - r.volume)) / r.volume : 0;
  return `${t('splitDone', { n: r.created.length, d: dev < 1e-6 ? '< 0.000001' : fmtNumber(dev, locale, 0, 6) })}${r.pins ? ` ${t('pinsDone', { n: r.pins.placed })}` : ''}`;
}

export function ArrangePanel({ c, objects, busy, result, onRun }: {
  c: C; objects: ObjectSummary[]; busy: boolean; result: ArrangeResult | null; onRun: (items: { id: number; copies: number }[], gap: number, turn: boolean) => Promise<boolean>;
}) {
  const { t, locale } = c;
  const [copies, setCopies] = useState<Record<number, number>>({});
  const [gap, setGap] = useState(5);
  const [turn, setTurn] = useState(true);
  const items = objects.map((o) => ({ id: o.id, copies: copies[o.id] ?? 1 }));
  return (
    <div className="om-section" data-testid="arrange">
      <h4>{t('arrange')}</h4>
      <p className="om-hint">{t('arrangeHint')}</p>
      {objects.length === 0 ? <div className="om-dim">{t('noVisible')}</div> : (
        <div className="om-scrollbox">
          <table className="ou-table ou-dense om-tight om-copies">
            <thead><tr><th>{t('col.object')}</th><th className="ou-num">{t('copies')}</th></tr></thead>
            <tbody>{objects.map((o) => (
              <tr key={o.id}><td title={o.name}>{o.name}</td><td><NumField label={`${t('copies')}: ${o.name}`} locale={locale} value={copies[o.id] ?? 1} min={0} max={500} int step={1} onChange={(v) => setCopies((m) => ({ ...m, [o.id]: v }))} testid={`copies-${o.id}`} /></td></tr>
            ))}</tbody>
          </table>
        </div>
      )}
      <div className="om-form"><label>{t('gap')}</label><NumField label={t('gap')} locale={locale} value={gap} min={0} max={1000} onChange={setGap} unit="mm" testid="arrange-gap" /></div>
      <div className="om-actions">
        <label className="ou-check"><input type="checkbox" checked={turn} onChange={(e) => setTurn(e.target.checked)} data-testid="arrange-turn" />{t('mayTurn')}</label>
        <span className="ou-grow" />
        <button className="ou-btn ou-primary" disabled={busy || !items.some((i) => i.copies > 0)} onClick={() => void onRun(items, gap, turn).then((ok) => { if (ok) setCopies({}); })} data-testid="run-arrange">{t('arrangeRun')}</button>
      </div>
      {result && (
        <div className={`ou-inline-msg ou-${result.left_out.length ? 'warn' : 'ok'} om-block`} data-testid="arrange-result">
          <b>{t('arrangeDone', { a: fmtCount(result.placed, locale), b: fmtCount(result.wanted, locale) })}</b>
          {result.left_out.length > 0 && <ul className="om-ul">{result.left_out.map((x) => <li key={x.id}>{t(x.reason === 'too_large' ? 'leftTooLarge' : 'leftNoRoom', { n: x.name, m: fmtCount(x.missing, locale), c: fmtCount(x.copies, locale) })}</li>)}</ul>}
          {result.left_out.some((x) => x.missing === x.copies) && <div>{t('leftBeside')}</div>}
        </div>
      )}
    </div>
  );
}

export function MaterialPanel({ c, objects, opts, setOpts, load }: { c: C; objects: ObjectSummary[]; opts: MaterialOpts; setOpts: (m: MaterialOpts) => void; load: (ids: number[], o: MaterialOpts) => Promise<MaterialResult> }) {
  const { t, locale } = c;
  const [res, setRes] = useState<MaterialResult | null>(null);
  const key = objects.map((o) => `${o.id}:${o.rev}:${o.unit}:${o.name}`).join('|');
  useEffect(() => {
    let live = true;
    const h = window.setTimeout(() => {
      void load(objects.map((o) => o.id), opts).then((r) => { if (live) setRes(r); }, () => { if (live) setRes(null); });
    }, 250);
    return () => { live = false; window.clearTimeout(h); };
  }, [key, opts]);
  const num = (v: number | null) => (v === null ? '–' : fmtNumber(v, locale, 1, v < 10 ? 2 : 1));
  const sum = (k: 'volume_cm3' | 'solid_g' | 'printed_g') => (res?.items ?? []).reduce((s, i) => s + (i.estimate[k] ?? 0), 0);
  const open = res?.items.filter((i) => i.estimate.volume_cm3 === null).length ?? 0;
  return (
    <div className="om-section" data-testid="material">
      <h4>{t('material')}</h4>
      <p className="om-hint">{t('materialHint')}</p>
      <div className="om-form">
        <label>{t('materialKind')}</label>
        <select className="ou-select" aria-label={t('materialKind')} value={opts.kind} onChange={(e) => setOpts({ ...opts, kind: e.target.value, density: DENSITY[e.target.value] ?? opts.density })} data-testid="mat-kind">
          {Object.keys(DENSITY).map((k) => <option key={k} value={k}>{k.toUpperCase()} ({fmtNumber(DENSITY[k], locale, 2)} g/cm³)</option>)}
          <option value="own">{t('materialOwn')}</option>
        </select>
        {opts.kind === 'own' && <><label>{t('density')}</label><NumField label={t('density')} locale={locale} value={opts.density} min={0.01} max={30} onChange={(v) => setOpts({ ...opts, density: v })} unit="g/cm³" testid="mat-density" /></>}
        <label>{t('infill')}</label><NumField label={t('infill')} locale={locale} value={opts.infill_percent} min={0} max={100} onChange={(v) => setOpts({ ...opts, infill_percent: v })} unit="%" testid="mat-infill" />
        <label>{t('shellWall')}</label><NumField label={t('shellWall')} locale={locale} value={opts.wall_mm} min={0} max={100} onChange={(v) => setOpts({ ...opts, wall_mm: v })} unit="mm" testid="mat-wall" />
      </div>
      {res && res.items.length > 0 && (
        <table className="ou-table ou-dense om-tight om-mat" data-testid="mat-table">
          <thead><tr><th>{t('col.object')}</th><th className="ou-num">cm³</th><th className="ou-num">{t('solidG')}</th><th className="ou-num">{t('printedG')}</th></tr></thead>
          <tbody>
            {res.items.slice(0, 30).map((i) => <tr key={i.id}><td title={i.name}>{i.name}</td><td className="ou-num">{num(i.estimate.volume_cm3)}</td><td className="ou-num">{num(i.estimate.solid_g)}</td><td className="ou-num">{num(i.estimate.printed_g)}</td></tr>)}
            {res.items.length > 30 && <tr><td colSpan={4} className="om-dim">{t('moreRows', { n: fmtCount(res.items.length - 30, locale) })}</td></tr>}
          </tbody>
          <tfoot><tr data-testid="mat-total"><th>{t('total')}</th><th className="ou-num">{num(sum('volume_cm3'))}</th><th className="ou-num">{num(sum('solid_g'))}</th><th className="ou-num">≈ {num(sum('printed_g'))}</th></tr></tfoot>
        </table>
      )}
      {open > 0 && <div className="om-note"><Icon name="alert" />{t('materialOpen', { n: open })}</div>}
    </div>
  );
}

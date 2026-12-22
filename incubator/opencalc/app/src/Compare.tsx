import { useEffect, useRef, useState } from 'react';
import { api, type CalcDef, type CmpRow, type Compared, type FieldVal, type InputDef, type InputVal, type Lang } from './api';
import type { Key } from './i18n';
import { isActive, variantName, type CmpDraft, type Form } from './model';
import { M } from './Result';
import { Icon } from './ui';

type Tr = (k: Key, v?: Record<string, string | number>) => string;

export function ComparePane({ def, cmp, form, set, lang, digits, limits, listMin, listMax, t, fail, save, reset }: {
  def: CalcDef; cmp: CmpDraft; form: Form; set: (c: CmpDraft) => void; lang: Lang; digits: number; limits: { min: number; max: number }; listMin: number; listMax: number; t: Tr;
  fail: (e: unknown) => void; save: () => void; reset: () => void;
}) {
  const [r, setR] = useState<Compared | null>(null);
  const seq = useRef(0);
  const request = JSON.stringify([cmp.calc, cmp.mode, cmp.variants.map((v) => v.values), lang, digits]);
  useEffect(() => {
    const n = ++seq.current;
    const h = setTimeout(() => {
      api.compare({ calc: cmp.calc, mode: cmp.mode, variants: cmp.variants.map((v) => ({ name: v.name, inputs: v.values })), lang, digits })
        .then((x) => { if (n === seq.current) setR(x); }, (e) => { if (n === seq.current) fail(e); });
    }, 120);
    return () => clearTimeout(h);
  }, [request, fail]);
  const n = cmp.variants.length;
  const res = r && r.calc === cmp.calc && r.mode === cmp.mode && r.variants.length === n ? r : null;
  const full = n >= limits.max;
  const setVal = (v: number, key: string, val: InputVal) => set({ ...cmp, variants: cmp.variants.map((x, i) => (i === v ? { ...x, values: { ...x.values, [key]: val } } : x)) });
  const add = (values: Form['values']) => set({ ...cmp, variants: [...cmp.variants, { name: variantName(cmp.variants.map((x) => x.name), (k) => t('variantN', { n: k })), values: structuredClone(values) }] });
  const rowOf = (key: string) => res?.inputs.find((x) => x.key === key);
  const errOf = (v: number, key: string, index?: number) => res?.variants[v].errors.find((e) => e.key === key && e.code === 'invalid' && (e.index ?? undefined) === index)?.message;
  const label = (sym: string, text: string, differs?: boolean) => (
    <td className="oc-cmp-label">{sym && <M s={sym} className="oc-sym" />}{text}{differs && <span className="ou-sr-only"> ({t('differs')})</span>}</td>
  );
  const field = (v: number, i: InputDef, key: string, val: FieldVal, change: (x: FieldVal) => void, err?: string, remove?: () => void) => (
    <div className="oc-cmp-cell" title={err ?? ''}>
      <input className="ou-input oc-num" data-cell={`${v}.${key}`} inputMode="decimal" spellCheck={false} autoComplete="off" aria-label={`${cmp.variants[v].name}: ${i.label}`} aria-invalid={!!err}
        placeholder={i.kind === 'list' ? '' : i.example} value={val.value} onChange={(e) => change({ ...val, value: e.target.value })} />
      {i.units.length > 1
        ? <select className="ou-select oc-unit" aria-label={`${cmp.variants[v].name}: ${t('unit')} ${i.sym}`} value={val.unit} onChange={(e) => change({ ...val, unit: e.target.value })}>{i.units.map((u) => <option key={u}>{u}</option>)}</select>
        : i.units[0] && <span className="oc-unit-fixed">{i.units[0]}</span>}
      {remove && <button type="button" className="ou-icon-btn oc-row-btn" aria-label={t('removeValue', { n: key.split('.')[1] ? Number(key.split('.')[1]) + 1 : 1 })} onClick={remove}><Icon name="x" /></button>}
    </div>
  );
  const inputs = def.inputs.flatMap((i) => {
    const active = cmp.variants.map((v) => isActive(i, cmp.mode, v.values));
    if (!active.some(Boolean)) return [];
    if (i.kind !== 'list') {
      const row = rowOf(i.key);
      return [(
        <tr key={i.key} data-row={i.key}>
          {label(i.sym, i.label, row?.differs)}
          {cmp.variants.map((x, v) => (
            <td key={v} className={active[v] && row?.cells[v]?.differs ? 'oc-differs' : ''}>
              {!active[v] ? '–' : i.kind === 'choice' ? (
                <div className="oc-cmp-cell">
                  <select className="ou-select" data-cell={`${v}.${i.key}`} aria-label={`${x.name}: ${i.label}`} value={x.values[i.key] as string} onChange={(e) => setVal(v, i.key, e.target.value)}>
                    {i.options.map((o) => <option key={o.id} value={o.id}>{o.label}</option>)}
                  </select>
                </div>
              ) : field(v, i, i.key, (x.values[i.key] as FieldVal) ?? { value: '', unit: i.default_unit }, (f) => setVal(v, i.key, f), errOf(v, i.key))}
            </td>
          ))}
        </tr>
      )];
    }
    const lists = cmp.variants.map((x) => (x.values[i.key] as FieldVal[]) ?? []);
    const rows = Math.min(listMax, Math.max(...lists.map((l) => l.length)) + 1);
    return Array.from({ length: rows }, (_, k) => {
      const key = `${i.key}.${k}`;
      const row = rowOf(key);
      const last = lists.every((l) => l.length <= k);
      return (
        <tr key={key} data-row={key}>
          {last ? <td className="oc-cmp-label" /> : label(`${i.sym}_${k + 1}`, i.label, row?.differs)}
          {lists.map((l, v) => (
            <td key={v} className={row?.cells[v]?.differs ? 'oc-differs' : ''}>
              {k < l.length ? field(v, i, key, l[k], (f) => setVal(v, i.key, l.map((x, j) => (j === k ? f : x))), errOf(v, i.key, k),
                k === l.length - 1 && l.length > listMin ? () => setVal(v, i.key, l.slice(0, -1)) : undefined)
                : k === l.length && (
                  <button type="button" className="ou-btn ou-ghost" onClick={() => setVal(v, i.key, [...l, { value: '', unit: l[l.length - 1]?.unit ?? i.default_unit }])}><Icon name="plus" />{t('addValue')}</button>
                )}
            </td>
          ))}
        </tr>
      );
    });
  });
  const result = (row: CmpRow) => (
    <tr key={row.key} data-result={row.key}>
      {label(row.sym, row.label, row.differs)}
      {row.cells.map((c, v) => (
        <td key={v} className={`oc-cmp-value ${c?.differs ? 'oc-differs' : ''}`}>
          {c ? <><b>{c.text}</b>{c.diff && <small>{c.diff}{c.percent && ` (${c.percent})`}</small>}</> : '–'}
        </td>
      ))}
    </tr>
  );
  const broken = res?.variants.some((v) => !v.ok);
  return (
    <div className="oc-study oc-compare">
      <div className="oc-controls">
        <label className="oc-cmp-name"><span className="ou-label">{t('name')}</span>
          <input className="ou-input oc-cmp-name oc-cmp-title" value={cmp.name} maxLength={200} placeholder={t('comparisonDefault', { name: def.title })} aria-label={t('comparisonName')} onChange={(e) => set({ ...cmp, name: e.target.value })} /></label>
        {def.modes.length > 1 && (
          <label><span className="ou-label">{t('calcKind')}</span>
            <select className="ou-select oc-cmp-mode" value={cmp.mode} onChange={(e) => set({ ...cmp, mode: e.target.value })}>{def.modes.map((m) => <option key={m.id} value={m.id}>{m.label}</option>)}</select></label>
        )}
      </div>
      <div className="oc-controls">
        <button type="button" className="ou-btn ou-primary oc-cmp-save" onClick={save}>{t('saveComparison')}</button>
        <button type="button" className="ou-btn oc-cmp-add" disabled={full} onClick={() => add(cmp.variants[n - 1].values)}><Icon name="plus" />{t('addVariant')}</button>
        <button type="button" className="ou-btn oc-cmp-current" disabled={full} onClick={() => add(form.values)}><Icon name="copy" />{t('addCurrent')}</button>
        <button type="button" className="ou-btn oc-cmp-new" onClick={reset}>{t('newComparison')}</button>
      </div>
      <p>{t('compareHint')}</p>
      <div className="oc-xscroll">
        <table className="ou-table oc-cmp" style={{ minWidth: `calc(var(--oc-cmp-label) + ${n * 172}px)` }}>
          <thead><tr>
            <th className="oc-cmp-label">{t('inputs')}</th>
            {cmp.variants.map((v, i) => (
              <th key={i}>
                <span className="oc-cmp-head">
                  <input className="ou-input" data-variant={i} aria-label={t('variantName', { n: i + 1 })} value={v.name} maxLength={200} onChange={(e) => set({ ...cmp, variants: cmp.variants.map((x, j) => (j === i ? { ...x, name: e.target.value } : x)) })} />
                  <button type="button" className="ou-icon-btn oc-row-btn" disabled={n <= limits.min} aria-label={t('removeVariant', { name: v.name })} title={t('removeVariant', { name: v.name })}
                    onClick={() => set({ ...cmp, variants: cmp.variants.filter((_, j) => j !== i) })}><Icon name="x" /></button>
                </span>
                <span className="oc-cmp-ref">{i === 0 ? t('reference') : ''}</span>
              </th>
            ))}
          </tr></thead>
          <tbody>{inputs}</tbody>
          {res && (
            <tbody className="oc-cmp-results">
              <tr className="oc-cmp-sec"><td className="oc-cmp-label">{t('resultPick')}</td><td colSpan={n} /></tr>
              {res.results.map(result)}
              {broken && (
                <tr className="oc-cmp-errors"><td className="oc-cmp-label">{t('noteCol')}</td>
                  {res.variants.map((v, i) => <td key={i} className="oc-cmp-value">{v.errors.map((e, k) => <small key={k} className={e.code === 'invalid' ? 'oc-cmp-err' : ''}>{e.message}</small>)}</td>)}
                </tr>
              )}
            </tbody>
          )}
        </table>
      </div>
      {res && res.formulas.length > 0 && <section className="oc-sec"><h3>{t('formulas')}</h3><ul className="oc-math-list">{res.formulas.map((f) => <li key={f}><M s={f} /></li>)}</ul></section>}
      {res && res.results.length > 0 && <p>{res.precision_note}</p>}
      <label className="ou-field"><span className="ou-label">{t('notes')}</span>
        <textarea className="ou-textarea oc-notes oc-cmp-notes" rows={3} value={cmp.notes} placeholder={t('comparisonNotes')} onChange={(e) => set({ ...cmp, notes: e.target.value })} /></label>
    </div>
  );
}

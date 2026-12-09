import type { CalcDef, FieldVal, InputDef } from './api';
import type { Key } from './i18n';
import { activeInputs, type FieldMsgs, type Form } from './model';
import { M } from './Result';
import { Icon } from './ui';

type Tr = (k: Key, v?: Record<string, string | number>) => string;

function UnitPick({ i, value, onChange, label }: { i: InputDef; value: string; onChange: (u: string) => void; label: string }) {
  if (i.units.length <= 1) return <span className="oc-unit-fixed">{i.units[0] || '–'}</span>;
  return (
    <select className="ou-select oc-unit" aria-label={label} value={value} onChange={(e) => onChange(e.target.value)}>
      {i.units.map((u) => <option key={u} value={u}>{u}</option>)}
    </select>
  );
}

export function InputForm({ def, form, set, errs, t, listMax, listMin }: {
  def: CalcDef;
  form: Form;
  set: (f: (x: Form) => Form) => void;
  errs: FieldMsgs;
  t: Tr;
  listMin: number;
  listMax: number;
}) {
  const active = activeInputs(def, form.mode, form.values);
  const setVal = (key: string, v: Form['values'][string]) => set((f) => ({ ...f, values: { ...f.values, [key]: v } }));
  return (
    <div className="oc-form-body">
      <header className="oc-form-head">
        <h2>{def.title}</h2>
        <p>{def.desc}</p>
      </header>
      {def.modes.length > 1 && (
        <div className="oc-modes" role="radiogroup" aria-label={t('variant')}>
          {def.modes.map((m) => (
            <button key={m.id} type="button" role="radio" aria-checked={form.mode === m.id} className={form.mode === m.id ? 'oc-mode-on' : ''}
              onClick={() => set((f) => ({ ...f, mode: m.id }))}>{m.label}</button>
          ))}
        </div>
      )}
      <div className="ou-props oc-inputs" role="group" aria-label={t('inputs')}>
        <div className="ou-group">{t('inputs')}</div>
        {active.map((i) => {
          if (i.kind === 'choice') {
            return [
              <label key={`${i.key}-k`} className="ou-key" htmlFor={`in-${i.key}`}>{i.label}</label>,
              <div key={`${i.key}-v`} className="ou-val">
                <select id={`in-${i.key}`} className="ou-select" data-key={i.key} value={form.values[i.key] as string} onChange={(e) => setVal(i.key, e.target.value)}>
                  {i.options.map((o) => <option key={o.id} value={o.id}>{o.label}</option>)}
                </select>
              </div>,
            ];
          }
          if (i.kind === 'list') {
            const items = (form.values[i.key] as FieldVal[]) ?? [];
            return [
              ...items.flatMap((it, n) => [
                <label key={`${i.key}-${n}-k`} className="ou-key" htmlFor={`in-${i.key}-${n}`}><M s={`${i.sym}_${n + 1}`} className="oc-sym" /><span className="oc-key-label">{i.label}</span></label>,
                <div key={`${i.key}-${n}-v`} className="ou-val" title={errs.items[i.key]?.[n] ?? ''}>
                  <input id={`in-${i.key}-${n}`} className="ou-input oc-num" data-key={`${i.key}.${n}`} inputMode="decimal" spellCheck={false} autoComplete="off"
                    aria-invalid={!!errs.items[i.key]?.[n]} placeholder={['100', '220', '330'][n] ?? ''} value={it.value}
                    onChange={(e) => setVal(i.key, items.map((x, j) => (j === n ? { ...x, value: e.target.value } : x)))} />
                  <UnitPick i={i} value={it.unit} label={`${t('unit')} ${i.sym}${n + 1}`} onChange={(u) => setVal(i.key, items.map((x, j) => (j === n ? { ...x, unit: u } : x)))} />
                  <button type="button" className="ou-icon-btn oc-row-btn" aria-label={t('removeValue', { n: n + 1 })} title={t('removeValue', { n: n + 1 })}
                    disabled={items.length <= listMin} onClick={() => setVal(i.key, items.filter((_, j) => j !== n))}><Icon name="x" /></button>
                </div>,
              ]),
              <div key={`${i.key}-add`} className="oc-add-row">
                <button type="button" className="ou-btn ou-ghost" disabled={items.length >= listMax}
                  onClick={() => setVal(i.key, [...items, { value: '', unit: items[items.length - 1]?.unit ?? i.default_unit }])}><Icon name="plus" />{t('addValue')}</button>
              </div>,
            ];
          }
          const v = form.values[i.key] as FieldVal;
          const err = errs.field[i.key];
          return [
            <label key={`${i.key}-k`} className="ou-key" htmlFor={`in-${i.key}`} title={i.label}><M s={i.sym} className="oc-sym" /><span className="oc-key-label">{i.label}</span></label>,
            <div key={`${i.key}-v`} className="ou-val" title={err ?? ''}>
              <input id={`in-${i.key}`} className="ou-input oc-num" data-key={i.key} inputMode="decimal" spellCheck={false} autoComplete="off"
                aria-invalid={!!err} placeholder={i.example} value={v?.value ?? ''}
                onChange={(e) => setVal(i.key, { ...v, value: e.target.value })} />
              <UnitPick i={i} value={v?.unit ?? i.default_unit} label={`${t('unit')} ${i.sym}`} onChange={(u) => setVal(i.key, { ...v, unit: u })} />
            </div>,
          ];
        })}
      </div>
      {errs.invalid.length > 0 && (
        <ul className="oc-field-errors" aria-live="polite">{errs.invalid.map((m, n) => <li key={n}><Icon name="alert" />{m}</li>)}</ul>
      )}
      <div className="oc-meta">
        <label className="ou-field">
          <span className="ou-label">{t('name')}</span>
          <input className="ou-input oc-name" value={form.name} placeholder={t('namePlaceholder')} maxLength={200} onChange={(e) => set((f) => ({ ...f, name: e.target.value }))} />
        </label>
        <label className="ou-field">
          <span className="ou-label">{t('notes')}</span>
          <textarea className="ou-textarea oc-notes" rows={4} value={form.notes} placeholder={t('notesPlaceholder')} onChange={(e) => set((f) => ({ ...f, notes: e.target.value }))} />
        </label>
      </div>
    </div>
  );
}

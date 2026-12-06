import { useMemo, useState } from 'react';
import { moduleSettings, setModuleSettings } from '../../suite/settings';
import { CALCS, type Calc } from './calcs';

type Saved = { active: string; values: Record<string, Record<string, any>> };

export default function CalcModule() {
  const saved = moduleSettings<Saved>('calc', { active: CALCS[0].id, values: {} });
  const [active, setActive] = useState(saved.active);
  const [values, setValues] = useState(saved.values);
  const [q, setQ] = useState('');
  const c = CALCS.find((x) => x.id === active) || CALCS[0];
  const v = { ...Object.fromEntries(c.fields.map((f) => [f.k, f.def])), ...(values[c.id] || {}) };
  const set = (k: string, val: any) => {
    const patch: Record<string, any> = { [k]: val };
    // Netz gewechselt: Nennspannung mitziehen (wie in der Toolbox)
    if (k === 'netz' && c.fields.some((f) => f.k === 'U') && val !== 'd') patch.U = val === '3' ? 400 : 230;
    const nv = { ...values, [c.id]: { ...(values[c.id] || {}), ...patch } };
    setValues(nv); setModuleSettings<Saved>('calc', { active, values: nv });
  };
  const pick = (id: string) => { setActive(id); setModuleSettings<Saved>('calc', { active: id, values }); };

  const out = useMemo(() => {
    const num: Record<string, any> = {};
    for (const f of c.fields) num[f.k] = f.opts || typeof f.def === 'string' ? v[f.k] : Number(String(v[f.k]).replace(',', '.'));
    try { return c.run(num); } catch (e: any) { return { results: [], steps: [], warn: ['Eingaben prüfen: ' + String(e?.message || e)] }; }
  }, [c, JSON.stringify(v)]);

  const groups = [...new Set(CALCS.map((x) => x.group))];
  const shown = (x: Calc) => !q || `${x.title} ${x.blurb}`.toLowerCase().includes(q.toLowerCase());
  // Felder ausblenden, die für die gewählte Variante keine Rolle spielen
  const hide = (k: string) => (c.id === 'leistung' && ((v.mode === 'ui' && k === 'P') || (v.mode === 'p' && k === 'I') || (v.netz === 'd' && (k === 'cos' || k === 'cos2'))))
    || (c.id === 'leitung' && ((v.mode === 'p' && k === 'Ib') || (v.mode === 'i' && k === 'P')))
    || (c.id === 'spannungsfall' && v.netz === 'd' && (k === 'cos' || k === 'x'))
    || (c.id === 'kurzschluss' && ((v.prot === 'x' && k === 'In') || (v.prot !== 'x' && k === 'Ia')))
    || (c.id === 'ohm' && !['a'].includes(k) && !String(v.a).includes(k))
    || (c.id === 'rohr' && ((v.art === 'rohr' && (k === 'B' || k === 'H')) || (v.art === 'kanal' && k === 'Di')));

  return (
    <div className="calc">
      <aside className="card calc-list">
        <input className="search" style={{ width: '100%' }} placeholder="Rechner suchen …" value={q} onChange={(e) => setQ(e.target.value)} />
        {groups.map((g) => CALCS.some((x) => x.group === g && shown(x)) && (
          <div key={g}>
            <h4>{g}</h4>
            {CALCS.filter((x) => x.group === g && shown(x)).map((x) => <button key={x.id} className={'item2' + (x.id === c.id ? ' on' : '')} onClick={() => pick(x.id)}><span>{x.title}</span></button>)}
          </div>
        ))}
      </aside>
      <section className="card calc-form">
        <h2>{c.title}</h2>
        <p className="muted" style={{ margin: 0 }}>{c.blurb}</p>
        <div className="calc-fields">
          {c.fields.filter((f) => !hide(f.k)).map((f) => (
            <label key={f.k} className={'fld' + (f.k === 'kabel' ? ' wide' : '')}><span>{f.label}{f.unit ? ` (${f.unit})` : ''}</span>
              {f.opts ? <select value={v[f.k]} onChange={(e) => set(f.k, e.target.value)}>{f.opts.map(([k, l]) => <option key={k} value={k}>{l}</option>)}</select>
                : f.k === 'kabel' ? <textarea rows={4} value={v[f.k]} onChange={(e) => set(f.k, e.target.value)} />
                  : <input type="number" step={f.step ?? 'any'} value={v[f.k]} onChange={(e) => set(f.k, e.target.value)} />}
              {f.hint && <small className="muted">{f.hint}</small>}
            </label>
          ))}
        </div>
        <button className="btn sm ghost" style={{ alignSelf: 'flex-start' }} onClick={() => { const nv = { ...values }; delete nv[c.id]; setValues(nv); setModuleSettings<Saved>('calc', { active, values: nv }); }}>Standardwerte</button>
      </section>
      <section className="card calc-out">
        <h3>Ergebnis</h3>
        <div className="calc-res">{out.results.map(([k, val, u]) => <div key={k}><span>{k}</span><b>{val} <small>{u}</small></b></div>)}</div>
        {out.ok?.map((w) => <p key={w} className="calc-ok">{w}</p>)}
        {out.warn?.map((w) => <p key={w} className="calc-warn">{w}</p>)}
        {out.table && <>
          <h3>Alle Querschnitte im Vergleich</h3>
          <div className="calc-table"><table className="tbl2"><thead><tr>{out.table.head.map((h) => <th key={h}>{h}</th>)}</tr></thead>
            <tbody>{out.table.rows.map((r, i) => <tr key={i} className={i === out.table!.pick ? 'pick' : r[r.length - 1] === 'passt' ? '' : 'no'}>{r.map((x, j) => <td key={j}>{x}</td>)}</tr>)}</tbody></table></div>
        </>}
        <h3>Rechenweg</h3>
        <ol className="calc-steps">{out.steps.map((s, i) => <li key={i}>{s}</li>)}</ol>
      </section>
    </div>
  );
}

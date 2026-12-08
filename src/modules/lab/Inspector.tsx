import { Fragment, useEffect, useState } from 'react';
import type { AnalysisCfg, Conn, Part, Project, Rot } from './model.ts';
import { PART, type ParamDef, type PVal } from './parts.ts';
import { OPAMPS } from './engine/models.ts';
import { isAc, isTran, netAt, nodeV, partOp, partPhasor, partState, type Sim } from './readings.ts';
import { compare, type Experiment } from './experiments.ts';
import { fmtInput, fmtNum, fmtPct, fmtSI, nearest125, parseSI } from './units.ts';

function NumField({ value, unit, min, max, onCommit, small }: { value: number; unit?: string; min?: number; max?: number; onCommit: (v: number) => void; small?: boolean }) {
  const [txt, setTxt] = useState(fmtInput(value));
  const [bad, setBad] = useState('');
  useEffect(() => { setTxt(fmtInput(value)); setBad(''); }, [value]);
  const apply = () => {
    const v = parseSI(txt);
    if (!Number.isFinite(v)) { setBad('Zahl mit Einheitenvorsatz, z. B. 4k7, 10u, 2,2M'); return; }
    if (min !== undefined && v < min) { setBad(`Mindestens ${fmtSI(min, unit || '')}`); return; }
    if (max !== undefined && v > max) { setBad(`Höchstens ${fmtSI(max, unit || '')}`); return; }
    setBad('');
    if (v !== value) onCommit(v);
  };
  return <>
    <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
      <input className={bad ? 'badval' : ''} value={txt} onChange={(e) => setTxt(e.target.value)} onBlur={apply} onKeyDown={(e) => { if (e.key === 'Enter') { apply(); (e.target as HTMLInputElement).blur(); } if (e.key === 'Escape') { setTxt(fmtInput(value)); setBad(''); } }} style={small ? { height: 28 } : undefined} />
      {unit && <span className="muted" style={{ fontSize: 13, minWidth: 22 }}>{unit}</span>}
    </div>
    {bad && <small className="bad">{bad}</small>}
  </>;
}

function ParamRow({ d, part, set }: { d: ParamDef; part: Part; set: (k: string, v: PVal, live?: boolean) => void }) {
  const v = part.p[d.k] ?? d.def;
  if (d.kind === 'bool') return <label className="chk"><input type="checkbox" checked={!!v} onChange={(e) => set(d.k, e.target.checked, true)} />{d.label}</label>;
  if (d.kind === 'select') return <label className="fld"><span>{d.label}</span><select value={String(v)} onChange={(e) => set(d.k, e.target.value)}>{d.opts!.map(([k, l]) => <option key={k} value={k}>{l}</option>)}</select></label>;
  if (d.kind === 'text') {
    if (d.k === 'spice') return <label className="fld"><span>{d.label}</span><textarea rows={3} defaultValue={String(v)} key={part.id + String(v)} placeholder={d.hint} onBlur={(e) => set(d.k, e.target.value)} spellCheck={false} />{d.hint && <small className="muted">Beispiel: {d.hint}</small>}</label>;
    return <label className="fld"><span>{d.label}</span><input defaultValue={String(v)} key={part.id + String(v)} onBlur={(e) => set(d.k, e.target.value.trim())} onKeyDown={(e) => { if (e.key === 'Enter') (e.target as HTMLInputElement).blur(); }} /></label>;
  }
  const n = Number(v);
  const lo = d.min ?? 0, hi = d.max ?? nearest125(Math.max(Math.abs(Number(d.def)), Math.abs(n), 1e-12) * 2);
  return <div className="fld">
    <span>{d.label}</span>
    <NumField value={n} unit={d.unit} min={d.min} max={d.max} onCommit={(x) => set(d.k, x)} />
    {d.live && <input type="range" min={lo} max={hi} step={(hi - lo) / 200} value={Math.min(hi, Math.max(lo, n))} onChange={(e) => set(d.k, +(+e.target.value).toPrecision(4), true)} />}
    {d.hint && <small className="muted">{d.hint}</small>}
  </div>;
}

function Readings({ sim, part, tIdx, fi }: { sim: Sim; part: Part; tIdx: number; fi: number }) {
  const d = PART[part.type];
  const rows: [string, string][] = [];
  const r = sim.res;
  if (!r.ok || !sim.pr.parts.some((p) => p.id === part.id)) return null;
  const o = partOp(sim, part, tIdx);
  if (!o) return null;
  const pre = isTran(r) ? `t = ${fmtSI(r.t[Math.min(tIdx, r.t.length - 1)], 's')}` : isAc(r) ? 'Arbeitspunkt' : '';
  if (d.pins.length === 2) { rows.push(['U', fmtSI(o.v[0] - o.v[1], 'V')], ['I', fmtSI(o.i[0], 'A')], ['P', fmtSI(o.p, 'W')]); }
  else { d.pins.forEach((pin, i) => rows.push([`U(${pin.id})`, fmtSI(o.v[i], 'V')])); d.pins.forEach((pin, i) => rows.push([`I(${pin.id})`, fmtSI(o.i[i], 'A')])); rows.push(['P', fmtSI(o.p, 'W')]); }
  if (part.type === 'R' || part.type === 'lamp' || part.type === 'ntc' || part.type === 'ldr') { const R = (o.v[0] - o.v[1]) / o.i[0]; if (Number.isFinite(R) && Math.abs(o.i[0]) > 1e-15) rows.push(['R = U/I', fmtSI(R, 'Ω')]); }
  const st = partState(sim, part, tIdx);
  if (st.rpm !== undefined) rows.push(['Drehzahl', `${fmtNum(st.rpm, 4)} min⁻¹`]);
  if (part.type === 'relay') rows.push(['Kontakt', st.on ? 'angezogen (COM–NO)' : 'abgefallen (COM–NC)']);
  if (part.type === 'fuse') rows.push(['Zustand', st.blown ? 'geschmolzen' : 'intakt']);
  if (part.type === 'psu') rows.push(['Betrieb', st.cc ? 'Strombegrenzung (CC)' : 'Konstantspannung (CV)']);
  if (part.type === 'LED' && st.glow !== undefined) rows.push(['Helligkeit', `${fmtNum(Math.min(st.glow, 9.99) * 100, 3)} % von I_max`]);
  if (part.type === 'LED' && o.i[0] > Number(part.p.imax)) rows.push(['Achtung', 'Strom über Höchstwert']);
  if (isAc(r)) {
    const z = partPhasor(sim, part, Math.min(fi, r.f.length - 1));
    if (z && d.pins.length === 2) {
      const U = Math.hypot(...z.v), I = Math.hypot(...z.i), phU = Math.atan2(z.v[1], z.v[0]), phI = Math.atan2(z.i[1], z.i[0]);
      rows.push([`f`, fmtSI(r.f[Math.min(fi, r.f.length - 1)], 'Hz')], ['Û', `${fmtSI(U, 'V')} ∠ ${fmtNum(phU * 180 / Math.PI, 4)}°`], ['Î', `${fmtSI(I, 'A')} ∠ ${fmtNum(phI * 180 / Math.PI, 4)}°`]);
      if (I > 1e-15) rows.push(['Z = U/I', `${fmtSI(U / I, 'Ω')} ∠ ${fmtNum((phU - phI) * 180 / Math.PI, 4)}°`]);
    }
  }
  return <div>
    <small className="muted">Messwerte {pre}</small>
    <div className="vals">{rows.map(([k, v]) => <Fragment key={k}><span>{k}</span><b>{v}</b></Fragment>)}</div>
  </div>;
}

function AnalysisPanel({ an, set }: { an: AnalysisCfg; set: (a: AnalysisCfg) => void }) {
  return <>
    <h3>Analyse</h3>
    <div className="seg wide">{([['op', 'Arbeitspunkt'], ['tran', 'Transient'], ['ac', 'AC']] as const).map(([m, l]) => <button key={m} className={an.mode === m ? 'on' : ''} onClick={() => set({ ...an, mode: m })}>{l}</button>)}</div>
    {an.mode === 'op' && <p className="doc">Gleichstrom-Arbeitspunkt: Kondensatoren offen, Spulen kurzgeschlossen, Quellen mit ihrem Gleichwert (Wechselquellen mit dem Offset).</p>}
    {an.mode === 'tran' && <div className="g2">
      <div className="fld"><span>Simulationszeit</span><NumField small value={an.tran.tstop} unit="s" min={1e-12} onCommit={(v) => set({ ...an, tran: { ...an.tran, tstop: v } })} /></div>
      <div className="fld"><span>Max. Schritt</span><NumField small value={an.tran.tstep} unit="s" min={1e-15} onCommit={(v) => set({ ...an, tran: { ...an.tran, tstep: v } })} /></div>
      <label className="chk" style={{ gridColumn: '1 / -1' }}><input type="checkbox" checked={an.tran.uic} onChange={(e) => set({ ...an, tran: { ...an.tran, uic: e.target.checked } })} />Mit Anfangswerten starten (UIC, ohne Arbeitspunkt)</label>
      <small className="muted" style={{ gridColumn: '1 / -1' }}>{Math.round(an.tran.tstop / an.tran.tstep).toLocaleString('de-CH')} Schritte. Höchstens 200 000.</small>
    </div>}
    {an.mode === 'ac' && <div className="g2">
      <div className="fld"><span>Von</span><NumField small value={an.ac.fstart} unit="Hz" min={1e-6} onCommit={(v) => set({ ...an, ac: { ...an.ac, fstart: v } })} /></div>
      <div className="fld"><span>Bis</span><NumField small value={an.ac.fstop} unit="Hz" min={1e-6} onCommit={(v) => set({ ...an, ac: { ...an.ac, fstop: v } })} /></div>
      <div className="fld"><span>Punkte/Dekade</span><NumField small value={an.ac.ppd} min={1} max={1000} onCommit={(v) => set({ ...an, ac: { ...an.ac, ppd: Math.round(v) } })} /></div>
      <small className="muted" style={{ gridColumn: '1 / -1' }}>Kleinsignal um den Arbeitspunkt. Sinusquellen wirken mit Û∠φ.</small>
    </div>}
  </>;
}

export function ExperimentPanel({ exp, pr, sim, stale }: { exp: Experiment; pr: Project; sim: Sim | null; stale: boolean }) {
  const rows = exp.rows(pr);
  return <div className="learn" style={{ display: 'grid', gap: 8 }}>
    <h3>{exp.title}</h3>
    <p style={{ margin: 0 }}><b>Ziel:</b> {exp.goal}</p>
    {exp.theory.map((t, i) => <p key={i} style={{ margin: 0 }}>{t}</p>)}
    {exp.tasks && <div><b style={{ fontSize: 13 }}>Aufgaben</b><ul>{exp.tasks.map((t, i) => <li key={i}>{t}</li>)}</ul></div>}
    {rows.length > 0 && <>
      <table>
        <thead><tr><th>Grösse</th><th style={{ textAlign: 'right' }}>Rechnung</th><th style={{ textAlign: 'right' }}>Simulation</th><th></th></tr></thead>
        <tbody>{rows.map((r) => {
          const c = stale ? {} : compare(r, sim);
          return [<tr key={r.label}>
            <td>{r.label}</td>
            <td className="n">{fmtSI(r.expect, r.unit)}</td>
            <td className="n">{c.got !== undefined ? fmtSI(c.got, r.unit) : '–'}</td>
            <td className={c.ok === undefined ? '' : c.ok ? 'pass' : 'fail'} title={c.dev !== undefined ? `Abweichung ${fmtPct(c.dev)}, zulässig ${fmtPct(r.tol ?? 0.005)}` : ''}>{c.ok === undefined ? '' : c.ok ? '✓' : '✕'}</td>
          </tr>, <tr key={r.label + 's'}><td colSpan={4} style={{ paddingTop: 0 }}><details><summary>Rechenweg{c.dev !== undefined ? ` · Abweichung ${r.expect === 0 ? fmtSI(c.dev, r.unit) : fmtPct(c.dev)}` : ''}</summary><ol className="steps">{r.steps.map((s, i) => <li key={i}>{s}</li>)}</ol></details></td></tr>];
        })}</tbody>
      </table>
      {stale && <small className="muted">Schaltung geändert: erst neu simulieren.</small>}
      {!stale && sim && !sim.res.ok && <small className="bad">Simulation fehlgeschlagen: kein Vergleich möglich.</small>}
    </>}
    <p className="disc">Idealisierte Modelle zu Lernzwecken. Die Simulation ersetzt keine Messung an der realen Anlage und ist kein Nachweis von Schutzmassnahmen oder einer normgerechten Installation (z. B. NIN).</p>
  </div>;
}

export default function Inspector({ pr, conn, sim, sel, commit, tIdx, fi, exp, tab, setTab, stale, onRotate, onFlip, onDelete }: {
  pr: Project; conn: Conn; sim: Sim | null; sel: Set<string>; commit: (p: Project, tag?: string) => void; tIdx: number; fi: number;
  exp: Experiment | null; tab: 'props' | 'exp'; setTab: (t: 'props' | 'exp') => void; stale: boolean; onRotate: () => void; onFlip: () => void; onDelete: () => void;
}) {
  const parts = pr.parts.filter((p) => sel.has(p.id));
  const wires = pr.wires.filter((w) => sel.has(w.id));
  const probes = pr.probes.filter((p) => sel.has(p.id));
  const part = parts.length === 1 && sel.size === 1 ? parts[0] : null;
  const d = part ? PART[part.type] : null;
  const setPart = (fn: (p: Part) => Part, tag?: string) => commit({ ...pr, parts: pr.parts.map((p) => (p.id === part!.id ? fn(p) : p)) }, tag);
  const setParam = (k: string, v: PVal, live?: boolean) => {
    if (part!.type === 'opamp' && k === 'preset' && OPAMPS[String(v)]) { const m = OPAMPS[String(v)].m; setPart((p) => ({ ...p, p: { ...p.p, preset: v, a: m.a, vhi: m.vhi, vlo: m.vlo, rout: m.rout } })); return; }
    setPart((p) => ({ ...p, p: { ...p.p, [k]: v } }), live ? `live:${part!.id}:${k}` : undefined);
  };
  const dup = part && pr.parts.some((p) => p !== part && p.name === part.name && part.type !== 'gnd' && part.type !== 'label');
  const err = part && sim && sim.res.ok === false && sim.res.diags.some((x) => x.elements?.includes(part.name)) ? sim.res.diags.find((x) => x.elements?.includes(part.name))?.text : conn.diags.find((x) => part && x.elements?.includes(part.name))?.text;
  return (
    <aside className="card lab-insp insp">
      <div className="lab-tabs">
        <button className={tab === 'props' ? 'on' : ''} onClick={() => setTab('props')}>Eigenschaften</button>
        <button className={tab === 'exp' ? 'on' : ''} onClick={() => setTab('exp')} disabled={!exp}>Versuch</button>
      </div>
      <div className="lab-scroll">
        {tab === 'exp' && exp ? <ExperimentPanel exp={exp} pr={pr} sim={sim} stale={stale} /> : part && d ? <>
          <h3>{part.type === 'gnd' || part.type === 'label' ? d.name : <input value={part.name} onChange={(e) => setPart((p) => ({ ...p, name: e.target.value.replace(/\s+/g, '') }), `name:${part.id}`)} title="Kennzeichen" />}</h3>
          {part.type !== 'gnd' && part.type !== 'label' && <small className="muted" style={{ marginTop: -6 }}>{d.name}</small>}
          {dup && <small className="bad">Name doppelt vergeben.</small>}
          {err && <small className="bad">{err}</small>}
          <p className="doc">{d.doc}</p>
          {d.params.filter((x) => !x.when || x.when(part.p)).map((x) => <ParamRow key={x.k} d={x} part={part} set={setParam} />)}
          <div className="acts">
            <button className="btn sm" onClick={onRotate} title="Drehen (R)">Drehen</button>
            <button className="btn sm" onClick={onFlip} title="Spiegeln (F)">Spiegeln</button>
            <button className="btn sm" onClick={onDelete} title="Löschen (Entf)">Löschen</button>
          </div>
          {sim && !stale && <Readings sim={sim} part={part} tIdx={tIdx} fi={fi} />}
          {sim && stale && <small className="muted">Messwerte erscheinen nach der nächsten Simulation.</small>}
          <hr />
          <small className="muted">Anschlüsse: {d.pins.map((p, i) => `${p.id} → ${conn.pinNets.get(part.id)?.[i] ?? '?'}`).join(' · ')}</small>
        </> : sel.size > 0 ? <>
          <h3>{sel.size} ausgewählt</h3>
          <p className="doc">{parts.length} Bauteile, {wires.length} Leitungen, {probes.length} Tastköpfe.</p>
          {wires.length === 1 && sel.size === 1 && (() => {
            const w = wires[0], net = netAt(conn, w.x1, w.y1);
            const v = sim && !stale ? nodeV(sim, net, tIdx) : undefined;
            return <div className="vals"><span>Netz</span><b>{net ?? '–'}</b>{v !== undefined && <><span>U</span><b>{fmtSI(v, 'V')}</b></>}</div>;
          })()}
          {probes.length === 1 && sel.size === 1 && <label className="fld"><span>Bezeichnung</span><input value={probes[0].label} onChange={(e) => commit({ ...pr, probes: pr.probes.map((p) => (p.id === probes[0].id ? { ...p, label: e.target.value } : p)) }, 'probe:' + probes[0].id)} /></label>}
          <div className="acts">
            {parts.length > 0 && <button className="btn sm" onClick={onRotate}>Drehen</button>}
            <button className="btn sm" onClick={onDelete}>Löschen</button>
          </div>
        </> : <>
          <label className="fld"><span>Schaltung</span><input value={pr.name} onChange={(e) => commit({ ...pr, name: e.target.value }, 'pname')} /></label>
          <AnalysisPanel an={pr.an} set={(an) => commit({ ...pr, an })} />
          <hr />
          <p className="doc"><b>Bedienung:</b> Bauteile aus der Bibliothek ziehen. Anschluss anklicken und ziehen oder W drücken: Leitung. R drehen, F spiegeln, Entf löschen, Strg+Z rückgängig, Mausrad zoomen, Leertaste oder rechte Maustaste halten: verschieben. Schalter und Taster im Plan anklicken.</p>
        </>}
      </div>
    </aside>
  );
}

export const rotOf = (r: number) => (((r % 4) + 4) % 4) as Rot;

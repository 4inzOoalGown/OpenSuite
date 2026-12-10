import { useEffect, useState, type ReactNode } from 'react';
import type { Change, IcpResult, ObjectSummary, Overhang, PrintOpts, PrintReport, Report, Section, V3 } from './api';
import { has, type Key, type Lang, type Tr } from './i18n';
import { changeLines, fmtArea, fmtCount, fmtDate, fmtDeg, fmtLen, fmtMs, fmtNumber, fmtV3, fmtValue, fmtVol, isNoop, parseNum, suggestedEdge, unitAbbr, type Locale } from './model';
import { Icon } from './ui';

export type Notify = (kind: 'ok' | 'warn' | 'error' | 'info', title: string, text?: string) => void;
export interface C { t: Tr; tErr: (e: unknown) => string; locale: Locale; lang: Lang; toast: Notify; fail: (e: unknown) => void }
export interface LastChange { change: Change; steps?: Change[]; extra?: string }
export interface Measure { id: string; kind: 'distance' | 'angle' | 'edge' | 'thickness'; value: number | null; points: V3[]; object: number; unit: string; delta?: V3 }

export function NumField({ value, onChange, label, locale, min, max, step, unit, testid, int }: {
  value: number; onChange: (v: number) => void; label: string; locale: Locale; min?: number; max?: number; step?: number; unit?: string; testid?: string; int?: boolean;
}) {
  const fmt = (v: number) => (int ? fmtNumber(v, locale) : fmtValue(v, locale, 6).replace(/(\.\d*?)0+$/, '$1').replace(/\.$/, ''));
  const [text, setText] = useState(() => fmt(value));
  const [focus, setFocus] = useState(false);
  useEffect(() => { if (!focus) setText(fmt(value)); }, [value, locale, focus]);
  const parsed = parseNum(text);
  const bad = parsed === null || (min !== undefined && parsed < min) || (max !== undefined && parsed > max) || (int && !Number.isInteger(parsed));
  return (
    <span className="om-num">
      <input className="ou-input" inputMode="decimal" aria-label={label} aria-invalid={bad} value={text} data-testid={testid}
        onFocus={() => setFocus(true)}
        onBlur={() => { setFocus(false); if (!bad && parsed !== null) setText(fmt(parsed)); }}
        onChange={(e) => { setText(e.target.value); const v = parseNum(e.target.value); if (v !== null && !((min !== undefined && v < min) || (max !== undefined && v > max) || (int && !Number.isInteger(v)))) onChange(v); }}
        onKeyDown={(e) => {
          if (!step || (e.key !== 'ArrowUp' && e.key !== 'ArrowDown') || parsed === null) return;
          e.preventDefault();
          const v = parsed + (e.key === 'ArrowUp' ? step : -step);
          const c = Math.max(min ?? -Infinity, Math.min(max ?? Infinity, v));
          setText(fmt(c)); onChange(c);
        }} />
      {unit && <span className="ou-unit">{unit}</span>}
    </span>
  );
}

function Row({ k, children, testid }: { k: ReactNode; children: ReactNode; testid?: string }) {
  return (<><span className="ou-key" title={typeof k === 'string' ? k : undefined}>{k}</span><span className="ou-val" data-testid={testid}>{children}</span></>);
}

function Group({ children }: { children: ReactNode }) {
  return <div className="ou-group">{children}</div>;
}

const NOTE_INFO = ['collapses', 'splits', 'flips', 'normals_recomputed'];

export function ChangeReport({ c, ch }: { c: C; ch: LastChange }) {
  const { t, locale } = c;
  const lines = changeLines(ch.change);
  return (
    <div className="om-change" data-testid="change-report">
      <div className="om-change-head"><b>{has(`op.${ch.change.op}`) ? t(`op.${ch.change.op}` as Key) : ch.change.op}</b>
        <span className="om-dim">{t('countsChange', { a: fmtCount(ch.change.faces_before, locale), b: fmtCount(ch.change.faces_after, locale), c: fmtCount(ch.change.vertices_before, locale), d: fmtCount(ch.change.vertices_after, locale) })}</span></div>
      {isNoop(ch.change) && <div className="om-dim">{t('noChange')}</div>}
      <ul>{lines.map((l) => <li key={l.key}>{t(l.key as Key, { n: fmtCount(l.n, locale) })}</li>)}</ul>
      {ch.extra && <div>{ch.extra}</div>}
      {ch.change.notes.map((n) => n.split(':')).filter(([k]) => has(`note.${k}`)).map(([k, n]) => <div key={k} className={NOTE_INFO.includes(k) ? 'om-dim' : 'om-note'}>{!NOTE_INFO.includes(k) && <Icon name="alert" />}{t(`note.${k}` as Key, { n: fmtCount(Number(n ?? 0), locale) })}</div>)}
      {ch.change.unfilled.length > 0 && (
        <table className="ou-table ou-dense om-tight" data-testid="unfilled">
          <caption>{t('unfilledHoles')}</caption>
          <thead><tr><th className="ou-num">{t('col.edges')}</th><th>{t('status')}</th></tr></thead>
          <tbody>{ch.change.unfilled.slice(0, 50).map((u, i) => <tr key={i}><td className="ou-num">{fmtCount(u.edges, locale)}</td><td>{has(`reason.${u.reason}`) ? t(`reason.${u.reason}` as Key) : u.reason}</td></tr>)}</tbody>
        </table>
      )}
      {ch.steps && ch.steps.length > 0 && (
        <details><summary>{t('repairOps')}</summary>
          <ul>{ch.steps.map((s, i) => <li key={i}>{has(`op.${s.op}`) ? t(`op.${s.op}` as Key) : s.op}: {changeLines(s).map((l) => t(l.key as Key, { n: fmtCount(l.n, locale) })).join(', ') || t('noChange')}</li>)}</ul>
        </details>
      )}
    </div>
  );
}

export function ObjectPanel({ c, o, units, onRename, onUnit, onTransform, onBed, onCenter, history }: {
  c: C; o: ObjectSummary; units: string[]; onRename: (n: string) => void; onUnit: (u: string) => void; onTransform: (t: { translate?: V3; rotate_deg?: V3; scale?: V3 }) => void;
  onBed: () => void; onCenter: () => void; history: ObjectSummary['history'];
}) {
  const { t, locale } = c;
  const [name, setName] = useState(o.name);
  const [mv, setMv] = useState<V3>([0, 0, 0]);
  const [rot, setRot] = useState<V3>([0, 0, 0]);
  const [sc, setSc] = useState<V3>([1, 1, 1]);
  const [uni, setUni] = useState(true);
  useEffect(() => setName(o.name), [o.name]);
  const u = unitAbbr(o.unit);
  const set3 = (a: V3, i: number, v: number): V3 => a.map((x, k) => (k === i ? v : x)) as V3;
  return (
    <div className="om-pane">
      <div className="ou-props">
        <Group>{t('properties')}</Group>
        <Row k={t('name')}><input className="ou-input" aria-label={t('name')} data-testid="obj-name" value={name} onChange={(e) => setName(e.target.value)} onBlur={() => { if (name.trim() && name !== o.name) onRename(name); }} onKeyDown={(e) => { if (e.key === 'Enter') (e.target as HTMLInputElement).blur(); }} /></Row>
        <Row k={t('source')}><span className="ou-trunc" title={o.source ?? ''}>{o.source ? `${o.source} (${(o.format ?? '').toUpperCase()})` : t('notFromFile')}</span></Row>
        <Row k={t('unit')}>
          <select className="ou-select" aria-label={t('unit')} value={o.unit} onChange={(e) => onUnit(e.target.value)} data-testid="obj-unit">
            {units.map((x) => <option key={x} value={x}>{t(`unit.${x}` as Key)} ({unitAbbr(x)})</option>)}
          </select>
        </Row>
        <Row k={t('vertices')}>{fmtCount(o.vertices, locale)}</Row>
        <Row k={t('triangles')} testid="obj-faces">{fmtCount(o.faces, locale)}</Row>
        <Row k={t('size')} testid="obj-size">{o.bbox ? `${fmtV3(o.bbox.size, locale)} ${u}` : '–'}</Row>
        <Row k={t('min')}>{o.bbox ? fmtV3(o.bbox.min, locale) : '–'}</Row>
        <Row k={t('max')}>{o.bbox ? fmtV3(o.bbox.max, locale) : '–'}</Row>
        {o.parts.length > 1 || o.parts[0]?.material ? (
          <>
            <Group>{t('groups')}</Group>
            {o.parts.map((p, i) => <Row key={i} k={p.name || '–'}>{p.material ?? '–'}</Row>)}
          </>
        ) : null}
        {o.mtllibs.length > 0 && <Row k={t('materials')}><span title={t('materialNote')}>{o.mtllibs.join(', ')}</span></Row>}
      </div>
      {o.warnings.length > 0 && (
        <div className="om-section">
          <h4>{t('importNotes')}</h4>
          <ul className="om-ul" data-testid="import-notes">{o.warnings.map((w) => <li key={w.code}>{has(`warn.${w.code}`) ? t(`warn.${w.code}` as Key, { n: fmtCount(w.count, locale) }) : `${w.code} (${w.count})`}</li>)}</ul>
        </div>
      )}
      <div className="om-section">
        <h4>{t('transform')}</h4>
        <div className="om-grid3">
          <span className="ou-label">{t('translate')} ({u})</span>
          {[0, 1, 2].map((i) => <NumField key={i} label={`${t('translate')} ${'XYZ'[i]}`} locale={locale} value={mv[i]} onChange={(v) => setMv(set3(mv, i, v))} step={1} testid={`mv-${'xyz'[i]}`} />)}
          <span className="ou-label">{t('rotate')}</span>
          {[0, 1, 2].map((i) => <NumField key={i} label={`${t('rotate')} ${'XYZ'[i]}`} locale={locale} value={rot[i]} onChange={(v) => setRot(set3(rot, i, v))} step={15} testid={`rot-${'xyz'[i]}`} />)}
          <span className="ou-label">{t('scale')}</span>
          {[0, 1, 2].map((i) => <NumField key={i} label={`${t('scale')} ${'XYZ'[i]}`} locale={locale} value={sc[i]} onChange={(v) => setSc(uni ? [v, v, v] : set3(sc, i, v))} step={0.1} testid={`sc-${'xyz'[i]}`} />)}
        </div>
        <div className="om-actions">
          <label className="ou-check"><input type="checkbox" checked={uni} onChange={(e) => setUni(e.target.checked)} />{t('uniform')}</label>
          <span className="ou-grow" />
          <button className="ou-btn ou-primary" data-testid="apply-transform" disabled={sc.some((x) => x === 0)} onClick={() => { onTransform({ translate: mv, rotate_deg: rot, scale: sc }); setMv([0, 0, 0]); setRot([0, 0, 0]); setSc([1, 1, 1]); }}>{t('apply')}</button>
        </div>
        <div className="om-actions">
          <button className="ou-btn" onClick={onBed} data-testid="place-on-bed">{t('placeOnBed')}</button>
          <button className="ou-btn" onClick={onCenter}>{t('centerXY')}</button>
        </div>
      </div>
      <div className="om-section">
        <h4>{t('history')}</h4>
        {!history?.length ? <div className="om-dim">{t('noHistory')}</div> : (
          <table className="ou-table ou-dense om-tight" data-testid="history">
            <tbody>{[...history].reverse().slice(0, 40).map((h, i) => (
              <tr key={i} title={changeLines(h.change).map((l) => t(l.key as Key, { n: l.n })).join(', ')}>
                <td>{has(`op.${h.label}`) ? t(`op.${h.label}` as Key) : h.label}</td><td className="ou-num">{fmtMs(h.ms, locale)}</td><td className="ou-num">{fmtDate(h.at, locale)}</td>
              </tr>
            ))}</tbody>
          </table>
        )}
      </div>
    </div>
  );
}

const CHECKS: { key: string; count: (r: Report) => number | null; overlay?: string }[] = [
  { key: 'boundary', count: (r) => r.boundary_edges, overlay: 'boundary' },
  { key: 'holes', count: (r) => r.holes, overlay: 'boundary' },
  { key: 'nonmanifold', count: (r) => r.nonmanifold_edges, overlay: 'nonmanifold' },
  { key: 'nm_vertices', count: (r) => r.nonmanifold_vertices, overlay: 'nm_vertices' },
  { key: 'inconsistent', count: (r) => r.inconsistent_edges, overlay: 'inconsistent' },
  { key: 'inward', count: (r) => r.inward_shells, overlay: 'inward' },
  { key: 'degenerate', count: (r) => r.degenerate_faces, overlay: 'degenerate' },
  { key: 'duplicate', count: (r) => r.duplicate_faces, overlay: 'duplicate' },
  { key: 'intersecting', count: (r) => r.self_intersections?.faces ?? null, overlay: 'intersecting' },
  { key: 'thin', count: (r) => r.thin_wall?.below ?? null, overlay: 'thin' },
];

export function AnalysisPanel({ c, o, report, busy, onRun, shown, onToggle }: {
  c: C; o: ObjectSummary; report: { rev: number; report: Report } | null; busy: boolean; onRun: () => void; shown: string[]; onToggle: (kind: string, on: boolean) => void;
}) {
  const { t, locale } = c;
  const r = report?.report;
  const stale = !report || report.rev !== o.rev;
  const u = o.unit;
  return (
    <div className="om-pane">
      <div className="om-actions om-sticky">
        <button className="ou-btn ou-primary" onClick={onRun} disabled={busy} data-testid="analyze">{busy ? <span className="ou-spinner" /> : <Icon name="search" />}{busy ? t('analyzing') : t('analyze')}</button>
        <span className="om-dim">{report ? (stale ? t('notAnalyzed') : t('analysisFor', { rev: report.rev })) : ''}</span>
      </div>
      {r && (
        <>
          <div className="ou-props" data-testid="analysis">
            <Group>{t('topology')}</Group>
            <Row k={t('chk.closed')} testid="an-closed"><span className={`ou-badge ${r.closed ? 'ou-ok' : 'ou-error'}`}>{r.closed ? t('yes') : t('no')}</span></Row>
            {CHECKS.map((ch) => {
              const n = ch.count(r);
              const ok = n === 0;
              const ov = ch.overlay;
              return (
                <Row key={ch.key} k={t(`chk.${ch.key}` as Key)} testid={`an-${ch.key}`}>
                  {n === null ? <span className="om-dim">{t('notChecked')}</span> : <span className={`ou-badge ${ok ? 'ou-ok' : ch.key === 'thin' || ch.key === 'duplicate' ? 'ou-warn' : 'ou-error'}`}>{fmtCount(n, locale)}</span>}
                  {ch.key === 'intersecting' && r.self_intersections?.truncated && <span className="om-dim">{t('truncatedPairs', { n: fmtCount(r.self_intersections.pairs, locale) })}</span>}
                  <span className="ou-grow" />
                  {ov && !ok && n !== null && !stale && ch.key !== 'holes' && (
                    <label className="ou-check om-show"><input type="checkbox" checked={shown.includes(ov)} onChange={(e) => onToggle(ov, e.target.checked)} data-testid={`show-${ov}`} />{t('showOnModel')}</label>
                  )}
                </Row>
              );
            })}
            <Group>{t('geometry')}</Group>
            <Row k={t('area')} testid="an-area">{fmtArea(r.area, u, locale)}</Row>
            <Row k={t('volume')} testid="an-volume"><span>{fmtVol(r.volume, u, locale)}</span>{!r.volume_reliable && <span className="ou-badge ou-warn" title={t('volumeUnreliable')}>!</span>}</Row>
            {!r.volume_reliable && <div className="om-propnote">{t('volumeUnreliable')}</div>}
            <Row k={t('shells')} testid="an-shells">{fmtCount(r.shells, locale)}</Row>
            <Row k={t('edgesCount')}>{fmtCount(r.edges, locale)}</Row>
            <Row k={t('unusedVertices')}>{fmtCount(r.unused_vertices, locale)}</Row>
            <Row k={t('size')}>{r.bbox ? `${fmtV3(r.bbox.size, locale)} ${unitAbbr(u)}` : '–'}</Row>
          </div>
          {r.thin_wall && (
            <div className="om-section" data-testid="thin-wall">
              <h4>{t('chk.thin')}</h4>
              <div>{r.thin_wall.min !== null ? t('wallEstimate', { v: fmtLen(r.thin_wall.min, u, locale), n: fmtCount(r.thin_wall.hits, locale) }) : t('wallUnavailable')}</div>
              {!r.thin_wall.reliable && <div className="om-note"><Icon name="alert" />{t('wallUnreliable')}</div>}
            </div>
          )}
          {r.shell_list.length > 1 && (
            <div className="om-section">
              <h4>{t('shellTable')}</h4>
              <table className="ou-table ou-dense om-tight" data-testid="shells">
                <thead><tr><th className="ou-num">{t('col.faces')}</th><th className="ou-num">{t('col.area')}</th><th className="ou-num">{t('col.volume')}</th><th>{t('col.closed')}</th></tr></thead>
                <tbody>{r.shell_list.slice(0, 50).map((s, i) => (
                  <tr key={i}><td className="ou-num">{fmtCount(s.faces, locale)}</td><td className="ou-num">{fmtValue(s.area, locale)}</td><td className="ou-num">{s.closed ? fmtValue(s.volume, locale) : '–'}</td><td>{s.closed ? t('yes') : t('no')}{s.inward ? ` (${t('inwardTag')})` : ''}</td></tr>
                ))}</tbody>
              </table>
              {r.shells > 50 && <div className="om-dim">{t('moreRows', { n: fmtCount(r.shells - 50, locale) })}</div>}
            </div>
          )}
          {r.hole_list.length > 0 && (
            <div className="om-section">
              <h4>{t('holeTable')}</h4>
              <table className="ou-table ou-dense om-tight" data-testid="holes">
                <thead><tr><th className="ou-num">{t('col.edges')}</th><th className="ou-num">{t('col.perimeter')}</th><th>{t('col.center')}</th></tr></thead>
                <tbody>{r.hole_list.slice(0, 50).map((h, i) => (
                  <tr key={i}><td className="ou-num">{fmtCount(h.edges, locale)}</td><td className="ou-num">{fmtValue(h.perimeter, locale)}</td><td>{fmtV3(h.center, locale)}{h.complex ? ` · ${t('complexTag')}` : ''}{!h.closed ? ` · ${t('openChain')}` : ''}</td></tr>
                ))}</tbody>
              </table>
            </div>
          )}
          <div className="om-section om-dim">
            {t('timing')}: {Object.entries(r.ms).map(([k, v]) => `${k} ${fmtMs(v, locale)}`).join(' · ')}
          </div>
        </>
      )}
    </div>
  );
}

const OPS: { op: string; param?: 'tolerance' | 'max_edges' | 'max_faces' }[] = [
  { op: 'weld', param: 'tolerance' }, { op: 'remove_degenerate' }, { op: 'remove_duplicates' }, { op: 'make_manifold' }, { op: 'unify_winding' }, { op: 'orient_outward' },
  { op: 'fill_holes', param: 'max_edges' }, { op: 'remove_small_shells', param: 'max_faces' }, { op: 'recompute_normals' },
];

export function RepairPanel({ c, o, weldTol, busy, onRun, last }: { c: C; o: ObjectSummary; weldTol: number; busy: boolean; onRun: (op: string, params: Record<string, unknown>) => void; last: LastChange | null }) {
  const { t, locale } = c;
  const [tol, setTol] = useState(weldTol);
  const [maxEdges, setMaxEdges] = useState(1000);
  const [maxFaces, setMaxFaces] = useState(20);
  const [keepLargest, setKeepLargest] = useState(false);
  useEffect(() => setTol(weldTol), [weldTol]);
  return (
    <div className="om-pane">
      <div className="om-section">
        <h4>{t('autoRepair')}</h4>
        <p className="om-hint">{t('autoRepairHint')}</p>
        <div className="om-actions"><button className="ou-btn ou-primary" disabled={busy} onClick={() => onRun('auto', {})} data-testid="op-auto"><Icon name="shield" />{t('autoRepair')}</button><span className="om-dim">{t('undoHint')}</span></div>
      </div>
      {last && <ChangeReport c={c} ch={last} />}
      <div className="om-section">
        <h4>{t('repairOps')}</h4>
        <table className="ou-table om-ops">
          <tbody>
            {OPS.map(({ op, param }) => (
              <tr key={op} data-op={op}>
                <td title={t(`opHint.${op}` as Key)}><div>{t(`op.${op}` as Key)}</div><div className="om-hint">{t(`opHint.${op}` as Key)}</div></td>
                <td className="om-param">
                  {param === 'tolerance' && <NumField label={t('tolerance')} locale={locale} value={tol} min={0} onChange={setTol} unit={unitAbbr(o.unit)} testid="weld-tol" />}
                  {param === 'max_edges' && <NumField label={t('maxEdges')} locale={locale} value={maxEdges} min={3} int onChange={setMaxEdges} testid="max-edges" />}
                  {param === 'max_faces' && (
                    <span className="om-col">
                      <NumField label={t('maxFaces')} locale={locale} value={maxFaces} min={1} int onChange={setMaxFaces} />
                      <label className="ou-check"><input type="checkbox" checked={keepLargest} onChange={(e) => setKeepLargest(e.target.checked)} />{t('keepLargest')}</label>
                    </span>
                  )}
                </td>
                <td className="om-run"><button className="ou-btn" disabled={busy} data-testid={`op-${op}`}
                  onClick={() => onRun(op, param === 'tolerance' ? { tolerance: tol } : param === 'max_edges' ? { max_edges: maxEdges } : param === 'max_faces' ? { max_faces: maxFaces, keep_largest_only: keepLargest } : {})}>{t('run')}</button></td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </div>
  );
}

export function ModifyPanel({ c, o, others, busy, area, onSimplify, onRemesh, onSmooth, onBoolean, onIcp, icp }: {
  c: C; o: ObjectSummary; others: ObjectSummary[]; busy: boolean; area: number | null;
  onSimplify: (a: { target_faces?: number; max_error?: number }) => void; onRemesh: (l: number, it: number, fa: number) => void; onSmooth: (it: number, l: number, m: number) => void;
  onBoolean: (b: number, op: string) => void; onIcp: (target: number, it: number) => void; icp: IcpResult | null;
}) {
  const { t, locale } = c;
  const diag = o.bbox ? Math.hypot(...o.bbox.size) : 1;
  const [target, setTarget] = useState(Math.max(4, Math.round(o.faces / 2)));
  const [maxErr, setMaxErr] = useState(0);
  const [edge, setEdge] = useState(() => suggestedEdge(diag, o.faces, area ?? 0));
  const [iters, setIters] = useState(5);
  const [feat, setFeat] = useState(45);
  const [sIt, setSIt] = useState(10);
  const [lam, setLam] = useState(0.5);
  const [mu, setMu] = useState(-0.53);
  const [b, setB] = useState<number>(others[0]?.id ?? 0);
  const [op, setOp] = useState('union');
  const [icpIt, setIcpIt] = useState(50);
  useEffect(() => { setTarget(Math.max(4, Math.round(o.faces / 2))); }, [o.id, o.faces]);
  useEffect(() => { if (!others.some((x) => x.id === b)) setB(others[0]?.id ?? 0); }, [others, b]);
  const u = unitAbbr(o.unit);
  return (
    <div className="om-pane">
      <div className="om-section">
        <h4>{t('simplify')}</h4>
        <p className="om-hint">{t('simplifyHint')}</p>
        <div className="om-form">
          <label>{t('targetFaces')}</label><NumField label={t('targetFaces')} locale={locale} value={target} min={4} int onChange={setTarget} testid="simplify-target" />
          <label>{t('maxError')}</label><NumField label={t('maxError')} locale={locale} value={maxErr} min={0} onChange={setMaxErr} unit={u} />
        </div>
        <div className="om-actions"><span className="om-dim">{t('counts', { v: fmtCount(o.vertices, locale), f: fmtCount(o.faces, locale) })}</span><span className="ou-grow" /><button className="ou-btn ou-primary" disabled={busy} data-testid="run-simplify" onClick={() => onSimplify({ target_faces: target, max_error: maxErr || undefined })}>{t('run')}</button></div>
      </div>
      <div className="om-section">
        <h4>{t('remesh')}</h4>
        <p className="om-hint">{t('remeshHint')}</p>
        <div className="om-form">
          <label>{t('edgeLength')}</label><NumField label={t('edgeLength')} locale={locale} value={edge} min={0} onChange={setEdge} unit={u} testid="remesh-edge" />
          <label>{t('iterations')}</label><NumField label={t('iterations')} locale={locale} value={iters} min={1} max={20} int onChange={setIters} />
          <label>{t('featureAngle')}</label><NumField label={t('featureAngle')} locale={locale} value={feat} min={0} max={180} onChange={setFeat} />
        </div>
        <div className="om-actions"><span className="ou-grow" /><button className="ou-btn ou-primary" disabled={busy || !(edge > 0)} data-testid="run-remesh" onClick={() => onRemesh(edge, iters, feat)}>{t('run')}</button></div>
      </div>
      <div className="om-section">
        <h4>{t('smooth')}</h4>
        <p className="om-hint">{t('smoothHint')}</p>
        <div className="om-form">
          <label>{t('iterations')}</label><NumField label={t('iterations')} locale={locale} value={sIt} min={1} max={500} int onChange={setSIt} />
          <label>{t('lambda')}</label><NumField label="lambda" locale={locale} value={lam} min={0} max={1} onChange={setLam} />
          <label>{t('mu')}</label><NumField label="mu" locale={locale} value={mu} min={-1} max={0} onChange={setMu} />
        </div>
        <div className="om-actions"><span className="ou-grow" /><button className="ou-btn ou-primary" disabled={busy} data-testid="run-smooth" onClick={() => onSmooth(sIt, lam, mu)}>{t('run')}</button></div>
      </div>
      <div className="om-section">
        <h4>{t('booleans')}</h4>
        <p className="om-hint">{t('booleanHint')}</p>
        {others.length === 0 ? <div className="om-dim">{t('noOtherObject')}</div> : (
          <>
            <div className="om-form">
              <label>{t('booleanA')}</label><span className="ou-trunc">{o.name}</span>
              <label>{t('booleanB')}</label>
              <select className="ou-select" aria-label={t('booleanB')} value={b} onChange={(e) => setB(Number(e.target.value))} data-testid="bool-b">{others.map((x) => <option key={x.id} value={x.id}>{x.name}</option>)}</select>
              <label>{t('format')}</label>
              <select className="ou-select" aria-label={t('booleans')} value={op} onChange={(e) => setOp(e.target.value)} data-testid="bool-op">
                {['union', 'difference', 'intersection'].map((x) => <option key={x} value={x}>{t(`bool.${x}` as Key)}</option>)}
              </select>
            </div>
            <div className="om-actions"><span className="ou-grow" /><button className="ou-btn ou-primary" disabled={busy} data-testid="run-boolean" onClick={() => onBoolean(b, op)}>{t('run')}</button></div>
          </>
        )}
      </div>
      <div className="om-section">
        <h4>{t('icp')}</h4>
        <p className="om-hint">{t('icpHint')}</p>
        {others.length === 0 ? <div className="om-dim">{t('noOtherObject')}</div> : (
          <>
            <div className="om-form">
              <label>{t('icpSource')}</label><span className="ou-trunc">{o.name}</span>
              <label>{t('icpTarget')}</label>
              <select className="ou-select" aria-label={t('icpTarget')} value={b} onChange={(e) => setB(Number(e.target.value))} data-testid="icp-target">{others.map((x) => <option key={x.id} value={x.id}>{x.name}</option>)}</select>
              <label>{t('iterations')}</label><NumField label={t('icpIterations')} locale={locale} value={icpIt} min={1} max={500} int onChange={setIcpIt} />
            </div>
            <div className="om-actions"><span className="ou-grow" /><button className="ou-btn ou-primary" disabled={busy} data-testid="run-icp" onClick={() => onIcp(b, icpIt)}>{t('run')}</button></div>
            {icp && (
              <div className="ou-props" data-testid="icp-result">
                <Row k={t('icpRms')}>{fmtValue(icp.rms_before, locale)} → {fmtValue(icp.rms_after, locale)} {u}</Row>
                <Row k={t('icpIterations')}>{fmtCount(icp.iterations, locale)}{icp.converged ? '' : ` (${t('icpNotConverged')})`}</Row>
              </div>
            )}
          </>
        )}
      </div>
    </div>
  );
}

export function MeasurePanel({ c, o, measures, onRemove, onClear, section, setSection, sectionResult, overhang, onOverhang, shownOverhang, onToggleOverhang }: {
  c: C; o: ObjectSummary; measures: Measure[]; onRemove: (id: string) => void; onClear: () => void;
  section: { on: boolean; axis: 'x' | 'y' | 'z'; pos: number }; setSection: (s: { on: boolean; axis: 'x' | 'y' | 'z'; pos: number }) => void; sectionResult: Section | null;
  overhang: Overhang | null; onOverhang: (angle: number) => void; shownOverhang: boolean; onToggleOverhang: (on: boolean) => void;
}) {
  const { t, locale } = c;
  const [angle, setAngle] = useState(45);
  const ai = { x: 0, y: 1, z: 2 }[section.axis];
  const lo = o.bbox?.min[ai] ?? 0;
  const hi = o.bbox?.max[ai] ?? 1;
  const fmtM = (m: Measure) => (m.value === null ? t('noHitBehind') : m.kind === 'angle' ? fmtDeg(m.value, locale) : fmtLen(m.value, m.unit, locale));
  return (
    <div className="om-pane">
      <div className="om-section">
        <div className="om-actions"><h4>{t('measurements')}</h4><span className="ou-grow" /><button className="ou-btn" disabled={!measures.length} onClick={onClear}>{t('clearAll')}</button></div>
        {!measures.length ? <div className="om-dim">{t('noMeasures')}</div> : (
          <table className="ou-table ou-dense om-tight" data-testid="measures">
            <thead><tr><th>{t('col.type')}</th><th className="ou-num">{t('col.value')}</th><th>{t('dxdydz')}</th><th /></tr></thead>
            <tbody>{measures.map((m) => (
              <tr key={m.id} data-kind={m.kind}>
                <td>{t(`m.${m.kind}` as Key)}</td><td className="ou-num">{fmtM(m)}</td><td>{m.delta ? fmtV3(m.delta, locale) : ''}</td>
                <td className="om-run"><button className="ou-icon-btn" aria-label={t('remove')} onClick={() => onRemove(m.id)}><Icon name="x" /></button></td>
              </tr>
            ))}</tbody>
          </table>
        )}
      </div>
      <div className="om-section">
        <div className="om-actions"><h4>{t('section')}</h4><span className="ou-grow" />
          <label className="ou-check"><input type="checkbox" checked={section.on} onChange={(e) => setSection({ ...section, on: e.target.checked })} data-testid="section-on" />{t('sectionOn')}</label></div>
        <div className="om-form">
          <label>{t('axis')}</label>
          <select className="ou-select" aria-label={t('axis')} value={section.axis} onChange={(e) => { const ax = e.target.value as 'x' | 'y' | 'z'; const i = { x: 0, y: 1, z: 2 }[ax]; setSection({ ...section, axis: ax, pos: o.bbox ? (o.bbox.min[i] + o.bbox.max[i]) / 2 : 0 }); }} data-testid="section-axis">
            <option value="x">X</option><option value="y">Y</option><option value="z">Z</option>
          </select>
          <label>{t('position')}</label>
          <span className="om-col">
            <input type="range" aria-label={t('position')} min={lo} max={hi} step={(hi - lo) / 200 || 0.01} value={section.pos} onChange={(e) => setSection({ ...section, pos: Number(e.target.value) })} />
            <NumField label={t('position')} locale={locale} value={section.pos} onChange={(v) => setSection({ ...section, pos: v })} unit={unitAbbr(o.unit)} testid="section-pos" />
          </span>
        </div>
        {section.on && sectionResult && (
          <div className="ou-props" data-testid="section-result">
            <Row k={t('sectionArea')} testid="section-area">{fmtArea(sectionResult.area, o.unit, locale)}</Row>
            <Row k={t('sectionPerimeter')} testid="section-perimeter">{fmtLen(sectionResult.perimeter, o.unit, locale)}</Row>
            <Row k={t('sectionLoops')}>{fmtCount(sectionResult.loops.length, locale)}</Row>
            {sectionResult.open_chains > 0 && <div className="om-propnote">{t('sectionOpen', { n: sectionResult.open_chains })}</div>}
          </div>
        )}
      </div>
      <div className="om-section">
        <h4>{t('overhang')}</h4>
        <p className="om-hint">{t('overhangHint')}</p>
        <div className="om-form">
          <label>{t('overhangAngle')}</label><NumField label={t('overhangAngle')} locale={locale} value={angle} min={0} max={90} onChange={setAngle} testid="overhang-angle" />
        </div>
        <div className="om-actions">
          {overhang && <label className="ou-check"><input type="checkbox" checked={shownOverhang} onChange={(e) => onToggleOverhang(e.target.checked)} data-testid="show-overhang" />{t('showOnModel')}</label>}
          <span className="ou-grow" /><button className="ou-btn ou-primary" onClick={() => onOverhang(angle)} data-testid="run-overhang">{t('run')}</button>
        </div>
        {overhang && (
          <div data-testid="overhang-result">
            <div>{t('overhangResult', { n: fmtCount(overhang.faces, locale), a: fmtArea(overhang.area, o.unit, locale), p: fmtNumber(overhang.total_area ? (100 * overhang.area) / overhang.total_area : 0, locale, 1) })}</div>
            <div className="om-dim">{t('bedFaces', { n: fmtCount(overhang.bed_faces, locale) })}</div>
          </div>
        )}
      </div>
    </div>
  );
}

export function PrintPanel({ c, opts, setOpts, report, busy, onRun, onSave }: { c: C; opts: PrintOpts; setOpts: (o: PrintOpts) => void; report: PrintReport | null; busy: boolean; onRun: () => void; onSave: () => void }) {
  const { t, locale } = c;
  const fmtItem = (v: number | null, check: string) => {
    if (v === null) return '–';
    if (check === 'overhang' || check === 'build_volume') return `${fmtNumber(v, locale, 1)} %`;
    return `${fmtValue(v, locale)} mm`;
  };
  return (
    <div className="om-pane">
      <div className="om-section">
        <h4>{t('printCheck')}</h4>
        <p className="om-hint">{t('printHint')}</p>
        <div className="om-form">
          <label>{t('minWall')}</label><NumField label={t('minWall')} locale={locale} value={opts.min_wall_mm} min={0} onChange={(v) => setOpts({ ...opts, min_wall_mm: v })} testid="pc-min-wall" />
          <label>{t('overhangAngle')}</label><NumField label={t('overhangAngle')} locale={locale} value={opts.overhang_deg} min={0} max={90} onChange={(v) => setOpts({ ...opts, overhang_deg: v })} />
          <label>{t('maxOverhang')}</label><NumField label={t('maxOverhang')} locale={locale} value={opts.max_overhang_percent} min={0} max={100} onChange={(v) => setOpts({ ...opts, max_overhang_percent: v })} />
          <label>{t('minFeature')}</label><NumField label={t('minFeature')} locale={locale} value={opts.min_feature_mm} min={0} onChange={(v) => setOpts({ ...opts, min_feature_mm: v })} />
          <label>{t('buildVolume')}</label>
          <span className="om-col3">{[0, 1, 2].map((i) => <NumField key={i} label={`${t('buildVolume')} ${'XYZ'[i]}`} locale={locale} value={opts.build_mm[i]} min={0.001} onChange={(v) => setOpts({ ...opts, build_mm: opts.build_mm.map((x, k) => (k === i ? v : x)) as V3 })} testid={`pc-build-${'xyz'[i]}`} />)}</span>
        </div>
        <div className="om-actions"><button className="ou-btn" onClick={onSave} data-testid="pc-save">{t('saveDefaults')}</button><span className="ou-grow" /><button className="ou-btn ou-primary" disabled={busy} onClick={onRun} data-testid="pc-run">{t('runCheck')}</button></div>
      </div>
      {report && (
        <div className="om-section" data-testid="print-report">
          <div className={`ou-inline-msg ou-${report.verdict === 'fail' ? 'error' : report.verdict}`} data-testid="pc-verdict"><b>{t('verdict')}:</b> {t(`verdict.${report.verdict}` as Key)}</div>
          <table className="ou-table ou-dense om-tight om-pc">
            <thead><tr><th>{t('check')}</th><th>{t('status')}</th><th className="ou-num">{t('valueLimit')}</th></tr></thead>
            <tbody>{report.items.map((i) => (
              <tr key={i.check} data-check={i.check}>
                <td>{i.heuristic ? '~ ' : ''}{t(`pc.${i.check}` as Key)}{i.count ? ` (${fmtCount(i.count, locale)})` : ''}</td>
                <td><span className={`ou-badge ou-${i.status === 'fail' ? 'error' : i.status === 'unavailable' ? 'info' : i.status}`}>{t(`status.${i.status}` as Key)}</span></td>
                <td className="ou-num">{fmtItem(i.value, i.check)}{i.limit !== null ? ` / ${fmtItem(i.limit, i.check)}` : ''}</td>
              </tr>
            ))}</tbody>
          </table>
          <div className="om-dim">{t('heuristicMark')}</div>
        </div>
      )}
    </div>
  );
}

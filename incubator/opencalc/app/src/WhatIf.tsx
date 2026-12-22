import { useEffect, useId, useRef, useState } from 'react';
import { api, isDesktop, type CalcDef, type Column, type Lang, type Sweep, type SweepArgs } from './api';
import type { Key } from './i18n';
import { joinPath, nextFileName, plain, runs, safeFileName, tickText, ticks, varyOptions, type Form } from './model';
import { M } from './Result';
import { Icon, type Toast } from './ui';

type Tr = (k: Key, v?: Record<string, string | number>) => string;

const title = (c: Column) => `${c.label}${c.sym ? ` ${plain(c.sym)}` : ''}${c.unit ? ` [${c.unit}]` : ''}`;
const withUnit = (text: string, unit: string) => (unit ? `${text}${unit === '°' ? '' : ' '}${unit}` : text);

function useWidth() {
  const ref = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(0);
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const o = new ResizeObserver(() => setWidth(Math.floor(el.clientWidth)));
    o.observe(el);
    return () => o.disconnect();
  }, []);
  return [ref, width] as const;
}

function Chart({ s, col, lang, t }: { s: Sweep; col: number; lang: Lang; t: Tr }) {
  const [ref, width] = useWidth();
  const [hover, setHover] = useState<number | null>(null);
  useEffect(() => setHover(null), [s, col]);
  const H = 270;
  const c = s.columns[col];
  const rows = s.rows;
  const y = (i: number) => rows[i].cells[col]?.value;
  const vals = rows.flatMap((_, i) => y(i) ?? []);
  const yt = ticks(Math.min(...vals), Math.max(...vals), 5);
  const yStep = yt[1] - yt[0];
  const labels = yt.map((v) => tickText(v, yStep, lang));
  const pad = { l: Math.max(38, Math.max(...labels.map((x) => x.length)) * 7 + 14), r: 16, t: 42, b: 42 };
  const pw = Math.max(40, width - pad.l - pad.r);
  const ph = H - pad.t - pad.b;
  const X = (v: number) => pad.l + ((v - s.from) / (s.to - s.from)) * pw;
  const Y = (v: number) => pad.t + (1 - (v - yt[0]) / (yt[yt.length - 1] - yt[0])) * ph;
  const xt = ticks(s.from, s.to, Math.max(2, Math.floor(pw / 80))).filter((v) => v >= s.from && v <= s.to);
  const parts = runs(rows, (r) => r.cells[col] !== null && r.cells[col] !== undefined);
  const mid = (a: number, b: number) => (X(rows[a].x) + X(rows[b].x)) / 2;
  const now = rows.findIndex((r) => r.current);
  const anchor = (x: number) => (x < pad.l + 80 ? 'start' : x > width - 96 ? 'end' : 'middle');
  const over = (e: React.PointerEvent<SVGSVGElement>) => {
    const px = e.clientX - e.currentTarget.getBoundingClientRect().left;
    let best = 0;
    rows.forEach((r, i) => { if (Math.abs(X(r.x) - px) < Math.abs(X(rows[best].x) - px)) best = i; });
    setHover(best);
  };
  const key = (e: React.KeyboardEvent) => {
    const d = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0;
    if (!d) return;
    e.preventDefault();
    setHover((h) => Math.max(0, Math.min(rows.length - 1, h === null ? Math.max(0, now) : h + d)));
  };
  const hx = hover === null ? 0 : X(rows[hover].x);
  const hy = hover === null ? undefined : y(hover);
  return (
    <div className="oc-chart" ref={ref}>
      {width > 0 && vals.length > 0 && (
        <svg width={width} height={H} role="img" tabIndex={0} aria-label={t('chartLabel', { y: title(c), x: title(s.input) })}
          onPointerMove={over} onPointerDown={over} onPointerLeave={() => setHover(null)} onBlur={() => setHover(null)} onKeyDown={key}>
          <g className="oc-gap">
            {parts.filter((p) => !p.ok).map((p) => {
              const a = p.from === 0 ? pad.l : mid(p.from - 1, p.from);
              const b = p.to === rows.length - 1 ? pad.l + pw : mid(p.to, p.to + 1);
              return (
                <g key={p.from}>
                  <rect x={a} y={pad.t} width={Math.max(0, b - a)} height={ph} />
                  {b - a > 84 && <text x={(a + b) / 2} y={pad.t + ph / 2} textAnchor="middle">{t('gap')}</text>}
                </g>
              );
            })}
          </g>
          <g className="oc-grid">{yt.map((v) => <line key={v} x1={pad.l} x2={pad.l + pw} y1={Y(v)} y2={Y(v)} />)}</g>
          {yt.map((v, i) => <text key={v} x={pad.l - 6} y={Y(v) + 4} textAnchor="end">{labels[i]}</text>)}
          {xt.map((v) => <text key={v} x={X(v)} y={pad.t + ph + 15} textAnchor="middle">{tickText(v, xt.length > 1 ? xt[1] - xt[0] : 1, lang)}</text>)}
          <text className="oc-axis-title" x={8} y={16}>{title(c)}</text>
          <text className="oc-axis-title" x={width - pad.r} y={H - 8} textAnchor="end">{title(s.input)}</text>
          {parts.filter((p) => p.ok).map((p) => (p.from === p.to
            ? <circle key={p.from} className="oc-dot" cx={X(rows[p.from].x)} cy={Y(y(p.from)!)} r={4} />
            : <polyline key={p.from} className="oc-line" points={rows.slice(p.from, p.to + 1).map((r, i) => `${X(r.x).toFixed(1)},${Y(y(p.from + i)!).toFixed(1)}`).join(' ')} />))}
          {now >= 0 && (
            <g className="oc-current">
              <line className="oc-now" x1={X(rows[now].x)} x2={X(rows[now].x)} y1={pad.t - 6} y2={pad.t + ph} />
              <text className="oc-now-text" x={X(rows[now].x)} y={pad.t - 10} textAnchor={anchor(X(rows[now].x))}>{t('currentIs', { v: s.current ?? '' })}</text>
              {y(now) !== undefined && <circle className="oc-now-dot" cx={X(rows[now].x)} cy={Y(y(now)!)} r={5} />}
            </g>
          )}
          {hover !== null && (
            <>
              <line className="oc-cross" x1={hx} x2={hx} y1={pad.t} y2={pad.t + ph} />
              {hy !== undefined && <circle className="oc-dot" cx={hx} cy={Y(hy)} r={5} />}
            </>
          )}
        </svg>
      )}
      {hover !== null && (
        <div className="oc-tip" role="status" style={{ top: pad.t + 4, ...(hx > width / 2 ? { right: width - hx + 10 } : { left: hx + 10 }) }}>
          <b>{plain(s.input.sym)} = {withUnit(rows[hover].text, s.input.unit)}</b>
          {rows[hover].cells[col] ? `${plain(c.sym)} = ${withUnit(rows[hover].cells[col]!.text, c.unit)}` : rows[hover].reason || t('gap')}
        </div>
      )}
    </div>
  );
}

function CsvDialog({ args, name, rows, t, fail, toast, close }: {
  args: SweepArgs; name: string; rows: number; t: Tr; fail: (e: unknown) => void; toast: (x: Omit<Toast, 'id'>) => void; close: () => void;
}) {
  const [path, setPath] = useState('');
  const [dir, setDir] = useState('');
  const [exists, setExists] = useState(false);
  const [busy, setBusy] = useState(false);
  useEffect(() => { const set = (d: string) => { setDir(d); setPath(joinPath(d, name)); }; api.exportDir().then((d) => set(d ?? ''), () => set('')); }, [name]);
  const run = async () => {
    setBusy(true);
    try {
      const r = await api.exportCsv({ ...args, path });
      toast({ kind: 'ok', title: t('csvExported'), text: t('csvExportedText', { path: r.path, rows: r.rows }) });
      close();
    } catch (e) {
      if (String((e as Error)?.message ?? e).startsWith('exists:')) { setExists(true); setPath(nextFileName(path)); } else fail(e);
    } finally { setBusy(false); }
  };
  const browse = async () => {
    try { const p = await api.pickCsv(name, dir); if (p) { setPath(p); setExists(false); } } catch (e) { fail(e); }
  };
  return (
    <dialog className="ou-dialog oc-export oc-csv" ref={(el) => { if (el && !el.open) el.showModal(); }} onClose={close} aria-labelledby="csv-title">
      <header id="csv-title">{t('csvTitle')}</header>
      <div className="ou-dialog-body">
        <label className="ou-field"><span className="ou-label">{t('file')}</span>
          <span className="oc-path-row">
            <input className="ou-input ou-mono oc-csv-path" aria-label={t('file')} value={path} spellCheck={false} onChange={(e) => { setPath(e.target.value); setExists(false); }} />
            {isDesktop() && <button type="button" className="ou-btn" onClick={() => void browse()}><Icon name="folder" />{t('browse')}</button>}
          </span>
        </label>
        {exists && <p className="ou-inline-msg ou-warn oc-csv-exists" role="alert"><Icon name="alert" />{t('csvExists')}</p>}
      </div>
      <footer>
        <button className="ou-btn" onClick={close}>{t('cancel')}</button>
        <button className="ou-btn ou-primary oc-do-csv" disabled={busy || !path.trim() || !rows} onClick={() => void run()}><Icon name="download" />{t('export')}</button>
      </footer>
    </dialog>
  );
}

export function WhatIfPane({ def, form, lang, digits, points, t, fail, toast }: {
  def: CalcDef; form: Form; lang: Lang; digits: number; points: { min: number; max: number; default: number }; t: Tr;
  fail: (e: unknown) => void; toast: (x: Omit<Toast, 'id'>) => void;
}) {
  const id = useId();
  const options = varyOptions(def, form.mode, form.values);
  const [pick, setPick] = useState('');
  const [range, setRange] = useState({ for: '', from: '', to: '' });
  const [count, setCount] = useState(String(points.default));
  const [out, setOut] = useState('');
  const [s, setS] = useState<Sweep | null>(null);
  const [csv, setCsv] = useState(false);
  const seq = useRef(0);
  const vary = options.find((o) => o.key === pick) ?? options[0];
  const scope = vary ? `${vary.key} ${vary.unit}` : '';
  const { from, to } = range.for === scope ? range : { from: '', to: '' };
  const args: SweepArgs | null = vary ? { calc: def.id, mode: form.mode, inputs: form.values, vary: vary.key, from, to, points: /^\d{1,6}$/.test(count.trim()) ? Number(count) : 0, lang, digits } : null;
  const request = JSON.stringify(args);
  useEffect(() => {
    const n = ++seq.current;
    if (!args) { setS(null); return; }
    const h = setTimeout(() => {
      api.sweep(args).then((r) => { if (n === seq.current) setS(r); }, (e) => { if (n === seq.current) { setS(null); fail(e); } });
    }, 150);
    return () => clearTimeout(h);
  }, [request, fail]);
  if (!vary || !args) return <div className="oc-study"><p>{t('nothingToVary')}</p></div>;
  const shown = s && s.input.key === vary.key ? s : null;
  const bad = (k: string) => !!shown?.errors.some((e) => e.key === k);
  const setEnd = (k: 'from' | 'to', v: string) => setRange({ for: scope, from, to, [k]: v });
  const plot = shown?.columns.flatMap((c, i) => (c.textual ? [] : [i])) ?? [];
  const col = plot.find((i) => shown!.columns[i].key === out) ?? plot[0];
  const failed = shown?.rows.filter((r) => !r.ok) ?? [];
  const reasons = [...new Set(failed.map((r) => r.reason))];
  return (
    <div className="oc-study oc-whatif">
      <div className="oc-controls">
        <label><span className="ou-label">{t('vary')}</span>
          <select className="ou-select oc-vary" value={vary.key} onChange={(e) => setPick(e.target.value)}>
            {options.map((o) => <option key={o.key} value={o.key}>{plain(o.sym)} · {o.label}</option>)}
          </select></label>
        {(['from', 'to'] as const).map((k) => (
          <label key={k}><span className="ou-label">{t('range')} {t(k)}</span>
            <span className="oc-with-unit">
              <input id={`${id}-${k}`} className={`ou-input oc-${k}`} inputMode="decimal" autoComplete="off" spellCheck={false} aria-invalid={bad(k)} value={k === 'from' ? from : to}
                placeholder={shown ? (k === 'from' ? shown.from_text : shown.to_text) : t('auto')} onChange={(e) => setEnd(k, e.target.value)} />
              {vary.unit}
            </span></label>
        ))}
        <label><span className="ou-label">{t('points')}</span>
          <input className="ou-input oc-points" inputMode="numeric" autoComplete="off" aria-invalid={bad('points')} value={count} onChange={(e) => setCount(e.target.value)} /></label>
        {plot.length > 1 && (
          <label><span className="ou-label">{t('resultPick')}</span>
            <select className="ou-select oc-out" value={shown!.columns[col].key} onChange={(e) => setOut(e.target.value)}>
              {plot.map((i) => <option key={i} value={shown!.columns[i].key}>{plain(shown!.columns[i].sym)} · {shown!.columns[i].label}</option>)}
            </select></label>
        )}
        <button type="button" className="ou-btn oc-csv-btn" disabled={!shown?.rows.length} onClick={() => setCsv(true)}><Icon name="download" />{t('csv')}</button>
      </div>
      <p>{t('sweepHint')}</p>
      {!!shown?.errors.length && <ul className="oc-field-errors" role="alert">{shown.errors.map((e, i) => <li key={i}><Icon name="alert" />{e.message}</li>)}</ul>}
      {shown && !shown.errors.length && (
        <>
          {plot.length ? <Chart s={shown} col={col} lang={lang} t={t} /> : (
            <div className="oc-empty-result oc-no-points"><Icon name="alert" /><b>{t('noPoints')}</b>{reasons.map((r) => <span key={r}>{r}</span>)}</div>
          )}
          {shown.current && !shown.current_in_range && <p className="oc-outside">{t('currentOutside', { v: shown.current })}</p>}
          {plot.length > 0 && failed.length > 0 && <p className="oc-gap-note">{t('gaps', { n: failed.length, m: shown.rows.length })}</p>}
          {plot.length > 0 && (
            <div className="oc-xscroll">
              <table className="ou-table ou-dense oc-sweep">
                <thead><tr>
                  {[shown.input, ...shown.columns].map((c, i) => <th key={i} className={c.textual ? 'oc-text' : ''} title={title(c)}><M s={c.sym || c.label} />{c.unit && ` [${c.unit}]`}</th>)}
                  <th className="oc-why">{t('noteCol')}</th>
                </tr></thead>
                <tbody>
                  {shown.rows.map((r) => (
                    <tr key={r.x} aria-current={r.current || undefined} data-ok={r.ok}>
                      <td>{r.text}</td>
                      {r.cells.map((c, i) => <td key={i} className={shown.columns[i].textual ? 'oc-text' : ''}>{c?.text ?? '–'}</td>)}
                      <td className="oc-why">{[r.current ? t('currentRow') : '', r.reason].filter(Boolean).join(': ')}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </>
      )}
      {csv && <CsvDialog args={args} name={`${safeFileName(`${def.title} - ${plain(vary.sym)}`)}.csv`} rows={shown?.rows.length ?? 0} t={t} fail={fail} toast={toast} close={() => setCsv(false)} />}
    </div>
  );
}

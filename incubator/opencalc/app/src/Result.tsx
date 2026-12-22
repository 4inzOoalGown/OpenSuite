import type { Outcome } from './api';
import type { Key } from './i18n';
import { fieldErrors, segments } from './model';
import { Icon } from './ui';

type Tr = (k: Key, v?: Record<string, string | number>) => string;

export function M({ s, className }: { s: string; className?: string }) {
  return (
    <span className={className}>
      {segments(s).map((x, i) => (x.sub ? <sub key={i}>{x.text}</sub> : <span key={i}>{x.text}</span>))}
    </span>
  );
}

const BAND_COLORS: Record<string, string> = {
  black: '#111111', brown: '#7a4320', red: '#cf2a22', orange: '#ee7d1a', yellow: '#f2ce1b', green: '#2f8f3e', blue: '#2458c5', violet: '#7d3fa8', grey: '#8a8a8a', white: '#ffffff', gold: '#c49a3a', silver: '#c4c8cc',
};

function Bands({ bands, label }: { bands: string[]; label: string }) {
  const last = bands.length - (bands.length === 6 ? 2 : 1);
  return (
    <svg className="oc-bands" viewBox="0 0 220 48" role="img" aria-label={`${label}: ${bands.join(', ')}`}>
      <path className="oc-lead" d="M0 24h220" />
      <rect className="oc-body" x="30" y="6" width="160" height="36" rx="10" />
      {bands.map((b, i) => <rect key={i} className="oc-band" x={46 + i * 18 + (i >= last ? 26 : 0)} y="6" width="10" height="36" fill={BAND_COLORS[b]} />)}
    </svg>
  );
}

export function ResultPane({ o, empty, t }: { o: Outcome | null; empty: boolean; t: Tr }) {
  if (!o) return <div className="oc-result-body" />;
  const L = (k: string) => o.labels[k] ?? k;
  const errs = fieldErrors(o);
  return (
    <div className="oc-result-body">
      <header className="oc-result-head">
        <b>{o.title}</b>
        {o.mode_label && <span>{o.mode_label}</span>}
      </header>
      {!!o.bands?.length && <Bands bands={o.bands} label={t('colorBands')} />}
      {!o.ok ? (
        empty || !errs.invalid.length ? (
          <div className="oc-empty-result">
            <Icon name="filter" />
            <b>{t('enterValues')}</b>
            <span>{t('enterValuesHint')}</span>
            {!empty && errs.missing.length > 0 && (
              <ul className="oc-missing">{errs.missing.map((m, i) => <li key={i}>{m}</li>)}</ul>
            )}
          </div>
        ) : (
          <section className="oc-sec oc-errors" role="alert">
            <h3>{t('invalidInputs')}</h3>
            <ul>{[...errs.invalid, ...errs.missing].map((m, i) => <li key={i}>{m}</li>)}</ul>
          </section>
        )
      ) : (
        <>
          <section className="oc-sec oc-given">
            <h3>{L('sec.given')}</h3>
            <table className="ou-table oc-table">
              <colgroup><col className="oc-c-sym" /><col /><col className="oc-c-val" /></colgroup>
              <thead><tr><th>{L('col.symbol')}</th><th>{L('col.quantity')}</th><th>{L('col.value')}</th></tr></thead>
              <tbody>
                {o.given.map((g) => (
                  <tr key={g.key}>
                    <td><M s={g.sym} className="oc-sym" /></td>
                    <td>{g.label}{g.note && <span className="oc-note" title={g.note}> · {g.note}</span>}</td>
                    <td className="oc-val">{g.text}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </section>
          <section className="oc-sec oc-wanted">
            <h3>{L('sec.wanted')}</h3>
            <p>{o.wanted.map((w, i) => <span key={w.key}>{i > 0 && ', '}<M s={w.sym} className="oc-sym" /> ({w.label})</span>)}</p>
          </section>
          {o.conversions.length > 0 && (
            <section className="oc-sec oc-conversions">
              <h3>{L('sec.conversions')}</h3>
              <ul className="oc-math-list">{o.conversions.map((c, i) => <li key={i}><M s={c} /></li>)}</ul>
            </section>
          )}
          <section className="oc-sec oc-steps">
            <h3>{L('sec.steps')}</h3>
            <ol>
              {o.steps.map((s) => (
                <li key={s.key} className={s.final ? 'oc-final' : ''} data-key={s.key}>
                  <div className="oc-step-title">{s.label}</div>
                  <div className="oc-step-grid">
                    <span>{L('step.formula')}</span><M s={s.formula} className="oc-math" />
                    <span>{L('step.substituted')}</span><M s={s.substituted} className="oc-math" />
                    <span>{L('step.result')}</span><M s={s.result} className="oc-math oc-step-result" />
                  </div>
                </li>
              ))}
            </ol>
          </section>
          <section className="oc-sec oc-results">
            <h3>{L('sec.results')}</h3>
            <table className="ou-table oc-table">
              <colgroup><col /><col className="oc-c-res" /><col className="oc-c-prec" /></colgroup>
              <tbody>
                {o.results.map((r) => (
                  <tr key={r.key} data-key={r.key}>
                    <td>{r.label}</td>
                    <td className="oc-res"><M s={r.sym} /> {r.sign} <b>{r.text}</b></td>
                    <td className="oc-prec">{r.precision}</td>
                  </tr>
                ))}
              </tbody>
            </table>
            <p className="oc-small">{o.precision_note}</p>
          </section>
          <section className="oc-sec oc-assumptions">
            <h3>{L('sec.assumptions')}</h3>
            <ul>{o.assumptions.map((a, i) => <li key={i}>{a}</li>)}</ul>
          </section>
        </>
      )}
    </div>
  );
}

import { useEffect, useState, type ReactNode } from 'react';
import { api, type CodingBody, type CodingDiff, type CodingInfo, type CodingProgress } from './api';
import { fmtDate, fmtNumber, type Locale } from './model';
import type { Tr } from './i18n';
import { Icon } from './ui';

export const hexGroups = (s: string) => s.replace(/(..)(?=.)/g, '$1 ');

export function hexParts(own: string, other: string | null) {
  return (own.match(/../g) ?? []).map((x, i) => ({ x, d: other === null || other.slice(i * 2, i * 2 + 2) !== x }));
}

function Hex({ own, other }: { own: string | null; other: string | null }) {
  if (own === null) return <span className="ob-na">–</span>;
  return <span className="ob-hex">{hexParts(own, other).map((p, i) => <span key={i} className={p.d ? 'ob-hex-d' : undefined}>{p.x}{' '}</span>)}</span>;
}

export function CodingMain({ t, tErr, locale, head, connected, progress, list, sel, setSel, onStart, onStop, goConnect, onKeyDown }: {
  t: Tr; tErr: (e: unknown) => string; locale: Locale; head: (title: string, sub: string, tools?: ReactNode) => ReactNode; connected: boolean;
  progress: CodingProgress | null; list: CodingInfo[]; sel: number | null; setSel: (id: number) => void;
  onStart: (profile: string, deep: boolean) => void; onStop: () => void; goConnect: () => void; onKeyDown: (e: React.KeyboardEvent) => void;
}) {
  const [profile, setProfile] = useState('auto');
  const [deep, setDeep] = useState(false);
  const run = !!progress?.running;
  const pct = progress?.total ? Math.min(100, (progress.done / progress.total) * 100) : 0;
  return (
    <>
      {head(t('view.coding'), t('codingSub', { n: list.length }))}
      <div className="ob-coding-top">
        <div className="ob-coding-bar">
          <select className="ou-select" aria-label={t('codingProfile')} value={profile} disabled={run} onChange={(e) => setProfile(e.target.value)}>
            <option value="auto">{t('codingAuto')}</option>
            <option value="bmw_e">{t('cp.bmw_e')}</option>
            <option value="kwp">{t('cp.kwp')}</option>
          </select>
          <label className="ou-check" title={t('codingDeepHint')}><input type="checkbox" checked={deep} disabled={run} onChange={(e) => setDeep(e.target.checked)} />{t('codingDeep')}</label>
          <span className="ou-grow" />
          {run
            ? <button className="ou-btn" data-testid="coding-stop" onClick={onStop}><Icon name="stop" />{t('codingStop')}</button>
            : connected
              ? <button className="ou-btn ou-primary" data-testid="coding-start" onClick={() => onStart(profile, deep)}><Icon name="download" />{t('codingStart')}</button>
              : <button className="ou-btn ou-primary" onClick={goConnect}>{t('goConnect')}</button>}
        </div>
        {run && progress ? (
          <div data-testid="coding-progress" role="status">
            <div className="ou-progress"><span style={{ width: `${pct}%` }} /></div>
            <p className="ob-note">{t(progress.phase === 'units' ? 'codingFind' : 'codingRead', { u: progress.unit ?? '–', n: progress.units, v: fmtNumber(progress.values, locale) })}</p>
          </div>
        ) : <p className="ob-note">{t(deep ? 'codingDeepHint' : 'codingHint')}</p>}
        {!run && progress?.error && <div className="ou-inline-msg ou-error" role="alert">{tErr(progress.error)}</div>}
      </div>
      <div className="ou-panel-body ob-tablewrap" tabIndex={0} onKeyDown={onKeyDown} aria-label={t('view.coding')}>
        {!list.length ? <div className="ou-empty"><Icon name="file" /><b>{t('codingNone')}</b><span>{t('codingNoneHint')}</span></div> : (
          <table className="ou-table" data-testid="coding-table">
            <colgroup><col className="ob-c-id" /><col className="ob-c-date" /><col /><col className="ob-c-n" /><col className="ob-c-n" /><col className="ob-c-kind" /></colgroup>
            <thead><tr><th className="ou-num">#</th><th>{t('col.created')}</th><th>{t('vin')}</th><th className="ou-num">{t('codingUnits')}</th><th className="ou-num">{t('codingCount')}</th><th>{t('codingState')}</th></tr></thead>
            <tbody>{list.map((c) => (
              <tr key={c.id} data-key={c.id} aria-selected={c.id === sel} onClick={() => setSel(c.id)}>
                <td className="ou-num">{c.id}</td>
                <td>{fmtDate(c.created, locale)}</td>
                <td className="ou-mono">{c.vin ?? <span className="ob-na">{t('vinNoneShort')}</span>}</td>
                <td className="ou-num">{fmtNumber(c.units, locale)}</td>
                <td className="ou-num">{fmtNumber(c.values, locale)}</td>
                <td>{c.complete ? t('codingDone') : <span className="ob-warn">{t('codingPart')}</span>}</td>
              </tr>
            ))}</tbody>
          </table>
        )}
      </div>
    </>
  );
}

export function CodingDetails({ t, fail, locale, id, list, onExport, onDelete }: {
  t: Tr; fail: (e: unknown) => void; locale: Locale; id: number | null; list: CodingInfo[]; onExport: (id: number) => void; onDelete: (c: CodingInfo) => void;
}) {
  const [body, setBody] = useState<CodingBody | null>(null);
  const [other, setOther] = useState<number | null>(null);
  const [diff, setDiff] = useState<CodingDiff | null>(null);
  useEffect(() => {
    let live = true;
    setBody(null); setOther(null);
    if (id !== null) api.codingGet(id).then((b) => { if (live) setBody(b); }, fail);
    return () => { live = false; };
  }, [id]);
  useEffect(() => {
    let live = true;
    setDiff(null);
    if (id !== null && other !== null) api.codingDiff(other, id).then((d) => { if (live) setDiff(d); }, fail);
    return () => { live = false; };
  }, [other]);
  const c = list.find((x) => x.id === id);
  if (!c) return <div className="ob-details-body"><p className="ob-note">{t('codingPick')}</p><p className="ob-note">{t('codingLimits')}</p></div>;
  const rest = list.filter((x) => x.id !== c.id);
  return (
    <div className="ob-details-body" data-testid="coding-details">
      <div className="ob-dhead"><b>{t('codingN', { n: c.id })}</b>{c.simulated && <span className="ou-badge ou-info">{t('simulator')}</span>}</div>
      <div className="ob-actions">
        <button className="ou-btn ou-primary" onClick={() => onExport(c.id)}><Icon name="download" />{t('export')}</button>
        <button className="ou-btn ou-danger" onClick={() => onDelete(c)}><Icon name="trash" />{t('delete')}</button>
      </div>
      {!c.complete && <p className="ou-inline-msg ou-warn">{t('codingPartHint')}</p>}
      <label className="ob-coding-cmp"><span className="ou-label">{t('codingCompare')}</span>
        <select className="ou-select" aria-label={t('codingCompare')} value={other ?? ''} disabled={!rest.length} onChange={(e) => setOther(e.target.value ? Number(e.target.value) : null)}>
          <option value="">–</option>
          {rest.map((x) => <option key={x.id} value={x.id}>{`#${x.id} · ${fmtDate(x.created, locale)}`}</option>)}
        </select>
      </label>
      {diff ? (
        <div data-testid="coding-diff">
          {!diff.same_vin && <p className="ou-inline-msg ou-warn">{t('codingOtherVin')}</p>}
          <p className="ob-note">{t('codingDiffSum', { n: diff.rows.length, s: fmtNumber(diff.same, locale) })}</p>
          {diff.rows.map((r) => (
            <div key={`${r.addr}-${r.id}`} className="ob-coding-row">
              <b>{r.addr}{r.name ? ` ${r.name}` : ''} · {hexGroups(r.id)}</b>
              <span>#{other}</span><Hex own={r.a} other={r.b} />
              <span>#{c.id}</span><Hex own={r.b} other={r.a} />
            </div>
          ))}
        </div>
      ) : body?.units.map((u) => (
        <details key={u.addr} className="ob-unit" data-unit={u.addr}>
          <summary><b className="ou-mono">{u.addr}</b> {u.name ?? t('codingUnknown')}<span className="ou-count">{fmtNumber(u.coding.length, locale)}</span></summary>
          {u.refused && <p className="ob-note">{t('codingRefused', { c: u.refused })}</p>}
          {u.gaps > 0 && <p className="ob-note">{t('codingGaps', { n: u.gaps })}</p>}
          {([['codingIdent', u.ident], ['codingValues', u.coding]] as const).map(([k, l]) => l.length > 0 && (
            <div key={k}>
              <h4>{t(k)}</h4>
              {l.map((i) => <div key={i.id} className="ob-coding-row"><span>{hexGroups(i.id)}</span><span className="ob-hex">{hexGroups(i.data)}</span></div>)}
            </div>
          ))}
          {u.scanned && <p className="ob-note">{t('codingScanned', { r: u.scanned })}</p>}
        </details>
      ))}
      <p className="ob-note">{t('codingLimits')}</p>
    </div>
  );
}

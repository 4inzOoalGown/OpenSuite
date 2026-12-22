import type { Asset, Moved } from './api';
import type { Key, Tr } from './i18n';
import { fmtBytes, fmtDate, fmtNumber, type Locale } from './model';

export function MovedView({ m, sel, busy, onSelect, onSame, thumb, t, locale }: {
  m: Moved; sel: number[]; busy: boolean; onSelect: (id: number) => void; onSame: (missing: Asset, present: Asset) => void;
  thumb: (a: Asset, cls: string) => React.ReactNode; t: Tr; locale: Locale;
}) {
  return (
    <div className="oa-moved">
      <p className="oa-help">{t('movedHelp')}</p>
      {!m.open.length && <p className="oa-help" data-testid="moved-none">{t('empty.moved')}</p>}
      {m.open.map((o) => (
        <section key={o.missing.id} className="oa-movecard" data-testid="move-open">
          <div className="oa-movehead" onClick={() => onSelect(o.missing.id)} aria-selected={sel.includes(o.missing.id)}>
            <span className="ou-badge ou-warn">{t('status.missing')}</span>
            <span className="ou-mono oa-trunc oa-tail" title={o.missing.path}><bdi>{o.missing.path}</bdi></span>
            {o.missing.rating > 0 && <span className="oa-rate">{'★'.repeat(o.missing.rating)}</span>}
          </div>
          {o.missing.tags.length > 0 && <div className="oa-movetags">{o.missing.tags.map((x) => <span key={x} className="oa-tag">{x}</span>)}</div>}
          <p className="oa-help">{t(`moveWhy.${o.reason}` as Key)}</p>
          <ul className="oa-movelist">
            {o.present.map((p) => (
              <li key={p.id} aria-selected={sel.includes(p.id)} onClick={() => onSelect(p.id)}>
                {thumb(p, 'oa-lthumb')}
                <span className="ou-mono oa-trunc oa-tail" title={p.path}><bdi>{p.path}</bdi></span>
                <span className="ou-muted oa-movefacts">{fmtBytes(p.size, locale)} · {fmtDate(p.mtime, locale)}</span>
                <button className="ou-btn oa-small" disabled={busy} onClick={(e) => { e.stopPropagation(); onSame(o.missing, p); }}>{t('sameFile')}</button>
              </li>
            ))}
          </ul>
        </section>
      ))}
      {m.total > m.open.length && <p className="oa-help">{t('firstShown', { n: fmtNumber(m.open.length, locale) })}</p>}
      {m.recent.length > 0 && <>
        <h4>{t('movedRecent')}</h4>
        <ul className="oa-movelist oa-moverecent" data-testid="move-recent">
          {m.recent.map((r, i) => (
            <li key={i} aria-selected={r.known && sel.includes(r.asset_id)} onClick={() => { if (r.known) onSelect(r.asset_id); }}>
              <span className="oa-movepair"><span className="ou-mono oa-trunc oa-tail ou-muted" title={r.from}><bdi>{r.from}</bdi></span><span className="ou-mono oa-trunc oa-tail" title={r.to}><bdi>{r.to}</bdi></span></span>
              <span className="ou-badge">{t(r.auto ? 'moveAuto' : 'moveByHand')}</span>
              <span className="ou-muted oa-movefacts">{fmtDate(r.at, locale)}</span>
            </li>
          ))}
        </ul>
      </>}
    </div>
  );
}

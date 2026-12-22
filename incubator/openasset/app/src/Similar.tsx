import type { Asset, LikeResult, SimilarGroup } from './api';
import type { Key, Tr } from './i18n';
import { fmtBytes, fmtNumber, summaryLine, type Level, type Locale } from './model';

export const LEVELS: Level[] = ['strict', 'normal', 'loose'];

export interface CardProps {
  sel: number[]; t: Tr; locale: Locale;
  thumb: (a: Asset, cls: string) => React.ReactNode;
  onClick: (e: React.MouseEvent, id: number) => void; onOpen: (a: Asset) => void; onMenu: (e: React.MouseEvent, id: number) => void;
}

export function LevelSelect({ value, onSet, t }: { value: Level; onSet: (l: Level) => void; t: Tr }) {
  return (
    <label className="oa-level">{t('level')}
      <select className="ou-select" aria-label={t('level')} value={value} onChange={(e) => onSet(e.target.value as Level)}>
        {LEVELS.map((l) => <option key={l} value={l}>{t(`level.${l}` as Key)}</option>)}
      </select>
    </label>
  );
}

function Card({ a, note, p }: { a: Asset; note?: string; p: CardProps }) {
  return (
    <div data-id={a.id} role="option" aria-selected={p.sel.includes(a.id)} className="oa-tile oa-simcard" title={a.path}
      onClick={(e) => p.onClick(e, a.id)} onDoubleClick={() => p.onOpen(a)} onContextMenu={(e) => p.onMenu(e, a.id)}>
      {p.thumb(a, 'oa-tthumb')}
      <div className="oa-tname">{a.name}</div>
      <div className="oa-simfacts"><b>{a.format.toUpperCase()}</b><span>{summaryLine(a, p.locale) || '–'} px</span><span>{fmtBytes(a.size, p.locale)}</span></div>
      <div className="oa-simdir oa-tail"><bdi>{a.path.slice(0, -a.name.length - 1)}</bdi></div>
      {(note || a.duplicates > 0) && (
        <div className="oa-simnote">{note && <span className="ou-badge ou-info">{note}</span>}{a.duplicates > 0 && <span className="oa-dupmark" title={p.t('duplicatesN', { n: a.duplicates })}>×{a.duplicates + 1}</span>}</div>
      )}
    </div>
  );
}

export function SimilarGroups({ groups, total, more, ...p }: CardProps & { groups: SimilarGroup[]; total: number; more: () => void }) {
  const { t, locale } = p;
  if (!groups.length) return <div className="ou-empty"><b>{t('empty.similar')}</b><span>{t('similarHelp')}</span></div>;
  return (
    <div className="oa-simlist">
      <p className="oa-help">{t('similarHelp')}</p>
      {groups.map((g) => (
        <section key={g.items[0]?.id} className="oa-simgroup" data-testid="similar-group">
          <h4>{t('groupLooksSimilar', { n: fmtNumber(g.count, locale) })}{g.count > g.items.length && <span className="ou-muted"> {t('firstShown', { n: g.items.length })}</span>}</h4>
          <div className="oa-simrow" role="listbox" aria-multiselectable="true" aria-label={t('groupLooksSimilar', { n: fmtNumber(g.count, locale) })}>
            {g.items.map((a, i) => <Card key={a.id} a={a} p={p} note={i === 0 ? t('mostPixels') : undefined} />)}
          </div>
        </section>
      ))}
      {total > groups.length && <div className="oa-more"><button className="ou-btn" onClick={more}>{t('showMore', { n: fmtNumber(groups.length, locale), m: fmtNumber(total, locale) })}</button></div>}
    </div>
  );
}

export function LikeView({ r, ...p }: CardProps & { r: LikeResult }) {
  const { t, locale } = p;
  const text = r.state === 'plain' ? t('likePlain') : r.state === 'pending' ? t('likePending') : r.state === 'failed' ? t('likeFailed', { e: r.error ?? '' }) : r.items.length ? '' : t('likeNone');
  return (
    <div className="oa-simlist">
      <p className="oa-help">{t('similarHelp')}</p>
      <section className="oa-simgroup">
        <div className="oa-simrow" role="listbox" aria-multiselectable="true" aria-label={t('likeN', { n: r.asset.name })}>
          <Card a={r.asset} p={p} note={t('chosen')} />
          {r.items.map((a) => <Card key={a.id} a={a} p={p} />)}
        </div>
      </section>
      {text && <p className="oa-help" data-testid="like-state">{text}</p>}
      {r.total > r.items.length && <p className="oa-help">{t('firstShown', { n: fmtNumber(r.items.length, locale) })}</p>}
    </div>
  );
}

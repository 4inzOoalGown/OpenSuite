import { useEffect, useState } from 'react';
import { api, type Cost, type Estimate, type Meta, type Preview } from './api';
import type { Key, Tr } from './i18n';
import { fmtDuration, fmtGrams, fmtMoney, fmtNumber, fmtPrice, type Locale } from './model';
import { Icon } from './ui';

const cache = new Map<string, Preview>();
const IMAGE_TYPES = ['image/png', 'image/jpeg'];

export function PreviewImage({ t, p }: { t: Tr; p: Preview | null }) {
  const [bad, setBad] = useState(false);
  useEffect(() => setBad(false), [p]);
  if (p && !bad && IMAGE_TYPES.includes(p.mime)) {
    return <figure className="op-preview"><img src={`data:${p.mime};base64,${p.data}`} width={p.width} height={p.height} alt={t('previewAlt')} data-testid="preview" onError={() => setBad(true)} /></figure>;
  }
  return <div className="op-preview op-preview-none" data-testid="preview-none"><Icon name="box" /><span>{t('previewNone')}</span></div>;
}

export function FilePreview({ t, sha }: { t: Tr; sha: string | null | undefined }) {
  const [p, setP] = useState<Preview | null>(null);
  useEffect(() => {
    const hit = sha ? cache.get(sha) ?? null : null;
    setP(hit);
    if (!sha || hit) return;
    let live = true;
    api.preview(sha).then((x) => {
      if (x) {
        if (cache.size >= 40) cache.delete(cache.keys().next().value!);
        cache.set(sha, x);
      }
      if (live) setP(x);
    }, () => undefined);
    return () => { live = false; };
  }, [sha]);
  return <PreviewImage t={t} p={p} />;
}

export function costText(t: Tr, c: Cost | null | undefined, locale: Locale) {
  if (c?.total == null) return t('notKnown');
  return `${c.complete ? '' : '≥ '}${fmtMoney(c.total, c.currency, locale)}`;
}

export function CostList({ t, c, locale }: { t: Tr; c: Cost | null | undefined; locale: Locale }) {
  if (!c) return <p className="op-side-note" data-testid="cost">{t('costNone')}</p>;
  const row = (label: Key, v: number | null, how: string, missing: Key | null) => (
    <><span>{t(label)}</span><b>{v != null ? fmtMoney(v, c.currency, locale) : t('notKnown')}<small>{v != null ? how : missing ? t(missing) : ''}</small></b></>
  );
  const time = fmtDuration(c.hours != null ? c.hours * 3600 : null);
  const noTime: Key | null = c.hours == null ? 'costNoTime' : null;
  return (
    <div className="op-props-grid op-cost" data-testid="cost">
      {row('cost.filament', c.filament, `${fmtGrams(c.grams, locale)} × ${c.price_g != null ? fmtPrice(c.price_g, c.currency, locale) : ''}/g`, c.price_g == null ? 'costNoSpoolPrice' : 'costNoGrams')}
      {row('cost.energy', c.energy, `${time} × ${c.avg_w != null ? fmtNumber(c.avg_w, locale, 0, 1) : ''} W × ${c.kwh_price != null ? fmtPrice(c.kwh_price, c.currency, locale) : ''}/kWh`, c.avg_w == null ? 'costNoPower' : c.kwh_price == null ? 'costNoKwh' : noTime)}
      {c.wear_h != null && row('cost.wear', c.wear, `${time} × ${fmtPrice(c.wear_h, c.currency, locale)}/h`, noTime)}
      <span>{t(c.complete ? 'cost.total' : 'cost.known')}</span><b className="op-cost-total">{c.total != null ? fmtMoney(c.total, c.currency, locale) : t('notKnown')}</b>
    </div>
  );
}

export function Supply({ t, e, locale }: { t: Tr; e: Estimate; locale: Locale }) {
  const v = { n: fmtGrams(e.needed_g, locale), r: fmtGrams(e.remaining_g, locale) };
  const key: Key = e.supply ? `supply.${e.supply}` : e.spool_id == null ? 'supply.noSpool' : 'supply.unknown';
  return (
    <p className={`ou-inline-msg ${e.supply === 'ok' ? 'ou-ok' : e.supply ? 'ou-warn' : ''}`} data-testid="supply" data-supply={e.supply ?? 'unknown'}>
      {t(key, v)}{e.printing && e.supply ? ` ${t('supply.printing')}` : ''}
    </p>
  );
}

export function EstimateBox({ t, e, locale }: { t: Tr; e: Estimate; locale: Locale }) {
  return (
    <section className="op-section">
      <h4>{t('expectedCost')}</h4>
      <CostList t={t} c={e.cost} locale={locale} />
      <Supply t={t} e={e} locale={locale} />
    </section>
  );
}

export const layerText = (t: Tr, m: Meta | null | undefined, locale: Locale) => (m?.layer_height != null ? `${fmtNumber(m.layer_height, locale, 2, 3)} mm` : t('notInFile'));

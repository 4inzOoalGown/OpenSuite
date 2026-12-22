import { useEffect, useState } from 'react';
import { INTEGRITY, type FilePreview, type Integrity } from './api';
import { errText, type Key } from './i18n';
import { formatBytes, formatClock, formatCount, formatTime, hexRows, SIZE_BANDS, type SizeBand } from './model';
import { Icon } from './ui';

export type Tr = (k: Key, v?: Record<string, string | number>) => string;

const integClass: Record<Integrity, string> = { verified: 'ou-ok', structure_valid: 'ou-info', unverified: '', partial: 'ou-warn', fragmented_unknown: 'ou-warn' };

export function IntegrityBadge({ i, t }: { i: Integrity | null | undefined; t: Tr }) {
  if (!i) return <span>–</span>;
  return <span className={`ou-badge ${integClass[i]} or-integ`} data-integrity={i} title={t(`integ.${i}.why` as Key)}>{t(`integ.${i}` as Key)}</span>;
}

function Facts({ p, t, locale }: { p: FilePreview; t: Tr; locale: string }) {
  const f = p.facts;
  const rows: [Key, string][] = [];
  if (p.kind) rows.push(['type', t(`kind.${p.kind}` as Key)]);
  if (f.pixels) rows.push(['factPixels', `${f.pixels[0]} × ${f.pixels[1]}`]);
  if (f.encoding) rows.push(['factEncoding', f.encoding]);
  if (f.version) rows.push(['factVersion', f.version]);
  if (f.brand) rows.push(['factBrand', f.brand]);
  if (f.duration_ms != null) rows.push(['duration', formatClock(f.duration_ms)]);
  if (f.recorded != null) rows.push(['factRecorded', formatTime(f.recorded, locale)]);
  if (f.sample_rate) rows.push(['factSound', t('factSoundVal', { r: formatCount(f.sample_rate, locale), c: f.channels ?? 0 })]);
  if (f.entries != null) rows.push(['factEntries', formatCount(f.entries, locale)]);
  if (!rows.length && !f.names?.length) return null;
  return (
    <>
      {rows.length > 0 && (
        <div className="ou-props or-facts">
          {rows.map(([k, v]) => [<span key={k} className="ou-key">{t(k)}</span>, <span key={`${k}-v`} className="ou-val">{v}</span>])}
        </div>
      )}
      {!!f.names?.length && (
        <ul className="or-names ou-mono">
          {f.names.map((n, i) => <li key={i} title={n}>{n}</li>)}
          {(f.entries ?? 0) > f.names.length && <li>…</li>}
        </ul>
      )}
    </>
  );
}

export interface PreviewProps {
  id: string;
  load: () => Promise<FilePreview>;
  fallback?: () => Promise<string | null>;
  integrity?: Integrity | null;
  name: string;
  base: number;
  width: number;
  hexTitle: string;
  t: Tr;
  locale: string;
}

interface Loaded { p?: FilePreview; image: string | null; err?: string }

export function PreviewPane({ id, load, fallback, integrity, name, base, width, hexTitle, t, locale }: PreviewProps) {
  const [state, setState] = useState<(Loaded & { id: string; broken?: boolean }) | null>(null);
  useEffect(() => {
    let live = true;
    const run = async () => {
      const got = await load().then((p): Loaded => ({ p, image: p.image }), (e): Loaded => ({ image: null, err: errText(e) }));
      if (got.err && fallback) got.image = await fallback().catch(() => null);
      if (live) setState({ id, ...got });
    };
    void run();
    return () => { live = false; };
  }, [id]);
  const s = state?.id === id ? state : null;
  const p = s?.p;
  const level = p?.integrity ?? integrity;
  const rows = p ? hexRows(p.hex, base, width >= 560 ? 16 : 8) : [];
  return (
    <>
      <section className="or-preview" aria-label={t('preview')}>
        <h4>{t('preview')}{level && <IntegrityBadge i={level} t={t} />}</h4>
        {!s && <p className="or-muted">{t('previewLoading')}</p>}
        {s?.image && (
          <div className="or-thumb">
            {s.broken ? <p className="or-muted">{t('noThumb')}</p> : <img src={s.image} alt={name} onError={() => setState({ ...s, broken: true })} />}
          </div>
        )}
        {p?.text != null && <pre className="or-text ou-mono" tabIndex={0}>{p.text}</pre>}
        {p?.cut && <p className="or-muted">{t('previewCut', { a: formatBytes(p.text != null ? 64 * 1024 : 16 * 1024 * 1024, locale) })}</p>}
        {p?.hint && <p className="or-muted">{t(`hint.${p.hint}` as Key)}</p>}
        {p && <Facts p={p} t={t} locale={locale} />}
        {level && <p className="or-muted">{t(`integ.${level}.why` as Key)}</p>}
      </section>
      {(s?.err || rows.length > 0) && (
        <section className="or-hexwrap" aria-label={hexTitle}>
          <h4>{hexTitle}</h4>
          {s?.err ? <p className="or-muted">{s.err}</p> : (
            <pre className="or-hex ou-mono">{rows.map((r) => <div key={r.addr}><span className="or-addr">{r.addr}</span>  {r.hex}  <span className="or-ascii">{r.ascii}</span></div>)}</pre>
          )}
        </section>
      )}
    </>
  );
}

export function SizeSelect({ value, onChange, t }: { value: SizeBand | 'all'; onChange: (v: SizeBand | 'all') => void; t: Tr }) {
  return (
    <select className="ou-select" aria-label={t('filterSize')} value={value} onChange={(e) => onChange(e.target.value as SizeBand | 'all')}>
      <option value="all">{t('anySize')}</option>
      {SIZE_BANDS.map((b) => <option key={b} value={b}>{t(`size.${b}` as Key)}</option>)}
    </select>
  );
}

export function IntegritySelect({ value, onChange, count, t }: { value: Integrity | 'all'; onChange: (v: Integrity | 'all') => void; count: Partial<Record<Integrity, number>>; t: Tr }) {
  return (
    <select className="ou-select" aria-label={t('filterIntegrity')} value={value} onChange={(e) => onChange(e.target.value as Integrity | 'all')}>
      <option value="all">{t('anyIntegrity')}</option>
      {INTEGRITY.filter((i) => count[i]).map((i) => <option key={i} value={i}>{t(`integ.${i}` as Key)} ({count[i]})</option>)}
    </select>
  );
}

export interface SelectBarProps {
  n: number;
  bytes: number;
  free: number | null;
  margin: number;
  byType: boolean;
  setByType: (v: boolean) => void;
  busy: boolean;
  onRecover: () => void;
  t: Tr;
  locale: string;
}

export function SelectBar({ n, bytes, free, margin, byType, setByType, busy, onRecover, t, locale }: SelectBarProps) {
  const full = free !== null && n > 0 && bytes + margin > free;
  const size = formatBytes(bytes, locale);
  return (
    <div className="or-selbar" role="group" aria-label={t('selection')}>
      <span className={`or-seltext${full ? ' or-warn' : ''}`} aria-live="polite">
        {full && <Icon name="alert" />}
        <b>{t('selSummary', { n: formatCount(n, locale), s: size })}</b>
        <span>{free === null ? t('selNoOutput') : t(full ? 'selFull' : 'selFree', { f: formatBytes(free, locale), m: formatBytes(margin, locale) })}</span>
      </span>
      <label className="ou-check" title={t('byTypeHint')}><input type="checkbox" checked={byType} disabled={busy} onChange={(e) => setByType(e.target.checked)} />{t('byType')}</label>
      <button className="ou-btn ou-primary or-recover" disabled={busy || !n || free === null || full} onClick={onRecover}><Icon name="download" />{t('recoverSel', { n: formatCount(n, locale) })}</button>
    </div>
  );
}

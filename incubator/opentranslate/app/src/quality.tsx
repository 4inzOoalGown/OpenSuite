import { useCallback, useEffect, useRef, useState } from 'react';
import { api, type Hint, type Quality, type Seg } from './api';
import type { Key, Tr } from './i18n';
import { codePoints, fmtNumber, nearestSplit, splitPoints, type Locale } from './model';
import { Icon } from './ui';
import { Empty, Modal, rowKeys, useCtx } from './widgets';

export function hintText(t: Tr, h: Hint, locale: Locale): string {
  const p = h.params;
  const x = (k: string) => String(p[k] ?? '');
  const num = (k: string) => fmtNumber(Number(p[k] ?? 0), locale);
  if (h.kind === 'order') return t('qa.order');
  if (h.rule === 'terms') return t('qa.term', { term: x('term'), target: x('target') });
  if (h.rule === 'punctuation') return t(`qa.punct.${h.kind}` as Key, { a: `«${x('missing')}»`, b: `«${x('extra')}»` });
  if (h.rule === 'spaces') return t('qa.spaces');
  if (h.rule === 'inconsistent') return t('qa.inconsistent', { n: num('other_n'), x: x('other') });
  if (h.rule === 'same_as_source') return t('qa.same');
  if (h.rule === 'length') return t('qa.long', { a: num('source'), b: num('target') });
  return [x('missing') && t('qa.missing', { x: x('missing') }), x('extra') && t('qa.extra', { x: x('extra') })].filter(Boolean).join(' · ');
}

function RulesDialog({ rules, onClose, onChange }: { rules: Quality['rules']; onClose: () => void; onChange: () => void }) {
  const { t, settings, saveSettings } = useCtx();
  const off = settings.quality_off ?? [];
  const set = async (id: string, on: boolean) => {
    if (await saveSettings({ ...settings, quality_off: on ? off.filter((x) => x !== id) : [...off, id] })) onChange();
  };
  return (
    <Modal id="quality-rules" title={t('rulesTitle')} onClose={onClose} footer={<button type="button" className="ou-btn ou-primary" data-testid="rules-close" onClick={onClose}>{t('close')}</button>}>
      <p className="ot-side-note">{t('rulesHint')}</p>
      <div className="ot-rules">
        {rules.map((r) => (
          <label key={r.id}>
            <span className={`ou-dot ${r.error ? 'ou-error' : 'ou-warn'}`} title={t(r.error ? 'ruleError' : 'ruleHint')} />
            <span>{t(`rule.${r.id}` as Key)}</span>
            <input type="checkbox" className="ou-switch" data-rule={r.id} checked={!off.includes(r.id)} onChange={(e) => void set(r.id, e.target.checked)} />
          </label>
        ))}
      </div>
    </Modal>
  );
}

export function QualityPanel({ doc, segs, onJump, onClose }: { doc: number; segs: Seg[]; onJump: (n: number) => void; onClose: () => void }) {
  const { t, fail, locale, settings } = useCtx();
  const [q, setQ] = useState<Quality | null>(null);
  const [showIgnored, setShowIgnored] = useState(false);
  const [rules, setRules] = useState(false);
  const [sel, setSel] = useState<number | null>(null);
  const last = useRef(0);
  const load = useCallback(async () => {
    const id = ++last.current;
    try {
      const r = await api.quality(doc);
      if (id === last.current) setQ(r);
    } catch (e) { if (id === last.current) fail(e); }
  }, [doc, fail]);
  useEffect(() => { void load(); }, [load, segs, settings.quality_off]);

  const shown = (q?.hints ?? []).filter((h) => showIgnored || !h.ignored);
  const ids = shown.map((_, i) => i);
  const pick = (i: number) => { setSel(i); onJump(shown[i].n); };
  const ignore = async (h: Hint) => {
    try { await api.qualityIgnore(doc, h.key, !h.ignored); await load(); } catch (e) { fail(e); }
  };
  const allOff = q != null && q.rules.every((r) => !r.on);
  return (
    <section className="ot-qa" aria-label={t('quality')} data-testid="quality-panel">
      <div className="ot-sub-head">
        <b>{t('quality')}</b>
        {q && <span className={q.counts.errors ? 'ot-warn' : 'ot-muted'} data-testid="quality-counts">{t('qualityCounts', { e: fmtNumber(q.counts.errors, locale), h: fmtNumber(q.counts.hints, locale) })}</span>}
        <span className="ou-grow" />
        {q != null && q.counts.ignored > 0 && <label className="ou-check"><input type="checkbox" checked={showIgnored} data-testid="show-ignored" onChange={(e) => { setShowIgnored(e.target.checked); setSel(null); }} />{t('showIgnored', { n: fmtNumber(q.counts.ignored, locale) })}</label>}
        <button className="ou-btn ot-small" data-testid="quality-rules" disabled={!q} onClick={() => setRules(true)}>{t('rules')}</button>
        <button className="ou-icon-btn" aria-label={t('close')} title={t('close')} data-testid="quality-close" onClick={onClose}><Icon name="x" /></button>
      </div>
      {!q ? <div className="ou-empty ot-empty"><span className="ou-spinner" /></div> : shown.length === 0 ? <Empty title={allOff ? t('qualityAllOff') : t('qualityNone')} text={allOff ? undefined : t('qualityNoneHint')} /> : (
        <div className="ot-tablewrap" tabIndex={0} role="grid" aria-label={t('quality')} data-testid="hints" onKeyDown={(e) => { if (e.target === e.currentTarget) rowKeys(e, ids, sel, pick, () => sel != null && pick(sel)); }}>
          <table className="ou-table ot-table ot-hints">
            <colgroup><col className="ot-c-n" /><col className="ot-c-rule" /><col /><col className="ot-c-ign" /></colgroup>
            <tbody>
              {shown.map((h, i) => (
                <tr key={`${h.key}:${h.n}`} aria-selected={sel === i} data-rule={h.rule} data-hint-n={h.n} className={h.ignored ? 'ot-ignored' : undefined} onClick={() => pick(i)}>
                  <td className="ou-num ot-muted">{h.n}</td>
                  <td title={t(`rule.${h.rule}` as Key)}><span className={`ou-dot ot-dot-inline ${h.error ? 'ou-error' : 'ou-warn'}`} title={t(h.error ? 'ruleError' : 'ruleHint')} />{t(`rule.${h.rule}` as Key)}</td>
                  <td title={hintText(t, h, locale)}>{hintText(t, h, locale)}</td>
                  <td><button className="ou-btn ot-small" onClick={(e) => { e.stopPropagation(); void ignore(h); }}>{t(h.ignored ? 'unignore' : 'ignore')}</button></td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
      {rules && q && <RulesDialog rules={q.rules} onClose={() => setRules(false)} onChange={() => void load()} />}
    </section>
  );
}

function SplitPicker({ text, points, at, onAt, label, testid }: { text: string; points: number[]; at: number; onAt: (p: number) => void; label: string; testid: string }) {
  const cuts = [...new Set([0, ...points, text.length])].sort((a, b) => a - b);
  const i = points.indexOf(at);
  const onKey = (e: React.KeyboardEvent) => {
    const j = e.key === 'ArrowLeft' ? i - 1 : e.key === 'ArrowRight' ? i + 1 : e.key === 'Home' ? 0 : e.key === 'End' ? points.length - 1 : null;
    if (j == null) return;
    e.preventDefault();
    if (points[j] != null) onAt(points[j]);
  };
  return (
    <div className="ot-split-box">
      <span className="ou-label">{label}</span>
      <div className="ot-src ot-split" role="slider" tabIndex={0} aria-label={label} aria-valuemin={0} aria-valuemax={points.length - 1} aria-valuenow={i} aria-valuetext={text.slice(at)} data-testid={testid} onKeyDown={onKey}>
        {cuts.slice(0, -1).map((a, k) => (
          <span key={a} className={a >= at ? 'ot-split-b' : 'ot-split-a'} data-cut={a} onClick={() => points.includes(a) && onAt(a)}>
            {a === at && <i className="ot-split-mark" />}{text.slice(a, cuts[k + 1])}
          </span>
        ))}
        {at === text.length && <i className="ot-split-mark" />}
      </div>
    </div>
  );
}

export function SplitDialog({ seg, onClose, onSplit }: { seg: Seg; onClose: () => void; onSplit: (at: number, target: number | null) => Promise<void> }) {
  const { t } = useCtx();
  const src = splitPoints(seg.source);
  const tgt = [0, ...splitPoints(seg.target), seg.target.length];
  const [at, setAt] = useState(() => nearestSplit(seg.source, src, 0.5));
  const [to, setTo] = useState(() => {
    const inner = tgt.slice(1, -1);
    return inner.length ? nearestSplit(seg.target, inner, at / seg.source.length) : seg.target.length;
  });
  const [busy, setBusy] = useState(false);
  const submit = async () => {
    setBusy(true);
    try { await onSplit(codePoints(seg.source, at), seg.target ? codePoints(seg.target, to) : null); } finally { setBusy(false); }
  };
  return (
    <Modal id="split" title={t('splitSeg')} onClose={onClose} onSubmit={() => void submit()} className="ot-wide-dlg"
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button><button className="ou-btn ou-primary" disabled={busy || !src.length} data-testid="split-ok">{t('splitAction')}</button></>}>
      <p className="ot-dlg-text ot-muted">{t('splitHint')}</p>
      <SplitPicker text={seg.source} points={src} at={at} onAt={setAt} label={t('splitSource')} testid="split-source" />
      {seg.target && <SplitPicker text={seg.target} points={tgt} at={to} onAt={setTo} label={t('splitTarget')} testid="split-target" />}
    </Modal>
  );
}

import { useEffect, useRef, useState } from 'react';
import { api, type Seg, type SegInfo, type SegStatus } from './api';
import type { Key } from './i18n';
import { fmtNumber, markSource, tagsOf } from './model';
import { Icon } from './ui';
import { originName, rowKeys, useCtx, type MenuItem } from './widgets';

export function Marked({ text, hits }: { text: string; hits?: SegInfo['terms'] }) {
  const { t } = useCtx();
  return (
    <>
      {markSource(text, hits ?? []).map((m, i) => m.tag ? <span key={i} className="ot-tag">{m.text}</span>
        : m.term ? <span key={i} className={`ot-term${m.term.ok ? '' : ' ot-term-miss'}`} title={`${m.term.target}${m.term.note ? ` · ${m.term.note}` : ''}${m.term.ok ? '' : ` · ${t('termMissing')}`}`}>{m.text}</span>
        : <span key={i}>{m.text}</span>)}
    </>
  );
}

export function StatusBadge({ s }: { s: SegStatus }) {
  const { t } = useCtx();
  const cls = s === 'approved' ? 'ou-ok' : s === 'translated' ? 'ou-info' : s === 'draft' ? 'ou-warn' : '';
  return <span className={`ou-badge ot-st ${cls}`} data-status={s}>{t(`status.${s}` as Key)}</span>;
}

export function SegTable({ segs, sel, setSel, onOpen, onMenu, label }: {
  segs: Seg[]; sel: number | null; setSel: (n: number) => void; onOpen: () => void; onMenu: (e: React.MouseEvent, s: Seg) => void; label: string;
}) {
  const { t, locale } = useCtx();
  const ids = segs.map((s) => s.n);
  return (
    <div className="ot-tablewrap ot-segs-wrap" tabIndex={0} role="grid" aria-label={label} data-testid="segments"
      onKeyDown={(e) => { if (e.key === 'F2') { e.preventDefault(); onOpen(); } else rowKeys(e, ids, sel, setSel, onOpen); }}>
      <table className="ou-table ot-table ot-segs">
        <colgroup><col className="ot-c-n" /><col /><col /><col className="ot-c-st" /><col className="ot-c-origin" /><col className="ot-c-score" /></colgroup>
        <thead><tr><th className="ou-num">#</th><th>{t('col.source')}</th><th>{t('col.target')}</th><th>{t('col.status')}</th><th>{t('col.origin')}</th><th className="ou-num">{t('col.match')}</th></tr></thead>
        <tbody>
          {segs.map((s) => (
            <tr key={s.n} data-n={s.n} aria-selected={sel === s.n} className={s.status === 'new' ? 'ot-untr-row' : undefined}
              onClick={() => setSel(s.n)} onDoubleClick={() => { setSel(s.n); onOpen(); }}
              onContextMenu={(e) => { setSel(s.n); onMenu(e, s); }}>
              <td className="ou-num ot-muted">{s.n}</td>
              <td title={s.source}><Marked text={s.source} /></td>
              <td title={s.target || t('untranslated')} data-testid="target-cell">
                {s.issues.length > 0 && <span className="ot-issue" title={s.issues.map((i) => t(`issue.${i}` as Key)).join(' · ')}><Icon name="alert" /></span>}
                {s.status === 'new' || !s.target ? <span className="ot-untr">{t('untranslated')}</span> : <Marked text={s.target} />}
              </td>
              <td><StatusBadge s={s.status} /></td>
              <td className="ot-muted">{originName(t, s.engine)}</td>
              <td className="ou-num">{s.score != null ? `${fmtNumber(s.score, locale)} %` : ''}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

export interface StructOps { split: boolean; join: boolean; run: (op: 'split' | 'join', n: number) => void }

export function SegEditor({ seg, src, tgt, total, onSave, onMove, editorRef, struct }: {
  seg: Seg; src: string; tgt: string; total: number;
  onSave: (target: string, status: SegStatus, force?: boolean) => Promise<boolean>;
  onMove: (d: number) => void; editorRef: React.RefObject<HTMLTextAreaElement | null>; struct?: StructOps;
}) {
  const { t, tErr, locale, ask, fail } = useCtx();
  const [text, setText] = useState(seg.target);
  const [info, setInfo] = useState<SegInfo | null>(null);
  const [busy, setBusy] = useState(false);
  const dirty = text !== seg.target;
  const key = `${seg.n}:${seg.target}:${seg.status}`;
  const last = useRef(key);
  useEffect(() => { if (last.current !== key) { last.current = key; setText(seg.target); } }, [key, seg.target]);
  useEffect(() => {
    let live = true;
    const h = setTimeout(() => { api.segInfo(src, tgt, seg.source, text).then((i) => live && setInfo(i)).catch(() => live && setInfo(null)); }, 150);
    return () => { live = false; clearTimeout(h); };
  }, [src, tgt, seg.source, text]);

  const save = async (status: SegStatus, force = false) => {
    setBusy(true);
    try {
      return await onSave(text, status, force);
    } catch (e) {
      const code = (e as { code?: string }).code;
      if ((code === 'tags_mismatch' || code === 'term_missing') && !force) {
        if (await ask({ title: t('approveAnyway'), body: tErr(e), action: t('approveAnyway'), testid: 'approve-anyway' })) return save(status, true);
        return false;
      }
      throw e;
    } finally {
      setBusy(false);
    }
  };
  const move = async (d: number) => {
    if (dirty && text.trim()) await save(seg.status === 'approved' ? 'translated' : seg.status === 'new' ? 'translated' : seg.status).catch(() => {});
    onMove(d);
  };
  const change = async (op: 'split' | 'join') => {
    if (dirty && text.trim() && !(await save(seg.status === 'draft' ? 'draft' : 'translated').catch((e) => { fail(e); return false; }))) return;
    struct?.run(op, seg.n);
  };
  const insert = (s: string) => {
    const el = editorRef.current;
    if (!el) { setText((x) => x + s); return; }
    const a = el.selectionStart ?? text.length;
    const b = el.selectionEnd ?? text.length;
    setText(text.slice(0, a) + s + text.slice(b));
    requestAnimationFrame(() => { el.focus(); el.setSelectionRange(a + s.length, a + s.length); });
  };
  const onKey = (e: React.KeyboardEvent) => {
    if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) { e.preventDefault(); void save('approved').then((ok) => ok && onMove(1)); }
    else if (e.key === 's' && (e.ctrlKey || e.metaKey)) { e.preventDefault(); void save('translated'); }
    else if (e.key === 'Insert' && (e.ctrlKey || e.metaKey)) { e.preventDefault(); setText(seg.source); }
    else if (e.altKey && (e.key === 'ArrowDown' || e.key === 'ArrowUp')) { e.preventDefault(); void move(e.key === 'ArrowDown' ? 1 : -1); }
  };
  const missingTags = tagsOf(seg.source).filter((x) => !text.includes(x));
  return (
    <div className="ot-editor" data-testid="editor">
      <div className="ot-ed-head">
        <b>{t('segmentN', { n: seg.n, total })}</b>
        <StatusBadge s={seg.status} />
        {seg.engine && (() => { const o = `${originName(t, seg.engine)}${seg.score != null ? ` · ${fmtNumber(seg.score, locale)} %` : ''}`; return <span className="ot-muted" title={o}>{o}</span>; })()}
        <span className="ou-grow" />
        <span className="ot-ed-nav">
          <button className="ou-icon-btn" title={`${t('prevSeg')} (Alt+↑)`} aria-label={t('prevSeg')} onClick={() => void move(-1)}><Icon name="chev" className="ou-icon ot-up" /></button>
          <button className="ou-icon-btn" title={`${t('nextSeg')} (Alt+↓)`} aria-label={t('nextSeg')} onClick={() => void move(1)}><Icon name="chev" className="ou-icon ot-down" /></button>
        </span>
      </div>
      {seg.context && <div className="ot-ctx">{t('context')}: <span className="ou-mono">{seg.context}</span></div>}
      {seg.note && <div className="ot-note">{seg.note}</div>}
      <div className="ot-src" lang={src} data-testid="ed-source"><Marked text={seg.source} hits={info?.terms} /></div>
      <textarea ref={editorRef} className="ou-textarea ot-tgt" lang={tgt} aria-label={t('targetText')} data-testid="ed-target" value={text} spellCheck rows={4}
        placeholder={t('typeTranslation')} onChange={(e) => setText(e.target.value)} onKeyDown={onKey} />
      {(missingTags.length > 0 || (info?.missing.length ?? 0) > 0) && text.trim() !== '' && (
        <div className="ot-checks">
          {missingTags.length > 0 && <span className="ot-warn"><Icon name="alert" />{t('tagsMissing', { tags: missingTags.join(' ') })}</span>}
          {(info?.missing ?? []).map((m) => <span key={m} className="ot-warn" data-testid="term-missing"><Icon name="alert" />{t('termMissingX', { term: m })}</span>)}
        </div>
      )}
      <div className="ot-ed-actions">
        <button className="ou-btn ou-primary" disabled={busy || !text.trim()} title="Ctrl+Enter" data-testid="approve" onClick={() => void save('approved').then((ok) => ok && onMove(1))}><Icon name="check" />{t('approve')}</button>
        <button className="ou-btn" disabled={busy || !text.trim()} title="Ctrl+S" data-testid="save-seg" onClick={() => void save('translated')}>{t('saveSeg')}</button>
        <button className="ou-btn" disabled={busy || !text.trim()} onClick={() => void save('draft')}>{t('markDraft')}</button>
        <span className="ou-grow" />
        <button className="ou-btn" title="Ctrl+Insert" onClick={() => setText(seg.source)}>{t('copySource')}</button>
        <button className="ou-btn" disabled={!text} onClick={() => setText('')}>{t('clear')}</button>
      </div>
      {struct && (
        <div className="ot-ed-actions">
          <button className="ou-btn" disabled={busy || !struct.split} title={struct.split ? t('splitSeg') : t('splitImpossible')} data-testid="split-seg" onClick={() => void change('split')}>{t('splitSegDots')}</button>
          <button className="ou-btn" disabled={busy || !struct.join} title={struct.join ? t('joinSeg') : t('joinNotSame')} data-testid="join-seg" onClick={() => void change('join')}>{t('joinSeg')}</button>
        </div>
      )}
      <h4>{t('tmMatches')}</h4>
      {info?.tm.length ? (
        <ul className="ot-matches" data-testid="tm-matches">
          {info.tm.map((m) => (
            <li key={m.id}>
              <span className={`ot-score ${m.score >= 99 ? 'ot-exact' : ''}`}>{fmtNumber(m.score, locale)} %</span>
              <div className="ot-pair"><span className="ot-muted">{m.source}</span><span>{m.target}</span></div>
              <button className="ou-btn ot-small" onClick={() => insert(m.target)} title={t('useMatch')}>{t('use')}</button>
            </li>
          ))}
        </ul>
      ) : <p className="ot-side-note">{info ? t('noTm') : t('loading')}</p>}
      <h4>{t('termsHere')}</h4>
      {info?.terms.length ? (
        <ul className="ot-matches" data-testid="term-hits">
          {info.terms.map((h) => (
            <li key={h.id}>
              <span className={`ou-dot ${h.in_target ? 'ou-ok' : 'ou-warn'}`} title={h.in_target ? t('termUsed') : t('termMissing')} />
              <div className="ot-pair"><span>{h.source} → <b>{h.target}</b></span>{h.note && <span className="ot-muted">{h.note}</span>}</div>
              <button className="ou-btn ot-small" onClick={() => insert(h.target)}>{t('insert')}</button>
            </li>
          ))}
        </ul>
      ) : <p className="ot-side-note">{info ? t('noTerms') : t('loading')}</p>}
      {(info?.dict.length ?? 0) > 0 && (
        <>
          <h4>{t('dictHits')}</h4>
          <ul className="ot-matches">
            {info!.dict.map((d, i) => (
              <li key={i}>
                <span className="ou-badge" title={d.dict}>{d.dict}</span>
                <div className="ot-pair"><span>{d.source} → <b>{d.target}</b></span></div>
                <button className="ou-btn ot-small" onClick={() => insert(d.target)}>{t('insert')}</button>
              </li>
            ))}
          </ul>
        </>
      )}
    </div>
  );
}

export function segMenu(t: (k: Key) => string, s: Seg, act: (status: SegStatus | 'copySource' | 'clear' | 'copySrcClip' | 'copyTgtClip') => void, struct?: StructOps): MenuItem[] {
  return [
    { label: t('approve'), kbd: 'Ctrl+Enter', disabled: !s.target, run: () => act('approved') },
    { label: t('markDraft'), disabled: !s.target, run: () => act('draft') },
    { label: t('markTranslated'), disabled: !s.target, run: () => act('translated') },
    'sep',
    { label: t('copySource'), kbd: 'Ctrl+Insert', run: () => act('copySource') },
    { label: t('clearTarget'), disabled: !s.target, run: () => act('clear') },
    'sep',
    ...(struct ? [
      { label: `${t('splitSeg')}…`, disabled: !struct.split, run: () => struct.run('split', s.n) },
      { label: t('joinSeg'), disabled: !struct.join, run: () => struct.run('join', s.n) },
      'sep' as const,
    ] : []),
    { label: t('copySourceClip'), run: () => act('copySrcClip') },
    { label: t('copyTargetClip'), disabled: !s.target, run: () => act('copyTgtClip') },
  ];
}

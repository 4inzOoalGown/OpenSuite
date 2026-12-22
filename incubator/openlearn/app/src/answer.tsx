import { useEffect, useRef } from 'react';
import type { PublicQuestion } from './api';
import type { Tr } from './components';
import { Rich } from './math';
import { choiceLetter, shownOrder } from './model';

export function AnswerInput({ q, value, onChange, disabled, t, onEnter, mark }: {
  q: PublicQuestion; value: unknown; onChange: (v: unknown) => void; disabled?: boolean; t: Tr; onEnter?: () => void;
  mark?: { correct: number[] | boolean | null };
}) {
  const ref = useRef<HTMLInputElement>(null);
  const a = q.answer;
  useEffect(() => { if (!disabled) ref.current?.focus(); }, [q.id, q.pos, disabled]);
  const enter = (e: React.KeyboardEvent) => { if (e.key === 'Enter' && onEnter) { e.preventDefault(); onEnter(); } };
  const name = `q-${q.pos ?? q.id}`;
  if (a.type === 'single' || a.type === 'multiple') {
    const multi = a.type === 'multiple';
    const sel = multi ? ((value as number[] | null) ?? []) : [];
    const right = Array.isArray(mark?.correct) ? mark.correct : [];
    return (
      <div className="ol-choices" role={multi ? 'group' : 'radiogroup'} aria-label={multi ? t('chooseAll') : t('chooseOne')} onKeyDown={enter}>
        {shownOrder(a.choices?.length ?? 0, q.order).map((i, at) => {
          const checked = multi ? sel.includes(i) : value === i;
          const cls = mark ? (right.includes(i) ? 'ol-choice-right' : checked ? 'ol-choice-wrong' : '') : '';
          return (
            <label key={i} className={`ol-choice ${checked ? 'ol-checked' : ''} ${cls}`}>
              <input ref={at === 0 ? ref : undefined} type={multi ? 'checkbox' : 'radio'} name={name} disabled={disabled} checked={checked}
                onChange={(e) => onChange(multi ? (e.target.checked ? [...sel, i].sort((x, y) => x - y) : sel.filter((x) => x !== i)) : i)} />
              <span className="ol-letter">{choiceLetter(at)}</span>
              <span className="ol-choice-text"><Rich text={a.choices![i]} /></span>
            </label>
          );
        })}
      </div>
    );
  }
  if (a.type === 'true_false') {
    const right = typeof mark?.correct === 'boolean' ? mark.correct : null;
    return (
      <div className="ol-choices ol-tf" role="radiogroup" aria-label={t('chooseOne')} onKeyDown={enter}>
        {[true, false].map((b, i) => {
          const checked = value === b;
          const cls = mark ? (right === b ? 'ol-choice-right' : checked ? 'ol-choice-wrong' : '') : '';
          return (
            <label key={String(b)} className={`ol-choice ${checked ? 'ol-checked' : ''} ${cls}`}>
              <input ref={i === 0 ? ref : undefined} type="radio" name={name} disabled={disabled} checked={checked} onChange={() => onChange(b)} />
              <span className="ol-choice-text">{b ? t('true') : t('false')}</span>
            </label>
          );
        })}
      </div>
    );
  }
  return (
    <div className="ol-free">
      <input ref={ref} className="ou-input" aria-label={t('yourAnswer')} disabled={disabled} value={(value as string) ?? ''} spellCheck={false} autoComplete="off"
        inputMode={a.type === 'numeric' ? 'decimal' : 'text'} placeholder={a.type === 'numeric' ? t('numberPlaceholder') : t('textPlaceholder')}
        onChange={(e) => onChange(e.target.value)} onKeyDown={enter} />
      {a.type === 'numeric' && a.unit && <span className="ol-unit">{a.unit}</span>}
    </div>
  );
}

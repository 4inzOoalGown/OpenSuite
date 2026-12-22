import { useEffect, useRef, useState } from 'react';
import { Icon } from '@openui/react';
import { api, type Comparison, type SnapshotChange, type SnapshotList } from './api';
import { DataTable, Modal, type Col } from './components';
import type { Key, Lang } from './i18n';
import { NOW, byAppKey, defaultSides, fmtInt, fmtSeconds, isReversed } from './model';

type Tr = (k: Key, v?: Record<string, string | number>) => string;
export type Sides = [string, string];

const errText = (e: unknown) => String((e as Error)?.message ?? e);

export function ChangedDialog({ start, t, lang, onClose }: { start: Sides | null; t: Tr; lang: Lang; onClose: () => void }) {
  const [list, setList] = useState<SnapshotList | null>(null);
  const [sides, setSides] = useState<Sides | null>(start);
  const [cmp, setCmp] = useState<Comparison | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [sel, setSel] = useState<string | null>(null);
  const [busy, setBusy] = useState(true);
  const run = useRef(0);

  useEffect(() => {
    api.snapshotList().then((l) => {
      setList(l);
      const d = defaultSides(l.items);
      setSides((s) => s ?? d);
      if (!start && !d) setBusy(false);
    }, (e) => { setErr(errText(e)); setBusy(false); });
  }, []);
  useEffect(() => {
    if (!sides) return;
    const id = ++run.current;
    setBusy(true);
    setErr(null);
    api.snapshotCompare(lang, sides[0], sides[1]).then((c) => {
      if (id !== run.current) return;
      setCmp(c);
      setSel((s) => (c.changes.some((x) => x.id === s) ? s : c.changes[0]?.id ?? null));
      setBusy(false);
    }, (e) => {
      if (id !== run.current) return;
      setCmp(null);
      setErr(errText(e));
      setBusy(false);
    });
  }, [sides, lang]);

  const change = cmp?.changes.find((c) => c.id === sel) ?? null;
  const reversed = !!cmp && isReversed(cmp);
  const cols: Col<SnapshotChange>[] = [
    { key: 'title', label: t('colSetting'), min: 220, render: (c) => (c.entry ? `${c.title}: ${c.entry}` : c.title), title: (c) => c.location, sort: (c) => `${c.title} ${c.entry ?? ''}`.toLowerCase() },
    { key: 'before', label: t('before'), width: 190, render: (c) => c.before, title: (c) => c.before, sort: (c) => c.before },
    { key: 'after', label: t('after'), width: 190, render: (c) => c.after, title: (c) => c.after, sort: (c) => c.after },
    { key: 'app', label: t('byApp'), width: 210, render: (c) => <span data-by-app={String(c.by_app)}>{t(byAppKey(c.by_app))}</span>, sort: (c) => String(c.by_app) },
  ];
  const side = (n: 0 | 1, label: string) => (
    <label className="op-snap-side">
      <span className="op-label">{label}</span>
      <select className="ou-select" data-side={n ? 'after' : 'before'} value={sides?.[n] ?? ''} disabled={!sides}
        onChange={(e) => sides && setSides(n ? [sides[0], e.target.value] : [e.target.value, sides[1]])}>
        {!sides && <option value="" />}
        <option value={NOW}>{t('now')}</option>
        {list?.items.map((s) => (
          <option key={s.id} value={s.id} disabled={!!s.unreadable}>
            {fmtSeconds(s.created_at, lang)}{s.unreadable ? ` (${t(`bad.${s.unreadable.reason}`)})` : ''}
          </option>
        ))}
      </select>
    </label>
  );
  return (
    <Modal id="changed" title={t('changed')} onClose={onClose} className="op-journal"
      footer={<button className="ou-btn ou-primary" data-act="close" autoFocus onClick={onClose}>{t('close')}</button>}>
      <div className="op-snap-sides">{side(0, t('before'))}{side(1, t('after'))}{busy && <span className="ou-spinner" aria-label={t('comparing')} />}</div>
      {err && <div className="ou-inline-msg ou-error" role="alert"><Icon name="alert" /><span>{err}</span></div>}
      {reversed && <div className="ou-inline-msg ou-warn" data-msg="reversed"><Icon name="alert" /><span>{t('reversed')}</span></div>}
      {!!cmp?.skipped && <div className="ou-inline-msg ou-warn" data-msg="skipped"><Icon name="alert" /><span>{t(cmp.skipped === 1 ? 'skipped1' : 'skippedN', { n: fmtInt(cmp.skipped, lang) })}</span></div>}
      {cmp?.journal_error && <div className="ou-inline-msg ou-warn" data-msg="journal"><Icon name="alert" /><span>{t('journalUnread', { e: cmp.journal_error })}</span></div>}
      <div className="op-journal-table">
        <DataTable label={t('changed')} cols={cols} rows={cmp?.changes ?? []} sel={sel} onSelect={setSel} className="op-changed-table"
          empty={busy ? t('comparing') : cmp ? t('noChanges') : list && !sides ? t('noSnapshots') : ''} />
      </div>
      {change && (
        <table className="ou-table op-kv" data-change-detail={change.item}>
          <tbody>
            {change.values.map((v) => (
              <tr key={`${v.location}\\${v.name}`}><th>{t('regValue')}</th><td>
                <code className="ou-mono">{v.location}\{v.name}</code><br /><span className="ou-mono">{v.before} → {v.after}</span>
                {v.journal && <><br />{fmtSeconds(v.journal.at, lang)} · {t('journalEntry', { id: v.journal.id })}</>}
              </td></tr>
            ))}
            {!change.values.length && <tr><th>{t('colLocation')}</th><td><code className="ou-mono">{change.location}</code></td></tr>}
          </tbody>
        </table>
      )}
      {list && <p className="ou-hint">{t('snapshotNote', { n: list.limit })} <code className="ou-mono op-export-path">{list.folder}</code></p>}
    </Modal>
  );
}

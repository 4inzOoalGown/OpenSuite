import { useCallback, useEffect, useRef, useState } from 'react';
import { Icon } from '@openui/react';
import { api, type Change, type Comparison, type Computer, type FieldChange, type SnapshotEntry, type SnapshotList, type Source, type What } from './api';
import { DataTable, Modal, type Col } from './components';
import type { Key, Lang } from './i18n';
import { FIELDS, NOW, WHATS, defaultSides, filterChanges, fmtDate, fmtDateTime, fmtInt, whatCounts, whatTone } from './model';

type Tr = (k: Key, v?: Record<string, string | number>) => string;
type Notify = (x: { kind: 'ok' | 'error' | 'info'; title: string; text?: string }) => void;
export type Loaded = { src: Source; lang: Lang };
export type Sides = [string, string];

const errText = (e: unknown) => String((e as Error)?.message ?? e);

export function useChanges(active: boolean, loaded: Loaded | null, t: Tr, notify: Notify) {
  const [list, setList] = useState<SnapshotList | null>(null);
  const [sides, setSides] = useState<Sides | null>(null);
  const [cmp, setCmp] = useState<Comparison | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const seq = useRef(0);

  const refresh = useCallback(async (l: Loaded, wanted: Sides | null) => {
    const n = ++seq.current;
    const current = () => n === seq.current;
    setBusy(true);
    setError(null);
    try {
      const items = await api.snapshots(l.src);
      if (!current()) return;
      const known = (id: string) => id === NOW || items.items.some((s) => s.id === id && !s.unreadable);
      const next = wanted && known(wanted[0]) && known(wanted[1]) ? wanted : defaultSides(items.items);
      setList(items);
      setSides(next);
      const r = next ? await api.compare(l.lang, l.src, next[0], next[1]) : null;
      if (current()) setCmp(r);
    } catch (e) {
      if (current()) { setCmp(null); setError(errText(e)); }
    } finally {
      if (current()) setBusy(false);
    }
  }, []);

  useEffect(() => { if (active && loaded) void refresh(loaded, sides); }, [active, loaded]);

  const choose = (next: Sides) => { setSides(next); if (loaded) void refresh(loaded, next); };
  const save = async () => {
    if (!loaded) return;
    setBusy(true);
    try {
      const s = await api.saveSnapshot(loaded.lang, loaded.src);
      notify({ kind: 'ok', title: t('snapshotSaved'), text: fmtDateTime(s.created_at, loaded.lang) });
    } catch (e) {
      notify({ kind: 'error', title: t('snapshotFailed'), text: errText(e) });
    }
    await refresh(loaded, sides);
  };
  const discard = async (id: string) => {
    if (!loaded) return;
    try {
      await api.discardSnapshot(loaded.src, id);
    } catch (e) {
      notify({ kind: 'error', title: t('failed'), text: errText(e) });
    }
    await refresh(loaded, sides);
  };
  return { list, sides, cmp, busy, error, choose, save, discard };
}
export type Changes = ReturnType<typeof useChanges>;

function snapLabel(s: SnapshotEntry, lang: Lang, t: Tr): string {
  const time = fmtDateTime(s.created_at, lang);
  return `${time} · ${s.unreadable ? t('unreadable') : t(`kind.${s.kind}` as Key)}`;
}

function fmtValue(f: FieldChange['field'], v: string | null, lang: Lang, t: Tr): string {
  if (v == null) return '–';
  if (f === 'status') return t(`status.${v}` as Key);
  if (f === 'date') return fmtDate(v, lang);
  if (f === 'signed') return v === 'yes' ? t('yes') : t('no');
  return v;
}

function summary(c: Change, side: 'old' | 'new', lang: Lang, t: Tr): string {
  const whole = c.what[0] === 'added' || c.what[0] === 'removed';
  const list = whole ? c.fields.filter((f) => f.field === 'driver' || f.field === 'version') : c.fields;
  return list.filter((f) => f[side] != null).map((f) => fmtValue(f.field, f[side], lang, t)).join(' · ') || '–';
}

function WhatBadge({ w, t }: { w: What; t: Tr }) {
  return <span className={`ou-badge ${whatTone(w)}`} data-what={w}>{t(`what.${w}`)}</span>;
}

export function ChangesMain({ ch, q, what, setWhat, sel, onSelect, onManage, narrow, lang, t }: {
  ch: Changes; q: string; what: What | 'all'; setWhat: (w: What | 'all') => void; sel: string | null; onSelect: (key: string) => void;
  onManage: () => void; narrow: boolean; lang: Lang; t: Tr;
}) {
  const { list, sides, cmp, busy, error } = ch;
  const all = cmp?.changes ?? [];
  const n = whatCounts(all);
  const rows = filterChanges(all, what, q).map((c) => ({ ...c, id: c.key }));
  const manual = list?.items.filter((s) => s.kind === 'manual').length ?? 0;
  const pick = (i: 0 | 1, label: Key) => (
    <label className="od-side">
      <span>{t(label)}</span>
      <select className="ou-select" aria-label={t(label)} data-side={label} value={sides?.[i] ?? ''} disabled={!sides}
        onChange={(e) => sides && ch.choose(i === 0 ? [e.target.value, sides[1]] : [sides[0], e.target.value])}>
        {!sides && <option value="">–</option>}
        <option value={NOW}>{t('now')}</option>
        {list?.items.map((s) => <option key={s.id} value={s.id} disabled={!!s.unreadable}>{snapLabel(s, lang, t)}</option>)}
      </select>
    </label>
  );
  const cols: Col<Change>[] = [
    { key: 'name', label: t('colName'), min: 180, render: (c) => c.name, title: (c) => c.name, sort: (c) => c.name.toLowerCase() },
    { key: 'what', label: t('colChange'), width: narrow ? 150 : 190, render: (c) => <span className="od-badges">{c.what.map((w) => <WhatBadge key={w} w={w} t={t} />)}</span>,
      title: (c) => c.what.map((w) => t(`what.${w}`)).join(', '), sort: (c) => WHATS.indexOf(c.what[0]) },
    { key: 'before', label: t('before'), min: 130, render: (c) => summary(c, 'old', lang, t), title: (c) => summary(c, 'old', lang, t) },
    { key: 'after', label: t('after'), min: 130, render: (c) => summary(c, 'new', lang, t), title: (c) => summary(c, 'new', lang, t) },
  ];
  const partial = cmp ? [cmp.from, cmp.to].filter((s) => s.errors.length > 0) : [];
  return (
    <>
      <div className="od-pagebar">
        {pick(0, 'before')}
        {pick(1, 'after')}
        <select className="ou-select od-whatfilter" aria-label={t('filterChange')} value={what} onChange={(e) => setWhat(e.target.value as What | 'all')}>
          <option value="all">{t('allChanges', { n: fmtInt(all.length, lang) })}</option>
          {WHATS.map((w) => <option key={w} value={w}>{`${t(`what.${w}`)} (${fmtInt(n[w], lang)})`}</option>)}
        </select>
        {busy && <span className="ou-spinner od-sb-spin" aria-label={t('comparing')} />}
        <span className="ou-grow" />
        <button className="ou-btn" data-act="save-snapshot" disabled={busy} onClick={() => void ch.save()}><Icon name="plus" />{t('saveSnapshot')}</button>
        <button className="ou-btn" data-act="manage-snapshots" disabled={!list} onClick={onManage}><Icon name="clock" />{t('manageSnapshots', { n: list?.items.length ?? 0 })}</button>
      </div>
      <div className="od-pagemsgs">
        {error && <div className="ou-inline-msg ou-error od-msg" role="alert"><Icon name="alert" /><span>{error}</span></div>}
        {cmp && cmp.from.at > cmp.to.at && <div className="ou-inline-msg ou-warn od-msg" data-msg="reversed"><Icon name="alert" /><span>{t('reversed')}</span></div>}
        {partial.map((s) => <div key={s.id} className="ou-inline-msg ou-warn od-msg" data-msg="partial" title={s.errors.join('\n')}><Icon name="alert" /><span>{t('partialRead', { t: fmtDateTime(s.at, lang) })}</span></div>)}
        {list && manual >= list.limit && <div className="ou-inline-msg ou-warn od-msg" data-msg="full"><Icon name="alert" /><span>{t('fullManual', { n: manual })}</span></div>}
      </div>
      {!list && busy ? <div className="ou-empty"><span className="ou-spinner" /><b>{t('comparing')}</b></div>
        : list && !sides ? <div className="ou-empty" data-empty="snapshots"><b>{t('noSnapshots')}</b><span className="od-emptytext">{t('noSnapshotsHint')}</span></div>
          : <DataTable key="changes" label={t('page.changes')} cols={cols} rows={rows} sel={sel} onSelect={onSelect} group={(c) => c.class ?? t('noClass')}
            empty={all.length ? t('noMatches') : cmp ? t('noChanges') : ''} className="od-changetable" />}
    </>
  );
}

export function ChangeInspector({ c, lang, t }: { c: Change; lang: Lang; t: Tr }) {
  const fields = [...c.fields].sort((a, b) => FIELDS.indexOf(a.field) - FIELDS.indexOf(b.field));
  return (
    <div className="od-insp">
      <div className="od-insp-head"><b>{c.name}</b><div className="od-insp-tags">{c.what.map((w) => <WhatBadge key={w} w={w} t={t} />)}</div></div>
      {fields.length > 0 && (
        <table className="ou-table od-props od-diff">
          <thead><tr><th>{t('colField')}</th><th>{t('before')}</th><th>{t('after')}</th></tr></thead>
          <tbody>
            {fields.map((f) => (
              <tr key={f.field} data-field={f.field}>
                <th>{t(`field.${f.field}`)}</th>
                <td>{fmtValue(f.field, f.old, lang, t)}</td>
                <td>{fmtValue(f.field, f.new, lang, t)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
      <section><h4>{t('p.id')}</h4><p><code className="ou-mono">{c.id}</code></p></section>
      {c.previous_id && <section><h4>{t('previousId')}</h4><p><code className="ou-mono">{c.previous_id}</code></p></section>}
    </div>
  );
}

export function SnapshotsDialog({ ch, onClose, lang, t }: { ch: Changes; onClose: () => void; lang: Lang; t: Tr }) {
  const [ask, setAsk] = useState<SnapshotEntry | null>(null);
  const items = ch.list?.items ?? [];
  return (
    <Modal id="snapshots" title={t('snapshots')} onClose={onClose} className="od-snapshots"
      footer={ask ? <>
        <button className="ou-btn" autoFocus onClick={() => setAsk(null)}>{t('cancel')}</button>
        <button className="ou-btn ou-danger" data-act="discard-now" onClick={() => { setAsk(null); void ch.discard(ask.id); }}>{t('discardNow')}</button>
      </> : <button className="ou-btn ou-primary" autoFocus onClick={onClose}>{t('close')}</button>}>
      <div className="od-form">
        {ask ? <div className="ou-inline-msg ou-warn" role="alert"><Icon name="alert" /><span>{t('discardAsk', { t: fmtDateTime(ask.created_at, lang) })}</span></div> : <>
          <p className="ou-hint">{t('snapshotNote', { n: ch.list?.limit ?? 50 })}</p>
          <div className="od-snaplist">
            {!items.length ? <p className="od-side-note">{t('noSnapshots')}</p> : (
              <table className="ou-table">
                <thead><tr><th>{t('colTime')}</th><th>{t('colKind')}</th><th>{t('colContent')}</th><th /></tr></thead>
                <tbody>
                  {items.map((s) => (
                    <tr key={s.id} data-snapshot={s.id}>
                      <td>{fmtDateTime(s.created_at, lang)}</td>
                      <td>{t(`kind.${s.kind}`)}</td>
                      <td title={s.unreadable?.detail}>{s.unreadable
                        ? <><span className="ou-badge ou-error">{t('unreadable')}</span> {t(`bad.${s.unreadable.reason}`)}</>
                        : t('devicesN', { n: fmtInt(s.devices ?? 0, lang) })}</td>
                      <td className="ou-num"><button className="ou-btn" data-act="discard" onClick={() => setAsk(s)}>{t('discard')}</button></td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
          </div>
        </>}
      </div>
    </Modal>
  );
}

export function useComputer(active: boolean, loaded: Loaded | null) {
  const [data, setData] = useState<Computer | null>(null);
  const [error, setError] = useState<string | null>(null);
  const seq = useRef(0);
  useEffect(() => {
    if (!active || !loaded) return;
    const n = ++seq.current;
    api.computer(loaded.lang, loaded.src).then(
      (r) => { if (n === seq.current) { setData(r); setError(null); } },
      (e) => { if (n === seq.current) { setData(null); setError(errText(e)); } },
    );
  }, [active, loaded]);
  return { data, error };
}

export function ComputerMain({ data, error, onCopy, t }: { data: Computer | null; error: string | null; onCopy: (text: string) => void; t: Tr }) {
  if (!data) {
    return error ? <div className="od-pagemsgs"><div className="ou-inline-msg ou-error od-msg" role="alert"><Icon name="alert" /><span>{error}</span></div></div>
      : <div className="ou-empty"><span className="ou-spinner" /><b>{t('readingComputer')}</b></div>;
  }
  return (
    <>
      <div className="od-pagebar">
        <Icon name="shield" /><span className="od-leftout" data-msg="left-out">{data.left_out}</span>
        <span className="ou-grow" />
        <button className="ou-btn ou-primary" data-act="copy-computer" disabled={!data.sections.length} onClick={() => onCopy(data.text)}><Icon name="copy" />{t('copyText')}</button>
      </div>
      <div className="od-pagemsgs">
        {data.notice && <div className="ou-inline-msg ou-warn od-msg" role="status"><Icon name="alert" /><span>{data.notice}</span></div>}
        {data.errors.length > 0 && <div className="ou-inline-msg ou-warn od-msg" role="status"><Icon name="alert" /><span>{data.errors.map((e) => <span key={e} className="od-err">{e}</span>)}</span></div>}
      </div>
      <div className="ou-panel-body od-computer" tabIndex={0} aria-label={t('page.computer')}>
        {data.sections.map((s) => (
          <section key={s.id} data-section={s.id}>
            <h4>{s.title}</h4>
            <table className="ou-table od-props">
              <tbody>
                {s.rows.map((r, i) => (
                  <tr key={i}><th>{r.label}</th><td>{r.value ?? (r.missing ? <span className="ou-muted od-na">{r.missing}</span> : '')}</td></tr>
                ))}
              </tbody>
            </table>
          </section>
        ))}
      </div>
    </>
  );
}

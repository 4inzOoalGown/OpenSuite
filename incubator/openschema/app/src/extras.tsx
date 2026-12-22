import { useEffect, useMemo, useState } from 'react';
import type { Block, Change, Comparison, Graphic, Inserted, Project, Revision, SymbolDef } from './api';
import { BlockGraphic } from './Canvas';
import { Dialog, Field } from './dialogs';
import type { Key, Tr } from './i18n';
import { fmtDate, isoDate, nextIndex, type Hit, type Locale } from './model';
import { Icon } from './ui';

export const dateText = (iso: string, locale: Locale) => {
  const m = iso.match(/^(\d{4})-(\d\d)-(\d\d)$/);
  return m ? fmtDate(new Date(Number(m[1]), Number(m[2]) - 1, Number(m[3])), locale) : iso;
};

export function BlockPreview({ block, defs, names, className }: { block: Block; defs: Map<string, SymbolDef>; names?: Map<string, string>; className: string }) {
  return (
    <svg className={className} viewBox={`-4 -6 ${Math.max(block.w, 10) + 8} ${Math.max(block.h, 10) + 10}`} aria-hidden="true">
      <BlockGraphic block={block} defs={defs} names={names} />
    </svg>
  );
}

export function BlockList({ t, defs, blocks, skipped, query, canSave, onSave, onImport, onOpen }: {
  t: Tr; defs: Map<string, SymbolDef>; blocks: Block[]; skipped: string[]; query: string; canSave: boolean; onSave: () => void; onImport: () => void; onOpen: (b: Block) => void;
}) {
  const q = query.trim().toLowerCase();
  const list = blocks.filter((b) => !q || `${b.name} ${b.description}`.toLowerCase().includes(q));
  return (
    <div className="ou-panel-body os-libbody" data-testid="blocks">
      <div className="os-blockbtns">
        <button className="ou-btn" type="button" data-action="block-save" disabled={!canSave} title={t('blockSaveHint')} onClick={onSave}><Icon name="plus" />{t('blockSave')}</button>
        <button className="ou-btn" type="button" data-action="block-import" onClick={onImport}><Icon name="folder" />{t('blockImport')}</button>
      </div>
      {list.map((b) => (
        <button key={b.id} type="button" className="os-block" data-block={b.id} title={b.description} onClick={() => onOpen(b)}>
          <BlockPreview block={b} defs={defs} className="os-thumb os-draw" />
          <span className="os-blockname">{b.name}</span>
          {b.example && <span className="ou-badge ou-info">{t('example')}</span>}
        </button>
      ))}
      {!list.some((b) => !b.example) && !q && <p className="os-note">{t('blocksNone')}</p>}
      {skipped.length > 0 && <p className="ou-inline-msg ou-warn" title={skipped.join('\n')}>{t('blocksSkipped', { n: skipped.length })}</p>}
    </div>
  );
}

export function BlockDialog({ t, block, defs, load, onClose, onInsert, onExport, onDelete }: {
  t: Tr; block: Block; defs: Map<string, SymbolDef>; load: (b: Block) => Promise<Inserted | string>; onClose: () => void; onInsert: () => void; onExport: () => void; onDelete: () => void;
}) {
  const [ins, setIns] = useState<Inserted | string | null>(null);
  useEffect(() => {
    let live = true;
    void load(block).then((r) => { if (live) setIns(r); });
    return () => { live = false; };
  }, [block]);
  const ok = ins !== null && typeof ins !== 'string';
  const names = useMemo(() => new Map(ok ? ins.renamed.map((r) => [r.from, `-${r.to.split('-').slice(1).join('-')}`]) : []), [ins]);
  return (
    <Dialog name="block" wide title={block.name} onClose={onClose} footer={<>
      {!block.example && <button className="ou-btn ou-danger" type="button" data-action="block-delete" onClick={onDelete}>{t('delete')}</button>}
      <button className="ou-btn" type="button" data-action="block-export" onClick={onExport}>{t('blockExport')}</button>
      <span className="ou-grow" />
      <button className="ou-btn" type="button" onClick={onClose}>{t('cancel')}</button>
      <button className="ou-btn ou-primary" type="submit" disabled={!ok} autoFocus onClick={onInsert}>{t('blockInsert')}</button>
    </>}>
      {block.example && <p className="ou-inline-msg ou-info">{t('exampleNote')}</p>}
      {block.description && <p className="os-help">{block.description}</p>}
      <BlockPreview block={block} defs={defs} names={names} className="os-preview os-draw" />
      {typeof ins === 'string' && <p className="ou-inline-msg ou-error" role="alert">{ins}</p>}
      {ok && <dl className="os-blockinfo">
        {ins.renamed.length > 0 && <><dt>{t('blockNew')}</dt><dd className="ou-mono" data-testid="block-renamed">{ins.renamed.map((r) => `${r.from} → ${r.to}`).join(', ')}</dd></>}
        {ins.potentials.length > 0 && <><dt>{t('blockJoin')}</dt><dd className="ou-mono">{ins.potentials.join(', ')}</dd></>}
        {block.wires.length > 0 && <><dt>{t('tab.wires')}</dt><dd>{t('blockWires', { n: block.wires.length })}</dd></>}
      </dl>}
    </Dialog>
  );
}

export function BlockSaveDialog({ t, onClose, onSave }: { t: Tr; onClose: () => void; onSave: (name: string, description: string) => Promise<string | null> }) {
  const [name, setName] = useState('');
  const [desc, setDesc] = useState('');
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  return (
    <Dialog name="block-save" title={t('blockSaveTitle')} onClose={onClose} footer={<>
      <button className="ou-btn" type="button" onClick={onClose}>{t('cancel')}</button>
      <button className="ou-btn ou-primary" type="submit" disabled={!name.trim() || busy} onClick={() => { setBusy(true); void onSave(name.trim(), desc.trim()).then(setErr).finally(() => setBusy(false)); }}>{t('save')}</button>
    </>}>
      <p className="os-help">{t('blockSaveHelp')}</p>
      <Field label={t('field.name')}><input className="ou-input" aria-label={t('field.name')} maxLength={80} value={name} autoFocus onChange={(e) => setName(e.target.value)} /></Field>
      <Field label={t('description')}><input className="ou-input" aria-label={t('description')} maxLength={500} value={desc} onChange={(e) => setDesc(e.target.value)} /></Field>
      {err && <p className="ou-inline-msg ou-error" role="alert">{err}</p>}
    </Dialog>
  );
}

export function RevisionsDialog({ t, project, altered, locale, onClose, onFreeze, onCompare, onPdf }: {
  t: Tr; project: Project; altered: string[]; locale: Locale; onClose: () => void;
  onFreeze: (r: Pick<Revision, 'index' | 'date' | 'name' | 'note'>) => Promise<string | null>; onCompare: (id: string) => void; onPdf: (r: Revision) => void;
}) {
  const list = project.revisions ?? [];
  const [index, setIndex] = useState(() => nextIndex(project));
  const [date, setDate] = useState(() => isoDate(new Date()));
  const [name, setName] = useState('');
  const [note, setNote] = useState('');
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => { setIndex(nextIndex(project)); }, [list.length]);
  const run = async () => {
    setBusy(true);
    const e = await onFreeze({ index: index.trim(), date, name: name.trim(), note: note.trim() });
    setErr(e);
    if (!e) setNote('');
    setBusy(false);
  };
  return (
    <Dialog name="revisions" wide title={t('revisions')} onClose={onClose} footer={<button className="ou-btn" type="button" onClick={onClose}>{t('close')}</button>}>
      <div className="os-revlist">
        <table className="ou-table ou-dense" data-testid="revisions">
          <thead><tr><th style={{ width: 70 }}>{t('rev.index')}</th><th style={{ width: 90 }}>{t('rev.date')}</th><th>{t('field.name')}</th><th>{t('rev.note')}</th><th style={{ width: 150 }} /></tr></thead>
          <tbody>
            {[...list].reverse().map((r) => (
              <tr key={r.id} data-revision={r.index}>
                <td><b>{r.index}</b>{altered.includes(r.index) && <span className="ou-badge ou-error" title={t('alteredNote')}>{t('altered')}</span>}</td>
                <td>{dateText(r.date, locale)}</td><td className="ou-trunc" title={r.name}>{r.name}</td><td className="ou-trunc" title={r.note}>{r.note}</td>
                <td className="os-revbtns">
                  <button className="ou-btn" type="button" data-action="rev-compare" onClick={() => onCompare(r.id)}>{t('compare')}</button>
                  <button className="ou-btn" type="button" data-action="rev-pdf" onClick={() => onPdf(r)}>PDF…</button>
                </td>
              </tr>
            ))}
            {!list.length && <tr><td colSpan={5} className="ou-muted">{t('noRevisions')}</td></tr>}
          </tbody>
        </table>
      </div>
      <fieldset className="os-freeze">
        <legend className="ou-label">{t('freezeTitle')}</legend>
        <div className="os-grid3">
          <Field label={t('rev.index')}><input className="ou-input" aria-label={t('rev.index')} maxLength={10} value={index} onChange={(e) => setIndex(e.target.value)} /></Field>
          <Field label={t('rev.date')}><input className="ou-input" aria-label={t('rev.date')} type="date" value={date} onChange={(e) => setDate(e.target.value)} /></Field>
          <Field label={t('field.name')}><input className="ou-input" aria-label={t('field.name')} maxLength={60} value={name} onChange={(e) => setName(e.target.value)} /></Field>
        </div>
        <Field label={t('rev.note')}><input className="ou-input" aria-label={t('rev.note')} maxLength={500} value={note} onChange={(e) => setNote(e.target.value)} /></Field>
        <div className="os-freezerow">
          <span className="ou-hint">{t('freezeHelp')}</span>
          <button className="ou-btn ou-primary" type="submit" data-action="freeze" disabled={!index.trim() || !date || busy} onClick={() => void run()}>{t('freeze')}</button>
        </div>
      </fieldset>
      {err && <p className="ou-inline-msg ou-error" role="alert">{err}</p>}
    </Dialog>
  );
}

const SIGN = { added: '+', removed: '–', changed: '~' };
const BADGE = { added: 'ou-ok', removed: 'ou-error', changed: 'ou-warn' };

export function ChangesTable({ t, data, empty, onJump }: { t: Tr; data: Comparison | null; empty: string | null; onJump: (c: Change) => void }) {
  if (empty) return <div className="ou-empty">{empty}</div>;
  if (!data) return <div className="ou-empty"><span className="ou-spinner" /></div>;
  return (
    <table className="ou-table ou-dense os-changes" data-testid="changes">
      <thead><tr><th style={{ width: 90 }}>{t('chg.change')}</th><th style={{ width: 110 }}>{t('col.kind')}</th><th>{t('chg.object')}</th><th style={{ width: 70 }}>{t('col.at')}</th><th>{t('chg.details')}</th></tr></thead>
      <tbody>
        {data.changes.map((c, i) => {
          const text = c.details.map((d) => `${d.label}: ${d.old || '–'} → ${d.new || '–'}`).join('; ');
          return (
            <tr key={i} data-change={c.change} data-kind={c.kind} tabIndex={0} onClick={() => onJump(c)} onKeyDown={(e) => { if (e.key === 'Enter') onJump(c); }}>
              <td><span className={`ou-badge ${BADGE[c.change]}`}>{SIGN[c.change]} {c.change_label}</span></td>
              <td>{c.kind_label}</td><td title={c.label}>{c.label}</td><td className="ou-mono">{c.at || '–'}</td><td title={text}>{text}</td>
            </tr>
          );
        })}
        {!data.changes.length && <tr><td colSpan={5} className="ou-muted">{t('noChanges')}</td></tr>}
      </tbody>
    </table>
  );
}

export function HitsTable({ t, hits, query, at, onJump }: { t: Tr; hits: Hit[]; query: string; at: (h: Hit) => string; onJump: (h: Hit) => void }) {
  return (
    <table className="ou-table ou-dense os-hits" data-testid="hits">
      <thead><tr><th style={{ width: 120 }}>{t('col.kind')}</th><th>{t('hit.found')}</th><th style={{ width: 70 }}>{t('col.at')}</th><th>{t('col.description')}</th></tr></thead>
      <tbody>
        {hits.map((h, i) => (
          <tr key={i} data-kind={h.kind} tabIndex={0} onClick={() => onJump(h)} onKeyDown={(e) => { if (e.key === 'Enter') onJump(h); }}>
            <td>{t(`hit.${h.kind}` as Key)}</td><td title={h.label}>{h.label}</td><td className="ou-mono">{at(h)}</td><td title={h.detail}>{h.detail}</td>
          </tr>
        ))}
        {!hits.length && <tr><td colSpan={4} className="ou-muted">{t(query.trim() ? 'nothingFound' : 'findHint')}</td></tr>}
      </tbody>
    </table>
  );
}

export function GraphicProps({ t, g, up, fresh }: { t: Tr; g: Graphic; up: (patch: Record<string, unknown>, key?: string) => void; fresh: boolean }) {
  const num = (label: string, key: string, value: number, min?: number) => (
    <input className="ou-input os-num" aria-label={label} type="number" step={2.5} min={min} value={value} onChange={(e) => { const v = Number(e.target.value); if (Number.isFinite(v) && (min === undefined || v >= min)) up({ [key]: v }, key); }} />
  );
  return (
    <div className="ou-props" data-testid="inspector-graphic">
      <div className="ou-group">{t(`gfx.${g.t}` as Key)}</div>
      {g.t === 'text' && <>
        <span className="ou-key">{t('gfx.text')}</span>
        <span className="ou-val"><textarea key={g.id} className="ou-input os-textarea" aria-label={t('gfx.text')} data-testid="gfx-text" rows={3} maxLength={5000} value={g.text} autoFocus={fresh} onFocus={(e) => { if (fresh) e.target.select(); }} onChange={(e) => up({ text: e.target.value }, 'text')} /></span>
        <span className="ou-key">{t('gfx.size')}</span>
        <span className="ou-val"><input className="ou-input os-num" aria-label={t('gfx.size')} type="number" step={0.5} min={1} max={50} value={g.size} onChange={(e) => { const v = Number(e.target.value); if (v >= 1 && v <= 50) up({ size: v }, 'size'); }} /><span className="ou-unit">mm</span></span>
        <span className="ou-key">{t('field.rotation')}</span>
        <span className="ou-val"><select className="ou-select" aria-label={t('field.rotation')} value={g.rot} onChange={(e) => up({ rot: Number(e.target.value) })}>{[0, 90, 180, 270].map((r) => <option key={r} value={r}>{r}°</option>)}</select></span>
      </>}
      {g.t === 'frame' && <>
        <span className="ou-key">{t('field.title')}</span>
        <span className="ou-val"><input key={g.id} className="ou-input" aria-label={t('field.title')} data-testid="gfx-title" maxLength={200} value={g.title} autoFocus={fresh} onChange={(e) => up({ title: e.target.value }, 'title')} /></span>
      </>}
      <span className="ou-key">{t('field.position')}</span>
      <span className="ou-val">{num('X', 'x', g.x)}<span className="ou-unit">mm</span>{num('Y', 'y', g.y)}<span className="ou-unit">mm</span></span>
      {g.t === 'line' && <>
        <span className="ou-key">{t('gfx.end')}</span>
        <span className="ou-val">{num('X2', 'x2', g.x2)}<span className="ou-unit">mm</span>{num('Y2', 'y2', g.y2)}<span className="ou-unit">mm</span></span>
        <span className="ou-key">{t('gfx.style')}</span>
        <span className="ou-val"><label className="ou-check"><input type="checkbox" checked={!!g.dashed} onChange={(e) => up({ dashed: e.target.checked || undefined })} />{t('gfx.dashed')}</label></span>
      </>}
      {g.t === 'frame' && <>
        <span className="ou-key">{t('gfx.dims')}</span>
        <span className="ou-val">{num(t('gfx.w'), 'w', g.w, 5)}<span className="ou-unit">mm</span>{num(t('gfx.h'), 'h', g.h, 5)}<span className="ou-unit">mm</span></span>
      </>}
      <p className="os-note os-span">{t('gfxNote')}</p>
    </div>
  );
}

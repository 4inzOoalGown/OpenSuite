import { useEffect, useState } from 'react';
import { api, LABEL_FIELDS, parseError, type ApiError, type Article, type CodeKind, type LabelField, type Sheet, type Template } from './api';
import { Field, fieldError, Modal, PathInput, type Notify, type TErr } from './dialogs';
import type { Key, Tr } from './i18n';
import { fmtCount, fmtMm, fmtNumber, sheetCount, svgDataUrl, type Locale } from './model';
import { Icon } from './ui';

export type QueueItem = { id: number; number: string; name: string; copies: number };

export function sheetPng(svg: string, wMm: number, hMm: number, dpi: number): Promise<string> {
  const w = Math.round((wMm / 25.4) * dpi);
  const h = Math.round((hMm / 25.4) * dpi);
  return new Promise((resolve, reject) => {
    const img = new Image();
    img.onload = () => {
      const c = document.createElement('canvas');
      c.width = w;
      c.height = h;
      const g = c.getContext('2d');
      if (!g) { reject(new Error('canvas')); return; }
      g.fillStyle = '#fff';
      g.fillRect(0, 0, w, h);
      g.imageSmoothingEnabled = false;
      g.drawImage(img, 0, 0, w, h);
      resolve(c.toDataURL('image/png'));
    };
    img.onerror = () => reject(new Error('svg'));
    img.src = svgDataUrl(svg);
  });
}

export function LabelsHead({ t, templates, tid, setTid, skip, setSkip, sheet, busy, onPrint, onPdf, onPng, canSave }: {
  t: Tr; templates: Template[]; tid: number | null; setTid: (id: number) => void; skip: string; setSkip: (s: string) => void; sheet: Sheet | null; busy: boolean;
  onPrint: () => void; onPdf: () => void; onPng: () => void; canSave: boolean;
}) {
  const tpl = templates.find((x) => x.id === tid);
  return (
    <div className="op-head op-head-wrap">
      <div className="op-head-text"><b>{t('view.labels')}</b><span title={t('labelsSub')}>{t('labelsSub')}</span></div>
      <select className="ou-select op-tpl-select" aria-label={t('template')} title={tpl?.name} value={tid ?? ''} onChange={(e) => setTid(Number(e.target.value))}>
        {templates.map((x) => <option key={x.id} value={x.id}>{x.name}</option>)}
      </select>
      {tpl?.sheet === 'a4' && (
        <label className="op-row op-skip">{t('skipLabels')}
          <input className="ou-input op-numin" aria-label={t('skipLabels')} inputMode="numeric" value={skip} onChange={(e) => setSkip(e.target.value)} />
        </label>
      )}
      <button className="ou-btn" disabled={!sheet?.labels || busy} onClick={onPrint}><Icon name="copy" />{t('print')}</button>
      <button className="ou-btn" disabled={!sheet?.labels || busy || !canSave} title={canSave ? undefined : t('needFolder')} onClick={onPdf}>{t('savePdf')}</button>
      <button className="ou-btn" disabled={!sheet?.labels || busy || !canSave} title={canSave ? undefined : t('needFolder')} onClick={onPng}>{t('savePngSheets')}</button>
    </div>
  );
}

export function LabelsBody({ t, tErr, locale, sheet, error }: { t: Tr; tErr: TErr; locale: Locale; sheet: Sheet | null; error: unknown }) {
  if (error) return <div className="ou-inline-msg ou-error op-report-err" role="alert">{tErr(error)}</div>;
  if (!sheet) return <div className="ou-empty"><Icon name="copy" /><b>{t('labelsEmpty')}</b><span>{t('labelsEmptyHint')}</span></div>;
  const tp = sheet.template;
  const b = sheet.narrowest ?? sheet.bars;
  return (
    <>
      <div className="op-sheet-info" data-testid="sheet-info">
        <span>{t(sheet.pages.length === 1 ? 'sheetSummaryOne' : 'sheetSummary', { n: fmtCount(sheet.labels, locale), p: fmtCount(sheet.pages.length, locale), w: fmtNumber(sheet.page_mm[0], locale, 0, 1), h: fmtNumber(sheet.page_mm[1], locale, 0, 1) })}</span>
        {b && (
          <span data-module={b.module_mm} data-kind={b.kind}>
            {t('moduleInfo', { k: t(`bars.${b.kind}` as Key), m: fmtNumber(b.module_mm, locale, 3, 3), d: b.dots, r: tp.dpi, n: b.modules })}
            {b.check != null && ` · ${t('checkDigitIs', { c: b.check })}`}
          </span>
        )}
        {sheet.qr_module_mm != null && <span>{t('qrModuleInfo', { m: fmtNumber(sheet.qr_module_mm, locale, 2, 2) })}</span>}
      </div>
      {b?.narrow && <div className="ou-inline-msg ou-warn op-sheet-warn" role="alert" data-testid="module-warn">{t('moduleNarrow', { m: fmtNumber(b.module_mm, locale, 3, 3), min: fmtNumber(b.min_mm, locale, 3, 3) })}</div>}
      {sheet.problems.length > 0 && (
        <div className="ou-inline-msg ou-warn op-sheet-warn" role="alert" data-testid="sheet-problems">
          {t('sheetProblems', { n: sheet.problems.length })} {sheet.problems.slice(0, 6).map((p) => tErr(p)).join(' · ')}{sheet.problems.length > 6 ? ' …' : ''}
        </div>
      )}
      <div className="op-pages" data-pages={sheet.pages.length}>
        {sheet.pages.map((p, i) => (
          <figure key={i} className="op-page">
            <img src={svgDataUrl(p)} alt={t('pageAlt', { n: i + 1 })} style={{ aspectRatio: `${sheet.page_mm[0]} / ${sheet.page_mm[1]}`, width: tp.sheet === 'a4' ? undefined : `${Math.min(100, sheet.page_mm[0] * 4)}mm` }} />
            <figcaption>{t('pageN', { n: i + 1, m: sheet.pages.length })}</figcaption>
          </figure>
        ))}
      </div>
    </>
  );
}

export function LabelsSide({ t, tErr, locale, templates, tid, queue, setQueue, articles, dir, setDir, onEdit, onDelete, perPage, labels, skip, toast }: {
  t: Tr; tErr: TErr; locale: Locale; templates: Template[]; tid: number | null; queue: QueueItem[]; setQueue: (f: (q: QueueItem[]) => QueueItem[]) => void; articles: Article[];
  dir: string; setDir: (d: string) => void; onEdit: (t: Template | null) => void; onDelete: (t: Template) => void; perPage: number; labels: number; skip: number; toast: Notify;
}) {
  const [num, setNum] = useState('');
  const tpl = templates.find((x) => x.id === tid) ?? null;
  const add = async () => {
    const code = num.trim();
    if (!code) return;
    try {
      const a = await api.scan(code);
      if (!a) { toast('warn', t('scanNotFound', { c: code })); return; }
      setQueue((q) => (q.some((x) => x.id === a.id) ? q.map((x) => (x.id === a.id ? { ...x, copies: x.copies + 1 } : x)) : [...q, { id: a.id, number: a.number, name: a.name, copies: 1 }]));
      setNum('');
    } catch (e) { toast('error', t('failed'), tErr(e)); }
  };
  const setCopies = (id: number, v: string) => {
    const n = Math.max(0, Math.min(999, Math.floor(Number(v) || 0)));
    setQueue((q) => q.map((x) => (x.id === id ? { ...x, copies: n } : x)));
  };
  return (
    <div className="op-details-body">
      <div className="op-section">
        <h4>{t('labelQueue')}</h4>
        <form className="op-row" onSubmit={(e) => { e.preventDefault(); void add(); }}>
          <input className="ou-input ou-mono op-grow" aria-label={t('addByNumber')} placeholder={t('addByNumber')} list="op-label-articles" value={num} onChange={(e) => setNum(e.target.value)} spellCheck={false} />
          <datalist id="op-label-articles">{articles.slice(0, 500).map((a) => <option key={a.id} value={a.number}>{a.name}</option>)}</datalist>
          <button className="ou-btn" type="submit" disabled={!num.trim()}><Icon name="plus" />{t('add')}</button>
        </form>
        {queue.length ? (
          <table className="ou-table ou-dense op-queue">
            <thead><tr><th>{t('col.number')}</th><th className="ou-num">{t('copies')}</th><th aria-label={t('remove')} /></tr></thead>
            <tbody>{queue.map((x) => (
              <tr key={x.id} data-queue={x.number} title={x.name}>
                <td><span className="ou-mono">{x.number}</span> <span className="op-dim">{x.name}</span></td>
                <td><input className="ou-input op-numin op-copies" aria-label={t('copiesOf', { n: x.number })} inputMode="numeric" value={x.copies} onChange={(e) => setCopies(x.id, e.target.value)} /></td>
                <td><button className="ou-icon-btn op-rowbtn" aria-label={t('removeFromQueue', { n: x.number })} title={t('removeFromQueue', { n: x.number })} onClick={() => setQueue((q) => q.filter((y) => y.id !== x.id))}>×</button></td>
              </tr>
            ))}</tbody>
          </table>
        ) : <p className="op-side-note">{t('queueEmpty')}</p>}
        <div className="op-row">
          <span className="op-dim op-grow">{t(sheetCount(perPage, labels, skip) === 1 ? 'queueSummaryOne' : 'queueSummary', { n: fmtCount(labels, locale), p: fmtCount(sheetCount(perPage, labels, skip), locale) })}</span>
          <button className="ou-btn" disabled={!queue.length} onClick={() => setQueue(() => [])}>{t('clearQueue')}</button>
        </div>
      </div>
      <div className="op-section">
        <h4>{t('outputFolder')}</h4>
        <PathInput t={t} value={dir} onChange={setDir} placeholder={t('exportFolder')} label={t('outputFolder')} browse={api.pickFolder} testid="labels-dir" />
      </div>
      {tpl && (
        <div className="op-section">
          <h4>{t('template')}</h4>
          <div className="ou-props op-props op-tpl-props">
            <span className="ou-key">{t('labelSizeMm')}</span><span className="ou-val">{fmtMm(tpl.width, locale)} × {fmtMm(tpl.height, locale)}</span>
            <span className="ou-key">{t('barcodeType')}</span><span className="ou-val">{t(`codeKind.${tpl.code}` as Key)}</span>
            <span className="ou-key">{t('fields')}</span><span className="ou-val">{tpl.fields.map((f) => t(`lf.${f}` as Key)).join(', ') || '–'}</span>
            <span className="ou-key">{t('sheetType')}</span><span className="ou-val">{tpl.sheet === 'a4' ? t('a4Layout', { c: tpl.cols, r: tpl.rows }) : t('sheet.single')}</span>
            {tpl.sheet === 'a4' && <><span className="ou-key">{t('margins')}</span><span className="ou-val">{t('marginsValue', { t: fmtMm(tpl.margin_top, locale), l: fmtMm(tpl.margin_left, locale), x: fmtMm(tpl.gap_x, locale), y: fmtMm(tpl.gap_y, locale) })}</span></>}
            <span className="ou-key">{t('printerDpi')}</span><span className="ou-val">{tpl.dpi} dpi</span>
          </div>
          <div className="op-row op-row-wrap">
            <button className="ou-btn" onClick={() => onEdit(tpl)}><Icon name="pencil" />{t('editTemplate')}</button>
            <button className="ou-btn" onClick={() => onEdit(null)}><Icon name="plus" />{t('newTemplate')}</button>
            <button className="ou-btn ou-danger" disabled={templates.length < 2} onClick={() => onDelete(tpl)}>{t('delete')}</button>
          </div>
        </div>
      )}
    </div>
  );
}

const CODES: CodeKind[] = ['qr', 'code128', 'ean', 'none'];

export function TemplateDialog({ t, tErr, template, onClose, onSaved }: { t: Tr; tErr: TErr; template: Template | null; onClose: () => void; onSaved: (t: Template) => void }) {
  const n = (v: number | undefined, d: number) => String(v ?? d);
  const [f, setF] = useState(() => ({
    name: template?.name ?? '', width: n(template?.width, 62), height: n(template?.height, 29), code: (template?.code ?? 'qr') as CodeKind,
    fields: (template?.fields ?? ['number', 'name']) as LabelField[], sheet: template?.sheet ?? 'single', cols: n(template?.cols, 3), rows: n(template?.rows, 8),
    margin_top: n(template?.margin_top, 10), margin_left: n(template?.margin_left, 0), gap_x: n(template?.gap_x, 0), gap_y: n(template?.gap_y, 0), dpi: n(template?.dpi, 300),
  }));
  const [err, setErr] = useState<ApiError | null>(null);
  useEffect(() => setErr(null), [f]);
  const set = (k: keyof typeof f) => (e: { target: { value: string } }) => setF((x) => ({ ...x, [k]: e.target.value }));
  const toggle = (k: LabelField) => setF((x) => ({ ...x, fields: x.fields.includes(k) ? x.fields.filter((y) => y !== k) : LABEL_FIELDS.filter((y) => y === k || x.fields.includes(y)) }));
  const nums = ['width', 'height', 'cols', 'rows', 'margin_top', 'margin_left', 'gap_x', 'gap_y'] as const;
  const bad = nums.filter((k) => !/^\d+([.,]\d{1,2})?$/.test(f[k].trim()));
  const valid = f.name.trim() !== '' && !bad.length;
  const save = async () => {
    if (!valid) return;
    const v: Record<string, unknown> = { ...f, id: template?.id ?? null, dpi: Number(f.dpi) };
    for (const k of nums) v[k] = Number(f[k].replace(',', '.'));
    try { onSaved(await api.saveTemplate(v)); } catch (e) { setErr(parseError(e)); }
  };
  const fe = (k: string) => fieldError(err, k, tErr) ?? (bad.includes(k as typeof nums[number]) ? t('invalidMm') : undefined);
  const num = (k: typeof nums[number], label: Key) => (
    <Field label={t(label)} error={fe(k)}><input className="ou-input op-numin" aria-label={t(label)} inputMode="decimal" value={f[k]} onChange={set(k)} aria-invalid={bad.includes(k)} /></Field>
  );
  return (
    <Modal id="template" title={template ? t('editTemplate') : t('newTemplate')} onClose={onClose} className="op-article-dlg" onSubmit={() => void save()}
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button><button type="submit" className="ou-btn ou-primary" disabled={!valid}>{t('save')}</button></>}>
      {err && !err.params.field && <div className="ou-inline-msg ou-error" role="alert">{tErr(err)}</div>}
      <div className="op-form">
        <Field label={`${t('field.name')} *`} error={fieldError(err, 'name', tErr)} wide><input className="ou-input" aria-label={t('templateName')} value={f.name} onChange={set('name')} autoFocus /></Field>
        {num('width', 'tpl.width')}
        {num('height', 'tpl.height')}
        <Field label={t('barcodeType')}>
          <select className="ou-select" aria-label={t('barcodeType')} value={f.code} onChange={set('code')}>
            {CODES.map((c) => <option key={c} value={c}>{t(`codeKind.${c}` as Key)}</option>)}
          </select>
        </Field>
        <Field label={t('printerDpi')}>
          <select className="ou-select" aria-label={t('printerDpi')} value={f.dpi} onChange={set('dpi')}>
            {[203, 300, 600].map((d) => <option key={d} value={d}>{d} dpi</option>)}
          </select>
        </Field>
        <fieldset className="op-radios op-wide op-fieldset">
          <legend className="ou-label">{t('fields')}</legend>
          <div className="op-checks">
            {LABEL_FIELDS.map((k) => <label key={k} className="ou-check"><input type="checkbox" checked={f.fields.includes(k)} onChange={() => toggle(k)} />{t(`lf.${k}` as Key)}</label>)}
          </div>
        </fieldset>
        <Field label={t('sheetType')} wide>
          <select className="ou-select" aria-label={t('sheetType')} value={f.sheet} onChange={set('sheet')}>
            <option value="single">{t('sheet.single')}</option>
            <option value="a4">{t('sheet.a4')}</option>
          </select>
        </Field>
        {f.sheet === 'a4' && (
          <>
            {num('cols', 'tpl.cols')}
            {num('rows', 'tpl.rows')}
            {num('margin_top', 'tpl.margin_top')}
            {num('margin_left', 'tpl.margin_left')}
            {num('gap_x', 'tpl.gap_x')}
            {num('gap_y', 'tpl.gap_y')}
          </>
        )}
      </div>
      <p className="op-side-note op-flat">{t('templateHint')}</p>
    </Modal>
  );
}

import { useEffect, useMemo, useRef, useState } from 'react';
import { api, type DocInfo, type DocPage } from './api';
import { DataTable, type Col } from './components';
import type { QuestionDraft } from './dialogs';
import type { ViewProps } from './library';
import { readAsDataUrl } from './media';
import { fmtDateTime } from './model';
import { Icon, useSplitter, type ConfirmSpec } from './ui';

const MAX_EXCERPT = 4000;

export function MaterialView(p: ViewProps & { confirm: (c: ConfirmSpec | null) => void; onCreate: (d: QuestionDraft) => void }) {
  const { t, locale } = p;
  const [docs, setDocs] = useState<DocInfo[]>([]);
  const [loaded, setLoaded] = useState(false);
  const [sel, setSel] = useState<number | null>(null);
  const [pageNo, setPageNo] = useState(1);
  const [page, setPage] = useState<DocPage | null>(null);
  const [busy, setBusy] = useState(false);
  const [selection, setSelection] = useState('');
  const input = useRef<HTMLInputElement>(null);
  const textRef = useRef<HTMLDivElement>(null);
  const [listW, listHandle] = useSplitter(340, 220, 560, 'before', 'openlearn.materialList');

  const load = () => api.documents().then((l) => { setDocs(l); setLoaded(true); setSel((s) => (l.some((d) => d.id === s) ? s : l[0]?.id ?? null)); }, p.fail);
  useEffect(() => { if (p.active) void load(); }, [p.active, p.rev]);
  useEffect(() => { setPageNo(1); }, [sel]);
  useEffect(() => {
    if (sel === null) { setPage(null); return; }
    let live = true;
    api.documentPage(sel, pageNo).then((d) => { if (live) { setPage(d); setSelection(''); } }, p.fail);
    return () => { live = false; };
  }, [sel, pageNo]);
  useEffect(() => {
    const on = () => {
      const s = window.getSelection();
      const el = textRef.current;
      if (!s || !el || s.isCollapsed || !s.anchorNode || !el.contains(s.anchorNode)) { setSelection(''); return; }
      setSelection(s.toString().replace(/\s+/g, ' ').trim());
    };
    document.addEventListener('selectionchange', on);
    return () => document.removeEventListener('selectionchange', on);
  }, []);

  const importPdf = async (f: File | undefined) => {
    if (!f) return;
    setBusy(true);
    try {
      const d = await api.documentImport(f.name, await readAsDataUrl(f));
      p.toast(d.existing
        ? { kind: 'warn', title: t('pdfExists'), text: d.title }
        : { kind: 'ok', title: t('pdfImported'), text: t('pdfImportedText', { title: d.title, n: d.pages, k: d.pages_with_text }) });
      await load();
      setSel(d.id);
    } catch (e) { p.fail(e); } finally { setBusy(false); }
  };

  const cur = docs.find((d) => d.id === sel) ?? null;
  const create = () => {
    if (!cur || !page) return;
    const excerpt = (selection || '').slice(0, MAX_EXCERPT);
    p.onCreate({ topic_id: p.scope.topic_id, prompt: '', explanation: excerpt, reference: { title: cur.title, sha256: cur.sha256, page: page.page, excerpt } });
  };
  const del = () => cur && p.confirm({
    title: t('deletePdf'), body: t('deletePdfBody', { title: cur.title, n: cur.questions }), action: t('delete'), danger: true,
    run: () => { void api.documentDelete(cur.id).then(() => load(), p.fail); },
  });

  const cols: Col<DocInfo>[] = useMemo(() => [
    { key: 'title', label: t('colTitle'), render: (d) => d.title, title: (d) => `${d.title}\n${d.file_name}\nSHA-256 ${d.sha256}`, sort: (d) => d.title },
    { key: 'pages', label: t('colPages'), width: 64, num: true, render: (d) => d.pages, sort: (d) => d.pages },
    { key: 'q', label: t('colQuestions'), width: 84, num: true, render: (d) => d.questions, sort: (d) => d.questions },
  ], [t]);

  return (
    <div className="ol-viewcol">
      <div className="ol-viewhead">
        <div className="ol-viewtitle"><b>{t('view.material')}</b><span>{t('nDocuments', { n: docs.length })}</span></div>
        <span className="ou-grow" />
        <input ref={input} type="file" accept=".pdf,application/pdf" hidden aria-label={t('importPdf')} onChange={(e) => { void importPdf(e.target.files?.[0]); e.target.value = ''; }} />
        <button className="ou-btn" disabled={!cur} onClick={del}><Icon name="trash" />{t('deletePdf')}</button>
        <button className="ou-btn ou-primary" disabled={busy} onClick={() => input.current?.click()}><Icon name="download" />{busy ? t('importing') : t('importPdf')}</button>
      </div>
      <div className="ol-material">
        <div className="ol-material-list" style={{ flex: `0 0 ${listW}px` }}>
          <DataTable cols={cols} rows={docs} sel={sel} onSelect={setSel} onDelete={() => del()} label={t('documents')} className="ol-docs-table" initialSort={['title', 'asc']}
            empty={loaded ? <><Icon name="file" /><b>{t('noDocuments')}</b><span>{t('noDocumentsText')}</span></> : null} />
        </div>
        <div {...listHandle} aria-label={t('resizeList')} />
        <section className="ol-material-page" aria-label={t('pageText')}>
          {cur && page ? <>
            <div className="ol-page-bar">
              <button className="ou-icon-btn" aria-label={t('previousPage')} title={t('previousPage')} disabled={pageNo <= 1} onClick={() => setPageNo((n) => n - 1)}><Icon name="chev" className="ou-icon ol-flip" /></button>
              <label className="ol-inline">{t('page')}
                <input className="ou-input ol-num-input" type="number" min={1} max={cur.pages} aria-label={t('page')} value={pageNo}
                  onChange={(e) => { const n = Math.round(Number(e.target.value)); if (n >= 1 && n <= cur.pages) setPageNo(n); }} />
              </label>
              <span className="ol-muted">{t('ofPages', { n: cur.pages })}</span>
              <button className="ou-icon-btn" aria-label={t('nextPage')} title={t('nextPage')} disabled={pageNo >= cur.pages} onClick={() => setPageNo((n) => n + 1)}><Icon name="chev" /></button>
              <span className="ou-grow" />
              <span className="ol-muted ol-trunc" title={`SHA-256 ${cur.sha256}`}>{cur.file_name} · <code>{cur.sha256.slice(0, 12)}…</code> · {fmtDateTime(cur.imported, locale)}</span>
            </div>
            <div ref={textRef} className="ol-page-text" data-page={page.page} tabIndex={0}>
              {page.text.trim() ? page.text : <p className="ol-muted">{t('pageNoText')}</p>}
            </div>
            <div className="ol-page-actions">
              <span className="ol-muted ol-trunc" data-k="selection">{selection ? t('selectedChars', { n: selection.length }) : t('selectPassage')}</span>
              <span className="ou-grow" />
              <button className="ou-btn ou-primary" data-act="create-from-selection" disabled={!selection || !p.tree.some((s) => s.topics.length)} title={!p.tree.some((s) => s.topics.length) ? t('needTopic') : undefined} onClick={create}>
                <Icon name="plus" />{t('questionFromSelection')}
              </button>
            </div>
            <p className="ol-note">{t('materialNote')}</p>
          </> : (
            <div className="ou-empty"><Icon name="file" /><b>{t('noDocumentSelected')}</b><span>{t('materialNote')}</span></div>
          )}
        </section>
      </div>
    </div>
  );
}

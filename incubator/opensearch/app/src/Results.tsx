import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import type { Hit, SortKey } from './api';
import { useT, type Key } from './i18n';
import { formatSize, formatTime, snippetParts } from './model';
import { Icon } from './ui';

export const ROW = 28;

export function Snippet({ text }: { text?: string }) {
  return <>{snippetParts(text).map((m, i) => (m.hit ? <mark key={i}>{m.text}</mark> : <span key={i}>{m.text}</span>))}</>;
}

export function Results({ total, row, need, selected, onSelect, onOpen, onMenu, onCopy, sort, desc, onSort, content, resetKey }: {
  total: number;
  row: (i: number) => Hit | undefined;
  need: (first: number, last: number) => void;
  selected: number;
  onSelect: (i: number) => void;
  onOpen: (h: Hit) => void;
  onMenu: (h: Hit, x: number, y: number) => void;
  onCopy: (h: Hit) => void;
  sort: SortKey;
  desc: boolean;
  onSort: (k: SortKey) => void;
  content: boolean;
  resetKey: number;
}) {
  const t = useT();
  const box = useRef<HTMLDivElement>(null);
  const [top, setTop] = useState(0);
  const [height, setHeight] = useState(600);
  useLayoutEffect(() => {
    const el = box.current;
    if (!el) return;
    const ro = new ResizeObserver(() => setHeight(el.clientHeight));
    ro.observe(el);
    setHeight(el.clientHeight);
    return () => ro.disconnect();
  }, []);
  const first = Math.max(0, Math.floor(top / ROW) - 10);
  const last = Math.min(total - 1, Math.ceil((top + height) / ROW) + 10);
  useEffect(() => { if (total > 0) need(first, last); }, [first, last, total, need]);
  useEffect(() => { box.current?.scrollTo({ top: 0 }); setTop(0); }, [resetKey, sort, desc]);

  const reveal = (i: number) => {
    const el = box.current;
    if (!el) return;
    const head = 0;
    if (i * ROW < el.scrollTop + head) el.scrollTop = i * ROW;
    else if ((i + 1) * ROW > el.scrollTop + el.clientHeight) el.scrollTop = (i + 1) * ROW - el.clientHeight;
  };
  const move = (i: number) => {
    const n = Math.max(0, Math.min(total - 1, i));
    onSelect(n);
    reveal(n);
  };
  const onKey = (e: React.KeyboardEvent) => {
    const page = Math.max(1, Math.floor(height / ROW) - 1);
    const h = row(selected);
    if (e.key === 'ArrowDown') move(selected + 1);
    else if (e.key === 'ArrowUp') move(selected - 1);
    else if (e.key === 'PageDown') move(selected + page);
    else if (e.key === 'PageUp') move(selected - page);
    else if (e.key === 'Home') move(0);
    else if (e.key === 'End') move(total - 1);
    else if (e.key === 'Enter' && h) onOpen(h);
    else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'c' && h) onCopy(h);
    else if ((e.key === 'ContextMenu' || (e.shiftKey && e.key === 'F10')) && h && box.current) {
      const r = box.current.getBoundingClientRect();
      onMenu(h, r.left + 40, r.top + (selected + 1) * ROW - box.current.scrollTop);
    } else return;
    e.preventDefault();
  };

  const cols: [SortKey | null, Key, string][] = [['name', 'name', ''], ...(content ? [[null, 'match', ''] as [null, Key, string]] : []), ['path', 'folder', ''], ['size', 'size', 'ou-num'], ['modified', 'modified', ''], ['ext', 'type', '']];
  const rows = [];
  for (let i = first; i <= last; i++) {
    const h = row(i);
    rows.push(
      <div key={i} role="row" aria-rowindex={i + 2} aria-selected={i === selected} className="os-row" style={{ top: i * ROW }}
        onClick={() => onSelect(i)} onDoubleClick={() => h && onOpen(h)}
        onContextMenu={(e) => { e.preventDefault(); if (h) { onSelect(i); onMenu(h, e.clientX, e.clientY); } }}>
        {h ? (
          <>
            <span role="gridcell" className="os-name" title={h.name}><Icon name={h.kind === 'dir' ? 'folder' : h.kind === 'link' ? 'link' : 'file'} /><span>{h.name}</span></span>
            {content && <span role="gridcell" className="os-snippet" title={snippetParts(h.snippet).map((m) => m.text).join('')}><Snippet text={h.snippet} /></span>}
            <span role="gridcell" className="os-dir" title={h.dir}><bdi>{h.dir}</bdi></span>
            <span role="gridcell" className="ou-num">{h.kind === 'file' ? formatSize(h.size, t.locale) : ''}</span>
            <span role="gridcell">{formatTime(h.mtime, t.locale)}</span>
            <span role="gridcell" className="os-ext">{h.kind === 'dir' ? t('folderType') : h.kind === 'link' ? t('linkType') : h.ext}</span>
          </>
        ) : <span role="gridcell" className="os-loading" />}
      </div>,
    );
  }
  return (
    <div className={`os-grid${content ? ' os-content' : ''}`} role="grid" aria-rowcount={total + 1} aria-label={t('results', { n: total })}>
      <div role="row" className="os-row os-head" aria-rowindex={1}>
        {cols.map(([k, label, cls]) => k === null
          ? <span key={label} role="columnheader" className="os-headcell">{t(label)}</span>
          : (
            <button key={k} role="columnheader" className={cls} aria-sort={sort === k ? (desc ? 'descending' : 'ascending') : 'none'} onClick={() => onSort(k)}>
              {t(label)}{sort === k && <span className="os-sort" aria-hidden="true">{desc ? '▼' : '▲'}</span>}
            </button>
          ))}
      </div>
      <div className="os-body" ref={box} tabIndex={0} onKeyDown={onKey} onScroll={(e) => setTop(e.currentTarget.scrollTop)}>
        <div className="os-spacer" style={{ height: total * ROW }}>{rows}</div>
      </div>
    </div>
  );
}

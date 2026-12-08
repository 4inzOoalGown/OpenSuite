// OpenFile: Dialoge (Suche, Eigenschaften, Packen, Konflikt, Befehlspalette)
import { useEffect, useMemo, useRef, useState } from 'react';
import { I } from './icons';
import { cleanErr, fm, hasFm, runJob, type Conflict, type InitInfo, type OpSnap, type Props } from './api';
import { baseName, formatDate, formatSize, fuzzyScore, KIND_LABEL, kindOf, nameProblem, stemOf, type Entry } from './logic';
import { Modal } from './ui';

export interface SearchQ { name: string; regex: boolean; caseSensitive: boolean; type: 'all' | 'file' | 'dir'; exts: string; minSize: string; maxSize: string; after: string; before: string; text: string; hidden: boolean; scope: 'here' | 'both' | 'index' }
export const SEARCH_DEFAULTS: SearchQ = { name: '', regex: false, caseSensitive: false, type: 'all', exts: '', minSize: '', maxSize: '', after: '', before: '', text: '', hidden: true, scope: 'here' };
const localDay = (s: string, add = 0) => { const [y, m, d] = s.split('-').map(Number); return new Date(y, m - 1, d + add).getTime(); };
export function searchArgs(q: SearchQ) {
  const mb = (s: string) => (s.trim() ? Math.round(parseFloat(s.replace(',', '.')) * 1048576) : undefined);
  return {
    name: q.name, regex: q.regex, caseSensitive: q.caseSensitive, type: q.type === 'all' ? undefined : q.type,
    exts: q.exts.split(/[\s,;]+/).filter(Boolean), minSize: mb(q.minSize), maxSize: mb(q.maxSize),
    after: q.after ? localDay(q.after) : undefined, before: q.before ? localDay(q.before, 1) - 1 : undefined,
    text: q.text || undefined, hidden: q.hidden, max: 20000,
  };
}
export const describeQ = (q: SearchQ) => [q.name && `„${q.name}“`, q.text && `enthält „${q.text}“`, q.exts && `.${q.exts.split(/[\s,;]+/).filter(Boolean).join(' .')}`, q.minSize && `≥ ${q.minSize} MB`, q.maxSize && `≤ ${q.maxSize} MB`, q.after && `ab ${q.after}`, q.before && `bis ${q.before}`].filter(Boolean).join(', ') || 'alles';

export function SearchDialog({ init, where, other, indexOk, onSearch, onClose }: { init: SearchQ; where: string; other: string | null; indexOk: boolean; onSearch: (q: SearchQ) => void; onClose: () => void }) {
  const [q, setQ] = useState<SearchQ>(init);
  const set = (p: Partial<SearchQ>) => setQ((x) => ({ ...x, ...p }));
  let reErr = '';
  if (q.regex && q.name) try { new RegExp(q.name); } catch (e) { reErr = 'Regulärer Ausdruck ungültig'; }
  const go = () => { if (!reErr) { onSearch(q); onClose(); } };
  return (
    <Modal title="Suchen" onClose={onClose} wide foot={<><button className="btn ghost" onClick={() => setQ({ ...SEARCH_DEFAULTS, scope: q.scope })} style={{ marginRight: 'auto' }}>Zurücksetzen</button><button className="btn" onClick={onClose}>Abbrechen</button><button className="btn pri" disabled={!!reErr} onClick={go}><I name="search" />Suchen</button></>}>
      <div onKeyDown={(e) => { if (e.key === 'Enter' && (e.target as HTMLElement).tagName === 'INPUT') go(); }} className="of-form">
        <label className="fld"><span>Name (Wörter, * und ? als Platzhalter, mehrere Muster mit ;)</span><input value={q.name} onChange={(e) => set({ name: e.target.value })} autoFocus spellCheck={false} placeholder="z. B. offerte 2024  oder  *.dwg;*.dxf" /></label>
        <div className="row"><label className="of-chk"><input type="checkbox" checked={q.regex} onChange={(e) => set({ regex: e.target.checked })} />Regulärer Ausdruck</label><label className="of-chk"><input type="checkbox" checked={q.caseSensitive} onChange={(e) => set({ caseSensitive: e.target.checked })} />Gross/klein beachten</label><label className="of-chk"><input type="checkbox" checked={q.hidden} onChange={(e) => set({ hidden: e.target.checked })} />Versteckte Dateien</label></div>
        {reErr && <p className="bad of-small">{reErr}</p>}
        <div className="of-g3">
          <label className="fld"><span>Art</span><select value={q.type} onChange={(e) => set({ type: e.target.value as SearchQ['type'] })}><option value="all">Dateien und Ordner</option><option value="file">nur Dateien</option><option value="dir">nur Ordner</option></select></label>
          <label className="fld"><span>Endungen</span><input value={q.exts} onChange={(e) => set({ exts: e.target.value })} placeholder="pdf, docx" spellCheck={false} /></label>
          <label className="fld"><span>Enthält Text</span><input value={q.text} onChange={(e) => set({ text: e.target.value })} disabled={q.scope === 'index'} placeholder={q.scope === 'index' ? 'nicht im Index' : 'langsamer'} /></label>
        </div>
        <div className="of-g4">
          <label className="fld"><span>Grösse ab (MB)</span><input value={q.minSize} onChange={(e) => set({ minSize: e.target.value })} inputMode="decimal" /></label>
          <label className="fld"><span>bis (MB)</span><input value={q.maxSize} onChange={(e) => set({ maxSize: e.target.value })} inputMode="decimal" /></label>
          <label className="fld"><span>Geändert ab</span><input type="date" value={q.after} onChange={(e) => set({ after: e.target.value })} /></label>
          <label className="fld"><span>bis</span><input type="date" value={q.before} onChange={(e) => set({ before: e.target.value })} /></label>
        </div>
        <div className="seg wide">
          <button className={q.scope === 'here' ? 'on' : ''} onClick={() => set({ scope: 'here' })} title={where}>In {baseName(where) || where}</button>
          {other && <button className={q.scope === 'both' ? 'on' : ''} onClick={() => set({ scope: 'both' })}>In beiden Bereichen</button>}
          {hasFm && <button className={q.scope === 'index' ? 'on' : ''} disabled={!indexOk} onClick={() => set({ scope: 'index', text: '' })} title={indexOk ? '' : 'Noch kein Index: Werkzeuge → Suchindex'}>Im Index (sofort)</button>}
        </div>
      </div>
    </Modal>
  );
}

export function PropsDialog({ entries, local, onClose, onOpenSystem }: { entries: Entry[]; local: boolean; onClose: () => void; onOpenSystem?: () => void }) {
  const [p, setP] = useState<Props | null>(null);
  const [err, setErr] = useState('');
  const [sum, setSum] = useState<{ bytes: number; count: number; dirs: number; busy: boolean; cancel?: () => void } | null>(null);
  const one = entries.length === 1 ? entries[0] : null;
  useEffect(() => { if (one && local && hasFm) fm.props(one.path).then(setP, (e) => setErr(cleanErr(e))); }, []);
  const stopRef = useRef<() => void>(() => {});
  function measure() {
    const dirs = entries.filter((e) => e.dir);
    let bytes = entries.filter((e) => !e.dir).reduce((a, e) => a + e.size, 0), count = entries.length - dirs.length, nd = dirs.length;
    setSum({ bytes, count, dirs: nd, busy: true });
    let stop = false; const cancels: (() => void)[] = [];
    stopRef.current = () => { stop = true; cancels.forEach((c) => c()); };
    (async () => {
      for (const d of dirs) {
        if (stop) break;
        const j = runJob<{ bytes: number; count: number; tree: { files: number; dirs: number } }>('analyze', { root: d.path, depth: 0 });
        cancels.push(j.cancel);
        try { const r = await j.done; bytes += r.bytes; count += r.tree.files; nd += Math.max(0, r.count - r.tree.files); } catch { /* übersprungen */ }
        setSum({ bytes, count, dirs: nd, busy: true, cancel: () => { stop = true; cancels.forEach((c) => c()); } });
      }
      setSum({ bytes, count, dirs: nd, busy: false });
    })();
  }
  useEffect(() => { if (local && hasFm && entries.some((e) => e.dir)) measure(); else setSum({ bytes: entries.reduce((a, e) => a + (e.dir ? 0 : e.size), 0), count: entries.filter((e) => !e.dir).length, dirs: entries.filter((e) => e.dir).length, busy: false }); return () => stopRef.current(); }, []);
  const rows: [string, string][] = [];
  if (one) {
    rows.push(['Name', one.name], ['Art', p?.link ? `Verknüpfung auf ${p.target}${p.broken ? ' (Ziel fehlt)' : ''}` : KIND_LABEL[kindOf(one)]], ['Ort', one.path]);
    if (p) { rows.push(['Geändert', formatDate(p.mtime)], ['Erstellt', formatDate(p.birth || p.ctime)], ['Letzter Zugriff', formatDate(p.atime)], ['Attribute', [p.readonly && 'schreibgeschützt', p.hidden && 'versteckt', p.nlink > 1 && `${p.nlink} Hardlinks`].filter(Boolean).join(', ') || '–']); if (p.total) rows.push(['Laufwerk', `${formatSize(p.free || 0)} frei von ${formatSize(p.total)}`]); }
    else rows.push(['Geändert', formatDate(one.mtime)]);
  } else rows.push(['Auswahl', `${entries.length} Einträge`]);
  if (sum) rows.push(['Grösse', `${formatSize(sum.bytes)} (${sum.bytes.toLocaleString('de-CH')} Bytes)${sum.busy ? ' … wird gezählt' : ''}`], ['Inhalt', `${sum.count.toLocaleString('de-CH')} Dateien, ${sum.dirs.toLocaleString('de-CH')} Ordner`]);
  return (
    <Modal title={one ? `Eigenschaften: ${one.name}` : 'Eigenschaften'} onClose={() => { sum?.cancel?.(); onClose(); }} foot={<>{onOpenSystem && <button className="btn" onClick={onOpenSystem} style={{ marginRight: 'auto' }}>Windows-Eigenschaften …</button>}<button className="btn pri" onClick={() => { sum?.cancel?.(); onClose(); }}>OK</button></>}>
      <dl className="of-props">{rows.map(([k, v]) => <div key={k}><dt>{k}</dt><dd>{v}</dd></div>)}</dl>
      {err && <p className="bad">{err}</p>}
    </Modal>
  );
}

export function CompressDialog({ entries, info, onOk, onClose }: { entries: Entry[]; info: InitInfo | null; onOk: (name: string, format: string, level: number) => void; onClose: () => void }) {
  const base = entries.length === 1 ? stemOf(entries[0].name) : 'Archiv';
  const [name, setName] = useState(base);
  const [format, setFormat] = useState('zip');
  const [level, setLevel] = useState(6);
  const caps = info?.archive;
  const fmts: [string, string, boolean][] = [['zip', 'ZIP', true], ['7z', '7z (braucht 7-Zip)', !!caps?.['7z'].write], ['tar', 'TAR', !!caps?.tar.write]];
  const ext = '.' + format;
  const err = nameProblem(name + ext);
  return (
    <Modal title="Packen" onClose={onClose} foot={<><button className="btn" onClick={onClose}>Abbrechen</button><button className="btn pri" disabled={!!err} onClick={() => { onOk(name + ext, format, level); onClose(); }}><I name="pack" />Packen</button></>}>
      <p className="muted">{entries.length === 1 ? entries[0].name : `${entries.length} Einträge`}</p>
      <label className="fld"><span>Name</span><div className="row"><input style={{ flex: 1 }} value={name} onChange={(e) => setName(e.target.value)} autoFocus onKeyDown={(e) => { if (e.key === 'Enter' && !err) { onOk(name + ext, format, level); onClose(); } }} /><span className="muted">{ext}</span></div></label>
      <div className="seg">{fmts.map(([k, l, ok]) => <button key={k} className={format === k ? 'on' : ''} disabled={!ok} onClick={() => setFormat(k)} title={ok ? '' : 'Dafür fehlt 7-Zip oder tar'}>{l}</button>)}</div>
      {format === 'zip' && <label className="fld"><span>Kompression: {level === 0 ? 'keine (schnell)' : level >= 9 ? 'stark (langsam)' : 'normal'}</span><input type="range" min={0} max={9} value={level} onChange={(e) => setLevel(+e.target.value)} /></label>}
      {err && <p className="bad of-small">{err}</p>}
    </Modal>
  );
}

export function ConflictDialog({ op, onDecide, onCancel }: { op: OpSnap; onDecide: (action: string, all: boolean) => void; onCancel: () => void }) {
  const c = op.conflict as Conflict;
  const [all, setAll] = useState(false);
  const newer = c.srcTime && c.dstTime ? (c.srcTime > c.dstTime ? 'src' : c.srcTime < c.dstTime ? 'dst' : '') : '';
  return (
    <Modal title="Gibt es schon" onClose={() => onDecide('skip', false)} wide foot={<>
      <button className="btn ghost" onClick={onCancel} style={{ marginRight: 'auto' }}>Ganzen Auftrag abbrechen</button>
      <button className="btn" onClick={() => onDecide('skip', all)}>Überspringen</button>
      <button className="btn" onClick={() => onDecide('rename', all)}>Beide behalten</button>
      {!c.remote && !c.dstDir && <button className="btn" onClick={() => onDecide('newer', all)} title="Nur ersetzen, wenn die neue Datei jünger ist">Wenn neuer</button>}
      <button className="btn danger" onClick={() => onDecide('overwrite', all)}>Ersetzen</button>
    </>}>
      <p><b>{baseName(c.dst)}</b> gibt es im Ziel schon. {op.title}</p>
      <div className="of-cmp-head">
        <div><small className="muted">Neu</small><b title={c.src}>{c.src}</b>{c.srcSize != null && <small>{formatSize(c.srcSize)} · {formatDate(c.srcTime || 0)}{newer === 'src' ? ' · neuer' : ''}</small>}</div>
        <div><small className="muted">Bestehend</small><b title={c.dst}>{c.dst}</b>{c.dstSize != null && <small>{formatSize(c.dstSize)} · {formatDate(c.dstTime || 0)}{newer === 'dst' ? ' · neuer' : ''}</small>}</div>
      </div>
      {c.srcDir && c.dstDir && <p className="hint">Beides sind Ordner: „Ersetzen“ führt sie zusammen, bei Dateien darin wird wieder gefragt.</p>}
      <label className="of-chk"><input type="checkbox" checked={all} onChange={(e) => setAll(e.target.checked)} />Für alle weiteren Konflikte in diesem Auftrag</label>
      <p className="hint">Beim Ersetzen wird zuerst vollständig in eine Zwischendatei geschrieben, die alte Datei erst danach ersetzt.</p>
    </Modal>
  );
}

export interface Cmd { id: string; label: string; key?: string; icon?: string; run: () => void; disabled?: boolean; group?: string }
export function Palette({ cmds, onClose }: { cmds: Cmd[]; onClose: () => void }) {
  const [q, setQ] = useState('');
  const [i, setI] = useState(0);
  const list = useMemo(() => cmds.filter((c) => !c.disabled).map((c) => ({ c, s: q ? fuzzyScore(q, c.label + ' ' + (c.group || '')) : 1 })).filter((x) => x.s > 0).sort((a, b) => b.s - a.s).slice(0, 60).map((x) => x.c), [q, cmds]);
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => { ref.current?.querySelector('.on')?.scrollIntoView({ block: 'nearest' }); }, [i]);
  const run = (c?: Cmd) => { if (!c) return; onClose(); setTimeout(c.run, 0); };
  return (
    <div className="of-modal-bg top" onMouseDown={(e) => { if (e.target === e.currentTarget) onClose(); }}>
      <div className="of-palette card" role="dialog" aria-label="Befehle">
        <input className="of-input" autoFocus value={q} placeholder="Befehl suchen …" aria-label="Befehl suchen" onChange={(e) => { setQ(e.target.value); setI(0); }}
          onKeyDown={(e) => {
            if (e.key === 'ArrowDown') { e.preventDefault(); setI(Math.min(list.length - 1, i + 1)); }
            if (e.key === 'ArrowUp') { e.preventDefault(); setI(Math.max(0, i - 1)); }
            if (e.key === 'Enter') run(list[i]);
            if (e.key === 'Escape') onClose();
            e.stopPropagation();
          }} />
        <div ref={ref} className="of-pal-list" role="listbox">
          {list.map((c, k) => <button key={c.id} role="option" aria-selected={k === i} className={k === i ? 'on' : ''} onMouseEnter={() => setI(k)} onClick={() => run(c)}><span className="ic">{c.icon && <I name={c.icon} />}</span><span>{c.label}</span>{c.group && <small className="muted">{c.group}</small>}{c.key && <kbd>{c.key}</kbd>}</button>)}
          {!list.length && <p className="empty">Kein Befehl gefunden.</p>}
        </div>
      </div>
    </div>
  );
}

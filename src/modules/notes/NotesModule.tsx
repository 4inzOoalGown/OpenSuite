import { useEffect, useMemo, useRef, useState } from 'react';
import { Icon } from '../../suite/icons';
import { moduleSettings, setModuleSettings } from '../../suite/settings';
import { saveBlob } from '../shared/save';
import { Dictate } from '../shared/Dictate';

interface Note { id: string; title: string; body: string; pinned: boolean; color: string; updated: string }
const COLORS = ['', '#f2c94c', '#5cc27a', '#6fa3ff', '#ff6b78', '#b48cff'];
const uid = () => Math.random().toString(36).slice(2, 10);
const when = (iso: string) => new Date(iso).toLocaleString('de-CH', { day: '2-digit', month: '2-digit', year: '2-digit', hour: '2-digit', minute: '2-digit' });

export default function NotesModule() {
  const [notes, setNotes] = useState<Note[]>(() => moduleSettings<{ notes: Note[] }>('notes', { notes: [] }).notes);
  const [cur, setCur] = useState<string | null>(notes[0]?.id ?? null);
  const [q, setQ] = useState('');
  const [preview, setPreview] = useState(false);
  const [msg, setMsg] = useState('');
  useEffect(() => { const t = setTimeout(() => setModuleSettings('notes', { notes }), 300); return () => clearTimeout(t); }, [notes]);

  const n = notes.find((x) => x.id === cur) || null;
  const upd = (p: Partial<Note>) => setNotes((xs) => xs.map((x) => (x.id === cur ? { ...x, ...p, updated: new Date().toISOString() } : x)));
  const add = (body = '') => { const x: Note = { id: uid(), title: '', body, pinned: false, color: '', updated: new Date().toISOString() }; setNotes((xs) => [x, ...xs]); setCur(x.id); setPreview(false); };
  const list = useMemo(() => notes.filter((x) => !q || (x.title + ' ' + x.body).toLowerCase().includes(q.toLowerCase()))
    .sort((a, b) => Number(b.pinned) - Number(a.pinned) || b.updated.localeCompare(a.updated)), [notes, q]);
  const titleOf = (x: Note) => x.title || x.body.split('\n').find((l) => l.trim())?.replace(/^[-*#\s[\]x]+/i, '').slice(0, 60) || 'Neue Notiz';
  const open = (x: Note) => { const lines = x.body.split('\n'), t = lines.filter((l) => /^\s*[-*] \[[ xX]\]/.test(l)); return t.length ? `${t.filter((l) => /\[[xX]\]/.test(l)).length}/${t.length} erledigt` : ''; };

  const ta = useRef<HTMLTextAreaElement>(null);
  /** diktierten Text an der Schreibmarke einfügen (oder am Ende) */
  const insertText = (id: string, t: string) => setNotes((xs) => xs.map((x) => {
    if (x.id !== id) return x;
    const el = ta.current, here = el && cur === id && !preview && document.body.contains(el);
    const a = here ? el!.selectionStart : x.body.length, b = here ? el!.selectionEnd : x.body.length;
    const pre = x.body.slice(0, a), sep = pre && !/\s$/.test(pre) ? ' ' : '';
    return { ...x, body: pre + sep + t + x.body.slice(b), updated: new Date().toISOString() };
  }));

  /** Checkbox in der Vorschau umschalten */
  const toggleLine = (i: number) => { if (!n) return; const lines = n.body.split('\n'); lines[i] = lines[i].replace(/\[( |x|X)\]/, (m, c) => (c === ' ' ? '[x]' : '[ ]')); upd({ body: lines.join('\n') }); };

  return (
    <div className="notes">
      <aside className="card notes-list">
        <div className="row"><button className="btn sm pri" onClick={() => add()}><Icon name="plus" />Notiz</button><button className="btn sm" onClick={() => add('- [ ] ')}>Checkliste</button></div>
        <input className="search" style={{ width: '100%' }} placeholder="Suchen …" value={q} onChange={(e) => setQ(e.target.value)} />
        {list.map((x) => (
          <button key={x.id} className={'note-item' + (x.id === cur ? ' on' : '')} style={{ borderLeftColor: x.color || 'transparent' }} onClick={() => { setCur(x.id); }}>
            <b>{x.pinned ? '📌 ' : ''}{titleOf(x)}</b>
            <small className="muted">{when(x.updated)}{open(x) ? ` · ${open(x)}` : ''}</small>
          </button>
        ))}
        {!list.length && <p className="muted" style={{ fontSize: 13 }}>{q ? 'Nichts gefunden.' : 'Noch keine Notizen.'}</p>}
      </aside>
      <section className="card notes-edit">
        {!n ? <div className="empty">Notiz wählen oder neu anlegen.</div> : (<>
          <div className="row">
            <input className="p3-name" style={{ flex: 1 }} placeholder="Titel" value={n.title} onChange={(e) => upd({ title: e.target.value })} />
            {COLORS.map((c) => <button key={c || 'x'} className={'swatch' + (n.color === c ? ' on' : '')} style={{ background: c || 'var(--surface2)' }} title={c ? 'Farbe' : 'Keine Farbe'} onClick={() => upd({ color: c })} />)}
            <button className={'btn sm' + (n.pinned ? ' pri' : '')} onClick={() => upd({ pinned: !n.pinned })} title="Oben anheften">📌</button>
            <Dictate className="btn sm" label="Diktieren" onText={((id) => (t: string) => insertText(id, t))(n.id)} />
            <div className="seg"><button className={!preview ? 'on' : ''} onClick={() => setPreview(false)}>Schreiben</button><button className={preview ? 'on' : ''} onClick={() => setPreview(true)}>Ansicht</button></div>
          </div>
          {!preview ? <textarea ref={ta} className="notes-text" value={n.body} autoFocus placeholder={'Notiz schreiben …\n\n- [ ] Aufgabe\n- [x] erledigt\n# Überschrift'} onChange={(e) => upd({ body: e.target.value })}
            onKeyDown={(e) => {
              // Enter in einer Listen- oder Aufgabenzeile setzt die nächste fort
              if (e.key !== 'Enter') return;
              const el = e.currentTarget, a = el.selectionStart, before = el.value.slice(0, a), line = before.split('\n').pop() || '';
              const m = line.match(/^(\s*)([-*] \[[ xX]\] |[-*] |\d+\. )/);
              if (!m) return;
              e.preventDefault();
              if (line.trim() === m[2].trim()) { const v = el.value.slice(0, a - line.length) + el.value.slice(a); upd({ body: v }); return; }
              const next = m[1] + (/\[/.test(m[2]) ? '- [ ] ' : /^\d+/.test(m[2]) ? `${parseInt(m[2]) + 1}. ` : m[2]);
              const v = before + '\n' + next + el.value.slice(el.selectionEnd);
              upd({ body: v }); requestAnimationFrame(() => { el.selectionStart = el.selectionEnd = a + 1 + next.length; });
            }} />
            : <div className="notes-view">{n.body.split('\n').map((l, i) => {
              const t = l.match(/^\s*[-*] \[([ xX])\] (.*)$/);
              if (t) return <label key={i} className={'chk' + (t[1] !== ' ' ? ' done' : '')}><input type="checkbox" checked={t[1] !== ' '} onChange={() => toggleLine(i)} />{t[2]}</label>;
              const h = l.match(/^(#{1,3}) (.*)$/);
              if (h) return <div key={i} className={'nh' + h[1].length}>{h[2]}</div>;
              if (/^\s*[-*] /.test(l)) return <div key={i} className="nli">• {l.replace(/^\s*[-*] /, '')}</div>;
              return <div key={i} style={{ minHeight: '1.3em' }}>{l}</div>;
            })}</div>}
          <div className="row" style={{ justifyContent: 'space-between' }}>
            <small className="muted">Geändert {when(n.updated)} · gespeichert auf dem Stick</small>
            <div className="row">
              <button className="btn sm" onClick={async () => setMsg(await saveBlob(new Blob([`${n.title ? '# ' + n.title + '\n\n' : ''}${n.body}\n`], { type: 'text/markdown' }), `${(n.title || titleOf(n)).replace(/[<>:"/\\|?*]/g, '_')}.md`))}><Icon name="download" />Als Datei</button>
              <button className="btn sm ghost" onClick={() => { if (confirm('Notiz löschen?')) { setNotes((xs) => xs.filter((x) => x.id !== n.id)); setCur(null); } }}><Icon name="x" />Löschen</button>
            </div>
          </div>
          {msg && <p className="hint" style={{ margin: 0 }}>{msg}</p>}
        </>)}
      </section>
    </div>
  );
}

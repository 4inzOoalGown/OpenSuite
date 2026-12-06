import { useEffect, useMemo, useState } from 'react';
import { Icon } from '../../suite/icons';
import { desktop } from '../../suite/platform';
import { moduleSettings, setModuleSettings } from '../../suite/settings';
import { saveBlob } from '../shared/save';
import { Dictate } from '../shared/Dictate';
import { parseTree, fill, clean, type Template as FolderTpl } from '../folders/folders';

type Status = 'offen' | 'erledigt' | 'na';
interface Item { id: string; text: string; group: string; status: Status; due?: string; note?: string; doneAt?: string }
interface Project { id: string; nr: string; name: string; kunde: string; created: string; items: Item[]; archived?: boolean }
interface Tpl { id: string; name: string; text: string }
interface Saved { projects: Project[]; templates: Tpl[]; active: string | null }

const uid = () => Math.random().toString(36).slice(2, 10);
// Beispiele – frei anpassbar. „# Gruppe“ beginnt eine Gruppe, jede weitere Zeile ist ein Punkt.
const EXAMPLES: Tpl[] = [
  { id: 'neubau', name: 'Beispiel Neubau', text: '# Vorbereitung\nOfferte bestätigt\nPläne vom Architekten erhalten\nInstallationsanzeige eingereicht\n# Ausführung\nSchema erstellt\nMaterial bestellt\nVerteiler bestückt\n# Abschluss\nMess- und Prüfprotokoll\nSicherheitsnachweis (SiNa)\nFertigstellungsanzeige\nSchema und Pläne nachgeführt\nÜbergabe an Kunde mit Unterlagen\nRechnung gestellt' },
  { id: 'umbau', name: 'Beispiel Umbau', text: '# Vorbereitung\nBestand aufgenommen\nOfferte bestätigt\nInstallationsanzeige eingereicht\n# Ausführung\nAlte Installation zurückgebaut\nNeue Installation erstellt\n# Abschluss\nMess- und Prüfprotokoll\nSicherheitsnachweis (SiNa)\nFertigstellungsanzeige\nSchema nachgeführt\nRechnung gestellt' },
  { id: 'pv', name: 'Beispiel PV-Anlage', text: '# Vorbereitung\nAnschlussgesuch beim Netzbetreiber\nInstallationsanzeige eingereicht\nStatik / Dach geklärt\n# Ausführung\nModule montiert\nWechselrichter installiert\nZähler gewechselt (Netzbetreiber)\n# Abschluss\nMess- und Prüfprotokoll\nSicherheitsnachweis (SiNa)\nInbetriebnahmeprotokoll\nAnlagendokumentation an Kunde\nRechnung gestellt' },
];
const parseTpl = (text: string): { text: string; group: string }[] => {
  let g = 'Allgemein';
  return text.split(/\r?\n/).map((l) => l.trim()).filter(Boolean).flatMap((l) => { if (l.startsWith('#')) { g = l.replace(/^#+\s*/, '') || g; return []; } return [{ text: l.replace(/^[-*]\s*/, ''), group: g }]; });
};
const today = () => new Date().toISOString().slice(0, 10);

export default function ChecklistModule() {
  const saved = moduleSettings<Saved>('checklist', { projects: [], templates: EXAMPLES, active: null });
  const [projects, setProjects] = useState<Project[]>(saved.projects);
  const [templates, setTemplates] = useState<Tpl[]>(saved.templates.length ? saved.templates : EXAMPLES);
  const [active, setActive] = useState<string | null>(saved.active);
  const [view, setView] = useState<'projekt' | 'neu' | 'vorlagen'>(saved.projects.length ? 'projekt' : 'neu');
  const [showArchived, setShowArchived] = useState(false);
  const [msg, setMsg] = useState('');
  useEffect(() => { const t = setTimeout(() => setModuleSettings<Saved>('checklist', { projects, templates, active }), 300); return () => clearTimeout(t); }, [projects, templates, active]);

  const p = projects.find((x) => x.id === active) || null;
  const updP = (fn: (x: Project) => Project) => setProjects((xs) => xs.map((x) => (x.id === active ? fn(x) : x)));
  const updItem = (id: string, patch: Partial<Item>) => updP((x) => ({ ...x, items: x.items.map((i) => (i.id === id ? { ...i, ...patch } : i)) }));
  const stats = (x: Project) => { const rel = x.items.filter((i) => i.status !== 'na'); const done = rel.filter((i) => i.status === 'erledigt').length; const late = x.items.filter((i) => i.status === 'offen' && i.due && i.due < today()).length; return { done, total: rel.length, late }; };

  // ---------- neues Projekt ----------
  const [f, setF] = useState({ nr: '', name: '', kunde: '', tpl: templates[0]?.id || '', folders: false, folderTpl: '' });
  const folderTpls = moduleSettings<{ templates: FolderTpl[] }>('folders', { templates: [] }).templates;
  async function create() {
    const tpl = templates.find((t) => t.id === f.tpl);
    const np: Project = { id: uid(), nr: f.nr.trim(), name: f.name.trim() || 'Projekt', kunde: f.kunde.trim(), created: new Date().toISOString(), items: tpl ? parseTpl(tpl.text).map((i) => ({ ...i, id: uid(), status: 'offen' as Status })) : [] };
    setProjects((xs) => [np, ...xs]); setActive(np.id); setView('projekt');
    if (f.folders && desktop) {
      const ft = folderTpls.find((t) => t.id === f.folderTpl) || folderTpls[0];
      if (ft) {
        try {
          const fields = { nr: np.nr, name: np.name, kunde: np.kunde };
          const info = await desktop.info();
          const base = info.stickDir || (await desktop.chooseFolder());
          if (base) { const r = await desktop.makeFolders(base, clean(fill(ft.root || '{Nr}_{Name}', fields)) || np.name, parseTree(ft.tree, fields).paths); setMsg(`Ordner angelegt: ${r.root}`); }
        } catch (e: any) { setMsg('Ordner: ' + String(e?.message || e).replace(/^Error invoking remote method '[^']+': (Error: )?/, '')); }
      }
    }
    setF({ ...f, nr: '', name: '', kunde: '' });
  }

  async function exportPdf(x: Project) {
    const { PDFDocument, StandardFonts, rgb } = await import('pdf-lib');
    const pdf = await PDFDocument.create(), font = await pdf.embedFont(StandardFonts.Helvetica), bold = await pdf.embedFont(StandardFonts.HelveticaBold);
    let page = pdf.addPage([595.28, 841.89]), y = 790;
    const clean2 = (s: string) => s.replace(/[^\x20-\x7e -ÿ–]/g, '?');
    const line = (t: string, size: number, f = font, x0 = 50, color = rgb(0.1, 0.1, 0.1)) => { if (y < 60) { page = pdf.addPage([595.28, 841.89]); y = 790; } page.drawText(clean2(t), { x: x0, y, size, font: f, color }); y -= size * 1.5; };
    line(`${x.nr ? x.nr + ' – ' : ''}${x.name}`, 18, bold); if (x.kunde) line(`Kunde: ${x.kunde}`, 11);
    const s = stats(x); line(`Stand ${new Date().toLocaleDateString('de-CH')}: ${s.done} von ${s.total} erledigt`, 10, font, 50, rgb(0.4, 0.4, 0.4)); y -= 6;
    let g = '';
    for (const i of x.items) {
      if (i.group !== g) { g = i.group; y -= 4; line(g, 12, bold); }
      if (y < 60) { page = pdf.addPage([595.28, 841.89]); y = 790; }
      page.drawRectangle({ x: 52, y: y - 1, width: 9, height: 9, borderColor: rgb(0.3, 0.3, 0.3), borderWidth: 0.8 });
      if (i.status === 'erledigt') { page.drawLine({ start: { x: 53.5, y: y + 4 }, end: { x: 56, y: y + 1 }, thickness: 1.4, color: rgb(0.1, 0.5, 0.2) }); page.drawLine({ start: { x: 56, y: y + 1 }, end: { x: 60.5, y: y + 8 }, thickness: 1.4, color: rgb(0.1, 0.5, 0.2) }); }
      const extra = [i.status === 'na' ? 'entfällt' : '', i.due ? `bis ${new Date(i.due).toLocaleDateString('de-CH')}` : '', i.doneAt && i.status === 'erledigt' ? `erledigt ${new Date(i.doneAt).toLocaleDateString('de-CH')}` : ''].filter(Boolean).join(' · ');
      line(i.text + (extra ? `   (${extra})` : ''), 10.5, font, 68, i.status === 'na' ? rgb(0.55, 0.55, 0.55) : rgb(0.1, 0.1, 0.1));
      if (i.note) line(i.note, 9, font, 68, rgb(0.4, 0.4, 0.4));
    }
    setMsg(await saveBlob(new Blob([(await pdf.save()) as BlobPart], { type: 'application/pdf' }), `Checkliste ${x.nr ? x.nr + ' ' : ''}${x.name}.pdf`.replace(/[<>:"/\\|?*]/g, '_')));
  }

  const groups = useMemo(() => { const m = new Map<string, Item[]>(); p?.items.forEach((i) => { if (!m.has(i.group)) m.set(i.group, []); m.get(i.group)!.push(i); }); return [...m]; }, [p]);
  const shown = projects.filter((x) => !!x.archived === showArchived);

  return (
    <div className="chk-wrap">
      <aside className="card chk-list">
        <div className="row"><button className="btn sm pri" onClick={() => setView('neu')}><Icon name="plus" />Projekt</button><button className={'btn sm' + (view === 'vorlagen' ? ' pri' : '')} onClick={() => setView('vorlagen')}>Vorlagen</button></div>
        {shown.map((x) => { const s = stats(x); return (
          <button key={x.id} className={'note-item' + (x.id === active && view === 'projekt' ? ' on' : '')} onClick={() => { setActive(x.id); setView('projekt'); }}>
            <b>{x.nr ? x.nr + ' ' : ''}{x.name}</b>
            <small className={s.late ? 'bad' : 'muted'}>{s.done}/{s.total} erledigt{s.late ? ` · ${s.late} überfällig` : ''}</small>
            <div className="prog"><div style={{ width: `${s.total ? (s.done / s.total) * 100 : 0}%`, background: s.done === s.total && s.total ? 'var(--ok)' : undefined }} /></div>
          </button>); })}
        {!shown.length && <p className="muted" style={{ fontSize: 13 }}>{showArchived ? 'Kein Projekt im Archiv.' : 'Noch kein Projekt.'}</p>}
        <label className="chk" style={{ marginTop: 'auto', fontSize: 12.5 }}><input type="checkbox" checked={showArchived} onChange={(e) => setShowArchived(e.target.checked)} />Archiv zeigen</label>
      </aside>

      <section className="card chk-main">
        {view === 'neu' && (<div className="nas-form">
          <h3>Neues Projekt</h3>
          <div className="g2"><label className="fld"><span>Projektnummer</span><input value={f.nr} onChange={(e) => setF({ ...f, nr: e.target.value })} placeholder="z. B. 26-104" /></label>
            <label className="fld"><span>Projektname</span><input value={f.name} onChange={(e) => setF({ ...f, name: e.target.value })} placeholder="z. B. MFH Seestrasse" /></label></div>
          <label className="fld"><span>Kunde</span><input value={f.kunde} onChange={(e) => setF({ ...f, kunde: e.target.value })} /></label>
          <label className="fld"><span>Checkliste aus Vorlage</span><select value={f.tpl} onChange={(e) => setF({ ...f, tpl: e.target.value })}>{templates.map((t) => <option key={t.id} value={t.id}>{t.name}</option>)}<option value="">Leer</option></select></label>
          {desktop && <label className="chk"><input type="checkbox" checked={f.folders} disabled={!folderTpls.length} onChange={(e) => setF({ ...f, folders: e.target.checked })} /> Gleich die Projektordner anlegen {folderTpls.length ? '' : '(zuerst eine Vorlage in „Ordner-Vorlagen“ anlegen)'}</label>}
          {f.folders && folderTpls.length > 1 && <label className="fld"><span>Ordner-Vorlage</span><select value={f.folderTpl} onChange={(e) => setF({ ...f, folderTpl: e.target.value })}>{folderTpls.map((t) => <option key={t.id} value={t.id}>{t.name}</option>)}</select></label>}
          <button className="btn pri" disabled={!f.name.trim() && !f.nr.trim()} onClick={create}>Projekt anlegen</button>
        </div>)}

        {view === 'vorlagen' && (<div className="chk-tpl">
          <p className="hint" style={{ margin: 0 }}>Eine Zeile pro Punkt, „# Name“ beginnt eine Gruppe. Die Beispiele kannst du anpassen oder löschen.</p>
          {templates.map((t) => (
            <div key={t.id} className="card" style={{ padding: 10, display: 'grid', gap: 6 }}>
              <div className="row"><input className="p3-name" style={{ flex: 1 }} value={t.name} onChange={(e) => setTemplates((xs) => xs.map((x) => (x.id === t.id ? { ...x, name: e.target.value } : x)))} />
                <button className="btn sm ghost" onClick={() => { if (confirm(`Vorlage „${t.name}“ löschen?`)) setTemplates((xs) => xs.filter((x) => x.id !== t.id)); }}><Icon name="x" /></button></div>
              <textarea className="mono" rows={8} value={t.text} onChange={(e) => setTemplates((xs) => xs.map((x) => (x.id === t.id ? { ...x, text: e.target.value } : x)))} />
            </div>
          ))}
          <button className="btn sm" onClick={() => setTemplates((xs) => [...xs, { id: uid(), name: 'Neue Vorlage', text: '# Gruppe\nPunkt 1\nPunkt 2' }])}><Icon name="plus" />Vorlage</button>
        </div>)}

        {view === 'projekt' && (!p ? <div className="empty">Projekt links wählen oder neu anlegen.</div> : (<>
          <div className="row" style={{ justifyContent: 'space-between' }}>
            <div className="row" style={{ flex: 1 }}>
              <input className="p3-name" style={{ maxWidth: 110 }} value={p.nr} placeholder="Nr." onChange={(e) => updP((x) => ({ ...x, nr: e.target.value }))} />
              <input className="p3-name" style={{ flex: 1 }} value={p.name} onChange={(e) => updP((x) => ({ ...x, name: e.target.value }))} />
            </div>
            <div className="row">
              <button className="btn sm" onClick={() => exportPdf(p)}><Icon name="download" />PDF</button>
              <button className="btn sm" onClick={() => updP((x) => ({ ...x, archived: !x.archived }))}>{p.archived ? 'Aus dem Archiv' : 'Archivieren'}</button>
              <button className="btn sm ghost" onClick={() => { if (confirm(`Projekt „${p.name}“ löschen?`)) { setProjects((xs) => xs.filter((x) => x.id !== p.id)); setActive(null); } }}><Icon name="x" /></button>
            </div>
          </div>
          <input className="p3-name" style={{ fontWeight: 400 }} value={p.kunde} placeholder="Kunde" onChange={(e) => updP((x) => ({ ...x, kunde: e.target.value }))} />
          {(() => { const s = stats(p); return <div className="row"><div className="prog" style={{ flex: 1, height: 8 }}><div style={{ width: `${s.total ? (s.done / s.total) * 100 : 0}%`, background: s.done === s.total && s.total ? 'var(--ok)' : undefined }} /></div><b style={{ fontSize: 13 }}>{s.done} / {s.total}</b>{s.late > 0 && <span className="bad" style={{ fontSize: 13 }}>{s.late} überfällig</span>}</div>; })()}
          <div className="chk-items">
            {groups.map(([g, items]) => (
              <div key={g} className="chk-group">
                <input className="chk-gname" value={g} title="Gruppe umbenennen" onChange={(e) => { const v = e.target.value; updP((x) => ({ ...x, items: x.items.map((i) => (i.group === g ? { ...i, group: v } : i)) })); }} />
                {items.map((i) => (
                  <div key={i.id} className={'chk-item ' + i.status + (i.status === 'offen' && i.due && i.due < today() ? ' late' : '')}>
                    <button className="chk-box" title="Erledigt / offen" onClick={() => updItem(i.id, i.status === 'erledigt' ? { status: 'offen', doneAt: undefined } : { status: 'erledigt', doneAt: new Date().toISOString() })}>{i.status === 'erledigt' ? '✓' : i.status === 'na' ? '–' : ''}</button>
                    <input className="chk-text" value={i.text} onChange={(e) => updItem(i.id, { text: e.target.value })} />
                    <input type="date" className="chk-due" value={i.due || ''} title="Fällig bis" onChange={(e) => updItem(i.id, { due: e.target.value || undefined })} />
                    <button className="mini-btn" title={i.status === 'na' ? 'Wieder nötig' : 'Entfällt bei diesem Projekt'} onClick={() => updItem(i.id, { status: i.status === 'na' ? 'offen' : 'na' })}>{i.status === 'na' ? 'nötig' : 'entfällt'}</button>
                    <button className="mini-btn" title="Notiz" onClick={() => updItem(i.id, { note: i.note == null ? '' : undefined })}>✎</button>
                    <button className="mini-btn" title="Punkt löschen" onClick={() => updP((x) => ({ ...x, items: x.items.filter((y) => y.id !== i.id) }))}>✕</button>
                    {i.note != null && <div className="chk-note-row"><input className="chk-note" value={i.note} placeholder="Notiz, z. B. eingereicht am …" onChange={(e) => updItem(i.id, { note: e.target.value })} />
                      <Dictate title="Notiz diktieren" onText={((pid, iid) => (t: string) => setProjects((xs) => xs.map((x) => (x.id !== pid ? x : { ...x, items: x.items.map((y) => (y.id === iid ? { ...y, note: (y.note ? y.note.replace(/\s*$/, ' ') : '') + t } : y)) }))))(p.id, i.id)} /></div>}
                  </div>
                ))}
                <div className="row" style={{ gap: 6 }}>
                  <button className="mini-btn" onClick={() => updP((x) => ({ ...x, items: [...x.items, { id: uid(), text: 'Neuer Punkt', group: g, status: 'offen' }] }))}>+ Punkt in „{g}“</button>
                  <Dictate title={`Punkt in „${g}“ diktieren`} label="Punkt diktieren" onText={((pid, grp) => (t: string) => setProjects((xs) => xs.map((x) => (x.id !== pid ? x : { ...x, items: [...x.items, { id: uid(), text: t.replace(/[.!]\s*$/, ''), group: grp, status: 'offen' as const }] }))))(p.id, g)} />
                </div>
              </div>
            ))}
            <button className="btn sm" style={{ justifySelf: 'start' }} onClick={() => { let g = 'Neue Gruppe', k = 2; while (p.items.some((i) => i.group === g)) g = `Neue Gruppe ${k++}`; updP((x) => ({ ...x, items: [...x.items, { id: uid(), text: 'Neuer Punkt', group: g, status: 'offen' }] })); }}><Icon name="plus" />Gruppe</button>
          </div>
        </>))}
        {msg && <p className="hint" style={{ margin: 0 }}>{msg}</p>}
      </section>
    </div>
  );
}

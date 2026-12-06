import { useEffect, useMemo, useState } from 'react';
import { Icon } from '../../suite/icons';
import { desktop, download, isDesktop } from '../../suite/platform';
import { moduleSettings, setModuleSettings } from '../../suite/settings';
import { clean, EXAMPLE, fill, parseTree, type Fields, type Template } from './folders';

interface Saved { templates: Template[]; active: string; target: string }
const uid = () => Math.random().toString(36).slice(2, 9);

export default function FoldersModule() {
  const saved = moduleSettings<Saved>('folders', { templates: [EXAMPLE], active: EXAMPLE.id, target: '' });
  const [tpls, setTpls] = useState<Template[]>(saved.templates.length ? saved.templates : [EXAMPLE]);
  const [active, setActive] = useState(saved.active);
  const [target, setTarget] = useState(saved.target);
  const [f, setF] = useState<Fields>({ nr: '', name: '', kunde: '' });
  const [stick, setStick] = useState<string | null>(null);
  const [result, setResult] = useState<{ ok: boolean; text: string; dir?: string } | null>(null);

  useEffect(() => { desktop?.info().then((i) => setStick(i.stickDir)); }, []);
  useEffect(() => { setModuleSettings<Saved>('folders', { templates: tpls, active, target }); }, [tpls, active, target]);

  const t = tpls.find((x) => x.id === active) || tpls[0];
  const upd = (p: Partial<Template>) => setTpls((xs) => xs.map((x) => (x.id === t.id ? { ...x, ...p } : x)));
  const rootName = clean(fill(t.root || '{Nr}_{Name}', f).replace(/^_+|_+$/g, '')) || 'Neuer Ordner';
  const parsed = useMemo(() => parseTree(t.tree, f), [t.tree, f]);
  const dest = target || stick || '';
  const missing = /\{Nr\}/i.test(t.root + t.tree) && !f.nr ? 'Projektnummer' : /\{Name\}/i.test(t.root + t.tree) && !f.name ? 'Projektname' : '';

  async function create() {
    setResult(null);
    try {
      if (isDesktop) {
        const base = dest || (await desktop!.chooseFolder());
        if (!base) return;
        const r = await desktop!.makeFolders(base, rootName, parsed.paths);
        setResult({ ok: true, dir: r.root, text: `${r.created} Ordner erstellt${r.existed ? `, ${r.existed} gab es schon` : ''}: ${r.root}` });
      } else if ('showDirectoryPicker' in window) {
        const base: any = await (window as any).showDirectoryPicker({ mode: 'readwrite' });
        const root = await base.getDirectoryHandle(rootName, { create: true });
        for (const p of parsed.paths) { let d = root; for (const part of p.split('/')) d = await d.getDirectoryHandle(part, { create: true }); }
        setResult({ ok: true, text: `${parsed.paths.length + 1} Ordner erstellt in „${base.name}/${rootName}“` });
      } else await zip();
    } catch (e: any) {
      if (e?.name === 'AbortError') return;
      setResult({ ok: false, text: String(e?.message || e).replace(/^Error invoking remote method '[^']+': (Error: )?/, '') });
    }
  }
  async function zip() {
    const { default: JSZip } = await import('jszip');
    const z = new JSZip();
    const r = z.folder(rootName)!;
    parsed.paths.forEach((p) => r.folder(p));
    download(await z.generateAsync({ type: 'blob' }), `${rootName}.zip`);
    setResult({ ok: true, text: `${rootName}.zip heruntergeladen. Entpacken, dann ist die Ordnerstruktur da.` });
  }

  const depth = (p: string) => p.split('/').length - 1;
  const leaf = (p: string) => p.split('/').pop();

  return (
    <div className="fold">
      <div className="card fold-tpl">
        <h3>Vorlagen</h3>
        {tpls.map((x) => <button key={x.id} className={'item2' + (x.id === t.id ? ' on' : '')} onClick={() => setActive(x.id)}><Icon name="folder" /><span>{x.name}</span></button>)}
        <div className="row">
          <button className="btn sm" onClick={() => { const n = { id: uid(), name: 'Neue Vorlage', root: '{Nr}_{Name}', tree: '01_Ordner\n02_Ordner\n  Unterordner' }; setTpls((xs) => [...xs, n]); setActive(n.id); }}><Icon name="plus" />Neu</button>
          <button className="btn sm" onClick={() => { const n = { ...t, id: uid(), name: t.name + ' (Kopie)' }; setTpls((xs) => [...xs, n]); setActive(n.id); }}>Kopieren</button>
          {tpls.length > 1 && <button className="btn sm ghost" onClick={() => { if (confirm(`Vorlage „${t.name}“ löschen?`)) { const rest = tpls.filter((x) => x.id !== t.id); setTpls(rest); setActive(rest[0].id); } }}><Icon name="x" />Löschen</button>}
        </div>
      </div>

      <div className="card fold-edit">
        <label className="fld"><span>Name der Vorlage</span><input value={t.name} onChange={(e) => upd({ name: e.target.value })} /></label>
        <label className="fld"><span>Hauptordner</span><input value={t.root} onChange={(e) => upd({ root: e.target.value })} placeholder="{Nr}_{Name}" /></label>
        <label className="fld"><span>Unterordner: eine Zeile pro Ordner, einrücken = Unterordner</span>
          <textarea className="mono" rows={14} value={t.tree} spellCheck={false} onChange={(e) => upd({ tree: e.target.value })}
            onKeyDown={(e) => { if (e.key === 'Tab') { e.preventDefault(); const el = e.currentTarget, a = el.selectionStart; const v = el.value.slice(0, a) + '  ' + el.value.slice(el.selectionEnd); upd({ tree: v }); requestAnimationFrame(() => { el.selectionStart = el.selectionEnd = a + 2; }); } }} />
        </label>
        <p className="hint" style={{ margin: 0 }}>Platzhalter: <code>{'{Nr}'}</code> <code>{'{Name}'}</code> <code>{'{Kunde}'}</code> <code>{'{Jahr}'}</code> <code>{'{Datum}'}</code>. Zeilen mit # sind Notizen.</p>
        {parsed.errors.map((e) => <p key={e} className="warn" style={{ margin: 0, fontSize: 13 }}>{e}</p>)}
      </div>

      <div className="card fold-make">
        <h3>Projekt</h3>
        <div className="g2">
          <label className="fld"><span>Projektnummer</span><input value={f.nr} onChange={(e) => setF({ ...f, nr: e.target.value })} placeholder="z. B. 26-104" /></label>
          <label className="fld"><span>Projektname</span><input value={f.name} onChange={(e) => setF({ ...f, name: e.target.value })} placeholder="z. B. MFH Seestrasse" /></label>
        </div>
        <label className="fld"><span>Kunde (für {'{Kunde}'})</span><input value={f.kunde} onChange={(e) => setF({ ...f, kunde: e.target.value })} /></label>
        <div className="tree">
          <div className="tr root"><Icon name="folder" /><b>{rootName}</b></div>
          {parsed.paths.map((p) => <div key={p} className="tr" style={{ paddingLeft: 14 + depth(p) * 18 }}><Icon name="folder" />{leaf(p)}</div>)}
        </div>
        {isDesktop && (
          <div className="srow">
            <div style={{ minWidth: 0 }}><span className="muted" style={{ fontSize: 12 }}>Erstellen in</span><p style={{ margin: 0, fontSize: 13, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }} title={dest}>{dest ? `${dest}${!target && stick ? ' (USB-Stick / Ordner von OpenSuite)' : ''}` : 'wird beim Erstellen gefragt'}</p></div>
            <div style={{ display: 'flex', gap: 4, flex: 'none' }}>
              <button className="btn sm" onClick={async () => { const d = await desktop!.chooseFolder(); if (d) setTarget(d); }}>Ändern …</button>
              {target && stick && <button className="btn sm ghost" onClick={() => setTarget('')}>Stick</button>}
            </div>
          </div>
        )}
        <div className="row">
          <button className="btn pri" disabled={!!missing} onClick={create}><Icon name="folder" />Ordner erstellen</button>
          {!isDesktop && <button className="btn" disabled={!!missing} onClick={zip}><Icon name="zip" />Als ZIP</button>}
          {result?.dir && <button className="btn" onClick={() => desktop!.openPath(result.dir!)}>Ordner öffnen</button>}
        </div>
        {missing && <p className="hint" style={{ margin: 0 }}>{missing} eingeben.</p>}
        {result && <p className={result.ok ? 'ok' : 'bad'} style={{ margin: 0, fontSize: 13 }}>{result.text}</p>}
      </div>
    </div>
  );
}

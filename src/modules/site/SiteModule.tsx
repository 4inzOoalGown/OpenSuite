// Baustellen-Manager: Pendenzen und Mängel pro Baustelle, mit Fotos, Planmarkierung und PDF-Liste.
import { useEffect, useMemo, useRef, useState } from 'react';
import { Icon } from '../../suite/icons';
import { moduleSettings, setModuleSettings } from '../../suite/settings';
import { Dictate } from '../shared/Dictate';
import { saveBlob } from '../shared/save';
import { dateCH, siteReport } from './report';
import { delBlob, exportZip, getBlob, importZip, isOpen, newItem, newSite, overdue, PRIOS, STATUS, storeImage, storePlan, type Item, type ItemType, type Site, type Status } from './store';

interface Saved { sites: Site[]; sel: string | null; author: string }
const EXAMPLE = (): Site => {
  const s = newSite('Beispiel: MFH Lindenweg');
  s.address = 'Lindenweg 4, 8000 Musterhausen'; s.lead = 'Bauleitung Muster';
  const a = { ...newItem(s, 'mangel'), nr: 1, title: 'Steckdose Küche schief montiert', text: 'Abdeckung um ca. 5° verdreht, neu ausrichten.', place: 'EG Küche', firm: 'Elektro Beispiel AG', prio: 'tief' as const };
  const b = { ...newItem(s, 'pendenz'), nr: 2, title: 'Zählerplatz: Plombierung durch Netzbetreiber', text: 'Termin mit Netzbetreiber vereinbaren.', place: 'UG Technik', firm: 'Netzbetreiber', due: new Date(Date.now() + 7 * 864e5).toISOString().slice(0, 10) };
  const c = { ...newItem(s, 'mangel'), nr: 3, title: 'Kabeltrasse ohne Brandabschottung', text: 'Durchführung Technik → Treppenhaus noch offen. Abschottung EI 60 nachrüsten.', place: 'UG Gang', firm: 'Brandschutz AG', prio: 'hoch' as const, due: new Date(Date.now() - 2 * 864e5).toISOString().slice(0, 10) };
  s.items = [a, b, c]; s.nextNr = 4;
  return s;
};
type Filter = { type: '' | ItemType; status: '' | 'offen' | Status; firm: string; q: string };

export default function SiteModule() {
  const saved = moduleSettings<Saved>('site', { sites: [EXAMPLE()], sel: null, author: '' });
  const [sites, setSites] = useState<Site[]>(saved.sites);
  const [selSite, setSelSite] = useState<string | null>(saved.sel ?? saved.sites[0]?.id ?? null);
  const [author, setAuthor] = useState(saved.author);
  const [selItem, setSelItem] = useState<string | null>(null);
  const [tab, setTab] = useState<'liste' | 'plan'>('liste');
  const [f, setF] = useState<Filter>({ type: '', status: 'offen', firm: '', q: '' });
  const [pinFor, setPinFor] = useState<string | null>(null);
  const [rep, setRep] = useState({ photos: true, plan: true, scope: 'filter' as 'filter' | 'alle' });
  const [msg, setMsg] = useState('');
  const [busy, setBusy] = useState('');
  const zipRef = useRef<HTMLInputElement>(null), planRef = useRef<HTMLInputElement>(null), photoRef = useRef<HTMLInputElement>(null);
  useEffect(() => { setModuleSettings<Saved>('site', { sites, sel: selSite, author }); }, [sites, selSite, author]);

  const site = sites.find((s) => s.id === selSite) || null;
  const item = site?.items.find((i) => i.id === selItem) || null;
  const updSite = (p: Partial<Site> | ((s: Site) => Site)) => site && setSites((xs) => xs.map((s) => (s.id === site.id ? (typeof p === 'function' ? p(s) : { ...s, ...p }) : s)));
  const updItem = (id: string, p: Partial<Item>) => updSite((s) => ({ ...s, items: s.items.map((i) => (i.id === id ? { ...i, ...p, ...(p.status && !isOpen({ ...i, ...p } as Item) && !i.done ? { done: new Date().toISOString() } : {}) } : i)) }));
  const firms = useMemo(() => [...new Set(site?.items.map((i) => i.firm).filter(Boolean))].sort(), [site]);
  const places = useMemo(() => [...new Set(site?.items.map((i) => i.place).filter(Boolean))].sort(), [site]);
  const list = useMemo(() => (site?.items || []).filter((i) =>
    (!f.type || i.type === f.type) && (!f.status || (f.status === 'offen' ? isOpen(i) : i.status === f.status)) && (!f.firm || i.firm === f.firm)
    && (!f.q || `${i.nr} ${i.title} ${i.text} ${i.place} ${i.firm}`.toLowerCase().includes(f.q.toLowerCase())))
    .sort((a, b) => Number(isOpen(b)) - Number(isOpen(a)) || Number(overdue(b)) - Number(overdue(a)) || (a.due || '9999').localeCompare(b.due || '9999') || a.nr - b.nr), [site, f]);
  const counts = useMemo(() => ({ open: site?.items.filter(isOpen).length ?? 0, late: site?.items.filter((i) => overdue(i)).length ?? 0, all: site?.items.length ?? 0 }), [site]);

  function add(type: ItemType) {
    if (!site) return;
    const it = newItem(site, type);
    if (f.firm) it.firm = f.firm;
    updSite((s) => ({ ...s, items: [...s.items, it], nextNr: s.nextNr + 1 }));
    setSelItem(it.id); setTab('liste');
  }
  async function addPhotos(files: FileList | null) {
    if (!files || !item) return;
    setBusy('Fotos werden gespeichert …');
    try {
      const ids: string[] = [];
      for (const file of Array.from(files)) ids.push((await storeImage(file, file.name)).id);
      updItem(item.id, { photos: [...item.photos, ...ids] });
    } catch (e: any) { setMsg('Foto konnte nicht gelesen werden: ' + String(e?.message || e)); }
    setBusy('');
  }
  async function removeItem(it: Item) {
    for (const id of it.photos) await delBlob(id).catch(() => {});
    updSite((s) => ({ ...s, items: s.items.filter((i) => i.id !== it.id) }));
    setSelItem(null);
  }
  async function removeSite() {
    if (!site) return;
    for (const it of site.items) for (const id of it.photos) await delBlob(id).catch(() => {});
    if (site.plan) await delBlob(site.plan.id).catch(() => {});
    setSites((xs) => xs.filter((s) => s.id !== site.id)); setSelSite(null);
  }
  async function report() {
    if (!site) return;
    setBusy('PDF wird erstellt …');
    try {
      const items = rep.scope === 'alle' ? [...site.items].sort((a, b) => a.nr - b.nr) : list;
      const what = items.every((i) => i.type === 'mangel') ? 'Mängelliste' : items.every((i) => i.type === 'pendenz') ? 'Pendenzenliste' : 'Mängel- und Pendenzenliste';
      const filter = rep.scope === 'alle' ? 'alle Einträge' : [f.type && (f.type === 'mangel' ? 'nur Mängel' : 'nur Pendenzen'), f.status && (f.status === 'offen' ? 'offene' : f.status), f.firm && `Firma ${f.firm}`, f.q && `Suche «${f.q}»`].filter(Boolean).join(', ') || 'alle Einträge';
      const bytes = await siteReport(site, { title: what, items, photos: rep.photos, plan: rep.plan, filter, author }, (p) => setBusy(`PDF wird erstellt … ${Math.round(p * 100)} %`));
      setMsg(await saveBlob(new Blob([bytes as BlobPart], { type: 'application/pdf' }), `${what} ${site.name} ${new Date().toISOString().slice(0, 10)}.pdf`.replace(/[<>:"/\\|?*]/g, '_')));
    } catch (e: any) { setMsg('PDF: ' + String(e?.message || e)); }
    setBusy('');
  }
  async function csv() {
    if (!site) return;
    const rows = [['Nr', 'Typ', 'Titel', 'Beschreibung', 'Ort', 'Firma', 'Termin', 'Priorität', 'Status', 'Erfasst', 'Erledigt'],
      ...[...site.items].sort((a, b) => a.nr - b.nr).map((i) => [String(i.nr), i.type === 'mangel' ? 'Mangel' : 'Pendenz', i.title, i.text, i.place, i.firm, dateCH(i.due), i.prio, i.status, dateCH(i.created), dateCH(i.done || '')])];
    const t = '﻿' + rows.map((r) => r.map((c) => (/[;"\n]/.test(c) ? `"${c.replace(/"/g, '""')}"` : c)).join(';')).join('\r\n');
    setMsg(await saveBlob(new Blob([t], { type: 'text/csv' }), `${site.name} Liste.csv`.replace(/[<>:"/\\|?*]/g, '_')));
  }

  return (
    <div className="bs">
      <aside className="card bs-side">
        <div className="bs-sites">
          {sites.map((s) => (
            <button key={s.id} className={'bs-site' + (s.id === selSite ? ' on' : '')} onClick={() => { setSelSite(s.id); setSelItem(null); }}>
              <span>{s.name}</span><small>{s.items.filter(isOpen).length} offen</small>
            </button>))}
        </div>
        <div className="row">
          <button className="btn sm" onClick={() => { const s = newSite(); setSites((xs) => [...xs, s]); setSelSite(s.id); setSelItem(null); }}><Icon name="plus" />Baustelle</button>
          <button className="btn sm" onClick={() => zipRef.current?.click()}>Importieren …</button>
          <input ref={zipRef} type="file" hidden accept=".zip" onChange={async (e) => { const file = e.target.files?.[0]; e.target.value = ''; if (!file) return; try { const s = await importZip(file); setSites((xs) => [...xs, s]); setSelSite(s.id); setMsg(`${s.name} importiert.`); } catch (er: any) { setMsg(String(er.message || er)); } }} />
        </div>
        {site && (<>
          <h3>Baustelle</h3>
          <label className="fld"><span>Name</span><input value={site.name} onChange={(e) => updSite({ name: e.target.value })} /></label>
          <label className="fld"><span>Adresse</span><input value={site.address} onChange={(e) => updSite({ address: e.target.value })} /></label>
          <label className="fld"><span>Bauherr</span><input value={site.client} onChange={(e) => updSite({ client: e.target.value })} /></label>
          <label className="fld"><span>Bauleitung</span><input value={site.lead} onChange={(e) => updSite({ lead: e.target.value })} /></label>
          <span className="bs-lab">Plan für Markierungen</span>
          <div className="row">
            <button className="btn sm" onClick={() => planRef.current?.click()}>{site.plan ? 'Plan ersetzen …' : 'Plan laden (PDF/Bild) …'}</button>
            {site.plan && <button className="btn sm ghost" onClick={async () => { await delBlob(site.plan!.id).catch(() => {}); updSite({ plan: undefined }); }}>Entfernen</button>}
          </div>
          <input ref={planRef} type="file" hidden accept=".pdf,.png,.jpg,.jpeg,.webp,.heic" onChange={async (e) => { const file = e.target.files?.[0]; e.target.value = ''; if (!file) return; setBusy('Plan wird geladen …'); try { if (site.plan) await delBlob(site.plan.id).catch(() => {}); updSite({ plan: await storePlan(file) }); setTab('plan'); } catch (er: any) { setMsg('Plan: ' + String(er.message || er)); } setBusy(''); }} />
          <h3>Bericht</h3>
          <div className="seg"><button className={rep.scope === 'filter' ? 'on' : ''} onClick={() => setRep({ ...rep, scope: 'filter' })}>Wie gefiltert</button><button className={rep.scope === 'alle' ? 'on' : ''} onClick={() => setRep({ ...rep, scope: 'alle' })}>Alle</button></div>
          <label className="chk"><input type="checkbox" checked={rep.photos} onChange={(e) => setRep({ ...rep, photos: e.target.checked })} /> Fotos</label>
          {site.plan && <label className="chk"><input type="checkbox" checked={rep.plan} onChange={(e) => setRep({ ...rep, plan: e.target.checked })} /> Plan mit Markierungen</label>}
          <label className="fld"><span>Erstellt von (Fusszeile)</span><input value={author} onChange={(e) => setAuthor(e.target.value)} /></label>
          <div className="row"><button className="btn pri" onClick={report}><Icon name="download" />PDF</button><button className="btn" onClick={csv}>CSV</button></div>
          <div className="row">
            <button className="btn sm" onClick={async () => { setBusy('ZIP …'); setMsg(await saveBlob(await exportZip(site), `${site.name}.baustelle.zip`.replace(/[<>:"/\\|?*]/g, '_'))); setBusy(''); }}>Weitergeben (ZIP)</button>
            <button className="btn sm ghost" onClick={removeSite}><Icon name="x" />Baustelle löschen</button>
          </div>
          {busy && <p className="hint">{busy}</p>}
          {msg && <p className="hint">{msg}</p>}
        </>)}
      </aside>

      {site ? (<section className="bs-main">
        <div className="card bs-listcard">
          <div className="bs-top">
            <div className="seg"><button className={tab === 'liste' ? 'on' : ''} onClick={() => setTab('liste')}>Liste</button><button className={tab === 'plan' ? 'on' : ''} onClick={() => setTab('plan')}>Plan</button></div>
            <span className="muted bs-small">{counts.open} offen{counts.late ? <b className="bad"> · {counts.late} überfällig</b> : ''} · {counts.all} total</span>
            <span className="grow" />
            <button className="btn sm pri" onClick={() => add('mangel')}><Icon name="plus" />Mangel</button>
            <button className="btn sm" onClick={() => add('pendenz')}><Icon name="plus" />Pendenz</button>
          </div>
          <div className="bs-filter">
            <select value={f.type} onChange={(e) => setF({ ...f, type: e.target.value as Filter['type'] })}><option value="">Mängel und Pendenzen</option><option value="mangel">nur Mängel</option><option value="pendenz">nur Pendenzen</option></select>
            <select value={f.status} onChange={(e) => setF({ ...f, status: e.target.value as Filter['status'] })}><option value="">alle Status</option><option value="offen">offen + in Arbeit</option>{STATUS.map((s) => <option key={s} value={s}>nur {s}</option>)}</select>
            <select value={f.firm} onChange={(e) => setF({ ...f, firm: e.target.value })}><option value="">alle Firmen</option>{firms.map((x) => <option key={x}>{x}</option>)}</select>
            <input placeholder="Suchen" value={f.q} onChange={(e) => setF({ ...f, q: e.target.value })} />
          </div>
          {tab === 'liste' ? (
            <div className="bs-items">
              {list.map((i) => (
                <button key={i.id} className={'bs-item' + (i.id === selItem ? ' on' : '') + (isOpen(i) ? '' : ' done')} onClick={() => setSelItem(i.id)}>
                  <span className={'bs-nr ' + i.type}>{i.nr}</span>
                  <span className="bs-it">
                    <b>{i.title || <i className="muted">ohne Titel</i>}</b>
                    <small>{[i.place, i.firm].filter(Boolean).join(' · ') || ' '}</small>
                  </span>
                  {i.photos[0] && <Thumb id={i.photos[0]} className="bs-th" />}
                  <span className="bs-meta">
                    <span className={'bs-st s-' + i.status.replace(' ', '')}>{i.status}</span>
                    {i.due && <small className={overdue(i) ? 'bad' : 'muted'}>{dateCH(i.due)}</small>}
                  </span>
                </button>))}
              {!list.length && <p className="muted" style={{ padding: 12 }}>{site.items.length ? 'Nichts in dieser Auswahl.' : 'Noch keine Einträge. Oben «+ Mangel» oder «+ Pendenz».'}</p>}
            </div>
          ) : (
            <PlanPins site={site} items={list} sel={selItem} pinFor={pinFor}
              onPick={(id) => { setSelItem(id); }}
              onPin={(x, y) => { if (pinFor) { updItem(pinFor, { pin: { x, y } }); setPinFor(null); } }} />
          )}
        </div>

        <div className="card bs-detail">
          {item ? (<>
            <div className="bs-top">
              <div className="seg"><button className={item.type === 'mangel' ? 'on' : ''} onClick={() => updItem(item.id, { type: 'mangel' })}>Mangel</button><button className={item.type === 'pendenz' ? 'on' : ''} onClick={() => updItem(item.id, { type: 'pendenz' })}>Pendenz</button></div>
              <b>Nr. {item.nr}</b><span className="grow" />
              <button className="btn sm ghost" onClick={() => removeItem(item)}><Icon name="x" />Löschen</button>
            </div>
            <label className="fld"><span>Titel</span><input value={item.title} autoFocus={!item.title} onChange={(e) => updItem(item.id, { title: e.target.value })} /></label>
            <label className="fld"><span className="bs-labrow">Beschreibung <Dictate onText={(t) => updItem(item.id, { text: (item.text ? item.text + ' ' : '') + t })} /></span><textarea rows={4} value={item.text} onChange={(e) => updItem(item.id, { text: e.target.value })} /></label>
            <div className="bs-g2">
              <label className="fld"><span>Ort / Raum</span><input list="bs-places" value={item.place} onChange={(e) => updItem(item.id, { place: e.target.value })} /></label>
              <label className="fld"><span>Verantwortlich (Firma)</span><input list="bs-firms" value={item.firm} onChange={(e) => updItem(item.id, { firm: e.target.value })} /></label>
              <label className="fld"><span>Termin</span><input type="date" value={item.due} onChange={(e) => updItem(item.id, { due: e.target.value })} /></label>
              <label className="fld"><span>Priorität</span><select value={item.prio} onChange={(e) => updItem(item.id, { prio: e.target.value as Item['prio'] })}>{PRIOS.map((p) => <option key={p}>{p}</option>)}</select></label>
            </div>
            <datalist id="bs-places">{places.map((x) => <option key={x} value={x} />)}</datalist>
            <datalist id="bs-firms">{firms.map((x) => <option key={x} value={x} />)}</datalist>
            <span className="bs-lab">Status</span>
            <div className="seg bs-status">{STATUS.map((s) => <button key={s} className={item.status === s ? 'on' : ''} onClick={() => updItem(item.id, { status: s })}>{s}</button>)}</div>
            <span className="bs-lab">Fotos</span>
            <div className="bs-photos">
              {item.photos.map((id) => (
                <div key={id} className="bs-ph"><Thumb id={id} /><button className="btn sm ghost" title="Foto entfernen" onClick={async () => { await delBlob(id).catch(() => {}); updItem(item.id, { photos: item.photos.filter((x) => x !== id) }); }}><Icon name="x" /></button></div>))}
              <button className="bs-add" onClick={() => photoRef.current?.click()}><Icon name="photos" /><span>Foto</span></button>
              <input ref={photoRef} type="file" hidden multiple accept="image/*,.heic,.heif" capture="environment" onChange={(e) => { addPhotos(e.target.files); e.target.value = ''; }} />
            </div>
            {site.plan && <div className="row">
              <button className={'btn sm' + (pinFor === item.id ? ' pri' : '')} onClick={() => { setPinFor(pinFor === item.id ? null : item.id); setTab('plan'); }}>{pinFor === item.id ? 'Jetzt auf den Plan klicken' : item.pin ? 'Markierung verschieben' : 'Auf dem Plan markieren'}</button>
              {item.pin && <button className="btn sm ghost" onClick={() => updItem(item.id, { pin: undefined })}>Markierung entfernen</button>}
            </div>}
            <p className="hint">Erfasst {dateCH(item.created)}{item.done ? `, erledigt ${dateCH(item.done)}` : ''}</p>
          </>) : <p className="muted" style={{ margin: 0 }}>Eintrag in der Liste wählen oder mit «+ Mangel» bzw. «+ Pendenz» neu erfassen.</p>}
        </div>
      </section>) : <div className="card"><p className="muted">Links eine Baustelle wählen oder anlegen.</p></div>}
    </div>
  );
}

/** Bild aus der IndexedDB anzeigen */
function Thumb({ id, className }: { id: string; className?: string }) {
  const [url, setUrl] = useState('');
  useEffect(() => {
    let u = '', stop = false;
    getBlob(id).then((b) => { if (b && !stop) { u = URL.createObjectURL(b); setUrl(u); } });
    return () => { stop = true; if (u) URL.revokeObjectURL(u); };
  }, [id]);
  return url ? <img src={url} alt="" className={className} loading="lazy" /> : <span className={className} />;
}

/** Plan mit nummerierten Markierungen; im Markier-Modus setzt ein Klick die Position */
function PlanPins({ site, items, sel, pinFor, onPick, onPin }: { site: Site; items: Item[]; sel: string | null; pinFor: string | null; onPick: (id: string) => void; onPin: (x: number, y: number) => void }) {
  const [url, setUrl] = useState('');
  useEffect(() => {
    let u = ''; if (!site.plan) return;
    getBlob(site.plan.id).then((b) => { if (b) { u = URL.createObjectURL(b); setUrl(u); } });
    return () => { if (u) URL.revokeObjectURL(u); };
  }, [site.plan?.id]);
  if (!site.plan) return <p className="muted" style={{ padding: 12 }}>Links unter «Plan für Markierungen» einen Plan (PDF oder Bild) laden. Dann beim Eintrag «Auf dem Plan markieren».</p>;
  return (
    <div className={'bs-plan' + (pinFor ? ' pin' : '')}>
      <div className="bs-planin" style={{ aspectRatio: `${site.plan.w} / ${site.plan.h}` }}
        onClick={(e) => { if (!pinFor) return; const r = (e.currentTarget as HTMLElement).getBoundingClientRect(); onPin((e.clientX - r.left) / r.width, (e.clientY - r.top) / r.height); }}>
        {url && <img src={url} alt="Plan" draggable={false} />}
        {items.filter((i) => i.pin).map((i) => (
          <button key={i.id} className={'bs-pin ' + i.type + (i.id === sel ? ' on' : '') + (isOpen(i) ? '' : ' done')} style={{ left: `${i.pin!.x * 100}%`, top: `${i.pin!.y * 100}%` }} title={i.title}
            onClick={(e) => { e.stopPropagation(); onPick(i.id); }}>{i.nr}</button>))}
      </div>
      {pinFor && <p className="bs-pinhint">Auf den Plan klicken, um die Stelle zu markieren.</p>}
    </div>
  );
}

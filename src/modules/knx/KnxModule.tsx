// KNX-Studio: ETS-Projekt lesen, Gruppenadressen planen, Anlage über KNX-IP bedienen und mitlesen, Simulation ohne Anlage.
import { useEffect, useMemo, useRef, useState } from 'react';
import { Icon } from '../../suite/icons';
import { desktop } from '../../suite/platform';
import { moduleSettings, setModuleSettings } from '../../suite/settings';
import { saveBlob } from '../shared/save';
import { autoRooms, decodeNum, DPTS, dptLabel, encode, example, fmtValue, gaCsv, normDpt, readGaCsv, readKnxproj, SimBus, sortGa, uid, validGa, type GA, type KnxProject, type Room, type Telegram, type Widget, type WKind } from './model';

type Mode = 'sim' | 'bus';
type Tab = 'visu' | 'ga' | 'mon' | 'dev';
const KIND_DE: Record<WKind, string> = { switch: 'Schalter', dimmer: 'Dimmer', blind: 'Storen', temp: 'Temperatur', scene: 'Szene', value: 'Messwert' };
const SLOTS: Record<WKind, [keyof Widget['ga'], string][]> = {
  switch: [['sw', 'Schalten'], ['swS', 'Status']],
  dimmer: [['sw', 'Schalten'], ['swS', 'Status Ein/Aus'], ['dim', 'Helligkeit'], ['dimS', 'Status Helligkeit']],
  blind: [['move', 'Auf/Ab'], ['stop', 'Stopp'], ['pos', 'Position'], ['posS', 'Status Position']],
  temp: [['val', 'Istwert']], value: [['val', 'Wert']], scene: [['scene', 'Szene']],
};
const time = (t: number) => new Date(t).toLocaleTimeString('de-CH', { hour: '2-digit', minute: '2-digit', second: '2-digit' }) + '.' + String(t % 1000).padStart(3, '0');

export default function KnxModule() {
  const saved = moduleSettings<{ pr: KnxProject; ip: string }>('knx', { pr: example(), ip: '' });
  const [pr, setPr] = useState<KnxProject>(saved.pr);
  const [ip, setIp] = useState(saved.ip);
  const [mode, setMode] = useState<Mode>('sim');
  const [tab, setTab] = useState<Tab>('visu');
  const [room, setRoom] = useState<string | null>(pr.rooms[0]?.id ?? null);
  const [edit, setEdit] = useState(false);
  const [tel, setTel] = useState<Telegram[]>([]);
  const [vals, setVals] = useState<Record<string, number[]>>({});
  const [pause, setPause] = useState(false);
  const [bus, setBus] = useState<{ connected: boolean; ip: string; pa: string; error: string }>({ connected: false, ip: '', pa: '', error: '' });
  const [found, setFound] = useState<{ ip: string; name: string; pa: string }[] | null>(null);
  const [msg, setMsg] = useState('');
  const [q, setQ] = useState('');
  const fileRef = useRef<HTMLInputElement>(null);
  const prRef = useRef(pr); prRef.current = pr;
  const pauseRef = useRef(pause); pauseRef.current = pause;
  const gaMap = useMemo(() => new Map(pr.gas.map((g) => [g.addr, g])), [pr.gas]);
  useEffect(() => { setModuleSettings('knx', { pr, ip }); }, [pr, ip]);

  const onTel = (t: Telegram) => {
    if (t.type !== 'Lesen') setVals((v) => ({ ...v, [t.dst]: t.data }));
    if (!pauseRef.current) setTel((l) => [t, ...l].slice(0, 3000));
  };
  const sim = useMemo(() => new SimBus(() => prRef.current, onTel), []);
  useEffect(() => { if (mode !== 'sim') return; sim.tick(); const t = setInterval(() => sim.tick(), 15000); return () => clearInterval(t); }, [mode, sim]);
  useEffect(() => () => sim.stop(), [sim]);
  useEffect(() => {
    if (!desktop?.onKnxTelegram) return;
    const a = desktop.onKnxTelegram((t) => onTel(t as Telegram));
    const b = desktop.onKnxState((s) => setBus(s));
    desktop.knxState?.().then(setBus);
    return () => { a(); b(); };
  }, []);

  async function send(dst: string, kind: 'write' | 'read', value?: number | boolean | string) {
    if (!validGa(dst)) { setMsg(`Gruppenadresse «${dst}» ungültig.`); return; }
    const dpt = gaMap.get(dst)?.dpt || '1.001';
    const data = kind === 'read' ? 0 : encode(dpt, value ?? 0);
    try {
      if (mode === 'sim') kind === 'read' ? sim.read(dst) : sim.write(dst, data);
      else {
        await desktop!.knxSend({ dst, kind, data });
        if (kind === 'write') setVals((v) => ({ ...v, [dst]: Array.isArray(data) ? data : [data] }));
      }
    } catch (e: any) { setMsg(String(e?.message || e).replace(/^Error invoking remote method '[^']+': (Error: )?/, '')); }
  }
  const val = (addr?: string) => (addr ? decodeNum(gaMap.get(addr)?.dpt || '1.001', vals[addr] || []) : null);

  async function connect() {
    setMsg('');
    try { setBus(await desktop!.knxConnect({ ip: ip.trim() })); setMode('bus'); }
    catch (e: any) { setMsg(String(e?.message || e).replace(/^Error invoking remote method '[^']+': (Error: )?/, '')); }
  }
  async function search() { setFound(null); setMsg('Suche KNX-IP-Schnittstellen im Netz …'); const r = await desktop!.knxSearch(); setFound(r); setMsg(r.length ? '' : 'Keine Schnittstelle gefunden. IP-Adresse von Hand eingeben (steht in der ETS oder auf dem Gerät).'); if (r[0] && !ip) setIp(r[0].ip); }
  async function importFile(f?: File) {
    if (!f) return;
    try {
      let next: KnxProject;
      if (/\.knxproj$/i.test(f.name)) next = await readKnxproj(f, f.name);
      else if (/\.(csv|txt)$/i.test(f.name)) { const gas = readGaCsv(await f.text()); next = { name: f.name.replace(/\.\w+$/, ''), gas, devices: [], rooms: autoRooms(gas), source: f.name }; }
      else throw new Error('Möglich sind ETS-Projekte (.knxproj) und Gruppenadressen als CSV.');
      setPr(next); setRoom(next.rooms[0]?.id ?? null); setVals({}); setTel([]);
      setMsg(`${f.name}: ${next.gas.length} Gruppenadressen, ${next.devices.length} Geräte, ${next.rooms.length} Räume mit ${next.rooms.reduce((s, r) => s + r.widgets.length, 0)} Bedienelementen.`);
    } catch (e: any) { setMsg(String(e?.message || e)); }
  }
  const updRoom = (id: string, f: (r: Room) => Room) => setPr((p) => ({ ...p, rooms: p.rooms.map((r) => (r.id === id ? f(r) : r)) }));
  const updW = (rid: string, wid: string, p: Partial<Widget>) => updRoom(rid, (r) => ({ ...r, widgets: r.widgets.map((w) => (w.id === wid ? { ...w, ...p } : w)) }));
  const cur = pr.rooms.find((r) => r.id === room) || pr.rooms[0];
  const live = mode === 'sim' || bus.connected;

  return (
    <div className="kx">
      <div className="card kx-bar">
        <div className="seg"><button className={mode === 'sim' ? 'on' : ''} onClick={() => setMode('sim')}>Simulation</button><button className={mode === 'bus' ? 'on' : ''} disabled={!desktop} title={desktop ? '' : 'Nur in der Desktop-App'} onClick={() => setMode('bus')}>KNX-Anlage</button></div>
        {mode === 'bus' && desktop && (<>
          <input className="kx-ip" placeholder="IP der Schnittstelle, z. B. 192.168.1.20" value={ip} onChange={(e) => setIp(e.target.value)} list="kx-found" />
          <datalist id="kx-found">{found?.map((f) => <option key={f.ip} value={f.ip}>{f.name} ({f.pa})</option>)}</datalist>
          <button className="btn sm" onClick={search}>Suchen</button>
          {bus.connected ? <button className="btn sm" onClick={() => desktop!.knxDisconnect()}>Trennen</button> : <button className="btn sm pri" disabled={!ip.trim()} onClick={connect}>Verbinden</button>}
        </>)}
        <span className={'kx-state ' + (mode === 'sim' ? 'sim' : bus.connected ? 'on' : 'off')}>{mode === 'sim' ? 'Simulation: Aktoren antworten wie echte' : bus.connected ? `Verbunden mit ${bus.ip}${bus.pa ? ` als ${bus.pa}` : ''}` : bus.error || 'Nicht verbunden'}</span>
        <span className="grow" />
        <div className="seg">{(['visu', 'ga', 'mon', 'dev'] as Tab[]).map((t) => <button key={t} className={tab === t ? 'on' : ''} onClick={() => setTab(t)}>{{ visu: 'Bedienen', ga: 'Gruppenadressen', mon: 'Gruppenmonitor', dev: 'Geräte' }[t]}</button>)}</div>
      </div>
      {msg && <p className="hint kx-msg">{msg}</p>}

      {tab === 'visu' && (
        <div className="kx-visu">
          <aside className="card kx-rooms">
            <b className="kx-proj">{pr.name}</b>
            {pr.rooms.map((r) => <button key={r.id} className={'kx-room' + (r.id === cur?.id ? ' on' : '')} onClick={() => setRoom(r.id)}>{r.name}<small>{r.widgets.length}</small></button>)}
            {edit && <button className="btn sm" onClick={() => { const r = { id: uid(), name: 'Neuer Raum', widgets: [] }; setPr((p) => ({ ...p, rooms: [...p.rooms, r] })); setRoom(r.id); }}><Icon name="plus" />Raum</button>}
            <label className="chk kx-edit"><input type="checkbox" checked={edit} onChange={(e) => setEdit(e.target.checked)} /> Bearbeiten</label>
            {edit && <button className="btn sm ghost" onClick={() => { const rooms = autoRooms(pr.gas); setPr((p) => ({ ...p, rooms })); setRoom(rooms[0]?.id ?? null); }}>Aus Gruppenadressen neu</button>}
          </aside>
          <section className="kx-tiles">
            {cur && edit && <label className="fld kx-rname"><span>Raumname</span><input value={cur.name} onChange={(e) => updRoom(cur.id, (r) => ({ ...r, name: e.target.value }))} /></label>}
            <div className="kx-grid">
              {cur?.widgets.map((w) => (
                <div key={w.id} className={'card kx-w ' + w.kind}>
                  {edit ? (
                    <div className="kx-wedit">
                      <div className="row"><select value={w.kind} onChange={(e) => updW(cur.id, w.id, { kind: e.target.value as WKind })}>{(Object.keys(KIND_DE) as WKind[]).map((k) => <option key={k} value={k}>{KIND_DE[k]}</option>)}</select>
                        <button className="btn sm ghost" onClick={() => updRoom(cur.id, (r) => ({ ...r, widgets: r.widgets.filter((x) => x.id !== w.id) }))}><Icon name="x" /></button></div>
                      <input value={w.name} onChange={(e) => updW(cur.id, w.id, { name: e.target.value })} />
                      {SLOTS[w.kind].map(([k, l]) => (
                        <label key={k} className="kx-slot"><span>{l}</span><select value={w.ga[k] || ''} onChange={(e) => updW(cur.id, w.id, { ga: { ...w.ga, [k]: e.target.value || undefined } })}>
                          <option value="">–</option>{pr.gas.map((g) => <option key={g.addr} value={g.addr}>{g.addr} {g.name}</option>)}</select></label>))}
                      {w.kind === 'scene' && <label className="kx-slot"><span>Szenen-Nr.</span><input type="number" min={1} max={64} value={w.scene ?? 1} onChange={(e) => updW(cur.id, w.id, { scene: +e.target.value || 1 })} /></label>}
                    </div>
                  ) : <Control w={w} val={val} send={send} live={live} />}
                </div>))}
              {cur && edit && <button className="kx-add" onClick={() => updRoom(cur.id, (r) => ({ ...r, widgets: [...r.widgets, { id: uid(), kind: 'switch', name: 'Neu', ga: {} }] }))}><Icon name="plus" />Bedienelement</button>}
              {!cur && <p className="muted">Kein Raum. Ein ETS-Projekt laden oder bei «Bearbeiten» einen Raum anlegen.</p>}
            </div>
          </section>
        </div>)}

      {tab === 'ga' && (
        <div className="card kx-ga">
          <div className="row">
            <input placeholder="Suchen" value={q} onChange={(e) => setQ(e.target.value)} style={{ flex: 1, minWidth: 140 }} />
            <button className="btn sm pri" onClick={() => fileRef.current?.click()}>ETS-Projekt / CSV laden …</button>
            <button className="btn sm" onClick={async () => setMsg(await saveBlob(new Blob(['﻿' + gaCsv(pr)], { type: 'text/csv' }), `${pr.name} Gruppenadressen.csv`.replace(/[<>:"/\\|?*]/g, '_')))}>Als CSV (ETS-Import)</button>
            <button className="btn sm" onClick={() => { const last = [...pr.gas].sort((a, b) => sortGa(a.addr, b.addr)).pop(); const [a, b, c] = (last?.addr || '0/0/-1').split('/').map(Number); setPr((p) => ({ ...p, gas: [...p.gas, { addr: `${a}/${b}/${Math.min(255, c + 1)}`, name: 'Neu', dpt: '1.001', desc: '', main: last?.main || '', middle: last?.middle || '' }] })); }}><Icon name="plus" />Adresse</button>
            <button className="btn sm ghost" onClick={() => { const e = example(); setPr(e); setRoom(e.rooms[0].id); }}>Beispiel</button>
            <input ref={fileRef} type="file" hidden accept=".knxproj,.csv" onChange={(e) => { importFile(e.target.files?.[0]); e.target.value = ''; }} />
          </div>
          <div className="kx-table">
            <table>
              <thead><tr><th>Adresse</th><th>Name</th><th>Typ (DPT)</th><th>Hauptgruppe</th><th>Mittelgruppe</th><th>Wert</th><th /></tr></thead>
              <tbody>{pr.gas.map((g, i) => ({ g, i })).filter(({ g }) => !q || `${g.addr} ${g.name} ${g.main} ${g.middle}`.toLowerCase().includes(q.toLowerCase())).sort((a, b) => sortGa(a.g.addr, b.g.addr)).map(({ g, i }) => {
                const set = (p: Partial<GA>) => setPr((x) => ({ ...x, gas: x.gas.map((y, j) => (j === i ? { ...y, ...p } : y)) }));
                const dup = pr.gas.some((o, j) => j !== i && o.addr === g.addr);
                return (
                  <tr key={i}>
                    <td><input className={'kx-addr' + (!validGa(g.addr) || dup ? ' bad' : '')} value={g.addr} title={dup ? 'Doppelt vergeben' : ''} onChange={(e) => set({ addr: e.target.value.trim() })} /></td>
                    <td><input value={g.name} onChange={(e) => set({ name: e.target.value })} /></td>
                    <td><select value={normDpt(g.dpt)} onChange={(e) => set({ dpt: e.target.value })}><option value="">–</option>{DPTS.map(([d, l]) => <option key={d} value={d}>{d} {l}</option>)}{g.dpt && !DPTS.some((d) => d[0] === normDpt(g.dpt)) && <option value={normDpt(g.dpt)}>{normDpt(g.dpt)}</option>}</select></td>
                    <td><input value={g.main} onChange={(e) => set({ main: e.target.value })} /></td>
                    <td><input value={g.middle} onChange={(e) => set({ middle: e.target.value })} /></td>
                    <td className="kx-v">{vals[g.addr] ? fmtValue(g.dpt, vals[g.addr]) : ''}</td>
                    <td><button className="btn sm ghost" title="Löschen" onClick={() => setPr((x) => ({ ...x, gas: x.gas.filter((_, j) => j !== i) }))}><Icon name="x" /></button></td>
                  </tr>);
              })}</tbody>
            </table>
          </div>
          <p className="hint" style={{ margin: 0 }}>{pr.gas.length} Gruppenadressen · Quelle: {pr.source}. Geräte parametrieren und physikalische Adressen programmieren macht die ETS (Herstellerdaten nötig).</p>
        </div>)}

      {tab === 'mon' && <Monitor tel={tel} gaMap={gaMap} pause={pause} setPause={setPause} clear={() => setTel([])} send={send} gas={pr.gas} live={live} />}

      {tab === 'dev' && (
        <div className="card kx-ga">
          <div className="kx-table"><table>
            <thead><tr><th>Phys. Adresse</th><th>Name</th><th>Raum</th><th>Beschreibung</th></tr></thead>
            <tbody>{[...pr.devices].sort((a, b) => a.pa.localeCompare(b.pa, undefined, { numeric: true })).map((d, i) => <tr key={i}><td>{d.pa}</td><td>{d.name}</td><td>{d.room}</td><td>{d.desc}</td></tr>)}</tbody>
          </table></div>
          {!pr.devices.length && <p className="muted">Keine Geräte. Sie kommen aus dem ETS-Projekt (.knxproj).</p>}
        </div>)}
    </div>
  );
}

function Control({ w, val, send, live }: { w: Widget; val: (a?: string) => number | null; send: (dst: string, kind: 'write' | 'read', v?: number | boolean | string) => void; live: boolean }) {
  const g = w.ga;
  if (w.kind === 'switch' || w.kind === 'dimmer') {
    const on = !!(val(g.swS) ?? val(g.sw));
    const lvl = val(g.dimS) ?? val(g.dim);
    return (<>
      <div className="kx-wh"><b>{w.name}</b><span className={'kx-dot' + (on ? ' on' : '')} /></div>
      <div className="row">
        <button className={'btn' + (on ? ' pri' : '')} disabled={!live || !g.sw} onClick={() => send(g.sw!, 'write', 1)}>Ein</button>
        <button className={'btn' + (!on ? ' pri' : '')} disabled={!live || !g.sw} onClick={() => send(g.sw!, 'write', 0)}>Aus</button>
        {(g.swS || g.dimS) && <button className="btn sm ghost" disabled={!live} title="Status lesen" onClick={() => { if (g.swS) send(g.swS, 'read'); if (g.dimS) send(g.dimS, 'read'); }}><Icon name="retry" /></button>}
      </div>
      {w.kind === 'dimmer' && <label className="kx-slider"><input type="range" min={0} max={100} step={1} disabled={!live || !g.dim} value={lvl ?? 0} onChange={(e) => send(g.dim!, 'write', +e.target.value)} /><span>{lvl ?? '–'} %</span></label>}
    </>);
  }
  if (w.kind === 'blind') {
    const pos = val(g.posS) ?? val(g.pos);
    return (<>
      <div className="kx-wh"><b>{w.name}</b><span className="muted">{pos == null ? '–' : `${pos} % zu`}</span></div>
      <div className="kx-blind"><i style={{ height: `${pos ?? 0}%` }} /></div>
      <div className="row">
        <button className="btn" disabled={!live || !g.move} onClick={() => send(g.move!, 'write', 0)}>▲ Auf</button>
        <button className="btn" disabled={!live || !g.stop} onClick={() => send(g.stop!, 'write', 1)}>Stopp</button>
        <button className="btn" disabled={!live || !g.move} onClick={() => send(g.move!, 'write', 1)}>▼ Ab</button>
      </div>
      {g.pos && <label className="kx-slider"><input type="range" min={0} max={100} disabled={!live} value={pos ?? 0} onChange={(e) => send(g.pos!, 'write', +e.target.value)} /><span>Position</span></label>}
    </>);
  }
  if (w.kind === 'scene') return (<><div className="kx-wh"><b>{w.name}</b><span className="muted">Szene {w.scene ?? 1}</span></div><button className="btn pri" disabled={!live || !g.scene} onClick={() => send(g.scene!, 'write', w.scene ?? 1)}>Abrufen</button></>);
  const v = val(g.val);
  return (<>
    <div className="kx-wh"><b>{w.name}</b>{g.val && <button className="btn sm ghost" disabled={!live} title="Wert lesen" onClick={() => send(g.val!, 'read')}><Icon name="retry" /></button>}</div>
    <div className="kx-big">{v == null ? '–' : (w.kind === 'temp' ? v.toFixed(1).replace('.', ',') + ' °C' : String(Math.round(v * 100) / 100).replace('.', ','))}</div>
  </>);
}

function Monitor({ tel, gaMap, pause, setPause, clear, send, gas, live }: { tel: Telegram[]; gaMap: Map<string, GA>; pause: boolean; setPause: (b: boolean) => void; clear: () => void; send: (dst: string, kind: 'write' | 'read', v?: number | boolean | string) => void; gas: GA[]; live: boolean }) {
  const [f, setF] = useState('');
  const [dst, setDst] = useState(gas[0]?.addr || '1/0/0');
  const [v, setV] = useState('1');
  const list = tel.filter((t) => !f || `${t.dst} ${t.src} ${gaMap.get(t.dst)?.name || ''}`.toLowerCase().includes(f.toLowerCase()));
  async function csv() {
    const rows = [['Zeit', 'Quelle', 'Ziel', 'Name', 'Art', 'Wert', 'Rohdaten'], ...tel.slice().reverse().map((t) => [new Date(t.time).toISOString(), t.src, t.dst, gaMap.get(t.dst)?.name || '', t.type, fmtValue(gaMap.get(t.dst)?.dpt || '', t.data), t.data.map((x) => x.toString(16).padStart(2, '0')).join(' ')])];
    await saveBlob(new Blob(['﻿' + rows.map((r) => r.map((c) => (/[;"]/.test(c) ? `"${c.replace(/"/g, '""')}"` : c)).join(';')).join('\r\n')], { type: 'text/csv' }), `Gruppenmonitor ${new Date().toISOString().slice(0, 19).replace(/:/g, '-')}.csv`);
  }
  const g = gaMap.get(dst);
  return (
    <div className="card kx-ga">
      <div className="row kx-send">
        <input list="kx-gas" value={dst} onChange={(e) => setDst(e.target.value.trim())} style={{ width: 110 }} />
        <datalist id="kx-gas">{gas.map((x) => <option key={x.addr} value={x.addr}>{x.name}</option>)}</datalist>
        <span className="muted kx-small" style={{ minWidth: 140 }}>{g ? `${g.name} · ${dptLabel(g.dpt)}` : 'unbekannte Adresse (1.001)'}</span>
        <input value={v} onChange={(e) => setV(e.target.value)} style={{ width: 90 }} title="Wert (1/0, Prozent, °C …)" />
        <button className="btn sm pri" disabled={!live} onClick={() => send(dst, 'write', v)}>Schreiben</button>
        <button className="btn sm" disabled={!live} onClick={() => send(dst, 'read')}>Lesen</button>
        <span className="grow" />
        <input placeholder="Filter" value={f} onChange={(e) => setF(e.target.value)} style={{ width: 140 }} />
        <button className={'btn sm' + (pause ? ' pri' : '')} onClick={() => setPause(!pause)}>{pause ? 'Weiter' : 'Anhalten'}</button>
        <button className="btn sm" onClick={csv}>CSV</button>
        <button className="btn sm ghost" onClick={clear}>Leeren</button>
      </div>
      <div className="kx-table kx-mon"><table>
        <thead><tr><th>Zeit</th><th>Quelle</th><th>Ziel</th><th>Name</th><th>Art</th><th>Wert</th></tr></thead>
        <tbody>{list.slice(0, 500).map((t, i) => <tr key={tel.length - i} className={t.own ? 'own' : ''}><td>{time(t.time)}</td><td>{t.src}</td><td>{t.dst}</td><td>{gaMap.get(t.dst)?.name || ''}</td><td>{t.type}</td><td>{t.type === 'Lesen' ? '' : fmtValue(gaMap.get(t.dst)?.dpt || '', t.data)}</td></tr>)}</tbody>
      </table></div>
      <p className="hint" style={{ margin: 0 }}>{tel.length} Telegramme{list.length !== tel.length ? `, ${list.length} gefiltert` : ''}. Eigene Telegramme sind hervorgehoben.</p>
    </div>
  );
}

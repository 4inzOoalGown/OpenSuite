import { useEffect, useRef, useState } from 'react';
import { Icon } from '../../suite/icons';
import { desktop } from '../../suite/platform';
import { moduleSettings, setModuleSettings } from '../../suite/settings';
import { saveBlob } from '../shared/save';

type Tab = 'geraete' | 'ping' | 'ports' | 'wol' | 'trace';
type Dev = Awaited<ReturnType<NonNullable<typeof desktop>['netScan']>>[number];
const err = (e: any) => String(e?.message || e).replace(/^Error invoking remote method '[^']+': (Error: )?/, '');

export default function NetModule() {
  const [tab, setTab] = useState<Tab>('geraete');
  const [info, setInfo] = useState<Awaited<ReturnType<NonNullable<typeof desktop>['netInfo']>> | null>(null);
  const [adapter, setAdapter] = useState(0);
  const [devs, setDevs] = useState<Dev[] | null>(null);
  const [prog, setProg] = useState<{ done: number; total: number } | null>(null);
  const [withPorts, setWithPorts] = useState(true);
  const [msg, setMsg] = useState('');
  const saved = moduleSettings<{ wol: { name: string; mac: string }[]; host: string }>('net', { wol: [], host: '' });
  const [host, setHost] = useState(saved.host);
  const [wol, setWol] = useState(saved.wol);
  useEffect(() => { setModuleSettings('net', { wol, host }); }, [wol, host]);
  useEffect(() => { desktop?.netInfo().then(setInfo); return desktop?.onNetProgress((v) => setProg({ done: v.done, total: v.total })); }, []);

  if (!desktop) return <div className="card" style={{ padding: 20 }}><p className="muted" style={{ margin: 0 }}>Die Netzwerk-Werkzeuge brauchen die Desktop-App (Ping und Gerätesuche gehen im Browser nicht).</p></div>;
  const a = info?.adapters[adapter];

  async function scan() {
    if (!a) return;
    setDevs(null); setMsg(''); setProg({ done: 0, total: 1 });
    try { setDevs(await desktop!.netScan(a.ip, a.mask, { ports: withPorts })); } catch (e) { setMsg(err(e)); } finally { setProg(null); }
  }
  async function exportCsv() {
    if (!devs) return;
    const rows = [['IP', 'Name', 'MAC', 'Hersteller', 'Antwort ms', 'Offene Ports'], ...devs.map((d) => [d.ip, d.name, d.mac, d.vendor, d.ms ?? '', d.ports.map((p) => `${p.port} ${p.label}`).join(', ')])];
    setMsg(await saveBlob(new Blob(['﻿' + rows.map((r) => r.map((c) => `"${String(c).replace(/"/g, '""')}"`).join(';')).join('\r\n')], { type: 'text/csv' }), `Netzwerk ${a?.ip.split('.').slice(0, 3).join('.')}.x.csv`));
  }

  return (
    <div className="netw">
      <aside className="card netw-side">
        <h3>Dieser PC</h3>
        {info ? (<>
          <div className="kv"><span>Name</span><b>{info.hostname}</b></div>
          {info.adapters.length > 1 && <select className="sel" value={adapter} onChange={(e) => setAdapter(+e.target.value)}>{info.adapters.map((x, i) => <option key={x.ip} value={i}>{x.name} – {x.ip}</option>)}</select>}
          {a && (<>
            <div className="kv"><span>IP-Adresse</span><b>{a.ip}</b></div>
            <div className="kv"><span>Netz</span><b>{a.cidr}</b></div>
            <div className="kv"><span>Gateway</span><b>{a.gateway || '–'}</b></div>
            <div className="kv"><span>DNS</span><b>{a.dns || '–'}</b></div>
            <div className="kv"><span>MAC</span><b>{a.mac}</b></div>
          </>)}
        </>) : <p className="muted">Lese Netzwerk …</p>}
        <div className="seg" style={{ display: 'grid', marginTop: 8 }}>{([['geraete', 'Geräte suchen'], ['ping', 'Ping'], ['ports', 'Ports prüfen'], ['wol', 'Wake-on-LAN'], ['trace', 'Weg / DNS']] as [Tab, string][]).map(([k, l]) => <button key={k} className={tab === k ? 'on' : ''} onClick={() => setTab(k)}>{l}</button>)}</div>
      </aside>

      <section className="card netw-main">
        {tab === 'geraete' && (<>
          <div className="row">
            <button className="btn pri" disabled={!a || !!prog} onClick={scan}><Icon name="play" />Netz {a?.cidr} durchsuchen</button>
            <label className="chk"><input type="checkbox" checked={withPorts} onChange={(e) => setWithPorts(e.target.checked)} />auch Dienste erkennen (Web, Kamera, NAS …)</label>
            <span className="sp" style={{ flex: 1 }} />
            {devs && <button className="btn sm" onClick={exportCsv}><Icon name="download" />CSV</button>}
          </div>
          {prog && <div className="scan-prog"><small className="muted">{prog.done} von {prog.total} Adressen geprüft …</small><div className="prog"><div style={{ width: `${(prog.done / prog.total) * 100}%` }} /></div></div>}
          {devs && (<div className="nas-files"><table className="tbl2"><thead><tr><th>IP</th><th>Name</th><th>Hersteller</th><th>MAC</th><th>ms</th><th>Dienste</th><th /></tr></thead><tbody>
            {devs.map((d) => <tr key={d.ip} className={d.self ? 'on' : ''}>
              <td><b>{d.ip}</b>{d.self ? ' (dieser PC)' : d.ip === a?.gateway ? ' (Router)' : ''}</td><td>{d.name}</td><td>{d.vendor}</td><td className="mono1">{d.mac}</td><td>{d.ms ?? (d.arpOnly ? '–' : '')}</td>
              <td>{d.ports.map((p) => p.label || p.port).join(', ')}</td>
              <td style={{ whiteSpace: 'nowrap' }}>
                {d.ports.some((p) => [80, 443, 8080, 8443, 5000, 5001, 8123].includes(p.port)) && <button className="mini-btn" onClick={() => { const p = d.ports.find((x) => [443, 5001, 8443].includes(x.port)) || d.ports.find((x) => [80, 8080, 5000, 8123].includes(x.port))!; window.open(`${[443, 5001, 8443].includes(p.port) ? 'https' : 'http'}://${d.ip}${[80, 443].includes(p.port) ? '' : ':' + p.port}/`, '_blank'); }}>Öffnen</button>}
                <button className="mini-btn" onClick={() => { setHost(d.ip); setTab('ping'); }}>Ping</button>
                {d.mac && !d.self && <button className="mini-btn" title="Für Wake-on-LAN merken" onClick={() => { if (!wol.some((w) => w.mac === d.mac)) setWol([...wol, { name: d.name || d.vendor || d.ip, mac: d.mac }]); setMsg(`${d.mac} für Wake-on-LAN gemerkt`); }}>WoL</button>}
              </td></tr>)}
          </tbody></table></div>)}
          {devs && <p className="hint" style={{ margin: 0 }}>{devs.length} Geräte gefunden. Manche Geräte antworten nicht auf Ping und erscheinen nur über die ARP-Tabelle (ms „–“). Den Hersteller liefert die MAC-Adresse (IEEE-Liste).</p>}
          {!devs && !prog && <p className="muted">Sucht alle Geräte im eigenen Netz: Wechselrichter, Kameras, KNX-/Loxone-Server, Drucker, NAS, ESPHome. Mit „Öffnen“ direkt zur Weboberfläche.</p>}
        </>)}
        {tab === 'ping' && <Ping host={host} setHost={setHost} />}
        {tab === 'ports' && <Ports host={host} setHost={setHost} />}
        {tab === 'wol' && (<div className="nas-form">
          <p className="muted" style={{ margin: 0 }}>Weckt einen PC oder ein NAS im selben Netz, wenn Wake-on-LAN im Gerät eingeschaltet ist.</p>
          {wol.map((w, i) => <div key={i} className="row"><input className="p3-name" style={{ flex: 1 }} value={w.name} onChange={(e) => setWol(wol.map((x, j) => (j === i ? { ...x, name: e.target.value } : x)))} /><input className="p3-name mono1" style={{ width: 170 }} value={w.mac} onChange={(e) => setWol(wol.map((x, j) => (j === i ? { ...x, mac: e.target.value } : x)))} />
            <button className="btn sm pri" onClick={async () => { try { const b = a ? a.ip.split('.').slice(0, 3).join('.') + '.255' : undefined; await desktop!.netWol(w.mac, b); setMsg(`Weckruf an ${w.name} gesendet`); } catch (e) { setMsg(err(e)); } }}>Wecken</button>
            <button className="btn sm ghost" onClick={() => setWol(wol.filter((_, j) => j !== i))}><Icon name="x" /></button></div>)}
          <button className="btn sm" style={{ justifySelf: 'start' }} onClick={() => setWol([...wol, { name: 'Neues Gerät', mac: '' }])}><Icon name="plus" />Gerät</button>
        </div>)}
        {tab === 'trace' && <Trace host={host} setHost={setHost} />}
        {msg && <p className="hint" style={{ margin: 0 }}>{msg}</p>}
      </section>
    </div>
  );
}

function Ping({ host, setHost }: { host: string; setHost: (h: string) => void }) {
  const [on, setOn] = useState(false);
  const [res, setRes] = useState<(number | null)[]>([]);
  const onRef = useRef(false);
  async function loop() { while (onRef.current) { const r = await desktop!.netPing(host); setRes((x) => [...x, r.ok ? r.ms ?? 0 : null].slice(-120)); await new Promise((t) => setTimeout(t, 1000)); } }
  const start = () => { if (!host) return; setRes([]); onRef.current = true; setOn(true); loop(); };
  const stop = () => { onRef.current = false; setOn(false); };
  useEffect(() => () => { onRef.current = false; }, []);
  const ok = res.filter((x): x is number => x != null), lost = res.length - ok.length, max = Math.max(5, ...ok);
  return (<>
    <div className="row"><input className="p3-name" style={{ maxWidth: 260 }} placeholder="IP oder Name, z. B. 192.168.1.1" value={host} onChange={(e) => setHost(e.target.value)} onKeyDown={(e) => e.key === 'Enter' && !on && start()} />
      {on ? <button className="btn" onClick={stop}>Stopp</button> : <button className="btn pri" onClick={start}><Icon name="play" />Ping starten</button>}</div>
    {res.length > 0 && (<>
      <div className="row" style={{ gap: 18 }}><span>Antworten <b>{ok.length}</b></span><span className={lost ? 'bad' : ''}>Verloren <b>{lost}</b> ({Math.round((lost / res.length) * 100)} %)</span>{ok.length > 0 && <><span>min <b>{Math.min(...ok)} ms</b></span><span>Ø <b>{Math.round(ok.reduce((x, y) => x + y, 0) / ok.length)} ms</b></span><span>max <b>{Math.max(...ok)} ms</b></span></>}</div>
      <svg viewBox="0 0 600 120" className="spark" style={{ height: 140 }} preserveAspectRatio="none">{res.map((v, i) => <rect key={i} x={i * 5} y={v == null ? 0 : 120 - (v / max) * 116} width={4} height={v == null ? 120 : (v / max) * 116 + 2} fill={v == null ? '#e0482f' : 'var(--accent)'} opacity={v == null ? 0.5 : 1} />)}</svg>
    </>)}
  </>);
}

function Ports({ host, setHost }: { host: string; setHost: (h: string) => void }) {
  const [list, setList] = useState('21,22,23,25,53,80,443,445,502,554,1883,3389,5000,5001,6053,8080,8123,8443,9100');
  const [res, setRes] = useState<{ port: number; open: boolean; label: string }[] | null>(null);
  const [busy, setBusy] = useState(false);
  return (<>
    <div className="row"><input className="p3-name" style={{ maxWidth: 220 }} placeholder="IP oder Name" value={host} onChange={(e) => setHost(e.target.value)} />
      <input className="p3-name mono1" style={{ flex: 1 }} value={list} onChange={(e) => setList(e.target.value)} title="Ports, z. B. 80,443 oder 8000-8100" />
      <button className="btn pri" disabled={!host || busy} onClick={async () => { setBusy(true); try { setRes(await desktop!.netPorts(host, list)); } finally { setBusy(false); } }}>{busy ? 'prüfe …' : 'Prüfen'}</button></div>
    {res && <div className="port-grid">{res.map((p) => <span key={p.port} className={p.open ? 'open' : ''}>{p.port}{p.label ? ` ${p.label}` : ''}<b>{p.open ? 'offen' : 'zu'}</b></span>)}</div>}
    <p className="hint" style={{ margin: 0 }}>Nur eigene Geräte und Netze prüfen.</p>
  </>);
}

function Trace({ host, setHost }: { host: string; setHost: (h: string) => void }) {
  const [hops, setHops] = useState<{ n: number; ip: string; times: string[] }[]>([]);
  const [busy, setBusy] = useState(false);
  const [ips, setIps] = useState<string | null>(null);
  useEffect(() => desktop!.onNetTraceHop((h) => setHops((x) => [...x, h])), []);
  return (<>
    <div className="row"><input className="p3-name" style={{ maxWidth: 260 }} placeholder="z. B. google.ch" value={host} onChange={(e) => setHost(e.target.value)} />
      <button className="btn" disabled={!host} onClick={async () => { try { setIps((await desktop!.netDns(host)).join(', ')); } catch (e) { setIps(err(e)); } }}>Adresse auflösen</button>
      <button className="btn pri" disabled={!host || busy} onClick={async () => { setHops([]); setBusy(true); try { await desktop!.netTrace(host); } finally { setBusy(false); } }}>{busy ? 'läuft …' : 'Weg verfolgen'}</button></div>
    {ips && <p style={{ margin: 0 }}>{host} → <b>{ips}</b></p>}
    {hops.length > 0 && <table className="tbl2"><thead><tr><th>#</th><th>Station</th><th>Zeiten (ms)</th></tr></thead><tbody>{hops.map((h) => <tr key={h.n}><td>{h.n}</td><td>{h.ip || '*'}</td><td>{h.times.join(' / ') || '–'}</td></tr>)}</tbody></table>}
  </>);
}

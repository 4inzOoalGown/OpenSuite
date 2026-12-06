import { useEffect, useRef, useState } from 'react';
import { desktop } from '../../suite/platform';
import { saveBlob } from '../shared/save';

const A = (x: any): any[] => (Array.isArray(x) ? x : x ? [x] : []);
const GB = (b: number) => (b / 1024 ** 3).toFixed(b >= 100 * 1024 ** 3 ? 0 : 1) + ' GB';
const MB = (b: number) => (b >= 1024 ** 3 ? GB(b) : (b / 1024 ** 2).toFixed(0) + ' MB');
const dur = (s: number) => { const d = Math.floor(s / 86400), h = Math.floor((s % 86400) / 3600), m = Math.floor((s % 3600) / 60); return `${d ? d + ' T ' : ''}${h} h ${m} min`; };
const date = (v: any) => { if (!v) return ''; const m = String(v).match(/\/Date\((\d+)\)\//); const d = m ? new Date(+m[1]) : new Date(v); return isNaN(+d) ? String(v) : d.toLocaleDateString('de-CH'); };
const MEMTYPE: Record<number, string> = { 20: 'DDR', 21: 'DDR2', 24: 'DDR3', 26: 'DDR4', 34: 'DDR5', 35: 'LPDDR5' };
type Tab = 'uebersicht' | 'cpu' | 'board' | 'ram' | 'gpu' | 'disk' | 'system';

export default function SystemModule() {
  const [info, setInfo] = useState<any>(null);
  const [live, setLive] = useState<{ cpu: number; per: number[]; memTotal: number; memFree: number; uptime: number } | null>(null);
  const [hist, setHist] = useState<{ cpu: number[]; mem: number[] }>({ cpu: [], mem: [] });
  const [procs, setProcs] = useState<{ name: string; count: number; cpu: number; mem: number; title: string }[]>([]);
  const [sort, setSort] = useState<'cpu' | 'mem'>('mem');
  const [tab, setTab] = useState<Tab>('uebersicht');
  const [msg, setMsg] = useState('');
  const live0 = useRef(false);

  useEffect(() => {
    if (!desktop) return;
    desktop.sysStatic().then(setInfo);
    let stop = false;
    const tick = async () => {
      if (stop) return;
      const l = await desktop!.sysLive();
      if (!live0.current) { live0.current = true; setTimeout(tick, 500); return; }
      setLive(l);
      setHist((h) => ({ cpu: [...h.cpu, l.cpu].slice(-90), mem: [...h.mem, 1 - l.memFree / l.memTotal].slice(-90) }));
      setTimeout(tick, 1000);
    };
    tick();
    const pt = async () => { if (stop) return; setProcs(await desktop!.sysProcs()); setTimeout(pt, 3000); };
    pt();
    return () => { stop = true; };
  }, []);

  if (!desktop) return <div className="card" style={{ padding: 20 }}><p className="muted" style={{ margin: 0 }}>Die PC-Analyse braucht die Desktop-App: Ein Browser darf die Hardware nicht auslesen.</p></div>;

  const cpu = A(info?.cpu)[0], board = A(info?.board)[0], bios = A(info?.bios)[0], comp = A(info?.computer)[0], os = A(info?.os)[0];
  const vram = new Map(A(info?.vramReg).map((v: any) => [v.DriverDesc, v['HardwareInformation.qwMemorySize']]));
  const ramTotal = A(info?.ram).reduce((a: number, r: any) => a + Number(r.Capacity || 0), 0);
  const sorted = [...procs].sort((a, b) => (sort === 'cpu' ? b.cpu - a.cpu : b.mem - a.mem)).slice(0, 14);

  const rows: Record<Tab, [string, string][][]> = {
    uebersicht: [],
    cpu: [[['Name', cpu?.Name?.trim()], ['Hersteller', cpu?.Manufacturer], ['Kerne / Threads', `${cpu?.NumberOfCores} / ${cpu?.NumberOfLogicalProcessors}`], ['Takt (max.)', `${cpu?.MaxClockSpeed} MHz`], ['L2 / L3 Cache', `${(cpu?.L2CacheSize / 1024).toFixed(0)} MB / ${(cpu?.L3CacheSize / 1024).toFixed(0)} MB`], ['Sockel', cpu?.SocketDesignation], ['Beschreibung', cpu?.Description]]],
    board: [[['Mainboard', `${board?.Manufacturer ?? ''} ${board?.Product ?? ''}`], ['BIOS', `${bios?.Manufacturer ?? ''} ${bios?.SMBIOSBIOSVersion ?? ''}`], ['BIOS-Datum', date(bios?.ReleaseDate)], ['Computer', `${comp?.Manufacturer ?? ''} ${comp?.Model ?? ''}`], ['Systemtyp', comp?.SystemType]]],
    ram: [[['Gesamt', ramTotal ? GB(ramTotal) : ''], ['Bänke', `${A(info?.ram).length} von ${A(info?.ramSlots)[0]?.MemoryDevices ?? '?'} belegt`]], ...A(info?.ram).map((r: any) => [['Steckplatz', r.DeviceLocator], ['Grösse', GB(+r.Capacity)], ['Typ', MEMTYPE[r.SMBIOSMemoryType] || String(r.SMBIOSMemoryType || '')], ['Takt', `${r.ConfiguredClockSpeed || r.Speed} MT/s (max. ${r.Speed})`], ['Hersteller', r.Manufacturer], ['Teilenummer', String(r.PartNumber || '').trim()]] as [string, string][])],
    gpu: A(info?.gpu).map((g: any) => [['Name', g.Name], ['Grafikspeicher', vram.get(g.Name) ? GB(+vram.get(g.Name)) : g.AdapterRAM ? GB(+g.AdapterRAM) : ''], ['Treiber', `${g.DriverVersion} (${date(g.DriverDate)})`], ['Auflösung', g.CurrentHorizontalResolution ? `${g.CurrentHorizontalResolution} × ${g.CurrentVerticalResolution} @ ${g.CurrentRefreshRate} Hz` : 'kein Bildschirm'], ['Prozessor', g.VideoProcessor]] as [string, string][]),
    disk: [...A(info?.disks).map((d: any) => [['Laufwerk', d.FriendlyName], ['Art', `${d.MediaType} · ${d.BusType}`], ['Grösse', GB(+d.Size)], ['Zustand', d.HealthStatus === 'Healthy' ? 'Gesund' : d.HealthStatus]] as [string, string][])],
    system: [[['Windows', os?.Caption], ['Version', `${os?.Version} (Build ${os?.BuildNumber})`], ['Architektur', os?.OSArchitecture], ['Installiert am', date(os?.InstallDate)], ['Gestartet', date(os?.LastBootUpTime)], ['Laufzeit', live ? dur(live.uptime) : ''], ['Computername', info?.hostname]],
      ...A(info?.net).map((n: any) => [['Netzwerk', n.Name], ['Adapter', n.InterfaceDescription], ['Geschwindigkeit', n.LinkSpeed]] as [string, string][]),
      ...A(info?.battery).map((b: any) => [['Akku', `${b.EstimatedChargeRemaining} %`]] as [string, string][])],
  };
  const volumes = A(info?.volumes).filter((v: any) => v.Size > 0);

  async function report() {
    const L: string[] = [`OpenSuite PC-Analyse – ${new Date().toLocaleString('de-CH')}`, ''];
    for (const [t, groups] of [['Prozessor', rows.cpu], ['Mainboard', rows.board], ['Arbeitsspeicher', rows.ram], ['Grafik', rows.gpu], ['Laufwerke', rows.disk], ['System', rows.system]] as const) {
      L.push(`== ${t}`); groups.forEach((g) => { g.forEach(([k, v]) => v && L.push(`${k}: ${v}`)); L.push(''); });
    }
    volumes.forEach((v: any) => L.push(`${v.DeviceID} ${v.VolumeName || ''}: ${GB(v.Size - v.FreeSpace)} von ${GB(v.Size)} belegt`));
    setMsg(await saveBlob(new Blob([L.join('\r\n')], { type: 'text/plain' }), `PC-Analyse ${info?.hostname || ''}.txt`));
  }

  return (
    <div className="sys">
      <div className="row" style={{ justifyContent: 'space-between' }}>
        <div className="seg wide">{([['uebersicht', 'Übersicht'], ['cpu', 'Prozessor'], ['board', 'Mainboard'], ['ram', 'Speicher'], ['gpu', 'Grafik'], ['disk', 'Laufwerke'], ['system', 'System']] as [Tab, string][]).map(([k, l]) => <button key={k} className={tab === k ? 'on' : ''} onClick={() => setTab(k)}>{l}</button>)}</div>
        <button className="btn sm" onClick={report} disabled={!info}>Bericht speichern</button>
      </div>
      {!info && <p className="muted">Hardware wird gelesen …</p>}
      {msg && <p className="hint" style={{ margin: 0 }}>{msg}</p>}

      {tab === 'uebersicht' && (<>
        <div className="sys-cards">
          <Gauge title="Prozessor" value={live?.cpu ?? 0} sub={cpu?.Name?.trim() || ''} hist={hist.cpu} />
          <Gauge title="Arbeitsspeicher" value={live ? 1 - live.memFree / live.memTotal : 0} sub={live ? `${GB(live.memTotal - live.memFree)} von ${GB(live.memTotal)}` : ''} hist={hist.mem} />
          <div className="card sys-card">
            <b>Grafik</b>
            {A(info?.gpu).map((g: any) => <div key={g.Name} className="kv"><span>{g.Name}</span><b>{vram.get(g.Name) ? GB(+vram.get(g.Name)) : ''}</b></div>)}
            <p className="hint" style={{ margin: 0 }}>Grafikauslastung und Temperaturen gibt Windows ohne Administratorrechte nicht heraus.</p>
          </div>
        </div>
        {live && <div className="card sys-cores"><b>Kerne</b><div className="cores">{live.per.map((v, i) => <div key={i} title={`Kern ${i + 1}: ${Math.round(v * 100)} %`}><i style={{ height: `${Math.max(2, v * 100)}%` }} /></div>)}</div></div>}
        <div className="sys-two">
          <div className="card sys-card">
            <div className="row" style={{ justifyContent: 'space-between' }}><b>Was am meisten braucht</b>
              <div className="seg"><button className={sort === 'mem' ? 'on' : ''} onClick={() => setSort('mem')}>Speicher</button><button className={sort === 'cpu' ? 'on' : ''} onClick={() => setSort('cpu')}>Prozessor</button></div></div>
            <table className="tbl2"><thead><tr><th>Programm</th><th>Prozessor</th><th>Speicher</th></tr></thead><tbody>
              {sorted.map((p) => <tr key={p.name}><td title={p.title}>{p.name}{p.count > 1 ? ` (${p.count})` : ''}</td><td>{(p.cpu * 100).toFixed(1)} %</td><td>{MB(p.mem)}</td></tr>)}
            </tbody></table>
          </div>
          <div className="card sys-card">
            <b>Laufwerke</b>
            {volumes.map((v: any) => { const used = (v.Size - v.FreeSpace) / v.Size; return (
              <div key={v.DeviceID} className="vol"><div className="row" style={{ justifyContent: 'space-between' }}><span>{v.DeviceID} {v.VolumeName}</span><small className="muted">{GB(v.FreeSpace)} frei von {GB(v.Size)}</small></div>
                <div className="prog"><div style={{ width: `${used * 100}%`, background: used > 0.9 ? 'var(--bad)' : undefined }} /></div></div>); })}
          </div>
        </div>
      </>)}
      {tab !== 'uebersicht' && <div className="sys-groups">{rows[tab].map((g, i) => <div key={i} className="card sys-card">{g.filter(([, v]) => v && v !== 'undefined').map(([k, v]) => <div key={k} className="kv"><span>{k}</span><b>{v}</b></div>)}</div>)}</div>}
    </div>
  );
}

function Gauge({ title, value, sub, hist }: { title: string; value: number; sub: string; hist: number[] }) {
  const pts = hist.map((v, i) => `${(i / 89) * 200},${60 - v * 58}`).join(' ');
  return (
    <div className="card sys-card">
      <div className="row" style={{ justifyContent: 'space-between' }}><b>{title}</b><span className="big">{Math.round(value * 100)} %</span></div>
      <small className="muted" style={{ whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>{sub}</small>
      <svg viewBox="0 0 200 60" preserveAspectRatio="none" className="spark"><polyline points={pts} fill="none" stroke="var(--accent)" strokeWidth="1.5" vectorEffect="non-scaling-stroke" /></svg>
    </div>
  );
}

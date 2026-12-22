import { useEffect, useRef, useState } from 'react';
import { desktop, type GpuInfo } from '../../suite/platform';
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
  const [gpu, setGpu] = useState<GpuInfo[]>([]);
  const [perf, setPerf] = useState<any>(null);
  const [rates, setRates] = useState<{ net: number[]; disk: number[] }>({ net: [], disk: [] });
  const [admin, setAdmin] = useState<boolean | null>(null);
  const [adminData, setAdminData] = useState<any>(null);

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
    desktop.sysPerfStart();
    const offP = desktop.onSysPerf((v) => {
      setPerf(v);
      const rx = (v.net || []).reduce((a: number, n: any) => a + (+n.BytesReceivedPersec || 0), 0), tx = (v.net || []).reduce((a: number, n: any) => a + (+n.BytesSentPersec || 0), 0);
      const d = v.disk || {}; const dr = (+d.DiskReadBytesPersec || 0) + (+d.DiskWriteBytesPersec || 0);
      setRates((r) => ({ net: [...r.net, rx + tx].slice(-60), disk: [...r.disk, dr].slice(-60) }));
    });
    const offG = desktop.onSysGpu(setGpu);
    desktop.sysAdmin().then((a) => { setAdmin(a); if (a) desktop!.sysAdminData().then(setAdminData); });
    const pt = async () => { if (stop) { offP(); offG(); return; } setProcs(await desktop!.sysProcs()); setTimeout(pt, 3000); };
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
    ram: [[['Gesamt', ramTotal ? GB(ramTotal) : ''], ['Bänke', `${A(info?.ram).length} von ${A(info?.ramSlots)[0]?.MemoryDevices} belegt`]], ...A(info?.ram).map((r: any) => [['Steckplatz', r.DeviceLocator], ['Grösse', GB(+r.Capacity)], ['Typ', MEMTYPE[r.SMBIOSMemoryType] || String(r.SMBIOSMemoryType || '')], ['Takt', `${r.ConfiguredClockSpeed || r.Speed} MT/s (max. ${r.Speed})`], ['Hersteller', r.Manufacturer], ['Teilenummer', String(r.PartNumber || '').trim()]] as [string, string][])],
    gpu: A(info?.gpu).map((g: any) => [['Name', g.Name], ['Grafikspeicher', vram.get(g.Name) ? GB(+vram.get(g.Name)) : g.AdapterRAM ? GB(+g.AdapterRAM) : ''], ['Treiber', `${g.DriverVersion} (${date(g.DriverDate)})`], ['Auflösung', g.CurrentHorizontalResolution ? `${g.CurrentHorizontalResolution} × ${g.CurrentVerticalResolution} @ ${g.CurrentRefreshRate} Hz` : 'kein Bildschirm'], ['Prozessor', g.VideoProcessor]] as [string, string][]),
    disk: [...A(info?.disks).map((d: any) => [['Laufwerk', d.FriendlyName], ['Art', `${d.MediaType} · ${d.BusType}`], ['Grösse', GB(+d.Size)], ['Zustand', d.HealthStatus === 'Healthy' ? 'Gesund' : d.HealthStatus]] as [string, string][])],
    system: [[['Windows', os?.Caption], ['Version', `${os?.Version} (Build ${os?.BuildNumber})`], ['Architektur', os?.OSArchitecture], ['Installiert am', date(os?.InstallDate)], ['Gestartet', date(os?.LastBootUpTime)], ['Laufzeit', live ? dur(live.uptime) : ''], ['Computername', info?.hostname]],
      ...A(info?.net).map((n: any) => [['Netzwerk', n.Name], ['Adapter', n.InterfaceDescription], ['Geschwindigkeit', n.LinkSpeed]] as [string, string][]),
      ...A(info?.battery).map((b: any) => [['Akku', `${b.EstimatedChargeRemaining} %`]] as [string, string][])],
  };
  for (const k of Object.keys(rows) as Tab[]) rows[k] = rows[k].map((g) => g.filter(([, v]) => v?.trim() && !/undefined|NaN/.test(v))).filter((g) => g.length);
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
      {info && !cpu && !os && <p className="hint" style={{ margin: 0 }}>Windows hat keine Hardware-Angaben geliefert. Die Live-Werte funktionieren trotzdem.</p>}
      {msg && <p className="hint" style={{ margin: 0 }}>{msg}</p>}

      {tab === 'uebersicht' && (<>
        <div className="sys-cards">
          <Gauge title="Prozessor" value={live?.cpu ?? 0} sub={cpu?.Name?.trim() || ''} hist={hist.cpu} />
          <Gauge title="Arbeitsspeicher" value={live ? 1 - live.memFree / live.memTotal : 0} sub={live ? `${GB(live.memTotal - live.memFree)} von ${GB(live.memTotal)}` : ''} hist={hist.mem} />
          <div className="card sys-card">
            <b>Grafik</b>
            {gpu.length ? gpu.map((g) => (<div key={g.name} style={{ display: 'grid', gap: 3 }}>
              <small className="muted" style={{ whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>{g.name}</small>
              <div className="sys-mini"><span>Last <b>{g.load ?? '–'} %</b></span><span>Temperatur <b className={(g.temp ?? 0) > 83 ? 'bad' : ''}>{g.temp ?? '–'} °C</b></span></div>
              <div className="sys-mini"><span>Leistung <b>{g.power != null ? Math.round(g.power) : '–'} W</b>{g.powerLimit ? <small className="muted"> / {Math.round(g.powerLimit)}</small> : null}</span><span>Speicher <b>{g.memUsed != null ? (g.memUsed / 1024).toFixed(1) : '–'}</b><small className="muted"> / {g.memTotal ? (g.memTotal / 1024).toFixed(0) : '–'} GB</small></span></div>
              <div className="prog"><div style={{ width: `${g.load ?? 0}%` }} /></div>
            </div>)) : A(info?.gpu).map((g: any) => <div key={g.Name} className="kv"><span>{g.Name}</span><b>{vram.get(g.Name) ? GB(+vram.get(g.Name)) : ''}</b></div>)}
            {!gpu.length && <p className="hint" style={{ margin: 0 }}>Live-Werte gibt es für NVIDIA-Karten (nvidia-smi). Für AMD/Intel liefert Windows sie nicht ohne Zusatzsoftware.</p>}
          </div>
        </div>
        <div className="sys-cards">
          <Rate title="Netzwerk" value={rates.net[rates.net.length - 1] ?? 0} hist={rates.net} sub={perf ? (() => { const n = (perf.net || []).reduce((a: any, x: any) => ({ rx: a.rx + (+x.BytesReceivedPersec || 0), tx: a.tx + (+x.BytesSentPersec || 0) }), { rx: 0, tx: 0 }); return `↓ ${rate(n.rx)}   ↑ ${rate(n.tx)}`; })() : 'wird gemessen …'} />
          <Rate title="Laufwerke" value={rates.disk[rates.disk.length - 1] ?? 0} hist={rates.disk} sub={perf?.disk ? `Lesen ${rate(+perf.disk.DiskReadBytesPersec || 0)}   Schreiben ${rate(+perf.disk.DiskWriteBytesPersec || 0)}` : 'wird gemessen …'} />
          <div className="card sys-card">
            <b>Temperaturen</b>
            {gpu.map((g) => <div key={g.name} className="kv"><span>Grafikkarte</span><b>{g.temp ?? '–'} °C</b></div>)}
            {A(perf?.thermal).filter((t: any) => t.HighPrecisionTemperature > 0).map((t: any) => <div key={t.Name} className="kv"><span>Zone {String(t.Name).split('.').pop()}</span><b>{(t.HighPrecisionTemperature / 10 - 273.15).toFixed(1)} °C</b></div>)}
            {A(adminData?.disks).filter((d: any) => d.temp).map((d: any) => <div key={d.name} className="kv"><span>{d.name}</span><b>{d.temp} °C</b></div>)}
            {!admin && <p className="hint" style={{ margin: 0 }}>Prozessor- und SSD-Temperaturen: nur als Administrator (unten).</p>}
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
        <div className={'card sys-card' + (admin ? '' : ' sys-locked')}>
          <div className="row" style={{ justifyContent: 'space-between' }}>
            <b>Erweitert (Administrator)</b>
            {admin === false && <button className="btn sm pri" onClick={async () => { const ok = await desktop!.relaunchAdmin('system'); if (!ok) setMsg('Neustart als Administrator wurde abgebrochen.'); }}>Als Administrator neu starten</button>}
            {admin && <span className="ok" style={{ fontSize: 13 }}>läuft als Administrator</span>}
          </div>
          {!admin && <p className="hint" style={{ margin: 0 }}>Windows gibt SSD-Zustand, SSD-Temperatur, Abnutzung, Betriebsstunden und Lesefehler nur mit Administratorrechten heraus. Beim Neustart fragt Windows nach (Benutzerkontensteuerung).</p>}
          <table className="tbl2"><thead><tr><th>Laufwerk</th><th>Temperatur</th><th>Max.</th><th>Abnutzung</th><th>Betriebsstunden</th><th>Lese-/Schreibfehler</th></tr></thead><tbody>
            {(admin ? A(adminData?.disks) : A(info?.disks).map((d: any) => ({ name: d.FriendlyName }))).map((d: any) => <tr key={d.name}><td>{d.name}</td><td>{d.temp != null ? `${d.temp} °C` : '–'}</td><td>{d.tempMax ? `${d.tempMax} °C` : '–'}</td><td>{d.wear != null ? `${d.wear} %` : '–'}</td><td>{d.hours != null ? Number(d.hours).toLocaleString('de-CH') + ' h' : '–'}</td><td>{d.readErr != null ? `${d.readErr} / ${d.writeErr ?? 0}` : '–'}</td></tr>)}
          </tbody></table>
          {admin && A(adminData?.acpi).length > 0 && <div className="sys-mini">{A(adminData.acpi).map((t: any) => <span key={t.InstanceName}>ACPI-Zone <b>{(t.CurrentTemperature / 10 - 273.15).toFixed(1)} °C</b></span>)}</div>}
        </div>
      </>)}
      {tab !== 'uebersicht' && <div className="sys-groups">{rows[tab].map((g, i) => <div key={i} className="card sys-card">{g.map(([k, v]) => <div key={k} className="kv"><span>{k}</span><b>{v}</b></div>)}</div>)}</div>}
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

const rate = (b: number) => (b >= 1048576 ? `${(b / 1048576).toFixed(1)} MB/s` : `${(b / 1024).toFixed(0)} KB/s`);
function Rate({ title, value, hist, sub }: { title: string; value: number; hist: number[]; sub: string }) {
  const max = Math.max(1024 * 64, ...hist);
  const pts = hist.map((v, i) => `${(i / 59) * 200},${60 - (v / max) * 56}`).join(' ');
  return (
    <div className="card sys-card">
      <div className="row" style={{ justifyContent: 'space-between' }}><b>{title}</b><span className="big" style={{ fontSize: 17 }}>{rate(value)}</span></div>
      <small className="muted">{sub}</small>
      <svg viewBox="0 0 200 60" preserveAspectRatio="none" className="spark"><polyline points={pts} fill="none" stroke="var(--blue)" strokeWidth="1.5" vectorEffect="non-scaling-stroke" /></svg>
    </div>
  );
}

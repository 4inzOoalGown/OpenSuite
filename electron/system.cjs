// PC-Analyse: Hardware über WMI (PowerShell), Auslastung live über Node.
const os = require('os');
const { execFile } = require('child_process');

const ps = (script, timeout = 20000) => new Promise((resolve) => {
  execFile('powershell.exe', ['-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-Command', script], { windowsHide: true, timeout, maxBuffer: 20 * 1024 * 1024 }, (err, out) => {
    try { resolve(JSON.parse(out)); } catch { resolve(null); }
  });
});

const STATIC = String.raw`
$ErrorActionPreference = 'SilentlyContinue'
function sel($c, $p, $ns) { if ($ns) { Get-CimInstance -Namespace $ns -ClassName $c | Select-Object $p } else { Get-CimInstance -ClassName $c | Select-Object $p } }
$r = [ordered]@{
  cpu = sel Win32_Processor Name,Manufacturer,NumberOfCores,NumberOfLogicalProcessors,MaxClockSpeed,L2CacheSize,L3CacheSize,SocketDesignation,Description
  board = sel Win32_BaseBoard Manufacturer,Product,Version
  bios = sel Win32_BIOS Manufacturer,SMBIOSBIOSVersion,ReleaseDate
  computer = sel Win32_ComputerSystem Manufacturer,Model,TotalPhysicalMemory,SystemType
  ram = sel Win32_PhysicalMemory Capacity,Speed,ConfiguredClockSpeed,Manufacturer,PartNumber,DeviceLocator,SMBIOSMemoryType,FormFactor
  ramSlots = sel Win32_PhysicalMemoryArray MemoryDevices,MaxCapacityEx
  gpu = sel Win32_VideoController Name,AdapterRAM,DriverVersion,DriverDate,CurrentHorizontalResolution,CurrentVerticalResolution,CurrentRefreshRate,VideoProcessor
  disks = Get-PhysicalDisk | Select-Object FriendlyName,MediaType,BusType,Size,HealthStatus,SpindleSpeed
  volumes = sel Win32_LogicalDisk DeviceID,VolumeName,FileSystem,Size,FreeSpace,DriveType
  os = sel Win32_OperatingSystem Caption,Version,BuildNumber,OSArchitecture,InstallDate,LastBootUpTime,RegisteredUser
  net = Get-NetAdapter | Where-Object Status -eq 'Up' | Select-Object Name,InterfaceDescription,LinkSpeed,MediaType
  battery = sel Win32_Battery EstimatedChargeRemaining,BatteryStatus,DesignCapacity,FullChargeCapacity
  temps = sel MSAcpi_ThermalZoneTemperature InstanceName,CurrentTemperature root/wmi
  vramReg = Get-ItemProperty -Path 'HKLM:\SYSTEM\ControlSet001\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}\0*' -Name 'HardwareInformation.qwMemorySize','DriverDesc' | Select-Object DriverDesc,'HardwareInformation.qwMemorySize'
}
$r | ConvertTo-Json -Depth 4 -Compress
`;
const PROCS = `Get-Process | Where-Object { $_.Id -ne 0 } | Select-Object Id,ProcessName,@{n='cpu';e={$_.TotalProcessorTime.TotalMilliseconds}},@{n='mem';e={$_.WorkingSet64}},@{n='title';e={$_.MainWindowTitle}} | ConvertTo-Json -Compress`;

let prevCpu = null, prevProc = null, prevProcT = 0;
function cpuLoad() {
  const now = os.cpus().map((c) => c.times);
  let per = now.map(() => 0);
  if (prevCpu) per = now.map((t, i) => {
    const p = prevCpu[i]; const idle = t.idle - p.idle;
    const total = (t.user - p.user) + (t.nice - p.nice) + (t.sys - p.sys) + (t.irq - p.irq) + idle;
    return total > 0 ? Math.max(0, Math.min(1, 1 - idle / total)) : 0;
  });
  prevCpu = now;
  return per;
}

module.exports = function register(ipcMain) {
  ipcMain.handle('sys-static', async () => ({ ...(await ps(STATIC, 45000) || {}), cores: os.cpus().map((c) => c.speed), hostname: os.hostname(), uptime: os.uptime() }));
  ipcMain.handle('sys-live', () => {
    const per = cpuLoad();
    return { cpu: per.reduce((a, b) => a + b, 0) / (per.length || 1), per, memTotal: os.totalmem(), memFree: os.freemem(), uptime: os.uptime(), speed: os.cpus()[0]?.speed || 0 };
  });
  ipcMain.handle('sys-procs', async () => {
    const list = (await ps(PROCS, 15000)) || [];
    const t = Date.now(), dt = prevProcT ? t - prevProcT : 0, cores = os.cpus().length;
    const map = new Map();
    const out = (Array.isArray(list) ? list : [list]).map((p) => {
      const prev = prevProc?.get(p.Id);
      map.set(p.Id, p.cpu);
      const cpu = prev != null && dt > 0 ? Math.max(0, (p.cpu - prev) / dt / cores) : 0;
      return { pid: p.Id, name: p.ProcessName, cpu, mem: p.mem, title: p.title || '' };
    });
    prevProc = map; prevProcT = t;
    // gleichnamige Prozesse zusammenfassen (z. B. 20× chrome)
    const by = new Map();
    for (const p of out) { const e = by.get(p.name) || { name: p.name, count: 0, cpu: 0, mem: 0, title: '' }; e.count++; e.cpu += p.cpu; e.mem += p.mem; if (p.title && !e.title) e.title = p.title; by.set(p.name, e); }
    return [...by.values()];
  });
};

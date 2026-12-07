// Netzwerk-Werkzeuge: eigene Adressen, Geräte im Netz finden, Ping, Ports, Wake-on-LAN, Traceroute.
const os = require('os');
const net = require('net');
const dns = require('dns').promises;
const dgram = require('dgram');
const path = require('path');
const { execFile, spawn } = require('child_process');

let OUI = null;
const vendor = (mac) => { if (!mac) return ''; if (!OUI) { try { OUI = require(path.join(__dirname, 'data', 'oui.json')); } catch { OUI = {}; } } return OUI[mac.replace(/[^0-9a-f]/gi, '').slice(0, 6).toUpperCase()] || ''; };
const ipToInt = (ip) => ip.split('.').reduce((a, b) => (a << 8) + +b, 0) >>> 0;
const intToIp = (n) => [24, 16, 8, 0].map((s) => (n >>> s) & 255).join('.');
const run = (cmd, args, timeout = 8000) => new Promise((r) => execFile(cmd, args, { windowsHide: true, timeout, encoding: 'buffer' }, (err, out) => r(Buffer.from(out || []).toString('latin1'))));

function ping1(ip, timeout = 600) {
  return run('ping', ['-n', '1', '-w', String(timeout), ip], timeout + 1500).then((o) => {
    const ok = /TTL=/i.test(o);
    const m = o.match(/[=<]\s?(\d+)\s?ms/i);
    return { ok, ms: ok && m ? +m[1] : null, ttl: ok ? +(o.match(/TTL=(\d+)/i) || [])[1] || null : null };
  });
}
function port(ip, p, timeout = 500) {
  return new Promise((r) => { const s = net.connect({ host: ip, port: p }); const done = (v) => { s.destroy(); r(v); }; s.setTimeout(timeout, () => done(false)); s.once('connect', () => done(true)); s.once('error', () => done(false)); });
}
async function arpTable() {
  const o = await run('arp', ['-a']);
  const map = new Map();
  for (const m of o.matchAll(/(\d+\.\d+\.\d+\.\d+)\s+([0-9a-f]{2}(?:-[0-9a-f]{2}){5})/gi)) map.set(m[1], m[2].toUpperCase().replace(/-/g, ':'));
  return map;
}
const PORTS = { 80: 'Web', 443: 'Web (https)', 22: 'SSH', 23: 'Telnet', 445: 'Windows-Freigabe', 3389: 'Remotedesktop', 8080: 'Web 8080', 8443: 'Web 8443', 5000: 'Synology', 5001: 'Synology https', 502: 'Modbus', 1883: 'MQTT', 554: 'Kamera (RTSP)', 9100: 'Drucker', 6053: 'ESPHome', 8123: 'Home Assistant', 1400: 'Sonos' };

module.exports = function register(ipcMain) {
  ipcMain.handle('net-info', async () => {
    const list = [];
    for (const [name, addrs] of Object.entries(os.networkInterfaces())) for (const a of addrs || []) if (a.family === 'IPv4' && !a.internal) list.push({ name, ip: a.address, mask: a.netmask, mac: a.mac.toUpperCase(), cidr: a.cidr });
    const gw = (await run('powershell', ['-NoProfile', '-Command', "Get-NetIPConfiguration | Where-Object { $_.IPv4DefaultGateway } | ForEach-Object { $_.IPv4Address.IPAddress + '|' + $_.IPv4DefaultGateway.NextHop + '|' + (($_.DNSServer | Where-Object AddressFamily -eq 2).ServerAddresses -join ',') }"])).trim().split(/\r?\n/).map((l) => l.split('|'));
    for (const g of gw) { const it = list.find((x) => x.ip === g[0]); if (it) { it.gateway = g[1]; it.dns = g[2]; } }
    return { hostname: os.hostname(), adapters: list.sort((a, b) => Number(!!b.gateway) - Number(!!a.gateway)) };
  });
  ipcMain.handle('net-scan', async (e, ip, mask, opts = {}) => {
    const base = ipToInt(ip) & ipToInt(mask), bits = 32 - mask.split('.').reduce((a, b) => a + (+b).toString(2).replace(/0/g, '').length, 0);
    const count = Math.min(2 ** bits - 2, 1022); // höchstens /22
    const hosts = Array.from({ length: count }, (_, i) => intToIp(base + i + 1));
    const found = [];
    let done = 0;
    const send = (extra) => !e.sender.isDestroyed() && e.sender.send('net-progress', { done, total: hosts.length, ...extra });
    const queue = [...hosts];
    await Promise.all(Array.from({ length: 64 }, async () => {
      while (queue.length) {
        const h = queue.shift();
        const r = await ping1(h, 500);
        done++;
        if (r.ok) { found.push({ ip: h, ms: r.ms, ttl: r.ttl }); send({ found: h }); } else if (done % 16 === 0) send({});
      }
    }));
    // Geräte, die nicht auf Ping antworten, stehen trotzdem oft in der ARP-Tabelle
    const arp = await arpTable();
    for (const [aip] of arp) { const n = ipToInt(aip); if (n > base && n < base + count + 1 && !found.some((f) => f.ip === aip) && !/\.255$/.test(aip)) found.push({ ip: aip, ms: null, ttl: null, arpOnly: true }); }
    const me = Object.values(os.networkInterfaces()).flat().find((a) => a && a.address === ip);
    const out = await Promise.all(found.map(async (f) => {
      const mac = f.ip === ip ? (me?.mac || '').toUpperCase() : arp.get(f.ip) || '';
      let name = '';
      try { name = (await Promise.race([dns.reverse(f.ip), new Promise((_, rj) => setTimeout(() => rj(new Error('t')), 1500))]))[0] || ''; } catch { /* kein Name */ }
      const open = opts.ports === false ? [] : (await Promise.all(Object.keys(PORTS).map(async (p) => ((await port(f.ip, +p, 400)) ? +p : 0)))).filter(Boolean);
      return { ...f, mac, vendor: vendor(mac), name, self: f.ip === ip, ports: open.map((p) => ({ port: p, label: PORTS[p] })) };
    }));
    return out.sort((a, b) => ipToInt(a.ip) - ipToInt(b.ip));
  });
  ipcMain.handle('net-ping', (_e, host) => ping1(host, 1000));
  ipcMain.handle('net-ports', async (_e, host, list) => {
    const ports = String(list).split(/[\s,;]+/).flatMap((t) => { const m = t.match(/^(\d+)-(\d+)$/); return m ? Array.from({ length: Math.min(1024, +m[2] - +m[1] + 1) }, (_, i) => +m[1] + i) : /^\d+$/.test(t) ? [+t] : []; }).filter((p) => p > 0 && p < 65536);
    const res = []; const q = [...new Set(ports)];
    await Promise.all(Array.from({ length: 50 }, async () => { while (q.length) { const p = q.shift(); res.push({ port: p, open: await port(host, p, 700), label: PORTS[p] || '' }); } }));
    return res.sort((a, b) => a.port - b.port);
  });
  ipcMain.handle('net-wol', async (_e, mac, bcast) => {
    const hex = String(mac).replace(/[^0-9a-f]/gi, '');
    if (hex.length !== 12) throw new Error('MAC-Adresse im Format AA:BB:CC:DD:EE:FF angeben');
    const pkt = Buffer.concat([Buffer.alloc(6, 0xff), ...Array(16).fill(Buffer.from(hex, 'hex'))]);
    const s = dgram.createSocket('udp4');
    await new Promise((r) => s.bind(() => { s.setBroadcast(true); r(); }));
    for (const addr of [...new Set([bcast, '255.255.255.255'].filter(Boolean))]) for (const p of [9, 7]) await new Promise((r) => s.send(pkt, p, addr, () => r()));
    s.close(); return true;
  });
  ipcMain.handle('net-trace', (e, host) => new Promise((resolve) => {
    const p = spawn('tracert', ['-d', '-h', '20', '-w', '600', host], { windowsHide: true });
    p.on('error', () => {}); // ohne tracert: leeres Ergebnis statt Absturz
    const hops = []; let buf = '';
    p.stdout.on('data', (b) => {
      buf += Buffer.from(b).toString('latin1');
      let i;
      while ((i = buf.indexOf('\n')) >= 0) {
        const l = buf.slice(0, i).trim(); buf = buf.slice(i + 1);
        const m = l.match(/^(\d+)\s+(.*?)\s+(\d+\.\d+\.\d+\.\d+|\*)\s*$/) || l.match(/^(\d+)\s+(\*\s+\*\s+\*).*$/);
        if (!m) continue;
        const times = (m[2].match(/(<?\d+)\s?ms/g) || []).map((t) => t.replace(/\s?ms/, ''));
        const hop = { n: +m[1], ip: m[3] && m[3] !== '*' ? m[3] : '', times };
        hops.push(hop); if (!e.sender.isDestroyed()) e.sender.send('net-trace-hop', hop);
      }
    });
    p.on('close', () => resolve(hops));
  }));
  ipcMain.handle('net-dns', async (_e, name) => { try { return (await dns.lookup(name, { all: true })).map((a) => a.address); } catch (err) { throw new Error('Name nicht gefunden: ' + name); } });
};

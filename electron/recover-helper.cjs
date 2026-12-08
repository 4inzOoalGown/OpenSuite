// OpenRecover-Helfer: läuft mit Administratorrechten, kann Datenträger nur öffnen und lesen.
// Start: <electron> recover-helper.cjs <port> <token> mit ELECTRON_RUN_AS_NODE=1
const net = require('net');
const { isDevice, openReadOnly, errText } = require('./recover-io.cjs');

const [port, token] = process.argv.slice(-2);
if (!/^\d+$/.test(port) || !/^[0-9a-f]{64}$/.test(token)) process.exit(2);

const handles = new Map();
let next = 1;
const ops = {
  open({ path, size, sector }) {
    if (!isDevice(path)) throw new Error('Nur Datenträger sind erlaubt.');
    const r = openReadOnly(path, { size, sector });
    const h = next++;
    handles.set(h, r);
    return { h, size: r.size };
  },
  read({ h, off, len }) {
    const r = handles.get(h);
    if (!r) throw new Error('Unbekannter Datenträger.');
    return { data: r.read(off, len).toString('base64'), bad: r.badCount };
  },
  bad({ h }) { const r = handles.get(h); return { count: r?.badCount || 0, ranges: r?.bad || [] }; },
  close({ h }) { handles.get(h)?.close(); handles.delete(h); return {}; },
  ping() { return { pid: process.pid }; },
};

const sock = net.connect(Number(port), '127.0.0.1', () => sock.write(token + '\n'));
let buf = '';
sock.setEncoding('utf8');
sock.on('data', (d) => {
  buf += d;
  let i;
  while ((i = buf.indexOf('\n')) >= 0) {
    const line = buf.slice(0, i);
    buf = buf.slice(i + 1);
    let m;
    try { m = JSON.parse(line); } catch { continue; }
    let out;
    try {
      if (!Object.prototype.hasOwnProperty.call(ops, m.op)) throw new Error('Unbekannte Anfrage.');
      out = { id: m.id, ok: true, result: ops[m.op](m.args || {}) };
    } catch (e) { out = { id: m.id, ok: false, error: errText(e) }; }
    sock.write(JSON.stringify(out) + '\n');
  }
});
const quit = () => { for (const r of handles.values()) r.close(); process.exit(0); };
sock.on('close', quit);
sock.on('error', quit);

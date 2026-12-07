// KNXnet/IP: Schnittstellen suchen (Search), Tunnel aufbauen (Tunneling), Gruppentelegramme senden und empfangen.
// Nur Gruppenkommunikation (GroupValue_Read/Write/Response) – Geräte programmieren bleibt Sache der ETS.
const dgram = require('dgram');
const os = require('os');

const PORT = 3671, MCAST = '224.0.23.12';
const SVC = { SEARCH_REQ: 0x0201, SEARCH_RES: 0x0202, CONNECT_REQ: 0x0205, CONNECT_RES: 0x0206, STATE_REQ: 0x0207, STATE_RES: 0x0208, DISC_REQ: 0x0209, DISC_RES: 0x020a, TUNNEL_REQ: 0x0420, TUNNEL_ACK: 0x0421 };
const STATUS_TEXT = { 0x21: 'Kanal unbekannt', 0x22: 'Verbindungstyp nicht unterstützt', 0x23: 'Verbindungsoption nicht unterstützt', 0x24: 'Schnittstelle besetzt (keine freie Tunnelverbindung)', 0x26: 'Datenverbindung fehlerhaft', 0x27: 'KNX-Verbindung fehlerhaft', 0x29: 'Tunneling-Ebene nicht unterstützt' };

const frame = (svc, body) => { const b = Buffer.alloc(6 + body.length); b.writeUInt8(0x06, 0); b.writeUInt8(0x10, 1); b.writeUInt16BE(svc, 2); b.writeUInt16BE(b.length, 4); body.copy(b, 6); return b; };
const hpai = (ip, port) => { const b = Buffer.alloc(8); b[0] = 8; b[1] = 1; ip.split('.').forEach((v, i) => (b[2 + i] = +v)); b.writeUInt16BE(port, 6); return b; };
const ga = (a) => `${(a >> 11) & 0x1f}/${(a >> 8) & 7}/${a & 0xff}`;
const pa = (a) => `${(a >> 12) & 0xf}.${(a >> 8) & 0xf}.${a & 0xff}`;
const parseGa = (s) => { const m = String(s).match(/^(\d+)\/(\d+)\/(\d+)$/); if (!m) throw new Error(`Gruppenadresse «${s}» ungültig (Format 1/2/3).`); return ((+m[1] & 0x1f) << 11) | ((+m[2] & 7) << 8) | (+m[3] & 0xff); };

/** cEMI L_Data → Telegramm */
function parseCemi(c) {
  const code = c[0], add = c[1], o = 2 + add;
  if (c.length < o + 9) return null;
  const ctrl2 = c[o + 1], src = c.readUInt16BE(o + 2), dst = c.readUInt16BE(o + 4), len = c[o + 6];
  const tpci = c[o + 7], apciLo = c[o + 8], apci = ((tpci & 0x03) << 8) | apciLo;
  const kind = apci & 0x3c0;
  const type = kind === 0x000 ? 'Lesen' : kind === 0x040 ? 'Antwort' : kind === 0x080 ? 'Schreiben' : null;
  if (!type || !(ctrl2 & 0x80)) return null; // nur Gruppentelegramme
  const data = len <= 1 ? [apciLo & 0x3f] : [...c.subarray(o + 9, o + 9 + len - 1)];
  return { code, src: pa(src), dst: ga(dst), type, data, small: len <= 1, time: Date.now() };
}
/** Gruppentelegramm als cEMI L_Data.req; data: Zahl (≤ 6 Bit) oder Byte-Array */
function buildCemi(dst, kind, data) {
  const small = !Array.isArray(data);
  const payload = small ? [] : data;
  const apci = kind === 'read' ? 0x00 : kind === 'response' ? 0x40 : 0x80;
  const out = Buffer.alloc(11 + payload.length);
  out[0] = 0x11; out[1] = 0x00; out[2] = 0xbc; out[3] = 0xe0; out.writeUInt16BE(0, 4); out.writeUInt16BE(dst, 6);
  out[8] = 1 + payload.length; out[9] = 0x00;
  out[10] = apci | (small && kind !== 'read' ? Number(data) & 0x3f : 0);
  Buffer.from(payload).copy(out, 11);
  return out;
}

function localIpFor(ip) {
  return new Promise((ok) => {
    const s = dgram.createSocket('udp4');
    s.connect(PORT, ip, () => { const a = s.address().address; s.close(); ok(a); });
    s.on('error', () => { s.close(); ok(Object.values(os.networkInterfaces()).flat().find((i) => i && i.family === 'IPv4' && !i.internal)?.address || '0.0.0.0'); });
  });
}

module.exports = function register(ipcMain, { BrowserWindow }) {
  let sock = null, chan = 0, seq = 0, beat = null, peer = null, pending = new Map(), state = { connected: false, ip: '', pa: '', error: '' };
  const send = (ch, v) => BrowserWindow.getAllWindows().forEach((w) => { if (!w.isDestroyed()) w.webContents.send(ch, v); });
  const setState = (p) => { state = { ...state, ...p }; send('knx-state', state); };
  function close(reason = '') {
    clearInterval(beat); beat = null;
    if (sock) { try { if (state.connected && peer) sock.send(frame(SVC.DISC_REQ, Buffer.concat([Buffer.from([chan, 0]), hpai(peer.local, sock.address().port)])), peer.port, peer.ip); } catch { /* egal */ } setTimeout(() => { try { sock?.close(); } catch { /* zu */ } sock = null; }, 150); }
    pending.forEach((p) => p.reject(new Error('Verbindung getrennt')));
    pending.clear();
    setState({ connected: false, error: reason });
  }

  ipcMain.handle('knx-search', async (_e, ms = 2500) => {
    const found = new Map();
    const ifaces = Object.values(os.networkInterfaces()).flat().filter((i) => i && i.family === 'IPv4' && !i.internal);
    await Promise.all(ifaces.map((ifc) => new Promise((ok) => {
      const s = dgram.createSocket({ type: 'udp4', reuseAddr: true });
      s.on('error', () => { try { s.close(); } catch { /* */ } ok(); });
      s.on('message', (m, r) => {
        if (m.length < 14 || m.readUInt16BE(2) !== SVC.SEARCH_RES) return;
        const ip = `${m[8]}.${m[9]}.${m[10]}.${m[11]}`, port = m.readUInt16BE(12);
        const dib = m.subarray(14);
        const name = dib.length >= 54 ? dib.subarray(24, 54).toString('latin1').replace(/\0.*$/s, '') : '';
        found.set(ip, { ip: ip === '0.0.0.0' ? r.address : ip, port: port || PORT, name, pa: dib.length >= 6 ? pa(dib.readUInt16BE(4)) : '', via: ifc.address });
      });
      s.bind(0, ifc.address, () => {
        try { s.setMulticastInterface(ifc.address); } catch { /* */ }
        s.send(frame(SVC.SEARCH_REQ, hpai(ifc.address, s.address().port)), PORT, MCAST);
        setTimeout(() => { try { s.close(); } catch { /* */ } ok(); }, ms);
      });
    })));
    return [...found.values()];
  });

  ipcMain.handle('knx-state', () => state);
  ipcMain.handle('knx-disconnect', () => { close(''); return true; });
  ipcMain.handle('knx-connect', async (_e, { ip, port = PORT }) => {
    if (sock) close('');
    const local = await localIpFor(ip);
    return new Promise((ok, no) => {
      const s = dgram.createSocket('udp4');
      sock = s; peer = { ip, port, local };
      const fail = (msg) => { clearTimeout(t); close(msg); no(new Error(msg)); };
      const t = setTimeout(() => fail(`Keine Antwort von ${ip}:${port}. IP-Adresse prüfen und ob der PC im gleichen Netz ist.`), 4000);
      s.on('error', (e) => fail('Netzwerkfehler: ' + e.message));
      s.on('message', (m) => {
        if (m.length < 6) return;
        const svc = m.readUInt16BE(2), b = m.subarray(6);
        if (svc === SVC.CONNECT_RES) {
          clearTimeout(t);
          if (b[1] !== 0) return fail(`Verbindung abgelehnt: ${STATUS_TEXT[b[1]] || 'Fehler 0x' + b[1].toString(16)}`);
          chan = b[0]; seq = 0;
          const crd = b.subarray(10);
          setState({ connected: true, ip, pa: crd.length >= 4 ? pa(crd.readUInt16BE(2)) : '', error: '' });
          let miss = 0;
          beat = setInterval(() => {
            if (++miss > 3) return close('Schnittstelle antwortet nicht mehr.');
            s.send(frame(SVC.STATE_REQ, Buffer.concat([Buffer.from([chan, 0]), hpai(local, s.address().port)])), port, ip);
          }, 60000);
          s.on('message', (mm) => { if (mm.length >= 8 && mm.readUInt16BE(2) === SVC.STATE_RES) miss = mm[7] === 0 ? 0 : miss; });
          ok(state);
        } else if (svc === SVC.TUNNEL_REQ) {
          const ch = b[1], sq = b[2];
          s.send(frame(SVC.TUNNEL_ACK, Buffer.from([4, ch, sq, 0])), port, ip);
          const t2 = parseCemi(b.subarray(4));
          if (t2 && t2.code === 0x29) send('knx-telegram', t2);
          if (t2 && t2.code === 0x2e) send('knx-telegram', { ...t2, own: true }); // Bestätigung eigener Telegramme
        } else if (svc === SVC.TUNNEL_ACK) {
          const p = pending.get(b[2]); if (p) { pending.delete(b[2]); b[3] === 0 ? p.resolve() : p.reject(new Error('Telegramm nicht bestätigt (Status 0x' + b[3].toString(16) + ')')); }
        } else if (svc === SVC.DISC_REQ) {
          s.send(frame(SVC.DISC_RES, Buffer.from([b[0], 0])), port, ip);
          close('Die Schnittstelle hat die Verbindung beendet.');
        }
      });
      s.bind(0, () => {
        const me = hpai(local, s.address().port);
        s.send(frame(SVC.CONNECT_REQ, Buffer.concat([me, me, Buffer.from([4, 4, 2, 0])])), port, ip);
      });
    });
  });

  ipcMain.handle('knx-send', async (_e, { dst, kind = 'write', data }) => {
    if (!sock || !state.connected) throw new Error('Nicht mit einer KNX-Schnittstelle verbunden.');
    const cemi = buildCemi(parseGa(dst), kind, data);
    const mySeq = seq; seq = (seq + 1) & 0xff;
    const msg = frame(SVC.TUNNEL_REQ, Buffer.concat([Buffer.from([4, chan, mySeq, 0]), cemi]));
    for (let attempt = 0; attempt < 2; attempt++) {
      try {
        await new Promise((ok, no) => {
          const to = setTimeout(() => { pending.delete(mySeq); no(new Error('Keine Bestätigung von der Schnittstelle.')); }, 1000);
          pending.set(mySeq, { resolve: () => { clearTimeout(to); ok(); }, reject: (e) => { clearTimeout(to); no(e); } });
          sock.send(msg, peer.port, peer.ip);
        });
        return true;
      } catch (e) { if (attempt) { close('Verbindung verloren: ' + e.message); throw e; } }
    }
  });
};
module.exports.parseCemi = parseCemi;
module.exports.buildCemi = buildCemi;
module.exports.frame = frame;
module.exports.hpai = hpai;

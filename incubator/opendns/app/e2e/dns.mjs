import dgram from 'node:dgram';

const TYPES = { A: 1, AAAA: 28, CNAME: 5, TXT: 16, ANY: 255 };

function encodeName(name) {
  const parts = name.replace(/\.$/, '').split('.').filter(Boolean);
  return Buffer.concat([...parts.map((p) => Buffer.concat([Buffer.from([p.length]), Buffer.from(p, 'ascii')])), Buffer.from([0])]);
}

function skipName(b, o) {
  for (;;) {
    const l = b[o];
    if (l === 0) return o + 1;
    if ((l & 0xc0) === 0xc0) return o + 2;
    o += l + 1;
  }
}

export function buildQuery(name, type = 'A', id = Math.floor(Math.random() * 65535)) {
  const h = Buffer.alloc(12);
  h.writeUInt16BE(id, 0);
  h.writeUInt16BE(0x0100, 2);
  h.writeUInt16BE(1, 4);
  const q = Buffer.alloc(4);
  q.writeUInt16BE(TYPES[type] ?? 1, 0);
  q.writeUInt16BE(1, 2);
  return Buffer.concat([h, encodeName(name), q]);
}

export function parse(b) {
  const rcode = b.readUInt16BE(2) & 0x0f;
  const an = b.readUInt16BE(6);
  let o = skipName(b, 12) + 4;
  const answers = [];
  for (let i = 0; i < an; i++) {
    o = skipName(b, o);
    const type = b.readUInt16BE(o);
    const len = b.readUInt16BE(o + 8);
    const rd = b.subarray(o + 10, o + 10 + len);
    o += 10 + len;
    if (type === 1) answers.push([...rd].join('.'));
    else if (type === 28) answers.push(rd.toString('hex'));
  }
  return { rcode: ['NOERROR', 'FORMERR', 'SERVFAIL', 'NXDOMAIN', 'NOTIMP', 'REFUSED'][rcode] ?? String(rcode), answers };
}

export function query(port, name, type = 'A', host = '127.0.0.1') {
  return new Promise((resolve, reject) => {
    const s = dgram.createSocket(host.includes(':') ? 'udp6' : 'udp4');
    const t = setTimeout(() => { s.close(); reject(new Error(`no answer for ${name}`)); }, 4000);
    s.on('message', (m) => { clearTimeout(t); s.close(); resolve(parse(m)); });
    s.on('error', (e) => { clearTimeout(t); s.close(); reject(e); });
    s.send(buildQuery(name, type), port, host);
  });
}

export function fakeUpstream(answer = '192.0.2.1') {
  const names = [];
  const s = dgram.createSocket('udp4');
  s.on('message', (m, r) => {
    const end = skipName(m, 12);
    const qtype = m.readUInt16BE(end);
    let name = '';
    for (let o = 12; m[o] !== 0; o += m[o] + 1) name += `${m.subarray(o + 1, o + 1 + m[o]).toString('ascii')}.`;
    names.push(name);
    const h = Buffer.from(m.subarray(0, 12));
    h.writeUInt16BE(0x8180, 2);
    const cname = qtype === 1 && name.startsWith('cloaked.') ? encodeName('metrics.example.test') : null;
    h.writeUInt16BE(cname ? 2 : qtype === 1 ? 1 : 0, 6);
    h.writeUInt16BE(0, 8);
    h.writeUInt16BE(0, 10);
    const parts = [h, m.subarray(12, end + 4)];
    if (cname) {
      const rr = Buffer.alloc(12);
      rr.writeUInt16BE(0xc00c, 0);
      rr.writeUInt16BE(5, 2);
      rr.writeUInt16BE(1, 4);
      rr.writeUInt32BE(300, 6);
      rr.writeUInt16BE(cname.length, 10);
      parts.push(rr, cname);
    }
    if (qtype === 1) {
      const rr = Buffer.alloc(16);
      rr.writeUInt16BE(0xc00c, 0);
      rr.writeUInt16BE(1, 2);
      rr.writeUInt16BE(1, 4);
      rr.writeUInt32BE(300, 6);
      rr.writeUInt16BE(4, 10);
      answer.split('.').forEach((x, i) => rr.writeUInt8(Number(x), 12 + i));
      parts.push(cname ? Buffer.concat([cname, rr.subarray(2)]) : rr);
    }
    s.send(Buffer.concat(parts), r.port, r.address);
  });
  return new Promise((resolve) => s.bind(0, '127.0.0.1', () => resolve({ port: s.address().port, names, close: () => s.close() })));
}

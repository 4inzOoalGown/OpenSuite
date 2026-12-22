import { describe, expect, it } from 'vitest';
import type { LogEvent, Peer, Transfer } from './api';
import { encodeText, eta, fmtBytes, fmtCount, fmtDate, fmtDuration, fmtRate, filterEvents, filterPeers, filterTransfers, groupHash, itemsLabel, linesToList, merge, progress, shortFp, statusKind, textFileName } from './model';

const tr = (o: Partial<Transfer>): Transfer => ({
  id: 'x', kind: 'files', direction: 'in', peer_fp: 'aa', peer_name: 'Laptop', status: 'completed', files: [], file_count: 0, total_bytes: 0, done_bytes: 0,
  dest: null, started: 0, finished: null, error: null, rate: null, checksum: null, ...o,
});
const file = (path: string) => ({ path, size: 1, hash: 'h', status: 'verified', dest: null, offset: 0, received_hash: null });

describe('formatting', () => {
  it('uses Swiss and British number and date formats', () => {
    expect(fmtCount(1234567, 'de-CH')).toBe('1’234’567');
    expect(fmtCount(1234567, 'en-GB')).toBe('1,234,567');
    expect(fmtBytes(512, 'de-CH')).toBe('512 B');
    expect(fmtBytes(1536, 'en-GB')).toBe('1.5 KiB');
    expect(fmtBytes(1234 * 1024 * 1024 * 1024, 'de-CH')).toBe('1.2 TiB');
    expect(fmtRate(200 * 1024 * 1024, 'en-GB')).toBe('200.0 MiB/s');
    const d = new Date(2026, 11, 3, 14, 5).getTime();
    expect(fmtDate(d, 'de-CH')).toBe('03.12.2026, 14:05');
    expect(fmtDate(d, 'en-GB')).toBe('03/12/2026, 14:05');
    expect(fmtDuration(4_000)).toBe('4 s');
    expect(fmtDuration(125_000)).toBe('2 min 05 s');
    expect(fmtDuration(3_720_000)).toBe('1 h 02 min');
  });

  it('formats fingerprints and checksums in groups', () => {
    expect(shortFp('0123456789abcdef0123')).toBe('0123 4567 89AB CDEF');
    expect(groupHash('aaaaaaaabbbbbbbbcc')).toBe('aaaaaaaa bbbbbbbb cc');
    expect(linesToList(' /a \r\n\n/b c\n')).toEqual(['/a', '/b c']);
  });
});

describe('text', () => {
  it('measures bytes and repairs broken characters without changing valid text', () => {
    expect(encodeText('Grüezi 👋')).toEqual({ text: 'Grüezi 👋', size: 12 });
    expect(encodeText('\ufeffa\u202eb').text).toBe('\ufeffa\u202eb');
    expect(encodeText('a\ud800b').text).toBe('a\ufffdb');
  });

  it('suggests a file name that is allowed on every system', () => {
    expect(textFileName(new Date(2026, 0, 5, 9, 7).getTime())).toBe('Text 2026-01-05 09-07.txt');
  });
});

describe('transfers', () => {
  it('computes progress, status kinds and remaining time', () => {
    expect(progress(tr({ status: 'running', total_bytes: 200, done_bytes: 50 }))).toBe(0.25);
    expect(progress(tr({ status: 'completed', total_bytes: 0 }))).toBe(1);
    expect(progress(tr({ status: 'running', total_bytes: 0 }))).toBe(0);
    expect(progress(tr({ status: 'running', total_bytes: 10, done_bytes: 20 }))).toBe(1);
    expect(statusKind('completed')).toBe('ok');
    expect(statusKind('refused')).toBe('error');
    expect(statusKind('interrupted')).toBe('warn');
    expect(statusKind('pending')).toBe('info');
    expect(eta(tr({ total_bytes: 1000, done_bytes: 500, rate: 250 }))).toBe(2000);
    expect(eta(tr({ total_bytes: 1000, done_bytes: 500, rate: 0 }))).toBeNull();
  });

  it('merges live state over history, newest first', () => {
    const m = merge([tr({ id: 'a', status: 'running', started: 5 })], [tr({ id: 'a', status: 'interrupted', started: 5 }), tr({ id: 'b', started: 9 })]);
    expect(m.map((x) => `${x.id}:${x.status}`)).toEqual(['b:completed', 'a:running']);
  });

  it('summarises top-level items', () => {
    expect(itemsLabel(tr({ files: [file('Album/a.jpg'), file('Album/b.jpg'), file('notes.txt')] }))).toEqual({ first: 'Album', more: 1 });
    expect(itemsLabel(tr({ files: [] }))).toEqual({ first: '', more: 0 });
  });

  it('filters by view, device and search text', () => {
    const list = [
      tr({ id: '1', status: 'running', peer_fp: 'p1', files: [file('report.pdf')] }),
      tr({ id: '2', status: 'pending', peer_fp: 'p2', peer_name: 'Desktop' }),
      tr({ id: '3', status: 'completed', peer_fp: 'p1', checksum: 'abcdef' }),
      tr({ id: '4', status: 'cancelled_by_peer', peer_fp: 'p2' }),
    ];
    const ids = (v: Parameters<typeof filterTransfers>[1], q = '', p: string | null = null) => filterTransfers(list, v, q, p).map((x) => x.id);
    expect(ids('all')).toEqual(['1', '2', '3', '4']);
    expect(ids('active')).toEqual(['1', '2']);
    expect(ids('requests')).toEqual(['2']);
    expect(ids('done')).toEqual(['3']);
    expect(ids('problems')).toEqual(['4']);
    expect(ids('all', '', 'p1')).toEqual(['1', '3']);
    expect(ids('all', 'REPORT')).toEqual(['1']);
    expect(ids('all', 'desktop')).toEqual(['2']);
    expect(ids('all', 'abcd')).toEqual(['3']);
  });

  it('filters devices and log events', () => {
    const peers: Peer[] = [{ fingerprint: 'ab12', name: 'Laptop', address: '192.168.1.20:47231', paired_at: 0, last_seen: null, short: 'AB12', sas: '123 456' }];
    expect(filterPeers(peers, 'lap')).toHaveLength(1);
    expect(filterPeers(peers, '192.168')).toHaveLength(1);
    expect(filterPeers(peers, 'ab1')).toHaveLength(1);
    expect(filterPeers(peers, 'zz')).toHaveLength(0);
    const ev: LogEvent[] = [{ id: 1, ts: 0, kind: 'unpaired_refused', peer: 'ab12', detail: { address: '10.0.0.9:1' } }, { id: 2, ts: 0, kind: 'receive_on', peer: null, detail: {} }];
    const names = new Map([['ab12', 'Laptop']]);
    expect(filterEvents(ev, 'laptop', names).map((e) => e.id)).toEqual([1]);
    expect(filterEvents(ev, '10.0.0.9', names).map((e) => e.id)).toEqual([1]);
    expect(filterEvents(ev, 'receive', names).map((e) => e.id)).toEqual([2]);
  });
});

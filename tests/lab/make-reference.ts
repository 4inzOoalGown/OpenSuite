import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { toSpice } from '../../src/modules/lab/engine/spice.ts';
import { REF_CASES } from './cases.ts';

const dir = mkdtempSync(join(tmpdir(), 'openlab-ref-'));
const out: Record<string, any> = {};
const version = execFileSync('ngspice', ['-v']).toString().split('\n').find((l) => /ngspice/i.test(l))?.trim();
for (const c of REF_CASES) {
  const deck = toSpice(c.nl).text.replace(/\.end\n$/, '');
  const data = join(dir, c.id + '.txt');
  const vecs = c.nodes.map((n) => c.an.kind === 'ac' ? `vr(${n}) vi(${n})` : `v(${n})`).join(' ');
  let ctl = '';
  if (c.an.kind === 'op') ctl = 'op';
  if (c.an.kind === 'tran') ctl = `tran ${c.an.tstep} ${c.an.tstop} 0 ${c.tmax ?? c.an.tstep}${c.an.uic ? ' uic' : ''}`;
  if (c.an.kind === 'ac') ctl = `ac dec ${c.an.ppd} ${c.an.fstart} ${c.an.fstop}`;
  const cir = `${deck}.options reltol=1e-6 abstol=1e-15 vntol=1e-9 gmin=1e-12 temp=27 tnom=27\n.control\n${ctl}\nset wr_singlescale\nset wr_vecnames\nwrdata ${data} ${vecs}\nquit\n.endc\n.end\n`;
  writeFileSync(join(dir, c.id + '.cir'), cir);
  writeFileSync(new URL(`./reference/${c.id}.cir`, import.meta.url), cir.replace(data, `${c.id}.txt`));
  execFileSync('ngspice', ['-b', join(dir, c.id + '.cir')], { stdio: 'pipe' });
  const lines = readFileSync(data, 'utf8').trim().split('\n');
  const head = lines[0].trim().split(/\s+/);
  const rows = lines.slice(1).map((l) => l.trim().split(/\s+/).map(Number));
  const cols: Record<string, number[]> = {};
  head.forEach((h, i) => { cols[h.toLowerCase()] = rows.map((r) => r[i]); });
  out[c.id] = { kind: c.an.kind, cols };
  console.log(c.id, head.join(' '), rows.length);
}
writeFileSync(new URL('./reference/ngspice.json', import.meta.url), JSON.stringify({ generator: version, note: 'Erzeugt mit tests/lab/make-reference.ts', cases: out }));

import { newPart, pinPoints, uid, emptyProject, type Part, type Project, type Rot } from './model.ts';
import type { PVal } from './parts.ts';
import type { Analysis, El, Netlist } from './engine/types.ts';

const g = (v: number) => String(+v.toPrecision(6));

function modelCard(el: El): string {
  if (el.t === 'D') return `.model X D(IS=${g(el.m.is)} N=${g(el.m.n)} BV=${g(el.m.bv)} IBV=${g(el.m.ibv)})`;
  if (el.t === 'Q') return `.model X ${el.m.pol > 0 ? 'NPN' : 'PNP'}(IS=${g(el.m.is)} BF=${g(el.m.bf)} BR=${g(el.m.br)} NF=${g(el.m.nf)} NR=${g(el.m.nr)} VAF=${g(el.m.vaf)})`;
  if (el.t === 'M') return `.model X ${el.m.pol > 0 ? 'NMOS' : 'PMOS'}(LEVEL=1 VTO=${g(el.m.vto)} KP=${g(el.m.kp)} LAMBDA=${g(el.m.lambda)})`;
  return '';
}

export function netlistToProject(nl: Netlist, an: Analysis | undefined, name: string): { pr: Project; warnings: string[] } {
  const pr = emptyProject(nl.title || name);
  const warnings: string[] = [];
  const cols = Math.max(2, Math.ceil(Math.sqrt(nl.els.length)));
  let slot = 0;
  for (const el of nl.els) {
    let type = '', p: Record<string, PVal> = {}, map: number[] = [];
    switch (el.t) {
      case 'R': type = 'R'; p = { r: el.r }; map = [0, 1]; break;
      case 'C': type = 'C'; p = { c: el.c, ic: el.ic ?? 0 }; map = [0, 1]; break;
      case 'L': type = 'L'; p = { l: el.l, ic: el.ic ?? 0, rs: 0 }; map = [0, 1]; break;
      case 'I': type = 'idc'; p = { i: el.src.dc }; map = [1, 0]; if (el.src.wave || el.src.ac) warnings.push(`${el.name}: nur der Gleichwert der Stromquelle übernommen.`); break;
      case 'V': {
        const w = el.src.wave;
        map = [0, 1];
        if (w?.kind === 'sine') { type = 'vac'; p = { amp: w.va, f: w.freq, ph: w.phase, off: w.vo }; if (w.td || w.theta) warnings.push(`${el.name}: Verzögerung und Dämpfung der Sinusquelle nicht übernommen.`); }
        else if (w?.kind === 'pulse') { type = 'vpulse'; p = { v1: w.v1, v2: w.v2, td: w.td, tr: w.tr, tf: w.tf, pw: w.pw, per: w.per }; }
        else if (el.src.ac && el.src.ac.mag) { type = 'vac'; p = { amp: el.src.ac.mag, f: 1000, ph: el.src.ac.phase, off: el.src.dc }; warnings.push(`${el.name}: AC-Quelle als Sinusquelle (Û = AC-Betrag, 1 kHz) übernommen.`); }
        else { type = 'vdc'; p = { v: el.src.dc }; }
        break;
      }
      case 'E': type = 'vcvs'; p = { gain: el.gain }; map = [0, 1, 2, 3]; break;
      case 'D': type = 'D'; p = { model: 'custom', spice: modelCard(el) }; map = [0, 1]; break;
      case 'Q': type = el.m.pol > 0 ? 'npn' : 'pnp'; p = { model: 'custom', spice: modelCard(el) }; map = el.m.pol > 0 ? [1, 0, 2] : [2, 0, 1]; break;
      case 'M': type = el.m.pol > 0 ? 'nmos' : 'pmos'; p = { model: 'custom', spice: modelCard(el) }; map = el.m.pol > 0 ? [1, 0, 2] : [2, 0, 1]; break;
      case 'K': type = 'xfmr'; p = { ratio: Math.sqrt(el.l1 / el.l2), l1: el.l1, k: el.k, r1: el.r1, r2: el.r2 }; map = [0, 1, 2, 3]; break;
      default: warnings.push(`${el.name}: Elementtyp ${el.t} wird nicht als Bauteil übernommen.`); continue;
    }
    const x = 120 + (slot % cols) * 170, y = 100 + Math.floor(slot / cols) * 150;
    slot++;
    const part: Part = newPart(type, x, y, pr.parts);
    part.name = el.name;
    part.p = { ...part.p, ...p };
    pr.parts.push(part);
    const pins = pinPoints(part);
    pins.forEach(([px, py], pi) => {
      const ni = map.indexOf(pi);
      if (ni < 0) return;
      const node = el.n[ni];
      const dx = px - x, dy = py - y;
      const horiz = Math.abs(dx) >= Math.abs(dy);
      const sx = horiz ? Math.sign(dx) : 0, sy = horiz ? 0 : Math.sign(dy) || 1;
      const ex = px + sx * 20, ey = py + sy * 20;
      pr.wires.push({ id: uid('w'), x1: px, y1: py, x2: ex, y2: ey });
      if (node === '0' && sy >= 0) {
        const gy = sy > 0 ? ey : ey + 20;
        if (gy !== ey) pr.wires.push({ id: uid('w'), x1: ex, y1: ey, x2: ex, y2: gy });
        pr.parts.push(newPart('gnd', ex, gy, pr.parts));
      } else {
        const lp = newPart('label', ex, ey, pr.parts);
        lp.p = { net: node === '0' ? 'GND' : node };
        lp.rot = (sx < 0 ? 2 : sy < 0 ? 3 : sy > 0 ? 1 : 0) as Rot;
        pr.parts.push(lp);
      }
    });
  }
  if (an?.kind === 'tran') pr.an = { ...pr.an, mode: 'tran', tran: { tstop: an.tstop, tstep: an.tstep, uic: an.uic } };
  if (an?.kind === 'ac') pr.an = { ...pr.an, mode: 'ac', ac: { fstart: an.fstart, fstop: an.fstop, ppd: an.ppd } };
  return { pr, warnings };
}

import { BJTS, DIODES, LEDS, MOSFETS, OPAMPS } from '../../src/modules/lab/engine/models.ts';
import type { Analysis, Netlist } from '../../src/modules/lab/engine/types.ts';

export interface RefCase { id: string; nl: Netlist; an: Analysis; nodes: string[]; at?: number[]; tmax?: number }

const dc = (v: number) => ({ dc: v });
const sine = (va: number, freq: number, phase = 0) => ({ dc: 0, wave: { kind: 'sine' as const, vo: 0, va, freq, phase, td: 0, theta: 0 } });

export const REF_CASES: RefCase[] = [
  {
    id: 'diode-bias', an: { kind: 'op' }, nodes: ['b'],
    nl: { els: [{ t: 'V', name: 'V1', n: ['a', '0'], src: dc(5) }, { t: 'R', name: 'R1', n: ['a', 'b'], r: 1000 }, { t: 'D', name: 'D1', n: ['b', '0'], m: DIODES['1N4148'].m }] },
  },
  {
    id: 'led', an: { kind: 'op' }, nodes: ['b'],
    nl: { els: [{ t: 'V', name: 'V1', n: ['a', '0'], src: dc(5) }, { t: 'R', name: 'R1', n: ['a', 'b'], r: 220 }, { t: 'D', name: 'D1', n: ['b', '0'], m: LEDS.rot.m }] },
  },
  {
    id: 'bjt-ce', an: { kind: 'op' }, nodes: ['b', 'c', 'e'],
    nl: { els: [
      { t: 'V', name: 'VCC', n: ['v', '0'], src: dc(12) },
      { t: 'R', name: 'R1', n: ['v', 'b'], r: 47000 }, { t: 'R', name: 'R2', n: ['b', '0'], r: 10000 },
      { t: 'R', name: 'RC', n: ['v', 'c'], r: 2200 }, { t: 'R', name: 'RE', n: ['e', '0'], r: 470 },
      { t: 'Q', name: 'Q1', n: ['c', 'b', 'e'], m: BJTS['2N3904'].m },
    ] },
  },
  {
    id: 'pnp', an: { kind: 'op' }, nodes: ['b', 'c'],
    nl: { els: [
      { t: 'V', name: 'VCC', n: ['v', '0'], src: dc(9) },
      { t: 'R', name: 'RB', n: ['b', '0'], r: 100000 }, { t: 'R', name: 'RC', n: ['c', '0'], r: 1000 },
      { t: 'Q', name: 'Q1', n: ['c', 'b', 'v'], m: BJTS['2N3906'].m },
    ] },
  },
  {
    id: 'mosfet', an: { kind: 'op' }, nodes: ['d'],
    nl: { els: [
      { t: 'V', name: 'VDD', n: ['v', '0'], src: dc(12) }, { t: 'V', name: 'VG', n: ['g', '0'], src: dc(3) },
      { t: 'R', name: 'RD', n: ['v', 'd'], r: 100 }, { t: 'M', name: 'M1', n: ['d', 'g', '0'], m: MOSFETS['2N7000'].m },
    ] },
  },
  {
    id: 'opamp-inv', an: { kind: 'op' }, nodes: ['o', 'm'],
    nl: { els: [
      { t: 'V', name: 'V1', n: ['a', '0'], src: dc(0.5) }, { t: 'R', name: 'R1', n: ['a', 'm'], r: 1000 }, { t: 'R', name: 'R2', n: ['m', 'o'], r: 22000 },
      { t: 'OA', name: 'U1', n: ['0', 'm', 'o'], m: OPAMPS.ideal.m }, { t: 'R', name: 'RL', n: ['o', '0'], r: 10000 },
    ] },
  },
  {
    id: 'rectifier', an: { kind: 'tran', tstop: 0.04, tstep: 2e-5, uic: false }, tmax: 2e-5, nodes: ['o'], at: [0.005, 0.0075, 0.015, 0.025, 0.035],
    nl: { els: [{ t: 'V', name: 'V1', n: ['a', '0'], src: sine(10, 50) }, { t: 'D', name: 'D1', n: ['a', 'o'], m: DIODES['1N4007'].m }, { t: 'R', name: 'RL', n: ['o', '0'], r: 1000 }] },
  },
  {
    id: 'rectifier-cap', an: { kind: 'tran', tstop: 0.06, tstep: 2e-5, uic: true }, tmax: 2e-5, nodes: ['o'], at: [0.01, 0.025, 0.04, 0.055],
    nl: { els: [{ t: 'V', name: 'V1', n: ['a', '0'], src: sine(12, 50) }, { t: 'D', name: 'D1', n: ['a', 'o'], m: DIODES['1N4007'].m }, { t: 'R', name: 'RL', n: ['o', '0'], r: 1000 }, { t: 'C', name: 'C1', n: ['o', '0'], c: 100e-6, ic: 0 }] },
  },
  {
    id: 'rlc-tran', an: { kind: 'tran', tstop: 2e-3, tstep: 1e-6, uic: true }, tmax: 1e-6, nodes: ['c'], at: [1e-4, 2.5e-4, 5e-4, 1e-3, 1.5e-3],
    nl: { els: [{ t: 'V', name: 'V1', n: ['a', '0'], src: dc(1) }, { t: 'R', name: 'R1', n: ['a', 'b'], r: 10 }, { t: 'L', name: 'L1', n: ['b', 'c'], l: 1e-3, ic: 0 }, { t: 'C', name: 'C1', n: ['c', '0'], c: 1e-6, ic: 0 }] },
  },
  {
    id: 'transformer-ac', an: { kind: 'ac', fstart: 50, fstop: 5000, ppd: 5 }, nodes: ['s'],
    nl: { els: [{ t: 'V', name: 'V1', n: ['p', '0'], src: { dc: 0, ac: { mag: 325, phase: 0 } } }, { t: 'K', name: 'T1', n: ['p', '0', 's', '0'], l1: 10, l2: 0.1, k: 0.999, r1: 5, r2: 0.2 }, { t: 'R', name: 'RL', n: ['s', '0'], r: 100 }] },
  },
  {
    id: 'bjt-ac', an: { kind: 'ac', fstart: 10, fstop: 1e6, ppd: 4 }, nodes: ['c'],
    nl: { els: [
      { t: 'V', name: 'VCC', n: ['v', '0'], src: dc(12) }, { t: 'V', name: 'VIN', n: ['in', '0'], src: { dc: 0, ac: { mag: 1, phase: 0 } } },
      { t: 'C', name: 'CI', n: ['in', 'b'], c: 10e-6 },
      { t: 'R', name: 'R1', n: ['v', 'b'], r: 47000 }, { t: 'R', name: 'R2', n: ['b', '0'], r: 10000 },
      { t: 'R', name: 'RC', n: ['v', 'c'], r: 2200 }, { t: 'R', name: 'RE', n: ['e', '0'], r: 470 }, { t: 'C', name: 'CE', n: ['e', '0'], c: 100e-6 },
      { t: 'Q', name: 'Q1', n: ['c', 'b', 'e'], m: BJTS['2N3904'].m },
    ] },
  },
];

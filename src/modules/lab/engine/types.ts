export type Node = string;

export type Wave =
  | { kind: 'sine'; vo: number; va: number; freq: number; phase: number; td: number; theta: number }
  | { kind: 'pulse'; v1: number; v2: number; td: number; tr: number; tf: number; pw: number; per: number };

export interface Src { dc: number; ac?: { mag: number; phase: number }; wave?: Wave }

export interface DiodeModel { is: number; n: number; bv: number; ibv: number; rs?: number }
export interface BjtModel { pol: 1 | -1; is: number; bf: number; br: number; nf: number; nr: number; vaf: number }
export interface MosModel { pol: 1 | -1; vto: number; kp: number; lambda: number }
export interface OpampModel { a: number; vhi: number; vlo: number; rout: number }
export interface RegModel { vset: number; vdrop: number; iq: number }

export type El =
  | { t: 'R'; name: string; n: [Node, Node]; r: number }
  | { t: 'C'; name: string; n: [Node, Node]; c: number; ic?: number }
  | { t: 'L'; name: string; n: [Node, Node]; l: number; ic?: number }
  | { t: 'V'; name: string; n: [Node, Node]; src: Src }
  | { t: 'I'; name: string; n: [Node, Node]; src: Src }
  | { t: 'D'; name: string; n: [Node, Node]; m: DiodeModel }
  | { t: 'Q'; name: string; n: [Node, Node, Node]; m: BjtModel }
  | { t: 'M'; name: string; n: [Node, Node, Node]; m: MosModel }
  | { t: 'E'; name: string; n: [Node, Node, Node, Node]; gain: number }
  | { t: 'OA'; name: string; n: [Node, Node, Node]; m: OpampModel }
  | { t: 'SW'; name: string; n: [Node, Node]; on: boolean; ron: number; roff: number }
  | { t: 'K'; name: string; n: [Node, Node, Node, Node]; l1: number; l2: number; k: number; r1: number; r2: number }
  | { t: 'FUSE'; name: string; n: [Node, Node]; r: number; inom: number; i2t: number }
  | { t: 'DCM'; name: string; n: [Node, Node]; ra: number; la: number; ke: number; j: number; b: number; tl: number }
  | { t: 'RELAY'; name: string; n: [Node, Node, Node, Node, Node]; rc: number; lc: number; ipull: number; idrop: number; ron: number; roff: number }
  | { t: 'PSU'; name: string; n: [Node, Node]; v: number; ilim: number }
  | { t: 'REG'; name: string; n: [Node, Node, Node]; m: RegModel };

export interface Netlist { title?: string; els: El[] }

export interface Options { reltol: number; vntol: number; abstol: number; maxIter: number; gmin: number; temp: number }
export const DEFAULT_OPTIONS: Options = { reltol: 1e-4, vntol: 1e-6, abstol: 1e-12, maxIter: 150, gmin: 1e-12, temp: 27 };

export type Analysis =
  | { kind: 'op' }
  | { kind: 'ac'; fstart: number; fstop: number; ppd: number }
  | { kind: 'tran'; tstop: number; tstep: number; uic: boolean };

export interface Diagnostic { level: 'error' | 'warning' | 'info'; code: string; text: string; nodes?: Node[]; elements?: string[] }

export interface ElOp { i: number[]; v: number[]; p: number; state?: Record<string, number | string | boolean> }

export interface OpResult { ok: true; kind: 'op'; nodes: Record<Node, number>; els: Record<string, ElOp>; iterations: number; diags: Diagnostic[] }
export interface TranEvent { t: number; text: string; el?: string; set?: Record<string, boolean> }
export interface TranResult {
  ok: true; kind: 'tran'; t: Float64Array; nodes: Record<Node, Float64Array>;
  els: Record<string, { i: Float64Array[]; p: Float64Array; rpm?: Float64Array }>; events: TranEvent[]; diags: Diagnostic[]; steps: number; rejected: number;
}
export interface AcResult { ok: true; kind: 'ac'; f: Float64Array; nodes: Record<Node, { re: Float64Array; im: Float64Array }>; els: Record<string, { re: Float64Array[]; im: Float64Array[] }>; op: OpResult; diags: Diagnostic[] }
export interface Failure { ok: false; kind: Analysis['kind']; error: string; code: string; diags: Diagnostic[] }
export type Result = OpResult | TranResult | AcResult | Failure;

export class SimError extends Error {
  code: string; diag?: Partial<Diagnostic>;
  constructor(code: string, msg: string, diag?: Partial<Diagnostic>) { super(msg); this.code = code; this.diag = diag; }
}

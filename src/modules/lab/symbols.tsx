import type { ReactNode } from 'react';
import type { PVal } from './parts.ts';
import { LEDS } from './engine/models.ts';

export interface SymState { glow?: number; on?: boolean; blown?: boolean; rpm?: number; cc?: boolean }

export const BOX: Record<string, [number, number, number, number]> = {
  gnd: [-12, -2, 12, 18], label: [-4, -10, 60, 10],
  vdc: [-16, -30, 16, 30], vpulse: [-16, -30, 16, 30], vcvs: [-30, -30, 30, 30], battery: [-16, -30, 16, 30], vac: [-16, -30, 16, 30], fgen: [-18, -30, 18, 30], psu: [-18, -30, 18, 30], idc: [-16, -30, 16, 30],
  R: [-30, -8, 30, 8], pot: [-30, -20, 30, 10], C: [-30, -12, 30, 12], L: [-30, -10, 30, 8], xfmr: [-30, -24, 30, 24],
  D: [-30, -10, 30, 10], Z: [-30, -10, 30, 10], LED: [-30, -16, 30, 10],
  npn: [-30, -30, 16, 30], pnp: [-30, -30, 16, 30], nmos: [-30, -30, 16, 30], pmos: [-30, -30, 16, 30],
  switch: [-30, -16, 30, 6], button: [-30, -22, 30, 6], relay: [-30, -30, 40, 30], fuse: [-30, -8, 30, 8],
  opamp: [-30, -22, 30, 22], reg: [-30, -14, 30, 30],
  lamp: [-30, -14, 30, 14], motor: [-30, -16, 30, 16], ntc: [-30, -14, 30, 14], ldr: [-30, -20, 30, 10],
  ammeter: [-30, -14, 30, 14], voltmeter: [-30, -14, 30, 14],
};

const L = (x1: number, y1: number, x2: number, y2: number) => <line x1={x1} y1={y1} x2={x2} y2={y2} />;
const leads = (a: number) => <>{L(-30, 0, -a, 0)}{L(a, 0, 30, 0)}</>;
const vlead = (a: number) => <>{L(0, -30, 0, -a)}{L(0, a, 0, 30)}</>;
const diode = (bar: ReactNode) => <>{leads(8)}<path d="M-8 -8 L-8 8 L8 0 Z" className="fill" />{bar}</>;

export function Sym({ type, p, st = {} }: { type: string; p: Record<string, PVal>; st?: SymState }): ReactNode {
  switch (type) {
    case 'gnd': return <>{L(0, 0, 0, 8)}{L(-12, 8, 12, 8)}{L(-7, 13, 7, 13)}{L(-2, 18, 2, 18)}</>;
    case 'label': return <path d="M0 0 L8 -8 H56 V8 H8 Z" className="lbl" />;
    case 'vdc': return <>{vlead(14)}<circle r="14" />{L(-4, -7, 4, -7)}{L(0, -11, 0, -3)}{L(-4, 7, 4, 7)}</>;
    case 'psu': return <>{vlead(14)}<rect x="-16" y="-14" width="32" height="28" rx="3" className={st.cc ? 'warnfill' : ''} />{L(-4, -7, 4, -7)}{L(0, -11, 0, -3)}{L(-4, 7, 4, 7)}<text x="9" y="3" className="tiny">{st.cc ? 'CC' : 'CV'}</text></>;
    case 'battery': return <>{L(0, -30, 0, -4)}{L(0, 4, 0, 30)}{L(-14, -4, 14, -4)}<line x1="-7" y1="4" x2="7" y2="4" strokeWidth="5" />{L(10, -14, 16, -14)}{L(13, -17, 13, -11)}</>;
    case 'vac': return <>{vlead(14)}<circle r="14" /><path d="M-8 0 C-5 -9 -2 -9 0 0 S5 9 8 0" /></>;
    case 'fgen': return <>{vlead(14)}<rect x="-16" y="-14" width="32" height="28" rx="3" />{p.form === 'rechteck' || p.form === 'puls' ? <path d="M-10 5 V-5 H0 V5 H10 V-5" /> : p.form === 'dreieck' ? <path d="M-10 5 L-5 -5 L0 5 L5 -5 L10 5" /> : <path d="M-10 0 C-7 -10 -3 -10 0 0 S7 10 10 0" />}</>;
    case 'vpulse': return <>{vlead(14)}<circle r="14" /><path d="M-8 5 H-3 V-5 H3 V5 H8" /></>;
    case 'vcvs': return <>{L(-30, -10, -18, -10)}{L(-30, 10, -18, 10)}{L(30, -30, 30, -14)}{L(30, 14, 30, 30)}<path d="M30 -14 L44 0 L30 14 L16 0 Z" />{L(27, -6, 33, -6)}{L(30, -9, 30, -3)}{L(27, 6, 33, 6)}<text x="-16" y="-7" className="tiny">+</text><text x="-16" y="13" className="tiny">−</text><path d="M-18 -10 V10" className="thin" /></>;
    case 'idc': return <>{vlead(14)}<circle r="14" />{L(0, 9, 0, -9)}<path d="M-4 -4 L0 -10 L4 -4" /></>;
    case 'R': return <>{leads(15)}<rect x="-15" y="-6" width="30" height="12" /></>;
    case 'pot': return <>{leads(15)}<rect x="-15" y="-6" width="30" height="12" />{L(0, -20, 0, -7)}<path d="M-4 -12 L0 -7 L4 -12" /></>;
    case 'C': return <>{leads(4)}{L(-4, -11, -4, 11)}{L(4, -11, 4, 11)}</>;
    case 'L': return <>{leads(16)}<path d="M-16 0 a4 5 0 0 1 8 0 a4 5 0 0 1 8 0 a4 5 0 0 1 8 0 a4 5 0 0 1 8 0" /></>;
    case 'xfmr': return <>
      {L(-30, -20, -12, -20)}{L(-30, 20, -12, 20)}{L(30, -20, 12, -20)}{L(30, 20, 12, 20)}
      <path d="M-12 -20 a5 4 0 0 1 0 10 a5 4 0 0 1 0 10 a5 4 0 0 1 0 10 a5 4 0 0 1 0 10" />
      <path d="M12 -20 a5 4 0 0 0 0 10 a5 4 0 0 0 0 10 a5 4 0 0 0 0 10 a5 4 0 0 0 0 10" />
      {L(-2, -22, -2, 22)}{L(2, -22, 2, 22)}<circle cx="-18" cy="-14" r="1.8" className="fill" /><circle cx="18" cy="-14" r="1.8" className="fill" /></>;
    case 'D': return diode(L(8, -8, 8, 8));
    case 'Z': return diode(<path d="M5 -10 L8 -8 V8 L11 10" />);
    case 'LED': {
      const c = LEDS[String(p.model)]?.color || '#f33', g = Math.max(0, Math.min(1, st.glow || 0));
      return <>{g > 0.01 && <circle r={10 + 8 * g} fill={c} opacity={0.25 + 0.5 * g} className="glow" stroke="none" />}{diode(L(8, -8, 8, 8))}<path d="M0 -10 L5 -16 M3 -16 H5 V-14 M5 -9 L10 -15 M8 -15 H10 V-13" /></>;
    }
    case 'npn': case 'pnp': {
      const pnp = type === 'pnp';
      return <>{L(-30, 0, -6, 0)}<line x1="-6" y1="-12" x2="-6" y2="12" strokeWidth="3" />{L(-6, -5, 10, -16)}{L(10, -16, 10, -30)}{L(-6, 5, 10, 16)}{L(10, 16, 10, 30)}
        {pnp ? <path d="M-1 -8.5 L-6 -5 L-0.2 -4.2" /> : <path d="M3 9.5 L10 16 L1.5 15.5" />}<circle cx="2" cy="0" r="18" className="thin" /></>;
    }
    case 'nmos': case 'pmos': {
      const pm = type === 'pmos';
      return <>{L(-30, 0, -10, 0)}{L(-10, -12, -10, 12)}<line x1="-5" y1="-13" x2="-5" y2="-5" strokeWidth="2.5" /><line x1="-5" y1="-3" x2="-5" y2="3" strokeWidth="2.5" /><line x1="-5" y1="5" x2="-5" y2="13" strokeWidth="2.5" />
        {L(-5, -9, 10, -9)}{L(10, -9, 10, -30)}{L(-5, 9, 10, 9)}{L(10, 9, 10, 30)}{L(-5, 0, 10, 0)}{L(10, 0, 10, pm ? -9 : 9)}
        {pm ? <path d="M4 -3 L10 0 L4 3" /> : <path d="M1 -3 L-5 0 L1 3" />}</>;
    }
    case 'switch': return <>{L(-30, 0, -12, 0)}{L(12, 0, 30, 0)}<circle cx="-12" cy="0" r="2" className="fill" /><circle cx="12" cy="0" r="2" className="fill" />{st.on ? L(-12, 0, 12, -1) : L(-12, 0, 10, -12)}</>;
    case 'button': {
      const nc = p.nc === 'nc', closed = !!p.pressed !== nc;
      return <>{L(-30, 0, -12, 0)}{L(12, 0, 30, 0)}<circle cx="-12" cy="0" r="2" className="fill" /><circle cx="12" cy="0" r="2" className="fill" />
        {closed ? L(-14, nc ? 2 : -2, 14, nc ? 2 : -2) : L(-14, nc ? 2 : -8, 14, nc ? 2 : -8)}{L(0, closed && !nc ? -2 : -8, 0, -20)}{L(-6, -20, 6, -20)}</>;
    }
    case 'relay': {
      const on = !!st.on;
      return <>{L(-30, -20, -30, -10)}{L(-30, 10, -30, 20)}<rect x="-38" y="-10" width="16" height="20" className={on ? 'onfill' : ''} />{L(-38, -10, -22, 10)}
        <line x1="-22" y1="0" x2="20" y2="0" className="dash" />
        {L(30, 30, 30, 12)}{L(20, -30, 20, -14)}{L(40, -30, 40, -14)}<circle cx="30" cy="12" r="2" className="fill" />
        {on ? L(30, 12, 21, -13) : L(30, 12, 39, -13)}</>;
    }
    case 'fuse': return <>{leads(15)}<rect x="-15" y="-6" width="30" height="12" />{st.blown ? <path d="M-15 0 H-3 M3 0 H15 M-3 -3 L3 3" className="bad" /> : L(-15, 0, 15, 0)}</>;
    case 'opamp': return <>{L(-30, -10, -20, -10)}{L(-30, 10, -20, 10)}{L(20, 0, 30, 0)}<path d="M-20 -22 L-20 22 L20 0 Z" />{L(-16, -10, -11, -10)}{L(-16, 10, -11, 10)}{L(-13.5, 7.5, -13.5, 12.5)}</>;
    case 'reg': return <>{L(-30, 0, -20, 0)}{L(20, 0, 30, 0)}{L(0, 14, 0, 30)}<rect x="-20" y="-14" width="40" height="28" /><text x="0" y="4" className="tiny mid">{String(p.model).replace('LM1117-', '')}</text></>;
    case 'lamp': {
      const g = Math.max(0, Math.min(1, st.glow || 0));
      return <>{g > 0.01 && <circle r={12 + 8 * g} fill="#ffd34d" opacity={0.2 + 0.6 * g} className="glow" stroke="none" />}{leads(12)}<circle r="12" />{L(-8.5, -8.5, 8.5, 8.5)}{L(-8.5, 8.5, 8.5, -8.5)}</>;
    }
    case 'motor': return <>{leads(14)}<circle r="14" /><text x="0" y="5" className="mid big">M</text>{(st.rpm ?? 0) > 1 && <circle r="14" className="spin" />}</>;
    case 'ntc': return <>{leads(15)}<rect x="-15" y="-6" width="30" height="12" /><path d="M-14 12 L-8 12 L10 -12" /><text x="-20" y="-7" className="tiny">−ϑ</text></>;
    case 'ldr': return <>{leads(15)}<rect x="-15" y="-6" width="30" height="12" /><path d="M-10 -20 L-3 -10 M-6 -11 L-3 -10 L-3 -13 M2 -20 L9 -10 M6 -11 L9 -10 L9 -13" /></>;
    case 'ammeter': return <>{leads(13)}<circle r="13" /><text x="0" y="5" className="mid big">A</text></>;
    case 'voltmeter': return <>{leads(13)}<circle r="13" /><text x="0" y="5" className="mid big">V</text></>;
    default: return <rect x="-20" y="-12" width="40" height="24" />;
  }
}

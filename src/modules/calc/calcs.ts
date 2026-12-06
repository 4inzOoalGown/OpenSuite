// Elektrotechnische Rechner. Jeder liefert Ergebnisse und den Rechenweg.
export type Field = { k: string; label: string; unit?: string; def: number | string; opts?: [string, string][]; step?: number; hint?: string };
export type Out = { results: [string, string, string?][]; steps: string[]; warn?: string[]; ok?: string[]; table?: { head: string[]; rows: string[][]; pick?: number } };
export interface Calc { id: string; group: string; title: string; blurb: string; fields: Field[]; run(v: Record<string, any>): Out }

const f = (x: number, d = 2) => (isFinite(x) ? (+x.toFixed(d)).toLocaleString('de-CH', { maximumFractionDigits: d }) : '–');
const SQ3 = Math.sqrt(3);
export const SECTIONS = [1.5, 2.5, 4, 6, 10, 16, 25, 35, 50, 70, 95, 120, 150, 185, 240, 300];
/** Leitfähigkeit κ in m/(Ω·mm²) */
// bei 20 °C, mit Temperaturbeiwert α umgerechnet: κ(T) = κ20 / (1 + α · (T − 20))
const K20: Record<string, number> = { cu: 56, al: 35 }, ALPHA: Record<string, number> = { cu: 0.00393, al: 0.00403 };
const kap = (m: string, t: string) => +((K20[m] ?? 56) / (1 + (ALPHA[m] ?? 0.00393) * (Number(t) - 20))).toFixed(1);
const NET: [string, string][] = [['1', 'Einphasig 230 V'], ['3', 'Drehstrom 400 V']];
const MAT: [string, string][] = [['cu', 'Kupfer'], ['al', 'Aluminium']];
const TEMP: [string, string][] = [['20', '20 °C (kalt)'], ['70', '70 °C (PVC, Betrieb)'], ['90', '90 °C (VPE/XLPE)']];

// ---------- aus der Elektroplaner-Toolbox übernommen (gleiche Tabellen und Formeln) ----------
const fx = (x: number, d = 2) => (Number.isFinite(x) ? x.toLocaleString('de-CH', { maximumFractionDigits: d }) : '–');
const mm2 = (a: number) => fx(a, 1) + ' mm²';
const TB_SIZES = [1.5, 2.5, 4, 6, 10, 16, 25, 35, 50, 70, 95, 120];
/** Strombelastbarkeit nach IEC 60364-5-52 (NIN 2020), PVC, Cu, 70 °C, 30 °C Luft / 20 °C Erdreich: [2 belastete Leiter, 3 belastete Leiter] */
const IZ: Record<string, [number[], number[]]> = {
  A1: [[14.5, 19.5, 26, 34, 46, 61, 80, 99, 119, 151, 182, 210], [13.5, 18, 24, 31, 42, 56, 73, 89, 108, 136, 164, 188]],
  A2: [[14, 18.5, 25, 32, 43, 57, 75, 92, 110, 139, 167, 192], [13, 17.5, 23, 29, 39, 52, 68, 83, 99, 125, 150, 172]],
  B1: [[17.5, 24, 32, 41, 57, 76, 101, 125, 151, 192, 232, 269], [15.5, 21, 28, 36, 50, 68, 89, 110, 134, 171, 207, 239]],
  B2: [[16.5, 23, 30, 38, 52, 69, 90, 111, 133, 168, 201, 232], [15, 20, 27, 34, 46, 62, 80, 99, 118, 149, 179, 206]],
  C: [[19.5, 27, 36, 46, 63, 85, 112, 138, 168, 213, 258, 299], [17.5, 24, 32, 41, 57, 76, 96, 119, 144, 184, 223, 259]],
  E: [[22, 30, 40, 51, 70, 94, 119, 148, 180, 232, 282, 328], [18.5, 25, 34, 43, 60, 80, 101, 126, 153, 196, 238, 276]],
  D1: [[22, 29, 37, 46, 60, 78, 99, 119, 140, 173, 204, 231], [18, 24, 30, 38, 50, 64, 82, 98, 116, 143, 169, 192]],
};
const VER: [string, string][] = [['A1', 'A1: Einzeladern im Rohr, wärmegedämmte Wand'], ['A2', 'A2: Mantelleitung im Rohr, wärmegedämmte Wand'], ['B1', 'B1: Einzeladern im Rohr auf oder in der Wand'], ['B2', 'B2: Mantelleitung im Rohr auf oder in der Wand'], ['C', 'C: Kabel direkt auf der Wand'], ['E', 'E: Kabel frei in Luft (Kabelpritsche)'], ['D1', 'D1: Kabel im Rohr im Erdreich']];
const FT_A: Record<string, number> = { 10: 1.22, 15: 1.17, 20: 1.12, 25: 1.06, 30: 1, 35: 0.94, 40: 0.87, 45: 0.79, 50: 0.71, 55: 0.61, 60: 0.5 };
const FT_G: Record<string, number> = { 10: 1.1, 15: 1.05, 20: 1, 25: 0.95, 30: 0.89, 35: 0.84, 40: 0.77, 45: 0.71, 50: 0.63, 55: 0.55, 60: 0.45 };
const GB: Record<string, number> = { 1: 1, 2: 0.8, 3: 0.7, 4: 0.65, 5: 0.6, 6: 0.57, 7: 0.54, 8: 0.52, 9: 0.5, 12: 0.45, 16: 0.41, 20: 0.38 };
const GW: Record<string, number> = { 1: 1, 2: 0.85, 3: 0.79, 4: 0.75, 5: 0.73, 6: 0.72, 7: 0.72, 8: 0.71, 9: 0.7, 12: 0.7, 16: 0.7, 20: 0.7 };
const INS = [6, 8, 10, 13, 16, 20, 25, 32, 40, 50, 63, 80, 100, 125, 160, 200, 250];
const RHO: Record<string, number> = { cu: 0.0175, al: 0.0286 }, ALP: Record<string, number> = { cu: 0.0039, al: 0.004 };
const rho = (m: string, t: number) => RHO[m] * (1 + ALP[m] * (t - 20));
const optsOf = (a: (number | string)[], lab: (x: any) => string = String): [string, string][] => a.map((x) => [String(x), lab(x)]);
const NET3: [string, string][] = [['3', 'Drehstrom 3~ 400 V'], ['1', 'Wechselstrom 1~ 230 V'], ['d', 'Gleichstrom']];

const LEITUNG: Calc = {
  id: 'leitung', group: 'Leitungen', title: 'Leitung und Absicherung', blurb: 'Querschnitt und Schutzorgan nach Ib ≤ In ≤ Iz (NIN 2020) und Spannungsfall, mit Vergleich aller Querschnitte.',
  fields: [
    { k: 'netz', label: 'Netz', def: '3', opts: [['3', '3~ 400 V'], ['1', '1~ 230 V']] },
    { k: 'mode', label: 'Vorgabe', def: 'p', opts: [['p', 'Leistung'], ['i', 'Strom']] },
    { k: 'P', label: 'Wirkleistung P', unit: 'kW', def: 11 }, { k: 'Ib', label: 'Betriebsstrom Ib', unit: 'A', def: 16 },
    { k: 'cos', label: 'cos φ', def: 0.9, step: 0.01 }, { k: 'L', label: 'Länge', unit: 'm', def: 25 }, { k: 'lim', label: 'Max. Spannungsfall', unit: '%', def: 3 },
    { k: 'ver', label: 'Verlegeart', def: 'B2', opts: VER },
    { k: 'temp', label: 'Umgebungstemperatur', def: '30', opts: optsOf(Object.keys(FT_A), (t) => t + ' °C') },
    { k: 'prot', label: 'Schutzorgan', def: 'ls', opts: [['ls', 'LS-Schalter'], ['g', 'Sicherung gG']] },
    { k: 'grp', label: 'Häufung', def: 'b', opts: [['b', 'gebündelt, im Rohr'], ['w', 'einlagig auf Wand']] },
    { k: 'n', label: 'Anzahl Stromkreise', def: '2', opts: optsOf(Object.keys(GB)) },
    { k: 'tdu', label: 'Leitertemperatur für ΔU', def: '20', opts: [['20', '20 °C (ρ Cu = 0.0175)'], ['70', '70 °C (Betriebstemperatur)']] },
  ],
  run: ({ netz, mode, P, Ib: IbIn, cos: c0, L, lim, ver, temp, prot, grp, n, tdu }) => {
    const tri = netz === '3', U = tri ? 400 : 230, cos = Math.min(1, c0), k = tri ? SQ3 : 1, pm = mode === 'p';
    const v = pm ? P : IbIn;
    if (!(v > 0) || !(L > 0) || !(lim > 0) || !(cos > 0)) return { results: [], steps: [], warn: ['Bitte gültige Werte eingeben.'] };
    const Ib = pm ? (v * 1000) / (k * U * cos) : v, In = INS.find((x) => x >= Ib);
    if (!In) return { results: [['Betriebsstrom Ib', fx(Ib, 1), 'A']], steps: [], warn: [`Ib = ${fx(Ib, 1)} A liegt über 250 A und damit ausserhalb dieser Tabelle.`] };
    const ft = (ver === 'D1' ? FT_G : FT_A)[temp], fg = (grp === 'w' ? GW : GB)[n];
    const gG = prot === 'g', k2 = gG ? 1.6 : 1.45, I2 = k2 * In;
    const r = rho('cu', +tdu), kd = tri ? SQ3 : 2, col = tri ? 1 : 0;
    const rows = TB_SIZES.map((A, i) => { const tab = IZ[ver][col][i], Iz = tab * ft * fg, du = (kd * L * Ib * r * cos) / A / U * 100; return { A, tab, Iz, du, dv: (du * U) / 100, okI: Iz >= In && I2 <= 1.45 * Iz, okU: du <= lim }; });
    const p = rows.find((x) => x.okI && x.okU), pI = rows.find((x) => x.okI), cores = tri ? 5 : 3;
    const table = { head: ['Querschnitt', 'Iz Tabelle', 'Iz korrigiert', 'ΔU', 'Bewertung'], rows: rows.map((x) => [mm2(x.A), fx(x.tab, 1) + ' A', fx(x.Iz, 1) + ' A', fx(x.du, 2) + ' %', x === p ? 'gewählt' : !x.okI ? 'Iz zu klein' : !x.okU ? 'ΔU zu gross' : 'passt']), pick: p ? rows.indexOf(p) : -1 };
    if (!p) return { results: [['Empfohlene Leitung', '> 120', 'mm²'], ['Betriebsstrom Ib', fx(Ib, 1), 'A'], ['Nennstrom In', String(In), 'A']], steps: [], table, warn: ['Kein Querschnitt bis 120 mm² erfüllt alle Bedingungen. Leitung kürzen, Verlegeart ändern oder parallel führen.'] };
    const K = tri ? '√3 · ' : '';
    return {
      results: [['Empfohlene Leitung', `${cores}×${fx(p.A, 1)}`, 'mm²'], ['Schutzorgan', `${gG ? 'gG' : 'LS'} ${In}`, 'A'], ['Betriebsstrom Ib', fx(Ib, 1), 'A'], ['Belastbarkeit Iz', fx(p.Iz, 1), 'A'], ['Spannungsfall', fx(p.du, 2), '%']],
      ok: [pI && pI.A < p.A ? `Wegen Spannungsfall von ${mm2(pI.A)} auf ${mm2(p.A)} vergrössert.` : `Erfüllt Ib ≤ In ≤ Iz und ΔU ≤ ${fx(lim, 1)} %.`, `Cu, Verlegeart ${ver}. ${tri ? 'Adern: L1 braun, L2 schwarz, L3 grau, N blau, PE grün-gelb.' : 'Adern: L braun, N blau, PE grün-gelb.'}`],
      table,
      steps: [
        pm ? `Ib = P / (${K}U · cos φ) = ${fx(v * 1000, 0)} W / (${K}${U} V · ${fx(cos, 2)}) = ${fx(Ib, 2)} A` : `Ib = ${fx(Ib, 2)} A (vorgegeben)`,
        `In ≥ Ib, nächster Normwert: In = ${In} A`,
        `Korrekturfaktoren: ${temp} °C ergibt f_T = ${fx(ft, 2)}, ${n} Stromkreis(e) ergibt f_H = ${fx(fg, 2)}`,
        `Iz = Iz,Tab · f_T · f_H = ${fx(p.tab, 1)} A · ${fx(ft, 2)} · ${fx(fg, 2)} = ${fx(p.Iz, 1)} A ≥ In = ${In} A ✓`,
        `I2 = ${gG ? '1.6' : '1.45'} · In = ${fx(I2, 1)} A ≤ 1.45 · Iz = ${fx(1.45 * p.Iz, 1)} A ✓`,
        `ΔU = ${tri ? '√3' : '2'} · L · Ib · ρ · cos φ / A = ${tri ? '1.732' : '2'} · ${fx(L, 1)} m · ${fx(Ib, 2)} A · ${fx(r, 4)} Ω·mm²/m · ${fx(cos, 2)} / ${mm2(p.A)} = ${fx(p.dv, 2)} V = ${fx(p.du, 2)} % ≤ ${fx(lim, 1)} % ✓`,
      ],
      warn: ['Strombelastbarkeit nach IEC 60364-5-52 (NIN 2020): PVC-isolierte Kupferleiter, 70 °C Leitertemperatur, 30 °C Luft bzw. 20 °C Erdreich. Richtwerte für Ausbildung und Vorplanung; verbindlich sind die aktuelle NIN und die Herstellerangaben.'],
    };
  },
};

const SPANNUNGSFALL: Calc = {
  id: 'spannungsfall', group: 'Leitungen', title: 'Spannungsfall', blurb: 'Spannungsfall, max. Länge und Mindestquerschnitt einer Leitung, wahlweise mit Reaktanz.',
  fields: [
    { k: 'netz', label: 'Netz', def: '3', opts: NET3 }, { k: 'U', label: 'Spannung', unit: 'V', def: 400 }, { k: 'I', label: 'Strom', unit: 'A', def: 16 },
    { k: 'L', label: 'Länge (einfach)', unit: 'm', def: 35 }, { k: 'A', label: 'Querschnitt', def: '2.5', opts: optsOf(SECTIONS, mm2) },
    { k: 'mat', label: 'Leitermaterial', def: 'cu', opts: MAT }, { k: 'cos', label: 'cos φ', def: 0.9, step: 0.01 }, { k: 'lim', label: 'Grenzwert', unit: '%', def: 3 },
    { k: 'T', label: 'Leitertemperatur', def: '20', opts: [['20', '20 °C'], ['70', '70 °C (Betriebstemperatur)']] },
    { k: 'x', label: 'Reaktanz berücksichtigen', def: '0', opts: [['0', 'nein'], ['1', 'ja (0.08 Ω/km)']] },
  ],
  run: ({ netz, U, I, L, A: a0, mat, cos: c0, lim, T, x }) => {
    const dc = netz === 'd', A = +a0, t = +T;
    const cos = dc ? 1 : Math.min(1, c0), sin = Math.sqrt(Math.max(0, 1 - cos * cos)), xp = !dc && x === '1' ? 0.08e-3 : 0, kd = netz === '3' ? SQ3 : 2, r = rho(mat, t);
    if (!(U > 0) || !(I > 0) || !(L > 0) || !(lim > 0) || !(cos > 0)) return { results: [], steps: [], warn: ['Bitte gültige Werte eingeben.'] };
    const sl = (a: number) => (kd * I * ((r / a) * cos + xp * sin)) / U * 100;
    const du = sl(A) * L, dv = (du * U) / 100, Lmax = lim / sl(A), Amin = SECTIONS.find((a) => sl(a) * L <= lim);
    const f1 = netz === '3' ? '√3' : '2', f2 = netz === '3' ? '1.732' : '2';
    return {
      results: [['Spannungsfall', fx(du, 2), '%'], ['Spannungsfall ΔU', fx(dv, 2), 'V'], ['Spannung am Ende', fx(U - dv, 1), 'V'], ['Max. Länge', fx(Lmax, 0), 'm'], ['Mindestquerschnitt', Amin ? fx(Amin, 1) : '> 300', 'mm²'], ['Widerstand je Leiter', fx((r * L) / A * 1000, 1), 'mΩ'], ['Verlustleistung', fx(((netz === '3' ? 3 : 2) * I * I * r * L) / A, 0), 'W']],
      ok: du <= lim ? [`Unter dem Grenzwert von ${fx(lim, 1)} %. Mit ${mm2(A)} sind bis ${fx(Lmax, 0)} m möglich.`] : undefined,
      warn: du > lim ? [`Über dem Grenzwert von ${fx(lim, 1)} %. ${Amin ? 'Nötig sind mindestens ' + mm2(Amin) + '.' : 'Auch 300 mm² reichen nicht.'}`] : undefined,
      steps: [
        `ρ = ${fx(RHO[mat], 4)} Ω·mm²/m bei 20 °C${t !== 20 ? `, bei ${t} °C: ρ = ${fx(r, 4)} Ω·mm²/m` : ''}`,
        xp ? `ΔU = ${f1} · L · I · (ρ/A · cos φ + X' · sin φ) = ${f2} · ${fx(L, 1)} m · ${fx(I, 2)} A · (${fx((r / A) * 1000, 3)} mΩ/m · ${fx(cos, 2)} + ${fx(xp * 1000, 3)} mΩ/m · ${fx(sin, 3)}) = ${fx(dv, 2)} V`
          : `ΔU = ${f1} · L · I · ρ · ${dc ? '' : 'cos φ '}/ A = ${f2} · ${fx(L, 1)} m · ${fx(I, 2)} A · ${fx(r, 4)}${dc ? '' : ' · ' + fx(cos, 2)} / ${fx(A, 1)} = ${fx(dv, 2)} V`,
        `ΔU in % = ${fx(dv, 2)} V / ${fx(U, 0)} V · 100 = ${fx(du, 2)} %`,
        `Max. Länge = L · Grenzwert / ΔU = ${fx(L, 1)} m · ${fx(lim, 1)} % / ${fx(du, 2)} % = ${fx(Lmax, 0)} m`,
      ],
    };
  },
};

const KURZSCHLUSS: Calc = {
  id: 'kurzschluss', group: 'Leitungen', title: 'Kurzschluss und Abschaltung', blurb: 'Kurzschlussstrom L–PE am Leitungsende und Abschaltbedingung Ik ≥ Ia, max. Leitungslänge.',
  fields: [
    { k: 'U0', label: 'Spannung U0 (L–PE)', unit: 'V', def: 230 }, { k: 'Z0', label: 'Zs am Verteiler', unit: 'Ω', def: 0.3, step: 0.01, hint: 'gemessen oder vom Netzbetreiber' },
    { k: 'L', label: 'Länge', unit: 'm', def: 30 }, { k: 'mat', label: 'Leitermaterial', def: 'cu', opts: MAT },
    { k: 'AL', label: 'Querschnitt L', def: '2.5', opts: optsOf(TB_SIZES, mm2) }, { k: 'AP', label: 'Querschnitt PE', def: '2.5', opts: optsOf(TB_SIZES, mm2) },
    { k: 'prot', label: 'Schutzorgan', def: 'C', opts: [['B', 'LS B (5 × In)'], ['C', 'LS C (10 × In)'], ['D', 'LS D (20 × In)'], ['x', 'Andere (Ia eingeben)']] },
    { k: 'In', label: 'Nennstrom In', def: '16', opts: optsOf(INS, (a) => a + ' A') }, { k: 'Ia', label: 'Abschaltstrom Ia aus der Kennlinie', unit: 'A', def: 160 },
    { k: 'T', label: 'Leitertemperatur', def: '70', opts: [['70', '70 °C (erwärmt, sichere Seite)'], ['20', '20 °C']] },
  ],
  run: ({ U0, Z0, L, mat, AL: al, AP: ap, prot, In: in0, Ia: ia0, T }) => {
    const AL = +al, AP = +ap, In = +in0, t = +T, m = ({ B: 5, C: 10, D: 20 } as Record<string, number>)[prot];
    const Ia = prot === 'x' ? ia0 : m * In;
    if (!(U0 > 0) || !(Z0 >= 0) || !(L >= 0) || !(Ia > 0)) return { results: [], steps: [], warn: ['Bitte gültige Werte eingeben.'] };
    const r = rho(mat, t), RL = r * L * (1 / AL + 1 / AP), Zs = Z0 + RL, Ik = U0 / Zs, Ik0 = Z0 > 0 ? U0 / Z0 : Infinity, ok = Ik >= Ia, Lmax = Math.max(0, (U0 / Ia - Z0) / (r * (1 / AL + 1 / AP)));
    const name = prot === 'x' ? 'Ia aus Kennlinie' : `LS ${prot}${In}: Ia = ${m} · In`;
    return {
      results: [['Kurzschlussstrom Ik', fx(Ik, 0), 'A'], ['Abschaltstrom Ia', fx(Ia, 0), 'A'], ['Verhältnis Ik / Ia', fx(Ik / Ia, 2)], ['Schleifenimpedanz Zs', fx(Zs, 3), 'Ω'], ['Max. Länge', fx(Lmax, 0), 'm'], ['Widerstand L + PE', fx(RL * 1000, 0), 'mΩ'], ['Ik am Verteiler', Number.isFinite(Ik0) ? fx(Ik0 / 1000, 2) : '–', 'kA']],
      ok: ok ? [`Abschaltbedingung erfüllt: Ik ist ${fx(Ik / Ia, 2)}-mal so gross wie Ia = ${fx(Ia, 0)} A.`] : undefined,
      warn: ok ? ['Vereinfachte Rechnung ohne Blindwiderstand. Massgebend ist die Messung der Schleifenimpedanz bei der Erstprüfung.'] : [`Nicht erfüllt: Ik liegt unter Ia = ${fx(Ia, 0)} A. Leitung höchstens ${fx(Lmax, 0)} m lang oder Querschnitt vergrössern.`],
      steps: [
        `ρ bei ${t} °C = ${fx(r, 4)} Ω·mm²/m`,
        `R(L+PE) = ρ · L · (1/A_L + 1/A_PE) = ${fx(r, 4)} · ${fx(L, 1)} m · (1/${fx(AL, 1)} + 1/${fx(AP, 1)}) = ${fx(RL, 3)} Ω`,
        `Zs = Zs,Verteiler + R(L+PE) = ${fx(Z0, 3)} Ω + ${fx(RL, 3)} Ω = ${fx(Zs, 3)} Ω`,
        `Ik = U0 / Zs = ${fx(U0, 0)} V / ${fx(Zs, 3)} Ω = ${fx(Ik, 0)} A`,
        `${name} = ${fx(Ia, 0)} A, Bedingung Ik ≥ Ia ${ok ? '✓' : '✗'}`,
        `Max. Länge = (U0/Ia − Zs,Verteiler) / (ρ · (1/A_L + 1/A_PE)) = ${fx(Lmax, 0)} m`,
      ],
    };
  },
};

const LEISTUNG: Calc = {
  id: 'leistung', group: 'Grundlagen', title: 'Leistung und Kompensation', blurb: 'P, Q, S, Strom und cos φ; dazu die Kondensatoren für einen besseren cos φ.',
  fields: [
    { k: 'netz', label: 'Netz', def: '3', opts: NET3 }, { k: 'mode', label: 'Gegeben', def: 'ui', opts: [['ui', 'Spannung und Strom'], ['p', 'Wirkleistung']] },
    { k: 'U', label: 'Spannung', unit: 'V', def: 400 }, { k: 'I', label: 'Strom', unit: 'A', def: 16 }, { k: 'P', label: 'Wirkleistung', unit: 'kW', def: 11 },
    { k: 'cos', label: 'cos φ', def: 0.85, step: 0.01 }, { k: 'cos2', label: 'Ziel-cos φ (Kompensation)', def: 0.95, step: 0.01, hint: 'grösser als cos φ, sonst ohne Kompensation' },
  ],
  run: ({ netz, mode, U, I: Iin, P: Pin, cos: c0, cos2 }) => {
    const dc = netz === 'd', ui = mode === 'ui', k = netz === '3' ? SQ3 : 1;
    const cos = dc ? 1 : Math.min(1, c0), sin = Math.sqrt(Math.max(0, 1 - cos * cos));
    if (!(U > 0) || !(cos > 0) || !((ui ? Iin : Pin) > 0)) return { results: [], steps: [], warn: ['Bitte gültige Werte eingeben.'] };
    const I = ui ? Iin : (Pin * 1000) / (k * U * cos), S = k * U * I, P = S * cos, Q = S * sin, phi = Math.acos(cos) * (180 / Math.PI);
    const comp = !dc && cos2 > cos && cos2 <= 1, w = 2 * Math.PI * 50;
    const Q2 = comp ? P * Math.tan(Math.acos(cos2)) : 0, Qc = comp ? Q - Q2 : 0;
    const R3 = netz === '3', results: [string, string, string?][] = [['Wirkleistung P', fx(P / 1000, 2), 'kW'], ['Strom I', fx(I, 2), 'A']];
    if (!dc) results.push(['Scheinleistung S', fx(S / 1000, 2), 'kVA'], ['Blindleistung Q', fx(Q / 1000, 2), 'kvar'], ['Winkel φ', fx(phi, 1), '°']);
    const steps = [ui ? `S = ${R3 ? '√3 · ' : ''}U · I = ${R3 ? '1.732 · ' : ''}${fx(U, 0)} V · ${fx(I, 2)} A = ${fx(S, 0)} VA` : `I = P / (${R3 ? '√3 · ' : ''}U · cos φ) = ${fx(P, 0)} W / (${R3 ? '1.732 · ' : ''}${fx(U, 0)} V · ${fx(cos, 2)}) = ${fx(I, 2)} A`,
      `P = S · cos φ = ${fx(S, 0)} VA · ${fx(cos, 2)} = ${fx(P, 0)} W`];
    if (!dc) steps.push(`Q = S · sin φ = ${fx(S, 0)} VA · ${fx(sin, 3)} = ${fx(Q, 0)} var`, `φ = arccos ${fx(cos, 2)} = ${fx(phi, 1)}°`);
    const ok: string[] = [];
    if (comp) {
      const C1 = Qc / (w * U * U), CD = Qc / (3 * w * U * U), CY = Qc / (w * U * U), I2 = P / (k * U * cos2);
      results.push(['Qc für Ziel-cos φ', fx(Qc / 1000, 2), 'kvar'], R3 ? ['C je Strang (Dreieck)', fx(CD * 1e6, 1), 'µF'] : ['C parallel', fx(C1 * 1e6, 1), 'µF']);
      if (R3) results.push(['C je Strang (Stern)', fx(CY * 1e6, 1), 'µF']);
      results.push(['Strom danach', fx(I2, 2), 'A']);
      ok.push(R3 ? `Kompensation auf cos φ ${fx(cos2, 2)}: Qc = ${fx(Qc / 1000, 2)} kvar, je Strang ${fx(CD * 1e6, 1)} µF im Dreieck oder ${fx(CY * 1e6, 1)} µF im Stern.` : `Kompensation auf cos φ ${fx(cos2, 2)}: Qc = ${fx(Qc / 1000, 2)} kvar, C = ${fx(C1 * 1e6, 1)} µF parallel.`);
      steps.push(`Qc = P · (tan φ1 − tan φ2) = ${fx(P, 0)} W · (${fx(Math.tan(Math.acos(cos)), 3)} − ${fx(Math.tan(Math.acos(cos2)), 3)}) = ${fx(Qc, 0)} var`,
        R3 ? `C (Dreieck, je Strang) = Qc / (3 · ω · U²) = ${fx(Qc, 0)} / (3 · ${fx(w, 1)} · ${fx(U, 0)}²) = ${fx(CD * 1e6, 1)} µF` : `C = Qc / (ω · U²) = ${fx(Qc, 0)} / (${fx(w, 1)} · ${fx(U, 0)}²) = ${fx(C1 * 1e6, 1)} µF`);
    }
    return { results, steps, ok: ok.length ? ok : undefined, warn: dc ? ['Bei Gleichstrom gibt es keine Blindleistung.'] : !comp ? [`Ziel-cos φ grösser als ${fx(cos, 2)} eingeben, um die Kompensation zu berechnen.`] : undefined };
  },
};

const RLC: Calc = {
  id: 'rlc', group: 'Grundlagen', title: 'RLC-Reihenschaltung', blurb: 'Impedanz, Phasenwinkel, Teilspannungen und Resonanzfrequenz.',
  fields: [{ k: 'U', label: 'Spannung', unit: 'V', def: 230 }, { k: 'f', label: 'Frequenz', unit: 'Hz', def: 50 }, { k: 'R', label: 'Widerstand R', unit: 'Ω', def: 50 },
    { k: 'L', label: 'Induktivität L', unit: 'mH', def: 200 }, { k: 'C', label: 'Kapazität C', unit: 'µF', def: 47, hint: '0 = kein Kondensator' }],
  run: ({ U, f: fq, R, L: Lm, C: Cu }) => {
    const L = Lm / 1000, C = Cu * 1e-6;
    if (!(U >= 0) || !(fq > 0) || !(R >= 0) || !(L >= 0) || !(C >= 0)) return { results: [], steps: [], warn: ['Bitte gültige Werte eingeben.'] };
    const w = 2 * Math.PI * fq, XL = w * L, XC = C > 0 ? 1 / (w * C) : 0, X = XL - XC, Z = Math.hypot(R, X);
    if (!(Z > 0)) return { results: [], steps: [], warn: ['R, L oder C eingeben.'] };
    const DEG = 180 / Math.PI, phi = Math.atan2(X, R) * DEG, I = U / Z, f0 = L > 0 && C > 0 ? 1 / (2 * Math.PI * Math.sqrt(L * C)) : NaN, kind = Math.abs(X) < 1e-9 ? 'ohmsch' : X > 0 ? 'induktiv' : 'kapazitiv';
    return {
      results: [['Impedanz Z', fx(Z, 2), 'Ω'], ['Phasenwinkel φ', `${fx(phi, 1)}° (${kind})`], ['Strom I', fx(I, 2), 'A'], ['cos φ', fx(Math.cos(phi / DEG), 3)], ['XL', fx(XL, 2), 'Ω'], ['XC', C > 0 ? fx(XC, 2) : '–', 'Ω'], ['UR', fx(I * R, 1), 'V'], ['UL', fx(I * XL, 1), 'V'], ['UC', fx(I * XC, 1), 'V'], ['Resonanz f0', Number.isFinite(f0) ? fx(f0, 1) : '–', 'Hz']],
      ok: [Number.isFinite(f0) ? `Resonanz bei f0 = ${fx(f0, 1)} Hz. ${fq < f0 ? 'Unterhalb davon wirkt die Schaltung kapazitiv.' : 'Oberhalb davon wirkt die Schaltung induktiv.'}` : 'Ohne L und C zusammen gibt es keine Resonanzfrequenz.'],
      steps: [`ω = 2π · f = 2π · ${fx(fq, 1)} Hz = ${fx(w, 1)} 1/s`, `XL = ω · L = ${fx(w, 1)} · ${fx(L, 4)} H = ${fx(XL, 2)} Ω`, C > 0 ? `XC = 1 / (ω · C) = 1 / (${fx(w, 1)} · ${fx(C * 1e6, 1)} µF) = ${fx(XC, 2)} Ω` : 'XC = 0 (kein Kondensator)',
        `Z = √(R² + (XL − XC)²) = √(${fx(R, 2)}² + ${fx(X, 2)}²) = ${fx(Z, 2)} Ω`, `φ = arctan((XL − XC) / R) = ${fx(phi, 1)}°, I = U / Z = ${fx(U, 0)} V / ${fx(Z, 2)} Ω = ${fx(I, 2)} A`],
    };
  },
};


export const CALCS: Calc[] = [
  LEISTUNG,
  {
    id: 'ohm', group: 'Grundlagen', title: 'Ohmsches Gesetz', blurb: 'Zwei Werte eingeben, den Rest rechnet es (Gleichstrom, ohmsche Last).',
    fields: [{ k: 'a', label: 'Gegeben', def: 'UI', opts: [['UI', 'U und I'], ['UR', 'U und R'], ['IR', 'I und R'], ['PU', 'P und U'], ['PI', 'P und I'], ['PR', 'P und R']] },
      { k: 'U', label: 'Spannung U', unit: 'V', def: 230 }, { k: 'I', label: 'Strom I', unit: 'A', def: 10 }, { k: 'R', label: 'Widerstand R', unit: 'Ω', def: 23 }, { k: 'P', label: 'Leistung P', unit: 'W', def: 2300 }],
    run: ({ a, U, I, R, P }) => {
      let u = 0, i = 0, r = 0, p = 0, s = '';
      if (a === 'UI') { u = U; i = I; r = u / i; p = u * i; s = `R = U / I = ${U} / ${I}; P = U · I`; }
      if (a === 'UR') { u = U; r = R; i = u / r; p = (u * u) / r; s = `I = U / R = ${U} / ${R}; P = U² / R`; }
      if (a === 'IR') { i = I; r = R; u = i * r; p = i * i * r; s = `U = I · R = ${I} · ${R}; P = I² · R`; }
      if (a === 'PU') { p = P; u = U; i = p / u; r = (u * u) / p; s = `I = P / U = ${P} / ${U}; R = U² / P`; }
      if (a === 'PI') { p = P; i = I; u = p / i; r = p / (i * i); s = `U = P / I = ${P} / ${I}; R = P / I²`; }
      if (a === 'PR') { p = P; r = R; i = Math.sqrt(p / r); u = Math.sqrt(p * r); s = `I = √(P / R); U = √(P · R)`; }
      return { results: [['Spannung U', f(u), 'V'], ['Strom I', f(i, 3), 'A'], ['Widerstand R', f(r, 3), 'Ω'], ['Leistung P', f(p), 'W']], steps: [s] };
    },
  },
  RLC,
  {
    id: 'led', group: 'Grundlagen', title: 'LED-Vorwiderstand', blurb: 'Widerstand und Leistung für LEDs an Gleichspannung.',
    fields: [{ k: 'Uv', label: 'Versorgung', unit: 'V', def: 12 }, { k: 'Uf', label: 'Durchlassspannung je LED', unit: 'V', def: 3.1, step: 0.1 }, { k: 'n', label: 'LEDs in Reihe', def: 3 }, { k: 'If', label: 'Strom', unit: 'mA', def: 20 }],
    run: ({ Uv, Uf, n, If }) => {
      const R = (Uv - n * Uf) / (If / 1000), P = (Uv - n * Uf) * (If / 1000);
      const E24 = [1, 1.1, 1.2, 1.3, 1.5, 1.6, 1.8, 2, 2.2, 2.4, 2.7, 3, 3.3, 3.6, 3.9, 4.3, 4.7, 5.1, 5.6, 6.2, 6.8, 7.5, 8.2, 9.1];
      let norm = NaN;
      if (R > 0) { const dec = Math.pow(10, Math.floor(Math.log10(R))); norm = (E24.find((x) => x * dec >= R - 1e-9) ?? 10) * dec; }
      return { results: [['Widerstand', f(R, 1), 'Ω'], ['Nächster E24-Wert', f(norm, 1), 'Ω'], ['Leistung im Widerstand', f(P * 1000, 0), 'mW']], steps: [`R = (U − n · Uf) / I = (${Uv} − ${n} · ${Uf}) / ${If / 1000} A = ${f(R, 1)} Ω`, `P = U_R · I = ${f(Uv - n * Uf, 2)} V · ${If / 1000} A = ${f(P * 1000, 0)} mW`], warn: R <= 0 ? ['Die Versorgung reicht nicht für so viele LEDs in Reihe.'] : P > 0.25 ? ['Mehr als 0.25 W: Widerstand mit 0.5 W oder mehr nehmen.'] : undefined };
    },
  },
  LEITUNG,
  SPANNUNGSFALL,
  KURZSCHLUSS,
  {
    id: 'rohr', group: 'Leitungen', title: 'Rohr- und Kanalbelegung', blurb: 'Passen die Kabel ins Rohr? Füllgrad aus den Aussendurchmessern.',
    fields: [
      { k: 'kabel', label: 'Kabel (Anzahl × Ø mm, je Zeile)', def: '3 × 9.5\n2 × 6.2', hint: 'z. B. „3 × 9.5“ für drei Kabel mit 9.5 mm Aussen-Ø' },
      { k: 'art', label: 'Art', def: 'rohr', opts: [['rohr', 'Rohr'], ['kanal', 'Kanal / Trasse']] },
      { k: 'Di', label: 'Rohr-Innendurchmesser', unit: 'mm', def: 21.2, hint: 'aus dem Datenblatt' }, { k: 'B', label: 'Kanal Breite innen', unit: 'mm', def: 40 }, { k: 'H', label: 'Kanal Höhe innen', unit: 'mm', def: 25 },
      { k: 'max', label: 'Erlaubter Füllgrad', unit: '%', def: 40, hint: 'Firmen- oder Herstellervorgabe' },
    ],
    run: ({ kabel, art, Di, B, H, max }) => {
      const lines = String(kabel).split(/\n+/).map((l) => l.match(/(\d+)\s*[x×*]\s*([\d.,]+)/i)).filter(Boolean) as RegExpMatchArray[];
      const list = lines.map((m) => ({ n: +m[1], d: +m[2].replace(',', '.') }));
      const Ak = list.reduce((a, c) => a + c.n * Math.PI * (c.d / 2) ** 2, 0);
      const Ar = art === 'rohr' ? Math.PI * (Di / 2) ** 2 : B * H;
      const fill = (Ak / Ar) * 100;
      const need = Ak / (max / 100);
      const needD = 2 * Math.sqrt(need / Math.PI);
      const biggest = Math.max(0, ...list.map((c) => c.d));
      const warn: string[] = [];
      if (fill > max) warn.push(`Zu voll: ${f(fill, 0)} % statt höchstens ${max} %. Nötig wäre ${art === 'rohr' ? `ein Innen-Ø von mindestens ${f(needD, 1)} mm` : `ein Querschnitt von ${f(need, 0)} mm²`}.`);
      if (art === 'rohr' && biggest > Di * 0.8) warn.push('Das dickste Kabel ist fast so dick wie das Rohr: Einziehen schwierig.');
      return {
        results: [['Kabelquerschnitt gesamt', f(Ak, 0), 'mm²'], [art === 'rohr' ? 'Rohrquerschnitt innen' : 'Kanalquerschnitt', f(Ar, 0), 'mm²'], ['Füllgrad', f(fill, 1), '%'], [art === 'rohr' ? 'Min. Innen-Ø bei ' + max + ' %' : 'Min. Querschnitt bei ' + max + ' %', art === 'rohr' ? f(needD, 1) : f(need, 0), art === 'rohr' ? 'mm' : 'mm²']],
        steps: [...list.map((c) => `${c.n} × π · (${c.d}/2)² = ${f(c.n * Math.PI * (c.d / 2) ** 2, 1)} mm²`), art === 'rohr' ? `Rohr: π · (${Di}/2)² = ${f(Ar, 1)} mm²` : `Kanal: ${B} · ${H} = ${f(Ar, 0)} mm²`, `Füllgrad = ${f(Ak, 0)} / ${f(Ar, 0)} = ${f(fill, 1)} %`],
        warn: warn.length ? warn : ['Kabel- und Rohrmasse aus den Datenblättern verwenden. Bei Bögen und langen Strecken eher weniger füllen.'],
      };
    },
  },
  {
    id: 'motor', group: 'Maschinen', title: 'Motorstrom', blurb: 'Nennstrom und Anlaufstrom eines Motors aus der Wellenleistung.',
    fields: [{ k: 'netz', label: 'Netz', def: '3', opts: NET }, { k: 'U', label: 'Spannung', unit: 'V', def: 400 }, { k: 'P', label: 'Wellenleistung', unit: 'kW', def: 7.5 },
      { k: 'cos', label: 'cos φ', def: 0.84, step: 0.01 }, { k: 'eta', label: 'Wirkungsgrad η', unit: '%', def: 89 }, { k: 'ia', label: 'Anlaufstrom Ia/In', def: 7, step: 0.5 }],
    run: ({ netz, U, P, cos, eta, ia }) => {
      const k = netz === '3' ? SQ3 : 1, Pel = P / (eta / 100), I = (Pel * 1000) / (k * U * cos);
      return {
        results: [['Aufgenommene Leistung', f(Pel), 'kW'], ['Nennstrom', f(I, 1), 'A'], ['Anlaufstrom direkt', f(I * ia, 0), 'A'], ['Anlaufstrom Stern-Dreieck', f((I * ia) / 3, 0), 'A']],
        steps: [`P el = P / η = ${P} / ${eta / 100} = ${f(Pel)} kW`, `I = P el / (${netz === '3' ? '√3 · ' : ''}U · cos φ) = ${f(Pel * 1000, 0)} / (${netz === '3' ? '1.732 · ' : ''}${U} · ${cos}) = ${f(I, 1)} A`, `Anlauf direkt ≈ ${ia} · In; Stern-Dreieck ≈ 1/3 davon`],
      };
    },
  },
  {
    id: 'heizung', group: 'Maschinen', title: 'Heizwiderstand Stern/Dreieck', blurb: 'Leistung von drei Heizelementen in Stern- oder Dreieckschaltung.',
    fields: [{ k: 'R', label: 'Widerstand je Element', unit: 'Ω', def: 52.9 }, { k: 'U', label: 'Netz (verkettet)', unit: 'V', def: 400 }],
    run: ({ R, U }) => {
      const Py = (U * U) / R, Pd = (3 * U * U) / R;
      return { results: [['Leistung Stern', f(Py / 1000, 2), 'kW'], ['Leistung Dreieck', f(Pd / 1000, 2), 'kW'], ['Strom Stern', f(U / SQ3 / R, 2), 'A'], ['Strom Dreieck (Leiter)', f((SQ3 * U) / R, 2), 'A']],
        steps: [`Stern: je Element ${f(U / SQ3, 0)} V → P = 3 · (U/√3)² / R = U² / R = ${f(Py, 0)} W`, `Dreieck: je Element ${U} V → P = 3 · U² / R = ${f(Pd, 0)} W (3 × Stern)`] };
    },
  },
  {
    id: 'boiler', group: 'Energie', title: 'Aufheizzeit Wasser', blurb: 'Wie lange braucht ein Boiler, um Wasser zu erwärmen?',
    fields: [{ k: 'V', label: 'Wassermenge', unit: 'l', def: 300 }, { k: 't1', label: 'Kaltwasser', unit: '°C', def: 10 }, { k: 't2', label: 'Solltemperatur', unit: '°C', def: 60 },
      { k: 'P', label: 'Heizleistung', unit: 'kW', def: 6 }, { k: 'eta', label: 'Wirkungsgrad', unit: '%', def: 95 }],
    run: ({ V, t1, t2, P, eta }) => {
      const Q = (V * 4.19 * (t2 - t1)) / 3600, t = Q / (P * (eta / 100));
      return { results: [['Wärmemenge', f(Q, 1), 'kWh'], ['Aufheizzeit', `${Math.floor(t)} h ${Math.round((t % 1) * 60)} min`]], steps: [`Q = m · c · ΔT = ${V} kg · 4.19 kJ/(kg·K) · ${t2 - t1} K = ${f(Q * 3600, 0)} kJ = ${f(Q, 1)} kWh`, `t = Q / (P · η) = ${f(Q, 1)} / (${P} · ${eta / 100}) = ${f(t, 2)} h`] };
    },
  },
  {
    id: 'kosten', group: 'Energie', title: 'Energie und Kosten', blurb: 'Verbrauch und Stromkosten eines Geräts.',
    fields: [{ k: 'P', label: 'Leistung', unit: 'W', def: 150 }, { k: 'h', label: 'Betrieb pro Tag', unit: 'h', def: 8 }, { k: 'd', label: 'Tage pro Jahr', unit: '', def: 250 }, { k: 'preis', label: 'Strompreis', unit: 'Rp./kWh', def: 29 }],
    run: ({ P, h, d, preis }) => {
      const kwh = (P * h * d) / 1000, chf = (kwh * preis) / 100;
      return { results: [['Verbrauch pro Jahr', f(kwh, 0), 'kWh'], ['Kosten pro Jahr', f(chf, 2), 'CHF'], ['Kosten pro Tag', f(chf / d, 2), 'CHF']], steps: [`E = P · t = ${P} W · ${h} h · ${d} = ${f(kwh, 1)} kWh`, `Kosten = ${f(kwh, 1)} kWh · ${preis} Rp. = ${f(chf, 2)} CHF`] };
    },
  },
  {
    id: 'akku', group: 'Energie', title: 'Akku- und USV-Laufzeit', blurb: 'Wie lange hält ein Akku eine Last?',
    fields: [{ k: 'Ah', label: 'Kapazität', unit: 'Ah', def: 100 }, { k: 'U', label: 'Akkuspannung', unit: 'V', def: 12 }, { k: 'P', label: 'Last', unit: 'W', def: 120 },
      { k: 'dod', label: 'Nutzbare Entladetiefe', unit: '%', def: 80 }, { k: 'eta', label: 'Wirkungsgrad Wechselrichter', unit: '%', def: 90 }],
    run: ({ Ah, U, P, dod, eta }) => {
      const Wh = Ah * U * (dod / 100) * (eta / 100), t = Wh / P;
      return { results: [['Nutzbare Energie', f(Wh, 0), 'Wh'], ['Laufzeit', `${Math.floor(t)} h ${Math.round((t % 1) * 60)} min`], ['Strom aus dem Akku', f(P / (eta / 100) / U, 1), 'A']], steps: [`E = Ah · U · Entladetiefe · η = ${Ah} · ${U} · ${dod / 100} · ${eta / 100} = ${f(Wh, 0)} Wh`, `t = E / P = ${f(Wh, 0)} / ${P} = ${f(t, 2)} h`] };
    },
  },
];

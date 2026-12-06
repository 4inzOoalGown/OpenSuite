// Elektrotechnische Rechner. Jeder liefert Ergebnisse und den Rechenweg.
export type Field = { k: string; label: string; unit?: string; def: number | string; opts?: [string, string][]; step?: number; hint?: string };
export type Out = { results: [string, string, string?][]; steps: string[]; warn?: string[]; table?: { head: string[]; rows: string[][] } };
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

export const CALCS: Calc[] = [
  {
    id: 'leistung', group: 'Grundlagen', title: 'Strom und Leistung', blurb: 'Strom aus Leistung oder Leistung aus Strom, ein- und dreiphasig.',
    fields: [
      { k: 'netz', label: 'Netz', def: '3', opts: NET }, { k: 'mode', label: 'Gesucht', def: 'I', opts: [['I', 'Strom I'], ['P', 'Wirkleistung P']] },
      { k: 'U', label: 'Spannung', unit: 'V', def: 400 }, { k: 'P', label: 'Wirkleistung P', unit: 'kW', def: 11 }, { k: 'I', label: 'Strom I', unit: 'A', def: 16 },
      { k: 'cos', label: 'cos φ', def: 0.85, step: 0.01 },
    ],
    run: ({ netz, mode, U, P, I, cos }) => {
      const k = netz === '3' ? SQ3 : 1, ks = netz === '3' ? '√3 · ' : '';
      if (mode === 'I') {
        const i = (P * 1000) / (k * U * cos), S = (k * U * i) / 1000, Q = Math.sqrt(Math.max(0, S * S - P * P));
        return { results: [['Strom I', f(i), 'A'], ['Scheinleistung S', f(S), 'kVA'], ['Blindleistung Q', f(Q), 'kvar']], steps: [`I = P / (${ks}U · cos φ)`, `I = ${f(P * 1000, 0)} W / (${ks}${U} V · ${cos}) = ${f(i)} A`, `S = ${ks}U · I = ${f(S)} kVA`, `Q = √(S² − P²) = ${f(Q)} kvar`] };
      }
      const p = (k * U * I * cos) / 1000;
      return { results: [['Wirkleistung P', f(p), 'kW'], ['Scheinleistung S', f((k * U * I) / 1000), 'kVA']], steps: [`P = ${ks}U · I · cos φ`, `P = ${ks}${U} V · ${I} A · ${cos} = ${f(p * 1000, 0)} W = ${f(p)} kW`] };
    },
  },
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
  {
    id: 'spannungsfall', group: 'Leitungen', title: 'Spannungsfall', blurb: 'Spannungsfall und Verlustleistung einer Leitung (ohne Blindanteil, gut bis ca. 16 mm²).',
    fields: [{ k: 'netz', label: 'Netz', def: '3', opts: NET }, { k: 'U', label: 'Nennspannung', unit: 'V', def: 400 }, { k: 'I', label: 'Strom', unit: 'A', def: 16 },
      { k: 'L', label: 'Einfache Länge', unit: 'm', def: 35 }, { k: 'A', label: 'Querschnitt', unit: 'mm²', def: 2.5 }, { k: 'cos', label: 'cos φ', def: 0.9, step: 0.01 },
      { k: 'mat', label: 'Leiter', def: 'cu', opts: MAT }, { k: 'T', label: 'Leitertemperatur', def: '70', opts: TEMP }],
    run: ({ netz, U, I, L, A, cos, mat, T }) => {
      const k = kap(mat, T), fac = netz === '3' ? SQ3 : 2;
      const du = (fac * L * I * cos) / (k * A), pct = (du / U) * 100;
      const R = L / (k * A), Pv = (netz === '3' ? 3 : 2) * I * I * R;
      return {
        results: [['Spannungsfall ΔU', f(du), 'V'], ['Spannungsfall', f(pct), '%'], ['Spannung am Ende', f(U - du, 1), 'V'], ['Verlustleistung', f(Pv, 0), 'W']],
        steps: [`κ (${mat === 'cu' ? 'Kupfer' : 'Aluminium'}, ${T} °C) = ${k} m/(Ω·mm²)`, `ΔU = ${netz === '3' ? '√3' : '2'} · L · I · cos φ / (κ · A)`, `ΔU = ${netz === '3' ? '1.732' : '2'} · ${L} m · ${I} A · ${cos} / (${k} · ${A} mm²) = ${f(du)} V`, `ΔU % = ${f(du)} V / ${U} V · 100 = ${f(pct)} %`, `Verluste = ${netz === '3' ? 3 : 2} · I² · R = ${netz === '3' ? 3 : 2} · ${I}² · ${f(R, 4)} Ω = ${f(Pv, 0)} W`],
        warn: pct > 4 ? ['Über 4 %: Für Endstromkreise gilt meist ein Grenzwert von 3 bis 4 % ab Hausanschluss. Grösseren Querschnitt prüfen.'] : undefined,
      };
    },
  },
  {
    id: 'querschnitt', group: 'Leitungen', title: 'Querschnitt aus Spannungsfall', blurb: 'Kleinster Normquerschnitt für einen erlaubten Spannungsfall.',
    fields: [{ k: 'netz', label: 'Netz', def: '3', opts: NET }, { k: 'U', label: 'Nennspannung', unit: 'V', def: 400 }, { k: 'I', label: 'Strom', unit: 'A', def: 32 },
      { k: 'L', label: 'Einfache Länge', unit: 'm', def: 60 }, { k: 'pct', label: 'Erlaubter Spannungsfall', unit: '%', def: 3 }, { k: 'cos', label: 'cos φ', def: 0.9, step: 0.01 },
      { k: 'mat', label: 'Leiter', def: 'cu', opts: MAT }, { k: 'T', label: 'Leitertemperatur', def: '70', opts: TEMP }],
    run: ({ netz, U, I, L, pct, cos, mat, T }) => {
      const k = kap(mat, T), fac = netz === '3' ? SQ3 : 2, du = (U * pct) / 100;
      const A = (fac * L * I * cos) / (k * du);
      const norm = SECTIONS.find((s) => s >= A - 1e-9) ?? NaN;
      const real = (fac * L * I * cos) / (k * norm) / U * 100;
      return {
        results: [['Rechnerischer Querschnitt', f(A), 'mm²'], ['Normquerschnitt', isFinite(norm) ? String(norm).replace('.', ',') : '> 300', 'mm²'], ['Spannungsfall damit', f(real), '%']],
        steps: [`ΔU erlaubt = ${pct} % · ${U} V = ${f(du)} V`, `A = ${netz === '3' ? '√3' : '2'} · L · I · cos φ / (κ · ΔU)`, `A = ${netz === '3' ? '1.732' : '2'} · ${L} · ${I} · ${cos} / (${k} · ${f(du)}) = ${f(A)} mm²`, `nächster Normquerschnitt: ${norm} mm²`],
        warn: ['Nur der Spannungsfall. Strombelastbarkeit (Verlegeart, Häufung, Temperatur) und Abschaltbedingung zusätzlich prüfen, z. B. in der Elektroplaner-Toolbox.'],
      };
    },
  },
  {
    id: 'abschaltung', group: 'Leitungen', title: 'Max. Leitungslänge (Abschaltung)', blurb: 'Wie lang darf die Leitung sein, damit der LS-Schalter im Fehlerfall rechtzeitig auslöst?',
    fields: [{ k: 'In', label: 'Nennstrom LS', unit: 'A', def: 13 }, { k: 'kar', label: 'Charakteristik', def: 'C', opts: [['B', 'B (5 × In)'], ['C', 'C (10 × In)'], ['D', 'D (20 × In)']] },
      { k: 'U0', label: 'Spannung gegen Erde U0', unit: 'V', def: 230 }, { k: 'Zv', label: 'Schleifenimpedanz am Verteiler', unit: 'Ω', def: 0.3, step: 0.01, hint: 'gemessen oder vom Netzbetreiber' },
      { k: 'A', label: 'Querschnitt (L = PE)', unit: 'mm²', def: 1.5 }, { k: 'mat', label: 'Leiter', def: 'cu', opts: MAT }],
    run: ({ In, kar, U0, Zv, A, mat }) => {
      const m = { B: 5, C: 10, D: 20 }[kar as 'B'] ?? 10, Ia = m * In, Zmax = U0 / Ia, k = kap(mat, '70');
      const Rl = Zmax - Zv, Lmax = Math.max(0, (Rl * k * A) / 2), Ik = U0 / Zmax;
      return {
        results: [['Auslösestrom Ia', f(Ia, 0), 'A'], ['Zs max', f(Zmax, 3), 'Ω'], ['Max. Leitungslänge', Rl > 0 ? f(Lmax, 0) : '0', 'm']],
        steps: [`Ia = ${m} · In = ${m} · ${In} A = ${Ia} A (magnetische Auslösung, sicher)`, `Zs max = U0 / Ia = ${U0} V / ${Ia} A = ${f(Zmax, 3)} Ω`, `für die Leitung bleibt: ${f(Zmax, 3)} − ${Zv} = ${f(Rl, 3)} Ω`, `Hin- und Rückleiter: L = R · κ · A / 2 = ${f(Rl, 3)} · ${k} · ${A} / 2 = ${f(Lmax, 0)} m (κ bei 70 °C)`],
        warn: Rl <= 0 ? ['Schon am Verteiler ist die Schleifenimpedanz zu hoch: kleinerer LS, andere Charakteristik oder Fehlerstrom-Schutzschalter.'] : ['Vereinfachte Rechnung ohne Blindwiderstand. Massgebend ist die Messung (Schleifenimpedanz) bei der Erstprüfung.'],
      };
    },
  },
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
    id: 'kompensation', group: 'Maschinen', title: 'Blindleistungskompensation', blurb: 'Nötige Kondensatorleistung, um den cos φ zu verbessern.',
    fields: [{ k: 'P', label: 'Wirkleistung', unit: 'kW', def: 50 }, { k: 'c1', label: 'cos φ heute', def: 0.75, step: 0.01 }, { k: 'c2', label: 'cos φ Ziel', def: 0.95, step: 0.01 },
      { k: 'U', label: 'Spannung (verkettet)', unit: 'V', def: 400 }, { k: 'fq', label: 'Frequenz', unit: 'Hz', def: 50 }],
    run: ({ P, c1, c2, U, fq }) => {
      const t1 = Math.tan(Math.acos(c1)), t2 = Math.tan(Math.acos(c2)), Qc = P * (t1 - t2);
      const Cd = (Qc * 1000) / (3 * U * U * 2 * Math.PI * fq) * 1e6, Cy = Cd * 3;
      return {
        results: [['Kondensatorleistung Qc', f(Qc), 'kvar'], ['Kapazität je Strang (Dreieck)', f(Cd, 1), 'µF'], ['Kapazität je Strang (Stern)', f(Cy, 1), 'µF'], ['Strom vorher → nachher', `${f((P * 1000) / (SQ3 * U * c1), 1)} → ${f((P * 1000) / (SQ3 * U * c2), 1)}`, 'A']],
        steps: [`tan φ1 = ${f(t1, 3)}, tan φ2 = ${f(t2, 3)}`, `Qc = P · (tan φ1 − tan φ2) = ${P} · ${f(t1 - t2, 3)} = ${f(Qc)} kvar`, `C (Dreieck) = Qc / (3 · U² · 2π · f) = ${f(Cd, 1)} µF`],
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
];

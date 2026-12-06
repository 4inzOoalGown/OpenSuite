// Ordner-Vorlagen: eingerückter Text → Liste von Ordnerpfaden.
export interface Template { id: string; name: string; root: string; tree: string }
export interface Fields { nr: string; name: string; kunde: string }

export const EXAMPLE: Template = {
  id: 'beispiel', name: 'Beispiel Elektroprojekt', root: '{Nr}_{Name}',
  tree: ['01_Korrespondenz', '02_Offerte', '03_Pläne', '  Architekt', '  Elektro', '04_Schema', '05_Fotos', '06_Protokolle', '07_Abnahme'].join('\n'),
};

const today = () => new Date().toISOString().slice(0, 10);
export function fill(s: string, f: Fields): string {
  return s.replace(/\{(Nr|Name|Kunde|Jahr|Datum)\}/gi, (_, k: string) => ({ nr: f.nr, name: f.name, kunde: f.kunde, jahr: String(new Date().getFullYear()), datum: today() } as Record<string, string>)[k.toLowerCase()] ?? '');
}

const RESERVED = /^(con|prn|aux|nul|com\d|lpt\d)$/i;
/** Ordnername für Windows gültig machen */
export function clean(name: string): string {
  let n = name.replace(/[<>:"/\\|?*\u0000-\u001f]/g, '_').trim().replace(/[. ]+$/, '');
  if (n === '..' || n === '.') n = '_';
  if (RESERVED.test(n)) n = '_' + n;
  return n;
}

export interface Parsed { paths: string[]; errors: string[] }
/** Jede Zeile ein Ordner, Einrückung (Leerzeichen oder Tab) = Unterordner, "a/b" geht auch. Zeilen mit # sind Kommentare. */
export function parseTree(text: string, f: Fields): Parsed {
  const lines = text.split(/\r?\n/).map((l) => l.replace(/\s+$/, '')).filter((l) => l.trim() && !l.trim().startsWith('#'));
  const indents = lines.map((l) => (l.match(/^[\t ]*/)![0].replace(/\t/g, '  ')).length);
  const unit = Math.min(...indents.filter((i) => i > 0), Infinity);
  const stack: string[] = [];
  const out: string[] = [], errors: string[] = [];
  lines.forEach((l, i) => {
    let level = indents[i] && unit !== Infinity ? Math.round(indents[i] / unit) : 0;
    if (level > stack.length) { errors.push(`Zeile „${l.trim()}“ ist zu weit eingerückt`); level = stack.length; }
    stack.length = level;
    const parts = fill(l.trim(), f).split(/[\\/]+/).map(clean).filter(Boolean);
    if (!parts.length) return;
    for (const p of parts) {
      stack.push(p);
      const full = stack.join('/');
      if (!out.includes(full)) out.push(full);
    }
    // "a/b" in einer Zeile: Unterordner darunter gehören zum letzten Teil
  });
  return { paths: out, errors };
}

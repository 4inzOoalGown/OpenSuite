import type { Answer, Checked, Kind, Origin, PublicAnswer } from './api';

export type Lang = 'en' | 'de';
export const localeOf = (lang: Lang) => (lang === 'de' ? 'de-CH' : 'en-GB');

export function fmtNum(n: number, locale: string, min = 0, max = 2): string {
  return new Intl.NumberFormat(locale, { minimumFractionDigits: min, maximumFractionDigits: max }).format(n);
}

export function fmtPct(r: number | null | undefined, locale: string): string | null {
  if (r === null || r === undefined) return null;
  return new Intl.NumberFormat(locale, { style: 'percent', maximumFractionDigits: 0 }).format(r);
}

export function dayToDate(day: string): Date {
  const [y, m, d] = day.split('-').map(Number);
  return new Date(y, m - 1, d);
}

export function fmtDate(v: number | string, locale: string): string {
  const d = typeof v === 'string' ? dayToDate(v) : new Date(v);
  return new Intl.DateTimeFormat(locale, { day: '2-digit', month: '2-digit', year: 'numeric' }).format(d);
}

export function fmtDateTime(ms: number, locale: string): string {
  return new Intl.DateTimeFormat(locale, { day: '2-digit', month: '2-digit', year: 'numeric', hour: '2-digit', minute: '2-digit' }).format(new Date(ms));
}

export function fmtTime(ms: number, locale: string): string {
  return new Intl.DateTimeFormat(locale, { hour: '2-digit', minute: '2-digit', second: '2-digit' }).format(new Date(ms));
}

export function fmtSeconds(ms: number | null | undefined, locale: string): string | null {
  if (ms === null || ms === undefined) return null;
  return `${fmtNum(ms / 1000, locale, 1, 1)} s`;
}

export function fmtClock(ms: number): string {
  const s = Math.max(0, Math.ceil(ms / 1000));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const p = (n: number) => String(n).padStart(2, '0');
  return h ? `${h}:${p(m)}:${p(s % 60)}` : `${p(m)}:${p(s % 60)}`;
}

export function gradeDigits(step: number): number {
  return step === 0.5 ? 1 : 2;
}

export function fmtGrade(g: number, step: number, locale: string): string {
  return fmtNum(g, locale, gradeDigits(step), gradeDigits(step));
}

export function formulaText(points: number, max: number, raw: number, grade: number, step: number, locale: string): string {
  return `1 + 5 × ${fmtNum(points, locale)} / ${fmtNum(max, locale)} = ${fmtNum(raw, locale, 2, 2)} → ${fmtGrade(grade, step, locale)}`;
}

export const isAi = (o: Origin | null | undefined): o is { kind: 'ai'; model: string; date: string } => o?.kind === 'ai';

export function choiceLetter(i: number): string {
  return String.fromCharCode(65 + i);
}

export function shownOrder(n: number, order?: number[] | null): number[] {
  return order && order.length === n ? order : Array.from({ length: n }, (_, i) => i);
}

export function expectedText(r: Pick<Checked, 'answer' | 'expected'>, order?: number[] | null): string {
  const a = r.answer;
  if (a.type !== 'multiple') return r.expected;
  return shownOrder(a.choices.length, order).filter((i) => a.correct.includes(i)).map((i) => a.choices[i]).join('; ');
}

export function answerText(a: Answer, yes: string, no: string, locale: string): string {
  switch (a.type) {
    case 'single': return `${choiceLetter(a.correct)}: ${a.choices[a.correct] ?? ''}`;
    case 'multiple': return a.correct.map((c) => `${choiceLetter(c)}: ${a.choices[c] ?? ''}`).join('; ');
    case 'true_false': return a.correct ? yes : no;
    case 'numeric': {
      const u = a.unit ? ` ${a.unit}` : '';
      return a.tolerance > 0 ? `${fmtNum(a.value, locale, 0, 6)}${u} ± ${fmtNum(a.tolerance, locale, 0, 6)}${u}` : `${fmtNum(a.value, locale, 0, 6)}${u}`;
    }
    case 'text': return a.accepted.join(' / ');
  }
}

export function responseText(a: PublicAnswer, r: unknown, yes: string, no: string): string {
  if (r === null || r === undefined || r === '') return '';
  if (a.type === 'single' && typeof r === 'number') return `${choiceLetter(r)}: ${a.choices?.[r] ?? ''}`;
  if (a.type === 'multiple' && Array.isArray(r)) return (r as number[]).slice().sort((x, y) => x - y).map((c) => `${choiceLetter(c)}: ${a.choices?.[c] ?? ''}`).join('; ');
  if (a.type === 'true_false' && typeof r === 'boolean') return r ? yes : no;
  return String(r);
}

export function isAnswered(kind: Kind, r: unknown): boolean {
  if (r === null || r === undefined) return false;
  if (kind === 'multiple') return Array.isArray(r) && r.length > 0;
  if (kind === 'numeric' || kind === 'text') return typeof r === 'string' && r.trim() !== '';
  return true;
}

export type SortDir = 'asc' | 'desc';
export function sortBy<T>(rows: T[], key: (r: T) => string | number | null | undefined, dir: SortDir): T[] {
  const m = dir === 'asc' ? 1 : -1;
  return rows.slice().sort((a, b) => {
    const x = key(a);
    const y = key(b);
    if (x === y) return 0;
    if (x === null || x === undefined) return 1;
    if (y === null || y === undefined) return -1;
    if (typeof x === 'number' && typeof y === 'number') return (x - y) * m;
    return String(x).localeCompare(String(y), undefined, { numeric: true, sensitivity: 'base' }) * m;
  });
}

export function formatOf(name: string): 'json' | 'csv' | null {
  const n = name.toLowerCase();
  if (n.endsWith('.json')) return 'json';
  if (n.endsWith('.csv') || n.endsWith('.txt')) return 'csv';
  return null;
}

export function blankAnswer(kind: Kind): Answer {
  switch (kind) {
    case 'single': return { type: 'single', choices: ['', ''], correct: 0 };
    case 'multiple': return { type: 'multiple', choices: ['', '', ''], correct: [] };
    case 'true_false': return { type: 'true_false', correct: true };
    case 'numeric': return { type: 'numeric', value: 0, tolerance: 0, unit: '' };
    case 'text': return { type: 'text', accepted: [''], match: 'normalised' };
  }
}

export function convertAnswer(a: Answer, kind: Kind): Answer {
  if (a.type === kind) return a;
  const choices = 'choices' in a ? a.choices : null;
  if (kind === 'single' && choices) return { type: 'single', choices, correct: a.type === 'multiple' ? (a.correct[0] ?? 0) : 0 };
  if (kind === 'multiple' && choices) return { type: 'multiple', choices, correct: a.type === 'single' ? [a.correct] : [] };
  return blankAnswer(kind);
}

export function parseLocalNumber(s: string): number | null {
  let t = s.trim().replace(/['’\s  ]/g, '');
  if (t.includes(',') && !t.includes('.')) t = t.replace(',', '.');
  if (!/^[-+]?(\d+\.?\d*|\.\d+)(e[-+]?\d+)?$/i.test(t)) return null;
  const n = Number(t);
  return Number.isFinite(n) ? n : null;
}

const CORE_DE: [RegExp, string][] = [
  [/^subject is missing$/, 'Fach fehlt'],
  [/^topic is missing$/, 'Thema fehlt'],
  [/^prompt is missing$/, 'Fragetext fehlt'],
  [/^type is missing$/, 'Typ fehlt'],
  [/^correct is missing$/, 'Lösung (correct) fehlt'],
  [/^value is missing$/, 'Wert (value) fehlt'],
  [/^the entry is not an object$/, 'Der Eintrag ist kein Objekt'],
  [/^unknown type "(.*)" \(use .*\)$/, 'Unbekannter Typ «$1» (erlaubt: single, multiple, true_false, numeric, text)'],
  [/^choices: at least 2 are needed$/, 'choices: mindestens 2 Antworten nötig'],
  [/^at least 2 choices are needed$/, 'Mindestens 2 Antworten nötig'],
  [/^at most 10 choices are allowed$/, 'Höchstens 10 Antworten erlaubt'],
  [/^a choice is empty$/, 'Eine Antwort ist leer'],
  [/^choice "(.*)" appears twice$/, 'Antwort «$1» kommt doppelt vor'],
  [/^correct choice (\S+) does not exist \(there are (\d+) choices\)$/, 'Richtige Antwort $1 gibt es nicht (es gibt $2 Antworten)'],
  [/^correct choice (\S+) does not exist$/, 'Richtige Antwort $1 gibt es nicht'],
  [/^correct choice (\S+) is listed twice$/, 'Richtige Antwort $1 ist doppelt aufgeführt'],
  [/^at least one choice must be correct$/, 'Mindestens eine Antwort muss richtig sein'],
  [/^correct must be a choice number from 1 to (\d+), got (.*)$/, 'correct muss eine Antwortnummer von 1 bis $1 sein, erhalten: $2'],
  [/^correct must be true or false, got (.*)$/, 'correct muss true oder false sein, erhalten: $1'],
  [/^value is not a number: (.*)$/, 'Wert ist keine Zahl: $1'],
  [/^tolerance must be a number of 0 or more, got (.*)$/, 'Toleranz muss eine Zahl ab 0 sein, erhalten: $1'],
  [/^the tolerance must be 0 or more$/, 'Die Toleranz muss 0 oder grösser sein'],
  [/^the numeric answer is not a number$/, 'Die Zahlenantwort ist keine Zahl'],
  [/^accepted: at least one accepted answer is needed$/, 'accepted: mindestens eine akzeptierte Antwort nötig'],
  [/^at least one accepted answer is needed$/, 'Mindestens eine akzeptierte Antwort nötig'],
  [/^match must be exact or normalised, got "(.*)"$/, 'match muss exact oder normalised sein, erhalten: «$1»'],
  [/^points must be a number greater than 0 and at most 1000, got (.*)$/, 'Punkte müssen eine Zahl über 0 und höchstens 1000 sein, erhalten: $1'],
  [/^points must be greater than 0 and at most 1000$/, 'Punkte müssen über 0 und höchstens 1000 sein'],
  [/^AI-generated questions need the model \(ai_model\)$/, 'KI-erzeugte Fragen brauchen das Modell (ai_model)'],
  [/^AI-generated questions need the generation date as YYYY-MM-DD \(ai_date\), got "(.*)"$/, 'KI-erzeugte Fragen brauchen das Erzeugungsdatum als JJJJ-MM-TT (ai_date), erhalten: «$1»'],
  [/^keep_order must be true or false, got (.*)$/, 'keep_order muss true oder false sein, erhalten: $1'],
  [/^origin must be user, imported or ai, got "(.*)"$/, 'origin muss user, imported oder ai sein, erhalten: «$1»'],
  [/^the question text is empty$/, 'Der Fragetext ist leer'],
  [/^the question text is longer than 4000 characters$/, 'Der Fragetext ist länger als 4000 Zeichen'],
  [/^the (subject|topic) name is longer than 120 characters$/, 'Der Name ist länger als 120 Zeichen'],
  [/^the subject name is empty$/, 'Der Name des Fachs ist leer'],
  [/^the topic name is empty$/, 'Der Name des Themas ist leer'],
  [/^a subject named "(.*)" already exists$/, 'Ein Fach namens «$1» gibt es schon'],
  [/^a topic named "(.*)" already exists in this subject$/, 'Ein Thema namens «$1» gibt es in diesem Fach schon'],
  [/^the topic weight must be between 0 and 100$/, 'Die Gewichtung muss zwischen 0 und 100 liegen'],
  [/^unknown field "(.*)" ignored$/, 'Unbekanntes Feld «$1» ignoriert'],
  [/^(\d+) cell\(s\) beyond the header ignored$/, '$1 Zelle(n) ausserhalb der Kopfzeile ignoriert'],
  [/^the same question already exists in this topic; it will be skipped$/, 'Diese Frage gibt es in diesem Thema schon; sie wird übersprungen'],
  [/^the same question appears earlier in this file; it will be skipped$/, 'Diese Frage kommt weiter oben in der Datei schon vor; sie wird übersprungen'],
  [/^(\d+) of (\d+) rows have errors; nothing was imported$/, '$1 von $2 Zeilen haben Fehler; es wurde nichts importiert'],
  [/^there is nothing to import$/, 'Es gibt nichts zu importieren'],
  [/^the example set is already loaded$/, 'Der Beispielsatz ist schon geladen'],
  [/^there are no questions to export$/, 'Es gibt keine Fragen zum Exportieren'],
  [/^the file is not valid JSON: (.*)$/, 'Die Datei ist kein gültiges JSON: $1'],
  [/^the JSON has no "questions" list$/, 'Das JSON enthält keine Liste «questions»'],
  [/^the JSON must be a list of questions or an object with "questions"$/, 'Das JSON muss eine Liste von Fragen oder ein Objekt mit «questions» sein'],
  [/^unknown format "(.*)" \(expected openlearn-questions\)$/, 'Unbekanntes Format «$1» (erwartet: openlearn-questions)'],
  [/^unsupported version (\d+) \(this OpenLearn reads version 1\)$/, 'Version $1 wird nicht unterstützt (diese OpenLearn-Version liest Version 1)'],
  [/^the CSV header has no "(.*)" column \(needed: subject, topic, type, prompt\)$/, 'Die CSV-Kopfzeile hat keine Spalte «$1» (nötig: subject, topic, type, prompt)'],
  [/^no questions match these settings .*$/, 'Keine Fragen passen zu diesen Einstellungen (Fach, Herkunftsfilter und Gewichtungen prüfen)'],
  [/^the number of questions must be between 1 and (\d+)$/, 'Die Anzahl Fragen muss zwischen 1 und $1 liegen'],
  [/^the time limit must be between 1 and 600 minutes$/, 'Die Zeitbegrenzung muss zwischen 1 und 600 Minuten liegen'],
  [/^this exam was already submitted$/, 'Diese Prüfung wurde schon abgegeben'],
  [/^this exam was abandoned$/, 'Diese Prüfung wurde abgebrochen'],
  [/^the time limit of this exam is over; it can only be submitted$/, 'Die Zeit dieser Prüfung ist abgelaufen; sie kann nur noch abgegeben werden'],
  [/^cannot store the answer: (.*)$/, 'Die Antwort kann nicht gespeichert werden: $1'],
  [/^choose at least one topic$/, 'Wählen Sie mindestens ein Thema'],
  [/^the score factor must be between 0\.1 and 10$/, 'Der Punktefaktor muss zwischen 0,1 und 10 liegen'],
  [/^the score factor of topic "(.*)" must be between 0\.1 and 10$/, 'Der Punktefaktor des Themas «$1» muss zwischen 0,1 und 10 liegen'],
  [/^the image is larger than (\d+) MB$/, 'Das Bild ist grösser als $1 MB'],
  [/^the PDF is larger than (\d+) MB$/, 'Das PDF ist grösser als $1 MB'],
  [/^unsupported image format \(use PNG, JPEG, GIF or WebP\)$/, 'Bildformat nicht unterstützt (PNG, JPEG, GIF oder WebP verwenden)'],
  [/^a question can have at most (\d+) images$/, 'Eine Frage kann höchstens $1 Bilder haben'],
  [/^the file is not a PDF$/, 'Die Datei ist kein PDF'],
  [/^cannot read the PDF: (.*)$/, 'Das PDF kann nicht gelesen werden: $1'],
  [/^the PDF has no pages$/, 'Das PDF hat keine Seiten'],
  [/^the desired retention must be between 0\.7 and 0\.97$/, 'Die gewünschte Behaltensquote muss zwischen 0,7 und 0,97 liegen'],
  [/^the number of correct repetitions must be between 1 and 10$/, 'Die Anzahl richtiger Wiederholungen muss zwischen 1 und 10 liegen'],
  [/^Not saved yet$/, 'Noch nicht gespeichert'],
  [/^Only available in the desktop app$/, 'Nur in der Desktop-App verfügbar'],
];

export function translateCore(msg: string, lang: Lang): string {
  if (lang !== 'de') return msg;
  const parts = msg.split('; ');
  return parts.map((p) => {
    for (const [re, de] of CORE_DE) if (re.test(p)) return p.replace(re, de);
    return p;
  }).join('; ');
}

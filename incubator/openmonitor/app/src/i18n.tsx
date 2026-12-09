const en = {
  cpu: 'Processor', memory: 'Memory', disk: 'Disk', network: 'Network', sensors: 'Temperatures', gpu: 'Graphics',
  read: 'Read', write: 'Write', received: 'Received', sent: 'Sent', used: 'Used', swap: 'Swap', cores: 'Cores',
  interval: 'Refresh interval', pause: 'Pause', resume: 'Resume', exportCsv: 'Export CSV', settings: 'Settings',
  waiting: 'Waiting for the first samples…', unavailable: 'Unavailable', sensor: 'Sensor', value: 'Value',
  samples: '{n} samples', overhead: 'OpenMonitor: {cpu} CPU, {ms} ms per sample, {mb} MB', paused: 'Paused', history: 'last {s} s',
  saved: 'CSV saved', savedTo: 'Saved to {path}', downloaded: 'CSV downloaded', failed: 'Action failed',
  language: 'Language', theme: 'Theme', 'theme.system': 'Follow system', 'theme.light': 'Light', 'theme.dark': 'Dark', scale: 'Interface size', of: 'of {total}',
  noSensors: 'No temperature sensor is exposed to this user account.', noGpu: 'Graphics load is not read in this version; it needs vendor libraries such as NVML or D3DKMT.',
} as const;

export type Key = keyof typeof en;

const de: Record<Key, string> = {
  cpu: 'Prozessor', memory: 'Arbeitsspeicher', disk: 'Datenträger', network: 'Netzwerk', sensors: 'Temperaturen', gpu: 'Grafik',
  read: 'Lesen', write: 'Schreiben', received: 'Empfangen', sent: 'Gesendet', used: 'Belegt', swap: 'Auslagerung', cores: 'Kerne',
  interval: 'Aktualisierung', pause: 'Pausieren', resume: 'Fortsetzen', exportCsv: 'CSV exportieren', settings: 'Einstellungen',
  waiting: 'Warte auf die ersten Messwerte…', unavailable: 'Nicht verfügbar', sensor: 'Sensor', value: 'Wert',
  samples: '{n} Messwerte', overhead: 'OpenMonitor: {cpu} CPU, {ms} ms pro Messung, {mb} MB', paused: 'Pausiert', history: 'letzte {s} s',
  saved: 'CSV gespeichert', savedTo: 'Gespeichert unter {path}', downloaded: 'CSV heruntergeladen', failed: 'Aktion fehlgeschlagen',
  language: 'Sprache', theme: 'Darstellung', 'theme.system': 'Wie System', 'theme.light': 'Hell', 'theme.dark': 'Dunkel', scale: 'Grösse der Oberfläche', of: 'von {total}',
  noSensors: 'Für dieses Benutzerkonto ist kein Temperatursensor sichtbar.', noGpu: 'Die Grafikauslastung wird in dieser Version nicht gelesen; dafür sind Herstellerbibliotheken wie NVML oder D3DKMT nötig.',
};

export const dicts = { en, de };
export type Lang = keyof typeof dicts;

export function translate(lang: Lang, k: Key, v?: Record<string, string | number>): string {
  let s: string = dicts[lang][k] ?? en[k] ?? k;
  if (v) for (const [a, b] of Object.entries(v)) s = s.replaceAll(`{${a}}`, String(b));
  return s;
}

export const initialLang = (): Lang => {
  const saved = localStorage.getItem('openmonitor.lang');
  if (saved === 'de' || saved === 'en') return saved;
  return navigator.language.toLowerCase().startsWith('de') ? 'de' : 'en';
};

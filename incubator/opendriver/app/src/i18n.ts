const en = {
  app: 'OpenDriver',
  'menu.file': 'File', 'menu.view': 'View', 'menu.help': 'Help',
  refresh: 'Refresh', exportCsv: 'Export CSV…', exportJson: 'Export JSON…', export: 'Export…', openFixture: 'Open WMI fixture file…', about: 'About OpenDriver',
  'theme.system': 'Theme: follow system', 'theme.light': 'Theme: light', 'theme.dark': 'Theme: dark', 'lang.en': 'English', 'lang.de': 'Deutsch',
  data: 'Data', 'data.live': 'This computer', 'data.example': 'Synthetic Windows example (fixture)', 'data.fixture': 'Fixture file',
  search: 'Search devices, drivers, IDs and modules', searchShort: 'Search', allStatuses: 'All statuses', filterStatus: 'Filter by status',
  views: 'Views', classes: 'Device classes', noClass: '(no class)', allClasses: 'All classes',
  'view.all': 'All devices', 'view.problem': 'Problem devices', 'view.unsigned': 'Unsigned drivers', 'view.no_driver': 'No driver',
  'view.not_present': 'Not present', 'view.tainted': 'Tainted drivers', 'view.modules': 'Loaded modules',
  'status.problem': 'Problem', 'status.no_driver': 'No driver', 'status.not_present': 'Not present', 'status.ok': 'OK', 'status.unknown': 'Unknown',
  'flag.problem': 'Problem code', 'flag.unsigned': 'Unsigned', 'flag.no_driver': 'No driver', 'flag.not_present': 'Not present', 'flag.tainted': 'Tainted',
  colName: 'Device', colClass: 'Class', colStatus: 'Status', colDriver: 'Driver', colProvider: 'Provider', colModule: 'Module', colVersion: 'Version',
  colDate: 'Date', colBus: 'Bus', colSigned: 'Signed', colModName: 'Module', colSize: 'Size', colUsedBy: 'Used by', colDevices: 'Devices', colState: 'State',
  colTaint: 'Taint', colRefs: 'Refs',
  yes: 'Yes', no: 'No', builtin: 'built into the kernel', loadable: 'loadable module', notReported: 'not reported by the source', none: 'none',
  devices: 'Devices', modules: 'Modules', details: 'Details', properties: 'Properties', problem: 'Problem', problemCode: 'Code {c}',
  hardwareIds: 'Hardware IDs', flags: 'Flags', usedBy: 'Used by', taintMeaning: 'Taint flags', devicesUsing: 'Devices bound to this module',
  'p.id': 'Device ID', 'p.class': 'Class', 'p.class_reported': 'Class as reported', 'p.bus': 'Bus', 'p.manufacturer': 'Manufacturer', 'p.driver': 'Driver / service', 'p.provider': 'Driver provider',
  'p.version': 'Driver version', 'p.date': 'Driver date', 'p.inf': 'INF file', 'p.signer': 'Signer', 'p.signed': 'Signed', 'p.module': 'Kernel module',
  'p.builtin': 'Module type', 'p.modalias': 'Modalias', 'p.path': 'Device path', 'p.taint': 'Taint', 'p.status_text': 'Status reported',
  'p.size': 'Size', 'p.refcount': 'Reference count', 'p.state': 'State', 'p.srcversion': 'Source version', 'p.modversion': 'Module version', 'p.devices': 'Bound devices',
  selectRow: 'Select a device or module to see its driver details.', noMatches: 'Nothing matches the filter.', noDevices: 'No devices.',
  noModules: 'No loaded modules were read.', fixtureTag: 'Fixture', readOnly: 'Read-only', showExample: 'Show synthetic Windows example',
  backToLive: 'Back to this computer', loading: 'Reading devices and drivers…', failed: 'Action failed', refreshed: 'Inventory read', exported: 'Inventory written',
  readErrors: '{n} read errors', sbPlatform: 'Platform: {p}', sbOrigin: 'Data: {o}', sbRead: 'Read at {t}',
  sbCount: '{n} devices · {p} problems · {u} unsigned · {m} modules', 'origin.live': 'this computer', 'origin.fixture': 'fixture (synthetic)',
  'platform.windows': 'Windows', 'platform.linux': 'Linux', 'platform.none': 'none', source: 'Source',
  exportTitle: 'Export inventory', format: 'Format', file: 'File', browse: 'Browse…', save: 'Save', cancel: 'Cancel', close: 'Close',
  exportHint: 'CSV contains one row per device. JSON contains devices, loaded modules and read errors. Nothing is changed on this computer.',
  exportedTo: 'Written to', bytes: '{n} bytes', copyName: 'Copy name', copyId: 'Copy device ID', copyHwid: 'Copy first hardware ID', copyDriver: 'Copy driver name', copied: 'Copied',
  aboutText: 'OpenDriver {v} lists devices with their drivers: on Windows from WMI (Win32_PnPEntity and Win32_PnPSignedDriver), on Linux from /sys and /proc/modules. Problem codes are explained and unsigned drivers are marked.',
  aboutNone: 'OpenDriver does not install, update, replace or download drivers. It only reads and changes nothing on this computer.',
  desktopOnly: 'Only available in the desktop app',
} as const;

export type Key = keyof typeof en;

const de: Record<Key, string> = {
  app: 'OpenDriver',
  'menu.file': 'Datei', 'menu.view': 'Ansicht', 'menu.help': 'Hilfe',
  refresh: 'Aktualisieren', exportCsv: 'CSV exportieren…', exportJson: 'JSON exportieren…', export: 'Exportieren…', openFixture: 'WMI-Fixture-Datei öffnen…', about: 'Über OpenDriver',
  'theme.system': 'Darstellung: wie System', 'theme.light': 'Darstellung: hell', 'theme.dark': 'Darstellung: dunkel', 'lang.en': 'English', 'lang.de': 'Deutsch',
  data: 'Daten', 'data.live': 'Dieser Computer', 'data.example': 'Synthetisches Windows-Beispiel (Fixture)', 'data.fixture': 'Fixture-Datei',
  search: 'Geräte, Treiber, IDs und Module suchen', searchShort: 'Suchen', allStatuses: 'Alle Zustände', filterStatus: 'Nach Zustand filtern',
  views: 'Ansichten', classes: 'Geräteklassen', noClass: '(ohne Klasse)', allClasses: 'Alle Klassen',
  'view.all': 'Alle Geräte', 'view.problem': 'Geräte mit Problem', 'view.unsigned': 'Unsignierte Treiber', 'view.no_driver': 'Ohne Treiber',
  'view.not_present': 'Nicht angeschlossen', 'view.tainted': 'Markierte Treiber', 'view.modules': 'Geladene Module',
  'status.problem': 'Problem', 'status.no_driver': 'Ohne Treiber', 'status.not_present': 'Nicht angeschlossen', 'status.ok': 'OK', 'status.unknown': 'Unbekannt',
  'flag.problem': 'Problemcode', 'flag.unsigned': 'Unsigniert', 'flag.no_driver': 'Ohne Treiber', 'flag.not_present': 'Nicht angeschlossen', 'flag.tainted': 'Markiert (taint)',
  colName: 'Gerät', colClass: 'Klasse', colStatus: 'Zustand', colDriver: 'Treiber', colProvider: 'Anbieter', colModule: 'Modul', colVersion: 'Version',
  colDate: 'Datum', colBus: 'Bus', colSigned: 'Signiert', colModName: 'Modul', colSize: 'Grösse', colUsedBy: 'Verwendet von', colDevices: 'Geräte', colState: 'Zustand',
  colTaint: 'Taint', colRefs: 'Ref.',
  yes: 'Ja', no: 'Nein', builtin: 'fest im Kernel', loadable: 'ladbares Modul', notReported: 'von der Quelle nicht gemeldet', none: 'keine',
  devices: 'Geräte', modules: 'Module', details: 'Details', properties: 'Eigenschaften', problem: 'Problem', problemCode: 'Code {c}',
  hardwareIds: 'Hardware-IDs', flags: 'Markierungen', usedBy: 'Verwendet von', taintMeaning: 'Taint-Markierungen', devicesUsing: 'An dieses Modul gebundene Geräte',
  'p.id': 'Geräte-ID', 'p.class': 'Klasse', 'p.class_reported': 'Klasse wie gemeldet', 'p.bus': 'Bus', 'p.manufacturer': 'Hersteller', 'p.driver': 'Treiber / Dienst', 'p.provider': 'Treiberanbieter',
  'p.version': 'Treiberversion', 'p.date': 'Treiberdatum', 'p.inf': 'INF-Datei', 'p.signer': 'Signiert von', 'p.signed': 'Signiert', 'p.module': 'Kernelmodul',
  'p.builtin': 'Modulart', 'p.modalias': 'Modalias', 'p.path': 'Gerätepfad', 'p.taint': 'Taint', 'p.status_text': 'Gemeldeter Zustand',
  'p.size': 'Grösse', 'p.refcount': 'Referenzzähler', 'p.state': 'Zustand', 'p.srcversion': 'Quellversion', 'p.modversion': 'Modulversion', 'p.devices': 'Gebundene Geräte',
  selectRow: 'Wählen Sie ein Gerät oder Modul, um die Treiberdetails zu sehen.', noMatches: 'Nichts entspricht dem Filter.', noDevices: 'Keine Geräte.',
  noModules: 'Es wurden keine geladenen Module gelesen.', fixtureTag: 'Fixture', readOnly: 'Nur lesen', showExample: 'Synthetisches Windows-Beispiel zeigen',
  backToLive: 'Zurück zu diesem Computer', loading: 'Geräte und Treiber werden gelesen…', failed: 'Aktion fehlgeschlagen', refreshed: 'Inventar gelesen', exported: 'Inventar geschrieben',
  readErrors: '{n} Lesefehler', sbPlatform: 'Plattform: {p}', sbOrigin: 'Daten: {o}', sbRead: 'Gelesen am {t}',
  sbCount: '{n} Geräte · {p} Probleme · {u} unsigniert · {m} Module', 'origin.live': 'dieser Computer', 'origin.fixture': 'Fixture (synthetisch)',
  'platform.windows': 'Windows', 'platform.linux': 'Linux', 'platform.none': 'keine', source: 'Quelle',
  exportTitle: 'Inventar exportieren', format: 'Format', file: 'Datei', browse: 'Durchsuchen…', save: 'Speichern', cancel: 'Abbrechen', close: 'Schliessen',
  exportHint: 'CSV enthält eine Zeile pro Gerät. JSON enthält Geräte, geladene Module und Lesefehler. Auf diesem Computer wird nichts geändert.',
  exportedTo: 'Geschrieben nach', bytes: '{n} Byte', copyName: 'Name kopieren', copyId: 'Geräte-ID kopieren', copyHwid: 'Erste Hardware-ID kopieren', copyDriver: 'Treibername kopieren', copied: 'Kopiert',
  aboutText: 'OpenDriver {v} listet Geräte mit ihren Treibern: unter Windows aus WMI (Win32_PnPEntity und Win32_PnPSignedDriver), unter Linux aus /sys und /proc/modules. Problemcodes werden erklärt, unsignierte Treiber markiert.',
  aboutNone: 'OpenDriver installiert, aktualisiert, ersetzt und lädt keine Treiber herunter. Es liest nur und ändert nichts auf diesem Computer.',
  desktopOnly: 'Nur in der Desktop-App verfügbar',
};

export const dicts = { en, de };
export type Lang = keyof typeof dicts;

export function translate(lang: Lang, k: Key, v?: Record<string, string | number>): string {
  let s: string = dicts[lang][k] ?? en[k] ?? k;
  if (v) for (const [a, b] of Object.entries(v)) s = s.replaceAll(`{${a}}`, String(b));
  return s;
}

export const initialLang = (): Lang => {
  const saved = localStorage.getItem('opendriver.lang');
  if (saved === 'de' || saved === 'en') return saved;
  return navigator.language.toLowerCase().startsWith('de') ? 'de' : 'en';
};

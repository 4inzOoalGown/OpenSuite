const en = {
  app: 'OpenPrivacy',
  'menu.file': 'File', 'menu.view': 'View', 'menu.help': 'Help',
  refresh: 'Refresh', exportJson: 'Export JSON…', exportHtml: 'Export HTML…', export: 'Export…', openFixture: 'Open fixture file…', about: 'About OpenPrivacy',
  'theme.system': 'Theme: follow system', 'theme.light': 'Theme: light', 'theme.dark': 'Theme: dark', 'lang.en': 'English', 'lang.de': 'Deutsch',
  data: 'Data', 'data.live': 'This computer', 'data.example': 'Synthetic Windows example (fixture)', 'data.fixture': 'Fixture file',
  search: 'Search settings, paths and values', searchShort: 'Search', allStates: 'All states', filterState: 'Filter by state',
  'cat.all': 'All items', 'cat.diagnostics': 'Diagnostic data', 'cat.advertising': 'Advertising and tips', 'cat.permissions': 'App permissions',
  'cat.activity': 'Activity history', 'cat.startup': 'Startup', 'cat.tasks': 'Scheduled tasks', 'cat.defaults': 'Default apps', categories: 'Categories',
  'state.on': 'On', 'state.off': 'Off', 'state.limited': 'Limited', 'state.not_set': 'Not set', 'state.info': 'Info', 'state.unavailable': 'Unavailable',
  'entry.allow': 'Allowed', 'entry.deny': 'Denied', 'entry.enabled': 'Enabled', 'entry.disabled': 'Disabled', 'entry.unknown': 'Unknown', 'entry.listed': 'Listed',
  'read.read': 'Read', 'read.missing': 'Not present', 'read.denied': 'Access denied', 'read.error': 'Error',
  colSetting: 'Setting', colState: 'State', colValue: 'Value', colSource: 'Read from', colName: 'Name', colLastUsed: 'Last used', colDetail: 'Detail',
  colLocation: 'Location', colRaw: 'Raw value', colStatus: 'Read', items: 'Items',
  details: 'Details', meaning: 'What it means', change: 'How to change it', changeWin: 'How to change it in Windows Settings', sources: 'Where it was read', note: 'Note',
  entries: 'Entries', entriesOf: '{n} entries of «{item}»', noEntries: 'This item has no entries.', filterEntries: 'Filter entries',
  selectItem: 'Select an item to see where it was read and what it means.', noMatches: 'No item matches the filter.', noItems: 'No items.',
  linuxTag: 'Linux', fixtureTag: 'Fixture', readOnly: 'Changes only with approval', showExample: 'Show synthetic Windows example', backToLive: 'Back to this computer',
  loading: 'Reading settings…', failed: 'Action failed', refreshed: 'Inventory read', exported: 'Report written',
  sbPlatform: 'Platform: {p}', sbOrigin: 'Data: {o}', sbRead: 'Read at {t}', sbCount: '{n} items · {e} entries', 'origin.live': 'this computer', 'origin.fixture': 'fixture (synthetic)',
  'platform.windows': 'Windows', 'platform.linux': 'Linux', 'platform.none': 'none',
  exportTitle: 'Export report', format: 'Format', file: 'File', browse: 'Browse…', save: 'Save', cancel: 'Cancel', close: 'Close',
  exportHint: 'The report contains the same inventory as the window, including registry paths and raw values. Nothing is changed on this computer.',
  exportedTo: 'Written to', bytes: '{n} bytes', copyValue: 'Copy value', copyLocation: 'Copy location', copied: 'Copied',
  aboutText: 'OpenPrivacy {v} lists privacy-related Windows settings with the registry path or API they were read from, the raw value, what it means and where to change it in Windows Settings.',
  aboutNone: 'OpenPrivacy changes only the per-user preferences marked «Change», each after you approve the exact registry write; the original value is recorded and can be restored. No machine-wide (HKLM) writes, no service or task changes, no administrator rights. It is not a security hardening tool; antivirus, firewall, Windows Update and other protections are never touched.',
  desktopOnly: 'Only available in the desktop app',
  'cat.general': 'General and speech', 'origin.simulated': 'simulated registry (test mode)', simulatedTag: 'Simulated registry (test mode)',
  changeBtn: 'Change…', changeSection: 'Change this preference', changeHint: 'Per-user preference. OpenPrivacy first shows the exact registry write and records the original value so you can restore it.',
  changeTitle: 'Change «{s}»', planLoading: 'Reading the current value and policies…', regValue: 'Registry value', current: 'Current', proposed: 'Proposed',
  write: 'Exact registry write', policy: 'Policy', planId: 'Plan', docs: 'Microsoft documentation',
  perUser: 'This is a per-user preference, not a security hardening tool. Some apps may need to be restarted before they notice the change.',
  journalNote: 'Before writing, the original value is recorded in the change journal: {p}', approveCheck: 'I approve exactly this registry write', applyBtn: 'Apply this change',
  journal: 'Change journal', journalMenu: 'Change journal…', colTime: 'Time', colChange: 'Change', colVerified: 'Verified', yes: 'Yes', no: 'No',
  'js.pending': 'Pending', 'js.applied': 'Applied', 'js.write_failed': 'Write failed', 'js.verify_failed': 'Verification failed', 'js.restore_pending': 'Restore pending', 'js.restored': 'Restored', 'js.restore_failed': 'Restore failed',
  journalEmpty: 'No changes recorded yet.', original: 'Original value', written: 'Written', readback: 'Read back', restoreInfo: 'Restore', restoreBtn: 'Restore original…',
  restoreConfirm: 'Restore exactly this:', restoreSet: 'Set {v} = {d}', restoreDelete: 'Delete the value {v} (it did not exist before the change)', restoreDo: 'Restore',
  forceCheck: 'Overwrite the value that was changed by someone else', restoreAnyway: 'Restore anyway', changedToast: 'Setting changed and verified', restoredToast: 'Original value restored',
  journalEntry: 'Journal entry {id}', sbJournal: 'Journal: {n}', managedTag: 'Managed', journalFile: 'Journal file', forced: 'confirmed overwrite',
} as const;

export type Key = keyof typeof en;

const de: Record<Key, string> = {
  app: 'OpenPrivacy',
  'menu.file': 'Datei', 'menu.view': 'Ansicht', 'menu.help': 'Hilfe',
  refresh: 'Aktualisieren', exportJson: 'JSON exportieren…', exportHtml: 'HTML exportieren…', export: 'Exportieren…', openFixture: 'Fixture-Datei öffnen…', about: 'Über OpenPrivacy',
  'theme.system': 'Darstellung: wie System', 'theme.light': 'Darstellung: hell', 'theme.dark': 'Darstellung: dunkel', 'lang.en': 'English', 'lang.de': 'Deutsch',
  data: 'Daten', 'data.live': 'Dieser Computer', 'data.example': 'Synthetisches Windows-Beispiel (Fixture)', 'data.fixture': 'Fixture-Datei',
  search: 'Einstellungen, Pfade und Werte suchen', searchShort: 'Suchen', allStates: 'Alle Zustände', filterState: 'Nach Zustand filtern',
  'cat.all': 'Alle Einträge', 'cat.diagnostics': 'Diagnosedaten', 'cat.advertising': 'Werbung und Tipps', 'cat.permissions': 'App-Berechtigungen',
  'cat.activity': 'Aktivitätsverlauf', 'cat.startup': 'Autostart', 'cat.tasks': 'Geplante Aufgaben', 'cat.defaults': 'Standard-Apps', categories: 'Kategorien',
  'state.on': 'Ein', 'state.off': 'Aus', 'state.limited': 'Eingeschränkt', 'state.not_set': 'Nicht gesetzt', 'state.info': 'Info', 'state.unavailable': 'Nicht verfügbar',
  'entry.allow': 'Erlaubt', 'entry.deny': 'Verweigert', 'entry.enabled': 'Aktiviert', 'entry.disabled': 'Deaktiviert', 'entry.unknown': 'Unbekannt', 'entry.listed': 'Aufgeführt',
  'read.read': 'Gelesen', 'read.missing': 'Nicht vorhanden', 'read.denied': 'Zugriff verweigert', 'read.error': 'Fehler',
  colSetting: 'Einstellung', colState: 'Zustand', colValue: 'Wert', colSource: 'Gelesen aus', colName: 'Name', colLastUsed: 'Zuletzt verwendet', colDetail: 'Detail',
  colLocation: 'Ort', colRaw: 'Rohwert', colStatus: 'Lesen', items: 'Einträge',
  details: 'Details', meaning: 'Bedeutung', change: 'So ändern Sie es', changeWin: 'So ändern Sie es in den Windows-Einstellungen', sources: 'Wo es gelesen wurde', note: 'Hinweis',
  entries: 'Unterpunkte', entriesOf: '{n} Unterpunkte von «{item}»', noEntries: 'Dieser Eintrag hat keine Unterpunkte.', filterEntries: 'Unterpunkte filtern',
  selectItem: 'Wählen Sie einen Eintrag, um zu sehen, wo er gelesen wurde und was er bedeutet.', noMatches: 'Kein Eintrag entspricht dem Filter.', noItems: 'Keine Einträge.',
  linuxTag: 'Linux', fixtureTag: 'Fixture', readOnly: 'Änderungen nur mit Bestätigung', showExample: 'Synthetisches Windows-Beispiel zeigen', backToLive: 'Zurück zu diesem Computer',
  loading: 'Einstellungen werden gelesen…', failed: 'Aktion fehlgeschlagen', refreshed: 'Inventar gelesen', exported: 'Bericht geschrieben',
  sbPlatform: 'Plattform: {p}', sbOrigin: 'Daten: {o}', sbRead: 'Gelesen am {t}', sbCount: '{n} Einträge · {e} Unterpunkte', 'origin.live': 'dieser Computer', 'origin.fixture': 'Fixture (synthetisch)',
  'platform.windows': 'Windows', 'platform.linux': 'Linux', 'platform.none': 'keine',
  exportTitle: 'Bericht exportieren', format: 'Format', file: 'Datei', browse: 'Durchsuchen…', save: 'Speichern', cancel: 'Abbrechen', close: 'Schliessen',
  exportHint: 'Der Bericht enthält dasselbe Inventar wie das Fenster, mit Registrierungspfaden und Rohwerten. Auf diesem Computer wird nichts geändert.',
  exportedTo: 'Geschrieben nach', bytes: '{n} Byte', copyValue: 'Wert kopieren', copyLocation: 'Ort kopieren', copied: 'Kopiert',
  aboutText: 'OpenPrivacy {v} listet datenschutzrelevante Windows-Einstellungen mit dem Registrierungspfad oder der Schnittstelle, aus der sie gelesen wurden, dem Rohwert, der Bedeutung und dem Ort in den Windows-Einstellungen, an dem man sie ändert.',
  aboutNone: 'OpenPrivacy ändert nur die benutzerbezogenen Einstellungen mit «Ändern», jeweils erst nachdem Sie den genauen Registrierungseintrag bestätigt haben; der ursprüngliche Wert wird aufgezeichnet und lässt sich wiederherstellen. Keine geräteweiten Schreibzugriffe (HKLM), keine Änderungen an Diensten oder Aufgaben, keine Administratorrechte. Es ist kein Werkzeug zur Sicherheitshärtung; Virenschutz, Firewall, Windows Update und andere Schutzfunktionen werden nie angetastet.',
  desktopOnly: 'Nur in der Desktop-App verfügbar',
  'cat.general': 'Allgemein und Spracherkennung', 'origin.simulated': 'simulierte Registrierung (Testmodus)', simulatedTag: 'Simulierte Registrierung (Testmodus)',
  changeBtn: 'Ändern…', changeSection: 'Diese Einstellung ändern', changeHint: 'Benutzerbezogene Einstellung. OpenPrivacy zeigt zuerst den genauen Registrierungseintrag und zeichnet den ursprünglichen Wert auf, damit Sie ihn wiederherstellen können.',
  changeTitle: '«{s}» ändern', planLoading: 'Aktueller Wert und Richtlinien werden gelesen…', regValue: 'Registrierungswert', current: 'Aktuell', proposed: 'Vorgeschlagen',
  write: 'Genauer Registrierungseintrag', policy: 'Richtlinie', planId: 'Plan', docs: 'Microsoft-Dokumentation',
  perUser: 'Dies ist eine benutzerbezogene Einstellung, kein Werkzeug zur Sicherheitshärtung. Manche Apps müssen neu gestartet werden, bevor sie die Änderung bemerken.',
  journalNote: 'Vor dem Schreiben wird der ursprüngliche Wert im Änderungsjournal aufgezeichnet: {p}', approveCheck: 'Ich bestätige genau diesen Registrierungseintrag', applyBtn: 'Diese Änderung ausführen',
  journal: 'Änderungsjournal', journalMenu: 'Änderungsjournal…', colTime: 'Zeit', colChange: 'Änderung', colVerified: 'Geprüft', yes: 'Ja', no: 'Nein',
  'js.pending': 'Ausstehend', 'js.applied': 'Ausgeführt', 'js.write_failed': 'Schreiben fehlgeschlagen', 'js.verify_failed': 'Prüfung fehlgeschlagen', 'js.restore_pending': 'Wiederherstellung ausstehend', 'js.restored': 'Wiederhergestellt', 'js.restore_failed': 'Wiederherstellung fehlgeschlagen',
  journalEmpty: 'Noch keine Änderungen aufgezeichnet.', original: 'Ursprünglicher Wert', written: 'Geschrieben', readback: 'Zurückgelesen', restoreInfo: 'Wiederherstellung', restoreBtn: 'Original wiederherstellen…',
  restoreConfirm: 'Genau dies wiederherstellen:', restoreSet: 'Setzen: {v} = {d}', restoreDelete: 'Wert {v} löschen (er existierte vor der Änderung nicht)', restoreDo: 'Wiederherstellen',
  forceCheck: 'Den von anderer Seite geänderten Wert überschreiben', restoreAnyway: 'Trotzdem wiederherstellen', changedToast: 'Einstellung geändert und geprüft', restoredToast: 'Ursprünglicher Wert wiederhergestellt',
  journalEntry: 'Journaleintrag {id}', sbJournal: 'Journal: {n}', managedTag: 'Verwaltet', journalFile: 'Journaldatei', forced: 'Überschreiben bestätigt',
};

export const dicts = { en, de };
export type Lang = keyof typeof dicts;

export function translate(lang: Lang, k: Key, v?: Record<string, string | number>): string {
  let s: string = dicts[lang][k] ?? en[k] ?? k;
  if (v) for (const [a, b] of Object.entries(v)) s = s.replaceAll(`{${a}}`, String(b));
  return s;
}

export const initialLang = (): Lang => {
  const saved = localStorage.getItem('openprivacy.lang');
  if (saved === 'de' || saved === 'en') return saved;
  return navigator.language.toLowerCase().startsWith('de') ? 'de' : 'en';
};

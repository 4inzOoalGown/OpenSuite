const en = {
  analyse: 'Analyse', stop: 'Stop', analysing: 'Analysing ({phase}): {n} entries', toQuarantine: 'Move to quarantine', settings: 'Settings',
  scope: 'What to analyse', tempLocs: 'Temporary folders', cacheLocs: 'Cache folders', largeFolders: 'Search for large files in', dupeFolders: 'Search for duplicates in',
  exclusions: 'Exclusions', excludeHint: 'A name such as *.iso or a full path', add: 'Add', remove: 'Remove', folderPath: 'Folder path', browse: 'Browse…',
  olderThan: 'Unused for at least', days: 'days', largeMin: 'Large from', dupeMin: 'Duplicates from', defaults: 'Restore defaults',
  all: 'All findings', 'cat.temp': 'Temporary files', 'cat.cache': 'Caches', 'cat.large': 'Large files', 'cat.duplicate': 'Duplicates', quarantine: 'Quarantine', history: 'History',
  'desc.temp': 'Entries in temporary folders that were not changed recently. Programs recreate them when needed.',
  'desc.cache': 'Application caches. Programs rebuild them, which can make the next start slower.',
  'desc.large': 'Large files in the folders you chose. These are personal data: OpenClean never selects them for you.',
  'desc.duplicate': 'Files with identical content, compared by SHA-256. At least one copy of each group always stays.',
  name: 'Name', location: 'Location', size: 'Size', files: 'Files', modified: 'Modified', category: 'Category', notes: 'Notes',
  groupOf: 'group {g}', docs: 'personal files: {n}', folderItem: 'folder',
  selected: '{n} selected · {size}', savings: 'Estimated savings {size}', selectRecommended: 'Select recommended', selectNone: 'Select none', keepOldest: 'Select copies, keep oldest',
  noAnalysis: 'No analysis yet', noAnalysisHint: 'Choose what to analyse on the left, then start the analysis. Analysing reads file names, sizes and, for duplicates, file contents. Nothing is changed.',
  nothing: 'Nothing found in this category', nothingHint: 'Add folders on the left or lower the thresholds.',
  'confirm.clean.title': 'Move the selected items to the quarantine?',
  'confirm.clean.body': 'Selected: {n} items, {size}. They are moved into the OpenClean quarantine. Nothing is deleted: you can restore every item until you empty the quarantine.',
  'confirm.clean.docs': 'Personal files such as documents, pictures, media or keys: {n}. Check them before you continue.',
  'confirm.clean.large': 'Large files selected: {n}. They are personal data; only move them if you no longer need them.',
  wholeGroup: 'Every copy of a duplicate group is selected. Keep at least one copy.',
  cleanSpace: 'Same volume: {same} (no space is freed until the batch is deleted). Copied from other volumes: {other}. Space recovered when the batch is deleted: about {later}.',
  'confirm.clean.space': 'Moving within the same volume does not free space yet. Space is recovered only when you delete a batch permanently; hard-linked files free no space.',
  'confirm.clean.appData': 'Application data with unknown purpose: {n}. The application may need it or rebuild it slowly. Select it only if you know the application.',
  kind: 'Kind', preselect: 'Preselected', yes: 'yes', no: 'no',
  'kind.os-temp': 'Temporary file of the system', 'kind.known-cache': 'Known cache (rebuilt automatically)', 'kind.app-data': 'Application data', 'kind.user-files': 'Your files',
  'kind.app-data.hint': 'This folder belongs to an application OpenClean does not know. It may hold settings, sessions or downloads, not only cache data. It is never preselected.',
  links: 'hard links: {n}', linksHint: 'This file has more than one name (hard link). Removing this name frees no space while the other names exist.',
  reclaimLater: 'Freed on deletion', reclaimHint: 'Space recovered when the batch is deleted permanently (hard-linked files excluded). Moving into the quarantine on the same volume frees nothing yet.',
  attention: 'needs attention: {n}',
  purgedUnknown: 'Estimated space recovered: {est}. Free space could not be measured.', purgedMeasured: 'Estimated: {est}. Free space on the data volume grew by {freed} (other programs can change this number).',
  recovered: 'An interrupted operation was completed or undone', recoveredText: 'Completed: {done}, undone: {back}, needs attention: {att}.',
  cleanDone: 'Moved to the quarantine: {n} ({size})', cleanSkipped: 'Skipped because they changed or are protected: {n}', cleanStopped: 'Stopped; items moved so far stay in the quarantine',
  restore: 'Restore', purge: 'Delete permanently', 'confirm.purge.title': 'Delete this batch permanently?', 'confirm.purge.body': 'Items: {n} ({size}). They are deleted from the quarantine. This cannot be undone.',
  restored: 'Restored: {n}', restoreFailed: 'Not restored: {n}', purged: '{size} deleted permanently',
  noBatches: 'The quarantine is empty', noBatchesHint: 'Items you clean are kept here until you restore them or delete them permanently.', noHistory: 'Nothing has been cleaned yet',
  batch: 'Batch', items: 'Items', created: 'Moved', action: 'Action', 'action.clean': 'Moved to quarantine', 'action.restore': 'Restored', 'action.purge': 'Deleted permanently', failed: 'Skipped', when: 'When',
  path: 'Path', sha256: 'SHA-256', copies: 'Copies', details: 'Details', selectItem: 'Select an item to see its details',
  protectedNote: 'Never listed: system folders, credentials, key stores and browser profiles.', registryNote: 'OpenClean does not touch the Windows registry.',
  skipped: 'Skipped: {p} protected, {u} unreadable', analysedIn: 'Analysed {d} in {ms} ms', reveal: 'Open containing folder', copyPath: 'Copy path', copied: 'Copied to clipboard',
  language: 'Language', theme: 'Theme', 'theme.system': 'Follow system', 'theme.light': 'Light', 'theme.dark': 'Dark', scale: 'Interface size',
  dataFolder: 'Quarantine location', desktopOnly: 'Only available in the desktop app', failed2: 'Action failed', cancel: 'Cancel', analysisStopped: 'Analysis stopped', include: 'Include',
  qUsage: 'Quarantine: {items} items in {batches} batches, {size}', qSpace: 'Free on the quarantine volume: {free} · Limit: {limit} · Free-space margin: {margin}',
  noLimit: 'none', freeUnknown: 'unavailable (could not be measured)', qStatus: 'Quarantine {size} · {free} free', qChange: 'Change limits…',
  qLimit: 'Quarantine limit', qLimitHint: 'In GB. Leave empty for no limit.', qMargin: 'Free-space margin', qMarginHint: 'In MB. This much stays free on the quarantine volume when items are copied from another volume.',
  qRule: 'A move is refused when the quarantine would grow beyond the limit, or when copying from another volume would leave less free space than the margin.',
  qAfter: 'Quarantine after this move: {after} (limit {limit}). Free on the quarantine volume: {free}.', qOver: 'This is more than the quarantine limit of {limit}. Restore or delete older batches, or raise the limit in the settings.',
  qInvalid: 'Enter a number of zero or more', saved: 'Settings saved',
  intTitle: 'A restore was interrupted', intText: 'Batch from {when}: {done} items are back at their places, {left} are still in the quarantine. Resume the restore, or undo it to move the restored items back into the quarantine.',
  resume: 'Resume restore', undoRestore: 'Undo restore', rolledBack: 'Moved back into the quarantine: {n}', rollbackLeft: 'Left in place: {n}',
  verify: 'Verify', verifyOk: 'All {n} items match their record', verifyBad: 'Changed in the quarantine: {n}', verifyNone: 'Without a record to compare: {n}',
  'confirm.purge.changed.title': 'Items in this batch changed in the quarantine', 'confirm.purge.changed.body': '{text} Delete the batch anyway?', purgeAnyway: 'Delete anyway',
  netWarn: 'Items on a network or user-space file system: {n} ({kinds}). There, file identity, atomic renames and locks are not reliable, so the safety checks are weaker.', netConfirm: 'Move them anyway',
  'action.recover': 'Interrupted operation finished', 'action.rollback': 'Restore undone',
  disk: 'Disk usage', diskHint: 'Shows what takes up space. This view only measures: nothing can be selected, moved or deleted here. That is why it also measures system folders.',
  diskFolder: 'Folder or drive to measure', diskMeasure: 'Measure', diskMeasuring: 'Measuring: {n} files, {size}', diskStart: 'Measuring…', diskStopped: 'Measuring stopped',
  diskNone: 'Nothing measured yet', diskNoneHint: 'Enter a folder or a drive above and choose Measure. Only names, sizes and dates are read, never file contents.',
  diskSum: '{size} in {files} files and {folders} folders', diskWhen: 'Measured {d} in {ms} ms',
  diskSizes: 'Sizes are file sizes, as everywhere in OpenClean, not the space occupied on the drive. Files with several names (hard links) count once.',
  diskLevels: 'Folders', diskLargest: 'Largest files', diskTypes: 'File types', diskPath: 'Path in the measured folder', diskShare: 'Share', diskType: 'File type',
  'type.pictures': 'Pictures', 'type.videos': 'Videos', 'type.music': 'Music', 'type.documents': 'Documents', 'type.archives': 'Archives', 'type.programs': 'Programs', 'type.other': 'Other',
  diskLarge: 'Look for large files here', diskLargeNo: 'The analysis leaves out protected locations such as system folders and credentials',
  diskPrefilled: 'Added under “Search for large files in”', diskPrefilledText: '{path}. Nothing is selected. Choose Analyse when you are ready.', diskPrefilledHas: 'Already listed under “Search for large files in”',
  diskMissed: 'Not measured: {n}', diskMissedHint: 'Entries below this folder could not be measured', diskSystem: 'protected', diskSystemHint: 'System folder or credentials: OpenClean measures it but never cleans it', diskLinked: 'hard link', diskLinkedHint: 'Another name of a file that is already counted',
  diskMissedSum: 'Not measured: {u} unreadable, {v} on other drives, {l} beyond the limits. The sizes above are too small by these entries.', diskShow: 'Show list', diskHide: 'Hide list', diskNotesMore: 'and {n} more',
  'missed.volume': 'Another drive; measure it separately', 'missed.limit': 'Too many or too deeply nested folders', 'why.permission': 'No permission', 'why.gone': 'No longer available', 'why.busy': 'In use',
  diskSkipped: 'Not counted: {l} links, {o} online-only files ({size}), {s} special files', diskOver: 'There are too many hard links to follow. Some files are counted more than once.',
  diskMore: 'Smaller entries: {n}', diskFolded: 'Folders not broken down: {n}', diskEmpty: 'This folder is empty', diskChanged: 'This folder has changed since the measurement. Measure again for current numbers.', diskProblem: 'The files directly in this folder cannot be listed: {reason}',
} as const;

export type Key = keyof typeof en;

const de: Record<Key, string> = {
  analyse: 'Analysieren', stop: 'Stoppen', analysing: 'Analyse ({phase}): {n} Einträge', toQuarantine: 'In Quarantäne verschieben', settings: 'Einstellungen',
  scope: 'Was analysiert wird', tempLocs: 'Temporäre Ordner', cacheLocs: 'Cache-Ordner', largeFolders: 'Grosse Dateien suchen in', dupeFolders: 'Duplikate suchen in',
  exclusions: 'Ausnahmen', excludeHint: 'Ein Name wie *.iso oder ein vollständiger Pfad', add: 'Hinzufügen', remove: 'Entfernen', folderPath: 'Ordnerpfad', browse: 'Durchsuchen…',
  olderThan: 'Unbenutzt seit mindestens', days: 'Tagen', largeMin: 'Gross ab', dupeMin: 'Duplikate ab', defaults: 'Standard wiederherstellen',
  all: 'Alle Funde', 'cat.temp': 'Temporäre Dateien', 'cat.cache': 'Caches', 'cat.large': 'Grosse Dateien', 'cat.duplicate': 'Duplikate', quarantine: 'Quarantäne', history: 'Verlauf',
  'desc.temp': 'Einträge in temporären Ordnern, die länger nicht geändert wurden. Programme legen sie bei Bedarf neu an.',
  'desc.cache': 'Zwischenspeicher von Programmen. Sie werden neu aufgebaut; der nächste Start kann dadurch länger dauern.',
  'desc.large': 'Grosse Dateien in den gewählten Ordnern. Das sind persönliche Daten: OpenClean wählt sie nie selbst aus.',
  'desc.duplicate': 'Dateien mit identischem Inhalt, verglichen per SHA-256. Mindestens eine Kopie jeder Gruppe bleibt immer erhalten.',
  name: 'Name', location: 'Ort', size: 'Grösse', files: 'Dateien', modified: 'Geändert', category: 'Kategorie', notes: 'Hinweise',
  groupOf: 'Gruppe {g}', docs: 'Persönliche Dateien: {n}', folderItem: 'Ordner',
  selected: '{n} ausgewählt · {size}', savings: 'Geschätzte Einsparung {size}', selectRecommended: 'Empfohlene auswählen', selectNone: 'Keine auswählen', keepOldest: 'Kopien auswählen, älteste behalten',
  noAnalysis: 'Noch keine Analyse', noAnalysisHint: 'Wählen Sie links aus, was analysiert werden soll, und starten Sie die Analyse. Gelesen werden Dateinamen, Grössen und für Duplikate die Inhalte. Es wird nichts verändert.',
  nothing: 'In dieser Kategorie wurde nichts gefunden', nothingHint: 'Fügen Sie links Ordner hinzu oder senken Sie die Schwellenwerte.',
  'confirm.clean.title': 'Ausgewählte Elemente in die Quarantäne verschieben?',
  'confirm.clean.body': 'Ausgewählt: {n} Elemente, {size}. Sie werden in die Quarantäne von OpenClean verschoben. Es wird nichts gelöscht: Jedes Element lässt sich wiederherstellen, bis Sie die Quarantäne leeren.',
  'confirm.clean.docs': 'Persönliche Dateien wie Dokumente, Bilder, Medien oder Schlüssel: {n}. Prüfen Sie sie, bevor Sie fortfahren.',
  'confirm.clean.large': 'Ausgewählte grosse Dateien: {n}. Das sind persönliche Daten; verschieben Sie sie nur, wenn Sie sie nicht mehr brauchen.',
  wholeGroup: 'Alle Kopien einer Duplikatgruppe sind ausgewählt. Behalten Sie mindestens eine Kopie.',
  cleanSpace: 'Gleiches Laufwerk: {same} (Speicher wird erst beim Löschen des Stapels frei). Von anderen Laufwerken kopiert: {other}. Beim Löschen des Stapels frei werdender Speicher: etwa {later}.',
  'confirm.clean.space': 'Verschieben auf demselben Laufwerk gibt noch keinen Speicher frei. Speicher wird erst frei, wenn Sie einen Stapel endgültig löschen; Dateien mit harten Links geben keinen Speicher frei.',
  'confirm.clean.appData': 'Anwendungsdaten mit unbekanntem Zweck: {n}. Die Anwendung braucht sie eventuell oder baut sie langsam neu auf. Wählen Sie sie nur aus, wenn Sie die Anwendung kennen.',
  kind: 'Art', preselect: 'Vorausgewählt', yes: 'ja', no: 'nein',
  'kind.os-temp': 'Temporäre Datei des Systems', 'kind.known-cache': 'Bekannter Cache (wird automatisch neu erstellt)', 'kind.app-data': 'Anwendungsdaten', 'kind.user-files': 'Ihre Dateien',
  'kind.app-data.hint': 'Dieser Ordner gehört zu einer Anwendung, die OpenClean nicht kennt. Er kann Einstellungen, Sitzungen oder Downloads enthalten, nicht nur Cache-Daten. Er wird nie vorausgewählt.',
  links: 'harte Links: {n}', linksHint: 'Diese Datei hat mehr als einen Namen (harter Link). Das Entfernen dieses Namens gibt keinen Speicher frei, solange die anderen Namen bestehen.',
  reclaimLater: 'Frei nach Löschen', reclaimHint: 'Speicher, der beim endgültigen Löschen des Stapels frei wird (ohne Dateien mit harten Links). Verschieben in die Quarantäne auf demselben Laufwerk gibt noch nichts frei.',
  attention: 'zu prüfen: {n}',
  purgedUnknown: 'Geschätzt frei geworden: {est}. Der freie Speicher konnte nicht gemessen werden.', purgedMeasured: 'Geschätzt: {est}. Der freie Speicher auf dem Datenlaufwerk wuchs um {freed} (andere Programme können diese Zahl verändern).',
  recovered: 'Ein unterbrochener Vorgang wurde abgeschlossen oder rückgängig gemacht', recoveredText: 'Abgeschlossen: {done}, rückgängig: {back}, zu prüfen: {att}.',
  cleanDone: 'In die Quarantäne verschoben: {n} ({size})', cleanSkipped: 'Übersprungen, weil geändert oder geschützt: {n}', cleanStopped: 'Gestoppt; bereits verschobene Elemente bleiben in der Quarantäne',
  restore: 'Wiederherstellen', purge: 'Endgültig löschen', 'confirm.purge.title': 'Diesen Stapel endgültig löschen?', 'confirm.purge.body': 'Elemente: {n} ({size}). Sie werden aus der Quarantäne gelöscht. Das lässt sich nicht rückgängig machen.',
  restored: 'Wiederhergestellt: {n}', restoreFailed: 'Nicht wiederhergestellt: {n}', purged: '{size} endgültig gelöscht',
  noBatches: 'Die Quarantäne ist leer', noBatchesHint: 'Bereinigte Elemente bleiben hier, bis Sie sie wiederherstellen oder endgültig löschen.', noHistory: 'Es wurde noch nichts bereinigt',
  batch: 'Stapel', items: 'Elemente', created: 'Verschoben', action: 'Aktion', 'action.clean': 'In Quarantäne verschoben', 'action.restore': 'Wiederhergestellt', 'action.purge': 'Endgültig gelöscht', failed: 'Übersprungen', when: 'Zeitpunkt',
  path: 'Pfad', sha256: 'SHA-256', copies: 'Kopien', details: 'Details', selectItem: 'Wählen Sie ein Element aus, um Details zu sehen',
  protectedNote: 'Nie aufgeführt: Systemordner, Zugangsdaten, Schlüsselspeicher und Browserprofile.', registryNote: 'OpenClean verändert die Windows-Registrierung nicht.',
  skipped: 'Übersprungen: {p} geschützt, {u} unlesbar', analysedIn: 'Analysiert {d} in {ms} ms', reveal: 'Ordner öffnen', copyPath: 'Pfad kopieren', copied: 'In die Zwischenablage kopiert',
  language: 'Sprache', theme: 'Darstellung', 'theme.system': 'Wie System', 'theme.light': 'Hell', 'theme.dark': 'Dunkel', scale: 'Grösse der Oberfläche',
  dataFolder: 'Speicherort der Quarantäne', desktopOnly: 'Nur in der Desktop-App verfügbar', failed2: 'Aktion fehlgeschlagen', cancel: 'Abbrechen', analysisStopped: 'Analyse gestoppt', include: 'Einbeziehen',
  qUsage: 'Quarantäne: {items} Elemente in {batches} Stapeln, {size}', qSpace: 'Frei auf dem Quarantäne-Laufwerk: {free} · Grenze: {limit} · Reserve: {margin}',
  noLimit: 'keine', freeUnknown: 'nicht verfügbar (konnte nicht gemessen werden)', qStatus: 'Quarantäne {size} · {free} frei', qChange: 'Grenzen ändern…',
  qLimit: 'Grenze der Quarantäne', qLimitHint: 'In GB. Leer lassen für keine Grenze.', qMargin: 'Reserve an freiem Speicher', qMarginHint: 'In MB. So viel bleibt auf dem Quarantäne-Laufwerk frei, wenn Elemente von einem anderen Laufwerk kopiert werden.',
  qRule: 'Ein Verschieben wird abgelehnt, wenn die Quarantäne über die Grenze wachsen würde oder wenn nach dem Kopieren von einem anderen Laufwerk weniger freier Speicher als die Reserve bliebe.',
  qAfter: 'Quarantäne nach dem Verschieben: {after} (Grenze {limit}). Frei auf dem Quarantäne-Laufwerk: {free}.', qOver: 'Das ist mehr als die Grenze der Quarantäne von {limit}. Stellen Sie ältere Stapel wieder her, löschen Sie sie oder erhöhen Sie die Grenze in den Einstellungen.',
  qInvalid: 'Geben Sie eine Zahl ab null ein', saved: 'Einstellungen gespeichert',
  intTitle: 'Eine Wiederherstellung wurde unterbrochen', intText: 'Stapel vom {when}: {done} Elemente sind wieder an ihrem Ort, {left} sind noch in der Quarantäne. Setzen Sie die Wiederherstellung fort oder machen Sie sie rückgängig, um die wiederhergestellten Elemente zurück in die Quarantäne zu verschieben.',
  resume: 'Wiederherstellung fortsetzen', undoRestore: 'Wiederherstellung rückgängig machen', rolledBack: 'Zurück in die Quarantäne verschoben: {n}', rollbackLeft: 'Am Ort belassen: {n}',
  verify: 'Prüfen', verifyOk: 'Alle {n} Elemente stimmen mit ihrem Protokoll überein', verifyBad: 'In der Quarantäne verändert: {n}', verifyNone: 'Ohne Vergleichsdaten: {n}',
  'confirm.purge.changed.title': 'Elemente dieses Stapels wurden in der Quarantäne verändert', 'confirm.purge.changed.body': '{text} Den Stapel trotzdem löschen?', purgeAnyway: 'Trotzdem löschen',
  netWarn: 'Elemente auf einem Netzwerk- oder Benutzerbereich-Dateisystem: {n} ({kinds}). Dort sind Dateiidentität, atomares Umbenennen und Sperren nicht zuverlässig; die Sicherheitsprüfungen sind schwächer.', netConfirm: 'Trotzdem verschieben',
  'action.recover': 'Unterbrochener Vorgang abgeschlossen', 'action.rollback': 'Wiederherstellung rückgängig gemacht',
  disk: 'Speicherplatz', diskHint: 'Zeigt, was Platz braucht. Diese Ansicht misst nur: Hier lässt sich nichts auswählen, verschieben oder löschen. Darum misst sie auch Systemordner.',
  diskFolder: 'Ordner oder Laufwerk zum Messen', diskMeasure: 'Messen', diskMeasuring: 'Messung: {n} Dateien, {size}', diskStart: 'Messung läuft…', diskStopped: 'Messung gestoppt',
  diskNone: 'Noch nichts gemessen', diskNoneHint: 'Geben Sie oben einen Ordner oder ein Laufwerk ein und wählen Sie Messen. Gelesen werden nur Namen, Grössen und Daten, nie Dateiinhalte.',
  diskSum: '{size} in {files} Dateien und {folders} Ordnern', diskWhen: 'Gemessen {d} in {ms} ms',
  diskSizes: 'Die Grössen sind Dateigrössen wie überall in OpenClean, nicht der belegte Platz auf dem Laufwerk. Dateien mit mehreren Namen (harte Links) zählen einmal.',
  diskLevels: 'Ordner', diskLargest: 'Grösste Dateien', diskTypes: 'Dateitypen', diskPath: 'Pfad im gemessenen Ordner', diskShare: 'Anteil', diskType: 'Dateityp',
  'type.pictures': 'Bilder', 'type.videos': 'Videos', 'type.music': 'Musik', 'type.documents': 'Dokumente', 'type.archives': 'Archive', 'type.programs': 'Programme', 'type.other': 'Andere',
  diskLarge: 'Hier grosse Dateien suchen', diskLargeNo: 'Die Analyse lässt geschützte Orte wie Systemordner und Zugangsdaten aus',
  diskPrefilled: 'Eingetragen unter «Grosse Dateien suchen in»', diskPrefilledText: '{path}. Es ist nichts ausgewählt. Wählen Sie Analysieren, wenn Sie bereit sind.', diskPrefilledHas: 'Steht schon unter «Grosse Dateien suchen in»',
  diskMissed: 'Nicht gemessen: {n}', diskMissedHint: 'Einträge unter diesem Ordner liessen sich nicht messen', diskSystem: 'geschützt', diskSystemHint: 'Systemordner oder Zugangsdaten: OpenClean misst sie, bereinigt sie aber nie', diskLinked: 'harter Link', diskLinkedHint: 'Weiterer Name einer Datei, die schon gezählt ist',
  diskMissedSum: 'Nicht gemessen: {u} unlesbar, {v} auf anderen Laufwerken, {l} über den Grenzen. Um diese Einträge sind die Grössen oben zu klein.', diskShow: 'Liste zeigen', diskHide: 'Liste ausblenden', diskNotesMore: 'und {n} weitere',
  'missed.volume': 'Anderes Laufwerk; separat messen', 'missed.limit': 'Zu viele oder zu tief verschachtelte Ordner', 'why.permission': 'Keine Berechtigung', 'why.gone': 'Nicht mehr vorhanden', 'why.busy': 'In Verwendung',
  diskSkipped: 'Nicht gezählt: {l} Links, {o} Dateien nur in der Cloud ({size}), {s} Spezialdateien', diskOver: 'Es gibt zu viele harte Links. Einige Dateien sind mehrfach gezählt.',
  diskMore: 'Kleinere Einträge: {n}', diskFolded: 'Nicht aufgeteilte Ordner: {n}', diskEmpty: 'Dieser Ordner ist leer', diskChanged: 'Dieser Ordner hat sich seit der Messung geändert. Messen Sie neu für aktuelle Zahlen.', diskProblem: 'Die Dateien direkt in diesem Ordner lassen sich nicht auflisten: {reason}',
};

export const dicts = { en, de };
export type Lang = keyof typeof dicts;

export function translate(lang: Lang, k: Key, v?: Record<string, string | number>): string {
  let s: string = dicts[lang][k] ?? en[k] ?? k;
  if (v) for (const [a, b] of Object.entries(v)) s = s.replaceAll(`{${a}}`, String(b));
  return s;
}

export const initialLang = (): Lang => {
  const saved = localStorage.getItem('openclean.lang');
  if (saved === 'de' || saved === 'en') return saved;
  return navigator.language.toLowerCase().startsWith('de') ? 'de' : 'en';
};

const DE_ERRORS: [RegExp, string][] = [
  [/^busy: another OpenClean operation is running$/, 'Es läuft bereits ein anderer Vorgang'],
  [/^invalid: nothing selected$/, 'Nichts ausgewählt'],
  [/^refused: every copy of a duplicate group would be removed \((\d+) files\); keep at least one$/, 'Von einer Duplikatgruppe würden alle Kopien entfernt ($1 Dateien). Behalten Sie mindestens eine.'],
  [/^refused: the quarantine folder is on a read-only file system \((.+)\)$/, 'Der Quarantäne-Ordner liegt auf einem schreibgeschützten Laufwerk ($1)'],
  [/^refused: the quarantine would hold (\d+) bytes, more than its limit of (\d+) bytes \((\d+) bytes held now\).*$/, 'Die Quarantäne würde ihre Grenze überschreiten ($1 statt höchstens $2 Bytes, jetzt $3 Bytes). Alte Stapel wiederherstellen oder löschen, oder die Grenze erhöhen.'],
  [/^refused: not enough free space on the quarantine volume: (\d+) bytes must be copied and (\d+) bytes kept free, (\d+) bytes are free$/, 'Zu wenig Platz auf dem Quarantäne-Laufwerk: $1 Bytes sind zu kopieren, $2 Bytes bleiben reserviert, $3 Bytes sind frei'],
  [/^invalid: not a full path: /, 'Geben Sie einen vollständigen Pfad ein: '],
  [/^invalid: not a folder: /, 'Das ist kein Ordner: '],
  [/^not found: this measurement is no longer available; measure again$/, 'Diese Messung ist nicht mehr verfügbar. Messen Sie neu.'],
  [/^refused: /, 'Abgelehnt: '],
  [/^invalid: /, 'Ungültig: '],
  [/^not found: /, 'Nicht gefunden: '],
  [/^busy: /, 'Beschäftigt: '],
];

const REASONS: [RegExp, Key][] = [
  [/^(permission|access) denied/, 'why.permission'],
  [/^no longer available/, 'why.gone'],
  [/^in use/, 'why.busy'],
];

export function reasonKey(reason: string): Key | null {
  return REASONS.find(([re]) => re.test(reason))?.[1] ?? null;
}

export function errText(e: unknown): string {
  const m = String((e as Error)?.message ?? e);
  if (initialLang() !== 'de') return m;
  for (const [re, s] of DE_ERRORS) if (re.test(m)) return m.replace(re, s);
  return m;
}

import { createContext, useContext } from 'react';

const en = {
  search: 'Search file and folder names', regex: 'Regular expression', matchPath: 'Match full path', indexNow: 'Update index', stop: 'Stop',
  folders: 'Indexed folders', addFolder: 'Add folder', browse: 'Browse…', folderPath: 'Folder path', add: 'Add', remove: 'Remove',
  exclusions: 'Exclusions', excludeHint: 'A name such as node_modules or *.tmp, or a full path', saved: 'Saved searches', recent: 'Recent searches', clear: 'Clear',
  saveSearch: 'Save search', saveName: 'Name of the saved search', save: 'Save', cancel: 'Cancel',
  name: 'Name', folder: 'Folder', size: 'Size', modified: 'Modified', type: 'Type',
  'kind.any': 'Files and folders', 'kind.file': 'Files', 'kind.dir': 'Folders', 'kind.link': 'Links',
  'size.any': 'Any size', 'size.tiny': 'Under 16 KB', 'size.small': '16 KB – 1 MB', 'size.medium': '1 – 128 MB', 'size.large': '128 MB – 1 GB', 'size.huge': 'Over 1 GB',
  'date.any': 'Any time', 'date.today': 'Today', 'date.week': 'Last 7 days', 'date.month': 'Last 30 days', 'date.year': 'This year', 'date.older': 'Before this year',
  extensions: 'Extensions', extHint: 'pdf, docx', allFolders: 'All folders',
  results: '{n} results', resultsMs: '{n} results · {ms} ms', indexed: '{files} files, {dirs} folders indexed', indexSize: 'index {size}',
  open: 'Open', reveal: 'Open containing folder', copyPath: 'Copy path', copyName: 'Copy name', copied: 'Copied to clipboard',
  indexing: 'Indexing {root}: {n} entries', indexDone: 'Index updated: {n} entries, +{a} ~{u} −{r}', indexStopped: 'Indexing stopped; entries found so far are kept',
  indexErrors: '{n} items could not be read', neverIndexed: 'not indexed yet', partial: 'incomplete', lastIndexed: 'indexed {d}',
  noFolders: 'No folder is indexed yet', noFoldersHint: 'Add a folder to index its file and folder names. File contents are only read for folders where you turn on content indexing.',
  noResults: 'Nothing matches', noResultsHint: 'Change the search text or the filters.', failed: 'Action failed',
  'confirm.remove.title': 'Stop indexing {path}?', 'confirm.remove.body': 'The folder and its {n} entries are removed from the index. No files are deleted.',
  settings: 'Settings', language: 'Language', theme: 'Theme', 'theme.system': 'Follow system', 'theme.light': 'Light', 'theme.dark': 'Dark', scale: 'Interface size',
  dataFolder: 'Index location', desktopOnly: 'Only available in the desktop app', saveDone: 'Search saved', filters: 'Filters', resetFilters: 'Reset filters', folderType: 'Folder', linkType: 'Link',
  contents: 'Contents', searchContents: 'Search file contents', searchContentHint: 'Search words in file contents', match: 'Match',
  'watch.off': 'Watching off', 'watch.on': 'Watching {n} folders', 'watch.one': 'Watching 1 folder', 'watch.updated': 'updated {t}', 'watch.busy': 'Checking folders for changes',
  'watch.pending': '{n} changes pending', 'watch.problems': '{n} watcher problems', 'watch.unavailable': 'not watched', 'watch.waiting': 'waiting for indexing',
  watchSetting: 'Watch folders for changes', watchSettingHint: 'Keeps the index up to date while OpenSearch is open',
  contentSection: 'File contents', contentSetting: 'Index contents', contentLimit: 'Largest text file', contentUpTo: 'Text up to {size}', contentFiles: '{n} contents',
  contentHint: 'Off by default. Reads text and source files (txt, md, json, xml, csv, code) and documents up to 50 MB (PDF, DOCX, XLSX, PPTX, ODT, ODS, ODP). Scanned pages without text are not recognised. Nothing leaves this computer.',
  noContent: 'Content indexing is off for all folders', noContentHint: 'Turn it on for a folder in Settings, then search again.', contentIndexed: '{n} file contents indexed', contentSkipped: '{n} documents not readable', contentCloud: '{n} files only in the cloud, not read',
} as const;

export type Key = keyof typeof en;

const de: Record<Key, string> = {
  search: 'Datei- und Ordnernamen suchen', regex: 'Regulärer Ausdruck', matchPath: 'Ganzen Pfad durchsuchen', indexNow: 'Index aktualisieren', stop: 'Stoppen',
  folders: 'Indexierte Ordner', addFolder: 'Ordner hinzufügen', browse: 'Durchsuchen…', folderPath: 'Ordnerpfad', add: 'Hinzufügen', remove: 'Entfernen',
  exclusions: 'Ausnahmen', excludeHint: 'Ein Name wie node_modules oder *.tmp, oder ein vollständiger Pfad', saved: 'Gespeicherte Suchen', recent: 'Letzte Suchen', clear: 'Leeren',
  saveSearch: 'Suche speichern', saveName: 'Name der gespeicherten Suche', save: 'Speichern', cancel: 'Abbrechen',
  name: 'Name', folder: 'Ordner', size: 'Grösse', modified: 'Geändert', type: 'Typ',
  'kind.any': 'Dateien und Ordner', 'kind.file': 'Dateien', 'kind.dir': 'Ordner', 'kind.link': 'Verknüpfungen',
  'size.any': 'Jede Grösse', 'size.tiny': 'Unter 16 KB', 'size.small': '16 KB – 1 MB', 'size.medium': '1 – 128 MB', 'size.large': '128 MB – 1 GB', 'size.huge': 'Über 1 GB',
  'date.any': 'Jederzeit', 'date.today': 'Heute', 'date.week': 'Letzte 7 Tage', 'date.month': 'Letzte 30 Tage', 'date.year': 'Dieses Jahr', 'date.older': 'Vor diesem Jahr',
  extensions: 'Endungen', extHint: 'pdf, docx', allFolders: 'Alle Ordner',
  results: '{n} Treffer', resultsMs: '{n} Treffer · {ms} ms', indexed: '{files} Dateien, {dirs} Ordner im Index', indexSize: 'Index {size}',
  open: 'Öffnen', reveal: 'Ordner öffnen', copyPath: 'Pfad kopieren', copyName: 'Namen kopieren', copied: 'In die Zwischenablage kopiert',
  indexing: '{root} wird indexiert: {n} Einträge', indexDone: 'Index aktualisiert: {n} Einträge, +{a} ~{u} −{r}', indexStopped: 'Indexierung gestoppt; bisher gefundene Einträge bleiben erhalten',
  indexErrors: '{n} Elemente konnten nicht gelesen werden', neverIndexed: 'noch nicht indexiert', partial: 'unvollständig', lastIndexed: 'indexiert {d}',
  noFolders: 'Noch kein Ordner im Index', noFoldersHint: 'Fügen Sie einen Ordner hinzu, um seine Datei- und Ordnernamen zu indexieren. Dateiinhalte werden nur für Ordner gelesen, bei denen Sie die Inhaltsindexierung einschalten.',
  noResults: 'Keine Treffer', noResultsHint: 'Suchtext oder Filter ändern.', failed: 'Aktion fehlgeschlagen',
  'confirm.remove.title': '{path} nicht mehr indexieren?', 'confirm.remove.body': 'Der Ordner und seine {n} Einträge werden aus dem Index entfernt. Es werden keine Dateien gelöscht.',
  settings: 'Einstellungen', language: 'Sprache', theme: 'Darstellung', 'theme.system': 'Wie System', 'theme.light': 'Hell', 'theme.dark': 'Dunkel', scale: 'Grösse der Oberfläche',
  dataFolder: 'Speicherort des Index', desktopOnly: 'Nur in der Desktop-App verfügbar', saveDone: 'Suche gespeichert', filters: 'Filter', resetFilters: 'Filter zurücksetzen', folderType: 'Ordner', linkType: 'Verknüpfung',
  contents: 'Inhalt', searchContents: 'Dateiinhalte durchsuchen', searchContentHint: 'Wörter in Dateiinhalten suchen', match: 'Fundstelle',
  'watch.off': 'Überwachung aus', 'watch.on': '{n} Ordner überwacht', 'watch.one': '1 Ordner überwacht', 'watch.updated': 'aktualisiert {t}', 'watch.busy': 'Ordner werden auf Änderungen geprüft',
  'watch.pending': '{n} Änderungen ausstehend', 'watch.problems': '{n} Probleme bei der Überwachung', 'watch.unavailable': 'nicht überwacht', 'watch.waiting': 'wartet auf Indexierung',
  watchSetting: 'Ordner auf Änderungen überwachen', watchSettingHint: 'Hält den Index aktuell, solange OpenSearch geöffnet ist',
  contentSection: 'Dateiinhalte', contentSetting: 'Inhalte indexieren', contentLimit: 'Grösste Textdatei', contentUpTo: 'Text bis {size}', contentFiles: '{n} Inhalte',
  contentHint: 'Standardmässig aus. Gelesen werden Text- und Quellcodedateien (txt, md, json, xml, csv, Code) und Dokumente bis 50 MB (PDF, DOCX, XLSX, PPTX, ODT, ODS, ODP). Eingescannte Seiten ohne Text werden nicht erkannt. Es verlässt nichts diesen Computer.',
  noContent: 'Inhaltsindexierung ist für alle Ordner aus', noContentHint: 'Schalten Sie sie in den Einstellungen für einen Ordner ein und suchen Sie erneut.', contentIndexed: '{n} Dateiinhalte indexiert', contentSkipped: '{n} Dokumente nicht lesbar', contentCloud: '{n} Dateien nur in der Cloud, nicht gelesen',
};

export const dicts = { en, de };
export type Lang = keyof typeof dicts;

export function translate(lang: Lang, k: Key, v?: Record<string, string | number>): string {
  let s: string = dicts[lang][k] ?? en[k] ?? k;
  if (v) for (const [a, b] of Object.entries(v)) s = s.replaceAll(`{${a}}`, String(b));
  return s;
}

export const initialLang = (): Lang => {
  const saved = localStorage.getItem('opensearch.lang');
  if (saved === 'de' || saved === 'en') return saved;
  return navigator.language.toLowerCase().startsWith('de') ? 'de' : 'en';
};

export const LangCtx = createContext<Lang>('en');

export function useT() {
  const lang = useContext(LangCtx);
  const t = (k: Key, v?: Record<string, string | number>) => translate(lang, k, v);
  t.locale = lang === 'de' ? 'de-CH' : 'en-GB';
  return t;
}

const DE_ERRORS: [RegExp, string][] = [
  [/^invalid: (.+) overlaps the indexed folder (.+)$/, '$1 überschneidet sich mit dem bereits indexierten Ordner $2'],
  [/^not a folder: (.+)$/, 'Kein Ordner: $1'],
  [/^busy: another indexing run is active$/, 'Es läuft bereits eine Indexierung'],
  [/^invalid: regular expression: /, 'Ungültiger regulärer Ausdruck: '],
  [/^invalid: empty exclusion$/, 'Die Ausnahme ist leer'],
  [/^invalid: empty name$/, 'Der Name ist leer'],
  [/^not found: indexed folder (.+)$/, 'Ordner nicht im Index: $1'],
  [/^not found: (.+) is not in the index$/, '$1 ist nicht im Index'],
  [/^invalid: /, 'Ungültig: '],
  [/^not found: /, 'Nicht gefunden: '],
  [/^database: /, 'Datenbank: '],
];

export function errText(e: unknown): string {
  const m = String((e as Error)?.message ?? e);
  if (initialLang() !== 'de') return m;
  for (const [re, s] of DE_ERRORS) if (re.test(m)) return m.replace(re, s);
  return m;
}

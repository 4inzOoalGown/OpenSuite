const en = {
  image: 'Image', output: 'Output', imagePlaceholder: 'Disk image file (.img, .dd, .raw, .bin)', outputPlaceholder: 'Folder for the recovered files',
  browse: 'Browse', start: 'Start', cancel: 'Cancel', settings: 'Settings', types: 'File types',
  'kind.jpeg': 'JPEG', 'kind.png': 'PNG', 'kind.gif': 'GIF', 'kind.pdf': 'PDF', 'kind.zip': 'ZIP', 'kind.bmp': 'BMP', 'kind.wav': 'WAV/RIFF',
  progress: '{a} of {b} · {s}/s · {n} found', finished: '{a} scanned in {d} · {s}/s', scanning: 'Scanning', writing: 'Writing file at {off}',
  runs: 'Runs', noRuns: 'No runs yet', results: 'Results', resultsOf: '{n} files from {name}',
  colOffset: 'Offset', colType: 'Type', colSize: 'Size', colStatus: 'Status', colEnd: 'End found by', colHash: 'SHA-256',
  'status.complete': 'Complete', 'status.truncated': 'Truncated / unverified', 'badge.complete': 'Complete', 'badge.truncated': 'Truncated',
  'end.footer': 'End marker', 'end.length_field': 'Length field', 'end.max_size': 'Maximum size', 'end.end_of_image': 'End of image', 'end.invalid_data': 'Invalid data', 'end.next_header': 'Next file header',
  allTypes: 'All types', anyStatus: 'Any status', filterType: 'Filter by type', filterStatus: 'Filter by status',
  details: 'Details', file: 'File', offset: 'Offset', length: 'Length', type: 'Type', status: 'Status', end: 'End found by', sha256: 'SHA-256',
  hexPreview: 'First 256 bytes in the image', thumbnail: 'Image preview', noThumb: 'This data cannot be shown as an image.', selectFile: 'Select a recovered file to see its details.',
  emptyTitle: 'Recover files from a disk image', emptyText: 'Choose an image file and an output folder, select the file types and press Start.',
  safety1: 'The image is only read. OpenRecover never writes to it.', safety2: 'Raw devices are not opened. Make an image first with a separate tool (for example ddrescue).',
  safety3: 'Each run writes into a new folder with a manifest (JSON and CSV) and a SHA-256 hash per file. Existing files are never overwritten.',
  completeNote: '"Complete" means the end marker or the file structure was found and checked. It does not prove that the content is undamaged.',
  noMatches: 'No files match the filter.', noneFound: 'No files were found.', scanningHint: 'Results are listed when the scan has finished.',
  'outcome.completed': 'Completed', 'outcome.cancelled': 'Cancelled', 'outcome.no_space': 'Stopped: not enough free space', 'outcome.failed': 'Failed',
  counts: '{n} found · {c} complete · {t} truncated', found: '{n} found', sourceInfo: 'Image: {p}', outputInfo: 'Output: {p}', noSource: 'Image: not chosen', noOutput: 'Output: not chosen',
  freeSpace: '{f} free', runFolder: 'Run folder',
  language: 'Language', theme: 'Theme', 'theme.system': 'Follow system', 'theme.light': 'Light', 'theme.dark': 'Dark',
  maxSizes: 'Maximum size per type', maxSizesHint: 'A file whose end is not found is cut at this size and marked truncated.', mib: 'MiB', reset: 'Defaults', ok: 'OK',
  failed: 'Action failed', recovered: 'Recovery finished', cancelled: 'Recovery cancelled', noSpace: 'Not enough free space', historyFailed: 'History not saved',
  chooseTypes: 'Choose at least one file type',
} as const;

export type Key = keyof typeof en;

const de: Record<Key, string> = {
  image: 'Abbild', output: 'Ziel', imagePlaceholder: 'Abbilddatei (.img, .dd, .raw, .bin)', outputPlaceholder: 'Ordner für die geretteten Dateien',
  browse: 'Durchsuchen', start: 'Starten', cancel: 'Abbrechen', settings: 'Einstellungen', types: 'Dateitypen',
  'kind.jpeg': 'JPEG', 'kind.png': 'PNG', 'kind.gif': 'GIF', 'kind.pdf': 'PDF', 'kind.zip': 'ZIP', 'kind.bmp': 'BMP', 'kind.wav': 'WAV/RIFF',
  progress: '{a} von {b} · {s}/s · {n} gefunden', finished: '{a} durchsucht in {d} · {s}/s', scanning: 'Suche läuft', writing: 'Schreibe Datei bei {off}',
  runs: 'Durchläufe', noRuns: 'Noch keine Durchläufe', results: 'Ergebnisse', resultsOf: '{n} Dateien aus {name}',
  colOffset: 'Position', colType: 'Typ', colSize: 'Grösse', colStatus: 'Zustand', colEnd: 'Ende erkannt durch', colHash: 'SHA-256',
  'status.complete': 'Vollständig', 'status.truncated': 'Abgeschnitten / ungeprüft', 'badge.complete': 'Vollständig', 'badge.truncated': 'Abgeschnitten',
  'end.footer': 'Endmarke', 'end.length_field': 'Längenfeld', 'end.max_size': 'Höchstgrösse', 'end.end_of_image': 'Ende des Abbilds', 'end.invalid_data': 'Ungültige Daten', 'end.next_header': 'Nächster Dateikopf',
  allTypes: 'Alle Typen', anyStatus: 'Jeder Zustand', filterType: 'Nach Typ filtern', filterStatus: 'Nach Zustand filtern',
  details: 'Details', file: 'Datei', offset: 'Position', length: 'Länge', type: 'Typ', status: 'Zustand', end: 'Ende erkannt durch', sha256: 'SHA-256',
  hexPreview: 'Erste 256 Byte im Abbild', thumbnail: 'Bildvorschau', noThumb: 'Diese Daten lassen sich nicht als Bild anzeigen.', selectFile: 'Wählen Sie eine gerettete Datei, um Details zu sehen.',
  emptyTitle: 'Dateien aus einem Datenträgerabbild retten', emptyText: 'Wählen Sie eine Abbilddatei und einen Zielordner, wählen Sie die Dateitypen und klicken Sie auf Starten.',
  safety1: 'Das Abbild wird nur gelesen. OpenRecover schreibt nie hinein.', safety2: 'Rohe Geräte werden nicht geöffnet. Erstellen Sie zuerst ein Abbild mit einem separaten Werkzeug (zum Beispiel ddrescue).',
  safety3: 'Jeder Durchlauf schreibt in einen neuen Ordner mit einem Verzeichnis (JSON und CSV) und einem SHA-256-Hash pro Datei. Bestehende Dateien werden nie überschrieben.',
  completeNote: '«Vollständig» bedeutet, dass die Endmarke oder die Dateistruktur gefunden und geprüft wurde. Ob der Inhalt unbeschädigt ist, ist damit nicht bewiesen.',
  noMatches: 'Keine Dateien entsprechen dem Filter.', noneFound: 'Es wurden keine Dateien gefunden.', scanningHint: 'Die Ergebnisse erscheinen, wenn die Suche abgeschlossen ist.',
  'outcome.completed': 'Abgeschlossen', 'outcome.cancelled': 'Abgebrochen', 'outcome.no_space': 'Gestoppt: zu wenig freier Speicher', 'outcome.failed': 'Fehlgeschlagen',
  counts: '{n} gefunden · {c} vollständig · {t} abgeschnitten', found: '{n} gefunden', sourceInfo: 'Abbild: {p}', outputInfo: 'Ziel: {p}', noSource: 'Abbild: nicht gewählt', noOutput: 'Ziel: nicht gewählt',
  freeSpace: '{f} frei', runFolder: 'Ordner des Durchlaufs',
  language: 'Sprache', theme: 'Darstellung', 'theme.system': 'Wie System', 'theme.light': 'Hell', 'theme.dark': 'Dunkel',
  maxSizes: 'Höchstgrösse pro Typ', maxSizesHint: 'Eine Datei ohne gefundenes Ende wird bei dieser Grösse abgeschnitten und als abgeschnitten markiert.', mib: 'MiB', reset: 'Standardwerte', ok: 'OK',
  failed: 'Aktion fehlgeschlagen', recovered: 'Rettung abgeschlossen', cancelled: 'Rettung abgebrochen', noSpace: 'Zu wenig freier Speicher', historyFailed: 'Verlauf nicht gespeichert',
  chooseTypes: 'Wählen Sie mindestens einen Dateityp',
};

export const dicts = { en, de };
export type Lang = keyof typeof dicts;

export function translate(lang: Lang, k: Key, v?: Record<string, string | number>): string {
  let s: string = dicts[lang][k] ?? en[k] ?? k;
  if (v) for (const [a, b] of Object.entries(v)) s = s.replaceAll(`{${a}}`, String(b));
  return s;
}

export const initialLang = (): Lang => {
  const saved = localStorage.getItem('openrecover.lang');
  if (saved === 'de' || saved === 'en') return saved;
  return navigator.language.toLowerCase().startsWith('de') ? 'de' : 'en';
};

import type { ApiError, Issue } from './api';

const en = {
  mainMenu: 'Main menu', toolbar: 'Tools', 'menu.file': 'File', 'menu.edit': 'Edit', 'menu.page': 'Page', 'menu.project': 'Project', 'menu.view': 'View',
  'm.new': 'New project', 'm.open': 'Open…', 'm.sample': 'Open sample project', 'm.save': 'Save', 'm.saveAs': 'Save as…', 'm.pdf': 'Export PDF…', 'm.dxf': 'Export DXF…',
  'm.csv': 'Export report as CSV…', 'm.number': 'Number wires…', 'm.clearNumbers': 'Remove wire numbers (not locked)',
  settings: 'Settings', undo: 'Undo', redo: 'Redo', rotate: 'Rotate', delete: 'Delete', 'tool.select': 'Select', 'tool.wire': 'Wire',
  newPageOf: 'New page: {t}', prevPage: 'Previous page', nextPage: 'Next page', moveUp: 'Move page up', moveDown: 'Move page down', deletePage: 'Delete page',
  newCircuitPage: 'New circuit page', newDevice: 'New device…', newCable: 'New cable…', titleBlock: 'Title block', fit: 'Fit page', zoomIn: 'Zoom in', zoomOut: 'Zoom out',
  numberShort: 'Number', exportCsv: 'Export CSV…', untitled: 'Untitled', page: 'Page', canvas: 'Drawing page', projectTree: 'Project',
  'left.pages': 'Pages', 'left.devices': 'Devices', 'left.cables': 'Cables', pagesCount: '{n} pages', 'pagesCount.one': '1 page', devicesCount: '{n} devices', 'devicesCount.one': '1 device',
  cablesCount: '{n} cables', 'cablesCount.one': '1 cable', errorsN: '{n} errors', 'errorsN.one': '1 error',
  'pt.circuit': 'Circuit diagram', 'pt.single_line': 'Single-line diagram', 'pt.distribution': 'Distribution diagram', 'pt.principle': 'Principle diagram', 'pt.terminal': 'Terminal diagram',
  'ptShort.circuit': 'CIR', 'ptShort.single_line': 'SLD', 'ptShort.distribution': 'DIS', 'ptShort.principle': 'PRI', 'ptShort.terminal': 'TRM',
  overviewNote: 'Overview page: symbols are representations of devices; wires here are not part of the electrical potentials.',
  terminalNote: 'Generated from the connections of the selected terminal strip; nothing to draw here.',
  'col.tag': 'Device', 'col.uses': 'Uses', 'col.cable': 'Cable', 'col.coresUsed': 'Cores used',
  'col.severity': 'Severity', 'col.message': 'Message', 'col.page': 'Page', 'col.at': 'Location',
  'col.pos': 'Pos.', 'col.qty': 'Qty', 'col.unit': 'Unit', 'col.part': 'Part', 'col.component': 'Component', 'col.description': 'Description', 'col.tags': 'Devices',
  'col.number': 'Number', 'col.from': 'From', 'col.to': 'To', 'col.net': 'Potential', 'col.potential': 'Name', 'col.core': 'Core', 'col.cross_section': 'mm²', 'col.colour': 'Colour',
  'col.strip': 'Strip', 'col.terminal': 'Terminal', 'col.upper_target': 'Upper target', 'col.upper_wire': 'Wire', 'col.upper_cable': 'Cable/core',
  'col.lower_target': 'Lower target', 'col.lower_wire': 'Wire', 'col.lower_cable': 'Cable/core', 'col.wire': 'Wire', 'col.numbers': 'Wire numbers', 'col.wires': 'Wires',
  'col.pins': 'Pins', 'col.pages': 'Pages', 'col.kind': 'Kind',
  'tab.checks': 'Checks', 'tab.wires': 'Wires', 'tab.terminals': 'Terminals', 'tab.cables': 'Cables', 'tab.bom': 'Material list', 'tab.nets': 'Potentials',
  'sev.all': 'All', 'sev.error': 'Error', 'sev.warning': 'Warning', 'sev.info': 'Note', filterSeverity: 'Filter by severity',
  noIssues: 'No problems found', emptyReport: 'Nothing to list', calculating: 'Calculating…', results: 'Results',
  library: 'Symbol library', searchSymbols: 'Search symbols', properties: 'Properties',
  'cat.control': 'Control', 'cat.power': 'Power', 'cat.loads': 'Loads', 'cat.connections': 'Connections', 'cat.overview': 'Overview and principle',
  libNote: 'Symbols drawn for OpenSchema in the style of IEC 60617; not checked for conformance with any standard.',
  'field.position': 'Position', 'field.column': 'Page.column', 'field.rotation': 'Rotation', 'field.name': 'Name', 'field.terminal': 'Terminal number', 'field.label': 'Label',
  'field.device': 'Device', 'field.strip': 'Terminal strip', 'field.pinLabels': 'Connection labels', 'field.from': 'From', 'field.to': 'To', 'field.potential': 'Potential',
  'field.number': 'Wire number', 'field.locked': 'Locked', 'field.crossSection': 'Cross-section', 'field.colour': 'Colour', 'field.bend': 'Route',
  'field.pageNumber': 'Page number', 'field.title': 'Title', 'field.pageType': 'Page type', 'field.projectName': 'Project name',
  component: 'Component', none: '(none)', noComponent: '(no component data)', crossRefs: 'Cross-references', refTo: 'Representation',
  'contact.no': 'NO contact', 'contact.nc': 'NC contact', 'contact.power_no': 'Main contacts',
  wire: 'Wire', cable: 'Cable', core: 'Core', short: 'Short circuit', lockedHint: 'keep this number', freeEnd: 'open end at {x} / {y} mm',
  'bend.v': 'Vertical first', 'bend.h': 'Horizontal first', pageProps: 'Page',
  fieldValue: 'Value of {f}', titleBlockNote: 'The first seven fields are printed in the title block. Labels and values can be changed here; a page can override a value in the project file.',
  editDeviceShort: 'Edit device', editCableShort: 'Edit cable', editDevice: 'Device {t}', editCable: 'Cable {t}',
  'aspect.function': 'Function (=)', 'aspect.location': 'Location (+)', 'aspect.product': 'Product (-)', tagPreview: 'Identifier',
  tagHelp: 'Reference designation with function, location and product aspect in the style of IEC 81346, for example =A1+C1-K1.',
  genericNote: 'Generic sample data, not products of any manufacturer.', description: 'Description', tagExists: '{t} already exists',
  cores: 'Cores', coresHint: 'Separated by commas', lengthM: 'Length (m)', noCores: 'A cable needs at least one core',
  deleteDeviceTitle: 'Delete {t}?', deleteDeviceBody: '{n} symbols lose their device. The symbols stay on the pages.',
  deleteCableTitle: 'Delete {t}?', deleteCableBody: 'Wires assigned to this cable keep their connections but lose the core assignment.',
  deletePageTitle: 'Delete page {n}?', deletePageBody: '{s} symbols and {w} wires are removed. You can undo this.',
  discardTitle: 'Discard unsaved changes?', discardBody: 'The current project has changes that were not saved.', discard: 'Discard',
  overwriteTitle: 'Replace existing file?', overwriteBody: '{p} exists and will be replaced.', overwrite: 'Replace',
  failed: 'Action failed', saved: 'Saved', backupKept: 'previous version kept as .bak', opened: 'Opened', cleared: '{n} wire numbers removed',
  numbered: 'Wires numbered', numberedDetail: '{n} numbered, {c} changed, {l} locked kept, {k} existing kept',
  exportedPdf: 'PDF with {n} pages written', 'exportedPdf.one': 'PDF with 1 page written', exportedDxf: '{n} DXF files written', 'exportedDxf.one': '1 DXF file written', exportedCsv: 'CSV with {n} rows written',
  'path.open': 'Open project', 'path.save': 'Save project as', 'path.pdf': 'Export PDF', 'path.dxf': 'Export DXF', 'path.csv': 'Export report as CSV',
  'pathAction.open': 'Open', 'pathAction.save': 'Save', 'pathAction.pdf': 'Export', 'pathAction.dxf': 'Export', 'pathAction.csv': 'Export',
  'pathHint.open': 'An OpenSchema project file (.oschema).', 'pathHint.save': 'Written to a temporary file first and then renamed; the previous version is kept as .bak.',
  'pathHint.pdf': 'Vector PDF, A3 landscape, one page per drawing page.', 'pathHint.dxf': 'One ASCII DXF R12 file per page is written into this folder. Not verified in AutoCAD or other CAD programs.',
  'pathHint.csv': 'UTF-8, comma separated. Cells starting with = + - @ get a leading apostrophe so spreadsheets do not run them as formulas.',
  file: 'File', folder: 'Folder', absolutePath: 'Absolute path', browse: 'Browse…', report: 'Report', pagesToExport: 'Pages', allPages: 'All pages', currentPage: 'Current page',
  numberTitle: 'Number wires', numberRun: 'Number', scheme: 'Scheme', 'scheme.potential': 'Per potential, counter', 'scheme.page_column': 'Per potential, page.column.n', 'scheme.wire': 'Every wire its own number',
  prefix: 'Prefix', start: 'Start', digits: 'Digits', potentialNames: 'Use potential names (L1, N, …) as numbers', numberMode: 'Which wires',
  'mode.new': 'Only wires without a number', 'mode.all': 'All wires (locked numbers are kept)', numberExample: 'Example: {x}',
  numberHelp: 'Numbers come from the connectivity model: wires on the same potential get the same number. The order follows page, column and position, so running it again gives the same result.',
  placeHint: 'Click to place {s} · R rotates · Esc ends', wireHint: 'Click a connection point, then a second one · Esc cancels',
  language: 'Language', theme: 'Appearance', 'theme.system': 'Follow system', 'theme.light': 'Light', 'theme.dark': 'Dark', version: 'OpenSchema {v}',
  aboutNote: 'Prototype. No claim of conformance with IEC, EN or NIN; check every drawing yourself.', cancel: 'Cancel', close: 'Close', save: 'Save',
  resizeLeft: 'Resize project panel', resizeRight: 'Resize library panel', resizeBottom: 'Resize results panel',
  sbPage: 'Page {n} ({i}/{c})', sbCursor: 'x {x}  y {y} mm · column {c}', sbNoCursor: 'x –  y –', sbCounts: '{s} symbols · {w} wires · {n} potentials · {d} devices',
  sbChecks: '{e} errors · {w} warnings', sbNumbered: '{n} of {t} wires numbered', sbAnalysis: 'Analysis {ms} ms', desktop: 'Desktop', browserBridge: 'Browser (development bridge)',
  'chk.unknown_symbol': 'Unknown symbol {symbol}', 'chk.duplicate_id': 'Object id {key} appears twice', 'chk.dangling_wire': 'Wire ends on nothing',
  'chk.broken_reference': 'Wire refers to a missing connection point {sym}:{pin}', 'chk.unknown_device': 'Symbol refers to a missing device',
  'chk.no_device': 'Symbol has no device', 'chk.missing_terminal_number': 'Terminal without number', 'chk.dangling_link': 'Page connector {name} has no partner',
  'chk.unnamed_potential': 'Potential symbol without name', 'chk.unconnected_pin': 'Connection point {tag}:{pin} is not connected',
  'chk.contact_without_main': 'Contact {tag} has no coil or main device', 'chk.duplicate_cable': 'Cable identifier {tag} used twice',
  'chk.duplicate_identifier': 'Identifier {tag} used by more than one object', 'chk.multiple_main': '{tag} has more than one main representation',
  'chk.duplicate_terminal': 'Terminal {tag} placed twice', 'chk.unknown_component': '{tag}: component {component} not in the database',
  'chk.no_component': '{tag}: no component data, contacts cannot be counted', 'chk.too_many_contacts': '{tag}: {used} {kind} contacts used, component has {allowed}',
  'chk.short_circuit': 'Short circuit between {names}', 'chk.unknown_cable': 'Wire refers to a missing cable', 'chk.unknown_core': 'Cable {tag} has no core {core}',
  'chk.core_overuse': 'Core {core} of {tag} assigned to {count} wires', 'chk.duplicate_wire_number': 'Wire number {number} used on {count} potentials',
  'chk.locked_number_conflict': 'Different locked numbers on one potential: {numbers}',
  'kind.no': 'NO', 'kind.nc': 'NC', 'kind.power_no': 'main',
  'err.invalid': 'Invalid value for {field}', 'err.required': '{field} is required', 'err.not_found': 'Not found: {key}', 'err.io': 'File error: {message}',
  'err.wrong_format': 'This is not an OpenSchema project', 'err.newer_format': 'The project was written by a newer OpenSchema (format {version})', 'err.not_json': 'The file is not valid JSON',
  'err.invalid_project': 'The project file is damaged: {detail}', 'err.not_absolute': 'Not an absolute path: {path}', 'err.not_a_file': 'Not a file: {path}', 'err.not_a_folder': 'Not a folder: {path}',
  'err.too_large': 'The file is larger than {max} MiB', 'err.exists': 'The file exists: {path}', 'err.no_pages': 'The project has no pages', 'err.unknown_command': 'Unknown command',
  'err.unreachable': 'The OpenSchema service is not reachable', 'err.desktop_only': 'Only available in the desktop app',
};

export type Key = keyof typeof en;
export type Tr = (k: Key | string, v?: Record<string, string | number>) => string;

const de: Record<Key, string> = {
  mainMenu: 'Hauptmenü', toolbar: 'Werkzeuge', 'menu.file': 'Datei', 'menu.edit': 'Bearbeiten', 'menu.page': 'Seite', 'menu.project': 'Projekt', 'menu.view': 'Ansicht',
  'm.new': 'Neues Projekt', 'm.open': 'Öffnen…', 'm.sample': 'Beispielprojekt öffnen', 'm.save': 'Speichern', 'm.saveAs': 'Speichern unter…', 'm.pdf': 'PDF exportieren…', 'm.dxf': 'DXF exportieren…',
  'm.csv': 'Bericht als CSV exportieren…', 'm.number': 'Drähte nummerieren…', 'm.clearNumbers': 'Drahtnummern entfernen (nicht gesperrte)',
  settings: 'Einstellungen', undo: 'Rückgängig', redo: 'Wiederholen', rotate: 'Drehen', delete: 'Löschen', 'tool.select': 'Auswahl', 'tool.wire': 'Draht',
  newPageOf: 'Neue Seite: {t}', prevPage: 'Vorherige Seite', nextPage: 'Nächste Seite', moveUp: 'Seite nach oben', moveDown: 'Seite nach unten', deletePage: 'Seite löschen',
  newCircuitPage: 'Neue Stromlaufplanseite', newDevice: 'Neues Betriebsmittel…', newCable: 'Neues Kabel…', titleBlock: 'Schriftfeld', fit: 'Seite einpassen', zoomIn: 'Vergrössern', zoomOut: 'Verkleinern',
  numberShort: 'Nummerieren', exportCsv: 'CSV exportieren…', untitled: 'Unbenannt', page: 'Seite', canvas: 'Zeichnungsseite', projectTree: 'Projekt',
  'left.pages': 'Seiten', 'left.devices': 'Betriebsmittel', 'left.cables': 'Kabel', pagesCount: '{n} Seiten', 'pagesCount.one': '1 Seite', devicesCount: '{n} Betriebsmittel', 'devicesCount.one': '1 Betriebsmittel',
  cablesCount: '{n} Kabel', 'cablesCount.one': '1 Kabel', errorsN: '{n} Fehler', 'errorsN.one': '1 Fehler',
  'pt.circuit': 'Stromlaufplan', 'pt.single_line': 'Übersichtsschaltplan', 'pt.distribution': 'Verteilerplan', 'pt.principle': 'Prinzipschaltbild', 'pt.terminal': 'Klemmenplan',
  'ptShort.circuit': 'SLP', 'ptShort.single_line': 'ÜSP', 'ptShort.distribution': 'VTP', 'ptShort.principle': 'PRI', 'ptShort.terminal': 'KLP',
  overviewNote: 'Übersichtsseite: Symbole sind Darstellungen von Betriebsmitteln; Drähte hier gehören nicht zu den elektrischen Potenzialen.',
  terminalNote: 'Aus den Verbindungen der gewählten Klemmleiste erzeugt; hier wird nichts gezeichnet.',
  'col.tag': 'Betriebsmittel', 'col.uses': 'Verwendet', 'col.cable': 'Kabel', 'col.coresUsed': 'Adern belegt',
  'col.severity': 'Schwere', 'col.message': 'Meldung', 'col.page': 'Seite', 'col.at': 'Ort',
  'col.pos': 'Pos.', 'col.qty': 'Menge', 'col.unit': 'Einheit', 'col.part': 'Artikel', 'col.component': 'Bauteil', 'col.description': 'Beschreibung', 'col.tags': 'Betriebsmittel',
  'col.number': 'Nummer', 'col.from': 'Von', 'col.to': 'Nach', 'col.net': 'Potenzial', 'col.potential': 'Name', 'col.core': 'Ader', 'col.cross_section': 'mm²', 'col.colour': 'Farbe',
  'col.strip': 'Leiste', 'col.terminal': 'Klemme', 'col.upper_target': 'Ziel oben', 'col.upper_wire': 'Draht', 'col.upper_cable': 'Kabel/Ader',
  'col.lower_target': 'Ziel unten', 'col.lower_wire': 'Draht', 'col.lower_cable': 'Kabel/Ader', 'col.wire': 'Draht', 'col.numbers': 'Drahtnummern', 'col.wires': 'Drähte',
  'col.pins': 'Anschlüsse', 'col.pages': 'Seiten', 'col.kind': 'Art',
  'tab.checks': 'Prüfungen', 'tab.wires': 'Drähte', 'tab.terminals': 'Klemmen', 'tab.cables': 'Kabel', 'tab.bom': 'Stückliste', 'tab.nets': 'Potenziale',
  'sev.all': 'Alle', 'sev.error': 'Fehler', 'sev.warning': 'Warnung', 'sev.info': 'Hinweis', filterSeverity: 'Nach Schwere filtern',
  noIssues: 'Keine Probleme gefunden', emptyReport: 'Nichts aufzulisten', calculating: 'Wird berechnet…', results: 'Ergebnisse',
  library: 'Symbolbibliothek', searchSymbols: 'Symbole suchen', properties: 'Eigenschaften',
  'cat.control': 'Steuerung', 'cat.power': 'Leistung', 'cat.loads': 'Verbraucher', 'cat.connections': 'Verbindungen', 'cat.overview': 'Übersicht und Prinzip',
  libNote: 'Für OpenSchema im Stil von IEC 60617 gezeichnete Symbole; nicht auf Normkonformität geprüft.',
  'field.position': 'Position', 'field.column': 'Seite.Spalte', 'field.rotation': 'Drehung', 'field.name': 'Name', 'field.terminal': 'Klemmennummer', 'field.label': 'Beschriftung',
  'field.device': 'Betriebsmittel', 'field.strip': 'Klemmleiste', 'field.pinLabels': 'Anschlussbezeichnungen', 'field.from': 'Von', 'field.to': 'Nach', 'field.potential': 'Potenzial',
  'field.number': 'Drahtnummer', 'field.locked': 'Gesperrt', 'field.crossSection': 'Querschnitt', 'field.colour': 'Farbe', 'field.bend': 'Verlauf',
  'field.pageNumber': 'Seitennummer', 'field.title': 'Titel', 'field.pageType': 'Seitentyp', 'field.projectName': 'Projektname',
  component: 'Bauteil', none: '(keines)', noComponent: '(keine Bauteildaten)', crossRefs: 'Querverweise', refTo: 'Darstellung',
  'contact.no': 'Schliesser', 'contact.nc': 'Öffner', 'contact.power_no': 'Hauptkontakte',
  wire: 'Draht', cable: 'Kabel', core: 'Ader', short: 'Kurzschluss', lockedHint: 'Nummer beibehalten', freeEnd: 'offenes Ende bei {x} / {y} mm',
  'bend.v': 'Zuerst senkrecht', 'bend.h': 'Zuerst waagrecht', pageProps: 'Seite',
  fieldValue: 'Wert von {f}', titleBlockNote: 'Die ersten sieben Felder werden im Schriftfeld gedruckt. Bezeichnungen und Werte lassen sich hier ändern; eine Seite kann einen Wert in der Projektdatei überschreiben.',
  editDeviceShort: 'Betriebsmittel bearbeiten', editCableShort: 'Kabel bearbeiten', editDevice: 'Betriebsmittel {t}', editCable: 'Kabel {t}',
  'aspect.function': 'Funktion (=)', 'aspect.location': 'Ort (+)', 'aspect.product': 'Produkt (-)', tagPreview: 'Kennzeichen',
  tagHelp: 'Referenzkennzeichen mit Funktions-, Orts- und Produktaspekt im Stil von IEC 81346, zum Beispiel =A1+C1-K1.',
  genericNote: 'Generische Beispieldaten, keine Produkte eines Herstellers.', description: 'Beschreibung', tagExists: '{t} existiert bereits',
  cores: 'Adern', coresHint: 'Durch Kommas getrennt', lengthM: 'Länge (m)', noCores: 'Ein Kabel braucht mindestens eine Ader',
  deleteDeviceTitle: '{t} löschen?', deleteDeviceBody: '{n} Symbole verlieren ihr Betriebsmittel. Die Symbole bleiben auf den Seiten.',
  deleteCableTitle: '{t} löschen?', deleteCableBody: 'Zugeordnete Drähte behalten ihre Verbindungen, verlieren aber die Aderzuordnung.',
  deletePageTitle: 'Seite {n} löschen?', deletePageBody: '{s} Symbole und {w} Drähte werden entfernt. Das lässt sich rückgängig machen.',
  discardTitle: 'Ungespeicherte Änderungen verwerfen?', discardBody: 'Das aktuelle Projekt hat ungespeicherte Änderungen.', discard: 'Verwerfen',
  overwriteTitle: 'Vorhandene Datei ersetzen?', overwriteBody: '{p} existiert und wird ersetzt.', overwrite: 'Ersetzen',
  failed: 'Aktion fehlgeschlagen', saved: 'Gespeichert', backupKept: 'vorherige Version als .bak behalten', opened: 'Geöffnet', cleared: '{n} Drahtnummern entfernt',
  numbered: 'Drähte nummeriert', numberedDetail: '{n} nummeriert, {c} geändert, {l} gesperrte behalten, {k} vorhandene behalten',
  exportedPdf: 'PDF mit {n} Seiten geschrieben', 'exportedPdf.one': 'PDF mit 1 Seite geschrieben', exportedDxf: '{n} DXF-Dateien geschrieben', 'exportedDxf.one': '1 DXF-Datei geschrieben', exportedCsv: 'CSV mit {n} Zeilen geschrieben',
  'path.open': 'Projekt öffnen', 'path.save': 'Projekt speichern unter', 'path.pdf': 'PDF exportieren', 'path.dxf': 'DXF exportieren', 'path.csv': 'Bericht als CSV exportieren',
  'pathAction.open': 'Öffnen', 'pathAction.save': 'Speichern', 'pathAction.pdf': 'Exportieren', 'pathAction.dxf': 'Exportieren', 'pathAction.csv': 'Exportieren',
  'pathHint.open': 'Eine OpenSchema-Projektdatei (.oschema).', 'pathHint.save': 'Wird zuerst in eine temporäre Datei geschrieben und dann umbenannt; die vorherige Version bleibt als .bak erhalten.',
  'pathHint.pdf': 'Vektor-PDF, A3 quer, eine Seite pro Zeichnungsseite.', 'pathHint.dxf': 'Pro Seite wird eine ASCII-DXF-R12-Datei in diesen Ordner geschrieben. Nicht in AutoCAD oder anderen CAD-Programmen geprüft.',
  'pathHint.csv': 'UTF-8, durch Kommas getrennt. Zellen, die mit = + - @ beginnen, erhalten ein Apostroph, damit Tabellenkalkulationen sie nicht als Formel ausführen.',
  file: 'Datei', folder: 'Ordner', absolutePath: 'Absoluter Pfad', browse: 'Durchsuchen…', report: 'Bericht', pagesToExport: 'Seiten', allPages: 'Alle Seiten', currentPage: 'Aktuelle Seite',
  numberTitle: 'Drähte nummerieren', numberRun: 'Nummerieren', scheme: 'Schema', 'scheme.potential': 'Pro Potenzial, Zähler', 'scheme.page_column': 'Pro Potenzial, Seite.Spalte.n', 'scheme.wire': 'Jeder Draht eine eigene Nummer',
  prefix: 'Präfix', start: 'Start', digits: 'Stellen', potentialNames: 'Potenzialnamen (L1, N, …) als Nummer verwenden', numberMode: 'Welche Drähte',
  'mode.new': 'Nur Drähte ohne Nummer', 'mode.all': 'Alle Drähte (gesperrte Nummern bleiben)', numberExample: 'Beispiel: {x}',
  numberHelp: 'Die Nummern stammen aus dem Verbindungsmodell: Drähte auf demselben Potenzial erhalten dieselbe Nummer. Die Reihenfolge folgt Seite, Spalte und Position, ein erneuter Lauf ergibt dasselbe Ergebnis.',
  placeHint: 'Klicken, um {s} zu platzieren · R dreht · Esc beendet', wireHint: 'Einen Anschlusspunkt und dann einen zweiten anklicken · Esc bricht ab',
  language: 'Sprache', theme: 'Darstellung', 'theme.system': 'Wie System', 'theme.light': 'Hell', 'theme.dark': 'Dunkel', version: 'OpenSchema {v}',
  aboutNote: 'Prototyp. Keine Konformität mit IEC, EN oder NIN behauptet; jede Zeichnung selbst prüfen.', cancel: 'Abbrechen', close: 'Schliessen', save: 'Speichern',
  resizeLeft: 'Projektbereich anpassen', resizeRight: 'Bibliotheksbereich anpassen', resizeBottom: 'Ergebnisbereich anpassen',
  sbPage: 'Seite {n} ({i}/{c})', sbCursor: 'x {x}  y {y} mm · Spalte {c}', sbNoCursor: 'x –  y –', sbCounts: '{s} Symbole · {w} Drähte · {n} Potenziale · {d} Betriebsmittel',
  sbChecks: '{e} Fehler · {w} Warnungen', sbNumbered: '{n} von {t} Drähten nummeriert', sbAnalysis: 'Analyse {ms} ms', desktop: 'Desktop', browserBridge: 'Browser (Entwicklungsbrücke)',
  'chk.unknown_symbol': 'Unbekanntes Symbol {symbol}', 'chk.duplicate_id': 'Objekt-ID {key} kommt zweimal vor', 'chk.dangling_wire': 'Draht endet im Leeren',
  'chk.broken_reference': 'Draht verweist auf fehlenden Anschlusspunkt {sym}:{pin}', 'chk.unknown_device': 'Symbol verweist auf fehlendes Betriebsmittel',
  'chk.no_device': 'Symbol ohne Betriebsmittel', 'chk.missing_terminal_number': 'Klemme ohne Nummer', 'chk.dangling_link': 'Seitenverweis {name} ohne Gegenstück',
  'chk.unnamed_potential': 'Potenzialsymbol ohne Namen', 'chk.unconnected_pin': 'Anschlusspunkt {tag}:{pin} ist nicht verbunden',
  'chk.contact_without_main': 'Kontakt {tag} ohne Spule oder Hauptfunktion', 'chk.duplicate_cable': 'Kabelkennzeichen {tag} doppelt verwendet',
  'chk.duplicate_identifier': 'Kennzeichen {tag} von mehreren Objekten verwendet', 'chk.multiple_main': '{tag} hat mehr als eine Hauptdarstellung',
  'chk.duplicate_terminal': 'Klemme {tag} doppelt platziert', 'chk.unknown_component': '{tag}: Bauteil {component} nicht in der Datenbank',
  'chk.no_component': '{tag}: keine Bauteildaten, Kontakte können nicht gezählt werden', 'chk.too_many_contacts': '{tag}: {used} {kind}-Kontakte verwendet, Bauteil hat {allowed}',
  'chk.short_circuit': 'Kurzschluss zwischen {names}', 'chk.unknown_cable': 'Draht verweist auf fehlendes Kabel', 'chk.unknown_core': 'Kabel {tag} hat keine Ader {core}',
  'chk.core_overuse': 'Ader {core} von {tag} ist {count} Drähten zugeordnet', 'chk.duplicate_wire_number': 'Drahtnummer {number} auf {count} Potenzialen verwendet',
  'chk.locked_number_conflict': 'Verschiedene gesperrte Nummern auf einem Potenzial: {numbers}',
  'kind.no': 'S', 'kind.nc': 'Ö', 'kind.power_no': 'Haupt',
  'err.invalid': 'Ungültiger Wert für {field}', 'err.required': '{field} ist erforderlich', 'err.not_found': 'Nicht gefunden: {key}', 'err.io': 'Dateifehler: {message}',
  'err.wrong_format': 'Das ist kein OpenSchema-Projekt', 'err.newer_format': 'Das Projekt stammt von einem neueren OpenSchema (Format {version})', 'err.not_json': 'Die Datei ist kein gültiges JSON',
  'err.invalid_project': 'Die Projektdatei ist beschädigt: {detail}', 'err.not_absolute': 'Kein absoluter Pfad: {path}', 'err.not_a_file': 'Keine Datei: {path}', 'err.not_a_folder': 'Kein Ordner: {path}',
  'err.too_large': 'Die Datei ist grösser als {max} MiB', 'err.exists': 'Die Datei existiert: {path}', 'err.no_pages': 'Das Projekt hat keine Seiten', 'err.unknown_command': 'Unbekannter Befehl',
  'err.unreachable': 'Der OpenSchema-Dienst ist nicht erreichbar', 'err.desktop_only': 'Nur in der Desktop-App verfügbar',
};

export const dicts = { en, de };
export type Lang = keyof typeof dicts;

export function initialLang(): Lang {
  const saved = localStorage.getItem('openschema.lang');
  if (saved === 'de' || saved === 'en') return saved;
  return navigator.language?.toLowerCase().startsWith('de') ? 'de' : 'en';
}

export function translate(lang: Lang, k: Key | string, v?: Record<string, string | number>): string {
  const one = `${k}.one`;
  const key = (v && String(v.n) === '1' && one in en ? one : k) as Key;
  let s: string = dicts[lang][key] ?? en[key] ?? k;
  if (v) for (const [a, b] of Object.entries(v)) s = s.replaceAll(`{${a}}`, String(b));
  return s;
}

export function translateError(lang: Lang, e: Pick<ApiError, 'code' | 'message' | 'params'>): string {
  const key = `err.${e.code}`;
  if (!(key in en)) return e.message;
  const v: Record<string, string | number> = { message: e.message };
  for (const [k, x] of Object.entries(e.params ?? {})) if (typeof x === 'number' || typeof x === 'string') v[k] = x;
  return translate(lang, key, v);
}

export function checkText(lang: Lang, i: Pick<Issue, 'code' | 'params'>): string {
  const v: Record<string, string | number> = {};
  for (const [k, x] of Object.entries(i.params ?? {})) if (typeof x === 'number' || typeof x === 'string') v[k] = x;
  if (typeof v.kind === 'string') v.kind = translate(lang, `kind.${v.kind}`);
  for (const k of ['tag', 'name']) if (k in v && v[k] === '') v[k] = '?';
  const key = `chk.${i.code}`;
  return key in en ? translate(lang, key, v) : i.code;
}

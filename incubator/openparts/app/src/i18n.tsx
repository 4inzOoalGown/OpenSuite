import type { ApiError } from './api';
import { fmtQty, type Locale } from './model';

const en = {
  search: 'Search or scan', searchPlaceholder: 'Search or scan a code', newArticle: 'New article', import: 'Import', export: 'Export', backup: 'Backup', settings: 'Settings',
  importCsv: 'Import CSV', navigation: 'Navigation', 'nav.inventory': 'Inventory', 'nav.master': 'Master data', 'nav.categories': 'Categories',
  'view.articles': 'Articles', 'view.low': 'Below minimum', 'view.movements': 'Movements', 'view.archived': 'Archived', 'view.locations': 'Locations', 'view.suppliers': 'Suppliers',
  'empty.articles': 'No articles yet', 'empty.low': 'No article is below its minimum stock', 'empty.archived': 'No archived articles', 'empty.movements': 'No stock movements yet',
  'empty.locations': 'No locations yet', 'empty.suppliers': 'No suppliers yet',
  emptyArticlesHint: 'Create an article or import a CSV file. Stock is booked with receipts, issues, adjustments and transfers.',
  emptyLocationsHint: 'A location is a shelf, cabinet, drawer or vehicle. Stock is kept per location.',
  noMatch: 'No articles match the filter', countOf: '{n} entries', truncated: 'Only the first {n} rows are shown. Narrow the search.',
  filterCategory: 'Filter by category', filterLocation: 'Filter by location', filterKind: 'Filter by movement type', allCategories: 'All categories', allLocations: 'All locations', allKinds: 'All movement types',
  printLabels: 'Print labels', printListHint: 'Print a label for every article in the list (up to 200)',
  'col.number': 'Number', 'col.name': 'Name', 'col.category': 'Category', 'col.place': 'Location / bin', 'col.stock': 'Stock', 'col.min': 'Min.', 'col.shortfall': 'Missing',
  'col.unit': 'Unit', 'col.price': 'Price', 'col.supplier': 'Supplier', 'col.time': 'Time', 'col.kind': 'Type', 'col.qty': 'Quantity', 'col.from': 'From', 'col.to': 'To',
  'col.reasonRef': 'Reason / reference', 'col.withStock': 'Articles with stock', 'col.movements': 'Movements', 'col.articles': 'Articles', 'col.change': 'Change', 'col.balance': 'Balance',
  'col.where': 'Where / why', 'col.line': 'Line', 'col.action': 'Action', 'col.opening': 'Opening stock', 'col.problems': 'Problems',
  'kind.receipt': 'Receipt', 'kind.issue': 'Issue', 'kind.adjustment': 'Adjustment', 'kind.transfer': 'Transfer',
  'book.receipt': 'Book receipt', 'book.issue': 'Book issue', 'book.adjustment': 'Book adjustment', 'book.transfer': 'Book transfer',
  'keys.receipt': 'Alt+R', 'keys.issue': 'Alt+I', 'keys.adjustment': 'Alt+A', 'keys.transfer': 'Alt+T',
  'done.receipt': '{q} {u} of {n} received. Stock now {s} {u}.', 'done.issue': '{q} {u} of {n} issued. Stock now {s} {u}.',
  'done.adjustment': '{n} adjusted by {q} {u}. Stock now {s} {u}.', 'done.transfer': '{q} {u} of {n} transferred.',
  booked: 'Movement booked', movementKind: 'Movement type', inStock: '{q} {u} in stock', needLocation: 'Create a location first (Master data, Locations).',
  noStockAnywhere: 'This article has no stock at any location.', fromLocation: 'From location', toLocation: 'To location', choose: 'Choose…',
  countedQty: 'Counted quantity', adjustHint: 'Booked now: {c} {u}. Change: {d} {u}.', available: '{q} {u} available', reasonHint: 'Required. Saved in the journal.',
  unitPrice: 'Unit price ({c}, optional)', referenceIssue: 'Reference (job, vehicle, order)',
  'reason.stocktake': 'Stocktake', 'reason.damaged': 'Damaged', 'reason.lost': 'Lost', 'reason.found': 'Found', 'reason.correction': 'Booking correction',
  invalidQty: 'Enter a number with at most 3 decimals', invalidPrice: 'Enter an amount with at most 2 decimals',
  'field.number': 'Article number', 'field.name': 'Name', 'field.category': 'Category', 'field.manufacturer': 'Manufacturer', 'field.manufacturer_number': 'Manufacturer part number',
  'field.supplier': 'Supplier', 'field.supplier_id': 'Supplier', 'field.supplier_number': 'Supplier order number', 'field.unit': 'Unit', 'field.location': 'Location', 'field.location_id': 'Location',
  'field.bin': 'Bin', 'field.min_stock': 'Minimum stock', 'field.price': 'Price', 'field.currency': 'Currency', 'field.barcode': 'Barcode / EAN', 'field.notes': 'Notes',
  'field.stock': 'Opening stock', 'field.qty': 'Quantity', 'field.reason': 'Reason', 'field.reference': 'Reference', 'field.note': 'Note', 'field.code': 'Code',
  'field.description': 'Description', 'field.contact': 'Contact person', 'field.email': 'E-mail', 'field.phone': 'Phone', 'field.website': 'Website', 'field.kind': 'Movement type',
  'field.article_id': 'Article', 'field.to_location_id': 'Target location', 'field.from_location_id': 'Source location', 'field.counted': 'Counted quantity', 'field.delta': 'Change',
  'field.unit_price': 'Unit price', 'field.path': 'File', 'field.dir': 'Folder', 'field.size': 'Label size', 'field.format': 'Format', 'field.delimiter': 'Separator', 'field.id': 'Entry',
  'what.article': 'Article', 'what.location': 'Location', 'what.supplier': 'Supplier', 'what.movement': 'Movement',
  barcodeHint: 'Optional manufacturer code. Scanning finds the article by this code or by its number.',
  none: '(none)', save: 'Save', cancel: 'Cancel', close: 'Close', ok: 'OK', edit: 'Edit', delete: 'Delete', browse: 'Browse', print: 'Print',
  editArticleTitle: 'Edit article {n}', editLocation: 'Edit location', newLocation: 'New location', editSupplier: 'Edit supplier', newSupplier: 'New supplier',
  codeHint: 'Short unique code, for example SHELF-A or VAN.',
  details: 'Details', selectArticle: 'Select an article to see its stock, history and label.', selectLocation: 'Select a location.', selectSupplier: 'Select a supplier.',
  selectArticleFirst: 'Select an article first', stockActions: 'Stock movements',
  'tab.details': 'Details', 'tab.stock': 'Stock', 'tab.history': 'History', 'tab.label': 'Label',
  archived: 'Archived', belowMin: 'Below minimum', unarchive: 'Restore from archive', archive: 'Archive', notSet: 'not set', noPrice: 'unavailable: no price set',
  stockValue: 'Stock value', changed: 'Changed', total: 'Total', noStock: 'No stock at any location.', noHistory: 'No movements yet.',
  labelSize: 'Label size', labelAlt: 'Label for {n}', qrAlt: 'QR code for {n}', labelNote: 'The QR code contains the article number {c}. A scanner in keyboard mode types it and OpenParts opens the article.',
  labelFolder: 'Folder for label files', saveSvg: 'Save SVG', savePng: 'Save PNG', saveCode128Png: 'Save barcode PNG', labelCode: 'Codes on the label', 'code.qr': 'QR code', 'code.qr_code128': 'QR + Code128',
  code128Info: 'Code128-B with the article number {c}: check value {k}, {n} modules, bar module {m} mm.', code128Narrow: 'The bars are narrower than 0.19 mm; choose a larger label.', code128Unavailable: 'Code128 unavailable for this article: {r}. The label has the QR code only.', code128Missing: 'Labels without Code128 (article number not printable ASCII), QR code only: {n}', code128Untested: 'Not verified with a real barcode scanner or label printer.', labelSaved: 'Label saved', showLabel: 'Show label', showHistory: 'Show history',
  articlesHere: 'Articles at this location', articlesFromSupplier: 'Articles from this supplier', nothingHere: 'None.',
  deleteLocationTitle: 'Delete location {c}?', deleteLocationBody: 'Only possible while no movement and no article refers to it.',
  deleteSupplierTitle: 'Delete supplier {n}?', deleteSupplierBody: 'Only possible while no article refers to this supplier.',
  deleteArticleTitle: 'Delete article {n}?', deleteArticleBody: 'Only articles without stock movements can be deleted. This cannot be undone.',
  deletedMsg: '{n} deleted', archivedMsg: '{n} archived', unarchivedMsg: '{n} restored from archive', savedArticle: '{n} saved',
  failed: 'Action failed', scanFound: 'Scanned: {n}', scanNotFound: 'No article with the code {c}',
  journalNote: 'Append-only journal. Corrections are new movements.',
  importTitle: 'Import articles from CSV', importHelp: 'Columns: number and name are required; category, manufacturer, supplier, unit, location, bin, min_stock, price, currency, barcode, notes and stock (opening stock for new articles) are optional. Separator , or ; and UTF-8 text.',
  csvFile: 'CSV file', csvPlaceholder: 'Path of the CSV file', checkFile: 'Check file', importN: 'Import {n} rows', importAtomic: 'Nothing is written until you import. All rows are imported or none.',
  importReady: 'Ready: {c} new, {u} updated, {s} with opening stock', importBlocked: '{n} problems. Fix the file and check it again; nothing was written.',
  importFileInfo: '{f}, separator {d}, {n} rows', newLocations: 'New locations: {l}', newSuppliers: 'New suppliers: {l}', ignoredColumns: 'Ignored columns: {l}',
  onlyErrors: 'Only rows with problems', rowError: 'Error', 'action.create': 'New', 'action.update': 'Update',
  importDone: '{c} new, {u} updated, {s} opening stock bookings', importedTitle: 'Import finished',
  exportTitle: 'Export CSV', exportWhat: 'Content', 'export.articles': 'Articles (all fields, total stock)', 'export.stock': 'Stock per location', 'export.movements': 'Movement journal',
  targetFolder: 'Target folder', folderPlaceholder: 'Path of a folder', exportHint: 'A new file with date and time in its name is created. Existing files are never overwritten.',
  delimiter: 'CSV separator', delimiterHint: 'Semicolon suits Excel with Swiss or German settings.', 'delim.comma': 'Comma (,)', 'delim.semicolon': 'Semicolon (;)', exported: '{n} rows exported',
  backupTitle: 'Backup and restore', createBackup: 'Create backup', restoreBackup: 'Restore backup', backupFolder: 'Backup folder', backupFile: 'Backup file',
  backupHelp: 'Copies the database with the SQLite backup API into a new file, then opens the copy and runs an integrity check.',
  restoreHelp: 'The file is copied and checked first (integrity check, OpenParts format, stock against the journal). Only then is the current state saved as a safety copy and replaced.',
  backupPlaceholder: 'Path of an OpenParts backup file', restoreEllipsis: 'Restore…', restore: 'Restore', backupCreated: 'Backup created',
  backupDone: '{p} ({a} articles, {m} movements), verified', restoreConfirmTitle: 'Replace all data with the backup?',
  restoreConfirmBody: 'All articles, locations, suppliers and movements are replaced by the content of {p}. The current state is kept as a safety copy.',
  restored: 'Restored: {a} articles, {m} movements', safetyCopy: 'Previous state saved as {p}',
  language: 'Language', theme: 'Appearance', 'theme.system': 'Follow system', 'theme.light': 'Light', 'theme.dark': 'Dark', database: 'Database', version: 'Version {v}',
  resizeNav: 'Resize navigation', resizeDetails: 'Resize details',
  sbDatabase: 'Database: {p}', sbLoading: 'Opening database…', sbArticles: '{n} articles', sbLow: '{n} below minimum', sbValue: 'Stock value: {v}',
  noValue: 'unavailable: no priced stock', unpriced: '{n} without price',
  checkPending: 'Journal check pending', checkOkAt: 'Journal check passed {d}', checkBadShort: 'Journal check: {d} problems', checkHint: 'Compare stock with the movement journal and run the SQLite integrity check',
  checkOk: 'Journal check passed', checkBad: 'Journal check found problems', checkDetail: '{m} movements, {d} stock differences, {i} integrity problems',
  'err.invalid': 'Invalid value for {field}', 'err.required': '{field} is required', 'err.not_found': '{what} not found', 'err.busy': 'The database is busy. Try again.',
  'err.db': 'Database error: {message}', 'err.io': 'File error: {message}', 'err.invalid_number': '{field}: enter a number with at most {scale} decimals',
  'err.too_long': '{field}: at most {max} characters', 'err.currency': 'Currency must be CHF or EUR, not {value}', 'err.duplicate': '{field} {value} already exists',
  'err.duplicate_barcode': 'Barcode {value} is already used by {other}', 'err.has_movements': '{number} has {count} movements and cannot be deleted. Archive it instead.',
  'err.in_use': 'Still used by {movements} movements and {articles} articles', 'err.same_location': 'Choose two different locations',
  'err.reason_required': 'An adjustment needs a reason', 'err.negative': '{field} must not be negative', 'err.no_change': 'The counted quantity equals the booked stock; nothing to adjust',
  'err.not_positive': 'The quantity must be greater than zero',
  'err.insufficient_stock': 'Not enough stock of {number} at {location}: {available} {unit} available, {requested} {unit} requested',
  'err.newer_schema': 'The file was written by a newer OpenParts version', 'err.not_openparts': 'The file is not an OpenParts database',
  'err.not_database': 'The file is not a readable SQLite database', 'err.integrity': 'Integrity check failed: {detail}',
  'err.journal_mismatch': 'The stock in the file does not match its movement journal ({count} differences)', 'err.same_file': 'This is the database in use; choose a backup file',
  'err.not_a_file': '{path} is not a file', 'err.too_large': 'The file is larger than 20 MiB', 'err.encoding': 'The file is not UTF-8 text. Save it as "CSV UTF-8".',
  'err.folder': 'The folder {path} does not exist or is not a folder', 'err.import_errors': 'The file has problems; nothing was imported',
  'err.unknown_command': 'Unknown command {command}', 'err.restore_failed': 'The restored data failed its check; the previous state was put back',
  'err.qr': 'The text cannot be encoded as a QR code', 'err.code128': 'character {char} at position {position} is not printable ASCII (Code128-B)', 'err.png': 'The PNG file could not be written', 'err.duplicate_in_file': '{field} appears twice in the file (first in line {line})',
  'err.columns': '{found} fields instead of {expected}', 'err.location_required': 'Opening stock needs a location',
  'err.stock_existing': 'The article already exists; change its stock with a movement, not with an import',
  'err.missing_column': 'The column {column} is missing', 'err.duplicate_column': 'The column {column} appears twice', 'err.empty': 'The file has no data rows',
  'err.too_many_rows': 'The file has more than 50’000 rows', 'err.csv': 'The CSV file cannot be read: {message}',
  'err.unreachable': 'The OpenParts service cannot be reached', 'err.desktop_only': 'Only available in the desktop app', 'err.other': '{message}',
} as const;

export type Key = keyof typeof en;
export type Tr = (k: Key, v?: Record<string, string | number>) => string;

const de: Record<Key, string> = {
  search: 'Suchen oder scannen', searchPlaceholder: 'Suchen oder Code scannen', newArticle: 'Neuer Artikel', import: 'Import', export: 'Export', backup: 'Sicherung', settings: 'Einstellungen',
  importCsv: 'CSV importieren', navigation: 'Navigation', 'nav.inventory': 'Lager', 'nav.master': 'Stammdaten', 'nav.categories': 'Kategorien',
  'view.articles': 'Artikel', 'view.low': 'Unter Mindestbestand', 'view.movements': 'Bewegungen', 'view.archived': 'Archiviert', 'view.locations': 'Lagerorte', 'view.suppliers': 'Lieferanten',
  'empty.articles': 'Noch keine Artikel', 'empty.low': 'Kein Artikel ist unter dem Mindestbestand', 'empty.archived': 'Keine archivierten Artikel', 'empty.movements': 'Noch keine Lagerbewegungen',
  'empty.locations': 'Noch keine Lagerorte', 'empty.suppliers': 'Noch keine Lieferanten',
  emptyArticlesHint: 'Erfassen Sie einen Artikel oder importieren Sie eine CSV-Datei. Bestand wird mit Eingängen, Ausgängen, Korrekturen und Umlagerungen gebucht.',
  emptyLocationsHint: 'Ein Lagerort ist ein Regal, Schrank, eine Schublade oder ein Fahrzeug. Der Bestand wird pro Lagerort geführt.',
  noMatch: 'Kein Artikel entspricht dem Filter', countOf: '{n} Einträge', truncated: 'Nur die ersten {n} Zeilen werden angezeigt. Schränken Sie die Suche ein.',
  filterCategory: 'Nach Kategorie filtern', filterLocation: 'Nach Lagerort filtern', filterKind: 'Nach Bewegungsart filtern', allCategories: 'Alle Kategorien', allLocations: 'Alle Lagerorte', allKinds: 'Alle Bewegungsarten',
  printLabels: 'Etiketten drucken', printListHint: 'Für jeden Artikel der Liste ein Etikett drucken (höchstens 200)',
  'col.number': 'Nummer', 'col.name': 'Bezeichnung', 'col.category': 'Kategorie', 'col.place': 'Lagerort / Fach', 'col.stock': 'Bestand', 'col.min': 'Min.', 'col.shortfall': 'Fehlmenge',
  'col.unit': 'Einh.', 'col.price': 'Preis', 'col.supplier': 'Lieferant', 'col.time': 'Zeit', 'col.kind': 'Art', 'col.qty': 'Menge', 'col.from': 'Von', 'col.to': 'Nach',
  'col.reasonRef': 'Grund / Referenz', 'col.withStock': 'Artikel mit Bestand', 'col.movements': 'Bewegungen', 'col.articles': 'Artikel', 'col.change': 'Menge', 'col.balance': 'Saldo',
  'col.where': 'Wo / warum', 'col.line': 'Zeile', 'col.action': 'Aktion', 'col.opening': 'Anfangsbestand', 'col.problems': 'Probleme',
  'kind.receipt': 'Eingang', 'kind.issue': 'Ausgang', 'kind.adjustment': 'Korrektur', 'kind.transfer': 'Umlagerung',
  'book.receipt': 'Eingang buchen', 'book.issue': 'Ausgang buchen', 'book.adjustment': 'Korrektur buchen', 'book.transfer': 'Umlagerung buchen',
  'keys.receipt': 'Alt+R', 'keys.issue': 'Alt+I', 'keys.adjustment': 'Alt+A', 'keys.transfer': 'Alt+T',
  'done.receipt': '{q} {u} von {n} eingebucht. Bestand jetzt {s} {u}.', 'done.issue': '{q} {u} von {n} ausgebucht. Bestand jetzt {s} {u}.',
  'done.adjustment': '{n} um {q} {u} korrigiert. Bestand jetzt {s} {u}.', 'done.transfer': '{q} {u} von {n} umgelagert.',
  booked: 'Bewegung gebucht', movementKind: 'Bewegungsart', inStock: '{q} {u} an Lager', needLocation: 'Erfassen Sie zuerst einen Lagerort (Stammdaten, Lagerorte).',
  noStockAnywhere: 'Dieser Artikel hat an keinem Lagerort Bestand.', fromLocation: 'Von Lagerort', toLocation: 'Nach Lagerort', choose: 'Auswählen…',
  countedQty: 'Gezählte Menge', adjustHint: 'Gebucht: {c} {u}. Änderung: {d} {u}.', available: '{q} {u} verfügbar', reasonHint: 'Pflichtfeld. Wird im Journal gespeichert.',
  unitPrice: 'Stückpreis ({c}, optional)', referenceIssue: 'Referenz (Auftrag, Fahrzeug, Bestellung)',
  'reason.stocktake': 'Inventur', 'reason.damaged': 'Beschädigt', 'reason.lost': 'Verloren', 'reason.found': 'Gefunden', 'reason.correction': 'Buchungsfehler',
  invalidQty: 'Geben Sie eine Zahl mit höchstens 3 Dezimalstellen ein', invalidPrice: 'Geben Sie einen Betrag mit höchstens 2 Dezimalstellen ein',
  'field.number': 'Artikelnummer', 'field.name': 'Bezeichnung', 'field.category': 'Kategorie', 'field.manufacturer': 'Hersteller', 'field.manufacturer_number': 'Herstellernummer',
  'field.supplier': 'Lieferant', 'field.supplier_id': 'Lieferant', 'field.supplier_number': 'Bestellnummer beim Lieferanten', 'field.unit': 'Einheit', 'field.location': 'Lagerort', 'field.location_id': 'Lagerort',
  'field.bin': 'Fach', 'field.min_stock': 'Mindestbestand', 'field.price': 'Preis', 'field.currency': 'Währung', 'field.barcode': 'Barcode / EAN', 'field.notes': 'Notizen',
  'field.stock': 'Anfangsbestand', 'field.qty': 'Menge', 'field.reason': 'Grund', 'field.reference': 'Referenz', 'field.note': 'Bemerkung', 'field.code': 'Kürzel',
  'field.description': 'Beschreibung', 'field.contact': 'Kontaktperson', 'field.email': 'E-Mail', 'field.phone': 'Telefon', 'field.website': 'Website', 'field.kind': 'Bewegungsart',
  'field.article_id': 'Artikel', 'field.to_location_id': 'Ziel-Lagerort', 'field.from_location_id': 'Quell-Lagerort', 'field.counted': 'Gezählte Menge', 'field.delta': 'Änderung',
  'field.unit_price': 'Stückpreis', 'field.path': 'Datei', 'field.dir': 'Ordner', 'field.size': 'Etikettengrösse', 'field.format': 'Format', 'field.delimiter': 'Trennzeichen', 'field.id': 'Eintrag',
  'what.article': 'Artikel', 'what.location': 'Lagerort', 'what.supplier': 'Lieferant', 'what.movement': 'Bewegung',
  barcodeHint: 'Optionaler Herstellercode. Beim Scannen wird der Artikel über diesen Code oder seine Nummer gefunden.',
  none: '(keiner)', save: 'Speichern', cancel: 'Abbrechen', close: 'Schliessen', ok: 'OK', edit: 'Bearbeiten', delete: 'Löschen', browse: 'Durchsuchen', print: 'Drucken',
  editArticleTitle: 'Artikel {n} bearbeiten', editLocation: 'Lagerort bearbeiten', newLocation: 'Neuer Lagerort', editSupplier: 'Lieferant bearbeiten', newSupplier: 'Neuer Lieferant',
  codeHint: 'Kurzes, eindeutiges Kürzel, zum Beispiel REGAL-A oder BUS.',
  details: 'Details', selectArticle: 'Wählen Sie einen Artikel, um Bestand, Verlauf und Etikett zu sehen.', selectLocation: 'Wählen Sie einen Lagerort.', selectSupplier: 'Wählen Sie einen Lieferanten.',
  selectArticleFirst: 'Wählen Sie zuerst einen Artikel', stockActions: 'Lagerbewegungen',
  'tab.details': 'Details', 'tab.stock': 'Bestand', 'tab.history': 'Verlauf', 'tab.label': 'Etikett',
  archived: 'Archiviert', belowMin: 'Unter Minimum', unarchive: 'Aus dem Archiv holen', archive: 'Archivieren', notSet: 'nicht gesetzt', noPrice: 'nicht verfügbar: kein Preis erfasst',
  stockValue: 'Lagerwert', changed: 'Geändert', total: 'Total', noStock: 'An keinem Lagerort Bestand.', noHistory: 'Noch keine Bewegungen.',
  labelSize: 'Etikettengrösse', labelAlt: 'Etikett für {n}', qrAlt: 'QR-Code für {n}', labelNote: 'Der QR-Code enthält die Artikelnummer {c}. Ein Scanner im Tastaturmodus tippt sie ein, und OpenParts öffnet den Artikel.',
  labelFolder: 'Ordner für Etikettendateien', saveSvg: 'SVG speichern', savePng: 'PNG speichern', saveCode128Png: 'Strichcode als PNG speichern', labelCode: 'Codes auf dem Etikett', 'code.qr': 'QR-Code', 'code.qr_code128': 'QR + Code128',
  code128Info: 'Code128-B mit der Artikelnummer {c}: Prüfwert {k}, {n} Module, Modulbreite {m} mm.', code128Narrow: 'Die Striche sind schmaler als 0.19 mm; wählen Sie ein grösseres Etikett.', code128Unavailable: 'Code128 für diesen Artikel nicht verfügbar: {r}. Das Etikett hat nur den QR-Code.', code128Missing: 'Etiketten ohne Code128 (Artikelnummer nicht druckbares ASCII), nur QR-Code: {n}', code128Untested: 'Nicht mit einem echten Strichcode-Scanner oder Etikettendrucker geprüft.', labelSaved: 'Etikett gespeichert', showLabel: 'Etikett anzeigen', showHistory: 'Verlauf anzeigen',
  articlesHere: 'Artikel an diesem Lagerort', articlesFromSupplier: 'Artikel dieses Lieferanten', nothingHere: 'Keine.',
  deleteLocationTitle: 'Lagerort {c} löschen?', deleteLocationBody: 'Nur möglich, solange keine Bewegung und kein Artikel darauf verweist.',
  deleteSupplierTitle: 'Lieferant {n} löschen?', deleteSupplierBody: 'Nur möglich, solange kein Artikel auf diesen Lieferanten verweist.',
  deleteArticleTitle: 'Artikel {n} löschen?', deleteArticleBody: 'Nur Artikel ohne Lagerbewegungen lassen sich löschen. Das lässt sich nicht rückgängig machen.',
  deletedMsg: '{n} gelöscht', archivedMsg: '{n} archiviert', unarchivedMsg: '{n} aus dem Archiv geholt', savedArticle: '{n} gespeichert',
  failed: 'Aktion fehlgeschlagen', scanFound: 'Gescannt: {n}', scanNotFound: 'Kein Artikel mit dem Code {c}',
  journalNote: 'Journal ohne Änderungen oder Löschungen. Korrekturen sind neue Bewegungen.',
  importTitle: 'Artikel aus CSV importieren', importHelp: 'Spalten: number und name sind Pflicht; category, manufacturer, supplier, unit, location, bin, min_stock, price, currency, barcode, notes und stock (Anfangsbestand für neue Artikel) sind optional. Deutsche Spaltennamen wie Nummer, Bezeichnung, Lagerort, Bestand werden erkannt. Trennzeichen , oder ; und UTF-8-Text.',
  csvFile: 'CSV-Datei', csvPlaceholder: 'Pfad der CSV-Datei', checkFile: 'Datei prüfen', importN: '{n} Zeilen importieren', importAtomic: 'Erst beim Import wird geschrieben. Es werden alle Zeilen importiert oder keine.',
  importReady: 'Bereit: {c} neu, {u} aktualisiert, {s} mit Anfangsbestand', importBlocked: '{n} Probleme. Korrigieren Sie die Datei und prüfen Sie erneut; es wurde nichts geschrieben.',
  importFileInfo: '{f}, Trennzeichen {d}, {n} Zeilen', newLocations: 'Neue Lagerorte: {l}', newSuppliers: 'Neue Lieferanten: {l}', ignoredColumns: 'Nicht verwendete Spalten: {l}',
  onlyErrors: 'Nur Zeilen mit Problemen', rowError: 'Fehler', 'action.create': 'Neu', 'action.update': 'Ändern',
  importDone: '{c} neu, {u} aktualisiert, {s} Anfangsbestände gebucht', importedTitle: 'Import abgeschlossen',
  exportTitle: 'CSV exportieren', exportWhat: 'Inhalt', 'export.articles': 'Artikel (alle Felder, Gesamtbestand)', 'export.stock': 'Bestand pro Lagerort', 'export.movements': 'Bewegungsjournal',
  targetFolder: 'Zielordner', folderPlaceholder: 'Pfad eines Ordners', exportHint: 'Es wird eine neue Datei mit Datum und Zeit im Namen angelegt. Bestehende Dateien werden nie überschrieben.',
  delimiter: 'CSV-Trennzeichen', delimiterHint: 'Strichpunkt passt zu Excel mit Schweizer oder deutschen Einstellungen.', 'delim.comma': 'Komma (,)', 'delim.semicolon': 'Strichpunkt (;)', exported: '{n} Zeilen exportiert',
  backupTitle: 'Sichern und wiederherstellen', createBackup: 'Sicherung erstellen', restoreBackup: 'Sicherung wiederherstellen', backupFolder: 'Ordner für Sicherungen', backupFile: 'Sicherungsdatei',
  backupHelp: 'Kopiert die Datenbank mit der SQLite-Backup-Schnittstelle in eine neue Datei, öffnet die Kopie und führt eine Integritätsprüfung durch.',
  restoreHelp: 'Die Datei wird zuerst kopiert und geprüft (Integrität, OpenParts-Format, Bestand gegen das Journal). Erst dann wird der aktuelle Stand als Sicherheitskopie abgelegt und ersetzt.',
  backupPlaceholder: 'Pfad einer OpenParts-Sicherung', restoreEllipsis: 'Wiederherstellen…', restore: 'Wiederherstellen', backupCreated: 'Sicherung erstellt',
  backupDone: '{p} ({a} Artikel, {m} Bewegungen), geprüft', restoreConfirmTitle: 'Alle Daten durch die Sicherung ersetzen?',
  restoreConfirmBody: 'Alle Artikel, Lagerorte, Lieferanten und Bewegungen werden durch den Inhalt von {p} ersetzt. Der aktuelle Stand bleibt als Sicherheitskopie erhalten.',
  restored: 'Wiederhergestellt: {a} Artikel, {m} Bewegungen', safetyCopy: 'Bisheriger Stand gesichert als {p}',
  language: 'Sprache', theme: 'Darstellung', 'theme.system': 'Wie System', 'theme.light': 'Hell', 'theme.dark': 'Dunkel', database: 'Datenbank', version: 'Version {v}',
  resizeNav: 'Navigation anpassen', resizeDetails: 'Details anpassen',
  sbDatabase: 'Datenbank: {p}', sbLoading: 'Datenbank wird geöffnet…', sbArticles: '{n} Artikel', sbLow: '{n} unter Minimum', sbValue: 'Lagerwert: {v}',
  noValue: 'nicht verfügbar: kein Bestand mit Preis', unpriced: '{n} ohne Preis',
  checkPending: 'Journalprüfung ausstehend', checkOkAt: 'Journalprüfung bestanden {d}', checkBadShort: 'Journalprüfung: {d} Probleme', checkHint: 'Bestand mit dem Bewegungsjournal vergleichen und SQLite-Integritätsprüfung ausführen',
  checkOk: 'Journalprüfung bestanden', checkBad: 'Journalprüfung hat Probleme gefunden', checkDetail: '{m} Bewegungen, {d} Bestandsabweichungen, {i} Integritätsprobleme',
  'err.invalid': 'Ungültiger Wert für {field}', 'err.required': '{field} ist erforderlich', 'err.not_found': '{what} nicht gefunden', 'err.busy': 'Die Datenbank ist belegt. Versuchen Sie es erneut.',
  'err.db': 'Datenbankfehler: {message}', 'err.io': 'Dateifehler: {message}', 'err.invalid_number': '{field}: Geben Sie eine Zahl mit höchstens {scale} Dezimalstellen ein',
  'err.too_long': '{field}: höchstens {max} Zeichen', 'err.currency': 'Die Währung muss CHF oder EUR sein, nicht {value}', 'err.duplicate': '{field} {value} existiert bereits',
  'err.duplicate_barcode': 'Barcode {value} wird bereits von {other} verwendet', 'err.has_movements': '{number} hat {count} Bewegungen und kann nicht gelöscht werden. Archivieren Sie den Artikel.',
  'err.in_use': 'Noch von {movements} Bewegungen und {articles} Artikeln verwendet', 'err.same_location': 'Wählen Sie zwei verschiedene Lagerorte',
  'err.reason_required': 'Eine Korrektur braucht einen Grund', 'err.negative': '{field} darf nicht negativ sein', 'err.no_change': 'Die gezählte Menge entspricht dem Bestand; es gibt nichts zu korrigieren',
  'err.not_positive': 'Die Menge muss grösser als null sein',
  'err.insufficient_stock': 'Zu wenig Bestand von {number} an {location}: {available} {unit} verfügbar, {requested} {unit} verlangt',
  'err.newer_schema': 'Die Datei stammt von einer neueren OpenParts-Version', 'err.not_openparts': 'Die Datei ist keine OpenParts-Datenbank',
  'err.not_database': 'Die Datei ist keine lesbare SQLite-Datenbank', 'err.integrity': 'Integritätsprüfung fehlgeschlagen: {detail}',
  'err.journal_mismatch': 'Der Bestand in der Datei passt nicht zu ihrem Bewegungsjournal ({count} Abweichungen)', 'err.same_file': 'Das ist die verwendete Datenbank; wählen Sie eine Sicherungsdatei',
  'err.not_a_file': '{path} ist keine Datei', 'err.too_large': 'Die Datei ist grösser als 20 MiB', 'err.encoding': 'Die Datei ist kein UTF-8-Text. Speichern Sie sie als «CSV UTF-8».',
  'err.folder': 'Der Ordner {path} existiert nicht oder ist kein Ordner', 'err.import_errors': 'Die Datei hat Probleme; es wurde nichts importiert',
  'err.unknown_command': 'Unbekannter Befehl {command}', 'err.restore_failed': 'Die wiederhergestellten Daten haben die Prüfung nicht bestanden; der vorherige Stand wurde zurückgeschrieben',
  'err.qr': 'Der Text lässt sich nicht als QR-Code darstellen', 'err.code128': 'Zeichen {char} an Position {position} ist kein druckbares ASCII (Code128-B)', 'err.png': 'Die PNG-Datei konnte nicht geschrieben werden', 'err.duplicate_in_file': '{field} kommt in der Datei doppelt vor (zuerst in Zeile {line})',
  'err.columns': '{found} Felder statt {expected}', 'err.location_required': 'Ein Anfangsbestand braucht einen Lagerort',
  'err.stock_existing': 'Der Artikel existiert bereits; ändern Sie seinen Bestand mit einer Bewegung, nicht mit einem Import',
  'err.missing_column': 'Die Spalte {column} fehlt', 'err.duplicate_column': 'Die Spalte {column} kommt doppelt vor', 'err.empty': 'Die Datei hat keine Datenzeilen',
  'err.too_many_rows': 'Die Datei hat mehr als 50’000 Zeilen', 'err.csv': 'Die CSV-Datei kann nicht gelesen werden: {message}',
  'err.unreachable': 'Der OpenParts-Dienst ist nicht erreichbar', 'err.desktop_only': 'Nur in der Desktop-App verfügbar', 'err.other': '{message}',
};

export const dicts = { en, de };
export type Lang = keyof typeof dicts;

export function translate(lang: Lang, k: Key, v?: Record<string, string | number>): string {
  let s: string = dicts[lang][k] ?? en[k] ?? k;
  if (v) for (const [a, b] of Object.entries(v)) s = s.replaceAll(`{${a}}`, String(b));
  return s;
}

export function translateError(lang: Lang, e: Pick<ApiError, 'code' | 'message' | 'params'>, locale: Locale): string {
  const key = `err.${e.code}` as Key;
  if (!(key in en)) return e.message;
  const v: Record<string, string | number> = { message: e.message };
  for (const [k, x] of Object.entries(e.params ?? {})) {
    if (typeof x === 'number') v[k] = ['available', 'requested'].includes(k) ? fmtQty(x, locale) : x;
    else if (typeof x === 'string') v[k] = x;
  }
  if (typeof e.params?.field === 'string') {
    const f = `field.${e.params.field}` as Key;
    v.field = f in en ? translate(lang, f) : e.params.field;
  }
  if (typeof e.params?.column === 'string') {
    const f = `field.${e.params.column}` as Key;
    v.column = f in en ? `${e.params.column} (${translate(lang, f)})` : e.params.column;
  }
  if (typeof e.params?.what === 'string') {
    const w = `what.${e.params.what}` as Key;
    v.what = w in en ? translate(lang, w) : e.params.what;
  }
  if (e.code === 'integrity' && !v.detail) v.detail = e.message;
  let s = translate(lang, key, v);
  if (e.code === 'not_found' && typeof e.params?.key === 'string') s += ` (${e.params.key})`;
  return s;
}

export const initialLang = (): Lang => {
  const saved = localStorage.getItem('openparts.lang');
  if (saved === 'de' || saved === 'en') return saved;
  return navigator.language.toLowerCase().startsWith('de') ? 'de' : 'en';
};

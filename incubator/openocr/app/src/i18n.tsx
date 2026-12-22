import type { ApiError } from './api';
import { fmtNumber, type Locale } from './model';

const en = {
  search: 'Search', searchPlaceholder: 'Search name, path or text', settings: 'Settings', details: 'Details', documents: 'Documents', document: 'Document', viewer: 'Page viewer',
  addDocs: 'Add documents', recognise: 'Recognise', recogniseAgain: 'Recognise again', cancel: 'Cancel', cancelRec: 'Cancel recognition', export: 'Export', close: 'Close', save: 'Save', remove: 'Remove', browse: 'Browse…', add: 'Add', off: 'off',
  'col.name': 'Name', 'col.pages': 'Pages', 'col.status': 'Status', 'col.conf': 'Conf.',
  'status.new': 'New', 'status.queued': 'Queued', 'status.running': 'Running', 'status.done': 'Done', 'status.partial': 'Partly done', 'status.failed': 'Failed', 'status.cancelled': 'Cancelled', 'status.interrupted': 'Interrupted',
  'pstatus.pending': 'Not recognised', 'pstatus.running': 'Running', 'pstatus.done': 'Recognised', 'pstatus.failed': 'Failed', 'pstatus.cancelled': 'Cancelled', 'pstatus.unsupported': 'Not supported',
  allStatus: 'All', filterStatus: 'Filter by status', noMatch: 'No document matches', noDocs: 'No documents yet', queuedN: '{n} documents waiting in the queue', 'queuedN.one': '1 document waiting in the queue',
  selectDoc: 'Select a document.', emptyTitle: 'No documents yet', emptyHint: 'Add images (PNG, JPEG, TIFF) or scanned PDFs, or paste an image with Ctrl+V. Everything stays on this computer.', noPages: 'This document has no pages',
  pageOf: 'Page {p} of {n}', pageN: 'Page {p}', prevPage: 'Previous page', nextPage: 'Next page', imageView: 'Image', pageImage: 'Page image', pageAlt: 'Page {p}',
  'view.original': 'Original', 'view.aligned': 'Aligned', 'view.ocr': 'OCR input',
  'viewHint.original': 'The page as stored in the file', 'viewHint.aligned': 'After rotation and deskew; boxes are exact here', 'viewHint.ocr': 'The greyscale or black-and-white image given to Tesseract',
  zoomIn: 'Zoom in', zoomOut: 'Zoom out', fit: 'Fit', showBoxes: 'Word boxes', prepShort: 'Rotated {r}° · skew {s}°', imageUnavailable: 'The page image is not available',
  'tab.text': 'Text', 'tab.props': 'Properties', recognisedText: 'Recognised text', pageConf: 'Page confidence {c}', wordsN: '{n} words', 'wordsN.one': '1 word', lowN: '{n} uncertain', editedN: '{n} corrected',
  confHint: 'Mean of the word confidences reported by Tesseract (0 to 100)', lowHint: 'Words with a confidence below {c} are highlighted', noText: 'Tesseract found no text on this page.',
  wordTip: 'Confidence {c} · recognised as “{o}”', editWord: 'Correct word', editHelp: 'Double-click or F2 corrects a word · F8 next uncertain word', revertWord: 'Undo correction', revertPage: 'Undo page corrections', copyText: 'Copy text', copyPage: 'Copy text of this page', copyDoc: 'Copy text of the whole document', copied: 'Copied', copiedPage: 'Text of page {p} copied', copiedDoc: 'Text of “{n}” copied', nothingToCopy: 'There is no text to copy',
  pasteImage: 'Paste image', pasted: 'Image added', pasteExisting: 'This image is already in the history', pasteNoImage: 'There is no image in the clipboard', pasteBlocked: 'The clipboard could not be read', pasteHint: 'Press Ctrl+V to paste the image.',
  notRecognised: 'Not recognised yet', notRecognisedHint: 'Press Recognise (F5) to read the text of this document.', pageFailed: 'This page could not be recognised', pageUnsupported: 'This page cannot be read',
  stage: '{s}: page {p} of {n}', 'stage.load': 'Loading', 'stage.orientation': 'Detecting orientation', 'stage.deskew': 'Measuring skew', 'stage.prepare': 'Preparing image', 'stage.recognize': 'Recognising',
  'field.file': 'File', 'field.kind': 'Type', 'field.pages': 'Pages', 'field.added': 'Added', 'field.status': 'Status', 'field.duration': 'Duration', 'field.engine': 'Engine', 'field.conf': 'Confidence',
  'field.size': 'Size', 'field.dpi': 'Resolution (dpi)', 'field.pageStatus': 'Page status', 'field.rotation': 'Rotation', 'field.osd': 'Orientation detection', 'field.skew': 'Deskew', 'field.threshold': 'Otsu threshold',
  'field.specks': 'Specks removed', 'field.recSize': 'Recognised image', 'field.notes': 'Notes', pagesDone: '{d} of {n} recognised', dpiAssumed: 'assumed', dpiFile: 'from the file', osdResult: '{r}° (confidence {c})',
  recOptions: 'Recognition options', languages: 'Languages', psm: 'Page layout', rotateBy: 'Turn before recognition', rerunLosesEdits: 'Recognising again replaces the corrections of this document.',
  'prep.auto_rotate': 'Detect orientation (OSD)', 'prep.deskew': 'Deskew', 'prep.binarize': 'Black and white (Otsu)', 'prep.despeckle': 'Remove specks',
  osdMissing: 'Orientation detection needs the Tesseract language data “osd”, which is not installed.',
  'psm.1': 'Automatic with orientation (1)', 'psm.3': 'Automatic (3)', 'psm.4': 'Single column (4)', 'psm.5': 'Vertical block (5)', 'psm.6': 'Single block (6)', 'psm.7': 'Single line (7)', 'psm.11': 'Sparse text (11)', 'psm.12': 'Sparse text with orientation (12)', 'psm.13': 'Raw line (13)',
  engine: 'Engine', engineMissingTitle: 'Tesseract was not found', engineMissingShort: 'Install Tesseract to recognise documents.', detectAgain: 'Detect again', setPath: 'Set path…', searchedN: '{n} places searched', detecting: 'Looking for Tesseract…',
  'problem.not_installed': 'No tesseract program was found on the PATH or in the usual install folders. No text can be recognised until it is installed.',
  'problem.configured_missing': 'The configured Tesseract program does not exist.', 'problem.no_languages': 'Tesseract has no language data installed.', 'problem.too_old': 'This Tesseract is older than version 4 and is not supported.',
  'problem.list_langs_failed': 'Tesseract did not list its languages.', 'problem.not_tesseract': 'The program found does not report a Tesseract version.', 'problem.start_failed': 'Tesseract could not be started.',
  'install.linux': 'Debian/Ubuntu: sudo apt-get install tesseract-ocr tesseract-ocr-eng tesseract-ocr-deu (other languages: tesseract-ocr-<code>). Fedora: sudo dnf install tesseract tesseract-langpack-deu.',
  'install.windows': 'Install Tesseract for Windows (for example the UB Mannheim build) into C:\\Program Files\\Tesseract-OCR, or add the folder of tesseract.exe to PATH, then press Detect again.',
  'install.macos': 'Homebrew: brew install tesseract tesseract-lang, then press Detect again.',
  addTitle: 'Add documents', files: 'Files', filesHint: 'One absolute path per line. PNG, JPEG, TIFF (all pages) and PDF.', folder: 'Folder (batch)', folderHint: 'All supported files directly in this folder are added in name order.',
  recogniseNow: 'Recognise after adding (queue)', addAndRecognise: 'Add and recognise', addNoEngine: 'Tesseract is not installed: documents can be added, but not recognised.', noLangs: 'No languages available.',
  addedTitle: '{n} documents added', 'addedTitle.one': '1 document added', alreadyN: '{n} were already in the history.', rejectedN: '{n} files could not be read.', queuedHint: 'Recognition runs in the background.',
  exportTitle: 'Export “{n}”', format: 'Format', targetFolder: 'Target folder', noOverwrite: 'Existing files are never overwritten; a number is added to the name.', exported: '{f} written', exportAs: 'Export as {f}…',
  'fmt.pdf': 'Searchable PDF', 'fmt.docx': 'Word (DOCX)', 'fmtHint.docx': 'Plain text in paragraphs with page breaks (with your corrections)', 'fmt.txt': 'Text (TXT)', 'fmt.json': 'Structured JSON', 'fmtHint.pdf': 'Page images with an invisible, selectable text layer (with your corrections)',
  'fmtHint.txt': 'Plain UTF-8 text, pages separated by a form feed', 'fmtHint.json': 'Pages, lines, words, boxes and confidence; corrected and original text',
  uiLanguage: 'Language', theme: 'Theme', 'theme.system': 'System', 'theme.light': 'Light', 'theme.dark': 'Dark', tesseractPath: 'Tesseract program', autoDetect: 'Detect automatically (PATH and install folders)',
  tesseractPathHint: 'Leave empty to search PATH and the usual install folders.', envOverride: 'OPENOCR_TESSERACT is set and overrides this: {p}', engineFound: 'Tesseract {v} at {p}', engineNotFound: 'Tesseract was not found.',
  defaultLangs: 'Default languages', defaultDpi: 'Resolution if the file has none', defaultDpiHint: 'dpi, used for the page size of the PDF and by Tesseract', lowConf: 'Highlight words below confidence', lowConfHint: '0 to 100',
  pageTimeout: 'Time limit per page (s)', jpegQuality: 'JPEG quality of PDF pages', jpegQualityHint: '30 to 100', prepDefaults: 'Preprocessing for new documents', settingsSaved: 'Settings saved',
  removeTitle: 'Remove “{n}” from the history?', removeBody: 'The recognised text and your corrections are deleted. The file itself is not touched.', removeBodyClipboard: 'The recognised text, your corrections and the stored image are deleted.', storedCopyKept: 'The stored image was changed or could not be deleted. It is still here: {p}', removed: '“{n}” removed', removeFromHistory: 'Remove from history', copyPath: 'Copy path',
  recognisedTitle: '“{n}” recognised', cancelRequested: 'Cancelling “{n}”', notRunning: '“{n}” is not being recognised',
  sbEngine: 'Tesseract {v} · {l}{o}', sbNoEngine: 'Tesseract not found', sbRunning: '{n}: page {p} of {c}, {s}', sbDocs: '{n} documents', 'sbDocs.one': '1 document', sbData: 'Data: {p}',
  resizeDocs: 'Resize document list', resizeText: 'Resize text pane', failed: 'Failed',
  'note.pdf_has_text': 'The PDF page already contains text (it is recognised again from the image)', 'note.pdf_many_images': 'The page has {n} images; the largest one is used',
  'note.pdf_no_image': 'The PDF page contains no image (only pages that are scanned images are supported)', 'note.pdf_filter': 'The page image uses the {n} compression, which is not supported',
  'note.pdf_colorspace': 'The colour space {n} of the page image is not supported', 'note.too_few_characters': 'Too little text to detect the orientation', 'note.no_result': 'No result',
  'note.osd_failed': 'Orientation detection failed', 'note.low_confidence': 'Uncertain result, page not turned', 'note.osd_not_installed': 'Not installed (osd language data missing)',
  'field.langs': 'Languages', 'field.psm': 'Page layout', 'field.default_dpi': 'Resolution', 'field.low_conf': 'Confidence threshold', 'field.page_timeout_s': 'Time limit', 'field.jpeg_quality': 'JPEG quality',
  'field.tesseract_path': 'Tesseract program', 'field.paths': 'Files', 'field.folder': 'Folder', 'field.dir': 'Target folder', 'field.text': 'Text', 'field.rotate': 'Rotation', 'field.options': 'Options', 'field.settings': 'Settings', 'field.id': 'Document', 'field.view': 'View', 'field.format': 'Format', 'field.image': 'Image', 'field.time': 'Time',
  'err.invalid': 'Invalid value for {field}', 'err.required': '{field} is required', 'err.not_found': 'Not found', 'err.io': 'File error: {message}', 'err.db': 'Database error: {message}',
  'err.db_newer': 'The history database was written by a newer OpenOCR', 'err.interrupted': 'Recognition was interrupted when the app closed', 'err.not_a_file': 'Not a file: {path}', 'err.not_a_folder': 'Not a folder: {path}',
  'err.not_absolute': 'Not an absolute path: {path}', 'err.too_large': 'The file is larger than {max} MiB', 'err.unsupported_format': 'Not a PNG, JPEG, TIFF or PDF file: {path}', 'err.clipboard_format': 'The image in the clipboard is not PNG, JPEG or TIFF', 'err.decode_failed': 'The image could not be decoded: {detail}',
  'err.image_too_large': 'The page is empty or too large ({width} × {height} pixels)', 'err.no_pages': 'The file has no pages', 'err.unsupported_page': 'The page cannot be read: {detail}', 'err.pdf_encrypted': 'The PDF is password protected',
  'err.engine_failed': 'Tesseract failed: {detail}', 'err.engine_timeout': 'Tesseract did not finish within {seconds} s', 'err.engine_missing': 'Tesseract was not found', 'err.cancelled': 'Recognition was cancelled',
  'err.ocr_output': 'The Tesseract output could not be read: {message}', 'err.lang_missing': 'The language {lang} is not installed', 'err.no_page_recognised': 'No page could be recognised',
  'err.nothing_to_export': 'The document has no recognised page', 'err.export_failed': 'Export failed: {detail}', 'err.exists': 'The file exists already: {path}', 'err.folder_empty': 'No PNG, JPEG, TIFF or PDF files in {path}',
  'err.too_many_files': 'At most {max} files at once', 'err.busy': 'The document is queued or being recognised', 'err.not_recognised': 'The page has not been recognised', 'err.too_long': '{field}: at most {max} characters',
  'err.control_chars': '{field} contains control characters', 'err.unknown_command': 'Unknown command', 'err.unreachable': 'The OpenOCR service is not reachable', 'err.desktop_only': 'Only available in the desktop app',
};

export type Key = keyof typeof en;
export type Tr = (k: Key, v?: Record<string, string | number>) => string;

const de: Record<Key, string> = {
  search: 'Suchen', searchPlaceholder: 'Name, Pfad oder Text suchen', settings: 'Einstellungen', details: 'Details', documents: 'Dokumente', document: 'Dokument', viewer: 'Seitenansicht',
  addDocs: 'Dokumente hinzufügen', recognise: 'Erkennen', recogniseAgain: 'Neu erkennen', cancel: 'Abbrechen', cancelRec: 'Erkennung abbrechen', export: 'Exportieren', close: 'Schliessen', save: 'Speichern', remove: 'Entfernen', browse: 'Durchsuchen…', add: 'Hinzufügen', off: 'aus',
  'col.name': 'Name', 'col.pages': 'Seiten', 'col.status': 'Status', 'col.conf': 'Konf.',
  'status.new': 'Neu', 'status.queued': 'Wartet', 'status.running': 'Läuft', 'status.done': 'Fertig', 'status.partial': 'Teilweise', 'status.failed': 'Fehlgeschlagen', 'status.cancelled': 'Abgebrochen', 'status.interrupted': 'Unterbrochen',
  'pstatus.pending': 'Nicht erkannt', 'pstatus.running': 'Läuft', 'pstatus.done': 'Erkannt', 'pstatus.failed': 'Fehlgeschlagen', 'pstatus.cancelled': 'Abgebrochen', 'pstatus.unsupported': 'Nicht unterstützt',
  allStatus: 'Alle', filterStatus: 'Nach Status filtern', noMatch: 'Kein Dokument passt', noDocs: 'Noch keine Dokumente', queuedN: '{n} Dokumente warten in der Warteschlange', 'queuedN.one': '1 Dokument wartet in der Warteschlange',
  selectDoc: 'Wählen Sie ein Dokument.', emptyTitle: 'Noch keine Dokumente', emptyHint: 'Fügen Sie Bilder (PNG, JPEG, TIFF) oder gescannte PDFs hinzu, oder fügen Sie ein Bild mit Ctrl+V ein. Alles bleibt auf diesem Computer.', noPages: 'Dieses Dokument hat keine Seiten',
  pageOf: 'Seite {p} von {n}', pageN: 'Seite {p}', prevPage: 'Vorherige Seite', nextPage: 'Nächste Seite', imageView: 'Bild', pageImage: 'Seitenbild', pageAlt: 'Seite {p}',
  'view.original': 'Original', 'view.aligned': 'Ausgerichtet', 'view.ocr': 'OCR-Eingabe',
  'viewHint.original': 'Die Seite so, wie sie in der Datei steht', 'viewHint.aligned': 'Nach Drehung und Schräglagenkorrektur; die Rahmen sind hier genau', 'viewHint.ocr': 'Das Grau- oder Schwarzweissbild, das Tesseract erhält',
  zoomIn: 'Vergrössern', zoomOut: 'Verkleinern', fit: 'Einpassen', showBoxes: 'Wortrahmen', prepShort: 'Gedreht {r}° · Schräglage {s}°', imageUnavailable: 'Das Seitenbild ist nicht verfügbar',
  'tab.text': 'Text', 'tab.props': 'Eigenschaften', recognisedText: 'Erkannter Text', pageConf: 'Seitenkonfidenz {c}', wordsN: '{n} Wörter', 'wordsN.one': '1 Wort', lowN: '{n} unsicher', editedN: '{n} korrigiert',
  confHint: 'Mittelwert der Wortkonfidenzen von Tesseract (0 bis 100)', lowHint: 'Wörter mit einer Konfidenz unter {c} sind markiert', noText: 'Tesseract hat auf dieser Seite keinen Text gefunden.',
  wordTip: 'Konfidenz {c} · erkannt als «{o}»', editWord: 'Wort korrigieren', editHelp: 'Doppelklick oder F2 korrigiert ein Wort · F8 nächstes unsicheres Wort', revertWord: 'Korrektur zurücknehmen', revertPage: 'Korrekturen der Seite zurücknehmen', copyText: 'Text kopieren', copyPage: 'Text dieser Seite kopieren', copyDoc: 'Text des ganzen Dokuments kopieren', copied: 'Kopiert', copiedPage: 'Text von Seite {p} kopiert', copiedDoc: 'Text von «{n}» kopiert', nothingToCopy: 'Es gibt keinen Text zum Kopieren',
  pasteImage: 'Bild einfügen', pasted: 'Bild hinzugefügt', pasteExisting: 'Dieses Bild ist schon im Verlauf', pasteNoImage: 'In der Zwischenablage ist kein Bild', pasteBlocked: 'Die Zwischenablage konnte nicht gelesen werden', pasteHint: 'Drücken Sie Ctrl+V, um das Bild einzufügen.',
  notRecognised: 'Noch nicht erkannt', notRecognisedHint: 'Drücken Sie Erkennen (F5), um den Text dieses Dokuments zu lesen.', pageFailed: 'Diese Seite konnte nicht erkannt werden', pageUnsupported: 'Diese Seite kann nicht gelesen werden',
  stage: '{s}: Seite {p} von {n}', 'stage.load': 'Laden', 'stage.orientation': 'Ausrichtung erkennen', 'stage.deskew': 'Schräglage messen', 'stage.prepare': 'Bild vorbereiten', 'stage.recognize': 'Erkennen',
  'field.file': 'Datei', 'field.kind': 'Typ', 'field.pages': 'Seiten', 'field.added': 'Hinzugefügt', 'field.status': 'Status', 'field.duration': 'Dauer', 'field.engine': 'Engine', 'field.conf': 'Konfidenz',
  'field.size': 'Grösse', 'field.dpi': 'Auflösung (dpi)', 'field.pageStatus': 'Seitenstatus', 'field.rotation': 'Drehung', 'field.osd': 'Ausrichtungserkennung', 'field.skew': 'Schräglage', 'field.threshold': 'Otsu-Schwelle',
  'field.specks': 'Entfernte Punkte', 'field.recSize': 'Erkanntes Bild', 'field.notes': 'Hinweise', pagesDone: '{d} von {n} erkannt', dpiAssumed: 'angenommen', dpiFile: 'aus der Datei', osdResult: '{r}° (Konfidenz {c})',
  recOptions: 'Erkennungsoptionen', languages: 'Sprachen', psm: 'Seitenlayout', rotateBy: 'Vor der Erkennung drehen', rerunLosesEdits: 'Neues Erkennen ersetzt die Korrekturen dieses Dokuments.',
  'prep.auto_rotate': 'Ausrichtung erkennen (OSD)', 'prep.deskew': 'Schräglage korrigieren', 'prep.binarize': 'Schwarzweiss (Otsu)', 'prep.despeckle': 'Punkte entfernen',
  osdMissing: 'Die Ausrichtungserkennung braucht die Tesseract-Sprachdaten «osd», die nicht installiert sind.',
  'psm.1': 'Automatisch mit Ausrichtung (1)', 'psm.3': 'Automatisch (3)', 'psm.4': 'Eine Spalte (4)', 'psm.5': 'Vertikaler Block (5)', 'psm.6': 'Ein Block (6)', 'psm.7': 'Eine Zeile (7)', 'psm.11': 'Verstreuter Text (11)', 'psm.12': 'Verstreuter Text mit Ausrichtung (12)', 'psm.13': 'Rohe Zeile (13)',
  engine: 'Engine', engineMissingTitle: 'Tesseract wurde nicht gefunden', engineMissingShort: 'Installieren Sie Tesseract, um Dokumente zu erkennen.', detectAgain: 'Erneut suchen', setPath: 'Pfad festlegen…', searchedN: '{n} Orte durchsucht', detecting: 'Tesseract wird gesucht…',
  'problem.not_installed': 'Im PATH und in den üblichen Installationsordnern wurde kein Tesseract-Programm gefunden. Ohne Tesseract kann kein Text erkannt werden.',
  'problem.configured_missing': 'Das eingestellte Tesseract-Programm existiert nicht.', 'problem.no_languages': 'Für Tesseract sind keine Sprachdaten installiert.', 'problem.too_old': 'Dieses Tesseract ist älter als Version 4 und wird nicht unterstützt.',
  'problem.list_langs_failed': 'Tesseract hat seine Sprachen nicht aufgelistet.', 'problem.not_tesseract': 'Das gefundene Programm meldet keine Tesseract-Version.', 'problem.start_failed': 'Tesseract konnte nicht gestartet werden.',
  'install.linux': 'Debian/Ubuntu: sudo apt-get install tesseract-ocr tesseract-ocr-eng tesseract-ocr-deu (weitere Sprachen: tesseract-ocr-<code>). Fedora: sudo dnf install tesseract tesseract-langpack-deu.',
  'install.windows': 'Installieren Sie Tesseract für Windows (zum Beispiel den Build der UB Mannheim) nach C:\\Program Files\\Tesseract-OCR oder nehmen Sie den Ordner von tesseract.exe in den PATH auf, dann «Erneut suchen».',
  'install.macos': 'Homebrew: brew install tesseract tesseract-lang, dann «Erneut suchen».',
  addTitle: 'Dokumente hinzufügen', files: 'Dateien', filesHint: 'Ein absoluter Pfad pro Zeile. PNG, JPEG, TIFF (alle Seiten) und PDF.', folder: 'Ordner (Stapel)', folderHint: 'Alle unterstützten Dateien direkt in diesem Ordner werden in Namensreihenfolge hinzugefügt.',
  recogniseNow: 'Nach dem Hinzufügen erkennen (Warteschlange)', addAndRecognise: 'Hinzufügen und erkennen', addNoEngine: 'Tesseract ist nicht installiert: Dokumente lassen sich hinzufügen, aber nicht erkennen.', noLangs: 'Keine Sprachen verfügbar.',
  addedTitle: '{n} Dokumente hinzugefügt', 'addedTitle.one': '1 Dokument hinzugefügt', alreadyN: '{n} waren schon im Verlauf.', rejectedN: '{n} Dateien konnten nicht gelesen werden.', queuedHint: 'Die Erkennung läuft im Hintergrund.',
  exportTitle: '«{n}» exportieren', format: 'Format', targetFolder: 'Zielordner', noOverwrite: 'Vorhandene Dateien werden nie überschrieben; dem Namen wird eine Nummer angehängt.', exported: '{f} geschrieben', exportAs: 'Als {f} exportieren…',
  'fmt.pdf': 'Durchsuchbares PDF', 'fmt.docx': 'Word (DOCX)', 'fmtHint.docx': 'Einfacher Text in Absätzen mit Seitenumbrüchen (mit Ihren Korrekturen)', 'fmt.txt': 'Text (TXT)', 'fmt.json': 'Strukturiertes JSON', 'fmtHint.pdf': 'Seitenbilder mit unsichtbarer, auswählbarer Textebene (mit Ihren Korrekturen)',
  'fmtHint.txt': 'Reiner UTF-8-Text, Seiten durch Seitenvorschub getrennt', 'fmtHint.json': 'Seiten, Zeilen, Wörter, Rahmen und Konfidenz; korrigierter und ursprünglicher Text',
  uiLanguage: 'Sprache', theme: 'Darstellung', 'theme.system': 'System', 'theme.light': 'Hell', 'theme.dark': 'Dunkel', tesseractPath: 'Tesseract-Programm', autoDetect: 'Automatisch suchen (PATH und Installationsordner)',
  tesseractPathHint: 'Leer lassen, um PATH und die üblichen Installationsordner zu durchsuchen.', envOverride: 'OPENOCR_TESSERACT ist gesetzt und hat Vorrang: {p}', engineFound: 'Tesseract {v} in {p}', engineNotFound: 'Tesseract wurde nicht gefunden.',
  defaultLangs: 'Standardsprachen', defaultDpi: 'Auflösung, wenn die Datei keine angibt', defaultDpiHint: 'dpi, für die Seitengrösse im PDF und für Tesseract', lowConf: 'Wörter unter dieser Konfidenz markieren', lowConfHint: '0 bis 100',
  pageTimeout: 'Zeitlimit pro Seite (s)', jpegQuality: 'JPEG-Qualität der PDF-Seiten', jpegQualityHint: '30 bis 100', prepDefaults: 'Vorverarbeitung für neue Dokumente', settingsSaved: 'Einstellungen gespeichert',
  removeTitle: '«{n}» aus dem Verlauf entfernen?', removeBody: 'Der erkannte Text und Ihre Korrekturen werden gelöscht. Die Datei selbst bleibt unverändert.', removeBodyClipboard: 'Der erkannte Text, Ihre Korrekturen und das gespeicherte Bild werden gelöscht.', storedCopyKept: 'Das gespeicherte Bild wurde geändert oder liess sich nicht löschen. Es liegt noch hier: {p}', removed: '«{n}» entfernt', removeFromHistory: 'Aus dem Verlauf entfernen', copyPath: 'Pfad kopieren',
  recognisedTitle: '«{n}» erkannt', cancelRequested: '«{n}» wird abgebrochen', notRunning: '«{n}» wird gerade nicht erkannt',
  sbEngine: 'Tesseract {v} · {l}{o}', sbNoEngine: 'Tesseract nicht gefunden', sbRunning: '{n}: Seite {p} von {c}, {s}', sbDocs: '{n} Dokumente', 'sbDocs.one': '1 Dokument', sbData: 'Daten: {p}',
  resizeDocs: 'Dokumentliste anpassen', resizeText: 'Textbereich anpassen', failed: 'Fehlgeschlagen',
  'note.pdf_has_text': 'Die PDF-Seite enthält bereits Text (er wird aus dem Bild neu erkannt)', 'note.pdf_many_images': 'Die Seite hat {n} Bilder; das grösste wird verwendet',
  'note.pdf_no_image': 'Die PDF-Seite enthält kein Bild (unterstützt sind nur Seiten, die gescannte Bilder sind)', 'note.pdf_filter': 'Das Seitenbild verwendet die Kompression {n}, die nicht unterstützt wird',
  'note.pdf_colorspace': 'Der Farbraum {n} des Seitenbilds wird nicht unterstützt', 'note.too_few_characters': 'Zu wenig Text, um die Ausrichtung zu erkennen', 'note.no_result': 'Kein Ergebnis',
  'note.osd_failed': 'Ausrichtungserkennung fehlgeschlagen', 'note.low_confidence': 'Unsicheres Ergebnis, Seite nicht gedreht', 'note.osd_not_installed': 'Nicht installiert (Sprachdaten osd fehlen)',
  'field.langs': 'Sprachen', 'field.psm': 'Seitenlayout', 'field.default_dpi': 'Auflösung', 'field.low_conf': 'Konfidenzschwelle', 'field.page_timeout_s': 'Zeitlimit', 'field.jpeg_quality': 'JPEG-Qualität',
  'field.tesseract_path': 'Tesseract-Programm', 'field.paths': 'Dateien', 'field.folder': 'Ordner', 'field.dir': 'Zielordner', 'field.text': 'Text', 'field.rotate': 'Drehung', 'field.options': 'Optionen', 'field.settings': 'Einstellungen', 'field.id': 'Dokument', 'field.view': 'Ansicht', 'field.format': 'Format', 'field.image': 'Bild', 'field.time': 'Zeit',
  'err.invalid': 'Ungültiger Wert für {field}', 'err.required': '{field} ist erforderlich', 'err.not_found': 'Nicht gefunden', 'err.io': 'Dateifehler: {message}', 'err.db': 'Datenbankfehler: {message}',
  'err.db_newer': 'Die Verlaufsdatenbank stammt von einem neueren OpenOCR', 'err.interrupted': 'Die Erkennung wurde beim Schliessen der App unterbrochen', 'err.not_a_file': 'Keine Datei: {path}', 'err.not_a_folder': 'Kein Ordner: {path}',
  'err.not_absolute': 'Kein absoluter Pfad: {path}', 'err.too_large': 'Die Datei ist grösser als {max} MiB', 'err.unsupported_format': 'Keine PNG-, JPEG-, TIFF- oder PDF-Datei: {path}', 'err.clipboard_format': 'Das Bild in der Zwischenablage ist kein PNG, JPEG oder TIFF', 'err.decode_failed': 'Das Bild konnte nicht dekodiert werden: {detail}',
  'err.image_too_large': 'Die Seite ist leer oder zu gross ({width} × {height} Pixel)', 'err.no_pages': 'Die Datei hat keine Seiten', 'err.unsupported_page': 'Die Seite kann nicht gelesen werden: {detail}', 'err.pdf_encrypted': 'Das PDF ist passwortgeschützt',
  'err.engine_failed': 'Tesseract ist fehlgeschlagen: {detail}', 'err.engine_timeout': 'Tesseract ist nicht innerhalb von {seconds} s fertig geworden', 'err.engine_missing': 'Tesseract wurde nicht gefunden', 'err.cancelled': 'Die Erkennung wurde abgebrochen',
  'err.ocr_output': 'Die Ausgabe von Tesseract konnte nicht gelesen werden: {message}', 'err.lang_missing': 'Die Sprache {lang} ist nicht installiert', 'err.no_page_recognised': 'Keine Seite konnte erkannt werden',
  'err.nothing_to_export': 'Das Dokument hat keine erkannte Seite', 'err.export_failed': 'Export fehlgeschlagen: {detail}', 'err.exists': 'Die Datei existiert bereits: {path}', 'err.folder_empty': 'Keine PNG-, JPEG-, TIFF- oder PDF-Dateien in {path}',
  'err.too_many_files': 'Höchstens {max} Dateien auf einmal', 'err.busy': 'Das Dokument wartet oder wird gerade erkannt', 'err.not_recognised': 'Die Seite wurde nicht erkannt', 'err.too_long': '{field}: höchstens {max} Zeichen',
  'err.control_chars': '{field} enthält Steuerzeichen', 'err.unknown_command': 'Unbekannter Befehl', 'err.unreachable': 'Der OpenOCR-Dienst ist nicht erreichbar', 'err.desktop_only': 'Nur in der Desktop-App verfügbar',
};

export const dicts = { en, de };
export type Lang = keyof typeof dicts;

export function initialLang(): Lang {
  const saved = localStorage.getItem('openocr.lang');
  if (saved === 'de' || saved === 'en') return saved;
  return navigator.language?.toLowerCase().startsWith('de') ? 'de' : 'en';
}

export function translate(lang: Lang, k: Key, v?: Record<string, string | number>): string {
  const one = `${k}.one` as Key;
  const key = v && String(v.n) === '1' && one in en ? one : k;
  let s: string = dicts[lang][key] ?? en[key] ?? key;
  if (v) for (const [a, b] of Object.entries(v)) s = s.replaceAll(`{${a}}`, String(b));
  return s;
}

export function noteText(lang: Lang, note: string): string {
  const [code, ...rest] = note.split(':');
  const key = `note.${code}` as Key;
  if (!(key in en)) return note;
  return translate(lang, key, { n: rest.join(':') });
}

export function translateError(lang: Lang, e: Pick<ApiError, 'code' | 'message' | 'params'>, locale: Locale): string {
  const key = `err.${e.code}` as Key;
  if (!(key in en)) return e.message;
  const v: Record<string, string | number> = { message: e.message };
  for (const [k, x] of Object.entries(e.params ?? {})) {
    if (typeof x === 'number') v[k] = k === 'page' || k === 'width' || k === 'height' || k === 'max' || k === 'seconds' ? fmtNumber(x, locale) : x;
    else if (typeof x === 'string') v[k] = x;
  }
  if (typeof e.params?.field === 'string') {
    const f = `field.${e.params.field}` as Key;
    v.field = f in en ? translate(lang, f) : e.params.field;
  }
  if (typeof v.detail === 'string' && v.detail.includes(':') && `note.${v.detail.split(':')[0]}` in en) v.detail = noteText(lang, v.detail);
  if (typeof v.detail === 'string' && `note.${v.detail}` in en) v.detail = noteText(lang, v.detail);
  return translate(lang, key, v);
}

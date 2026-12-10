import type { ApiError } from './api';
import { fmtNumber, type Locale } from './model';

const en = {
  navigation: 'Navigation', 'nav.translate': 'Translate', 'nav.documents': 'Documents', 'nav.batch': 'Batch', 'nav.history': 'History', 'nav.terms': 'Terminology', 'nav.dicts': 'Dictionaries', 'nav.engines': 'Engines', 'nav.settings': 'Settings',
  resizeNav: 'Resize navigation', resizeInspector: 'Resize inspector', inspector: 'Inspector', details: 'Details', close: 'Close', cancel: 'Cancel', save: 'Save', delete: 'Delete', open: 'Open', export: 'Export', import: 'Import', create: 'Create', rename: 'Rename', browse: 'Browse…', clear: 'Clear', ok: 'OK', failed: 'Failed', yes: 'yes', none: 'none', on: 'On', off: 'Off', never: 'never', loading: 'Loading…',
  startFailed: 'OpenTranslate could not start', sourceLang: 'Source language', targetLang: 'Target language', swap: 'Swap languages', engine: 'Engine', online: 'Online: text goes to {host}', onlineHint: 'This engine sends text over the internet to {host}. You confirm every request.',
  offline: 'Offline', localOnly: 'Local only', offlineHint: 'Nothing leaves this computer with this engine.',
  'engine.builtin': 'Built-in (offline)', 'engine.libre': 'LibreTranslate (local)', 'engine.command': 'Local command', 'engine.deepl': 'DeepL API', 'engine.google': 'Google Cloud Translation',
  'kind.offline': 'Offline', 'kind.local': 'Local', 'kind.cloud': 'Online service', kind: 'Type',
  'origin.tm': 'Memory', 'origin.tm_fuzzy': 'Memory (fuzzy)', 'origin.dictionary': 'Dictionary', 'origin.glossary': 'Terminology', 'origin.copy': 'Copied (no words)', 'origin.libre': 'LibreTranslate', 'origin.command': 'Local command', 'origin.deepl': 'DeepL', 'origin.google': 'Google', 'origin.manual': 'Manual', 'origin.file': 'From file', 'origin.approved': 'Approved segment', 'origin.history': 'Text translation', 'origin.tmx': 'TMX import', 'origin.builtin': 'Built-in', 'origin.none': 'No match',
  'status.new': 'Untranslated', 'status.draft': 'Draft', 'status.translated': 'Translated', 'status.approved': 'Approved',
  'issue.tags': 'Tags ⟦n⟧ differ from the source', 'issue.terms': 'Required terms are missing',
  'filter.all': 'All segments', 'filter.open': 'Untranslated', 'filter.draft': 'Drafts', 'filter.translated': 'Translated', 'filter.approved': 'Approved', 'filter.issues': 'With problems', filter: 'Filter',
  'col.source': 'Source', 'col.target': 'Target', 'col.status': 'Status', 'col.origin': 'Origin', 'col.match': 'Match', 'col.name': 'Name', 'col.format': 'Format',
  translate: 'Translate', paste: 'Paste', pasteHint: 'Paste the clipboard as source text', copyResult: 'Copy result', copied: 'Copied to the clipboard', pasteBlocked: 'Reading the clipboard is not allowed here. Press Ctrl+V in the source field.',
  chars: 'Characters', sourceText: 'Source text', result: 'Result', sourcePlaceholder: 'Type or paste text. Ctrl+Enter translates.', resultPlaceholder: 'The translation appears here. Untranslated segments stay in the source language and are marked.',
  stale: 'source changed, translate again', untranslated: 'untranslated', untranslatedHint: 'No translation found: the source text is kept', untranslatedLegend: 'kept in the source language',
  segments: 'Segments', segment: 'Segment', segCounts: '{d} of {n} translated', noResult: 'Nothing translated yet', noResultHint: 'The built-in engine uses only your translation memory, dictionaries and terminology. It is not machine translation.', noResultHintOther: 'Type or paste a text and press Translate.',
  someUntranslated: '{n} segments stay untranslated', 'someUntranslated.one': '1 segment stays untranslated', builtinHint: 'The built-in engine only knows what is in your memory, dictionaries and terminology.',
  selectSegment: 'Select a segment to edit its translation and see memory and terminology matches.', translateFirst: 'Translate a text to edit its segments here.',
  segmentN: 'Segment {n} of {total}', prevSeg: 'Previous segment', nextSeg: 'Next segment', context: 'Context', targetText: 'Translation', typeTranslation: 'Type the translation. Ctrl+Enter approves and moves on.',
  approve: 'Approve', approveAnyway: 'Approve anyway', saveSeg: 'Save', markDraft: 'Mark as draft', markTranslated: 'Mark as translated', copySource: 'Copy source to target', clearTarget: 'Clear translation', copySourceClip: 'Copy source text', copyTargetClip: 'Copy translation',
  tagsMissing: 'Tags missing in the translation: {tags}', termMissing: 'term not used in the translation', termMissingX: 'Required term missing: {term}', termUsed: 'used in the translation',
  tmMatches: 'Translation memory', noTm: 'No memory matches', termsHere: 'Terminology', noTerms: 'No terms in this segment', dictHits: 'Dictionaries', use: 'Use', useMatch: 'Insert this translation', insert: 'Insert',
  cloudTitle: 'Send text to {engine}?', sendOnline: 'Send', cloudText: '{n} characters of source text are sent to {host}. The service processes them under its own terms.', cloudPair: 'Language pair: {src} → {tgt}',
  cloudNoLog: 'OpenTranslate does not log the text or the API key. You are asked again for every request.', cloudDocText: 'The text of the segments is sent to {host}.', cloudConfirmOnce: 'This confirmation is for exactly this content. If the document changes you are asked again.',
  cloudTestText: 'The test sends the word "Hello." to {host}.', document: 'Document', files: 'Files', segmentsToSend: 'Segments to send', server: 'Server',
  docsSub: 'Translate files segment by segment and export them in their original format', openDocument: 'Open document…', file: 'File', openHint: 'Absolute path. The file is read once and stored as a copy; the original is never changed.',
  pathPlaceholder: 'Absolute path, e.g. /home/me/text.md or C:\\Users\\me\\text.docx', openPair: 'Language pair: {src} → {tgt} (change it in the toolbar)', opened: '{n} opened', openedText: '{n} segments', 'openedText.one': '1 segment',
  noDocs: 'No documents yet', noDocsHint: 'Open a text, Markdown, HTML, subtitle, PO, XLIFF or Word file.', selectDoc: 'Select a document to see its details. Double-click or Enter opens it.',
  path: 'Path', pair: 'Language pair', size: 'Size', progress: 'Progress', progressText: '{d} translated, {a} approved', added: 'Added', changed: 'Changed', exported: 'Exported',
  docCopyNote: 'OpenTranslate works on a stored copy. Deleting the document here does not touch the file on disk.', deleteDocTitle: 'Delete document?', deleteDocText: 'Delete "{n}" with all its segment translations from OpenTranslate? The file on disk stays.',
  copyPath: 'Copy path', backToDocs: 'Back to documents', pretranslate: 'Pre-translate', pretranslateHint: 'Fill untranslated segments with {e}', engineNotReady: 'The selected engine is not ready. See Engines.',
  redoDrafts: 'Also drafts', redoDraftsHint: 'Also replace segments marked as draft', pretranslated: '{n} of {m} segments translated', stillOpen: '{n} segments remain untranslated', 'stillOpen.one': '1 segment remains untranslated',
  searchSegments: 'Search source and translation', shownOf: '{n} of {m}', noSegMatch: 'No segment matches the filter',
  exportDocument: 'Export translated document', saveAs: 'Save as', exportHint: 'The default is next to the original with the target language in the name. Existing files are only replaced after you confirm.',
  existsWarn: 'This file exists already. You are asked before it is replaced.', exportOpen: '{n} segments are untranslated and are exported in the source language.', 'exportOpen.one': '1 segment is untranslated and is exported in the source language.',
  overwriteTitle: 'Replace file?', overwriteText: '{p} exists. Replace it?', overwrite: 'Replace', exportedTo: 'Saved {p}', exportedOpen: '{n} untranslated segments were kept in the source language', 'exportedOpen.one': '1 untranslated segment was kept in the source language',
  batchSub: '{src} → {tgt} with {e}', runBatch: 'Translate files', batchFiles: 'Files ({n})', batchFilesHint: 'One absolute path per line. Each file is opened, pre-translated and exported to the output folder.',
  batchPlaceholder: '/home/me/docs/a.md\n/home/me/docs/b.po', addFiles: 'Add files…', typePaths: 'Type paths, one per line.', outDir: 'Output folder', outDirHint: 'Each result is saved as name.<target language>.ext in this folder.',
  folderPlaceholder: 'Absolute folder path', overwriteExisting: 'Replace existing files in the output folder', results: 'Results', output: 'Output', problem: 'Problem',
  batchDone: '{n} of {m} files translated', batchFailed: '{n} files failed', 'batchFailed.one': '1 file failed', batchHelp: 'Untranslated segments are written in the source language. The documents also appear under Documents, where you can review them.',
  batchDocNote: 'The file was added to Documents for review.',
  'tab.history': 'Text translations', 'tab.tm': 'Translation memory', historySub: '{n} text translations', 'historySub.one': '1 text translation', searchHistory: 'Search history', deleteAll: 'Delete all',
  clearHistoryTitle: 'Delete the whole history?', clearHistoryText: 'All saved text translations are deleted. The translation memory is kept.', deletedN: '{n} entries deleted', 'deletedN.one': '1 entry deleted',
  date: 'Date', openInTranslate: 'Open in Translate', historyHelp: 'Every text translation is saved here. Approved segments also go to the translation memory.', noHistory: 'No translations yet', noHistoryHint: 'Text translations are saved here automatically.',
  noMatch: 'Nothing matches the search', tmSub: '{src} → {tgt}: {n} entries', searchTm: 'Search memory', addEntry: 'Add entry', importTmx: 'Import TMX…', exportTmx: 'Export TMX…',
  tmHelp: 'The memory grows from approved segments, text translations you approve and imported TMX files. Exact matches are used directly; fuzzy matches above the threshold are inserted as drafts.',
  noTmHint: 'Approve segments or import a TMX file.', tmxImportHint: 'Only units with {src} and {tgt} variants are imported.', tmxImported: '{n} memory entries added', tmxImportedText: '{u} units read, {s} skipped',
  entriesN: '{n} entries', 'entriesN.one': '1 entry',
  termsSub: '{src} → {tgt}: {n} terms', searchTerms: 'Search terms', newTerm: 'New term', editTerm: 'Edit term', termSource: 'Term ({l})', termTarget: 'Translation ({l})', note: 'Note', caseSensitive: 'Match upper and lower case exactly', caseShort: 'Case',
  termsHelp: 'Terms are highlighted in the source. A segment cannot be approved while a required term is missing, unless you confirm. The built-in engine uses a term when it is the whole segment.',
  termAdded: 'Term "{n}" added', termSaved: 'Term "{n}" saved', deleteTermTitle: 'Delete term?', deleteTermText: 'Delete {n}?', noTermsYet: 'No terms for this language pair', noTermsHint: 'Add terms or import CSV or TBX files.',
  importTerms: 'Import terminology', termsImportHint: 'CSV or TSV with source and target columns (optional note), or TBX-Basic.', termsImported: '{a} added, {u} updated', skippedN: '{n} lines skipped', 'skippedN.one': '1 line skipped',
  exportTerms: 'Export terminology as {f}', termsN: '{n} terms', 'termsN.one': '1 term',
  dictsSub: 'Word and phrase lists used by the built-in engine', newDict: 'New dictionary', dictionary: 'Dictionary', entries: 'Entries', dictEnabled: 'Use this dictionary', importCsv: 'Import CSV…', searchEntries: 'Search entries',
  dictHelp: 'The built-in engine uses a dictionary entry when it matches the whole segment. Matches inside a segment are shown in the inspector.', noDicts: 'No dictionaries', noDictsHint: 'Create a dictionary and add entries or import a CSV file.',
  deleteDictTitle: 'Delete dictionary?', deleteDictText: 'Delete "{n}" with {m} entries?', entryExists: 'This entry exists already', dictImportHint: 'Two columns: source, target. Comma, semicolon or tab separated.', dictImported: '{n} entries added', dictImportedText: '{d} duplicates, {s} lines skipped',
  enginesSub: 'Offline, local and optional online engines', engineSettings: 'Engine', useEngine: 'Use this engine', inUse: 'in use', thisComputer: 'this computer', ready: 'Ready', notReady: 'Not ready', apiKey: 'API key',
  keyFileShort: 'plain file', keyKeychainShort: 'keychain', 'reason.not_configured': 'Not configured', 'reason.not_loopback': 'Not a local address (only 127.0.0.1, ::1 or localhost)', 'reason.bad_url': 'The address is not valid',
  'reason.insecure_endpoint': 'Only https is allowed for this address', 'reason.not_absolute': 'The program path is not absolute', 'reason.not_installed': 'Not installed: the program was not found', 'reason.invalid': 'The configuration is invalid',
  'reason.disabled': 'Off (online services are off by default)', 'reason.no_key': 'No API key saved', 'reason.unknown': 'Not available',
  'engineHelp.builtin': 'Uses only your translation memory (exact and fuzzy), dictionaries and terminology. It is not machine translation: segments without a match stay untranslated and are marked.',
  'engineHelp.libre': 'Uses a LibreTranslate server that you run yourself on this computer. Only loopback addresses are accepted. OpenTranslate does not download or start the server.',
  'engineHelp.command': 'Runs a translation program you installed yourself, without a shell. Each segment is written as one line to its standard input; it must answer with one line per segment. {src} and {tgt} in the arguments are replaced by the language codes. OpenTranslate never downloads programs or models.',
  'engineHelp.deepl': 'DeepL API (Free or Pro). Off by default. Every request is confirmed and sends the text to DeepL. Keys ending in :fx use api-free.deepl.com.',
  'engineHelp.google': 'Google Cloud Translation, basic edition (v2), with an API key. Off by default. Every request is confirmed and sends the text to Google.',
  libreUrl: 'Server address', libreUrlHint: 'For example http://127.0.0.1:5000. Other hosts are refused.', program: 'Program', programHint: 'Absolute path to an executable you installed.', programPlaceholder: '/usr/local/bin/my-translator',
  arguments: 'Arguments', argumentsHint: 'One argument per line. {src} and {tgt} are replaced.', timeoutS: 'Time limit (seconds)', engineSaved: 'Engine settings saved',
  cloudWarn: 'Text you translate with this engine leaves this computer and is sent to {host}.', cloudEnable: 'Allow this online service', testEngine: 'Test', testLangs: 'Reachable: {n} languages ({ms} ms)', testSample: 'Answer: "{s}" ({ms} ms)',
  noKeyYet: 'No key saved.', keyInKeychain: 'A key is saved in the system keychain.', keyInFile: 'A key is saved in a plain file in the data folder.', keyPlaceholder: 'Paste the API key', saveKey: 'Save key', removeKey: 'Remove key',
  keyStored: 'Key saved in the system keychain', keyStoredFile: 'Key saved in a plain file', keyRemoved: 'Key removed',
  plainTitle: 'Save the key in a plain file?', plainText: 'The system keychain is not available ({detail}). The key can be saved unencrypted in the data folder; anyone who can read your files can read it.', plainAction: 'Save unencrypted',
  enginesNote: 'Online engines are off until you enable them and save a key. Keys are never shown, logged or sent anywhere except to their service.',
  settingsSub: 'Appearance, translation and data', appearance: 'Appearance', uiLanguage: 'Language', uiLanguageHint: 'German uses Swiss formats (03.12.2026, 1’234.50).', theme: 'Theme', 'theme.system': 'Like the system', 'theme.light': 'Light', 'theme.dark': 'Dark',
  translation: 'Translation', fuzzyMin: 'Fuzzy match threshold', fuzzyMinHint: 'Memory matches below this similarity are not used.', tmFirst: 'Memory before engine', tmFirstHint: 'Exact memory matches are used before asking a local or online engine.',
  data: 'Data', dataFolder: 'Data folder', database: 'Database', version: 'Version', plainKeysWarn: 'An API key is stored unencrypted in the data folder.', testBaseWarn: 'A test address for online engines is active. This only happens in test builds.',
  formats: 'File formats', formatsHint: 'What OpenTranslate keeps unchanged when it writes the translated file. Other formats are refused.', extensions: 'Extensions', keeps: 'Kept', notKept: 'Not translated or not kept',
  'fmt.text': 'Plain text', 'fmt.markdown': 'Markdown', 'fmt.html': 'HTML', 'fmt.srt': 'SubRip subtitles', 'fmt.vtt': 'WebVTT subtitles', 'fmt.po': 'gettext PO', 'fmt.xliff12': 'XLIFF 1.2', 'fmt.xliff20': 'XLIFF 2.0', 'fmt.docx': 'Word (DOCX)',
  'keep.line_endings': 'line endings', 'keep.blank_lines': 'blank lines', 'keep.whitespace': 'leading and trailing spaces', 'keep.encodings': 'encodings other than UTF-8', 'keep.code_blocks': 'code blocks', 'keep.inline_code': 'inline code', 'keep.link_urls': 'link URLs',
  'keep.images': 'images', 'keep.front_matter': 'front matter', 'keep.html_blocks': 'HTML blocks', 'keep.tables': 'table layout', 'keep.list_markers': 'list markers', 'keep.image_alt': 'image alt text', 'keep.html_block_text': 'text inside HTML blocks',
  'keep.tags': 'tags', 'keep.attributes': 'attributes (title, alt, placeholder, aria-label are translated)', 'keep.scripts_styles': 'scripts and styles', 'keep.code_pre': 'code and pre', 'keep.translate_no': 'translate="no"', 'keep.comments': 'comments',
  'keep.css_content': 'CSS content', 'keep.js_strings': 'JavaScript strings', 'keep.timings': 'timings', 'keep.numbering': 'numbering', 'keep.inline_tags': 'inline tags', 'keep.reflow': 'line lengths are not re-flowed', 'keep.cue_settings': 'cue settings',
  'keep.notes_styles': 'NOTE, STYLE and REGION blocks', 'keep.context': 'context (msgctxt)', 'keep.placeholders': 'placeholders such as %s and {name}', 'keep.plural_forms': 'plural forms', 'keep.fuzzy_flag': 'fuzzy flag', 'keep.plural_count': 'extra plural forms of the target language',
  'keep.inline_elements': 'inline elements', 'keep.state': 'state attributes', 'keep.other_elements': 'other elements', 'keep.seg_source': 'seg-source', 'keep.alt_trans': 'alt-trans', 'keep.modules': 'module data',
  'keep.runs': 'runs', 'keep.styles': 'styles', 'keep.tabs_breaks': 'tabs and breaks', 'keep.fields': 'fields', 'keep.headers_footers': 'headers and footers', 'keep.footnotes': 'footnotes', 'keep.text_boxes_order': 'text boxes in reading order', 'keep.tracked_changes': 'tracked changes',
  shortcuts: 'Keyboard shortcuts', 'key.nav': 'Switch view', 'key.translate': 'Translate (in the source text)', 'key.approve': 'Approve segment and go to the next', 'key.save': 'Save the segment', 'key.copySource': 'Copy source to target',
  'key.move': 'Previous / next segment', 'key.edit': 'Edit the selected segment', 'key.search': 'Search in the current view', 'key.copyResult': 'Copy the result', 'key.open': 'Open a document', 'key.export': 'Export the open document',
  sbCounts: '{n} segments, {d} translated, {a} approved', sbIssues: '{n} with problems', sbTm: 'Memory: {n}', sbTerms: 'Terms: {n}', sbData: 'Data: {p}',
  'field.text': 'Text', 'field.src': 'Source language', 'field.tgt': 'Target language', 'field.path': 'Path', 'field.name': 'Name', 'field.source': 'Source', 'field.target': 'Translation', 'field.note': 'Note', 'field.key': 'API key',
  'field.engine': 'Engine', 'field.status': 'Status', 'field.out_dir': 'Output folder', 'field.paths': 'Files', 'field.url': 'Address', 'field.program': 'Program', 'field.args': 'Arguments', 'field.timeout_s': 'Time limit', 'field.id': 'ID', 'field.settings': 'Settings', 'field.fuzzy_min': 'Fuzzy match threshold',
  'err.bad_file': 'The file cannot be read as {format}: {detail}', 'err.bad_url': 'The address is not valid: {url}', 'err.changed_source': 'The source has changed. Open it again.', 'err.cloud_confirm_required': 'Confirm sending the text to {engine} first',
  'err.command_failed': 'The translation program failed ({code}): {detail}', 'err.command_output': 'The translation program gave an unexpected answer: {detail}', 'err.confirm_required': 'Confirm sending to {engine} first',
  'err.db': 'Database error: {detail}', 'err.db_newer': 'The database was created by a newer OpenTranslate: {path}', 'err.duplicate': 'This entry exists already', 'err.engine_reply': '{engine} gave an answer OpenTranslate cannot read: {detail}',
  'err.engine_unavailable': '{engine} is not ready: {reason}', 'err.engine_unreachable': '{engine} is not reachable at {host}', 'err.engine_auth': '{engine} refused the API key (HTTP {status})', 'err.engine_quota': '{engine}: quota or rate limit reached (HTTP {status})',
  'err.engine_status': '{engine} answered with HTTP {status}: {detail}', 'err.exists': 'The file exists already: {path}', 'err.insecure_endpoint': 'Only https is allowed for this address', 'err.invalid': 'Invalid value for {field}', 'err.io': 'File error: {message}',
  'err.is_folder': 'This is a folder: {path}', 'err.keychain_unavailable': 'The system keychain is not available: {detail}', 'err.not_a_file': 'Not a file: {path}', 'err.not_a_folder': 'Not a folder: {path}', 'err.not_absolute': 'Not an absolute path: {path}',
  'err.not_configured': 'Not configured', 'err.not_found': 'Not found: {key}', 'err.not_installed': 'Program not found: {path}', 'err.not_loopback': 'Only local addresses are allowed, not {host}', 'err.nothing_to_translate': 'The file has no translatable text',
  'err.required': '{field} is required', 'err.same_as_source': 'Choose a different file than the original', 'err.same_language': 'Source and target language are the same', 'err.settings_corrupt': 'The settings file cannot be read and was not changed: {path}', 'err.secrets_corrupt': 'The plain key file in the data folder cannot be read and was not changed',
  'err.spawn_failed': 'The program could not be started: {detail}', 'err.tags_mismatch': 'Tags ⟦n⟧ differ from the source in segments {segments}', 'err.term_missing': 'Required terms are missing: {terms}', 'err.timeout': 'No answer within {seconds} seconds',
  'err.too_large': 'The file is larger than {max} bytes', 'err.too_long': '{field}: at most {max} characters', 'err.unknown_command': 'Unknown command', 'err.unsupported_format': 'Files of type .{ext} are not supported', 'err.unsupported_language': 'Language not supported: {lang}',
  'err.unreachable': 'The OpenTranslate service is not reachable', 'err.desktop_only': 'Only available in the desktop app',
};

export type Key = keyof typeof en;
export type Tr = (k: Key, v?: Record<string, string | number>) => string;

const de: Record<Key, string> = {
  navigation: 'Navigation', 'nav.translate': 'Übersetzen', 'nav.documents': 'Dokumente', 'nav.batch': 'Stapel', 'nav.history': 'Verlauf', 'nav.terms': 'Terminologie', 'nav.dicts': 'Wörterbücher', 'nav.engines': 'Engines', 'nav.settings': 'Einstellungen',
  resizeNav: 'Navigation anpassen', resizeInspector: 'Inspektor anpassen', inspector: 'Inspektor', details: 'Details', close: 'Schliessen', cancel: 'Abbrechen', save: 'Speichern', delete: 'Löschen', open: 'Öffnen', export: 'Exportieren', import: 'Importieren', create: 'Erstellen', rename: 'Umbenennen', browse: 'Durchsuchen…', clear: 'Leeren', ok: 'OK', failed: 'Fehlgeschlagen', yes: 'ja', none: 'keiner', on: 'Ein', off: 'Aus', never: 'nie', loading: 'Wird geladen…',
  startFailed: 'OpenTranslate konnte nicht starten', sourceLang: 'Ausgangssprache', targetLang: 'Zielsprache', swap: 'Sprachen tauschen', engine: 'Engine', online: 'Online: Text geht an {host}', onlineHint: 'Diese Engine sendet Text über das Internet an {host}. Sie bestätigen jede Anfrage.',
  offline: 'Offline', localOnly: 'Nur lokal', offlineHint: 'Mit dieser Engine verlässt nichts diesen Computer.',
  'engine.builtin': 'Eingebaut (offline)', 'engine.libre': 'LibreTranslate (lokal)', 'engine.command': 'Lokales Programm', 'engine.deepl': 'DeepL API', 'engine.google': 'Google Cloud Translation',
  'kind.offline': 'Offline', 'kind.local': 'Lokal', 'kind.cloud': 'Onlinedienst', kind: 'Art',
  'origin.tm': 'Speicher', 'origin.tm_fuzzy': 'Speicher (unscharf)', 'origin.dictionary': 'Wörterbuch', 'origin.glossary': 'Terminologie', 'origin.copy': 'Kopiert (keine Wörter)', 'origin.libre': 'LibreTranslate', 'origin.command': 'Lokales Programm', 'origin.deepl': 'DeepL', 'origin.google': 'Google', 'origin.manual': 'Manuell', 'origin.file': 'Aus der Datei', 'origin.approved': 'Freigegebenes Segment', 'origin.history': 'Textübersetzung', 'origin.tmx': 'TMX-Import', 'origin.builtin': 'Eingebaut', 'origin.none': 'Kein Treffer',
  'status.new': 'Unübersetzt', 'status.draft': 'Entwurf', 'status.translated': 'Übersetzt', 'status.approved': 'Freigegeben',
  'issue.tags': 'Tags ⟦n⟧ weichen von der Quelle ab', 'issue.terms': 'Vorgeschriebene Termini fehlen',
  'filter.all': 'Alle Segmente', 'filter.open': 'Unübersetzt', 'filter.draft': 'Entwürfe', 'filter.translated': 'Übersetzt', 'filter.approved': 'Freigegeben', 'filter.issues': 'Mit Problemen', filter: 'Filter',
  'col.source': 'Quelle', 'col.target': 'Ziel', 'col.status': 'Status', 'col.origin': 'Herkunft', 'col.match': 'Treffer', 'col.name': 'Name', 'col.format': 'Format',
  translate: 'Übersetzen', paste: 'Einfügen', pasteHint: 'Zwischenablage als Ausgangstext einfügen', copyResult: 'Ergebnis kopieren', copied: 'In die Zwischenablage kopiert', pasteBlocked: 'Das Lesen der Zwischenablage ist hier nicht erlaubt. Drücken Sie Ctrl+V im Ausgangstext.',
  chars: 'Zeichen', sourceText: 'Ausgangstext', result: 'Ergebnis', sourcePlaceholder: 'Text eingeben oder einfügen. Ctrl+Enter übersetzt.', resultPlaceholder: 'Hier erscheint die Übersetzung. Unübersetzte Segmente bleiben in der Ausgangssprache und sind markiert.',
  stale: 'Ausgangstext geändert, erneut übersetzen', untranslated: 'unübersetzt', untranslatedHint: 'Keine Übersetzung gefunden: Der Ausgangstext bleibt stehen', untranslatedLegend: 'bleibt in der Ausgangssprache',
  segments: 'Segmente', segment: 'Segment', segCounts: '{d} von {n} übersetzt', noResult: 'Noch nichts übersetzt', noResultHint: 'Die eingebaute Engine nutzt nur Ihren Übersetzungsspeicher, Ihre Wörterbücher und Ihre Terminologie. Sie ist keine maschinelle Übersetzung.', noResultHintOther: 'Geben Sie einen Text ein oder fügen Sie ihn ein und klicken Sie auf Übersetzen.',
  someUntranslated: '{n} Segmente bleiben unübersetzt', 'someUntranslated.one': '1 Segment bleibt unübersetzt', builtinHint: 'Die eingebaute Engine kennt nur, was in Speicher, Wörterbüchern und Terminologie steht.',
  selectSegment: 'Wählen Sie ein Segment, um die Übersetzung zu bearbeiten und Speicher- und Terminologietreffer zu sehen.', translateFirst: 'Übersetzen Sie einen Text, um seine Segmente hier zu bearbeiten.',
  segmentN: 'Segment {n} von {total}', prevSeg: 'Vorheriges Segment', nextSeg: 'Nächstes Segment', context: 'Kontext', targetText: 'Übersetzung', typeTranslation: 'Übersetzung eingeben. Ctrl+Enter gibt frei und geht weiter.',
  approve: 'Freigeben', approveAnyway: 'Trotzdem freigeben', saveSeg: 'Speichern', markDraft: 'Als Entwurf markieren', markTranslated: 'Als übersetzt markieren', copySource: 'Quelle ins Ziel kopieren', clearTarget: 'Übersetzung leeren', copySourceClip: 'Ausgangstext kopieren', copyTargetClip: 'Übersetzung kopieren',
  tagsMissing: 'In der Übersetzung fehlen Tags: {tags}', termMissing: 'Terminus in der Übersetzung nicht verwendet', termMissingX: 'Vorgeschriebener Terminus fehlt: {term}', termUsed: 'in der Übersetzung verwendet',
  tmMatches: 'Übersetzungsspeicher', noTm: 'Keine Speichertreffer', termsHere: 'Terminologie', noTerms: 'Keine Termini in diesem Segment', dictHits: 'Wörterbücher', use: 'Übernehmen', useMatch: 'Diese Übersetzung einfügen', insert: 'Einfügen',
  cloudTitle: 'Text an {engine} senden?', sendOnline: 'Senden', cloudText: '{n} Zeichen Ausgangstext werden an {host} gesendet. Der Dienst verarbeitet sie nach seinen eigenen Bedingungen.', cloudPair: 'Sprachpaar: {src} → {tgt}',
  cloudNoLog: 'OpenTranslate protokolliert weder den Text noch den API-Schlüssel. Sie werden bei jeder Anfrage erneut gefragt.', cloudDocText: 'Der Text der Segmente wird an {host} gesendet.', cloudConfirmOnce: 'Diese Bestätigung gilt genau für diesen Inhalt. Ändert sich das Dokument, werden Sie erneut gefragt.',
  cloudTestText: 'Der Test sendet das Wort «Hello.» an {host}.', document: 'Dokument', files: 'Dateien', segmentsToSend: 'Zu sendende Segmente', server: 'Server',
  docsSub: 'Dateien Segment für Segment übersetzen und im Originalformat exportieren', openDocument: 'Dokument öffnen…', file: 'Datei', openHint: 'Absoluter Pfad. Die Datei wird einmal gelesen und als Kopie gespeichert; das Original wird nie verändert.',
  pathPlaceholder: 'Absoluter Pfad, z. B. /home/ich/text.md oder C:\\Users\\ich\\text.docx', openPair: 'Sprachpaar: {src} → {tgt} (in der Werkzeugleiste ändern)', opened: '{n} geöffnet', openedText: '{n} Segmente', 'openedText.one': '1 Segment',
  noDocs: 'Noch keine Dokumente', noDocsHint: 'Öffnen Sie eine Text-, Markdown-, HTML-, Untertitel-, PO-, XLIFF- oder Word-Datei.', selectDoc: 'Wählen Sie ein Dokument für die Details. Doppelklick oder Enter öffnet es.',
  path: 'Pfad', pair: 'Sprachpaar', size: 'Grösse', progress: 'Fortschritt', progressText: '{d} übersetzt, {a} freigegeben', added: 'Hinzugefügt', changed: 'Geändert', exported: 'Exportiert',
  docCopyNote: 'OpenTranslate arbeitet mit einer gespeicherten Kopie. Das Löschen hier verändert die Datei auf dem Datenträger nicht.', deleteDocTitle: 'Dokument löschen?', deleteDocText: '«{n}» mit allen Segmentübersetzungen aus OpenTranslate löschen? Die Datei auf dem Datenträger bleibt.',
  copyPath: 'Pfad kopieren', backToDocs: 'Zurück zu den Dokumenten', pretranslate: 'Vorübersetzen', pretranslateHint: 'Unübersetzte Segmente mit {e} füllen', engineNotReady: 'Die gewählte Engine ist nicht bereit. Siehe Engines.',
  redoDrafts: 'Auch Entwürfe', redoDraftsHint: 'Auch Segmente ersetzen, die als Entwurf markiert sind', pretranslated: '{n} von {m} Segmenten übersetzt', stillOpen: '{n} Segmente bleiben unübersetzt', 'stillOpen.one': '1 Segment bleibt unübersetzt',
  searchSegments: 'Quelle und Übersetzung durchsuchen', shownOf: '{n} von {m}', noSegMatch: 'Kein Segment passt zum Filter',
  exportDocument: 'Übersetztes Dokument exportieren', saveAs: 'Speichern unter', exportHint: 'Vorgabe ist neben dem Original mit der Zielsprache im Namen. Bestehende Dateien werden nur nach Ihrer Bestätigung ersetzt.',
  existsWarn: 'Diese Datei besteht bereits. Sie werden gefragt, bevor sie ersetzt wird.', exportOpen: '{n} Segmente sind unübersetzt und werden in der Ausgangssprache exportiert.', 'exportOpen.one': '1 Segment ist unübersetzt und wird in der Ausgangssprache exportiert.',
  overwriteTitle: 'Datei ersetzen?', overwriteText: '{p} besteht bereits. Ersetzen?', overwrite: 'Ersetzen', exportedTo: '{p} gespeichert', exportedOpen: '{n} unübersetzte Segmente blieben in der Ausgangssprache', 'exportedOpen.one': '1 unübersetztes Segment blieb in der Ausgangssprache',
  batchSub: '{src} → {tgt} mit {e}', runBatch: 'Dateien übersetzen', batchFiles: 'Dateien ({n})', batchFilesHint: 'Ein absoluter Pfad pro Zeile. Jede Datei wird geöffnet, vorübersetzt und in den Ausgabeordner exportiert.',
  batchPlaceholder: '/home/ich/docs/a.md\n/home/ich/docs/b.po', addFiles: 'Dateien hinzufügen…', typePaths: 'Pfade eingeben, einer pro Zeile.', outDir: 'Ausgabeordner', outDirHint: 'Jedes Ergebnis wird als name.<Zielsprache>.ext in diesem Ordner gespeichert.',
  folderPlaceholder: 'Absoluter Ordnerpfad', overwriteExisting: 'Bestehende Dateien im Ausgabeordner ersetzen', results: 'Ergebnisse', output: 'Ausgabe', problem: 'Problem',
  batchDone: '{n} von {m} Dateien übersetzt', batchFailed: '{n} Dateien fehlgeschlagen', 'batchFailed.one': '1 Datei fehlgeschlagen', batchHelp: 'Unübersetzte Segmente werden in der Ausgangssprache geschrieben. Die Dokumente erscheinen auch unter Dokumente, wo Sie sie prüfen können.',
  batchDocNote: 'Die Datei wurde zur Prüfung unter Dokumente hinzugefügt.',
  'tab.history': 'Textübersetzungen', 'tab.tm': 'Übersetzungsspeicher', historySub: '{n} Textübersetzungen', 'historySub.one': '1 Textübersetzung', searchHistory: 'Verlauf durchsuchen', deleteAll: 'Alle löschen',
  clearHistoryTitle: 'Ganzen Verlauf löschen?', clearHistoryText: 'Alle gespeicherten Textübersetzungen werden gelöscht. Der Übersetzungsspeicher bleibt.', deletedN: '{n} Einträge gelöscht', 'deletedN.one': '1 Eintrag gelöscht',
  date: 'Datum', openInTranslate: 'In Übersetzen öffnen', historyHelp: 'Jede Textübersetzung wird hier gespeichert. Freigegebene Segmente kommen auch in den Übersetzungsspeicher.', noHistory: 'Noch keine Übersetzungen', noHistoryHint: 'Textübersetzungen werden hier automatisch gespeichert.',
  noMatch: 'Nichts passt zur Suche', tmSub: '{src} → {tgt}: {n} Einträge', searchTm: 'Speicher durchsuchen', addEntry: 'Eintrag hinzufügen', importTmx: 'TMX importieren…', exportTmx: 'TMX exportieren…',
  tmHelp: 'Der Speicher wächst durch freigegebene Segmente, freigegebene Textübersetzungen und importierte TMX-Dateien. Exakte Treffer werden direkt verwendet, unscharfe Treffer über dem Schwellenwert als Entwurf eingesetzt.',
  noTmHint: 'Geben Sie Segmente frei oder importieren Sie eine TMX-Datei.', tmxImportHint: 'Nur Einheiten mit {src}- und {tgt}-Varianten werden importiert.', tmxImported: '{n} Speichereinträge hinzugefügt', tmxImportedText: '{u} Einheiten gelesen, {s} übersprungen',
  entriesN: '{n} Einträge', 'entriesN.one': '1 Eintrag',
  termsSub: '{src} → {tgt}: {n} Termini', searchTerms: 'Termini durchsuchen', newTerm: 'Neuer Terminus', editTerm: 'Terminus bearbeiten', termSource: 'Terminus ({l})', termTarget: 'Übersetzung ({l})', note: 'Notiz', caseSensitive: 'Gross- und Kleinschreibung genau beachten', caseShort: 'Schreibung',
  termsHelp: 'Termini werden in der Quelle hervorgehoben. Ein Segment kann nicht freigegeben werden, solange ein vorgeschriebener Terminus fehlt, ausser Sie bestätigen es. Die eingebaute Engine verwendet einen Terminus, wenn er das ganze Segment ist.',
  termAdded: 'Terminus «{n}» hinzugefügt', termSaved: 'Terminus «{n}» gespeichert', deleteTermTitle: 'Terminus löschen?', deleteTermText: '{n} löschen?', noTermsYet: 'Keine Termini für dieses Sprachpaar', noTermsHint: 'Fügen Sie Termini hinzu oder importieren Sie CSV- oder TBX-Dateien.',
  importTerms: 'Terminologie importieren', termsImportHint: 'CSV oder TSV mit Quell- und Zielspalte (Notiz optional) oder TBX-Basic.', termsImported: '{a} hinzugefügt, {u} aktualisiert', skippedN: '{n} Zeilen übersprungen', 'skippedN.one': '1 Zeile übersprungen',
  exportTerms: 'Terminologie als {f} exportieren', termsN: '{n} Termini', 'termsN.one': '1 Terminus',
  dictsSub: 'Wort- und Wendungslisten für die eingebaute Engine', newDict: 'Neues Wörterbuch', dictionary: 'Wörterbuch', entries: 'Einträge', dictEnabled: 'Dieses Wörterbuch verwenden', importCsv: 'CSV importieren…', searchEntries: 'Einträge durchsuchen',
  dictHelp: 'Die eingebaute Engine verwendet einen Wörterbucheintrag, wenn er dem ganzen Segment entspricht. Treffer innerhalb eines Segments stehen im Inspektor.', noDicts: 'Keine Wörterbücher', noDictsHint: 'Erstellen Sie ein Wörterbuch und fügen Sie Einträge hinzu oder importieren Sie eine CSV-Datei.',
  deleteDictTitle: 'Wörterbuch löschen?', deleteDictText: '«{n}» mit {m} Einträgen löschen?', entryExists: 'Dieser Eintrag besteht bereits', dictImportHint: 'Zwei Spalten: Quelle, Ziel. Getrennt durch Komma, Semikolon oder Tabulator.', dictImported: '{n} Einträge hinzugefügt', dictImportedText: '{d} doppelt, {s} Zeilen übersprungen',
  enginesSub: 'Offline-, lokale und optionale Online-Engines', engineSettings: 'Engine', useEngine: 'Diese Engine verwenden', inUse: 'in Verwendung', thisComputer: 'dieser Computer', ready: 'Bereit', notReady: 'Nicht bereit', apiKey: 'API-Schlüssel',
  keyFileShort: 'Textdatei', keyKeychainShort: 'Schlüsselbund', 'reason.not_configured': 'Nicht eingerichtet', 'reason.not_loopback': 'Keine lokale Adresse (nur 127.0.0.1, ::1 oder localhost)', 'reason.bad_url': 'Die Adresse ist ungültig',
  'reason.insecure_endpoint': 'Für diese Adresse ist nur https erlaubt', 'reason.not_absolute': 'Der Programmpfad ist nicht absolut', 'reason.not_installed': 'Nicht installiert: Das Programm wurde nicht gefunden', 'reason.invalid': 'Die Einrichtung ist ungültig',
  'reason.disabled': 'Aus (Onlinedienste sind standardmässig aus)', 'reason.no_key': 'Kein API-Schlüssel gespeichert', 'reason.unknown': 'Nicht verfügbar',
  'engineHelp.builtin': 'Nutzt nur Ihren Übersetzungsspeicher (exakt und unscharf), Ihre Wörterbücher und Ihre Terminologie. Das ist keine maschinelle Übersetzung: Segmente ohne Treffer bleiben unübersetzt und sind markiert.',
  'engineHelp.libre': 'Nutzt einen LibreTranslate-Server, den Sie selbst auf diesem Computer betreiben. Nur Loopback-Adressen werden akzeptiert. OpenTranslate lädt den Server weder herunter noch startet es ihn.',
  'engineHelp.command': 'Startet ein Übersetzungsprogramm, das Sie selbst installiert haben, ohne Shell. Jedes Segment wird als eine Zeile auf die Standardeingabe geschrieben; das Programm muss mit einer Zeile pro Segment antworten. {src} und {tgt} in den Argumenten werden durch die Sprachcodes ersetzt. OpenTranslate lädt nie Programme oder Modelle herunter.',
  'engineHelp.deepl': 'DeepL API (Free oder Pro). Standardmässig aus. Jede Anfrage wird bestätigt und sendet den Text an DeepL. Schlüssel mit der Endung :fx verwenden api-free.deepl.com.',
  'engineHelp.google': 'Google Cloud Translation, Basic-Edition (v2), mit API-Schlüssel. Standardmässig aus. Jede Anfrage wird bestätigt und sendet den Text an Google.',
  libreUrl: 'Serveradresse', libreUrlHint: 'Zum Beispiel http://127.0.0.1:5000. Andere Hosts werden abgelehnt.', program: 'Programm', programHint: 'Absoluter Pfad zu einem Programm, das Sie installiert haben.', programPlaceholder: '/usr/local/bin/mein-uebersetzer',
  arguments: 'Argumente', argumentsHint: 'Ein Argument pro Zeile. {src} und {tgt} werden ersetzt.', timeoutS: 'Zeitlimit (Sekunden)', engineSaved: 'Engine-Einstellungen gespeichert',
  cloudWarn: 'Text, den Sie mit dieser Engine übersetzen, verlässt diesen Computer und wird an {host} gesendet.', cloudEnable: 'Diesen Onlinedienst erlauben', testEngine: 'Testen', testLangs: 'Erreichbar: {n} Sprachen ({ms} ms)', testSample: 'Antwort: «{s}» ({ms} ms)',
  noKeyYet: 'Kein Schlüssel gespeichert.', keyInKeychain: 'Ein Schlüssel ist im Schlüsselbund des Systems gespeichert.', keyInFile: 'Ein Schlüssel ist in einer Textdatei im Datenordner gespeichert.', keyPlaceholder: 'API-Schlüssel einfügen', saveKey: 'Schlüssel speichern', removeKey: 'Schlüssel entfernen',
  keyStored: 'Schlüssel im Schlüsselbund gespeichert', keyStoredFile: 'Schlüssel in einer Textdatei gespeichert', keyRemoved: 'Schlüssel entfernt',
  plainTitle: 'Schlüssel in einer Textdatei speichern?', plainText: 'Der Schlüsselbund des Systems ist nicht verfügbar ({detail}). Der Schlüssel kann unverschlüsselt im Datenordner gespeichert werden; wer Ihre Dateien lesen kann, kann ihn lesen.', plainAction: 'Unverschlüsselt speichern',
  enginesNote: 'Online-Engines bleiben aus, bis Sie sie einschalten und einen Schlüssel speichern. Schlüssel werden nie angezeigt, protokolliert oder an andere Stellen als ihren Dienst gesendet.',
  settingsSub: 'Darstellung, Übersetzung und Daten', appearance: 'Darstellung', uiLanguage: 'Sprache', uiLanguageHint: 'Deutsch verwendet Schweizer Formate (03.12.2026, 1’234.50).', theme: 'Farbschema', 'theme.system': 'Wie das System', 'theme.light': 'Hell', 'theme.dark': 'Dunkel',
  translation: 'Übersetzung', fuzzyMin: 'Schwellenwert für unscharfe Treffer', fuzzyMinHint: 'Speichertreffer mit weniger Ähnlichkeit werden nicht verwendet.', tmFirst: 'Speicher vor Engine', tmFirstHint: 'Exakte Speichertreffer werden verwendet, bevor eine lokale oder Online-Engine gefragt wird.',
  data: 'Daten', dataFolder: 'Datenordner', database: 'Datenbank', version: 'Version', plainKeysWarn: 'Ein API-Schlüssel ist unverschlüsselt im Datenordner gespeichert.', testBaseWarn: 'Eine Testadresse für Online-Engines ist aktiv. Das gibt es nur in Testversionen.',
  formats: 'Dateiformate', formatsHint: 'Was OpenTranslate beim Schreiben der übersetzten Datei unverändert lässt. Andere Formate werden abgelehnt.', extensions: 'Endungen', keeps: 'Bleibt erhalten', notKept: 'Nicht übersetzt oder nicht erhalten',
  'fmt.text': 'Reiner Text', 'fmt.markdown': 'Markdown', 'fmt.html': 'HTML', 'fmt.srt': 'SubRip-Untertitel', 'fmt.vtt': 'WebVTT-Untertitel', 'fmt.po': 'gettext PO', 'fmt.xliff12': 'XLIFF 1.2', 'fmt.xliff20': 'XLIFF 2.0', 'fmt.docx': 'Word (DOCX)',
  'keep.line_endings': 'Zeilenenden', 'keep.blank_lines': 'Leerzeilen', 'keep.whitespace': 'Leerzeichen am Anfang und Ende', 'keep.encodings': 'andere Kodierungen als UTF-8', 'keep.code_blocks': 'Codeblöcke', 'keep.inline_code': 'Inline-Code', 'keep.link_urls': 'Link-URLs',
  'keep.images': 'Bilder', 'keep.front_matter': 'Front Matter', 'keep.html_blocks': 'HTML-Blöcke', 'keep.tables': 'Tabellenaufbau', 'keep.list_markers': 'Listenzeichen', 'keep.image_alt': 'Alternativtext von Bildern', 'keep.html_block_text': 'Text in HTML-Blöcken',
  'keep.tags': 'Tags', 'keep.attributes': 'Attribute (title, alt, placeholder, aria-label werden übersetzt)', 'keep.scripts_styles': 'Skripte und Styles', 'keep.code_pre': 'code und pre', 'keep.translate_no': 'translate="no"', 'keep.comments': 'Kommentare',
  'keep.css_content': 'CSS-Inhalte', 'keep.js_strings': 'JavaScript-Zeichenketten', 'keep.timings': 'Zeitangaben', 'keep.numbering': 'Nummerierung', 'keep.inline_tags': 'Inline-Tags', 'keep.reflow': 'Zeilenlängen werden nicht neu umbrochen', 'keep.cue_settings': 'Cue-Einstellungen',
  'keep.notes_styles': 'NOTE-, STYLE- und REGION-Blöcke', 'keep.context': 'Kontext (msgctxt)', 'keep.placeholders': 'Platzhalter wie %s und {name}', 'keep.plural_forms': 'Pluralformen', 'keep.fuzzy_flag': 'Fuzzy-Markierung', 'keep.plural_count': 'zusätzliche Pluralformen der Zielsprache',
  'keep.inline_elements': 'Inline-Elemente', 'keep.state': 'Status-Attribute', 'keep.other_elements': 'andere Elemente', 'keep.seg_source': 'seg-source', 'keep.alt_trans': 'alt-trans', 'keep.modules': 'Moduldaten',
  'keep.runs': 'Textabschnitte (Runs)', 'keep.styles': 'Formatvorlagen', 'keep.tabs_breaks': 'Tabulatoren und Umbrüche', 'keep.fields': 'Felder', 'keep.headers_footers': 'Kopf- und Fusszeilen', 'keep.footnotes': 'Fussnoten', 'keep.text_boxes_order': 'Textfelder in Lesereihenfolge', 'keep.tracked_changes': 'Änderungsverfolgung',
  shortcuts: 'Tastenkürzel', 'key.nav': 'Ansicht wechseln', 'key.translate': 'Übersetzen (im Ausgangstext)', 'key.approve': 'Segment freigeben und zum nächsten', 'key.save': 'Segment speichern', 'key.copySource': 'Quelle ins Ziel kopieren',
  'key.move': 'Vorheriges / nächstes Segment', 'key.edit': 'Gewähltes Segment bearbeiten', 'key.search': 'In der aktuellen Ansicht suchen', 'key.copyResult': 'Ergebnis kopieren', 'key.open': 'Dokument öffnen', 'key.export': 'Offenes Dokument exportieren',
  sbCounts: '{n} Segmente, {d} übersetzt, {a} freigegeben', sbIssues: '{n} mit Problemen', sbTm: 'Speicher: {n}', sbTerms: 'Termini: {n}', sbData: 'Daten: {p}',
  'field.text': 'Text', 'field.src': 'Ausgangssprache', 'field.tgt': 'Zielsprache', 'field.path': 'Pfad', 'field.name': 'Name', 'field.source': 'Quelle', 'field.target': 'Übersetzung', 'field.note': 'Notiz', 'field.key': 'API-Schlüssel',
  'field.engine': 'Engine', 'field.status': 'Status', 'field.out_dir': 'Ausgabeordner', 'field.paths': 'Dateien', 'field.url': 'Adresse', 'field.program': 'Programm', 'field.args': 'Argumente', 'field.timeout_s': 'Zeitlimit', 'field.id': 'ID', 'field.settings': 'Einstellungen', 'field.fuzzy_min': 'Schwellenwert für unscharfe Treffer',
  'err.bad_file': 'Die Datei kann nicht als {format} gelesen werden: {detail}', 'err.bad_url': 'Die Adresse ist ungültig: {url}', 'err.changed_source': 'Die Quelle hat sich geändert. Öffnen Sie sie erneut.', 'err.cloud_confirm_required': 'Bestätigen Sie zuerst das Senden an {engine}',
  'err.command_failed': 'Das Übersetzungsprogramm ist fehlgeschlagen ({code}): {detail}', 'err.command_output': 'Das Übersetzungsprogramm gab eine unerwartete Antwort: {detail}', 'err.confirm_required': 'Bestätigen Sie zuerst das Senden an {engine}',
  'err.db': 'Datenbankfehler: {detail}', 'err.db_newer': 'Die Datenbank stammt von einem neueren OpenTranslate: {path}', 'err.duplicate': 'Dieser Eintrag besteht bereits', 'err.engine_reply': '{engine} gab eine Antwort, die OpenTranslate nicht lesen kann: {detail}',
  'err.engine_unavailable': '{engine} ist nicht bereit: {reason}', 'err.engine_unreachable': '{engine} ist unter {host} nicht erreichbar', 'err.engine_auth': '{engine} hat den API-Schlüssel abgelehnt (HTTP {status})', 'err.engine_quota': '{engine}: Kontingent oder Ratenlimit erreicht (HTTP {status})',
  'err.engine_status': '{engine} antwortete mit HTTP {status}: {detail}', 'err.exists': 'Die Datei besteht bereits: {path}', 'err.insecure_endpoint': 'Für diese Adresse ist nur https erlaubt', 'err.invalid': 'Ungültiger Wert für {field}', 'err.io': 'Dateifehler: {message}',
  'err.is_folder': 'Das ist ein Ordner: {path}', 'err.keychain_unavailable': 'Der Schlüsselbund des Systems ist nicht verfügbar: {detail}', 'err.not_a_file': 'Keine Datei: {path}', 'err.not_a_folder': 'Kein Ordner: {path}', 'err.not_absolute': 'Kein absoluter Pfad: {path}',
  'err.not_configured': 'Nicht eingerichtet', 'err.not_found': 'Nicht gefunden: {key}', 'err.not_installed': 'Programm nicht gefunden: {path}', 'err.not_loopback': 'Nur lokale Adressen sind erlaubt, nicht {host}', 'err.nothing_to_translate': 'Die Datei enthält keinen übersetzbaren Text',
  'err.required': '{field} ist erforderlich', 'err.same_as_source': 'Wählen Sie eine andere Datei als das Original', 'err.same_language': 'Ausgangs- und Zielsprache sind gleich', 'err.settings_corrupt': 'Die Einstellungsdatei ist nicht lesbar und wurde nicht verändert: {path}', 'err.secrets_corrupt': 'Die Schlüsseldatei im Datenordner ist nicht lesbar und wurde nicht verändert',
  'err.spawn_failed': 'Das Programm konnte nicht gestartet werden: {detail}', 'err.tags_mismatch': 'Tags ⟦n⟧ weichen in den Segmenten {segments} von der Quelle ab', 'err.term_missing': 'Vorgeschriebene Termini fehlen: {terms}', 'err.timeout': 'Keine Antwort innerhalb von {seconds} Sekunden',
  'err.too_large': 'Die Datei ist grösser als {max} Bytes', 'err.too_long': '{field}: höchstens {max} Zeichen', 'err.unknown_command': 'Unbekannter Befehl', 'err.unsupported_format': 'Dateien vom Typ .{ext} werden nicht unterstützt', 'err.unsupported_language': 'Sprache nicht unterstützt: {lang}',
  'err.unreachable': 'Der OpenTranslate-Dienst ist nicht erreichbar', 'err.desktop_only': 'Nur in der Desktop-App verfügbar',
};

export const dicts = { en, de };
export type Lang = keyof typeof dicts;

export function initialLang(): Lang {
  const saved = localStorage.getItem('opentranslate.lang');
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

export function translateError(lang: Lang, e: Pick<ApiError, 'code' | 'message' | 'params'>, locale: Locale): string {
  const key = `err.${e.code}` as Key;
  if (!(key in en)) return e.message;
  const v: Record<string, string | number> = { message: e.message };
  for (const [k, x] of Object.entries(e.params ?? {})) {
    if (typeof x === 'number') v[k] = k === 'status' || k === 'code' ? x : fmtNumber(x, locale);
    else if (typeof x === 'string') v[k] = x;
    else if (Array.isArray(x)) v[k] = x.join(', ');
  }
  if (typeof e.params?.field === 'string') {
    const f = `field.${e.params.field}` as Key;
    v.field = f in en ? translate(lang, f) : e.params.field;
  }
  if (typeof e.params?.engine === 'string') {
    const n = `engine.${e.params.engine}` as Key;
    if (n in en) v.engine = translate(lang, n);
  }
  if (typeof e.params?.reason === 'string') {
    const r = `reason.${e.params.reason || 'unknown'}` as Key;
    v.reason = r in en ? translate(lang, r) : e.params.reason;
  }
  return translate(lang, key, v);
}

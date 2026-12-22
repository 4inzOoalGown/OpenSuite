import type { ApiError } from './api';
import { fmtNumber, type Locale } from './model';

const en = {
  search: 'Search', searchPlaceholder: 'Search names, folders, tags, metadata', navigation: 'Navigation', filters: 'Filters', viewMode: 'View', grid: 'Grid', list: 'List',
  'nav.catalogue': 'Catalogue', 'nav.folders': 'Library folders', collections: 'Collections', projects: 'Projects', tags: 'Tags', inspector: 'Inspector',
  'view.all': 'All assets', 'view.image': 'Images', 'view.audio': 'Audio', 'view.model': '3D models', 'view.textures': 'Textures', 'view.duplicates': 'Duplicates',
  'view.missing': 'Missing', 'view.problems': 'Problems', collectionN: 'Collection: {n}', projectN: 'Project: {n}', tagN: 'Tag: {n}',
  addFolder: 'Add folder', rescan: 'Rescan', cancelScan: 'Cancel', settings: 'Settings', rescanFolder: 'Rescan this folder', removeLibrary: 'Remove from catalogue',
  assetsN: '{n} assets', 'assetsN.one': '1 asset', groupsN: '{n} duplicate groups', 'groupsN.one': '1 duplicate group', selectedN: '{n} selected',
  sortBy: 'Sort by', 'sort.name': 'Name', 'sort.mtime': 'Modified', 'sort.size': 'Size', 'sort.rating': 'Rating', 'sort.kind': 'Type', 'sort.dimensions': 'Dimensions', 'sort.path': 'Folder',
  'col.preview': 'Preview', 'col.name': 'Name', 'col.type': 'Type', 'col.info': 'Dimensions / length', 'col.size': 'Size', 'col.modified': 'Modified', 'col.rating': 'Rating', 'col.tags': 'Tags',
  'col.folder': 'Folder', 'col.files': 'File names', 'col.copies': 'Copies', 'col.wasted': 'Extra space', 'col.hash': 'BLAKE3 hash', 'col.problem': 'Problem', 'col.file': 'File or folder', 'col.message': 'Reason',
  'f.format': 'Format', 'f.any': 'Any', 'f.minW': 'Min. width', 'f.minH': 'Min. height', 'f.minSize': 'Min. size', 'f.maxSize': 'Max. size', 'f.rating': 'Min. rating', 'f.reset': 'Reset filters',
  'kind.image': 'Image', 'kind.audio': 'Audio', 'kind.model': '3D model',
  'status.ok': 'OK', 'status.error': 'Not readable as this format', 'status.unreadable': 'No read permission', 'status.missing': 'Missing',
  'empty.noLibraries': 'No library folder yet', 'empty.noLibrariesHint': 'Add a folder with images, audio or 3D models. Files are only read, never changed, moved or deleted.',
  'empty.noMatch': 'No asset matches the search or filters', 'empty.all': 'No assets indexed yet', 'empty.missing': 'No missing files', 'empty.problems': 'No files with problems',
  'empty.duplicates': 'No duplicates found', 'empty.textures': 'No textures', 'empty.kind': 'No assets of this type', 'empty.folder': 'No assets in this folder',
  'empty.collection': 'This collection is empty', 'empty.project': 'No asset is linked to this project', 'empty.tag': 'No asset has this tag',
  dupHelp: 'Duplicates are files with the same BLAKE3 hash over their full content, not just the same name or size.',
  indexing: 'Indexing…', noFoldersYet: 'Add a folder to start.', noCollections: 'No collections', noProjects: 'No projects',
  newCollection: 'New collection', newProject: 'New project', libUnavailable: 'Folder not available', showMore: 'Show more ({n} of {m} shown)',
  allGroups: 'All duplicate groups', verify: 'Verify contents', verifiedSame: 'All {n} files are identical (checked {d})', verifiedDiffer: '{n} files differ now; rescan',
  'verifiedDiffer.one': '1 file differs now; rescan',
  scanIssues: 'Problems from the last scan ({n})', noIssues: 'The last scan found no problems.',
  'issue.parse_error': 'Not readable', 'issue.unreadable': 'No access', 'issue.unreadable_dir': 'Folder not readable', 'issue.library_unavailable': 'Folder not available',
  'scanState.done': 'finished', 'scanState.cancelled': 'cancelled', 'scanState.failed': 'failed', 'scanState.running': 'interrupted',
  sbIndexing: 'Indexing {d} / {n} files', sbListing: 'Listing files in {p}', sbDone: 'Indexing finished: {n} new, {c} changed, {m} missing, {e} problems',
  sbCancelled: 'Indexing cancelled; files not reached are unchanged', sbFailed: 'Indexing failed {m}', sbLast: 'Last scan {d} ({s})', sbNever: 'Not indexed yet',
  sbAssets: '{n} assets, {s}', sbMissing: '{n} missing', sbIssues: '{n} problems', 'sbIssues.one': '1 problem', sbData: 'Data: {p}', resizeNav: 'Resize navigation', resizeInspector: 'Resize inspector',
  selectAsset: 'Select an asset to see its preview and metadata.', openPreview: 'Open preview', copyPath: 'Copy path', removeFromCatalogue: 'Remove from catalogue',
  removeAllMissing: 'Remove all missing from catalogue', removeMissingN: 'Remove {n} missing from catalogue', removeMissingTitle: 'Remove {n} missing assets from the catalogue?',
  'removeMissingTitle.one': 'Remove 1 missing asset from the catalogue?',
  removeMissingBody: 'Only the catalogue entries (tags, rating, licence, collections) are removed. No file is touched.', removedN: '{n} removed from the catalogue',
  removeLibraryTitle: 'Remove {p} from the catalogue?', removeLibraryBody: 'The folder and its files stay where they are. Only the catalogue entries, tags and ratings of its assets are removed.',
  libraryRemoved: 'Folder removed from the catalogue', libraryAdded: 'Folder added',
  deleteCollectionTitle: 'Delete collection {n}?', deleteProjectTitle: 'Delete project {n}?', deleteGroupBody: 'The assets stay in the catalogue; only the grouping is deleted.',
  delete: 'Delete', rename: 'Rename', create: 'Create', renamed: 'Renamed to {n}', groupCreated: '{n} created', renameTitle: 'Rename {n}', groupAddsN: '{n} selected assets will be added',
  'groupAddsN.one': '1 selected asset will be added',
  addToN: 'Add to {n}', linkToN: 'Link to project {n}', addToCollection: 'Add to collection', addToProject: 'Link to project', removeFrom: 'Remove from {n}',
  rating: 'Rating', ratingN: '{n} stars', 'ratingN.one': '1 star', ratingClear: 'Clear rating', tagsCommon: 'Tags on all selected', addTag: 'Add tag', addTagHint: 'Add tags, separated by commas', removeTag: 'Remove tag {t}',
  properties: 'Properties', texture: 'Texture', texAutoYes: 'Automatic: texture', texAutoNo: 'Automatic: not a texture', texYes: 'Mark as texture', texNo: 'Not a texture', texAuto: 'Automatic',
  'field.path': 'Path', 'field.size': 'Size', 'field.modified': 'Modified', 'field.type': 'Type', 'field.dimensions': 'Dimensions', 'field.color': 'Colour type', 'field.duration': 'Duration',
  'field.sampleRate': 'Sample rate', 'field.channels': 'Channels', 'field.codec': 'Codec', 'field.vertices': 'Vertices', 'field.triangles': 'Triangles', 'field.bbox': 'Bounding box',
  'field.encoding': 'Encoding', 'field.generator': 'Generator', 'field.hash': 'BLAKE3', 'field.licence': 'Licence', 'field.source_url': 'Source URL', 'field.attribution': 'Attribution',
  'field.folder': 'Folder', 'field.name': 'Name', 'field.cache_mb': 'Thumbnail cache limit (MB)', 'field.texture_folders': 'Texture folder names', 'field.texture_suffixes': 'Texture name suffixes',
  'field.tag': 'Tag', 'field.rating': 'Rating', 'field.ids': 'Assets', 'field.id': 'ID', 'field.kind': 'Kind', 'field.query': 'Query', 'field.settings': 'Settings', 'field.hash_arg': 'Hash',
  contentIs: 'content is {f}', notHashed: 'not hashed (file not readable)', none: 'none', materials: 'Materials', texturesReferenced: 'Textures referenced', buffers: 'Binary buffers',
  mtlMissing: 'Material libraries not found', refMissing: 'not found', refOutside: 'outside the folder, not read', audioTags: 'Audio tags',
  unreadableReason: 'The file cannot be read: {e}', parseReason: 'The file could not be read as this format: {e}', thumbReason: 'Thumbnail failed: {e}',
  licence: 'Licence and source', licenceHint: 'e.g. CC-BY-4.0', attributionHint: 'Credit line as required by the licence', saveLicence: 'Save licence', licenceSaved: 'Licence saved', reset: 'Reset',
  duplicatesN: '{n} identical copies elsewhere', 'duplicatesN.one': '1 identical copy elsewhere', noDuplicates: 'No identical copies', showGroup: 'Show duplicate group',
  'pv.zoomIn': 'Zoom in', 'pv.zoomOut': 'Zoom out', 'pv.fit': 'Fit', 'pv.imageFailed': 'The web view cannot display this image.', 'pv.audioUnsupported': 'This audio format cannot be played by the web view on this system.',
  'pv.audioDecode': 'The audio could not be decoded.', 'pv.audioFailed': 'The audio could not be played.', 'pv.noWebgl': 'WebGL is not available in this web view',
  'pv.modelFailed': '3D preview failed: {e}', 'pv.orbit': 'Drag to orbit, right-drag to pan, wheel to zoom', 'pv.trisShown': '{n} triangles shown',
  'pv.missing': 'The file is missing. It was not found at the last scan.', 'pv.unreadable': 'No preview: {e}', 'pv.failed': 'No preview: {e}', 'pv.load': 'Load preview ({s})', 'pv.loading': 'Loading preview…',
  'pv.converted': 'Shown as a PNG conversion; the original file is unchanged.',
  addFolderTitle: 'Add library folder', addFolderHelp: 'OpenAsset indexes PNG, JPEG, WebP, TIFF, WAV, MP3, FLAC, OBJ, STL, glTF and GLB files in this folder and its subfolders. Files are only read.',
  folderPlaceholder: 'Absolute path of a folder', browse: 'Browse', indexNow: 'Index now',
  language: 'Language', theme: 'Appearance', 'theme.system': 'Follow system', 'theme.light': 'Light', 'theme.dark': 'Dark', thumbCache: 'Thumbnail cache',
  cacheHint: 'Least recently used thumbnails are deleted when the cache is larger than this.', cacheUsed: 'In use', cacheStats: '{b} in {n} thumbnails, {e} failed previews', clearCache: 'Clear cache',
  textureRules: 'Texture rules', textureRulesHelp: 'An image counts as a texture if one of its folders has one of these names, or its name ends with _<suffix> (for example brick_normal.png). You can override it per image.',
  previewLog: 'Preview errors', logEmpty: 'No preview errors logged.', dataFolder: 'Data folder', version: 'Version {v}', ftsOn: 'full-text search (FTS5) on', ftsOff: 'full-text search not available',
  save: 'Save', settingsSaved: 'Settings saved', cancel: 'Cancel', close: 'Close', failed: 'Action failed',
  'err.invalid': 'Invalid value for {field}', 'err.required': '{field} is required', 'err.not_found': 'Not found: {key}', 'err.io': 'File error: {message}', 'err.db': 'Catalogue error: {message}',
  'err.db_newer': 'The catalogue was written by a newer OpenAsset: {path}', 'err.too_long': '{field}: at most {max} characters', 'err.control_chars': '{field} contains control characters',
  'err.duplicate_name': '{name} already exists', 'err.scan_running': 'Indexing is running; wait or cancel it first', 'err.not_absolute': 'Not an absolute path: {path}',
  'err.not_a_folder': 'Not a folder: {path}', 'err.overlap': 'The folder overlaps a library folder or the data folder: {path}', 'err.already_added': 'Already a library folder: {path}',
  'err.unknown_command': 'Unknown command', 'err.bad_url': 'The source URL must start with http:// or https://', 'err.preview_too_large': 'The file is larger than {max} MiB; no preview',
  'err.preview_failed': 'Preview failed: {message}', 'err.missing': 'The file is missing', 'err.other': '{message}', 'err.unreachable': 'The OpenAsset service is not reachable',
  'view.similar': 'Similar images', 'view.moved': 'Moved files', 'empty.similar': 'No images that look similar', 'empty.moved': 'Nothing to decide. Moved files with a clear match are recognised by themselves.',
  similarHelp: 'These images look similar, for example resized or saved again. Their files differ. Exact copies are listed under Duplicates.', groupLooksSimilar: '{n} images look similar', firstShown: 'The first {n} are shown.',
  mostPixels: 'Most pixels', chosen: 'Chosen image', level: 'Strictness', 'level.strict': 'Strict', 'level.normal': 'Normal', 'level.loose': 'Loose', comparing: 'Comparing images…', allSimilar: 'All similar images',
  likeN: 'Looks similar to {n}', findSimilar: 'Find similar', similarGroupsN: '{n} groups', 'similarGroupsN.one': '1 group', similarN: '{n} images look similar', 'similarN.one': '1 image looks similar',
  likePlain: 'This image has almost only one colour, so there is nothing to compare.', likePending: 'This image has not been compared yet. Rescan first.', likeFailed: 'This image could not be compared: {e}',
  likeNone: 'No other image looks similar at this strictness.', movedHelp: 'A file that was renamed or moved keeps its tags, rating, licence, collections and projects. If the match is not clear, you decide here.',
  movedOpenN: '{n} to decide', movedRecent: 'Recognised again', moveAuto: 'automatic', moveByHand: 'by hand', sameFile: 'This is the same file', 'moveWhy.several': 'Several missing or new files have this content.',
  'moveWhy.known': 'This file was already in the catalogue before the other one went missing.', 'moveWhy.edits': 'Both entries have their own rating, licence or texture mark.',
  'moveWhy.unsure': 'The files are empty, so the content says nothing.', 'moveWhy.clear': 'The match is clear. It is joined at the next rescan if both places can be checked.', sameTitle: 'Is this the same file?',
  sameBody: 'The entry {a} now points to {b} and keeps its tags, rating, licence, collections and projects. Tags and collections of both are kept; if both have a rating or licence, that of the missing entry stays. No file is changed. This cannot be undone.',
  sameDone: 'The entry points to the new place', movedToast: 'Moved files recognised', sbMoved: '{n} moved files recognised again', 'sbMoved.one': '1 moved file recognised again', mainColors: 'Main colours',
  copyColor: 'Copy {c} ({n})', copied: '{v} copied', 'f.color': 'Colour', 'color.red': 'Red', 'color.orange': 'Orange', 'color.brown': 'Brown', 'color.yellow': 'Yellow', 'color.green': 'Green', 'color.cyan': 'Cyan',
  'color.blue': 'Blue', 'color.purple': 'Purple', 'color.pink': 'Pink', 'color.black': 'Black', 'color.grey': 'Grey', 'color.white': 'White', 'field.level': 'Strictness',
  'err.not_a_move': 'One file must be missing and the other one present. Rescan and try again.', 'err.other_content': 'The two files do not have the same content',
  'err.desktop_only': 'Only available in the desktop app',
} as const;

export type Key = keyof typeof en;
export type Tr = (k: Key, v?: Record<string, string | number>) => string;

const de: Record<Key, string> = {
  search: 'Suchen', searchPlaceholder: 'Namen, Ordner, Tags, Metadaten suchen', navigation: 'Navigation', filters: 'Filter', viewMode: 'Ansicht', grid: 'Raster', list: 'Liste',
  'nav.catalogue': 'Katalog', 'nav.folders': 'Bibliotheksordner', collections: 'Sammlungen', projects: 'Projekte', tags: 'Tags', inspector: 'Inspektor',
  'view.all': 'Alle Assets', 'view.image': 'Bilder', 'view.audio': 'Audio', 'view.model': '3D-Modelle', 'view.textures': 'Texturen', 'view.duplicates': 'Duplikate',
  'view.missing': 'Fehlend', 'view.problems': 'Probleme', collectionN: 'Sammlung: {n}', projectN: 'Projekt: {n}', tagN: 'Tag: {n}',
  addFolder: 'Ordner hinzufügen', rescan: 'Neu einlesen', cancelScan: 'Abbrechen', settings: 'Einstellungen', rescanFolder: 'Diesen Ordner neu einlesen', removeLibrary: 'Aus dem Katalog entfernen',
  assetsN: '{n} Assets', 'assetsN.one': '1 Asset', groupsN: '{n} Duplikatgruppen', 'groupsN.one': '1 Duplikatgruppe', selectedN: '{n} ausgewählt',
  sortBy: 'Sortieren nach', 'sort.name': 'Name', 'sort.mtime': 'Geändert', 'sort.size': 'Grösse', 'sort.rating': 'Bewertung', 'sort.kind': 'Typ', 'sort.dimensions': 'Abmessungen', 'sort.path': 'Ordner',
  'col.preview': 'Vorschau', 'col.name': 'Name', 'col.type': 'Typ', 'col.info': 'Abmessungen / Länge', 'col.size': 'Grösse', 'col.modified': 'Geändert', 'col.rating': 'Bewertung', 'col.tags': 'Tags',
  'col.folder': 'Ordner', 'col.files': 'Dateinamen', 'col.copies': 'Kopien', 'col.wasted': 'Zusätzlicher Platz', 'col.hash': 'BLAKE3-Hash', 'col.problem': 'Problem', 'col.file': 'Datei oder Ordner', 'col.message': 'Grund',
  'f.format': 'Format', 'f.any': 'Alle', 'f.minW': 'Min. Breite', 'f.minH': 'Min. Höhe', 'f.minSize': 'Min. Grösse', 'f.maxSize': 'Max. Grösse', 'f.rating': 'Min. Bewertung', 'f.reset': 'Filter zurücksetzen',
  'kind.image': 'Bild', 'kind.audio': 'Audio', 'kind.model': '3D-Modell',
  'status.ok': 'OK', 'status.error': 'In diesem Format nicht lesbar', 'status.unreadable': 'Keine Leseberechtigung', 'status.missing': 'Fehlt',
  'empty.noLibraries': 'Noch kein Bibliotheksordner', 'empty.noLibrariesHint': 'Fügen Sie einen Ordner mit Bildern, Audio oder 3D-Modellen hinzu. Dateien werden nur gelesen, nie verändert, verschoben oder gelöscht.',
  'empty.noMatch': 'Kein Asset passt zur Suche oder zu den Filtern', 'empty.all': 'Noch keine Assets indexiert', 'empty.missing': 'Keine fehlenden Dateien', 'empty.problems': 'Keine Dateien mit Problemen',
  'empty.duplicates': 'Keine Duplikate gefunden', 'empty.textures': 'Keine Texturen', 'empty.kind': 'Keine Assets dieses Typs', 'empty.folder': 'Keine Assets in diesem Ordner',
  'empty.collection': 'Diese Sammlung ist leer', 'empty.project': 'Mit diesem Projekt ist kein Asset verknüpft', 'empty.tag': 'Kein Asset hat diesen Tag',
  dupHelp: 'Duplikate sind Dateien mit gleichem BLAKE3-Hash über den ganzen Inhalt, nicht nur mit gleichem Namen oder gleicher Grösse.',
  indexing: 'Wird indexiert…', noFoldersYet: 'Fügen Sie einen Ordner hinzu.', noCollections: 'Keine Sammlungen', noProjects: 'Keine Projekte',
  newCollection: 'Neue Sammlung', newProject: 'Neues Projekt', libUnavailable: 'Ordner nicht verfügbar', showMore: 'Mehr anzeigen ({n} von {m} angezeigt)',
  allGroups: 'Alle Duplikatgruppen', verify: 'Inhalt prüfen', verifiedSame: 'Alle {n} Dateien sind identisch (geprüft {d})', verifiedDiffer: '{n} Dateien unterscheiden sich jetzt; neu einlesen',
  'verifiedDiffer.one': '1 Datei unterscheidet sich jetzt; neu einlesen',
  scanIssues: 'Probleme des letzten Einlesens ({n})', noIssues: 'Beim letzten Einlesen gab es keine Probleme.',
  'issue.parse_error': 'Nicht lesbar', 'issue.unreadable': 'Kein Zugriff', 'issue.unreadable_dir': 'Ordner nicht lesbar', 'issue.library_unavailable': 'Ordner nicht verfügbar',
  'scanState.done': 'abgeschlossen', 'scanState.cancelled': 'abgebrochen', 'scanState.failed': 'fehlgeschlagen', 'scanState.running': 'unterbrochen',
  sbIndexing: 'Indexiere {d} / {n} Dateien', sbListing: 'Dateien in {p} werden aufgelistet', sbDone: 'Indexierung abgeschlossen: {n} neu, {c} geändert, {m} fehlend, {e} Probleme',
  sbCancelled: 'Indexierung abgebrochen; nicht erreichte Dateien sind unverändert', sbFailed: 'Indexierung fehlgeschlagen {m}', sbLast: 'Letztes Einlesen {d} ({s})', sbNever: 'Noch nicht indexiert',
  sbAssets: '{n} Assets, {s}', sbMissing: '{n} fehlend', sbIssues: '{n} Probleme', 'sbIssues.one': '1 Problem', sbData: 'Daten: {p}', resizeNav: 'Navigation anpassen', resizeInspector: 'Inspektor anpassen',
  selectAsset: 'Wählen Sie ein Asset, um Vorschau und Metadaten zu sehen.', openPreview: 'Vorschau öffnen', copyPath: 'Pfad kopieren', removeFromCatalogue: 'Aus dem Katalog entfernen',
  removeAllMissing: 'Alle fehlenden aus dem Katalog entfernen', removeMissingN: '{n} fehlende aus dem Katalog entfernen', removeMissingTitle: '{n} fehlende Assets aus dem Katalog entfernen?',
  'removeMissingTitle.one': '1 fehlendes Asset aus dem Katalog entfernen?',
  removeMissingBody: 'Nur die Katalogeinträge (Tags, Bewertung, Lizenz, Sammlungen) werden entfernt. Keine Datei wird angetastet.', removedN: '{n} aus dem Katalog entfernt',
  removeLibraryTitle: '{p} aus dem Katalog entfernen?', removeLibraryBody: 'Der Ordner und seine Dateien bleiben, wo sie sind. Nur die Katalogeinträge, Tags und Bewertungen seiner Assets werden entfernt.',
  libraryRemoved: 'Ordner aus dem Katalog entfernt', libraryAdded: 'Ordner hinzugefügt',
  deleteCollectionTitle: 'Sammlung {n} löschen?', deleteProjectTitle: 'Projekt {n} löschen?', deleteGroupBody: 'Die Assets bleiben im Katalog; nur die Gruppierung wird gelöscht.',
  delete: 'Löschen', rename: 'Umbenennen', create: 'Erstellen', renamed: 'Umbenannt in {n}', groupCreated: '{n} erstellt', renameTitle: '{n} umbenennen', groupAddsN: '{n} ausgewählte Assets werden hinzugefügt',
  'groupAddsN.one': '1 ausgewähltes Asset wird hinzugefügt',
  addToN: 'Zu {n} hinzufügen', linkToN: 'Mit Projekt {n} verknüpfen', addToCollection: 'Zu Sammlung hinzufügen', addToProject: 'Mit Projekt verknüpfen', removeFrom: 'Aus {n} entfernen',
  rating: 'Bewertung', ratingN: '{n} Sterne', 'ratingN.one': '1 Stern', ratingClear: 'Bewertung löschen', tagsCommon: 'Tags aller ausgewählten', addTag: 'Tag hinzufügen', addTagHint: 'Tags hinzufügen, mit Komma getrennt', removeTag: 'Tag {t} entfernen',
  properties: 'Eigenschaften', texture: 'Textur', texAutoYes: 'Automatisch: Textur', texAutoNo: 'Automatisch: keine Textur', texYes: 'Als Textur markieren', texNo: 'Keine Textur', texAuto: 'Automatisch',
  'field.path': 'Pfad', 'field.size': 'Grösse', 'field.modified': 'Geändert', 'field.type': 'Typ', 'field.dimensions': 'Abmessungen', 'field.color': 'Farbtyp', 'field.duration': 'Dauer',
  'field.sampleRate': 'Abtastrate', 'field.channels': 'Kanäle', 'field.codec': 'Codec', 'field.vertices': 'Eckpunkte', 'field.triangles': 'Dreiecke', 'field.bbox': 'Begrenzungsrahmen',
  'field.encoding': 'Kodierung', 'field.generator': 'Erzeugt mit', 'field.hash': 'BLAKE3', 'field.licence': 'Lizenz', 'field.source_url': 'Quell-URL', 'field.attribution': 'Namensnennung',
  'field.folder': 'Ordner', 'field.name': 'Name', 'field.cache_mb': 'Grenze des Vorschaucaches (MB)', 'field.texture_folders': 'Ordnernamen für Texturen', 'field.texture_suffixes': 'Namensendungen für Texturen',
  'field.tag': 'Tag', 'field.rating': 'Bewertung', 'field.ids': 'Assets', 'field.id': 'ID', 'field.kind': 'Art', 'field.query': 'Abfrage', 'field.settings': 'Einstellungen', 'field.hash_arg': 'Hash',
  contentIs: 'Inhalt ist {f}', notHashed: 'kein Hash (Datei nicht lesbar)', none: 'keine', materials: 'Materialien', texturesReferenced: 'Referenzierte Texturen', buffers: 'Binärpuffer',
  mtlMissing: 'Materialbibliotheken nicht gefunden', refMissing: 'nicht gefunden', refOutside: 'ausserhalb des Ordners, nicht gelesen', audioTags: 'Audio-Tags',
  unreadableReason: 'Die Datei ist nicht lesbar: {e}', parseReason: 'Die Datei liess sich nicht in diesem Format lesen: {e}', thumbReason: 'Vorschaubild fehlgeschlagen: {e}',
  licence: 'Lizenz und Quelle', licenceHint: 'z. B. CC-BY-4.0', attributionHint: 'Nennung, wie von der Lizenz verlangt', saveLicence: 'Lizenz speichern', licenceSaved: 'Lizenz gespeichert', reset: 'Zurücksetzen',
  duplicatesN: '{n} identische Kopien an anderen Orten', 'duplicatesN.one': '1 identische Kopie an einem anderen Ort', noDuplicates: 'Keine identischen Kopien', showGroup: 'Duplikatgruppe anzeigen',
  'pv.zoomIn': 'Vergrössern', 'pv.zoomOut': 'Verkleinern', 'pv.fit': 'Einpassen', 'pv.imageFailed': 'Die Webansicht kann dieses Bild nicht anzeigen.', 'pv.audioUnsupported': 'Dieses Audioformat kann die Webansicht auf diesem System nicht abspielen.',
  'pv.audioDecode': 'Das Audio liess sich nicht dekodieren.', 'pv.audioFailed': 'Das Audio liess sich nicht abspielen.', 'pv.noWebgl': 'WebGL ist in dieser Webansicht nicht verfügbar',
  'pv.modelFailed': '3D-Vorschau fehlgeschlagen: {e}', 'pv.orbit': 'Ziehen zum Drehen, rechts ziehen zum Verschieben, Mausrad zum Zoomen', 'pv.trisShown': '{n} Dreiecke angezeigt',
  'pv.missing': 'Die Datei fehlt. Sie wurde beim letzten Einlesen nicht gefunden.', 'pv.unreadable': 'Keine Vorschau: {e}', 'pv.failed': 'Keine Vorschau: {e}', 'pv.load': 'Vorschau laden ({s})', 'pv.loading': 'Vorschau wird geladen…',
  'pv.converted': 'Als PNG-Umwandlung angezeigt; die Originaldatei bleibt unverändert.',
  addFolderTitle: 'Bibliotheksordner hinzufügen', addFolderHelp: 'OpenAsset indexiert PNG-, JPEG-, WebP-, TIFF-, WAV-, MP3-, FLAC-, OBJ-, STL-, glTF- und GLB-Dateien in diesem Ordner und seinen Unterordnern. Dateien werden nur gelesen.',
  folderPlaceholder: 'Absoluter Pfad eines Ordners', browse: 'Durchsuchen', indexNow: 'Jetzt indexieren',
  language: 'Sprache', theme: 'Darstellung', 'theme.system': 'Wie System', 'theme.light': 'Hell', 'theme.dark': 'Dunkel', thumbCache: 'Vorschaucache',
  cacheHint: 'Am längsten nicht verwendete Vorschaubilder werden gelöscht, wenn der Cache grösser ist.', cacheUsed: 'Belegt', cacheStats: '{b} in {n} Vorschaubildern, {e} fehlgeschlagene Vorschauen', clearCache: 'Cache leeren',
  textureRules: 'Texturregeln', textureRulesHelp: 'Ein Bild gilt als Textur, wenn einer seiner Ordner einen dieser Namen hat oder sein Name auf _<Endung> endet (zum Beispiel brick_normal.png). Pro Bild lässt sich das überschreiben.',
  previewLog: 'Vorschaufehler', logEmpty: 'Keine Vorschaufehler protokolliert.', dataFolder: 'Datenordner', version: 'Version {v}', ftsOn: 'Volltextsuche (FTS5) aktiv', ftsOff: 'Volltextsuche nicht verfügbar',
  save: 'Speichern', settingsSaved: 'Einstellungen gespeichert', cancel: 'Abbrechen', close: 'Schliessen', failed: 'Aktion fehlgeschlagen',
  'err.invalid': 'Ungültiger Wert für {field}', 'err.required': '{field} ist erforderlich', 'err.not_found': 'Nicht gefunden: {key}', 'err.io': 'Dateifehler: {message}', 'err.db': 'Katalogfehler: {message}',
  'err.db_newer': 'Der Katalog stammt von einem neueren OpenAsset: {path}', 'err.too_long': '{field}: höchstens {max} Zeichen', 'err.control_chars': '{field} enthält Steuerzeichen',
  'err.duplicate_name': '{name} existiert bereits', 'err.scan_running': 'Die Indexierung läuft; warten oder zuerst abbrechen', 'err.not_absolute': 'Kein absoluter Pfad: {path}',
  'err.not_a_folder': 'Kein Ordner: {path}', 'err.overlap': 'Der Ordner überschneidet sich mit einem Bibliotheksordner oder dem Datenordner: {path}', 'err.already_added': 'Bereits ein Bibliotheksordner: {path}',
  'err.unknown_command': 'Unbekannter Befehl', 'err.bad_url': 'Die Quell-URL muss mit http:// oder https:// beginnen', 'err.preview_too_large': 'Die Datei ist grösser als {max} MiB; keine Vorschau',
  'err.preview_failed': 'Vorschau fehlgeschlagen: {message}', 'err.missing': 'Die Datei fehlt', 'err.other': '{message}', 'err.unreachable': 'Der OpenAsset-Dienst ist nicht erreichbar',
  'view.similar': 'Ähnliche Bilder', 'view.moved': 'Verschobene Dateien', 'empty.similar': 'Keine Bilder, die ähnlich aussehen', 'empty.moved': 'Nichts zu entscheiden. Eindeutig verschobene Dateien werden von selbst erkannt.',
  similarHelp: 'Diese Bilder sehen ähnlich aus, zum Beispiel verkleinert oder neu gespeichert. Die Dateien sind verschieden. Exakte Kopien stehen unter Duplikate.', groupLooksSimilar: '{n} Bilder sehen ähnlich aus',
  firstShown: 'Die ersten {n} werden angezeigt.', mostPixels: 'Meiste Pixel', chosen: 'Gewähltes Bild', level: 'Genauigkeit', 'level.strict': 'Streng', 'level.normal': 'Normal', 'level.loose': 'Locker',
  comparing: 'Bilder werden verglichen…', allSimilar: 'Alle ähnlichen Bilder', likeN: 'Sieht ähnlich aus wie {n}', findSimilar: 'Ähnliche suchen', similarGroupsN: '{n} Gruppen', 'similarGroupsN.one': '1 Gruppe',
  similarN: '{n} Bilder sehen ähnlich aus', 'similarN.one': '1 Bild sieht ähnlich aus', likePlain: 'Dieses Bild hat fast nur eine Farbe. Es gibt nichts zu vergleichen.',
  likePending: 'Dieses Bild wurde noch nicht verglichen. Zuerst neu einlesen.', likeFailed: 'Dieses Bild liess sich nicht vergleichen: {e}', likeNone: 'Bei dieser Genauigkeit sieht kein anderes Bild ähnlich aus.',
  movedHelp: 'Eine umbenannte oder verschobene Datei behält Tags, Bewertung, Lizenz, Sammlungen und Projekte. Ist die Zuordnung nicht eindeutig, entscheiden Sie hier.', movedOpenN: '{n} zu entscheiden',
  movedRecent: 'Wiedererkannt', moveAuto: 'automatisch', moveByHand: 'von Hand', sameFile: 'Das ist dieselbe Datei', 'moveWhy.several': 'Mehrere fehlende oder neue Dateien haben diesen Inhalt.',
  'moveWhy.known': 'Diese Datei war schon im Katalog, bevor die andere fehlte.', 'moveWhy.edits': 'Beide Einträge haben eine eigene Bewertung, Lizenz oder Texturmarkierung.',
  'moveWhy.unsure': 'Die Dateien sind leer, der Inhalt sagt nichts aus.', 'moveWhy.clear': 'Die Zuordnung ist eindeutig. Sie wird beim nächsten Einlesen übernommen, wenn beide Orte prüfbar sind.',
  sameTitle: 'Ist das dieselbe Datei?',
  sameBody: 'Der Eintrag {a} zeigt danach auf {b} und behält Tags, Bewertung, Lizenz, Sammlungen und Projekte. Tags und Sammlungen beider bleiben; haben beide eine Bewertung oder Lizenz, bleibt die des fehlenden Eintrags. Keine Datei wird verändert. Das lässt sich nicht rückgängig machen.',
  sameDone: 'Der Eintrag zeigt auf den neuen Ort', movedToast: 'Verschobene Dateien erkannt', sbMoved: '{n} verschobene Dateien wiedererkannt', 'sbMoved.one': '1 verschobene Datei wiedererkannt', mainColors: 'Hauptfarben',
  copyColor: '{c} kopieren ({n})', copied: '{v} kopiert', 'f.color': 'Farbe', 'color.red': 'Rot', 'color.orange': 'Orange', 'color.brown': 'Braun', 'color.yellow': 'Gelb', 'color.green': 'Grün', 'color.cyan': 'Türkis',
  'color.blue': 'Blau', 'color.purple': 'Violett', 'color.pink': 'Rosa', 'color.black': 'Schwarz', 'color.grey': 'Grau', 'color.white': 'Weiss', 'field.level': 'Genauigkeit',
  'err.not_a_move': 'Eine Datei muss fehlen und die andere vorhanden sein. Neu einlesen und nochmals versuchen.', 'err.other_content': 'Die beiden Dateien haben nicht denselben Inhalt',
  'err.desktop_only': 'Nur in der Desktop-App verfügbar',
};

export const dicts = { en, de };
export type Lang = keyof typeof dicts;

export function initialLang(): Lang {
  const saved = localStorage.getItem('openasset.lang');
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
    if (typeof x === 'number') v[k] = fmtNumber(x, locale);
    else if (typeof x === 'string') v[k] = x;
  }
  if (typeof e.params?.field === 'string') {
    const f = `field.${e.params.field}` as Key;
    v.field = f in en ? translate(lang, f) : e.params.field;
  }
  return translate(lang, key, v);
}

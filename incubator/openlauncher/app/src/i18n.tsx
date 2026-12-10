import type { ApiError } from './api';
import { fmtNumber, type Locale } from './model';

const en = {
  search: 'Search', searchPlaceholder: 'Search games, folders, tags', navigation: 'Navigation', 'nav.library': 'Library', 'nav.stores': 'Stores', 'nav.tags': 'Tags',
  'view.all': 'All games', 'view.favourites': 'Favourites', 'view.recent': 'Recently played', 'view.manual': 'My entries', 'view.stores': 'Store detection', tagView: 'Tag: {t}',
  'store.steam': 'Steam', 'store.epic': 'Epic Games', 'store.gog': 'GOG', 'store.heroic': 'Heroic', 'store.lutris': 'Lutris', 'store.manual': 'My entry',
  launch: 'Launch', addGame: 'Add game', rescan: 'Rescan', import: 'Import', export: 'Export', settings: 'Settings', details: 'Details', actions: 'Actions',
  countOf: '{n} games', 'countOf.one': '1 game', storesSub: '{f} of {n} stores found on this computer', filterStore: 'Filter by store', filterTag: 'Filter by tag', allStores: 'All stores', allTags: 'All tags',
  'col.favourite': 'Favourite', 'col.name': 'Name', 'col.store': 'Store', 'col.size': 'Size', 'col.lastPlayed': 'Last played', 'col.playTime': 'Play time', 'col.tags': 'Tags',
  'col.status': 'Status', 'col.games': 'Games', 'col.searched': 'Searched folders', 'col.problems': 'Problems', 'col.started': 'Started', 'col.duration': 'Duration', 'col.exit': 'Exit code',
  'col.where': 'Where', 'col.problem': 'Problem',
  favourite: 'Favourite', unfavourite: 'Remove favourite', running: 'Running', never: 'never', noLaunch: 'No launch',
  sizeComputedHint: 'Computed by OpenLauncher', sizeReportedHint: 'Reported by the store, not measured', sizeUnknown: 'Size unknown: not reported by the store and not computed yet',
  reportedNote: '* Size as reported by the store file. Use Compute in the details to add up the files in the install folder.',
  scanning: 'Reading store files…', noMatch: 'No game matches the search or filter',
  'empty.all': 'No games found', 'empty.favourites': 'No favourites yet', 'empty.recent': 'Nothing was started from OpenLauncher yet', 'empty.manual': 'You have not added a game yet',
  'empty.storeFound': 'This store has no installed games', 'empty.storeMissing': 'This store was not found on this computer',
  emptyAllHint: 'No store data was found in the usual folders. Add a game yourself or add the folder of your store in Store detection.', showStores: 'Show store detection',
  found: 'Found', notFound: 'Not found', missing: 'Not found', addedByYou: 'added by you', searchedN: '{n} searched, {f} found', storeFoundN: 'Found, {n} games', 'storeFoundN.one': 'Found, 1 game',
  searchedPaths: 'Searched files and folders', problems: 'Problems', noSearch: 'Nothing is searched for this store on this system.', addFolder: 'Add folder…', storeFolders: 'Store folders',
  selectGame: 'Select a game to see its install folder, launch command and play sessions.', selectStore: 'Select a store.',
  'storeHelp.steam': 'Reads steamapps/libraryfolders.vdf in the Steam folder and every appmanifest_*.acf of each library. Started with steam://rungameid/<id>.',
  'storeHelp.epic': 'Reads the *.item manifests of the Epic Games Launcher. Started with com.epicgames.launcher://apps/…?action=launch.',
  'storeHelp.gog': 'Looks for goggame-<id>.info files in GOG game folders (and gameinfo plus start.sh of GOG Linux installers). The executable of the primary play task is started directly.',
  'storeHelp.heroic': 'Reads installed.json of Heroic for Epic (legendary) and GOG games. Started with heroic://launch?appName=…&runner=….',
  'storeHelp.lutris': 'Reads the game configuration files <slug>-<number>.yml of Lutris. Started with lutris:rungame/<slug>. The display name is in the Lutris database, which is not read, so the slug is shown.',
  'note.epic_linux': 'The Epic Games Launcher has no Linux version. Epic games installed with Heroic are listed under Heroic.',
  'note.lutris_linux': 'Lutris configuration is only searched on Linux.', 'note.none': 'Nothing to search on this system.',
  'reason.windows_program': 'This is a Windows program. On this system start it with Heroic, Lutris or another compatibility tool.',
  'reason.no_play_task': 'The GOG info file names no program to start.',
  'issue.not_fully_installed': 'Not fully installed', 'issue.name_missing': 'The store file has no name; the id is shown', 'issue.name_from_file': 'Name taken from the file name (slug)',
  'warn.program_missing': 'The program file does not exist.', 'warn.cwd_missing': 'The working folder does not exist.', 'warn.desktop_unreadable': 'The .desktop file has no readable Exec line.',
  launchCommand: 'Launch command', inFolder: 'in {p}', viaStore: 'The store starts the game. Play time is not tracked for store launches; the launch time is recorded.',
  trackedNote: 'OpenLauncher waits for this program and records the play time.', untrackedShortcut: 'The system opens this shortcut; play time cannot be tracked.',
  confirmNote: 'Not started from OpenLauncher yet: you will be asked to confirm the command.', confirmedNote: 'You confirmed this command before.',
  'field.store': 'Store', 'field.id': 'ID', 'field.installDir': 'Install folder', 'field.size': 'Size on disk', 'field.reported': 'Size reported by store', 'field.lastPlayed': 'Last played',
  'field.playTime': 'Play time', 'field.version': 'Version', 'field.platform': 'Platform', 'field.source': 'Read from', 'field.notes': 'Notes', 'field.name': 'Name', 'field.program': 'Program or shortcut',
  'field.args': 'Arguments', 'field.workingDir': 'Working folder', 'field.tags': 'Tags', 'field.extra_dirs': 'Store folders', 'field.key': 'Game', 'field.session': 'Session', 'field.entry': 'Entry',
  'field.dir': 'Folder', 'field.path': 'File', 'field.favourite': 'Favourite', 'field.fingerprint': 'Command', 'field.store_id': 'Store',
  unknownDir: 'not known', notComputed: 'not computed', compute: 'Compute', computeSize: 'Compute size', sizeAt: 'Files: {n} · {d}', sizeSkipped: '{n} entries could not be read and are not counted',
  notReported: 'not reported', neverHere: 'never started from OpenLauncher', playTimeN: '{d} in {n} sessions', 'playTimeN.one': '{d} in 1 session', noTracked: 'no finished session yet',
  notTrackable: 'not tracked: started through the store', tags: 'Tags', addTag: 'Add tag', removeTag: 'Remove tag {t}', sessions: 'Sessions started here',
  'end.launcher_closed': 'launcher closed', 'end.estimated': 'estimated end', partialN: '{n} without a recorded program end', endLegend: '≥ no program end recorded, so the time is a minimum —',
  'endHelp.launcher_closed': 'OpenLauncher was closed while the game ran; the time ends when the launcher closed.',
  'endHelp.estimated': 'The session was still open at the next start; the end is the last heartbeat (written every 30 s while the game ran), or the start if there was none.',
  noSessions: 'No sessions yet.', stillRunning: 'running', noEnd: 'no end recorded', notTracked: 'not tracked', edit: 'Edit', remove: 'Remove',
  removeTitle: 'Remove {n}?', removeBody: 'Only the entry is removed from OpenLauncher. No file is deleted. Its play sessions stay in the play log.', removed: '{n} removed',
  failed: 'Action failed', notLaunchable: '{n} cannot be started from here', launched: '{n} started', launchedTracked: 'Play time is recorded when the program ends.',
  launchedStore: 'Handed over to the store.', copied: 'Command copied', copyCommand: 'Copy launch command', sizeDone: 'Size of {n} computed', sizeDetail: '{s}, files: {f}',
  saved: '{n} saved', foldersSaved: 'Store folders saved', importedTitle: 'Import finished',
  sbGames: '{n} games', 'sbGames.one': '1 game', sbStores: '{f} of {n} stores found', sbRunning: 'Running: {n}', sbBadLog: '{n} unreadable lines in the play log', sbData: 'Data: {p}', sbScanned: 'Read {d}',
  sbScanRoot: 'Test folder instead of this computer', resizeNav: 'Resize navigation', resizeDetails: 'Resize details',
  editEntry: 'Edit {n}', entryFootNote: 'Nothing is started when you save.', programHint: 'An executable, a script or a shortcut (.lnk, .url, .desktop, .app).',
  programPlaceholder: 'Path of the program', argsHint: 'Separated by spaces. Use double quotes for an argument with spaces.', workingDirHint: 'Optional. The program starts in this folder.',
  tagsHint: 'Separated by commas, for example Co-op, Retro', folderPlaceholder: 'Path of a folder', filePlaceholder: 'Path of a JSON file', browse: 'Browse',
  confirmTitle: 'Start {n}?', confirmBody: 'This command has not been started from OpenLauncher before. Check that it is what you expect.', noArgs: '(none)',
  cwdDefault: '(not set)', fullCommand: 'Full command', startNow: 'Start', confirmOnce: 'You are asked again only when the command changes.',
  exportTitle: 'Export library', exportHelp: 'Writes your own entries, favourites, tags and the play log into one JSON file. Store games are not copied; they are found again on the other computer.',
  targetFolder: 'Target folder', exportHint: 'A new file with date and time in its name is created. Existing files are never overwritten.', exported: 'Exported: {e} entries, {m} favourites/tags, {p} play records',
  importTitle: 'Import library', importHelp: 'Reads an OpenLauncher library export. Check it first; nothing is written until you import.', importFile: 'Export file',
  checkFile: 'Check file', importNow: 'Import', importReady: 'Ready: {n} new entries, {c} changed, {m} favourite/tag changes, {p} new play records',
  importBlocked: '{n} problems. Nothing can be imported from this file.', exportedAt: 'Exported at', newEntries: 'New entries', changedEntries: 'Changed entries', sameEntries: 'Unchanged entries',
  knownPlays: 'Play records already present', importConfirmNote: 'Imported entries must be confirmed again before their first launch on this computer.',
  importDone: '{n} new, {c} changed, {m} favourite/tag changes, {p} play records',
  language: 'Language', theme: 'Appearance', 'theme.system': 'Follow system', 'theme.light': 'Light', 'theme.dark': 'Dark', saveFolders: 'Save',
  storeFoldersHelp: 'OpenLauncher searches the usual folders of each store. Add other folders here, one absolute path per line. Store files are only read, never changed.',
  'folderHint.steam': 'A Steam folder or a library folder that contains steamapps', 'folderHint.epic': 'A folder with Epic *.item manifest files',
  'folderHint.gog': 'A folder with GOG game folders, or one game folder', 'folderHint.heroic': 'A Heroic configuration folder (contains gog_store or legendaryConfig)',
  'folderHint.lutris': 'A folder with Lutris game .yml files', foldersFor: 'Folders for {s}', dataFolder: 'Data folder', version: 'Version {v}',
  cancel: 'Cancel', close: 'Close', save: 'Save', ok: 'OK',
  'err.invalid': 'Invalid value for {field}', 'err.required': '{field} is required', 'err.not_found': 'Not found: {key}', 'err.io': 'File error: {message}',
  'err.too_long': '{field}: at most {max} characters', 'err.control_chars': '{field} contains control characters', 'err.too_many_tags': 'At most {max} tags',
  'err.duplicate_id': 'An entry id appears twice in the file', 'err.import_errors': 'The file has {count} problems; nothing was imported',
  'err.install_dir_unavailable': 'The install folder cannot be read: {path}', 'err.no_install_dir': 'The install folder is not known',
  'err.library_corrupt': 'The library file cannot be read and was left unchanged: {path}', 'err.library_newer': 'The library file was written by a newer OpenLauncher: {path}',
  'err.newer_format': 'The export was written by a newer OpenLauncher', 'err.wrong_format': 'This is not an OpenLauncher library export', 'err.not_json': 'The file is not valid JSON',
  'err.not_a_file': 'Not a file: {path}', 'err.not_a_folder': 'Not a folder: {path}', 'err.not_absolute': 'Not an absolute path: {path}', 'err.too_large': 'The file is larger than {max} MiB',
  'err.too_many_dirs': 'At most {max} folders per store', 'err.not_launchable': 'This game cannot be started from here', 'err.not_manual': 'Only your own entries can be removed',
  'err.plan_changed': 'The launch command changed in the meantime. Check it again.', 'err.confirm_required': 'Confirm the command before the first launch',
  'err.spawn_failed': 'Could not start {program}: {detail}', 'err.already_running': '{name} is already running', 'err.unknown_command': 'Unknown command',
  'err.unreachable': 'The OpenLauncher service is not reachable', 'err.desktop_only': 'Only available in the desktop app',
} as const;

export type Key = keyof typeof en;
export type Tr = (k: Key, v?: Record<string, string | number>) => string;

const de: Record<Key, string> = {
  search: 'Suchen', searchPlaceholder: 'Spiele, Ordner, Tags suchen', navigation: 'Navigation', 'nav.library': 'Bibliothek', 'nav.stores': 'Stores', 'nav.tags': 'Tags',
  'view.all': 'Alle Spiele', 'view.favourites': 'Favoriten', 'view.recent': 'Zuletzt gespielt', 'view.manual': 'Eigene Einträge', 'view.stores': 'Store-Erkennung', tagView: 'Tag: {t}',
  'store.steam': 'Steam', 'store.epic': 'Epic Games', 'store.gog': 'GOG', 'store.heroic': 'Heroic', 'store.lutris': 'Lutris', 'store.manual': 'Eigener Eintrag',
  launch: 'Starten', addGame: 'Spiel hinzufügen', rescan: 'Neu einlesen', import: 'Import', export: 'Export', settings: 'Einstellungen', details: 'Details', actions: 'Aktionen',
  countOf: '{n} Spiele', 'countOf.one': '1 Spiel', storesSub: '{f} von {n} Stores auf diesem Computer gefunden', filterStore: 'Nach Store filtern', filterTag: 'Nach Tag filtern', allStores: 'Alle Stores', allTags: 'Alle Tags',
  'col.favourite': 'Favorit', 'col.name': 'Name', 'col.store': 'Store', 'col.size': 'Grösse', 'col.lastPlayed': 'Zuletzt gespielt', 'col.playTime': 'Spielzeit', 'col.tags': 'Tags',
  'col.status': 'Status', 'col.games': 'Spiele', 'col.searched': 'Durchsuchte Ordner', 'col.problems': 'Probleme', 'col.started': 'Gestartet', 'col.duration': 'Dauer', 'col.exit': 'Exit-Code',
  'col.where': 'Wo', 'col.problem': 'Problem',
  favourite: 'Favorit', unfavourite: 'Favorit entfernen', running: 'Läuft', never: 'nie', noLaunch: 'Kein Start',
  sizeComputedHint: 'Von OpenLauncher berechnet', sizeReportedHint: 'Vom Store angegeben, nicht gemessen', sizeUnknown: 'Grösse unbekannt: vom Store nicht angegeben und noch nicht berechnet',
  reportedNote: '* Grösse laut Store-Datei. Mit «Berechnen» in den Details werden die Dateien im Installationsordner zusammengezählt.',
  scanning: 'Store-Dateien werden gelesen…', noMatch: 'Kein Spiel entspricht der Suche oder dem Filter',
  'empty.all': 'Keine Spiele gefunden', 'empty.favourites': 'Noch keine Favoriten', 'empty.recent': 'Aus OpenLauncher wurde noch nichts gestartet', 'empty.manual': 'Sie haben noch kein Spiel hinzugefügt',
  'empty.storeFound': 'In diesem Store sind keine Spiele installiert', 'empty.storeMissing': 'Dieser Store wurde auf diesem Computer nicht gefunden',
  emptyAllHint: 'In den üblichen Ordnern wurden keine Store-Daten gefunden. Fügen Sie selbst ein Spiel hinzu oder ergänzen Sie den Ordner Ihres Stores in der Store-Erkennung.', showStores: 'Store-Erkennung anzeigen',
  found: 'Gefunden', notFound: 'Nicht gefunden', missing: 'Nicht gefunden', addedByYou: 'von Ihnen ergänzt', searchedN: '{n} durchsucht, {f} gefunden', storeFoundN: 'Gefunden, {n} Spiele', 'storeFoundN.one': 'Gefunden, 1 Spiel',
  searchedPaths: 'Durchsuchte Dateien und Ordner', problems: 'Probleme', noSearch: 'Für diesen Store wird auf diesem System nichts gesucht.', addFolder: 'Ordner ergänzen…', storeFolders: 'Store-Ordner',
  selectGame: 'Wählen Sie ein Spiel, um Installationsordner, Startbefehl und Spielsitzungen zu sehen.', selectStore: 'Wählen Sie einen Store.',
  'storeHelp.steam': 'Liest steamapps/libraryfolders.vdf im Steam-Ordner und jede appmanifest_*.acf jeder Bibliothek. Start mit steam://rungameid/<id>.',
  'storeHelp.epic': 'Liest die *.item-Manifeste des Epic Games Launchers. Start mit com.epicgames.launcher://apps/…?action=launch.',
  'storeHelp.gog': 'Sucht goggame-<id>.info-Dateien in GOG-Spielordnern (und gameinfo plus start.sh der GOG-Linux-Installer). Das Programm der primären Startaufgabe wird direkt gestartet.',
  'storeHelp.heroic': 'Liest installed.json von Heroic für Epic- (legendary) und GOG-Spiele. Start mit heroic://launch?appName=…&runner=….',
  'storeHelp.lutris': 'Liest die Spielkonfigurationen <slug>-<Nummer>.yml von Lutris. Start mit lutris:rungame/<slug>. Der Anzeigename steht in der Lutris-Datenbank, die nicht gelesen wird; deshalb wird der Slug angezeigt.',
  'note.epic_linux': 'Den Epic Games Launcher gibt es nicht für Linux. Mit Heroic installierte Epic-Spiele erscheinen unter Heroic.',
  'note.lutris_linux': 'Lutris-Konfigurationen werden nur unter Linux gesucht.', 'note.none': 'Auf diesem System gibt es nichts zu durchsuchen.',
  'reason.windows_program': 'Das ist ein Windows-Programm. Starten Sie es auf diesem System mit Heroic, Lutris oder einem anderen Kompatibilitätswerkzeug.',
  'reason.no_play_task': 'Die GOG-Infodatei nennt kein Programm zum Starten.',
  'issue.not_fully_installed': 'Nicht vollständig installiert', 'issue.name_missing': 'Die Store-Datei enthält keinen Namen; die ID wird angezeigt', 'issue.name_from_file': 'Name aus dem Dateinamen (Slug)',
  'warn.program_missing': 'Die Programmdatei existiert nicht.', 'warn.cwd_missing': 'Der Arbeitsordner existiert nicht.', 'warn.desktop_unreadable': 'Die .desktop-Datei hat keine lesbare Exec-Zeile.',
  launchCommand: 'Startbefehl', inFolder: 'in {p}', viaStore: 'Der Store startet das Spiel. Bei Store-Starts wird keine Spielzeit gemessen; der Startzeitpunkt wird festgehalten.',
  trackedNote: 'OpenLauncher wartet auf dieses Programm und hält die Spielzeit fest.', untrackedShortcut: 'Das System öffnet diese Verknüpfung; die Spielzeit lässt sich nicht messen.',
  confirmNote: 'Noch nie aus OpenLauncher gestartet: Sie werden gebeten, den Befehl zu bestätigen.', confirmedNote: 'Sie haben diesen Befehl bereits bestätigt.',
  'field.store': 'Store', 'field.id': 'ID', 'field.installDir': 'Installationsordner', 'field.size': 'Grösse auf dem Datenträger', 'field.reported': 'Grösse laut Store', 'field.lastPlayed': 'Zuletzt gespielt',
  'field.playTime': 'Spielzeit', 'field.version': 'Version', 'field.platform': 'Plattform', 'field.source': 'Gelesen aus', 'field.notes': 'Hinweise', 'field.name': 'Name', 'field.program': 'Programm oder Verknüpfung',
  'field.args': 'Argumente', 'field.workingDir': 'Arbeitsordner', 'field.tags': 'Tags', 'field.extra_dirs': 'Store-Ordner', 'field.key': 'Spiel', 'field.session': 'Sitzung', 'field.entry': 'Eintrag',
  'field.dir': 'Ordner', 'field.path': 'Datei', 'field.favourite': 'Favorit', 'field.fingerprint': 'Befehl', 'field.store_id': 'Store',
  unknownDir: 'nicht bekannt', notComputed: 'nicht berechnet', compute: 'Berechnen', computeSize: 'Grösse berechnen', sizeAt: 'Dateien: {n} · {d}', sizeSkipped: '{n} Einträge waren nicht lesbar und sind nicht mitgezählt',
  notReported: 'nicht angegeben', neverHere: 'nie aus OpenLauncher gestartet', playTimeN: '{d} in {n} Sitzungen', 'playTimeN.one': '{d} in 1 Sitzung', noTracked: 'noch keine beendete Sitzung',
  notTrackable: 'nicht gemessen: Start über den Store', tags: 'Tags', addTag: 'Tag hinzufügen', removeTag: 'Tag {t} entfernen', sessions: 'Hier gestartete Sitzungen',
  'end.launcher_closed': 'Launcher geschlossen', 'end.estimated': 'Ende geschätzt', partialN: '{n} ohne festgehaltenes Programmende', endLegend: '≥ kein Programmende festgehalten, die Zeit ist ein Mindestwert –',
  'endHelp.launcher_closed': 'OpenLauncher wurde geschlossen, während das Spiel lief; die Zeit endet beim Schliessen des Launchers.',
  'endHelp.estimated': 'Die Sitzung war beim nächsten Start noch offen; das Ende ist das letzte Lebenszeichen (alle 30 s während das Spiel lief) oder der Start, wenn es keines gab.',
  noSessions: 'Noch keine Sitzungen.', stillRunning: 'läuft', noEnd: 'kein Ende festgehalten', notTracked: 'nicht gemessen', edit: 'Bearbeiten', remove: 'Entfernen',
  removeTitle: '{n} entfernen?', removeBody: 'Nur der Eintrag wird aus OpenLauncher entfernt. Es wird keine Datei gelöscht. Die Spielsitzungen bleiben im Spielprotokoll.', removed: '{n} entfernt',
  failed: 'Aktion fehlgeschlagen', notLaunchable: '{n} lässt sich hier nicht starten', launched: '{n} gestartet', launchedTracked: 'Die Spielzeit wird beim Beenden des Programms festgehalten.',
  launchedStore: 'An den Store übergeben.', copied: 'Befehl kopiert', copyCommand: 'Startbefehl kopieren', sizeDone: 'Grösse von {n} berechnet', sizeDetail: '{s}, Dateien: {f}',
  saved: '{n} gespeichert', foldersSaved: 'Store-Ordner gespeichert', importedTitle: 'Import abgeschlossen',
  sbGames: '{n} Spiele', 'sbGames.one': '1 Spiel', sbStores: '{f} von {n} Stores gefunden', sbRunning: 'Läuft: {n}', sbBadLog: '{n} unlesbare Zeilen im Spielprotokoll', sbData: 'Daten: {p}', sbScanned: 'Gelesen {d}',
  sbScanRoot: 'Testordner statt dieses Computers', resizeNav: 'Navigation anpassen', resizeDetails: 'Details anpassen',
  editEntry: '{n} bearbeiten', entryFootNote: 'Beim Speichern wird nichts gestartet.', programHint: 'Ein Programm, ein Skript oder eine Verknüpfung (.lnk, .url, .desktop, .app).',
  programPlaceholder: 'Pfad des Programms', argsHint: 'Durch Leerzeichen getrennt. Argumente mit Leerzeichen in doppelte Anführungszeichen setzen.', workingDirHint: 'Optional. Das Programm startet in diesem Ordner.',
  tagsHint: 'Durch Kommas getrennt, zum Beispiel Koop, Retro', folderPlaceholder: 'Pfad eines Ordners', filePlaceholder: 'Pfad einer JSON-Datei', browse: 'Durchsuchen',
  confirmTitle: '{n} starten?', confirmBody: 'Dieser Befehl wurde noch nie aus OpenLauncher gestartet. Prüfen Sie, ob er Ihren Erwartungen entspricht.', noArgs: '(keine)',
  cwdDefault: '(nicht gesetzt)', fullCommand: 'Vollständiger Befehl', startNow: 'Starten', confirmOnce: 'Sie werden erst wieder gefragt, wenn sich der Befehl ändert.',
  exportTitle: 'Bibliothek exportieren', exportHelp: 'Schreibt Ihre eigenen Einträge, Favoriten, Tags und das Spielprotokoll in eine JSON-Datei. Store-Spiele werden nicht kopiert; sie werden auf dem anderen Computer wieder gefunden.',
  targetFolder: 'Zielordner', exportHint: 'Es wird eine neue Datei mit Datum und Zeit im Namen angelegt. Bestehende Dateien werden nie überschrieben.', exported: 'Exportiert: {e} Einträge, {m} Favoriten/Tags, {p} Protokolleinträge',
  importTitle: 'Bibliothek importieren', importHelp: 'Liest einen OpenLauncher-Bibliotheksexport. Zuerst prüfen; geschrieben wird erst beim Import.', importFile: 'Exportdatei',
  checkFile: 'Datei prüfen', importNow: 'Importieren', importReady: 'Bereit: {n} neue Einträge, {c} geändert, {m} Favoriten-/Tag-Änderungen, {p} neue Protokolleinträge',
  importBlocked: '{n} Probleme. Aus dieser Datei kann nichts importiert werden.', exportedAt: 'Exportiert am', newEntries: 'Neue Einträge', changedEntries: 'Geänderte Einträge', sameEntries: 'Unveränderte Einträge',
  knownPlays: 'Bereits vorhandene Protokolleinträge', importConfirmNote: 'Importierte Einträge müssen vor dem ersten Start auf diesem Computer erneut bestätigt werden.',
  importDone: '{n} neu, {c} geändert, {m} Favoriten-/Tag-Änderungen, {p} Protokolleinträge',
  language: 'Sprache', theme: 'Darstellung', 'theme.system': 'Wie System', 'theme.light': 'Hell', 'theme.dark': 'Dunkel', saveFolders: 'Speichern',
  storeFoldersHelp: 'OpenLauncher durchsucht die üblichen Ordner jedes Stores. Weitere Ordner hier ergänzen, ein absoluter Pfad pro Zeile. Store-Dateien werden nur gelesen, nie verändert.',
  'folderHint.steam': 'Ein Steam-Ordner oder ein Bibliotheksordner mit steamapps', 'folderHint.epic': 'Ein Ordner mit Epic-*.item-Manifesten',
  'folderHint.gog': 'Ein Ordner mit GOG-Spielordnern oder ein einzelner Spielordner', 'folderHint.heroic': 'Ein Heroic-Konfigurationsordner (enthält gog_store oder legendaryConfig)',
  'folderHint.lutris': 'Ein Ordner mit Lutris-Spieldateien (.yml)', foldersFor: 'Ordner für {s}', dataFolder: 'Datenordner', version: 'Version {v}',
  cancel: 'Abbrechen', close: 'Schliessen', save: 'Speichern', ok: 'OK',
  'err.invalid': 'Ungültiger Wert für {field}', 'err.required': '{field} ist erforderlich', 'err.not_found': 'Nicht gefunden: {key}', 'err.io': 'Dateifehler: {message}',
  'err.too_long': '{field}: höchstens {max} Zeichen', 'err.control_chars': '{field} enthält Steuerzeichen', 'err.too_many_tags': 'Höchstens {max} Tags',
  'err.duplicate_id': 'Eine Eintrags-ID kommt in der Datei zweimal vor', 'err.import_errors': 'Die Datei hat {count} Probleme; es wurde nichts importiert',
  'err.install_dir_unavailable': 'Der Installationsordner ist nicht lesbar: {path}', 'err.no_install_dir': 'Der Installationsordner ist nicht bekannt',
  'err.library_corrupt': 'Die Bibliotheksdatei ist nicht lesbar und wurde nicht verändert: {path}', 'err.library_newer': 'Die Bibliotheksdatei stammt von einem neueren OpenLauncher: {path}',
  'err.newer_format': 'Der Export stammt von einem neueren OpenLauncher', 'err.wrong_format': 'Das ist kein OpenLauncher-Bibliotheksexport', 'err.not_json': 'Die Datei ist kein gültiges JSON',
  'err.not_a_file': 'Keine Datei: {path}', 'err.not_a_folder': 'Kein Ordner: {path}', 'err.not_absolute': 'Kein absoluter Pfad: {path}', 'err.too_large': 'Die Datei ist grösser als {max} MiB',
  'err.too_many_dirs': 'Höchstens {max} Ordner pro Store', 'err.not_launchable': 'Dieses Spiel lässt sich hier nicht starten', 'err.not_manual': 'Nur eigene Einträge lassen sich entfernen',
  'err.plan_changed': 'Der Startbefehl hat sich inzwischen geändert. Prüfen Sie ihn erneut.', 'err.confirm_required': 'Bestätigen Sie den Befehl vor dem ersten Start',
  'err.spawn_failed': '{program} konnte nicht gestartet werden: {detail}', 'err.already_running': '{name} läuft bereits', 'err.unknown_command': 'Unbekannter Befehl',
  'err.unreachable': 'Der OpenLauncher-Dienst ist nicht erreichbar', 'err.desktop_only': 'Nur in der Desktop-App verfügbar',
};

export const dicts = { en, de };
export type Lang = keyof typeof dicts;

export function initialLang(): Lang {
  const saved = localStorage.getItem('openlauncher.lang');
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
    const f = `field.${e.params.field === 'working_dir' ? 'workingDir' : e.params.field}` as Key;
    v.field = f in en ? translate(lang, f) : e.params.field;
  }
  return translate(lang, key, v);
}

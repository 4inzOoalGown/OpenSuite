import type { ApiError } from './api';
import { fmtNumber, type Locale } from './model';

const en = {
  search: 'Search', searchPlaceholder: 'Filter files, versions, sessions', navigation: 'Navigation', 'nav.folders': 'Folders', 'nav.devices': 'Devices', 'nav.activity': 'Activity',
  'view.me': 'This device', 'view.pending': 'Requests', 'view.log': 'Transfer log',
  syncNow: 'Sync now', syncFolder: 'Sync folder', syncDevice: 'Sync with device', addDevice: 'Add device', addFolder: 'Add folder', settings: 'Settings', details: 'Details',
  folderSettings: 'Folder settings', deviceSettings: 'Device settings', rescan: 'Rescan', verify: 'Verify', pause: 'Pause', resume: 'Resume', removeFolder: 'Remove folder from OpenSync',
  'tab.files': 'Files', 'tab.conflicts': 'Conflicts', 'tab.versions': 'Version history', 'tab.deleted': 'Deleted', folderViews: 'Folder views',
  'state.missing': 'Folder missing', 'state.marker_missing': 'Marker missing', 'state.needs_decision': 'Deletions held back', 'state.paused': 'Paused', 'state.unshared': 'Not shared',
  'state.syncing': 'Syncing', 'state.synced': 'Up to date', 'state.incomplete': 'Incomplete', 'state.error': 'Error', 'state.remote_unavailable': 'Unavailable on peer', 'state.waiting': 'Not synced yet',
  'dstate.paused': 'Paused', 'dstate.syncing': 'Syncing', 'dstate.error': 'Last attempt failed', 'dstate.ok': 'Last sync succeeded', 'dstate.never': 'Not synced yet',
  'fstate.synced': 'synced', 'fstate.incomplete': 'incomplete', 'fstate.error': 'error', 'fstate.paused': 'paused', 'fstate.remote_unavailable': 'unavailable on peer',
  'col.path': 'Path', 'col.size': 'Size', 'col.modified': 'Modified', 'col.deletedAt': 'Deleted', 'col.by': 'Changed by', 'col.hash': 'BLAKE3', 'col.conflictCopy': 'Conflict copy', 'col.original': 'Original',
  'col.device': 'Device', 'col.archived': 'Archived', 'col.time': 'Time', 'col.direction': 'Direction', 'col.result': 'Result', 'col.filesIn': 'Files in', 'col.in': 'Received', 'col.out': 'Sent',
  'col.duration': 'Duration', 'col.rate': 'Rate', 'col.folder': 'Folder', 'col.state': 'State', 'col.subfolders': 'Subfolders sent', 'col.lastSync': 'Last sync', 'col.deviceId': 'Device ID',
  'col.address': 'Address', 'col.attempts': 'Attempts', 'col.lastAttempt': 'Last attempt', 'col.folderId': 'Folder ID', 'col.offeredBy': 'Offered by',
  'field.deviceId': 'Device ID', 'field.name': 'Name', 'field.address': 'Address', 'field.path': 'Folder', 'field.relPath': 'Path', 'field.label': 'Label', 'field.folderId': 'Folder ID', 'field.deviceName': 'Name of this device',
  'field.listen': 'Listen address', 'field.listening': 'Listening on', 'field.down': 'Download limit (KiB/s)', 'field.up': 'Upload limit (KiB/s)', 'field.interval': 'Sync interval (seconds)',
  'field.files': 'Files', 'field.deletedEntries': 'Deletion records', 'field.lastSync': 'Last sync', 'field.lastResult': 'Last result', 'field.failed': 'Not synchronised', 'field.ignore': 'Ignore patterns',
  'field.include': 'Only these subfolders on this device', 'field.keep': 'Versions per file', 'field.days': 'Keep for days', 'field.pct': 'Max. share (%)', 'field.count': 'Max. files', 'field.minFiles': 'From folder size',
  'field.state': 'State', 'field.lastSeen': 'Last seen', 'field.lastAddress': 'Last address', 'field.sharedFolders': 'Shared folders', 'field.lastError': 'Last error', 'field.size': 'Size',
  'field.modified': 'Modified', 'field.deletedAt': 'Deleted', 'field.changedBy': 'Last changed by', 'field.blocks': 'Blocks', 'field.version': 'Version', 'field.archived': 'Archived', 'field.stored': 'Stored as',
  'field.started': 'Started', 'field.duration': 'Duration', 'field.direction': 'Direction', 'field.received': 'Received', 'field.sent': 'Sent', 'field.rate': 'Average rate', 'field.error': 'Error',
  'field.filesIn': 'Files received', 'field.deleted': 'Deleted', 'field.conflicts': 'Conflicts', 'field.transferred': 'Transferred', 'field.reused': 'Reused locally', 'field.resumed': 'Resumed from partial file',
  'field.heldBack': 'Deletions held back', 'field.device': 'Device', 'field.limits': 'Bandwidth limits', 'field.data': 'Data folder',
  filesSize: '{n} files, {s}', notScanned: 'not scanned yet', never: 'never', unknown: 'unknown', none: 'none', missing: 'missing', deleted: 'Deleted', conflictCopy: 'Conflict copy', original: 'Original',
  reportLine: '{i} in, {d} deleted, {c} conflicts, {b} transferred, {u} reused',
  sharedWith: 'Shared with', shareWithN: 'Share with {n}', onlySubfoldersFor: 'Subfolders sent to {n}', allSubfolders: 'all subfolders', selective: 'Selective synchronisation',
  ignoreHint: 'One pattern per line, for example *.tmp, build/ or /top-level.txt', includeHint: 'One subfolder per line; empty synchronises the whole folder',
  versioning: 'Version history', keepHint: '0 keeps no versions of replaced files', daysHint: '0 keeps them without time limit', guard: 'Mass-deletion guard',
  guardHelp: 'If a change set would delete more files than this, the folder pauses and asks you first.', save: 'Save', revert: 'Revert', folderSaved: '{n} saved',
  deviceSaved: 'Device saved', resumeDevice: 'Resume device', pauseDevice: 'Pause device', unpair: 'Unpair', failed: 'Action failed',
  thisDevice: 'this device', conflictHelp: 'Both versions were changed independently. The newer one has the real name, the other was kept as a conflict copy. Choose which one to keep; the other goes into the version history.',
  sameContent: 'Both files have the same content.', keepOriginal: 'Keep original', keepConflict: 'Keep conflict copy', resolveNote: 'The decision is synchronised to the other devices.',
  restore: 'Restore', restoreNote: 'The current file, if any, is moved into the version history first.', resultOk: 'OK', resultFailed: 'Failed', resultIncomplete: 'Incomplete',
  outgoing: 'Outgoing', incoming: 'Incoming', nFiles: '{n} files', 'nFiles.one': '1 file', nBlocks: '{n} blocks', 'nBlocks.one': '1 block',
  nothingToSync: 'Nothing to synchronise', nothingToSyncHint: 'Pair a device and share a folder with it first.', syncedWith: 'Synchronised with {n}',
  syncSummary: '{f} files in, {i} received, {o} sent in {d}', syncProblem: 'Synchronisation with {n} not complete', seeLog: 'See the transfer log for details.',
  scanned: 'Folder scanned', scanSummary: '{n} files: {a} new, {c} changed, {d} deleted', verifyProblems: '{n} files do not match the index', 'verifyProblems.one': '1 file does not match the index',
  verifyOk: 'All {n} files match their BLAKE3 hash', verifyBytes: '{b} read in {d}',
  approveTitle: 'Delete {n} files here?', approveBody: 'The files are moved into the version history of this folder, so they can still be restored.', approveAction: 'Apply deletions',
  rejectTitle: 'Keep the files?', rejectBody: 'The files stay here and are sent back to the other devices on the next synchronisation.',
  rejectLocalBody: 'The files deleted on this device are fetched again from the other devices on the next synchronisation.', rejectAction: 'Keep files', approved: 'Deletions approved', rejected: 'Files kept',
  resolved: 'Conflict resolved', keptCopyAs: 'Conflict copy is now {n}', restoreTitle: 'Restore {n}?', restoreBody: 'Restores the version archived on {d}.', restored: 'Version restored',
  removeFolderTitle: 'Remove {n} from OpenSync?', removeFolderBody: 'Synchronisation of this folder stops. No file is deleted; the .opensync folder with the version history stays.', remove: 'Remove',
  folderRemoved: '{n} removed', unpairTitle: 'Unpair {n}?', unpairBody: 'The device can no longer connect. Its folders stay on both devices.', deviceRemoved: 'Device unpaired',
  copied: 'Copied', copyFailed: 'Copy to the clipboard failed', copy: 'Copy', copyPath: 'Copy path', copyHash: 'Copy hash', loading: 'Loading…',
  noMatch: 'Nothing matches the filter', 'empty.files': 'No files yet', 'empty.filesHint': 'Files appear here after the folder was scanned or synchronised.', 'empty.deleted': 'No deletions recorded',
  'empty.conflicts': 'No conflicts', 'empty.conflictsHint': 'When a file is changed on two devices at the same time, both versions are kept and listed here.',
  'empty.versions': 'No versions kept', 'empty.versionsHint': 'Replaced and deleted files are moved into .opensync/versions and listed here.', 'empty.log': 'No sessions yet',
  guardTitle: '{d} would delete {n} of {m} files here', guardLocalTitle: '{n} of {m} files are missing in this folder', guardBody: 'The folder is paused until you decide. Nothing was deleted.',
  serviceDown: 'The OpenSync service is not reachable', sharedFolders: 'Shared folders', noSharedFolders: 'No folder is shared with this device.', recentSessions: 'Sessions with this device',
  pendingSub: 'Devices that tried to connect and folders other devices offer', pendingDevices: 'Devices that are not paired', noPendingDevices: 'No unknown device tried to connect.',
  pendingFolders: 'Offered folders', noPendingFolders: 'No folder is waiting.', pairDots: 'Pair…', acceptDots: 'Accept…', dismiss: 'Dismiss', logSub: '{n} sessions', 'logSub.one': '1 session',
  yourDeviceId: 'Device ID of this device', meHelp: 'Give this ID to the other device and compare it there character by character. Only devices whose IDs were added on both sides can connect; all others are rejected.',
  notListening: 'not listening (see the listen address in the settings)', notListeningBrowser: 'not listening: browser preview without background service',
  limitsLine: 'download {d}, upload {u}', unlimited: 'unlimited', everyN: 'every {n} s',
  howTitle: 'Pairing and sharing', how1: 'On both devices, open Add device and enter the device ID of the other one. Add the address (host:port) on at least one side.',
  how2: 'Compare the IDs shown on both screens. A device whose ID was not added is rejected during the TLS handshake and listed under Requests.',
  how3: 'Add a folder and tick the devices to share it with. The other device sees the offer under Requests and chooses where to store it.',
  how4: 'Changes are synchronised shortly after they are made, in the interval set in the settings, or right away with Sync now.',
  selectSomething: 'Select an item to see its details.', meDetails: 'Connections use QUIC with TLS 1.3. Each device has its own key; a connection is accepted only if the certificate matches the paired device ID exactly.',
  close: 'Close', resizeNav: 'Resize navigation', resizeDetails: 'Resize details', noFolders: 'No folders yet', noDevices: 'No devices paired',
  sbListening: 'Listening on {a}', sbNotListening: 'Not listening', sbCounts: 'Devices: {d} · folders: {f}', sbSyncing: 'Syncing {f} with {d}: {n}/{m}', sbLimits: 'Limits ↓ {d} ↑ {u} KiB/s', sbLast: 'Last sync {d}',
  sbBrowser: 'Browser preview: no background service', devicePaired: '{n} paired', folderAdded: '{n} added', settingsSaved: 'Settings saved',
  pairHelp: 'Enter the device ID shown in OpenSync on the other device. The other device has to add the ID of this device too.', thisDeviceId: 'ID of this device', compareId: 'Compare with the other screen:',
  deviceIdHint: '52 characters A–Z and 2–7; dashes and spaces are ignored', idInvalid: 'This is not a complete device ID', addressHint: 'host:port of the other device; empty if it connects to this one',
  pair: 'Pair', cancel: 'Cancel', add: 'Add', accept: 'Accept', browse: 'Browse', pathPlaceholder: 'Absolute path of the folder', createFolder: 'Create the folder if it does not exist',
  shareWith: 'Share with', noDevicesYet: 'No device is paired yet.', folderHelp: 'The folder is scanned and offered to the devices you tick. A .opensync folder for the index, temporary files and the version history is created inside it.',
  acceptFolderTitle: 'Accept folder {n}', acceptHelp: '{d} offers this folder. Choose where to store it on this device.', folderIdHint: 'Optional. Devices synchronise folders with the same ID.', folderIdFixed: 'Given by the other device',
  listenHint: 'Takes effect after a restart of OpenSync', limitHint: '0 means unlimited', intervalHint: 'How often paired devices are contacted', numberNeeded: 'Enter a whole number',
  'field.watch': 'Sync soon after a change', watchHelp: 'Synchronises about 3 seconds after the last change in a folder. The interval keeps running.', on: 'on', off: 'off',
  'field.discovery': 'Announce and find devices on the local network (mDNS)', discoveryHelp: 'Off by default. When on, everyone on the local network can see the name and device ID of this device. A found device is neither paired nor trusted.',
  discoveryError: 'Search for devices failed: {e}', discoveryNotAnnounced: 'on, but this device is not announced (listen address is only local)',
  'field.changes': 'Changes', watchActive: 'watched, synchronised about 3 s after a change', 'watch.limit': 'Not watched: the system limit for watched folders is reached. Synchronised every {n} s.', 'watch.failed': 'Not watched: this folder cannot be watched. Synchronised every {n} s.',
  foundTitle: 'Found on the local network', foundOff: 'The search for devices is off. You can turn it on in the settings.', foundNone: 'No unpaired device found', foundUnnamed: 'no name', useAddress: 'Use address',
  foundHint: 'Only fills in the address. Enter the device ID from the screen of the other device.', 'field.found': 'Found on the network', foundPairedHint: 'The found address is tried in addition to the one entered here. The device ID is checked on every connection.',
  language: 'Language', theme: 'Theme', 'theme.system': 'System', 'theme.light': 'Light', 'theme.dark': 'Dark', dataFolder: 'Data folder: {p}', truncated: '{n} of {m} entries shown',
  'err.invalid': 'Invalid value for {field}', 'err.required': '{field} is required', 'err.not_found': 'Not found: {key}', 'err.io': 'File error: {message}', 'err.too_long': '{field}: at most {max} characters',
  'err.control_chars': '{field} contains control characters', 'err.bad_device_id': 'This is not a valid device ID', 'err.own_device': 'This is the ID of this device', 'err.exists': 'Already exists: {key}',
  'err.bad_address': 'Not a valid address with port: {address}', 'err.not_absolute': 'Not an absolute path: {path}', 'err.not_a_folder': 'Not a folder: {path}', 'err.overlap': 'Overlaps an existing folder: {path}',
  'err.folder_in_use': 'This folder belongs to another OpenSync folder ID', 'err.bad_pattern': 'Invalid pattern: {pattern}', 'err.bad_subfolder': 'Not a relative subfolder: {path}',
  'err.out_of_range': '{field} is out of range ({min}–{max})', 'err.too_many': 'At most {max} entries', 'err.not_paused': 'The folder is not paused', 'err.needs_decision': 'Approve or keep the held back deletions first',
  'err.not_conflict': 'This is not a conflict copy', 'err.unknown_command': 'Unknown command', 'err.unreachable': 'The OpenSync service is not reachable', 'err.desktop_only': 'Only available in the desktop app',
  'err.connect_failed': 'Connection refused or rejected', 'err.connect_timeout': 'The device did not answer', 'err.no_address': 'No address known for this device', 'err.network': 'Connection lost',
  'err.protocol': 'Protocol error', 'err.protocol_mismatch': 'The other device uses an incompatible OpenSync version', 'err.peer_refused': 'The other device refused the request', 'err.busy': 'A session with this device is already running',
  'err.folder_missing': 'The folder does not exist', 'err.marker_missing': 'The .opensync marker is missing; the folder may be unmounted', 'err.folder_busy': 'Another OpenSync process is working on this folder',
  'err.changed_locally': 'Changed here during synchronisation; synchronised next time', 'err.integrity': 'Hash check failed; the data was discarded', 'err.block_changed': 'The file changed on the sending device',
  'err.case_clash': 'Skipped: the name differs only in upper and lower case from another one in this folder', 'err.invalid_entry': 'The other device sent an invalid path', 'err.paused': 'The folder is paused', 'err.peer_paused': 'The folder is paused on the other device', 'err.peer_not_shared': 'The other device does not share this folder with this device',
  'err.listen_failed': 'Cannot listen on {address}', 'err.corrupt': 'File is damaged: {path}', 'err.config_newer': 'The configuration was written by a newer OpenSync', 'err.tls': 'TLS error',
  'err.identity': 'The device key cannot be read', 'err.bad_certificate': 'Unreadable certificate', 'err.runtime': 'Internal error', 'err.internal': 'Internal error', 'err.fault': 'Interrupted (fault injection)',
  'err.not_shared': 'Not shared with this device', 'err.other': '{message}', onPeer: 'On the other device: {m}',
  'skip.symlink': 'symbolic link, not synchronised', 'skip.unsupported_name': 'name not portable to other systems', 'skip.changing': 'changed while reading', 'skip.name_not_utf8': 'name is not valid Unicode', 'skip.unreadable': 'not readable',
};

export type Key = keyof typeof en;

const de: Record<Key, string> = {
  search: 'Suchen', searchPlaceholder: 'Dateien, Versionen, Sitzungen filtern', navigation: 'Navigation', 'nav.folders': 'Ordner', 'nav.devices': 'Geräte', 'nav.activity': 'Aktivität',
  'view.me': 'Dieses Gerät', 'view.pending': 'Anfragen', 'view.log': 'Übertragungsprotokoll',
  syncNow: 'Jetzt synchronisieren', syncFolder: 'Ordner synchronisieren', syncDevice: 'Mit Gerät synchronisieren', addDevice: 'Gerät hinzufügen', addFolder: 'Ordner hinzufügen', settings: 'Einstellungen', details: 'Details',
  folderSettings: 'Ordnereinstellungen', deviceSettings: 'Geräteeinstellungen', rescan: 'Neu einlesen', verify: 'Prüfen', pause: 'Anhalten', resume: 'Fortsetzen', removeFolder: 'Ordner aus OpenSync entfernen',
  'tab.files': 'Dateien', 'tab.conflicts': 'Konflikte', 'tab.versions': 'Versionsverlauf', 'tab.deleted': 'Gelöscht', folderViews: 'Ordneransichten',
  'state.missing': 'Ordner fehlt', 'state.marker_missing': 'Markierung fehlt', 'state.needs_decision': 'Löschungen zurückgehalten', 'state.paused': 'Angehalten', 'state.unshared': 'Nicht freigegeben',
  'state.syncing': 'Synchronisiert', 'state.synced': 'Aktuell', 'state.incomplete': 'Unvollständig', 'state.error': 'Fehler', 'state.remote_unavailable': 'Auf Gegenstelle nicht verfügbar', 'state.waiting': 'Noch nicht synchronisiert',
  'dstate.paused': 'Angehalten', 'dstate.syncing': 'Synchronisiert', 'dstate.error': 'Letzter Versuch fehlgeschlagen', 'dstate.ok': 'Letzte Synchronisation erfolgreich', 'dstate.never': 'Noch nicht synchronisiert',
  'fstate.synced': 'synchronisiert', 'fstate.incomplete': 'unvollständig', 'fstate.error': 'Fehler', 'fstate.paused': 'angehalten', 'fstate.remote_unavailable': 'auf Gegenstelle nicht verfügbar',
  'col.path': 'Pfad', 'col.size': 'Grösse', 'col.modified': 'Geändert', 'col.deletedAt': 'Gelöscht', 'col.by': 'Geändert von', 'col.hash': 'BLAKE3', 'col.conflictCopy': 'Konfliktkopie', 'col.original': 'Original',
  'col.device': 'Gerät', 'col.archived': 'Archiviert', 'col.time': 'Zeit', 'col.direction': 'Richtung', 'col.result': 'Ergebnis', 'col.filesIn': 'Dateien empfangen', 'col.in': 'Empfangen', 'col.out': 'Gesendet',
  'col.duration': 'Dauer', 'col.rate': 'Rate', 'col.folder': 'Ordner', 'col.state': 'Status', 'col.subfolders': 'Gesendete Unterordner', 'col.lastSync': 'Letzte Synchronisation', 'col.deviceId': 'Geräte-ID',
  'col.address': 'Adresse', 'col.attempts': 'Versuche', 'col.lastAttempt': 'Letzter Versuch', 'col.folderId': 'Ordner-ID', 'col.offeredBy': 'Angeboten von',
  'field.deviceId': 'Geräte-ID', 'field.name': 'Name', 'field.address': 'Adresse', 'field.path': 'Ordner', 'field.relPath': 'Pfad', 'field.label': 'Bezeichnung', 'field.folderId': 'Ordner-ID', 'field.deviceName': 'Name dieses Geräts',
  'field.listen': 'Empfangsadresse', 'field.listening': 'Empfängt auf', 'field.down': 'Download-Limit (KiB/s)', 'field.up': 'Upload-Limit (KiB/s)', 'field.interval': 'Synchronisationsintervall (Sekunden)',
  'field.files': 'Dateien', 'field.deletedEntries': 'Löscheinträge', 'field.lastSync': 'Letzte Synchronisation', 'field.lastResult': 'Letztes Ergebnis', 'field.failed': 'Nicht synchronisiert', 'field.ignore': 'Ignoriermuster',
  'field.include': 'Nur diese Unterordner auf diesem Gerät', 'field.keep': 'Versionen pro Datei', 'field.days': 'Aufbewahren (Tage)', 'field.pct': 'Max. Anteil (%)', 'field.count': 'Max. Dateien', 'field.minFiles': 'Ab Ordnergrösse',
  'field.state': 'Status', 'field.lastSeen': 'Zuletzt gesehen', 'field.lastAddress': 'Letzte Adresse', 'field.sharedFolders': 'Freigegebene Ordner', 'field.lastError': 'Letzter Fehler', 'field.size': 'Grösse',
  'field.modified': 'Geändert', 'field.deletedAt': 'Gelöscht', 'field.changedBy': 'Zuletzt geändert von', 'field.blocks': 'Blöcke', 'field.version': 'Version', 'field.archived': 'Archiviert', 'field.stored': 'Gespeichert als',
  'field.started': 'Begonnen', 'field.duration': 'Dauer', 'field.direction': 'Richtung', 'field.received': 'Empfangen', 'field.sent': 'Gesendet', 'field.rate': 'Mittlere Rate', 'field.error': 'Fehler',
  'field.filesIn': 'Empfangene Dateien', 'field.deleted': 'Gelöscht', 'field.conflicts': 'Konflikte', 'field.transferred': 'Übertragen', 'field.reused': 'Lokal wiederverwendet', 'field.resumed': 'Aus Teildatei fortgesetzt',
  'field.heldBack': 'Zurückgehaltene Löschungen', 'field.device': 'Gerät', 'field.limits': 'Bandbreitenlimits', 'field.data': 'Datenordner',
  filesSize: '{n} Dateien, {s}', notScanned: 'noch nicht eingelesen', never: 'nie', unknown: 'unbekannt', none: 'keine', missing: 'fehlt', deleted: 'Gelöscht', conflictCopy: 'Konfliktkopie', original: 'Original',
  reportLine: '{i} empfangen, {d} gelöscht, {c} Konflikte, {b} übertragen, {u} wiederverwendet',
  sharedWith: 'Freigegeben für', shareWithN: 'Für {n} freigeben', onlySubfoldersFor: 'An {n} gesendete Unterordner', allSubfolders: 'alle Unterordner', selective: 'Selektive Synchronisation',
  ignoreHint: 'Ein Muster pro Zeile, zum Beispiel *.tmp, build/ oder /oberste-ebene.txt', includeHint: 'Ein Unterordner pro Zeile; leer synchronisiert den ganzen Ordner',
  versioning: 'Versionsverlauf', keepHint: '0 bewahrt keine Versionen ersetzter Dateien auf', daysHint: '0 bewahrt sie ohne Zeitlimit auf', guard: 'Schutz vor Massenlöschung',
  guardHelp: 'Würde eine Änderung mehr Dateien löschen, hält der Ordner an und fragt zuerst nach.', save: 'Speichern', revert: 'Zurücksetzen', folderSaved: '{n} gespeichert',
  deviceSaved: 'Gerät gespeichert', resumeDevice: 'Gerät fortsetzen', pauseDevice: 'Gerät anhalten', unpair: 'Kopplung aufheben', failed: 'Aktion fehlgeschlagen',
  thisDevice: 'dieses Gerät', conflictHelp: 'Beide Versionen wurden unabhängig geändert. Die neuere trägt den richtigen Namen, die andere wurde als Konfliktkopie behalten. Wählen Sie, welche bleiben soll; die andere kommt in den Versionsverlauf.',
  sameContent: 'Beide Dateien haben denselben Inhalt.', keepOriginal: 'Original behalten', keepConflict: 'Konfliktkopie behalten', resolveNote: 'Die Entscheidung wird mit den anderen Geräten synchronisiert.',
  restore: 'Wiederherstellen', restoreNote: 'Eine vorhandene aktuelle Datei wird vorher in den Versionsverlauf verschoben.', resultOk: 'OK', resultFailed: 'Fehlgeschlagen', resultIncomplete: 'Unvollständig',
  outgoing: 'Ausgehend', incoming: 'Eingehend', nFiles: '{n} Dateien', 'nFiles.one': '1 Datei', nBlocks: '{n} Blöcke', 'nBlocks.one': '1 Block',
  nothingToSync: 'Nichts zu synchronisieren', nothingToSyncHint: 'Koppeln Sie zuerst ein Gerät und geben Sie einen Ordner frei.', syncedWith: 'Mit {n} synchronisiert',
  syncSummary: '{f} Dateien empfangen, {i} empfangen, {o} gesendet in {d}', syncProblem: 'Synchronisation mit {n} nicht vollständig', seeLog: 'Details im Übertragungsprotokoll.',
  scanned: 'Ordner eingelesen', scanSummary: '{n} Dateien: {a} neu, {c} geändert, {d} gelöscht', verifyProblems: '{n} Dateien stimmen nicht mit dem Index überein', 'verifyProblems.one': '1 Datei stimmt nicht mit dem Index überein',
  verifyOk: 'Alle {n} Dateien stimmen mit ihrem BLAKE3-Hash überein', verifyBytes: '{b} gelesen in {d}',
  approveTitle: '{n} Dateien hier löschen?', approveBody: 'Die Dateien werden in den Versionsverlauf dieses Ordners verschoben und lassen sich weiterhin wiederherstellen.', approveAction: 'Löschungen ausführen',
  rejectTitle: 'Dateien behalten?', rejectBody: 'Die Dateien bleiben hier und werden bei der nächsten Synchronisation wieder an die anderen Geräte gesendet.',
  rejectLocalBody: 'Die auf diesem Gerät gelöschten Dateien werden bei der nächsten Synchronisation von den anderen Geräten neu geholt.', rejectAction: 'Dateien behalten', approved: 'Löschungen freigegeben', rejected: 'Dateien behalten',
  resolved: 'Konflikt gelöst', keptCopyAs: 'Die Konfliktkopie heisst jetzt {n}', restoreTitle: '{n} wiederherstellen?', restoreBody: 'Stellt die am {d} archivierte Version wieder her.', restored: 'Version wiederhergestellt',
  removeFolderTitle: '{n} aus OpenSync entfernen?', removeFolderBody: 'Die Synchronisation dieses Ordners endet. Es wird keine Datei gelöscht; der Ordner .opensync mit dem Versionsverlauf bleibt.', remove: 'Entfernen',
  folderRemoved: '{n} entfernt', unpairTitle: 'Kopplung mit {n} aufheben?', unpairBody: 'Das Gerät kann sich nicht mehr verbinden. Seine Ordner bleiben auf beiden Geräten.', deviceRemoved: 'Kopplung aufgehoben',
  copied: 'Kopiert', copyFailed: 'Kopieren in die Zwischenablage fehlgeschlagen', copy: 'Kopieren', copyPath: 'Pfad kopieren', copyHash: 'Hash kopieren', loading: 'Wird geladen …',
  noMatch: 'Nichts entspricht dem Filter', 'empty.files': 'Noch keine Dateien', 'empty.filesHint': 'Dateien erscheinen hier, sobald der Ordner eingelesen oder synchronisiert wurde.', 'empty.deleted': 'Keine Löschungen erfasst',
  'empty.conflicts': 'Keine Konflikte', 'empty.conflictsHint': 'Wird eine Datei gleichzeitig auf zwei Geräten geändert, bleiben beide Versionen erhalten und werden hier aufgeführt.',
  'empty.versions': 'Keine Versionen aufbewahrt', 'empty.versionsHint': 'Ersetzte und gelöschte Dateien werden nach .opensync/versions verschoben und hier aufgeführt.', 'empty.log': 'Noch keine Sitzungen',
  guardTitle: '{d} würde hier {n} von {m} Dateien löschen', guardLocalTitle: '{n} von {m} Dateien fehlen in diesem Ordner', guardBody: 'Der Ordner ist angehalten, bis Sie entscheiden. Es wurde nichts gelöscht.',
  serviceDown: 'Der OpenSync-Dienst ist nicht erreichbar', sharedFolders: 'Freigegebene Ordner', noSharedFolders: 'Mit diesem Gerät ist kein Ordner geteilt.', recentSessions: 'Sitzungen mit diesem Gerät',
  pendingSub: 'Geräte, die sich verbinden wollten, und Ordner, die andere Geräte anbieten', pendingDevices: 'Nicht gekoppelte Geräte', noPendingDevices: 'Kein unbekanntes Gerät hat sich gemeldet.',
  pendingFolders: 'Angebotene Ordner', noPendingFolders: 'Kein Ordner wartet.', pairDots: 'Koppeln …', acceptDots: 'Annehmen …', dismiss: 'Verwerfen', logSub: '{n} Sitzungen', 'logSub.one': '1 Sitzung',
  yourDeviceId: 'Geräte-ID dieses Geräts', meHelp: 'Geben Sie diese ID auf dem anderen Gerät ein und vergleichen Sie sie dort Zeichen für Zeichen. Nur Geräte, deren IDs auf beiden Seiten eingetragen sind, können sich verbinden; alle anderen werden abgewiesen.',
  notListening: 'empfängt nicht (siehe Empfangsadresse in den Einstellungen)', notListeningBrowser: 'empfängt nicht: Browser-Vorschau ohne Hintergrunddienst',
  limitsLine: 'Download {d}, Upload {u}', unlimited: 'unbegrenzt', everyN: 'alle {n} s',
  howTitle: 'Koppeln und freigeben', how1: 'Öffnen Sie auf beiden Geräten «Gerät hinzufügen» und geben Sie die Geräte-ID des anderen ein. Tragen Sie mindestens auf einer Seite die Adresse (Host:Port) ein.',
  how2: 'Vergleichen Sie die IDs auf beiden Bildschirmen. Ein Gerät, dessen ID nicht eingetragen ist, wird beim TLS-Handshake abgewiesen und unter «Anfragen» aufgeführt.',
  how3: 'Fügen Sie einen Ordner hinzu und wählen Sie die Geräte für die Freigabe. Das andere Gerät sieht das Angebot unter «Anfragen» und wählt den Speicherort.',
  how4: 'Änderungen werden kurz danach, im eingestellten Intervall oder sofort mit «Jetzt synchronisieren» abgeglichen.',
  selectSomething: 'Wählen Sie einen Eintrag, um Details zu sehen.', meDetails: 'Verbindungen verwenden QUIC mit TLS 1.3. Jedes Gerät hat einen eigenen Schlüssel; eine Verbindung wird nur angenommen, wenn das Zertifikat genau der gekoppelten Geräte-ID entspricht.',
  close: 'Schliessen', resizeNav: 'Navigation anpassen', resizeDetails: 'Details anpassen', noFolders: 'Noch keine Ordner', noDevices: 'Keine Geräte gekoppelt',
  sbListening: 'Empfängt auf {a}', sbNotListening: 'Empfängt nicht', sbCounts: 'Geräte: {d} · Ordner: {f}', sbSyncing: 'Synchronisiere {f} mit {d}: {n}/{m}', sbLimits: 'Limits ↓ {d} ↑ {u} KiB/s', sbLast: 'Letzte Synchronisation {d}',
  sbBrowser: 'Browser-Vorschau: kein Hintergrunddienst', devicePaired: '{n} gekoppelt', folderAdded: '{n} hinzugefügt', settingsSaved: 'Einstellungen gespeichert',
  pairHelp: 'Geben Sie die Geräte-ID ein, die OpenSync auf dem anderen Gerät anzeigt. Das andere Gerät muss die ID dieses Geräts ebenfalls eintragen.', thisDeviceId: 'ID dieses Geräts', compareId: 'Mit dem anderen Bildschirm vergleichen:',
  deviceIdHint: '52 Zeichen A–Z und 2–7; Bindestriche und Leerzeichen werden ignoriert', idInvalid: 'Das ist keine vollständige Geräte-ID', addressHint: 'Host:Port des anderen Geräts; leer, wenn es sich mit diesem verbindet',
  pair: 'Koppeln', cancel: 'Abbrechen', add: 'Hinzufügen', accept: 'Annehmen', browse: 'Durchsuchen', pathPlaceholder: 'Absoluter Pfad des Ordners', createFolder: 'Ordner anlegen, falls er fehlt',
  shareWith: 'Freigeben für', noDevicesYet: 'Noch kein Gerät gekoppelt.', folderHelp: 'Der Ordner wird eingelesen und den gewählten Geräten angeboten. Darin entsteht ein Ordner .opensync für Index, temporäre Dateien und Versionsverlauf.',
  acceptFolderTitle: 'Ordner {n} annehmen', acceptHelp: '{d} bietet diesen Ordner an. Wählen Sie den Speicherort auf diesem Gerät.', folderIdHint: 'Optional. Geräte synchronisieren Ordner mit derselben ID.', folderIdFixed: 'Vom anderen Gerät vorgegeben',
  listenHint: 'Gilt nach einem Neustart von OpenSync', limitHint: '0 bedeutet unbegrenzt', intervalHint: 'Wie oft gekoppelte Geräte kontaktiert werden', numberNeeded: 'Ganze Zahl eingeben',
  'field.watch': 'Kurz nach einer Änderung synchronisieren', watchHelp: 'Synchronisiert rund 3 Sekunden nach der letzten Änderung in einem Ordner. Das Intervall läuft weiter.', on: 'ein', off: 'aus',
  'field.discovery': 'Geräte im lokalen Netzwerk ankündigen und finden (mDNS)', discoveryHelp: 'Standardmässig aus. Eingeschaltet sehen alle im lokalen Netzwerk den Namen und die Geräte-ID dieses Geräts. Ein gefundenes Gerät ist weder gekoppelt noch vertrauenswürdig.',
  discoveryError: 'Gerätesuche fehlgeschlagen: {e}', discoveryNotAnnounced: 'ein, aber dieses Gerät wird nicht angekündigt (Empfangsadresse ist nur lokal)',
  'field.changes': 'Änderungen', watchActive: 'überwacht, rund 3 s nach einer Änderung synchronisiert', 'watch.limit': 'Nicht überwacht: Das Systemlimit für überwachte Ordner ist erreicht. Synchronisiert alle {n} s.', 'watch.failed': 'Nicht überwacht: Dieser Ordner lässt sich nicht überwachen. Synchronisiert alle {n} s.',
  foundTitle: 'Im lokalen Netzwerk gefunden', foundOff: 'Die Gerätesuche ist aus. Sie lässt sich in den Einstellungen einschalten.', foundNone: 'Kein ungekoppeltes Gerät gefunden', foundUnnamed: 'ohne Namen', useAddress: 'Adresse übernehmen',
  foundHint: 'Füllt nur die Adresse aus. Geben Sie die Geräte-ID vom Bildschirm des anderen Geräts ein.', 'field.found': 'Im Netzwerk gefunden', foundPairedHint: 'Die gefundene Adresse wird zusätzlich zur hier eingetragenen versucht. Die Geräte-ID wird bei jeder Verbindung geprüft.',
  language: 'Sprache', theme: 'Design', 'theme.system': 'System', 'theme.light': 'Hell', 'theme.dark': 'Dunkel', dataFolder: 'Datenordner: {p}', truncated: '{n} von {m} Einträgen angezeigt',
  'err.invalid': 'Ungültiger Wert für {field}', 'err.required': '{field} ist erforderlich', 'err.not_found': 'Nicht gefunden: {key}', 'err.io': 'Dateifehler: {message}', 'err.too_long': '{field}: höchstens {max} Zeichen',
  'err.control_chars': '{field} enthält Steuerzeichen', 'err.bad_device_id': 'Das ist keine gültige Geräte-ID', 'err.own_device': 'Das ist die ID dieses Geräts', 'err.exists': 'Existiert bereits: {key}',
  'err.bad_address': 'Keine gültige Adresse mit Port: {address}', 'err.not_absolute': 'Kein absoluter Pfad: {path}', 'err.not_a_folder': 'Kein Ordner: {path}', 'err.overlap': 'Überschneidet sich mit einem bestehenden Ordner: {path}',
  'err.folder_in_use': 'Dieser Ordner gehört zu einer anderen OpenSync-Ordner-ID', 'err.bad_pattern': 'Ungültiges Muster: {pattern}', 'err.bad_subfolder': 'Kein relativer Unterordner: {path}',
  'err.out_of_range': '{field} liegt ausserhalb des Bereichs ({min}–{max})', 'err.too_many': 'Höchstens {max} Einträge', 'err.not_paused': 'Der Ordner ist nicht angehalten', 'err.needs_decision': 'Entscheiden Sie zuerst über die zurückgehaltenen Löschungen',
  'err.not_conflict': 'Das ist keine Konfliktkopie', 'err.unknown_command': 'Unbekannter Befehl', 'err.unreachable': 'Der OpenSync-Dienst ist nicht erreichbar', 'err.desktop_only': 'Nur in der Desktop-App verfügbar',
  'err.connect_failed': 'Verbindung abgelehnt oder abgewiesen', 'err.connect_timeout': 'Das Gerät hat nicht geantwortet', 'err.no_address': 'Für dieses Gerät ist keine Adresse bekannt', 'err.network': 'Verbindung unterbrochen',
  'err.protocol': 'Protokollfehler', 'err.protocol_mismatch': 'Das andere Gerät verwendet eine inkompatible OpenSync-Version', 'err.peer_refused': 'Das andere Gerät hat die Anfrage abgelehnt', 'err.busy': 'Mit diesem Gerät läuft bereits eine Sitzung',
  'err.folder_missing': 'Der Ordner existiert nicht', 'err.marker_missing': 'Die Markierung .opensync fehlt; der Ordner ist eventuell nicht eingehängt', 'err.folder_busy': 'Ein anderer OpenSync-Prozess arbeitet an diesem Ordner',
  'err.changed_locally': 'Während der Synchronisation hier geändert; wird beim nächsten Mal synchronisiert', 'err.integrity': 'Hash-Prüfung fehlgeschlagen; die Daten wurden verworfen', 'err.block_changed': 'Die Datei hat sich auf dem sendenden Gerät geändert',
  'err.case_clash': 'Übersprungen: Der Name unterscheidet sich nur in der Gross- und Kleinschreibung von einem anderen in diesem Ordner', 'err.invalid_entry': 'Das andere Gerät hat einen ungültigen Pfad gesendet', 'err.paused': 'Der Ordner ist angehalten', 'err.peer_paused': 'Der Ordner ist auf dem anderen Gerät angehalten', 'err.peer_not_shared': 'Das andere Gerät gibt diesen Ordner nicht für dieses Gerät frei',
  'err.listen_failed': 'Kann nicht auf {address} empfangen', 'err.corrupt': 'Datei ist beschädigt: {path}', 'err.config_newer': 'Die Konfiguration stammt von einem neueren OpenSync', 'err.tls': 'TLS-Fehler',
  'err.identity': 'Der Geräteschlüssel ist nicht lesbar', 'err.bad_certificate': 'Unlesbares Zertifikat', 'err.runtime': 'Interner Fehler', 'err.internal': 'Interner Fehler', 'err.fault': 'Unterbrochen (Fehlerinjektion)',
  'err.not_shared': 'Nicht für dieses Gerät freigegeben', 'err.other': '{message}', onPeer: 'Auf dem anderen Gerät: {m}',
  'skip.symlink': 'symbolischer Link, wird nicht synchronisiert', 'skip.unsupported_name': 'Name auf anderen Systemen nicht verwendbar', 'skip.changing': 'während des Lesens geändert', 'skip.name_not_utf8': 'Name ist kein gültiges Unicode', 'skip.unreadable': 'nicht lesbar',
};

export const dicts = { en, de };
export type Lang = keyof typeof dicts;
export type Tr = (k: Key, v?: Record<string, string | number>) => string;

export function initialLang(): Lang {
  const saved = localStorage.getItem('opensync.lang');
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

const FIELD: Record<string, Key> = {
  id: 'field.deviceId', name: 'field.name', address: 'field.address', path: 'field.path', label: 'field.label', device_name: 'field.deviceName', listen: 'field.listen',
  interval_secs: 'field.interval', max_percent: 'field.pct', device: 'field.device', keep: 'field.keep', folder: 'field.path',
};

export function translateError(lang: Lang, e: Pick<ApiError, 'code' | 'message' | 'params'>, locale: Locale): string {
  const key = `err.${e.code}` as Key;
  if (!(key in en)) return e.message;
  const v: Record<string, string | number> = { message: e.message };
  for (const [k, x] of Object.entries(e.params ?? {})) {
    if (typeof x === 'number') v[k] = fmtNumber(x, locale);
    else if (typeof x === 'string') v[k] = x;
  }
  if (typeof e.params?.field === 'string') v.field = FIELD[e.params.field] ? translate(lang, FIELD[e.params.field]) : e.params.field;
  return translate(lang, key, v);
}

export function codeText(t: Tr, code: string, message: string): string {
  const one = (k: Key) => {
    const s = t(k, { message });
    return /\{\w+\}/.test(s) ? message : s;
  };
  const k = `err.${code}` as Key;
  if (k in en) return one(k);
  if (code.startsWith('peer_')) {
    const p = `err.${code.slice(5)}` as Key;
    return t('onPeer', { m: p in en ? one(p) : message });
  }
  return message;
}

export function skipText(t: Tr, reason: string): string {
  const k = `skip.${reason.split(':')[0]}` as Key;
  return k in en ? t(k) : reason;
}

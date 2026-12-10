import type { ApiError } from './api';
import { fmtNumber, type Locale } from './model';

const en = {
  search: 'Search', searchPlaceholder: 'Search title, username, address, folder, tag', navigation: 'Navigation', 'nav.vault': 'Vault', 'nav.folders': 'Folders', 'nav.tags': 'Tags', 'nav.tools': 'Tools',
  'view.all': 'All items', 'view.favourites': 'Favourites', 'view.logins': 'Logins', 'view.notes': 'Secure notes', 'view.totp': 'TOTP codes', 'view.nofolder': 'No folder',
  'view.generator': 'Generator', 'view.report': 'Security report', folderView: 'Folder: {f}', tagView: 'Tag: {t}',
  countOf: '{n} items', 'countOf.one': '1 item', generatorSub: 'Random passwords and passphrases from the operating system random generator', reportSub: 'Checked on this computer only',
  newLogin: 'New login', newNote: 'New note', import: 'Import', exportBackup: 'Backup and export', settings: 'Settings', lock: 'Lock', details: 'Details', actions: 'Actions',
  'col.favourite': 'Favourite', 'col.title': 'Title', 'col.username': 'Username', 'col.url': 'Address', 'col.folder': 'Folder', 'col.strength': 'Strength', 'col.updated': 'Changed',
  'col.account': 'Account', 'col.code': 'Code', 'col.validFor': 'Valid for', 'col.row': 'Row', 'col.problem': 'Problem',
  favourite: 'Favourite', unfavourite: 'Remove favourite', hasTotp: 'Has a TOTP secret', noMatch: 'No item matches the search', emptyView: 'No items here', emptyVault: 'The vault is empty',
  emptyVaultHint: 'Add a login or a secure note, or import a CSV file that you exported from another password manager.',
  'score.0': 'Very weak', 'score.1': 'Weak', 'score.2': 'Fair', 'score.3': 'Good', 'score.4': 'Strong', 'score.none': 'Not rated',
  'kind.login': 'Login', 'kind.note': 'Secure note',
  newFolder: 'New folder', renameFolder: 'Rename', deleteFolder: 'Delete folder', renameFolderTitle: 'Rename folder {n}', deleteFolderTitle: 'Delete folder {n}?',
  deleteFolderBody: 'The items of this folder are kept and moved to "No folder".', moveTo: 'Move to folder', moveNow: 'Move', moveHint: 'Leave empty for no folder. A new name creates the folder.',
  edit: 'Edit', delete: 'Delete', deleteTitle: 'Delete {n}?', deleteBody: 'The item is removed from the vault. The previous vault version stays in the .bak file until the next change.', deleted: '{n} deleted',
  saved: '{n} saved', failed: 'Action failed', close: 'Close', cancel: 'Cancel', save: 'Save', copy: 'Copy', browse: 'Browse',
  copyUsername: 'Copy username', copyPassword: 'Copy password', copyTotp: 'Copy TOTP code', copyNotes: 'Copy notes', copyUrl: 'Copy address',
  'copied.password': 'Password copied', 'copied.username': 'Username copied', 'copied.totp_code': 'TOTP code copied', 'copied.notes': 'Notes copied', 'copied.url': 'Address copied',
  clipboardClears: 'The clipboard is cleared in {n} s if it still holds this value.',
  selectItem: 'Select an item to see its details. Secrets are only shown when you ask for them.', generatorSide: 'Generated passwords are not saved until you create an item with them.',
  reportSide: 'Click a row to open the item.',
  'field.title': 'Title', 'field.username': 'Username', 'field.password': 'Password', 'field.urls': 'Addresses', 'field.notes': 'Notes', 'field.noteText': 'Note', 'field.totp': 'TOTP',
  'field.folder': 'Folder', 'field.tags': 'Tags', 'field.created': 'Created', 'field.updated': 'Changed', 'field.pwChanged': 'Password changed', 'field.history': 'Previous passwords',
  'field.name': 'Name', 'field.path': 'File', 'field.separator': 'Separator', 'field.lock_minutes': 'Lock after', 'field.clipboard_seconds': 'Clear clipboard after', 'field.id': 'Item',
  'field.current': 'Current master password', 'field.new': 'New master password', 'field.uri': 'TOTP', 'field.value': 'Value', 'field.from': 'Folder', 'field.to': 'New name',
  noPassword: 'no password', show: 'Show', hide: 'Hide', notesHidden: 'Hidden until you show them.', showNotes: 'Show notes', hideNotes: 'Hide notes', noNotes: 'No notes.',
  showHistory: 'Show {n}', hideHistory: 'Hide', replacedOn: 'Replaced on', autoHide: 'Shown values are hidden again after 30 seconds.', insecureUrl: 'not encrypted (http)', openItem: 'Open item',
  editItem: 'Edit {n}', itemFootNote: 'Saved encrypted at once.', pwUnchanged: 'Leave empty to keep the current password.', pwKeep: 'unchanged', pwLoad: 'Load current',
  urlsHint: 'One address per line.', tagsHint: 'Separated by commas', totpHint: 'Paste an otpauth:// address or the base32 secret shown by the service. QR codes are not read.',
  totpKeep: 'A TOTP secret is stored. Paste a new one to replace it.', totpConfigured: 'stored – leave empty to keep', totpRemove: 'Remove the TOTP secret',
  totpPreview: 'Issuer {i} · account {a} · {d} digits · every {p} s · {h}', notesKeep: 'The notes are kept unless you load them for editing.', notesLoad: 'Load notes for editing',
  'gen.generate': 'Generate', 'gen.again': 'New password', 'gen.use': 'Use for new login', 'gen.mode': 'Type', 'gen.mode.chars': 'Characters', 'gen.mode.words': 'Passphrase',
  'gen.length': 'Length', 'gen.lengthNumber': 'Length (number)', 'gen.words': 'Words', 'gen.wordsNumber': 'Words (number)', 'gen.separator': 'Separator',
  'gen.lower': 'Lower case a–z', 'gen.upper': 'Upper case A–Z', 'gen.digits': 'Digits 0–9', 'gen.symbols': 'Symbols !#%…', 'gen.avoid_ambiguous': 'Avoid look-alikes (I l 1 O 0 o | ` \' ")',
  'gen.capitalize': 'Capitalise words', 'gen.add_digit': 'Add one digit',
  'gen.entropy': 'About {b} bits of entropy (from {n} possible symbols or words, assuming the attacker knows these settings).',
  'gen.wordlist': 'Word list: 1’500 common English words written for OpenVault.', 'gen.note': 'Every character or word is chosen uniformly with the operating system random generator. Every chosen character group appears at least once.',
  guesses: 'about 10^{n} guesses', 'hint.short': 'shorter than 12 characters', 'hint.letters_only': 'letters only', 'hint.digits_only': 'digits only', 'hint.guessable': 'resembles common passwords or patterns',
  noTotp: 'No TOTP secrets stored', noTotpHint: 'Add an otpauth:// address or a base32 secret to a login to see its codes here.',
  'rep.logins': '{n} logins', 'rep.withPw': '{n} with password', 'rep.withTotp': '{n} with TOTP', 'rep.checked': 'Checked {d}', 'rep.again': 'Check again',
  'rep.local': 'Computed on this computer from the unlocked vault. No password or hash is sent anywhere; there is no online breach check.',
  'rep.weak': 'Weak passwords', 'rep.weakHelp': 'Rated "Fair" or lower by the zxcvbn estimator (common words, patterns, short).', 'rep.reused': 'Reused passwords',
  'rep.reusedHelp': 'The same password is stored in several items. If one service leaks it, the others are at risk.', 'rep.group': 'Group {n}: {c} items',
  'rep.old': 'Not changed for over a year', 'rep.oldHelp': 'Password unchanged for more than 365 days.', 'rep.http': 'Unencrypted addresses',
  'rep.httpHelp': 'Logins with an http:// address: the password would be sent without encryption.', 'rep.none': 'Nothing found.',
  sbUnlocked: 'Unlocked', sbItems: '{n} items', 'sbItems.one': '1 item', sbLockIn: 'Locks in {d}', sbClipboard: 'Clipboard clears in {n} s', sbKdf: 'Argon2id {m} MiB, {t} passes',
  prototype: 'Prototype – not for real passwords', resizeNav: 'Resize navigation', resizeDetails: 'Resize details',
  prototypeLong: 'Unreviewed prototype. Do not store real passwords until an independent security review has been done.',
  createVault: 'Create vault', unlockVault: 'Unlock vault', unlock: 'Unlock', vaultFile: 'Vault file', kdf: 'Key derivation', kdfSummary: 'Argon2id, {m} MiB, {t} passes, {p} lane(s)', problem: 'Problem',
  masterPassword: 'Master password', newMaster: 'New master password', repeatMaster: 'Repeat master password', currentMaster: 'Current master password', mismatch: 'The passwords differ',
  masterHint: 'There is no recovery. If you forget the master password, the vault cannot be opened. A long passphrase of several random words is easier to remember.',
  kdfAdvanced: 'Key derivation parameters', kdfMemory: 'Memory (MiB)', kdfPasses: 'Passes', kdfLanes: 'Lanes',
  kdfExplain: 'The master password is turned into a key with Argon2id. More memory and passes make every guess of an attacker slower, and unlocking slower too. Default: 64 MiB, 3 passes, 1 lane.',
  kdfWeakConfirm: 'I accept weaker protection against password guessing (memory below 64 MiB or a single pass)', kdfCurrent: 'Current: Argon2id, {m} MiB, {t} passes, {p} lane(s).',
  deriving: 'Deriving the key…', 'lockReason.idle': 'Locked after the set time without activity.', 'lockReason.sleep': 'Locked because the computer was asleep.', 'lockReason.exit': 'Locked when the app closed.',
  language: 'Language', theme: 'Theme', 'theme.system': 'Follow system', 'theme.light': 'Light', 'theme.dark': 'Dark', appearance: 'Appearance', security: 'Locking and clipboard',
  lockMinutes: 'Lock after inactivity (minutes)', lockHint: '1 to 720 minutes', clipSeconds: 'Clear clipboard after (seconds)', clipHint: '5 to 600 seconds; only if it still holds the copied value',
  lockOnSleep: 'Lock when the computer wakes from sleep',
  lockDetectNote: 'Sleep is detected by a jump of the clock while the app was not running (over 30 s). Locking the screen is not detected in this version.',
  saveSettings: 'Save locking settings', settingsSaved: 'Settings saved', changeMaster: 'Change master password', changeMasterNow: 'Change master password',
  calibrate: 'Calibrate for about 1 s', calibrated: '{t} passes: about {ms} ms on this computer (one pass {one} ms)',
  pwChanged: 'Master password changed', pwChangedText: 'Argon2id {m} MiB, {t} passes; took {ms} ms', about: 'About', version: 'Version {v}',
  notImplemented: 'Not implemented in this version: browser integration and synchronisation. Store the vault file in a synced folder only with care: concurrent changes are refused, not merged.',
  importTitle: 'Import from CSV', importHelp: 'Imports only a file you choose. OpenVault never reads other password managers or browser profiles by itself. Check the file first; nothing is written until you import.',
  importFile: 'CSV file', importFormat: 'Format', formatNote: 'Column names based on the public export formats, not verified against all versions.',
  importFolder: 'Into folder', importFolderHint: 'Optional', skipDupes: 'Skip items that already exist (same title, username and site)',
  importWarn: 'The CSV file holds your passwords in plain text. Delete it securely after importing.', checkFile: 'Check file', importNow: 'Import {n} items', 'importNow.one': 'Import 1 item',
  importReady: '{f}: {n} items ({l} logins, {o} notes, {x} with TOTP), {d} duplicates skipped, {p} rows with problems',
  importDone: '{n} items imported', deleteCsvHint: 'Delete the plaintext CSV file now.', filePlaceholder: 'Path of the file', newFilePlaceholder: 'Path of a new file',
  'fmt.auto': 'Detect automatically', 'fmt.generic': 'Generic CSV', 'fmt.bitwarden': 'Bitwarden CSV', 'fmt.keepassxc': 'KeePassXC CSV', 'fmt.keepass2': 'KeePass 2 CSV',
  'imp.csv_row_unreadable': 'Row cannot be read', 'imp.unsupported_type': 'Item type not supported', 'imp.no_title': 'No title, address or username', 'imp.totp_skipped': 'TOTP value not valid; imported without TOTP',
  'imp.required': 'Required value missing', 'imp.too_long': 'Value too long', 'imp.control_chars': 'Contains control characters', 'imp.too_many_urls': 'Too many addresses', 'imp.too_many_tags': 'Too many tags',
  'imp.totp_invalid': 'TOTP value not valid',
  backupTitle: 'Encrypted backup', backupHelp: 'Writes a copy of the vault in the same encrypted format, protected by the same master password. Existing files are never overwritten.',
  backupFile: 'Backup file', writeBackup: 'Write backup', backupDone: 'Backup written: {p} ({n} items)', backupDoneTitle: 'Backup written',
  csvTitle: 'Plaintext CSV export', csvWarn: 'The CSV file contains every password, note and TOTP secret in plain text. Anyone who can read the file can use them. Delete it as soon as possible.',
  csvFile: 'CSV file', exportCsv: 'Export plaintext', csvConfirm: 'I understand that this file is not protected', csvDone: 'Plaintext export written: {p} ({n} items)', csvDoneTitle: 'Plaintext file written',
  'err.invalid': 'Invalid value for {field}', 'err.required': '{field} is required', 'err.not_found': 'Not found', 'err.io': 'File error: {path}', 'err.locked': 'The vault is locked',
  'err.unknown_command': 'Unknown command', 'err.kdf_out_of_bounds': 'Key derivation parameters outside the accepted range (memory 8–1024 MiB, passes 1–20, lanes 1–8)',
  'err.kdf_weak': 'These key derivation parameters are weak. Confirm to use them.', 'err.kdf_failed': 'Key derivation failed', 'err.not_a_vault': 'This file is not an OpenVault vault',
  'err.damaged': 'The vault file is damaged or was modified ({reason}). Nothing was changed. The previous version may be in the .bak file next to it.',
  'err.unsupported_version': 'The vault format version {version} is not supported. The file is newer or damaged.', 'err.unsupported_algorithm': 'The vault uses an unknown algorithm. The file is newer or damaged.',
  'err.wrong_password_or_damaged': 'Wrong master password, or the vault file is damaged.', 'err.wrong_password': 'The current master password is not correct',
  'err.out_of_range': '{field}: {min} to {max}', 'err.other_vault': 'The file belongs to another vault', 'err.encode': 'The vault could not be encoded', 'err.too_long': '{field}: at most {max} characters',
  'err.control_chars': '{field} contains control characters', 'err.too_many_tags': 'At most {max} tags', 'err.too_many_urls': 'At most {max} addresses', 'err.totp_invalid': 'Not a valid TOTP secret: {reason}',
  'err.not_a_file': 'Not a file', 'err.too_large': 'The file is larger than {max} MiB', 'err.crash_simulated': 'Simulated crash (test)', 'err.verify_failed': 'The written file could not be verified; nothing was replaced',
  'err.file_exists': 'The file exists already. Choose a new file name.', 'err.nothing_to_copy': 'The field is empty', 'err.clipboard_unavailable': 'The clipboard is not available',
  'err.vault_exists': 'A vault exists already at this path', 'err.no_vault': 'No vault at this path', 'err.changed_on_disk': 'The vault file was changed by another program. Nothing was written. Lock and unlock to load the current file.',
  'err.folder_exists': 'A folder with this name exists', 'err.no_totp': 'This item has no TOTP secret', 'err.not_absolute': 'Not an absolute path: {path}', 'err.confirm_required': 'Confirm the plaintext export first',
  'err.csv_not_utf8': 'The file is not UTF-8 text', 'err.csv_unreadable': 'The file cannot be read as CSV', 'err.csv_no_columns': 'No title, username or password column found (columns: {columns})',
  'err.too_many_rows': 'More than {max} rows', 'err.gen_length': 'Length {min} to {max}', 'err.gen_no_charset': 'Choose at least one character group', 'err.gen_failed': 'No password could be generated with these settings',
  'err.gen_words': '{min} to {max} words', 'err.unreachable': 'The OpenVault service is not reachable', 'err.desktop_only': 'Only available in the desktop app',
  'reason.payload': 'authentication of the content failed', 'reason.content': 'content not readable', 'reason.content_format': 'unknown content format', 'reason.truncated': 'file too short',
  'reason.header': 'header damaged', 'reason.kdf_params': 'key derivation parameters out of range', 'reason.hotp_not_supported': 'counter-based HOTP is not supported, only TOTP',
  'reason.secret_missing': 'no secret', 'reason.secret_not_base32': 'the secret is not base32', 'reason.secret_too_short': 'the secret is shorter than 80 bits', 'reason.secret_too_long': 'the secret is too long',
  'reason.digits': 'digits must be 6 to 8', 'reason.period': 'period must be 1 to 300 s', 'reason.algorithm': 'algorithm must be SHA1, SHA256 or SHA512', 'reason.encoding': 'bad % encoding',
  'reason.not_totp': 'not an otpauth://totp address', 'reason.label': 'issuer or account not valid', 'reason.too_long': 'too long',
} as const;

export type Key = keyof typeof en;
export type Tr = (k: Key, v?: Record<string, string | number>) => string;

const de: Record<Key, string> = {
  search: 'Suchen', searchPlaceholder: 'Titel, Benutzername, Adresse, Ordner, Tag suchen', navigation: 'Navigation', 'nav.vault': 'Tresor', 'nav.folders': 'Ordner', 'nav.tags': 'Tags', 'nav.tools': 'Werkzeuge',
  'view.all': 'Alle Einträge', 'view.favourites': 'Favoriten', 'view.logins': 'Anmeldungen', 'view.notes': 'Sichere Notizen', 'view.totp': 'TOTP-Codes', 'view.nofolder': 'Ohne Ordner',
  'view.generator': 'Generator', 'view.report': 'Sicherheitsbericht', folderView: 'Ordner: {f}', tagView: 'Tag: {t}',
  countOf: '{n} Einträge', 'countOf.one': '1 Eintrag', generatorSub: 'Zufällige Passwörter und Passphrasen aus dem Zufallsgenerator des Betriebssystems', reportSub: 'Nur auf diesem Computer geprüft',
  newLogin: 'Neue Anmeldung', newNote: 'Neue Notiz', import: 'Import', exportBackup: 'Sicherung und Export', settings: 'Einstellungen', lock: 'Sperren', details: 'Details', actions: 'Aktionen',
  'col.favourite': 'Favorit', 'col.title': 'Titel', 'col.username': 'Benutzername', 'col.url': 'Adresse', 'col.folder': 'Ordner', 'col.strength': 'Stärke', 'col.updated': 'Geändert',
  'col.account': 'Konto', 'col.code': 'Code', 'col.validFor': 'Gültig noch', 'col.row': 'Zeile', 'col.problem': 'Problem',
  favourite: 'Favorit', unfavourite: 'Favorit entfernen', hasTotp: 'Hat ein TOTP-Geheimnis', noMatch: 'Kein Eintrag entspricht der Suche', emptyView: 'Hier gibt es keine Einträge', emptyVault: 'Der Tresor ist leer',
  emptyVaultHint: 'Fügen Sie eine Anmeldung oder eine sichere Notiz hinzu, oder importieren Sie eine CSV-Datei, die Sie aus einem anderen Passwortmanager exportiert haben.',
  'score.0': 'Sehr schwach', 'score.1': 'Schwach', 'score.2': 'Mässig', 'score.3': 'Gut', 'score.4': 'Stark', 'score.none': 'Nicht bewertet',
  'kind.login': 'Anmeldung', 'kind.note': 'Sichere Notiz',
  newFolder: 'Neuer Ordner', renameFolder: 'Umbenennen', deleteFolder: 'Ordner löschen', renameFolderTitle: 'Ordner {n} umbenennen', deleteFolderTitle: 'Ordner {n} löschen?',
  deleteFolderBody: 'Die Einträge des Ordners bleiben erhalten und werden nach «Ohne Ordner» verschoben.', moveTo: 'In Ordner verschieben', moveNow: 'Verschieben', moveHint: 'Leer lassen für keinen Ordner. Ein neuer Name legt den Ordner an.',
  edit: 'Bearbeiten', delete: 'Löschen', deleteTitle: '{n} löschen?', deleteBody: 'Der Eintrag wird aus dem Tresor entfernt. Die vorherige Tresorversion bleibt bis zur nächsten Änderung in der .bak-Datei.', deleted: '{n} gelöscht',
  saved: '{n} gespeichert', failed: 'Aktion fehlgeschlagen', close: 'Schliessen', cancel: 'Abbrechen', save: 'Speichern', copy: 'Kopieren', browse: 'Durchsuchen',
  copyUsername: 'Benutzername kopieren', copyPassword: 'Passwort kopieren', copyTotp: 'TOTP-Code kopieren', copyNotes: 'Notizen kopieren', copyUrl: 'Adresse kopieren',
  'copied.password': 'Passwort kopiert', 'copied.username': 'Benutzername kopiert', 'copied.totp_code': 'TOTP-Code kopiert', 'copied.notes': 'Notizen kopiert', 'copied.url': 'Adresse kopiert',
  clipboardClears: 'Die Zwischenablage wird in {n} s geleert, falls sie noch diesen Wert enthält.',
  selectItem: 'Wählen Sie einen Eintrag, um die Details zu sehen. Geheimnisse werden nur auf Anfrage angezeigt.', generatorSide: 'Erzeugte Passwörter werden erst gespeichert, wenn Sie damit einen Eintrag anlegen.',
  reportSide: 'Klicken Sie auf eine Zeile, um den Eintrag zu öffnen.',
  'field.title': 'Titel', 'field.username': 'Benutzername', 'field.password': 'Passwort', 'field.urls': 'Adressen', 'field.notes': 'Notizen', 'field.noteText': 'Notiz', 'field.totp': 'TOTP',
  'field.folder': 'Ordner', 'field.tags': 'Tags', 'field.created': 'Erstellt', 'field.updated': 'Geändert', 'field.pwChanged': 'Passwort geändert', 'field.history': 'Frühere Passwörter',
  'field.name': 'Name', 'field.path': 'Datei', 'field.separator': 'Trennzeichen', 'field.lock_minutes': 'Sperren nach', 'field.clipboard_seconds': 'Zwischenablage leeren nach', 'field.id': 'Eintrag',
  'field.current': 'Aktuelles Master-Passwort', 'field.new': 'Neues Master-Passwort', 'field.uri': 'TOTP', 'field.value': 'Wert', 'field.from': 'Ordner', 'field.to': 'Neuer Name',
  noPassword: 'kein Passwort', show: 'Anzeigen', hide: 'Verbergen', notesHidden: 'Verborgen, bis Sie sie anzeigen.', showNotes: 'Notizen anzeigen', hideNotes: 'Notizen verbergen', noNotes: 'Keine Notizen.',
  showHistory: '{n} anzeigen', hideHistory: 'Verbergen', replacedOn: 'Ersetzt am', autoHide: 'Angezeigte Werte werden nach 30 Sekunden wieder verborgen.', insecureUrl: 'unverschlüsselt (http)', openItem: 'Eintrag öffnen',
  editItem: '{n} bearbeiten', itemFootNote: 'Wird sofort verschlüsselt gespeichert.', pwUnchanged: 'Leer lassen, um das aktuelle Passwort zu behalten.', pwKeep: 'unverändert', pwLoad: 'Aktuelles laden',
  urlsHint: 'Eine Adresse pro Zeile.', tagsHint: 'Durch Kommas getrennt', totpHint: 'Fügen Sie eine otpauth://-Adresse oder das Base32-Geheimnis des Dienstes ein. QR-Codes werden nicht gelesen.',
  totpKeep: 'Ein TOTP-Geheimnis ist gespeichert. Fügen Sie ein neues ein, um es zu ersetzen.', totpConfigured: 'gespeichert – leer lassen zum Behalten', totpRemove: 'TOTP-Geheimnis entfernen',
  totpPreview: 'Aussteller {i} · Konto {a} · {d} Stellen · alle {p} s · {h}', notesKeep: 'Die Notizen bleiben erhalten, ausser Sie laden sie zum Bearbeiten.', notesLoad: 'Notizen zum Bearbeiten laden',
  'gen.generate': 'Erzeugen', 'gen.again': 'Neues Passwort', 'gen.use': 'Für neue Anmeldung verwenden', 'gen.mode': 'Art', 'gen.mode.chars': 'Zeichen', 'gen.mode.words': 'Passphrase',
  'gen.length': 'Länge', 'gen.lengthNumber': 'Länge (Zahl)', 'gen.words': 'Wörter', 'gen.wordsNumber': 'Wörter (Zahl)', 'gen.separator': 'Trennzeichen',
  'gen.lower': 'Kleinbuchstaben a–z', 'gen.upper': 'Grossbuchstaben A–Z', 'gen.digits': 'Ziffern 0–9', 'gen.symbols': 'Sonderzeichen !#%…', 'gen.avoid_ambiguous': 'Verwechselbare vermeiden (I l 1 O 0 o | ` \' ")',
  'gen.capitalize': 'Wörter gross schreiben', 'gen.add_digit': 'Eine Ziffer hinzufügen',
  'gen.entropy': 'Etwa {b} Bit Entropie (aus {n} möglichen Zeichen oder Wörtern, unter der Annahme, dass ein Angreifer diese Einstellungen kennt).',
  'gen.wordlist': 'Wortliste: 1’500 gebräuchliche englische Wörter, für OpenVault zusammengestellt.', 'gen.note': 'Jedes Zeichen und jedes Wort wird gleichverteilt mit dem Zufallsgenerator des Betriebssystems gewählt. Jede gewählte Zeichengruppe kommt mindestens einmal vor.',
  guesses: 'etwa 10^{n} Versuche', 'hint.short': 'kürzer als 12 Zeichen', 'hint.letters_only': 'nur Buchstaben', 'hint.digits_only': 'nur Ziffern', 'hint.guessable': 'ähnelt häufigen Passwörtern oder Mustern',
  noTotp: 'Keine TOTP-Geheimnisse gespeichert', noTotpHint: 'Fügen Sie einer Anmeldung eine otpauth://-Adresse oder ein Base32-Geheimnis hinzu, um hier die Codes zu sehen.',
  'rep.logins': '{n} Anmeldungen', 'rep.withPw': '{n} mit Passwort', 'rep.withTotp': '{n} mit TOTP', 'rep.checked': 'Geprüft {d}', 'rep.again': 'Erneut prüfen',
  'rep.local': 'Auf diesem Computer aus dem entsperrten Tresor berechnet. Es wird kein Passwort und kein Hash versendet; es gibt keine Online-Prüfung auf Datenlecks.',
  'rep.weak': 'Schwache Passwörter', 'rep.weakHelp': 'Vom zxcvbn-Schätzer mit «Mässig» oder tiefer bewertet (häufige Wörter, Muster, kurz).', 'rep.reused': 'Mehrfach verwendete Passwörter',
  'rep.reusedHelp': 'Dasselbe Passwort ist in mehreren Einträgen gespeichert. Gelangt es bei einem Dienst an die Öffentlichkeit, sind die anderen gefährdet.', 'rep.group': 'Gruppe {n}: {c} Einträge',
  'rep.old': 'Seit über einem Jahr nicht geändert', 'rep.oldHelp': 'Passwort seit mehr als 365 Tagen unverändert.', 'rep.http': 'Unverschlüsselte Adressen',
  'rep.httpHelp': 'Anmeldungen mit einer http://-Adresse: Das Passwort würde unverschlüsselt übertragen.', 'rep.none': 'Nichts gefunden.',
  sbUnlocked: 'Entsperrt', sbItems: '{n} Einträge', 'sbItems.one': '1 Eintrag', sbLockIn: 'Sperrt in {d}', sbClipboard: 'Zwischenablage wird in {n} s geleert', sbKdf: 'Argon2id {m} MiB, {t} Durchgänge',
  prototype: 'Prototyp – nicht für echte Passwörter', resizeNav: 'Navigation anpassen', resizeDetails: 'Details anpassen',
  prototypeLong: 'Ungeprüfter Prototyp. Speichern Sie keine echten Passwörter, bevor eine unabhängige Sicherheitsprüfung erfolgt ist.',
  createVault: 'Tresor anlegen', unlockVault: 'Tresor entsperren', unlock: 'Entsperren', vaultFile: 'Tresordatei', kdf: 'Schlüsselableitung', kdfSummary: 'Argon2id, {m} MiB, {t} Durchgänge, {p} Spur(en)', problem: 'Problem',
  masterPassword: 'Master-Passwort', newMaster: 'Neues Master-Passwort', repeatMaster: 'Master-Passwort wiederholen', currentMaster: 'Aktuelles Master-Passwort', mismatch: 'Die Passwörter sind verschieden',
  masterHint: 'Es gibt keine Wiederherstellung. Wenn Sie das Master-Passwort vergessen, lässt sich der Tresor nicht mehr öffnen. Eine lange Passphrase aus mehreren zufälligen Wörtern ist leichter zu merken.',
  kdfAdvanced: 'Parameter der Schlüsselableitung', kdfMemory: 'Speicher (MiB)', kdfPasses: 'Durchgänge', kdfLanes: 'Spuren',
  kdfExplain: 'Aus dem Master-Passwort wird mit Argon2id ein Schlüssel abgeleitet. Mehr Speicher und Durchgänge verlangsamen jeden Rateversuch eines Angreifers, aber auch das Entsperren. Standard: 64 MiB, 3 Durchgänge, 1 Spur.',
  kdfWeakConfirm: 'Ich nehme einen schwächeren Schutz gegen das Erraten des Passworts in Kauf (Speicher unter 64 MiB oder nur ein Durchgang)', kdfCurrent: 'Aktuell: Argon2id, {m} MiB, {t} Durchgänge, {p} Spur(en).',
  deriving: 'Schlüssel wird abgeleitet…', 'lockReason.idle': 'Nach der eingestellten Zeit ohne Aktivität gesperrt.', 'lockReason.sleep': 'Gesperrt, weil der Computer im Ruhezustand war.', 'lockReason.exit': 'Beim Schliessen der App gesperrt.',
  language: 'Sprache', theme: 'Farbschema', 'theme.system': 'Wie System', 'theme.light': 'Hell', 'theme.dark': 'Dunkel', appearance: 'Darstellung', security: 'Sperren und Zwischenablage',
  lockMinutes: 'Sperren nach Inaktivität (Minuten)', lockHint: '1 bis 720 Minuten', clipSeconds: 'Zwischenablage leeren nach (Sekunden)', clipHint: '5 bis 600 Sekunden; nur wenn sie noch den kopierten Wert enthält',
  lockOnSleep: 'Sperren, wenn der Computer aus dem Ruhezustand erwacht',
  lockDetectNote: 'Der Ruhezustand wird an einem Sprung der Uhr erkannt, während die App nicht lief (über 30 s). Das Sperren des Bildschirms wird in dieser Version nicht erkannt.',
  saveSettings: 'Sperreinstellungen speichern', settingsSaved: 'Einstellungen gespeichert', changeMaster: 'Master-Passwort ändern', changeMasterNow: 'Master-Passwort ändern',
  calibrate: 'Auf etwa 1 s abstimmen', calibrated: '{t} Durchgänge: etwa {ms} ms auf diesem Computer (ein Durchgang {one} ms)',
  pwChanged: 'Master-Passwort geändert', pwChangedText: 'Argon2id {m} MiB, {t} Durchgänge; Dauer {ms} ms', about: 'Über', version: 'Version {v}',
  notImplemented: 'In dieser Version nicht umgesetzt: Browser-Integration und Synchronisation. Legen Sie die Tresordatei nur mit Vorsicht in einen synchronisierten Ordner: Gleichzeitige Änderungen werden abgewiesen, nicht zusammengeführt.',
  importTitle: 'Aus CSV importieren', importHelp: 'Importiert nur eine Datei, die Sie wählen. OpenVault liest nie von sich aus andere Passwortmanager oder Browserprofile. Prüfen Sie die Datei zuerst; geschrieben wird erst beim Import.',
  importFile: 'CSV-Datei', importFormat: 'Format', formatNote: 'Spaltennamen nach den öffentlichen Exportformaten, nicht mit allen Versionen geprüft.',
  importFolder: 'In Ordner', importFolderHint: 'Optional', skipDupes: 'Bereits vorhandene Einträge überspringen (gleicher Titel, Benutzername und Website)',
  importWarn: 'Die CSV-Datei enthält Ihre Passwörter im Klartext. Löschen Sie sie nach dem Import sicher.', checkFile: 'Datei prüfen', importNow: '{n} Einträge importieren', 'importNow.one': '1 Eintrag importieren',
  importReady: '{f}: {n} Einträge ({l} Anmeldungen, {o} Notizen, {x} mit TOTP), {d} Duplikate übersprungen, {p} Zeilen mit Problemen',
  importDone: '{n} Einträge importiert', deleteCsvHint: 'Löschen Sie jetzt die CSV-Datei im Klartext.', filePlaceholder: 'Pfad der Datei', newFilePlaceholder: 'Pfad einer neuen Datei',
  'fmt.auto': 'Automatisch erkennen', 'fmt.generic': 'Allgemeines CSV', 'fmt.bitwarden': 'Bitwarden-CSV', 'fmt.keepassxc': 'KeePassXC-CSV', 'fmt.keepass2': 'KeePass-2-CSV',
  'imp.csv_row_unreadable': 'Zeile nicht lesbar', 'imp.unsupported_type': 'Eintragsart nicht unterstützt', 'imp.no_title': 'Kein Titel, keine Adresse, kein Benutzername', 'imp.totp_skipped': 'TOTP-Wert ungültig; ohne TOTP importiert',
  'imp.required': 'Pflichtwert fehlt', 'imp.too_long': 'Wert zu lang', 'imp.control_chars': 'Enthält Steuerzeichen', 'imp.too_many_urls': 'Zu viele Adressen', 'imp.too_many_tags': 'Zu viele Tags',
  'imp.totp_invalid': 'TOTP-Wert ungültig',
  backupTitle: 'Verschlüsselte Sicherung', backupHelp: 'Schreibt eine Kopie des Tresors im gleichen verschlüsselten Format, geschützt mit demselben Master-Passwort. Bestehende Dateien werden nie überschrieben.',
  backupFile: 'Sicherungsdatei', writeBackup: 'Sicherung schreiben', backupDone: 'Sicherung geschrieben: {p} ({n} Einträge)', backupDoneTitle: 'Sicherung geschrieben',
  csvTitle: 'CSV-Export im Klartext', csvWarn: 'Die CSV-Datei enthält alle Passwörter, Notizen und TOTP-Geheimnisse im Klartext. Wer die Datei lesen kann, kann sie verwenden. Löschen Sie sie so bald wie möglich.',
  csvFile: 'CSV-Datei', exportCsv: 'Klartext exportieren', csvConfirm: 'Ich verstehe, dass diese Datei nicht geschützt ist', csvDone: 'Klartext-Export geschrieben: {p} ({n} Einträge)', csvDoneTitle: 'Klartext-Datei geschrieben',
  'err.invalid': 'Ungültiger Wert für {field}', 'err.required': '{field} ist erforderlich', 'err.not_found': 'Nicht gefunden', 'err.io': 'Dateifehler: {path}', 'err.locked': 'Der Tresor ist gesperrt',
  'err.unknown_command': 'Unbekannter Befehl', 'err.kdf_out_of_bounds': 'Parameter der Schlüsselableitung ausserhalb des zulässigen Bereichs (Speicher 8–1024 MiB, Durchgänge 1–20, Spuren 1–8)',
  'err.kdf_weak': 'Diese Parameter der Schlüsselableitung sind schwach. Bestätigen Sie, um sie zu verwenden.', 'err.kdf_failed': 'Schlüsselableitung fehlgeschlagen', 'err.not_a_vault': 'Diese Datei ist kein OpenVault-Tresor',
  'err.damaged': 'Die Tresordatei ist beschädigt oder wurde verändert ({reason}). Es wurde nichts geändert. Die vorherige Version liegt möglicherweise in der .bak-Datei daneben.',
  'err.unsupported_version': 'Die Formatversion {version} des Tresors wird nicht unterstützt. Die Datei ist neuer oder beschädigt.', 'err.unsupported_algorithm': 'Der Tresor verwendet ein unbekanntes Verfahren. Die Datei ist neuer oder beschädigt.',
  'err.wrong_password_or_damaged': 'Falsches Master-Passwort, oder die Tresordatei ist beschädigt.', 'err.wrong_password': 'Das aktuelle Master-Passwort ist nicht korrekt',
  'err.out_of_range': '{field}: {min} bis {max}', 'err.other_vault': 'Die Datei gehört zu einem anderen Tresor', 'err.encode': 'Der Tresor konnte nicht kodiert werden', 'err.too_long': '{field}: höchstens {max} Zeichen',
  'err.control_chars': '{field} enthält Steuerzeichen', 'err.too_many_tags': 'Höchstens {max} Tags', 'err.too_many_urls': 'Höchstens {max} Adressen', 'err.totp_invalid': 'Kein gültiges TOTP-Geheimnis: {reason}',
  'err.not_a_file': 'Keine Datei', 'err.too_large': 'Die Datei ist grösser als {max} MiB', 'err.crash_simulated': 'Simulierter Absturz (Test)', 'err.verify_failed': 'Die geschriebene Datei liess sich nicht prüfen; es wurde nichts ersetzt',
  'err.file_exists': 'Die Datei existiert bereits. Wählen Sie einen neuen Dateinamen.', 'err.nothing_to_copy': 'Das Feld ist leer', 'err.clipboard_unavailable': 'Die Zwischenablage ist nicht verfügbar',
  'err.vault_exists': 'An diesem Pfad gibt es bereits einen Tresor', 'err.no_vault': 'An diesem Pfad gibt es keinen Tresor', 'err.changed_on_disk': 'Die Tresordatei wurde von einem anderen Programm geändert. Es wurde nichts geschrieben. Sperren und entsperren Sie, um die aktuelle Datei zu laden.',
  'err.folder_exists': 'Ein Ordner mit diesem Namen existiert', 'err.no_totp': 'Dieser Eintrag hat kein TOTP-Geheimnis', 'err.not_absolute': 'Kein absoluter Pfad: {path}', 'err.confirm_required': 'Bestätigen Sie zuerst den Klartext-Export',
  'err.csv_not_utf8': 'Die Datei ist kein UTF-8-Text', 'err.csv_unreadable': 'Die Datei ist als CSV nicht lesbar', 'err.csv_no_columns': 'Keine Spalte für Titel, Benutzername oder Passwort gefunden (Spalten: {columns})',
  'err.too_many_rows': 'Mehr als {max} Zeilen', 'err.gen_length': 'Länge {min} bis {max}', 'err.gen_no_charset': 'Wählen Sie mindestens eine Zeichengruppe', 'err.gen_failed': 'Mit diesen Einstellungen liess sich kein Passwort erzeugen',
  'err.gen_words': '{min} bis {max} Wörter', 'err.unreachable': 'Der OpenVault-Dienst ist nicht erreichbar', 'err.desktop_only': 'Nur in der Desktop-App verfügbar',
  'reason.payload': 'Prüfung des Inhalts fehlgeschlagen', 'reason.content': 'Inhalt nicht lesbar', 'reason.content_format': 'unbekanntes Inhaltsformat', 'reason.truncated': 'Datei zu kurz',
  'reason.header': 'Kopfdaten beschädigt', 'reason.kdf_params': 'Parameter der Schlüsselableitung ausserhalb des Bereichs', 'reason.hotp_not_supported': 'zählerbasiertes HOTP wird nicht unterstützt, nur TOTP',
  'reason.secret_missing': 'kein Geheimnis', 'reason.secret_not_base32': 'das Geheimnis ist nicht Base32', 'reason.secret_too_short': 'das Geheimnis ist kürzer als 80 Bit', 'reason.secret_too_long': 'das Geheimnis ist zu lang',
  'reason.digits': 'Stellen müssen 6 bis 8 sein', 'reason.period': 'Periode muss 1 bis 300 s sein', 'reason.algorithm': 'Verfahren muss SHA1, SHA256 oder SHA512 sein', 'reason.encoding': 'fehlerhafte %-Kodierung',
  'reason.not_totp': 'keine otpauth://totp-Adresse', 'reason.label': 'Aussteller oder Konto ungültig', 'reason.too_long': 'zu lang',
};

export const dicts = { en, de };
export type Lang = keyof typeof dicts;

export function initialLang(): Lang {
  const saved = localStorage.getItem('openvault.lang');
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
    if (typeof x === 'number') v[k] = k === 'version' ? x : fmtNumber(x, locale);
    else if (typeof x === 'string') v[k] = x;
  }
  if (typeof e.params?.field === 'string') {
    const f = `field.${e.params.field}` as Key;
    v.field = f in en ? translate(lang, f) : e.params.field;
  }
  if (typeof e.params?.reason === 'string') {
    const r = `reason.${e.params.reason}` as Key;
    v.reason = r in en ? translate(lang, r) : e.params.reason;
  }
  return translate(lang, key, v);
}

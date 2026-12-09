import { createContext, useContext } from 'react';

const en = {
  library: 'Library', all: 'All applications', installed: 'Installed', updates: 'Updates', categories: 'Categories',
  ecosystem: 'Ecosystem', history: 'History', settings: 'Settings',
  'cat.system': 'System', 'cat.security': 'Security', 'cat.engineering': 'Engineering', 'cat.network': 'Network',
  'cat.professional': 'Professional', 'cat.gaming': 'Gaming', 'cat.ai': 'AI', 'cat.automotive': 'Automotive & 3D printing',
  'cat.infrastructure': 'Infrastructure',
  search: 'Search applications', refresh: 'Refresh', updateAll: 'Update all ({n})',
  name: 'Name', category: 'Category', version: 'Version', available: 'Available', size: 'Size', status: 'Status',
  'state.update': 'Update {v}', 'state.installed': 'Installed', 'state.available': 'Not installed', 'state.unavailable': 'No build for this system', 'state.otherChannel': 'Experimental only',
  install: 'Install', update: 'Update', launch: 'Start', uninstall: 'Uninstall', rollback: 'Previous version', reinstall: 'Reinstall',
  installVersion: 'Install this version', overview: 'Overview', versions: 'Versions', integrity: 'Integrity', releaseNotes: 'Release notes',
  licence: 'Licence', homepage: 'Website', channel: 'Channel', stable: 'Stable', experimental: 'Experimental', published: 'Published',
  installedAt: 'Installed on', kept: 'Kept for rollback', none: 'none',
  noSelection: 'Select an application', noSelectionHint: 'Details, versions and integrity information appear here.',
  emptyCatalog: 'The catalogue is empty', emptyCatalogHint: 'No application has a signed release in this catalogue yet.',
  noMatch: 'No application matches', noMatchHint: 'Change the search or choose another list.',
  catalogOk: 'Catalogue verified', sequence: 'sequence {n}', validUntil: 'valid until {d}', keys: 'signing keys',
  catalogError: 'Catalogue not usable', expiresSoon: 'Catalogue expires in {n} days',
  sha256: 'SHA-256', artifact: 'Package', signedBy: 'Signed by', verifyNote: 'OpenHub installs a package only after the catalogue signature and the SHA-256 of the download match. Installers (MSI, EXE) are downloaded and verified but never started automatically.',
  'confirm.uninstall.title': 'Uninstall {name}?', 'confirm.uninstall.body': '{name} {v} and all kept versions are removed from {path}. Your own documents are not touched.',
  'confirm.rollback.title': 'Go back to {name} {v}?', 'confirm.rollback.body': 'The current version {cur} stays on disk and can be restored the same way.',
  'confirm.downgrade.title': 'Install the older version {v}?', 'confirm.downgrade.body': '{name} {cur} is installed. Older versions can have known bugs and security issues.',
  cancel: 'Cancel', confirm: 'Confirm',
  done: '{name} {v} installed', doneInstaller: 'Installer for {name} downloaded and verified', doneInstallerBody: 'Saved to {path}. Start it yourself to continue.',
  removed: '{name} uninstalled', rolledBack: '{name} now runs {v}', started: '{name} started', failed: 'Action failed',
  refreshed: 'Catalogue refreshed', downloading: 'Downloading {name}', verifying: 'Installing {name}',
  'h.at': 'Time', 'h.action': 'Action', 'h.app': 'Application', 'h.result': 'Result', ok: 'OK', error: 'Error',
  'a.install': 'Install', 'a.update': 'Update', 'a.reinstall': 'Reinstall', 'a.downgrade': 'Downgrade', 'a.rollback': 'Rollback', 'a.uninstall': 'Uninstall', 'a.download': 'Download',
  emptyHistory: 'Nothing installed yet',
  language: 'Language', theme: 'Theme', 'theme.system': 'Follow system', 'theme.light': 'Light', 'theme.dark': 'Dark',
  sources: 'Catalogue sources', trusted: 'Trusted signing keys', platform: 'Platform', dataFolder: 'Data folder',
  channelHint: 'Experimental releases are signed like stable ones but less tested.',
  sourcesHint: 'Changed only through config.json; every source must be signed by a trusted key.',
  setupTitle: 'Connect a catalogue', setupLead: 'OpenHub installs only from a catalogue signed with a key you trust. This build has no key built in.',
  source: 'Catalogue (https:// address or local file)', publicKey: 'Public key (JSON from openhub keygen)', loadFile: 'Load file…', save: 'Save and verify',
  ecoLead: 'Development state of all projects, read from the registry in OpenSuite. Only applications with a signed release can be installed.',
  stage: 'Stage', phase: 'Phase', stack: 'Technology', repository: 'Repository', repoPlanned: 'not created yet', nameCheck: 'Name check', seed: 'Existing code', next: 'Next milestone',
  projects: '{n} projects', notInCatalog: 'not in the catalogue yet', inCatalog: 'in the catalogue',
  orphans: 'Installed but no longer in the catalogue: {list}',
  stop: 'Stop', cancelled: 'Download stopped', checksum: 'Checksum', catSeq: 'Catalogue', status2: 'Verification', verifiedAt: 'Verified on',
  verifiedOk: 'verified', notInCatalog2: 'no longer in the catalogue', noRecord: 'no record (installed before 0.2)', notInstalled: 'not installed', noBuild: 'no package for this system',
  threshold: 'Required signatures', thresholdHint: 'How many different trusted keys must sign a catalogue.', keepInstallers: 'Kept installers per application',
  keepHint: 'Older verified MSI and EXE files beyond this number are deleted.', addKey: 'Add key…', removeKey: 'Remove', keyAdded: 'Key {id} added', keyRemoved: 'Key {id} removed',
  'confirm.removeKey.title': 'Remove key {id}?', 'confirm.removeKey.body': 'Catalogues signed only with this key are rejected from now on.', moreKey: 'Add another key', settingsSaved: 'Settings saved', scale: 'Interface size', scaleHint: 'Applies on top of the display scaling of the operating system.',
} as const;

export type Key = keyof typeof en;

const de: Record<Key, string> = {
  library: 'Bibliothek', all: 'Alle Programme', installed: 'Installiert', updates: 'Updates', categories: 'Bereiche',
  ecosystem: 'Ökosystem', history: 'Verlauf', settings: 'Einstellungen',
  'cat.system': 'System', 'cat.security': 'Sicherheit', 'cat.engineering': 'Engineering', 'cat.network': 'Netzwerk',
  'cat.professional': 'Profi-Anwendungen', 'cat.gaming': 'Gaming', 'cat.ai': 'KI', 'cat.automotive': 'Fahrzeuge & 3D-Druck',
  'cat.infrastructure': 'Infrastruktur',
  search: 'Programme suchen', refresh: 'Aktualisieren', updateAll: 'Alle aktualisieren ({n})',
  name: 'Name', category: 'Bereich', version: 'Version', available: 'Verfügbar', size: 'Grösse', status: 'Status',
  'state.update': 'Update {v}', 'state.installed': 'Installiert', 'state.available': 'Nicht installiert', 'state.unavailable': 'Kein Paket für dieses System', 'state.otherChannel': 'Nur experimentell',
  install: 'Installieren', update: 'Aktualisieren', launch: 'Starten', uninstall: 'Deinstallieren', rollback: 'Vorherige Version', reinstall: 'Neu installieren',
  installVersion: 'Diese Version installieren', overview: 'Übersicht', versions: 'Versionen', integrity: 'Prüfung', releaseNotes: 'Änderungen',
  licence: 'Lizenz', homepage: 'Webseite', channel: 'Kanal', stable: 'Stabil', experimental: 'Experimentell', published: 'Veröffentlicht',
  installedAt: 'Installiert am', kept: 'Für Rückkehr behalten', none: 'keine',
  noSelection: 'Programm auswählen', noSelectionHint: 'Hier erscheinen Details, Versionen und Prüfinformationen.',
  emptyCatalog: 'Der Katalog ist leer', emptyCatalogHint: 'In diesem Katalog hat noch kein Programm eine signierte Version.',
  noMatch: 'Kein Programm gefunden', noMatchHint: 'Suche ändern oder eine andere Liste wählen.',
  catalogOk: 'Katalog geprüft', sequence: 'Stand {n}', validUntil: 'gültig bis {d}', keys: 'Signaturschlüssel',
  catalogError: 'Katalog nicht verwendbar', expiresSoon: 'Katalog läuft in {n} Tagen ab',
  sha256: 'SHA-256', artifact: 'Paket', signedBy: 'Signiert von', verifyNote: 'OpenHub installiert ein Paket erst, wenn die Signatur des Katalogs und der SHA-256 des Downloads stimmen. Installer (MSI, EXE) werden heruntergeladen und geprüft, aber nie selbst gestartet.',
  'confirm.uninstall.title': '{name} deinstallieren?', 'confirm.uninstall.body': '{name} {v} und alle behaltenen Versionen werden aus {path} entfernt. Eigene Dokumente bleiben unberührt.',
  'confirm.rollback.title': 'Zurück zu {name} {v}?', 'confirm.rollback.body': 'Die aktuelle Version {cur} bleibt gespeichert und lässt sich genauso zurückholen.',
  'confirm.downgrade.title': 'Ältere Version {v} installieren?', 'confirm.downgrade.body': '{name} {cur} ist installiert. Ältere Versionen können bekannte Fehler und Sicherheitslücken haben.',
  cancel: 'Abbrechen', confirm: 'Bestätigen',
  done: '{name} {v} installiert', doneInstaller: 'Installer für {name} geladen und geprüft', doneInstallerBody: 'Gespeichert unter {path}. Zum Fortfahren selbst starten.',
  removed: '{name} deinstalliert', rolledBack: '{name} läuft jetzt mit {v}', started: '{name} gestartet', failed: 'Aktion fehlgeschlagen',
  refreshed: 'Katalog aktualisiert', downloading: '{name} wird geladen', verifying: '{name} wird installiert',
  'h.at': 'Zeit', 'h.action': 'Aktion', 'h.app': 'Programm', 'h.result': 'Ergebnis', ok: 'OK', error: 'Fehler',
  'a.install': 'Installiert', 'a.update': 'Aktualisiert', 'a.reinstall': 'Neu installiert', 'a.downgrade': 'Ältere Version', 'a.rollback': 'Zurückgesetzt', 'a.uninstall': 'Deinstalliert', 'a.download': 'Heruntergeladen',
  emptyHistory: 'Noch nichts installiert',
  language: 'Sprache', theme: 'Darstellung', 'theme.system': 'Wie System', 'theme.light': 'Hell', 'theme.dark': 'Dunkel',
  sources: 'Katalogquellen', trusted: 'Vertrauenswürdige Schlüssel', platform: 'Plattform', dataFolder: 'Datenordner',
  channelHint: 'Experimentelle Versionen sind gleich signiert wie stabile, aber weniger getestet.',
  sourcesHint: 'Nur in config.json änderbar; jede Quelle muss mit einem vertrauenswürdigen Schlüssel signiert sein.',
  setupTitle: 'Katalog verbinden', setupLead: 'OpenHub installiert nur aus einem Katalog, der mit einem Schlüssel signiert ist, dem Sie vertrauen. In diesem Build ist kein Schlüssel hinterlegt.',
  source: 'Katalog (https://-Adresse oder lokale Datei)', publicKey: 'Öffentlicher Schlüssel (JSON von openhub keygen)', loadFile: 'Datei laden…', save: 'Speichern und prüfen',
  ecoLead: 'Entwicklungsstand aller Projekte aus dem Register in OpenSuite. Installieren lassen sich nur Programme mit signierter Version.',
  stage: 'Stand', phase: 'Phase', stack: 'Technik', repository: 'Repository', repoPlanned: 'noch nicht angelegt', nameCheck: 'Namensprüfung', seed: 'Vorhandener Code', next: 'Nächster Meilenstein',
  projects: '{n} Projekte', notInCatalog: 'noch nicht im Katalog', inCatalog: 'im Katalog',
  orphans: 'Installiert, aber nicht mehr im Katalog: {list}',
  stop: 'Stoppen', cancelled: 'Download gestoppt', checksum: 'Prüfsumme', catSeq: 'Katalogstand', status2: 'Prüfung', verifiedAt: 'Geprüft am',
  verifiedOk: 'geprüft', notInCatalog2: 'nicht mehr im Katalog', noRecord: 'keine Angaben (vor 0.2 installiert)', notInstalled: 'nicht installiert', noBuild: 'kein Paket für dieses System',
  threshold: 'Benötigte Signaturen', thresholdHint: 'Wie viele verschiedene vertrauenswürdige Schlüssel einen Katalog signieren müssen.', keepInstallers: 'Behaltene Installer pro Programm',
  keepHint: 'Ältere geprüfte MSI- und EXE-Dateien über dieser Anzahl werden gelöscht.', addKey: 'Schlüssel hinzufügen…', removeKey: 'Entfernen', keyAdded: 'Schlüssel {id} hinzugefügt', keyRemoved: 'Schlüssel {id} entfernt',
  'confirm.removeKey.title': 'Schlüssel {id} entfernen?', 'confirm.removeKey.body': 'Kataloge, die nur mit diesem Schlüssel signiert sind, werden ab sofort abgelehnt.', moreKey: 'Weiteren Schlüssel hinzufügen', settingsSaved: 'Einstellungen gespeichert', scale: 'Grösse der Oberfläche', scaleHint: 'Gilt zusätzlich zur Anzeigeskalierung des Betriebssystems.',
};

export type Lang = 'de' | 'en';
export const dicts: Record<Lang, Record<Key, string>> = { en, de };
export const locales: Record<Lang, string> = { de: 'de-CH', en: 'en-GB' };

export function translate(lang: Lang, key: Key, vars: Record<string, string | number> = {}): string {
  return dicts[lang][key].replace(/\{(\w+)\}/g, (_, k) => String(vars[k] ?? `{${k}}`));
}

export const LangCtx = createContext<Lang>('en');

export function useT() {
  const lang = useContext(LangCtx);
  return Object.assign((key: Key, vars?: Record<string, string | number>) => translate(lang, key, vars), { lang, locale: locales[lang] });
}

export function initialLang(): Lang {
  const saved = localStorage.getItem('openhub.lang');
  if (saved === 'de' || saved === 'en') return saved;
  return navigator.language.toLowerCase().startsWith('de') ? 'de' : 'en';
}

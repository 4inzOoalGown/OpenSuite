const en = {
  refresh: 'Refresh', exportReport: 'Export report', format: 'Report format', 'fmt.json': 'JSON', 'fmt.text': 'Text', 'fmt.html': 'HTML', settings: 'Settings',
  drives: 'Physical drives', volumes: 'Volumes', noDrives: 'No physical drives reported', disksUnavailable: 'Physical drives unavailable',
  'tab.overview': 'Overview', 'tab.health': 'Health', 'tab.info': 'Device information', 'tab.history': 'History',
  summary: 'Summary', model: 'Model', vendor: 'Vendor', serial: 'Serial number', firmware: 'Firmware', bus: 'Bus', capacity: 'Capacity', mediaType: 'Type',
  ssd: 'SSD (no seek penalty)', hdd: 'HDD (rotating)', removable: 'Removable', readOnly: 'Read-only', yes: 'Yes', no: 'No',
  temperature: 'Temperature', warningTemp: 'Warning limit', criticalTemp: 'Critical limit',
  partitionMap: 'Partition map', unallocated: 'Unallocated', wholeDisk: 'File system on the whole disk', noPartitions: 'No partitions', number: 'No.', offset: 'Offset', size: 'Size', type: 'Type',
  fileSystem: 'File system', mount: 'Mounted at', used: 'Used', free: 'Free', label: 'Name', partitionsOf: '{n} partitions · {free} unallocated',
  metric: 'Value', value: 'Reading', note: 'Note', powerOnHours: 'Power-on hours', powerCycles: 'Power cycles', nvmeLog: 'NVMe SMART/Health log',
  criticalWarning: 'Critical warning', availableSpare: 'Available spare', spareThreshold: 'Available spare threshold', percentageUsed: 'Percentage used (endurance estimate)', percentageUsedShort: 'Percentage used',
  mediaErrors: 'Media and data integrity errors', dataRead: 'Data read', dataWritten: 'Data written', unsafeShutdowns: 'Unsafe shutdowns', errorLogEntries: 'Error log entries', none: 'None',
  smartAttributes: 'SMART attributes', attribute: 'Attribute', id: 'ID', currentVal: 'Current', worst: 'Worst', threshold: 'Threshold', raw: 'Raw value', status: 'Status', prefail: 'pre-failure',
  'smart.ok': 'OK', 'smart.failing': 'At or below threshold', 'smart.failedBefore': 'Was at or below threshold', 'smart.unknown': 'No threshold',
  hours: '{n} h', bytesExact: '{n} bytes', basicHealth: 'Health values', basicHealthNote: 'Values as the device reports them. OpenDisk shows no computed health score.',
  smartUnavailable: 'No SMART attribute table',
  deviceName: 'Device', sectorSize: 'Logical sector size', partitionStyle: 'Partition table', 'style.gpt': 'GPT', 'style.mbr': 'MBR', 'style.raw': 'None (raw)', 'style.none': 'None',
  mounts: 'Mounted file systems', partitions: 'Partitions', platform: 'Platform',
  noHistory: 'No history for this drive yet', noHistoryHint: 'Every refresh records temperature, power-on hours and other counters. They are kept for the last 500 refreshes.',
  snapshots: '{n} refreshes recorded', when: 'Time', tempTrend: 'Temperature', pohTrend: 'Power-on hours',
  volumesTitle: 'Volume capacity', mountPoint: 'Mount point', device: 'Device', total: 'Total', usage: 'Usage', flags: 'Flags', noVolumes: 'No volumes listed', volumesFixture: 'Fixture data: only the volumes in the fixture are listed.',
  source: 'Source', thisComputer: 'This computer', fixture: 'Fixture: {path}', lastRefresh: 'Last refresh {t}', driveCount: '{n} drives', historyFailed: 'History not saved',
  language: 'Language', theme: 'Theme', 'theme.system': 'Follow system', 'theme.light': 'Light', 'theme.dark': 'Dark', scale: 'Interface size',
  failed: 'Action failed', saved: 'Report saved', downloaded: 'Report downloaded', unavailable: 'Unavailable', readOnlyNote: 'OpenDisk only reads. It does not change partitions, file systems or settings.',
  'reason.not_reported': 'Not reported by the device or operating system', 'reason.not_mounted': 'Not mounted', 'reason.no_sensor': 'No temperature sensor exposed',
  'reason.needs_root': 'Not readable on Linux without root rights', 'reason.needs_admin': 'Access denied; needs administrator rights', 'reason.not_nvme': 'Not an NVMe device',
  'reason.not_ata': 'NVMe drives have no SMART attribute table; see the NVMe health log',
  'reason.write_handle': 'Windows returns ATA SMART data only to a disk handle with write access; OpenDisk opens disks without write access',
  'reason.unsupported': 'Not supported by the device or driver', 'reason.os_error': 'Query failed', 'reason.invalid_data': 'The device returned data that could not be read',
  'reason.platform': 'Not read on this platform',
  'cw.spare': 'Available spare below threshold', 'cw.temperature': 'Temperature outside limits', 'cw.reliability': 'Reliability degraded', 'cw.readOnly': 'Media in read-only mode',
  'cw.backup': 'Volatile memory backup failed', 'cw.pmr': 'Persistent memory region read-only',
  'ptype.efi': 'EFI system partition', 'ptype.msr': 'Microsoft reserved', 'ptype.basic': 'Basic data', 'ptype.recovery': 'Recovery', 'ptype.ldm-metadata': 'LDM metadata', 'ptype.ldm-data': 'LDM data',
  'ptype.spaces': 'Storage Spaces', 'ptype.linux': 'Linux file system', 'ptype.linux-swap': 'Linux swap', 'ptype.linux-lvm': 'Linux LVM', 'ptype.linux-raid': 'Linux RAID', 'ptype.linux-root': 'Linux root',
  'ptype.linux-home': 'Linux home', 'ptype.bios-boot': 'BIOS boot', 'ptype.apfs': 'APFS', 'ptype.hfs': 'HFS+', 'ptype.extended': 'Extended', 'ptype.gpt-protective': 'GPT protective',
  'ptype.ntfs-exfat': 'NTFS / exFAT', 'ptype.fat32': 'FAT32', 'ptype.fat16': 'FAT16', 'ptype.fat12': 'FAT12', 'ptype.other': 'Other',
  'fmt.csv': 'CSV', diagnostics: 'Diagnostics', 'view.health': 'Health overview', 'view.temps': 'Temperatures', 'view.partitions': 'All partitions',
  healthNote: 'Values as the drives and the operating system report them, with where each was read. OpenDisk shows no computed health score.',
  drive: 'Drive', reportedStatus: 'Reported status', wear: 'Wear (percentage used)', wearShort: 'Wear', spare: 'Spare', uncorrected: 'Uncorrected errors', attention: 'Attention',
  'att.bad': 'Problem reported', 'att.warn': 'Check', 'att.ok': 'No problem reported', 'att.unknown': 'No status reported',
  'status.passed': 'Passed (drive self-assessment)', 'status.failed': 'Failed (drive self-assessment)', 'status.healthy': 'Healthy (Windows)', 'status.warning': 'Warning (Windows)',
  'status.unhealthy': 'Unhealthy (Windows)', 'status.unknown': 'Unknown (Windows)',
  sourcesTitle: 'Sources read', location: 'Location', result: 'Result', readFrom: 'Read from',
  'origin.sysfs': 'Linux sysfs', 'origin.nvme_class': '/sys/class/nvme', 'origin.hwmon': 'hwmon sensor', 'origin.udev': 'udev database', 'origin.smartctl': 'smartctl',
  'origin.nvme_log': 'NVMe health log', 'origin.ata_smart': 'ATA SMART data', 'origin.ioctl_storage': 'Storage query (IOCTL)', 'origin.ioctl_temperature': 'Temperature query (IOCTL)',
  'origin.ioctl_layout': 'Partition layout (IOCTL)', 'origin.wmi_physical_disk': 'WMI MSFT_PhysicalDisk', 'origin.wmi_reliability': 'WMI reliability counters',
  maxTemp: 'Highest reported temperature', sensor: 'Sensor', sensors: 'Temperature sensors', driveTemp: 'Drive temperature', noSensors: 'No temperature sensor reported',
  errorCounters: 'Error counters', readTotal: 'Read errors total', readCorrected: 'Read errors corrected', readUncorrected: 'Read errors uncorrected',
  writeTotal: 'Write errors total', writeCorrected: 'Write errors corrected', writeUncorrected: 'Write errors uncorrected', loggedErrors: "Errors in the drive's error log",
  kernelIoErrors: 'I/O errors counted by the kernel since boot', warnTempTime: 'Time above warning temperature', critTempTime: 'Time above critical temperature', minutes: '{n} min',
  deviceState: 'Kernel device state', filter: 'Filter', noMatch: 'Nothing matches the filter', typeId: 'Type ID', openHealth: 'Open health details',
  selectDrive: 'Select a drive to see where its values were read.', sensorCount: '{n} sensors', partCount: '{n} partitions', healthCount: '{n} drives',
  na: 'n/a', resultRead: 'read', attrCount: '{n} attributes', 'col.temp': 'Temp.', 'col.poh': 'Hours', 'col.media': 'Media err.', 'col.unc': 'Uncorr.', 'col.wear': 'Wear', 'col.spare': 'Spare', 'col.max': 'Highest',
  'reason.not_installed': 'smartctl is not installed', 'reason.standby': 'Drive in standby; not woken up', 'reason.timeout': 'No answer in time',
  'bus.virtual': 'Virtual', 'bus.spaces': 'Storage Spaces', 'bus.file-backed-virtual': 'File-backed virtual', 'bus.virtio': 'VirtIO', 'bus.nvme': 'NVMe',
} as const;

export type Key = keyof typeof en;

const de: Record<Key, string> = {
  refresh: 'Aktualisieren', exportReport: 'Bericht exportieren', format: 'Berichtsformat', 'fmt.json': 'JSON', 'fmt.text': 'Text', 'fmt.html': 'HTML', settings: 'Einstellungen',
  drives: 'Physische Laufwerke', volumes: 'Volumes', noDrives: 'Keine physischen Laufwerke gemeldet', disksUnavailable: 'Physische Laufwerke nicht verfügbar',
  'tab.overview': 'Übersicht', 'tab.health': 'Zustand', 'tab.info': 'Geräteinformationen', 'tab.history': 'Verlauf',
  summary: 'Zusammenfassung', model: 'Modell', vendor: 'Hersteller', serial: 'Seriennummer', firmware: 'Firmware', bus: 'Bus', capacity: 'Kapazität', mediaType: 'Typ',
  ssd: 'SSD (keine Suchzeit)', hdd: 'HDD (rotierend)', removable: 'Wechselmedium', readOnly: 'Schreibgeschützt', yes: 'Ja', no: 'Nein',
  temperature: 'Temperatur', warningTemp: 'Warngrenze', criticalTemp: 'Kritische Grenze',
  partitionMap: 'Partitionsübersicht', unallocated: 'Nicht zugeordnet', wholeDisk: 'Dateisystem auf dem ganzen Datenträger', noPartitions: 'Keine Partitionen', number: 'Nr.', offset: 'Beginn', size: 'Grösse', type: 'Typ',
  fileSystem: 'Dateisystem', mount: 'Eingehängt unter', used: 'Belegt', free: 'Frei', label: 'Name', partitionsOf: '{n} Partitionen · {free} nicht zugeordnet',
  metric: 'Wert', value: 'Messwert', note: 'Hinweis', powerOnHours: 'Betriebsstunden', powerCycles: 'Einschaltvorgänge', nvmeLog: 'NVMe-SMART/Health-Protokoll',
  criticalWarning: 'Kritische Warnung', availableSpare: 'Verfügbare Reserve', spareThreshold: 'Schwelle der Reserve', percentageUsed: 'Verbrauchte Lebensdauer (Schätzung)', percentageUsedShort: 'Verbrauchte Lebensdauer',
  mediaErrors: 'Medien- und Datenintegritätsfehler', dataRead: 'Gelesene Daten', dataWritten: 'Geschriebene Daten', unsafeShutdowns: 'Unsichere Abschaltungen', errorLogEntries: 'Einträge im Fehlerprotokoll', none: 'Keine',
  smartAttributes: 'SMART-Attribute', attribute: 'Attribut', id: 'ID', currentVal: 'Aktuell', worst: 'Schlechtester', threshold: 'Schwelle', raw: 'Rohwert', status: 'Status', prefail: 'Vorausfall',
  'smart.ok': 'OK', 'smart.failing': 'Auf oder unter der Schwelle', 'smart.failedBefore': 'War auf oder unter der Schwelle', 'smart.unknown': 'Keine Schwelle',
  hours: '{n} h', bytesExact: '{n} Byte', basicHealth: 'Zustandswerte', basicHealthNote: 'Werte so, wie das Gerät sie meldet. OpenDisk zeigt keinen berechneten Gesundheitswert.',
  smartUnavailable: 'Keine SMART-Attributtabelle',
  deviceName: 'Gerät', sectorSize: 'Logische Sektorgrösse', partitionStyle: 'Partitionstabelle', 'style.gpt': 'GPT', 'style.mbr': 'MBR', 'style.raw': 'Keine (roh)', 'style.none': 'Keine',
  mounts: 'Eingehängte Dateisysteme', partitions: 'Partitionen', platform: 'Plattform',
  noHistory: 'Noch kein Verlauf für dieses Laufwerk', noHistoryHint: 'Jede Aktualisierung speichert Temperatur, Betriebsstunden und weitere Zähler. Aufbewahrt werden die letzten 500 Aktualisierungen.',
  snapshots: '{n} Aktualisierungen gespeichert', when: 'Zeitpunkt', tempTrend: 'Temperatur', pohTrend: 'Betriebsstunden',
  volumesTitle: 'Belegung der Volumes', mountPoint: 'Einhängepunkt', device: 'Gerät', total: 'Gesamt', usage: 'Belegung', flags: 'Merkmale', noVolumes: 'Keine Volumes aufgeführt', volumesFixture: 'Testdaten: Aufgeführt sind nur die Volumes der Testdaten.',
  source: 'Quelle', thisComputer: 'Dieser Computer', fixture: 'Testdaten: {path}', lastRefresh: 'Zuletzt aktualisiert {t}', driveCount: '{n} Laufwerke', historyFailed: 'Verlauf nicht gespeichert',
  language: 'Sprache', theme: 'Darstellung', 'theme.system': 'Wie System', 'theme.light': 'Hell', 'theme.dark': 'Dunkel', scale: 'Grösse der Oberfläche',
  failed: 'Aktion fehlgeschlagen', saved: 'Bericht gespeichert', downloaded: 'Bericht heruntergeladen', unavailable: 'Nicht verfügbar', readOnlyNote: 'OpenDisk liest nur. Partitionen, Dateisysteme und Einstellungen werden nicht verändert.',
  'reason.not_reported': 'Vom Gerät oder Betriebssystem nicht gemeldet', 'reason.not_mounted': 'Nicht eingehängt', 'reason.no_sensor': 'Kein Temperatursensor verfügbar',
  'reason.needs_root': 'Unter Linux ohne Root-Rechte nicht lesbar', 'reason.needs_admin': 'Zugriff verweigert; Administratorrechte nötig', 'reason.not_nvme': 'Kein NVMe-Gerät',
  'reason.not_ata': 'NVMe-Laufwerke haben keine SMART-Attributtabelle; siehe NVMe-Health-Protokoll',
  'reason.write_handle': 'Windows liefert ATA-SMART-Daten nur an einen Zugriff mit Schreibrecht; OpenDisk öffnet Datenträger ohne Schreibrecht',
  'reason.unsupported': 'Vom Gerät oder Treiber nicht unterstützt', 'reason.os_error': 'Abfrage fehlgeschlagen', 'reason.invalid_data': 'Das Gerät lieferte unlesbare Daten',
  'reason.platform': 'Auf dieser Plattform nicht gelesen',
  'cw.spare': 'Reserve unter der Schwelle', 'cw.temperature': 'Temperatur ausserhalb der Grenzen', 'cw.reliability': 'Zuverlässigkeit eingeschränkt', 'cw.readOnly': 'Medium nur lesbar',
  'cw.backup': 'Sicherung des flüchtigen Speichers fehlgeschlagen', 'cw.pmr': 'Persistenter Speicherbereich nur lesbar',
  'ptype.efi': 'EFI-Systempartition', 'ptype.msr': 'Microsoft-reserviert', 'ptype.basic': 'Basisdaten', 'ptype.recovery': 'Wiederherstellung', 'ptype.ldm-metadata': 'LDM-Metadaten', 'ptype.ldm-data': 'LDM-Daten',
  'ptype.spaces': 'Speicherplätze', 'ptype.linux': 'Linux-Dateisystem', 'ptype.linux-swap': 'Linux-Auslagerung', 'ptype.linux-lvm': 'Linux-LVM', 'ptype.linux-raid': 'Linux-RAID', 'ptype.linux-root': 'Linux-Root',
  'ptype.linux-home': 'Linux-Home', 'ptype.bios-boot': 'BIOS-Boot', 'ptype.apfs': 'APFS', 'ptype.hfs': 'HFS+', 'ptype.extended': 'Erweitert', 'ptype.gpt-protective': 'GPT-Schutz',
  'ptype.ntfs-exfat': 'NTFS / exFAT', 'ptype.fat32': 'FAT32', 'ptype.fat16': 'FAT16', 'ptype.fat12': 'FAT12', 'ptype.other': 'Andere',
  'fmt.csv': 'CSV', diagnostics: 'Diagnose', 'view.health': 'Zustandsübersicht', 'view.temps': 'Temperaturen', 'view.partitions': 'Alle Partitionen',
  healthNote: 'Werte so, wie Laufwerke und Betriebssystem sie melden, jeweils mit Herkunft. OpenDisk zeigt keinen berechneten Gesundheitswert.',
  drive: 'Laufwerk', reportedStatus: 'Gemeldeter Status', wear: 'Abnutzung (verbrauchte Lebensdauer)', wearShort: 'Abnutzung', spare: 'Reserve', uncorrected: 'Nicht korrigierte Fehler', attention: 'Hinweis',
  'att.bad': 'Problem gemeldet', 'att.warn': 'Prüfen', 'att.ok': 'Kein Problem gemeldet', 'att.unknown': 'Kein Status gemeldet',
  'status.passed': 'Bestanden (Selbstbewertung des Laufwerks)', 'status.failed': 'Nicht bestanden (Selbstbewertung des Laufwerks)', 'status.healthy': 'Fehlerfrei (Windows)', 'status.warning': 'Warnung (Windows)',
  'status.unhealthy': 'Fehlerhaft (Windows)', 'status.unknown': 'Unbekannt (Windows)',
  sourcesTitle: 'Gelesene Quellen', location: 'Ort', result: 'Ergebnis', readFrom: 'Gelesen aus',
  'origin.sysfs': 'Linux-sysfs', 'origin.nvme_class': '/sys/class/nvme', 'origin.hwmon': 'hwmon-Sensor', 'origin.udev': 'udev-Datenbank', 'origin.smartctl': 'smartctl',
  'origin.nvme_log': 'NVMe-Health-Protokoll', 'origin.ata_smart': 'ATA-SMART-Daten', 'origin.ioctl_storage': 'Speicherabfrage (IOCTL)', 'origin.ioctl_temperature': 'Temperaturabfrage (IOCTL)',
  'origin.ioctl_layout': 'Partitionslayout (IOCTL)', 'origin.wmi_physical_disk': 'WMI MSFT_PhysicalDisk', 'origin.wmi_reliability': 'WMI-Zuverlässigkeitszähler',
  maxTemp: 'Höchste gemeldete Temperatur', sensor: 'Sensor', sensors: 'Temperatursensoren', driveTemp: 'Laufwerkstemperatur', noSensors: 'Kein Temperatursensor gemeldet',
  errorCounters: 'Fehlerzähler', readTotal: 'Lesefehler gesamt', readCorrected: 'Korrigierte Lesefehler', readUncorrected: 'Nicht korrigierte Lesefehler',
  writeTotal: 'Schreibfehler gesamt', writeCorrected: 'Korrigierte Schreibfehler', writeUncorrected: 'Nicht korrigierte Schreibfehler', loggedErrors: 'Fehler im Fehlerprotokoll des Laufwerks',
  kernelIoErrors: 'Vom Kernel seit dem Start gezählte E/A-Fehler', warnTempTime: 'Zeit über der Warntemperatur', critTempTime: 'Zeit über der kritischen Temperatur', minutes: '{n} min',
  deviceState: 'Gerätezustand im Kernel', filter: 'Filtern', noMatch: 'Nichts entspricht dem Filter', typeId: 'Typ-ID', openHealth: 'Zustandsdetails öffnen',
  selectDrive: 'Laufwerk wählen, um die Herkunft der Werte zu sehen.', sensorCount: '{n} Sensoren', partCount: '{n} Partitionen', healthCount: '{n} Laufwerke',
  na: 'n. v.', resultRead: 'gelesen', attrCount: '{n} Attribute', 'col.temp': 'Temp.', 'col.poh': 'Std.', 'col.media': 'Medienf.', 'col.unc': 'Unkorr.', 'col.wear': 'Abnutz.', 'col.spare': 'Reserve', 'col.max': 'Höchstwert',
  'reason.not_installed': 'smartctl ist nicht installiert', 'reason.standby': 'Laufwerk im Ruhezustand; nicht geweckt', 'reason.timeout': 'Keine Antwort in der vorgesehenen Zeit',
  'bus.virtual': 'Virtuell', 'bus.spaces': 'Speicherplätze', 'bus.file-backed-virtual': 'Dateibasiert virtuell', 'bus.virtio': 'VirtIO', 'bus.nvme': 'NVMe',
};

export const smartNamesDe: Record<number, string> = {
  1: 'Lesefehlerrate', 2: 'Durchsatzleistung', 3: 'Anlaufzeit', 4: 'Start-/Stopp-Zähler', 5: 'Neu zugewiesene Sektoren', 7: 'Suchfehlerrate', 8: 'Suchzeitleistung',
  9: 'Betriebsstunden', 10: 'Anlaufwiederholungen', 11: 'Kalibrierungswiederholungen', 12: 'Einschaltvorgänge', 170: 'Verfügbarer Reservebereich', 171: 'Programmierfehler',
  172: 'Löschfehler', 173: 'Verschleissausgleich', 174: 'Unerwartete Stromausfälle', 177: 'Verschleissspanne', 179: 'Benutzte Reserveblöcke', 180: 'Unbenutzte Reserveblöcke',
  181: 'Programmierfehler gesamt', 182: 'Löschfehler gesamt', 183: 'Defekte Blöcke zur Laufzeit', 184: 'End-zu-End-Fehler', 187: 'Gemeldete nicht korrigierbare Fehler',
  188: 'Befehlszeitüberschreitungen', 189: 'Schreibvorgänge mit zu hoher Kopfhöhe', 190: 'Temperatur Luftstrom', 191: 'Erschütterungsfehlerrate', 192: 'Notparkvorgänge',
  193: 'Ladezyklen', 194: 'Temperatur', 195: 'Per ECC korrigierte Fehler', 196: 'Neuzuweisungsereignisse', 197: 'Schwebende Sektoren', 198: 'Offline nicht korrigierbare Sektoren',
  199: 'UltraDMA-CRC-Fehler', 200: 'Schreibfehlerrate', 231: 'Verbleibende SSD-Lebensdauer', 232: 'Verbleibende Ausdauer', 233: 'Verschleissanzeige', 235: 'Zustand der Stromausfallsicherung',
  240: 'Flugstunden der Köpfe', 241: 'Geschriebene LBAs gesamt', 242: 'Gelesene LBAs gesamt',
};

export const dicts = { en, de };
export type Lang = keyof typeof dicts;

export function translate(lang: Lang, k: Key, v?: Record<string, string | number>): string {
  let s: string = dicts[lang][k] ?? en[k] ?? k;
  if (v) for (const [a, b] of Object.entries(v)) s = s.replaceAll(`{${a}}`, String(b));
  return s;
}

export function has(k: string): k is Key {
  return k in en;
}

export const initialLang = (): Lang => {
  const saved = localStorage.getItem('opendisk.lang');
  if (saved === 'de' || saved === 'en') return saved;
  return navigator.language.toLowerCase().startsWith('de') ? 'de' : 'en';
};

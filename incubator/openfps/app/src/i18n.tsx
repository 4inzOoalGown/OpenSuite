import type { ApiError } from './api';
import { fmtNumber, type Locale } from './model';

const en = {
  navigation: 'Navigation', 'nav.capture': 'Capture', 'nav.results': 'Results', 'nav.setup': 'Setup',
  'view.monitor': 'Live monitor', 'view.history': 'Performance history', 'view.compare': 'Compare runs', 'view.sources': 'Frame sources', 'view.overlay': 'Overlay',
  'source.presentmon': 'PresentMon', 'source.mangohud': 'MangoHud log', 'source.synthetic': 'Synthetic (test)',
  'source.presentmon_csv': 'PresentMon CSV', 'source.mangohud_csv': 'MangoHud CSV', frameSource: 'Frame source',
  startCapture: 'Start capture', stopCapture: 'Stop capture', record: 'Record', stopRecord: 'Stop recording', cancelRecord: 'Cancel', importFile: 'Import', export: 'Export', settings: 'Settings',
  overlayShow: 'Show overlay', overlayHide: 'Hide overlay', details: 'Details', search: 'Search', searchPlaceholder: 'Search name, application, notes', close: 'Close', cancel: 'Cancel', save: 'Save', browse: 'Browse…',
  'status.idle': 'No capture', 'status.running': 'Capturing', 'status.error': 'Capture stopped', 'status.waiting': 'Waiting to record', 'status.recording': 'Recording', 'status.saving': 'Saving',
  liveTitle: 'Live frame times', liveSub: '{s} · {a}', liveSubIdle: 'Start a frame source to see frame times. CPU, memory, GPU and temperatures are read from this computer.',
  'metric.fps': 'FPS', 'metric.frametime': 'Frame time', 'metric.low1': '1 % low (10 s)', 'metric.cpu': 'CPU load', 'metric.gpu_util': 'GPU load', 'metric.vram': 'VRAM', 'metric.ram': 'RAM',
  'metric.cpu_temp': 'CPU temperature', 'metric.gpu_temp': 'GPU temperature', 'metric.graph': 'Frame time graph', 'metric.frames': 'Frames',
  'col.metric': 'Metric', 'col.value': 'Value', 'col.source': 'Source', 'col.name': 'Name', 'col.app': 'Application', 'col.started': 'Started', 'col.duration': 'Duration',
  'col.frames': 'Frames', 'col.avg': 'Avg FPS', 'col.low1': '1 % low', 'col.low01': '0.1 % low', 'col.stutters': 'Stutters', 'col.status': 'Status', 'col.diff': 'Difference',
  unavailable: 'unavailable', unavailableReason: 'Unavailable: {r}', noFrames: 'no frames', fromSource: 'from {s}', cores: 'CPU cores ({n})', noCores: 'Per-core load is not available.',
  thisComputer: 'this computer', 'src.sysinfo': 'sysinfo', sensor: 'Sensor {s}',
  telSources: 'Telemetry sources', recordTitle: 'Benchmark recording', recName: 'Name', recNamePh: 'e.g. 1440p high, driver 551', timed: 'Stop after', seconds: 's', delay: 'Delay before start', recHint: 'F9 starts and stops recording while OpenFPS has the keyboard focus. Use a delay to switch to the game first.',
  recNeedsCapture: 'Start a frame source first.', recElapsed: '{t} · {n} frames', recWaiting: 'Starts in {s} s', lastSaved: 'Saved: {n} ({f} frames)', openSession: 'Open',
  'reason.duration': 'stopped after the set time', 'reason.stopped': 'stopped', 'reason.source_error': 'the frame source stopped',
  graphTitle: 'Frame time (ms)', graphEmpty: 'No frames yet', renderInfo: 'Graph: {n} frames in {ms} ms',
  historyEmpty: 'No sessions yet', historyHint: 'Record a benchmark or import a PresentMon CSV or MangoHud log.', noMatch: 'No session matches the search or filter',
  sessionsN: '{n} sessions', 'sessionsN.one': '1 session', allSources: 'All sources', filterSource: 'Filter by source', selectSession: 'Select a session to see its statistics, telemetry and system.',
  synthetic: 'Synthetic', syntheticNote: 'Synthetic data from the test source, not a measurement.', sampled: 'Sampled', sampledNote: 'MangoHud rows are samples (log_interval), not every frame. The low values are based on these samples.',
  framerate: 'Frame rate', frametimes: 'Frame times (ms)', telemetry: 'Telemetry (average / maximum)', system: 'System', notes: 'Notes', notesPh: 'Settings, driver, scene…', warnings: 'Notes on the data',
  'stat.avg_fps': 'Average FPS', 'stat.low1_fps': '1 % low', 'stat.low01_fps': '0.1 % low', 'stat.ft_avg': 'Average', 'stat.ft_min': 'Minimum', 'stat.ft_p50': 'P50', 'stat.ft_p90': 'P90',
  'stat.ft_p95': 'P95', 'stat.ft_p99': 'P99', 'stat.ft_p999': 'P99.9', 'stat.ft_max': 'Maximum', 'stat.ft_stddev': 'Standard deviation', 'stat.stutters': 'Stutters', 'stat.frames': 'Frames', 'stat.dropped': 'Not displayed',
  'def.avg_fps': 'Frames × 1000 / sum of frame times', 'def.low1_fps': '1000 / 99th percentile frame time (nearest rank)', 'def.low01_fps': '1000 / 99.9th percentile frame time (nearest rank)',
  'def.stutters': 'Frames longer than {f} × the median of up to {w} preceding frames', 'def.dropped': 'Frames PresentMon reports as not displayed',
  'tel.cpu': 'CPU load (%)', 'tel.gpu_util': 'GPU load (%)', 'tel.ram': 'RAM used (GiB)', 'tel.vram': 'VRAM used (GiB)', 'tel.cpu_temp': 'CPU temperature (°C)', 'tel.gpu_temp': 'GPU temperature (°C)',
  'sys.os': 'Operating system', 'sys.cpu': 'Processor', 'sys.cores': 'Logical cores', 'sys.ram': 'Memory', 'sys.gpus': 'Graphics', 'sys.driver': 'Driver', 'sys.origin': 'Recorded from',
  'origin.system': 'this computer', 'origin.mangohud': 'the MangoHud log', 'origin.synthetic': 'the synthetic sampler', noSystem: 'This session has no system information (PresentMon CSV files do not contain it).',
  'warn.sampled': 'Rows are samples, not every frame', 'warn.source_stopped': 'The frame source stopped during the recording', 'warn.bad_rows': '{n} rows could not be read', 'warn.other_processes': '{n} other processes in the file were not imported',
  rename: 'Rename', renameTitle: 'Rename session', delete: 'Delete', deleteTitle: 'Delete {n}?', deleteBody: 'The session with all frame times and telemetry is removed from the database.', deleted: '{n} deleted',
  compareWith: 'Compare', setA: 'Use as run A', setB: 'Use as run B', exportSession: 'Export…', saved: 'Saved', renamed: 'Renamed',
  compareTitle: 'Compare two runs', runA: 'Run A', runB: 'Run B', pickRun: 'Choose a run', compareEmpty: 'Choose two sessions to compare.', compareNeedTwo: 'At least two sessions are needed for a comparison.',
  better: 'better', curveTitle: 'Frame time percentiles (ms)', overlayGraphs: 'Frame time of both runs (ms)', exportReport: 'Export report…', swap: 'Swap',
  sourcesTitle: 'Frame sources', sourcesSub: 'OpenFPS reads frame times only from documented outputs of tools you install and start yourself. Nothing is injected into games.',
  'pm.title': 'PresentMon (Windows)', 'pm.desc': 'Intel PresentMon (MIT licence) records Present() events through Event Tracing for Windows. Install it yourself from its official release page; OpenFPS never downloads or installs it.',
  'pm.program': 'PresentMon program', 'pm.process': 'Process name (recommended)', 'pm.processPh': 'e.g. game.exe', 'pm.extra': 'Additional arguments', 'pm.command': 'Command that is started',
  'pm.notWindows': 'PresentMon and ETW exist on Windows only. On this system import PresentMon CSV files recorded on Windows.',
  'pm.access': 'Access to ETW', 'pm.accessOk': 'Allowed: {why}', 'pm.accessNo': 'Not allowed for this account', 'pm.accessUnknown': 'Could not be determined',
  'pm.elevated': 'OpenFPS runs as administrator', 'pm.group': 'member of "Performance Log Users"',
  'pm.accessHelp': 'PresentMon needs administrator rights or membership in the local group "Performance Log Users"; otherwise it stops with "access denied". OpenFPS never asks for elevation by itself. To use PresentMon without administrator rights, add your account to the group (Computer Management › Local Users and Groups › Groups › Performance Log Users, or "net localgroup \"Performance Log Users\" %USERNAME% /add" in an administrator prompt), then sign out and in again. Alternatively start OpenFPS as administrator yourself.',
  'pm.noProcess': 'Without a process name the first application that presents frames is used; OpenFPS ignores its own windows, dwm.exe and explorer.exe.',
  'mh.title': 'MangoHud log (Linux)', 'mh.desc': 'MangoHud writes a CSV log per run when logging is on. OpenFPS follows the newest log in the folder while you play. Enable MangoHud and its logging yourself, e.g. MANGOHUD=1 MANGOHUD_CONFIG=output_folder=<folder>,autostart_log=1 %command% in the launch options.',
  'mh.folder': 'MangoHud output folder', 'mh.latest': 'Newest log', 'mh.none': 'No log in this folder yet', 'mh.notLinux': 'MangoHud is a Linux tool. On this system you can still import MangoHud CSV files.',
  'mh.sampled': 'MangoHud logs at log_interval (default 0, as fast as its logger runs). Rows may repeat or skip frames; OpenFPS flags such logs as sampled.',
  'syn.title': 'Synthetic test source', 'syn.desc': 'Generates frame times in software for automated tests. Its sessions are marked synthetic and are never measurements.', 'syn.off': 'Only available when OpenFPS is started with OPENFPS_SYNTHETIC=1.',
  configured: 'Configured', notConfigured: 'Not configured', missingFile: 'File not found', missingFolder: 'Folder not found', ready: 'Ready', windowsOnly: 'Windows only', linuxOnly: 'Linux only', testOnly: 'Tests only',
  sourcesSaved: 'Frame source settings saved', overlayTitle: 'Overlay', overlaySub: 'A separate always-on-top, click-through, transparent window that you place yourself. It is never drawn inside the game.',
  'ov.metrics': 'Shown values', 'ov.position': 'Position', 'ov.offsetX': 'Horizontal distance (px)', 'ov.offsetY': 'Vertical distance (px)', 'ov.opacity': 'Background opacity', 'ov.font': 'Font size (px)',
  'corner.top-left': 'Top left', 'corner.top-right': 'Top right', 'corner.bottom-left': 'Bottom left', 'corner.bottom-right': 'Bottom right', 'corner.custom': 'Where I moved it',
  'ov.preview': 'Preview with live values', 'ov.window': 'Overlay window', 'ov.open': 'Shown', 'ov.closed': 'Not shown', 'ov.clickThrough': 'Click-through', 'ov.onTop': 'Always on top',
  'ov.move': 'Move…', 'ov.lock': 'Keep this position', 'ov.moveHint': 'Drag the overlay with the mouse, then choose "Keep this position".', 'ov.drag': 'Drag to move',
  'ov.desktopOnly': 'The overlay window exists only in the desktop app. The preview shows how it looks.', 'ov.fullscreen': 'Exclusive full-screen games cover all other windows; use borderless or windowed mode to see the overlay.',
  'ov.saved': 'Overlay settings saved', yes: 'yes', no: 'no', na: 'n/a',
  importTitle: 'Import a capture', importPath: 'PresentMon CSV or MangoHud log', importPh: 'Path to a .csv file', preview: 'Check file', importAs: 'Session name', importProcess: 'Process',
  importBtn: 'Import', imported: 'Imported {n}', formatPm: 'PresentMon {v} CSV, frame time column {c}', formatMh: 'MangoHud log of {a}', previewStats: '{n} frames · {f} FPS average · 1 % low {l}',
  exportTitle: 'Export', exportCompareTitle: 'Export comparison', exportDir: 'Folder', exportDirPh: 'Folder for the files', exportFormats: 'Files', exportLang: 'Report language',
  'fmt.csv': 'Frame times (CSV)', 'fmt.telemetry': 'Telemetry (CSV)', 'fmt.json': 'Session (JSON)', 'fmt.md': 'Report (Markdown)', 'fmt.html': 'Report (HTML)',
  exported: '{n} files written', exportBtn: 'Export',
  'lang.en': 'English', 'lang.de': 'Deutsch (Schweiz)', language: 'Language', theme: 'Theme', 'theme.system': 'System', 'theme.light': 'Light', 'theme.dark': 'Dark',
  dataFolder: 'Data folder', database: 'Database', version: 'Version', about: 'About',
  sbSessions: '{n} sessions', 'sbSessions.one': '1 session', sbFps: '{f} FPS', sbData: 'Data: {p}', sbSynthetic: 'Synthetic source enabled',
  failed: 'Failed', captureStarted: 'Capture started', captureStopped: 'Capture stopped', recordingSaved: 'Recording saved', recordingCancelled: 'Recording cancelled', nothingRecorded: 'No frames were recorded',
  resizeNav: 'Resize navigation', resizeDetails: 'Resize details',
  'err.invalid': 'Invalid value for {field}: {message}', 'err.required': '{field} is required', 'err.not_found': 'Not found: {key}', 'err.io': 'File error: {message}', 'err.db': 'Database error: {message}',
  'err.not_file': 'Not a file: {path}', 'err.too_large': 'The file is larger than 512 MiB', 'err.format': 'The file is neither a PresentMon CSV nor a MangoHud log',
  'err.empty': 'The file contains no frames', 'err.mangohud_summary': 'This is a MangoHud summary file; import the frame log of the same run instead',
  'err.presentmon.not_set': 'Choose the PresentMon program you installed under Frame sources', 'err.presentmon.missing': 'PresentMon was not found: {path}',
  'err.presentmon.start': 'PresentMon could not be started: {message}', 'err.presentmon.denied': 'PresentMon has no access to ETW (access denied). See Frame sources for how to allow it.',
  'err.presentmon.session': 'Another PresentMon session is running: {message}', 'err.presentmon.exited': 'PresentMon stopped: {message}',
  'err.mangohud.folder': 'The MangoHud log folder does not exist. Set it under "Frame sources". {path}', 'err.synthetic.off': 'The synthetic source exists for tests only',
  'err.busy': 'Already running', 'err.no_capture': 'Start a frame source first', 'err.not_recording': 'No recording is running', 'err.not_dir': 'Not a folder: {path}',
  'err.unknown_command': 'Unknown command', 'err.unreachable': 'The OpenFPS service is not reachable', 'err.desktop_only': 'Only available in the desktop app', 'err.overlay_closed': 'The overlay is not shown',
  'field.name': 'Name', 'field.notes': 'Notes', 'field.path': 'Path', 'field.dir': 'Folder', 'field.formats': 'Files', 'field.duration': 'Duration', 'field.delay': 'Delay', 'field.ids': 'Sessions', 'field.id': 'Session',
  'field.overlay.opacity': 'Opacity', 'field.overlay.font_size': 'Font size', 'field.overlay.offset_x': 'Horizontal distance', 'field.overlay.offset_y': 'Vertical distance', 'field.overlay.corner': 'Position',
  'field.overlay.metrics': 'Shown values', 'field.record.duration_s': 'Duration', 'field.record.delay_s': 'Delay', 'field.process': 'Process', 'field.source': 'Source',
};

export type Key = keyof typeof en;

const de: Record<Key, string> = {
  navigation: 'Navigation', 'nav.capture': 'Erfassung', 'nav.results': 'Ergebnisse', 'nav.setup': 'Einrichtung',
  'view.monitor': 'Live-Anzeige', 'view.history': 'Leistungsverlauf', 'view.compare': 'Läufe vergleichen', 'view.sources': 'Frame-Quellen', 'view.overlay': 'Overlay',
  'source.presentmon': 'PresentMon', 'source.mangohud': 'MangoHud-Log', 'source.synthetic': 'Synthetisch (Test)',
  'source.presentmon_csv': 'PresentMon-CSV', 'source.mangohud_csv': 'MangoHud-CSV', frameSource: 'Frame-Quelle',
  startCapture: 'Erfassung starten', stopCapture: 'Erfassung beenden', record: 'Aufzeichnen', stopRecord: 'Aufzeichnung beenden', cancelRecord: 'Abbrechen', importFile: 'Importieren', export: 'Exportieren', settings: 'Einstellungen',
  overlayShow: 'Overlay zeigen', overlayHide: 'Overlay ausblenden', details: 'Details', search: 'Suchen', searchPlaceholder: 'Name, Anwendung, Notizen suchen', close: 'Schliessen', cancel: 'Abbrechen', save: 'Speichern', browse: 'Durchsuchen…',
  'status.idle': 'Keine Erfassung', 'status.running': 'Erfassung läuft', 'status.error': 'Erfassung gestoppt', 'status.waiting': 'Wartet auf Aufzeichnung', 'status.recording': 'Aufzeichnung läuft', 'status.saving': 'Wird gespeichert',
  liveTitle: 'Frametimes live', liveSub: '{s} · {a}', liveSubIdle: 'Starten Sie eine Frame-Quelle, um Frametimes zu sehen. CPU, Speicher, GPU und Temperaturen werden von diesem Computer gelesen.',
  'metric.fps': 'FPS', 'metric.frametime': 'Frametime', 'metric.low1': '1 % Low (10 s)', 'metric.cpu': 'CPU-Last', 'metric.gpu_util': 'GPU-Last', 'metric.vram': 'VRAM', 'metric.ram': 'Arbeitsspeicher',
  'metric.cpu_temp': 'CPU-Temperatur', 'metric.gpu_temp': 'GPU-Temperatur', 'metric.graph': 'Frametime-Grafik', 'metric.frames': 'Frames',
  'col.metric': 'Messgrösse', 'col.value': 'Wert', 'col.source': 'Quelle', 'col.name': 'Name', 'col.app': 'Anwendung', 'col.started': 'Beginn', 'col.duration': 'Dauer',
  'col.frames': 'Frames', 'col.avg': 'FPS Mittel', 'col.low1': '1 % Low', 'col.low01': '0.1 % Low', 'col.stutters': 'Ruckler', 'col.status': 'Status', 'col.diff': 'Differenz',
  unavailable: 'nicht verfügbar', unavailableReason: 'Nicht verfügbar: {r}', noFrames: 'keine Frames', fromSource: 'aus {s}', cores: 'CPU-Kerne ({n})', noCores: 'Die Last pro Kern ist nicht verfügbar.',
  thisComputer: 'diesem Computer', 'src.sysinfo': 'sysinfo', sensor: 'Sensor {s}',
  telSources: 'Quellen der Systemwerte', recordTitle: 'Benchmark-Aufzeichnung', recName: 'Name', recNamePh: 'z. B. 1440p hoch, Treiber 551', timed: 'Stoppen nach', seconds: 's', delay: 'Verzögerung vor dem Start', recHint: 'F9 startet und beendet die Aufzeichnung, solange OpenFPS den Tastaturfokus hat. Mit einer Verzögerung können Sie zuerst ins Spiel wechseln.',
  recNeedsCapture: 'Starten Sie zuerst eine Frame-Quelle.', recElapsed: '{t} · {n} Frames', recWaiting: 'Beginnt in {s} s', lastSaved: 'Gespeichert: {n} ({f} Frames)', openSession: 'Öffnen',
  'reason.duration': 'nach der eingestellten Zeit beendet', 'reason.stopped': 'beendet', 'reason.source_error': 'die Frame-Quelle wurde beendet',
  graphTitle: 'Frametime (ms)', graphEmpty: 'Noch keine Frames', renderInfo: 'Grafik: {n} Frames in {ms} ms',
  historyEmpty: 'Noch keine Aufzeichnungen', historyHint: 'Zeichnen Sie einen Benchmark auf oder importieren Sie eine PresentMon-CSV oder ein MangoHud-Log.', noMatch: 'Keine Aufzeichnung passt zur Suche oder zum Filter',
  sessionsN: '{n} Aufzeichnungen', 'sessionsN.one': '1 Aufzeichnung', allSources: 'Alle Quellen', filterSource: 'Nach Quelle filtern', selectSession: 'Wählen Sie eine Aufzeichnung, um Statistik, Systemwerte und System zu sehen.',
  synthetic: 'Synthetisch', syntheticNote: 'Synthetische Daten aus der Testquelle, keine Messung.', sampled: 'Stichproben', sampledNote: 'MangoHud-Zeilen sind Stichproben (log_interval), nicht jeder Frame. Die Low-Werte beruhen auf diesen Stichproben.',
  framerate: 'Bildrate', frametimes: 'Frametimes (ms)', telemetry: 'Systemwerte (Mittel / Maximum)', system: 'System', notes: 'Notizen', notesPh: 'Einstellungen, Treiber, Szene…', warnings: 'Hinweise zu den Daten',
  'stat.avg_fps': 'FPS Mittel', 'stat.low1_fps': '1 % Low', 'stat.low01_fps': '0.1 % Low', 'stat.ft_avg': 'Mittel', 'stat.ft_min': 'Minimum', 'stat.ft_p50': 'P50', 'stat.ft_p90': 'P90',
  'stat.ft_p95': 'P95', 'stat.ft_p99': 'P99', 'stat.ft_p999': 'P99.9', 'stat.ft_max': 'Maximum', 'stat.ft_stddev': 'Standardabweichung', 'stat.stutters': 'Ruckler', 'stat.frames': 'Frames', 'stat.dropped': 'Nicht angezeigt',
  'def.avg_fps': 'Frames × 1000 / Summe der Frametimes', 'def.low1_fps': '1000 / 99. Perzentil der Frametimes (Nearest Rank)', 'def.low01_fps': '1000 / 99.9. Perzentil der Frametimes (Nearest Rank)',
  'def.stutters': 'Frames, die länger sind als {f} × Median der bis zu {w} vorangehenden Frames', 'def.dropped': 'Frames, die laut PresentMon nicht angezeigt wurden',
  'tel.cpu': 'CPU-Last (%)', 'tel.gpu_util': 'GPU-Last (%)', 'tel.ram': 'Arbeitsspeicher belegt (GiB)', 'tel.vram': 'VRAM belegt (GiB)', 'tel.cpu_temp': 'CPU-Temperatur (°C)', 'tel.gpu_temp': 'GPU-Temperatur (°C)',
  'sys.os': 'Betriebssystem', 'sys.cpu': 'Prozessor', 'sys.cores': 'Logische Kerne', 'sys.ram': 'Arbeitsspeicher', 'sys.gpus': 'Grafik', 'sys.driver': 'Treiber', 'sys.origin': 'Erfasst von',
  'origin.system': 'diesem Computer', 'origin.mangohud': 'dem MangoHud-Log', 'origin.synthetic': 'dem synthetischen Sampler', noSystem: 'Diese Aufzeichnung enthält keine Systemangaben (PresentMon-CSV-Dateien enthalten keine).',
  'warn.sampled': 'Zeilen sind Stichproben, nicht jeder Frame', 'warn.source_stopped': 'Die Frame-Quelle wurde während der Aufzeichnung beendet', 'warn.bad_rows': '{n} Zeilen waren nicht lesbar', 'warn.other_processes': '{n} weitere Prozesse der Datei wurden nicht importiert',
  rename: 'Umbenennen', renameTitle: 'Aufzeichnung umbenennen', delete: 'Löschen', deleteTitle: '{n} löschen?', deleteBody: 'Die Aufzeichnung wird mit allen Frametimes und Systemwerten aus der Datenbank entfernt.', deleted: '{n} gelöscht',
  compareWith: 'Vergleichen', setA: 'Als Lauf A verwenden', setB: 'Als Lauf B verwenden', exportSession: 'Exportieren…', saved: 'Gespeichert', renamed: 'Umbenannt',
  compareTitle: 'Zwei Läufe vergleichen', runA: 'Lauf A', runB: 'Lauf B', pickRun: 'Lauf wählen', compareEmpty: 'Wählen Sie zwei Aufzeichnungen zum Vergleichen.', compareNeedTwo: 'Für einen Vergleich braucht es mindestens zwei Aufzeichnungen.',
  better: 'besser', curveTitle: 'Frametime-Perzentile (ms)', overlayGraphs: 'Frametime beider Läufe (ms)', exportReport: 'Bericht exportieren…', swap: 'Tauschen',
  sourcesTitle: 'Frame-Quellen', sourcesSub: 'OpenFPS liest Frametimes nur aus dokumentierten Ausgaben von Werkzeugen, die Sie selbst installieren und starten. In Spiele wird nichts eingeschleust.',
  'pm.title': 'PresentMon (Windows)', 'pm.desc': 'Intel PresentMon (MIT-Lizenz) erfasst Present()-Ereignisse über Event Tracing for Windows. Installieren Sie es selbst von der offiziellen Release-Seite; OpenFPS lädt oder installiert es nie.',
  'pm.program': 'PresentMon-Programm', 'pm.process': 'Prozessname (empfohlen)', 'pm.processPh': 'z. B. game.exe', 'pm.extra': 'Weitere Argumente', 'pm.command': 'Gestarteter Befehl',
  'pm.notWindows': 'PresentMon und ETW gibt es nur unter Windows. Auf diesem System können Sie unter Windows erstellte PresentMon-CSV-Dateien importieren.',
  'pm.access': 'Zugriff auf ETW', 'pm.accessOk': 'Erlaubt: {why}', 'pm.accessNo': 'Für dieses Konto nicht erlaubt', 'pm.accessUnknown': 'Nicht feststellbar',
  'pm.elevated': 'OpenFPS läuft als Administrator', 'pm.group': 'Mitglied von «Leistungsprotokollbenutzer»',
  'pm.accessHelp': 'PresentMon braucht Administratorrechte oder die Mitgliedschaft in der lokalen Gruppe «Leistungsprotokollbenutzer» (Performance Log Users); sonst bricht es mit «access denied» ab. OpenFPS fordert nie selbst erhöhte Rechte an. Um PresentMon ohne Administratorrechte zu nutzen, fügen Sie Ihr Konto der Gruppe hinzu (Computerverwaltung › Lokale Benutzer und Gruppen › Gruppen › Leistungsprotokollbenutzer, oder «net localgroup \"Performance Log Users\" %USERNAME% /add» in einer Administrator-Eingabeaufforderung) und melden Sie sich danach ab und wieder an. Oder starten Sie OpenFPS selbst als Administrator.',
  'pm.noProcess': 'Ohne Prozessnamen wird die erste Anwendung verwendet, die Frames ausgibt; OpenFPS übergeht seine eigenen Fenster, dwm.exe und explorer.exe.',
  'mh.title': 'MangoHud-Log (Linux)', 'mh.desc': 'MangoHud schreibt bei eingeschaltetem Logging pro Lauf ein CSV-Log. OpenFPS folgt während des Spielens dem neusten Log im Ordner. Aktivieren Sie MangoHud und das Logging selbst, z. B. MANGOHUD=1 MANGOHUD_CONFIG=output_folder=<Ordner>,autostart_log=1 %command% in den Startoptionen.',
  'mh.folder': 'MangoHud-Ausgabeordner', 'mh.latest': 'Neustes Log', 'mh.none': 'Noch kein Log in diesem Ordner', 'mh.notLinux': 'MangoHud ist ein Linux-Werkzeug. Auf diesem System können Sie MangoHud-CSV-Dateien importieren.',
  'mh.sampled': 'MangoHud schreibt im Takt von log_interval (Standard 0, so schnell der Logger läuft). Zeilen können Frames wiederholen oder auslassen; OpenFPS kennzeichnet solche Logs als Stichproben.',
  'syn.title': 'Synthetische Testquelle', 'syn.desc': 'Erzeugt Frametimes in Software für automatische Tests. Ihre Aufzeichnungen sind als synthetisch gekennzeichnet und nie Messungen.', 'syn.off': 'Nur verfügbar, wenn OpenFPS mit OPENFPS_SYNTHETIC=1 gestartet wird.',
  configured: 'Eingerichtet', notConfigured: 'Nicht eingerichtet', missingFile: 'Datei nicht gefunden', missingFolder: 'Ordner nicht gefunden', ready: 'Bereit', windowsOnly: 'Nur Windows', linuxOnly: 'Nur Linux', testOnly: 'Nur Tests',
  sourcesSaved: 'Einstellungen der Frame-Quellen gespeichert', overlayTitle: 'Overlay', overlaySub: 'Ein separates, immer obenliegendes, durchklickbares, transparentes Fenster, das Sie selbst platzieren. Es wird nie im Spiel gezeichnet.',
  'ov.metrics': 'Angezeigte Werte', 'ov.position': 'Position', 'ov.offsetX': 'Horizontaler Abstand (px)', 'ov.offsetY': 'Vertikaler Abstand (px)', 'ov.opacity': 'Deckkraft des Hintergrunds', 'ov.font': 'Schriftgrösse (px)',
  'corner.top-left': 'Oben links', 'corner.top-right': 'Oben rechts', 'corner.bottom-left': 'Unten links', 'corner.bottom-right': 'Unten rechts', 'corner.custom': 'Wo ich es hingeschoben habe',
  'ov.preview': 'Vorschau mit Live-Werten', 'ov.window': 'Overlay-Fenster', 'ov.open': 'Angezeigt', 'ov.closed': 'Nicht angezeigt', 'ov.clickThrough': 'Durchklickbar', 'ov.onTop': 'Immer im Vordergrund',
  'ov.move': 'Verschieben…', 'ov.lock': 'Position übernehmen', 'ov.moveHint': 'Ziehen Sie das Overlay mit der Maus und wählen Sie dann «Position übernehmen».', 'ov.drag': 'Zum Verschieben ziehen',
  'ov.desktopOnly': 'Das Overlay-Fenster gibt es nur in der Desktop-App. Die Vorschau zeigt, wie es aussieht.', 'ov.fullscreen': 'Spiele im exklusiven Vollbild verdecken alle anderen Fenster; nutzen Sie randloses Fenster oder Fenstermodus, um das Overlay zu sehen.',
  'ov.saved': 'Overlay-Einstellungen gespeichert', yes: 'ja', no: 'nein', na: 'n. v.',
  importTitle: 'Aufnahme importieren', importPath: 'PresentMon-CSV oder MangoHud-Log', importPh: 'Pfad zu einer .csv-Datei', preview: 'Datei prüfen', importAs: 'Name der Aufzeichnung', importProcess: 'Prozess',
  importBtn: 'Importieren', imported: '{n} importiert', formatPm: 'PresentMon-{v}-CSV, Frametime-Spalte {c}', formatMh: 'MangoHud-Log von {a}', previewStats: '{n} Frames · {f} FPS Mittel · 1 % Low {l}',
  exportTitle: 'Exportieren', exportCompareTitle: 'Vergleich exportieren', exportDir: 'Ordner', exportDirPh: 'Ordner für die Dateien', exportFormats: 'Dateien', exportLang: 'Sprache des Berichts',
  'fmt.csv': 'Frametimes (CSV)', 'fmt.telemetry': 'Systemwerte (CSV)', 'fmt.json': 'Aufzeichnung (JSON)', 'fmt.md': 'Bericht (Markdown)', 'fmt.html': 'Bericht (HTML)',
  exported: '{n} Dateien geschrieben', exportBtn: 'Exportieren',
  'lang.en': 'English', 'lang.de': 'Deutsch (Schweiz)', language: 'Sprache', theme: 'Darstellung', 'theme.system': 'System', 'theme.light': 'Hell', 'theme.dark': 'Dunkel',
  dataFolder: 'Datenordner', database: 'Datenbank', version: 'Version', about: 'Über',
  sbSessions: '{n} Aufzeichnungen', 'sbSessions.one': '1 Aufzeichnung', sbFps: '{f} FPS', sbData: 'Daten: {p}', sbSynthetic: 'Synthetische Quelle aktiv',
  failed: 'Fehlgeschlagen', captureStarted: 'Erfassung gestartet', captureStopped: 'Erfassung beendet', recordingSaved: 'Aufzeichnung gespeichert', recordingCancelled: 'Aufzeichnung abgebrochen', nothingRecorded: 'Es wurden keine Frames aufgezeichnet',
  resizeNav: 'Navigation anpassen', resizeDetails: 'Details anpassen',
  'err.invalid': 'Ungültiger Wert für {field}: {message}', 'err.required': '{field} ist erforderlich', 'err.not_found': 'Nicht gefunden: {key}', 'err.io': 'Dateifehler: {message}', 'err.db': 'Datenbankfehler: {message}',
  'err.not_file': 'Keine Datei: {path}', 'err.too_large': 'Die Datei ist grösser als 512 MiB', 'err.format': 'Die Datei ist weder eine PresentMon-CSV noch ein MangoHud-Log',
  'err.empty': 'Die Datei enthält keine Frames', 'err.mangohud_summary': 'Das ist eine MangoHud-Zusammenfassung; importieren Sie stattdessen das Frame-Log desselben Laufs',
  'err.presentmon.not_set': 'Wählen Sie unter Frame-Quellen das installierte PresentMon-Programm', 'err.presentmon.missing': 'PresentMon wurde nicht gefunden: {path}',
  'err.presentmon.start': 'PresentMon liess sich nicht starten: {message}', 'err.presentmon.denied': 'PresentMon hat keinen Zugriff auf ETW (access denied). Unter Frame-Quellen steht, wie Sie ihn erlauben.',
  'err.presentmon.session': 'Eine andere PresentMon-Sitzung läuft: {message}', 'err.presentmon.exited': 'PresentMon wurde beendet: {message}',
  'err.mangohud.folder': 'Der MangoHud-Logordner existiert nicht. Ordner unter «Frame-Quellen» festlegen. {path}', 'err.synthetic.off': 'Die synthetische Quelle gibt es nur für Tests',
  'err.busy': 'Läuft bereits', 'err.no_capture': 'Starten Sie zuerst eine Frame-Quelle', 'err.not_recording': 'Es läuft keine Aufzeichnung', 'err.not_dir': 'Kein Ordner: {path}',
  'err.unknown_command': 'Unbekannter Befehl', 'err.unreachable': 'Der OpenFPS-Dienst ist nicht erreichbar', 'err.desktop_only': 'Nur in der Desktop-App verfügbar', 'err.overlay_closed': 'Das Overlay wird nicht angezeigt',
  'field.name': 'Name', 'field.notes': 'Notizen', 'field.path': 'Pfad', 'field.dir': 'Ordner', 'field.formats': 'Dateien', 'field.duration': 'Dauer', 'field.delay': 'Verzögerung', 'field.ids': 'Aufzeichnungen', 'field.id': 'Aufzeichnung',
  'field.overlay.opacity': 'Deckkraft', 'field.overlay.font_size': 'Schriftgrösse', 'field.overlay.offset_x': 'Horizontaler Abstand', 'field.overlay.offset_y': 'Vertikaler Abstand', 'field.overlay.corner': 'Position',
  'field.overlay.metrics': 'Angezeigte Werte', 'field.record.duration_s': 'Dauer', 'field.record.delay_s': 'Verzögerung', 'field.process': 'Prozess', 'field.source': 'Quelle',
};

export const dicts = { en, de };
export type Lang = keyof typeof dicts;
export type Tr = (k: Key, v?: Record<string, string | number>) => string;

export function initialLang(): Lang {
  const saved = localStorage.getItem('openfps.lang');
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
  const v: Record<string, string | number> = { message: e.message, path: '', key: '' };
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

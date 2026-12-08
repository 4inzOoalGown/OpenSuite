// Liste aller Module der Suite. Ein neues Modul = ein Eintrag hier + ein Ordner unter src/modules/.
import { lazy, type ComponentType, type LazyExoticComponent } from 'react';

export type Group = 'Planen & Bauen' | 'Dateien' | 'Technik' | 'Alltag' | '3D';
export interface SuiteModule {
  id: string;
  name: string;
  title: string;
  icon: string;
  group: Group;
  blurb: string;
  /** fertiges Modul: Komponente; geplantes Modul: Liste der vorgesehenen Funktionen */
  component?: LazyExoticComponent<ComponentType>;
  planned?: string[];
  note?: string;
  /** Farbton des Covers in der Bibliothek */
  hue: number;
  /** wichtigste Funktionen (fertige Programme) */
  features?: string[];
  /** eigenständiges Programm, das die Desktop-App mitliefert (programs/<id>) */
  external?: boolean;
  /** braucht die Desktop-App (im Browser nicht möglich) */
  desktopOnly?: boolean;
  /** einzelne Seite unter public/tools/ (läuft im Browser und in der Desktop-App) */
  page?: string;
}

export const GROUPS: Group[] = ['Dateien', 'Planen & Bauen', 'Technik', 'Alltag', '3D'];

export const MODULES: SuiteModule[] = [
  {
    id: 'convert', name: 'OpenConvert', title: 'Dateikonverter', icon: 'convert', group: 'Dateien',
    blurb: 'Bilder, Audio, Video, Dokumente, Daten, CAD und 3D-Modelle umwandeln.', hue: 24,
    features: ['Bilder (auch iPhone-HEIC), Audio, Video, Dokumente, Daten', 'PDF, Scans und Fotos von Plänen → DXF; DWG → PDF/DXF', '3D-Modelle für den 3D-Druck', 'Alles offline, nichts wird hochgeladen'],
    component: lazy(() => import('../modules/convert/ConvertModule')),
  },
  {
    id: 'filemanager', name: 'OpenFile', title: 'Dateimanager', icon: 'folder', group: 'Dateien',
    blurb: 'Schneller Dateimanager mit zwei Bereichen, Tabs, Vorschau, Suche, Speicheranalyse, Duplikaten und NAS-Zugriff.', hue: 32,
    features: ['Zwei Bereiche, Tabs, Favoriten, Tastatur', 'Vorschau für Bilder, PDF, Text, Audio, Video, 3D, ZIP', 'Speicherplatz, Duplikate, Vergleich, Prüfsummen', 'WebDAV, Netzlaufwerk und SFTP mit Fortschritt'],
    note: 'Im Browser eingeschränkt: freigegebene Ordner, ohne Papierkorb und Netzwerk.',
    component: lazy(() => import('../modules/filemanager/FileManagerModule')),
  },
  {
    id: 'folders', name: 'Ordner-Vorlagen', title: 'Ordner-Vorlagen', icon: 'folders', group: 'Dateien',
    blurb: 'Ordnerstruktur einmal als Vorlage schreiben, Projektnummer eingeben, fertiger Projektordner auf dem Stick.', hue: 38,
    features: ['Eigene Vorlagen mit Unterordnern', 'Platzhalter für Nummer, Name, Kunde, Jahr', 'Direkt auf dem USB-Stick oder dem PC', 'Im Browser als ZIP'],
    component: lazy(() => import('../modules/folders/FoldersModule')),
  },
  {
    id: 'checklist', name: 'Projekt-Checklisten', title: 'Projekt-Checklisten', icon: 'check', group: 'Dateien',
    blurb: 'Pro Projekt eine Liste, was erledigt und abgegeben werden muss. Eigene Vorlagen, Fälligkeiten, PDF.', hue: 100,
    features: ['Eigene Vorlagen (Neubau, Umbau, PV …)', 'Abhaken, entfällt, fällig bis, Notiz', 'Überfällige Punkte rot', 'Projektordner gleich mit anlegen'],
    component: lazy(() => import('../modules/checklist/ChecklistModule')),
  },
  {
    id: 'photos', name: 'Baustellenfotos', title: 'Baustellenfotos', icon: 'photos', group: 'Dateien', desktopOnly: true,
    blurb: 'Fotos in einem Ordner durchnummerieren, Datum in den Namen schreiben oder ins Bild stempeln, Fotobericht als PDF.', hue: 30,
    features: ['Nummerieren 1 bis n, nach Aufnahmezeit', 'Fotobericht (PDF) mit Bemerkungen', 'Datum ins Bild stempeln, iPhone-Fotos', 'Rückgängig nach dem Umbenennen'],
    component: lazy(() => import('../modules/photos/PhotosModule')),
  },
  {
    id: 'notes', name: 'Notizen', title: 'Notizen', icon: 'note', group: 'Alltag',
    blurb: 'Schnelle Notizen und Merklisten mit Abhaken, Suche und Farben. Gespeichert auf dem Stick.', hue: 48,
    features: ['Notizen und Checklisten', 'Diktieren (Desktop-App)', 'Suchen, anheften, Farben', 'Als Datei speichern'],
    component: lazy(() => import('../modules/notes/NotesModule')),
  },
  {
    id: 'net', name: 'Netzwerk', title: 'Netzwerk', icon: 'net', group: 'Technik', desktopOnly: true,
    blurb: 'Geräte im Netz finden (Wechselrichter, Kameras, NAS, ESPHome), Ping, Ports prüfen, Wake-on-LAN, Weg verfolgen.', hue: 175,
    features: ['Alle Geräte mit IP, Hersteller, Diensten', 'Weboberfläche direkt öffnen', 'Ping mit Verlauf, Port-Prüfung', 'Wake-on-LAN, Traceroute, DNS'],
    component: lazy(() => import('../modules/net/NetModule')),
  },
  {
    id: 'speech', name: 'Sprache zu Text', title: 'Sprache zu Text', icon: 'mic', group: 'Alltag', desktopOnly: true,
    blurb: 'Diktieren oder Aufnahmen (z. B. Sitzungen) in Text umwandeln und als Protokoll zusammenfassen. Offline auf dem PC.', hue: 330,
    features: ['Diktieren mit dem Mikrofon', 'Audio- und Videodateien beliebiger Länge', 'Protokoll mit Pendenzen (lokale KI)', 'Text, Untertitel (SRT), als Notiz'],
    component: lazy(() => import('../modules/speech/SpeechModule')),
  },
  {
    id: 'trainer', name: 'Prüfungstrainer', title: 'Prüfungstrainer', icon: 'learn', group: 'Alltag',
    blurb: 'In Überarbeitung: Prüfungsaufgaben adaptiv üben, Prüfung mit Zeit und Note simulieren, Fehleranalyse pro Thema. Mit eigener, privater Fragensammlung.', hue: 200,
    features: ['Schwache Themen kommen öfter', 'Prüfungssimulation mit Note', 'Fehleranalyse und Lernfortschritt', 'Fragensammlung bleibt privat'],
    component: lazy(() => import('../modules/trainer/TrainerModule')),
  },
  {
    id: 'qr', name: 'QR-Code-Generator', title: 'QR-Codes', icon: 'qr', group: 'Alltag',
    blurb: 'QR-Codes mit Bild, Logo, Farben und runden Punkten. Für Links, WLAN, Kontakte, E-Mail und Telefon.', hue: 270,
    features: ['Bild im Code, Logo in der Mitte', 'Farben, runde Punkte, eigene Ecken', 'WLAN, Kontakt (vCard), Link, E-Mail', 'Prüft selbst, ob der Code lesbar ist'],
    component: lazy(() => import('../modules/qr/QrModule')),
  },
  {
    id: 'pdf', name: 'OpenPDF', title: 'Dokumente', icon: 'pdf', group: 'Dateien',
    blurb: 'Kleine Änderungen an PDFs: Seiten sortieren, drehen, löschen, Text, Markierungen, Stempel, Unterschrift, Formulare.', hue: 0,
    features: ['Seiten sortieren, drehen, löschen, zusammenfügen', 'Text, Stift, Markieren, Pfeile, Stempel', 'Unterschrift oder Bild einsetzen', 'Formulare ausfüllen'],
    component: lazy(() => import('../modules/pdf/PdfModule')),
  },
  {
    id: 'storage', name: 'OpenStorage', title: 'NAS & Daten', icon: 'storage', group: 'Dateien', desktopOnly: true,
    blurb: 'Vom Stick aus aufs NAS: WebDAV von überall, Netzlaufwerk im eigenen Netz. Zugänge verschlüsselt gespeichert.', hue: 200,
    features: ['WebDAV: durchsuchen, hoch- und herunterladen', 'Netzlaufwerk mit einem Klick verbinden', 'Zugangsdaten verschlüsselt (Master-Passwort)', 'Funktioniert an jedem PC'],
    component: lazy(() => import('../modules/storage/StorageModule')),
  },
  {
    id: 'lux', name: 'OpenLux', title: 'Lichtplaner', icon: 'lux', group: 'Planen & Bauen',
    blurb: 'Lichtberechnung mit DWG/DXF-Grundriss, LDT/IES-Leuchtendaten, Radiosity und UGR.', hue: 42, external: true,
    features: ['DWG/DXF-Grundriss, Wände und Räume', 'Leuchtenbibliothek mit LDT, IES, GLDF', 'Radiosity, UGR, Bericht als PDF', 'Möbel, Schatten, 3D-Ansicht'],
  },
  {
    id: 'lichtberechnung', name: 'Lichtberechnung', title: 'Lichtberechnung', icon: 'lightcalc', group: 'Planen & Bauen', page: 'tools/lichtberechnung/index.html',
    blurb: 'Schnelle Berechnung für einen Raum: Leuchte, Anordnung, Lichtverteilungskurve und Rasterwerte auf der Nutzebene.', hue: 52,
    features: ['Raum und Reflexionsgrade', 'Leuchte und Anordnung', 'Lichtverteilungskurve', 'Ergebnisse je Fläche, Rasterwerte'],
  },
  {
    id: 'beleuchtung', name: 'Beleuchtungsplaner', title: 'Beleuchtungsplaner', icon: 'rooms', group: 'Planen & Bauen', page: 'tools/beleuchtung/index.html',
    blurb: 'Leuchtenanzahl und Anordnung für mehrere Räume planen, mit Rechenweg.', hue: 32,
    features: ['Raum und Anforderung', 'Leuchte und Anordnung', 'Rechenweg', 'Alle Räume im Überblick'],
  },
  {
    id: 'site', name: 'Baustellen-Manager', title: 'Baustelle', icon: 'site', group: 'Planen & Bauen',
    blurb: 'Pendenzen und Mängel pro Baustelle erfassen: mit Foto, Ort, verantwortlicher Firma und Termin, auf dem Plan markiert, als PDF-Liste.', hue: 15,
    features: ['Mängel und Pendenzen mit Fotos (auch iPhone)', 'Firma, Termin, Status, überfällig', 'Markierung auf dem Plan', 'PDF-Liste je Firma, CSV, ZIP weitergeben'],
    component: lazy(() => import('../modules/site/SiteModule')),
  },
  {
    id: 'route', name: 'Trassenplaner', title: 'Trassenplaner', icon: 'route', group: 'Planen & Bauen',
    blurb: 'Kabeltrassen grob planen: von Punkt zu Punkt im Grundriss, Eckstücke oder Bögen, Ausweichungen nach unten oder oben, 3D und Stückliste.', hue: 25,
    features: ['Grundriss (PDF/Bild) hinterlegen und einmessen', 'Eckstück oder Bogen je Ecke, Breite, Höhe', 'Ausweichung um Hindernisse', 'Stückliste, Füllgrad, DXF/DWG'],
    component: lazy(() => import('../modules/route/RouteModule')),
  },
  {
    id: 'cad', name: 'OpenCAD', title: 'Zeichnen', icon: 'cad', group: 'Planen & Bauen',
    blurb: 'Einfaches 2D-CAD: Linien, Polylinien, Kreise, Bögen, Text, Bemassung, Layer, Fang. DXF und DWG öffnen, DXF speichern.', hue: 210,
    features: ['Linie, Rechteck, Kreis, Bogen, Text, Masse', 'Fang, Parallel-Fang, Ortho, Masse tippen', 'Layer, Verschieben, Kopieren, Drehen', 'DWG/DXF öffnen, DXF, PDF, SVG speichern'],
    component: lazy(() => import('../modules/cad/CadModule')),
  },
  {
    id: 'bim', name: 'OpenBIM', title: 'IFC-Modelle', icon: 'bim', group: 'Planen & Bauen',
    blurb: 'IFC-Gebäudemodelle in 3D ansehen: Geschosse, Bauteile, Eigenschaften, Schnitt, Mengen.', hue: 160,
    features: ['IFC2x3 und IFC4 in 3D', 'Geschosse und Bauteiltypen ein/aus', 'Eigenschaften, Material, Psets', 'Schnitt, Messen, Mengenliste als CSV'],
    component: lazy(() => import('../modules/bim/BimModule')),
  },
  {
    id: 'schema', name: 'Schema-Generator', title: 'Schema-Generator', icon: 'board', group: 'Technik', page: 'tools/schema/index.html',
    blurb: 'Elektroverteiler zusammenstellen: Hutschienenbelegung, Materialliste, Aufbauanleitung, Klemmenplan.', hue: 175,
    features: ['Hutschienenbelegung (Frontansicht)', 'Materialliste', 'Aufbauanleitung', 'Abgangsliste und Klemmenplan'],
  },
  {
    id: 'circuit', name: 'OpenCircuit', title: 'Schaltungen', icon: 'circuit', group: 'Technik',
    blurb: 'Steuerungen im Stromlaufplan simulieren: Taster, Schütze, Selbsthaltung, Verriegelung, Zeitrelais, Lampen, Motoren.', hue: 140,
    features: ['Stromlaufplan mit Strompfaden L–N', 'Taster drücken, Strom fliesst live', 'Zeitrelais anzug- und abfallverzögert', 'Beispiele: Wendeschaltung, Stern-Dreieck, Treppenhaus'],
    component: lazy(() => import('../modules/circuit/CircuitModule')),
  },
  {
    id: 'knx', name: 'KNX-Studio', title: 'KNX-Studio', icon: 'knx', group: 'Technik',
    blurb: 'ETS-Projekt einlesen, Gruppenadressen planen, die Anlage über eine KNX-IP-Schnittstelle bedienen und mitlesen. Mit Simulation ohne Anlage.', hue: 140,
    features: ['ETS-Projekt (.knxproj) und CSV lesen', 'Gruppenadressen bearbeiten, Export für die ETS', 'Bedienen: Licht, Dimmer, Storen, Szenen', 'Gruppenmonitor, Simulation'],
    component: lazy(() => import('../modules/knx/KnxModule')),
  },
  {
    id: 'calc', name: 'OpenCalc', title: 'Berechnungen', icon: 'calc', group: 'Technik',
    blurb: 'Leitung und Absicherung nach NIN, Spannungsfall, Kurzschluss und Abschaltung, Leistung und Kompensation, RLC, Rohrbelegung, Motor, Energie – mit Rechenweg.', hue: 260,
    features: ['Leitung und Absicherung (Ib ≤ In ≤ Iz)', 'Spannungsfall, Kurzschluss, Abschaltung', 'Leistung, Kompensation, RLC', 'Rohrbelegung, Motor, Energie, Akku'],
    component: lazy(() => import('../modules/calc/CalcModule')),
  },
  {
    id: 'system', name: 'OpenSystem', title: 'PC-Analyse', icon: 'system', group: 'Technik', desktopOnly: true,
    blurb: 'Was steckt im PC und was braucht wie viel: Prozessor, Speicher, Grafik, Laufwerke, Auslastung live.', hue: 190,
    features: ['Prozessor, Mainboard, RAM, Grafik, SSDs', 'Auslastung je Kern, live', 'Welche Programme am meisten brauchen', 'Bericht als Textdatei'],
    component: lazy(() => import('../modules/system/SystemModule')),
  },
  {
    id: 'scan', name: 'OpenScan', title: '3D-Scanning', icon: 'scan', group: '3D',
    blurb: 'Punktwolken und Scans ansehen und vermessen. Aus 20–80 Fotos ein 3D-Modell berechnen.', hue: 290,
    features: ['PLY, XYZ, PTS, LAS, OBJ, STL, GLB', 'Messen, Massstab setzen, ausdünnen', 'Fotos → 3D-Punktwolke (COLMAP)', 'Export PLY / STL'],
    component: lazy(() => import('../modules/scan/ScanModule')),
  },
  {
    id: 'board', name: 'Platinenhalter', title: 'Platinenhalter', icon: 'pcb', group: '3D',
    blurb: 'Halter mit Abstandshaltern für eine Platine: Masse und Löcher eingeben, prüfen, als STL, 3MF oder OpenSCAD drucken.', hue: 300,
    features: ['Löcher per Tabelle oder Doppelklick, ziehbar', 'Pilot- oder Durchgangsloch, Mutterfalle', 'Prüfung mit Korrekturvorschlag', 'STL, 3MF, OpenSCAD, Slicer'],
    component: lazy(() => import('../modules/board/BoardModule')),
  },
  {
    id: 'print', name: 'OpenPrint', title: '3D-Druck', icon: 'print', group: '3D',
    blurb: 'Eigene Teile für den 3D-Drucker zusammenstellen: Grundformen, Löcher, Vorlagen. Export als STL und 3MF.', hue: 320,
    features: ['Quader, Zylinder, Kugel, Kegel, Rohr, Prisma', 'Löcher abziehen, immer druckbar', 'Vorlagen: Box mit Deckel, Hülse, Platte, Winkel', 'Gewicht und Filament, Messen'],
    component: lazy(() => import('../modules/print/PrintModule')),
  },
];

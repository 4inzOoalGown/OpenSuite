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
  /** einzelne Seite unter public/tools/ (läuft im Browser und in der Desktop-App) */
  page?: string;
}

export const GROUPS: Group[] = ['Dateien', 'Planen & Bauen', 'Technik', 'Alltag', '3D'];

export const MODULES: SuiteModule[] = [
  {
    id: 'convert', name: 'OpenConvert', title: 'Dateikonverter', icon: 'convert', group: 'Dateien',
    blurb: 'Bilder, Audio, Video, Dokumente, Daten, CAD und 3D-Modelle umwandeln.', hue: 24,
    features: ['Bilder, Audio, Video, Dokumente, Daten', 'PDF und SVG → DXF für CAD', '3D-Modelle für den 3D-Druck', 'Alles offline, nichts wird hochgeladen'],
    component: lazy(() => import('../modules/convert/ConvertModule')),
  },
  {
    id: 'folders', name: 'Ordner-Vorlagen', title: 'Ordner-Vorlagen', icon: 'folders', group: 'Dateien',
    blurb: 'Ordnerstruktur einmal als Vorlage schreiben, Projektnummer eingeben, fertiger Projektordner auf dem Stick.', hue: 38,
    features: ['Eigene Vorlagen mit Unterordnern', 'Platzhalter für Nummer, Name, Kunde, Jahr', 'Direkt auf dem USB-Stick oder dem PC', 'Im Browser als ZIP'],
    component: lazy(() => import('../modules/folders/FoldersModule')),
  },
  {
    id: 'qr', name: 'QR-Code-Generator', title: 'QR-Codes', icon: 'qr', group: 'Alltag',
    blurb: 'QR-Codes mit Bild, Logo, Farben und runden Punkten. Für Links, WLAN, Kontakte, E-Mail und Telefon.', hue: 270,
    features: ['Bild im Code, Logo in der Mitte', 'Farben, runde Punkte, eigene Ecken', 'WLAN, Kontakt (vCard), Link, E-Mail', 'Prüft selbst, ob der Code lesbar ist'],
    component: lazy(() => import('../modules/qr/QrModule')),
  },
  {
    id: 'pdf', name: 'OpenPDF', title: 'Dokumente', icon: 'pdf', group: 'Dateien',
    blurb: 'PDFs ansehen, zusammenfügen, teilen, drehen, beschriften.', hue: 0,
    planned: ['PDF-Seiten sortieren, drehen, löschen, teilen', 'Kommentare, Stempel, Unterschrift', 'Texterkennung (OCR) für Scans', 'Formulare ausfüllen'],
  },
  {
    id: 'storage', name: 'OpenStorage', title: 'NAS & Daten', icon: 'storage', group: 'Dateien',
    blurb: 'Speicher im Netzwerk überblicken, Duplikate finden, sichern.', hue: 200,
    planned: ['Netzlaufwerke und Ordner einbinden', 'Belegung als Kachelkarte', 'Doppelte Dateien finden', 'Sicherungen planen'],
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
    id: 'cad', name: 'OpenCAD', title: 'Zeichnen', icon: 'cad', group: 'Planen & Bauen',
    blurb: '2D-Zeichnen und Bemassen, DXF/DWG öffnen und speichern.', hue: 210,
    planned: ['Linien, Polylinien, Kreise, Bögen, Text', 'Layer, Fang, Bemassung', 'DXF lesen und schreiben, DWG lesen', 'Pläne als PDF drucken'],
  },
  {
    id: 'bim', name: 'OpenBIM', title: 'IFC-Modelle', icon: 'bim', group: 'Planen & Bauen',
    blurb: 'IFC-Gebäudemodelle in 3D ansehen, prüfen und auswerten.', hue: 160,
    planned: ['IFC öffnen und in 3D ansehen', 'Bauteile, Geschosse, Räume durchsuchen', 'Mengen und Flächen auslesen', 'Räume an OpenLux übergeben'],
  },
  {
    id: 'elektro', name: 'Elektroplaner-Toolbox', title: 'Elektroplaner-Toolbox', icon: 'bolt', group: 'Technik', page: 'tools/elektro/index.html',
    blurb: 'Leitung und Absicherung, Spannungsfall, Kurzschluss und Abschaltung, Leistung und Kompensation, RLC.', hue: 210,
    features: ['Leitung und Absicherung', 'Spannungsfall', 'Kurzschluss und Abschaltung', 'Leistung, Kompensation, RLC'],
  },
  {
    id: 'schema', name: 'Schema-Generator', title: 'Schema-Generator', icon: 'board', group: 'Technik', page: 'tools/schema/index.html',
    blurb: 'Elektroverteiler zusammenstellen: Hutschienenbelegung, Materialliste, Aufbauanleitung, Klemmenplan.', hue: 175,
    features: ['Hutschienenbelegung (Frontansicht)', 'Materialliste', 'Aufbauanleitung', 'Abgangsliste und Klemmenplan'],
  },
  {
    id: 'circuit', name: 'OpenCircuit', title: 'Schaltungen', icon: 'circuit', group: 'Technik',
    blurb: 'Elektrische Schaltungen zeichnen und simulieren.', hue: 140,
    planned: ['Schaltplan-Editor', 'Gleich- und Wechselstrom-Simulation', 'Messgeräte (Spannung, Strom, Oszilloskop)', 'Bauteil-Bibliothek'],
  },
  {
    id: 'calc', name: 'OpenCalc', title: 'Berechnungen', icon: 'calc', group: 'Technik',
    blurb: 'Technische Rechner: Elektro, Licht, Bau, Einheiten.', hue: 260,
    planned: ['Leitungsquerschnitt und Spannungsfall', 'Einheiten umrechnen', 'Flächen, Volumen, Gefälle', 'Eigene Formeln speichern'],
  },
  {
    id: 'system', name: 'OpenSystem', title: 'PC-Analyse', icon: 'system', group: 'Technik',
    blurb: 'Hardware, Auslastung und Temperaturen des PCs.', hue: 190,
    planned: ['CPU, GPU, RAM, Laufwerke', 'Auslastung live', 'Autostart und grosse Dateien finden'],
  },
  {
    id: 'scan', name: 'OpenScan', title: '3D-Scanning', icon: 'scan', group: '3D',
    blurb: 'Punktwolken und Scans ansehen, bereinigen, vermessen.', hue: 290,
    planned: ['PLY, OBJ, E57, LAS öffnen', 'Punktwolke ausdünnen und bereinigen', 'Distanzen und Flächen messen', 'Aus Fotos ein 3D-Modell erzeugen'],
  },
  {
    id: 'print', name: 'OpenPrint', title: '3D-Druck', icon: 'print', group: '3D',
    blurb: 'Modelle prüfen, reparieren und für den Druck vorbereiten.', hue: 320,
    planned: ['STL/3MF/OBJ ansehen', 'Löcher und Fehler finden', 'Druckzeit und Filamentbedarf schätzen', 'Drucker im Netzwerk ansteuern'],
  },
];

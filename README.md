<div align="center">

<sub>[English](README.en.md) · **Deutsch** · [Español](README.es.md) · [Français](README.fr.md)</sub>

<img src="build/icon.png" alt="" width="96">

# OpenSuite

**26 Werkzeuge für Planung, Dateien, Technik und 3D in einem Launcher. Vom USB-Stick, ohne Installation.**

[![Release](https://img.shields.io/github/v/release/4inzOoalGown/OpenSuite?style=flat-square&color=c8834f)](https://github.com/4inzOoalGown/OpenSuite/releases/latest)
[![Web-App](https://img.shields.io/badge/Web--App-im%20Browser%20%C3%B6ffnen-c8834f?style=flat-square)](https://4inzooalgown.github.io/OpenSuite/)
[![Windows portabel](https://img.shields.io/badge/Windows-portabel-0078D6?style=flat-square)](#herunterladen)
[![Lizenz: GPL-3.0-or-later](https://img.shields.io/badge/Lizenz-GPL--3.0--or--later-lightgrey?style=flat-square)](#lizenz)

<a href="https://4inzooalgown.github.io/OpenSuite/"><img src="docs/screenshot.png" alt="Die Bibliothek von OpenSuite: der Dateikonverter als Typenschild, darunter die Programme nach Bereich" width="860"></a>

</div>

OpenSuite ist aufgebaut wie ein Spiele-Launcher: Bibliothek öffnen, Programm wählen, **Starten**, und es öffnet sich im eigenen Fenster. Alle Programme teilen Design und Einstellungen.

- **Portabel:** Ordner `OpenSuite` auf einen USB-Stick kopieren und `OpenSuite.exe` starten. Keine Installation, alle Daten (Einstellungen, Leuchtenbibliothek) liegen im Ordner `Daten` daneben.
- **32 Open-Apps eingebaut:** OpenDisk, OpenVault, OpenBackup, OpenMonitor und die anderen stecken alle in einer Datei (`OpenApps.exe`) und starten aus der Bibliothek. Keine Einzelinstallation. Bauen mit `npm run openapps` (Rust nötig), Liste in `apps/apps.json`.
- **Ein Electron für alle Programme:** Jedes Programm läuft als eigenes Fenster in derselben App. Das spart rund 250 MB pro Programm gegenüber einzelnen Desktop-Apps.
- **Web-App:** [4inzooalgown.github.io/OpenSuite](https://4inzooalgown.github.io/OpenSuite/) läuft im Browser und auf dem Handy, lässt sich installieren („Zum Startbildschirm“) und funktioniert danach offline.
- **Garage und Teilelager auch auf dem Handy:** gleiche App wie am PC, auch offline. Die Daten bleiben auf dem Gerät; mit „Sichern“ und „Wiederherstellen“ kommen sie als Datei vom Handy auf den PC und zurück.
- **Auch im Browser:** Bibliothek und Dateikonverter laufen ohne Installation. Die vier einzelnen Seiten öffnen sich in einem neuen Tab, der Lichtplaner braucht vorerst die Desktop-App.

## Die Programme

| Bereich | Programm | Was es kann |
|---|---|---|
| Dateien | **Dateikonverter** | Bilder, Audio/Video, Dokumente, Daten, CAD (PDF/SVG → DXF), 3D ([Details](#dateikonverter-openconvert)) |
| Dateien | **Ordner-Vorlagen** | Projektordner aus eigener Vorlage direkt auf dem Stick |
| Dateien | **Dokumente** | PDF: Seiten sortieren, drehen, löschen, zusammenfügen, teilen, leere Seite, Text (Helvetica/Times/Courier, fett), Notiz, Stift, Markieren, Linie, Pfeil, Rechteck, Ellipse, Stempel, Unterschrift zeichnen oder als Bild, Seitenzahlen, Wasserzeichen, Formulare, Zoom, Rückgängig |
| Dateien | **NAS & Daten** | WebDAV (von überall) durchsuchen, hoch- und herunterladen; Netzlaufwerk verbinden; Zugänge verschlüsselt |
| Planen & Bauen | **Lichtplaner** ([OPENLUX](https://github.com/4inzOoalGown/OPENLUX), eigenes Projekt) | Lichtberechnung mit DWG/DXF, LDT/IES, Radiosity, UGR |
| Planen & Bauen | **Lichtberechnung**, **Beleuchtungsplaner** | einzelne Rechenseiten |
| Planen & Bauen | **Zeichnen** | 2D-CAD: Linie, Polylinie, Rechteck, Kreis, Bogen, Text, Bemassung, Layer, Fang, Parallel-Fang (gleich lang, bündig), Ortho, Masse tippen, DXF/PDF/SVG |
| Planen & Bauen | **Trassenplaner** | Kabeltrassen von Punkt zu Punkt im Grundriss (IFC-Geschoss, DXF/DWG, PDF oder Bild hinterlegen, Fang an Wandecken), Eckstück oder Bogen je Ecke, Breite/Höhe, Ausweichungen nach unten oder oben, 3D-Ansicht, Stückliste mit Formteilen, Verbindern, Abhängern, Füllgrad, DXF/DWG |
| Planen & Bauen | **Baustelle** | Mängel und Pendenzen pro Baustelle mit Fotos (auch iPhone), Ort, Firma, Termin, Status, überfällig; Markierung auf dem Plan; PDF-Liste je Firma, CSV, als ZIP weitergeben |
| Planen & Bauen | **IFC-Modelle** | IFC2x3/IFC4 in 3D, Geschosse, Bauteiltypen und IFC-Layer ein/aus, einzelne Bauteile ausblenden oder isolieren, Stockwerke auseinanderziehen, Röntgen, Eigenschaften, Schnitt, Messen, Mengen als CSV |
| Technik | **Berechnungen** | Leitung und Absicherung nach NIN 2020 (Ib ≤ In ≤ Iz, Verlegeart, Temperatur, Häufung, Vergleich aller Querschnitte), Spannungsfall (auch Gleichstrom, mit Reaktanz), Kurzschluss und Abschaltung, Leistung und Kompensation, RLC, Rohr-/Kanalbelegung, Motorstrom, Heizung, Boiler, Energie, Akku, LED, jeweils mit Rechenweg |
| Technik | **KNX-Studio** | ETS-Projekt (.knxproj) und CSV lesen, Gruppenadressen bearbeiten und für die ETS exportieren, Anlage über KNX-IP-Schnittstelle bedienen (Licht, Dimmer, Storen, Szenen, Temperatur), Gruppenmonitor; Simulation ohne Anlage |
| Technik | **Schaltungen** | Steuerungen im Stromlaufplan simulieren: Taster, Schütze, Selbsthaltung, Verriegelung, Zeitrelais, Motorschutz, Endschalter |
| Technik | **PC-Analyse** | Prozessor, Mainboard, RAM, Grafik, SSDs, Auslastung je Kern, Programme nach Verbrauch, Datenrate Netzwerk/Laufwerke, NVIDIA live (Temperatur, Last, Leistung, Speicher); als Administrator auch SSD-Temperatur, Abnutzung, Betriebsstunden und Fehler |
| Technik | **Schema-Generator** | einzelne Planungsseite |
| Alltag | **QR-Codes** | mit Bild im Code, Logo, Farben, WLAN, Kontakt, Lesbarkeits-Prüfung |
| Alltag | **Prüfungstrainer** *(in Überarbeitung)* | Aufgaben adaptiv üben (schwache Themen öfter), Prüfung mit Zeit und Note simulieren, Fehleranalyse und Lernfortschritt; die Fragensammlung ist privat und nicht enthalten |
| Alltag | **Notizen** | Notizen mit Abhaklisten, anheften, Farben, als Markdown speichern |
| Alltag | **Projekt-Checklisten** | pro Projekt eine Liste (Vorlagen Neubau/Umbau/PV mit SiNa, Installationsanzeige …), erledigt/entfällt, Fälligkeiten, Notizen, Archiv, PDF, Projektordner aus Ordner-Vorlage |
| Alltag | **Baustellenfotos** | Fotos nach Aufnahmedatum sortieren und nummerieren (`{Projekt}_{Nr}_{Datum}`), umbenennen oder als Kopie, Datum ins Bild, verkleinern (EXIF bleibt), Rückgängig; **Fotobericht** als PDF (1, 2, 4 oder 6 Fotos pro Seite, Nummer, Aufnahmezeit, Bemerkung); iPhone-Fotos (HEIC) |
| Alltag | **Netzwerk** | Geräte im Netz finden (IP, Name, Hersteller, offene Dienste), Ping mit Verlauf, Ports prüfen, Wake-on-LAN, Traceroute, DNS |
| Alltag | **Sprache zu Text** | diktieren oder Audio/Video reinziehen, offline mit whisper.cpp, Fachbegriffe, TXT/SRT, als Notiz; genaueres Modell nachladbar; **Protokoll (KI)**: Zusammenfassung, Beschlüsse, Pendenzen und offene Fragen mit einem lokalen Sprachmodell |
| 3D | **3D-Druck** | Grundformen, Löcher, Vorlagen, STL/OBJ/3MF/STEP/IGES reinziehen, Export STL/3MF, „Drucken“ öffnet den Slicer (Bambu Studio, OrcaSlicer, PrusaSlicer, Cura) |
| 3D | **3D-Scanning** | Punktwolken und Scans (PLY, XYZ, PTS, LAS, OBJ, STL, GLB) ansehen, messen, Massstab setzen, ausdünnen; **Fotos → 3D**: Punktwolke oder dichtes 3D-Netz mit Textur (COLMAP + OpenMVS; mit NVIDIA rechnet OpenMVS auf der Grafikkarte) |
| 3D | **Platinenhalter** | Halter mit Abstandshaltern für eine Platine: Masse und Löcher (Tabelle oder Doppelklick, ziehbar), Pilot- oder Durchgangsloch, Mutterfalle, runde Ecken, Vorlagen (Raspberry Pi, Arduino), Prüfung mit Korrekturvorschlag, STL/3MF/OpenSCAD, Slicer |

## Herunterladen

Unter **[Releases](https://github.com/4inzOoalGown/OpenSuite/releases/latest)** liegt die portable Version als `OpenSuite-Portable-<Version>.zip`. Entpacken, den Ordner `OpenSuite` auf einen USB-Stick oder irgendwohin kopieren, `OpenSuite.exe` starten.

Oder ohne Download: die **[Web-App](https://4inzooalgown.github.io/OpenSuite/)** öffnen.

## Neu in 0.11

- **30 Open-Apps erweitert:** Suche im Inhalt von Dokumenten, E-Mails und E-Books, Mengenlisten, Raumliste und Modellvergleich (OpenBIM), Bausteine und Änderungsstände (OpenSchema), Trommeln und Etiketten (OpenCable), Excel und PowerPoint übersetzen (OpenTranslate), grosse 3D-Modelle teilen (OpenMesh3D) und vieles mehr.

## Neu in 0.10

- **0.10.3, Garage-Verknüpfung (OpenOBD und OpenGarage):** Fehlercodes, BMW-Fehler, Codierwerte und ein gemeldeter Kilometerstand landen nach dem Auslesen von selbst beim Auto mit derselben VIN. Ist das Auto unbekannt oder meldet es keine VIN, fragt OpenGarage, welches es war. Werte vom Simulator werden nie übergeben. Mit einem echten Adapter ist das noch nicht getestet.
- **0.10.2, BMW-Fehler aus allen Steuergeräten (OpenOBD):** liest auch Airbag, ABS, Getriebe, Licht und alle anderen Steuergeräte, die antworten. Für die BMW E-Reihe mit CAN wie den X5 E70. Es wird nur gelesen, nichts gelöscht, und zu den Codes gibt es keine Beschreibungen. Bisher nur mit dem Simulator getestet, noch nicht am Auto.
- **0.10.1, Codierwerte auslesen (OpenOBD):** liest die Codierwerte der Steuergeräte, speichert sie mit Datum und vergleicht zwei Auslesungen. Für den BMW X5 E70 und, eingeschränkt, den Peugeot 206. Es wird nur gelesen. Bisher nur mit dem Simulator getestet, noch nicht am Auto.
- **32 Open-Apps eingebaut:** OpenDisk, OpenVault, OpenBackup, OpenMonitor, OpenPhoto und die anderen starten direkt aus der Bibliothek. Statt über 30 einzelner Programme gibt es nur noch OpenSuite.
- **Dunkles Design:** neu gestaltet, auch für die Open-Apps. Umschalten mit dem Knopf oben rechts.
- **Garage und Teilelager auf dem Handy:** in der Web-App, auch ohne Internet. Daten lassen sich als Datei zwischen Handy und PC austauschen.
- **3D ohne passenden Grafiktreiber:** 3D-Druck, IFC-Modelle und Trassenplaner bleiben nicht mehr leer.
- **Behoben:** kaputte Zeile bei CAD-Dateien im Dateikonverter, abgeschnittene Leiste bei IFC-Modellen, doppelte Bildlaufleisten, leere Angaben in der PC-Analyse.

<details>
<summary><b>Neu in 0.9</b></summary>

- **Fünf neue Programme:** Trassenplaner, Baustelle (Mängel und Pendenzen), KNX-Studio, Platinenhalter und Prüfungstrainer (in Überarbeitung, mit eigener privater Fragensammlung).
- **Trassenplaner:** Grundriss aus IFC (Schnitt pro Geschoss, Gebäude in 3D), DXF/DWG, PDF oder Bild; Punkte fangen an Wandecken. Eckstück oder Bogen je Ecke, Ausweichungen unter oder über Hindernissen, Steig- und Fallbögen, T-Stücke, Stückliste, Füllgrad, DXF/DWG.
- **Pläne nachzeichnen:** Scans, Handyfotos und gescannte PDF werden zu DXF mit einer Linie pro Strich (statt zwei Umrissen); Schatten und Rauschen werden ausgeglichen, Massstab und dpi stimmen.
- **DWG speichern** im Dateikonverter und im Trassenplaner (Desktop-App, GNU LibreDWG).
- **KNX-Studio:** KNXnet/IP-Tunneling, Suche der Schnittstellen, Gruppenmonitor, Bedienen pro Raum, Simulation; ETS-Projekt und CSV lesen, Export für die ETS.
- **Platinenhalter:** aus einem eigenen Werkzeug übernommen und ausgebaut (Mutterfalle, runde Ecken, Vorlagen, 3MF, Slicer). STL geprüft: dicht, Löcher exakt, in Bambu Studio geschnitten.

</details>

<details>
<summary><b>Neu in 0.8</b></summary>

- **Berechnungen enthält jetzt die Elektroplaner-Toolbox:** Leitung und Absicherung nach NIN 2020 (Ib ≤ In ≤ Iz, Verlegeart, Umgebungstemperatur, Häufung, Vergleich aller Querschnitte), Spannungsfall (auch Gleichstrom, Aluminium, mit Reaktanz), Kurzschluss und Abschaltung (eigener PE-Querschnitt), Leistung und Kompensation, RLC. Gleiche Tabellen und Formeln wie die Toolbox, in 16 Fällen gegen sie nachgerechnet: Ergebnis und jeder Rechenschritt identisch. Die eigene Toolbox-Kachel entfällt.
- **Neues Design:** Gehäusefarben wie im Schaltschrank (RAL 7035 hell, RAL 7016 dunkel), Kupfer nur für Aktionen, die fünf Bereiche in den Aderfarben (Dateien braun, Planen & Bauen schwarz, Technik grau, Alltag blau, 3D grün-gelb). Die Bibliothek zeigt das gewählte Programm als Typenschild, darunter die Programme auf einer Schiene pro Bereich. Schrift Barlow / Barlow Semi Condensed (mitgeliefert).

</details>

<details>
<summary><b>Neu in 0.7</b></summary>

- **iPhone-Fotos (HEIC/HEIF)** im Dateikonverter (→ JPG/PNG/PDF, Kameradaten bleiben in der JPG) und in den Baustellenfotos (Aufnahmedatum, Stempeln, Verkleinern). libheif als WebAssembly.
- **Fotobericht (PDF)** in den Baustellenfotos: Bemerkung pro Foto in der Liste, Auswahl per Häkchen, Titel, Verfasser, 1/2/4/6 Fotos pro Seite. Wird im Fotoordner gespeichert.
- **Diktieren** direkt in Notizen (an der Schreibmarke) und Checklisten (neuer Punkt oder Notiz zu einem Punkt), offline mit whisper.cpp.
- **DWG** (AutoCAD) im Dateikonverter (→ PDF, DXF, SVG, PNG) und im Zeichnen-Programm öffnen. LibreDWG wandelt DWG in DXF, danach derselbe Leser wie für DXF (Layer, Farben, Blöcke, Texte). Pläne in Metern werden richtig eingepasst.
- **Sitzung zusammenfassen:** llama.cpp (Vulkan: NVIDIA, AMD, Intel; sonst Prozessor) mit Qwen3.5-4B (2.9 GB, einmal laden). Protokoll mit Zusammenfassung, Themen, Beschlüssen, Pendenzen (abhakbar als Notiz) und offenen Fragen. Lange Sitzungen werden in Teilen gelesen. RTX 5090: rund 8 s, Prozessor (Ryzen 7 7800X3D): rund 90 s.
- **Zeichnen: Parallel-Fang.** Eine Linie fast parallel zu einer vorhandenen wird genau parallel und rastet bei gleicher Länge oder bündig mit deren Anfang/Ende ein (gestrichelte Hilfslinie, Hinweis am Cursor).
- **Web-App** auf GitHub Pages, installierbar, offline (der Service-Worker speichert alle Programmteile ausser ffmpeg für Videos, das bei Bedarf nachkommt), Handy-Ansicht.

</details>

## Dateikonverter (OpenConvert)

| Von | Nach |
|---|---|
| Bilder: PNG, JPG, WEBP, GIF, BMP, ICO, TIFF, AVIF, SVG | PNG, JPG, WEBP, GIF, BMP, ICO (mehrere Grössen), TIFF, PDF; **nachzeichnen** zu SVG und DXF |
| Video: MP4, MKV, WEBM, MOV, AVI, FLV, WMV, M4V, MPG, TS, 3GP | MP4 (H.264), WEBM, MKV, MOV, AVI, animiertes GIF, Tonspur als MP3, WAV, OGG, FLAC, M4A, OPUS |
| Audio: MP3, WAV, OGG, FLAC, M4A, AAC, OPUS, WMA, AIFF, AMR | MP3, WAV, OGG, FLAC, M4A, OPUS, AAC |
| PDF | PNG/JPG (eine Datei pro Seite), Text, **DXF**, SVG, neu gespeichert; mehrere PDFs und Bilder **zu einer PDF zusammenfügen** |
| PDF (auch gescannt), Scan oder Foto eines Plans | **DXF als Linien** (eine Linie pro Strich, gefüllte Flächen als Umriss, massgenau), in der Desktop-App auch **DWG** |
| Word (DOCX), Markdown, HTML, Text | PDF, HTML, Markdown, Text |
| Daten: Excel (XLSX/XLS), Calc (ODS), CSV, TSV, JSON, YAML, XML, TOML | alle untereinander, dazu HTML- und Markdown-Tabelle |
| CAD: DXF | SVG, PDF (A3 eingepasst), PNG, JPG |
| CAD: SVG | DXF (Linien, Kreise, Text, Transformationen) |
| 3D: STL, OBJ, PLY, GLB, GLTF, 3MF | STL, OBJ, PLY, GLB |

Einstellbar: maximale Breite/Höhe, Bildqualität, Videoqualität, Audio-Bitrate, GIF-Bildrate, PDF-Auflösung, CSV-Trennzeichen (Standard `;` für Excel Schweiz/DE), CAD-Massstab, Text und Flächen übernehmen, Farben beim Nachzeichnen.

<details>
<summary><b>PDF → DXF</b></summary>

- Liest die echten Vektoren einer PDF aus CAD- und Zeichenprogrammen: Linien, Polylinien, Kurven (als feine Polylinie), Rechtecke und Texte mit Höhe und Drehung. Linienfarben werden zu CAD-Farben.
- Einheit Millimeter. Mit **Massstab 1:x** wird ein Plan in echte Masse umgerechnet (1:100 → eine 70.6 mm lange Linie wird 7056 mm).
- Mehrseitige PDF → eine DXF pro Seite. Format DXF R12 (ASCII), öffnet in AutoCAD, BricsCAD, LibreCAD, DraftSight, QCAD und im Lichtplaner.
- **Scans** enthalten keine Linien, nur ein Bild. Dann zuerst PDF → PNG und danach PNG → DXF (nachzeichnen). Das Nachzeichnen erzeugt Umrisse (eine Linie wird zu einer schmalen Fläche) und ist nur so genau wie der Scan.

</details>

<details>
<summary><b>Browser oder Desktop</b></summary>

| | Browser | Desktop-App |
|---|---|---|
| Audio/Video | ffmpeg.wasm (wird beim ersten Video geladen, ca. 30 MB), langsamer, bis ca. 1.8 GB | echtes ffmpeg, schnell, ohne Grössengrenze |
| DOCX/Markdown/HTML → PDF | einfaches Layout (Überschriften, Absätze, Listen, Tabellen als Text) | exakt über den Chromium-Druck |
| Speichern | Download, mehrere als ZIP | direkt in einen Ordner (wählbar in den Einstellungen), nichts wird überschrieben |

</details>

## Im Detail

<details>
<summary><b>Ordner-Vorlagen</b></summary>

Ordnerstruktur als eingerückten Text schreiben (eine Zeile pro Ordner, einrücken = Unterordner, `a/b` geht auch), mit Platzhaltern `{Nr}`, `{Name}`, `{Kunde}`, `{Jahr}`, `{Datum}`. Projektnummer und Name eingeben, **Ordner erstellen**. In der portablen Version landet der Ordner neben dem Ordner `OpenSuite`, auf dem Stick also direkt auf dem Laufwerk, und lässt sich von dort auf den PC ziehen. Bestehende Ordner werden nur ergänzt, nichts wird überschrieben. Ungültige Windows-Namen (`CON`, `:` usw.) werden entschärft, `../` kann nicht aus dem Zielordner heraus. Im Browser: Ordner wählen (Chrome, Edge) oder als ZIP.

</details>

<details>
<summary><b>QR-Codes</b></summary>

Inhalte: Link, Text, WLAN, Kontakt (vCard), E-Mail, Telefon. Gestaltung: Quadrate, abgerundet oder runde Punkte, Ecken eckig, abgerundet oder rund, eigene Farben, durchsichtiger Hintergrund, Rand. **Bild im Code:** Das Bild füllt den Code, die Datenpunkte liegen als kleine Punkte darüber, die Steuerungsmuster bleiben voll (Fehlerkorrektur automatisch H). Logo in der Mitte. Speichern als PNG (1024 oder 2048 px) oder SVG, Kopieren in die Zwischenablage. Das WLAN-Passwort wird nicht gespeichert.

Die App liest jeden Code selbst wieder ein (jsQR, in zwei handyähnlichen Auflösungen) und zeigt „gut lesbar“, „knapp“ oder „nicht lesbar“. Geprüft: klassisch, abgerundet, Bild im Code (Punktgrösse 30 bis 60 %) und Logo bis 30 % gut lesbar, kontrastarmer Code richtig als nicht lesbar erkannt. Runde Punkte bei sehr langen Links ergeben „knapp“. Vor dem Druck trotzdem mit dem Handy testen.

</details>

<details>
<summary><b>Die einzelnen Seiten</b></summary>

Lichtberechnung, Beleuchtungsplaner und Schema-Generator sind je eine HTML-Datei (die frühere Elektroplaner-Toolbox steckt seit 0.8 in „Berechnungen“). `npm run sync:tools` holt sie aus dem Lichtplaner-Ordner (oder `TOOLS_DIR`) nach `public/tools/<id>/` und ersetzt dabei Google Fonts durch mitgelieferte Schriften (Barlow, SIL Open Font License). Dadurch laufen sie offline vom USB-Stick. Ihre Eingaben speichern sie wie bisher im Browser-Speicher, in der portablen Version also in `Daten`.

</details>

<details>
<summary><b>USB-Stick: einrichten, Autostart, Sicherung</b></summary>

- **Stick einrichten** (Einstellungen): Laufwerksname und Symbol von OpenSuite, `OpenSuite starten.cmd` im Hauptordner des Sticks.
- **Autostart auf diesem PC:** Windows startet von USB-Sticks aus Sicherheitsgründen nichts selbst (`autorun.inf` setzt nur Name und Symbol). Darum läuft auf dem eigenen PC ein kleiner Wächter ohne Admin-Rechte (`%LOCALAPPDATA%\OpenSuite-Autostart`, Eintrag „OpenSuite USB“ unter Autostart). Er öffnet OpenSuite nur bei Sticks, deren Seriennummer eingetragen ist. Ausschalten entfernt ihn wieder.
- **Als Admin ausführen?** Beim Start fragt OpenSuite oben rechts klein nach. „Ja“ startet neu mit Windows-Rückfrage (UAC). Abschaltbar.
- **Daten sichern:** Einstellungen, Lichtplaner-Bibliothek und auf Wunsch die 3D-Scans in eine ZIP. „NAS & Daten“ legt sie aufs NAS (Ordner `OpenSuite-Sicherungen`, die letzten 5) und holt die neueste auf einen neuen Stick zurück.

</details>

<details>
<summary><b>Updates</b></summary>

Beim Start fragt OpenSuite die GitHub-Releases nach der neuesten Version (nur die Versionsnummer; ohne Internet passiert nichts). Ist eine neuere da, erscheint unten rechts „Update verfügbar“ mit **Jetzt aktualisieren**, **Später** und **Auslassen**. Aktualisieren lädt `OpenSuite-Portable-<Version>.zip`, entpackt sie in den Temp-Ordner, schliesst OpenSuite und startet ein kleines PowerShell-Skript (`electron/update.cjs`). Es wartet, bis OpenSuite zu ist, kopiert die neuen Dateien (`resources` und `locales` gespiegelt, `Daten` unberührt) und startet OpenSuite neu. Bei Fehlern bleibt die alte Version lauffähig, das Protokoll liegt in `Daten/Update-Fehler.log`. Ist der Programmordner schreibgeschützt, bietet OpenSuite die Download-Seite an. Abschaltbar unter Einstellungen → Updates. Zum Testen lässt sich die Quelle mit `OS_UPDATE_URL` umlenken.

Damit es funktioniert, muss jedes Release die ZIP als Datei `OpenSuite-Portable-<Version>.zip` haben und der Tag `v<Version>` heissen (so wie `npm run dist` sie baut).

</details>

<details>
<summary><b>Portabel</b></summary>

- Die fertige App legt beim Start `Daten` neben `OpenSuite.exe` an und schreibt alles dorthin (auch Browser-Speicher und Caches). In `%APPDATA%` landet nichts.
- Ist der Datenträger schreibgeschützt, nimmt sie den normalen Programmdaten-Ordner.
- `OpenSuite.exe --report` zeigt, wohin sie schreibt und welche Programme dabei sind.

Die Browser-Version kann nach `npm run build` aus dem Ordner `dist/` auf jedem einfachen Webserver liegen (z. B. auf dem NAS).

</details>

## Geprüft

- **Im Browser:** jede Testdatei in jedes angebotene Format, 168 Prüfungen, alle bestanden.
- **Desktop-App** mit `npm test`: 49 Prüfungen, alle bestanden.
- **Portable Version**, in einen anderen Ordner kopiert und von dort gestartet: alle Programme, COLMAP und ffmpeg laufen, Daten landen in `Daten`, alle 13 Launcher-Prüfungen bestanden.

<details>
<summary><b>Was genau geprüft wird</b></summary>

Im Browser mit `(await import('/tests/selftest.ts')).run({ media: true })` in der Konsole des Dev-Servers, unter anderem:

| Prüfung | Ergebnis |
|---|---|
| PDF → DXF: Linie 100/100 → 300/100 pt | 35.278/35.278 → 105.833/35.278 mm (exakt) |
| PDF → DXF: Kreis r = 50 pt | 17.644 mm (soll 17.639) |
| PDF → DXF Massstab 1:100 | 7055.6 mm |
| DXF lesen: Block gedreht (90°) eingefügt | exakt |
| DXF lesen: Bulge-Bogen, MTEXT mit Umbruch und Umlaut, %%c → Ø | richtig |
| SVG → DXF: Kreis, Rechteck, gedrehte Gruppe, Umlaut | auf 0.005 mm |
| CSV mit `;`, Dezimalkomma, Anführungszeichen, Umlauten → JSON | richtig |
| JSON → XLSX → JSON | gleiche Daten |
| PDF + Bild zusammenfügen | 3 Seiten |
| OBJ (6 Vierecke) → STL | 12 Dreiecke |

Die Desktop-App prüft mit `npm test`: ffmpeg, DOCX/Markdown → PDF, Speichern ohne Überschreiben, Launcher, Lichtplaner (DWG-Leser, Rechen-Worker), alle Programme im eigenen Fenster, Ordner-Vorlagen, NAS über WebDAV gegen einen lokalen Testserver (Ordner, Hochladen mit Umlaut, Umbenennen, Herunterladen, Löschen, falsches Passwort). Seit 0.6 auch: Sprache zu Text (mit Windows-Sprachausgabe erzeugtes Diktat, 5 von 5 Prüfwörtern), Ping zum Router, Fotos nummerieren und rückgängig machen, Sicherung erstellen und wiederherstellen, alle neuen Fenster. Mit `OS_SELFTEST_SCAN=1` zusätzlich Fotos → 3D: 36 gerenderte Fotos, alle verwendet, rund 8800 Punkte in 28 s.

Von Hand nachgerechnet: 3D-Druck-Volumen Box mit Deckel exakt (41 900.8 mm³), STEP-Würfel geschlossen; alle Elektro-Rechner gegen Handrechnung; Steuerungen (Selbsthaltung, Motorschutz, Wendeschaltung mit Tasterverriegelung, Stern-Dreieck nach 5 s, Treppenlicht nach 10 s, schwingende Schaltung erkannt); 2D-CAD Fang (Ende, Mitte, Schnittpunkt), Masseingabe, DXF hin und zurück; PDF mit Formular, gedrehter Seite und Anmerkungen; IFC-Haus mit Geschossen und Eigenschaften; Tresor (falsches Master-Passwort abgelehnt).

Testdateien neu erzeugen: `npm run fixtures` (braucht Python mit Pillow).

</details>

## Noch nicht

- DXF → DXF in anderer Version
- RAW-Fotos, PowerPoint, ODT
- PDF → Word
- Bilder nachzeichnen ist für Strichzeichnungen gedacht, nicht für Fotos
- Fotos → 3D: Die CUDA-Version von OpenMVS bringt CUDA mit und braucht nur den normalen NVIDIA-Treiber (keine Installation, keine Admin-Rechte). PCs ohne NVIDIA rechnen auf dem Prozessor. COLMAP CUDA ist nicht dabei: Im Test (RTX 5090) war es für die Tiefenkarten langsamer als OpenMVS
- PC-Analyse: Temperaturen und Grafikauslastung gibt Windows ohne Administratorrechte nicht heraus
- Sprache zu Text: Schweizerdeutsch wird hochdeutsch geschrieben, Dialekt klappt nur teilweise; das kleine Modell verhört sich öfter als das nachladbare genaue
- Autostart nur auf PCs, auf denen er einmal eingeschaltet wurde
- KI-Protokoll: Das kleine Modell (4 Mrd. Parameter, damit es auf einen FAT32-Stick passt) verwechselt manchmal Personen oder Termine. Ergebnis immer prüfen
- DWG schreiben (nur lesen); der DWG-Test braucht eine eigene Datei (`OS_DWG=…`), fremde Pläne liegen nicht im Projekt
- Lichtplaner im Browser (braucht Ersatz für Öffnen/Speichern/Bibliothek ohne Desktop)
- `.lpj`-Dateien per Doppelklick in der Suite öffnen (geht weiterhin mit dem eigenständigen Lichtplaner)

## Selbst bauen

```
npm install
# Fotos → 3D: COLMAP 4.2.1 (ohne CUDA) von github.com/colmap/colmap nach vendor/colmap-x,
# OpenMVS 2.4.0 von github.com/cdcseacave/openMVS: Windows_x64 nach vendor/openmvs, Windows_x64_CUDA nach vendor/openmvs-cuda
npm run sync:lux   # Lichtplaner bauen und nach programs/lux holen (sucht ../Lichtplaner oder Desktop\Lichtplaner, sonst LUX_DIR)
npm run sync:tools # Lichtberechnung, Beleuchtungsplaner, Schema-Generator nach public/tools holen
npm run dev        # Browser-Version: http://localhost:5173
npm run app        # Desktop-App (Launcher)
npm run dist       # portable Version: release/OpenSuite/ und release/OpenSuite-Portable-<Version>.zip
npm test           # Selbsttest der Desktop-App (unsichtbare Fenster)
```

Die Web-App wird bei jedem Push auf `main` automatisch neu gebaut (`.github/workflows/pages.yml`).

<details>
<summary><b>Wie der Lichtplaner dabei ist</b></summary>

Der Lichtplaner bleibt ein eigenes Projekt mit eigener Versionsverwaltung. `npm run sync:lux` baut ihn und kopiert die fertige App, seine Desktop-Funktionen (`electron/ipc.cjs`, `electron/preload.cjs`) und das Symbol nach `programs/lux/`. OpenSuite startet ihn daraus in einem eigenen Fenster (`app://lux/`). Die Desktop-Funktionen (Öffnen, Speichern, Bericht, Leuchtenbibliothek, Downloads-Überwachung) sind derselbe Code wie im Lichtplaner selbst. Die Leuchtenbibliothek liegt in der Suite unter `Daten/Lichtplaner/`.

Nach Änderungen am Lichtplaner: `npm run sync:lux`, dann `npm run dist`.

</details>

### Aufbau

```
src/suite/        Launcher (Bibliothek), Design (hell/dunkel), Einstellungen, Programmliste, Browser/Desktop-Weiche
src/modules/      ein Ordner pro eingebautem Programm
  convert/engine/ image, media, docs, data, cad, model3d
programs/lux/     mitgelieferter Lichtplaner (von npm run sync:lux, nicht im Git)
electron/         Launcher und Programmfenster, portabler Datenordner, ffmpeg, Speichern, HTML → PDF
scripts/          sync-lux (Lichtplaner holen), make-portable (USB-Ordner und ZIP)
```

Ein neues Programm: Ordner unter `src/modules/` anlegen und in `src/suite/modules.tsx` eintragen (Name, Symbol, Farbe des Covers, Funktionen). Ein eigenständiges Programm wie der Lichtplaner kommt nach `programs/<id>/` und wird in `electron/main.cjs` bei `PROGRAMS` eingetragen.

## Lizenz

GPL-3.0-or-later.

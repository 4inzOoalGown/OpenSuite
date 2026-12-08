# OpenFile – Dateimanager

OpenFile ist der Dateimanager der OpenSuite: zwei Bereiche mit Tabs, Vorschau, Suche, Speicheranalyse, Duplikate, Vergleiche, Prüfsummen und Zugriff aufs NAS. Er läuft in der Desktop-App im eigenen Fenster (Launcher → **Dateimanager**) und eingeschränkt im Browser.

## Bedienung

| Bereich | Was |
|---|---|
| Leiste oben | Neuer Ordner, neue Datei, Ausschneiden, Kopieren, Einfügen, Umbenennen, Papierkorb, Rückgängig, F5/F6 (in den anderen Bereich), Suchen, Werkzeuge; rechts Ansicht, Versteckte, zwei Bereiche, Vorschau, alle Befehle |
| Links | Dieser PC, Benutzerordner, Laufwerke (mit Füllstand, USB-Sticks erscheinen von selbst), Favoriten, Netzwerk, Zuletzt besucht |
| Bereich | Tabs (Doppelklick in die Leiste oder `+` = neuer Tab, mittlere Maustaste schliesst, Tabs lassen sich zwischen den Bereichen ziehen), Zurück/Vor/Hoch, Adresszeile (Klick zum Eintippen), Favorit, Filter |
| Liste | Details (Name, Art, Datum, Grösse; Klick auf die Spalte sortiert) oder Kacheln mit Vorschaubild |
| Rechts | Vorschau mit Metadaten, ziehbar breiter/schmaler |
| Unten | Anzahl, Auswahl mit Grösse, Ladezeit, freier Platz, Aufträge mit Fortschritt |

### Tastatur

| Taste | Wirkung |
|---|---|
| Enter, Doppelklick | Öffnen (Ordner, ZIP/7z/TAR als Ordner, Datei mit dem Standardprogramm) |
| Backspace, Alt+↑ | Übergeordneter Ordner |
| Alt+← / Alt+→ | Zurück / Vorwärts |
| Tab | Anderer Bereich |
| Ctrl+T / Ctrl+W / Ctrl+Tab | Neuer Tab / Tab schliessen / nächster Tab |
| Ctrl+L, Alt+D | Adresse eintippen (`~` = Benutzerordner) |
| Ctrl+F | Filtern in der Liste |
| Ctrl+Shift+F | Suchen |
| Ctrl+P, F1 | Alle Befehle (Befehlspalette) |
| F2 | Umbenennen (bei mehreren: Mehrfach umbenennen) |
| F3, Leertaste | Vorschau ein/aus |
| F5 / F6 | In den anderen Bereich kopieren / verschieben |
| F7, Ctrl+Shift+N | Neuer Ordner |
| Ctrl+Alt+N | Neue Datei |
| Entf / Shift+Entf | Papierkorb / endgültig löschen (beides mit Rückfrage) |
| Ctrl+C / Ctrl+X / Ctrl+V | Kopieren / Ausschneiden / Einfügen (auch Pfade aus der Windows-Zwischenablage) |
| Ctrl+Z | Letzte Aktion rückgängig |
| Ctrl+A / Ctrl+I | Alles wählen / Auswahl umkehren |
| Shift+Pfeil, Ctrl+Klick, Shift+Klick | Mehrere wählen |
| Buchstaben tippen | Springt zum ersten passenden Namen |
| Ctrl+H | Versteckte Dateien |
| Ctrl+D | Ein / zwei Bereiche |
| Ctrl+1 / Ctrl+2 | Details / Kacheln |
| Ctrl+B | Favorit |
| Ctrl+R | Neu einlesen |
| Ctrl+J | Aufträge |
| Alt+Enter | Eigenschaften |

Ziehen mit der Maus: auf dem gleichen Laufwerk wird verschoben, sonst kopiert (wie im Explorer). Shift erzwingt Verschieben, Ctrl Kopieren. Dateien aus dem Explorer lassen sich hineinziehen.

## Was es kann

- **Dateien:** kopieren, verschieben, umbenennen, neuer Ordner, neue Datei, Papierkorb, endgültig löschen, Eigenschaften (Grösse von Ordnern wird gezählt), Windows-Eigenschaften, Öffnen mit, im Explorer zeigen, Terminal hier, Pfad kopieren.
- **Aufträge:** Kopieren, Verschieben, Packen, Entpacken und Übertragungen laufen im Hintergrund mit Fortschritt, Geschwindigkeit und Abbrechen. Fehlgeschlagene Dateien lassen sich einzeln wiederholen. Auf Wunsch wird jede Kopie mit SHA-256 geprüft (Werkzeuge → „Kopien prüfen“).
- **Gibt es schon:** Nichts wird still überschrieben. Bei jedem Konflikt fragt OpenFile: Überspringen, Beide behalten („Name (2).ext“), Wenn neuer, Ersetzen, optional für alle weiteren. Ersetzt wird erst, wenn die neue Datei vollständig in eine Zwischendatei geschrieben ist.
- **Rückgängig:** Verschieben, Umbenennen (auch mehrere), neu angelegte Ordner/Dateien, Kopien und Entpacktes. Der Verlauf (Werkzeuge → Verlauf) zeigt die letzten 500 Aktionen. Was im Papierkorb liegt, holt man dort zurück.
- **Vorschau:** Bilder (auch TIFF, HEIC, SVG), PDF mit Seiten, Text und Quelltext mit Zeilennummern, Markdown (formatiert oder als Quelltext), Word (Text), Audio, Video, 3D-Modelle (STL, OBJ, PLY, GLB/GLTF, XYZ, PTS, LAS), Inhalt von Archiven, Metadaten. Dafür werden die vorhandenen Bausteine der Suite verwendet (Bild-Decoder des Konverters, PDF-Anzeige, 3D-Ansicht des 3D-Scannings).
- **In OpenSuite öffnen:** Im Kontextmenü und in der Vorschau, je nach Dateiart Dateikonverter, Dokumente, 3D-Scanning, IFC-Modelle, Zeichnen, 3D-Druck, Sprache zu Text, KNX-Studio. Das Programm startet, der Pfad liegt in der Zwischenablage.
- **Archive:** ZIP lesen und schreiben eingebaut (auch über 4 GB, Umlaute), als Ordner durchsuchen, einzelne Dateien ansehen oder herausziehen. 7z, RAR, TAR lesen und 7z/TAR schreiben, wenn 7-Zip installiert ist (TAR geht auch mit dem `tar` von Windows).
- **Suchen:** nach Name (Wörter, `*`/`?`, mehrere Muster mit `;`, regulärer Ausdruck), Endung, Grösse, Datum, enthaltenem Text, in einem oder beiden Bereichen. Treffer erscheinen sofort in einem eigenen Tab. Mit **Suchindex** (Werkzeuge) findet die Suche in grossen Ordnern sofort; der Index wird auf Knopfdruck neu erstellt.
- **Speicherplatz:** Ordner durchzählen, Treemap zum Hineinzoomen, grösste Dateien, leere Ordner, Dateitypen; Ausgewähltes in den Papierkorb.
- **Doppelte Dateien:** gleicher Inhalt (Grösse, dann Anfang, dann ganzer SHA-256), Auswahl „alle ausser neueste/älteste“, eine Datei pro Gruppe bleibt immer.
- **Vergleichen:** Ordner (nach Grösse und Datum oder genau nach Inhalt) mit „nach rechts/links kopieren“; Dateien (Text zeilenweise, sonst Byte für Byte).
- **Mehrfach umbenennen:** Muster mit `[N]` Name, `[N:1-3]`, `[E]` Endung, `[C]` Zähler, `[D]` Datum, `[T]` Zeit, `[Y]` Jahr, `[P]` Ordner; Suchen/Ersetzen (auch regulär), Gross/klein. Die Vorschau zeigt jeden neuen Namen und Fehler (doppelt, gibt es schon, unzulässig für Windows). Umbenannt wird alles oder nichts.
- **Prüfsummen:** MD5, SHA-1, SHA-256, SHA-512, CRC32; Vergleich mit einer eingefügten Prüfsumme; Prüfsummen-Datei schreiben und prüfen (`.sha256`, `.md5`, `.sfv`, …).

## Netzwerk

- **WebDAV und Netzlaufwerke** kommen aus dem Tresor von „NAS & Daten“ (gleiche Zugänge, gleiches Master-Passwort, AES-256-GCM). Ein WebDAV-Zugang öffnet sich als Ordner: herunterladen, hochladen (mit Rückfrage, wenn es die Datei schon gibt), Ordner anlegen, umbenennen, löschen. Nach jeder Übertragung wird die Grösse geprüft; eine abgebrochene Verbindung hinterlässt keine halbe Datei. Netzlaufwerke werden mit einem Klick verbunden und erscheinen als Laufwerk.
- **SFTP** über das OpenSSH von Windows, nur mit Schlüssel oder SSH-Agent, ohne gespeichertes Passwort. Der Server-Schlüssel wird beim ersten Verbinden gemerkt; ändert er sich, bricht die Verbindung ab.
- **Prüfen** zeigt Schritt für Schritt: Name auflösen, Port erreichbar, Zertifikat (gültig bis, vertrauenswürdig), Anmeldung.
- **FTP ohne Verschlüsselung** wird bewusst nicht angeboten. WebDAV über `http://` geht, wird aber als unverschlüsselt markiert.

## Sicherheit

- Der Zugriff auf Dateien läuft über einen eigenen Kanal, den nur das OpenFile-Fenster benutzen darf (geprüft wird die Herkunft der Anfrage). Jede Methode ist einzeln freigegeben, Pfade und Namen werden im Hauptprozess geprüft. Node bleibt im Fenster aus (contextIsolation, sandbox).
- Namen mit `..`, `/`, `\` oder für Windows verbotenen Zeichen/Namen (`CON`, `NUL`, …) werden abgelehnt. Entpacken kann nicht aus dem Zielordner heraus schreiben (Zip Slip), auch nicht über Verknüpfungen im Archiv. Beschädigte ZIP-Daten (CRC) und ZIP-Bomben (mehr entpackt als angegeben) werden erkannt.
- Verknüpfungen und Junctions werden nie rekursiv verfolgt: Kopieren legt die Verknüpfung neu an, Löschen löscht nur die Verknüpfung, Analyse und Suche zählen sie nicht doppelt und laufen nicht im Kreis.
- Laufwerkswurzeln lassen sich nicht löschen. Endgültiges Löschen braucht immer eine Bestätigung.
- Markdown wird in einem abgeschotteten Rahmen ohne Skripte angezeigt.
- Zugangsdaten werden nie im Klartext gespeichert (WebDAV/SMB im Tresor, SFTP ohne Passwort). Nach dem Entsperren behält OpenFile nur den abgeleiteten, nicht auslesbaren Schlüssel, nicht das Master-Passwort.
- Audio und Video werden für die Vorschau gestreamt statt ganz eingelesen: über einen Server nur auf 127.0.0.1, mit einem zufälligen Einmal-Schlüssel pro Datei, der beim Wechsel der Auswahl verfällt.

## Browser-Version

Im Browser (Chrome, Edge) arbeitet OpenFile mit Ordnern, die man einmal freigibt (File System Access API); die Freigabe bleibt gespeichert, der Browser fragt beim nächsten Mal nach. Möglich sind durchsuchen, Vorschau, kopieren und verschieben zwischen freigegebenen Ordnern, umbenennen (Ordner nur, wenn der Browser es kann), neuer Ordner/neue Datei, löschen (ohne Papierkorb), Dateien hineinziehen, Dateien vergleichen, Suche nach Name/Grösse/Datum/Text, Mehrfach umbenennen.

Nur in der Desktop-App: Laufwerke und Benutzerordner, Papierkorb und Rückgängig, Aufträge im Hintergrund, Archive, Speicheranalyse, Duplikate, Ordnervergleich, Prüfsummen, Suchindex, Netzwerk, Windows-Aktionen. Firefox und Safari können keine Ordner öffnen.

## Geprüft

`node --test tests/filemanager/*.test.cjs` (17 Tests) und `node --experimental-strip-types --test tests/filemanager/logic.test.mts` (6 Tests), dazu `xvfb-run -a node tests/filemanager/e2e.electron.cjs` in der echten Desktop-App (22 Schritte). Gemessen unter Linux in einer VM ohne Grafikkarte:

| Was | Ergebnis |
|---|---|
| Ordner mit 100 000 Dateien lesen (Worker) | 304–338 ms, 20 Teile, Speicherzuwachs 2 MB |
| … bis alle 100 000 in der Liste stehen (Oberfläche) | 875–950 ms |
| Zeilen im DOM bei 100 000 Einträgen | 34 |
| Ordnervergleich mit 100 000 Zeilen | 2,2 s, 31 Zeilen im DOM |
| Ans Ende springen / alles wählen / filtern / umsortieren | 28 ms / 35 ms / 129 ms / 99 ms |
| JS-Speicher des Fensters mit 100 000 Einträgen | 52 MB |
| 1 GB kopieren, mittendrin abbrechen | keine Reste im Ziel |
| Konflikt beim Kopieren | immer Rückfrage, nie still überschrieben |
| Unicode-Namen, Pfad über 1200 Zeichen, Verknüpfungsschleife | gelesen, kopiert, keine Endlosschleife |
| Ordner ohne Leserecht | gemeldet, der Rest wird kopiert |
| WebDAV: Verbindung bricht ab / Abbrechen | erkannt, keine Teildatei |
| ZIP mit `../` im Namen, ZIP mit falscher CRC | abgewiesen |
| Markdown mit `<script>` oder Bildern aus dem Netz | Skript läuft nicht, nichts wird nachgeladen |
| TAR-Eintrag mit Namen wie `--to-command=sh` | wird als Datei entpackt, nicht als Option |
| Verschieben mit „Überspringen“ in einen Ordner mit gleichen Namen | Übersprungenes bleibt an der Quelle |
| Textvergleich zweier völlig verschiedener Dateien mit 4000 Zeilen | 79 ms |

Die Oberflächenprüfung umfasst: Dieser PC, Adresszeile, leerer Ordner, Text-/Markdown-/Bild-/ZIP-Vorschau, F5 kopieren, Konflikt „Beide behalten“, F2 und Ctrl+Z, neuer Ordner, Papierkorb, Abbrechen beim endgültigen Löschen, ZIP als Ordner, Suche, Befehlspalette, Kacheln mit Vorschaubild, Speicheranalyse, Duplikate, Ordnervergleich, 100 000 Einträge.

## Noch nicht

- Ordner per WebDAV/SFTP hoch- oder herunterladen (nur Dateien); Kopieren direkt zwischen zwei Servern
- Vorschau von Dateien auf dem NAS ohne Herunterladen (Doppelklick lädt und öffnet)
- In ein bestehendes Archiv hinzufügen; verschlüsselte ZIPs entpacken (7z mit 7-Zip geht)
- Ordner automatisch beobachten: Die Liste wird nach jeder eigenen Aktion und beim Zurückkehren ins Fenster neu eingelesen, nicht bei Änderungen durch andere Programme im Hintergrund
- Dateien in ein anderes OpenSuite-Programm übergeben (das Programm startet, der Pfad liegt in der Zwischenablage)
- Aus OpenFile heraus in den Explorer ziehen
- Vorschaubilder von PDF und Video in den Kacheln nur unter Windows und macOS

## Aufbau

```
src/modules/filemanager/   Oberfläche
  FileManagerModule.tsx    Fenster, Bereiche, Befehle, Tastatur, Aufträge
  Pane.tsx                 Tabs, Adresszeile, virtuelle Liste, Kacheln
  Preview.tsx              Vorschau
  tools.tsx                Speicher, Duplikate, Vergleiche, Umbenennen, Prüfsummen, Index, Verlauf
  net.tsx                  WebDAV/SMB (Tresor von OpenStorage), SFTP, Prüfen
  dialogs.tsx              Suche, Eigenschaften, Packen, Konflikt, Befehlspalette
  api.ts, logic.ts, model.ts, ui.tsx, icons.tsx, filemanager.css
electron/filemanager/      Hauptprozess
  index.cjs                IPC-Kanal „fm“ mit Prüfung von Absender und Methode
  fsops.cjs, safe.cjs      Lesen, Anlegen, Umbenennen, Pfad- und Namensprüfung
  queue.cjs, history.cjs   Aufträge, Konflikte, Kopieren/Verschieben/Löschen, Verlauf und Rückgängig
  worker.cjs               Auflisten, Analyse, Suche, Duplikate, Vergleiche, Prüfsummen, Index (Worker-Thread)
  zip.cjs, archive.cjs     ZIP lesen/schreiben, 7z/TAR über 7-Zip oder tar
  remote.cjs               WebDAV- und SFTP-Übertragungen, Verbindungsprüfung
  media.cjs                Audio/Video-Stream für die Vorschau (nur 127.0.0.1, mit Schlüssel)
tests/filemanager/         Tests
```

Daten von OpenFile liegen im Datenordner unter `OpenFile/` (Verlauf, Suchindex). Einstellungen, Tabs, Favoriten und SFTP-Verbindungen stehen bei den übrigen Einstellungen der Suite.

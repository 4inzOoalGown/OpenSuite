# Open-Ökosystem: Testversionen für Windows

Dieses Paket enthält 33 Desktop-Apps als **unsignierte Testversionen** (Prototypen). Jede App ist ein eigenes Programm mit eigenem Startmenü-Eintrag.

**Gemeinsamer Startpunkt: OpenHub.** Nach der Installation öffnet OpenHub die Seite **„Auf diesem PC“**. Sie zeigt alle installierten Apps dieses Pakets mit einem Start-Knopf.
- OpenHub liest dafür die Windows-Liste der installierten Programme.
- Es startet nur auf Klick und nur das Programm im eigenen Installationsordner der jeweiligen App.
- Installieren kann OpenHub diese Apps noch nicht selbst, weil es noch keinen echten, signierten Katalog gibt. Die Seite weist auch darauf hin, dass diese Apps nicht über OpenHub installiert und von OpenHub nicht geprüft wurden.

## Bevor du anfängst

- **Prototypen:** Die Apps sind automatisch getestet (Linux und ein Windows-Server bei GitHub), aber noch nie von einem Menschen auf einem normalen Windows-PC benutzt worden. Fehler sind zu erwarten.
- **Keine wichtigen Daten verwenden:**
  - **OpenClean** nur auf einem Testordner, nie auf echten persönlichen Dateien.
  - **OpenBackup** nie als einzige Sicherung.
  - **OpenVault** nicht für echte Passwörter (keine unabhängige Sicherheitsprüfung).
  - **OpenPrivacy** ändert Windows-Einstellungen nur nach Bestätigung und kann sie zurücksetzen. Trotzdem vorsichtig sein.
- **Unsigniert:** Windows SmartScreen kann warnen („Der Computer wurde durch Windows geschützt“). Das Installationsskript prüft vorher die SHA-256-Prüfsummen aus `SHA256SUMS-all.txt`.
  - Diese Liste liegt im selben Paket und schützt daher nur vor beschädigten Dateien.
  - Zum Schutz vor Manipulation vergleiche die Prüfsummen mit denen im Übergabebericht oder im Log des GitHub-Laufs.
- **WebView2:** Die Apps brauchen die Microsoft-WebView2-Laufzeit. Unter Windows 11 und aktuellem Windows 10 ist sie vorhanden.
- **Externe Programme:** Einige Apps nutzen Programme, die du selbst installieren musst:
  - **OpenOCR** braucht Tesseract.
  - **OpenFPS** nutzt für Bildraten PresentMon.
  - **OpenTranslate** übersetzt ohne Zusatzprogramm nur mit dem eigenen Speicher und Glossar.
- **Hardware nur simuliert:** OpenOBD (Auto), OpenPrint (3D-Drucker) und OpenFPS (Spiele) haben eingebaute Simulatoren. Mit echten Geräten sind sie ungetestet.

## Installieren

1. Das heruntergeladene ZIP vollständig entpacken, z. B. nach `Downloads\OpenApps`.
2. Doppelklick auf **`Installieren.cmd`**.
3. Das Skript zeigt die Liste der Apps und fragt: „Installieren? (j/n)“. Mit `j` bestätigen.
   - Die Apps werden **nur für deinen Benutzer** installiert, ohne Administratorrechte, nach `%LOCALAPPDATA%\<App-Name>`.
   - Vor dem Installieren wird von jeder Datei die Prüfsumme kontrolliert. Dateien mit falscher Prüfsumme werden übersprungen.
4. Danach **OpenHub** starten (Startmenü) und auf der Seite „Auf diesem PC“ die gewünschte App starten. Jede App steht auch einzeln im Startmenü.

Nur einzelne Apps installieren, z. B. in PowerShell im entpackten Ordner:

```
powershell -ExecutionPolicy Bypass -File .\Install-OpenApps.ps1 -Apps openhub,openmonitor,opencalc
powershell -ExecutionPolicy Bypass -File .\Install-OpenApps.ps1 -List
```

Alternativ liegt in jedem App-Ordner:
- die Einzel-Installation `*_x64-setup.exe` (per Doppelklick),
- ein MSI-Paket (installiert für alle Benutzer, braucht Administratorrechte),
- eine portable `*_portable.exe` ohne Installation.

## Deinstallieren

Doppelklick auf **`Deinstallieren.cmd`**. Das Skript entfernt nur Apps aus diesem Paket, die für deinen Benutzer installiert sind. Die Datenordner der Apps bleiben dabei erhalten.

## Die Apps

| App | Wofür |
|---|---|
| OpenHub | Startpunkt für alle installierten Apps („Auf diesem PC“); App-Katalog mit geprüften (signierten) Paketen, Updates, Downloads |
| OpenMonitor | System-Monitor: CPU, Speicher, Prozesse, Netzwerk |
| OpenDisk | Speicherplatz-Analyse und Laufwerkszustand (SMART) |
| OpenSearch | Schnelle Dateisuche nach Namen und Inhalt |
| OpenClean | Aufräumen (nur Testordner!), mit Quarantäne und Wiederherstellen |
| OpenBackup | Verschlüsselte, versionierte Sicherungen mit Prüfung |
| OpenRecover | Dateien aus Disk-Images wiederherstellen (nur Image-Dateien) |
| OpenBench | Leistungstests mit statistischem Vergleich |
| OpenDriver | Treiber-Übersicht (nur lesen) |
| OpenPrivacy | Drei Windows-Datenschutzeinstellungen prüfen und rückgängig machbar ändern |
| OpenAudit | Sicherheits-Konfiguration des PCs prüfen (nur lesen) |
| OpenVault | Passwort-Tresor (nur zum Testen) |
| OpenDNS | Lokaler filternder DNS-Server (standardmässig nur 127.0.0.1) |
| OpenNet | Netzwerk-Diagnose im bestätigten eigenen Bereich |
| OpenTransfer | Dateien zwischen gekoppelten Geräten senden |
| OpenSync | Ordner zwischen gekoppelten Geräten synchronisieren |
| OpenIndex | Dokumente durchsuchen mit Quellenangaben |
| OpenOCR | Texterkennung in Scans (braucht Tesseract) |
| OpenTranslate | Übersetzungsspeicher und Glossar |
| OpenLearn | Lernkarten und Prüfungen |
| OpenPhoto | Fotos verwalten und nicht-destruktiv bearbeiten |
| OpenAsset | Bibliothek für Bilder, Audio und 3D-Modelle |
| OpenMesh3D | 3D-Modelle prüfen und reparieren (STL, OBJ, PLY, 3MF) |
| OpenPrint | 3D-Drucker überwachen und steuern (mit Simulator) |
| OpenFPS | Bildraten messen und auswerten |
| OpenLauncher | Spiele-Bibliothek und Spielzeiten |
| OpenOBD | Fahrzeugdiagnose OBD-II, nur lesen (mit Simulator) |
| OpenGarage | Fahrzeugkosten, Wartung und Dokumente |
| OpenParts | Lager- und Teileverwaltung mit Barcodes |
| OpenCalc | Elektro-Berechnungen mit PDF-Bericht |
| OpenSchema | Elektro-Schaltpläne zeichnen |
| OpenCable | Kabelwege und Kabeltrassen planen |
| OpenBIM | IFC-Gebäudemodelle ansehen und prüfen |

## Rückmeldung

Eine strukturierte Testliste steht in `WINDOWS-MANUAL-TEST.md` (im Paket). Am hilfreichsten sind Notizen pro App, jeweils mit Windows-Version und Bildschirm-Skalierung:
- startet ja/nein,
- was ging,
- was nicht ging (mit Bildschirmfoto).

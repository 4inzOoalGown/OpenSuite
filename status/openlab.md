# Stand OpenLab

## 1. Ziel

Virtuelles Elektroniklabor in OpenSuite: Schaltungen zeichnen, mit echter Simulation (Gleichstrom, AC, Transient) rechnen und mit Messgeräten auswerten, die nur Simulationsergebnisse zeigen. Dazu Versuche mit Rechenweg und ein Steckbrett in 2D und 3D, das gegen den Schaltplan geprüft wird.

## 2. Fertig und getestet

- Rechenkern (MNA im Web Worker): Arbeitspunkt, AC, Transient (Trapez/Euler), Netzbildung, Prüfung vor der Rechnung mit verständlichen Fehlermeldungen
- Bauteile: R, C, L, Poti, Trafo, Dioden, Z-Diode, LED, NPN/PNP, N-/P-MOSFET, OPV, Regler, Schalter, Taster, Relais, Sicherung, Lampe, Motor, NTC, LDR, Quellen, Netzgerät, Funktionsgenerator, Mess-Bauteile; eigene SPICE-`.model` für D, BJT, MOSFET Level 1
- Schaltplan-Editor: Ziehen und Ablegen, Leitungen mit T-Abzweigen, Drehen/Spiegeln, Rückgängig, Kopieren, Spannungsfarben, Stromfluss, Tastköpfe
- Messgeräte: Oszilloskop, Multimeter (auch Ω), Bode-Plotter, Spektrum, Leistung, Ergebnisse mit CSV, Diagnose
- 14 Versuche mit Rechenweg und Vergleich, 3 Beispielschaltungen
- SPICE-Netzlisten exportieren und importieren
- Steckbrett: 2D-Editor, automatisches Stecken für alle Versuche, Prüfung gegen den Schaltplan (fehlende/falsche Verbindung, verkehrt gesteckt, doppelt belegt), Warnung bei Netzspannung und verpoltem Elko, schlanke 3D-Ansicht mit three.js
- `npm run test:lab`: 112 Prüfungen bestanden (1 übersprungen: OPV-Referenzfall lässt sich nicht als Schaltplan importieren), gegen Handrechnung und ngspice 42; Typprüfung und `vite build` sauber; Bedienung im Browser mit Playwright durchgespielt, ohne Konsolenfehler

## 3. Angefangen, aber nicht fertig

- SPICE-Bauteile (Meilenstein 6): keine Unterschaltungen (`X`), keine MOSFET-Modelle über Level 1
- Messgeräte (Meilenstein 5): Logikanalysator fehlt, braucht digitale Logik

## 4. Fehlt noch, nach Wichtigkeit

1. OpenLab.exe auf einem echten Windows-PC starten und prüfen (siehe Abschnitt 7)
2. Digitale Logik (Meilenstein 8): Gatter, Flipflops, Zähler, Logikanalysator
3. Schrittweitensteuerung mit Fehlerschätzung im Transient (derzeit feste Höchstschrittweite)
4. Arduino (Meilenstein 9): nur mit echtem AVR-Emulator, nicht nachgeahmt
5. SPICE-Unterschaltungen und höhere MOSFET-Level
6. Automatisches Stecken optisch verbessern (bei OPV-Schaltungen kreuzen sich lange Drahtbrücken)

## 5. Bekannte Probleme und offene Fragen

- OPV-Versorgungspins 4 und 8 sind auf dem Steckbrett gezeichnet, im Modell aber nicht nachgebildet (Hinweis erscheint in der Prüfliste)
- Kondensatoren rechnen ideal, auch wenn sie als Elko gezeichnet sind
- Frage an den Nutzer: Sollen Arduino und digitale Logik noch auf diesem Zweig kommen, oder zuerst zusammenführen?

## 6. Zweig und Stand

- Zweig: `feature/openlab`
- Letzter Commit vor dieser Datei: `b9b5f87` „OpenLab: Steckbrett mit Prüfung gegen den Schaltplan und 3D-Ansicht“
- CI: Der Workflow „Web-App“ läuft nur bei Push auf `main`, für diesen Zweig gibt es daher keinen CI-Lauf. Er enthält aber `npm run test:lab` vor dem Build. Lokal: Tests, Typprüfung und Build bestanden.
- `main` ist im Zweig vollständig enthalten, das Zusammenführen ist ohne Konflikte möglich.
- Bereit für `main`: aus meiner Sicht ja, mit der Einschränkung, dass die Windows-Exe noch nicht von Hand geprüft ist. Die offenen Meilensteine 8 und 9 sind in Doku und README als fehlend genannt.

## 7. Eigene Exe „OpenLab“

- Name: `OpenLab.exe` im Ordner `OpenLab`, als ZIP `OpenLab-Portable-<Version>.zip`. Portabel wie OpenSuite: Einstellungen im Ordner `Daten` daneben, keine Installation, nicht signiert (SmartScreen-Hinweis steht in `LIESMICH.txt`).
- Programm-id: `lab`. Bisher fehlte `lab` im Programmverzeichnis der Hauptprozess-Seite (`BUILTIN` in `electron/main.cjs`), OpenLab liess sich in der Desktop-App gar nicht öffnen. Dort ist jetzt nur diese eine Zeile dazugekommen, keine Solo-Logik.
- Direktstart: kommt über die Regel aus `main` (Exe heisst `OpenLab` → sucht `openlab`, dann `lab`). Solange `--solo` noch nicht in `main` und in diesem Zweig ist, öffnet `OpenLab.exe` den OpenSuite-Starter. `scripts/pack-openlab.mjs` erkennt das und schreibt den passenden Starttext in `LIESMICH.txt`. Nach dem Zusammenführen mit `main` neu bauen.
- Bauen: eigene Konfiguration `build/exe-lab.json` (electron-builder; ohne `programs/`, ohne ffmpeg, nur Sprachen de/en/fr/es), dann `node scripts/pack-openlab.mjs`. `package.json` ist unverändert.
  - Lokal unter Windows: `npx vite build`, dann `npx electron-builder --config build/exe-lab.json --win dir --x64`, dann `node scripts/pack-openlab.mjs`
- GitHub Actions: Workflow „OpenLab-Exe“ (`.github/workflows/openlab-exe.yml`) auf `windows-latest`, läuft bei Push auf `feature/openlab` und von Hand. Er prüft `npm run test:lab`, baut, packt und startet `OpenLab.exe --report` als Probe.
- Download: im Workflow-Lauf unter „Artifacts“ → `OpenLab-Portable` (30 Tage). Von Hand gestartet mit „entwurf“ angehakt kommt zusätzlich ein Entwurf-Release dazu, das nicht veröffentlicht wird; freigeben macht der Nutzer selbst.
- Wirklich getestet:
  - Hier unter Linux: Build mit `build/exe-lab.json` für Windows erzeugt `OpenLab.exe` (Electron 45.6.1, ZIP rund 160 MB), Packskript läuft.
  - Desktop-App unter Linux (Electron mit `--open=lab`): Fenster „Elektroniklabor – OpenSuite“ öffnet, Schaltung rechnet, keine Konsolenfehler.
  - Auf Windows: nichts. Den Workflow-Lauf konnte ich von hier nicht ansehen (kein Zugang zur GitHub-API). Ob die Startprobe auf Windows grün ist, steht im Lauf selbst.
- Offene Frage: Der Update-Hinweis von OpenSuite sucht `OpenSuite-Portable-*.zip`. Ob der Solo-Modus die Update-Prüfung abschaltet, entscheidet die Solo-Logik in `main`; sonst würde ein Update in `OpenLab` die ganze Suite einspielen.

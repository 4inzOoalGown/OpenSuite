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

1. Desktop-App (Electron) mit OpenLab einmal starten und prüfen; hier nicht getestet, weil Electron in der Arbeitsumgebung fehlt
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
- Bereit für `main`: aus meiner Sicht ja, mit der Einschränkung, dass die Desktop-App noch nicht von Hand geprüft ist. Die offenen Meilensteine 8 und 9 sind in Doku und README als fehlend genannt.

# OpenLab – virtuelles Elektroniklabor

OpenLab ist ein eigenes Programm der Suite (`src/modules/lab/`). Schaltungen werden im Schaltplan gezeichnet und mit einer echten Schaltungssimulation gerechnet; alle Messgeräte zeigen nur Werte aus dieser Rechnung. Schlägt die Rechnung fehl, zeigt OpenLab die Ursache und **keine** Messwerte.

Das Steuerungsprogramm **Schaltungen** (OpenCircuit, Stromlaufplan mit Schützen und Zeitrelais) bleibt unverändert und eigenständig.

## Aufbau

```
src/modules/lab/
  engine/        Simulationskern ohne Bildschirm (läuft im Web-Worker und unter Node)
    types.ts       Netzliste, Elemente, Analysen, Ergebnisse, Fehlercodes
    linalg.ts      LU-Zerlegung reell und komplex mit Spaltenpivotsuche
    topology.ts    Prüfung vor der Rechnung (Masse, schwebende Knoten, Maschen aus Quellen …)
    solver.ts      MNA, Newton-Raphson, Arbeitspunkt, Transient, AC, Bauteilmodelle
    waves.ts       Sinus und Puls, Knickpunkte
    models.ts      mitgelieferte Typen (Dioden, LEDs, Transistoren, OPV, Regler), .model-Karten
    spice.ts       SPICE-Netzliste schreiben und lesen
    measure.ts     Mittelwert, Effektivwert, Frequenz, FFT
    worker.ts, client.ts   Web-Worker und Aufrufer mit Zeitlimit und Abbruch
  model.ts       Schaltungsmodell (Bauteile, Leitungen, Tastköpfe) und Netzbildung
  parts.ts       Bauteilbibliothek: Anschlüsse, Parameter, Abbildung auf Netzlistenelemente
  readings.ts    Messwerte aus dem Ergebnis holen (Netz, Bauteil, Zeitpunkt, Zeiger)
  experiments.ts Versuche mit Rechnung, Rechenweg und Toleranz
  importer.ts    SPICE-Netzliste → Schaltplan (Bauteile mit Netzlabels verbunden)
  LabModule.tsx, Canvas.tsx, Library.tsx, Inspector.tsx, Instruments.tsx, symbols.tsx, lab.css
tests/lab/       numerische Prüfungen (node --test), Referenzdaten von ngspice
```

Das Schaltungsmodell ist von der Darstellung getrennt: Bauteile haben Position, Drehung und Parameter, die Netze entstehen erst in `connect()` aus Anschlusspunkten, Leitungen (auch T-Abzweige mitten auf einer Leitung), Masse und Netzlabels. Das Steckbrett (`breadboard.ts`) ist eine zweite Ansicht desselben Modells: Es speichert nur, wo welches Bauteil steckt, und wird gegen die Netze des Schaltplans geprüft.

## Rechenverfahren

**Modifizierte Knotenanalyse (MNA).** Unbekannte sind die Knotenspannungen und die Ströme durch Spannungsquellen, Spulen, Strommesser und gesteuerte Quellen. Das Gleichungssystem wird bei jedem Newton-Schritt neu aufgestellt und mit LU-Zerlegung und Spaltenpivotsuche gelöst. Eine Matrix gilt als singulär, wenn das Pivotelement unter 1e-13 × dem grössten ursprünglichen Betrag seiner Spalte liegt.

**Nichtlineare Bauteile** (Dioden, Transistoren, OPV, Regler, Motor, Relais, Netzgerät) werden mit Newton-Raphson linearisiert. Abbruch wie bei SPICE:

| Grösse | Wert |
|---|---|
| relative Toleranz `reltol` | 1e-4 |
| Spannung `vntol` | 1 µV |
| Strom `abstol` | 1 pA |
| höchstens Iterationen | 150 |
| `gmin` parallel zu jedem pn-Übergang | 1e-12 S |

Sperrschichtspannungen werden wie in SPICE begrenzt (`pnjlim`), MOSFET- und OPV-Eingänge schrittweise. Findet Newton keinen Arbeitspunkt, folgen Gmin-Stepping und danach Quellen-Stepping; das Ergebnis meldet, welches Verfahren nötig war. Relais und Strombegrenzung schalten in einer äusseren Schleife um, bis sich ihr Zustand nicht mehr ändert.

**Transientenanalyse.** Kondensatoren, Spulen, Transformator und Motor werden durch Begleitmodelle ersetzt: Trapezregel, beim ersten Schritt, nach Knickpunkten der Quellen und nach Schaltereignissen Rückwärts-Euler (verhindert Schwingen der Trapezregel). Die Schrittweite ist höchstens der eingestellte „max. Schritt“ und trifft jeden Knick einer Puls- oder Sinusquelle genau. Konvergiert ein Schritt nicht, wird er verworfen und mit einem Achtel wiederholt. **Es gibt keine Fehlerschätzung (LTE):** Die Genauigkeit steuert man über den maximalen Schritt (Faustregel: 1/50 der kleinsten Zeitkonstante oder Periode). Höchstens 200 000 Schritte, Zeitlimit 60 s im Worker. Mit „UIC“ beginnt die Rechnung ohne Arbeitspunkt mit den Anfangswerten der Kondensatoren und Spulen.

**AC-Analyse.** Linearisiert um den Arbeitspunkt (Kleinsignal): Leitwertmatrix aus der Jacobi-Matrix des Arbeitspunktes plus jω·C, 1/(jωL) und Gegeninduktivität, komplex gelöst. Sinusquellen wirken mit ihrem Scheitelwert Û∠φ, Quellen mit eigenem AC-Wert (aus SPICE) mit diesem. Effektivwerte = Scheitelwert/√2.

## Modellannahmen

| Bauteil | Modell | nicht nachgebildet |
|---|---|---|
| Widerstand, Lampe, NTC, LDR | linear; Lampe R = U²/P, NTC mit B-Wert, LDR R₁₀·(E/10 lx)^−γ | Kaltwiderstand der Lampe, Eigenerwärmung, Trägheit |
| Kondensator, Spule | ideal, Spule optional mit Wicklungswiderstand | ESR, Leckstrom, Sättigung |
| Transformator | zwei gekoppelte Spulen mit k, Wicklungswiderständen | Eisenverluste, Sättigung |
| Diode, Z-Diode, LED | Shockley mit IS, N, Durchbruch BV/IBV | Bahnwiderstand, Kapazitäten, Sperrverzögerung |
| Bipolartransistor | Ebers-Moll-Transport mit Early-Effekt (IS, BF, BR, NF, NR, VAF) | Kapazitäten, Bahnwiderstände, Hochstromeffekte |
| MOSFET | SPICE Level 1 (VTO, KP, LAMBDA), Bulk an Source | Body-Diode, Kapazitäten, Unterschwellstrom |
| OPV | U_aus = U_m + U_h·tanh(A·U_d/U_h), weich zwischen den Aussteuergrenzen | Frequenzgang (GBW), Slew-Rate, Eingangsströme, Versorgung |
| Spannungsregler | U_aus = min(U_soll, U_ein − U_dropout) (glatt), Ruhestrom | Strombegrenzung, Übertemperatur, Regeldynamik |
| Relais | Spule R-L, Kontakt bei Anzugsstrom, Abfall bei Abfallstrom (Hysterese) | Prellen, mechanische Schaltzeit |
| Sicherung | Kaltwiderstand, schmilzt in der Transientenanalyse bei ∫i²dt = I²t | Wärmeabfuhr, Lichtbogen, Kennlinientoleranz |
| Gleichstrommotor | u = R·i + L·di/dt + k·ω, J·dω/dt = k·i − B·ω − M_L | Bürsten, Sättigung, Haftreibung |
| Labornetzgerät | Konstantspannung, Umschaltung auf Konstantstrom bei der Grenze | Regeldynamik, Rückspeisung |
| Schalter, Taster | 0,01 Ω bzw. 1 GΩ | Prellen |

Eigene Typen: Diode, Transistoren und MOSFETs akzeptieren eine `.model`-Karte (Diode `IS N BV IBV`, NPN/PNP `IS BF BR NF NR VAF`, NMOS/PMOS Level 1 `VTO KP LAMBDA`). Andere Parameter werden ignoriert und gemeldet.

**Schutzeinrichtungen.** Sicherung und Strombegrenzung sind vereinfachte Lernmodelle. Ein Ergebnis von OpenLab ist **kein Nachweis** einer Abschaltbedingung, eines Schutzes gegen elektrischen Schlag oder einer normgerechten Installation (z. B. NIN). Für Leitungsschutz und Abschaltung gibt es das Programm „Berechnungen“ mit Rechenweg nach NIN.

## Prüfung vor der Rechnung und Fehlermeldungen

Die Netzliste wird vor jeder Rechnung geprüft. Fehler stoppen die Rechnung, Warnungen nicht:

| Code | Bedeutung |
|---|---|
| `empty` | keine Bauteile |
| `noground` | keine Masse |
| `badvalue` | Wert fehlt, ist null, negativ oder keine Zahl |
| `vshort` | Spannungsquelle oder Spule mit beiden Anschlüssen am selben Netz |
| `vloop` | Masche nur aus Spannungsquellen/Spulen (Element-Pfad wird genannt) |
| `floating` | Netzgruppe ohne Gleichstromweg zur Masse (mit UIC zählen Kondensatoren als Weg) |
| `dangling` | Warnung: Anschluss ohne Verbindung |
| `singular`, `nan`, `noconv`, `timestep` | Rechnung gescheitert (Matrix singulär, ungültige Zahl, Newton konvergiert nicht, Zeitschritt zu klein) |
| `badtran`, `toomany`, `badac` | ungültige Analyseeinstellungen |

Ein Klick auf eine Meldung im Register „Diagnose“ markiert die betroffenen Bauteile und Netze im Plan. Offene Anschlüsse sind im Plan rot.

## Genauigkeit und Prüfungen

`npm run test:lab` (Node 22 oder neuer, ohne Abhängigkeiten) rechnet 112 Prüfungen:

| Gruppe | Vergleich | Toleranz |
|---|---|---|
| Analytisch | Ohm, Reihe/Parallel, Teiler, Kirchhoff, RC laden/entladen, RL, gedämpfter RLC, Effektivwert, Resonanz/Güte/−3 dB, Tiefpass, Phase, Drehstrom Stern/Dreieck, Leistungsfaktor | 1e-9 relativ bis 0,2 % (Zeitbereich mit endlicher Schrittweite) |
| ngspice 42 | Diode, LED, NPN, PNP, MOSFET, invertierender OPV, Einweg-, Brückengleichrichter mit C, RLC-Transient, Transformator AC, Transistorverstärker AC | Arbeitspunkt 1e-4 relativ, Transient 1 % vom Maximum, AC 1e-3 vom Betrag |
| Fehlerfälle | schwebende Knoten, keine Masse, Maschen aus Quellen, Kurzschluss, ungültige Werte und Analysen; nach einem Fehler keine Messwerte | exakt (Code) |
| Bauteile | Z-Diode, Netzgerät CV/CC, Regler mit Dropout, Motor Drehzahl und Hochlauf, Sicherung I²t-Zeit, Relais-Anzugszeit, Transformator | analytisch, 1e-9 relativ bis 2 % |
| SPICE | Zahlen mit Vorsätzen, Hin- und Rückweg, nicht unterstützte Elemente | exakt |
| Import | jede Referenzschaltung als Schaltplan nachgebaut rechnet gleich wie die Netzliste | 1e-6 |
| Versuche | jeder Versuch baut, rechnet und liegt in seiner Toleranz | 0,5 % (Brummspannung 15 %, Näherungsformel) |
| Steckbrett | jeder Versuch wird automatisch fehlerfrei gesteckt; verkehrt gesteckte Diode, fehlende Brücke, Kurzschluss, doppelt belegtes Loch, Beinchenfolge des Transistors, Warnung bei Netzspannung, Farbringe | exakt |

Die ngspice-Werte liegen in `tests/lab/reference/ngspice.json` (erzeugt mit `node tests/lab/make-reference.ts`, braucht ngspice). Die CI braucht ngspice deshalb nicht.

## ngspice: Bewertung

Geprüft wurde, ngspice als WebAssembly einzubinden (z. B. das Paket `eecircuit-engine`). Entschieden wurde für einen eigenen Rechenkern und ngspice als Referenz:

- **Portabel und offline:** Der Kern ist reines TypeScript (Worker gebündelt rund 26 kB), läuft im Browser, in der Desktop-App und vom USB-Stick, ohne mehrere MB WASM und ohne native Abhängigkeiten.
- **Interaktiv:** Schalter, Taster, Potentiometer und Regler rechnen sofort neu; Relais, Sicherung, Netzgerät und Motor haben Zustände und Ereignisse, die das Bild direkt nutzt.
- **Nachvollziehbar:** Jedes Modell ist kurz, dokumentiert und für Lernende erklärbar.
- **Geprüft gegen ngspice:** Die Referenztests vergleichen mit ngspice 42.

Ein optionaler ngspice-WASM-Rechner für vollständige SPICE-Modelle (Level 2/3, BSIM, Unterschaltungen) bleibt möglich, weil Netzliste und Ergebnisformat getrennt sind.

## Netzlisten

- **Export** (`SPICE`): ngspice/LTspice-kompatibel. OPV und Regler als B-Quelle, Transformator als zwei Spulen mit K-Kopplung. Relaiskontakte, Netzgerät und Sicherung werden vereinfacht exportiert, der Motor nicht; Hinweise erscheinen in der Statuszeile.
- **Import** (`Öffnen` mit `.cir`, `.net`, `.sp`): R, C, L, V und I (DC, AC, SIN, PULSE), E, K (zwei Spulen → Transformator), D, Q, M (Level 1, W/L), `.model`, `.op`, `.tran`, `.ac dec`, Folgezeilen mit `+`. Jedes Element wird als Bauteil platziert und über Netzlabels verbunden. Nicht unterstützte Elemente (z. B. Unterschaltungen `X`) werden gemeldet, nicht stillschweigend weggelassen.
- **Projekt** (`Speichern`): `.openlab.json` mit Bauteilen, Leitungen, Tastköpfen, Analyse und Steckbrett. Die aktuelle Schaltung wird zusätzlich automatisch in den Einstellungen gespeichert.

## Messgeräte

| Gerät | Quelle der Werte |
|---|---|
| Oszilloskop | 4 Kanäle (Tastköpfe, Spannung oder Strom eines Bauteils), V/div und s/div in 1-2-5, Offset, AC-Kopplung, Trigger aus/Auto/Normal mit Pegel und Flanke, Cursor A/B mit Δt und 1/Δt, Messwerte Uss, Mittel, Effektivwert, Frequenz |
| Multimeter | V und A Gleich (Mittelwert) und Wechsel (Echt-Effektivwert des Wechselanteils), Ω (eigene Rechnung mit 1 mA Messstrom, Quellen ausgeschaltet), Hz; Messzeit wählbar, endet am Zeitpunkt im Plan |
| Stromzange | Multimeter A ⎓/A ~ um ein Bauteil |
| Frequenzzähler | Multimeter Hz und Oszilloskop-Messwerte |
| Leistung (Wattmeter) | je Bauteil U, I, P (Mittelwert von u·i), S, λ; in der AC-Analyse P, Q, S |
| Bode-Plotter | Betrag und Phase aus der AC-Analyse, Bezug wählbar, Maximum, −3-dB-Punkte, Bandbreite, Güte |
| Spektrum | FFT mit Hann-Fenster über einen wählbaren Teil der Simulation, Harmonische, THD |
| Netzgerät, Funktionsgenerator | als Bauteile mit Strombegrenzung bzw. Ausgangswiderstand |

## Steckbrett und 3D

Über dem Arbeitsbereich wird zwischen **Schaltplan**, **Steckbrett** und **3D** umgeschaltet. Alle drei zeigen dieselbe Schaltung; gerechnet wird immer der Schaltplan.

- **Brett**: 30 Spalten (wächst bei Bedarf), Reihen a–e und f–j mit je fünf verbundenen Löchern pro Spalte, getrennt durch den Mittelsteg, oben und unten je eine Plus- und Minusschiene über die ganze Länge. Rastermass 2,54 mm.
- **Bauteile**: zweibeinige Bauteile (R, C, L, Dioden, LED, Schalter, Taster, Sicherung, NTC, LDR) mit frei setzbaren Beinchen; Transistoren im TO-92-Gehäuse mit der Beinchenfolge E-B-C bzw. S-G-D; Regler im TO-220 (IN, GND, OUT); Potentiometer (1, S, 2); OPV als DIP-8 über dem Mittelsteg (Pin 1 Ausgang, 2 −, 3 +). Quellen, Messgeräte, Transformator, Relais, Lampe und Motor stehen als Geräte neben dem Brett und werden mit Laborkabeln angeschlossen. Masse-Symbole und Netzlabels haben kein Gegenstück auf dem Brett.
- **Prüfung**: Für jedes Netz des Schaltplans wird geprüft, ob alle zugehörigen Anschlüsse auf dem Brett verbunden sind (Verbindung fehlt), ob ein Streifen oder eine Brücke verschiedene Netze verbindet (falsche Verbindung), ob gepolte Bauteile verkehrt stecken, ob ein Loch doppelt belegt ist und ob alles gesteckt ist. Ungepolte Bauteile dürfen beliebig herum stecken. Elkos werden als gepolt gezeichnet (Streifen = Minus, Anschluss 2); liegt der Minuspol in der Rechnung über dem Pluspol, erscheint eine Warnung, die Rechnung selbst behandelt den Kondensator ideal.
- **Messwerte**: Leuchten von LED und Lampe, Schalterstellung und die Spannungen beim Überfahren eines Lochs kommen aus der Simulation des Schaltplans und werden nur angezeigt, wenn das Steckbrett ohne Fehler dem Schaltplan entspricht.
- **Spannung**: Quellen über 50 V Wechsel- oder 120 V Gleichspannung und Spannungen über 60 V auf dem Brett werden angemahnt. Das Steckbrett ist eine Veranschaulichung, kein Aufbauvorschlag; Netzspannung gehört nicht auf ein Steckbrett. Die Prüfung sagt nichts über Schutzmassnahmen oder die Zulässigkeit eines echten Aufbaus aus.
- **Automatisch stecken** legt Masse auf die Minusschiene und ein Versorgungsnetz (Plus einer Gleichspannungsquelle oder Kathoden eines Gleichrichters) auf die Plusschiene, gibt jedem weiteren Netz eine Spalte und verbindet zusätzliche Spalten mit Drahtbrücken. Das Ergebnis wird für alle Versuche in den Tests geprüft. Versuche ohne gespeichertes Steckbrett werden beim ersten Öffnen der Ansicht automatisch gesteckt.
- **Bedienen**: Bauteil ziehen (alle Beinchen wandern mit), ausgewähltes zweibeiniges Bauteil an den Beinchen ziehen, `R` dreht, `Entf` zieht ab (das Bauteil bleibt im Schaltplan), `W` Drahtbrücke von Loch zu Loch, Schalter per Klick, Taster per gedrückter Maustaste. Nicht gesteckte Bauteile stehen in der Ablage.
- **3D**: three.js-Ansicht desselben Steckbretts zum Drehen und Zoomen, vereinfachte Bauteilformen, LED und Lampe leuchten nach der Simulation.

## Stand der Meilensteine

| Nr. | Meilenstein | Stand |
|---|---|---|
| 1 | Schaltungsmodell und numerische Validierung | fertig (Modell, Netzbildung, 112 Prüfungen) |
| 2 | Gleichstromrechnung | fertig |
| 3 | Schaltplan-Editor | fertig: Ziehen und Ablegen, Leitungen mit T-Abzweigen, Raster, Drehen/Spiegeln, Zoom/Verschieben, Rückgängig, Eigenschaften, Spannungsfarben, Stromfluss, Netz hervorheben, Kopieren/Einfügen |
| 4 | AC und Transient | fertig (ohne Fehlerschätzung der Schrittweite, siehe oben) |
| 5 | Messgeräte | fertig bis auf den Logikanalysator (braucht Meilenstein 8) |
| 6 | SPICE-Bauteile | teilweise: `.model` für D, BJT, MOSFET Level 1; Netzlisten hin und zurück; keine Unterschaltungen, keine höheren MOSFET-Level |
| 7 | Steckbrett | fertig: 2D-Editor, automatisches Stecken, Prüfung gegen den Schaltplan, schlanke 3D-Ansicht (siehe oben) |
| 8 | Digitale Logik | offen (Logikgatter und digitale ICs fehlen noch in der Bibliothek) |
| 9 | Arduino | offen; kommt erst mit einem echten AVR-Emulator, ohne nachgeahmtes Verhalten |
| 10 | Versuche | 14 Versuche mit Rechnung, Rechenweg und Vergleich, 3 Beispielschaltungen |
| 11 | Leistung und Bedienung | Rechnung im Worker, Nachrechnen nach jeder Änderung, Verlauf abspielen |
| 12 | Einbindung und Tests | Programmliste, Symbol, `npm run test:lab`, CI-Schritt |

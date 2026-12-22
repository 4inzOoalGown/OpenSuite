Portable Version: ZIP entpacken, Ordner `OpenSuite` auf den USB-Stick kopieren, `OpenSuite.exe` starten. Ab 0.6.1 kommt das Update automatisch (beim Start „Update verfügbar“).

**Web-App (Handy, Browser, offline):** https://4inzooalgown.github.io/OpenSuite/

**Neu in 0.11: 30 Open-Apps erweitert**
- **Dateien und Dokumente:** OpenSearch und OpenIndex suchen auch im Inhalt, auch in E-Mails und E-Books. OpenRecover rettet mehr Dateiarten, OpenBackup vergleicht Stände, OpenClean zeigt, was Platz braucht.
- **Planen:** OpenSchema mit Bausteinen und Änderungsständen, OpenCable mit Trommeln, Montagestand und Etiketten, OpenBIM mit Mengenlisten, Raumliste und Modellvergleich.
- **Technik:** OpenDNS lässt sich kurz pausieren und zeigt, warum etwas gesperrt ist. OpenNet prüft die Verbindung Schritt für Schritt. OpenCalc rechnet auch für Elektroauto, Batterie und Solar.
- **Alltag und 3D:** OpenTranslate übersetzt Excel und PowerPoint, OpenVault übernimmt Passwörter aus Browsern, OpenMesh3D teilt grosse Modelle für den Drucker, OpenPrint rechnet die Kosten pro Druck aus.
- Alles aus 0.10 bis 0.10.3 ist mit dabei. Die Beispielschaltungen in OpenSchema hat keine Elektrofachperson geprüft.

**Neu in 0.10.3**
- **Garage-Verknüpfung (OpenOBD und OpenGarage):** Fehlercodes, BMW-Fehler, Codierwerte und ein gemeldeter Kilometerstand landen nach dem Auslesen von selbst beim Auto mit derselben VIN. Ist das Auto unbekannt oder meldet es keine VIN, fragt OpenGarage, welches es war. Werte vom Simulator werden nie übergeben. Mit einem echten Adapter ist das noch nicht getestet.

**Neu in 0.10.2**
- **BMW-Fehler aus allen Steuergeräten (OpenOBD):** liest auch Airbag, ABS, Getriebe, Licht und alle anderen Steuergeräte, die antworten. Für die BMW E-Reihe mit CAN wie den X5 E70. Es wird nur gelesen, nichts gelöscht, und zu den Codes gibt es keine Beschreibungen. Bisher nur mit dem Simulator getestet, noch nicht am Auto.

**Neu in 0.10.1**
- **Codierwerte auslesen (OpenOBD):** liest die Codierwerte der Steuergeräte, speichert sie mit Datum und vergleicht zwei Auslesungen. Für den BMW X5 E70 und, eingeschränkt, den Peugeot 206. Es wird nur gelesen. Bisher nur mit dem Simulator getestet, noch nicht am Auto.

**Neu in 0.10**
- **32 Open-Apps eingebaut:** OpenDisk, OpenVault, OpenBackup, OpenMonitor, OpenPhoto und die anderen starten direkt aus der Bibliothek. Statt über 30 einzelner Programme gibt es nur noch OpenSuite.
- **Dunkles Design:** neu gestaltet, auch für die Open-Apps. Umschalten mit dem Knopf oben rechts.
- **Garage und Teilelager auf dem Handy:** in der Web-App, auch ohne Internet. Daten lassen sich als Datei zwischen Handy und PC austauschen.
- **3D ohne passenden Grafiktreiber:** 3D-Druck, IFC-Modelle und Trassenplaner bleiben nicht mehr leer.
- **Behoben:** kaputte Zeile bei CAD-Dateien im Dateikonverter, abgeschnittene Leiste bei IFC-Modellen, doppelte Bildlaufleisten, leere Angaben in der PC-Analyse.

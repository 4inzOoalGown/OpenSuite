---
name: ui-politur
description: Oberfläche eines Moduls überprüfen und verbessern - Abstände, Farben, Texte, Hell/Dunkel, leere Zustände, Fehlermeldungen, Bedienbarkeit. Verwenden bei "sieht nicht gut aus", "schöner machen", "UI", "Design", "aufräumen", "unübersichtlich".
---

# Oberfläche verbessern

## Erst ansehen, dann ändern
`npm run dev`, Modul öffnen. Liste machen, was stört, wichtigstes zuerst. Nur das ändern, nicht das ganze Modul neu gestalten.

## Prüfliste
- **Farben und Masse nur aus `src/suite/theme.css`:** `--bg`, `--surface`, `--surface2`, `--ink`, `--mute`, `--line`, `--accent`, `--ok`, `--bad`, `--warn`, Radien `--r-sm`/`--r`/`--r-lg`, Schriften `--font`/`--font-label`. Keine festen Hex-Farben im Modul, sonst bricht das dunkle Design.
- **Hell und dunkel** beide ansehen.
- **Hierarchie:** pro Ansicht eine Hauptaktion mit `--accent`, der Rest zurückhaltend.
- **Abstände:** einheitlich, an benachbarten Modulen orientieren. Bestehende Klassen wiederverwenden statt neue erfinden.
- **Texte:** Deutsch, kurz, Verben auf Knöpfen ("Speichern", "Als PDF"), keine englischen Reste, keine Fachsprache der Programmierung ("Promise rejected").
- **Zustände:** leer (was tun?), lädt (Fortschritt bei langen Arbeiten, mit Abbrechen), Fehler (was ist passiert, was kann ich tun), Erfolg (wo liegt die Datei? Knopf "Ordner öffnen").
- **Eingaben:** Ziehen und Ablegen von Dateien, Tastatur (Enter, Esc), sinnvolle Vorgaben, Eingaben bleiben nach Neustart (`moduleSettings`).
- **Schmales Fenster:** nichts abgeschnitten, kein waagrechter Bildlauf.
- **Barrierefreiheit:** Kontrast reicht, Knöpfe sind `<button>`, Bilder haben `alt`, Fokus sichtbar.
- **Browser-Version:** Desktop-Funktionen sind ausgegraut mit Hinweis statt kaputt.

## Abschluss
Vorher/Nachher kurz beschreiben, `npm run typecheck`, `npm run build`.

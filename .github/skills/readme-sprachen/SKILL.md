---
name: readme-sprachen
description: README auf Deutsch schreiben oder ändern und die Übersetzungen README.en.md, README.es.md, README.fr.md nachziehen. Verwenden bei "README", "Doku", "übersetzen", "Englisch/Französisch/Spanisch", "Beschreibung aktualisieren".
---

# README und Übersetzungen

`README.md` (Deutsch) ist die Vorlage. `README.en.md`, `README.es.md`, `README.fr.md` folgen ihr.

## Schreiben
- Aus Sicht der Nutzer: was man damit machen kann, nicht wie es intern gebaut ist.
- Kurze Sätze, Tabellen und Listen wie im bestehenden README. Keine Werbesprache ("nahtlos", "leistungsstark", "revolutionär"), keine Emoji-Ketten.
- Schweizer Schreibweise im Deutschen ("ss" statt "ß").
- Fachbegriffe aus der Branche beibehalten (Pendenzen, Offerte, Baustelle, KNX, DXF).

## Übersetzen
1. `git diff README.md` ansehen: nur die geänderten Abschnitte übersetzen, nicht alles neu schreiben.
2. Gleiche Überschriften-Reihenfolge, gleiche Tabellenzeilen, gleiche Links und Bilder in allen vier Dateien.
3. Namen von Programmen und Knöpfen so lassen, wie sie in der Oberfläche heissen (die App ist deutsch), bei Bedarf Übersetzung in Klammern: "**Sprache zu Text** (speech to text)".
4. Sprachumschalter oben in jeder Datei prüfen (Links auf die anderen drei).
5. Zum Schluss vergleichen:
```bash
for f in README*.md; do echo "$f: $(grep -c '^## ' $f) Abschnitte, $(grep -c '^|' $f) Tabellenzeilen"; done
```
Die Zahlen müssen überall gleich sein.

## Commit
Eine Zeile, z. B. "README: Netzwerk-Werkzeuge". Siehe Skill `git-commit`.

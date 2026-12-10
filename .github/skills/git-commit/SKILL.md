---
name: git-commit
description: Änderungen committen, pushen, Branch oder Pull Request anlegen. Verwenden bei "commit", "push", "hochladen", "auf GitHub", "PR", "Pull Request", "Git-Verlauf aufräumen".
---

# Commit, Push und Pull Request

## Vor dem ersten Commit im Repo
```bash
git config user.name "4inzOoalGown"
git config user.email "254850417+4inzOoalGown@users.noreply.github.com"
```
Nie die private E-Mail-Adresse verwenden.

## Commit-Nachricht
- Genau eine Zeile, höchstens etwa 60 Zeichen.
- So, wie ein Mensch sie schreibt: "Fix Absturz beim Start", "Netzwerk: Port-Prüfung", "README auf 0.9".
- Kein Körper, keine Aufzählung, keine Begründung.
- Keine `Co-authored-by`-, `Generated-by`- oder Session-Zeilen. Kein Hinweis auf Copilot oder KI.

Gut:
```
Baustellenfotos: Datum ins Bild stempeln
```
Schlecht:
```
feat(photos): add date stamping functionality

- Implemented date overlay rendering
- Added settings toggle
Co-authored-by: Copilot <...>
```

## Ablauf
1. `git status` und `git diff --stat` ansehen. Nur Dateien committen, die zur Aufgabe gehören. Keine `node_modules/`, `dist/`, `release/`, `programs/`, Logs, Screenshots oder Testdateien aus `.gitignore`.
2. Keine Geheimnisse committen (Passwörter, Tokens, `.env`). Bei Verdacht stoppen und fragen.
3. Vorher `npm run typecheck` und `npm run build`. Schlägt etwas fehl: nicht committen, Fehler melden.
4. Lieber mehrere kleine Commits mit je einer Zeile als ein grosser.
5. Pushen erst, wenn ich es sage. Kein `--force` auf `main` ohne Rückfrage.

## Pull Request
- Titel: eine kurze Zeile wie eine Commit-Nachricht.
- Beschreibung: zwei, drei Sätze, was sich ändert und wie getestet wurde. Keine KI-Signatur, kein Emoji-Block.

## Verlauf schon falsch?
Falls alte Commits einen falschen Autor oder lange KI-Nachrichten haben: zuerst fragen, dann mit `git rebase` bzw. `git filter-repo` umschreiben und mit `--force-with-lease` pushen.

# Regeln für dieses Repo

## Sprache
- Mit mir auf Deutsch schreiben, kurz und direkt.
- Texte in der Oberfläche auf Deutsch (Schweizer Schreibweise: "ss" statt "ß", z. B. "Masse", "Grösse").
- Code-Bezeichner dürfen Englisch oder Deutsch sein, so wie im umliegenden Code.

## Code
- Keine erklärenden Kommentare. Höchstens ein kurzes Etikett, was etwas ist (`// Export`, `// Vorschau`). Keine Absätze, keine "weil"-Erklärungen, keine Schrittlisten. Docstrings: eine kurze Zeile oder keine.
- Erklärungen gehören in die Antwort im Chat oder ins README, nicht in den Code.
- Stil des bestehenden Codes übernehmen: TypeScript, React mit Funktionskomponenten und Hooks, kompakte Zeilen, keine neuen Bibliotheken ohne Rückfrage.
- Nichts umbauen, was nicht zur Aufgabe gehört.
- Electron-Projekte: Alles, was Node, Dateisystem oder Programme braucht, geht über den Preload (in OpenSuite `desktop` aus `src/suite/platform.ts`), nie direkt im Renderer.

## Git
- Commit-Nachrichten: eine kurze Zeile, wie ein Mensch sie schreibt ("Fix PDF-Export", "QR-Codes: WLAN-Vorlage"). Kein Text darunter, keine Aufzählungen.
- Autor und Committer nur `4inzOoalGown <254850417+4inzOoalGown@users.noreply.github.com>`. Keine `Co-authored-by`-Zeilen, keine Hinweise auf KI oder Copilot, auch nicht in Pull Requests.

## Fertig heisst
- Die Prüfbefehle aus `package.json` (typecheck, build, test) laufen ohne Fehler.
- Ehrlich sagen, was getestet wurde und was nicht.

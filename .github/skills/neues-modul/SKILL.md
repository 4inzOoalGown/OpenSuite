---
name: neues-modul
description: Neues Programm/Modul in OpenSuite (oder einem anderen Open*-Projekt mit gleichem Aufbau) anlegen, ein geplantes Modul fertig bauen oder ein Modul umbenennen. Verwenden bei "neues Modul", "neues Programm", "neues Werkzeug", "Tool hinzufügen".
---

# Neues Modul anlegen

Ein Modul = ein Eintrag in `src/suite/modules.tsx` + ein Ordner `src/modules/<id>/`.

## 1. Ordner und Komponente
```
src/modules/<id>/
  <Name>Module.tsx   Oberfläche, default export
  <id>.ts            Logik ohne React (rechnen, parsen, umwandeln)
```
- Logik in die `.ts`-Datei, damit sie testbar und im Browser ohne UI nutzbar ist.
- Gemeinsames liegt in `src/modules/shared/` (Speichern, HEIC, 3D-Viewer, Diktieren). Erst dort suchen, bevor etwas neu gebaut wird.
- Vorlage zum Abschauen: `src/modules/qr/` (klein und vollständig).

## 2. Eintrag in `modules.tsx`
```ts
{
  id: '<id>', name: '<Anzeigename>', title: '<Fenstertitel>', icon: '<icon>', group: 'Alltag',
  blurb: 'Ein Satz, was es macht.', hue: 210,
  features: ['Punkt 1', 'Punkt 2', 'Punkt 3', 'Punkt 4'],
  component: lazy(() => import('../modules/<id>/<Name>Module')),
},
```
- `group`: eine von `'Dateien' | 'Planen & Bauen' | 'Technik' | 'Alltag' | '3D'`.
- `desktopOnly: true`, wenn es ohne Electron nicht geht (Dateisystem, Netzwerk, externe Programme).
- `icon`: einen vorhandenen Namen aus `src/suite/icons.tsx` nehmen oder dort ein neues SVG ergänzen.
- `hue`: Farbton, der sich von den Nachbarn in derselben Gruppe unterscheidet.
- Noch nicht fertig? Statt `component` ein `planned: [...]` mit den vorgesehenen Funktionen.

## 3. Einstellungen merken
```ts
const saved = moduleSettings<Saved>('<id>', DEFAULTS);
useEffect(() => { setModuleSettings<Saved>('<id>', state); }, [state]);
```
Passwörter und andere Geheimnisse nie speichern.

## 4. Browser und Desktop
- `isDesktop` / `desktop` aus `src/suite/platform.ts` verwenden.
- Im Browser einen sinnvollen Ersatz anbieten (Download statt "in Ordner speichern", ZIP statt Ordner) oder einen klaren Hinweis zeigen.
- Braucht das Modul neue Desktop-Funktionen: Skill `desktop-funktion`.

## 5. Oberfläche
- Farben, Abstände, Radien nur über die CSS-Variablen aus `src/suite/theme.css` (`--surface`, `--ink`, `--accent`, `--r`, …). Hell und dunkel prüfen.
- Texte auf Deutsch, kurz. Zustände leer, lädt, Fehler einbauen.

## 6. Abschliessen
- `npm run typecheck`, `npm run build`.
- README: Zeile in der Tabelle "Die Programme", bei Bedarf Abschnitt unter "Im Detail". Danach Skill `readme-sprachen` für en/es/fr.
- Kommt das Programm in die portable Version: Liste in `scripts/make-portable.mjs` (LIESMICH-Text) ergänzen.

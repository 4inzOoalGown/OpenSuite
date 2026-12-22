const en = {
  catalogue: 'Calculations', search: 'Search calculations', noMatch: 'No calculation matches the search.',
  newProject: 'New project', save: 'Save', saveAs: 'Save as new', duplicate: 'Duplicate', exportPdf: 'Export PDF', example: 'Example values', clear: 'Clear',
  settings: 'Settings', shortcuts: 'Keyboard shortcuts', projectPanel: 'Project panel',
  inputs: 'Inputs', variant: 'Variant', name: 'Name', namePlaceholder: 'Name of the calculation', notes: 'Notes', notesPlaceholder: 'Notes for this calculation',
  unit: 'Unit', addValue: 'Add value', removeValue: 'Remove value {n}', value: 'Value',
  result: 'Calculation', enterValues: 'Enter the given values', enterValuesHint: 'The steps appear as soon as all values are entered. Use "Example values" to see a worked example.',
  missing: 'Missing', invalidInputs: 'Check the inputs',
  project: 'Project', noProject: 'No project', noProjects: 'No projects yet. Create a project to save calculations.', projectNotes: 'Project notes', projectNotesPlaceholder: 'Notes for the whole project',
  entries: 'Saved calculations', noEntries: 'No saved calculations in this project.', colName: 'Name', colCalc: 'Calculation', colModified: 'Modified',
  open: 'Open', delete: 'Delete', rename: 'Rename', duplicateProject: 'Duplicate project', deleteProject: 'Delete project', renameProject: 'Rename project',
  projectName: 'Project name', create: 'Create', cancel: 'Cancel', ok: 'OK', close: 'Close',
  deleteEntryTitle: 'Delete calculation?', deleteEntryBody: '"{name}" is removed from the project. This cannot be undone.',
  deleteProjectTitle: 'Delete project?', deleteProjectBody: '"{name}" and its {n} calculations are deleted. This cannot be undone.',
  discardTitle: 'Discard changes?', discardBody: 'The current calculation has unsaved changes.', discard: 'Discard',
  copyOf: '{name} (copy)',
  saved: 'Saved', savedTo: 'Saved in {project}', unsaved: 'Unsaved changes', notSaved: 'Not saved in a project', brokenProjects: '{n} project files could not be read',
  exportTitle: 'Export PDF', scope: 'Content', scopeProject: 'Whole project ({n} calculations)', scopeEntry: 'This calculation only', file: 'File', browse: 'Browse',
  exportLang: 'Language of the PDF', exportNeedsProject: 'Save the calculation in a project first.', exportUnsaved: 'Unsaved changes are not included. Save first (Ctrl+S).',
  exported: 'PDF exported', exportedText: '{path} · {pages} pages · {size}', overwriteTitle: 'Replace file?', overwriteBody: '{path} already exists.', replace: 'Replace', export: 'Export',
  desktopOnly: 'Only available in the desktop app; enter the path in the field.',
  language: 'Language', theme: 'Theme', 'theme.system': 'Follow system', 'theme.light': 'Light', 'theme.dark': 'Dark',
  digits: 'Significant digits of results', digitsHint: 'Applies to final results; the steps keep 6 digits and money is always rounded to 0.01.',
  failed: 'Action failed',
  'sc.search': 'Search calculations', 'sc.prevnext': 'Previous / next calculation', 'sc.save': 'Save calculation in the project', 'sc.saveAs': 'Save as a new calculation',
  'sc.duplicate': 'Duplicate the saved calculation', 'sc.export': 'Export PDF', 'sc.example': 'Fill in example values', 'sc.newProject': 'New project',
  'sc.toggleProject': 'Show or hide the project panel', 'sc.settings': 'Settings', 'sc.help': 'This list',
  status: '{n} calculations available',
  tabSteps: 'Steps', tabWhatIf: 'What if', tabCompare: 'Compare', views: 'Views', vary: 'Vary', range: 'Range', from: 'from', to: 'to', points: 'Points', auto: 'automatic', resultPick: 'Result', csv: 'Export CSV', csvTitle: 'Export CSV', csvExported: 'CSV exported', csvExportedText: '{path} · {rows} rows', csvExists: 'The file already exists and was not changed. A new name is suggested; export again to use it.', nothingToVary: 'This variant of the calculation has no value that can be varied.', sweepHint: 'The other values stay as entered on the left. Leave the range empty to set it automatically.', noPoints: 'No point in this range gives a result', gap: 'no result', currentIs: 'Current: {v}', currentOutside: 'The current value {v} is outside the range.', currentRow: 'current', gaps: '{n} of {m} points have no result; the reason is in the table.', chartLabel: '{y} against {x}', noteCol: 'Note', variantN: 'Variant {n}', calcKind: 'Kind of calculation', addVariant: 'Add variant', addCurrent: 'Add current inputs', removeVariant: 'Remove {name}', newComparison: 'New comparison', saveComparison: 'Save comparison', comparisonName: 'Name of the comparison', comparisonDefault: 'Comparison: {name}', variantName: 'Name of variant {n}', reference: 'Reference', compareHint: 'The first variant is the reference. Marked cells differ from it.', comparisons: 'Saved comparisons', scopeComparison: 'This comparison only', deleteComparisonTitle: 'Delete comparison?', discardComparison: 'The current comparison has unsaved changes.', formulas: 'Formulas', differs: 'differs', comparisonNotes: 'Notes for this comparison', colorBands: 'Resistor with its colour bands',
} as const;

export type Key = keyof typeof en;

const de: Record<Key, string> = {
  catalogue: 'Berechnungen', search: 'Berechnungen suchen', noMatch: 'Keine Berechnung passt zur Suche.',
  newProject: 'Neues Projekt', save: 'Speichern', saveAs: 'Als neu speichern', duplicate: 'Duplizieren', exportPdf: 'PDF exportieren', example: 'Beispielwerte', clear: 'Leeren',
  settings: 'Einstellungen', shortcuts: 'Tastenkürzel', projectPanel: 'Projektbereich',
  inputs: 'Eingaben', variant: 'Variante', name: 'Name', namePlaceholder: 'Name der Berechnung', notes: 'Notizen', notesPlaceholder: 'Notizen zu dieser Berechnung',
  unit: 'Einheit', addValue: 'Wert hinzufügen', removeValue: 'Wert {n} entfernen', value: 'Wert',
  result: 'Berechnung', enterValues: 'Gegebene Werte eingeben', enterValuesHint: 'Der Rechenweg erscheint, sobald alle Werte eingegeben sind. Mit «Beispielwerte» sehen Sie ein durchgerechnetes Beispiel.',
  missing: 'Fehlt', invalidInputs: 'Eingaben prüfen',
  project: 'Projekt', noProject: 'Kein Projekt', noProjects: 'Noch keine Projekte. Legen Sie ein Projekt an, um Berechnungen zu speichern.', projectNotes: 'Projektnotizen', projectNotesPlaceholder: 'Notizen zum ganzen Projekt',
  entries: 'Gespeicherte Berechnungen', noEntries: 'In diesem Projekt sind keine Berechnungen gespeichert.', colName: 'Name', colCalc: 'Berechnung', colModified: 'Geändert',
  open: 'Öffnen', delete: 'Löschen', rename: 'Umbenennen', duplicateProject: 'Projekt duplizieren', deleteProject: 'Projekt löschen', renameProject: 'Projekt umbenennen',
  projectName: 'Projektname', create: 'Anlegen', cancel: 'Abbrechen', ok: 'OK', close: 'Schliessen',
  deleteEntryTitle: 'Berechnung löschen?', deleteEntryBody: '«{name}» wird aus dem Projekt entfernt. Dies kann nicht rückgängig gemacht werden.',
  deleteProjectTitle: 'Projekt löschen?', deleteProjectBody: '«{name}» und seine {n} Berechnungen werden gelöscht. Dies kann nicht rückgängig gemacht werden.',
  discardTitle: 'Änderungen verwerfen?', discardBody: 'Die aktuelle Berechnung hat ungespeicherte Änderungen.', discard: 'Verwerfen',
  copyOf: '{name} (Kopie)',
  saved: 'Gespeichert', savedTo: 'In {project} gespeichert', unsaved: 'Ungespeicherte Änderungen', notSaved: 'Nicht in einem Projekt gespeichert', brokenProjects: '{n} Projektdateien konnten nicht gelesen werden',
  exportTitle: 'PDF exportieren', scope: 'Inhalt', scopeProject: 'Ganzes Projekt ({n} Berechnungen)', scopeEntry: 'Nur diese Berechnung', file: 'Datei', browse: 'Durchsuchen',
  exportLang: 'Sprache des PDF', exportNeedsProject: 'Speichern Sie die Berechnung zuerst in einem Projekt.', exportUnsaved: 'Ungespeicherte Änderungen sind nicht enthalten. Zuerst speichern (Ctrl+S).',
  exported: 'PDF exportiert', exportedText: '{path} · {pages} Seiten · {size}', overwriteTitle: 'Datei ersetzen?', overwriteBody: '{path} ist bereits vorhanden.', replace: 'Ersetzen', export: 'Exportieren',
  desktopOnly: 'Nur in der Desktop-App verfügbar; geben Sie den Pfad im Feld ein.',
  language: 'Sprache', theme: 'Darstellung', 'theme.system': 'Wie System', 'theme.light': 'Hell', 'theme.dark': 'Dunkel',
  digits: 'Signifikante Stellen der Ergebnisse', digitsHint: 'Gilt für Endergebnisse; der Rechenweg zeigt 6 Stellen, Geldbeträge werden immer auf 0.01 gerundet.',
  failed: 'Aktion fehlgeschlagen',
  'sc.search': 'Berechnungen suchen', 'sc.prevnext': 'Vorherige / nächste Berechnung', 'sc.save': 'Berechnung im Projekt speichern', 'sc.saveAs': 'Als neue Berechnung speichern',
  'sc.duplicate': 'Gespeicherte Berechnung duplizieren', 'sc.export': 'PDF exportieren', 'sc.example': 'Beispielwerte einsetzen', 'sc.newProject': 'Neues Projekt',
  'sc.toggleProject': 'Projektbereich ein- oder ausblenden', 'sc.settings': 'Einstellungen', 'sc.help': 'Diese Liste',
  status: '{n} Berechnungen verfügbar',
  tabSteps: 'Rechenweg', tabWhatIf: 'Was wäre, wenn', tabCompare: 'Vergleichen', views: 'Ansichten', vary: 'Verändern', range: 'Bereich', from: 'von', to: 'bis', points: 'Punkte', auto: 'automatisch', resultPick: 'Ergebnis', csv: 'CSV exportieren', csvTitle: 'CSV exportieren', csvExported: 'CSV exportiert', csvExportedText: '{path} · {rows} Zeilen', csvExists: 'Die Datei ist schon vorhanden und wurde nicht verändert. Ein neuer Name ist vorgeschlagen; zum Verwenden nochmals exportieren.', nothingToVary: 'Diese Variante der Berechnung hat keinen Wert, der sich verändern lässt.', sweepHint: 'Die anderen Werte bleiben wie links eingegeben. Bereich leer lassen, um ihn automatisch zu wählen.', noPoints: 'Kein Punkt in diesem Bereich ergibt ein Ergebnis', gap: 'kein Ergebnis', currentIs: 'Aktuell: {v}', currentOutside: 'Der aktuelle Wert {v} liegt ausserhalb des Bereichs.', currentRow: 'aktuell', gaps: '{n} von {m} Punkten haben kein Ergebnis; der Grund steht in der Tabelle.', chartLabel: '{y} abhängig von {x}', noteCol: 'Hinweis', variantN: 'Variante {n}', calcKind: 'Berechnungsart', addVariant: 'Variante hinzufügen', addCurrent: 'Aktuelle Eingaben übernehmen', removeVariant: '{name} entfernen', newComparison: 'Neuer Vergleich', saveComparison: 'Vergleich speichern', comparisonName: 'Name des Vergleichs', comparisonDefault: 'Vergleich: {name}', variantName: 'Name der Variante {n}', reference: 'Bezug', compareHint: 'Die erste Variante ist der Bezug. Markierte Felder weichen davon ab.', comparisons: 'Gespeicherte Vergleiche', scopeComparison: 'Nur dieser Vergleich', deleteComparisonTitle: 'Vergleich löschen?', discardComparison: 'Der aktuelle Vergleich hat ungespeicherte Änderungen.', formulas: 'Formeln', differs: 'weicht ab', comparisonNotes: 'Notizen zu diesem Vergleich', colorBands: 'Widerstand mit seinen Farbringen',
};

export const dicts = { en, de };
export type Lang = keyof typeof dicts;

export function translate(lang: Lang, k: Key, v?: Record<string, string | number>): string {
  let s: string = dicts[lang][k] ?? en[k] ?? k;
  if (v) for (const [a, b] of Object.entries(v)) s = s.replaceAll(`{${a}}`, String(b));
  return s;
}

export const initialLang = (): Lang => {
  const saved = localStorage.getItem('opencalc.lang');
  if (saved === 'de' || saved === 'en') return saved;
  return navigator.language.toLowerCase().startsWith('de') ? 'de' : 'en';
};

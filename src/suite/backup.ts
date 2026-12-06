// Einstellungen aller Programme (localStorage dieser App) sichern und zurückschreiben.
export function dumpLocalStorage(): string {
  const o: Record<string, string> = {};
  for (let i = 0; i < localStorage.length; i++) { const k = localStorage.key(i)!; o[k] = localStorage.getItem(k) ?? ''; }
  return JSON.stringify(o);
}
export function restoreLocalStorage(json: string) {
  const o = JSON.parse(json) as Record<string, string>;
  localStorage.clear();
  for (const [k, v] of Object.entries(o)) localStorage.setItem(k, v);
}

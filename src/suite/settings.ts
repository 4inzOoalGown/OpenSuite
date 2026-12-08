// Gemeinsame Einstellungen aller OpenSuite-Module. Werden im Browser (localStorage) bzw. in der Desktop-App gespeichert.
import { useSyncExternalStore } from 'react';

export type Theme = 'system' | 'hell' | 'dunkel';
export interface SuiteSettings {
  theme: Theme;
  navCollapsed: boolean;
  /** Desktop: Zielordner für umgewandelte Dateien ('' = jedes Mal fragen) */
  outDir: string;
  /** Desktop: Ordner nach dem Speichern öffnen */
  openAfterSave: boolean;
  /** Modul-spezifische Werte, Schlüssel = Modul-ID */
  modules: Record<string, unknown>;
  /** Bibliothek: gewähltes Programm und wann welches zuletzt gestartet wurde */
  selected: string;
  launched: Record<string, string>;
  /** beim Start fragen, ob mit Administratorrechten neu gestartet werden soll */
  adminAsk: boolean;
  /** beim Start auf GitHub nach einer neueren Version suchen */
  updateCheck: boolean;
  /** diese Version nicht mehr anbieten */
  skipVersion: string;
  /** zuletzt gestartete Version (Hinweis „aktualisiert“) */
  lastVersion: string;
}

const KEY = 'opensuite.settings.v1';
const DEFAULTS: SuiteSettings = { theme: 'system', navCollapsed: false, outDir: '', openAfterSave: true, modules: {}, selected: 'lux', launched: {}, adminAsk: true, updateCheck: true, skipVersion: '', lastVersion: '' };

function load(): SuiteSettings {
  try {
    const raw = localStorage.getItem(KEY);
    if (raw) return { ...DEFAULTS, ...JSON.parse(raw) };
  } catch { /* beschädigt: Standardwerte */ }
  return { ...DEFAULTS };
}

let state = load();
const subs = new Set<() => void>();

export function getSettings() { return state; }
export function setSettings(patch: Partial<SuiteSettings>) {
  state = { ...state, ...patch };
  try { localStorage.setItem(KEY, JSON.stringify(state)); } catch { /* voll oder gesperrt */ }
  subs.forEach((f) => f());
}
export function useSettings(): SuiteSettings {
  return useSyncExternalStore((f) => { subs.add(f); return () => subs.delete(f); }, () => state);
}
export function moduleSettings<T extends object>(id: string, defaults: T): T {
  return { ...defaults, ...((state.modules[id] as Partial<T>) || {}) };
}
export function storedModuleSettings<T>(id: string): Partial<T> | undefined {
  try { return JSON.parse(localStorage.getItem(KEY) || '{}').modules?.[id]; } catch { return undefined; }
}
export function setModuleSettings<T extends object>(id: string, value: T) {
  setSettings({ modules: { ...state.modules, [id]: value } });
}

/** Farbschema auf <html> anwenden */
export function applyTheme(theme: Theme) {
  const dark = theme === 'dunkel' || (theme === 'system' && matchMedia('(prefers-color-scheme: dark)').matches);
  document.documentElement.dataset.theme = dark ? 'dark' : 'light';
}

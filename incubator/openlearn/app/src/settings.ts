import type { OriginFilter, Step } from './api';

export interface Settings {
  newPerSession: number;
  examCount: number;
  step: Step;
  timeLimit: number | null;
  practiceOrigin: OriginFilter;
}

export const DEFAULTS: Settings = { newPerSession: 10, examCount: 25, step: 0.5, timeLimit: null, practiceOrigin: 'all' };

export function loadSettings(): Settings {
  try {
    const v = JSON.parse(localStorage.getItem('openlearn.settings') ?? '{}');
    return { ...DEFAULTS, ...v };
  } catch {
    return DEFAULTS;
  }
}

export function saveSettings(s: Settings) {
  localStorage.setItem('openlearn.settings', JSON.stringify(s));
}

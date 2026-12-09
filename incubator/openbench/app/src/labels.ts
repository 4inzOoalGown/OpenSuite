import type { Spec, TestId } from './api';
import type { Key } from './i18n';
import { fmtInt, fmtNum, parts } from './model';

export type Tr = (k: Key, v?: Record<string, string | number>) => string;

export function testName(t: Tr, id: TestId): string {
  const p = parts(id);
  return t(`test.${p.kind}` as Key);
}

export function modeName(t: Tr, id: TestId, threads?: number): string {
  const p = parts(id);
  if (p.mode === 'multi') return threads ? t('mode.multiN', { n: threads }) : t('mode.multi');
  if (p.mode === 'single') return t('mode.single');
  return t('mode.one');
}

export function fullName(t: Tr, id: TestId, threads?: number): string {
  const p = parts(id);
  return p.mode ? `${testName(t, id)} · ${modeName(t, id, threads)}` : testName(t, id);
}

export function unitLabel(t: Tr, unit: string): string {
  return unit === 'Mkeys/s' ? t('unit.mkeys') : unit;
}

export function workText(t: Tr, id: TestId, s: Spec, locale: string): string {
  const k = parts(id).kind;
  const mib = (b: number) => fmtNum(b / 1048576, locale, b % 1048576 === 0 ? 0 : 2);
  const v: Record<string, string> = {
    r: fmtInt(s.rounds, locale), n: fmtInt(s.size, locale), mib: s.size != null ? mib(s.size) : fmtInt(s.mib, locale),
    p: fmtInt(s.passes, locale), half: fmtInt((s.mib ?? 0) / 2, locale), steps: fmtInt(s.steps, locale),
    file: fmtInt(s.file_mib, locale), s: fmtNum(s.seconds, locale, s.seconds % 1 === 0 ? 0 : 1),
  };
  if (k === 'read' || k === 'write' || k === 'copy' || k === 'latency') v.mib = fmtInt(s.mib, locale);
  return t(`work.${k}` as Key, v);
}

const patterns: [RegExp, Key][] = [
  [/^(.*) is a device or system path\./, 'err.device'],
  [/^(.*) is not a folder$/, 'err.notFolder'],
  [/^(.*) cannot be used: (.*)$/, 'err.cannotUse'],
  [/^not enough free space in (.*): the test file needs (\d+) MiB plus a (\d+) MiB margin, (\d+) MiB are free$/, 'err.space'],
  [/^choose a folder for the storage tests$/, 'err.chooseFolder'],
  [/^choose a folder for the storage test file$/, 'err.chooseFolder'],
  [/^choose at least one test$/, 'err.noTests'],
  [/^stopped by the thermal safeguard: CPU temperature ([\d.]+) °C is above the limit$/, 'err.thermal'],
  [/^cancelled$/, 'err.cancelled'],
  [/^Only available in the desktop app$/, 'err.desktopOnly'],
  [/^a benchmark is already running$/, 'err.busy'],
  [/^unknown run (.*)$/, 'err.unknownRun'],
];

export function trError(t: Tr, msg: string): string {
  for (const [re, key] of patterns) {
    const m = re.exec(msg);
    if (m) return t(key, { a: m[1] ?? '', b: m[2] ?? '', c: m[3] ?? '', d: m[4] ?? '' });
  }
  return msg;
}

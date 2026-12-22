import type { Area, Fact, Spec, TestId, Warning } from './api';
import type { Key } from './i18n';
import { fmtBytes, fmtInt, fmtNum, fmtPct, fmtTemp, isMt, parts } from './model';

export type Tr = (k: Key, v?: Record<string, string | number>) => string;

export function testName(t: Tr, id: TestId): string {
  const p = parts(id);
  return t(`test.${p.kind}` as Key);
}

export function modeName(t: Tr, id: TestId, threads?: number): string {
  const p = parts(id);
  if (p.mode === 'multi') return threads ? t('mode.multiN', { n: threads }) : t('mode.multi');
  if (p.mode === 'single') return t('mode.single');
  if (isMt(id)) return threads ? t('threadsN', { n: threads }) : t('mode.several');
  return t('mode.one');
}

export function areaText(t: Tr, a: Area): string {
  const v = { n: a.tests, f: a.faster, s: a.slower };
  const where = a.category ? t(`area.${a.category}` as Key) : t('area.all');
  return t(`change.${a.change}` as Key, { ...v, a: where });
}

export function blockedText(t: Tr, w: Warning): string {
  const val = (x: string) => {
    if (w.code === 'profile') return t(`profile.${x}` as Key);
    if (w.code === 'build') return t(`build.${x}` as Key);
    if (w.code === 'io_mode' && x) return t(`ioShort.${x}` as Key);
    if (w.code === 'warmup') return t(x === 'true' ? 'yes' : 'no');
    return x || '–';
  };
  return `${t(`warn.${w.code}` as Key)}: ${val(w.base)} → ${val(w.other)}`;
}

export function factValue(t: Tr, f: Fact, v: Fact['run'], locale: string): string {
  if (v == null) return t('notRecorded');
  if (f.code === 'power_source') return t(`power.${v}` as Key);
  if (typeof v === 'string') return v;
  if (f.code === 'cpu_load') return fmtPct(v, locale);
  if (f.code === 'temperature') return fmtTemp(v, locale);
  return fmtBytes(v, locale);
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
  if (['read', 'write', 'copy', 'latency', 'read_mt', 'write_mt', 'copy_mt'].includes(k)) v.mib = fmtInt(s.mib, locale);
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
  [/^only a completed run can be the reference$/, 'err.refCompleted'],
];

export function trError(t: Tr, msg: string): string {
  for (const [re, key] of patterns) {
    const m = re.exec(msg);
    if (m) return t(key, { a: m[1] ?? '', b: m[2] ?? '', c: m[3] ?? '', d: m[4] ?? '' });
  }
  return msg;
}

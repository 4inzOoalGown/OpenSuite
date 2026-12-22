import { describe, expect, it } from 'vitest';
import { dicts, noteText, translate, translateError, type Key } from './i18n';
import { parseError } from './api';

const raw = (m: Record<string, unknown>) => Object.values(m as Record<string, string>).join('\n');
const src = raw(import.meta.glob(['./*.tsx', '!./*.test.*'], { query: '?raw', import: 'default', eager: true }));
const core = raw(import.meta.glob(['../../crates/openocr-core/src/*.rs'], { query: '?raw', import: 'default', eager: true }));
const holes = (s: string) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort().join(',');

describe('i18n', () => {
  it('German has every key with the same placeholders', () => {
    for (const k of Object.keys(dicts.en) as Key[]) {
      expect(dicts.de[k], k).toBeTruthy();
      expect(holes(dicts.de[k]), k).toBe(holes(dicts.en[k]));
    }
  });

  it('every literal key used in the UI exists', () => {
    const used = new Set([...src.matchAll(/\bt\('([^']+)'/g)].map((m) => m[1]));
    expect(used.size).toBeGreaterThan(120);
    for (const k of used) expect(k in dicts.en, k).toBe(true);
  });

  it('every dynamic key family is complete', () => {
    const fam: Record<string, readonly (string | number)[]> = {
      status: ['new', 'queued', 'running', 'done', 'partial', 'failed', 'cancelled', 'interrupted'],
      pstatus: ['pending', 'running', 'done', 'failed', 'cancelled', 'unsupported'],
      stage: ['load', 'orientation', 'deskew', 'prepare', 'recognize'],
      view: ['original', 'aligned', 'ocr'],
      viewHint: ['original', 'aligned', 'ocr'],
      psm: [1, 3, 4, 5, 6, 7, 11, 12, 13],
      prep: ['auto_rotate', 'deskew', 'binarize', 'despeckle'],
      fmt: ['pdf', 'docx', 'txt', 'json'],
      fmtHint: ['pdf', 'docx', 'txt', 'json'],
      install: ['linux', 'windows', 'macos'],
    };
    for (const [f, vs] of Object.entries(fam)) for (const v of vs) expect(`${f}.${v}` in dicts.en, `${f}.${v}`).toBe(true);
  });

  it('every error code, engine problem and note of the core has a translation', () => {
    const codes = new Set([...core.matchAll(/Error::new\(\s*"([a-z_]+)"/g)].map((m) => m[1]));
    expect(codes.size).toBeGreaterThan(25);
    for (const c of codes) expect(`err.${c}` in dicts.en, c).toBe(true);
    const problems = new Set([...core.matchAll(/problem = Some\((?:format!\()?"([a-z_]+)/g)].map((m) => m[1]));
    for (const p of ['configured_missing', 'not_installed']) problems.add(p);
    expect(problems.size).toBeGreaterThan(5);
    for (const p of problems) expect(`problem.${p}` in dicts.en, p).toBe(true);
    const notes = new Set([...core.matchAll(/"((?:pdf|osd)_[a-z_]+|low_confidence)[:"]/g)].map((m) => m[1]));
    expect(notes.size).toBeGreaterThan(5);
    for (const n of notes) if (!codes.has(n)) expect(`note.${n}` in dicts.en, n).toBe(true);
  });

  it('uses the singular form for one', () => {
    expect(translate('en', 'wordsN', { n: 1 })).toBe('1 word');
    expect(translate('en', 'wordsN', { n: 2 })).toBe('2 words');
  });

  it('translates notes with arguments', () => {
    expect(noteText('en', 'pdf_filter:JBIG2Decode')).toContain('JBIG2Decode');
    expect(noteText('de', 'pdf_many_images:3')).toContain('3');
    expect(noteText('en', 'unknown_thing')).toBe('unknown_thing');
  });

  it('translates errors with field names and Swiss number formats', () => {
    expect(translateError('de', { code: 'required', message: '', params: { field: 'dir' } }, 'de-CH')).not.toContain('{');
    const big = translateError('de', { code: 'image_too_large', message: '', params: { width: 20000, height: 12000, max: 120000000 } }, 'de-CH');
    expect(big).toContain('20’000');
    expect(translateError('en', { code: 'image_too_large', message: '', params: { width: 20000, height: 12000, max: 120000000 } }, 'en-GB')).toContain('20,000');
    expect(translateError('en', parseError(new Error('{"code":"lang_missing","message":"m","params":{"lang":"fra"}}')), 'en-GB')).toContain('fra');
    expect(translateError('de', { code: 'something_new', message: 'raw text', params: {} }, 'de-CH')).toBe('raw text');
    expect(parseError('plain').code).toBe('other');
  });
});

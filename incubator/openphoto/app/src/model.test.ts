import { describe, expect, it } from 'vitest';
import type { Photo } from './api';
import {
  cropAspect, defaultEdit, defaultExport, fileName, fitCrop, fitSize, fmtBytes, fmtCaptured, fmtNumber, fmtSigned, getPath, histMax, histPath,
  isEditable, markClipping, monotone, outputSize, setPath, showSettings, slidesFor, snap, templateError, viewFilter,
} from './model';

const photo = (over: Partial<Photo> = {}): Photo => ({
  id: 7, file_id: 1, folder_id: 1, path: '/x/IMG_0001.JPG', name: 'IMG_0001.JPG', ext: 'jpg', size: 1, mtime: 0, width: 6000, height: 4000, raw: false, bits: 8,
  captured: '2026-05-17T10:30:00', make: null, model: null, lens: null, exposure: null, fnumber: null, iso: null, focal: null, gps_lat: null, gps_lon: null,
  artist: null, copyright: null, copy_name: null, rating: 4, label: 'red', flag: 0, title: '', caption: '', edited: false, edited_at: null, imported_at: 0, keywords: [],
  ...over,
});

describe('formatting', () => {
  it('uses Swiss and British number formats', () => {
    expect(fmtNumber(1234.5, 'de-CH', 2, 2)).toBe('1’234.50');
    expect(fmtNumber(1234.5, 'en-GB', 2, 2)).toBe('1,234.50');
    expect(fmtSigned(0.5, 'de-CH', 2)).toBe('+0.50');
    expect(fmtSigned(-12, 'en-GB', 0)).toBe('−12');
    expect(fmtSigned(0, 'en-GB', 0)).toBe('0');
  });
  it('formats capture dates per locale and sizes in binary units', () => {
    expect(fmtCaptured('2026-12-03T09:05:00', 'de-CH')).toBe('03.12.2026 09:05');
    expect(fmtCaptured('2026-12-03T09:05:00', 'en-GB')).toBe('03/12/2026 09:05');
    expect(fmtCaptured(null, 'en-GB')).toBeNull();
    expect(fmtBytes(512, 'en-GB')).toBe('512 B');
    expect(fmtBytes(1536, 'de-CH')).toBe('1.5 KiB');
    expect(fmtBytes(5 * 1024 ** 3, 'de-CH')).toBe('5.0 GiB');
  });
});

describe('edit paths', () => {
  it('reads and writes nested values without mutating the source', () => {
    const e = defaultEdit();
    const n = setPath(e, 'sharpen.amount', 40);
    expect(getPath(n, 'sharpen.amount')).toBe(40);
    expect(e.sharpen.amount).toBe(0);
    const h = setPath(e, 'hsl.3.s', -20);
    expect(h.hsl[3].s).toBe(-20);
    expect(e.hsl[3].s).toBe(0);
  });
  it('snaps slider values to the step and range', () => {
    const spec = { path: 'exposure', min: -5, max: 5, step: 0.05, digits: 2, group: 'exposure' as const };
    expect(snap(0.333, spec)).toBe(0.35);
    expect(snap(9, spec)).toBe(5);
    expect(snap(-7, spec)).toBe(-5);
  });
});

describe('tone curve', () => {
  it('passes through the points and stays monotone', () => {
    const f = monotone([[0, 0], [0.25, 0.15], [0.75, 0.85], [1, 1]]);
    expect(f(0)).toBe(0);
    expect(f(1)).toBe(1);
    expect(f(0.25)).toBeCloseTo(0.15, 6);
    expect(f(0.75)).toBeCloseTo(0.85, 6);
    let last = -1;
    for (let i = 0; i <= 100; i++) { const y = f(i / 100); expect(y).toBeGreaterThanOrEqual(last - 1e-9); last = y; }
  });
  it('is the identity for the default curve', () => {
    const f = monotone([[0, 0], [1, 1]]);
    for (const x of [0.1, 0.5, 0.9]) expect(f(x)).toBeCloseTo(x, 9);
  });
});

describe('histogram drawing', () => {
  it('ignores the end bins for the scale and closes the path', () => {
    const bins = new Array(256).fill(0);
    bins[0] = 1e6; bins[128] = 400; bins[255] = 1e6;
    expect(histMax([bins])).toBe(400);
    const d = histPath(bins, 256, 100, 400);
    expect(d.startsWith('M0 100')).toBe(true);
    expect(d.endsWith('L256 100 Z')).toBe(true);
    expect(histPath([], 10, 10, 1)).toBe('');
  });
});

describe('export naming', () => {
  it('validates templates like the core', () => {
    expect(templateError('{name}')).toBeNull();
    expect(templateError('{date}_{seq:4}_{rating}')).toBeNull();
    expect(templateError('{nope}')).toBe('nope');
    expect(templateError('{seq:x}')).toBe('seq:x');
    expect(templateError('{name')).toBe('unclosed');
    expect(templateError('  ')).toBe('empty');
  });
  it('builds safe file names', () => {
    const p = photo();
    expect(fileName('{name}', p, 1, 'jpg')).toBe('IMG_0001.jpg');
    expect(fileName('{date}_{seq:4}', p, 12, 'tif')).toBe('2026-05-17_0012.tif');
    expect(fileName('{name}-{copy}', photo({ copy_name: 'Copy 1' }), 1, 'png')).toBe('IMG_0001-Copy 1.png');
    expect(fileName('a/b:{label}', p, 1, 'jpg')).toBe('a_b_red.jpg');
    expect(fileName('{copy}', p, 1, 'jpg')).toBe('IMG_0001.jpg');
  });
  it('computes output size after crop, rotation and resize', () => {
    const e = { ...defaultEdit(), rotate: 90, crop: { x: 0, y: 0, w: 0.5, h: 1 } };
    expect(outputSize(photo(), e)).toEqual({ w: 2000, h: 6000 });
    const s = { ...defaultExport(), resize: 'long_edge' as const, long_edge: 2048 };
    expect(fitSize(6000, 4000, s)).toEqual({ w: 2048, h: 1365 });
    expect(fitSize(1000, 800, s)).toEqual({ w: 1000, h: 800 });
    expect(fitSize(6000, 4000, { ...defaultExport(), resize: 'fit', max_w: 1920, max_h: 1080 })).toEqual({ w: 1620, h: 1080 });
    expect(defaultExport().strip_location).toBe(true);
  });
});

describe('crop helpers', () => {
  it('turns aspect presets into ratios that follow the frame orientation', () => {
    expect(cropAspect('free', 600, 400)).toBeNull();
    expect(cropAspect('original', 600, 400)).toBe(1.5);
    expect(cropAspect('4:3', 600, 400)).toBeCloseTo(4 / 3);
    expect(cropAspect('4:3', 400, 600)).toBeCloseTo(3 / 4);
  });
  it('fits a crop to a ratio inside the frame', () => {
    const c = fitCrop({ x: 0, y: 0, w: 1, h: 1 }, 1, 600, 400);
    expect((c.w * 600) / (c.h * 400)).toBeCloseTo(1, 6);
    expect(c.h).toBeCloseTo(1, 6);
    expect(c.x).toBeGreaterThanOrEqual(0);
    expect(c.x + c.w).toBeLessThanOrEqual(1 + 1e-9);
  });
});

describe('views and clipping', () => {
  it('maps navigation views to catalogue filters', () => {
    expect(viewFilter('picks')).toEqual({ flag: 1 });
    expect(viewFilter('folder:3')).toEqual({ folder: 3 });
    expect(viewFilter('collection:9')).toEqual({ collection: 9 });
    expect(viewFilter('keyword:a:b')).toEqual({ keyword: 'a:b' });
    expect(viewFilter('all')).toEqual({});
  });
  it('marks clipped highlights red and crushed shadows blue', () => {
    const data = new Uint8ClampedArray([255, 10, 10, 255, 0, 0, 0, 255, 100, 100, 100, 255]);
    const r = markClipping({ data, width: 3, height: 1 } as unknown as ImageData);
    expect(r).toEqual({ hi: 1, lo: 1 });
    expect([...data.slice(0, 3)]).toEqual([255, 0, 0]);
    expect([...data.slice(4, 7)]).toEqual([0, 90, 255]);
    expect([...data.slice(8, 11)]).toEqual([100, 100, 100]);
  });
  it('treats text fields but not sliders as editable', () => {
    expect(isEditable(null)).toBe(false);
    expect(isEditable({ tagName: 'INPUT', type: 'range' } as unknown as Element)).toBe(false);
    expect(isEditable({ tagName: 'INPUT', type: 'text' } as unknown as Element)).toBe(true);
    expect(isEditable({ tagName: 'TEXTAREA' } as unknown as Element)).toBe(true);
  });
});

describe('slideshow', () => {
  it('keeps the stored interval between 2 and 30 seconds and survives bad data', () => {
    expect(showSettings(null)).toEqual({ interval: 5, caption: true });
    expect(showSettings('{broken')).toEqual({ interval: 5, caption: true });
    expect(showSettings('{"interval":1,"caption":false}')).toEqual({ interval: 2, caption: false });
    expect(showSettings('{"interval":99}').interval).toBe(30);
    expect(showSettings('{"interval":"x"}').interval).toBe(5);
  });
  it('shows a selection of several photos, else the whole view from the active photo', () => {
    const list = [1, 2, 3].map((id) => photo({ id }));
    expect(slidesFor(list, new Set([3, 1]), 3)).toEqual({ photos: [list[0], list[2]], start: 1 });
    expect(slidesFor(list, new Set([2]), 2)).toEqual({ photos: list, start: 1 });
    expect(slidesFor(list, new Set(), null)).toEqual({ photos: list, start: 0 });
  });
});

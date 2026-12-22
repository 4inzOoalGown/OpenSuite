import { describe, expect, it } from 'vitest';
import { localTime, MAX_IMAGE_BYTES, pickImage, toBase64 } from './clipboard';

const f = (name: string, type: string) => new File(['x'], name, { type });

describe('clipboard', () => {
  it('takes an image and prefers PNG', () => {
    expect(pickImage([f('a.pdf', 'application/pdf'), f('b.jpg', 'image/jpeg'), f('c.png', 'image/png')])?.name).toBe('c.png');
    expect(pickImage([f('b.jpg', 'image/jpeg')])?.name).toBe('b.jpg');
    expect(pickImage([f('a.txt', 'text/plain')])).toBeNull();
    expect(pickImage([])).toBeNull();
  });

  it('uses the local date and time', () => {
    expect(localTime(new Date(2026, 11, 22, 14, 5))).toEqual({ year: 2026, month: 12, day: 22, hour: 14, minute: 5 });
  });

  it('refuses pictures over the limit before reading them', async () => {
    await expect(toBase64({ size: MAX_IMAGE_BYTES + 1 } as Blob)).rejects.toMatchObject({ code: 'too_large', params: { max: 64 } });
  });
});

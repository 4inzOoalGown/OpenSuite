import { ApiError, type LocalTime } from './api';

export const MAX_IMAGE_BYTES = 64 * 1024 * 1024;

export function pickImage(files: Iterable<File>): File | null {
  const images = [...files].filter((f) => f.type.startsWith('image/'));
  return images.find((f) => f.type === 'image/png') ?? images[0] ?? null;
}

export async function readClipboardImage(): Promise<Blob | null> {
  for (const item of await navigator.clipboard.read()) {
    const type = item.types.includes('image/png') ? 'image/png' : item.types.find((x) => x.startsWith('image/'));
    if (type) return item.getType(type);
  }
  return null;
}

export function toBase64(blob: Blob): Promise<string> {
  if (blob.size > MAX_IMAGE_BYTES) return Promise.reject(new ApiError('too_large', 'The picture is too large', { max: MAX_IMAGE_BYTES / 1024 / 1024 }));
  return new Promise((resolve, reject) => {
    const r = new FileReader();
    r.onload = () => { const s = String(r.result); resolve(s.slice(s.indexOf(',') + 1)); };
    r.onerror = () => reject(r.error ?? new Error('read failed'));
    r.readAsDataURL(blob);
  });
}

export function localTime(d: Date): LocalTime {
  return { year: d.getFullYear(), month: d.getMonth() + 1, day: d.getDate(), hour: d.getHours(), minute: d.getMinutes() };
}

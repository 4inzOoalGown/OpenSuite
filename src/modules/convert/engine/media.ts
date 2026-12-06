// Audio und Video mit ffmpeg: in der Desktop-App das echte ffmpeg (schnell), im Browser ffmpeg.wasm.
import type { FFmpeg } from '@ffmpeg/ffmpeg';
import { desktop } from '../../../suite/platform';
import { type Ctx, type Opts, type Out, UserError, base, blob, bytes, extOf } from './types';

const MIME: Record<string, string> = {
  mp4: 'video/mp4', webm: 'video/webm', mkv: 'video/x-matroska', mov: 'video/quicktime', avi: 'video/x-msvideo', gif: 'image/gif',
  mp3: 'audio/mpeg', wav: 'audio/wav', ogg: 'audio/ogg', flac: 'audio/flac', m4a: 'audio/mp4', opus: 'audio/ogg', aac: 'audio/aac',
};
const AUDIO_ONLY = ['mp3', 'wav', 'ogg', 'flac', 'm4a', 'opus', 'aac'];

/** ffmpeg-Argumente zwischen Eingabe und Ausgabedatei */
export function ffmpegArgs(to: string, o: Opts, native: boolean): string[] {
  const crf = { hoch: 18, mittel: 23, klein: 30 }[o.videoQ];
  const scale = o.maxW || o.maxH ? [`scale='min(${o.maxW || 'iw'},iw)':'min(${o.maxH || 'ih'},ih)':force_original_aspect_ratio=decrease:force_divisible_by=2`] : [];
  const vf = (extra: string[] = []) => { const f = [...scale, ...extra]; return f.length ? ['-vf', f.join(',')] : []; };
  const kb = `${o.audioKbps}k`;
  switch (to) {
    case 'mp4': case 'mov': case 'mkv':
      return [...vf(), '-c:v', 'libx264', '-preset', native ? 'medium' : 'veryfast', '-crf', String(crf), '-pix_fmt', 'yuv420p',
        '-c:a', 'aac', '-b:a', kb, ...(to === 'mkv' ? [] : ['-movflags', '+faststart'])];
    case 'webm':
      return native
        ? [...vf(), '-c:v', 'libvpx-vp9', '-crf', String(crf + 10), '-b:v', '0', '-row-mt', '1', '-deadline', 'good', '-cpu-used', '4', '-c:a', 'libopus', '-b:a', kb]
        : [...vf(), '-c:v', 'libvpx', '-crf', String(Math.min(63, crf - 8)), '-b:v', '2M', '-deadline', 'realtime', '-cpu-used', '8', '-c:a', 'libopus', '-b:a', kb];
    case 'avi':
      return [...vf(), '-c:v', 'mpeg4', '-q:v', String({ hoch: 2, mittel: 5, klein: 9 }[o.videoQ]), '-c:a', 'libmp3lame', '-b:a', kb];
    case 'gif': {
      const w = o.maxW || 640;
      return ['-vf', `fps=${o.gifFps},scale='min(${w},iw)':-1:flags=lanczos,split[s0][s1];[s0]palettegen=stats_mode=diff[p];[s1][p]paletteuse=dither=bayer:bayer_scale=4`, '-loop', '0'];
    }
    case 'mp3': return ['-vn', '-c:a', 'libmp3lame', '-b:a', kb];
    case 'wav': return ['-vn', '-c:a', 'pcm_s16le'];
    case 'ogg': return ['-vn', '-c:a', 'libvorbis', '-b:a', kb];
    case 'opus': return ['-vn', '-c:a', 'libopus', '-b:a', kb];
    case 'flac': return ['-vn', '-c:a', 'flac'];
    case 'm4a': return ['-vn', '-c:a', 'aac', '-b:a', kb];
    case 'aac': return ['-vn', '-c:a', 'aac', '-b:a', kb, '-f', 'adts'];
  }
  throw new UserError(`Nach ${to.toUpperCase()} wird nicht unterstützt.`);
}

// ---------- Browser: ffmpeg.wasm (wird erst beim ersten Video/Audio geladen, ca. 30 MB) ----------
let wasm: Promise<FFmpeg> | null = null;
let wasmProgress: ((p: number) => void) | null = null;

async function loadWasm(): Promise<FFmpeg> {
  const [{ FFmpeg }, core, wasmUrl] = await Promise.all([
    import('@ffmpeg/ffmpeg'),
    import('@ffmpeg/core?url'),
    import('@ffmpeg/core/wasm?url'),
  ]);
  const f = new FFmpeg();
  f.on('progress', ({ progress }) => wasmProgress?.(Math.max(0, Math.min(1, progress))));
  await f.load({ coreURL: core.default, wasmURL: wasmUrl.default });
  return f;
}

async function runWasm(file: File, to: string, o: Opts, ctx: Ctx): Promise<Uint8Array> {
  if (file.size > 1.8e9) throw new UserError('Im Browser gehen höchstens ca. 1.8 GB. Für grosse Videos die Desktop-App verwenden.');
  if (!wasm) wasm = loadWasm().catch((e) => { wasm = null; throw e; });
  const f = await wasm;
  const inName = `in.${extOf(file.name) || 'bin'}`, outName = `out.${to}`;
  await f.writeFile(inName, await bytes(file));
  wasmProgress = ctx.progress;
  const abort = () => { f.terminate(); wasm = null; };
  ctx.signal.addEventListener('abort', abort);
  try {
    const code = await f.exec(['-i', inName, ...ffmpegArgs(to, o, false), outName]);
    if (code !== 0) throw new UserError('ffmpeg konnte die Datei nicht umwandeln (Format oder Codec nicht unterstützt).');
    const data = await f.readFile(outName);
    if (typeof data === 'string' || !data.length) throw new UserError('ffmpeg hat keine Ausgabe erzeugt.');
    return data;
  } catch (e) {
    if (ctx.signal.aborted) throw new UserError('Abgebrochen.');
    throw e;
  } finally {
    ctx.signal.removeEventListener('abort', abort);
    wasmProgress = null;
    if (!ctx.signal.aborted) { await f.deleteFile(inName).catch(() => {}); await f.deleteFile(outName).catch(() => {}); }
  }
}

// ---------- Desktop: echtes ffmpeg über die Electron-Brücke ----------
async function runNative(file: File, to: string, o: Opts, ctx: Ctx): Promise<Uint8Array> {
  const d = desktop!;
  const path = d.pathForFile(file);
  const off = d.onFfmpegProgress((id, p) => { if (id === ctx.jobId) ctx.progress(p); });
  const abort = () => d.cancelFfmpeg(ctx.jobId);
  ctx.signal.addEventListener('abort', abort);
  try {
    return await d.ffmpeg({
      jobId: ctx.jobId, inputExt: extOf(file.name), outExt: to, args: ffmpegArgs(to, o, true),
      ...(path ? { inputPath: path } : { inputData: await bytes(file) }),
    });
  } finally { off(); ctx.signal.removeEventListener('abort', abort); }
}

export async function convertMedia(file: File, to: string, o: Opts, ctx: Ctx): Promise<Out[]> {
  const data = desktop ? await runNative(file, to, o, ctx) : await runWasm(file, to, o, ctx);
  return [{ name: `${base(file.name)}.${to}`, blob: blob(data, MIME[to]) }];
}

export const isAudioTarget = (to: string) => AUDIO_ONLY.includes(to);

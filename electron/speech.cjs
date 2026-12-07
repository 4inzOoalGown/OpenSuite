// Sprache zu Text, offline mit whisper.cpp. Audio/Video wird mit ffmpeg auf 16 kHz Mono gebracht.
const fs = require('fs');
const path = require('path');
const os = require('os');
const https = require('https');
const { spawn } = require('child_process');

const MODELS = {
  'ggml-small-q5_1.bin': { label: 'Schnell (small)', mb: 181 },
  'ggml-large-v3-turbo-q5_0.bin': { label: 'Genau (large-v3-turbo)', mb: 547 },
};
module.exports = function register(ipcMain, { app, ROOT, toolDir, ffmpegPath }) {
  const binDir = () => toolDir('whisper', ['whisper', 'Release'], 'whisper-cli.exe');
  const modelDirs = () => [app.isPackaged ? path.join(process.resourcesPath, 'whisper-models') : path.join(ROOT, 'vendor', 'whisper'), path.join(app.getPath('userData'), 'Werkzeuge', 'whisper')];
  const findModel = (name) => modelDirs().map((d) => path.join(d, name)).find((f) => fs.existsSync(f));
  let proc = null, cancelled = false;

  ipcMain.handle('speech-models', () => ({ ok: !!binDir(), models: Object.entries(MODELS).map(([file, m]) => ({ file, ...m, have: !!findModel(file) })) }));
  ipcMain.handle('speech-download', async (e, file) => {
    if (!MODELS[file]) throw new Error('Unbekanntes Modell');
    const dir = path.join(app.getPath('userData'), 'Werkzeuge', 'whisper'); fs.mkdirSync(dir, { recursive: true });
    const part = path.join(dir, file + '.part');
    await new Promise((resolve, reject) => {
      const get = (url, hops = 0) => https.get(url, { headers: { 'User-Agent': 'OpenSuite' } }, (res) => {
        if (res.statusCode >= 300 && res.statusCode < 400 && res.headers.location && hops < 6) { res.resume(); return get(new URL(res.headers.location, url).toString(), hops + 1); }
        if (res.statusCode !== 200) { res.resume(); return reject(new Error(`Download fehlgeschlagen (${res.statusCode})`)); }
        const total = Number(res.headers['content-length'] || 0); let got = 0;
        const out = fs.createWriteStream(part);
        res.on('data', (c) => { got += c.length; if (!e.sender.isDestroyed()) e.sender.send('speech-progress', { stage: `Modell laden (${Math.round(got / 1048576)} von ${Math.round(total / 1048576)} MB)`, pct: total ? got / total : -1 }); });
        res.pipe(out); out.on('finish', resolve); out.on('error', reject);
      }).on('error', reject);
      get(`https://huggingface.co/ggerganov/whisper.cpp/resolve/main/${file}`);
    });
    fs.renameSync(part, path.join(dir, file));
    return true;
  });
  ipcMain.handle('speech-cancel', () => { cancelled = true; if (proc) proc.kill(); });
  ipcMain.handle('speech-run', async (e, job) => {
    const bin = binDir(); if (!bin) throw new Error('whisper.cpp fehlt in dieser Version.');
    const model = findModel(job.model) || findModel('ggml-small-q5_1.bin');
    if (!model) throw new Error('Kein Sprachmodell vorhanden.');
    cancelled = false;
    const send = (stage, pct) => { if (!e.sender.isDestroyed()) e.sender.send('speech-progress', { stage, pct }); };
    const ws = fs.mkdtempSync(path.join(os.tmpdir(), 'opensuite-sprache-'));
    try {
      let input = job.path;
      if (!input || !fs.existsSync(input)) { input = path.join(ws, 'in.' + String(job.ext || 'webm').replace(/[^a-z0-9]/gi, '')); fs.writeFileSync(input, Buffer.from(job.data)); }
      const wav = path.join(ws, 'audio.wav');
      send('Audio vorbereiten', -1);
      await new Promise((resolve, reject) => {
        const p = spawn(ffmpegPath(), ['-hide_banner', '-nostdin', '-y', '-i', input, '-vn', '-ac', '1', '-ar', '16000', '-c:a', 'pcm_s16le', wav], { windowsHide: true });
        proc = p; let log = ''; p.stderr.on('data', (b) => { log = (log + b).slice(-1500); });
        p.on('error', (err) => { proc = null; reject(new Error('ffmpeg konnte nicht gestartet werden: ' + err.message)); });
        p.on('close', (c) => { proc = null; c === 0 ? resolve() : reject(new Error(cancelled ? 'Abgebrochen.' : 'Audio konnte nicht gelesen werden.')); });
      });
      const secs = (fs.statSync(wav).size - 44) / 32000;
      const out = path.join(ws, 'ergebnis');
      const args = ['-m', model, '-f', wav, '-l', job.lang || 'de', '-t', String(Math.max(2, Math.min(16, os.cpus().length))), '-otxt', '-osrt', '-of', out, '-pp'];
      if (job.prompt) args.push('--prompt', String(job.prompt).slice(0, 400));
      await new Promise((resolve, reject) => {
        const p = spawn(path.join(bin, 'whisper-cli.exe'), args, { cwd: bin, windowsHide: true });
        proc = p; let log = '';
        p.on('error', (e) => { proc = null; reject(new Error('whisper konnte nicht gestartet werden: ' + e.message)); });
        const on = (b) => { const t = b.toString(); log = (log + t).slice(-3000); const m = t.match(/progress\s*=\s*(\d+)%/); if (m) send('Sprache erkennen', +m[1] / 100); };
        p.stdout.on('data', on); p.stderr.on('data', on);
        p.on('close', (c) => { proc = null; c === 0 ? resolve() : reject(new Error(cancelled ? 'Abgebrochen.' : log.split(/\r?\n/).filter((l) => /error|fail/i.test(l)).slice(-2).join(' ') || `whisper: Fehlercode ${c}`)); });
      });
      const txt = fs.existsSync(out + '.txt') ? fs.readFileSync(out + '.txt', 'utf8') : '';
      const srt = fs.existsSync(out + '.srt') ? fs.readFileSync(out + '.srt', 'utf8') : '';
      return { text: txt.split(/\r?\n/).map((l) => l.trim()).filter(Boolean).join('\n'), srt, seconds: secs, model: path.basename(model) };
    } finally { try { fs.rmSync(ws, { recursive: true, force: true }); } catch { /* bleibt */ } }
  });
};

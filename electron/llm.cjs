// Sitzungen zusammenfassen: lokales Sprachmodell (Qwen3.5-4B) mit llama.cpp (Vulkan: jede Grafikkarte, sonst Prozessor).
// Alles läuft auf dem PC, nichts geht ins Internet (ausser dem einmaligen Laden des Modells).
const fs = require('fs');
const path = require('path');
const net = require('net');
const https = require('https');
const { spawn, execFile } = require('child_process');

const MODEL = { file: 'Qwen3.5-4B-Q4_K_M.gguf', url: 'https://huggingface.co/ggml-org/Qwen3.5-4B-GGUF/resolve/main/Qwen3.5-4B-Q4_K_M.gguf', mb: 2892, label: 'Qwen3.5-4B (Apache-2.0)' };
const CTX = 16384;

const SYSTEM = 'Du bist Protokollführer bei Bau- und Planungssitzungen (Elektro, Gebäudetechnik) in der Schweiz. Du schreibst sachlich auf Deutsch, mit "ss" statt "ß". Du erfindest nichts: Was nicht in der Abschrift steht, schreibst du nicht. Unklares markierst du mit (unklar). Die Abschrift stammt aus einer automatischen Spracherkennung und kann Hörfehler enthalten; korrigiere offensichtliche Fehler bei Fachbegriffen stillschweigend.';
const FORMAT = `Antworte nur mit diesem Protokoll in Markdown, ohne Einleitung:

## Zusammenfassung
2 bis 4 Sätze.

## Themen
- Thema: wichtigste Aussagen

## Beschlüsse
- Nur was ausdrücklich beschlossen, entschieden oder vereinbart wurde (falls nichts: "- keine")

## Pendenzen
- [ ] Was zu tun ist – Wer – bis wann

Regeln:
- "Wer" ist die Person, die in der Abschrift die Aufgabe übernimmt oder dazu aufgefordert wird. Nicht raten: Steht keine Person, lass "Wer" weg.
- Termine nur übernehmen, wenn sie genau zu dieser Aufgabe genannt werden.
- Jede Pendenz nur einmal. Nichts dazuerfinden.

## Offene Fragen
- Frage (falls keine: "- keine")`;

module.exports = function register(ipcMain, { app, ROOT, toolDir }) {
  const binDir = () => toolDir('llama', ['llama'], 'llama-server.exe');
  const dlDir = () => path.join(app.getPath('userData'), 'Werkzeuge', 'llm');
  const modelPath = () => [dlDir(), ...(app.isPackaged ? [] : [path.join(ROOT, 'vendor', 'llm')])].map((d) => path.join(d, MODEL.file)).find((f) => fs.existsSync(f));
  let server = null, cancelled = false, dlReq = null;

  ipcMain.handle('llm-info', () => ({ ok: !!binDir(), have: !!modelPath(), ...MODEL }));

  ipcMain.handle('llm-download', async (e) => {
    fs.mkdirSync(dlDir(), { recursive: true });
    const part = path.join(dlDir(), MODEL.file + '.part');
    const send = (stage, pct) => { if (!e.sender.isDestroyed()) e.sender.send('llm-progress', { stage, pct }); };
    await new Promise((resolve, reject) => {
      const get = (url, hops = 0) => { dlReq = https.get(url, { headers: { 'User-Agent': 'OpenSuite' } }, (res) => {
        if (res.statusCode >= 300 && res.statusCode < 400 && res.headers.location && hops < 6) { res.resume(); return get(new URL(res.headers.location, url).toString(), hops + 1); }
        if (res.statusCode !== 200) { res.resume(); return reject(new Error(`Download fehlgeschlagen (${res.statusCode})`)); }
        const total = Number(res.headers['content-length'] || 0); let got = 0, last = 0;
        const out = fs.createWriteStream(part);
        res.on('data', (c) => { got += c.length; const now = Date.now(); if (now - last > 250) { last = now; send(`KI-Modell laden: ${Math.round(got / 1048576)} von ${Math.round(total / 1048576)} MB`, total ? got / total : -1); } });
        res.on('aborted', () => reject(new Error('Abgebrochen.')));
        res.pipe(out); out.on('finish', () => (total && got !== total ? reject(new Error('Download unvollständig.')) : resolve())); out.on('error', reject);
      }); dlReq.on('error', (err) => reject(cancelled ? new Error('Abgebrochen.') : err)); };
      cancelled = false;
      get(MODEL.url);
    }).finally(() => { dlReq = null; });
    fs.renameSync(part, path.join(dlDir(), MODEL.file));
    return true;
  });

  ipcMain.handle('llm-cancel', () => { cancelled = true; if (dlReq) dlReq.destroy(); if (server) server.kill(); });

  /** Grafikkarte mit dem meisten Speicher (Vulkan), sonst Prozessor */
  const bestDevice = (bin) => new Promise((resolve) => execFile(path.join(bin, 'llama-server.exe'), ['--list-devices'], { cwd: bin, windowsHide: true, timeout: 20000 }, (_err, out, errOut) => {
    const devs = [...String(out + errOut).matchAll(/(Vulkan\d+):\s*(.+?)\s*\((\d+) MiB/g)].map((m) => ({ id: m[1], name: m[2], mib: +m[3] }));
    devs.sort((a, b) => b.mib - a.mib);
    resolve(process.env.OS_LLM_CPU ? null : devs[0] && devs[0].mib >= 3000 ? devs[0] : null);
  }));
  const freePort = () => new Promise((resolve) => { const s = net.createServer(); s.listen(0, '127.0.0.1', () => { const p = s.address().port; s.close(() => resolve(p)); }); });

  // "Nachdenken" macht das kleine Modell nicht genauer, nur langsamer (verbraucht die Antwortlänge): aus
  const think = () => process.env.OS_LLM_THINK === '1';
  async function startServer(send) {
    const bin = binDir(); if (!bin) throw new Error('llama.cpp fehlt in dieser Version.');
    const model = modelPath(); if (!model) throw new Error('Zuerst das KI-Modell laden.');
    const dev = await bestDevice(bin);
    const port = await freePort();
    const args = ['-m', model, '--host', '127.0.0.1', '--port', String(port), '-c', String(CTX), '--no-webui', '--jinja',
      '--chat-template-kwargs', JSON.stringify({ enable_thinking: think(dev) }), '--reasoning-format', 'deepseek', '-t', String(Math.max(2, Math.min(16, require('os').cpus().length)))];
    if (dev) args.push('--device', dev.id); else args.push('--device', 'none', '-ngl', '0');
    send(dev ? `KI startet (${dev.name}) …` : 'KI startet (Prozessor, ohne Grafikkarte, langsamer) …', -1);
    const p = spawn(path.join(bin, 'llama-server.exe'), args, { cwd: bin, windowsHide: true });
    let log = ''; p.stderr.on('data', (b) => { log = (log + b).slice(-4000); }); p.stdout.on('data', (b) => { log = (log + b).slice(-4000); });
    server = p;
    const exited = new Promise((r) => p.on('close', r));
    // warten, bis das Modell geladen ist
    try {
    for (let i = 0; i < 600; i++) {
      if (cancelled) throw new Error('Abgebrochen.');
      if (p.exitCode !== null) throw new Error('KI konnte nicht starten: ' + (log.split(/\r?\n/).filter((l) => /error|fail/i.test(l)).slice(-2).join(' ') || `Fehlercode ${p.exitCode}`));
      try { const r = await fetch(`http://127.0.0.1:${port}/health`); if (r.ok) return { p, port, exited, dev }; } catch { /* noch nicht bereit */ }
      await new Promise((r) => setTimeout(r, 300));
    }
    throw new Error('KI startet nicht (Zeitüberschreitung).');
    } catch (err) { try { p.kill(); } catch { /* schon weg */ } server = null; throw err; }
  }

  async function chat(port, user, maxTokens, onText) {
    const r = await fetch(`http://127.0.0.1:${port}/v1/chat/completions`, { method: 'POST', headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ messages: [{ role: 'system', content: SYSTEM }, { role: 'user', content: user }], stream: true, temperature: 0.2, top_p: 0.9, max_tokens: maxTokens }) });
    if (!r.ok || !r.body) throw new Error(`KI-Fehler ${r.status}: ${(await r.text()).slice(0, 200)}`);
    const reader = r.body.getReader(), dec = new TextDecoder(); let buf = '', text = '';
    for (;;) {
      const { done, value } = await reader.read(); if (done) break;
      buf += dec.decode(value, { stream: true });
      let i; while ((i = buf.indexOf('\n')) >= 0) {
        const line = buf.slice(0, i).trim(); buf = buf.slice(i + 1);
        if (!line.startsWith('data:')) continue;
        const d = line.slice(5).trim(); if (d === '[DONE]') return text;
        try { const j = JSON.parse(d); const t = j.choices?.[0]?.delta?.content; if (t) { text += t; onText(text); } } catch { /* Teilstück */ }
      }
    }
    return text;
  }

  // grob 1 Token ≈ 3.5 Zeichen Deutsch
  const tokens = (s) => Math.ceil(s.length / 3.5);
  function chunks(text, maxTok) {
    const parts = [], paras = text.split(/\n+/); let cur = '';
    for (const para of paras) {
      for (const piece of tokens(para) > maxTok ? para.match(new RegExp(`.{1,${maxTok * 3}}(\\s|$)`, 'g')) || [para] : [para]) {
        if (tokens(cur + piece) > maxTok && cur) { parts.push(cur); cur = ''; }
        cur += (cur ? '\n' : '') + piece;
      }
    }
    if (cur) parts.push(cur);
    return parts;
  }

  ipcMain.handle('llm-summarize', async (e, text, opts = {}) => {
    const send = (stage, pct, partial) => { if (!e.sender.isDestroyed()) e.sender.send('llm-progress', { stage, pct, partial }); };
    text = String(text || '').trim();
    if (text.length < 40) throw new Error('Zu wenig Text zum Zusammenfassen.');
    cancelled = false;
    const t0 = Date.now();
    const s = await startServer(send);
    try {
      const extra = opts.context ? `\nZusatzinfo zur Sitzung: ${String(opts.context).slice(0, 500)}\n` : '';
      let source = text;
      const parts = tokens(text) > CTX - 3500 ? chunks(text, 9000) : [text];
      if (parts.length > 1) {
        // lange Sitzungen: zuerst jeden Teil in Stichworte, dann daraus das Protokoll
        const notes = [];
        for (const [i, part] of parts.entries()) {
          send(`Teil ${i + 1} von ${parts.length} lesen …`, i / (parts.length + 1));
          notes.push(await chat(s.port, `Fasse diesen Teil ${i + 1} von ${parts.length} einer Sitzungsabschrift in knappen Stichworten zusammen. Behalte alle Beschlüsse, Aufgaben (wer, was, bis wann), Termine, Zahlen und offenen Fragen.\n\nAbschrift:\n${part}`, 1200, () => {}));
          if (cancelled) throw new Error('Abgebrochen.');
        }
        source = notes.map((n, i) => `### Teil ${i + 1}\n${n}`).join('\n\n');
      }
      send('Protokoll schreiben …', parts.length > 1 ? parts.length / (parts.length + 1) : -1);
      const user = `${FORMAT}\n${extra}\n${parts.length > 1 ? 'Stichworte aus den Teilen der Sitzung' : 'Sitzungsabschrift'}:\n"""\n${source}\n"""`;
      const out = await chat(s.port, user, 2000, (partial) => send('Protokoll schreiben …', -1, partial));
      if (!out.trim()) throw new Error('Die KI hat keinen Text geliefert. Bitte nochmals versuchen.');
      return { text: out.replace(/^\s*<think>[\s\S]*?<\/think>\s*/, '').replace(/ß/g, 'ss').trim(), seconds: Math.round((Date.now() - t0) / 1000), device: s.dev ? s.dev.name : 'Prozessor', parts: parts.length };
    } catch (err) {
      if (cancelled) throw new Error('Abgebrochen.');
      throw err;
    } finally {
      try { s.p.kill(); } catch { /* schon beendet */ }
      await Promise.race([s.exited, new Promise((r) => setTimeout(r, 3000))]);
      server = null;
    }
  });
};

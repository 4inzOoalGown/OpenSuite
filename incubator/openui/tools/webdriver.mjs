import { spawn, execFileSync } from 'node:child_process';
import { writeFileSync } from 'node:fs';
import { setTimeout as sleep } from 'node:timers/promises';

const DRIVER = process.env.TAURI_DRIVER ?? 'tauri-driver';

async function call(base, method, path, body) {
  const r = await fetch(base + path, { method, headers: { 'content-type': 'application/json' }, body: body === undefined ? undefined : JSON.stringify(body) });
  const j = await r.json().catch(() => ({}));
  if (!r.ok || j.value?.error) throw new Error(`${method} ${path}: ${j.value?.error ?? r.status} ${j.value?.message ?? ''}`.trim());
  return j.value;
}

export async function startDriver({ port = 4444, env = {} } = {}) {
  const direct = process.platform === 'win32' && !!process.env.NATIVE_DRIVER;
  const args = direct ? [`--port=${port}`] : ['--port', String(port), '--native-port', String(port + 1)];
  if (direct && process.env.NATIVE_LOG) args.push('--verbose', `--log-path=${process.env.NATIVE_LOG}`);
  if (!direct && process.env.NATIVE_DRIVER) args.push('--native-driver', process.env.NATIVE_DRIVER);
  const proc = spawn(direct ? process.env.NATIVE_DRIVER : DRIVER, args, { env: { ...process.env, ...env }, stdio: ['ignore', 'pipe', 'pipe'] });
  let log = '';
  proc.stdout.on('data', (d) => (log += d));
  proc.stderr.on('data', (d) => (log += d));
  const end = Date.now() + 30000;
  while (Date.now() < end && proc.exitCode === null) {
    for (const host of ['127.0.0.1', '[::1]']) {
      const base = `http://${host}:${port}`;
      try { await fetch(base + '/status'); return { base, direct, stop: () => proc.kill(), log: () => log }; } catch {}
    }
    await sleep(100);
  }
  proc.kill();
  throw new Error(`tauri-driver did not start: ${log}`);
}

export async function openSession(driver, application, args = []) {
  const binary = /\.exe$/i.test(application) ? application : `${application}.exe`;
  const caps = driver.direct
    ? { browserName: 'webview2', 'ms:edgeChromium': true, 'ms:edgeOptions': { binary, args } }
    : { 'tauri:options': { application, args } };
  const v = await call(driver.base, 'POST', '/session', { capabilities: { alwaysMatch: caps } });
  const base = `${driver.base}/session/${v.sessionId}`;
  const el = (id) => ({
    click: () => call(base, 'POST', `/element/${id}/click`, {}),
    type: (text) => call(base, 'POST', `/element/${id}/value`, { text }),
    clear: () => call(base, 'POST', `/element/${id}/clear`, {}),
    text: () => call(base, 'GET', `/element/${id}/text`),
  });
  const s = {
    async find(css, timeout = 10000) {
      const end = Date.now() + timeout;
      for (;;) {
        try {
          const r = await call(base, 'POST', '/element', { using: 'css selector', value: css });
          return el(Object.values(r)[0]);
        } catch (e) { if (Date.now() > end) throw new Error(`not found: ${css}`); await sleep(150); }
      }
    },
    async count(css) { return (await call(base, 'POST', '/elements', { using: 'css selector', value: css })).length; },
    async findText(css, text, timeout = 15000) {
      const end = Date.now() + timeout;
      for (;;) {
        const all = await call(base, 'POST', '/elements', { using: 'css selector', value: css });
        for (const r of all) {
          const e = el(Object.values(r)[0]);
          if ((await e.text().catch(() => '')).includes(text)) return e;
        }
        if (Date.now() > end) throw new Error(`no ${css} containing "${text}"`);
        await sleep(200);
      }
    },
    exec: (script, args = []) => call(base, 'POST', '/execute/sync', { script, args }),
    async screenshot(path) { writeFileSync(path, Buffer.from(await call(base, 'GET', '/screenshot'), 'base64')); },
    setWindow: (width, height) => call(base, 'POST', '/window/rect', { width, height }).catch(() => null),
    close: () => call(base, 'DELETE', '').catch(() => null),
  };
  return s;
}

export function screenGrab(path) {
  execFileSync('import', ['-window', 'root', path]);
}

export function harness() {
  let passed = 0;
  const failures = [];
  return {
    async check(name, fn) {
      try { await fn(); passed++; console.log(`ok   ${name}`); } catch (e) { failures.push(name); console.log(`FAIL ${name}\n     ${String(e.message).split('\n')[0]}`); }
    },
    assert(c, m) { if (!c) throw new Error(m); },
    done() {
      console.log(`\n${passed} passed, ${failures.length} failed`);
      return failures.length === 0;
    },
  };
}

// Startet die fertige OpenRecover.exe und prüft sie unter Windows: node tests/recover/exe-smoke.cjs <Pfad zur exe>
const fs = require('fs');
const os = require('os');
const path = require('path');
const zlib = require('zlib');
const crypto = require('crypto');
let pw;
try { pw = require('playwright-core'); } catch { pw = require('playwright'); }

const exe = path.resolve(process.argv[2] || 'release/recover/OpenRecover/OpenRecover.exe');
const root = path.join(__dirname, '..', '..');
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'openrecover-exe-'));
const sha = (b) => crypto.createHash('sha256').update(b).digest('hex');
const rows = [];
let fails = 0;
const check = (c, what, info = '') => { rows.push([c ? 'ok' : 'FEHLER', what, info]); if (!c) fails++; console.log(`${c ? '  ok    ' : '  FEHLER'} ${what}${info ? '  ' + info : ''}`); };
const note = (what, info) => { rows.push(['info', what, info]); console.log(`  info   ${what}  ${info}`); };

(async () => {
  const app = await pw._electron.launch({ executablePath: exe, args: process.env.SMOKE_ARGS ? JSON.parse(process.env.SMOKE_ARGS) : [], env: { ...process.env, ELECTRON_DISABLE_SECURITY_WARNINGS: '1' }, timeout: 60000 });
  const errs = [];
  const find = () => app.windows().find((x) => /recover/.test(x.url()));
  let w;
  for (let i = 0; i < 100 && !w; i++) { w = find(); if (!w) await new Promise((r) => setTimeout(r, 200)); }
  const solo = !!w && app.windows().length === 1;
  note('Startet direkt die Datenrettung (ohne Suite-Übersicht)', solo ? 'ja' : 'nein, Suite-Übersicht offen (Einzelstart kommt mit --solo aus main)');
  if (!w) {
    const first = await app.firstWindow();
    await first.waitForLoadState('domcontentloaded');
    await first.evaluate(() => window.opensuite.launch('recover'));
    for (let i = 0; i < 100 && !w; i++) { w = find(); if (!w) await new Promise((r) => setTimeout(r, 200)); }
  }
  check(!!w, 'Fenster der Datenrettung offen');
  w.on('pageerror', (e) => errs.push(e.message));
  await w.waitForSelector('text=Abbild untersuchen', { timeout: 60000 });
  const api = (op, args) => w.evaluate(([op, args]) => window.opensuite.recover(op, args), [op, args]);

  const plat = await api('platform');
  check(plat.platform === 'win32' && plat.raw, 'Plattform erkannt, Datenträger lesbar', JSON.stringify(plat));

  const disks = await api('disks');
  check(disks.length > 0 && disks.every((d) => /^\\\\\.\\PhysicalDrive\d+$/.test(d.path)), 'Datenträgerliste über PowerShell', disks.map((d) => `${d.id} ${d.name} ${(d.size / 1e9).toFixed(0)} GB ${d.bus}${d.system ? ' System' : ''} [${d.parts.map((p) => p.letter || p.number).join(',')}]`).join('; '));
  const sys = disks.find((d) => d.parts.some((p) => p.letter === 'C'));
  check(!!sys && sys.system, 'Systemlaufwerk C: zugeordnet und markiert', sys ? sys.id : '');

  const img = path.join(tmp, 'lost.img');
  fs.writeFileSync(img, zlib.gunzipSync(fs.readFileSync(path.join(root, 'tests', 'recover', 'images', 'lost-partitions.img.gz'))));
  const h0 = sha(fs.readFileSync(img));
  const dest = path.join(tmp, 'ziel');
  fs.mkdirSync(dest);
  await app.evaluate(({ dialog }, [img, dest]) => {
    dialog.showOpenDialog = async (_w, o) => ({ canceled: false, filePaths: [o && o.properties && o.properties.includes('openDirectory') ? dest : img] });
  }, [img, dest]);
  await w.click('button:has-text("Abbild öffnen")');
  await w.click('text=Verlorene Partitionen suchen', { timeout: 60000 });
  await w.waitForSelector('td:has-text("(verloren)")', { timeout: 60000 });
  await w.click('button:has-text("Schnellsuche (alle)"):not([disabled])', { timeout: 60000 });
  await w.waitForSelector('td:has-text("plan.pdf")', { timeout: 120000 });
  await w.waitForTimeout(2000);
  await w.locator('tr', { has: w.locator('td', { hasText: 'plan.pdf' }) }).first().locator('input[type=checkbox]').check();
  await w.click('button:has-text("Ziel wählen")');
  await w.waitForTimeout(1500);
  await w.click('button:has-text("Retten")');
  await w.waitForSelector('text=Bericht', { timeout: 60000 });
  const out = fs.readdirSync(dest).find((x) => x.startsWith('OpenRecover'));
  const files = out ? fs.readdirSync(path.join(dest, out), { recursive: true }).map(String) : [];
  const pdf = files.find((f) => f.endsWith('plan.pdf'));
  check(!!pdf && sha(fs.readFileSync(path.join(dest, out, pdf))) === sha(fs.readFileSync(path.join(root, 'tests', 'fixtures', 'plan.pdf'))), 'Abbild: verlorene Partition gefunden, plan.pdf bitgleich gerettet');
  check(files.includes('Bericht.html'), 'Bericht geschrieben');
  check(sha(fs.readFileSync(img)) === h0, 'Abbild nach der Rettung unverändert');

  if (sys) {
    let r = await api('openDisk', { path: sys.path });
    if (r && r.needAdmin) {
      note('Datenträger ohne Adminrechte', 'Zugriff verweigert, Helfer wird gestartet');
      try { await api('elevate'); r = await api('openDisk', { path: sys.path }); } catch (e) { note('Helfer', String(e.message || e)); }
    }
    if (r && r.handle) {
      const st = await api('platform');
      const b = Buffer.from(Object.values(await api('read', { handle: r.handle, off: 0, len: 512 })));
      check(b.length === 512 && b[510] === 0x55 && b[511] === 0xaa, `${sys.id} nur lesend geöffnet, Sektor 0 gelesen`, st.helper ? 'über den Admin-Helfer' : 'direkt');
      const same = await api('checkDest', { handle: r.handle, dest: os.tmpdir(), need: 1 });
      check(!same.ok, 'Ziel auf demselben Datenträger wird abgelehnt', same.errors.join(' '));
      const ws = process.env.GITHUB_WORKSPACE;
      if (ws && !/^c:/i.test(ws)) { const other = await api('checkDest', { handle: r.handle, dest: ws, need: 1 }); note(`Ziel ${ws.slice(0, 2)}`, other.ok ? 'erlaubt' : other.errors.join(' ')); }
      await api('close', { handle: r.handle });
    } else note('Datenträger lesen', 'nicht möglich (keine Adminrechte im Runner)');
    try { const s = await api('smart', { id: sys.id }); note('SMART', s.available ? s.rows.map((x) => x.join(': ')).join('; ') : s.reason); } catch (e) { note('SMART', String(e.message || e)); }
  }
  check(errs.length === 0, 'keine Skriptfehler im Fenster', errs.join(' | '));
  await app.close();
})().catch((e) => { check(false, 'Ablauf', String(e && e.stack || e)); }).finally(() => {
  if (process.env.GITHUB_STEP_SUMMARY) fs.appendFileSync(process.env.GITHUB_STEP_SUMMARY, ['### OpenRecover.exe unter Windows', '', '| | Prüfung | Details |', '|---|---|---|', ...rows.map((r) => `| ${r.map((x) => String(x).replace(/\|/g, '/').replace(/\n/g, ' ').slice(0, 400)).join(' | ')} |`), ''].join('\n'));
  fs.rmSync(tmp, { recursive: true, force: true, maxRetries: 5, retryDelay: 500 });
  console.log(`\n${rows.filter((r) => r[0] === 'ok').length} bestanden, ${fails} fehlgeschlagen`);
  process.exit(fails ? 1 : 0);
});

// OpenFile Oberflächentest in der echten Desktop-App (Electron + Playwright).
// Start: xvfb-run -a node tests/filemanager/e2e.electron.cjs   (Linux ohne Bildschirm)
const fs = require('fs');
const os = require('os');
const path = require('path');
const zlib = require('zlib');
const { execFileSync } = require('child_process');
let pw;
try { pw = require('playwright'); } catch { pw = require('/opt/node-tools/node_modules/playwright'); }

const ROOT = path.join(__dirname, '..', '..');
const T = fs.mkdtempSync(path.join(os.tmpdir(), 'openfile-e2e-'));
const A = path.join(T, 'Projekt A'), B = path.join(T, 'Ziel B'), BIG = path.join(T, 'gross');
const SHOTS = process.env.SHOTS || path.join(T, 'bilder');
const results = [];
const ok = (name, extra = '') => { results.push(['ok', name, extra]); console.log(`  ✓ ${name}${extra ? ' – ' + extra : ''}`); };

function wav(sec) {
  const rate = 8000, n = rate * sec, b = Buffer.alloc(44 + n * 2);
  b.write('RIFF', 0); b.writeUInt32LE(36 + n * 2, 4); b.write('WAVEfmt ', 8); b.writeUInt32LE(16, 16); b.writeUInt16LE(1, 20); b.writeUInt16LE(1, 22);
  b.writeUInt32LE(rate, 24); b.writeUInt32LE(rate * 2, 28); b.writeUInt16LE(2, 32); b.writeUInt16LE(16, 34); b.write('data', 36); b.writeUInt32LE(n * 2, 40);
  for (let i = 0; i < n; i++) b.writeInt16LE(Math.round(Math.sin(i / 8) * 8000), 44 + i * 2);
  return b;
}
function png(w, h) {
  const crcT = Array.from({ length: 256 }, (_, n) => { let c = n; for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1; return c >>> 0; });
  const crc = (b) => { let c = 0xffffffff; for (const x of b) c = crcT[(c ^ x) & 0xff] ^ (c >>> 8); return (c ^ 0xffffffff) >>> 0; };
  const chunk = (t, d) => { const l = Buffer.alloc(4); l.writeUInt32BE(d.length); const td = Buffer.concat([Buffer.from(t), d]); const c = Buffer.alloc(4); c.writeUInt32BE(crc(td)); return Buffer.concat([l, td, c]); };
  const raw = Buffer.alloc((w * 3 + 1) * h);
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) { const o = y * (w * 3 + 1) + 1 + x * 3; raw[o] = (x * 255) / w; raw[o + 1] = (y * 255) / h; raw[o + 2] = 140; }
  const ihdr = Buffer.alloc(13); ihdr.writeUInt32BE(w, 0); ihdr.writeUInt32BE(h, 4); ihdr[8] = 8; ihdr[9] = 2;
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', ihdr), chunk('IDAT', zlib.deflateSync(raw)), chunk('IEND', Buffer.alloc(0))]);
}

function setup() {
  fs.mkdirSync(A, { recursive: true }); fs.mkdirSync(B); fs.mkdirSync(BIG); fs.mkdirSync(SHOTS, { recursive: true });
  fs.writeFileSync(path.join(A, 'text.txt'), 'Erste Zeile\nZweite Zeile mit Umlauten: äöü ß\n');
  fs.writeFileSync(path.join(A, 'notiz.md'), '# Überschrift\n\n- Punkt eins\n- **fett**\n\n<script>document.title="XSS"</script>\n');
  fs.writeFileSync(path.join(A, 'bild.png'), png(320, 200));
  fs.writeFileSync(path.join(A, 'ton.wav'), wav(2));
  fs.writeFileSync(path.join(A, 'Ünïcødé 文件 😀.txt'), 'unicode');
  fs.writeFileSync(path.join(A, 'kopie-von-text.txt'), fs.readFileSync(path.join(A, 'text.txt')));
  fs.mkdirSync(path.join(A, 'Unterordner')); fs.writeFileSync(path.join(A, 'Unterordner', 'tief.txt'), 'x'.repeat(5000));
  execFileSync('python3', ['-c', `import zipfile,sys\nz=zipfile.ZipFile(sys.argv[1],'w',zipfile.ZIP_DEFLATED)\nz.writestr('ordner/innen.txt','im Archiv')\nz.writestr('oben.txt','oben')\nz.close()`, path.join(A, 'daten.zip')]);
  const t0 = Date.now();
  for (let i = 0; i < 100000; i++) fs.writeFileSync(path.join(BIG, `datei-${String(i).padStart(6, '0')}.txt`), '');
  console.log(`Testordner: ${T} (100 000 Dateien in ${Date.now() - t0} ms angelegt)`);
}

async function main() {
  setup();
  const app = await pw._electron.launch({ executablePath: require(path.join(ROOT, 'node_modules', 'electron')), args: [ROOT, '--no-sandbox', '--no-lock', `--data-dir=${path.join(T, 'daten')}`, '--open=filemanager'], cwd: ROOT, env: { ...process.env, HOME: path.join(T, 'home'), XDG_DATA_HOME: path.join(T, 'home', '.local', 'share') } });
  const errors = [];
  let win;
  for (let i = 0; i < 100 && !win; i++) { win = app.windows().find((w) => w.url().includes('#/app/filemanager')); if (!win) await new Promise((r) => setTimeout(r, 200)); }
  if (!win) throw new Error('OpenFile-Fenster nicht gefunden');
  win.on('pageerror', (e) => errors.push('pageerror: ' + e.message));
  win.on('console', (m) => { if (m.type() === 'error' && !/Blocked script execution in 'about:srcdoc'/.test(m.text())) errors.push('console: ' + m.text()); });
  await win.setViewportSize({ width: 1500, height: 900 }).catch(() => {});
  await win.waitForSelector('.of-pane', { timeout: 20000 });
  const pane = (i) => win.locator('.of-pane').nth(i);
  const exact = (n) => new RegExp('^' + n.replace(/[.*+?^${}()|[\]\\]/g, '\\$&') + '$');
  const row = (i, name) => pane(i).locator('.of-row').filter({ has: win.locator('.t', { hasText: exact(name) }) }).first();
  const go = async (i, p) => { await pane(i).locator('.of-tabs').click({ position: { x: 5, y: 5 } }); await win.keyboard.press('Control+l'); await pane(i).locator('.of-addr-in').fill(p); await win.keyboard.press('Enter'); };
  const shot = (n) => win.screenshot({ path: path.join(SHOTS, n + '.png') });
  ok('Fenster offen');

  await win.waitForSelector('.of-row', { timeout: 15000 });
  await shot('01-dieser-pc');
  ok('Dieser PC zeigt Orte und Laufwerke', `${await pane(0).locator('.of-row').count()} Einträge`);

  await go(0, A);
  await row(0, 'text.txt').waitFor();
  await go(1, B);
  await pane(1).locator('.of-empty', { hasText: 'leer' }).waitFor();
  ok('Navigation per Adresszeile, leerer Ordner mit Hinweis');

  await row(0, 'text.txt').click();
  await win.locator('.of-pv-text', { hasText: 'Zweite Zeile mit Umlauten' }).waitFor();
  ok('Textvorschau mit Umlauten');
  await row(0, 'notiz.md').click();
  await win.locator('.of-pv-frame').waitFor();
  const frameTitle = await win.frameLocator('.of-pv-frame').locator('h1').textContent();
  if (frameTitle !== 'Überschrift') throw new Error('Markdown nicht gerendert');
  if ((await win.title()).includes('XSS')) throw new Error('Skript im Markdown wurde ausgeführt');
  ok('Markdown im abgeschotteten Rahmen, Skript läuft nicht');
  await row(0, 'bild.png').click();
  await win.locator('.of-pv-meta', { hasText: '320 × 200' }).waitFor();
  await shot('02-vorschau-bild');
  ok('Bildvorschau mit Abmessungen');
  await row(0, 'ton.wav').click();
  const au = win.locator('.of-pv audio');
  await au.waitFor();
  const media = await au.evaluate((el) => new Promise((res) => { const done = () => res({ src: el.currentSrc, d: el.duration }); if (el.readyState >= 1) done(); else { el.addEventListener('loadedmetadata', done, { once: true }); el.addEventListener('error', () => res({ src: el.currentSrc, err: el.error?.code }), { once: true }); } }));
  if (!/^http:\/\/127\.0\.0\.1:\d+\//.test(media.src) || !(Math.abs(media.d - 2) < 0.1)) throw new Error('Audio nicht gestreamt: ' + JSON.stringify(media));
  ok('Audio wird gestreamt', `${media.d.toFixed(2)} s`);
  await row(0, 'daten.zip').click();
  await win.locator('.of-pv-arch', { hasText: 'innen.txt' }).waitFor();
  ok('ZIP-Inhalt in der Vorschau');

  await row(0, 'text.txt').click();
  await win.keyboard.press('F5');
  await win.locator('.of-modal button.pri', { hasText: 'Kopieren' }).click();
  await row(1, 'text.txt').waitFor({ timeout: 15000 });
  ok('F5 kopiert in den anderen Bereich');
  await row(0, 'text.txt').click();
  await win.keyboard.press('F5');
  await win.locator('.of-modal button.pri', { hasText: 'Kopieren' }).click();
  await win.locator('.of-modal', { hasText: 'Gibt es schon' }).waitFor();
  await shot('03-konflikt');
  await win.locator('.of-modal button', { hasText: 'Beide behalten' }).click();
  await row(1, 'text (2).txt').waitFor({ timeout: 15000 });
  ok('Konflikt wird gefragt, „Beide behalten“ legt text (2).txt an');

  await row(1, 'text (2).txt').click();
  await win.keyboard.press('F2');
  const inp = win.locator('.of-modal input');
  await inp.fill('umbenannt.txt');
  await win.keyboard.press('Enter');
  await row(1, 'umbenannt.txt').waitFor();
  await win.keyboard.press('Control+z');
  await row(1, 'text (2).txt').waitFor({ timeout: 10000 });
  ok('F2 umbenennen und Ctrl+Z rückgängig');

  await pane(1).locator('.of-vlist').click({ position: { x: 300, y: 300 } });
  await win.keyboard.press('Control+Shift+N');
  await win.locator('.of-modal input').fill('Neuer Ordner Ä');
  await win.keyboard.press('Enter');
  await row(1, 'Neuer Ordner Ä').waitFor();
  ok('Neuer Ordner mit Ctrl+Shift+N');

  await row(1, 'umbenannt.txt').count().then((n) => { if (n) throw new Error('Rückgängig hat nicht gewirkt'); });
  await row(1, 'text (2).txt').click();
  await win.keyboard.press('Delete');
  await win.locator('.of-modal', { hasText: 'Papierkorb' }).waitFor();
  await win.locator('.of-modal button.danger').click();
  const trashed = await row(1, 'text (2).txt').waitFor({ state: 'detached', timeout: 10000 }).then(() => true, () => false);
  if (trashed) ok('Entf verschiebt nach Bestätigung in den Papierkorb');
  else { const t = await win.locator('.of-toast').allTextContents(); results.push(['hinweis', 'Papierkorb', t.join(' | ')]); console.log('  ! Papierkorb hier nicht verfügbar:', t.join(' | ')); }

  await row(1, 'text.txt').click();
  await win.keyboard.press('Shift+Delete');
  await win.locator('.of-modal', { hasText: 'endgültig' }).waitFor();
  await win.locator('.of-modal button', { hasText: 'Abbrechen' }).click();
  if (!fs.existsSync(path.join(B, 'text.txt'))) throw new Error('Abbrechen hat trotzdem gelöscht');
  ok('Endgültig löschen fragt, Abbrechen löscht nichts');

  await row(0, 'daten.zip').dblclick();
  await row(0, 'ordner').waitFor();
  await row(0, 'oben.txt').click();
  await win.locator('.of-pv-text', { hasText: 'oben' }).waitFor();
  await row(0, 'ordner').dblclick();
  await row(0, 'innen.txt').waitFor();
  ok('ZIP als Ordner durchsuchen, Vorschau aus dem Archiv');
  await win.keyboard.press('Alt+ArrowUp'); await win.keyboard.press('Alt+ArrowUp');
  await row(0, 'text.txt').waitFor();

  await win.keyboard.press('Control+Shift+F');
  await win.locator('.of-modal input').first().fill('text');
  await win.keyboard.press('Enter');
  await pane(0).locator('.of-searchbar', { hasText: 'Treffer' }).waitFor({ timeout: 15000 });
  const hits = await pane(0).locator('.of-row').count();
  await shot('04-suche');
  ok('Suche öffnet Tab mit Treffern', `${hits} Treffer`);
  await win.keyboard.press('Control+w');

  await win.keyboard.press('Control+p');
  await win.locator('.of-palette input').fill('kacheln');
  await win.keyboard.press('Enter');
  await win.locator('.of-tile').first().waitFor();
  await win.locator('.of-tile').filter({ has: win.locator('.t', { hasText: exact('bild.png') }) }).locator('img').waitFor({ timeout: 10000 });
  await shot('05-kacheln');
  ok('Befehlspalette, Kachelansicht mit Vorschaubild');
  await win.keyboard.press('Control+1');

  await win.locator('.of-bar button', { hasText: 'Werkzeuge' }).click();
  await win.locator('.of-menu button', { hasText: 'Speicherplatz analysieren' }).click();
  await win.locator('.of-tmap .of-tm').first().waitFor({ timeout: 15000 });
  await shot('06-speicher');
  await win.locator('.of-modal button', { hasText: 'Schliessen' }).last().click();
  ok('Speicheranalyse mit Treemap');

  await win.locator('.of-bar button', { hasText: 'Werkzeuge' }).click();
  await win.locator('.of-menu button', { hasText: 'Doppelte Dateien' }).click();
  await win.locator('.of-modal input[type=number]').fill('0');
  await win.locator('.of-modal button.pri', { hasText: 'Suchen' }).click();
  await win.locator('.of-drow', { hasText: 'kopie-von-text.txt' }).waitFor({ timeout: 15000 });
  await win.locator('.of-drow', { hasText: /Projekt A[\\/]text\.txt/ }).waitFor();
  await win.locator('.of-dhead', { hasText: '×' }).waitFor();
  await shot('07-duplikate');
  await win.locator('.of-modal button', { hasText: 'Schliessen' }).last().click();
  ok('Duplikate gefunden (text.txt = kopie-von-text.txt)');

  await win.locator('.of-bar button', { hasText: 'Werkzeuge' }).click();
  await win.locator('.of-menu button', { hasText: 'Ordner vergleichen' }).click();
  await win.locator('.of-cmp tbody tr').first().waitFor({ timeout: 15000 });
  await win.locator('.of-modal button', { hasText: 'Schliessen' }).last().click();
  ok('Ordnervergleich');

  // 100 000 Einträge
  const t0 = Date.now();
  await go(0, BIG);
  await pane(0).locator('.of-status, .of-row').first().waitFor();
  await win.locator('.of-status', { hasText: /100.000 Einträge/ }).waitFor({ timeout: 60000 });
  const tList = Date.now() - t0;
  const shown = await pane(0).locator('.of-row').count();
  await pane(0).locator('.of-row').first().click();
  const t1 = Date.now();
  await win.keyboard.press('End');
  await row(0, 'datei-099999.txt').waitFor();
  const tEnd = Date.now() - t1;
  const t2 = Date.now();
  await win.keyboard.press('Control+a');
  await win.locator('.of-status', { hasText: /100.000 gewählt/ }).waitFor();
  const tAll = Date.now() - t2;
  const t3 = Date.now();
  await win.keyboard.press('Control+f');
  await win.keyboard.type('054321');
  await row(0, 'datei-054321.txt').waitFor();
  const tFilter = Date.now() - t3;
  await win.keyboard.press('Escape');
  const t4 = Date.now();
  await pane(0).locator('.of-head button', { hasText: 'Name' }).click();
  await row(0, 'datei-099999.txt').waitFor();
  const tSort = Date.now() - t4;
  const heap = await win.evaluate(() => performance.memory ? Math.round(performance.memory.usedJSHeapSize / 1048576) : -1).catch(() => -1);
  await shot('08-100000');
  ok('100 000 Einträge', `bis Anzeige komplett ${tList} ms, ${shown} DOM-Zeilen, Ende ${tEnd} ms, alles wählen ${tAll} ms, Filter ${tFilter} ms, umsortieren ${tSort} ms, JS-Heap ${heap} MB`);

  const t5 = Date.now();
  await win.locator('.of-bar button', { hasText: 'Werkzeuge' }).click();
  await win.locator('.of-menu button', { hasText: 'Ordner vergleichen' }).click();
  await win.locator('.of-cmp tbody tr:not(.of-pad)').first().waitFor({ timeout: 60000 });
  const tCmp = Date.now() - t5;
  const cmpRows = await win.locator('.of-cmp tbody tr:not(.of-pad)').count();
  await win.locator('.of-cmp').evaluate((t) => { const el = t.closest('.of-scroll'); el.scrollTop = el.scrollHeight; });
  await win.locator('.of-cmp tbody tr', { hasText: /datei-09999\d/ }).first().waitFor({ timeout: 5000 });
  await win.locator('.of-modal button', { hasText: 'Schliessen' }).last().click();
  if (cmpRows > 200) throw new Error(`Ordnervergleich zeichnet ${cmpRows} Zeilen`);
  ok('Ordnervergleich mit 100 000 Zeilen', `${tCmp} ms, ${cmpRows} DOM-Zeilen, Ende erreichbar`);

  if (errors.length) { console.log('Fehler in der Seite:\n' + errors.join('\n')); results.push(['fehler', 'Konsole', errors.join(' | ')]); }
  await app.close();
  fs.writeFileSync(path.join(T, 'ergebnis.json'), JSON.stringify(results, null, 1));
  console.log(`\n${results.filter((r) => r[0] === 'ok').length} Schritte ok. Bilder: ${SHOTS}`);
  if (errors.length) process.exitCode = 1;
  if (!process.env.KEEP) fs.rmSync(BIG, { recursive: true, force: true });
}

main().catch((e) => { console.error('FEHLER:', e.message); process.exitCode = 1; process.exit(1); });

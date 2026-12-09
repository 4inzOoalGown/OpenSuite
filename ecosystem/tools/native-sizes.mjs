// usage: xvfb-run -a -s "-screen 0 2600x1500x24" node ecosystem/tools/native-sizes.mjs <out dir> [app ...]
import { mkdtempSync, mkdirSync, existsSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { startDriver, openSession } from '../../incubator/openui/tools/webdriver.mjs';

const root = resolve(fileURLToPath(new URL('.', import.meta.url)), '../..');
const out = resolve(process.argv[2] ?? 'native-sizes');
const apps = process.argv.slice(3).length ? process.argv.slice(3) : ['openhub', 'openclean', 'opendisk', 'openmonitor', 'opensearch', 'openrecover'];
const sizes = [[1024, 768], [1280, 800], [1366, 768], [1920, 1080], [2560, 1440]];
const dataVar = { openhub: 'OPENHUB_HOME', openclean: 'OPENCLEAN_DATA', opendisk: 'OPENDISK_DATA', openmonitor: 'OPENMONITOR_DATA', opensearch: 'OPENSEARCH_DATA', openrecover: 'OPENRECOVER_DATA' };
mkdirSync(out, { recursive: true });

const measure = `
  const vw = innerWidth, vh = innerHeight, d = document.documentElement;
  const cut = [...document.querySelectorAll('button, input, select, [role=tab], h1, h2, .ou-statusbar')]
    .filter(e => { const r = e.getBoundingClientRect(); return r.width > 0 && (r.right > vw + 1 || r.bottom > vh + 1) && !e.closest('[style*=overflow], .ou-table-wrap, .ou-scroll'); })
    .filter(e => { let p = e.parentElement; while (p) { const s = getComputedStyle(p); if (/auto|scroll|hidden/.test(s.overflowX + s.overflowY) && p !== d && p !== document.body) return false; p = p.parentElement; } return true; })
    .map(e => (e.innerText || e.getAttribute('aria-label') || e.tagName).trim().slice(0, 30));
  return { ui: !!document.querySelector('.ou-app, #root > *'), vw, vh, hscroll: d.scrollWidth > vw + 1, vscroll: d.scrollHeight > vh + 1, cut };`;

const report = [];
let failed = 0;
for (const [n, app] of apps.entries()) {
  const bin = join(root, 'incubator', app, 'target/debug', `${app}-app`);
  if (!existsSync(bin)) { console.log(`skip ${app}: no ${bin}`); continue; }
  const dir = mkdtempSync(join(tmpdir(), `${app}-sizes-`));
  const driver = await startDriver({ port: 4460 + n, env: { [dataVar[app]]: dir } });
  const s = await openSession(driver, bin);
  await s.find('body', 20000);
  await new Promise((r) => setTimeout(r, 1500));
  for (const [w, h] of sizes) {
    await s.setWindow(w, h);
    await new Promise((r) => setTimeout(r, 700));
    const m = await s.exec(measure);
    const bad = !m.ui || m.hscroll || m.cut.length > 0;
    failed += bad;
    const line = `${bad ? 'FAIL' : 'ok  '} ${app} ${w}x${h} viewport ${m.vw}x${m.vh}${m.ui ? '' : ' app did not render'}${m.hscroll ? ' horizontal scroll' : ''}${m.cut.length ? ' cut off: ' + m.cut.join(', ') : ''}`;
    console.log(line);
    report.push(line);
    await s.screenshot(join(out, `${app}-${w}x${h}.png`));
  }
  await s.close();
  driver.stop();
}
writeFileSync(join(out, 'report.txt'), report.join('\n') + '\n');
process.exit(failed ? 1 : 0);

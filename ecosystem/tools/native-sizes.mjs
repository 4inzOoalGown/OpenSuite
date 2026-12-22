// usage: xvfb-run -a -s "-screen 0 3900x2200x24" node ecosystem/tools/native-sizes.mjs <out dir> [--scale 1.5] [app ...]
// Windows: set NATIVE_DRIVER to msedgedriver.exe; --scale passes --force-device-scale-factor to WebView2 (emulated scale, not the OS DPI setting)
import { mkdtempSync, mkdirSync, existsSync, writeFileSync} from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { startDriver, openSession } from '../../incubator/openui/tools/webdriver.mjs';

const root = resolve(fileURLToPath(new URL('.', import.meta.url)), '../..');
const argv = process.argv.slice(2);
const si = argv.indexOf('--scale');
const scale = si >= 0 ? Number(argv.splice(si, 2)[1]) : 1;
const gi = argv.indexOf('--gdk-scale');
const gdk = gi >= 0 ? Number(argv.splice(gi, 2)[1]) : 0;
const out = resolve(argv.shift() ?? 'native-sizes');
const explicit = argv.length > 0;
const apps = argv.length ? argv : ['openhub', 'openclean', 'opendisk', 'openmonitor', 'opensearch', 'openrecover', 'openbackup', 'openbench', 'opengarage', 'openparts', 'opencalc', 'openlearn', 'openprivacy', 'opendriver', 'openlauncher', 'openasset', 'opentransfer', 'openocr', 'opensync', 'opennet', 'opendns', 'openfps', 'openprint', 'openschema', 'openvault', 'opencable', 'openbim', 'openaudit', 'openindex', 'openmesh3d', 'openphoto', 'opentranslate'];
const sizes = (process.env.NATIVE_SIZES ?? '1280x720,1920x1080,2560x1440,3440x1440,3840x2160').split(',').map((s) => s.split('x').map(Number));
const win = process.platform === 'win32';
mkdirSync(out, { recursive: true });

function binary(app) {
  const name = `${app}-app${win ? '.exe' : ''}`;
  const dirs = [process.env.CARGO_TARGET_DIR, join(root, 'incubator', app, 'target')].filter(Boolean);
  for (const d of dirs) for (const p of ['debug', 'release']) if (existsSync(join(d, p, name))) return join(d, p, name);
  return null;
}

const dataVar = (app) => (app === 'openhub' ? 'OPENHUB_HOME' : `${app.toUpperCase()}_DATA`);

const measure = `
  const vw = innerWidth, vh = innerHeight, d = document.documentElement;
  const cut = [...document.querySelectorAll('button, input, select, [role=tab], h1, h2, .ou-statusbar')]
    .filter(e => { const r = e.getBoundingClientRect(); return r.width > 0 && (r.right > vw + 1 || r.bottom > vh + 1); })
    .filter(e => { let p = e.parentElement; while (p) { const s = getComputedStyle(p); if (/auto|scroll|hidden/.test(s.overflowX + s.overflowY) && p !== d && p !== document.body) return false; p = p.parentElement; } return true; })
    .map(e => (e.innerText || e.getAttribute('aria-label') || e.tagName).trim().slice(0, 30));
  return { ui: !!document.querySelector('.ou-app, #root > *'), vw, vh, dpr: devicePixelRatio, hscroll: d.scrollWidth > vw + 1, cut };`;

const report = [`platform ${process.platform}, scale ${gdk || scale}${gdk ? ' (GDK_SCALE, WebKitGTK HiDPI; sizes are logical, the window is scaled)' : scale !== 1 ? ' (WebView2 --force-device-scale-factor, emulated)' : ''}`];
const tag = gdk ? `-gdk${gdk}` : scale !== 1 ? `-scale${scale}` : '';
let failed = 0;
for (const [n, app] of apps.entries()) {
  const bin = binary(app);
  if (!bin) { report.push(`${explicit ? 'FAIL' : 'skip'} ${app}: no built binary`); console.log(report.at(-1)); failed += explicit; continue; }
  const dir = mkdtempSync(join(tmpdir(), `${app}-sizes-`));
  const driver = await startDriver({ port: 4460 + 2 * n, env: { [dataVar(app)]: dir, ...(gdk ? { GDK_SCALE: String(gdk) } : {}) } });
  const s = await openSession(driver, bin, scale !== 1 ? [`--force-device-scale-factor=${scale}`] : []);
  await s.find('body', 20000);
  await new Promise((r) => setTimeout(r, 1500));
  for (const [w, h] of sizes) {
    await s.setWindow(w, h);
    await new Promise((r) => setTimeout(r, 800));
    const m = await s.exec(measure);
    const small = m.vw * m.dpr < (w * (gdk || 1) - 40) * 0.95;
    const bad = !m.ui || small || m.hscroll || m.cut.length > 0;
    failed += bad;
    const line = `${bad ? 'FAIL' : 'ok  '} ${app} ${w}x${h} viewport ${m.vw}x${m.vh} dpr ${m.dpr}${m.ui ? '' : ' app did not render'}${small ? ' window was not resized to the requested size' : ''}${m.hscroll ? ' horizontal scroll' : ''}${m.cut.length ? ' cut off: ' + m.cut.join(', ') : ''}`;
    console.log(line);
    report.push(line);
    await s.screenshot(join(out, `${app}-${w}x${h}${tag}-${win ? 'windows' : 'linux'}-native.png`));
  }
  await s.close();
  driver.stop();
}
writeFileSync(join(out, `report${tag}.txt`), report.join('\n') + '\n');
process.exit(failed ? 1 : 0);

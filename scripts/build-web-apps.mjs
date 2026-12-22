// Baut Apps mit "web": true für Browser und Handy nach public/apps/<id>/
import { execFileSync } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const apps = JSON.parse(readFileSync(join(root, 'apps/apps.json'), 'utf8')).filter((a) => a.web);
const win = process.platform === 'win32';
const sh = (cmd, args, cwd, env = {}) => execFileSync(cmd, args, { cwd, stdio: 'inherit', shell: win, env: { ...process.env, ...env } });

const target = 'wasm32-wasip1';
const sys = process.env.WASI_SYSROOT ?? '/usr';
sh('cargo', ['build', '--release', '--locked', '--target', target], join(root, 'web'), {
  CC_wasm32_wasip1: process.env.WASI_CC ?? 'clang',
  AR_wasm32_wasip1: process.env.WASI_AR ?? 'llvm-ar',
  CFLAGS_wasm32_wasip1: `--sysroot=${sys} -isystem ${sys}/include/wasm32-wasi`,
});

const bridge = join(root, 'web/dist');
const vite = join(root, 'node_modules/vite/bin/vite.js');
sh(process.execPath, [vite, 'build', '--config', join(root, 'web/vite.config.ts'), '--outDir', bridge], root);

for (const { id, title } of apps) {
  const ui = join(root, 'incubator', id, 'app');
  const out = join(root, 'public/apps', id);
  if (!existsSync(join(ui, 'node_modules'))) sh('npm', ['ci', '--ignore-scripts'], ui);
  rmSync(out, { recursive: true, force: true });
  sh(process.execPath, [join(ui, 'node_modules/vite/bin/vite.js'), 'build', '--base', './', '--outDir', out, '--emptyOutDir'], ui);
  for (const f of readdirSync(bridge, { withFileTypes: true })) if (f.isFile()) copyFileSync(join(bridge, f.name), join(out, f.name));
  copyFileSync(join(root, 'web/target', target, 'release', `${id}.wasm`), join(out, 'core.wasm'));
  const page = join(out, 'index.html');
  writeFileSync(page, readFileSync(page, 'utf8')
    .replace(/<html[^>]*>/, `<html lang="de" data-app="${id}">`)
    .replace(/<title>.*?<\/title>/, `<title>${title} – OpenSuite</title>`)
    .replace('initial-scale=1"', 'initial-scale=1, viewport-fit=cover, interactive-widget=resizes-content"')
    .replace('<script type="module"', '<script type="module" src="./bridge.js"></script>\n<script type="module"')
    .replace('</head>', '<link rel="stylesheet" href="./bridge.css">\n</head>'));
  mkdirSync(out, { recursive: true });
}

import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';
import { existsSync, readFileSync, readdirSync, writeFileSync } from 'fs';
import { join } from 'path';

const pkg = JSON.parse(readFileSync(new URL('./package.json', import.meta.url), 'utf8'));

const webApps = existsSync('public/apps') ? readdirSync('public/apps') : [];

export default defineConfig({
  base: './',
  plugins: [react(), {
    // Liste aller Dateien für den Offline-Betrieb der Web-App (ohne das grosse ffmpeg)
    name: 'opensuite-precache',
    apply: 'build',
    writeBundle(o) {
      const out = o.dir || 'dist', files: string[] = [];
      const walk = (d: string) => { for (const e of readdirSync(join(out, d), { withFileTypes: true })) { const r = d ? d + '/' + e.name : e.name; if (e.isDirectory()) walk(r); else files.push(r); } };
      walk('');
      writeFileSync(join(out, 'precache.json'), JSON.stringify(files.filter((f) => !/ffmpeg-core|\.map$|^index\.html$|^sw\.js$|^precache\.json$/.test(f))));
    },
  }],
  define: { __APP_VERSION__: JSON.stringify(pkg.version), __WEB_APPS__: JSON.stringify(webApps), __BUILD__: JSON.stringify(Date.now().toString(36)) },
  build: { outDir: 'dist', target: 'esnext', chunkSizeWarningLimit: 6000 },
  worker: { format: 'es' },
  optimizeDeps: { exclude: ['@ffmpeg/ffmpeg', '@ffmpeg/util', '@mlightcad/libredwg-web'] },
});

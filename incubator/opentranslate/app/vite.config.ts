import { defineConfig, type Plugin } from 'vite';
import react from '@vitejs/plugin-react';
import { fileURLToPath } from 'node:url';
import { existsSync } from 'node:fs';

const vendor = fileURLToPath(new URL('../vendor/', import.meta.url));
const standalone = existsSync(`${vendor}openui`);
const repoRoot = fileURLToPath(new URL(standalone ? '..' : '../../..', import.meta.url));
const openui = standalone ? `${vendor}openui` : `${repoRoot}incubator/openui`;

function bridge(): Plugin {
  return {
    name: 'opentranslate-cli-bridge',
    async configureServer(server) {
      if (!process.env.OPENTRANSLATE_BRIDGE_DATA) return;
      const { handle } = await import('./e2e/bridge.mjs');
      server.middlewares.use('/__bridge', (req, res) => {
        let body = '';
        req.on('data', (c) => (body += c));
        req.on('end', async () => {
          try {
            const out = await handle(req.url!.slice(1), body ? JSON.parse(body) : {});
            res.setHeader('content-type', 'application/json');
            res.end(JSON.stringify({ ok: out ?? null }));
          } catch (e) {
            res.end(JSON.stringify({ err: String((e as Error).message ?? e) }));
          }
        });
      });
    },
  };
}

export default defineConfig({
  plugins: [react(), bridge()],
  clearScreen: false,
  resolve: { alias: { '@openui': openui }, dedupe: ['react', 'react-dom'] },
  server: { port: 5235, strictPort: true, fs: { allow: [repoRoot] } },
  preview: { port: 5265, strictPort: true },
  build: { target: 'es2022', chunkSizeWarningLimit: 800 },
});

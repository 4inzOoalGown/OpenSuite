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
    name: 'openhub-cli-bridge',
    async configureServer(server) {
      if (!process.env.OPENHUB_BRIDGE_ROOT) return;
      const { handle } = await import('./e2e/bridge.mjs');
      server.middlewares.use('/__bridge', (req, res) => {
        let body = '';
        req.on('data', (c) => (body += c));
        req.on('end', async () => {
          try {
            const out = await handle(req.url!.slice(1), body ? JSON.parse(body) : {});
            res.setHeader('content-type', 'application/json');
            res.end(JSON.stringify({ ok: out }));
          } catch (e) {
            res.statusCode = 200;
            const x = e as { message?: string; code?: string | null; retryable?: boolean };
            res.end(JSON.stringify({ err: String(x.message ?? e), code: x.code ?? null, retryable: x.retryable === true }));
          }
        });
      });
    },
  };
}

export default defineConfig({
  plugins: [react(), bridge()],
  clearScreen: false,
  resolve: { alias: { '@registry': standalone ? `${vendor}registry.json` : `${repoRoot}ecosystem/registry.json`, '@openui': openui }, dedupe: ['react', 'react-dom'] },
  server: { port: 5174, strictPort: true, fs: { allow: [repoRoot] } },
  build: { target: 'es2022', chunkSizeWarningLimit: 800 },
});

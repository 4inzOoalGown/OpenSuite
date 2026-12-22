import { defineConfig } from 'vite';

export default defineConfig({
  root: import.meta.dirname,
  base: './',
  build: {
    target: 'es2022',
    emptyOutDir: true,
    rollupOptions: { input: 'bridge/bridge.ts', output: { entryFileNames: 'bridge.js', assetFileNames: 'bridge[extname]' } },
  },
  worker: { format: 'es', rollupOptions: { output: { entryFileNames: 'worker.js' } } },
});

import { defineConfig } from '@playwright/test';

export default defineConfig({
  testDir: '.',
  testMatch: 'visual.spec.mjs',
  snapshotPathTemplate: '{testDir}/visual-baseline/{arg}{ext}',
  reporter: [['list']],
  webServer: { command: 'node serve.mjs', url: 'http://127.0.0.1:5195/docs/index.html', reuseExistingServer: false },
  use: { baseURL: 'http://127.0.0.1:5195', browserName: 'chromium', viewport: { width: 1280, height: 800 }, deviceScaleFactor: 1, locale: 'en-GB' },
  expect: { toHaveScreenshot: { maxDiffPixelRatio: 0.002, threshold: 0.15, animations: 'disabled', caret: 'hide' } },
});

import { defineConfig } from '@playwright/test';
import { fileURLToPath } from 'node:url';

const fonts = fileURLToPath(new URL('./fonts.conf', import.meta.url));

export default defineConfig({
  testDir: '.',
  testMatch: 'visual.spec.mjs',
  snapshotPathTemplate: '{testDir}/visual-baseline/{arg}{ext}',
  reporter: [['list']],
  webServer: { command: 'node serve.mjs', url: 'http://127.0.0.1:5195/docs/index.html', reuseExistingServer: false },
  use: { baseURL: 'http://127.0.0.1:5195', browserName: 'chromium', viewport: { width: 1280, height: 800 }, deviceScaleFactor: 1, locale: 'en-GB',
    launchOptions: { env: { ...process.env, FONTCONFIG_FILE: fonts }, args: ['--font-render-hinting=none', '--disable-lcd-text', '--disable-font-subpixel-positioning'] } },
  expect: { toHaveScreenshot: { maxDiffPixelRatio: 0.002, threshold: 0.15, animations: 'disabled', caret: 'hide' } },
});

import { test, expect } from '@playwright/test';
const page = '/docs/index.html';
const pin = `:root, [data-theme] { --ou-font-ui: "DejaVu Sans", sans-serif; --ou-font-display: "DejaVu Sans", sans-serif; --ou-font-mono: "DejaVu Sans Mono", monospace; }`;
const sections = ['colours', 'buttons', 'inputs', 'toolbar', 'menus', 'tabs', 'tree', 'table', 'props', 'dialogs', 'notify', 'progress', 'charts', 'settings'];

for (const theme of ['light', 'dark']) {
  test.describe(theme, () => {
    test.beforeEach(async ({ page: p }) => {
      await p.goto(page);
      await p.evaluate((t) => document.documentElement.setAttribute('data-theme', t), theme);
      await p.addStyleTag({ content: pin });
      await p.evaluate(() => document.fonts.ready);
    });
    for (const id of sections) {
      test(id, async ({ page: p }) => {
        const i = sections.indexOf(id);
        await p.locator(`#nav button[data-i="${i}"]`).click();
        const s = p.locator(`section[data-id="${id}"]`);
        await expect(s).toBeVisible();
        await expect(s).toHaveScreenshot(`${theme}-${id}.png`);
      });
    }
  });
}

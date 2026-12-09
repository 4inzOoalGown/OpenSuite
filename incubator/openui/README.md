# OpenUI

Shared design system for Open ecosystem desktop applications: compact, neutral, keyboard-friendly. It has no framework dependency, so Tauri/React, Electron and plain web front ends can all use it.

Status: **Functional prototype, incubating** in `OpenSuite/incubator/openui`. It will move to `https://github.com/4inzOoalGown/OpenUI.git` once that repository exists.

## Contents

| Path | What it is |
|---|---|
| `tokens/tokens.json` | Source of truth: fonts, sizes, spacing, radii, motion, light and dark colours, contrast pairs |
| `tools/build.mjs` | Generates `dist/` and fails if any listed colour pair is below its WCAG contrast target |
| `css/components.css` | `ou-` components: title bar, menu bar, toolbar, buttons, inputs, switch, panels, splitter, navigation, tree, tabs, table, property inspector, status bar, badges, progress, dialog, toasts, inline messages, settings, empty state |
| `js/openui.js` | Small behaviours without dependencies: `setTheme`, `currentTheme`, `splitter`, `tabs`, `tree`, `sortableTable`, `menubar`, `toast`, `shortcuts` |
| `dist/openui.css` | Tokens and components in one file; this is what applications import |
| `docs/index.html` | Interactive reference of every component in light and dark |

## Use

```html
<link rel="stylesheet" href="openui/dist/openui.css">
<html data-theme="dark">
```

Without `data-theme` the system preference decides. Use CSS variables (`var(--ou-accent)`, `var(--ou-row)`) rather than literal colours or sizes.

## Rules

- Desktop density: 28 px rows, 13 px body text, flat surfaces, 1 px lines. No decorative gradients, no emoji, no card grids for data that belongs in a table.
- Every interactive component works by keyboard and shows `--ou-focus`.
- Text colours must pass WCAG AA (4.5:1) on their backgrounds; the build checks the pairs listed in `tokens.json`.
- Category colours (`--ou-cat-*`) mark the ecosystem areas and are only used as small markers.

## Build and test

```bash
node tools/build.mjs
```

```bash
node --test tools/build.test.mjs
```

`dist/` is committed so applications can use it without a build step. CI fails if it is stale.

## Licence

MIT

## Visual regression tests

`npm run visual` renders every section of `docs/index.html` in light and dark theme (28 screenshots, Chromium from Playwright 1.63.0, 1280×800, scale 1) and compares them with `tools/visual-baseline/`. Fonts are pinned to DejaVu Sans in the test so the result does not depend on which system fonts are installed; install `fonts-dejavu-core` first. After an intended visual change, run `npm run visual:update`, look at the new images and commit them. The baselines were made on Linux; other platforms are not compared.

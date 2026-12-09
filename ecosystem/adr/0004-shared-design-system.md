# 0004 Shared design system without framework lock-in

Date: 2026-12-09. Status: accepted.

## Context
Apps use React, plain HTML and possibly .NET in future. A shared look must not force one UI framework.

## Decision
OpenUI is a JSON token file compiled to CSS custom properties, plus plain CSS components and small dependency-free scripts. Contrast is checked at build time. React components stay in each application.

## Consequences
Any web-based UI can adopt it by importing one CSS file. Non-web UIs can read `dist/tokens.json`. Component behaviour beyond CSS is duplicated per framework where needed.

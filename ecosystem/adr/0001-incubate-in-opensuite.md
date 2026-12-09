# 0001 Incubate new projects in OpenSuite

Date: 2026-12-09. Status: accepted.

## Context
The assignment names 59 projects under `4inzOoalGown`, of which only seven have repositories. The working session cannot create repositories.

## Decision
New projects are developed under `OpenSuite/incubator/<name>` as self-contained trees and moved to their own repository with `git subtree split` once it exists.

## Consequences
History is kept. OpenSuite CI runs incubator checks only for changed incubator paths. The move is a manual step per project and is listed in DASHBOARD.md.

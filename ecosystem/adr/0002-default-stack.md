# 0002 Default stack for new desktop applications

Date: 2026-12-09. Status: accepted.

## Context
Existing Open apps use Rust (OpenMesh, OpenShield, OpenVM, OpenDesk), with Tauri 2 desktop shells in OpenMesh, OpenShield and OpenVM, or Electron (OpenSuite, OpenNull). Most planned apps are Windows tools that need native APIs and small installers.

## Decision
Default: Rust core library + CLI, Tauri 2 shell, React and TypeScript UI styled with OpenUI. The core holds all logic and is tested without a UI. Deviations (for example .NET where a mature library only exists there) are recorded per project in the registry `stack` field.

## Consequences
Small binaries and one language for system work. Windows builds need the WebView2 runtime, which current Windows ships. Tauri apps cannot be fully tested in CI without a display; logic is therefore kept in the core and the UI is tested in a browser against the CLI.

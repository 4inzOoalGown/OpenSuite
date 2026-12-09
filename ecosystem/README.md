# Open ecosystem

This folder is the central record of all Open applications and the shared infrastructure behind them.

| File | Purpose |
|---|---|
| [registry.json](registry.json) | Machine-readable list of every project: category, phase, repository, stack, licence, dependencies, version, stage, implemented and missing features, build and test record, known bugs, security issues, next milestone, name check |
| [DASHBOARD.md](DASHBOARD.md) | Generated overview, including the repositories still to be created. Never edit by hand. |
| [JOURNAL.md](JOURNAL.md) | Dated log of what was done, what was verified and what was not |
| [adr/](adr/) | Architecture decisions that apply to more than one project |
| `tools/registry.mjs` | Validator and dashboard renderer |

```bash
node ecosystem/tools/registry.mjs render
```

```bash
node ecosystem/tools/registry.mjs
```

The second command fails if the registry is invalid or the dashboard is stale; CI runs it.

## Stages

`Not started` → `Architecture defined` → `Implementation in progress` → `Functional prototype` → `Alpha` → `Beta` → `Release candidate` → `Stable`, plus `Blocked` and `Unverified`.

A stage beyond `Implementation in progress` needs a build and test record in the registry. A project is `Functional prototype` when its main workflow runs end to end in tests; `Alpha` needs a build on its target platform that someone has actually started; `Stable` needs a signed release in the OpenHub catalogue. Compiling alone never counts.

## Incubator policy

New projects whose repository does not exist yet are developed in `OpenSuite/incubator/<name>`:

1. Each incubated project is self-contained: its own workspace, lock files, licence, README and tests. It may depend on other incubated projects only through relative paths that will become package or git dependencies.
2. Incubated code never changes OpenSuite's own application under `src/`.
3. When the GitHub repository has been created (empty), the project moves out with its history:
   ```bash
   git subtree split --prefix=incubator/openhub -b split/openhub
   ```
   ```bash
   git push https://github.com/4inzOoalGown/OpenHub.git split/openhub:main
   ```
   Then the incubator folder is removed in a normal commit and the registry entry changes `repositoryStatus` to `exists` and `location` to `own-repository`.
4. Existing repositories (OpenSuite, OpenMesh, OpenShield, OpenVM, OpenDesk, OpenNull, OPENLUX) are developed in place and only recorded here.

## Environment notes (2026-12-09)

- The session could push to OpenSuite but could not create GitHub repositories, so all new work is incubated as described above.
- Repository existence was checked with `git ls-remote` against public URLs; private repositories would appear as "not found" too.
- Name conflicts in the registry come from general knowledge and were not checked against trademark registers.
- Builds and tests ran on Linux x86_64 (Rust 1.97, Node 22). Nothing was built or run on Windows in this session.

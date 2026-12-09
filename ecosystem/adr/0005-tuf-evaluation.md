# 0005 The Update Framework (TUF) evaluation

Date: 2026-12-09. Status: accepted for the prototype, to be revisited before the first public release.

## Context
OpenHub verifies a single signed catalogue (ADR 0003). Session 2 added multiple trusted keys, an M-of-N threshold, key add/remove with validation, expiry and a monotonic sequence (rollback protection). What is still missing compared with TUF: separate roles (root, targets, snapshot, timestamp), root rotation signed by the old root, delegations and protection against freeze attacks shorter than the catalogue expiry.

Candidates checked on crates.io on 2026-12-09:
- `tough` 0.24.1 (awslabs), MIT OR Apache-2.0, maintained, client and repository editor; HTTP via reqwest/rustls feature.
- `tuf` 0.3.0-beta9 (rust-tuf), still beta.
- `sigstore-tuf` 0.18.0, aligned with the Sigstore trust root.

## Decision
Keep the current format for the incubator prototype; no production releases are published with it. Before the first public OpenHub release, migrate the catalogue to TUF metadata using `tough` (root/targets/snapshot/timestamp, root rotation chain), with the current catalogue JSON delivered as a TUF target. No own variant of TUF roles is designed in the meantime.

## Consequences
- Key rotation today means: add the new key on every client (`openhub trust add`), publish catalogues signed by both keys, then remove the old key. The client refuses removal when it would drop below the threshold.
- Revocation is local only (removing a key); there is no signed revocation that reaches clients automatically. TUF root rotation solves this.
- The migration adds a dependency tree (reqwest, rustls, aws-lc-rs or ring) that has to be audited and licence-checked when it happens; it has not been integrated or tested yet.

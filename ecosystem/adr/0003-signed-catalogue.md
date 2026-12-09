# 0003 Signed catalogue for distribution

Date: 2026-12-09. Status: accepted.

## Context
OpenHub installs software. Unverified downloads must never run.

## Decision
One JSON catalogue, signed with Ed25519 (ed25519-dalek) over its raw bytes, with a signature threshold, an expiry date and a monotonic sequence number. Every artifact carries size and SHA-256. Windows installers (MSI, NSIS) are downloaded and verified but never executed by OpenHub. No custom cryptography.

## Consequences
Simple to publish with the `openhub` CLI. Key rotation requires re-initialising clients until a root-of-trust document (TUF-style root role) is added.

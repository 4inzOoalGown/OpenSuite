# OpenHub trust model

This document describes what OpenHub trusts today, how that compares with The Update Framework (TUF), and the plan to close the gaps. It covers the catalogue and downloads; see SECURITY.md for the key ceremony and local data safety.

## Today

One document, the catalogue, is signed. It lists every application, release and artifact with size and SHA-256.

| Property | Implementation | Test |
|---|---|---|
| Signature scheme | Ed25519 (ed25519-dalek), detached signatures over the exact payload bytes | `tests/hub.rs` signed_catalogue_roundtrip, tampered_payload_is_rejected |
| Root of trust | `trusted_keys` and `threshold` in the client's `config.json`, set at setup and changed only by the local user | unknown_key_and_threshold_are_enforced |
| Threshold | n distinct trusted keys must sign; duplicate signatures by one key count once | unknown_key_and_threshold_are_enforced |
| Rollback | `sequence` must not go below the highest accepted sequence | older_catalogue_sequence_is_refused |
| Equivocation (two catalogues with the same sequence) | the SHA-256 of the accepted payload is stored; a different payload with the same sequence is refused | a_different_catalogue_with_the_same_sequence_is_refused |
| Freeze | `expires`; an expired catalogue is refused, also from the local cache | expired_catalogue_is_rejected |
| Cached catalogue | verified again on every read | tampered_cached_catalogue_is_not_trusted |
| Artifacts | exact size and SHA-256 from the signed catalogue, checked while streaming and again over a resumed partial file | corrupted_download_installs_nothing, size_mismatch_is_rejected, `tests/net.rs` a_corrupted_partial_is_discarded_and_downloaded_again |
| Endless data | catalogue capped at 16 MiB; artifacts capped at the signed size; archives capped at 200,000 entries and 16 GiB | size_mismatch_is_rejected, zip_slip_archive_is_refused |

### Transport

HTTPS is a second layer, not the trust anchor: a correctly signed catalogue is accepted from any mirror, and a TLS connection never makes an unsigned catalogue acceptable.

- Only `https://` sources and redirects; plain HTTP is refused, including in redirects.
- Certificate validation is always on. There is no setting to disable it. Roots are Mozilla's bundled list (default), the operating system store (for company proxies that inspect HTTPS), or exactly the CAs in a PEM file (private mirrors). A CA file replaces the other roots; it does not add to them.
- Proxies: `system` (HTTPS_PROXY/ALL_PROXY, NO_PROXY, and on Windows the per-user system proxy), `off`, or an `http://`, `https://` or `socks5://` address. Proxy credentials in the address are stored in `config.json` in plain text.
- TLS uses rustls with the `ring` provider. That provider has no post-quantum key exchange; switching to `aws-lc-rs` is open (it needs NASM or a prebuilt object on Windows).

Tested in `tests/net.rs` against a local HTTPS server with a disposable CA generated per test run: private CA accepted; unknown CA, another private CA, the system store, wrong host name and expired certificate rejected before any request is sent; redirect to HTTP refused; HTTP CONNECT and HTTPS proxies; proxy asking for credentials; unreachable proxy; interrupted download resumed with a range request; partial file kept across a failed run and resumed by the next one; server without range support; corrupted partial file.

### Catalogue signature versus Authenticode

- The catalogue signature says: the OpenHub publishers listed this exact file (size and SHA-256). OpenHub enforces it for every artifact.
- Authenticode is the software publisher's own signature inside a Windows `.exe` or `.msi`. OpenHub checks it on Windows after download (WinVerifyTrust, no network revocation check) and shows valid with signer, unsigned, or not trusted. It is information only: it does not replace the catalogue check and does not make OpenHub run anything.
- MSI and EXE installers are never started by OpenHub. Only ZIP packages are unpacked, and only their declared entry program is started, on request, from inside the install folder.

## TUF comparison

TUF separates responsibilities into four roles so that the compromise of one online key does not let an attacker install arbitrary software.

| TUF role | Purpose | OpenHub today |
|---|---|---|
| root | lists the keys and thresholds of all roles; rotates itself through a chain of versions, each signed by the old and the new keys | local `config.json`; no signed root, no rotation chain |
| targets | lists artifacts with hashes; offline keys; can delegate | the catalogue (combined with the others) |
| snapshot | pins the versions of all metadata files to prevent mix-and-match | not needed with a single document; the catalogue is the snapshot |
| timestamp | short-lived (hours to a day), online key; limits freeze attacks | `expires` on the catalogue, signed with the same offline keys, so expiry must be long (30 days) |

TUF attack classes:

| Attack | Status |
|---|---|
| Arbitrary software installation | protected (threshold signatures, hashes) |
| Rollback | protected (sequence) |
| Fast-forward (attacker with a key pushes a huge sequence to block later updates) | **not protected**: TUF recovers through root rotation; OpenHub needs the user to reset `state.json` after removing the key |
| Indefinite freeze | protected up to `expires` (30 days); TUF's timestamp role reduces this to about a day |
| Endless data | protected (size caps) |
| Extraneous dependencies | not applicable (no dependencies between packages) |
| Mix-and-match | protected (single signed document) |
| Wrong software installation (artifact for another app or platform) | protected (artifact bound to app, version and platform inside the signed document) |
| Malicious mirrors | protected (any mirror can serve; only signatures count). A source that serves a forged, rolled-back or expired catalogue is skipped and the next source is tried; that error is reported only if no source works |
| Key compromise below threshold | protected |
| Key compromise at or above threshold | not protected (as in TUF, but TUF can recover by root rotation without touching clients by hand) |
| Slow retrieval | partly: connect and per-read timeouts (20 s and 60 s), no minimum transfer rate |

## Decision

Adopt TUF metadata rather than extend the custom format. Candidate implementation: the `tough` crate (Rust, Apache-2.0, maintained by AWS for Bottlerocket). `rust-tuf` is the alternative. Neither has been evaluated in code here yet; the evaluation criteria are: root rotation chain, consistent snapshots, delegations not required, blocking HTTP client replaceable by our transport (proxy and CA settings must keep working), Windows support, dependency audit.

Until then the current format stays, with these rules for publishers:

- Use threshold 2 with keys held by two different people on offline machines.
- Re-sign before `expires` even without changes, with a higher sequence.
- Never sign two different catalogues with the same sequence; clients refuse the second one.

## Proposed roles and thresholds (TUF stage)

| Role | Keys | Threshold | Storage | Expiry |
|---|---|---|---|---|
| root | 3 | 2 | hardware tokens, offline, different people and places | 1 year |
| targets | 3 | 2 | offline | 3 months |
| snapshot | 1 | 1 | release machine, online | 1 week |
| timestamp | 1 | 1 | online signer | 1 day |

The initial `root.json` ships with the application installer and is pinned by the installer's own Authenticode signature.

## Rotation, revocation, compromise and recovery

Today (manual, per machine):

1. Rotation without a gap: publish the new public key out of band; clients run `openhub trust add new.pub.json`; sign catalogues with old and new key for one expiry period; clients run `openhub trust remove <old id>`. Removing a key so that fewer keys than the threshold remain is refused.
2. Revocation after a compromise: stop signing with the key; publish a new catalogue with a higher sequence signed by the remaining keys; clients remove the key. Until a client removes it, the attacker can sign if the key alone meets that client's threshold.
3. Fast-forward recovery: if an attacker published a very high sequence, a client that accepted it refuses all lower sequences. Recovery is to remove the key and delete `seen_sequence` and `seen_payload` from `state.json` while OpenHub is closed. This is a manual step and a known gap.

With TUF: root rotation is a signed chain, so clients follow a rotation automatically; a compromised online key (snapshot or timestamp) is replaced by a new root version without user action; fast-forward is undone by rotating the affected role's keys.

## Assumptions

- The user's computer and the OpenHub data folder are not compromised. A local administrator can change `config.json`.
- At least `threshold` signing keys stay secret.
- The clock is roughly right; a clock far in the past makes expired catalogues look valid, a clock far in the future refuses valid ones.
- Development and tests use only keys generated during the test run. No production key is created, requested or stored by this project or its CI.

## Not covered

- No transparency log of published catalogues.
- The OpenHub application binary itself is not code-signed.
- Authenticode revocation is not checked online; the signer is shown, not compared with an expected publisher from the catalogue.
- Proxy credentials are stored in plain text.

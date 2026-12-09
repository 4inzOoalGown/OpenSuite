# OpenHub security

## What OpenHub protects against

| Threat | Measure |
|---|---|
| Tampered or forged catalogue | Ed25519 signatures (ed25519-dalek), threshold of distinct trusted keys; with TUF: threshold signatures on root, targets, snapshot and timestamp (`tough`) |
| Replay of an old catalogue with vulnerable versions | Monotonic `sequence`, stored per client; lower sequences are refused |
| Two different catalogues with the same sequence | SHA-256 of the accepted payload is stored; a different payload with the same sequence is refused |
| Indefinite freeze (attacker keeps serving a stale catalogue) | `expires` date; expired catalogues are refused; with TUF a timestamp that expires after one day |
| Mix-and-match, fast-forward, key rotation (TUF) | snapshot and timestamp pinning, root rotation chain, rotation of a compromised role's keys; see TRUST.md |
| Tampered download | Exact size and SHA-256 from the signed catalogue, checked while streaming, file discarded on mismatch |
| Downgrade via plain HTTP | Only `https://` or relative sources; HTTPS-only redirects |
| Forged TLS certificate | Certificate validation is always on (Mozilla roots, the system store, or a CA file); there is no option to disable it |
| Resumed download mixing old and new bytes | The partial file is hashed again before resuming; the final SHA-256 covers the whole file; a mismatch discards it and downloads again |
| Malicious archive paths (zip slip) | Entries resolved with `enclosed_name`, no absolute paths or `..` |
| Archive bombs | Entry count and total unpacked size limits |
| Silent installer execution | MSI/NSIS artifacts are only downloaded and verified, never run |
| Launching outside the install folder | Entry path is canonicalised and must stay inside the version folder |
| Unattended destructive actions | CLI refuses install/update/rollback/uninstall without a TTY confirmation or `--yes` |

## What it does not protect against (yet)

- **Compromise of the signing key.** With threshold 1, whoever holds the key can publish anything. Use threshold 2 with keys held by different people for real releases.
- **Fast-forward with the signed catalogue (format 1)**: a key holder who publishes a very high sequence blocks later catalogues until the user resets `state.json`. With TUF (format 2) this is recovered by rotating the role's keys. See TRUST.md.
- **Key rotation and revocation with the signed catalogue** are local: `openhub trust add <file>`, `openhub trust remove <key_id>` and `openhub trust threshold <n>` change the trusted keys on one machine. With TUF, rotations reach clients through the signed root chain; `openhub trust tuf` switches a data folder (TRUST.md, Migration).
- **Code signing of the applications themselves** (Authenticode) is checked on Windows after download and shown. It decides only when the verified metadata names the expected `publisher` of an artifact; then a missing, invalid or different signature refuses the install. Online revocation is not checked. Installers are never started by OpenHub. Plan: WINDOWS-CODE-SIGNING.md.
- **Production TUF keys and publishing** do not exist yet. The `openhub dev tuf-*` commands make test repositories with throw-away keys only, and refuse to run unless `OPENHUB_DEV_TOOLS=1` is set.
- **Malicious but correctly signed software.** Signatures prove origin, not safety.
- The desktop application binary itself is not yet code-signed (plan: WINDOWS-CODE-SIGNING.md). This is **unverified** for production use.

## Signing key ceremony

Do this on an offline machine that is not used for anything else.

1. Build `openhub` from a reviewed commit.
2. Create one key per maintainer:
   ```bash
   openhub keygen --secret maintainer-a.key --public maintainer-a.pub.json
   ```
   The secret file is created with mode 0600 and refuses to overwrite an existing file.
3. Store each secret key on encrypted removable media, plus one offline backup in a separate place. Never commit it, never upload it to CI.
4. Publish the `*.pub.json` files in the release repository and in the project README, and state the key IDs in the release notes.
5. To publish: write `catalog.json`, run `openhub hash <file>` for each artifact to fill `size` and `sha256`, increase `sequence`, set `expires` (30 days is the default convention), then sign with each key. For several signatures, merge the `signatures` arrays of the signed outputs (the payload must be byte-identical).
6. Check before uploading:
   ```bash
   openhub verify catalog.signed.json --trust maintainer-a.pub.json --trust maintainer-b.pub.json
   ```
7. Re-sign with a new `expires` before the old one passes, even if nothing changed.

If a key is lost or exposed: stop publishing with it, generate a new key, publish the new public key through a separate channel, and tell users to run `openhub trust add new.pub.json` and `openhub trust remove <old key_id>`.

Planned rotation without a gap: add the new key on clients, sign catalogues with both keys for one expiry period, then remove the old key. A client refuses to remove a key when fewer keys than the threshold would remain.

## Local data safety

All changes to config, state, apps, downloads and staging run under an OS file lock (`openhub.lock`, owner in `lock-owner.json`). A second process gets a `busy` error naming the running operation; the OS releases the lock if the process dies. Each install, rollback and uninstall writes `pending.json` first; the next process that takes the lock clears staging, restores `.bak` folders, removes `.tmp` folders and reconciles the app named in the journal with `state.json`. `state.json` and `config.json` are replaced atomically.

## Reporting

Report vulnerabilities privately through GitHub security advisories on the OpenSuite repository. Do not open public issues for undisclosed vulnerabilities.

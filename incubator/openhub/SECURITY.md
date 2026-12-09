# OpenHub security

## What OpenHub protects against

| Threat | Measure |
|---|---|
| Tampered or forged catalogue | Ed25519 signatures (ed25519-dalek), threshold of distinct trusted keys |
| Replay of an old catalogue with vulnerable versions | Monotonic `sequence`, stored per client; lower sequences are refused |
| Indefinite freeze (attacker keeps serving a stale catalogue) | `expires` date; expired catalogues are refused |
| Tampered download | Exact size and SHA-256 from the signed catalogue, checked while streaming, file discarded on mismatch |
| Downgrade via plain HTTP | Only `https://` or relative sources; HTTPS-only redirects |
| Malicious archive paths (zip slip) | Entries resolved with `enclosed_name`, no absolute paths or `..` |
| Archive bombs | Entry count and total unpacked size limits |
| Silent installer execution | MSI/NSIS artifacts are only downloaded and verified, never run |
| Launching outside the install folder | Entry path is canonicalised and must stay inside the version folder |
| Unattended destructive actions | CLI refuses install/update/rollback/uninstall without a TTY confirmation or `--yes` |

## What it does not protect against (yet)

- **Compromise of the signing key.** With threshold 1, whoever holds the key can publish anything. Use threshold 2 with keys held by different people for real releases.
- **Key rotation and revocation** need a manual re-initialisation of clients. There is no root-of-trust document yet.
- **Code signing of the applications themselves** (Authenticode) is not checked by OpenHub. Windows SmartScreen and the user decide for installers.
- **Malicious but correctly signed software.** Signatures prove origin, not safety.
- The desktop application binary itself is not yet code-signed. This is **unverified** for production use.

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

If a key is lost or exposed: stop publishing with it, generate a new key, publish the new public key through a separate channel, and tell users to re-run setup with the new key.

## Reporting

Report vulnerabilities privately through GitHub security advisories on the OpenSuite repository. Do not open public issues for undisclosed vulnerabilities.

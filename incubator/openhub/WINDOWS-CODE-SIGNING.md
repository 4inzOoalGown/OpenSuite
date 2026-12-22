# Windows code signing plan

Status: plan. No certificate exists, none has been requested, and no production signing key is created or used by this repository or its CI.

Two different things are signed on Windows, and OpenHub treats them separately (see TRUST.md, "Four separate checks"):

1. **OpenHub's own installer and executable** (`openhub-app.exe`, the MSI and NSIS installers, `openhub.exe`). Signed by the OpenHub project so that Windows SmartScreen and administrators can verify where they come from. The installer also pins the first TUF `root.json` it ships.
2. **Applications installed through OpenHub.** Signed by their publishers. OpenHub checks the Authenticode signature after download and compares the signer with the `publisher` named in the verified update metadata.

## Who holds which key

| Key | Holder | Storage | Used for |
|---|---|---|---|
| OpenHub code signing certificate (OV or EV, RSA 3072 or ECDSA P-256) | the OpenHub release maintainers, two people with access | cloud HSM or hardware token; never exported, never on a CI runner as a file | signing release builds of OpenHub |
| Timestamping | public RFC 3161 time-stamp authority of the certificate vendor | – | countersignature so signatures stay valid after the certificate expires |
| Application publishers' certificates | each application's own maintainers | their own HSM or token | signing their `.exe`/`.msi`; OpenHub never holds them |
| TUF root and targets keys | release maintainers (TRUST.md) | offline hardware tokens | update metadata; independent of Authenticode |
| Test certificate | CI job | generated in the job, discarded with the runner | CI tests only |

Since June 2023 publicly trusted code signing keys must live in a hardware security module (CA/Browser Forum baseline requirements), so a certificate file on disk is not an option for production.

## Signing options

| Option | How it works | Fits | Concerns |
|---|---|---|---|
| Azure Trusted Signing (Artifact Signing) | Microsoft-managed certificate and HSM; `signtool` with the Trusted Signing dlib, authenticated with an Entra ID identity; GitHub Actions through OIDC federation, no stored secret | low cost, short-lived certificates, no hardware to manage, timestamping included | eligibility rules for individuals and organisations, availability by country, Microsoft account dependency |
| Cloud HSM with a CA certificate (Azure Key Vault Premium, AWS CloudHSM, Google Cloud KMS) | the CA issues a certificate for a key generated in the HSM; signing through `AzureSignTool`, `jsign` or a KSP/PKCS#11 provider | vendor of choice, works from CI with OIDC-scoped access | HSM cost, setup of the provider on Windows runners |
| Hardware token (USB, EV certificate) | key on a token at a maintainer's machine | no cloud dependency | signing cannot happen in CI; release depends on one machine and person |
| SignPath.io (free tier for open source) | signing service that builds or receives the artifact and signs it with a certificate it holds | free for qualifying OSS projects, approval workflow | third party holds the key; policy review needed |

Recommendation: Azure Trusted Signing if the project qualifies; otherwise a cloud HSM with an OV certificate and `jsign`/`AzureSignTool` from the release workflow. Either way, signing runs only in a separate release job with manual approval, on tags, with OIDC-scoped credentials that the pull request workflows cannot reach.

## Timestamping

Every signature is countersigned with an RFC 3161 time stamp (`signtool sign /tr <tsa> /td sha256 /fd sha256`). Without it a signature becomes invalid when the certificate expires. Use the TSA of the certificate vendor; record the TSA URL in the release notes. A failed time stamp fails the release.

## CI with a throw-away test certificate

Runs in the Windows CI job of OpenHub (`.github/scripts/windows-test-signing.ps1`, test `a_throwaway_test_certificate_is_checked` in `crates/openhub-core/tests/windows.rs`). The script signs a copy of the built app with `Set-AuthenticodeSignature` instead of `signtool`:

1. Generate a self-signed code signing certificate in the job (`New-SelfSignedCertificate -Type CodeSigningCert -CertStoreLocation Cert:\CurrentUser\My -Subject "CN=OpenHub CI Test"`), valid for one day.
2. Sign a test executable with it (`signtool sign /fd sha256 /sha1 <thumbprint>`), without a time stamp.
3. Check that OpenHub reports it as **not trusted** (the certificate is not in a trusted root store), and that an artifact naming `publisher: "OpenHub CI Test"` is refused for that reason.
4. Add the certificate to the runner's `LocalMachine\Root` store only, check that the signature is then reported valid with signer `OpenHub CI Test`, that the publisher check passes for that name and refuses another name, and remove it again (also when a check fails).
5. The certificate and its private key exist only in the runner's user store and are discarded with the runner. They are never uploaded as artifacts and never used for releases.

The existing Windows tests already cover: an unsigned test executable is reported unsigned; a signed system program is valid; a copy with one changed byte is not (`tests/hub.rs`, Windows only).

## When Authenticode is enforced

| Stage | OpenHub's own builds | Applications installed through OpenHub |
|---|---|---|
| Now | not signed; BUILD.md and SECURITY.md say so | signature checked and shown on Windows; enforced only when the verified metadata names a `publisher` for the artifact |
| First signed release | release builds signed and time-stamped; CI checks the signature of the built installer before upload | publishers start naming `publisher` in the catalogue for their Windows artifacts |
| After all Windows artifacts in the catalogue name a publisher | – | a catalogue validation rule can require `publisher` for every `windows-*` artifact of kind `msi`, `nsis` or a zip with an `.exe` entry; then Authenticode is enforced for all Windows installs |

Online revocation checking stays off (no network access from WinVerifyTrust); revoked publisher certificates are handled by removing or changing `publisher` in the metadata.

## Not done

- No certificate, HSM, Trusted Signing account or signing secret exists.
- OpenHub does not ship a `root.json` in its installer yet.

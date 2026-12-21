# Security Policy

## Supported versions

| Version | Supported |
| ------- | --------- |
| 0.1.x   | Yes       |
| < 0.1   | No        |

## Report a vulnerability

Please report security issues privately. Open a private vulnerability report from the **Security** tab of this repository, or contact the maintainer through GitHub. Do not open a public issue for a vulnerability.

Include, if you can:

- The affected Murmur version.
- What you did and what happened.
- Any proof of concept, without keys, tokens, or private data.

You will get an acknowledgement within 7 days, and a fix will be released as soon as it is ready. Please keep the report private until the fix is public.

## Scope

Murmur is a local-first Windows app. In local mode, audio never leaves the machine, and there is no telemetry. Provider keys are stored through Windows protection, not in plain settings files.

The update check to GitHub Releases is the only automatic network call. It sends no audio, no identifiers, and no telemetry.

## Verifying a release

Every release publishes `SHA256SUMS.txt`, a Sigstore signature for it, and a provenance attestation. Verify the checksums and the signature before you install:

```sh
sha256sum -c SHA256SUMS.txt
cosign verify-blob --signature SHA256SUMS.txt.sig --certificate SHA256SUMS.txt.pem --certificate-identity-regexp 'https://github.com/PedroNascimento09/murmur/.*' --certificate-oidc-issuer https://github.com SHA256SUMS.txt
gh attestation verify Murmur-Windows-Setup.exe --repo PedroNascimento09/murmur
```

The app also checks the downloaded archive against `SHA256SUMS.txt` before it installs anything.

## Out of scope

- Reports that need you to run untrusted models or CLI agents with access to your secrets.
- Issues in third-party models, providers, or Windows itself.
- Social engineering, spam, and theoretical issues without a working proof.

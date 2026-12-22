# Security Policy

## Supported Versions

Only the latest release on `main` is actively supported with security updates.

## Reporting a Vulnerability

If you discover a security vulnerability in Aegis, please **do not** open a public issue.
Instead, report it privately via GitHub Security Advisories:

- https://github.com/MaxwellMVP/Aegis/security/advisories/new

Please include a clear description, reproduction steps, and potential impact.

## Threat Model Notes

- Aegis is a local-first password manager for Windows. Processes running under the same Windows user account are outside the threat model.
- Updates are downloaded over HTTPS from GitHub Releases and verified for integrity using `SHA256SUMS.txt` (binaries are not Authenticode-signed).
- Browser integration currently runs as an unpacked MV3 extension with a pinned `key` in `manifest.json` until store publication.

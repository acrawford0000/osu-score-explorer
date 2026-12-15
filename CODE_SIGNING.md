# Code signing policy

**Current status** — The Windows 0.12.1 installer and Score Explorer executables have no Windows publisher signature (Authenticode). Windows may display “Unknown publisher.” The project has no approved signing provider yet. Development builds and CI artifacts are for verification only.

Download the installer or portable package from [GitHub Releases](https://github.com/acrawford0000/osu-score-explorer/releases/latest). The installed app verifies the update signature and signed version with a public key embedded in the app before it accepts an update. That check applies to updates inside Score Explorer. It does not verify a first download for Windows. The release includes SHA-256 checksums for comparing downloaded bytes.

## Release responsibilities

The proposed Windows signing roles for the current single-maintainer project are listed below. Confirm the roster and MFA before enabling requests.

| Responsibility | Proposed maintainer |
| --- | --- |
| Authorized author and committer | [@acrawford0000](https://github.com/acrawford0000) |
| Review of outside contributions, including build scripts | [@acrawford0000](https://github.com/acrawford0000) |
| Manual approval of each signing request | [@acrawford0000](https://github.com/acrawford0000) |

## Requirements before publisher signing

- Require multi-factor authentication on source control and signing accounts. Review contributions from outside the trusted team before merging.
- Build reviewed source on GitHub-hosted runners and retain the commit, workflow run, product, version and artifact hashes. Never sign an uploaded binary supplied by a contributor.
- Restrict requests to the project's own Windows programs and installer. Preserve upstream binaries, signatures, licenses and notices.
- Approve each request manually after checking its provenance and exact files. Verify the returned signatures and installer payload before signing the final update, publishing checksums or announcing a release.

See the [privacy policy](PRIVACY.md) and [maintainer checklist](docs/windows-signing.md).

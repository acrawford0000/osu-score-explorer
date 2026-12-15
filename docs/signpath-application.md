# SignPath Foundation application draft

The repository owner can use this draft with the [application form](https://signpath.org/apply) after reviewing the [readiness checklist](windows-signing.md). No application has been sent. Confirm all statements when submitting. Enter contact details privately in the provider form.

| Item | Proposed response |
| --- | --- |
| Project | osu! Score Explorer |
| Windows product name | Score Explorer |
| Category | Desktop utility for local game statistics and replay management |
| Platform and formats | Windows x64, per-user NSIS installer and portable ZIP |
| License | [GNU GPL version 3](../LICENSE) |
| Website and source | [acrawford0000/osu-score-explorer](https://github.com/acrawford0000/osu-score-explorer) |
| Downloads | [Current release](https://github.com/acrawford0000/osu-score-explorer/releases/latest) and [version history](https://github.com/acrawford0000/osu-score-explorer/releases) |
| Maintainer | [@acrawford0000](https://github.com/acrawford0000), subject to owner confirmation |
| Project policies | [Code signing policy](../CODE_SIGNING.md) and [privacy policy](../PRIVACY.md). Use published links after review and merge. |

## Short description

osu! Score Explorer is an independent, open-source Windows desktop app for players who want to browse their own osu!stable and osu!lazer score histories. It reads local game databases, calculates performance estimates, compares players, suggests retries, charts progression and exports available replays. Local exploration works offline. Optional network features include map recovery and online replay lookup. The app can also check for updates and refresh public player names.

## Why signing helps

We distribute an installer and a portable ZIP through GitHub Releases. The built-in updater verifies the version and installer bytes with a dedicated update key. We want Windows users to be able to verify the publisher of the first download and the installed executables. We are requesting Foundation signing for our own Windows binaries and installer. We will retain upstream binaries and their original signatures.

## Public evidence

- The repository opened in November 2026. As of December 14, 2026, GitHub lists 11 stable releases, including [0.11.0](https://github.com/acrawford0000/osu-score-explorer/releases/tag/v0.11.0). The project is young. The release history demonstrates active maintenance. User adoption has not been independently measured.
- [Windows installer and update checks](https://github.com/acrawford0000/osu-score-explorer/actions/runs/49419368164) and [live release feed verification](https://github.com/acrawford0000/osu-score-explorer/actions/runs/49419722109) document upgrade testing.
- [Hosted unsigned build](https://github.com/acrawford0000/osu-score-explorer/actions/runs/49432281119) records commit provenance, locked dependency restoration, tests and an audit of the actual NSIS payload including the privacy notice. The CI artifact expires in seven days. Provide a fresh run when applying.
- The [build workflow](../.github/workflows/windows-candidates.yml) has read-only repository access. The intended scope covers the two Tauri application variants, the project's diagnostic binary and the final installer. The bundled Node and Realm binaries and installer helpers are excluded.

## Questions for the provider

1. Will you accept a staged workflow that signs the two application variants and diagnostic binary, then packages and signs the installer in a later hosted step? How should the generated NSIS uninstaller be handled?
2. What additional evidence would you need to establish reputation for a young, single-maintainer project? Are there additional reviewer requirements in this situation?
3. Please confirm the installation controls required for automatic public account-ID lookups and update checks before activation.

## Complete privately

Supply your name, contact email, affiliation if applicable, position, how you found the program and any requested ownership verification. Check the current terms, the MFA status of all accounts and the actual release controls. Include genuine links to independent community discussion, issue reports, reviews or package listings if available. Omit personal score data, private correspondence, API credentials, account recovery details and signing keys.

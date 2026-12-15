# Development

The desktop application uses Tauri 2, Svelte 5, TypeScript, Rust, and an app-owned SQLite index. The lazer reader uses a bundled Node/Realm runtime and opens an immutable read-only snapshot. Source game databases are never migrated or modified.

## Requirements

- Node.js and npm.
- Stable Rust with Cargo and rustfmt.
- On Windows x64, use the MSVC toolchain, Visual Studio C++ Build Tools and Microsoft WebView2.
- On Ubuntu 24.04 x64, install the build packages listed in [Tauri desktop checks](../.github/workflows/tauri-desktop.yml).
- On macOS 15 Apple Silicon, install Xcode Command Line Tools.

## Windows setup

```powershell
npm ci
npm ci --prefix runtime
Copy-Item (Get-Command node.exe).Source runtime/node.exe
npm run tauri -- dev
```

The Windows preview locates its lazer runtime in either a `Score Explorer.runtime` folder beside the executable or the project's `runtime` folder during development. Keep `node.exe`, the Realm dependencies, `import-lazer.cjs`, and `statistics.cjs` together. Runtime binaries and dependencies are not committed to the repository.

For browser-only UI work, use `npm run dev` and choose the sample library. Native imports require the desktop app.

## Ubuntu and macOS setup and releases

For development, install a native Node.js and use the matching Realm binding for the host system.

```sh
npm ci
npm ci --prefix runtime
cp "$(command -v node)" runtime/node
npm run tauri -- dev
```

For releases, use [Tauri desktop checks](../.github/workflows/tauri-desktop.yml) on the final commit of `main`. The Ubuntu 24.04 x64 and macOS 15 Apple Silicon jobs test the UI and Rust library, then package the optimized app with native Node and Realm binaries verified by SHA-256. Each job extracts the archive, starts the app in a disposable profile, checks the SQLite library and reads a synthetic Realm snapshot. The credential tests use an isolated Secret Service session on Linux and a temporary Keychain on macOS.

Download both workflow artifacts and verify the enclosed checksums. Publish the two `-portable.tar.gz` archives alongside the Windows assets and include their hashes in `SHA256SUMS.txt`. These are manual updates. The macOS build is a terminal-launched executable without notarization. Keep the Windows update manifest limited to the signed NSIS installer.

## Windows releases

See [Windows signing and verification](windows-signing.md) for the separate hosted dry run, signing scope and checks required before enabling publisher signing.

After installing the runtime dependencies and copying a Windows x64 Node binary into `runtime/node.exe`, prepare the redistributable runtime and build the optimized installer:

```powershell
npm run release:prepare
npm run tauri -- build --config src-tauri/tauri.release.conf.json
```

The separate release configuration packages a per-user NSIS setup executable with `Score Explorer.runtime` beside the installed app. It can obtain WebView2 if missing. Staging excludes unused Android/Apple Realm libraries and includes Node and dependency license notices. The runtime preparation checks the actual bundled Node/Realm combination. Generated runtime files are ignored by Git. Release builds never fall back to a developer workspace for the lazer reader.

A portable package contains `Score Explorer.exe`, the complete `Score Explorer.runtime` directory, and license notices. Keep the runtime directory beside the executable after extraction. Portable users need WebView2 installed. Publish checksums with the Windows assets and verify both the setup archive and the standalone runtime before publishing.

### Signed release checklist

Keep the app identifier, product name, publisher, current-user installation mode and executable name stable. The Windows installer and portable ZIP use separate bundle markers. The update path also checks the registered install location, so a portable copy alongside an installation cannot launch NSIS.

Use PowerShell 7 on the release machine. Keep the encrypted Tauri private key outside the repository, together with its matching public key and a Windows user-protected password file. The default directory is `$HOME/.tauri/score-explorer`. Keep a separate secure backup of the key and its **recoverable password**. The DPAPI file alone cannot recover the password on a different computer or account. Losing the signing key would require existing users to run setup manually again.

After building, supply a short plain-text release summary and a fresh output folder outside the checkout.

```powershell
./scripts/package-windows.ps1 -OutputDirectory "$HOME/Downloads/ScoreExplorer-release" -NotesFile "$HOME/Downloads/changes.txt"
```

The packaging script signs the NSIS binary with its version, prepares the portable ZIP and builds `latest.json` and SHA-256 checksums. This updater signature is separate from Windows Authenticode. Attach the setup, detached signature, ZIP, manifest and checksums to a draft named `v<version>`. Publish as the latest stable release only after verifying all files. Future releases need the same manifest filename and the same key.

The [Windows upgrade workflow](../.github/workflows/upgrade.yml) starts with the official, hash-checked 0.12.0 installer in an isolated Windows user profile. After uploading the signed setup, portable ZIP and manifest to the draft for 0.12.1, choose **Run workflow → Staged**. It checks the direct installer, restart, install on close and tampered updates using the previous release's actual updater. The checks cover one installation at the original custom path, the saved library, identity links, PP, user preferences and the packaged reader. After publishing, select **Live** to verify that the old app reads the public feed, downloads the expected installer and updates on close. Independently compare the published bytes with `node scripts/verify-update.cjs <output-folder> --published`. The default **Direct** suite tests the installer and opens the extracted portable ZIP alongside it to check the saved library and manual update mode. Review the pinned baseline hash and target versions for the next release.

## Checks

```powershell
npm run check
npm test
cargo test --manifest-path src-tauri/Cargo.toml --no-default-features
npm run tauri -- build --debug --no-bundle
```

## Replay handoff

The system choice uses the desktop `.osr` handler. Launchers are picked in a native dialog and stored in the local app database. Only an unchanged, recently exported file can be handed off. A chosen executable gets one absolute path argument without shell interpolation. macOS application bundles use `open -a`. A stable Wine wrapper must accept the path and translate it as needed for the selected prefix. See [lazer’s desktop handler](https://github.com/ppy/osu/blob/master/osu.Desktop/Program.cs), [stable file associations](https://github.com/ppy/osu-stable-issues/issues/1277) and [Linux registration reports](https://github.com/ppy/osu/discussions/38330).

Manual release coverage should include a running and a closed client, Unicode paths with spaces, an unavailable launcher, missing map revisions, and a failed handoff followed by Show in folder. Separate dispatch success from successful playback in the game.

## Source import and identity

See [incremental imports](scan-performance.md) for scan recovery, worker limits and benchmark methods. Unchanged sources are skipped using source fingerprints. Changed stable databases are parsed once and compared against a hash set of known records before map resolution or calculation. Lazer uses source GUIDs and score-input fingerprints to avoid recalculating unchanged plays.

The configured folder list is persisted in the app database. Fingerprints are scoped to normalized client/folder identities; the original single-install settings are migrated automatically. Stable custom Songs paths remain attached to their own install. Artwork and replay references retain alternate copies across installs. Removing a folder stops future scans of that path and preserves imported history. Exact reimported lazer results can be linked across differing GUIDs only when player identity, timestamp, ruleset, gameplay semantics, judgments, score, combo, and mod settings match.

Cross-client links use namespaced legacy IDs and complete result checks, with conservative fingerprint matching when IDs are absent. Native lazer plays are never merged with stable merely because results resemble each other. Raw records are retained independently of canonical links. Verified duplicate pairs can establish player-name aliases for a shared online user ID. Placeholder/guest IDs (including 1) are excluded, including when reading older caches.

Lazer statistics can use older PascalCase or newer snake_case judgment names. Normalization and ruleset-specific mapping are tested independently. Full mod settings are retained for calculations.

Player filtering uses `id:<online ID>` when available. Names are trimmed and compared case-insensitively. Stable names join an account only when ownership is unambiguous. Selected/default account profiles are checked in a background task and cached for seven days; public `previous_usernames` and `join_date` supply historical aliases and account creation dates. Only a few conflicting known username holders are checked, with paced requests, response limits, timeouts, and failure cooldowns. Existing cached matching works offline. No credentials or private profile fields are retained.

Legacy lazer imports can assign the current holder of an old replay username (see [ScoreImporter.populateUserDetails](https://github.com/ppy/osu/blob/974f9621c696cdc50ebf8886eeea79577f0e0c0c/osu.Game/Scoring/ScoreImporter.cs)). Such legacy IDs are rejected for plays predating that account's creation; profile history can then associate them with a unique older account. Genuine native lazer IDs remain intact. When both holders could own an unidentified play, it remains ambiguous. Settings also offers explicit saved name associations. Original score names and raw records remain unchanged. Exploration and progression share this identity filter.

Close lazer for an import of a changed database. The Windows snapshot reader requires a read handle that excludes active writers. Imports and calculations run outside the UI thread.

## Local data

App data is stored under `%LOCALAPPDATA%/dev.score-explorer.desktop`. Personal scores, game database snapshots, credentials, and build output must not be committed or included in public screenshots.

Source filters default to both stable and lazer. Missing values are shown as unavailable rather than zero, and chart averages count only available values while exposing their coverage.

## Search and replay checks

The Rust desktop commands serialize library snapshots as UTF-8 bytes. The UI transfers the response buffer to one worker, where it gets decoded and indexed. Explore requests pages and counts, while progression, retries, comparisons, account previews and attempt history request their own summaries or rows. Selection survives paging by ID. The worker caches the latest ordered references and totals, invalidating them on patches, identity changes and snapshot replacement. The UI coalesces text input for 120 ms and ignores stale replies. CSV export runs over every matching row in that same worker.

Local replay detection/export runs in Tauri blocking tasks. Stable replay filenames use map MD5 and Windows file time. Lazer replay paths come from `Score.Files` in a read-only snapshot, cached by source fingerprint. Exports validate the replay header and copy the original bytes, preserving newer metadata. Merged scores can use either retained source copy. The destination is a user-selected folder and new files are created exclusively, with numbered names on collisions.

For a 30,720-score browser UI fixture, open `/tests/preview.html` on the dev server. Add `?fresh` to clear the fixture's default export folder. It uses synthetic scores and simulated native dialogs/exports, records input delay and long tasks, and never reads game files. Rust tests and the private `inspect-library --replay-audit` diagnostic exercise real file export separately.

### Online replays

Settings connects an osu! API application through client-credentials/public scope. The backend validates credentials before saving them. On Windows, current-user DPAPI protects the value in the application database (`osu_api_connection_dpapi_v1`). On macOS it uses Keychain, and on Linux it uses Secret Service. If the secure store is unavailable on Linux or macOS, the validated credentials stay in memory for this session. Bearer tokens remain in memory. Startup reconnects in a blocking worker independently of library loading. No secret is returned to the frontend. Disconnect keeps saved details and disables automatic reconnection. Forget removes the saved connection. Failed replacement credentials preserve the previous saved and active connection. The friend whose scores are imported does not need to authenticate. Requests use the official `/api/v2/scores/{id}` and `/api/v2/scores/{id}/download` endpoints for unified IDs; stable legacy IDs use `/scores/{ruleset}/{legacy-id}` and its download route. Merged aliases retain alternative online IDs. Missing IDs are never guessed from usernames or beatmap titles. [osu! API documentation](https://osu.ppy.sh/docs/index.html) and [the server's download implementation](https://github.com/ppy/osu-web/blob/master/app/Http/Controllers/ScoresController.php) define these routes.

Only visible scores and the opened score are checked, after local replay detection and a short typing debounce. Checks run sequentially off the UI thread, share an official API request budget with beatmap ID lookups, and leave stale page results unused. Availability is cached per namespaced score ID and score-input fingerprint: positive results for 24 hours, missing results for six hours. Authentication errors, timeouts, server errors, and rate limits are not cached as missing. Retry-After pauses checks and the interface can retry later. API errors do not affect local exports.

The replay is downloaded only on an explicit export action. Responses are size bounded; downloaded bytes must parse as a replay and match a retained score's ruleset, map hash, timestamp, combo, judgments, and legacy total score where applicable. The original file, including lazer extensions, is preserved. Server filenames are ignored; exports share the sanitized local filename and collision-safe destination flow. Successful export paths are indexed and revalidated for future local availability; the app does not silently retain another replay binary. No beatmap or background is needed to export a replay.

`?replays=online&fresh` exercises online buttons, connection, the initial destination prompt, and reuse of the exported replay with a synthetic browser fixture. Native HTTP fixtures cover OAuth/public headers, namespaced IDs, cached availability, merged-ID fallback, rate limiting, missing replays, invalid content, score mismatches, preserved extensions, and collision handling. These tests simulate the API; a real authenticated server download requires user-provided API credentials.

## Local music playback

Score details resolve audio across configured libraries in blocking tasks, using a read-only cache connection. Playback requests never refresh the lazer snapshot or wait for its replay-index lock. Missing files return an unavailable message; the interface stops waiting after eight seconds and ignores late replies after a timeout or a change of score. Stable uses the shared beatmap index, with legacy catalog lookup only before an index exists; lazer audio references share the source-fingerprinted read-only media index. Paths must resolve inside the appropriate Songs/file-store root. Only the resolved file is granted access through Tauri's asset protocol, which supports ranged streaming for seeking. The interface retains one audio element across views, starts at time zero, and stores volume locally. Floating controls stay within the application; there is no separate OS window or online audio fetch.

The browser fixture provides a generated silent WAV for playback, seek, float/dock, and drag checks. `inspect-library --audio-audit <app-cache.sqlite>` checks installed audio resolution without playing music.

## Copying tables

Score table view copies the currently displayed page in its filtered/sorted order; progression copies the displayed metric and all displayed periods. Values use the same rounding, percentages, dates, and unavailable markers as the interface. Discord output uses aligned plain-text code blocks, with repeated headings in chunks at most 2,000 characters. The first click copies the first part; subsequent controls copy the remaining parts or the entire snapshot. Copying never posts to Discord. Long song labels are shortened with an ellipsis to keep columns readable, and line breaks/backticks in labels cannot escape the code block. Tests cover row preservation across parts, numeric alignment, Unicode widths, and formatting escapes.

Use `?audio=missing` or `?audio=hang` on the browser fixture to exercise missing-file feedback and timeout recovery.

## Shared beatmap index

Stable imports match exact MD5 revisions across every configured stable Songs folder and indexed lazer file store, including standalone score archives without their own beatmap catalog. The first scan indexes local `.osu` files; later scans reuse unchanged file stamps. Only hashes, metadata, and validated media paths are cached. Per-source index generations let an ordinary rescan repair previously unmatched scores without recalculating existing PP results. Removed files retain descriptive metadata but are never used for calculations or playback.

The sibling `osu!.db` catalog has its own fingerprint in each stable source configuration. Adding, replacing, or removing it refreshes descriptive metadata even when `scores.db` is unchanged, while reusing cached calculations. A catalog can identify a score's song and difficulty without containing the actual `.osu` file needed for PP calculations or any audio/artwork. `inspect-library --map-audit <stable-folder> [hashes...]` reports score-to-catalog coverage and selected exact-revision matches without modifying game files.

## Missing beatmap downloads

Import and Settings expose the same optional no-video downloader and destination. A new batch takes its player filter from Explorer. A single transaction persists the active player, destination and missing hashes in `download_batch` and `download_batch_maps` alongside the jobs. Resume uses those hashes even after a restart or a new import. Automatic downloads defer to resumable work. Legacy jobs at the last destination are labeled as having unknown player scope. Catalogs are indexed once per file stamp into an MD5-to-beatmap/set-ID cache. Unknown hashes use the official OAuth client-credentials public scope and checksum lookup. The shared Settings API connection supplies these credentials from the backend; download requests no longer accept separate frontend credentials. No official credentials are sent to mirrors. API lookup is paced to at most one request per 1.1 seconds. Transient failures and HTTP 429 use bounded retries and Retry-After/backoff.

Downloads use the MIT/Apache-2.0 `osu-downloader` library from DesireThings/osu-shelf-legacy, pinned at `17ee63688d6b29bc8dede70be92aac44534fdc18`. Up to three sets download concurrently through a shared scheduler. Eight no-video mirrors are configured: Nerinyan, osu.direct, Sayobot, Beatconnect, osudl, Catboy, Hinamizawa, and Nekoha. Rate limits, transient failures, and unavailable downloads trigger bounded retries and source failover; scheduler cooldowns survive batches within the queue. ZIP validation checks downloaded archives before a single coordinator installs files and writes SQLite. Extraction also strips video, validates paths and symlinks, enforces size/count limits, and uses a fresh folder without overwriting custom maps. Archives are temporary. The destination is a shared map library, with no synthetic game score database.

The global three-transfer limit covers both primary and fallback attempts. Nekoha remains the primary; normal request-spacing waits do not redirect otherwise healthy work onto slower mirrors. A failed or rate-limited primary routes that map through the remaining providers, retaining shared cooldowns. Connection establishment is limited to five seconds and response/read stalls to eight seconds per attempt; continuously progressing transfers have no whole-file time cap. The dependency's `test-helpers` feature exposes its HTTP-client override, used here to apply those production timeouts while preserving manual redirect handling. The UI reports active transfers and distinguishes downloaded sets from completed installations. Regression tests cover a server that never sends headers, three simultaneous transfers, avoiding cold fallbacks on healthy work, and 404/429 failover.

After each install, only the new `.osu` files are hashed and indexed. An expression index resolves affected raw score rows by MD5. Stable calculations reuse the same ruleset/completeness policy; native lazer calculations reconstruct retained judgment/mod/maximum statistics. Existing PP is preserved. Changes commit in one transaction and the interface polls lightweight status plus score patches; it preserves canonical source/player aliases and sends updated summaries to the query worker. Artwork can load when its availability changes. No complete stable/lazer database scan is triggered per download, and Explorer does not edit osu!.db. Stable's own song-select refresh is independent.

Unmatched historical revisions and API not-found results remain unavailable rather than repeatedly downloading the current set. Upgrading from the old single-mirror policy retries prior failures once. Manual retries and external filesystem watching remain roadmap items. Local HTTP tests exercise the production library's 404/429 failover and concurrent downloads, alongside authentication, archive validation, exact matching, score patches, and calculation persistence.

## Calculator selection

The desktop default is the Rust 2026 rules port (`rosu-pp-gemini` 5.0.4, revision `ba1741510d798c35f86b8aec6e026d5cb5399571`). This is a community port of lazer rules, not the official C# engine. The previous rosu-pp 4.0.1 calculator remains selectable. New results are keyed by engine and input fingerprint in `calculator_results`; original rosu results stay in their existing tables. Switching engines changes the projected view, without deleting either cache. Missing new-engine results are displayed as pending and computed by a background worker, grouped by exact map revision with shared difficulty attributes per ruleset/mod combination. Score patches are capped at 1,000 per poll and sent incrementally to the search worker.

Private validation against 20 public standard top plays found an average absolute PP difference of 0.0078 and a maximum of 0.071; ten taiko top plays differed by less than 0.0005 PP. These are close comparisons against those samples, not a guarantee of exact agreement for every map, mod, or future rules update. Profile JSON and personal reports are not distributed with the source.

## Other limitations

Some unsupported mod settings or missing map revisions cannot be recalculated. Combined identity checks leave ambiguous records separate. The score worker still holds one full history, and loading or replacing it can temporarily use additional memory for the serialized snapshot. Indexed queries directly against SQLite remain an option for much larger libraries.

Replay checks stay limited to the visible page and opened score. Individual lookup failures are recorded in the page status and do not terminate the remaining checks. Metadata mismatches try alternative stored online IDs and are persisted separately from unavailable replays, keyed by namespaced ID and input fingerprint, for 24 hours. Changing relevant imported score data invalidates that mismatch. Existing availability cache lifetimes remain 24 hours for available replays and six hours for unavailable replays. Temporary failures are not saved as unavailable. HTTP 429 pauses the page and schedules a retry after the cooldown. Progress shows checked, available and unverified counts.

Online replay verification compares map, ruleset, time, combo, primary judgments and legacy score. Standard's Geki/Katu combo-end bonus counters and taiko's unused auxiliary counters are not required to match reconstructed web headers. Catch's Katu and mania's Geki/Katu remain strict. The server reconstructs legacy replay headers from its score model: [LegacyReplayFile](https://github.com/ppy/osu-web/blob/master/app/Libraries/Score/LegacyReplayFile.php). Tests cover absent standard bonuses, byte-preserving export to the requested directory, and rejection of different meaningful judgments. Expanded scores link to the official site using unified IDs or the legacy ruleset namespace; only validated numeric IDs are passed to the system browser.

## Search, comparison and retry checks

Tests under `tests/exploration.test.ts` cover the [stable flag table](https://github.com/ppy/osu-api/wiki#mods), UTC cutoffs, conflicts, mod combinations, per-player ranking, later FCs and the CSV serializer. `tests/comparison.test.ts` checks attempt identity and shared maps. Search, progression drill-down and CSV export share `resultsFor`. The search worker exports the whole filtered result independently of the current page. Desktop export opens a native save dialog and browser tests use a download stub.

Retry calibration and ranking use the same background history as search. The app retains separate local lists by player key, ruleset and sample state. `src/lib/retry.test.ts` uses a fixed clock for sparse histories, old peaks, repeated outliers, declines, recent rough runs and FC timing. For a browser check, open `/tests/preview.html?retry` on the development server. A 4.6★ favorite should qualify while a 6.8★ play from the same year remains outside the measured 4.65★ ceiling. Lower the cap to 4.4★, raise it above 7★, then pin the favorite, type a note and reload. A pin survives changes to the search filters.

Use `/tests/preview.html?identity=reused` for the two-player fixture and `/tests/preview.html?downloads=paused` for a saved destination. These use synthetic scores and stubbed Tauri commands. They do not need a game installation or API credentials.

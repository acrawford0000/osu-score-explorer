# Planned features

## Next priorities after 0.12.1

- [ ] Build a replay viewer and offer **Watch replay** on scores with an available replay. Keep export and Open in osu! available.
- [ ] Move the desktop interface from Tauri to a native UI. Evaluate egui and Nuklear with the score browser and replay viewer, keeping the Rust library and existing user data compatible.

### Recover a missing score or replay

- [ ] From a score, locate the exact beatmap locally, download its set, skip it or retry one failed item. Explain whether a lookup needs the API, the network failed, or only a different revision was found. Keep exact-hash checks for calculations and replays. [Why revisions change](https://github.com/ppy/osu/issues/37372)
- [ ] Distinguish local, verified online, unavailable and unchecked replays at a glance. Filter confirmed results without treating unchecked pages as missing. Keep lookups limited to visible or requested plays.
- [ ] Check real replay playback with both clients on Windows and with native lazer and a stable Wine wrapper on macOS and Linux. Include a running client, a missing map revision and incompatible replay formats.
- [ ] Revalidate local availability for the suggested retry maps when files move outside Explorer. Offer recovery if a map disappeared since the last scan.

### Manage shared and borrowed libraries

- [ ] Name and hide individual sources. Track every score’s source memberships, preview affected plays, and preserve shared plays if another folder still owns them.
- [ ] Offer a manual conflict review when two pins for the same attempt carry different notes or a saved username maps to multiple IDs. Keep ambiguous names separate.
- [ ] Add a local-only preference covering automatic profile lookups, replays and beatmap recovery.
- [ ] Show newly repaired maps by source after a rescan and offer a single action to retry failed folders.

## Experiments

- [ ] Compare the five automatic picks with sorting by estimated FC gain. Check time to choose a map and whether the player retries it. Evaluate the 30/120-day limits and accuracy thresholds separately for all four modes with consenting players.
- [ ] Compare two periods on shared revisions with matching rules, mods and rates. Show sample overlap and PP and accuracy changes next to the ordinary averages. Suppress conclusions for thin samples. [osu-stats comparison](https://github.com/marcel4277/osu-stats)
- [ ] Try jumping to a first miss or looping a break from a verified replay in one ruleset. Validate the timestamp against playback and measure time to find a mistake. [Kumori](https://github.com/Lorenso0/Kumori) and [Rewind](https://github.com/abstrakt8/rewind)
- [ ] Pilot a portable archive of selected history, images, preferences, saved searches and retry lists. Exclude credentials, preview restores and verify score counts, goals and duplicate links on a second PC. [osu! local profiles backup history](https://github.com/jonathant09/osu-local-profiles/blob/main/CHANGELOG.md#1220)

## Completed in 0.12.1

- [x] Package Tauri for Ubuntu 24.04 x64 and macOS 15 on Apple Silicon. Check that the extracted desktop starts and the bundled reader can open a lazer snapshot.
- [x] Share score and replay services across desktop builds, preserve Unix source paths and store osu! API credentials with the operating system.
- [x] Improve primary button contrast in Light and Paper and open osu! links in the system browser across desktop platforms.

## Completed in 0.12.0

- [x] Share one score history across views, transfer desktop snapshots directly to the worker and reuse ordered results across pages.
- [x] Walk players through osu! API registration and keep source actions aligned for different folder lengths.

## Completed in 0.11.0

- [x] Verify signed Windows updates from GitHub Releases and let players choose download and installation timing, including a remembered option to install on close.
- [x] Show original and estimated full-combo PP alongside the difference for retry suggestions.
- [x] Use beatmap-provided romanized names by default, preserve original names and search both spellings.

## Completed in 0.10.0

- [x] Offer **Show in folder** after an export and remember optional automatic reveal.
- [x] Add account link previews, editing, removal and undo. Follow exact scores for pinned goals and move unambiguous saved name searches reversibly.
- [x] Share map indexing across connected installations. Recheck performance on four sources, including media indexed from a lazer-only selection.
- [x] Show recent comfort and retry ceilings by speed and difficulty group, with a map count for each estimate.

## Completed in 0.9.0

- [x] Correct stable mod flags and UTC dates. Add exact, contains and exclusion searches, filter conflict explanations and focused recovery actions.
- [x] Show inherited filters in Progression. Add full history and open contributing scores from each period, including unique-map aggregation.
- [x] Compare previous, best and selected attempts on an exact map revision, with an option to broaden the comparison.
- [x] Save dynamic searches. Pin, reorder, annotate, complete and restore retry targets independently. Suggest up to five goals from recent form and show later FCs.
- [x] Add PP and accuracy ranges, reversible sorting, best per map, estimated FC gain and optional filtering of earlier chokes after an FC.
- [x] Compare two imported players on compatible scores, include unmatched maps on request, copy selected rows and export filtered CSV.
- [x] Validate and discard folder drafts, restore the pre-sample view, rescan stable or an individual folder and report added scores.
- [x] Resume an exact saved batch with the original player and destination after restart.

## Replay availability and playback

- [x] Detect available local replay data without requiring a manual replay export.
- [x] Check stable's local replay storage and lazer's score file references; verify the matching score and map revision.
- [x] Distinguish local replay available, online replay downloadable, not found, and not checked yet.
- [x] Add an accessible export button to cards and details with a verified local replay.
- [x] Export the complete original `.osr` file without changing the source, including lazer extensions.
- [x] Remember a default export folder, prompt on the first export if unset, and avoid overwriting existing exports.
- [x] Offer **Open in osu!** using the system .osr association or a player-selected launcher. Include per-replay choice and preserve the export if launch fails.
- [x] Offer an explicit download action for an available online replay and handle authentication or unavailable downloads.
- [x] Cache the lazer replay-reference index and refresh when the database changes; check visible scores in background threads and revalidate before export.
- [x] Test older retained replays, merged copies, missing map files, missing replay files, mismatched replay data, and preservation of lazer extensions.

## More exploration

- [ ] More dashboard statistics and milestone views.
- [ ] Optional online beatmap information.
- [ ] Collection editing.

## Connected libraries and music

- [x] Configure multiple stable and lazer folders, with a separate optional Songs path per stable install.
- [x] Retain independent scan fingerprints and file references; keep shared scores together across installations.
- [x] Add First, Last, −10 and +10 page navigation with boundary checks.
- [x] Play installed map audio from the beginning from score details.
- [x] Show a clear message for missing music, limit lookup wait time, and ignore outdated playback requests.
- [x] Match imported scores against exact beatmap revisions across connected libraries, with a cached file index.
- [x] Refresh unmatched score metadata when a beatmap catalog is added or replaced, even if the score database is unchanged.
- [x] Optional automatic missing-beatmap downloads after import, with a selectable stable Songs destination and no video.
- [x] Resolve IDs from configured osu!.db catalogs first, then authenticated osu! API checksum lookup; cache resolved IDs.
- [x] Keep a persistent download queue with pause/resume, retry/backoff, and one download per mapset.
- [x] Refresh exact-hash score metadata, artwork, stars, PP, and FC PP after each installation, including retained lazer calculation inputs.
- [x] Download three sets concurrently with automatic mirror failover and shared rate-limit cooldowns.
- [ ] Watch for externally installed beatmaps and batch their changes into the same incremental recovery path.
- [x] Provide compact sidebar playback, expanded seek/volume controls, and a draggable in-app player.

## Calculation speed and responsiveness

- [x] Offer a default 2026 lazer-rules Rust calculator alongside preserved rosu-pp results, with background calculation progress and incremental score updates.
- [x] Group players by verified account ID and unique case-insensitive username matches across stable/lazer; share identity filtering with progression.

- [x] Add bounded parallel workers for first-run map difficulty, stars, actual PP, and PP-if-FC calculations. Keep CPU capacity available for the interface and other applications.
- [x] Share difficulty results for identical map revisions, rulesets, mods, and custom rate settings so several plays do not repeat the same expensive work.
- [x] Deduplicate calculations queued at the same time and persist completed results in batches through a single database writer.
- [x] Prioritize visible scores, then finish the remaining library in the background.
- [x] Add progress, cancellation, pause/resume, and restart recovery for long first imports and calculator updates.
- [x] Profile large-library first runs and measure UI responsiveness while checking for updates, decoding maps, calculating stars, and calculating actual/FC PP.
- [x] Move search, filtering, sorting, summaries, progression aggregation, and paging into a background worker; debounce typing and ignore stale replies.
- [x] Evaluate indexed SQLite paging. Keep the background search worker and stable row index for the current library size.
- [ ] Revisit database paging at 250,000+ scores, measuring startup memory, first result and filter latency on lower-memory machines.

See [incremental imports](docs/scan-performance.md) for the worker limits, durable checkpoints and profiling procedure.

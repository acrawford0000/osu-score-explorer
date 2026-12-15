# Fast rescans and incremental imports

The desktop opens the saved SQLite library first. A normal launch checks for pending calculations without starting a game-folder scan. Import, Rescan and the `--retry-list` shortcut explicitly check source folders. A rescan still enumerates configured files to detect moved, edited and newly installed maps.

## One scan across connected installations

1. Save the remaining folder list and the force flag in SQLite. Validate every folder against the saved source settings before starting or resuming.
2. Refresh the cached lazer media index from a read-only snapshot when required. Include hashed lazer files even if only lazer was selected. Combine map locations with the connected stable and recovery roots.
3. Walk the shared folders once. Check path, size, high-resolution modification time and media metadata. Rehash new or changed files. Sort paths to keep neighboring difficulties close together on disk. Save finished index chunks and their change generation together. Mark disappeared files only after traversal finishes.
4. Compare each installation’s source fingerprint and its own last-seen map generation. When both match, skip parsing and calculating that source. Otherwise read changed score data and resolve affected revisions. Stable and lazer group work by map and distinguish gameplay rules, mods and rate settings.
5. Use a bounded Rayon pool for map and difficulty work, leaving two logical CPUs available when possible, with one to six workers. Preserve the successful score snapshot and source fingerprint together. Stable calculation batches can be reused even if the final score transaction is interrupted.
6. Load the combined library once at the end. Relaunch the selected background calculator unless held by the player. The 2026 calculator groups identical inputs and gives the open score and visible page first access to pending work. It uses up to four workers and at most half the logical CPUs on multicore hosts. A single writer verifies that score data and native inputs still match before committing a batch.
7. Deliver up to 1,000 updates per poll. One worker owns the full history and ID index for all views. It merges incremental PP and download patches, preserves player aliases and invalidates the last sort and comparison. The UI keeps summary counts, menus, the visible page and records requested for selection or details.

**Pause** takes effect at a checkpoint. A filesystem operation, snapshot reader, map group or database commit already in progress can finish first. **Cancel** preserves completed work. After an unexpected shutdown, **Resume import** rechecks the interrupted folder and continues through the pending folders. **Discard pending import** forgets the request and keeps imported scores. The background calculator remembers pause and cancellation independently. Restarting it reuses saved results.

**Recheck all map files** bypasses the fingerprint shortcut. Use it when a file replacement preserved the size and timestamp. Successful calculations remain reusable when the input and engine match.

## Measuring changes

Use copies of an app-owned database, with the game sources available read-only. In a release build, `inspect-library --scan-all <cache>` runs the same batch as the UI. `--load` measures projection, `--recalculate` checks the selected 2026 cache and `--scores-json` writes the full projected score array to standard output. Treat that output as private. Do not run experiments that remove cached results against a player's active database.

Compare an empty app cache, a library with new input, and an unchanged repeat separately. Repeat with warmed filesystem caches. Compare exact keys and values in `scores`, `score_links`, `beatmap_files` and `calculator_results`. A fresh import can have fewer records than a long-lived library because Explorer preserves history removed from a game source.

Test UI work with a large projected library in a private browser context. Deliver repeatable batches during typing and record main-thread scheduling delay. Check that large loads transfer and detach one buffer, that visible counts agree across views and that paging reuses results until the next patch. A future high-volume test should include lower-memory machines.

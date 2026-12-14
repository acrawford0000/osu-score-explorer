# Rust maintenance review — 0.10.0

- `perf-profile-first` guided separate measurements of first imports, unchanged scans, loading, a full recalculation and checking a populated cache. The first queue implementation regressed cache checks by performing two random index lookups per score. Reading compact key tables sequentially in a read transaction and serializing borrowed tuples restored the fast path. Tests cover compatibility with persisted fingerprints.
- `conc-rayon-par-iter` and `conc-scoped-threads` guide bounded parallel import and calculation work. A bounded channel feeds one writer. The scan waits for outstanding calculation writes before taking a fresh snapshot. The calculator validates source inputs during commit.
- `own-arc-shared` and `async-spawn-blocking` keep desktop commands responsive during indexing, account edits and replay handoff. Paused imports wait on a condition variable without spinning. A saved calculator hold survives startup.
- `err-result-over-panic` and `err-context-chain` preserve replay export success if the follow-up action fails. The launcher picker is native and selected paths never become a shell command.
- `test-descriptive-names` and `test-cfg-test-module` guide coverage for restart and cancellation, changed inputs, duplicate priorities, custom rates, alias conflicts, and launcher selection. Windows desktop and core-only tests ran separately. Live mirror checks and a standalone timing benchmark remain opt-in.

# Rust maintenance review — 0.9.0

The download queue now saves one active batch and its exact map revisions in SQLite. The migration keeps retryable jobs at the last known destination. A legacy queue with unknown player scope is labeled in the interface. The application identifier, calculator dependencies and user library location are unchanged.

- `own-slice-over-vec` and `proj-pub-crate-internal` keep validation and queue helpers local to the crate or module. Paths are borrowed where possible. The folder list is consumed when it is normalized and saved.
- `err-result-over-panic`, `err-question-mark`, `err-no-unwrap-prod` and `err-context-chain` keep path, database and export problems recoverable through the existing Tauri string error boundary. Invalid folder edits leave saved settings intact.
- `async-spawn-blocking` keeps the native save dialog and file write together on a blocking worker. A second asynchronous filesystem dispatch would add an unnecessary round trip here.
- `test-descriptive-names`, `test-arrange-act-assert`, `test-no-tautological` and `test-cfg-test-module` guide the restart, legacy migration and invalid-database tests. The folder validation test uses a scoped in-memory database and no filesystem writes. The concurrent mirror fixture explicitly restores blocking reads on accepted Windows sockets.
- Cargo metadata and release profiles retain their existing desktop settings. This release changes the application version and adds no dependency, crates.io publication or compiler tuning.

The default offline Rust test run with desktop features disabled passed 49 tests. Two live mirror checks and one manual benchmark are opt-in. Desktop Clippy, formatting, and the Windows release build cover the desktop commands. UI checks exercise the CSV request through a test adapter. The native save picker and real user accounts require separate manual coverage.

# Rust maintenance review — 0.8.4

Reviewed the calculation worker and cache projection, replay lookup/export, map indexing, Windows FFI wrappers, and Cargo configuration. Kept the calculator engines, formulas, cache keys, database schema, installation identifier, and dependency versions unchanged.

## Changes and rust-skills rules

- `coll-seq-choice`, `mem-reuse-collections`: keep pending calculation updates in a private VecDeque. Each status poll moves at most 1,000 records, rather than splitting/copying the remaining Vec. Release queue capacity once idle. The public Status type and JSON array contract stay unchanged.
- `own-borrow-over-clone`: replay candidates borrow their score records; custom-mod JSON parsing borrows the original string. Score ownership still moves across worker boundaries where necessary.
- `err-no-unwrap-prod`: propagate calculator JSON serialization errors. Existing mutex-poison behavior is not changed; recovering potentially inconsistent worker state needs a separate design, rather than silently swallowing a poisoned lock.
- `unsafe-safety-comment`: documented pointer lifetimes, allocation ownership and freeing at each existing Windows unsafe block. No new unsafe code.
- `perf-profile-first`: measured the actual status-drain operation in release mode before retaining the queue change.
- `own-slice-over-vec`: existing slice/str/path interfaces already fit; no signature churn needed.
- `coll-set-membership`: replay candidate dedup already uses a HashSet and retains candidate order; preserved it.
- `perf-io-buffering`: map files already use bulk reads; no redundant buffering added.
- `anti-over-abstraction`: kept concrete feature modules and current error boundary instead of introducing a generic repository/framework or global error rewrite.

Startup polling also waits until the initial library has loaded before calling destructive progress reads. The synthetic user flow exposed updates consumed before scores existed; with the guard, all 3,001 patches arrive through normal filtering and sorting.

## Signed updates and beatmap names in 0.11.0

- `proj-mod-by-feature`, `proj-pub-super-parent`, `api-avoid-statics` and `proj-feature-additive` keep updater state in the desktop store and updater dependencies out of command-line builds.
- `async-no-lock-await`, `async-spawn-blocking`, `own-mutex-interior` and `conc-atomic-ordering` keep the candidate lock out of network awaits. A nonblocking activity permit deliberately spans each write command to prevent installation during the work. The calculator idle check leaves its UI patch queue untouched.
- `async-select-racing`, `async-cancel-safety` and `async-watch-latest` cancel the streaming transfer before committing files. A bounded watch signal is sufficient because only cancellation matters.
- `err-result-over-panic`, `err-no-unwrap-prod`, `err-question-mark` and `obs-no-sensitive-data` keep failures recoverable and avoid logging library data or secrets.
- `serde-rename-all`, `serde-default-compat` and `type-option-nullable` preserve older score records without alternate names. Equivalent lazer calculation input bytes stay unchanged across the metadata refresh.
- `test-descriptive-names`, `test-arrange-act-assert` and `lint-rustfmt-check` cover installer targeting, concurrent work, cache reuse and formatting.

## Measurements

`cargo test --release --manifest-path src-tauri/Cargo.toml --lib benchmark_status_queue -- --ignored --nocapture`

Five runs per measurement, 60,000 synthetic scores allocated before timing, complete 60-batch drain including dropping payloads; count and checksum checked. Before: median 255,627 microseconds (226,664–294,363). After: median 24,553 microseconds (24,308–26,212) with other build/test work stopped. An earlier CPU-contended after run measured 55,592 microseconds. These are machine-local queue/polling measurements, not overall startup or PP calculation speed guarantees. The 700ms UI polling cadence is unchanged.

## Validation and limits

Release Rust suite: 46 passed; three intentionally ignored (two live network download checks and the manual benchmark). The benchmark was run explicitly. Frontend: 35 Vitest tests and three Node tests, plus Svelte type checking. Queue tests exercise 0/1/1,000/1,001/60,000 records, FIFO order, bounded batches, new producer appends, allocation release and seven-field wire compatibility. Existing cache, all-mode calculation, identity, source merging and replay tests remain green.

Browser synthetic fixture: `/tests/preview.html?calculations=queued`; choose All players/All modes and minimum=maximum 7.77 stars. Exactly 3,001 results show 777 PP and 888 PP if FC after delivery. Independent reviewer inspected the user path, screenshot, queue and replay regressions; no material findings remain. A new cold import against a real personal library and live authenticated network endpoints were not exercised during this maintenance pass.

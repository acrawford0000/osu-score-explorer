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

## Measurements

`cargo test --release --manifest-path src-tauri/Cargo.toml --lib benchmark_status_queue -- --ignored --nocapture`

Five runs per measurement, 60,000 synthetic scores allocated before timing, complete 60-batch drain including dropping payloads; count and checksum checked. Before: median 255,627 microseconds (226,664–294,363). After: median 24,553 microseconds (24,308–26,212) with other build/test work stopped. An earlier CPU-contended after run measured 55,592 microseconds. These are machine-local queue/polling measurements, not overall startup or PP calculation speed guarantees. The 700ms UI polling cadence is unchanged.

## Validation and limits

Release Rust suite: 46 passed; three intentionally ignored (two live network download checks and the manual benchmark). The benchmark was run explicitly. Frontend: 35 Vitest tests and three Node tests, plus Svelte type checking. Queue tests exercise 0/1/1,000/1,001/60,000 records, FIFO order, bounded batches, new producer appends, allocation release and seven-field wire compatibility. Existing cache, all-mode calculation, identity, source merging and replay tests remain green.

Browser synthetic fixture: `/tests/preview.html?calculations=queued`; choose All players/All modes and minimum=maximum 7.77 stars. Exactly 3,001 results show 777 PP and 888 PP if FC after delivery. Independent reviewer inspected the user path, screenshot, queue and replay regressions; no material findings remain. A new cold import against a real personal library and live authenticated network endpoints were not exercised during this maintenance pass.

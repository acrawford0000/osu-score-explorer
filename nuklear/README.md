# Score Explorer · Nuklear preview

A Windows x64 client for an existing Score Explorer library. It uses the Rust score engine with [Nuklear](https://github.com/Immediate-Mode-UI/Nuklear/releases/tag/v4.13.4) and Win32 GDI. It runs without WebView2, Node.js or a GPU renderer.

Open the executable to browse stable and lazer scores in cards or a table. Try **SS chokes**, open a score to see attempts and projected FC pp, or select a year in **Progression** to explore its scores. **Retry list** and **Compare players** use the same local history. Press **Ctrl+F** to search, **Esc** to go back and **F5** to reload.

## Library and preferences

- The default library is `%LOCALAPPDATA%\dev.score-explorer.desktop\library.sqlite`. The preview opens it read-only. Use the installed app to scan folders, update calculations and manage linked accounts, then press **F5** here. Online services and auto-updates are outside this preview.
- On first launch the preview tries to copy supported filters, view, romanization, volume, replay folder and retry lists from the installed app’s default WebView profile. It reads an in-memory snapshot and keeps independent preferences in `%LOCALAPPDATA%\dev.score-explorer.nuklear\preferences.json`. Later edits do not sync between apps.
- Passing a specific `library.sqlite` on the command line starts a temporary session without importing or saving preferences. Only open trusted libraries. Local artwork, song and replay paths come from that library.
- Use `--table` for the lowest memory use, or `--retry-list` to open standard retries directly. Artwork loads on demand for visible cards.

## Build and verify

Use Rust 1.95 or newer with MSVC, the Visual Studio C++ build tools and the Windows SDK. Run these commands from the repository root.

```powershell
cargo build --manifest-path nuklear/Cargo.toml --locked --release
cargo test --manifest-path nuklear/Cargo.toml --locked --release
cargo clippy --manifest-path nuklear/Cargo.toml --locked --release --all-targets -- -D warnings
$exe = ".\nuklear\target\release\score-explorer-nuklear.exe"
& $exe
```

For an optional data comparison, set `SCORE_EXPLORER_PREVIEW_DB` to the full path of an installed library. Run `cargo test --manifest-path nuklear/Cargo.toml --release --locked verify_installed_library -- --ignored --nocapture`. The test compares two loads of a temporary SQLite backup and reads supported preferences alongside the original database.

For screenshots, run `& $exe --probe captures` from a writable directory and wait for `captures\summary.txt`. This hidden-window check expects a populated library and exercises the actual renderer, search, filters, retry actions, navigation and resizing. It uses temporary settings and can overwrite captures with the same names. Keep captures private as they can include player names, artwork and local paths.

When comparing builds, pass the same database path, use the same window dimensions and view, and measure after artwork settles. Separate [private working set and total working set](https://learn.microsoft.com/en-us/windows/win32/api/psapi/ns-psapi-process_memory_counters_ex2) from startup peaks. Screenshot encoding allocates extra buffers, so measure the normal window separately.

# Score Explorer native preview

The `egui` branch is a Windows x64 preview. It shares the Rust importers, calculators and replay checks with Score Explorer. The interface runs without a WebView.

## Try it

Open **Score Explorer.exe** from the native preview folder. Leave **Score Explorer.runtime** beside it for lazer imports. The reader runs only when needed.

1. Browse your installed Score Explorer library in **Read only** mode. You can also pass a specific `library.sqlite` path when launching the executable.
2. To import scores or change account links, open **Library & settings**. Choose **Copy saved library** to start with your current index or **Create empty native library** to start fresh.
3. Under **Game sources**, add or check the stable and lazer folders. Save them, then select **Rescan all**. Normal rescans reuse unchanged beatmaps and calculations. **Reload library** refreshes the display from disk.
4. The **Native** badge confirms which library is active. Choose **View installed library** to go back. The two libraries change independently.

The copy includes committed scores, source folders and account links. It leaves interrupted imports, active download queues and saved API access with the original app. Set your own recovery destination before downloading maps. Only one native window can edit the library at a time.

## Everyday controls

- **Explore scores** starts in the table to keep memory low. Use **Cards** for artwork and replay buttons. Select a row, then **Attempts, replay & more** for playback, replay export, pinning and attempt comparisons. Ctrl+F searches both title spellings.
- Move through the table with arrow keys, Home, End, Page Up or Page Down. Hold Shift for ten pages. Ctrl+click to select plays, then open **Share** to copy them or export all matches to CSV.
- **Progression** uses the current filters. Select a year or month to see the plays behind its average. **Full history** temporarily ignores Explore filters. **Compare players** and **Retry list** always consider the full history for their selected players and modes.
- Launch with `--retry-list` to open the default player's osu!standard suggestions. A writable native library checks connected folders for new scores, skips automatic downloads and preserves interrupted scans.
- Online replay lookup requires connecting your own osu! API application under **Library & settings**. With a connection, the native app can check visible cards for online replays. You can disconnect or forget that connection.

## Preview limits

The Windows auto-updater currently distributes the Tauri build. This preview receives updates through new native builds. The two apps keep their own display preferences, saved searches, retry lists and API connections. Copying the library does not import WebView settings or retry notes.

On Windows, the writable index is in `%LOCALAPPDATA%\dev.score-explorer.native`. Native preferences and saved retries are in `%LOCALAPPDATA%\dev.score-explorer.egui`. Passing an arbitrary SQLite file on the command line keeps its library and filter settings separate for that session.

## Build and test

Use Rust with the MSVC toolchain and Visual Studio C++ Build Tools. Run from the repository root.

```powershell
cargo build --manifest-path egui/Cargo.toml --locked --release
```

For lazer, use a Windows x64 Node installation and the project's runtime preparation script. Start with a fresh output folder so earlier files cannot be mixed into the bundle.

```powershell
npm ci --prefix runtime
Copy-Item -LiteralPath (Get-Command node.exe).Source -Destination runtime/node.exe
npm run release:prepare
New-Item -ItemType Directory -Path egui/target/native-preview -ErrorAction Stop
Copy-Item -LiteralPath egui/target/release/score-explorer-egui.exe -Destination 'egui/target/native-preview/Score Explorer.exe'
Copy-Item -LiteralPath src-tauri/release-runtime -Destination 'egui/target/native-preview/Score Explorer.runtime' -Recurse
```

Run the headless checks without opening a window.

```powershell
cargo test --manifest-path egui/Cargo.toml --locked
cargo clippy --manifest-path egui/Cargo.toml --locked --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml --locked
cargo test --manifest-path src-tauri/Cargo.toml --locked --no-default-features
```

For local diagnostics, set `SCORE_EXPLORER_PREVIEW_DB` to a saved library. The comparison test uses a temporary SQLite backup and intentionally holds two catalogs. Measure memory using only `library_preview` with capture disabled.

```powershell
cargo test --manifest-path egui/Cargo.toml --locked --release compare_native_and_desktop_catalogs -- --ignored --nocapture
cargo test --manifest-path egui/Cargo.toml --locked --release library_preview -- --ignored --nocapture
```

Set `SCORE_EXPLORER_CAPTURE` to a local PNG path for offscreen screenshots. Keep them outside the repository because they include player and score information. The test renderer uses wgpu. The app uses Glow. Headless timings exclude the live desktop window and graphics driver.

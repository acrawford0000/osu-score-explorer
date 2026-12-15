# Score Explorer native preview

The `egui` branch is a Windows x64 preview. It shares the Rust importers, calculators and replay checks with Score Explorer. The interface runs without a WebView.

## Try it

Open **Score Explorer.exe** from the native preview folder. Leave **Score Explorer.runtime** beside it for lazer imports. The reader runs only when needed.

1. Browse your installed Score Explorer library in **Read only** mode. You can also pass a specific `library.sqlite` path when launching the executable.
2. To import scores or change account links, open **Library & settings**. Choose **Copy saved library** to start with your current index or **Create empty native library** to start fresh.
3. Under **Game sources**, add or check the stable and lazer folders. Save them, then select **Rescan all**. Normal rescans reuse unchanged beatmaps and calculations. **Reload library** refreshes the display from disk.
4. The **Native** badge confirms which library is active. Choose **View installed library** to go back. The two libraries change independently.

The copy includes committed scores, source folders, calculator selection and account links. Interrupted imports and queued downloads stay with the original app. Only one native window can edit the library at a time.

## Bringing your settings over

The first normal launch on Windows reads the installed Tauri profile using a temporary in-memory copy. It imports the current search and filters, saved searches, theme, view, title language, progression metric, volume, replay preferences and beatmap download folder. Retry lists keep their order, notes, completion marks, dismissed maps, star caps and mod choices for each player and mode. A pin stays visible even when its score is unavailable.

The import runs once. Existing native settings, notes and searches take priority. The two apps then save independently, so removing a pin in the preview sticks. For a later transfer, open **Library & settings → Import from the installed Tauri app**.

- **Merge searches and retries** adds missing entries. This can bring back pins you removed in the preview.
- **Use Tauri settings too…** saves a backup in a `before-import-` folder under the native preferences directory before replacing display, filter and replay settings. Searches and retries still merge.
- If the profile changed during import, close the Tauri app and try the import again.

To reuse an encrypted Windows connection, choose **Use saved Tauri connection** under **osu! API connection**, then **Connect osu! API** to go online. Confirm the destination in **Missing beatmaps** before enabling automatic downloads.

## Everyday controls

- **Explore scores** restores your view. Choose **Table** for lower memory use or **Cards** for artwork and replay buttons. Select a row, then **Attempts, replay & more** for playback, replay export, pinning and attempt comparisons. Ctrl+F searches both title spellings.
- Move through the table with arrow keys, Home, End, Page Up or Page Down. Hold Shift for ten pages. Ctrl+click to select plays, then open **Share** to copy them or export all matches to CSV.
- **Progression** uses the current filters. Select a year or month to see the plays behind its average. **Full history** temporarily ignores Explore filters. **Compare players** and **Retry list** always consider the full history for their selected players and modes.
- Launch with `--retry-list` to open the default player's osu!standard suggestions. A writable native library checks connected folders for new scores, skips automatic downloads and preserves interrupted scans.
- Online replay lookup requires connecting your own osu! API application under **Library & settings**. With a connection, the native app can check visible cards for online replays. You can disconnect or forget that connection.

## Preview limits

The Windows auto-updater currently distributes the Tauri build. This preview receives updates through new native builds. Update settings and pending installers stay with Tauri.

On Windows, the writable index is in `%LOCALAPPDATA%\dev.score-explorer.native`. Native preferences and saved retries are in `%LOCALAPPDATA%\dev.score-explorer.egui`. Passing a SQLite file on the command line skips automatic migration and uses session-only settings and retries.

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

To test first launch with the installed Windows profile, set `SCORE_EXPLORER_PREVIEW_DB` to the installed `library.sqlite` and `SCORE_EXPLORER_WEBVIEW_SNAPSHOT` to its sibling `EBWebView\Default\Local Storage\leveldb` directory. The test uses a temporary destination, restores the selected view, and opens the retry list. Set `SCORE_EXPLORER_MEASURE_IDLE=1` to pause briefly in each view for memory sampling.

```powershell
cargo test --manifest-path egui/Cargo.toml --locked --release installed_profile_to_temporary_preview -- --ignored --nocapture
```

Set `SCORE_EXPLORER_CAPTURE` to a local PNG path for offscreen screenshots. Keep them outside the repository because they include player and score information. The test renderer uses wgpu. The app uses Glow. Headless timings exclude the live desktop window and graphics driver.

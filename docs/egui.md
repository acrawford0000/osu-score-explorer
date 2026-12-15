# Score Explorer native preview

The `egui` branch targets Windows, Linux and macOS desktops. It shares the Rust importers, calculators and replay checks with Score Explorer. The interface runs without a WebView.

## Try it

Extract the egui preview for your platform. Launch **Score Explorer egui.exe** on Windows or `./score-explorer-egui` from the extracted folder on Linux or macOS. Keep **Score Explorer.runtime** in its original location for lazer imports. The reader runs only when needed.

A fresh install starts with **Set up library**. To use existing scores or import new ones, follow these steps.

1. Browse your installed Score Explorer library in **Read only** mode. You can also pass a specific `library.sqlite` path when launching the executable.
2. To import scores or change account links, open **Library & settings**. Choose **Copy saved library** to start with your current index or **Create empty native library** to start fresh.
3. Under **Game sources**, add or check the stable and lazer folders. Save them, then select **Rescan all**. Normal rescans reuse unchanged beatmaps and calculations. **Reload library** refreshes the display from disk.
4. The **Native** badge confirms which library is active. Choose **View installed library** to go back. The two libraries change independently.

The copy includes committed scores, source folders, calculator selection and account links. Interrupted imports and queued downloads stay with the original app. Only one native window can edit the library at a time.

## Bringing your settings over

Automatic import from the installed WebView profile is specific to Windows. The first normal launch on Windows reads the installed Tauri profile using a temporary in-memory copy. It imports the current search and filters, saved searches, theme, view, title language, progression metric, volume, replay preferences and beatmap download folder. Retry lists keep their order, notes, completion marks, dismissed maps, star caps and mod choices for each player and mode. A pin stays visible even when its score is unavailable.

The import runs once. Existing native settings, notes and searches take priority. The two apps then save independently, so removing a pin in the preview sticks. For a later transfer, open **Library & settings → Import from the installed Tauri app**.

- **Merge searches and retries** adds missing entries. This can bring back pins you removed in the preview.
- **Use Tauri settings too…** saves a backup in a `before-import-` folder under the native preferences directory before replacing display, filter and replay settings. Searches and retries still merge.
- If the profile changed during import, close the Tauri app and try the import again.

Copying a library leaves its API connection behind. To reuse a Tauri connection saved under the same OS account, choose **Use saved Tauri connection** under **osu! API connection**, then **Connect osu! API** when ready. Changes in egui leave Tauri’s connection alone. Confirm the destination in **Missing beatmaps** before enabling automatic downloads.

The egui preview saves its own connection in `osu-api.sqlite` with Windows DPAPI, or uses a separate entry in macOS Keychain or your Linux desktop’s Secret Service. Saved connections reconnect on startup. **Disconnect** keeps the details and stops automatic reconnection. **Forget saved connection** removes them. If secure storage is unavailable for a new connection on macOS or Linux, it lasts for that session. Unlock the store and connect again to save it.

## Everyday controls

- In **Library & settings → Appearance**, choose one of nine themes by its name and color swatches. The change applies immediately and persists on normal launches.
- **Explore scores** restores your view. Choose **Table** for lower memory use or **Cards** for artwork and replay buttons. Select a row, then **Attempts, replay & more** for playback, replay export, pinning and attempt comparisons. Ctrl+F searches both title spellings. Use Command instead of Ctrl on macOS.
- Open **Filters** to choose stable or lazer, set star, PP and accuracy ranges, and adjust dates, mods, misses and other criteria. Click **×** on a filter to clear it. **Reset filters** keeps your player, mode and sort order.
- Cards show the artist, song, difficulty, hit counts, date, accuracy and PP. For incomplete combos, the FC estimate and gain apply to that play alone.
- Move through the table with arrow keys, Home, End, Page Up or Page Down. Hold Shift for ten pages. Ctrl+click to select plays, then open **Share** to copy them or export all matches to CSV.
- **Progression** uses the current filters. Select a year or month to see the plays behind its average. **Full history** temporarily ignores Explore filters. **Compare players** and **Retry list** always consider the full history for their selected players and modes.
- Pass `--cards` or `--table` to choose a starting view, optionally with a library path. Launch with `--retry-list` to open the default player's osu!standard suggestions. A writable native library checks connected folders for new scores, skips automatic downloads and preserves interrupted scans.
- Online replay lookup requires connecting your own osu! API application under **Library & settings**. With a connection, the native app can check visible cards for online replays. You can disconnect or forget that connection.

## Preview limits

Open **Library & settings → Check for egui updates** to see [egui releases](https://github.com/acrawford0000/osu-score-explorer/releases?q=egui). Install egui previews manually. Update settings and pending installers stay with Tauri.

**Import notices** in **Library & settings** shows warnings retained in the library across reloads.

On Windows, the writable index is in `%LOCALAPPDATA%\dev.score-explorer.native`. Native preferences and saved retries are in `%LOCALAPPDATA%\dev.score-explorer.egui`. The same two directory names are under `$XDG_DATA_HOME` (normally `~/.local/share`) on Linux and `~/Library/Application Support` on macOS. Passing a SQLite file on the command line skips automatic migration and uses session-only settings and retries.

## Build and test

Use Rust 1.95 or newer. On Windows, use the MSVC toolchain and Visual Studio C++ Build Tools. On macOS, use Xcode Command Line Tools. For Ubuntu, install the native desktop dependencies listed in [the build workflow](../.github/workflows/native-desktop.yml). Run from the repository root.

```powershell
cargo build --manifest-path egui/Cargo.toml --locked --release
```

The Linux and macOS builds use a platform-native Node executable named `node` and matching Realm binaries. Keep the reader and its dependencies together. Run the packaged executable with `--smoke-test` on a graphical desktop to render a single frame with session-only defaults and exit without opening any saved profile.

For Windows lazer packaging, use a Windows x64 Node installation and the project's runtime preparation script. Start with a fresh output folder so earlier files cannot be mixed into the bundle.

```powershell
npm ci --prefix runtime
Copy-Item -LiteralPath (Get-Command node.exe).Source -Destination runtime/node.exe
npm run release:prepare
New-Item -ItemType Directory -Path egui/target/native-preview -ErrorAction Stop
Copy-Item -LiteralPath egui/target/release/score-explorer-egui.exe -Destination 'egui/target/native-preview/Score Explorer egui.exe'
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

# Score Explorer · Nuklear preview

Browse stable and lazer scores in cards or a table, find chokes, check projected FC pp and build a retry list. Select a period in **Progression** to explore the plays behind it or open **Compare players** to see shared maps.

## Get started

Extract the entire archive. Open **Score Explorer Nuklear.exe** on Windows x64 or run `./score-explorer-nuklear` from the extracted folder on Linux x64 or Apple Silicon macOS. Keep **Score Explorer.runtime** beside the executable for lazer imports. Windows draws with GDI. See the [Linux and macOS dependencies](PORTABLE.md) for SDL2, Pango and Cairo.

1. With no existing library, choose **Start a new library from stable or lazer**. If you already use Score Explorer, browse its index read-only or choose **Library & settings → Copy saved library** for an independent, editable copy.
2. Under **Sources**, add the stable folder containing `scores.db` or the lazer folder containing `client.realm`. Save the folder and choose **Rescan all**. Later scans reuse unchanged files and calculations.
3. Open **Appearance** to choose from nine themes, set the volume or change the title language. Use the sun or moon in the sidebar to switch quickly. **Accounts** groups scores across username changes.

**Ctrl+F** searches, **Esc** goes back and **F5** reloads. Launch with `--table` to minimize artwork memory, `--cards` to show covers or `--retry-list` to open standard retries. Passing a trusted `library.sqlite` path opens a temporary, read-only session without saving settings or retries.

## Data and updates

On first launch on Windows, the preview tries to import supported settings, filters and retry lists from the installed Tauri profile. Nuklear saves preferences and its own library under `%LOCALAPPDATA%\dev.score-explorer.nuklear` or the corresponding local data directory on other systems. Changes stay separate from the installed app.

Browsing works offline. Online replay lookup and missing map identification use an optional connection under **Library & settings → osu! API**. Copying a library leaves its connection behind. To reuse a Tauri connection saved under the same OS account, choose **Use saved Tauri connection**, then **Connect API** when ready. Changes in Nuklear leave Tauri’s connection alone.

Nuklear saves its own connection in `online.sqlite` with Windows DPAPI, or uses a separate entry in macOS Keychain or your Linux desktop’s Secret Service. Saved connections reconnect on startup. **Disconnect** keeps the details and stops automatic reconnection. **Forget saved connection** removes them. If secure storage is unavailable for a new connection on macOS or Linux, it lasts for that session. Unlock the store and connect again to save it.

Download [Nuklear previews](https://github.com/acrawford0000/osu-score-explorer/releases?q=nuklear) manually and extract each to a new folder.

## Build and verify

For Windows, use Rust 1.95 or newer with MSVC, the Visual Studio C++ build tools and the Windows SDK. From the repository root run

```powershell
cargo build --manifest-path nuklear/Cargo.toml --locked --release
cargo test --manifest-path nuklear/Cargo.toml --locked --release
cargo clippy --manifest-path nuklear/Cargo.toml --locked --release --all-targets -- -D warnings
$exe = ".\nuklear\target\release\score-explorer-nuklear.exe"
& $exe --smoke-test
```

The smoke test creates a temporary library and checks imports, settings, account links and each theme.

For an optional data comparison, set `SCORE_EXPLORER_PREVIEW_DB` to the full path of an installed library. Run `cargo test --manifest-path nuklear/Cargo.toml --release --locked verify_installed_library -- --ignored --nocapture`. The test compares two loads of a temporary SQLite backup and reads supported preferences alongside the original database.

For screenshots, run `& $exe --probe captures` from a writable directory and wait for `captures\summary.txt`. This hidden-window check expects a populated library and exercises the actual renderer, search, filters, retry actions, navigation and resizing. It uses temporary settings and can overwrite captures with the same names. Keep captures private as they can include player names, artwork and local paths.

When comparing builds, pass the same database path, use the same window dimensions and view, and measure after artwork settles. Separate [private working set and total working set](https://learn.microsoft.com/en-us/windows/win32/api/psapi/ns-psapi-process_memory_counters_ex2) from startup peaks. Screenshot encoding allocates extra buffers, so measure the normal window separately.

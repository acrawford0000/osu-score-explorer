# Score Explorer · Slint preview

Browse stable and lazer scores, chart progress, compare players, and build a retry list. This edition uses Slint 1.19.1 with its software renderer and the [shared Rust backend](../src-tauri). It runs without a WebView. The [default desktop edition](../README.md) remains Tauri.

## Getting started

1. Extract the entire [Slint release](https://github.com/acrawford0000/osu-score-explorer/releases?q=slint). Keep `Score Explorer.runtime` beside the executable for lazer imports.
2. Open **Score Explorer Slint**. On Windows use the x64 ZIP. On Linux x64 or Apple Silicon macOS, use the matching tarball. The macOS executable is unnotarized.
3. If you already use Tauri, browse the existing library read-only or choose **Library & settings → Copy saved library**. To start fresh, choose **Start a new library from stable or lazer**.
4. Under **Sources**, add the stable folder containing `scores.db` or the lazer folder containing `client.realm`. Choose **Save folder**, then **Rescan all**. If a game database changes during the scan, close osu! and retry.

### What carries over

Slint keeps a separate database and preferences under `dev.score-explorer.slint`. On Windows the parent is `%LOCALAPPDATA%`, on macOS it is `~/Library/Application Support`, and on Linux it is `$XDG_DATA_HOME` or `~/.local/share`. Copied libraries evolve independently. Windows can import supported Tauri preferences, saved searches and retry lists from the local WebView profile once. Other systems start with fresh preferences. API credentials stay out of library copies.

Online features are optional. Use **Library & settings → osu! API** to copy a saved Tauri connection explicitly or to save new credentials using Windows DPAPI, macOS Keychain or Linux Secret Service. If secure storage is unavailable, a new connection can only last for the session. Linux also needs a desktop portal for folder selection, Fontconfig and suitable fonts for the scripts in your library. Use the next Slint archive for updates. Tauri’s built-in updater tracks the regular Windows edition.

## Build and test

Use Rust 1.95 or later. On Linux install the [desktop build dependencies](../.github/workflows/slint-desktop.yml). From this directory run

```sh
cargo test --release --locked
cargo run --release --locked -- --smoke-test
cargo run --release --locked
```

The smoke test uses an isolated temporary profile. Pass `--probe <output-folder> <library.sqlite>` to exercise a populated library offscreen. Its screenshots can contain player names, song art and local paths. Keep them private. The [packaging script](../scripts/package-slint-unix.sh) also validates the bundled reader against a disposable Realm file.

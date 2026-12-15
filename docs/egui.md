# Native score browser

The `egui` branch contains a Windows x64 preview. Build it from the repository root with the Rust toolchain and the Visual Studio C++ build tools.

```powershell
cargo build --manifest-path egui/Cargo.toml --locked --release
```

Launch `egui/target/release/score-explorer-egui.exe` to read the installed Score Explorer library. To browse another saved library, pass its `library.sqlite` path as the first argument. The preview opens SQLite read-only and reads one consistent snapshot. SQLite may use shared-memory and WAL sidecar files. Use a SQLite backup when moving a live library.

## Browsing

- The initial player comes from the saved library when the name resolves to one account. Search the player picker by current name or alias. Reset filters returns to all players in osu!standard.
- Press Ctrl+F to search by title, artist, difficulty, mapper or map hash. Both original and romanized spellings work. Select a row for details, move with the arrow keys, and press Esc to close details.
- A dash means a value is unavailable. PP and PP if FC come from the selected calculator in the saved library.
- Reload library reads changes saved by the installed app. Continue using that app to import scores, recalculate PP and manage settings. Preview filters last for the current session.

## Checks without a desktop window

```powershell
cargo test --manifest-path egui/Cargo.toml --locked
cargo clippy --manifest-path egui/Cargo.toml --locked --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml --locked
```

The native tests drive the same browser UI through egui_kittest. To exercise an existing library, set `SCORE_EXPLORER_PREVIEW_DB` to the full SQLite path and run the optional test.

```powershell
cargo test --manifest-path egui/Cargo.toml --locked --release library_preview -- --ignored --nocapture
```

Setting `SCORE_EXPLORER_CAPTURE` to a local PNG path also saves a browser screenshot and a smaller details view. Keep captures outside the repository since they show real score and player information. The test renderer uses offscreen wgpu. The standalone app uses Glow and the shared Rust backend with the Tauri desktop feature disabled. Headless tests exclude native window creation and the live OpenGL driver.

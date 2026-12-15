# Nuklear on Linux and macOS

Use Rust 1.95 or newer, a C compiler and the platform packages below. SDL2 supplies desktop input and display. Pango and Cairo draw UTF-8 text, controls and artwork. Windows keeps its Win32/GDI backend and does not require these packages.

## Debian and Ubuntu

```sh
sudo apt install build-essential pkg-config libsdl2-dev libpango1.0-dev libcairo2-dev libasound2-dev libwayland-dev libdbus-1-dev fonts-dejavu-core fonts-noto-cjk
```

The file picker needs a desktop portal and a suitable backend for your desktop environment. Font coverage depends on installed fonts. To save an optional osu! API connection, unlock a Secret Service provider such as GNOME Keyring.

## macOS

With the Xcode command line tools and [Homebrew](https://brew.sh/) installed, run

```sh
brew install pkgconf sdl2-compat pango cairo
```

Homebrew’s [SDL2 compatibility library](https://formulae.brew.sh/formula/sdl2-compat) supplies the SDL2 API. Keep the runtime libraries installed on the machine running the executable.

## Build and run

From the repository root, run

```sh
cargo build --manifest-path nuklear/Cargo.toml --release --locked
./nuklear/target/release/score-explorer-nuklear --smoke-test
./nuklear/target/release/score-explorer-nuklear
```

The smoke test uses temporary data. Both `--smoke-test` and `--probe` draw into memory without opening a window or accessing the clipboard. The interactive app accepts Ctrl+F to search and Command+F on macOS. Press Esc to go back and F5 to reload.

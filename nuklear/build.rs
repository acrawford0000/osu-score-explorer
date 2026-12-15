use std::{env, error::Error, process::Command};

type BuildResult = Result<(), Box<dyn Error>>;

fn main() -> BuildResult {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=vendor/nuklear.h");
    match env::var("CARGO_CFG_TARGET_OS")?.as_str() {
        "windows" => windows(),
        "linux" | "macos" => portable(),
        other => Err(format!("unsupported Nuklear desktop target {other}").into()),
    }
}

fn windows() -> BuildResult {
    println!("cargo:rerun-if-changed=src/win32.c");
    println!("cargo:rerun-if-changed=../src-tauri/icons/icon.ico");
    cc::Build::new()
        .file("src/win32.c")
        .include("vendor")
        .flag_if_supported("/utf-8")
        .flag_if_supported("/bigobj")
        .try_compile("sx_ui")?;
    for lib in ["user32", "gdi32", "imm32"] {
        println!("cargo:rustc-link-lib={lib}");
    }
    tauri_winres::WindowsResource::new()
        .set_icon("../src-tauri/icons/icon.ico")
        .set("ProductName", "Score Explorer")
        .set("FileDescription", "Score Explorer · Nuklear preview")
        .compile()?;
    Ok(())
}

fn portable() -> BuildResult {
    println!("cargo:rerun-if-changed=src/portable.c");
    for name in [
        "PKG_CONFIG",
        "PKG_CONFIG_PATH",
        "PKG_CONFIG_LIBDIR",
        "PKG_CONFIG_SYSROOT_DIR",
    ] {
        println!("cargo:rerun-if-env-changed={name}");
    }
    let pkg_config = env::var_os("PKG_CONFIG").unwrap_or_else(|| "pkg-config".into());
    let query = |sdl| {
        Command::new(&pkg_config)
            .args(["--cflags", "--libs", sdl, "pangocairo"])
            .output()
            .map_err(|err| format!("could not run pkg-config ({err}), see nuklear/PORTABLE.md"))
    };
    let mut output = query("sdl2")?;
    if !output.status.success() {
        // Some Homebrew installations expose only the compatibility package name.
        output = query("sdl2-compat")?;
        if !output.status.success() {
            return Err(format!(
                "install SDL2, Pango and Cairo (see nuklear/PORTABLE.md)\n{}",
                String::from_utf8_lossy(&output.stderr)
            )
            .into());
        }
    }
    let mut build = cc::Build::new();
    build.file("src/portable.c").include("vendor").std("c11");
    let flags = String::from_utf8(output.stdout)?;
    for flag in flags.split_ascii_whitespace() {
        if flag.starts_with("-I") || flag.starts_with("-D") || flag == "-pthread" {
            build.flag(flag);
        }
    }
    build.try_compile("sx_ui")?;
    for flag in flags.split_ascii_whitespace() {
        if let Some(path) = flag.strip_prefix("-L") {
            println!("cargo:rustc-link-search=native={path}");
        } else if let Some(lib) = flag.strip_prefix("-l") {
            println!("cargo:rustc-link-lib={lib}");
        }
    }
    Ok(())
}

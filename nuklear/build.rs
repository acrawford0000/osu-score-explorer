fn main() {
    assert_eq!(
        std::env::var("CARGO_CFG_TARGET_OS").as_deref(),
        Ok("windows"),
        "The Nuklear GDI preview targets Windows"
    );
    println!("cargo:rerun-if-changed=src/win32.c");
    println!("cargo:rerun-if-changed=vendor/nuklear.h");
    println!("cargo:rerun-if-changed=../src-tauri/icons/icon.ico");
    cc::Build::new()
        .file("src/win32.c")
        .include("vendor")
        .flag_if_supported("/utf-8")
        .flag_if_supported("/bigobj")
        .compile("sx_ui");
    for lib in ["user32", "gdi32", "imm32"] {
        println!("cargo:rustc-link-lib={lib}");
    }
    tauri_winres::WindowsResource::new()
        .set_icon("../src-tauri/icons/icon.ico")
        .set("ProductName", "Score Explorer")
        .set("FileDescription", "Score Explorer · Nuklear preview")
        .compile()
        .expect("compile Windows icon resource");
}

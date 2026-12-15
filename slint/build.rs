fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=ui");
    slint_build::compile("ui/main.slint")?;
    if std::env::var("CARGO_CFG_TARGET_OS")? == "windows" {
        println!("cargo:rerun-if-changed=../src-tauri/icons/icon.ico");
        tauri_winres::WindowsResource::new()
            .set_icon("../src-tauri/icons/icon.ico")
            .set("ProductName", "Score Explorer")
            .set("FileDescription", "Score Explorer · Slint preview")
            .compile()?;
    }
    Ok(())
}

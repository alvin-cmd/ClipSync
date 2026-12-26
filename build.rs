fn main() -> std::io::Result<()> {
    println!("cargo:rerun-if-changed=assets/clipsync.ico");
    println!("cargo:rerun-if-changed=assets/ClipSync.manifest");
    println!("cargo:rerun-if-changed=Cargo.toml");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new()
            .set_icon("assets/clipsync.ico")
            .set_manifest_file("assets/ClipSync.manifest")
            .set("ProductName", "ClipSync")
            .set("FileDescription", "ClipSync · Shared replay shortcut")
            .set("OriginalFilename", "ClipSync.exe")
            .compile()?;
    }
    Ok(())
}

fn main() {
    #[cfg(target_os = "windows")]
    {
        if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
            let manifest = std::path::Path::new("app.manifest").canonicalize().unwrap();
            println!("cargo:rustc-link-arg-bin=NameChanger=/MANIFEST:EMBED");
            println!(
                "cargo:rustc-link-arg-bin=NameChanger=/MANIFESTINPUT:{}",
                manifest.display()
            );
            println!("cargo:rerun-if-changed=app.manifest");
        }
    }
}

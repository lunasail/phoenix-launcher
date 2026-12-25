fn main() {
    // where the finished programs are, so a test build can carry others
    let here = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let root = here.parent().unwrap();
    for (k, f) in [("PHOENIX_EXE", "phoenix-launcher.exe"), ("PHOENIX_UNINSTALL", "phoenix-uninstall.exe")] {
        let p = std::env::var(k).unwrap_or_else(|_| root.join("target").join("release").join(f).display().to_string());
        println!("cargo:rustc-env={k}={p}");
        println!("cargo:rerun-if-env-changed={k}");
    }
    println!("cargo:rerun-if-changed=setup.manifest");
    println!("cargo:rerun-if-changed=build.rs");
    let icon = root.join("app").join("icons").join("icon.ico").display().to_string();
    let mut r = tauri_winres::WindowsResource::new();
    r.set_icon(&icon).set_manifest_file("setup.manifest").set("ProductName", "Phoenix").set("FileDescription", "Phoenix Setup");
    r.compile().expect("the icon and manifest didn't compile");
}

fn main() {
    windows_reactor_setup::as_self_contained();
    println!("cargo:rerun-if-changed=assets/tray-message.ico");
    println!("cargo:rerun-if-changed=assets/tray-message.white.ico");
    println!("cargo:rerun-if-changed=assets/tray-message.png");
    println!("cargo:rerun-if-changed=assets/app.manifest");
    let root = std::path::PathBuf::from(
        std::env::var_os("CARGO_MANIFEST_DIR").expect("Cargo sets CARGO_MANIFEST_DIR"),
    );
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("Cargo sets OUT_DIR"));
    let profile = out
        .ancestors()
        .find(|path| path.file_name() == Some(std::ffi::OsStr::new("build")))
        .and_then(std::path::Path::parent)
        .expect("Cargo OUT_DIR is inside the profile build directory");
    for source in ["geometry_hook.rs", "geometry_protocol.rs"] {
        println!("cargo:rerun-if-changed=src/platform/{source}");
    }
    let status = std::process::Command::new(std::env::var_os("RUSTC").expect("Cargo sets RUSTC"))
        .args([
            "--crate-type",
            "cdylib",
            "--edition=2024",
            "-D",
            "warnings",
            "-C",
            "panic=abort",
            "-C",
            "opt-level=2",
            "--target",
        ])
        .arg(std::env::var_os("TARGET").expect("Cargo sets TARGET"))
        .arg(root.join("src/platform/geometry_hook.rs"))
        .arg("-o")
        .arg(profile.join("wx_manager_geometry.dll"))
        .status()
        .expect("compile the native geometry guard");
    assert!(status.success(), "native geometry guard build failed");
    std::fs::copy(
        root.join("assets/tray-message.ico"),
        profile.join("tray-message.ico"),
    )
    .expect("stage the transparent tray icon beside the Reactor runtime");
    std::fs::copy(
        root.join("assets/tray-message.white.ico"),
        profile.join("tray-message.white.ico"),
    )
    .expect("stage the white tray icon beside the Reactor runtime");
    std::fs::copy(
        root.join("assets/tray-message.png"),
        profile.join("tray-message.png"),
    )
    .expect("stage the sidebar logo beside the Reactor runtime");
    let manifest = root.join("assets/app.manifest");
    println!(
        "cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}",
        manifest.display()
    );
}

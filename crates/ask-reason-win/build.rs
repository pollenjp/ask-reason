//! Embeds the Windows application icon (`RT_ICON` / `RT_GROUP_ICON`, ID 1), application manifest (`RT_MANIFEST`, ID 1),
//! and version metadata (`RT_VERSION`) into `ask-reason.exe` on Windows hosts targeting Windows via `winresource`.

#[cfg(windows)]
#[path = "src/manifest.rs"]
mod manifest;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/manifest.rs");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    #[cfg(windows)]
    embed_windows_resources();
}

#[cfg(windows)]
fn embed_windows_resources() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let major = manifest::parse_version_part(
        "CARGO_PKG_VERSION_MAJOR",
        &std::env::var("CARGO_PKG_VERSION_MAJOR").expect("CARGO_PKG_VERSION_MAJOR"),
    );
    let minor = manifest::parse_version_part(
        "CARGO_PKG_VERSION_MINOR",
        &std::env::var("CARGO_PKG_VERSION_MINOR").expect("CARGO_PKG_VERSION_MINOR"),
    );
    let patch = manifest::parse_version_part(
        "CARGO_PKG_VERSION_PATCH",
        &std::env::var("CARGO_PKG_VERSION_PATCH").expect("CARGO_PKG_VERSION_PATCH"),
    );
    let out_dir = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR"));
    let manifest_path = out_dir.join("ask-reason.exe.manifest");
    std::fs::write(
        &manifest_path,
        manifest::render_manifest(major, minor, patch),
    )
    .expect("cannot write ask-reason.exe.manifest");

    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/icon.ico")
        .set_manifest_file(
            manifest_path
                .to_str()
                .expect("OUT_DIR manifest path must be valid UTF-8"),
        )
        .set("ProductName", manifest::PRODUCT_NAME)
        .set("FileDescription", manifest::PRODUCT_NAME)
        .set("OriginalFilename", "ask-reason.exe")
        .set("InternalName", manifest::PRODUCT_NAME);
    res.compile_for("ask-reason")
        .expect("cannot compile Windows resources for ask-reason.exe");
}

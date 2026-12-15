//! Embeds the Windows application manifest (`RT_MANIFEST`) into `ask-reason.exe` on MSVC targets using the linker's
//! native `/MANIFEST:EMBED` and `/MANIFESTINPUT:` flags (no external resource compiler crate required).

#[path = "src/manifest.rs"]
mod manifest;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/manifest.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc")
    {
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
        println!("cargo:rustc-link-arg-bin=ask-reason=/MANIFEST:EMBED");
        println!(
            "cargo:rustc-link-arg-bin=ask-reason=/MANIFESTINPUT:{}",
            manifest_path.display()
        );
    }
}

//! Adapted from op-reason (crates/op-reason-win/src/manifest.rs).
//!
//! Application manifest XML for `ask-reason.exe`. Included both from `src/lib.rs` (for portable unit tests on Linux
//! and Windows) and from `build.rs` (on Windows, embedded into `ask-reason.exe` via `winresource`).

/// Product name embedded in the manifest's `assemblyIdentity`.
pub const PRODUCT_NAME: &str = "ask-reason";

/// Parses one numeric version component (such as `CARGO_PKG_VERSION_MAJOR`) into the 16-bit integer used by Windows
/// manifest versions.
pub fn parse_version_part(name: &str, value: &str) -> u16 {
    value.parse().unwrap_or_else(|_| {
        panic!("{name} ({value:?}) does not fit a Windows version part (0..=65535)")
    })
}

/// Formats `MAJOR.MINOR.PATCH` as the four-part Windows version string `MAJOR.MINOR.PATCH.0`.
pub fn format_version_quad(major: u16, minor: u16, patch: u16) -> String {
    format!("{major}.{minor}.{patch}.0")
}

/// Renders the Windows application manifest XML for `ask-reason.exe`:
/// - `Microsoft.Windows.Common-Controls` 6.0.0.0 (modern native controls for the settings window)
/// - Per-monitor DPI awareness V2
/// - UTF-8 active code page and long paths
/// - `consoleAllocationPolicy` `detached` (Windows 11 24H2+ / Server 2025 do not flash a console window when
///   `ask-reason.exe` is started from Explorer or the Start menu; older Windows ignore the element)
/// - `asInvoker` execution level
pub fn render_manifest(major: u16, minor: u16, patch: u16) -> String {
    let version = format_version_quad(major, minor, patch);
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" xmlns:asmv3="urn:schemas-microsoft-com:asm.v3" manifestVersion="1.0">
    <assemblyIdentity name="{PRODUCT_NAME}" processorArchitecture="*" type="win32" version="{version}"/>
    <dependency>
        <dependentAssembly>
            <assemblyIdentity language="*" name="Microsoft.Windows.Common-Controls" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" type="win32" version="6.0.0.0"/>
        </dependentAssembly>
    </dependency>
    <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
        <application>
            <maxversiontested Id="10.0.18362.1"/>
            <supportedOS Id="{{35138b9a-5d96-4fbd-8e2d-a2440225f93a}}"/>
            <supportedOS Id="{{4a2f28e3-53b9-4441-ba9c-d69d4a4a6e38}}"/>
            <supportedOS Id="{{1f676c76-80e1-4239-95bb-83d0f6d0da78}}"/>
            <supportedOS Id="{{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}}"/>
        </application>
    </compatibility>
    <asmv3:application>
        <asmv3:windowsSettings>
            <activeCodePage xmlns="http://schemas.microsoft.com/SMI/2019/WindowsSettings">UTF-8</activeCodePage>
            <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
            <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">permonitorv2,permonitor</dpiAwareness>
            <longPathAware xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">true</longPathAware>
            <consoleAllocationPolicy xmlns="http://schemas.microsoft.com/SMI/2024/WindowsSettings">detached</consoleAllocationPolicy>
        </asmv3:windowsSettings>
    </asmv3:application>
    <asmv3:trustInfo>
        <asmv3:security>
            <asmv3:requestedPrivileges>
                <asmv3:requestedExecutionLevel level="asInvoker" uiAccess="false"/>
            </asmv3:requestedPrivileges>
        </asmv3:security>
    </asmv3:trustInfo>
</assembly>
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_starts_with_xml_declaration_and_has_required_elements() {
        let xml = render_manifest(0, 2, 0);
        assert!(xml.starts_with(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#));
        assert!(xml.trim_end().ends_with("</assembly>"));
        assert!(xml.contains(r#"name="ask-reason""#));
        assert!(xml.contains(r#"version="0.2.0.0""#));
        assert!(xml.contains("Microsoft.Windows.Common-Controls"));
        assert!(xml.contains("permonitorv2,permonitor"));
        assert!(xml.contains(">detached</consoleAllocationPolicy>"));
        assert!(xml.contains(r#"level="asInvoker""#));
    }

    #[test]
    fn manifest_tracks_cargo_pkg_version() {
        let major = parse_version_part("CARGO_PKG_VERSION_MAJOR", env!("CARGO_PKG_VERSION_MAJOR"));
        let minor = parse_version_part("CARGO_PKG_VERSION_MINOR", env!("CARGO_PKG_VERSION_MINOR"));
        let patch = parse_version_part("CARGO_PKG_VERSION_PATCH", env!("CARGO_PKG_VERSION_PATCH"));
        let xml = render_manifest(major, minor, patch);
        assert!(xml.contains(&format!(r#"version="{major}.{minor}.{patch}.0""#)));
    }

    #[test]
    fn embedded_icon_asset_is_valid_multi_size_ico() {
        let ico = include_bytes!("../assets/icon.ico");
        assert!(ico.len() >= 6, "ico too short");
        assert_eq!(u16::from_le_bytes([ico[0], ico[1]]), 0, "reserved field");
        assert_eq!(u16::from_le_bytes([ico[2], ico[3]]), 1, "ICO type");
        let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
        assert_eq!(count, 7, "expected 7 icon sizes");
        assert!(ico.len() >= 6 + count * 16);

        let mut sizes = Vec::with_capacity(count);
        for i in 0..count {
            let entry = &ico[6 + i * 16..6 + (i + 1) * 16];
            let w = if entry[0] == 0 {
                256u16
            } else {
                u16::from(entry[0])
            };
            let h = if entry[1] == 0 {
                256u16
            } else {
                u16::from(entry[1])
            };
            assert_eq!(w, h, "icon entry {i} must be square");
            let len = u32::from_le_bytes([entry[8], entry[9], entry[10], entry[11]]) as usize;
            let off = u32::from_le_bytes([entry[12], entry[13], entry[14], entry[15]]) as usize;
            assert!(off + len <= ico.len(), "icon entry {i} out of bounds");
            assert_eq!(
                &ico[off..off + 8],
                b"\x89PNG\r\n\x1a\n",
                "icon entry {i} ({w}x{h}) must be PNG-encoded"
            );
            sizes.push(w);
        }
        assert_eq!(sizes, vec![16, 24, 32, 48, 64, 128, 256]);
    }
}

//! Checks that the Windows program carries its icon, name and version.

#![cfg(all(windows, target_env = "msvc"))]
#![allow(clippy::unwrap_used)]

#[test]
fn the_program_has_an_icon() {
    let program = std::fs::read(env!("CARGO_BIN_EXE_balance-mcp-gui")).unwrap();
    let icon = include_bytes!("../../../packaging/windows/icon.ico");
    // The largest picture is a PNG; its bytes go into the program unchanged.
    let start = icon.windows(4).position(|w| w == b"\x89PNG").unwrap();
    let png = &icon[start..start + 900];
    assert!(program.windows(png.len()).any(|w| w == png));
}

#[test]
fn the_program_says_its_name_and_version() {
    let program = env!("CARGO_BIN_EXE_balance-mcp-gui");
    let script = format!(
        "$v = (Get-Item -LiteralPath '{program}').VersionInfo; \"$($v.ProductName) $($v.ProductVersion) $($v.FileVersion)\""
    );
    let output = std::process::Command::new("powershell")
        .args(["-NoProfile", "-Command", &script])
        .output()
        .unwrap();
    let version = env!("CARGO_PKG_VERSION");
    let text = String::from_utf8_lossy(&output.stdout);
    assert_eq!(text.trim(), format!("balance-mcp {version} {version}"));
}

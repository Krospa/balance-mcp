//! Checks that the Windows program carries its icon.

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

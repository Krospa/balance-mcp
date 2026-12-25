//! Puts the king's icon into the Windows program.

fn main() {
    let resource = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../packaging/windows/icon.res"
    );
    println!("cargo::rerun-if-changed={resource}");
    let is = |key: &str, value: &str| std::env::var(key).is_ok_and(|v| v == value);
    // Microsoft's linker takes compiled resources as they are.
    if is("CARGO_CFG_TARGET_OS", "windows") && is("CARGO_CFG_TARGET_ENV", "msvc") {
        println!("cargo::rustc-link-arg-bins={resource}");
    }
}

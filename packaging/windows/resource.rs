// Shared by the build scripts of the two programs with `include!`.

/// Gives the Windows program its icon, name and version.
fn add_windows_resources(description: &str) {
    let icon = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../packaging/windows/icon.res"
    );
    println!("cargo::rerun-if-changed={icon}");
    println!("cargo::rerun-if-changed=../../packaging/windows/resource.rs");
    let var = |key: &str| std::env::var(key).unwrap_or_default();
    // Microsoft's linker takes compiled resources as they are.
    if var("CARGO_CFG_TARGET_OS") != "windows" || var("CARGO_CFG_TARGET_ENV") != "msvc" {
        return;
    }
    let mut resources = std::fs::read(icon).expect("icon.res is readable");
    let version = ["MAJOR", "MINOR", "PATCH"].map(|part| {
        var(&format!("CARGO_PKG_VERSION_{part}"))
            .parse()
            .expect("a number")
    });
    resources.extend(version_resource(
        version,
        &var("CARGO_PKG_NAME"),
        description,
    ));
    let path = std::path::Path::new(&var("OUT_DIR")).join("windows.res");
    std::fs::write(&path, resources).expect("OUT_DIR is writable");
    println!("cargo::rustc-link-arg-bins={}", path.display());
}

/// A `VERSIONINFO` resource, as Explorer shows it under Properties, Details.
fn version_resource([major, minor, patch]: [u16; 3], program: &str, description: &str) -> Vec<u8> {
    const US_ENGLISH: u16 = 0x0409;
    const UTF_16: u16 = 1200;
    let version = format!("{major}.{minor}.{patch}");
    let file = format!("{program}.exe");
    let strings: Vec<u8> = [
        ("CompanyName", "balance-mcp contributors"),
        ("FileDescription", description),
        ("FileVersion", &version),
        ("InternalName", program),
        ("LegalCopyright", "MIT OR Apache-2.0"),
        ("OriginalFilename", &file),
        ("ProductName", "balance-mcp"),
        ("ProductVersion", &version),
    ]
    .into_iter()
    .flat_map(|(key, value)| {
        let units = value.encode_utf16().count() as u16 + 1;
        aligned(block(key, 1, units, &wide(value), &[]))
    })
    .collect();
    let table = block("040904B0", 1, 0, &[], &strings);
    let strings = aligned(block("StringFileInfo", 1, 0, &[], &table));
    let language = [US_ENGLISH, UTF_16].map(u16::to_le_bytes).concat();
    let translation = block("Translation", 0, 4, &language, &[]);
    let languages = block("VarFileInfo", 1, 0, &[], &translation);

    let high = u32::from(major) << 16 | u32::from(minor);
    let low = u32::from(patch) << 16;
    // Signature, structure version, file and product version, flags mask and
    // flags, Windows, program, no subtype, no date.
    let fixed: Vec<u8> = [
        0xFEEF_04BD,
        0x0001_0000,
        high,
        low,
        high,
        low,
        0x3F,
        0,
        0x0004_0004,
        1,
        0,
        0,
        0,
    ]
    .into_iter()
    .flat_map(u32::to_le_bytes)
    .collect();
    let info = block(
        "VS_VERSION_INFO",
        0,
        52,
        &fixed,
        &[strings, languages].concat(),
    );

    // Header of a resource with a numeric type (16, version) and name (1).
    let mut resource = Vec::new();
    resource.extend((info.len() as u32).to_le_bytes());
    resource.extend(32_u32.to_le_bytes());
    for half in [0xFFFF, 16, 0xFFFF, 1, 0, 0, 0x0030, US_ENGLISH, 0, 0, 0, 0] {
        resource.extend(u16::to_le_bytes(half));
    }
    resource.extend(info);
    aligned(resource)
}

/// Length, value length, type, key, value and children, as Windows nests them.
fn block(key: &str, text: u16, value_length: u16, value: &[u8], children: &[u8]) -> Vec<u8> {
    let mut block = vec![0, 0];
    block.extend(value_length.to_le_bytes());
    block.extend(text.to_le_bytes());
    block.extend(wide(key));
    block = aligned(block);
    block.extend(value);
    if !children.is_empty() {
        block = aligned(block);
        block.extend(children);
    }
    let length = (block.len() as u16).to_le_bytes();
    block[..2].copy_from_slice(&length);
    block
}

fn wide(text: &str) -> Vec<u8> {
    text.encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect()
}

fn aligned(mut bytes: Vec<u8>) -> Vec<u8> {
    bytes.resize(bytes.len().next_multiple_of(4), 0);
    bytes
}

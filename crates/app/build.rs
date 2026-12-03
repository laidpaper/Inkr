//! Puts the icon and the version information into the program (P8 8.5).

use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../../assets/inkr.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let var = |name: &str| env::var(name).unwrap_or_default();
    let version = var("CARGO_PKG_VERSION");
    let numbers = format!(
        "{},{},{},0",
        var("CARGO_PKG_VERSION_MAJOR"),
        var("CARGO_PKG_VERSION_MINOR"),
        var("CARGO_PKG_VERSION_PATCH"),
    );
    // Forward slashes: the resource compiler reads backslashes as escapes.
    let icon = PathBuf::from(var("CARGO_MANIFEST_DIR"))
        .join("../../assets/inkr.ico")
        .to_string_lossy()
        .replace('\\', "/");
    // Icon number 1 is the one Windows shows for the program and GPUI gives its windows. The
    // manifest is GPUI's.
    let script = format!(
        r#"1 ICON "{icon}"
1 VERSIONINFO
FILEVERSION {numbers}
PRODUCTVERSION {numbers}
FILEOS 0x40004L
FILETYPE 0x1L
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "CompanyName", "Inkr"
      VALUE "FileDescription", "Inkr"
      VALUE "FileVersion", "{version}"
      VALUE "InternalName", "inkr"
      VALUE "OriginalFilename", "inkr.exe"
      VALUE "ProductName", "Inkr"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
    );
    let path = PathBuf::from(var("OUT_DIR")).join("inkr.rc");
    if let Err(e) = fs::write(&path, script) {
        panic!("could not write the resource script: {e}");
    }
    if let Err(e) = embed_resource::compile(&path, embed_resource::NONE).manifest_optional() {
        panic!("could not compile the resources: {e}");
    }
}

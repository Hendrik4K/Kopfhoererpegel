//! Bringt Symbol, Version und Manifest in die exe (windres aus dem LLVM-Paket) und legt das Stream-Deck-Plugin bei.
use std::{env, fs, path::Path, process::Command};

fn main() {
    let out = env::var("OUT_DIR").unwrap();
    // KP_PLUGIN: anderes Plugin-Paket (das neue aus Rust, siehe Paket.ps1). Sonst das veroeffentlichte.
    let plugin = env::var("KP_PLUGIN").unwrap_or("../streamdeck/Headphone-Level.streamDeckPlugin".into());
    // Ohne Paket (frisch geklont, oder das Plugin selbst wird gebaut) bietet das Setup es einfach nicht an.
    let ziel = Path::new(&out).join("plugin.streamDeckPlugin");
    if fs::copy(&plugin, &ziel).is_err() {
        assert!(env::var("KP_PLUGIN").is_err(), "KP_PLUGIN gibt es nicht: {plugin}");
        fs::write(&ziel, []).unwrap();
        println!("cargo:warning=Kein Plugin-Paket ({plugin}), das Setup bietet es nicht an.");
    }
    println!("cargo:rerun-if-env-changed=KP_PLUGIN");
    println!("cargo:rerun-if-changed={plugin}");
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-changed=src/version.rs");

    // Die Versionsnummer steht nur in src/version.rs.
    let v = fs::read_to_string("src/version.rs").unwrap();
    let v = v.split("DIESE: Version = [").nth(1).unwrap().split(']').next().unwrap().to_string();
    let p = v.replace(", ", ".");
    let rc = format!(r#"#pragma code_page(65001)
1 ICON "../Kopfhoererpegel.ico"
1 24 "app.manifest"
1 VERSIONINFO
FILEVERSION {v}
PRODUCTVERSION {v}
FILEOS 0x4
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040704B0"
    BEGIN
      VALUE "CompanyName", "Hendrik4K"
      VALUE "FileDescription", "Kopfh\xF6rerpegel"
      VALUE "FileVersion", "{p}"
      VALUE "InternalName", "Kopfhoererpegel"
      VALUE "LegalCopyright", "\xA9 2026 Hendrik4K"
      VALUE "OriginalFilename", "Kopfhoererpegel.exe"
      VALUE "ProductName", "Kopfh\xF6rerpegel"
      VALUE "ProductVersion", "{p}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x0407, 0x04B0
  END
END
"#);
    let (r, o) = (Path::new(&out).join("app.rc"), Path::new(&out).join("app.res.o"));
    fs::write(&r, rc).unwrap();
    let ok = Command::new("windres").arg("-I.").arg(&r).arg("-o").arg(&o).status().map(|s| s.success()).unwrap_or(false);
    assert!(ok, "windres ist fehlgeschlagen");
    println!("cargo:rustc-link-arg-bin=kopfhoererpegel-app={}", o.display());
}

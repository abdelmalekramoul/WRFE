fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let small = std::env::var("CARGO_CFG_TARGET_POINTER_WIDTH").as_deref() == Ok("32");
    let (bits, file) = if small { ("32-bit", "wrfe-test32.exe") } else { ("64-bit", "wrfe-test64.exe") };
    let ver = std::env::var("CARGO_PKG_VERSION").unwrap();
    let n: Vec<u32> = ver.split(['.', '-', '+']).take(3).map(|p| p.parse().unwrap_or(0)).collect();
    let commas = format!("{},{},{},0", n[0], n[1], n[2]);
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let icon = std::fs::canonicalize("../rf-app/assets/wrfe-setup.ico").expect("the icon").display().to_string();
    std::fs::write(out.join("app.manifest"), MANIFEST).unwrap();
    let rc = format!(
        "1 ICON \"{icon}\"\n1 24 \"app.manifest\"\n1 VERSIONINFO\nFILEVERSION {commas}\nPRODUCTVERSION {commas}\nFILEOS 0x40004\nFILETYPE 0x1\nBEGIN\n  BLOCK \"StringFileInfo\"\n  BEGIN\n    BLOCK \"040904B0\"\n    BEGIN\n      VALUE \"CompanyName\", \"WRFE\"\n      VALUE \"FileDescription\", \"WRFE test program ({bits})\"\n      VALUE \"ProductName\", \"WRFE\"\n      VALUE \"FileVersion\", \"{ver}\"\n      VALUE \"ProductVersion\", \"{ver}\"\n      VALUE \"OriginalFilename\", \"{file}\"\n    END\n  END\n  BLOCK \"VarFileInfo\"\n  BEGIN\n    VALUE \"Translation\", 0x0409, 0x04B0\n  END\nEND\n"
    );
    let path = out.join("probe.rc");
    std::fs::write(&path, rc).unwrap();
    embed_resource::compile_for(&path, ["wrfe-test"], embed_resource::NONE).manifest_optional().expect("embed resources");
}

const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <dependency><dependentAssembly><assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/></dependentAssembly></dependency>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges><requestedExecutionLevel level="asInvoker" uiAccess="false"/></requestedPrivileges></security></trustInfo>
  <application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings>
    <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
  </windowsSettings></application>
</assembly>
"#;

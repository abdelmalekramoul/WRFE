fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../rf-app/assets/wrfe-setup.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let ver = std::env::var("CARGO_PKG_VERSION").unwrap();
    let n: Vec<u32> = ver.split(['.', '-', '+']).take(3).map(|p| p.parse().unwrap_or(0)).collect();
    let commas = format!("{},{},{},0", n[0], n[1], n[2]);
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let icon = std::fs::canonicalize("../rf-app/assets/wrfe-setup.ico").expect("the icon").display().to_string();
    std::fs::write(out.join("app.manifest"), MANIFEST).unwrap();
    let rc = format!(
        "1 ICON \"{icon}\"\n1 24 \"app.manifest\"\n1 VERSIONINFO\nFILEVERSION {commas}\nPRODUCTVERSION {commas}\nFILEOS 0x40004\nFILETYPE 0x1\nBEGIN\n  BLOCK \"StringFileInfo\"\n  BEGIN\n    BLOCK \"040904B0\"\n    BEGIN\n      VALUE \"CompanyName\", \"WRFE\"\n      VALUE \"FileDescription\", \"WRFE setup and test\"\n      VALUE \"ProductName\", \"WRFE\"\n      VALUE \"FileVersion\", \"{ver}\"\n      VALUE \"ProductVersion\", \"{ver}\"\n      VALUE \"OriginalFilename\", \"WRFE-Setup.exe\"\n    END\n  END\n  BLOCK \"VarFileInfo\"\n  BEGIN\n    VALUE \"Translation\", 0x0409, 0x04B0\n  END\nEND\n"
    );
    let path = out.join("guard.rc");
    std::fs::write(&path, rc).unwrap();
    embed_resource::compile_for(&path, ["WRFE-Setup"], embed_resource::NONE).manifest_optional().expect("embed resources");
}

// (asInvoker matters: Windows takes a program with "setup" in its name for an installer and asks for administrator rights unless the
// program says itself that it needs none)
const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <dependency><dependentAssembly><assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/></dependentAssembly></dependency>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges><requestedExecutionLevel level="asInvoker" uiAccess="false"/></requestedPrivileges></security></trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application><supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/></application></compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings>
    <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
  </windowsSettings></application>
</assembly>
"#;

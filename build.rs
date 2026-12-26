//! Gives `luxview.exe` its icon, manifest and version information by
//! compiling a resource script with the Windows SDK's `rc.exe`.
//!
//! If the SDK is not found the build still succeeds, only without the icon.
//! The icon is not needed to run, so a missing tool must not stop a build.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=resources/luxview.manifest");
    println!("cargo:rerun-if-changed=resources/app_icon.ico");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    // Resources are linked into the executable; tests and libraries do not need them.
    if let Err(message) = embed_resources() {
        println!("cargo:warning=Luxview: building without an icon and version info: {message}");
    }
}

fn embed_resources() -> Result<(), String> {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").map_err(|e| e.to_string())?);
    let out_dir = PathBuf::from(env::var("OUT_DIR").map_err(|e| e.to_string())?);
    let version = env::var("CARGO_PKG_VERSION").map_err(|e| e.to_string())?;

    let icon = manifest_dir.join("resources").join("app_icon.ico");
    let manifest = manifest_dir.join("resources").join("luxview.manifest");
    for file in [&icon, &manifest] {
        if !file.is_file() {
            return Err(format!("{} is missing", file.display()));
        }
    }

    let script = resource_script(&version, &icon, &manifest);
    let rc_path = out_dir.join("luxview.rc");
    let res_path = out_dir.join("luxview.res");
    fs::write(&rc_path, script).map_err(|e| e.to_string())?;

    let rc = find_rc().ok_or("rc.exe was not found (install the Windows SDK)")?;
    let output = Command::new(&rc)
        .arg("/nologo")
        .arg("/fo")
        .arg(&res_path)
        .arg(&rc_path)
        .output()
        .map_err(|e| format!("could not run {}: {e}", rc.display()))?;
    if !output.status.success() {
        return Err(format!(
            "rc.exe failed: {}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ));
    }

    // Only the program itself carries the resources.
    println!("cargo:rustc-link-arg-bins={}", res_path.display());
    Ok(())
}

/// The resource script: icon, manifest and the version shown in the file's
/// Properties dialog. Backslashes are doubled as the format requires.
fn resource_script(version: &str, icon: &Path, manifest: &Path) -> String {
    let numbers: Vec<u32> = version
        .split(['.', '-', '+'])
        .take(3)
        .map(|part| part.parse().unwrap_or(0))
        .collect();
    let (major, minor, patch) = (
        numbers.first().copied().unwrap_or(0),
        numbers.get(1).copied().unwrap_or(0),
        numbers.get(2).copied().unwrap_or(0),
    );
    let quote = |path: &Path| path.display().to_string().replace('\\', "\\\\");

    format!(
        r#"#pragma code_page(65001)
1 ICON "{icon}"
1 24 "{manifest}"

1 VERSIONINFO
FILEVERSION {major},{minor},{patch},0
PRODUCTVERSION {major},{minor},{patch},0
FILEFLAGSMASK 0x3fL
FILEFLAGS 0x0L
FILEOS 0x40004L
FILETYPE 0x1L
FILESUBTYPE 0x0L
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904B0"
        BEGIN
            VALUE "CompanyName", "Luxbane"
            VALUE "FileDescription", "Luxview PDF reader"
            VALUE "FileVersion", "{version}"
            VALUE "InternalName", "luxview"
            VALUE "LegalCopyright", "Copyright (c) 2026 Luxbane. MIT License."
            VALUE "OriginalFilename", "Luxview.exe"
            VALUE "ProductName", "Luxview"
            VALUE "ProductVersion", "{version}"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x409, 1200
    END
END
"#,
        icon = quote(icon),
        manifest = quote(manifest),
    )
}

/// Finds `rc.exe`: from the environment of a Visual Studio prompt, or the
/// newest Windows SDK under Program Files.
fn find_rc() -> Option<PathBuf> {
    if let Some(dir) = env::var_os("WindowsSdkVerBinPath") {
        let candidate = PathBuf::from(dir).join("x64").join("rc.exe");
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    let roots = [env::var_os("ProgramFiles(x86)"), env::var_os("ProgramFiles")];
    for root in roots.into_iter().flatten() {
        let bin = PathBuf::from(root).join("Windows Kits").join("10").join("bin");
        let Ok(entries) = fs::read_dir(&bin) else { continue };
        let mut versions: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        // Version folders are named like 10.0.26100.0; the newest sorts last.
        versions.sort();
        for dir in versions.into_iter().rev() {
            let candidate = dir.join("x64").join("rc.exe");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

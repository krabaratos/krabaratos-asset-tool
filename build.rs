//! Puts the program icon into the Windows executable, so Explorer, the taskbar and
//! shortcuts show the Krabaratos icon instead of the generic program one.
//!
//! The icon comes from `icon.ico` in the project folder; `icon.png` is the picture
//! the window itself shows at run time (it is compiled in by the program).
//! On Linux and macOS nothing has to be done here.

use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=icon.ico");
    println!("cargo:rerun-if-changed=icon.png");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let icon = Path::new("icon.ico");
    if !icon.is_file() {
        println!("cargo:warning=icon.ico is missing, the .exe will get the default icon");
        return;
    }

    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap_or_else(|_| ".".to_string()));
    let script = out.join("krabaratos_icon.rc");
    // An absolute path, but not canonicalize: on Windows that adds a "\\?\" prefix
    // that rc.exe and windres refuse to open.
    let icon = std::env::current_dir().map(|dir| dir.join(icon)).unwrap_or_else(|_| PathBuf::from("icon.ico"));
    // Resource 1 is the first icon Windows looks at, so Explorer picks it up.
    let line = format!("1 ICON \"{}\"\n", icon.display());
    if let Err(error) = std::fs::write(&script, line) {
        println!("cargo:warning=could not write {}: {error}", script.display());
        return;
    }

    let gnu = std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu");
    let done = if gnu { windres(&script, &out) } else { resource_compiler(&script, &out) };
    match done {
        Some(artifact) => println!("cargo:rustc-link-arg={}", artifact.display()),
        None => println!(
            "cargo:warning=could not turn icon.ico into a resource, the .exe will get the default icon"
        ),
    }
}

/// MinGW: windres turns the .rc into an object file the linker understands.
fn windres(script: &Path, out: &Path) -> Option<PathBuf> {
    let tool = find_on_path(&["x86_64-w64-mingw32-windres", "windres"])?;
    let object = out.join("krabaratos_icon.o");
    let status = Command::new(&tool)
        .arg("-i")
        .arg(script)
        .arg("-O")
        .arg("coff")
        .arg("-o")
        .arg(&object)
        .status();
    match status {
        Ok(status) if status.success() && object.is_file() => Some(object),
        Ok(status) => {
            println!("cargo:warning={} failed ({status})", tool.display());
            None
        }
        Err(error) => {
            println!("cargo:warning=could not run {}: {error}", tool.display());
            None
        }
    }
}

/// MSVC: rc.exe from the Windows SDK turns the .rc into a .res file that link.exe reads.
fn resource_compiler(script: &Path, out: &Path) -> Option<PathBuf> {
    let tool = find_resource_compiler()?;
    let resource = out.join("krabaratos_icon.res");
    let status = Command::new(&tool)
        .arg("/nologo")
        .arg("/fo")
        .arg(&resource)
        .arg(script)
        .status();
    match status {
        Ok(status) if status.success() && resource.is_file() => Some(resource),
        Ok(status) => {
            println!("cargo:warning={} failed ({status})", tool.display());
            None
        }
        Err(error) => {
            println!("cargo:warning=could not run {}: {error}", tool.display());
            None
        }
    }
}

fn find_on_path(names: &[&str]) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for name in names {
        for folder in std::env::split_paths(&path) {
            for candidate in [folder.join(name), folder.join(format!("{name}.exe"))] {
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

/// rc.exe: the RC variable first, then PATH, then the Windows SDK folders.
fn find_resource_compiler() -> Option<PathBuf> {
    if let Some(rc) = std::env::var_os("RC") {
        let rc = PathBuf::from(rc);
        if rc.is_file() {
            return Some(rc);
        }
    }
    if let Some(rc) = find_on_path(&["rc"]) {
        return Some(rc);
    }
    let roots = [
        std::env::var_os("WindowsSdkDir").map(PathBuf::from),
        std::env::var_os("ProgramFiles(x86)").map(|p| PathBuf::from(p).join("Windows Kits").join("10")),
        std::env::var_os("ProgramFiles").map(|p| PathBuf::from(p).join("Windows Kits").join("10")),
    ];
    for root in roots.into_iter().flatten() {
        let Ok(entries) = std::fs::read_dir(root.join("bin")) else { continue };
        let mut versions: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
        versions.sort();
        versions.reverse(); // newest SDK first
        for version in versions {
            for arch in ["x64", "x86", "arm64"] {
                let rc = version.join(arch).join("rc.exe");
                if rc.is_file() {
                    return Some(rc);
                }
            }
        }
    }
    None
}

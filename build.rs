use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

// build.ps1 and Developer PowerShell set up the SDK. Plain Cargo and editors
// can also build the dialog from the default Windows Kits installation.
fn resource_compiler() -> Command {
    if env::var_os("INCLUDE").is_none() {
        if let Some(sdk) = installed_sdk() {
            let mut rc = Command::new(sdk.join("x64/rc.exe"));
            let include = sdk.join("../../Include").join(sdk.file_name().unwrap());
            rc.arg("/i").arg(include.join("um"));
            rc.arg("/i").arg(include.join("shared"));
            return rc;
        }
    }
    Command::new("rc.exe")
}

fn installed_sdk() -> Option<PathBuf> {
    let bin = PathBuf::from(env::var_os("ProgramFiles(x86)")?).join("Windows Kits/10/bin");
    fs::read_dir(bin)
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.join("x64/rc.exe").is_file())
        .max()
}

fn main() {
    println!("cargo:rerun-if-changed=src/panel.rc");
    let resource = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("panel.res");
    let result = resource_compiler()
        .args(["/nologo", "/fo"])
        .arg(&resource)
        .arg("src/panel.rc")
        .status()
        .expect("Windows SDK rc.exe is required; run pwsh -File build.ps1 build");
    assert!(result.success(), "could not compile src/panel.rc");
    println!("cargo:rustc-link-arg={}", resource.display());
    // Native controls need the v6 manifest to follow the Windows visual style.
    println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg=/MANIFESTDEPENDENCY:type='win32' name='Microsoft.Windows.Common-Controls' version='6.0.0.0' processorArchitecture='*' publicKeyToken='6595b64144ccf1df' language='*'");
}

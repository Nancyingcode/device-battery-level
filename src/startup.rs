//! Manage only this executable's shortcut in the current user's Startup folder.

use crate::win::{Guid, Handle};
use std::ffi::OsString;
use std::fs;
use std::io::ErrorKind;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::ptr::null_mut;

const SHORTCUT_NAME: &str = "2.4G Battery Viewer.lnk";

pub fn is_enabled() -> Result<bool, String> {
    let (path, exe) = paths()?;
    is_enabled_at(&path, &exe)
}

pub fn set_enabled(enabled: bool) -> Result<(), String> {
    let (path, exe) = paths()?;
    set_enabled_at(&path, &exe, enabled)
}

#[cfg(not(test))]
fn paths() -> Result<(PathBuf, PathBuf), String> {
    let exe = std::env::current_exe().map_err(|e| format!("无法获取程序路径：{e}"))?;
    // A redirected Startup folder may not exist until the user opts in.
    const KF_FLAG_DONT_VERIFY: u32 = 0x4000;
    let mut folder = null_mut();
    unsafe {
        let hr = SHGetKnownFolderPath(
            &FOLDERID_Startup,
            KF_FLAG_DONT_VERIFY,
            null_mut(),
            &mut folder,
        );
        let dir = check(hr, "获取启动文件夹").map(|_| {
            let units = std::slice::from_raw_parts(folder, lstrlenW(folder) as usize);
            PathBuf::from(OsString::from_wide(units))
        });
        CoTaskMemFree(folder.cast());
        Ok((dir?.join(SHORTCUT_NAME), exe))
    }
}

// Native dialog tests send actual button notifications. Keep the user's
// Startup folder entirely out of the test binary's read and write paths.
#[cfg(test)]
pub(crate) fn paths() -> Result<(PathBuf, PathBuf), String> {
    let dir = std::env::temp_dir().join(format!(
        "battery-viewer-panel-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    Ok((dir.join(SHORTCUT_NAME), std::env::current_exe().unwrap()))
}

fn is_enabled_at(path: &Path, exe: &Path) -> Result<bool, String> {
    // The name alone cannot distinguish another installation or a custom command.
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(format!("无法检查启动项：{e}")),
        Ok(meta) if meta.is_file() && ShellLink::new()?.matches(path, exe)? => return Ok(true),
        _ => {}
    }
    Err("同名启动项与当前程序不符，请检查 shell:startup。".into())
}

fn set_enabled_at(path: &Path, exe: &Path, enabled: bool) -> Result<(), String> {
    if is_enabled_at(path, exe)? == enabled {
        return Ok(());
    }
    if !enabled {
        return fs::remove_file(path).map_err(|e| format!("无法移除启动项：{e}"));
    }
    fs::create_dir_all(path.parent().unwrap()).map_err(|e| format!("无法创建启动文件夹：{e}"))?;
    ShellLink::new()?.save(path, exe)
}

fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

fn check(hr: i32, action: &str) -> Result<(), String> {
    if hr < 0 {
        return Err(format!("{action}失败（0x{hr:08X}）"));
    }
    Ok(())
}

struct ShellLink {
    link: Link,
    file: PersistFile,
}

impl ShellLink {
    fn new() -> Result<Self, String> {
        const COINIT_APARTMENTTHREADED: u32 = 2;
        const CLSCTX_INPROC_SERVER: u32 = 1;
        unsafe {
            check(
                CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED),
                "初始化 COM",
            )?;
            let mut shell = Self {
                link: null_mut(),
                file: null_mut(),
            };
            check(
                CoCreateInstance(
                    &CLSID_ShellLink,
                    null_mut(),
                    CLSCTX_INPROC_SERVER,
                    &IID_IShellLinkW,
                    &mut shell.link,
                ),
                "初始化快捷方式",
            )?;
            check(
                ((**shell.link).query_interface)(shell.link, &IID_IPersistFile, &mut shell.file),
                "获取快捷方式文件接口",
            )?;
            Ok(shell)
        }
    }

    fn matches(&self, path: &Path, exe: &Path) -> Result<bool, String> {
        let mut target = vec![0u16; 32768];
        let mut args = [0u16; 260];
        unsafe {
            check(
                ((**self.file).load)(self.file, wide(path).as_ptr(), 0),
                "读取启动快捷方式",
            )?;
            let link = &**self.link;
            check(
                (link.get_path)(
                    self.link,
                    target.as_mut_ptr(),
                    target.len() as i32,
                    null_mut(),
                    0,
                ),
                "读取启动程序路径",
            )?;
            check(
                (link.get_arguments)(self.link, args.as_mut_ptr(), args.len() as i32),
                "读取启动参数",
            )?;
        }
        let end = target.iter().position(|&c| c == 0).unwrap_or(target.len());
        let program = OsString::from_wide(&target[..end]);
        Ok(args[0] == 0 && program.eq_ignore_ascii_case(exe.as_os_str()))
    }

    fn save(&self, path: &Path, exe: &Path) -> Result<(), String> {
        unsafe {
            let link = &**self.link;
            check(
                (link.set_path)(self.link, wide(exe).as_ptr()),
                "设置启动程序路径",
            )?;
            check(
                (link.set_working_directory)(self.link, wide(exe.parent().unwrap()).as_ptr()),
                "设置启动目录",
            )?;
            // IPersistFile::Save would silently replace a shortcut created since the check.
            fs::File::create_new(path).map_err(|e| format!("无法创建启动项：{e}"))?;
            let result = check(
                ((**self.file).save)(self.file, wide(path).as_ptr(), 1),
                "保存启动快捷方式",
            );
            if result.is_err() {
                let _ = fs::remove_file(path);
            }
            result
        }
    }
}

impl Drop for ShellLink {
    fn drop(&mut self) {
        // Even S_FALSE from CoInitializeEx requires balancing on the calling thread.
        unsafe {
            if !self.file.is_null() {
                ((**self.file).release)(self.file);
            }
            if !self.link.is_null() {
                ((**self.link).release)(self.link);
            }
            CoUninitialize();
        }
    }
}

// Keep the SDK vtable slots in order, including methods we don't call.
type Link = *mut *const ShellLinkVtbl;
type PersistFile = *mut *const PersistFileVtbl;

#[repr(C)]
struct ShellLinkVtbl {
    query_interface: unsafe extern "system" fn(Link, *const Guid, *mut PersistFile) -> i32,
    add_ref: usize,
    release: unsafe extern "system" fn(Link) -> u32,
    get_path: unsafe extern "system" fn(Link, *mut u16, i32, Handle, u32) -> i32,
    id_list_description_get_working_directory: [usize; 5],
    set_working_directory: unsafe extern "system" fn(Link, *const u16) -> i32,
    get_arguments: unsafe extern "system" fn(Link, *mut u16, i32) -> i32,
    set_arguments_through_resolve: [usize; 9],
    set_path: unsafe extern "system" fn(Link, *const u16) -> i32,
}

#[repr(C)]
struct PersistFileVtbl {
    query_interface_add_ref: [usize; 2],
    release: unsafe extern "system" fn(PersistFile) -> u32,
    get_class_id_is_dirty: [usize; 2],
    load: unsafe extern "system" fn(PersistFile, *const u16, u32) -> i32,
    save: unsafe extern "system" fn(PersistFile, *const u16, i32) -> i32,
}

#[link(name = "uuid", kind = "static")]
unsafe extern "system" {
    static FOLDERID_Startup: Guid;
    static CLSID_ShellLink: Guid;
    static IID_IShellLinkW: Guid;
    static IID_IPersistFile: Guid;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn lstrlenW(text: *const u16) -> i32;
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn SHGetKnownFolderPath(id: *const Guid, flags: u32, token: Handle, path: *mut *mut u16)
        -> i32;
}

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoInitializeEx(reserved: Handle, flags: u32) -> i32;
    fn CoUninitialize();
    fn CoTaskMemFree(memory: Handle);
    fn CoCreateInstance(
        class: *const Guid,
        outer: Handle,
        context: u32,
        iid: *const Guid,
        object: *mut Link,
    ) -> i32;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggles_own_shortcut_and_preserves_unrelated_files() {
        let dir = std::env::temp_dir().join(format!("电量 启动项-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join(SHORTCUT_NAME);
        let exe = std::env::current_exe().unwrap();
        assert!(!is_enabled_at(&path, &exe).unwrap());
        set_enabled_at(&path, &exe, true).unwrap();
        assert!(is_enabled_at(&path, &exe).unwrap());
        set_enabled_at(&path, &exe, true).unwrap();

        let other = dir.join("another.exe");
        assert!(set_enabled_at(&path, &other, true).is_err());
        assert!(set_enabled_at(&path, &other, false).is_err());
        assert!(is_enabled_at(&path, &exe).unwrap());
        set_enabled_at(&path, &exe, false).unwrap();
        set_enabled_at(&path, &exe, false).unwrap();
        assert!(!path.exists());

        fs::write(&path, b"unrelated").unwrap();
        assert!(set_enabled_at(&path, &exe, true).is_err());
        assert!(set_enabled_at(&path, &exe, false).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"unrelated");
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}

//! Tiny logger: every line goes to the console when one is available and to
//! `<exe dir>\logs\<prefix>-<timestamp>.log`, so a silent GUI launch still
//! leaves a trace behind.

use std::fs::{self, File};
use std::io::Write;
use std::sync::Mutex;

static SINK: Mutex<Option<(File, String)>> = Mutex::new(None);

fn exe_side_dir() -> String {
    match std::env::current_exe() {
        Ok(path) => match path.parent() {
            Some(dir) => dir.join("logs").to_string_lossy().into_owned(),
            None => String::from("logs"),
        },
        Err(_) => String::from("logs"),
    }
}

pub fn init(dir: &str, prefix: &str) -> Option<String> {
    let _ = fs::create_dir_all(dir);
    let path = format!(
        "{}/{}-{}.log",
        dir,
        prefix,
        crate::util::timestamp_compact()
    );
    match File::create(&path) {
        Ok(file) => {
            if let Ok(mut guard) = SINK.lock() {
                *guard = Some((file, path.clone()));
            }
            Some(path)
        }
        Err(err) => {
            console_line(&format!("[log] cannot create {path}: {err}"));
            None
        }
    }
}

/// Logs next to the exe; falls back to %LOCALAPPDATA% when that folder is
/// read-only (for example an installed copy under Program Files).
pub fn init_default(prefix: &str) -> Option<String> {
    if let Some(path) = init(&exe_side_dir(), prefix) {
        return Some(path);
    }
    match std::env::var("LOCALAPPDATA") {
        Ok(base) => init(&format!("{base}\\2.4G-battery-viewer\\logs"), prefix),
        Err(_) => None,
    }
}

pub fn path() -> Option<String> {
    match SINK.lock() {
        Ok(guard) => guard.as_ref().map(|(_, path)| path.clone()),
        Err(_) => None,
    }
}

/// Console output that never panics: a GUI-subsystem process may have no
/// console at all, in which case writes are simply dropped.
pub fn console_line(text: &str) {
    let mut stdout = std::io::stdout();
    let _ = stdout.write_all(text.as_bytes());
    let _ = stdout.write_all(b"\n");
    let _ = stdout.flush();
}

pub fn emit(msg: &str) {
    let line = format!("[{}] {}", crate::util::timestamp_iso(), msg);
    console_line(&line);
    if let Ok(mut guard) = SINK.lock() {
        if let Some((file, _)) = guard.as_mut() {
            let _ = writeln!(file, "{line}");
            let _ = file.flush();
        }
    }
}

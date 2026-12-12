//! Per-user visibility of notification icons, independent of battery polling.

use crate::icon::Glyph;
use std::cell::Cell;
use std::fs;
use std::io;
use std::path::PathBuf;

pub struct Device {
    key: &'static str,
    pub name: &'static str,
    pub glyph: Glyph,
}

// The order matches the battery snapshot and Windows icon IDs. Persist stable
// keys so a renamed device or a new device doesn't inherit another's setting.
pub const DEVICES: [Device; 4] = [
    Device {
        key: "g703",
        name: "G703 LIGHTSPEED",
        glyph: Glyph::Mouse,
    },
    Device {
        key: "k02bs",
        name: "西伯利亚 K02BS",
        glyph: Glyph::Headset,
    },
    Device {
        key: "apex4",
        name: "飞智八爪鱼 4",
        glyph: Glyph::Gamepad,
    },
    Device {
        key: "k7",
        name: crate::mchose::NAME,
        glyph: Glyph::Mouse,
    },
];

type Visibility = [bool; DEVICES.len()];

// The tray and its modeless dialog share the same UI thread.
thread_local! {
    static VISIBLE: Cell<Visibility> = Cell::new(load());
}

#[cfg(not(test))]
fn path() -> io::Result<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")
        .filter(|dir| !dir.is_empty())
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "找不到 LOCALAPPDATA"))?;
    Ok(PathBuf::from(base).join("2.4G-battery-viewer/hidden-icons.txt"))
}

#[cfg(test)]
pub(crate) fn path() -> io::Result<PathBuf> {
    let folder = format!(
        "battery-viewer-icons-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    );
    Ok(std::env::temp_dir().join(folder).join("hidden-icons.txt"))
}

fn load() -> Visibility {
    match path().and_then(fs::read_to_string) {
        Ok(hidden) => DEVICES.map(|device| !hidden.lines().any(|line| line.trim() == device.key)),
        Err(error) => {
            if error.kind() != io::ErrorKind::NotFound {
                logln!("[tray] cannot read icon settings: {error}");
            }
            [true; DEVICES.len()]
        }
    }
}

pub fn visible() -> Visibility {
    VISIBLE.get()
}

pub fn all_hidden() -> bool {
    !visible().contains(&true)
}

pub fn set_visible(index: usize, show: bool) -> io::Result<()> {
    let mut next = visible();
    next[index] = show;
    let hidden: Vec<_> = DEVICES
        .iter()
        .zip(next)
        .filter_map(|(device, visible)| (!visible).then_some(device.key))
        .collect();
    let path = path()?;
    fs::create_dir_all(path.parent().unwrap())?;
    // Replace only after a complete write so a failed save preserves the old selection.
    let pending = path.with_extension("tmp");
    fs::write(&pending, hidden.join("\n"))?;
    fs::rename(pending, path)?;
    VISIBLE.set(next);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_selection_uses_device_keys_and_round_trips_all_combinations() {
        let path = path().unwrap();
        let folder = path.parent().unwrap();
        assert_eq!(load(), [true; 4]);
        fs::create_dir(folder).unwrap();
        fs::write(&path, "k7\r\nother\r\nk02bs\r\n").unwrap();
        assert_eq!(visible(), [true, false, true, false]);

        for mask in 0..(1 << DEVICES.len()) {
            let expected: Visibility = std::array::from_fn(|index| mask & (1 << index) != 0);
            for (index, show) in expected.into_iter().enumerate() {
                set_visible(index, show).unwrap();
            }
            assert_eq!(load(), expected);
            assert_eq!(visible(), expected);
            assert_eq!(all_hidden(), mask == 0);
        }
        fs::remove_file(&path).unwrap();
        fs::remove_dir(folder).unwrap();
    }

    #[test]
    fn failed_save_keeps_previous_selection_in_memory_and_on_disk() {
        set_visible(0, false).unwrap();
        let path = path().unwrap();
        let pending = path.with_extension("tmp");
        fs::create_dir(&pending).unwrap();
        assert!(set_visible(3, false).is_err());
        assert_eq!(visible(), [false, true, true, true]);
        assert_eq!(load(), visible());
        fs::remove_dir(pending).unwrap();
        fs::remove_file(&path).unwrap();
        fs::remove_dir(path.parent().unwrap()).unwrap();
    }
}

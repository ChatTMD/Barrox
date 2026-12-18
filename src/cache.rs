use std::{
    ffi::OsString,
    fs,
    io::Read,
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};
use winreg::{enums::HKEY_CURRENT_USER, RegKey};

pub const VIDEO_KEY: &str = r"Software\barrox\Video";
pub const FRAME_PERCENT: &str = "FramePercent";
pub fn frame_percent() -> u8 {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(VIDEO_KEY)
        .and_then(|key| key.get_value::<u32, _>(FRAME_PERCENT))
        .unwrap_or(0)
        .min(100) as u8
}

pub const KEY: &str = r"Software\barrox\ThumbnailCache";
pub const FOLDER: &str = "barrox-thumbnails-v1";
pub const OWNER: &[u8] = b"barrox thumbnail cache 19f67947-3b8a-472c-915e-c3634118bc79 v1";
pub const MAGIC: &[u8; 8] = b"BRXTHM01";
pub const SLOTS: u16 = 512;
pub fn configured() -> (Option<PathBuf>, bool) {
    let Ok(k) = RegKey::predef(HKEY_CURRENT_USER).open_subkey(KEY) else {
        return (None, false);
    };
    read_config(&k)
}
pub fn read_config(k: &RegKey) -> (Option<PathBuf>, bool) {
    let dir = k
        .get_value::<OsString, _>("Directory")
        .ok()
        .map(PathBuf::from);
    let enabled = k.get_value::<u32, _>("Enabled").ok() == Some(1);
    (dir, enabled)
}
pub fn valid(dir: &Path) -> bool {
    dir.is_absolute()
        && dir.file_name().is_some_and(|n| n == FOLDER)
        && fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir() && m.file_attributes() & 0x400 == 0)
        && open_regular(&dir.join(".barrox")).is_some_and(|(mut file, _)| {
            let mut bytes = [0; OWNER.len()];
            file.read_exact(&mut bytes).is_ok() && bytes == OWNER
        })
}
// Check the same handle we read from, without following reparse points.
fn open_regular(path: &Path) -> Option<(fs::File, u64)> {
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT,
    };
    let file = fs::File::options()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .ok()?;
    let meta = file.metadata().ok()?;
    (meta.is_file() && meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0)
        .then_some((file, meta.len()))
}
fn slot_name(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
        return false;
    };
    let Some(slot) = name
        .strip_prefix("thumb-")
        .and_then(|s| s.strip_suffix(".brx"))
    else {
        return false;
    };
    slot.len() == 3
        && slot.bytes().all(|c| c.is_ascii_digit())
        && slot.parse::<u16>().is_ok_and(|n| n < SLOTS)
}
pub fn open_slot(path: &Path) -> Option<(fs::File, u64)> {
    slot_name(path).then(|| open_regular(path))?
}
pub fn owned(path: &Path) -> bool {
    let mut bytes = [0; 8];
    open_slot(path).is_some_and(|(mut f, _)| f.read_exact(&mut bytes).is_ok()) && &bytes == MAGIC
}

use std::{
    ffi::OsString,
    fs,
    io::Read,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
};
use winreg::{enums::HKEY_CURRENT_USER, RegKey};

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
        && starts_with(&dir.join(".barrox"), OWNER)
}
fn starts_with(path: &Path, signature: &[u8]) -> bool {
    if !fs::symlink_metadata(path).is_ok_and(|m| m.is_file() && m.file_attributes() & 0x400 == 0) {
        return false;
    }
    let mut bytes = vec![0; signature.len()];
    fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut bytes))
        .is_ok()
        && bytes == signature
}
pub fn owned(path: &Path) -> bool {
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
        && starts_with(path, MAGIC)
}

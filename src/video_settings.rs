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

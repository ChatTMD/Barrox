use crate::{
    dialog::{self, Kind},
    theme::Mode,
};
use std::{
    ffi::OsString,
    fs, io,
    os::windows::ffi::OsStringExt,
    path::{Component, Path, PathBuf, Prefix},
    process::Command,
    sync::mpsc::{self, Receiver, Sender},
    time::Duration,
};
use windows::{
    core::{implement, GUID, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::HWND,
        System::{Com::*, Registry::HKEY},
        UI::{LegacyWindowsEnvironmentFeatures::*, Shell::*},
    },
};
use windows_sys::Win32::UI::WindowsAndMessaging::{IsIconic, PostMessageW, WM_APP};
use winreg::{enums::HKEY_LOCAL_MACHINE, RegKey};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    OpenSystem,
    ClearSystem,
}

#[derive(Clone)]
pub struct Page {
    pub system: PathBuf,
}

unsafe fn take_path(p: PWSTR) -> PathBuf {
    let path = OsString::from_wide(p.as_wide());
    CoTaskMemFree(Some(p.0.cast()));
    path.into()
}
fn known(id: &GUID) -> PathBuf {
    unsafe {
        SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None)
            .map(|p| take_path(p))
            .unwrap_or_default()
    }
}
fn shared_size(dir: &Path) -> io::Result<u64> {
    if !dir.is_absolute() {
        return Err(io::Error::other("无法识别 Windows 缓存目录"));
    }
    let mut bytes = 0u64;
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if name.starts_with("thumbcache") && name.ends_with(".db") && entry.file_type()?.is_file() {
            bytes = bytes.saturating_add(entry.metadata()?.len());
        }
    }
    Ok(bytes)
}
pub fn size(result: Option<u64>) -> String {
    match result {
        Some(0) => "0 B".into(),
        Some(n) if n < 1024 => format!("{n} B"),
        Some(n) if n < 1048576 => format!("{:.1} KB", n as f64 / 1024.),
        Some(n) if n < 1 << 30 => format!("{:.1} MB", n as f64 / 1048576.),
        Some(n) => format!("{:.1} GB", n as f64 / 1073741824.),
        None => "不可用".into(),
    }
}
pub const USAGE_READY: u32 = WM_APP + 1;
const INTERVAL: Duration = Duration::from_secs(3);

// One serial worker for both pages. Only owned values cross threads;
// the posted window message just wakes the UI to read the channel.
pub struct Monitor {
    requests: Sender<(u64, Page)>,
    readings: Receiver<(u64, String)>,
    generation: u64,
}

impl Monitor {
    pub fn start(window: windows_sys::Win32::Foundation::HWND) -> io::Result<Self> {
        let handle = window as usize;
        let (requests, jobs) = mpsc::channel::<(u64, Page)>();
        let (results, readings) = mpsc::channel();
        std::thread::Builder::new()
            .name("Barrox cache usage".into())
            .spawn(move || {
                let hwnd = handle as windows_sys::Win32::Foundation::HWND;
                let Ok(mut job) = jobs.recv() else { return };
                loop {
                    if let Some(latest) = jobs.try_iter().last() {
                        job = latest;
                    }
                    let (id, page) = &job;
                    if unsafe { IsIconic(hwnd) } == 0 {
                        let usage = size(shared_size(&page.system).ok());
                        if results.send((*id, usage)).is_err()
                            || unsafe { PostMessageW(hwnd, USAGE_READY, 0, 0) } == 0
                        {
                            break;
                        }
                    }
                    match jobs.recv_timeout(INTERVAL) {
                        Ok(next) => job = next,
                        Err(mpsc::RecvTimeoutError::Timeout) => (),
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    }
                }
            })?;
        let mut monitor = Self {
            requests,
            readings,
            generation: 0,
        };
        monitor.measure(Page::load());
        Ok(monitor)
    }

    pub fn measure(&mut self, page: Page) {
        self.generation += 1;
        let _ = self.requests.send((self.generation, page));
    }

    pub fn latest(&self) -> Option<String> {
        // Discard readings started before a cache refresh.
        self.readings
            .try_iter()
            .filter(|(id, _)| *id == self.generation)
            .map(|(_, data)| data)
            .last()
    }
}

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
impl Page {
    pub fn load() -> Self {
        let system = known(&FOLDERID_LocalAppData).join(r"Microsoft\Windows\Explorer");
        Self { system }
    }
    pub fn run(&self, window: windows_sys::Win32::Foundation::HWND, tool: Tool, mode: Mode) {
        let hwnd = HWND(window);
        if let Err(e) = self.perform(hwnd, tool, mode) {
            dialog::error(window, mode, "缓存操作失败", e.to_string());
        }
    }
    fn perform(&self, hwnd: HWND, tool: Tool, mode: Mode) -> Result<()> {
        use Tool::*;
        match tool {
            OpenSystem => {
                let dir = &self.system;
                if !dir.is_absolute() || !dir.is_dir() {
                    return Err("找不到缓存目录".into());
                }
                let root = std::env::var_os("SystemRoot").ok_or("找不到 Windows 目录")?;
                Command::new(PathBuf::from(root).join("explorer.exe"))
                    .arg(dir)
                    .spawn()?;
            }
            ClearSystem => {
                if dialog::confirm(
                    hwnd.0,
                    mode,
                    Kind::Clear,
                    "清除 Windows 缩略图缓存？",
                    "资源管理器和其他应用会在下次浏览时重新生成缩略图，加载可能暂时变慢。原始文件不受影响。",
                ) {
                    unsafe { windows_cache(&self.system, true) }
                        .map_err(|e| format!("{e}\n请使用 Windows 磁盘清理，仅勾选“缩略图”。"))?;
                }
            }
        }
        Ok(())
    }
}

#[implement(IEmptyVolumeCacheCallBack)]
struct Progress;
impl IEmptyVolumeCacheCallBack_Impl for Progress_Impl {
    fn ScanProgress(&self, _: u64, _: u32, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn PurgeProgress(&self, _: u64, _: u64, _: u32, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }
}
// Only the Windows Thumbnail Cache cleanup handler may purge the shared DB.
// Never unlink live databases or restart Explorer.
unsafe fn windows_cache(path: &Path, purge: bool) -> Result<()> {
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return Err("无法识别系统缓存卷".into());
    };
    let Prefix::Disk(letter) = prefix.kind() else {
        return Err("系统缓存不在本地磁盘".into());
    };
    let volume = HSTRING::from(format!("{}:\\", letter as char));
    let key = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\VolumeCaches\Thumbnail Cache",
    )?;
    if !key
        .get_value::<String, _>("")?
        .eq_ignore_ascii_case("{889900c3-59f3-4c2f-ae21-a409ea01e605}")
    {
        return Err("无法识别系统缩略图清理组件".into());
    }
    let cleaner: IEmptyVolumeCache = CoCreateInstance(
        &GUID::from_u128(0x889900c3_59f3_4c2f_ae21_a409ea01e605),
        None,
        CLSCTX_INPROC_SERVER,
    )?;
    let (mut name, mut desc) = (PWSTR::null(), PWSTR::null());
    let mut flags = EMPTY_VOLUME_CACHE_FLAGS(0);
    let init = cleaner.Initialize(
        HKEY(key.raw_handle() as _),
        &volume,
        &mut name,
        &mut desc,
        &mut flags,
    );
    for p in [name, desc] {
        CoTaskMemFree(Some(p.0.cast()));
    }
    init?;
    let cb: IEmptyVolumeCacheCallBack = Progress.into();
    let mut bytes = 0;
    let result = cleaner.GetSpaceUsed(&mut bytes, &cb).and_then(|_| {
        if purge {
            cleaner.Purge(u64::MAX, &cb)
        } else {
            Ok(())
        }
    });
    let _ = cleaner.Deactivate();
    result?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn counts_only_windows_thumbnail_databases() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        for name in [
            "thumbcache_96.db",
            "ThumbCache_256.DB",
            "iconcache_96.db",
            "thumbcache_96.db.bak",
            "other.db",
        ] {
            fs::write(dir.path().join(name), [0; 512])?;
        }
        fs::create_dir(dir.path().join("thumbcache_dir.db"))?;
        assert_eq!(shared_size(dir.path())?, 1024);
        assert_eq!(size(Some(1024)), "1.0 KB");
        assert_eq!(size(Some(0)), "0 B");
        assert_eq!(size(None), "不可用");
        assert!(shared_size(Path::new("relative")).is_err());
        Ok(())
    }

    #[test]
    fn delayed_measurement_cannot_replace_refreshed_usage() {
        let (requests, _jobs) = mpsc::channel();
        let (samples, readings) = mpsc::channel();
        let monitor = Monitor {
            requests,
            readings,
            generation: 2,
        };
        samples.send((2, size(Some(12)))).unwrap();
        samples.send((1, size(Some(99)))).unwrap();
        assert_eq!(monitor.latest().unwrap(), "12 B");
        assert!(monitor.latest().is_none());
    }

    #[test]
    #[ignore = "requires the Windows Thumbnail Cache disk cleanup handler"]
    fn scan_only() -> Result<()> {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
            let result = windows_cache(&Page::load().system, false);
            CoUninitialize();
            result
        }
    }
}

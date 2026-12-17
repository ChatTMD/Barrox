use crate::{
    cache,
    dialog::{self, Kind},
    theme::Mode,
};
use std::{
    collections::HashMap,
    ffi::OsString,
    fs,
    io::{self, Write},
    os::windows::{ffi::OsStringExt, fs::MetadataExt},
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
use winreg::{enums::*, transaction::Transaction, RegKey};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Toggle,
    Pick,
    Reset,
    Open,
    Clear,
    OpenSystem,
    ClearSystem,
    Back,
}

#[derive(Clone)]
pub struct Page {
    pub dir: PathBuf,
    pub system: PathBuf,
    pub enabled: bool,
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
fn default_dir() -> PathBuf {
    known(&FOLDERID_LocalAppDataLow).join(cache::FOLDER)
}

fn dedicated(parent: PathBuf) -> PathBuf {
    if parent.file_name().is_some_and(|n| n == cache::FOLDER) {
        parent
    } else {
        parent.join(cache::FOLDER)
    }
}
fn prepare(dir: &Path) -> io::Result<()> {
    if !dir.is_absolute()
        || !matches!(dir.components().next(),Some(Component::Prefix(p)) if matches!(p.kind(),Prefix::Disk(_)))
        || dir.file_name().is_none_or(|n| n != cache::FOLDER)
    {
        return Err(io::Error::other("请选择本机磁盘上的文件夹"));
    }
    match fs::create_dir(dir) {
        Ok(()) => fs::File::create_new(dir.join(".barrox"))?.write_all(cache::OWNER)?,
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => (),
        Err(e) => return Err(e),
    }
    if !cache::valid(dir) {
        return Err(io::Error::other(
            "同名目录不属于 Barrox 或不可访问，请选择其他目录",
        ));
    }
    let probe = dir.join(format!(".probe-{}", std::process::id()));
    fs::File::create_new(&probe)?.write_all(b"test")?;
    fs::remove_file(probe)
}
fn save(dir: &Path, enabled: bool) -> io::Result<()> {
    if enabled {
        prepare(dir)?;
    }
    let tx = Transaction::new()?;
    let (k, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey_transacted(cache::KEY, &tx)?;
    write_config(&k, dir, enabled)?;
    tx.commit()
}
fn write_config(k: &RegKey, dir: &Path, enabled: bool) -> io::Result<()> {
    k.set_value("Directory", &dir.as_os_str())?;
    k.set_value("Enabled", &(enabled as u32))
}
fn visit_local(
    dir: &Path,
    mut visit: impl FnMut(fs::DirEntry) -> io::Result<()>,
) -> io::Result<()> {
    if !dir.try_exists()? {
        return Ok(());
    }
    if !cache::valid(dir) {
        return Err(io::Error::other("无法验证 Barrox 缓存目录"));
    }
    for entry in fs::read_dir(dir)? {
        visit(entry?)?;
    }
    Ok(())
}

// Reuse signatures only for display. Deletion always verifies the actual file.
#[derive(Default)]
struct LocalUsage {
    verified: HashMap<PathBuf, (u64, u64, u64)>,
}
impl LocalUsage {
    fn bytes(&mut self, dir: &Path) -> io::Result<u64> {
        let mut current = HashMap::with_capacity(self.verified.len());
        let mut bytes = 0u64;
        visit_local(dir, |entry| {
            let path = entry.path();
            let meta = entry.metadata()?;
            if !meta.is_file() || meta.file_attributes() & 0x400 != 0 {
                return Ok(());
            }
            let stamp = (meta.creation_time(), meta.last_write_time(), meta.len());
            if self.verified.get(&path) == Some(&stamp) || cache::owned(&path) {
                bytes = bytes.saturating_add(meta.len());
                current.insert(path, stamp);
            }
            Ok(())
        })?;
        self.verified = current;
        Ok(bytes)
    }
}

fn clear_local(dir: &Path) -> io::Result<()> {
    visit_local(dir, |entry| {
        let path = entry.path();
        if cache::owned(&path) {
            fs::remove_file(path)?;
        }
        Ok(())
    })
}
fn shared_size(dir: &Path) -> io::Result<u64> {
    let mut bytes = 0;
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if name.starts_with("thumbcache") && name.ends_with(".db") && entry.file_type()?.is_file() {
            bytes += entry.metadata()?.len();
        }
    }
    Ok(bytes)
}
fn size(result: Option<u64>) -> String {
    match result {
        Some(0) => "0 B".into(),
        Some(n) if n < 1024 => format!("{n} B"),
        Some(n) if n < 1048576 => format!("{:.1} KB", n as f64 / 1024.),
        Some(n) if n < 1 << 30 => format!("{:.1} MB", n as f64 / 1048576.),
        Some(n) => format!("{:.1} GB", n as f64 / 1073741824.),
        None => "不可用".into(),
    }
}
#[derive(PartialEq, Eq)]
pub struct Usage {
    pub local: String,
    pub shared: String,
    pub total: String,
}

impl Default for Usage {
    fn default() -> Self {
        Self {
            local: "…".into(),
            shared: "…".into(),
            total: "…".into(),
        }
    }
}

impl Usage {
    pub fn new(local: Option<u64>, shared: Option<u64>) -> Self {
        // Sum bytes before rounding. Never report a partial measurement as the total.
        let total = match (local, shared) {
            (Some(a), Some(b)) => size(Some(a.saturating_add(b))),
            (Some(n), None) | (None, Some(n)) => format!("至少 {}", size(Some(n))),
            _ => size(None),
        };
        Self {
            local: size(local),
            shared: size(shared),
            total,
        }
    }
}

pub const USAGE_READY: u32 = WM_APP + 1;
const INTERVAL: Duration = Duration::from_secs(3);

// One serial worker for both pages. Only owned values cross threads;
// the posted window message just wakes the UI to read the channel.
pub struct Monitor {
    requests: Sender<(u64, Page)>,
    readings: Receiver<(u64, Usage)>,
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
                let mut local_usage = LocalUsage::default();
                loop {
                    if let Some(latest) = jobs.try_iter().last() {
                        job = latest;
                    }
                    let (id, page) = &job;
                    if unsafe { IsIconic(hwnd) } == 0 {
                        let usage = Usage::new(
                            local_usage.bytes(&page.dir).ok(),
                            shared_size(&page.system).ok(),
                        );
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

    pub fn latest(&self) -> Option<Usage> {
        // Discard readings started before a clear or directory change.
        self.readings
            .try_iter()
            .filter(|(id, _)| *id == self.generation)
            .map(|(_, data)| data)
            .last()
    }
}

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
unsafe fn pick(hwnd: HWND) -> windows::core::Result<Option<PathBuf>> {
    let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
    dialog.SetTitle(&HSTRING::from(
        "选择缓存位置，将使用专用子目录 barrox-thumbnails-v1",
    ))?;
    dialog.SetOptions(
        dialog.GetOptions()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST,
    )?;
    if let Err(e) = dialog.Show(Some(hwnd)) {
        if e.code().0 as u32 == 0x800704c7 {
            return Ok(None);
        }
        return Err(e);
    }
    Ok(Some(take_path(
        dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?,
    )))
}

impl Page {
    pub fn load() -> Self {
        let (dir, enabled) = cache::configured();
        let dir = dir.unwrap_or_else(default_dir);
        let system = known(&FOLDERID_LocalAppData).join(r"Microsoft\Windows\Explorer");
        Self {
            dir,
            system,
            enabled,
        }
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
            Pick | Reset => {
                let dir = if tool == Reset {
                    default_dir()
                } else {
                    let Some(parent) = (unsafe { pick(hwnd)? }) else {
                        return Ok(());
                    };
                    dedicated(parent)
                };
                if self.dir != dir && LocalUsage::default().bytes(&self.dir).unwrap_or(0) > 0
                    && !dialog::confirm(hwnd.0, mode, Kind::Change, "切换缓存目录？",
                        "新缓存将写入下方目录。原缓存会保留，如需释放空间，请先取消并清除原缓存。", Some(&dir)) {
                    return Ok(());
                }
                save(&dir, true)?;
            }
            Toggle => save(&self.dir, !self.enabled)?,
            Open | OpenSystem => {
                let dir = if tool == Open {
                    &self.dir
                } else {
                    &self.system
                };
                if tool == Open && !dir.try_exists()? {
                    prepare(dir)?;
                }
                if !dir.is_absolute() || !dir.is_dir() {
                    return Err("找不到缓存目录".into());
                }
                let root = std::env::var_os("SystemRoot").ok_or("找不到 Windows 目录")?;
                Command::new(PathBuf::from(root).join("explorer.exe"))
                    .arg(dir)
                    .spawn()?;
            }
            Clear => {
                if dialog::confirm(hwnd.0, mode, Kind::Clear, "清除 Barrox 缓存？",
                    "只清除下方目录中的 Barrox 缩略图。原图、视频、其他文件和 Windows 共享缓存都会保留。", Some(&self.dir)) {
                    clear_local(&self.dir)?;
                }
            }
            ClearSystem => {
                if dialog::confirm(hwnd.0, mode, Kind::Clear, "清除 Windows 共享缓存？",
                    "将清除当前用户的系统缩略图，影响资源管理器和其他应用。下次浏览时会重新生成，可能暂时变慢。原始文件和 Barrox 缓存会保留。", None) {
                    unsafe { windows_cache(&self.system, true) }
                        .map_err(|e| format!("{e}\n请使用 Windows 磁盘清理，仅勾选“缩略图”。"))?;
                }
            }
            Back => (),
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
    fn usage_adds_before_rounding_and_marks_missing_data() {
        let snapshot = Usage::new(Some(512), Some(512));
        assert_eq!(snapshot.local, "512 B");
        assert_eq!(snapshot.shared, "512 B");
        assert_eq!(snapshot.total, "1.0 KB");
        assert_eq!(Usage::new(Some(0), Some(0)).total, "0 B");
        assert_eq!(Usage::new(None, Some(5 << 20)).total, "至少 5.0 MB");
        assert_eq!(Usage::new(None, None).total, "不可用");
    }

    #[test]
    fn delayed_measurement_cannot_replace_newer_directory_usage() {
        let (requests, _jobs) = mpsc::channel();
        let (samples, readings) = mpsc::channel();
        let monitor = Monitor {
            requests,
            readings,
            generation: 2,
        };
        samples.send((2, Usage::new(Some(12), Some(0)))).unwrap();
        samples.send((1, Usage::new(Some(99), Some(0)))).unwrap();
        assert_eq!(monitor.latest().unwrap().total, "12 B");
        assert!(monitor.latest().is_none());
    }

    #[test]
    fn cache_settings_round_trip() -> io::Result<()> {
        let tx = Transaction::new()?;
        let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey_transacted(
            format!(r"Software\barrox\CacheTest-{}", std::process::id()),
            &tx,
        )?;
        let dir = dedicated(PathBuf::from(r"S:\测试 路径"));
        for enabled in [true, false] {
            write_config(&key, &dir, enabled)?;
            assert_eq!(cache::read_config(&key), (Some(dir.clone()), enabled));
        }
        tx.rollback()
    }
    #[test]
    fn clear_only_owned_slots() -> io::Result<()> {
        let root = std::env::temp_dir().join(format!("barrox-缓存-{}", std::process::id()));
        fs::create_dir(&root)?;
        let dir = dedicated(root.clone());
        assert_eq!(dir, dedicated(dir.clone()));
        fs::create_dir(&dir)?;
        assert!(prepare(&dir).is_err());
        assert!(clear_local(&dir).is_err());
        fs::remove_dir(&dir)?;
        prepare(&dir)?;
        let files = [
            ("thumb-002.brx", cache::MAGIC.as_slice()),
            ("thumb-003.brx", b"other"),
            ("thumb-512.brx", cache::MAGIC),
            ("photo.jpg", cache::MAGIC),
        ];
        for (name, data) in files {
            fs::write(dir.join(name), data)?;
        }
        let nested = dir.join("subdir");
        fs::create_dir(&nested)?;
        fs::write(nested.join("thumb-000.brx"), cache::MAGIC)?;
        let mut stats = LocalUsage::default();
        assert_eq!(stats.bytes(&dir)?, 8);
        assert_eq!(stats.bytes(&dir)?, 8);
        assert_eq!(stats.verified.len(), 1);
        clear_local(&dir)?;
        assert!(!dir.join(files[0].0).exists());
        assert_eq!(stats.bytes(&dir)?, 0);
        assert!(stats.verified.is_empty());
        assert!(cache::valid(&dir));
        for (name, data) in &files[1..] {
            assert_eq!(fs::read(dir.join(name))?, *data);
            fs::remove_file(dir.join(name))?;
        }
        fs::remove_file(nested.join("thumb-000.brx"))?;
        fs::remove_dir(nested)?;
        fs::remove_file(dir.join(".barrox"))?;
        fs::remove_dir(dir)?;
        fs::remove_dir(root)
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

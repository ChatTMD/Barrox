//! Invoke the real COM entry point without registering anything.
#[path = "../src/id.rs"]
mod id;
use std::{ffi::c_void, path::Path, time::Instant};
use windows::{
    core::*,
    Win32::{
        Graphics::Gdi::*,
        System::{Com::*, LibraryLoader::*},
        UI::Shell::{PropertiesSystem::*, *},
    },
};
type Factory = unsafe extern "system" fn(*const GUID, *const GUID, *mut *mut c_void) -> HRESULT;

unsafe fn probe(factory: &IClassFactory, path: &Path) -> Result<()> {
    let start = Instant::now();
    let init: IInitializeWithStream = factory.CreateInstance(None)?;
    let stream =
        SHCreateStreamOnFileEx(&HSTRING::from(path), STGM_SHARE_DENY_NONE.0, 0, false, None)?;
    init.Initialize(&stream, 0)?;
    let provider: IThumbnailProvider = init.cast()?;
    let mut bmp = HBITMAP::default();
    let mut alpha = WTSAT_UNKNOWN;
    provider.GetThumbnail(256, &mut bmp, &mut alpha)?;
    let elapsed = start.elapsed();
    let mut data = BITMAP::default();
    assert_ne!(
        GetObjectW(
            bmp.into(),
            size_of::<BITMAP>() as i32,
            Some((&raw mut data).cast())
        ),
        0
    );
    let (w, h) = (data.bmWidth, data.bmHeight);
    assert!(w.min(h) > 0 && w.max(h) <= 256 && data.bmBitsPixel == 32 && alpha == WTSAT_ARGB);
    let pixels = std::slice::from_raw_parts(data.bmBits.cast::<u32>(), (w * h) as usize);
    println!(
        "{} {w}x{h} {:08x} {:08x} {:.2}ms",
        path.display(),
        pixels[0],
        pixels[pixels.len() - 1],
        elapsed.as_secs_f64() * 1000.
    );
    DeleteObject(bmp.into()).ok()?;
    Ok(())
}
fn main() -> Result<()> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--shell")) {
            for file in std::env::args_os().skip(2) {
                let path = std::path::absolute(file).unwrap();
                let item: IShellItemImageFactory =
                    SHCreateItemFromParsingName(&HSTRING::from(path.as_path()), None)?;
                let bmp = item.GetImage(
                    windows::Win32::Foundation::SIZE { cx: 256, cy: 256 },
                    SIIGBF_THUMBNAILONLY,
                )?;
                let mut data = BITMAP::default();
                GetObjectW(
                    bmp.into(),
                    size_of::<BITMAP>() as i32,
                    Some((&raw mut data).cast()),
                );
                println!(
                    "Shell {} {}x{}",
                    path.display(),
                    data.bmWidth,
                    data.bmHeight
                );
                DeleteObject(bmp.into()).ok()?;
            }
            CoUninitialize();
            return Ok(());
        }
        let path = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("barrox_shell.dll");
        let dll = LoadLibraryW(&HSTRING::from(path.as_path()))?;
        let get: Factory =
            std::mem::transmute(GetProcAddress(dll, s!("DllGetClassObject")).unwrap());
        let mut raw = std::ptr::null_mut();
        get(&id::CLASS, &IClassFactory::IID, &mut raw).ok()?;
        let factory = IClassFactory::from_raw(raw);
        let mut failed = false;
        for file in std::env::args_os().skip(1) {
            if let Err(e) = probe(&factory, Path::new(&file)) {
                eprintln!("{file:?} {e}");
                failed = true;
            }
        }
        let can_unload: unsafe extern "system" fn() -> HRESULT =
            std::mem::transmute(GetProcAddress(dll, s!("DllCanUnloadNow")).unwrap());
        assert_eq!(can_unload(), windows::Win32::Foundation::S_FALSE);
        drop(factory);
        assert_eq!(can_unload(), windows::Win32::Foundation::S_OK);
        assert!(GetModuleHandleW(w!("barrox_media.dll")).is_err());
        windows::Win32::Foundation::FreeLibrary(dll)?;
        CoUninitialize();
        if failed {
            std::process::exit(1);
        }
    }
    Ok(())
}

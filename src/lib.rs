#![allow(non_snake_case)]
mod id;
mod pixels;
mod video_settings;
use std::{
    cell::OnceCell,
    ffi::c_void,
    ptr::null_mut,
    sync::atomic::{AtomicUsize, Ordering::SeqCst},
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::Com::*,
        UI::Shell::{PropertiesSystem::*, *},
    },
};

static LIVE: AtomicUsize = AtomicUsize::new(0);
struct Lease;
impl Lease {
    fn new() -> Self {
        LIVE.fetch_add(1, SeqCst);
        Self
    }
}
impl Drop for Lease {
    fn drop(&mut self) {
        LIVE.fetch_sub(1, SeqCst);
    }
}

#[implement(IInitializeWithStream, IThumbnailProvider)]
struct Provider {
    stream: OnceCell<IStream>,
    _lease: Lease,
}
impl IInitializeWithStream_Impl for Provider_Impl {
    fn Initialize(&self, stream: Ref<IStream>, _: u32) -> Result<()> {
        self.stream
            .set(stream.ok()?.clone())
            .map_err(|_| HRESULT(0x800704dfu32 as i32).into())
    }
}
impl IThumbnailProvider_Impl for Provider_Impl {
    fn GetThumbnail(&self, cx: u32, bmp: *mut HBITMAP, alpha: *mut WTS_ALPHATYPE) -> Result<()> {
        if bmp.is_null() || alpha.is_null() {
            return Err(E_POINTER.into());
        }
        unsafe {
            *bmp = HBITMAP::default();
            *alpha = WTSAT_UNKNOWN;
        }
        if cx == 0 {
            return Err(E_INVALIDARG.into());
        }
        let stream = self.stream.get().ok_or(E_UNEXPECTED)?;
        let p = pixels::decode(stream, cx.min(2048), video_settings::frame_percent())?;
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: p.w as i32,
                biHeight: -(p.h as i32),
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            let mut bits = null_mut();
            let handle = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
            std::ptr::copy_nonoverlapping(p.bytes.as_ptr(), bits.cast(), p.bytes.len());
            *bmp = handle;
            *alpha = WTSAT_ARGB;
        }
        Ok(())
    }
}

#[implement(IClassFactory)]
struct Factory {
    _lease: Lease,
}
impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(
        &self,
        outer: Ref<IUnknown>,
        iid: *const GUID,
        out: *mut *mut c_void,
    ) -> Result<()> {
        if out.is_null() || iid.is_null() {
            return Err(E_POINTER.into());
        }
        unsafe { *out = null_mut() }
        if !outer.is_null() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        let p: IThumbnailProvider = Provider {
            stream: OnceCell::new(),
            _lease: Lease::new(),
        }
        .into();
        unsafe { p.query(iid, out).ok() }
    }
    fn LockServer(&self, lock: BOOL) -> Result<()> {
        if lock.as_bool() {
            LIVE.fetch_add(1, SeqCst);
        } else {
            LIVE.fetch_sub(1, SeqCst);
        }
        Ok(())
    }
}
#[no_mangle]
unsafe extern "system" fn DllGetClassObject(
    clsid: *const GUID,
    iid: *const GUID,
    out: *mut *mut c_void,
) -> HRESULT {
    if clsid.is_null() || iid.is_null() || out.is_null() {
        return E_POINTER;
    }
    *out = null_mut();
    if *clsid != id::CLASS {
        return CLASS_E_CLASSNOTAVAILABLE;
    }
    let f: IClassFactory = Factory {
        _lease: Lease::new(),
    }
    .into();
    f.query(iid, out)
}
#[no_mangle]
extern "system" fn DllCanUnloadNow() -> HRESULT {
    if LIVE.load(SeqCst) == 0 {
        pixels::release_media();
        S_OK
    } else {
        S_FALSE
    }
}

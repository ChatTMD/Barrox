//! Synchronous HTTPS on the updater thread. Use Windows' trust store and proxy settings.
use std::{
    ffi::c_void,
    io,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::{w, Win32::Networking::WinHttp::*};

struct Handle(*mut c_void);

impl Handle {
    fn new(raw: *mut c_void) -> io::Result<Self> {
        if raw.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(raw))
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn check(ok: i32) -> io::Result<()> {
    if ok == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

pub(super) fn get(
    host: &str,
    path: &str,
    limit: usize,
    mut progress: impl FnMut(usize),
) -> io::Result<Vec<u8>> {
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<_>>();
    let start = Instant::now();
    unsafe {
        let session = Handle::new(WinHttpOpen(
            w!("Barrox"),
            WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
            null(),
            null(),
            0,
        ))?;
        check(WinHttpSetTimeouts(session.0, 8000, 10000, 10000, 20000))?;
        let site = Handle::new(WinHttpConnect(session.0, wide(host).as_ptr(), 443, 0))?;
        let request = Handle::new(WinHttpOpenRequest(
            site.0,
            w!("GET"),
            wide(path).as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        check(WinHttpSendRequest(request.0, null(), 0, null(), 0, 0, 0))?;
        check(WinHttpReceiveResponse(request.0, null_mut()))?;
        let mut status = 0u32;
        let mut size = 4;
        check(WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&raw mut status).cast(),
            &mut size,
            null_mut(),
        ))?;
        if status != 200 {
            if matches!(status, 403 | 429) {
                return Err(io::Error::other(format!(
                    "GitHub 暂时限制访问（HTTP {status}），请稍后重试"
                )));
            }
            return Err(io::Error::other(format!(
                "GitHub 返回 HTTP {status}，请稍后重试"
            )));
        }
        let mut bytes = Vec::new();
        let mut buffer = [0u8; 32768];
        loop {
            if start.elapsed() > Duration::from_secs(300) {
                return Err(io::Error::other("连接超时，请稍后重试"));
            }
            let mut count = 0;
            check(WinHttpReadData(
                request.0,
                buffer.as_mut_ptr().cast(),
                buffer.len() as u32,
                &mut count,
            ))?;
            if count == 0 {
                return Ok(bytes);
            }
            if bytes.len() + count as usize > limit {
                return Err(io::Error::other("下载内容超出预期大小"));
            }
            bytes.extend_from_slice(&buffer[..count as usize]);
            progress(bytes.len());
        }
    }
}

use std::{
    ffi::c_void,
    ptr::null,
    sync::{Arc, Mutex},
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::Imaging::*,
        System::{
            Com::{StructuredStorage::*, *},
            LibraryLoader::*,
        },
    },
};

pub struct Pixels {
    pub w: u32,
    pub h: u32,
    pub bytes: Vec<u8>,
}
fn fit(w: u32, h: u32, limit: u32) -> (u32, u32) {
    let m = w.max(h) as u64;
    let scale = |n: u32| ((n as u64 * m.min(limit as u64) + m / 2) / m).max(1) as u32;
    (scale(w), scale(h))
}

impl Pixels {
    fn orient(self, exif: u32) -> Self {
        if !(2..=8).contains(&exif) {
            return self;
        }
        let (w, h) = (self.w, self.h);
        let (nw, nh) = if exif >= 5 { (h, w) } else { (w, h) };
        let mut bytes = vec![0; self.bytes.len()];
        for y in 0..h {
            for x in 0..w {
                let (a, b) = (w - 1 - x, h - 1 - y);
                let (u, v) = match exif {
                    2 => (a, y),
                    3 => (a, b),
                    4 => (x, b),
                    5 => (y, x),
                    6 => (b, x),
                    7 => (b, a),
                    _ => (y, a),
                };
                let i = ((y * w + x) * 4) as usize;
                let j = ((v * nw + u) * 4) as usize;
                bytes[j..j + 4].copy_from_slice(&self.bytes[i..i + 4]);
            }
        }
        Self {
            w: nw,
            h: nh,
            bytes,
        }
    }
}

unsafe fn orientation(frame: &IWICBitmapFrameDecode) -> u32 {
    if let Ok(q) = frame.GetMetadataQueryReader() {
        for name in [w!("/app1/ifd/{ushort=274}"), w!("/ifd/{ushort=274}")] {
            let mut value = PROPVARIANT::default();
            if q.GetMetadataByName(name, &mut value).is_ok() {
                let n = PropVariantToUInt32(&value).unwrap_or(1);
                let _ = PropVariantClear(&mut value);
                return n;
            }
        }
    }
    1
}
unsafe fn wic(stream: &IStream, limit: u32) -> Result<Pixels> {
    let factory: IWICImagingFactory =
        CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
    let decoder =
        factory.CreateDecoderFromStream(stream, null(), WICDecodeMetadataCacheOnDemand)?;
    let frame = decoder.GetFrame(0)?;
    let exif = orientation(&frame);
    let mut src: IWICBitmapSource = frame.cast()?;
    let (mut w, mut h) = (0, 0);
    src.GetSize(&mut w, &mut h)?;
    if w == 0 || h == 0 {
        return Err(E_FAIL.into());
    }
    if let Ok(thumb) = frame.GetThumbnail().or_else(|_| decoder.GetThumbnail()) {
        let (mut x, mut y) = (0, 0);
        if thumb.GetSize(&mut x, &mut y).is_ok()
            && x.min(y) > 0
            && x.max(y) >= limit
            && ((x as f64 / y as f64) / (w as f64 / h as f64) - 1.).abs() < 0.03
        {
            src = thumb;
            w = x;
            h = y;
        }
    }
    if w as u64 * h as u64 > 120_000_000 {
        return Err(E_FAIL.into());
    }
    let (tw, th) = fit(w, h, limit);
    if (tw, th) != (w, h) {
        let scale = factory.CreateBitmapScaler()?;
        scale.Initialize(&src, tw, th, WICBitmapInterpolationModeFant)?;
        src = scale.cast()?;
    }
    let converted = WICConvertBitmapSource(&GUID_WICPixelFormat32bppPBGRA, &src)?;
    let mut bytes = vec![0; (tw * th * 4) as usize];
    converted.CopyPixels(null(), tw * 4, &mut bytes)?;
    Ok(Pixels {
        w: tw,
        h: th,
        bytes,
    }
    .orient(exif))
}

type Read = unsafe extern "C" fn(*const IStream, *mut c_void, i32) -> i32;
type Seek = unsafe extern "C" fn(*const IStream, i64, i32) -> i64;
type Render = unsafe extern "C" fn(*const IStream, Read, Seek, i32, *mut u8, *mut u32, i32) -> i32;
unsafe extern "C" fn read(s: *const IStream, buf: *mut c_void, n: i32) -> i32 {
    let mut got = 0;
    if n > 0 && (*s).Read(buf, n as u32, Some(&mut got)).is_ok() {
        got as i32
    } else {
        -1
    }
}
unsafe extern "C" fn seek(s: *const IStream, offset: i64, origin: i32) -> i64 {
    if origin == 0x10000 {
        let mut st = STATSTG::default();
        return if (*s).Stat(&mut st, STATFLAG_NONAME).is_ok() {
            st.cbSize as i64
        } else {
            -1
        };
    }
    let mut pos = 0;
    if (0..=2).contains(&origin)
        && (*s)
            .Seek(offset, STREAM_SEEK(origin as u32), Some(&mut pos))
            .is_ok()
    {
        pos as i64
    } else {
        -1
    }
}
// Resolve relative to our own DLL, never the Explorer working directory.
struct Bridge {
    module: usize,
    render: Render,
}
impl Drop for Bridge {
    fn drop(&mut self) {
        unsafe {
            let _ = FreeLibrary(HMODULE(self.module as _));
        }
    }
}
static MEDIA: Mutex<Option<Arc<Bridge>>> = Mutex::new(None);
pub fn release_media() {
    // Do not call FreeLibrary in DllMain. A provider in flight retains its own Arc.
    let previous = MEDIA.lock().unwrap_or_else(|e| e.into_inner()).take();
    drop(previous);
}
unsafe fn load() -> Result<Bridge> {
    let mut module = HMODULE::default();
    GetModuleHandleExW(
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
        PCWSTR(load as *const () as *const u16),
        &mut module,
    )?;
    let mut path = vec![0u16; 32768];
    let n = GetModuleFileNameW(Some(module), &mut path) as usize;
    let end = path[..n].iter().rposition(|&c| c == 92).ok_or(E_FAIL)?;
    path.truncate(end + 1);
    path.extend("barrox_media.dll".encode_utf16().chain([0]));
    let dll = LoadLibraryExW(
        PCWSTR(path.as_ptr()),
        None,
        LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
    )?;
    let Some(address) = GetProcAddress(dll, s!("render_at")) else {
        let _ = FreeLibrary(dll);
        return Err(E_FAIL.into());
    };
    let render = std::mem::transmute::<unsafe extern "system" fn() -> isize, Render>(address);
    Ok(Bridge {
        module: dll.0 as usize,
        render,
    })
}
unsafe fn svg(s: &IStream, limit: u32) -> Result<Pixels> {
    use resvg::{tiny_skia, usvg};
    let mut stat = STATSTG::default();
    s.Stat(&mut stat, STATFLAG_NONAME)?;
    if stat.cbSize > 4 * 1024 * 1024 {
        return Err(E_FAIL.into());
    }
    let mut data = vec![0; stat.cbSize as usize];
    s.Seek(0, STREAM_SEEK_SET, None)?;
    let mut got = 0;
    s.Read(data.as_mut_ptr().cast(), data.len() as u32, Some(&mut got))
        .ok()?;
    let mut options = usvg::Options::default();
    options.image_href_resolver.resolve_string = Box::new(|_, _| None);
    let tree = usvg::Tree::from_data(&data[..got as usize], &options).map_err(|_| E_FAIL)?;
    let size = tree.size();
    let scale = limit as f32 / size.width().max(size.height());
    let (w, h) = (
        (size.width() * scale).round() as u32,
        (size.height() * scale).round() as u32,
    );
    if w > limit || h > limit {
        return Err(E_FAIL.into());
    }
    let mut pix = tiny_skia::Pixmap::new(w.max(1), h.max(1)).ok_or(E_FAIL)?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pix.as_mut(),
    );
    let mut bytes = pix.take();
    for pixel in bytes.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2)
    }
    Ok(Pixels {
        w: w.max(1),
        h: h.max(1),
        bytes,
    })
}
// Some camera formats ship a standalone JPEG before their sensor data.
// Keep the scan bounded, even if the stream is malformed or on remote storage.
unsafe fn preview(s: &IStream, limit: u32) -> Result<Pixels> {
    use windows::Win32::UI::Shell::SHCreateMemStream;
    let mut stat = STATSTG::default();
    s.Stat(&mut stat, STATFLAG_NONAME)?;
    let mut bytes = vec![0u8; stat.cbSize.min(8 * 1024 * 1024) as usize];
    s.Seek(0, STREAM_SEEK_SET, None)?;
    let mut got = 0;
    s.Read(
        bytes.as_mut_ptr().cast(),
        bytes.len() as u32,
        Some(&mut got),
    )
    .ok()?;
    bytes.truncate(got as usize);
    let mut best = None;
    for (offset, _) in bytes
        .windows(3)
        .enumerate()
        .filter(|(_, sig)| *sig == [255, 216, 255])
        .take(5)
    {
        if let Some(stream) = SHCreateMemStream(Some(&bytes[offset..])) {
            if let Ok(p) = wic(&stream, limit) {
                if p.w.max(p.h) >= limit {
                    return Ok(p);
                }
                if best
                    .as_ref()
                    .is_none_or(|old: &Pixels| old.w * old.h < p.w * p.h)
                {
                    best = Some(p);
                }
            }
        }
    }
    best.ok_or(E_FAIL.into())
}
// Decode one JPEG XL frame, reducing rows directly to the requested size.
unsafe fn jpeg_xl(s: &IStream, limit: u32) -> Result<Pixels> {
    use jxl_oxide::{AllocTracker, JxlImage};
    let mut stat = STATSTG::default();
    s.Stat(&mut stat, STATFLAG_NONAME)?;
    if stat.cbSize > 64 * 1024 * 1024 {
        return Err(E_FAIL.into());
    }
    let mut data = vec![0; stat.cbSize as usize];
    s.Seek(0, STREAM_SEEK_SET, None)?;
    let mut got = 0;
    s.Read(data.as_mut_ptr().cast(), data.len() as u32, Some(&mut got))
        .ok()?;
    let image = JxlImage::builder()
        .alloc_tracker(AllocTracker::with_limit(384 * 1024 * 1024))
        .read(&data[..got as usize])
        .map_err(|_| E_FAIL)?;
    if image.width() as u64 * image.height() as u64 > 50_000_000 {
        return Err(E_FAIL.into());
    }
    let frame = image.render_frame(0).map_err(|_| E_FAIL)?;
    let mut source = frame.stream();
    let (sw, sh, channels) = (source.width(), source.height(), source.channels() as usize);
    if sw.min(sh) == 0 || sw.max(sh) > 100_000 || !(1..=4).contains(&channels) {
        return Err(E_FAIL.into());
    }
    let (w, h) = fit(sw, sh, limit);
    let mut bytes = Vec::with_capacity((w * h * 4) as usize);
    let mut row = vec![0u8; sw as usize * channels];
    let mut area = vec![[0u64; 5]; w as usize];
    let mut y = 0;
    for out_y in 1..=h {
        area.fill([0; 5]);
        while y < out_y * sh / h {
            if source.write_to_buffer(&mut row) != row.len() {
                return Err(E_FAIL.into());
            }
            for (x, pixel) in row.chunks_exact(channels).enumerate() {
                let [r, g, b, a] = match pixel {
                    [l] => [*l, *l, *l, 255],
                    [l, a] => [*l, *l, *l, *a],
                    [r, g, b] => [*r, *g, *b, 255],
                    [r, g, b, a] => [*r, *g, *b, *a],
                    _ => return Err(E_FAIL.into()),
                };
                let sum = &mut area[x * w as usize / sw as usize];
                for (i, v) in [b, g, r, 255].into_iter().enumerate() {
                    sum[i] += v as u64 * a as u64;
                }
                sum[4] += 255;
            }
            y += 1;
        }
        for sum in &area {
            for v in &sum[..4] {
                bytes.push(((v + sum[4] / 2) / sum[4]) as u8);
            }
        }
    }
    Ok(Pixels { w, h, bytes })
}
pub fn decode(s: &IStream, limit: u32, percent: u8) -> Result<Pixels> {
    unsafe {
        s.Seek(0, STREAM_SEEK_SET, None)?;
        let mut head = [0u8; 64];
        let mut got = 0;
        s.Read(head.as_mut_ptr().cast(), 64, Some(&mut got)).ok()?;
        let head = &head[..got as usize];
        if head.starts_with(&[0xff, 0x0a])
            || head.starts_with(&[0, 0, 0, 12, 74, 88, 76, 32, 13, 10, 135, 10])
        {
            return jpeg_xl(s, limit);
        }
        let movie = head
            .get(4..8)
            .is_some_and(|b| matches!(b, b"ftyp" | b"moov" | b"mdat" | b"wide"));
        let xml = head.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(head);
        if xml.iter().find(|c| !c.is_ascii_whitespace()) == Some(&b'<') {
            return svg(s, limit);
        }
        if movie {
            if let Ok(p) = media(s, limit, percent) {
                return Ok(p);
            }
        }
        s.Seek(0, STREAM_SEEK_SET, None)?;
        let bitmap = wic(s, limit);
        if bitmap.is_err()
            && (head.starts_with(b"II")
                || head.starts_with(b"MM")
                || head.starts_with(b"FUJIFILMCCD-RAW")
                || head.starts_with(b"FOVb")
                || head.get(8..12) == Some(b"crx "))
        {
            if let Ok(img) = preview(s, limit) {
                return Ok(img);
            }
        }
        if bitmap.is_ok() || movie {
            return bitmap;
        }
        media(s, limit, percent)
    }
}
fn media(s: &IStream, limit: u32, percent: u8) -> Result<Pixels> {
    unsafe {
        s.Seek(0, STREAM_SEEK_SET, None)?;
        let bridge = {
            let mut cached = MEDIA.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(library) = cached.as_ref() {
                library.clone()
            } else {
                let library = Arc::new(load()?);
                *cached = Some(library.clone());
                library
            }
        };
        let render = bridge.render;
        let mut bytes = vec![0; (limit * limit * 4) as usize];
        let mut dims = [0; 3];
        if render(
            s,
            read,
            seek,
            limit as i32,
            bytes.as_mut_ptr(),
            dims.as_mut_ptr(),
            i32::from(percent),
        ) == 0
        {
            return Err(E_FAIL.into());
        }
        let [w, h, turn] = dims;
        if w.min(h) == 0 || w.max(h) > limit || turn > 3 {
            return Err(E_FAIL.into());
        }
        bytes.truncate((w * h * 4) as usize);
        for p in bytes.as_chunks_mut::<4>().0 {
            let a = p[3] as u16;
            if a < 255 {
                for c in &mut p[..3] {
                    *c = ((*c as u16 * a + 127) / 255) as u8;
                }
            }
        }
        Ok(Pixels { w, h, bytes }.orient([1, 6, 3, 8][turn as usize]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounds() {
        assert_eq!(fit(9, 16, 8), (5, 8));
        assert_eq!(fit(1, 9000, 32), (1, 32));
        assert_eq!(fit(7, 3, 40), (7, 3));
    }
    #[test]
    fn portrait() {
        let p = Pixels {
            w: 2,
            h: 1,
            bytes: vec![1, 2, 3, 4, 5, 6, 7, 8],
        }
        .orient(6);
        assert_eq!((p.w, p.h), (1, 2));
        assert_eq!(p.orient(8).bytes, [1, 2, 3, 4, 5, 6, 7, 8]);
    }
}

use crate::{
    cache,
    pixels::{self, Pixels},
};
use flate2::{write::ZlibEncoder, Compression, Decompress, FlushDecompress, Status};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};
use windows::{core::Result, Win32::System::Com::*};

// Seekable shell streams need not expose a filename. Bound the cost for long
// videos by sampling the beginning, middle and end instead of reading the movie.
unsafe fn fingerprint(stream: &IStream, limit: u32, percent: u8) -> Option<[u8; 32]> {
    let mut stat = STATSTG::default();
    stream.Stat(&mut stat, STATFLAG_NONAME).ok()?;
    let size = stat.cbSize;
    if size == 0 || size > i64::MAX as u64 {
        return None;
    }
    let mut hash = Sha256::new();
    hash.update(cache::MAGIC);
    if percent != 0 {
        hash.update([percent]);
    }
    hash.update(limit.to_le_bytes());
    hash.update(size.to_le_bytes());
    hash.update(stat.mtime.dwLowDateTime.to_le_bytes());
    hash.update(stat.mtime.dwHighDateTime.to_le_bytes());
    let mut buf = [0u8; 16384];
    let n = size.min(buf.len() as u64);
    for pos in [0, (size - n) / 2, size - n] {
        stream.Seek(pos as i64, STREAM_SEEK_SET, None).ok()?;
        let mut got = 0;
        stream
            .Read(buf.as_mut_ptr().cast(), n as u32, Some(&mut got))
            .ok()
            .ok()?;
        if got != n as u32 {
            return None;
        }
        hash.update(&buf[..got as usize]);
        if size == n {
            break;
        }
    }
    Some(hash.finalize().into())
}
fn slot(dir: &Path, key: &[u8; 32]) -> PathBuf {
    let n = u16::from_le_bytes([key[0], key[1]]) % cache::SLOTS;
    dir.join(format!("thumb-{n:03}.brx"))
}
fn read(file: &Path, key: &[u8; 32], limit: u32) -> Option<Pixels> {
    // This header also verifies the ownership signature. Avoid opening the slot twice.
    let (mut reader, size) = cache::open_slot(file)?;
    let mut header = [0u8; 48];
    if size <= header.len() as u64 || size > 1052672 {
        return None;
    }
    reader.read_exact(&mut header).ok()?;
    if &header[..8] != cache::MAGIC || &header[8..40] != key {
        return None;
    }
    let w = u32::from_le_bytes(header[40..44].try_into().ok()?);
    let h = u32::from_le_bytes(header[44..48].try_into().ok()?);
    if w.min(h) == 0 || w.max(h) > limit.min(512) {
        return None;
    }
    let len = (w * h * 4) as usize;
    let mut compressed = vec![0; size as usize - header.len()];
    reader.read_exact(&mut compressed).ok()?;
    let mut bytes = vec![0; len];
    let mut decoder = Decompress::new(true);
    let status = decoder
        .decompress(&compressed, &mut bytes, FlushDecompress::Finish)
        .ok()?;
    (status == Status::StreamEnd && decoder.total_out() == len as u64).then_some(Pixels {
        w,
        h,
        bytes,
    })
}
fn write(file: &Path, key: &[u8; 32], p: &Pixels) -> io::Result<()> {
    // Assemble the complete record before publishing the slot with one write.
    let mut record = Vec::with_capacity(48 + p.bytes.len() / 4);
    record.extend_from_slice(cache::MAGIC);
    record.extend_from_slice(key);
    record.extend_from_slice(&p.w.to_le_bytes());
    record.extend_from_slice(&p.h.to_le_bytes());
    let mut enc = ZlibEncoder::new(record, Compression::fast());
    enc.write_all(&p.bytes)?;
    let record = enc.finish()?;
    // Never truncate, follow or replace a foreign file in a hash slot.
    if cache::owned(file) {
        fs::remove_file(file)?;
    }
    File::create_new(file)?.write_all(&record)
}
pub fn decode(stream: &IStream, limit: u32) -> Result<Pixels> {
    let percent = cache::frame_percent();
    let decode = |s: &IStream, size| pixels::decode(s, size, percent);
    if limit > 512 {
        return decode(stream, limit);
    }
    let (dir, enabled) = cache::configured();
    let Some(dir) = dir.filter(|d| enabled && cache::valid(d)) else {
        return decode(stream, limit);
    };
    cached(stream, limit, percent, &dir, decode)
}
fn cached(
    stream: &IStream,
    limit: u32,
    percent: u8,
    dir: &Path,
    decode: impl FnOnce(&IStream, u32) -> Result<Pixels>,
) -> Result<Pixels> {
    let Some(key) = (unsafe { fingerprint(stream, limit, percent) }) else {
        return decode(stream, limit);
    };
    let file = slot(dir, &key);
    if let Some(p) = read(&file, &key, limit) {
        return Ok(p);
    }
    let pixels = decode(stream, limit)?;
    let _ = write(&file, &key, &pixels);
    Ok(pixels)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::Shell::SHCreateMemStream;
    #[test]
    fn complete_zlib_stream_and_exact_pixel_count_are_required() {
        let dir = tempfile::tempdir().unwrap();
        let key = [7; 32];
        let file = slot(dir.path(), &key);
        let mut pixels = Pixels {
            w: 512,
            h: 512,
            bytes: vec![17; 512 * 512 * 4],
        };
        write(&file, &key, &pixels).unwrap();
        assert_eq!(read(&file, &key, 512).unwrap().bytes, pixels.bytes);
        let mut data = fs::read(&file).unwrap();
        data.pop();
        fs::write(&file, data).unwrap();
        assert!(read(&file, &key, 512).is_none());
        pixels.h = 511;
        write(&file, &key, &pixels).unwrap();
        assert!(read(&file, &key, 512).is_none());
        pixels.h = 512;
        pixels.bytes.pop();
        write(&file, &key, &pixels).unwrap();
        assert!(read(&file, &key, 512).is_none());
    }

    #[test]
    fn hit_invalidation_and_fallback() {
        let folder = std::env::temp_dir().join(format!("barrox-probe-{}", std::process::id()));
        fs::create_dir(&folder).unwrap();
        let stream = unsafe { SHCreateMemStream(Some(b"version-A")).unwrap() };
        let key = unsafe { fingerprint(&stream, 128, 0).unwrap() };
        assert_ne!(key, unsafe { fingerprint(&stream, 128, 50).unwrap() });
        let file = slot(&folder, &key);
        let generate = |_: &IStream, _| {
            Ok(Pixels {
                w: 1,
                h: 1,
                bytes: vec![1, 2, 3, 255],
            })
        };
        cached(&stream, 128, 0, &folder, generate).unwrap();
        let p = cached(&stream, 128, 0, &folder, |_, _| {
            panic!("unexpected cache miss")
        })
        .unwrap();
        assert_eq!(p.bytes, [1, 2, 3, 255]);
        assert_ne!(key, unsafe { fingerprint(&stream, 256, 0).unwrap() });
        let changed = unsafe { SHCreateMemStream(Some(b"version-B")).unwrap() };
        assert_ne!(key, unsafe { fingerprint(&changed, 128, 0).unwrap() });
        fs::write(&file, cache::MAGIC).unwrap();
        cached(&stream, 128, 0, &folder, generate).unwrap();
        assert!(read(&file, &key, 128).is_some());
        fs::write(&file, b"unrelated").unwrap();
        cached(&stream, 128, 0, &folder, generate).unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"unrelated");
        fs::remove_file(file).unwrap();
        fs::remove_dir(folder).unwrap();
    }
}

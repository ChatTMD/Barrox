use super::{embedded, xmp, Pixels};
use crate::pixels::fit;
use flate2::read::ZlibDecoder;
use std::io::{BufReader, Read, Seek, SeekFrom, Take};

const BYTE_BUDGET: usize = 256 * 1024 * 1024;

fn bytes<const N: usize>(r: &mut impl Read) -> Option<[u8; N]> {
    let mut b = [0; N];
    r.read_exact(&mut b).ok()?;
    Some(b)
}
fn word(r: &mut impl Read) -> Option<u16> {
    Some(u16::from_be_bytes(bytes(r)?))
}
fn long(r: &mut impl Read) -> Option<u32> {
    Some(u32::from_be_bytes(bytes(r)?))
}
fn length(r: &mut impl Read, psb: bool) -> Option<u64> {
    if psb {
        Some(u64::from_be_bytes(bytes(r)?))
    } else {
        Some(long(r)?.into())
    }
}

fn thumbnail(data: &[u8], id: u16, limit: u32) -> Option<Pixels> {
    let mut header = data.get(..28)?;
    let format = long(&mut header)?;
    let width = long(&mut header)? as usize;
    let height = long(&mut header)? as usize;
    let stride = long(&mut header)? as usize;
    let data = &data[28..];
    let mut p = match format {
        1 if data.starts_with(&[255, 216, 255]) => embedded(data, limit)?,
        0 if width.min(height) > 0
            && width.max(height) <= 4096
            && stride >= width * 3
            && stride * height <= data.len() =>
        {
            let (w, h) = fit(width as u32, height as u32, limit);
            let mut bytes = Vec::with_capacity((w * h * 4) as usize);
            for y in 0..h as usize {
                for x in 0..w as usize {
                    let i = y * height / h as usize * stride + x * width / w as usize * 3;
                    bytes.extend_from_slice(&[data[i + 2], data[i + 1], data[i], 255]);
                }
            }
            Pixels { w, h, bytes }
        }
        _ => return None,
    };
    // Photoshop 4 stored BGR in resource 1033. Later files use RGB (1036).
    if id == 1033 {
        for pixel in p.bytes.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
    }
    Some(p)
}

fn sufficient(p: &Pixels, limit: u32) -> bool {
    let side = p.w.max(p.h);
    side >= limit || (limit <= 256 && side * 2 >= limit)
}

// Walk resource lengths, not arbitrary JPEG signatures in layer contents.
// Keep absolute offsets so a broken resource cannot hide a usable composite.
fn resources<R: Read + Seek>(
    r: &mut BufReader<R>,
    mut pos: u64,
    end: u64,
    limit: u32,
    merged: &mut bool,
) -> Option<Pixels> {
    let mut preview = None;
    let mut metadata = None;
    let mut budget = 8 * 1024 * 1024;
    for _ in 0..4096 {
        if end - pos < 12 || bytes::<4>(r)? != *b"8BIM" {
            break;
        }
        let id = word(r)?;
        let name = bytes::<1>(r)?[0] as u64;
        r.seek_relative((name | 1) as i64).ok()?;
        let len = long(r)? as u64;
        let start = pos + 11 + (name | 1);
        pos = start + len + (len & 1);
        if pos > end {
            break;
        }
        if id == 1057 && len >= 5 {
            // Version Info records whether the composite is real or just
            // Photoshop's placeholder when compatibility was disabled.
            *merged = bytes::<5>(r)?[4] != 0;
            r.seek_relative((pos - start - 5) as i64).ok()?;
        } else if matches!(id, 1033 | 1036) && len <= budget {
            budget -= len;
            let mut data = vec![0; len as usize];
            r.read_exact(&mut data).ok()?;
            if let Some(p) = thumbnail(&data, id, limit) {
                if sufficient(&p, limit) {
                    return Some(p);
                }
                preview = Some(p);
            }
            r.seek_relative((len & 1) as i64).ok()?;
        } else {
            if id == 1060 && len <= 2 * 1024 * 1024 {
                metadata = Some((start, len));
            }
            r.seek_relative((pos - start) as i64).ok()?;
        }
    }
    if preview.is_some() {
        return preview;
    }
    let (start, len) = metadata?;
    r.seek(SeekFrom::Start(start)).ok()?;
    let mut data = vec![0; len as usize];
    r.read_exact(&mut data).ok()?;
    xmp(&data, limit)
}

pub(super) fn decode<R: Read + Seek>(r: &mut BufReader<R>, limit: u32) -> Option<Pixels> {
    if bytes::<4>(r)? != *b"8BPS" {
        return None;
    }
    let psb = match word(r)? {
        1 => false,
        2 => true,
        _ => return None,
    };
    r.seek_relative(6).ok()?;
    let channels = word(r)? as usize;
    let height = long(r)? as usize;
    let width = long(r)? as usize;
    let depth = word(r)?;
    let mode = word(r)?;
    if !(1..=56).contains(&channels) || width.min(height) == 0 || width.max(height) > 300_000 {
        return None;
    }
    let palette = long(r)? as u64;
    r.seek_relative(palette as i64).ok()?;
    let size = long(r)? as u64;
    let start = 34 + palette;
    let end = start + size;
    let mut merged = true;
    let preview = resources(r, start, end, limit, &mut merged);
    if !merged {
        return preview;
    }
    if let Some(ref p) = preview {
        // Photoshop commonly embeds 160px JPEGs. Prefer the composite for
        // larger views, but retain the preview if no merged image is usable.
        if sufficient(p, limit) {
            return preview;
        }
    }
    let doc = Document {
        width,
        height,
        psb,
        mode,
        channels,
        depth,
    };
    doc.composite(r, end, limit).or(preview)
}

#[derive(Clone, Copy)]
struct Document {
    width: usize,
    height: usize,
    psb: bool,
    mode: u16,
    channels: usize,
    depth: u16,
}

impl Document {
    fn composite<R: Read + Seek>(
        self,
        r: &mut BufReader<R>,
        end: u64,
        limit: u32,
    ) -> Option<Pixels> {
        let Self {
            width,
            height,
            psb,
            mode,
            channels,
            depth,
        } = self;
        r.seek(SeekFrom::Start(end)).ok()?;
        let colors = match mode {
            1 => 1,
            3 => 3,
            4 => 4,
            _ => return None,
        };
        if channels < colors || !matches!(depth, 8 | 16 | 32) {
            return None;
        }
        let layers = length(r, psb)?;
        let field = if psb { 8 } else { 4 };
        let offset = end.checked_add(field)?.checked_add(layers)?;
        if offset > i64::MAX as u64 {
            return None;
        }
        // Only a negative layer count identifies merged transparency. Other
        // extra channels may be spot colors or user masks.
        let alpha = channels > colors
            && layers >= field + 2
            && length(r, psb)? >= 2
            && (word(r)? as i16) < 0;
        if layers > 0 {
            r.seek(SeekFrom::Start(offset)).ok()?;
        }
        let compression = word(r)?;
        let (w, h) = fit(width as u32, height as u32, limit);
        let bpp = depth as usize / 8;
        let stride = width * bpp;
        let planes = colors + usize::from(alpha);
        let mut counts = Vec::new();
        if compression == 1 {
            let n = if psb { 4 } else { 2 };
            counts.resize(height * planes * n, 0);
            r.read_exact(&mut counts).ok()?;
            r.seek_relative(((channels - planes) * height * n) as i64)
                .ok()?;
        }
        let mut source = match compression {
            0 | 1 => Rows::Seekable {
                reader: r,
                index: &counts,
                psb,
                skipped: 0,
                packed: Vec::new(),
            },
            2 | 3 if stride * height * planes <= BYTE_BUDGET => {
                Rows::Zip(ZlibDecoder::new(r.take(BYTE_BUDGET as u64)))
            }
            _ => return None,
        };
        let columns: Vec<_> = (0..w as usize)
            .map(|x| {
                let left = x * width / w as usize;
                let len = (x + 1) * width / w as usize - left;
                let count = len.min(4);
                let offsets: [usize; 4] =
                    std::array::from_fn(|i| left + (2 * i + 1) * len / (2 * count));
                (offsets, count)
            })
            .collect();
        let mut row = vec![0; stride];
        let mut bytes = vec![255; (w * h * 4) as usize];
        let mut sums = vec![0u32; w as usize];
        let mut budget = BYTE_BUDGET;
        for plane in 0..planes {
            let channel = if plane == colors || plane == 3 {
                3
            } else {
                2 - plane
            };
            let mut y = 0;
            for (oy, out) in bytes.chunks_exact_mut(w as usize * 4).enumerate() {
                let end = (oy + 1) * height / h as usize;
                let rows = end - y;
                sums.fill(0);
                for j in 0..rows {
                    // Sample at most four evenly spaced rows per output row.
                    let take = rows <= 4 || (j * 4 + rows / 2) % rows < 4;
                    source.read_row(&mut row, take, &mut budget)?;
                    if !take {
                        continue;
                    }
                    if compression == 3 {
                        predict(&mut row, bpp);
                    }
                    for (sum, (offsets, n)) in sums.iter_mut().zip(&columns) {
                        let mut total = 0;
                        for &x in &offsets[..*n] {
                            total += if bpp == 4 {
                                let f = f32::from_be_bytes(if compression == 3 {
                                    [
                                        row[x],
                                        row[x + width],
                                        row[x + width * 2],
                                        row[x + width * 3],
                                    ]
                                } else {
                                    row[x * 4..x * 4 + 4].try_into().ok()?
                                });
                                (f.clamp(0., 1.) * 255.).round() as u32
                            } else {
                                row[x * bpp] as u32
                            };
                        }
                        *sum += (total + *n as u32 / 2) / *n as u32;
                    }
                }
                y = end;
                let n = rows.min(4) as u32;
                for (pixel, &sum) in out.as_chunks_mut::<4>().0.iter_mut().zip(&sums) {
                    let value = ((sum + n / 2) / n) as u8;
                    if plane == 3 && colors == 4 {
                        for c in &mut pixel[..3] {
                            *c = ((*c as u16 * value as u16 + 127) / 255) as u8;
                        }
                    } else if plane == 0 && colors == 1 {
                        pixel[..3].fill(value);
                    } else {
                        pixel[channel] = value;
                    }
                }
            }
        }
        if alpha {
            for p in bytes.as_chunks_mut::<4>().0 {
                let white = 255 - p[3];
                for c in &mut p[..3] {
                    *c = c.saturating_sub(white);
                }
            }
        }
        Some(Pixels { w, h, bytes })
    }
}

// Only inflate ZIP sequentially. For uncompressed and PackBits data combine
// adjacent skips into one seek, including across channel boundaries.
enum Rows<'a, R> {
    Seekable {
        reader: &'a mut BufReader<R>,
        index: &'a [u8],
        psb: bool,
        skipped: u64,
        packed: Vec<u8>,
    },
    Zip(ZlibDecoder<Take<&'a mut BufReader<R>>>),
}
impl<R: Read + Seek> Rows<'_, R> {
    fn read_row(&mut self, row: &mut [u8], take: bool, budget: &mut usize) -> Option<()> {
        match self {
            Self::Zip(zip) => zip.read_exact(row).ok()?,
            Self::Seekable {
                reader,
                index,
                psb,
                skipped,
                packed,
            } => {
                let compressed = !index.is_empty();
                let len = if !compressed {
                    row.len()
                } else if *psb {
                    long(index)? as usize
                } else {
                    word(index)? as usize
                };
                if !take {
                    *skipped += len as u64;
                    return Some(());
                }
                *budget = budget.checked_sub(len.max(row.len()))?;
                if *skipped != 0 {
                    reader.seek_relative(*skipped as i64).ok()?;
                    *skipped = 0;
                }
                if compressed {
                    if len > 2 * row.len() + 2 {
                        return None;
                    }
                    packed.resize(len, 0);
                    reader.read_exact(packed).ok()?;
                    unpack(packed, row)?;
                } else {
                    reader.read_exact(row).ok()?;
                }
            }
        }
        Some(())
    }
}

fn predict(row: &mut [u8], bpp: usize) {
    if bpp == 2 {
        let mut prev = 0u16;
        for v in row.as_chunks_mut::<2>().0 {
            prev = prev.wrapping_add(u16::from_be_bytes([v[0], v[1]]));
            v.copy_from_slice(&prev.to_be_bytes());
        }
    } else {
        for i in 1..row.len() {
            row[i] = row[i].wrapping_add(row[i - 1]);
        }
    }
}
fn unpack(mut src: &[u8], mut dst: &mut [u8]) -> Option<()> {
    while !dst.is_empty() {
        let (&op, rest) = src.split_first()?;
        src = rest;
        match op {
            128 => continue,
            0..=127 => {
                let n = op as usize + 1;
                dst.get_mut(..n)?.copy_from_slice(src.get(..n)?);
                src = &src[n..];
                dst = &mut dst[n..];
            }
            _ => {
                let n = 257 - op as usize;
                dst.get_mut(..n)?.fill(*src.first()?);
                src = &src[1..];
                dst = &mut dst[n..];
            }
        }
    }
    Some(())
}
#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{write::ZlibEncoder, Compression};
    use std::io::{Cursor, Write};

    fn file(
        version: u16,
        channels: u16,
        depth: u16,
        mode: u16,
        resources: &[u8],
        layers: &[u8],
        image: &[u8],
    ) -> Vec<u8> {
        let mut f = b"8BPS".to_vec();
        f.extend(version.to_be_bytes());
        f.extend([0; 6]);
        f.extend(channels.to_be_bytes());
        f.extend(1u32.to_be_bytes());
        f.extend(2u32.to_be_bytes());
        f.extend(depth.to_be_bytes());
        f.extend(mode.to_be_bytes());
        f.extend([0; 4]);
        f.extend((resources.len() as u32).to_be_bytes());
        f.extend(resources);
        if version == 2 {
            f.extend([0; 4]);
        }
        f.extend((layers.len() as u32).to_be_bytes());
        f.extend(layers);
        f.extend(image);
        f
    }
    fn read(f: &[u8], limit: u32) -> Option<Pixels> {
        decode(&mut BufReader::with_capacity(11, Cursor::new(f)), limit)
    }
    fn resource(id: u16, data: &[u8]) -> Vec<u8> {
        let mut res = b"8BIM".to_vec();
        res.extend(id.to_be_bytes());
        res.extend([2, b'a', b'b', 0]);
        res.extend((data.len() as u32).to_be_bytes());
        res.extend(data);
        if !data.len().is_multiple_of(2) {
            res.push(0);
        }
        res
    }
    #[test]
    fn resource_padding_old_color_order_and_composite_fallback() {
        let mut raw = vec![0; 28];
        raw[7] = 1;
        raw[11] = 1;
        raw[15] = 4;
        raw.extend([10, 20, 30, 0]);
        for (id, expected) in [(1033, [10, 20, 30, 255]), (1036, [30, 20, 10, 255])] {
            let mut res = resource(1050, &[5, 2, 1]);
            res.extend(resource(id, &raw));
            let f = file(2, 3, 8, 3, &res, &[], &[0, 0, 255, 255, 0, 0, 0, 0]);
            assert_eq!(read(&f, 1).unwrap().bytes, expected);
            assert_eq!(
                read(&f, 512).unwrap().bytes,
                [0, 0, 255, 255, 0, 0, 255, 255]
            );
            res.extend(resource(1057, &[0, 0, 0, 1, 0]));
            let placeholder = file(1, 3, 8, 3, &res, &[], &[0, 0, 0, 0, 0, 0, 0, 0]);
            assert_eq!(read(&placeholder, 512).unwrap().bytes, expected);
            let partial = file(1, 3, 8, 3, &res, &[], &[]);
            assert_eq!(read(&partial, 512).unwrap().bytes, expected);
        }
        let f = file(
            1,
            3,
            8,
            3,
            &resource(1036, b"bad"),
            &[],
            &[0, 0, 1, 2, 3, 4, 5, 6],
        );
        assert_eq!(read(&f, 256).unwrap().bytes, [5, 3, 1, 255, 6, 4, 2, 255]);
    }
    #[test]
    fn packbits_table_width_and_unused_spot_channel() {
        for v in [1, 2] {
            let mut image = vec![0, 1];
            for len in [3u16, 2, 2, 2] {
                if v == 2 {
                    image.extend([0; 2]);
                }
                image.extend(len.to_be_bytes());
            }
            image.extend([1, 5, 10, 255, 15, 255, 20, 255, 0]);
            let f = file(v, 4, 8, 3, &[], &[0; 20], &image);
            assert_eq!(
                read(&f, 256).unwrap().bytes,
                [20, 15, 5, 255, 20, 15, 10, 255]
            );
        }
    }
    #[test]
    fn zip_predictor_depths_and_raw_cmyk() {
        for (depth, compression, data) in [
            (8, 2, vec![10, 20]),
            (8, 3, vec![10, 10]),
            (16, 3, vec![10, 250, 9, 6]),
            (32, 3, vec![0x3f, 0, 0x80, 0, 0, 0, 0, 0]),
        ] {
            let mut enc = ZlibEncoder::new(vec![0, compression], Compression::fast());
            enc.write_all(&data).unwrap();
            let f = file(2, 1, depth, 1, &[], &[], &enc.finish().unwrap());
            let expected = if depth == 32 {
                [255; 8]
            } else {
                [10, 10, 10, 255, 20, 20, 20, 255]
            };
            assert_eq!(read(&f, 256).unwrap().bytes, expected);
        }
        let f = file(
            1,
            4,
            8,
            4,
            &[],
            &[],
            &[0, 0, 255, 0, 0, 255, 0, 255, 255, 128],
        );
        assert_eq!(
            read(&f, 256).unwrap().bytes,
            [0, 0, 255, 255, 128, 128, 0, 255]
        );
    }
    #[test]
    fn merged_transparency_unmattes_white() {
        let layers = [0, 0, 0, 2, 255, 255];
        let f = file(
            1,
            4,
            8,
            3,
            &[],
            &layers,
            &[0, 0, 255, 255, 127, 255, 127, 255, 128, 0],
        );
        assert_eq!(read(&f, 256).unwrap().bytes, [0, 0, 128, 128, 0, 0, 0, 0]);
    }
    #[test]
    fn malformed_rows_lengths_and_truncation() {
        for bad in [&[128, 255][..], &[3, 1], &[250, 5]] {
            assert!(unpack(bad, &mut [0; 2]).is_none());
        }
        let mut f = file(2, 3, 8, 3, &[], &[], &[0, 0, 1, 2, 3, 4, 5, 6]);
        for i in 0..f.len() {
            assert!(read(&f[..i], 256).is_none());
        }
        f[34..42].fill(255);
        assert!(read(&f, 256).is_none());
    }
}

use super::{wic, Pixels, Stream};
use base64::{engine::general_purpose::STANDARD, Engine};
use std::io::{BufReader, Read, Seek, SeekFrom};
use windows::{
    core::{Interface, Result},
    Data::Pdf::{PdfDocument, PdfPageRenderOptions},
    Storage::Streams::{IRandomAccessStream, InMemoryRandomAccessStream},
    Win32::{
        Foundation::E_FAIL,
        System::{Com::*, WinRT::*},
        UI::Shell::SHCreateMemStream,
    },
};

#[path = "photoshop.rs"]
mod psd;

fn embedded(data: &[u8], limit: u32) -> Option<Pixels> {
    unsafe { wic(&SHCreateMemStream(Some(data))?, limit).ok() }
}

pub(super) fn photoshop(s: &IStream, limit: u32) -> Option<Pixels> {
    let mut input = BufReader::with_capacity(16384, Stream(s));
    input.rewind().ok()?;
    psd::decode(&mut input, limit)
}

// Only decode an explicitly marked XMP thumbnail. Other JPEGs in AI files
// can be individual objects unrelated to the appearance of the artboard.
fn xmp(data: &[u8], limit: u32) -> Option<Pixels> {
    let start = b"<xmpGImg:image>";
    let end = b"</xmpGImg:image>";
    let data = &data[memchr::memmem::find(data, start)? + start.len()..];
    let data = &data[..memchr::memmem::find(data, end)?];
    let text = std::str::from_utf8(data)
        .ok()?
        .replace("&#xA;", "")
        .replace("&#xD;", "")
        .replace("&#10;", "")
        .replace("&#13;", "");
    let encoded: Vec<_> = text
        .bytes()
        .filter(|b| !b.is_ascii_whitespace() && *b != b'%')
        .collect();
    let jpeg = STANDARD.decode(encoded).ok()?;
    jpeg.starts_with(&[255, 216, 255])
        .then(|| embedded(&jpeg, limit))?
}

fn eps_preview(s: &IStream, head: &[u8], limit: u32) -> Option<Pixels> {
    let offset = u32::from_le_bytes(head.get(20..24)?.try_into().ok()?);
    let size = u32::from_le_bytes(head.get(24..28)?.try_into().ok()?);
    if offset < 30 || !(8..=8 * 1024 * 1024).contains(&size) {
        return None;
    }
    let mut stream = Stream(s);
    stream.seek(SeekFrom::Start(offset.into())).ok()?;
    let mut tiff = vec![0; size as usize];
    stream.read_exact(&mut tiff).ok()?;
    if !matches!(&tiff[..4], b"II*\0" | b"MM\0*") {
        return None;
    }
    embedded(&tiff, limit)
}

pub(super) fn illustration(s: &IStream, head: &[u8], limit: u32) -> Result<Pixels> {
    if head[0] == 0xc5 {
        if let Some(p) = eps_preview(s, head, limit) {
            return Ok(p);
        }
    }
    let is_pdf = head.starts_with(b"%PDF-");
    let mut stream = Stream(s);
    stream.rewind().map_err(|_| E_FAIL)?;
    // Most XMP thumbnails fit in the first block. Stop at the closing
    // tag instead of reading megabytes of unrelated Illustrator data.
    const BLOCK: usize = 65536;
    let mut data = Vec::with_capacity(BLOCK);
    for _ in 0..32 {
        let start = data.len();
        let n = (&mut stream)
            .take(BLOCK as u64)
            .read_to_end(&mut data)
            .map_err(|_| E_FAIL)?;
        if memchr::memmem::find(&data[start.saturating_sub(16)..], b"</xmpGImg:image>").is_some() {
            if let Some(p) = xmp(&data, limit) {
                return Ok(p);
            }
            break;
        }
        if n < BLOCK || (is_pdf && start == 0 && memchr::memmem::find(&data, b"xmpGImg").is_none())
        {
            break;
        }
    }
    if !is_pdf {
        return Err(E_FAIL.into());
    }
    unsafe { pdf(s, limit) }
}

unsafe fn pdf(s: &IStream, limit: u32) -> Result<Pixels> {
    s.Seek(0, STREAM_SEEK_SET, None)?;
    // A WinRT worker must never call back into a blocked Explorer STA.
    let input: IRandomAccessStream = if s.cast::<IAgileObject>().is_ok() {
        CreateRandomAccessStreamOverStream(s, BSOS_DEFAULT)?
    } else {
        let mut stat = STATSTG::default();
        s.Stat(&mut stat, STATFLAG_NONAME)?;
        if stat.cbSize > 128 * 1024 * 1024 {
            return Err(E_FAIL.into());
        }
        let copy = InMemoryRandomAccessStream::new()?;
        let dest: IStream = CreateStreamOverRandomAccessStream(&copy)?;
        // Shell streams need only implement Read and Seek reliably.
        let mut buf = vec![0u8; 65536];
        let mut remaining = stat.cbSize;
        let mut stream = Stream(s);
        while remaining > 0 {
            let n = remaining.min(buf.len() as u64) as usize;
            stream.read_exact(&mut buf[..n]).map_err(|_| E_FAIL)?;
            let mut written = 0;
            dest.Write(buf.as_ptr().cast(), n as u32, Some(&mut written))
                .ok()?;
            if written as usize != n {
                return Err(E_FAIL.into());
            }
            remaining -= n as u64;
        }
        copy.Seek(0)?;
        copy.cast()?
    };
    let doc = PdfDocument::LoadFromStreamAsync(&input)?.get()?;
    let page = doc.GetPage(0)?;
    let size = page.Size()?;
    if !size.Width.is_finite() || !size.Height.is_finite() || size.Width.min(size.Height) <= 0. {
        return Err(E_FAIL.into());
    }
    let scale = limit as f64 / size.Width.max(size.Height) as f64;
    let opts = PdfPageRenderOptions::new()?;
    opts.SetDestinationWidth(((size.Width as f64 * scale).round() as u32).max(1))?;
    opts.SetDestinationHeight(((size.Height as f64 * scale).round() as u32).max(1))?;
    let out = InMemoryRandomAccessStream::new()?;
    page.RenderWithOptionsToStreamAsync(&out, &opts)?.get()?;
    page.Close()?;
    out.Seek(0)?;
    let image: IStream = CreateStreamOverRandomAccessStream(&out)?;
    wic(&image, limit)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pdf_compatible_artwork_renders_first_page_at_requested_size() {
        // Minimal PDF-compatible artwork. Build xref offsets from the data
        // so the test also covers a seekable stream without a file name.
        let mut pdf = b"%PDF-1.5\n".to_vec();
        let mut xref = String::from("xref\n0 5\n0000000000 65535 f \n");
        for (i,body) in [
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Count 1 /Kids [3 0 R] >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 180] /Resources << >> /Contents 4 0 R >>",
            "<< /Length 26 >>\nstream\n1 0 0 rg 0 0 300 180 re f\nendstream",
        ].iter().enumerate(){
            xref.push_str(&format!("{:010} 00000 n \n",pdf.len()));
            pdf.extend(format!("{} 0 obj\n{}\nendobj\n",i+1,body).as_bytes());
        }
        pdf.extend(
            format!(
                "{xref}trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",
                pdf.len()
            )
            .as_bytes(),
        );
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
            let stream = SHCreateMemStream(Some(&pdf)).unwrap();
            let p = crate::pixels::decode(&stream, 100, 0).unwrap();
            drop(stream);
            CoUninitialize();
            assert_eq!((p.w, p.h), (100, 60));
            assert_eq!(&p.bytes[12000..12004], &[0, 0, 255, 255]);
        }
    }
    #[test]
    fn postscript_and_bad_preview_ranges_are_rejected() {
        for data in [
            b"%!PS-Adobe-3.0\nshowpage".as_slice(),
            &[0xc5, 0xd0, 0xd3, 0xc6],
            &[255; 30],
        ] {
            let s = unsafe { SHCreateMemStream(Some(data)).unwrap() };
            assert!(illustration(&s, data, 256).is_err());
        }
    }
}

//! Embed a multi-resolution group icon without an external resource compiler.
use resvg::{tiny_skia, usvg};
use std::{env, fs, path::PathBuf};
fn resource(bytes: &mut Vec<u8>, ty: u16, n: u16, body: &[u8]) {
    bytes.extend((body.len() as u32).to_le_bytes());
    bytes.extend(32u32.to_le_bytes());
    for v in [
        0xffff,
        ty,
        0xffff,
        n,
        0,
        0,
        if ty == 0 { 0 } else { 0x1030 },
        0,
        0,
        0,
        0,
        0,
    ] {
        bytes.extend(v.to_le_bytes());
    }
    bytes.extend_from_slice(body);
    bytes.resize(bytes.len().next_multiple_of(4), 0);
}
fn main() {
    println!("cargo:rerun-if-changed=assets/barrox.svg");
    println!("cargo:rerun-if-changed=build.rs");
    let tree = usvg::Tree::from_data(
        include_bytes!("assets/barrox.svg"),
        &usvg::Options::default(),
    )
    .unwrap();
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    // The custom caption and the executable use the same vector drawing.
    let render = |n: u32| {
        let mut pix = tiny_skia::Pixmap::new(n, n).unwrap();
        let scale = n as f32 / tree.size().width();
        resvg::render(
            &tree,
            tiny_skia::Transform::from_scale(scale, scale),
            &mut pix.as_mut(),
        );
        pix
    };
    let mut icon = render(64);
    for pixel in icon.data_mut().as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    fs::write(out.join("caption.bgra"), icon.data()).unwrap();
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        return;
    }
    let mut res = Vec::new();
    resource(&mut res, 0, 0, &[]);
    let sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256];
    let mut group = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    for (i, n) in sizes.into_iter().enumerate() {
        let png = render(n).encode_png().unwrap();
        let id = i as u16 + 1;
        resource(&mut res, 3, id, &png);
        group.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
        group.extend((png.len() as u32).to_le_bytes());
        group.extend(id.to_le_bytes());
    }
    resource(&mut res, 14, 1, &group);
    let file = out.join("barrox.res");
    fs::write(&file, res).unwrap();
    println!("cargo:rustc-link-arg-bin=barrox={}", file.display());
    // COM exports are obtained via GetProcAddress, never through the import library.
    println!("cargo:rustc-link-arg-cdylib=/IGNORE:4104");
}

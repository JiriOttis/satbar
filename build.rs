#[path = "src/icon.rs"]
mod icon;

use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/icon.rs");
    let path = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("bitcoin.ico");
    let sizes = [16u32, 20, 24, 32, 40, 48, 64, 128, 256];
    let mut ico = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut images = Vec::new();
    for size in sizes {
        let mut pixels = tiny_skia::Pixmap::new(size, size).unwrap();
        let center = size as f32 / 2.;
        icon::bitcoin(&mut pixels, center, center, size as f32 * 0.875, 128);
        let mask = size.div_ceil(32) * 4 * size;
        let length = 40 + size * size * 4 + mask;
        let offset = 6 + 16 * sizes.len() + images.len();
        ico.extend([size as u8, size as u8, 0, 0, 1, 0, 32, 0]);
        ico.extend(length.to_le_bytes());
        ico.extend((offset as u32).to_le_bytes());
        // ICO bitmap rows are bottom up with straight alpha and a padded AND mask.
        for value in [40, size, 2 * size, 0x00200001, 0, 0, 0, 0, 0, 0] {
            images.extend(value.to_le_bytes());
        }
        for row in pixels.pixels().chunks_exact(size as usize).rev() {
            for color in row {
                let c = color.demultiply();
                images.extend([c.blue(), c.green(), c.red(), c.alpha()]);
            }
        }
        images.resize(images.len() + mask as usize, 0);
    }
    ico.extend(images);
    fs::write(&path, ico).unwrap();
    winresource::WindowsResource::new()
        .set("FileDescription", "Satbar - Bitcoin taskbar ticker")
        .set("ProductName", "Satbar")
        .set("OriginalFilename", "Satbar.exe")
        .set("LegalCopyright", "Copyright (c) 2026 Satbar contributors")
        .set_icon(path.to_str().unwrap())
        .compile()
        .unwrap();
}

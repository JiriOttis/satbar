use std::ptr::{null, null_mut};
use tiny_skia::*;
use windows_sys::{
    Win32::{
        Foundation::{HWND, POINT, RECT, SIZE},
        Graphics::Gdi::*,
        UI::WindowsAndMessaging::{ULW_ALPHA, UpdateLayeredWindow},
    },
    core::w,
};

pub type Ink = u32;

pub fn rgba(rgb: Ink, alpha: u8) -> Color {
    Color::from_rgba8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8, alpha)
}

pub struct Canvas {
    pub image: Pixmap,
    pub scale: f32,
    pub width: f32,
    pub height: f32,
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

impl Canvas {
    pub fn new(width: i32, height: i32, scale: f32) -> Option<Self> {
        let image = Pixmap::new(width as u32, height as u32)?;
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                return None;
            }
            let mut bits = null_mut();
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bitmap.is_null() {
                DeleteDC(dc);
                return None;
            }
            let old = SelectObject(dc, bitmap);
            SetBkColor(dc, 0);
            SetTextColor(dc, 0xffffff);
            Some(Self {
                image,
                scale,
                width: width as f32 / scale,
                height: height as f32 / scale,
                dc,
                bitmap,
                old,
                bits: bits.cast(),
            })
        }
    }

    pub fn present(&self, hwnd: HWND, x: i32, y: i32) -> bool {
        let size = SIZE {
            cx: self.image.width() as i32,
            cy: self.image.height() as i32,
        };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        unsafe {
            // UpdateLayeredWindow expects premultiplied BGRA, tiny-skia stores RGBA.
            let dst = std::slice::from_raw_parts_mut(self.bits, self.image.data().len());
            dst.copy_from_slice(self.image.data());
            for pixel in dst.as_chunks_mut::<4>().0 {
                pixel.swap(0, 2);
            }
            UpdateLayeredWindow(
                hwnd,
                null_mut(),
                &POINT { x, y },
                &size,
                self.dc,
                &POINT::default(),
                0,
                &blend,
                ULW_ALPHA,
            ) != 0
        }
    }

    pub fn transform(&self) -> Transform {
        Transform::from_scale(self.scale, self.scale)
    }

    pub fn fill(&mut self, path: &Path, color: Color) {
        let mut paint = Paint::default();
        paint.set_color(color);
        self.image
            .fill_path(path, &paint, FillRule::Winding, self.transform(), None);
    }
    pub fn stroke(&mut self, path: &Path, color: Color, width: f32) {
        let mut paint = Paint::default();
        paint.set_color(color);
        let style = Stroke {
            width,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Default::default()
        };
        self.image
            .stroke_path(path, &paint, &style, self.transform(), None);
    }

    pub fn dot(&mut self, x: f32, y: f32, r: f32, color: Color) {
        self.fill(&PathBuilder::from_circle(x, y, r).unwrap(), color);
    }

    pub fn round(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, color: Color) {
        let mut p = PathBuilder::new();
        p.move_to(x + r, y);
        p.line_to(x + w - r, y);
        p.quad_to(x + w, y, x + w, y + r);
        p.line_to(x + w, y + h - r);
        p.quad_to(x + w, y + h, x + w - r, y + h);
        p.line_to(x + r, y + h);
        p.quad_to(x, y + h, x, y + h - r);
        p.line_to(x, y + r);
        p.quad_to(x, y, x + r, y);
        p.close();
        self.fill(&p.finish().unwrap(), color);
    }

    pub fn line(&mut self, points: &[(f32, f32)], color: Color, width: f32) {
        let mut p = PathBuilder::new();
        p.move_to(points[0].0, points[0].1);
        for &(x, y) in &points[1..] {
            p.line_to(x, y);
        }
        self.stroke(&p.finish().unwrap(), color, width);
    }

    pub fn bitcoin(&mut self, cx: f32, cy: f32, height: f32, shade: u8) {
        crate::icon::bitcoin(
            &mut self.image,
            cx * self.scale,
            cy * self.scale,
            height * self.scale,
            shade,
        );
    }

    // Use GDI's hinted Segoe UI glyphs as a grayscale mask. Drawing text straight
    // into the layered window would destroy alpha and give the letters dark halos.
    fn label(&mut self, text: &str, size: f32, bold: bool, at: Option<(f32, f32, Ink)>) -> f32 {
        let chars: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            let font = CreateFontW(
                -(size * self.scale).round() as i32,
                0,
                0,
                0,
                if bold { 600 } else { 400 },
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                0,
                0,
                ANTIALIASED_QUALITY as u32,
                0,
                if bold {
                    w!("Segoe UI Semibold")
                } else {
                    w!("Segoe UI")
                },
            );
            let prev = SelectObject(self.dc, font);
            let mut extent = SIZE::default();
            GetTextExtentPoint32W(self.dc, chars.as_ptr(), chars.len() as i32, &mut extent);
            let width = extent.cx as f32 / self.scale;
            if let Some((x, y, rgb)) = at {
                let w = (extent.cx + 2).min(self.image.width() as i32).max(1);
                let h = extent.cy.min(self.image.height() as i32).max(1);
                let rect = RECT {
                    left: 0,
                    top: 0,
                    right: w,
                    bottom: h,
                };
                ExtTextOutW(
                    self.dc,
                    0,
                    0,
                    ETO_OPAQUE,
                    &rect,
                    chars.as_ptr(),
                    chars.len() as u32,
                    null(),
                );
                GdiFlush();
                let mut mask = Pixmap::new(w as u32, h as u32).unwrap();
                for (i, pixel) in mask.pixels_mut().iter_mut().enumerate() {
                    let j = (i / w as usize) * self.image.width() as usize + i % w as usize;
                    // Convert the white-on-black GDI mask to linear coverage.
                    let coverage = *self.bits.add(j * 4) as u16;
                    let a = ((coverage * coverage + 127) / 255) as u8;
                    *pixel = ColorU8::from_rgba((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8, a)
                        .premultiply();
                }
                self.image.draw_pixmap(
                    (x * self.scale).round() as i32,
                    (y * self.scale - h as f32 / 2.).round() as i32,
                    mask.as_ref(),
                    &PixmapPaint::default(),
                    Transform::identity(),
                    None,
                );
            }
            SelectObject(self.dc, prev);
            DeleteObject(font);
            width
        }
    }
    pub fn measure(&mut self, text: &str, size: f32, bold: bool) -> f32 {
        self.label(text, size, bold, None)
    }
    pub fn text(&mut self, text: &str, x: f32, y: f32, size: f32, bold: bool, color: Ink) -> f32 {
        x + self.label(text, size, bold, Some((x, y, color)))
    }
}

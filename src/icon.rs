use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Transform};

// Center the bare glyph (22 units high) on the given point.
pub fn bitcoin(image: &mut Pixmap, cx: f32, cy: f32, height: f32, shade: u8) {
    let scale = height / 22.;
    let transform = Transform::from_translate(cx, cy)
        .pre_scale(scale, scale)
        .pre_translate(-16.5, -16.);
    let mut paint = Paint::default();
    paint.set_color_rgba8(shade, shade, shade, 255);

    let mut b = PathBuilder::new();
    b.move_to(9., 8.);
    for (x, y) in [
        (12.5, 8.),
        (12.5, 5.),
        (14.5, 5.),
        (14.5, 8.),
        (17., 8.),
        (17., 5.),
        (19., 5.),
        (19., 8.15),
    ] {
        b.line_to(x, y);
    }
    b.cubic_to(24., 8.65, 24.7, 13.7, 21.1, 15.4);
    b.cubic_to(26., 16.6, 25.2, 23.5, 19., 23.9);
    for (x, y) in [
        (19., 27.),
        (17., 27.),
        (17., 24.),
        (14.5, 24.),
        (14.5, 27.),
        (12.5, 27.),
        (12.5, 24.),
        (9., 24.),
        (9., 21.55),
        (11.15, 21.55),
        (11.15, 10.45),
        (9., 10.45),
    ] {
        b.line_to(x, y);
    }
    b.close();
    for (top, width) in [(10.45, 20.95), (16.9, 22.2)] {
        b.move_to(14.55, top);
        b.cubic_to(width, top - 0.35, width, top + 4.35, 14.55, top + 4.15);
        b.close();
    }
    image.fill_path(
        &b.finish().unwrap(),
        &paint,
        FillRule::EvenOdd,
        transform,
        None,
    );
}

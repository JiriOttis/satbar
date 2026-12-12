use crate::{
    canvas::{Canvas, Ink, rgba},
    market::{Market, usd},
    period::Period,
};
use tiny_skia::{FillRule, GradientStop, LinearGradient, Paint, PathBuilder, Point, SpreadMode};

pub const PANEL: (i32, i32) = (332, 254);
pub const FOOTER: f32 = 218.;
const TAB_LEFT: f32 = 18.;
const TAB_WIDTH: f32 = 37.;
const TAB_CENTER: f32 = 198.;

pub fn period_at(x: f32, y: f32) -> Option<Period> {
    if x < TAB_LEFT || (y - TAB_CENTER).abs() > 15. {
        return None;
    }
    Period::ALL
        .get(((x - TAB_LEFT) / TAB_WIDTH) as usize)
        .copied()
}

fn tabs(c: &mut Canvas, selected: Period, palette: Palette) {
    for (i, period) in Period::ALL.into_iter().enumerate() {
        let left = TAB_LEFT + i as f32 * TAB_WIDTH;
        let active = selected == period;
        if active {
            c.round(
                left + 1.,
                TAB_CENTER - 12.,
                TAB_WIDTH - 2.,
                24.,
                6.,
                rgba(palette.fg, 27),
            );
        }
        let width = c.measure(period.label, 12., active);
        c.text(
            period.label,
            left + (TAB_WIDTH - width) / 2.,
            TAB_CENTER - 0.5,
            12.,
            active,
            if active { palette.fg } else { palette.muted },
        );
    }
}
pub const TICKER: (i32, i32) = (150, 36);
pub const COMPACT: (i32, i32) = (92, 38);

#[derive(Clone, Copy)]
struct Palette {
    symbol: u8,
    fg: Ink,
    muted: Ink,
    bg: Ink,
    up: Ink,
    down: Ink,
    warning: Ink,
}

const DARK: Palette = Palette {
    symbol: 218,
    fg: 0xf5f6f9,
    muted: 0xa2a9b5,
    bg: 0x17191e,
    up: 0x4bddab,
    down: 0xff7c86,
    warning: 0xf3b65d,
};
const LIGHT: Palette = Palette {
    symbol: 48,
    fg: 0x181b22,
    muted: 0x596171,
    bg: 0xfdfdfe,
    up: 0x007855,
    down: 0xb52943,
    warning: 0x985200,
};

impl Palette {
    fn trend(&self, value: f64) -> Ink {
        if value > 0. {
            self.up
        } else if value < 0. {
            self.down
        } else {
            self.muted
        }
    }
}

fn arrow(c: &mut Canvas, x: f32, y: f32, value: f64, ink: Ink) {
    let sign = -value.signum() as f32;
    let color = rgba(ink, 255);
    if value == 0. {
        c.line(&[(x, y), (x + 8., y)], color, 1.8);
    } else {
        c.line(&[(x, y - 4. * sign), (x + 8., y + 4. * sign)], color, 1.8);
        c.line(
            &[
                (x + 1., y + 4. * sign),
                (x + 8., y + 4. * sign),
                (x + 8., y - 3. * sign),
            ],
            color,
            1.8,
        );
    }
}

fn change(value: f64) -> String {
    if value != 0. && value.abs() < 0.005 {
        "<0.01%".into()
    } else {
        format!("{:.2}%", value.abs())
    }
}

pub fn ticker(c: &mut Canvas, m: &Market, light: bool, floating: bool, hover: bool) {
    let p = if light { LIGHT } else { DARK };
    let (w, h) = (c.width, c.height);
    if floating {
        c.round(0., 0., w, h, 10., rgba(p.muted, 160));
        c.round(0.8, 0.8, w - 1.6, h - 1.6, 9.2, rgba(p.bg, 255));
    }
    // A nonzero alpha also makes the gaps between letters clickable.
    c.round(0., 0., w, h, 6., rgba(p.fg, if hover { 23 } else { 1 }));
    let compact = w < 130.;
    let Some(quote) = m.quote else {
        let status = if m.offline {
            "Offline"
        } else if compact {
            "Loading"
        } else {
            "Connecting…"
        };
        c.bitcoin(14., h / 2., 15., p.symbol);
        c.text(
            status,
            26.,
            h / 2.,
            13.,
            true,
            if m.offline { p.warning } else { p.fg },
        );
        return;
    };
    let price = usd(quote.last, false);
    let value = m.summary().filter(|_| !m.offline).map(|q| q.percent());
    let percent = if m.offline {
        "Stale".into()
    } else if let Some(value) = value {
        change(value)
    } else if m.history_error() {
        "—".into()
    } else {
        "…".into()
    };
    let accent = if m.offline {
        p.warning
    } else {
        value.map_or(p.muted, |v| p.trend(v))
    };
    if compact {
        c.bitcoin(13., h / 2., 16., p.symbol);
        let size = if c.measure(&price, 13., true) > w - 27. {
            11.
        } else {
            13.
        };
        c.text(&price, 25., h / 2. - 8., size, true, p.fg);
        if let Some(value) = value {
            arrow(c, 26., h / 2. + 8., value, accent);
        }
        c.text(
            &percent,
            if value.is_some() { 39. } else { 25. },
            h / 2. + 8.,
            12.,
            true,
            accent,
        );
    } else {
        let mut size = 14.;
        let mut gap = 9.;
        let prefix = 16.;
        let delta = if value.is_some() { 14. } else { 0. };
        let measure = |c: &mut Canvas, size: f32, gap: f32| {
            prefix
                + c.measure(&price, size, true)
                + gap
                + delta
                + c.measure(&percent, size - 1., true)
        };
        while measure(c, size, gap) > w - 10. && size > 11. {
            size -= 1.;
            gap -= 1.;
        }
        let x = (w - measure(c, size, gap)) / 2.;
        c.bitcoin(x + 5., h / 2., 15., p.symbol);
        let end = c.text(&price, x + prefix, h / 2., size, true, p.fg);
        if let Some(value) = value {
            arrow(c, end + gap, h / 2. + 0.5, value, accent);
        }
        c.text(&percent, end + gap + delta, h / 2., size - 1., true, accent);
    }
}

fn sparkline(c: &mut Canvas, data: &[(f32, f64)], accent: Ink, muted: Ink) {
    let min = data.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
    let max = data.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
    let points: Vec<_> = data
        .iter()
        .map(|&(x, y)| {
            let fraction = if max == min {
                0.5
            } else {
                ((y - min) / (max - min)) as f32
            };
            (20. + x * 291., 148. - fraction * 47.)
        })
        .collect();
    let start = points[0];
    let end = *points.last().unwrap();
    let mut path = PathBuilder::new();
    path.move_to(start.0, start.1);
    for &(x, y) in &points[1..] {
        path.line_to(x, y);
    }
    path.line_to(end.0, 157.);
    path.line_to(start.0, 157.);
    path.close();
    let paint = Paint {
        shader: LinearGradient::new(
            Point::from_xy(0., 99.),
            Point::from_xy(0., 157.),
            vec![
                GradientStop::new(0., rgba(accent, 51)),
                GradientStop::new(1., rgba(accent, 0)),
            ],
            SpreadMode::Pad,
            Default::default(),
        )
        .unwrap(),
        ..Default::default()
    };
    c.image.fill_path(
        &path.finish().unwrap(),
        &paint,
        FillRule::Winding,
        c.transform(),
        None,
    );
    for x in (20..309).step_by(7) {
        c.line(
            &[(x as f32, start.1), (x as f32 + 2., start.1)],
            rgba(muted, 95),
            0.9,
        );
    }
    c.line(&points, rgba(accent, 255), 1.85);
    c.dot(end.0, end.1, 6., rgba(accent, 47));
    c.dot(end.0, end.1, 3., rgba(accent, 255));
}

pub fn panel(c: &mut Canvas, m: &Market, light: bool) {
    let p = if light { LIGHT } else { DARK };
    c.round(0., 0., c.width, c.height, 16., rgba(p.muted, 150));
    c.round(1., 1., c.width - 2., c.height - 2., 15., rgba(p.bg, 255));
    c.bitcoin(25., 28., 19., p.symbol);
    let x = c.text("Bitcoin", 40., 27., 16., true, p.fg);
    c.text("BTC/USD", x + 10., 28., 12., false, p.muted);
    c.line(&[(299., 23.), (308., 32.)], rgba(p.muted, 255), 1.55);
    c.line(&[(299., 32.), (308., 23.)], rgba(p.muted, 255), 1.55);
    if let Some(q) = m.summary() {
        let price = usd(q.last, true);
        let value = q.percent();
        let pct = change(value);
        let accent = if m.offline { p.muted } else { p.trend(value) };
        let trend_width = c.measure(&pct, 14., true) + 14.;
        let mut size = 31.;
        while c.measure(&price, size, true) > 282. - trend_width && size > 20. {
            size -= 1.;
        }
        c.text(&price, 18., 68., size, true, p.fg);
        let x = 313. - trend_width;
        arrow(c, x, 69., value, accent);
        c.text(&pct, x + 14., 68.5, 14., true, accent);
        let points = m.chart();
        if points.is_empty() {
            let msg = if m.history_error() || m.offline {
                "Chart unavailable"
            } else {
                "Loading chart…"
            };
            let w = c.measure(msg, 13., false);
            c.text(msg, (c.width - w) / 2., 125., 13., false, p.muted);
        } else {
            sparkline(c, &points, accent, p.muted);
        }
        let x = c.text("Low", 19., 169., 12., false, p.muted);
        c.text(&usd(q.low, false), x + 6., 169., 12., true, p.fg);
        let high = usd(q.high, false);
        let right = 313. - c.measure(&high, 12., true);
        let x = right - 6. - c.measure("High", 12., false);
        c.text("High", x, 169., 12., false, p.muted);
        c.text(&high, right, 169., 12., true, p.fg);
    } else if let Some(q) = m.quote {
        c.text(&usd(q.last, true), 18., 68., 31., true, p.fg);
        let msg = if m.history_error() || m.offline {
            "History unavailable · Try Refresh"
        } else {
            "Loading chart…"
        };
        let w = c.measure(msg, 13., false);
        c.text(msg, (c.width - w) / 2., 125., 13., false, p.muted);
    } else {
        let message = if m.offline {
            "Price unavailable"
        } else {
            "Getting price…"
        };
        c.text(message, 19., 91., 23., true, p.fg);
        let hint = if m.offline {
            "Retrying automatically every 15 seconds"
        } else {
            "Connecting to Bitstamp"
        };
        c.text(hint, 20., 126., 13., false, p.muted);
    }
    tabs(c, m.period, p);
    c.line(&[(19., FOOTER), (313., FOOTER)], rgba(p.muted, 50), 1.);
    let (color, label) = if m.offline && m.quote.is_some() {
        (p.warning, format!("Last update  ·  {}", m.updated))
    } else if m.offline {
        (p.warning, "Offline".to_owned())
    } else if m.quote.is_none() {
        (p.muted, "Bitstamp".to_owned())
    } else {
        (p.up, format!("Bitstamp  ·  {}", m.updated))
    };
    c.dot(23., FOOTER + 17., 3., rgba(color, 255));
    c.text(&label, 33., FOOTER + 16., 12., false, p.muted);
    let action = if m.fetching {
        "Refreshing…"
    } else {
        "Refresh"
    };
    let x = 313. - c.measure(action, 12., true);
    c.text(action, x, FOOTER + 16., 12., true, p.fg);
}

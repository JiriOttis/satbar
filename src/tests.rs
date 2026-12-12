use super::*;
use market::{Candle, Quote, Update};
use std::time::Duration;
use tiny_skia::{Pixmap, PixmapPaint, Transform};

#[test]
fn identical_prices_and_changes_render_identically_across_periods() {
    let mut m = Market::default();
    let now = 40_000_020;
    let q = Quote {
        last: 46_700.,
        open: 46_800.,
        low: 46_600.,
        high: 46_900.,
    };
    m.apply(Update::Stats(Some(q), now, "12:00:00".into()));
    let render = |m: &Market| {
        let mut c = Canvas::new(view::TICKER.0, view::TICKER.1, 1.).unwrap();
        view::ticker(&mut c, m, false, false, false);
        c
    };
    let baseline = render(&m);
    for period in Period::ALL {
        m.period = period;
        let bars = [now - period.seconds, now].map(|time| Candle {
            time,
            low: q.low,
            high: q.high,
            open: q.open,
        });
        m.apply(Update::Chart(period, Some(bars.to_vec())));
        assert!(
            render(&m).image.data() == baseline.image.data(),
            "Unexpected label or spacing for {}",
            period.label
        );
    }
}

#[test]
fn selector_hit_targets_match_the_visible_periods() {
    for (i, p) in Period::ALL.into_iter().enumerate() {
        assert_eq!(view::period_at(36.5 + 37. * i as f32, 198.), Some(p));
    }
    for (x, y) in [(0., 198.), (315., 198.), (260., 237.), (36., 169.)] {
        assert_eq!(view::period_at(x, y), None);
    }
}

#[test]
fn bitcoin_mark_is_monochrome_on_transparency() {
    for shade in [48, 128, 218] {
        let mut mark = Pixmap::new(32, 32).unwrap();
        icon::bitcoin(&mut mark, 16., 16., 22., shade);
        assert!(
            mark.pixels()
                .iter()
                .any(|p| p.alpha() == 255 && p.red() == shade)
        );
        assert!(
            mark.pixels()
                .iter()
                .all(|p| p.red() == p.green() && p.green() == p.blue())
        );
        assert_eq!(mark.pixel(3, 16).unwrap().alpha(), 0);
    }
}

#[test]
#[ignore = "opens the native ticker and details briefly on the Windows desktop"]
fn desktop_widget() {
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    register().unwrap();
    let mut app = App::with_settings(None).unwrap();
    for _ in 0..2 {
        app.market.apply(
            app.feed
                .updates
                .recv_timeout(Duration::from_secs(20))
                .unwrap(),
        );
    }
    assert!(app.market.quote.is_some());
    app.update(true);
    let b = app.bar.bounds.expect("Taskbar must be visible");
    println!("Taskbar ticker {b:?}");
    assert!(app.bar.visible());
    let center = POINT {
        x: b.x + b.width / 2,
        y: b.y + b.height / 2,
    };
    assert_eq!(unsafe { WindowFromPoint(center) }, app.bar.hwnd);
    if !b.solid {
        check_taskbar_order(&mut app, center);
    }
    assert!(!app.panel.visible());
    app.click(app.bar.hwnd, center);
    let panel = app.panel.bounds.unwrap();
    println!("Popup {panel:?}");
    assert!(app.panel.visible());
    assert!(!app.mirror.visible());
    app.click(
        app.panel.hwnd,
        POINT {
            x: panel.x + panel.width - 25,
            y: panel.y + panel.height - 20,
        },
    );
    while app.market.fetching {
        app.market.apply(
            app.feed
                .updates
                .recv_timeout(Duration::from_secs(20))
                .unwrap(),
        );
    }
    assert!(!app.market.offline);
    assert!(app.market.chart().len() > 80);
    for (i, p) in Period::ALL.iter().enumerate() {
        app.click(
            app.panel.hwnd,
            POINT {
                x: panel.x + ((36.5 + 37. * i as f32) * panel.scale).round() as i32,
                y: panel.y + (198. * panel.scale).round() as i32,
            },
        );
        assert_eq!(app.market.period, *p);
        assert!(app.panel.visible());
    }
    app.select_period(Period::DAY);
    app.click(
        app.panel.hwnd,
        POINT {
            x: panel.x + panel.width - 25,
            y: panel.y + 25,
        },
    );
    assert!(!app.panel.visible());
    app.click(app.bar.hwnd, center);
    assert!(app.panel.visible());
    app.click(app.bar.hwnd, center);
    assert!(!app.panel.visible());
}

// Put only our test window behind Explorer, then use real WinEvents to recover.
// The ordinary polling timer is deliberately absent from this test.
fn check_taskbar_order(app: &mut App, center: POINT) {
    unsafe {
        let ticker = app.bar.hwnd;
        let shell = FindWindowW(w!("Shell_TrayWnd"), null());
        let _watch = taskbar::Watch::install(ticker);
        let active = GetForegroundWindow();
        let start = Instant::now();
        assert_ne!(
            SetWindowPos(
                ticker,
                shell,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE
            ),
            0
        );
        assert_eq!(GetAncestor(WindowFromPoint(center), GA_ROOT), shell);
        let mut msg = MSG::default();
        while start.elapsed() < Duration::from_millis(200) {
            if PeekMessageW(
                &mut msg,
                ticker,
                taskbar::CHANGED,
                taskbar::CHANGED,
                PM_REMOVE,
            ) != 0
            {
                app.taskbar_changed();
                if WindowFromPoint(center) == ticker {
                    break;
                }
            } else {
                MsgWaitForMultipleObjectsEx(0, null(), 5, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            }
        }
        println!("Window order recovery took {:?}", start.elapsed());
        assert_eq!(WindowFromPoint(center), ticker);
        assert_eq!(GetForegroundWindow(), active);
    }
}

#[test]
#[ignore = "renders the documentation images with simulated prices"]
fn preview() {
    let mut sheet = Pixmap::new(1200, 528).unwrap();
    let mut social = Canvas::new(1280, 640, 1.).unwrap();
    social.image.fill(canvas::rgba(0x101217, 255));
    social.bitcoin(116., 213., 83., 244);
    social.text("Satbar", 174., 205., 91., true, 0xf5f6f9);
    social.text("Bitcoin on your", 82., 325., 44., false, 0xc0c7d1);
    social.text("Windows taskbar", 82., 383., 44., false, 0xc0c7d1);
    social.line(
        &[(86., 453.), (493., 453.)],
        canvas::rgba(0x35404d, 255),
        2.,
    );
    social.text("Windows 11    /    Rust", 83., 497., 25., true, 0x93a0b0);
    let mut market = Market::default();
    for (x, light) in [(0, false), (600, true)] {
        let q = Quote {
            last: 87456.82,
            open: if light { 85204.28 } else { 88391.51 },
            high: if light { 87889.08 } else { 89008.20 },
            low: if light { 84998.12 } else { 86697.42 },
        };
        let t = 1_755_024_000;
        market.apply(Update::Stats(Some(q), t, "12:04:15".into()));
        let period = if light { Period::ALL[4] } else { Period::DAY };
        market.period = period;
        let count = period.seconds / period.step;
        let start = (t - period.seconds) / 60 * 60;
        market.apply(Update::Chart(
            period,
            Some(
                (0..=count)
                    .map(|i| {
                        let f = i as f64 / count as f64;
                        let noise = (f * 15.).sin() * 400.
                            + (f * 23.).cos() * 220.
                            + (f * 159.).sin() * 90.
                            + (f * 51.).cos() * 110.;
                        Candle {
                            time: if i == 0 {
                                start
                            } else {
                                start / period.step * period.step + i * period.step
                            },
                            open: if i == 0 {
                                q.open
                            } else {
                                q.open + (q.last - q.open) * f + noise
                            },
                            low: q.low,
                            high: q.high,
                        }
                    })
                    .collect(),
            ),
        ));
        let mut bg = Pixmap::new(600, 528).unwrap();
        bg.fill(canvas::rgba(if light { 0xe8ecf1 } else { 0x282e38 }, 255));
        sheet.draw_pixmap(
            x,
            0,
            bg.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
        let mut strip = Canvas::new(600, 74, 1.).unwrap();
        strip
            .image
            .fill(canvas::rgba(if light { 0xf6f7fa } else { 0x1c2028 }, 255));
        let fg = if light { 0x454954 } else { 0xc9d1db };
        strip.line(
            &[(296., 40.), (303., 33.), (310., 40.)],
            canvas::rgba(fg, 255),
            2.,
        );
        strip.line(&[(412., 15.), (412., 59.)], canvas::rgba(fg, 65), 1.);
        strip.text("12:04", 498., 36., 20., false, fg);
        sheet.draw_pixmap(
            x,
            454,
            strip.image.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
        for (size, left, top) in [(view::PANEL, 51, 36), (view::TICKER, 48, 464)] {
            let mut c = Canvas::new(
                (size.0 as f32 * 1.5).round() as i32,
                (size.1 as f32 * 1.5).round() as i32,
                1.5,
            )
            .unwrap();
            if size == view::PANEL {
                view::panel(&mut c, &market, light);
            } else {
                view::ticker(&mut c, &market, light, false, false);
            }
            sheet.draw_pixmap(
                x + left,
                top,
                c.image.as_ref(),
                &PixmapPaint::default(),
                Transform::identity(),
                None,
            );
        }
        if light {
            let mut card = Canvas::new(581, 445, 1.75).unwrap();
            view::panel(&mut card, &market, false);
            social.image.draw_pixmap(
                616,
                98,
                card.image.as_ref(),
                &PixmapPaint::default(),
                Transform::identity(),
                None,
            );
        }
    }
    write_bmp(&sheet, "target/preview.bmp");
    write_bmp(&social.image, "target/social-preview.bmp");
}

fn write_bmp(sheet: &Pixmap, path: &str) {
    let mut bmp = b"BM".to_vec();
    for field in [
        54 + sheet.data().len() as u32,
        0,
        54,
        40,
        sheet.width(),
        sheet.height(),
        0x00200001,
        0,
        0,
        0,
        0,
        0,
        0,
    ] {
        bmp.extend(field.to_le_bytes());
    }
    for row in sheet.pixels().chunks_exact(sheet.width() as usize).rev() {
        for p in row {
            bmp.extend([p.blue(), p.green(), p.red(), p.alpha()]);
        }
    }
    std::fs::write(path, bmp).unwrap();
}

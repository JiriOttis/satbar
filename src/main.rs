#![windows_subsystem = "windows"]

mod canvas;
mod icon;
mod market;
mod period;
mod placement;
mod taskbar;
#[cfg(test)]
mod tests;
mod view;

use canvas::Canvas;
use market::Market;
use period::Period;
use placement::{Bounds, Target};
use std::{
    io,
    path::PathBuf,
    ptr::{null, null_mut},
    time::Instant,
};
use windows_sys::{
    Win32::{
        Foundation::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            HiDpi::*,
            Input::KeyboardAndMouse::{VK_ESCAPE, VK_LEFT, VK_RIGHT},
            WindowsAndMessaging::*,
        },
    },
    core::w,
};

const CLASS: *const u16 = w!("Satbar.Ticker");
const TITLE: *const u16 = w!("Satbar");
const REOPEN: u32 = WM_APP + 1;
const SETTINGS: u32 = WM_APP + 2;

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let panel = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_NOACTIVATE == 0;
        match msg {
            WM_MOUSEACTIVATE if !panel => MA_NOACTIVATE as LRESULT,
            WM_ACTIVATE if panel && wp & 0xffff == WA_INACTIVE as usize => {
                ShowWindow(hwnd, SW_HIDE);
                0
            }
            WM_CLOSE => {
                if panel {
                    ShowWindow(hwnd, SW_HIDE);
                } else {
                    PostQuitMessage(0);
                }
                0
            }
            WM_SETTINGCHANGE | WM_DISPLAYCHANGE | WM_DPICHANGED => {
                PostMessageW(hwnd, SETTINGS, 0, 0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

fn cursor() -> POINT {
    let mut pt = POINT::default();
    unsafe {
        GetCursorPos(&mut pt);
    }
    pt
}

struct Window {
    hwnd: HWND,
    bounds: Option<Bounds>,
    hover: bool,
    panel: bool,
}

impl Window {
    fn new(title: *const u16, panel: bool) -> io::Result<Self> {
        let style = WS_EX_TOPMOST
            | WS_EX_LAYERED
            | WS_EX_TOOLWINDOW
            | if panel { 0 } else { WS_EX_NOACTIVATE };
        let hwnd = unsafe {
            CreateWindowExW(
                style,
                CLASS,
                title,
                WS_POPUP,
                0,
                0,
                1,
                1,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            )
        };
        if hwnd.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Self {
            hwnd,
            bounds: None,
            hover: false,
            panel,
        })
    }

    fn visible(&self) -> bool {
        unsafe { IsWindowVisible(self.hwnd) != 0 }
    }

    fn draw(&mut self, location: Option<Bounds>, market: &Market, light: bool, dirty: bool) {
        let Some(b) = location else {
            if self.bounds.take().is_some() {
                unsafe {
                    ShowWindow(self.hwnd, SW_HIDE);
                }
            }
            return;
        };
        let hover = !self.panel && b.contains(cursor());
        let showing = self.visible();
        if !dirty && self.bounds == location && self.hover == hover && showing {
            return;
        }
        let Some(mut c) = Canvas::new(b.width, b.height, b.scale) else {
            return;
        };
        if self.panel {
            view::panel(&mut c, market, light);
        } else {
            view::ticker(&mut c, market, light, b.solid, hover);
        }
        if !c.present(self.hwnd, b.x, b.y) {
            return;
        }
        // Expose the owner-drawn quote to Windows accessibility tools as text.
        if dirty || !showing {
            let label = match (market.summary(), market.quote) {
                (Some(q), _) => format!(
                    "Bitcoin {} USD, {:+.2}% over {}{}",
                    market::usd(q.last, true),
                    q.percent(),
                    market.period.label,
                    if market.offline { ", stale" } else { "" }
                ),
                (None, Some(q)) => format!(
                    "Bitcoin {} USD, {} change unavailable",
                    market::usd(q.last, true),
                    market.period.label
                ),
                _ if market.offline => "Bitcoin price unavailable".into(),
                _ => "Bitcoin price loading".into(),
            };
            let title: Vec<_> = label.encode_utf16().chain([0]).collect();
            unsafe {
                SetWindowTextW(self.hwnd, title.as_ptr());
            }
        }
        self.bounds = location;
        self.hover = hover;
        if !showing {
            unsafe {
                SetWindowPos(
                    self.hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
                if self.panel {
                    SetForegroundWindow(self.hwnd);
                }
            }
        }
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.hwnd);
        }
    }
}

struct App {
    bar: Window,
    mirror: Window,
    panel: Window,
    target: Option<Target>,
    panel_source: Option<HWND>,
    market: Market,
    light: bool,
    feed: market::Feed,
    settings: Option<PathBuf>,
    transitions: taskbar::Transitions,
}

impl App {
    fn new() -> io::Result<Self> {
        let settings = std::env::var_os("LOCALAPPDATA")
            .map(|dir| PathBuf::from(dir).join("Satbar").join("period.txt"));
        Self::with_settings(settings)
    }

    fn with_settings(settings: Option<PathBuf>) -> io::Result<Self> {
        let period = settings.as_deref().map(Period::load).unwrap_or_default();
        let mut market = Market::default();
        market.period = period;
        Ok(Self {
            bar: Window::new(TITLE, false)?,
            mirror: Window::new(w!("Bitcoin window overlay"), false)?,
            panel: Window::new(w!("Bitcoin · BTC/USD"), true)?,
            target: None,
            panel_source: None,
            market,
            light: placement::light_theme(),
            feed: market::subscribe(period),
            settings,
            transitions: taskbar::Transitions::default(),
        })
    }

    fn handles(&self) -> [HWND; 3] {
        [self.bar.hwnd, self.mirror.hwnd, self.panel.hwnd]
    }

    fn update(&mut self, mut dirty: bool) {
        for update in self.feed.updates.try_iter() {
            self.market.apply(update);
            dirty = true;
        }
        if self.market.check_stale() {
            self.request();
            dirty = true;
        }
        if self.target.is_some_and(|t| !t.valid()) {
            self.target = None;
        }
        let bar = self.transitions.placement(
            self.bar.hwnd,
            self.bar.bounds,
            placement::taskbar(),
            Instant::now(),
        );
        let mirror = self.target.and_then(|t| t.position(&self.handles()));
        self.bar.draw(bar, &self.market, self.light, dirty);
        self.mirror.draw(mirror, &self.market, self.light, dirty);

        if self.panel.bounds.is_some() && !self.panel.visible() {
            self.panel_source = None;
        }
        let popup = self
            .panel_source
            .and_then(|hwnd| {
                if hwnd == self.mirror.hwnd {
                    mirror
                } else {
                    bar
                }
            })
            .map(|b| b.popup());
        if popup.is_none() {
            self.panel_source = None;
        }
        self.panel.draw(popup, &self.market, self.light, dirty);

        if let Some(b) = bar
            && !b.solid
        {
            taskbar::restore_order(self.bar.hwnd, b);
        }
    }

    fn request(&mut self) {
        if !self.market.fetching {
            self.market.fetching = self.feed.refresh.try_send(()).is_ok();
            if self.market.history_error() {
                let _ = self.feed.select.send(self.market.period);
            }
        }
    }

    fn select_period(&mut self, period: Period) {
        if self.market.period == period {
            return;
        }
        self.market.period = period;
        let _ = self.feed.select.send(period);
        if let Some(path) = &self.settings {
            let _ = period.save(path);
        }
    }

    fn click(&mut self, hwnd: HWND, pt: POINT) {
        if hwnd == self.panel.hwnd {
            if let Some(b) = self.panel.bounds {
                let x = (pt.x - b.x) as f32 / b.scale;
                let y = (pt.y - b.y) as f32 / b.scale;
                if x > 281. && y < 50. {
                    self.panel_source = None;
                }
                if let Some(period) = view::period_at(x, y) {
                    self.select_period(period);
                } else if x > 228. && y > view::FOOTER {
                    self.request();
                }
            }
        } else if self.panel_source == Some(hwnd) && self.panel.visible() {
            self.panel_source = None;
        } else {
            self.panel_source = Some(hwnd);
        }
        self.update(true);
    }

    fn menu(&mut self, hwnd: HWND) {
        let windows = placement::open_windows(&self.handles());
        let pt = cursor();
        let checked = |selected| if selected { MF_CHECKED } else { MF_UNCHECKED };
        let cmd = unsafe {
            let menu = CreatePopupMenu();
            let targets = CreatePopupMenu();
            AppendMenuW(menu, MF_STRING, 1, w!("Refresh now"));
            let periods = CreatePopupMenu();
            for (i, p) in Period::ALL.into_iter().enumerate() {
                let label: Vec<_> = p.label.encode_utf16().chain([0]).collect();
                AppendMenuW(
                    periods,
                    checked(self.market.period == p),
                    10 + i,
                    label.as_ptr(),
                );
            }
            AppendMenuW(menu, MF_POPUP, periods as usize, w!("Change period"));
            AppendMenuW(
                targets,
                checked(self.target.is_none()),
                2,
                w!("Taskbar only"),
            );
            if !windows.is_empty() {
                AppendMenuW(targets, MF_SEPARATOR, 0, null());
            }
            for (i, (target, name)) in windows.iter().enumerate() {
                let title: Vec<_> = name.encode_utf16().chain([0]).collect();
                AppendMenuW(
                    targets,
                    checked(self.target == Some(*target)),
                    100 + i,
                    title.as_ptr(),
                );
            }
            AppendMenuW(menu, MF_POPUP, targets as usize, w!("Also show in window"));
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            AppendMenuW(menu, MF_STRING, 3, w!("Exit Satbar"));
            SetForegroundWindow(hwnd);
            let result = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_RIGHTALIGN | TPM_BOTTOMALIGN,
                pt.x,
                pt.y,
                0,
                hwnd,
                null(),
            );
            DestroyMenu(menu);
            PostMessageW(hwnd, WM_NULL, 0, 0);
            result
        };
        match cmd {
            1 => self.request(),
            2 => self.target = None,
            3 => unsafe {
                PostQuitMessage(0);
            },
            i if (10..10 + Period::ALL.len() as i32).contains(&i) => {
                self.select_period(Period::ALL[(i - 10) as usize])
            }
            i if i >= 100 => self.target = windows.get((i - 100) as usize).map(|w| w.0),
            _ => {}
        }
        self.update(true);
    }

    fn taskbar_changed(&mut self) {
        self.transitions.begin(self.bar.hwnd, Instant::now());
        self.update(false);
    }

    fn run(&mut self) -> io::Result<()> {
        let _watch = taskbar::Watch::install(self.bar.hwnd);
        self.update(true);
        unsafe {
            if SetTimer(self.bar.hwnd, 1, 400, None) == 0 {
                return Err(io::Error::last_os_error());
            }
            let mut msg = MSG::default();
            loop {
                match GetMessageW(&mut msg, null_mut(), 0, 0) {
                    -1 => return Err(io::Error::last_os_error()),
                    0 => return Ok(()),
                    _ => {}
                }
                if self.handles().contains(&msg.hwnd) {
                    match msg.message {
                        taskbar::CHANGED => {
                            self.taskbar_changed();
                            continue;
                        }
                        WM_TIMER => {
                            self.update(false);
                            continue;
                        }
                        SETTINGS => {
                            self.light = placement::light_theme();
                            self.update(true);
                            continue;
                        }
                        REOPEN => {
                            self.panel_source = Some(self.bar.hwnd);
                            self.update(true);
                            continue;
                        }
                        WM_LBUTTONUP => {
                            self.click(msg.hwnd, msg.pt);
                            continue;
                        }
                        WM_RBUTTONUP => {
                            self.menu(msg.hwnd);
                            continue;
                        }
                        WM_KEYDOWN if msg.wParam == VK_ESCAPE as usize => {
                            self.panel_source = None;
                            self.update(true);
                            continue;
                        }
                        WM_KEYDOWN
                            if msg.hwnd == self.panel.hwnd
                                && matches!(msg.wParam as u16, VK_LEFT | VK_RIGHT) =>
                        {
                            let step = if msg.wParam as u16 == VK_LEFT { -1 } else { 1 };
                            self.select_period(self.market.period.adjacent(step));
                            self.update(true);
                            continue;
                        }
                        WM_MOUSEMOVE
                            if msg.hwnd != self.panel.hwnd
                                && !self.bar.hover
                                && !self.mirror.hover =>
                        {
                            self.update(false)
                        }
                        _ => {}
                    }
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}

fn register() -> io::Result<()> {
    unsafe {
        let instance = GetModuleHandleW(null());
        let wc = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            // MAKEINTRESOURCEW(1) refers to the icon embedded by build.rs.
            hIcon: LoadIconW(instance, std::ptr::without_provenance(1)),
            hCursor: LoadCursorW(null_mut(), IDC_HAND),
            lpszClassName: CLASS,
            ..Default::default()
        };
        if RegisterClassW(&wc) == 0 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

fn launch() -> io::Result<()> {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let previous = FindWindowW(CLASS, null());
        if !previous.is_null() {
            PostMessageW(previous, REOPEN, 0, 0);
            return Ok(());
        }
    }
    register()?;
    App::new()?.run()
}

fn main() {
    if let Err(error) = launch() {
        let text: Vec<_> = format!("Could not start Satbar. {error}")
            .encode_utf16()
            .chain([0])
            .collect();
        unsafe {
            MessageBoxW(null_mut(), text.as_ptr(), TITLE, MB_ICONERROR);
        }
    }
}

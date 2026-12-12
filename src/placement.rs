use crate::view::{COMPACT, PANEL, TICKER};
use std::ptr::{null, null_mut};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::Registry::*,
        UI::{HiDpi::GetDpiForWindow, WindowsAndMessaging::*},
    },
    core::w,
};

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Bounds {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub scale: f32,
    pub solid: bool,
}

fn px(length: i32, scale: f32) -> i32 {
    (length as f32 * scale).round() as i32
}

impl Bounds {
    fn new((width, height): (i32, i32), scale: f32, solid: bool) -> Self {
        Self {
            x: 0,
            y: 0,
            width: px(width, scale),
            height: px(height, scale),
            scale,
            solid,
        }
    }
    pub fn popup(&self) -> Self {
        let pt = POINT {
            x: self.x + self.width / 2,
            y: self.y + self.height / 2,
        };
        let work = unsafe { monitor(MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST)).rcWork };
        let mut b = Self::new(PANEL, self.scale, true);
        let gap = px(10, self.scale);
        let left = work.left + gap;
        let top = work.top + gap;
        b.x = (self.x + self.width - b.width).clamp(left, (work.right - gap - b.width).max(left));
        let above = self.y - gap - b.height;
        b.y = if above >= top {
            above
        } else {
            self.y + self.height + gap
        };
        b.y = b.y.clamp(top, (work.bottom - gap - b.height).max(top));
        b
    }
    pub fn contains(&self, point: POINT) -> bool {
        (self.x..self.x + self.width).contains(&point.x)
            && (self.y..self.y + self.height).contains(&point.y)
    }
}

fn monitor(handle: HMONITOR) -> MONITORINFO {
    let mut m = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        GetMonitorInfoW(handle, &mut m);
    }
    m
}

fn rect(hwnd: HWND) -> Option<RECT> {
    let mut r = RECT::default();
    if hwnd.is_null()
        || unsafe { GetWindowRect(hwnd, &mut r) } == 0
        || r.right <= r.left
        || r.bottom <= r.top
    {
        None
    } else {
        Some(r)
    }
}

fn dpi(hwnd: HWND) -> f32 {
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi == 0 { 1. } else { dpi as f32 / 96. }
}

pub fn light_theme() -> bool {
    let mut light = 0u32;
    let mut bytes = size_of::<u32>() as u32;
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("SystemUsesLightTheme"),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&raw mut light).cast(),
            &mut bytes,
        );
    }
    light != 0
}

fn fullscreen(bar: HWND, screen: RECT) -> bool {
    unsafe {
        let active = GetForegroundWindow();
        if active.is_null()
            || active == bar
            || active == GetShellWindow()
            || IsWindowVisible(active) == 0
            || IsIconic(active) != 0
        {
            return false;
        }
        let Some(r) = rect(active) else {
            return false;
        };
        let covers_screen = |r: RECT| {
            r.left <= screen.left
                && r.top <= screen.top
                && r.right >= screen.right
                && r.bottom >= screen.bottom
        };
        if !covers_screen(r) {
            return false;
        }
        // GetWindowRect includes invisible resize borders on maximized windows.
        // Use the visible frame before deciding the taskbar is covered.
        let mut frame = RECT::default();
        if DwmGetWindowAttribute(
            active,
            DWMWA_EXTENDED_FRAME_BOUNDS as u32,
            (&raw mut frame).cast(),
            size_of::<RECT>() as u32,
        ) == 0
            && frame.right > frame.left
            && frame.bottom > frame.top
            && !covers_screen(frame)
        {
            return false;
        }
        let mut class = [0; 64];
        let count = GetClassNameW(active, class.as_mut_ptr(), class.len() as i32);
        !matches!(
            String::from_utf16_lossy(&class[..count as usize]).as_str(),
            "WorkerW" | "Progman" | "MultitaskingViewFrame" | "XamlExplorerHostIslandWindow"
        )
    }
}

// Read Explorer's current bounds. No shell extensions or changes to its layout.
pub fn taskbar() -> Option<Bounds> {
    unsafe {
        let bar = FindWindowW(w!("Shell_TrayWnd"), null());
        let r = rect(bar)?;
        let screen = monitor(MonitorFromWindow(bar, MONITOR_DEFAULTTONEAREST));
        if IsWindowVisible(bar) == 0 || fullscreen(bar, screen.rcMonitor) {
            return None;
        }
        let tray = FindWindowExW(bar, null_mut(), w!("TrayNotifyWnd"), null());
        let rebar = FindWindowExW(bar, null_mut(), w!("ReBarWindow32"), null());
        let apps = if rebar.is_null() {
            None
        } else {
            rect(FindWindowExW(
                rebar,
                null_mut(),
                w!("MSTaskSwWClass"),
                null(),
            ))
            .or_else(|| rect(rebar))
        };
        locate(r, screen, rect(tray), apps, dpi(bar))
    }
}

fn locate(
    bar: RECT,
    screen: MONITORINFO,
    tray: Option<RECT>,
    apps: Option<RECT>,
    scale: f32,
) -> Option<Bounds> {
    let m = screen.rcMonitor;
    let visible_height = bar.bottom.min(m.bottom) - bar.top.max(m.top);
    let visible_width = bar.right.min(m.right) - bar.left.max(m.left);
    if visible_height < px(24, scale) || visible_width < px(24, scale) {
        return None;
    }
    let gap = px(6, scale);
    if visible_width > visible_height
        && let Some(tray) = tray
    {
        let right = tray.left - gap;
        let from = apps.map_or(bar.left, |r| r.right) + gap;
        for size in [TICKER, COMPACT] {
            let mut b = Bounds::new(size, scale, false);
            if right - from >= b.width
                && right <= m.right
                && (size == TICKER || visible_height >= b.height)
            {
                b.height = b.height.min(visible_height);
                b.x = right - b.width;
                b.y = bar.top.max(m.top) + (visible_height - b.height) / 2;
                return Some(b);
            }
        }
    }
    // Never cover app buttons when the taskbar is full, vertical, or nonstandard.
    let mut b = Bounds::new(TICKER, scale, true);
    let work = screen.rcWork;
    let right = tray.map_or(work.right, |r| r.left).min(work.right);
    b.x = (right - gap - b.width).max(work.left + gap);
    b.y = if bar.top >= m.top + (m.bottom - m.top) / 2 {
        bar.top - gap - b.height
    } else if visible_width > visible_height {
        bar.bottom + gap
    } else {
        work.bottom - gap - b.height
    };
    Some(b)
}

#[derive(Clone, Copy, PartialEq)]
pub struct Target {
    hwnd: HWND,
    pid: u32,
}

impl Target {
    pub fn valid(self) -> bool {
        let mut pid = 0;
        unsafe {
            GetWindowThreadProcessId(self.hwnd, &mut pid);
        }
        pid != 0 && self.pid == pid
    }

    pub fn position(self, own: &[HWND]) -> Option<Bounds> {
        unsafe {
            let active = GetForegroundWindow();
            if (active != self.hwnd && !own.contains(&active))
                || IsIconic(self.hwnd) != 0
                || IsWindowVisible(self.hwnd) == 0
            {
                return None;
            }
            let mut r = RECT::default();
            let mut origin = POINT::default();
            if GetClientRect(self.hwnd, &mut r) == 0 || ClientToScreen(self.hwnd, &mut origin) == 0
            {
                return None;
            }
            let scale = dpi(self.hwnd);
            let mut b = Bounds::new(TICKER, scale, true);
            let gap = px(12, scale);
            let area = monitor(MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST)).rcWork;
            b.x = (origin.x + r.right).min(area.right) - gap - b.width;
            b.y = (origin.y + r.bottom).min(area.bottom) - gap - b.height;
            if b.x < origin.x.max(area.left) + gap || b.y < origin.y.max(area.top) + gap {
                return None;
            }
            Some(b)
        }
    }
}

pub fn open_windows(own: &[HWND]) -> Vec<(Target, String)> {
    unsafe extern "system" fn collect(hwnd: HWND, param: LPARAM) -> i32 {
        unsafe {
            if IsWindowVisible(hwnd) == 0
                || GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW != 0
                || hwnd == GetShellWindow()
                || GetWindowTextLengthW(hwnd) == 0
            {
                return 1;
            }
            let mut hidden = 0u32;
            DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED as u32,
                (&raw mut hidden).cast(),
                size_of::<u32>() as u32,
            );
            if hidden != 0 {
                return 1;
            }
            let mut name = [0u16; 96];
            let n = GetWindowTextW(hwnd, name.as_mut_ptr(), name.len() as i32);
            if n > 0 {
                let mut pid = 0;
                GetWindowThreadProcessId(hwnd, &mut pid);
                let items = &mut *(param as *mut Vec<(Target, String)>);
                items.push((
                    Target { hwnd, pid },
                    String::from_utf16_lossy(&name[..n as usize]).replace('&', "&&"),
                ));
            }
            1
        }
    }
    let mut items: Vec<(Target, String)> = vec![];
    unsafe {
        EnumWindows(Some(collect), (&raw mut items) as LPARAM);
    }
    items.retain(|(target, _)| !own.contains(&target.hwnd));
    items
}

#[cfg(test)]
mod tests {
    use super::*;
    fn at(last_app: i32, bar_top: i32) -> Option<Bounds> {
        let rect = |left, top, right, bottom| RECT {
            left,
            top,
            right,
            bottom,
        };
        let screen = MONITORINFO {
            rcMonitor: rect(0, 0, 1920, 1080),
            rcWork: rect(0, 0, 1920, 1020),
            ..Default::default()
        };
        locate(
            rect(0, bar_top, 1920, bar_top + 60),
            screen,
            Some(rect(1559, 1020, 1920, 1080)),
            Some(rect(69, 1020, last_app, 1080)),
            1.25,
        )
    }
    #[test]
    fn aligns_at_125_percent() {
        let b = at(289, 1020).unwrap();
        assert_eq!(b.x + b.width, 1551);
        assert!(b.y >= 1020 && b.y + b.height <= 1080 && !b.solid);
    }
    #[test]
    fn crowded_bar_reflows_before_moving_above() {
        let b = at(1400, 1020).unwrap();
        assert_eq!(b.width, px(COMPACT.0, 1.25));
        assert!(b.x > 1400 && !b.solid);
        let b = at(1530, 1020).unwrap();
        assert!(b.solid && b.y + b.height < 1020);
    }
    #[test]
    fn auto_hidden_bar_hides_ticker() {
        assert!(at(300, 1078).is_none());
    }
}

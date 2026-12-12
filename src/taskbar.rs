use crate::placement::Bounds;
use std::{
    cell::Cell,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        UI::{Accessibility::*, WindowsAndMessaging::*},
    },
    core::w,
};

pub const CHANGED: u32 = WM_APP + 3;
const TRANSITION_TIMER: usize = 2;
const HIDE_DELAY: Duration = Duration::from_millis(120);
const SETTLE_TIME: Duration = Duration::from_millis(240);

// Out-of-context events run on the installing thread. Queue work for the normal
// message pump so the callback never re-enters layout or touches App directly.
thread_local! {
    static TICKER: Cell<HWND> = const { Cell::new(null_mut()) };
    static QUEUED: Cell<bool> = const { Cell::new(false) };
}

unsafe extern "system" fn changed(
    _: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    object: i32,
    child: i32,
    _: u32,
    _: u32,
) {
    unsafe {
        if QUEUED.get() {
            return;
        }
        let relevant = match event {
            EVENT_SYSTEM_FOREGROUND => true,
            EVENT_OBJECT_REORDER => hwnd == GetDesktopWindow(),
            EVENT_OBJECT_SHOW | EVENT_OBJECT_HIDE => {
                object == OBJID_WINDOW && child == 0 && GetAncestor(hwnd, GA_ROOT) == hwnd
            }
            _ => false,
        };
        if relevant {
            let ticker = TICKER.get();
            if !ticker.is_null() && PostMessageW(ticker, CHANGED, 0, 0) != 0 {
                QUEUED.set(true);
            }
        }
    }
}

pub struct Watch([HWINEVENTHOOK; 2]);

impl Watch {
    pub fn install(ticker: HWND) -> Self {
        TICKER.set(ticker);
        // The regular timer still checks placement if Windows declines a hook.
        let listen = |first, last| unsafe {
            SetWinEventHook(
                first,
                last,
                null_mut(),
                Some(changed),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            )
        };
        Self([
            listen(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
            listen(EVENT_OBJECT_SHOW, EVENT_OBJECT_REORDER),
        ])
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        TICKER.set(null_mut());
        QUEUED.set(false);
        for hook in self.0 {
            if !hook.is_null() {
                unsafe {
                    UnhookWinEvent(hook);
                }
            }
        }
    }
}

#[derive(Default)]
pub struct Transitions {
    missing_since: Option<Instant>,
    settle_until: Option<Instant>,
}

impl Transitions {
    // Explorer can reorder the taskbar again during the flyout animation.
    // Only sample at frame speed for the short duration of the transition.
    pub fn begin(&mut self, ticker: HWND, now: Instant) {
        if self.settle_until.is_none() {
            unsafe {
                SetTimer(ticker, TRANSITION_TIMER, 16, None);
            }
        }
        self.settle_until = Some(now + SETTLE_TIME);
    }

    pub fn placement(
        &mut self,
        ticker: HWND,
        previous: Option<Bounds>,
        measured: Option<Bounds>,
        now: Instant,
    ) -> Option<Bounds> {
        // A refresh also catches up with events consumed by a modal menu.
        QUEUED.set(false);
        if self.settle_until.is_some_and(|until| now >= until) {
            unsafe {
                KillTimer(ticker, TRANSITION_TIMER);
            }
            self.settle_until = None;
        }
        if measured.is_none() && previous.is_some() && self.missing_since.is_none() {
            self.begin(ticker, now);
        }
        self.stable_bounds(previous, measured, now)
    }

    fn stable_bounds(
        &mut self,
        previous: Option<Bounds>,
        measured: Option<Bounds>,
        now: Instant,
    ) -> Option<Bounds> {
        // A single missing sample is common during foreground hand-offs.
        if measured.is_some() {
            self.missing_since = None;
        } else if previous.is_some()
            && now.duration_since(*self.missing_since.get_or_insert(now)) < HIDE_DELAY
        {
            return previous;
        }
        measured
    }
}

pub fn restore_order(ticker: HWND, bounds: Bounds) {
    let pt = POINT {
        x: bounds.x + bounds.width / 2,
        y: bounds.y + bounds.height / 2,
    };
    unsafe {
        let above = GetAncestor(WindowFromPoint(pt), GA_ROOT);
        // Only correct occlusion by Explorer. Never steal focus or raise the
        // widget over an unrelated menu or application.
        if !above.is_null() && above != ticker && above == FindWindowW(w!("Shell_TrayWnd"), null())
        {
            SetWindowPos(
                ticker,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suppresses_temporary_loss_but_hides_on_sustained_fullscreen() {
        let b = Some(Bounds {
            x: 1348,
            y: 1027,
            width: 188,
            height: 45,
            scale: 1.25,
            solid: false,
        });
        let mut state = Transitions::default();
        let at = |millis| Duration::from_millis(millis);
        let start = Instant::now();
        assert_eq!(state.stable_bounds(None, None, start), None);
        assert_eq!(state.stable_bounds(b, None, start), b);
        assert_eq!(state.stable_bounds(b, None, start + at(65)), b);
        assert_eq!(state.stable_bounds(b, b, start + at(90)), b);
        assert_eq!(state.stable_bounds(b, None, start + at(150)), b);
        assert_eq!(state.stable_bounds(b, None, start + at(300)), None);
        assert_eq!(state.stable_bounds(None, b, start + at(305)), b);
    }
}

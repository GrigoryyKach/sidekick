//! Win32 helpers: capture exclusion, tool-window style, show/hide, global hotkeys.

use crate::events::{Event, Hotkey};
use crossbeam_channel::Sender;
use std::sync::atomic::{AtomicIsize, Ordering};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, RegisterHotKey,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::PCWSTR;

static HWND_VAL: AtomicIsize = AtomicIsize::new(0);

fn hwnd() -> Option<HWND> {
    let v = HWND_VAL.load(Ordering::Relaxed);
    (v != 0).then(|| HWND(v as *mut _))
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Finds our window by its (invisible) unique title and applies the overlay styles.
/// Returns true once the window was found.
pub fn init_window(title: &str) -> bool {
    let t = wide(title);
    let Ok(h) = (unsafe { FindWindowW(PCWSTR::null(), PCWSTR(t.as_ptr())) }) else {
        return false;
    };
    if h.0.is_null() {
        return false;
    }
    HWND_VAL.store(h.0 as isize, Ordering::Relaxed);
    unsafe {
        // Excluded from screen capture / screen sharing (Windows 10 2004+).
        if std::env::var_os("SIDEKICK_SHOW_IN_CAPTURE").is_none() {
            let _ = SetWindowDisplayAffinity(h, WDA_EXCLUDEFROMCAPTURE);
        }
        apply_styles(h);
        // No caption means no caption painting: Windows would otherwise draw the title bar's text and buttons,
        // faintly, over the transparent window whenever its activation changes. The title was only needed to
        // find the window, so it goes, and the window procedure below keeps the frame from being painted.
        let empty = wide("");
        let _ = SetWindowTextW(h, PCWSTR(empty.as_ptr()));
        if ORIG_PROC.load(Ordering::Relaxed) == 0 {
            let old = SetWindowLongPtrW(h, GWLP_WNDPROC, frame_proc as *const () as usize as isize);
            ORIG_PROC.store(old, Ordering::Relaxed);
        }
    }
    true
}

static ORIG_PROC: AtomicIsize = AtomicIsize::new(0);

/// Window procedure in front of winit's: WM_NCACTIVATE gets an lParam of -1, which makes Windows change the
/// activation state without redrawing the frame (its caption buttons and title).
/// Sizing from the corner grip and everything else go to winit unchanged.
unsafe extern "system" fn frame_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // winit has to see WM_NCACTIVATE (it tracks the active state there and reports focus to egui), so the message
    // goes to its procedure, only with the lParam that stops the frame from being redrawn.
    let lp = if msg == WM_NCACTIVATE { LPARAM(-1) } else { lp };
    let orig = ORIG_PROC.load(Ordering::Relaxed);
    unsafe { CallWindowProcW(std::mem::transmute::<isize, WNDPROC>(orig), h, msg, wp, lp) }
}

/// Window styles that must not be there: a caption, a system menu and the minimize and maximize boxes. winit
/// leaves them on a window without decorations, and with the tool-window extended style Windows (DWM) draws the
/// caption buttons of a tool window, a small red close button included, on the transparent window's top right
/// corner. Resizing from the corner grip (`BeginResize`) only needs the sizing frame, which stays.
const UNWANTED_STYLE: isize = (WS_CAPTION.0 | WS_SYSMENU.0 | WS_MINIMIZEBOX.0 | WS_MAXIMIZEBOX.0) as isize;

/// The bits of `style` that are not wanted.
fn unwanted_style(style: isize) -> isize {
    style & UNWANTED_STYLE
}

/// Tool window (no taskbar button, not in Alt+Tab), always on top, and none of the unwanted styles. Returns true
/// when something had to be put back. The window is not moved, resized, activated or repainted by it, except for
/// the one frame change that makes Windows read the new styles.
fn apply_styles(h: HWND) -> bool {
    unsafe {
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
        let style = GetWindowLongPtrW(h, GWL_STYLE);
        let ex_ok = ex & WS_EX_TOOLWINDOW.0 as isize != 0 && ex & WS_EX_APPWINDOW.0 as isize == 0;
        let style_ok = unwanted_style(style) == 0;
        if ex_ok && style_ok {
            return false;
        }
        if !ex_ok {
            let ex = (ex | WS_EX_TOOLWINDOW.0 as isize) & !(WS_EX_APPWINDOW.0 as isize);
            SetWindowLongPtrW(h, GWL_EXSTYLE, ex);
        }
        if !style_ok {
            SetWindowLongPtrW(h, GWL_STYLE, style & !UNWANTED_STYLE);
        }
        let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED);
        true
    }
}

/// winit re-applies its own window styles on some events; put ours back if they got lost.
pub fn ensure_tool_window() {
    let Some(h) = hwnd() else { return };
    apply_styles(h);
}

pub fn is_capture_excluded() -> bool {
    let Some(h) = hwnd() else { return false };
    let mut aff = 0u32;
    unsafe { GetWindowDisplayAffinity(h, &mut aff).is_ok() && aff == WDA_EXCLUDEFROMCAPTURE.0 }
}

pub fn is_visible() -> bool {
    hwnd().map(|h| unsafe { IsWindowVisible(h).as_bool() }).unwrap_or(true)
}

pub fn set_visible(v: bool) {
    if let Some(h) = hwnd() {
        unsafe {
            let _ = ShowWindow(h, if v { SW_SHOWNOACTIVATE } else { SW_HIDE });
        }
    }
}

const KEYS: &[(i32, u32, Hotkey)] = &[
    (1, 0x20, Hotkey::AskScreen),     // Space
    (2, 0x0D, Hotkey::AskTranscript), // Enter
    (3, 0x48, Hotkey::ToggleVisible), // H
    (4, 0x54, Hotkey::ToggleClickThrough), // T
    (5, 0x4C, Hotkey::ToggleListen),  // L
    (6, 0x4E, Hotkey::NewChat),       // N
    (7, 0x21, Hotkey::ScrollUp),      // PgUp
    (8, 0x22, Hotkey::ScrollDown),    // PgDn
    (11, 0x31, Hotkey::Monitor(0)),   // 1
    (12, 0x32, Hotkey::Monitor(1)),   // 2
    (13, 0x33, Hotkey::Monitor(2)),   // 3
    (14, 0x34, Hotkey::Monitor(3)),   // 4
];

/// Key combinations shown in the help card; the descriptions live in `strings.rs`, in the same order.
pub const HOTKEY_KEYS: [&str; 8] = [
    "Ctrl+Shift+Space",
    "Ctrl+Shift+Enter",
    "Ctrl+Shift+H",
    "Ctrl+Shift+T",
    "Ctrl+Shift+L",
    "Ctrl+Shift+N",
    "Ctrl+Shift+PgUp/PgDn",
    "Ctrl+Shift+1..4",
];

/// Registers global hotkeys on a dedicated thread with its own message loop.
pub fn spawn_hotkeys(tx: Sender<Event>, ctx: eframe::egui::Context) {
    std::thread::spawn(move || unsafe {
        let mut failed = vec![];
        for &(id, vk, _) in KEYS {
            if RegisterHotKey(None, id, MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT, vk).is_err() {
                failed.push(id);
            }
        }
        if !failed.is_empty() {
            let _ = tx.send(Event::Log(format!(
                "could not register hotkeys (taken by another application): {failed:?}"
            )));
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.message == WM_HOTKEY {
                let id = msg.wParam.0 as i32;
                if let Some(&(_, _, hk)) = KEYS.iter().find(|k| k.0 == id) {
                    match hk {
                        // Handled right here: a hidden window may not get repaints.
                        Hotkey::ToggleVisible => set_visible(!is_visible()),
                        Hotkey::AskScreen | Hotkey::AskTranscript => {
                            set_visible(true);
                            let _ = tx.send(Event::Hotkey(hk));
                        }
                        _ => {
                            let _ = tx.send(Event::Hotkey(hk));
                        }
                    }
                    ctx.request_repaint();
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caption_and_system_menu_are_unwanted_but_the_sizing_frame_stays() {
        let winit_style = (WS_CAPTION.0 | WS_SYSMENU.0 | WS_MINIMIZEBOX.0 | WS_MAXIMIZEBOX.0 | WS_THICKFRAME.0 | WS_VISIBLE.0 | WS_CLIPSIBLINGS.0) as isize;
        let left = winit_style & !unwanted_style(winit_style);
        assert_eq!(left, (WS_THICKFRAME.0 | WS_VISIBLE.0 | WS_CLIPSIBLINGS.0) as isize);
        assert_eq!(unwanted_style(left), 0);
        // WS_CAPTION is WS_BORDER and WS_DLGFRAME together: both go.
        assert_eq!(unwanted_style(WS_BORDER.0 as isize) & WS_BORDER.0 as isize, WS_BORDER.0 as isize);
    }
}

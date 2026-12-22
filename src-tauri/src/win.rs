//! Everything that makes one window behave like part of the desktop.
//!
//! All notes are drawn in a single transparent window (the "surface") that covers the
//! work area. A window region limits it to the notes, so clicks anywhere else reach the
//! real desktop.

use serde::{Deserialize, Serialize};
use std::sync::OnceLock;
use tauri::{AppHandle, Emitter};
use windows::core::{w, BOOL, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CombineRgn, CreateRectRgn, DeleteObject, EnumDisplayMonitors, GetMonitorInfoW, SetWindowRgn, HDC, HMONITOR,
    MONITORINFO, RGN_OR,
};
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::*;

static APP: OnceLock<AppHandle> = OnceLock::new();
static TASKBAR_CREATED: OnceLock<u32> = OnceLock::new();
const WM_RELAYOUT: u32 = WM_APP + 77;

#[derive(Serialize, Deserialize, Clone, Copy, Debug)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

#[derive(Serialize, Clone)]
pub struct Areas {
    /// Top-left of the surface, in physical virtual-desktop pixels.
    pub origin: (i32, i32),
    /// Usable area of each monitor (taskbar excluded), primary first.
    pub monitors: Vec<Rect>,
}

pub fn areas() -> Areas {
    unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> BOOL {
        let out = &mut *(out.0 as *mut Vec<(bool, RECT)>);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if GetMonitorInfoW(m, &mut info).as_bool() {
            out.push((info.dwFlags & MONITORINFOF_PRIMARY != 0, info.rcWork));
        }
        true.into()
    }
    let mut found: Vec<(bool, RECT)> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut found as *mut _ as isize));
    }
    found.sort_by_key(|(primary, _)| !primary);
    let monitors: Vec<Rect> = found
        .iter()
        .map(|(_, r)| Rect { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top })
        .collect();
    let origin = (
        monitors.iter().map(|m| m.x).min().unwrap_or(0),
        monitors.iter().map(|m| m.y).min().unwrap_or(0),
    );
    Areas { origin, monitors }
}

/// Position and size of the surface, in physical pixels.
pub fn surface_rect() -> (i32, i32, i32, i32) {
    let a = areas();
    let right = a.monitors.iter().map(|m| m.x + m.w).max().unwrap_or(800);
    let bottom = a.monitors.iter().map(|m| m.y + m.h).max().unwrap_or(600);
    // One pixel short, so Windows never mistakes the surface for a full-screen app
    // (which would switch on Do Not Disturb) when the taskbar is set to auto-hide.
    (a.origin.0, a.origin.1, right - a.origin.0, bottom - a.origin.1 - 1)
}

fn fit_to_desktop(hwnd: HWND) {
    let (x, y, w, h) = surface_rect();
    unsafe {
        let _ = SetWindowPos(hwnd, Some(HWND_BOTTOM), x, y, w, h, SWP_NOACTIVATE | SWP_FRAMECHANGED);
    }
}

/// Being owned by the desktop window keeps the surface visible through "Show desktop".
pub fn attach_to_desktop(hwnd: HWND) {
    unsafe {
        if let Ok(progman) = FindWindowW(w!("Progman"), PCWSTR::null()) {
            SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, progman.0 as isize);
        }
    }
}

unsafe extern "system" fn surface_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    match msg {
        // The whole "never on top" guarantee: any attempt to restack goes to the bottom.
        WM_WINDOWPOSCHANGING => {
            let pos = &mut *(lp.0 as *mut WINDOWPOS);
            pos.hwndInsertAfter = HWND_BOTTOM;
            pos.flags &= !SWP_NOZORDER;
        }
        // A window with a region gets the classic frame painted along its edges. There is
        // no frame here: the page fills the window.
        WM_NCCALCSIZE | WM_NCPAINT => return LRESULT(0),
        WM_NCACTIVATE => return LRESULT(1),
        WM_SYSCOMMAND if matches!((wp.0 & 0xFFF0) as u32, SC_MINIMIZE | SC_MAXIMIZE | SC_CLOSE) => {
            return LRESULT(0);
        }
        WM_QUERYENDSESSION => {
            if let Some(app) = APP.get() {
                let _ = app.emit_to("surface", "flush", false);
            }
        }
        WM_DISPLAYCHANGE | WM_DPICHANGED => {
            let _ = PostMessageW(Some(hwnd), WM_RELAYOUT, WPARAM(0), LPARAM(0));
        }
        WM_SETTINGCHANGE if wp.0 as u32 == SPI_SETWORKAREA.0 => {
            let _ = PostMessageW(Some(hwnd), WM_RELAYOUT, WPARAM(0), LPARAM(0));
        }
        WM_SETTINGCHANGE if wp.0 as u32 == SPI_SETDESKWALLPAPER.0 => {
            if let Some(app) = APP.get() {
                let _ = app.emit_to("surface", "wallpaper", ());
            }
        }
        WM_RELAYOUT => {
            fit_to_desktop(hwnd);
            if let Some(app) = APP.get() {
                let _ = app.emit_to("surface", "areas", areas());
            }
            return LRESULT(0);
        }
        m if Some(&m) == TASKBAR_CREATED.get() => {
            attach_to_desktop(hwnd);
            let _ = PostMessageW(Some(hwnd), WM_RELAYOUT, WPARAM(0), LPARAM(0));
        }
        _ => {}
    }
    DefSubclassProc(hwnd, msg, wp, lp)
}

/// Must run on the thread that owns the window.
pub fn make_surface(app: &AppHandle, hwnd: HWND) {
    let _ = APP.set(app.clone());
    unsafe {
        TASKBAR_CREATED.get_or_init(|| RegisterWindowMessageW(w!("TaskbarCreated")));
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let ex = (ex | WS_EX_TOOLWINDOW.0 as isize) & !(WS_EX_APPWINDOW.0 as isize);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex);
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        let frame = WS_CAPTION | WS_THICKFRAME | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX;
        SetWindowLongPtrW(hwnd, GWL_STYLE, (style & !(frame.0 as isize)) | WS_POPUP.0 as isize);
        attach_to_desktop(hwnd);
        let _ = SetWindowSubclass(hwnd, Some(surface_proc), 1, 0);
        set_region(hwnd, Some(&[]));
        fit_to_desktop(hwnd);
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }
}

/// Limits the surface to `rects`. `None` lifts the limit, for the length of a drag.
pub fn set_region(hwnd: HWND, rects: Option<&[Rect]>) {
    unsafe {
        let Some(rects) = rects else {
            SetWindowRgn(hwnd, None, true);
            return;
        };
        let all = CreateRectRgn(0, 0, 0, 0);
        for r in rects {
            let one = CreateRectRgn(r.x, r.y, r.x + r.w, r.y + r.h);
            CombineRgn(Some(all), Some(all), Some(one), RGN_OR);
            let _ = DeleteObject(one.into());
        }
        // On success the system owns the region.
        if SetWindowRgn(hwnd, Some(all), true) == 0 {
            let _ = DeleteObject(all.into());
        }
    }
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Opens a web link, mail address or folder with whatever Windows uses for it.
pub fn shell_open(target: &str) {
    let t = wide(target);
    unsafe {
        ShellExecuteW(None, w!("open"), PCWSTR(t.as_ptr()), None, None, SW_SHOWNORMAL);
    }
}

const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const APPROVED: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run");
const VALUE: PCWSTR = w!("DeskNotes");

fn autostart_command() -> String {
    format!("\"{}\"", std::env::current_exe().unwrap_or_default().display())
}

fn read_value(key: PCWSTR, flags: REG_ROUTINE_FLAGS) -> Option<Vec<u8>> {
    let mut buf = vec![0u8; 2048];
    let mut len = buf.len() as u32;
    let r = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, key, VALUE, flags, None, Some(buf.as_mut_ptr().cast()), Some(&mut len))
    };
    r.is_ok().then(|| {
        buf.truncate(len as usize);
        buf
    })
}

pub fn autostart_enabled() -> bool {
    // Task Manager's Startup tab turns an entry off by writing an odd first byte here.
    let blocked = read_value(APPROVED, RRF_RT_REG_BINARY).and_then(|v| v.first().copied()).is_some_and(|b| b & 1 == 1);
    read_value(RUN, RRF_RT_REG_SZ).is_some() && !blocked
}

pub fn set_autostart(on: bool) -> Result<(), String> {
    unsafe {
        let r = if on {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, APPROVED, VALUE);
            let v = wide(&autostart_command());
            RegSetKeyValueW(HKEY_CURRENT_USER, RUN, VALUE, REG_SZ.0, Some(v.as_ptr().cast()), (v.len() * 2) as u32)
        } else if read_value(RUN, RRF_RT_REG_SZ).is_some() {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, VALUE)
        } else {
            return Ok(());
        };
        r.ok().map_err(|e| e.to_string())
    }
}

/// Repoints an existing entry when the app has been moved or reinstalled elsewhere.
pub fn refresh_autostart_path() {
    if let Some(v) = read_value(RUN, RRF_RT_REG_SZ) {
        let v: Vec<u8> = v;
        let units: Vec<u16> = v.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
        let current = String::from_utf16_lossy(&units);
        if current.trim_end_matches('\0') != autostart_command() && autostart_enabled() {
            let _ = set_autostart(true);
        }
    }
}

//! Everything that makes one window behave like part of the desktop.
//!
//! All notes are drawn in a single transparent window (the "surface") that covers the
//! work area. A window region limits it to the notes, so clicks anywhere else reach the
//! real desktop.

use crate::msix;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::OnceLock;
use tauri::{AppHandle, Emitter};
use windows::core::{w, BOOL, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CombineRgn, CreateRectRgn, DeleteObject, EnumDisplayMonitors, GetMonitorInfoW, SetWindowRgn, HDC, HMONITOR,
    MONITORINFO, RGN_OR,
};
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::*;

static APP: OnceLock<AppHandle> = OnceLock::new();
static TASKBAR_CREATED: OnceLock<u32> = OnceLock::new();
const WM_RELAYOUT: u32 = WM_APP + 77;
const RESTACK_TIMER: usize = 78;
static SURFACE: AtomicIsize = AtomicIsize::new(0);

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

/// The desktop itself: the visible Progman or WorkerW window nearest the top.
unsafe fn is_desktop(hwnd: HWND) -> bool {
    let mut name = [0u16; 16];
    let n = GetClassNameW(hwnd, &mut name) as usize;
    let name = String::from_utf16_lossy(&name[..n]);
    (name == "Progman" || name == "WorkerW") && IsWindowVisible(hwnd).as_bool()
}

unsafe fn is_topmost(hwnd: HWND) -> bool {
    GetWindowLongPtrW(hwnd, GWL_EXSTYLE) & WS_EX_TOPMOST.0 as isize != 0
}

/// What to insert `surface` after, so that it lands directly above the desktop.
/// Normally that is the bottom of the stack, but Win+D raises the desktop over the
/// other windows, and the bottom is then hidden behind it.
unsafe fn place_above_desktop(surface: HWND, is_desktop: unsafe fn(HWND) -> bool) -> HWND {
    let mut above = HWND_TOP;
    let mut next = GetWindow(surface, GW_HWNDFIRST).ok();
    // Bounded, as the stack can change while it is being walked.
    for _ in 0..5000 {
        let Some(h) = next else { break };
        if h != surface {
            if is_desktop(h) {
                // Only a topmost window can be above a topmost desktop. It stops being
                // topmost by itself once it is placed after an ordinary window again.
                return if is_topmost(h) { HWND_TOPMOST } else { above };
            }
            above = h;
        }
        next = GetWindow(h, GW_HWNDNEXT).ok();
    }
    HWND_BOTTOM
}

unsafe fn restack(pos: &mut WINDOWPOS, is_desktop: unsafe fn(HWND) -> bool) {
    let place = place_above_desktop(pos.hwnd, is_desktop);
    if place != HWND_TOPMOST {
        pos.hwndInsertAfter = place;
        pos.flags &= !SWP_NOZORDER;
    } else if pos.hwndInsertAfter != HWND_TOPMOST {
        // Windows does not accept a switch to topmost here, only in the call itself:
        // stay put, touch_order does it.
        pos.flags |= SWP_NOZORDER;
    }
    // The desktop owns the surface and would otherwise be moved along with it.
    pos.flags |= SWP_NOOWNERZORDER;
}

/// Another window came to the front, which may mean the desktop was raised or lowered.
unsafe extern "system" fn on_foreground(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    let surface = HWND(SURFACE.load(Ordering::Relaxed) as *mut _);
    touch_order(surface, is_desktop);
    // Once more when Windows has finished rearranging.
    SetTimer(Some(surface), RESTACK_TIMER, 300, None);
}

unsafe fn touch_order(surface: HWND, is_desktop: unsafe fn(HWND) -> bool) {
    let place = place_above_desktop(surface, is_desktop);
    let _ = SetWindowPos(surface, Some(place), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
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
        // The whole "never on top" guarantee: any attempt to restack ends directly above the desktop.
        WM_WINDOWPOSCHANGING => {
            restack(&mut *(lp.0 as *mut WINDOWPOS), is_desktop);
        }
        WM_TIMER if wp.0 == RESTACK_TIMER => {
            let _ = KillTimer(Some(hwnd), RESTACK_TIMER);
            touch_order(hwnd, is_desktop);
            return LRESULT(0);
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
        set_region(hwnd, &[]);
        fit_to_desktop(hwnd);
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        SURFACE.store(hwnd.0 as isize, Ordering::Relaxed);
        SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(on_foreground), 0, 0, WINEVENT_OUTOFCONTEXT,
        );
    }
}

/// Limits the surface to `rects`.
pub fn set_region(hwnd: HWND, rects: &[Rect]) {
    unsafe {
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
    if msix::packaged() {
        return msix::autostart_enabled();
    }
    // Task Manager's Startup tab turns an entry off by writing an odd first byte here.
    let blocked = read_value(APPROVED, RRF_RT_REG_BINARY).and_then(|v| v.first().copied()).is_some_and(|b| b & 1 == 1);
    read_value(RUN, RRF_RT_REG_SZ).is_some() && !blocked
}

pub fn set_autostart(on: bool) -> Result<(), String> {
    if msix::packaged() {
        return msix::set_autostart(on);
    }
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
    if msix::packaged() {
        return;
    }
    if let Some(v) = read_value(RUN, RRF_RT_REG_SZ) {
        let v: Vec<u8> = v;
        let units: Vec<u16> = v.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
        let current = String::from_utf16_lossy(&units);
        if current.trim_end_matches('\0') != autostart_command() && autostart_enabled() {
            let _ = set_autostart(true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    unsafe fn title(h: HWND) -> String {
        let mut b = [0u16; 32];
        let n = GetWindowTextW(h, &mut b) as usize;
        String::from_utf16_lossy(&b[..n])
    }
    unsafe fn fake_desktop(h: HWND) -> bool {
        title(h) == "t-desktop"
    }
    unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM, _: usize, old: usize) -> LRESULT {
        if m == WM_WINDOWPOSCHANGING {
            let pos = &mut *(l.0 as *mut WINDOWPOS);
            if old == 1 {
                pos.hwndInsertAfter = HWND_BOTTOM;
                pos.flags &= !SWP_NOZORDER;
            } else {
                restack(pos, fake_desktop);
            }
        }
        DefSubclassProc(h, m, w, l)
    }
    unsafe fn window(name: PCWSTR, owner: Option<HWND>) -> HWND {
        // Far off screen and never activated.
        CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, w!("Static"), name, WS_POPUP | WS_VISIBLE,
            -30000, -30000, 5, 5, owner, None, None, None,
        )
        .unwrap()
    }
    unsafe fn order(of: HWND) -> Vec<String> {
        let mut v = Vec::new();
        let mut next = GetWindow(of, GW_HWNDFIRST).ok();
        while let Some(h) = next {
            let t = title(h);
            if t.starts_with("t-") {
                v.push(t);
            }
            next = GetWindow(h, GW_HWNDNEXT).ok();
        }
        v
    }
    unsafe fn put(h: HWND, after: HWND) {
        SetWindowPos(h, Some(after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE).unwrap();
    }

    /// A window with its own thread and message loop, as Explorer's desktop has.
    fn desktop_thread() -> (HWND, std::sync::mpsc::Sender<Box<dyn FnOnce(HWND) + Send>>, std::thread::JoinHandle<()>) {
        let (tx, rx) = std::sync::mpsc::channel::<Box<dyn FnOnce(HWND) + Send>>();
        let (made, wait) = std::sync::mpsc::channel::<isize>();
        let t = std::thread::spawn(move || unsafe {
            let h = window(w!("t-desktop"), None);
            made.send(h.0 as isize).unwrap();
            loop {
                pump();
                match rx.try_recv() {
                    Ok(job) => job(h),
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => break,
                    _ => std::thread::sleep(std::time::Duration::from_millis(1)),
                }
            }
            let _ = DestroyWindow(h);
        });
        (HWND(wait.recv().unwrap() as *mut _), tx, t)
    }
    unsafe fn pump() {
        let mut m = MSG::default();
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
            DispatchMessageW(&m);
        }
    }
    unsafe fn settle() {
        for _ in 0..40 {
            pump();
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }
    unsafe fn scenario(old: usize, raise: HWND, flags: SET_WINDOW_POS_FLAGS) -> [Vec<String>; 3] {
        let (desktop, tx, t) = desktop_thread();
        let run = |after: HWND, flags: SET_WINDOW_POS_FLAGS| {
            let after = after.0 as isize;
            tx.send(Box::new(move |h| {
                let _ = SetWindowPos(h, Some(HWND(after as *mut _)), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | flags);
            })).unwrap();
            settle();
        };
        let app = window(w!("t-app"), None);
        let notes = window(w!("t-notes"), Some(desktop));
        let _ = SetWindowSubclass(notes, Some(proc), 1, old);
        let fix = || if old == 0 { touch_order(notes, fake_desktop); settle() };
        run(HWND_BOTTOM, flags);
        fix();
        run(raise, flags);
        fix();
        let raised = order(notes);
        // A click on a note tries to bring it to the front.
        put(notes, HWND_TOP);
        settle();
        let touched = order(notes);
        if raise == HWND_TOPMOST {
            run(HWND_NOTOPMOST, flags);
        }
        run(HWND_BOTTOM, flags);
        put(app, HWND_TOP);
        fix();
        let lowered = order(notes);
        assert!(old == 1 || !is_topmost(notes));
        let _ = DestroyWindow(notes);
        let _ = DestroyWindow(app);
        drop(tx);
        t.join().unwrap();
        [raised, touched, lowered]
    }

    #[test]
    fn notes_stay_directly_above_the_desktop() {
        unsafe {
            let mut bad = 0;
            for raise in [HWND_TOP, HWND_TOPMOST] {
                // Not covered: SWP_NOOWNERZORDER, which moves the desktop without its notes.
                for flags in [SET_WINDOW_POS_FLAGS(0), SWP_NOSENDCHANGING, SWP_ASYNCWINDOWPOS] {
                    let old = scenario(1, raise, flags);
                    let new = scenario(0, raise, flags);
                    let up = ["t-notes", "t-desktop", "t-app"];
                    let ok = new[0] == up && new[1] == up && new[2] == ["t-app", "t-notes", "t-desktop"];
                    bad += !ok as i32;
                    println!("CASE raise={} flags={:x} ok={ok}\n   old {old:?}\n   new {new:?}", raise.0 as isize, flags.0);
                }
            }
            assert_eq!(bad, 0);
        }
    }
}

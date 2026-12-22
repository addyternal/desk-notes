//! What the desktop looks like behind the notes, so they can show it as frosted glass.

use crate::win::Rect;
use serde::Serialize;
use std::os::windows::fs::MetadataExt;
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED};
use windows::Win32::UI::Shell::{DesktopWallpaper, IDesktopWallpaper};

#[derive(Serialize)]
pub struct Screen {
    /// Whole monitor, in physical virtual-desktop pixels.
    pub rect: Rect,
    /// Empty when the desktop is a plain colour.
    pub path: String,
}

#[derive(Serialize, Default)]
pub struct Wallpaper {
    pub monitors: Vec<Screen>,
    /// DESKTOP_WALLPAPER_POSITION: 0 centre, 1 tile, 2 stretch, 3 fit, 4 fill, 5 span.
    pub position: i32,
    pub color: String,
    /// Changes whenever anything above, or the picture itself, does.
    pub stamp: String,
}

pub fn current() -> Wallpaper {
    read().unwrap_or_default()
}

unsafe fn take(s: PWSTR) -> String {
    let text = s.to_string().unwrap_or_default();
    CoTaskMemFree(Some(s.0.cast()));
    text
}

fn read() -> windows::core::Result<Wallpaper> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let w: IDesktopWallpaper = CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL)?;
        let position = w.GetPosition()?.0;
        let c = w.GetBackgroundColor()?.0;
        let color = format!("rgb({},{},{})", c & 255, (c >> 8) & 255, (c >> 16) & 255);
        let mut stamp = format!("{position}{color}");
        let mut monitors = Vec::new();
        for i in 0..w.GetMonitorDevicePathCount()? {
            let id = w.GetMonitorDevicePathAt(i)?;
            // Fails for monitors that are known but not connected.
            if let Ok(r) = w.GetMonitorRECT(PCWSTR(id.0)) {
                let path = w.GetWallpaper(PCWSTR(id.0)).map(|p| take(p)).unwrap_or_default();
                let written = std::fs::metadata(&path).map_or(0, |m| m.last_write_time());
                let rect = Rect { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top };
                stamp += &format!("|{path}{written}{rect:?}");
                monitors.push(Screen { rect, path });
            }
            CoTaskMemFree(Some(id.0.cast()));
        }
        Ok(Wallpaper { monitors, position, color, stamp })
    }
}

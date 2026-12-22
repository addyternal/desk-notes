//! A picture of the notes, shown from the moment the app starts until the live ones are
//! up. The browser engine needs around a second to start, and several after a reboot.

use crate::win::{self, wide};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicIsize, Ordering};
use tauri::{image::Image, WebviewWindow};
use webview2_com::{CapturePreviewCompletedHandler, Microsoft::Web::WebView2::Win32::COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, POINT, SIZE};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{IStream, STREAM_SEEK_SET};
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::Win32::UI::WindowsAndMessaging::*;

static WINDOW: AtomicIsize = AtomicIsize::new(0);

fn file(dir: &Path) -> PathBuf {
    dir.join("startup.png")
}

/// Shows the last picture, unless the screen has changed since. Call on the UI thread.
pub fn show(dir: &Path) {
    let Ok(picture) = Image::from_path(file(dir)) else { return };
    let (x, y, w, h) = win::surface_rect();
    let (pw, ph) = (picture.width() as i32, picture.height() as i32);
    if (pw - w).abs() > 2 || (ph - h).abs() > 2 {
        return;
    }
    unsafe {
        // Clicks pass through to the desktop, and it can never take the focus.
        let ex = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let class = w!("Static");
        let Ok(hwnd) = CreateWindowExW(ex, class, PCWSTR(wide("").as_ptr()), WS_POPUP, x, y, pw, ph, None, None, None, None)
        else {
            return;
        };
        win::attach_to_desktop(hwnd);
        if paint(hwnd, &picture, x, y).is_none() {
            let _ = DestroyWindow(hwnd);
            return;
        }
        let flags = SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW;
        let _ = SetWindowPos(hwnd, Some(HWND_BOTTOM), 0, 0, 0, 0, flags);
        WINDOW.store(hwnd.0 as isize, Ordering::SeqCst);
    }
}

unsafe fn paint(hwnd: HWND, picture: &Image, x: i32, y: i32) -> Option<()> {
    let (w, h) = (picture.width() as i32, picture.height() as i32);
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h, // top row first
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    let dc = CreateCompatibleDC(None);
    let mut bits = std::ptr::null_mut();
    let bitmap = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0);
    let done = bitmap.ok().and_then(|bitmap| {
        let pixels = std::slice::from_raw_parts_mut(bits.cast::<u8>(), (w * h * 4) as usize);
        for (to, from) in pixels.chunks_exact_mut(4).zip(picture.rgba().chunks_exact(4)) {
            let a = from[3] as u16;
            let mix = |c: u8| (c as u16 * a / 255) as u8;
            to.copy_from_slice(&[mix(from[2]), mix(from[1]), mix(from[0]), from[3]]);
        }
        let old = SelectObject(dc, bitmap.into());
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
            ..Default::default()
        };
        let (at, size, zero) = (POINT { x, y }, SIZE { cx: w, cy: h }, POINT::default());
        let r = UpdateLayeredWindow(
            hwnd, None, Some(&at), Some(&size), Some(dc), Some(&zero), COLORREF(0), Some(&blend), ULW_ALPHA,
        );
        SelectObject(dc, old);
        let _ = DeleteObject(bitmap.into());
        r.ok()
    });
    let _ = DeleteDC(dc);
    done
}

/// Removes the picture. The live notes are in the same place by now.
pub fn hide(window: &WebviewWindow) {
    let _ = window.run_on_main_thread(|| {
        let hwnd = WINDOW.swap(0, Ordering::SeqCst);
        if hwnd != 0 {
            unsafe {
                let _ = DestroyWindow(HWND(hwnd as *mut _));
            }
        }
    });
}

/// Takes a new picture of the notes for the next start, and waits until it is saved.
/// Not to be called on the UI thread, which does the work.
pub fn take(window: &WebviewWindow, dir: &Path) {
    let path = file(dir);
    let (saved, wait) = std::sync::mpsc::channel::<()>();
    let _ = window.with_webview(move |webview| unsafe {
        let Ok(core) = webview.controller().CoreWebView2() else { return };
        let Some(stream) = SHCreateMemStream(None) else { return };
        let filled = stream.clone();
        let done = CapturePreviewCompletedHandler::create(Box::new(move |result| {
            let saved = saved;
            result?;
            if let Some(png) = read(&filled) {
                std::thread::spawn(move || {
                    // Swapped in whole, so a crash cannot leave half a picture.
                    let new = path.with_extension("tmp");
                    if std::fs::write(&new, png).is_ok() {
                        let _ = std::fs::rename(&new, &path);
                    }
                    drop(saved);
                });
            }
            Ok(())
        }));
        let _ = core.CapturePreview(COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG, &stream, &done);
    });
    // Ends when the sender is dropped, whether that is after saving or after a failure.
    let _ = wait.recv_timeout(std::time::Duration::from_secs(1));
}

unsafe fn read(stream: &IStream) -> Option<Vec<u8>> {
    stream.Seek(0, STREAM_SEEK_SET, None).ok()?;
    let mut all = Vec::new();
    let mut chunk = vec![0u8; 1 << 16];
    loop {
        let mut n = 0;
        stream.Read(chunk.as_mut_ptr().cast(), chunk.len() as u32, Some(&mut n)).ok().ok()?;
        if n == 0 {
            return (!all.is_empty()).then_some(all);
        }
        all.extend_from_slice(&chunk[..n as usize]);
    }
}

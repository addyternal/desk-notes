//! The notes manager window. There is only ever one: it is built once, shortly after the
//! notes are up, and from then on shown and hidden. That makes opening it immediate.

use crate::{is_app_url, with_profile};
use std::sync::Mutex;
use tauri::window::{Effect, EffectsBuilder};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

const LABEL: &str = "manager";

#[derive(Default)]
struct State {
    created: bool,
    loaded: bool,
    notes_shown: bool,
    wanted: bool,
    visible: bool,
}

#[derive(Default)]
pub struct NotesManager(Mutex<State>);

fn with<T>(app: &AppHandle, f: impl FnOnce(&mut State) -> T) -> T {
    f(&mut app.state::<NotesManager>().0.lock().unwrap())
}

/// Shows the manager as soon as it can be: loaded, and not before the notes it lists.
pub fn show(app: &AppHandle) {
    with(app, |s| s.wanted = true);
    prepare(app);
    show_if_ready(app);
}

/// Builds the window, hidden. Any number of calls build one window.
pub fn prepare(app: &AppHandle) {
    if with(app, |s| std::mem::replace(&mut s.created, true)) {
        return;
    }
    let app = app.clone();
    // Windows must not be created inside an event handler on Windows.
    std::thread::spawn(move || {
        let w = WebviewWindowBuilder::new(&app, LABEL, WebviewUrl::App("manager.html".into()))
            .title("Notes manager")
            .inner_size(720.0, 620.0)
            .min_inner_size(680.0, 360.0)
            .center()
            .skip_taskbar(true)
            .minimizable(false)
            .visible(false)
            .transparent(true)
            .effects(EffectsBuilder::new().effect(Effect::Acrylic).build())
            .on_navigation(is_app_url);
        if with_profile(w).build().is_err() {
            with(&app, |s| s.created = false);
        }
    });
}

pub fn loaded(app: &AppHandle) {
    with(app, |s| s.loaded = true);
    show_if_ready(app);
}

pub fn notes_shown(app: &AppHandle) {
    with(app, |s| s.notes_shown = true);
    show_if_ready(app);
}

fn show_if_ready(app: &AppHandle) {
    if with(app, |s| s.wanted && s.loaded && s.notes_shown) {
        // The page brings its list up to date and then calls `reveal`.
        let _ = app.emit_to(LABEL, "manager-show", ());
    }
}

pub fn reveal(app: &AppHandle) {
    with(app, |s| {
        s.wanted = false;
        s.visible = true;
    });
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.show();
        let _ = w.set_focus();
    }
}

pub fn hide(app: &AppHandle) {
    with(app, |s| s.visible = false);
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.hide();
    }
}

/// Tells an open manager to reload its list. A hidden one reloads when it is shown.
pub fn changed(app: &AppHandle) {
    if with(app, |s| s.visible || s.wanted) {
        let _ = app.emit_to(LABEL, "notes-changed", ());
    }
}

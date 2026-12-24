#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod db;
mod export;
mod manager;
mod msix;
mod preview;
mod reminders;
mod wallpaper;
mod win;

use db::{Content, Db, Layout, Note, Summary};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use tauri::http::{Response, StatusCode};
use tauri::ipc::{InvokeBody, Request};
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

/// "Snap to grid" in the tray menu.
struct GridItem(CheckMenuItem<tauri::Wry>);

struct Store {
    db: Mutex<Db>,
    dir: PathBuf,
}
static QUITTING: AtomicBool = AtomicBool::new(false);

type Res<T> = Result<T, String>;

impl Store {
    fn with<T>(&self, f: impl FnOnce(&Db) -> rusqlite::Result<T>) -> Res<T> {
        let db = self.db.lock().map_err(|e| e.to_string())?;
        f(&db).map_err(|e| e.to_string())
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Boot {
    notes: Vec<Note>,
    areas: win::Areas,
    first_run: bool,
    grid: bool,
}

#[derive(Serialize, Clone)]
struct Show {
    note: Note,
    focus: bool,
}

use manager::changed;

// `(async)` moves a command off the UI thread, so disk writes never delay typing.

fn boot(app: &AppHandle) -> Res<Boot> {
    let store = app.state::<Store>();
    Ok(Boot {
        notes: store.with(|d| d.open_notes())?,
        areas: win::areas(),
        first_run: store.with(|d| d.first_time("welcomed"))?,
        grid: store.with(|d| d.flag("grid", true))?,
    })
}

/// The notes are on screen. Everything that can wait starts here, out of their way.
/// Returns the open notes again, in case one was added while the page was loading.
#[tauri::command(async)]
fn surface_ready(app: AppHandle, window: WebviewWindow, store: State<Store>) -> Res<Vec<Note>> {
    preview::hide(&window);
    manager::notes_shown(&app);
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let app = app.clone();
        std::thread::spawn(move || {
            reminders::register_app(&app.state::<Store>().dir);
            reminders::start(&app);
            if test_dir().is_none() && !cfg!(debug_assertions) {
                match app.state::<Store>().with(|d| d.first_time("autostart_offered")) {
                    Ok(true) => drop(win::set_autostart(true)),
                    _ => win::refresh_autostart_path(),
                }
            }
            std::thread::sleep(Duration::from_millis(700));
            manager::prepare(&app);
        });
    });
    store.with(|d| d.open_notes())
}

#[tauri::command(async)]
fn take_preview(window: WebviewWindow, store: State<Store>) {
    preview::take(&window, &store.dir);
}

#[tauri::command(async)]
fn create_note(app: AppHandle, store: State<Store>, bg: Option<String>) -> Res<Note> {
    let note = store.with(|d| d.create(bg.as_deref().unwrap_or("smoke")))?;
    changed(&app);
    Ok(note)
}

/// Creates a note from outside the surface (tray or manager) and shows it there.
fn create_and_show(app: &AppHandle) -> Res<()> {
    let note = create_note(app.clone(), app.state(), None)?;
    app.emit_to("surface", "note-show", Show { note, focus: true }).map_err(|e| e.to_string())
}

#[tauri::command(async)]
fn new_note(app: AppHandle) -> Res<()> {
    create_and_show(&app)
}

#[tauri::command(async)]
fn save_content(app: AppHandle, store: State<Store>, id: i64, content: Content) -> Res<i64> {
    let t = store.with(|d| d.save_content(id, &content))?;
    changed(&app);
    Ok(t)
}

#[tauri::command(async)]
fn save_layout(store: State<Store>, id: i64, layout: Layout) -> Res<()> {
    store.with(|d| d.save_layout(id, &layout))
}

#[tauri::command(async)]
fn set_open(app: AppHandle, store: State<Store>, id: i64, open: bool) -> Res<()> {
    store.with(|d| d.set_open(id, open))?;
    if open {
        if let Some(note) = store.with(|d| d.get(id))? {
            let _ = app.emit_to("surface", "note-show", Show { note, focus: true });
        }
    } else {
        let _ = app.emit_to("surface", "note-hide", id);
    }
    changed(&app);
    Ok(())
}

#[tauri::command(async)]
fn trash_note(app: AppHandle, store: State<Store>, id: i64) -> Res<()> {
    store.with(|d| d.trash(id))?;
    let _ = app.emit_to("surface", "note-hide", id);
    changed(&app);
    Ok(())
}

#[tauri::command(async)]
fn restore_note(app: AppHandle, store: State<Store>, id: i64) -> Res<()> {
    store.with(|d| d.restore(id))?;
    set_open(app.clone(), store, id, true)?;
    // A reminder that came due while the note was in the trash goes off now.
    app.state::<reminders::Bell>().wake();
    Ok(())
}

#[tauri::command(async)]
fn purge_note(app: AppHandle, store: State<Store>, id: i64) -> Res<()> {
    store.with(|d| d.purge(id))?;
    changed(&app);
    Ok(())
}

#[tauri::command(async)]
fn get_grid(store: State<Store>) -> Res<bool> {
    store.with(|d| d.flag("grid", true))
}

#[tauri::command(async)]
fn set_grid(app: AppHandle, store: State<Store>, on: bool) -> Res<()> {
    store.with(|d| d.set_flag("grid", on))?;
    // Two switches, one in the tray and one in the manager, that must agree.
    if let Some(item) = app.try_state::<GridItem>() {
        let _ = item.0.set_checked(on);
    }
    let _ = app.emit_to("manager", "grid", on);
    app.emit_to("surface", "grid", on).map_err(|e| e.to_string())
}

/// Arranges the open notes, or puts them back where they were before the last time.
#[tauri::command(async)]
fn tidy_notes(app: AppHandle, undo: bool) -> Res<()> {
    app.emit_to("surface", "tidy", undo).map_err(|e| e.to_string())
}

#[tauri::command(async)]
fn set_reminder(app: AppHandle, id: i64, at: Option<i64>) -> Res<()> {
    reminders::set(&app, id, at)
}

#[tauri::command(async)]
fn wallpaper() -> wallpaper::Wallpaper {
    wallpaper::current()
}

#[tauri::command(async)]
fn wallpaper_image(path: String) -> Res<tauri::ipc::Response> {
    // Only ever a file Windows itself names as the wallpaper.
    if !wallpaper::current().monitors.iter().any(|m| m.path == path) {
        return Err("not the wallpaper".into());
    }
    std::fs::read(path).map(tauri::ipc::Response::new).map_err(|e| e.to_string())
}

/// Asks for a folder and writes every note there. `None` when the user cancels.
#[tauri::command(async)]
fn export_notes(store: State<Store>, folder: String) -> Res<Option<usize>> {
    let Some(parent) = rfd::FileDialog::new().set_title("Export notes to").pick_folder() else {
        return Ok(None);
    };
    let dir = parent.join(folder);
    let count = export::write_all(&store.db, &dir)?;
    win::shell_open(&dir.to_string_lossy());
    Ok(Some(count))
}

#[tauri::command(async)]
fn list_notes(store: State<Store>, query: String, trash: bool) -> Res<Vec<Summary>> {
    store.with(|d| d.list(&query, trash))
}

#[tauri::command(async)]
fn save_image(store: State<Store>, request: Request) -> Res<i64> {
    let InvokeBody::Raw(data) = request.body() else {
        return Err("expected image bytes".into());
    };
    let mime = request.headers().get("x-mime").and_then(|v| v.to_str().ok()).unwrap_or("");
    if !matches!(mime, "image/png" | "image/jpeg" | "image/gif" | "image/webp") {
        return Err(format!("unsupported image type {mime}"));
    }
    store.with(|d| d.add_image(mime, data))
}

#[tauri::command]
fn set_region(window: WebviewWindow, rects: Vec<win::Rect>) -> Res<()> {
    win::set_region(window.hwnd().map_err(|e| e.to_string())?, &rects);
    Ok(())
}

#[tauri::command(async)]
fn open_link(url: String) -> Res<()> {
    let lower = url.to_ascii_lowercase();
    if ["http://", "https://", "mailto:"].iter().any(|p| lower.starts_with(p)) {
        win::shell_open(&url);
        Ok(())
    } else {
        Err("Only web and mail links can be opened".into())
    }
}

#[tauri::command(async)]
fn open_data_folder(store: State<Store>) {
    win::shell_open(&store.dir.to_string_lossy());
}

#[tauri::command(async)]
fn get_autostart() -> bool {
    win::autostart_enabled()
}

#[tauri::command(async)]
fn set_autostart(on: bool) -> Res<bool> {
    win::set_autostart(on)?;
    Ok(win::autostart_enabled())
}

#[tauri::command(async)]
fn open_manager(app: AppHandle) {
    manager::show(&app);
}

#[tauri::command(async)]
fn manager_loaded(app: AppHandle) {
    manager::loaded(&app);
}

#[tauri::command(async)]
fn manager_reveal(app: AppHandle) {
    manager::reveal(&app);
}

#[tauri::command]
fn quit(app: AppHandle) {
    QUITTING.store(true, Ordering::SeqCst);
    app.exit(0);
}

/// Lets the editors write their last keystrokes, then exits. Exits regardless after a while.
fn request_quit(app: &AppHandle) {
    let _ = app.emit_to("surface", "flush", true);
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(3000));
        quit(app);
    });
}

fn test_dir() -> Option<PathBuf> {
    // Set only by the end-to-end check: a throwaway data folder, and no autostart entry.
    std::env::var_os("DESKNOTES_DATA_DIR").map(PathBuf::from)
}

type Builder<'a> = WebviewWindowBuilder<'a, tauri::Wry, AppHandle>;

/// A test copy needs its own browser profile to run beside the real app.
fn with_profile(b: Builder) -> Builder {
    match test_dir() {
        Some(d) => b.data_directory(d.join("webview")),
        None => b,
    }
}

fn is_app_url(url: &tauri::Url) -> bool {
    url.host_str() == Some("tauri.localhost") || (cfg!(debug_assertions) && url.host_str() == Some("localhost"))
}

fn show_surface(app: &AppHandle) -> tauri::Result<()> {
    // The notes travel with the page, which saves it from having to ask for them.
    let boot = boot(app).and_then(|b| serde_json::to_string(&b).map_err(|e| e.to_string()));
    let boot = boot.unwrap_or_else(|e| format!("{{\"error\":{}}}", serde_json::Value::from(e)));
    let w = WebviewWindowBuilder::new(app, "surface", WebviewUrl::App("index.html".into()))
        .title("Desk Notes")
        // Without this Windows keeps a white image behind the page, and can show it.
        .no_redirection_bitmap(true)
        .initialization_script(format!("window.__BOOT = {boot}"))
        .transparent(true)
        .decorations(false)
        .shadow(false)
        .resizable(false)
        .minimizable(false)
        .maximizable(false)
        .skip_taskbar(true)
        .focused(false)
        .visible(false)
        // Off, so that images dropped on a note reach the editor.
        .disable_drag_drop_handler()
        .on_navigation(is_app_url);
    let w = with_profile(w).build()?;
    let app = app.clone();
    w.clone().run_on_main_thread(move || {
        if let Ok(hwnd) = w.hwnd() {
            win::make_surface(&app, hwnd);
        }
    })
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let item = |id: &str, text: &str| MenuItem::with_id(app, id, text, true, None::<&str>);
    let on = app.state::<Store>().with(|d| d.flag("grid", true)).unwrap_or(true);
    let grid = CheckMenuItem::with_id(app, "grid", "Snap to grid", true, on, None::<&str>)?;
    app.manage(GridItem(grid.clone()));
    let menu = Menu::with_items(
        app,
        &[
            &item("new", "New note")?,
            &item("manager", "Notes manager")?,
            &PredefinedMenuItem::separator(app)?,
            &grid,
            &item("tidy", "Tidy up notes")?,
            &PredefinedMenuItem::separator(app)?,
            &item("quit", "Quit")?,
        ],
    )?;
    TrayIconBuilder::with_id("tray")
        .icon(app.default_window_icon().expect("the icon is bundled").clone())
        .tooltip("Desk Notes")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, e| match e.id.as_ref() {
            "new" => {
                let app = app.clone();
                std::thread::spawn(move || create_and_show(&app));
            }
            "manager" => manager::show(app),
            "grid" => {
                let app = app.clone();
                std::thread::spawn(move || {
                    let on = app.state::<GridItem>().0.is_checked().unwrap_or(true);
                    set_grid(app.clone(), app.state(), on)
                });
            }
            "tidy" => drop(tidy_notes(app.clone(), false)),
            "quit" => request_quit(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, e| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                manager::show(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

fn main() {
    let test_dir = test_dir();
    let test_dir_unset = test_dir.is_none();
    let mut builder = tauri::Builder::default();
    if test_dir.is_none() {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, args, _| {
            if !reminders::is_answer(&args) {
                manager::show(app);
            }
        }));
    }
    let app = builder
        .register_uri_scheme_protocol("noteimg", |ctx, req| {
            let id = req.uri().path().trim_start_matches('/').parse::<i64>().ok();
            let store = ctx.app_handle().state::<Store>();
            let found = id.and_then(|id| store.with(|d| d.image(id)).ok().flatten());
            match found {
                Some((mime, data)) => Response::builder()
                    .header("Content-Type", mime)
                    .header("Cache-Control", "max-age=31536000, immutable")
                    .body(data),
                None => Response::builder().status(StatusCode::NOT_FOUND).body(Vec::new()),
            }
            .expect("static response parts are valid")
        })
        .invoke_handler(tauri::generate_handler![
            surface_ready, take_preview, create_note, new_note, save_content, save_layout, set_open, trash_note, restore_note,
            purge_note, list_notes, save_image, set_region, open_link, open_data_folder, get_autostart,
            set_autostart, get_grid, set_grid, tidy_notes, set_reminder, wallpaper, wallpaper_image, export_notes, open_manager, manager_loaded, manager_reveal, quit
        ])
        .setup(move |app| {
            let dir = match test_dir {
                Some(d) => d,
                None if msix::packaged() => msix::data_dir()?,
                None => app.path().app_data_dir()?,
            };
            std::fs::create_dir_all(&dir)?;
            if test_dir_unset && msix::packaged() {
                msix::import_notes(&app.path().app_data_dir()?, &dir)?;
            }
            preview::show(&dir);
            let db = Db::open(&dir.join("notes.db"))?;
            db.collect_images()?;
            app.manage(Store { db: Mutex::new(db), dir });
            app.manage(reminders::Bell::default());
            app.manage(manager::NotesManager::default());
            show_surface(app.handle())?;
            build_tray(app.handle())?;
            // Should the notes page ever fail to load, the manager must still open.
            let app = app.handle().clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(20));
                manager::notes_shown(&app);
                if let Some(w) = app.get_webview_window("surface") {
                    preview::hide(&w);
                }
            });
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("Desk Notes could not start");

    app.run(|app, event| match event {
        RunEvent::WindowEvent { label, event: WindowEvent::CloseRequested { api, .. }, .. } => {
            api.prevent_close();
            if label == "manager" {
                manager::hide(app);
            }
        }
        // Explorer owns the surface, so an Explorer crash can take it down. Bring it back.
        RunEvent::WindowEvent { label, event: WindowEvent::Destroyed, .. }
            if label == "surface" && !QUITTING.load(Ordering::SeqCst) =>
        {
            let app = app.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(2));
                let _ = show_surface(&app);
            });
        }
        RunEvent::ExitRequested { api, .. } if !QUITTING.load(Ordering::SeqCst) => api.prevent_exit(),
        _ => {}
    });
}

//! Rings reminders. Notes never come to the front, so a Windows notification does.

use crate::db::{now, Note};
use crate::{changed, msix, win, Res, Show, Store};
use serde::Serialize;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Condvar, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use windows::core::{w, Interface, HSTRING, PCWSTR};
use windows::Data::Xml::Dom::XmlDocument;
use windows::Foundation::TypedEventHandler;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED};
use windows::Win32::System::Registry::{RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ};
use windows::Win32::UI::Shell::{IShellDispatch, Shell};
use windows::UI::Notifications::{ToastActivatedEventArgs, ToastNotification, ToastNotificationManager, ToastNotifier};

const APP_ID: PCWSTR = w!("com.desknotes.app");
const APP_KEY: PCWSTR = w!(r"Software\Classes\AppUserModelId\com.desknotes.app");
pub const SNOOZE: i64 = 10 * 60 * 1000;

#[derive(Default)]
pub struct Bell {
    pending: Mutex<bool>,
    signal: Condvar,
    shown: Mutex<HashMap<i64, ToastNotification>>,
}

impl Bell {
    /// Makes the reminder thread look at the database again.
    pub fn wake(&self) {
        *self.pending.lock().unwrap() = true;
        self.signal.notify_one();
    }
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Changed {
    id: i64,
    remind_at: Option<i64>,
    ringing: bool,
}

pub fn set(app: &AppHandle, id: i64, at: Option<i64>) -> Res<()> {
    app.state::<Store>().with(|d| d.set_reminder(id, at))?;
    let bell = app.state::<Bell>();
    if let Some(toast) = bell.shown.lock().unwrap().remove(&id) {
        let _ = notifier().and_then(|n| n.Hide(&toast));
    }
    let _ = app.emit_to("surface", "note-reminder", Changed { id, remind_at: at, ringing: false });
    changed(app);
    bell.wake();
    Ok(())
}

pub fn start(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let bell = app.state::<Bell>();
        loop {
            let store = app.state::<Store>();
            for note in store.with(|d| d.ring_due(now())).unwrap_or_default() {
                ring(&app, note);
            }
            let next = store.with(|d| d.next_reminder()).unwrap_or_default();
            let mut pending = bell.pending.lock().unwrap();
            // Timers stop while the PC sleeps and clocks get changed, so a pending
            // reminder is compared with the real time at least every 30 seconds.
            // With none pending this thread sleeps until one is set.
            if !*pending {
                pending = match next {
                    Some(t) => {
                        let ms = (t - now()).clamp(1, 30_000) as u64;
                        bell.signal.wait_timeout(pending, Duration::from_millis(ms)).unwrap().0
                    }
                    None => bell.signal.wait(pending).unwrap(),
                };
            }
            *pending = false;
        }
    });
}

fn ring(app: &AppHandle, note: Note) {
    let id = note.id;
    let title = if note.title.trim().is_empty() { "Reminder" } else { note.title.trim() }.to_string();
    let text = app.state::<Store>().with(|d| d.snippet(id)).unwrap_or_default();
    let _ = app.emit_to("surface", "note-show", Show { note, focus: false });
    changed(app);
    match toast(app, id, &title, &text) {
        Ok(t) => {
            app.state::<Bell>().shown.lock().unwrap().insert(id, t);
        }
        Err(e) => eprintln!("notification failed: {e}"),
    }
}

fn escape(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control() || *c == '\n')
        .map(|c| match c {
            '&' => "&amp;".into(),
            '<' => "&lt;".into(),
            '>' => "&gt;".into(),
            '"' => "&quot;".into(),
            c => c.to_string(),
        })
        .collect()
}

fn notifier() -> windows::core::Result<ToastNotifier> {
    if msix::packaged() {
        return ToastNotificationManager::CreateToastNotifier();
    }
    ToastNotificationManager::CreateToastNotifierWithId(&unsafe { APP_ID.to_hstring() })
}

fn toast(app: &AppHandle, id: i64, title: &str, text: &str) -> windows::core::Result<ToastNotification> {
    let xml = XmlDocument::new()?;
    // The "reminder" scenario keeps it on screen until the user answers.
    xml.LoadXml(&HSTRING::from(format!(
        r#"<toast scenario="reminder" launch="show"><visual><binding template="ToastGeneric"><text>{}</text><text>{}</text></binding></visual><actions><action content="Show note" arguments="show"/><action content="Snooze 10 min" arguments="snooze"/><action content="Done" arguments="done"/></actions><audio src="ms-winsoundevent:Notification.Reminder"/></toast>"#,
        escape(title),
        escape(text)
    )))?;
    let toast = ToastNotification::CreateToastNotification(&xml)?;
    let app = app.clone();
    toast.Activated(&TypedEventHandler::new(move |_, args: windows::core::Ref<windows::core::IInspectable>| {
        let choice = args.ok()?.cast::<ToastActivatedEventArgs>()?.Arguments()?.to_string();
        let app = app.clone();
        // Not on the notification's own thread: the answer hides that same notification.
        std::thread::spawn(move || answer(&app, id, &choice));
        Ok(())
    }))?;
    notifier()?.Show(&toast)?;
    Ok(toast)
}

/// Windows starts the Store version again for each answer, with the answer as its argument.
/// The running app has already been told, so that second start means nothing.
pub fn is_answer(args: &[String]) -> bool {
    matches!(args.get(1).map(String::as_str), Some("show" | "snooze" | "done"))
}

fn answer(app: &AppHandle, id: i64, choice: &str) {
    match choice {
        "snooze" => {
            let _ = set(app, id, Some(now() + SNOOZE));
        }
        "done" => {
            let _ = set(app, id, None);
        }
        _ => {
            // The note cannot come to the front, so everything in front of it steps aside.
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                if let Ok(shell) = CoCreateInstance::<_, IShellDispatch>(&Shell, None, CLSCTX_ALL) {
                    let _ = shell.MinimizeAll();
                }
            }
            if let Ok(Some(note)) = app.state::<Store>().with(|d| d.get(id)) {
                let _ = app.emit_to("surface", "note-show", Show { note, focus: false });
            }
        }
    }
}

/// Windows drops notifications from apps it does not know. This introduces a plain exe.
pub fn register_app(dir: &Path) {
    if msix::packaged() {
        return;
    }
    let icon = dir.join("icon.png");
    let _ = std::fs::write(&icon, include_bytes!("../icons/128x128.png"));
    for (name, value) in [(w!("DisplayName"), "Desk Notes"), (w!("IconUri"), &icon.to_string_lossy())] {
        let v = win::wide(value);
        unsafe {
            let _ = RegSetKeyValueW(
                HKEY_CURRENT_USER, APP_KEY, name, REG_SZ.0, Some(v.as_ptr().cast()), (v.len() * 2) as u32,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn tells_an_answer_from_a_normal_start() {
        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(super::is_answer(&args(&["desk-notes.exe", "snooze"])));
        assert!(!super::is_answer(&args(&["desk-notes.exe"])));
    }

    #[test]
    fn note_text_cannot_break_the_notification() {
        assert_eq!(super::escape("a<b> & \"c\"\u{0}\u{b}"), "a&lt;b&gt; &amp; &quot;c&quot;");
    }
}

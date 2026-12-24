//! What differs when the app is installed from the Microsoft Store as an MSIX package.
//!
//! Windows gives such a package a private copy of the registry and of new AppData files, so
//! autostart, notifications and the data folder have to use the package's own versions.

use rusqlite::{Connection, OpenFlags};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use windows::core::h;
use windows::ApplicationModel::{Package, StartupTask, StartupTaskState};
use windows::Storage::ApplicationData;

pub fn packaged() -> bool {
    static PACKAGED: OnceLock<bool> = OnceLock::new();
    *PACKAGED.get_or_init(|| Package::Current().is_ok())
}

/// The package's own folder. The database cannot stay in AppData: Windows would keep a
/// database from the downloaded version there, but put its write-ahead log somewhere else.
pub fn data_dir() -> windows::core::Result<PathBuf> {
    Ok(PathBuf::from(ApplicationData::Current()?.LocalFolder()?.Path()?.to_string()))
}

/// Copies the notes of the downloaded version, once. The originals are left alone.
pub fn import_notes(from: &Path, to: &Path) -> Result<(), String> {
    let (old, new) = (from.join("notes.db"), to.join("notes.db"));
    if new.exists() || !old.exists() {
        return Ok(());
    }
    // Under another name until it is complete, so that a failed copy is tried again.
    let part = to.join("import.db");
    let _ = std::fs::remove_file(&part);
    Connection::open_with_flags(&old, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .and_then(|db| db.backup("main", &part, None))
        .map_err(|e| e.to_string())?;
    std::fs::rename(&part, &new).map_err(|e| e.to_string())
}

/// The task is declared in store/AppxManifest.xml.
fn startup_task() -> windows::core::Result<StartupTask> {
    StartupTask::GetAsync(h!("DeskNotesStartup"))?.join()
}

fn is_on(state: StartupTaskState) -> bool {
    matches!(state, StartupTaskState::Enabled | StartupTaskState::EnabledByPolicy)
}

pub fn autostart_enabled() -> bool {
    startup_task().and_then(|t| t.State()).is_ok_and(is_on)
}

pub fn set_autostart(on: bool) -> Result<(), String> {
    let task = startup_task().map_err(|e| e.to_string())?;
    if !on {
        return task.Disable().map_err(|e| e.to_string());
    }
    let state = task.RequestEnableAsync().and_then(|r| r.join()).map_err(|e| e.to_string())?;
    // Once turned off in Windows, only the user can turn it on again, and only there.
    if is_on(state) { Ok(()) } else { Err("Turn Desk Notes on in Windows Settings > Apps > Startup".into()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_are_imported_once() {
        let root = std::env::temp_dir().join(format!("desknotes-import-{}", std::process::id()));
        let (from, to) = (root.join("from"), root.join("to"));
        std::fs::create_dir_all(&from).unwrap();
        std::fs::create_dir_all(&to).unwrap();
        import_notes(&from, &to).unwrap();
        assert!(!to.join("notes.db").exists());

        // Kept open, so that the row is still in the write-ahead log.
        let old = Connection::open(from.join("notes.db")).unwrap();
        old.execute_batch("PRAGMA journal_mode=WAL; CREATE TABLE t(x); INSERT INTO t VALUES (1)").unwrap();
        let count = || -> i64 {
            Connection::open(to.join("notes.db")).unwrap().query_row("SELECT count(*) FROM t", [], |r| r.get(0)).unwrap()
        };
        import_notes(&from, &to).unwrap();
        assert_eq!(count(), 1);
        old.execute_batch("INSERT INTO t VALUES (2)").unwrap();
        import_notes(&from, &to).unwrap();
        assert_eq!(count(), 1);
        drop(old);
        let _ = std::fs::remove_dir_all(&root);
    }
}

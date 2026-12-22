use rusqlite::{params, Connection, OptionalExtension, Result, Row};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS notes (
  id         INTEGER PRIMARY KEY AUTOINCREMENT,
  title      TEXT NOT NULL DEFAULT '',
  doc        TEXT NOT NULL DEFAULT '',  -- editor JSON, the source of truth
  markdown   TEXT NOT NULL DEFAULT '',  -- same content as portable markdown
  text       TEXT NOT NULL DEFAULT '',  -- plain text, for search and snippets
  bg         TEXT NOT NULL DEFAULT 'lemon',
  fg         TEXT NOT NULL DEFAULT 'auto',
  x INTEGER, y INTEGER,                 -- physical pixels on the virtual desktop
  w INTEGER NOT NULL DEFAULT 300, h INTEGER NOT NULL DEFAULT 300,
  z INTEGER NOT NULL DEFAULT 0,
  open       INTEGER NOT NULL DEFAULT 1,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER
);
CREATE TABLE IF NOT EXISTS images (id INTEGER PRIMARY KEY AUTOINCREMENT, mime TEXT NOT NULL, data BLOB NOT NULL);
CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
PRAGMA user_version = 1;
";

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub id: i64,
    pub title: String,
    pub doc: String,
    pub bg: String,
    pub fg: String,
    pub x: Option<i64>,
    pub y: Option<i64>,
    pub w: i64,
    pub h: i64,
    pub z: i64,
    pub updated_at: i64,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub id: i64,
    pub title: String,
    pub snippet: String,
    pub bg: String,
    pub open: bool,
    pub updated_at: i64,
}

#[derive(Deserialize)]
pub struct Content {
    pub title: String,
    pub doc: String,
    pub markdown: String,
    pub text: String,
}

/// Look and placement. Saving it does not touch `updated_at`.
#[derive(Deserialize)]
pub struct Layout {
    pub bg: String,
    pub fg: String,
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub h: i64,
    pub z: i64,
}

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

pub struct Db(Connection);

const NOTE_COLS: &str = "id,title,doc,bg,fg,x,y,w,h,z,updated_at";

fn note(r: &Row) -> Result<Note> {
    Ok(Note {
        id: r.get(0)?,
        title: r.get(1)?,
        doc: r.get(2)?,
        bg: r.get(3)?,
        fg: r.get(4)?,
        x: r.get(5)?,
        y: r.get(6)?,
        w: r.get(7)?,
        h: r.get(8)?,
        z: r.get(9)?,
        updated_at: r.get(10)?,
    })
}

impl Db {
    pub fn open(path: &Path) -> Result<Self> {
        let c = Connection::open(path)?;
        // WAL + FULL: a committed save survives a power cut, not just an app crash.
        c.pragma_update(None, "journal_mode", "WAL")?;
        c.pragma_update(None, "synchronous", "FULL")?;
        c.execute_batch(SCHEMA)?;
        Ok(Self(c))
    }

    /// Drops images no note refers to any more. Only safe at startup, when no editor
    /// can still bring one back with undo.
    pub fn collect_images(&self) -> Result<usize> {
        self.0.execute(
            "DELETE FROM images WHERE NOT EXISTS (SELECT 1 FROM notes
             WHERE instr(notes.doc, 'noteimg.localhost/' || images.id || '\"') > 0)",
            [],
        )
    }

    pub fn create(&self, bg: &str) -> Result<Note> {
        let t = now();
        self.0.execute(
            "INSERT INTO notes (bg, z, created_at, updated_at)
             VALUES (?1, (SELECT COALESCE(MAX(z),0)+1 FROM notes), ?2, ?2)",
            params![bg, t],
        )?;
        Ok(self.get(self.0.last_insert_rowid())?.expect("row was just inserted"))
    }

    pub fn get(&self, id: i64) -> Result<Option<Note>> {
        self.0
            .query_row(&format!("SELECT {NOTE_COLS} FROM notes WHERE id=?1"), [id], note)
            .optional()
    }

    pub fn open_notes(&self) -> Result<Vec<Note>> {
        self.0
            .prepare(&format!(
                "SELECT {NOTE_COLS} FROM notes WHERE open=1 AND deleted_at IS NULL ORDER BY z"
            ))?
            .query_map([], note)?
            .collect()
    }

    pub fn save_content(&self, id: i64, c: &Content) -> Result<i64> {
        let t = now();
        self.0.execute(
            "UPDATE notes SET title=?2, doc=?3, markdown=?4, text=?5, updated_at=?6 WHERE id=?1",
            params![id, c.title, c.doc, c.markdown, c.text, t],
        )?;
        Ok(t)
    }

    pub fn save_layout(&self, id: i64, l: &Layout) -> Result<()> {
        self.0.execute(
            "UPDATE notes SET bg=?2, fg=?3, x=?4, y=?5, w=?6, h=?7, z=?8 WHERE id=?1",
            params![id, l.bg, l.fg, l.x, l.y, l.w, l.h, l.z],
        )?;
        Ok(())
    }

    pub fn set_open(&self, id: i64, open: bool) -> Result<()> {
        self.0.execute("UPDATE notes SET open=?2 WHERE id=?1 AND deleted_at IS NULL", params![id, open])?;
        Ok(())
    }

    pub fn trash(&self, id: i64) -> Result<()> {
        self.0.execute("UPDATE notes SET deleted_at=?2, open=0 WHERE id=?1", params![id, now()])?;
        Ok(())
    }

    pub fn restore(&self, id: i64) -> Result<()> {
        self.0.execute("UPDATE notes SET deleted_at=NULL WHERE id=?1", [id])?;
        Ok(())
    }

    /// Permanent. Refuses a note that is not already in the trash.
    pub fn purge(&self, id: i64) -> Result<usize> {
        self.0.execute("DELETE FROM notes WHERE id=?1 AND deleted_at IS NOT NULL", [id])
    }

    pub fn list(&self, query: &str, trash: bool) -> Result<Vec<Summary>> {
        let escaped = query.trim().replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
        self.0
            .prepare(
                "SELECT id,title,substr(text,1,200),bg,open,updated_at FROM notes
                 WHERE (deleted_at IS NOT NULL)=?1
                   AND (title LIKE ?2 ESCAPE '\\' OR text LIKE ?2 ESCAPE '\\')
                 ORDER BY updated_at DESC, id DESC",
            )?
            .query_map(params![trash, format!("%{escaped}%")], |r| {
                Ok(Summary {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    snippet: r.get(2)?,
                    bg: r.get(3)?,
                    open: r.get(4)?,
                    updated_at: r.get(5)?,
                })
            })?
            .collect()
    }

    pub fn add_image(&self, mime: &str, data: &[u8]) -> Result<i64> {
        self.0.execute("INSERT INTO images (mime,data) VALUES (?1,?2)", params![mime, data])?;
        Ok(self.0.last_insert_rowid())
    }

    pub fn image(&self, id: i64) -> Result<Option<(String, Vec<u8>)>> {
        self.0
            .query_row("SELECT mime,data FROM images WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()
    }

    /// True the first time it is asked about `key`, false ever after.
    pub fn first_time(&self, key: &str) -> Result<bool> {
        Ok(self.0.execute("INSERT OR IGNORE INTO settings VALUES (?1,'1')", [key])? == 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> Db {
        Db::open(Path::new(":memory:")).unwrap()
    }
    fn content(title: &str, doc: &str, text: &str) -> Content {
        Content { title: title.into(), doc: doc.into(), markdown: String::new(), text: text.into() }
    }

    #[test]
    fn survives_reopen() {
        let path = std::env::temp_dir().join(format!("desknotes-test-{}.db", now()));
        let id = {
            let d = Db::open(&path).unwrap();
            let id = d.create("sky").unwrap().id;
            d.save_content(id, &content("Shop", "{}", "milk")).unwrap();
            d.save_layout(id, &Layout { bg: "mint".into(), fg: "red".into(), x: -50, y: 7, w: 320, h: 280, z: 9 })
                .unwrap();
            id
        };
        let n = Db::open(&path).unwrap().open_notes().unwrap().remove(0);
        assert_eq!((n.id, n.title.as_str(), n.bg.as_str(), n.fg.as_str()), (id, "Shop", "mint", "red"));
        assert_eq!((n.x, n.y, n.w, n.h, n.z), (Some(-50), Some(7), 320, 280, 9));
        for ext in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{ext}", path.display()));
        }
    }

    #[test]
    fn closing_is_not_deleting() {
        let d = db();
        let id = d.create("lemon").unwrap().id;
        d.set_open(id, false).unwrap();
        assert!(d.open_notes().unwrap().is_empty());
        assert_eq!(d.list("", false).unwrap().len(), 1);
        assert_eq!(d.purge(id).unwrap(), 0, "a note outside the trash cannot be purged");
        d.trash(id).unwrap();
        d.set_open(id, true).unwrap();
        assert!(d.open_notes().unwrap().is_empty(), "a trashed note cannot be opened");
        assert_eq!(d.list("", true).unwrap().len(), 1);
        d.restore(id).unwrap();
        assert_eq!(d.list("", false).unwrap().len(), 1);
        d.trash(id).unwrap();
        assert_eq!(d.purge(id).unwrap(), 1);
    }

    #[test]
    fn layout_keeps_updated_at() {
        let d = db();
        let n = d.create("lemon").unwrap();
        d.0.execute("UPDATE notes SET updated_at=5", []).unwrap();
        d.save_layout(n.id, &Layout { bg: "sky".into(), fg: "auto".into(), x: 1, y: 1, w: 1, h: 1, z: 1 }).unwrap();
        assert_eq!(d.get(n.id).unwrap().unwrap().updated_at, 5);
        d.save_content(n.id, &content("a", "", "")).unwrap();
        assert!(d.get(n.id).unwrap().unwrap().updated_at > 5);
    }

    #[test]
    fn search_treats_wildcards_literally() {
        let d = db();
        let a = d.create("lemon").unwrap().id;
        d.create("lemon").unwrap();
        d.save_content(a, &content("Sale", "", "50% off")).unwrap();
        assert_eq!(d.list("%", false).unwrap().len(), 1);
        assert_eq!(d.list("SALE", false).unwrap().len(), 1);
        assert_eq!(d.list("_", false).unwrap().len(), 0);
    }

    #[test]
    fn collects_only_orphan_images() {
        let d = db();
        let ids: Vec<i64> = (0..12).map(|_| d.add_image("image/png", b"x").unwrap()).collect();
        let n = d.create("lemon").unwrap().id;
        // Refers to image 12; image 1 is a prefix of it and must still be collected.
        let doc = r#"{"src":"http://noteimg.localhost/12"}"#;
        d.save_content(n, &content("", doc, "")).unwrap();
        d.trash(n).unwrap();
        assert_eq!(d.collect_images().unwrap(), 11);
        assert!(d.image(ids[11]).unwrap().is_some());
    }
}

//! Writes all notes as markdown files, with their pictures beside them.

use crate::db::Db;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Mutex;

const IMAGE_URL: &str = "http://noteimg.localhost/";

pub fn write_all(db: &Mutex<Db>, dir: &Path) -> Result<usize, String> {
    let err = |e: std::io::Error| e.to_string();
    // The lock is taken per read, so notes keep saving during a long export.
    let notes = db.lock().unwrap().markdown().map_err(|e| e.to_string())?;
    // Never into an existing folder, so nothing there can be overwritten.
    std::fs::create_dir(dir).map_err(err)?;
    let mut names = HashSet::new();
    let mut images: HashMap<i64, String> = HashMap::new();
    for (title, markdown) in &notes {
        let body = relink(markdown, |id| {
            if let Some(name) = images.get(&id) {
                return Some(name.clone());
            }
            let (mime, data) = db.lock().unwrap().image(id).ok()??;
            let name = format!("images/{id}.{}", mime.trim_start_matches("image/").replace("jpeg", "jpg"));
            std::fs::create_dir_all(dir.join("images")).ok()?;
            std::fs::write(dir.join(&name), data).ok()?;
            images.insert(id, name.clone());
            Some(name)
        });
        let heading = if title.trim().is_empty() { String::new() } else { format!("# {}\n\n", title.trim()) };
        let name = unique(&file_name(title), &mut names);
        std::fs::write(dir.join(format!("{name}.md")), format!("{heading}{}\n", body.trim_end())).map_err(err)?;
    }
    Ok(notes.len())
}

/// Points image addresses at the exported files. `save` returns None to leave one as it is.
fn relink(markdown: &str, mut save: impl FnMut(i64) -> Option<String>) -> String {
    let mut parts = markdown.split(IMAGE_URL);
    let mut out = parts.next().unwrap_or_default().to_string();
    for part in parts {
        let digits = part.len() - part.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        match part[..digits].parse().ok().and_then(&mut save) {
            Some(name) => out += &name,
            None => {
                out += IMAGE_URL;
                out += &part[..digits];
            }
        }
        out += &part[digits..];
    }
    out
}

fn file_name(title: &str) -> String {
    let clean: String =
        title.chars().map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { ' ' } else { c }).take(60).collect();
    let clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    let clean = clean.trim_end_matches('.').trim();
    let stem = clean.split('.').next().unwrap_or("").trim().to_ascii_uppercase();
    let numbered = |p: &str| stem.strip_prefix(p).is_some_and(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit());
    if clean.is_empty() {
        "Untitled".into()
    } else if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") || numbered("COM") || numbered("LPT") {
        format!("_{clean}") // Windows reserves these names for devices.
    } else {
        clean.into()
    }
}

fn unique(name: &str, taken: &mut HashSet<String>) -> String {
    let mut candidate = name.to_string();
    let mut n = 2;
    while !taken.insert(candidate.to_lowercase()) {
        candidate = format!("{name} ({n})");
        n += 1;
    }
    candidate
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{now, Content};

    #[test]
    fn makes_safe_file_names() {
        assert_eq!(file_name("a/b: c?"), "a b c");
        assert_eq!(file_name("..\\..\\x"), ".. .. x");
        assert_eq!(file_name("  ... "), "Untitled");
        assert_eq!(file_name("con"), "_con");
        assert_eq!(file_name("Contract"), "Contract");
        let mut taken = HashSet::new();
        assert_eq!(unique("Shop", &mut taken), "Shop");
        assert_eq!(unique("shop", &mut taken), "shop (2)");
    }

    #[test]
    fn exports_notes_and_pictures() {
        let db = Db::open(Path::new(":memory:")).unwrap();
        let img = db.add_image("image/jpeg", b"JPG").unwrap();
        for (title, md) in [("Trip", format!("![]({IMAGE_URL}{img}) and ![]({IMAGE_URL}999)")), ("", "é".into())] {
            let id = db.create("smoke").unwrap().id;
            let c = Content { title: title.into(), doc: String::new(), markdown: md, text: String::new() };
            db.save_content(id, &c).unwrap();
        }
        let gone = db.create("smoke").unwrap().id;
        db.trash(gone).unwrap();
        let dir = std::env::temp_dir().join(format!("desknotes-export-{}", now()));
        let db = Mutex::new(db);
        assert_eq!(write_all(&db, &dir).unwrap(), 2);
        let trip = std::fs::read_to_string(dir.join("Trip.md")).unwrap();
        assert_eq!(trip, format!("# Trip\n\n![](images/1.jpg) and ![]({IMAGE_URL}999)\n"));
        assert_eq!(std::fs::read(dir.join("images/1.jpg")).unwrap(), b"JPG");
        assert_eq!(std::fs::read_to_string(dir.join("Untitled.md")).unwrap(), "é\n");
        assert!(write_all(&db, &dir).is_err(), "must not write into an existing folder");
        std::fs::remove_dir_all(dir).unwrap();
    }
}

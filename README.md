# Desk Notes

Sticky notes that sit on the Windows desktop, behind every app, with no taskbar button.
Tauri 2 (Rust), WebView2, SQLite, TipTap/ProseMirror.

    npm install
    npm run tauri dev      # run from source
    npm test               # editor and markdown tests
    cargo test --manifest-path src-tauri/Cargo.toml   # storage tests
    npm run tauri build    # installer in src-tauri/target/release/bundle/nsis

## How it works

- All notes are drawn in **one** transparent window (`src-tauri/src/win.rs`). Its window
  region covers only the notes, so clicks elsewhere reach the desktop. It is owned by the
  desktop window and always restacks itself to the bottom.
- Content is stored as editor JSON (exact), plus markdown and plain text copies, in
  `%APPDATA%\com.desknotes.app\notes.db`. Images are in the same file.
- The glass is the desktop wallpaper, blurred once at 1/8 size (`src/glass.ts`); each note
  shows its piece of it.
- `startup.png` next to the database is a picture of the notes. It is shown while the browser
  engine starts (`src-tauri/src/preview.rs`).
- Reminders ring as Windows notifications (`src-tauri/src/reminders.rs`), because notes
  never come to the front.
- Notes snap to a 24px grid with even gaps (`src/grid.ts`). Hold Alt to place one freely, or
  turn it off in the tray menu or the notes manager. "Tidy up" arranges all open notes.
- The notes manager is one window, built in the background after start and then only shown and
  hidden (`src-tauri/src/manager.rs`).
- "Export as markdown" in the notes manager writes one `.md` per note plus an `images` folder.
- Set `DESKNOTES_DATA_DIR` to run against another folder. Autostart is then left alone.

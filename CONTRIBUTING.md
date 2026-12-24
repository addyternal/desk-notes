# Contributing to Desk Notes

Thanks for helping. Bug reports, ideas and pull requests are all welcome.

## Reporting a bug

Open an [issue](https://github.com/addyternal/sticky-notes/issues) with:

- what you did, what you expected and what happened
- the app version and your Windows version (run `winver`)
- number of monitors and display scaling, if notes appear in the wrong place
- a screenshot, if it helps. Check it for private notes first.

For a larger feature, please open an issue before writing code, so we can agree on the approach.

## Setting up

You need Windows 10 or 11, Node.js 22 or newer, Rust stable, and the
[Tauri prerequisites for Windows](https://v2.tauri.app/start/prerequisites/#windows).

```powershell
npm ci
npm run tauri dev
```

To keep your own notes out of it, quit Desk Notes and use a separate data folder:

```powershell
$env:DESKNOTES_DATA_DIR = "$PWD\dev-data"; npm run tauri dev
```

Autostart settings are left alone while `DESKNOTES_DATA_DIR` is set.

## Tests

```powershell
npm test
npm run build
cargo test --manifest-path src-tauri/Cargo.toml
```

`npm run build` also checks types, and creates the `dist` folder that the Rust build needs.
One Rust test creates tiny off-screen windows, so run it in a normal desktop session.

To build the app itself:

```powershell
npx tauri build --no-bundle   # src-tauri/target/release/desk-notes.exe
npx tauri build               # also the installer, in bundle/nsis
```

`cargo build` alone produces an app that looks for the development server.

## Pull requests

1. Fork the repo and create a branch from `main`.
2. Keep each pull request to one change, and add a test where the logic can be tested.
3. Run the tests above. GitHub runs them again on every pull request.
4. Say what changed and why. For anything visible, add a screenshot.

By contributing you agree that your work is released under the [MIT License](LICENSE).

## How it works

Desk Notes uses Tauri 2 (Rust), WebView2, SQLite and TipTap.

- **One window for all notes** (`src-tauri/src/win.rs`, `src/surface.ts`). It is transparent, and
  a window region limits it to the notes, so clicks elsewhere reach the desktop. It is owned by
  the desktop window and always restacks itself directly above it.
- **Storage** (`src-tauri/src/db.rs`). Notes are stored as editor JSON, with markdown and plain
  text copies. Images are in the same file. Migrations are append only.
- **Glass** (`src/glass.ts`). The wallpaper is blurred once at 1/8 size, and each note shows its
  piece of it.
- **Fast start** (`src-tauri/src/preview.rs`). A picture of the notes is shown while the browser
  engine starts.
- **Notes manager** (`src-tauri/src/manager.rs`). One window, built in the background, then only
  shown and hidden.
- **Reminders** (`src-tauri/src/reminders.rs`). Windows notifications, because notes never come
  to the front.
- **Grid and Tidy up** (`src/grid.ts`, `src/tidy.ts`).

Things to keep true: notes never cover another app, nothing appears on the taskbar, and typing
and dragging stay free of lag.

## Releasing (maintainers)

1. On GitHub, open **Actions → Release → Run workflow** and keep the branch on `main`.
2. Enter the new version, such as `1.2.0`. Tick **dry run** to build without publishing.
3. The workflow runs all tests, builds both files, commits the version, creates the tag
   `v1.2.0` and publishes the release with the downloads.

The version is kept in `package.json`; the workflow changes it, so don't edit it by hand.
If `main` is protected, allow GitHub Actions to push to it.

### Microsoft Store

```powershell
powershell -ExecutionPolicy Bypass -File store\build.ps1
```

This makes `src-tauri/target/msix/Desk-Notes-<version>.msix` from `store/AppxManifest.xml`. It needs
the Windows SDK. Upload it unsigned in Partner Center: the Store signs it. Every upload needs a
new version. `src-tauri/src/msix.rs` holds what works differently in the Store version.

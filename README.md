# Desk Notes

[![Release](https://github.com/addyternal/sticky-notes/actions/workflows/release.yml/badge.svg)](https://github.com/addyternal/sticky-notes/actions/workflows/release.yml)
[![Tests](https://github.com/addyternal/sticky-notes/actions/workflows/test.yml/badge.svg?branch=main)](https://github.com/addyternal/sticky-notes/actions/workflows/test.yml)
[![Build](https://github.com/addyternal/sticky-notes/actions/workflows/build.yml/badge.svg?branch=main)](https://github.com/addyternal/sticky-notes/actions/workflows/build.yml)
[![Version](https://img.shields.io/github/v/release/addyternal/sticky-notes?label=version)](https://github.com/addyternal/sticky-notes/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/addyternal/sticky-notes/total)](https://github.com/addyternal/sticky-notes/releases)
[![License](https://img.shields.io/github/license/addyternal/sticky-notes)](LICENSE)

Sticky notes that live on the Windows desktop: always behind your apps, never on the taskbar.

## Features

- **Part of the desktop.** Notes stay behind every window, and stay visible after Win+D.
- **Markdown as you type or paste.** Headings, bold, italic, underline, links, lists,
  checklists, tables, images and dividers. Up to 10,000 characters per note.
- **Glass look** taken from your wallpaper, with colour and font presets.
- **Grid and Tidy up.** Notes snap to a grid; one click arranges them in columns.
- **Reminders** as Windows notifications.
- **Notes manager.** Closing a note keeps it; reopen or delete it in the manager.
- **Export** all notes as markdown files.
- **Local only.** Notes are kept in a SQLite file on your PC. There is no account and no sync.

## Download

Get the latest version from the [Releases page](https://github.com/addyternal/sticky-notes/releases/latest):

| File | Use it for |
| --- | --- |
| `Desk-Notes-<version>-setup.exe` | Installing for your Windows account |
| `Desk-Notes-<version>-portable.exe` | Running without installing |
| `SHA256SUMS.txt` | Checking that a download is intact |

Requires 64-bit Windows 10 or 11 with the
[WebView2 runtime](https://developer.microsoft.com/microsoft-edge/webview2/), which
Windows 11 includes.

The files are not code-signed, so Windows SmartScreen may warn about an unknown publisher
the first time. To compare a download with `SHA256SUMS.txt`:

```powershell
Get-FileHash .\Desk-Notes-*.exe
```

## Using it

- Drag the top of a note to move it and any edge to resize it. Hold <kbd>Alt</kbd> to ignore the grid.
- <kbd>Ctrl</kbd>+<kbd>K</kbd> adds a link; <kbd>Ctrl</kbd>+click opens one.
- The ☰ button on a note, or the tray icon, opens the notes manager.
- Snap to grid, Tidy up and Quit are in the tray menu.

Notes are stored in `%APPDATA%\com.desknotes.app\notes.db`. To back them up, quit the app and
copy that folder.

## Build from source

You need [Node.js](https://nodejs.org) 22 or newer, [Rust](https://rustup.rs) stable, and the
[Tauri prerequisites for Windows](https://v2.tauri.app/start/prerequisites/#windows).

```powershell
npm ci
npm run tauri dev
```

[CONTRIBUTING.md](CONTRIBUTING.md) covers tests, release builds and how the app works inside.

## Privacy

This program will not transfer any information to other networked systems unless specifically
requested by the user or the person installing or operating it. It has no account, telemetry
or update check, and your notes stay on your PC. It uses the network only in these cases:

- A note with an image from the web loads that image from its website, which can see your IP
  address. Images you add from your PC or a screenshot are stored locally.
- <kbd>Ctrl</kbd>+click on a link opens it in your browser.
- The installer downloads the WebView2 runtime from Microsoft if it is missing.

The [privacy policy](PRIVACY.md) has the details.

## Code signing policy

Releases are not signed yet. We plan to apply to the [SignPath Foundation](https://signpath.org),
which provides free code signing for open source projects.

- **Committer, reviewer and approver:** [@addyternal](https://github.com/addyternal)
- Release files are built from this repository by
  [GitHub Actions](.github/workflows/release.yml), never on a personal computer.
- Changes from other contributors are reviewed before they are merged.
- Once signing is in place, every release will be approved by hand before it is signed.

## Contributing

Bug reports and pull requests are welcome. Please read [CONTRIBUTING.md](CONTRIBUTING.md) first.

## License

[MIT](LICENSE). The bundled fonts (Figtree, Newsreader, JetBrains Mono and Kalam) are under the
[SIL Open Font License 1.1](https://openfontlicense.org).

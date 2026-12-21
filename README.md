# Noteva

An offline Windows desktop app for writing books, chapters, daily journals, stories, scripts, and Markdown notes.

Built with Rust, Win32, Direct2D, and DirectWrite.

## What It Does

- **Markdown Vault:** Stores notes as plain `.md` files in `Documents\Noteva` (`books/`, `journal/`, `stories/`, `scripts/`, `documents/`), readable by any Markdown editor or Obsidian vault. Deleted items move to recoverable `.trash/`.
- **Books & Inline Editing:** Write and Read modes with inline top-left chapter renaming, `<` / `>` chapter navigation, word goals, `Done` / `Draft` markers, document outline, smart list continuation, optional templates, Windows built-in spellcheck, IME composition, and RTL text direction.
- **Image Attachments:** Attach or drag-and-drop PNG/JPG/WEBP/BMP images directly into the editor to pin `![[filename]]` tags on a line with scroll-linked side-panel previews.
- **Whiteboard & Graph:** Sketch canvas with Pen, partial Eraser, Line, Box, 6 color swatches, and Undo/Redo, plus a clickable `[[wikilink]]` Connectors Graph.
- **Themes & Focus Mode:** 14 themes, 4 background styles (`Standard`, `Horizon`, `Glow`, `Palette`), 8 fonts, interface scaling, and distraction-free Focus Mode (`F11`).
- **Privacy & Backups:** App Lock passphrase, optional per-book `AES-256-GCM` encryption (`.md.enc`), single-file encrypted `.noteva` backups, Google Drive backup folder support, and optional GitHub CLI sync.
- **Music Sync & Discord RPC:** Optional Windows SMTC playback bar and companion indicator, plus local Discord Rich Presence with clean disconnect on disable or exit.

## Build & Test

Requires Windows with the Rust MSVC toolchain.

```powershell
cargo test
cargo build --release
```

Output binary: `target\release\noteva.exe`.

## License

Licensed under the [GNU General Public License v3.0 or later](LICENSE).

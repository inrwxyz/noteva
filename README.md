# Noteva

Offline Windows writing, journaling, and book-drafting desktop app built with Rust, Win32, Direct2D, and DirectWrite.

## Features

- **Books, Chapters & Daily Journal:** Stores plain Markdown `.md` files in a local vault (`books/<slug>/`, `journal/`, `stories/`), compatible with any Markdown editor or Obsidian vault folder. Books support custom album-art style cover images (`meta.json`).
- **Live Editor & Reader:** Switchable `Write` / `Read` modes with Markdown formatting (`#`, `##`, `>`, `**bold**`, `*italic*`, `==highlight==`), `[[wikilink]]` connectors, undo/redo, clipboard support, autosave, word count, and timestamp insertion.
- **Image Attachments & Tagging:** Attach screenshots or images locally (`vault/assets/attachments/`) via the `Img` button or right-click menu as `![[filename]]` tags, render them inline in `Read` mode, and preview the tag nearest your current scroll position in the right side panel with `<`/`>` navigation and right-click tagging or removal.
- **Connectors Graph & Whiteboard:** Optional `Board` view combining a freehand sketch canvas with a clickable `[[wikilink]]` note graph.
- **Focus Mode:** Single-pane distraction-free writing mode toggled from the top bar or `F11`.
- **Appearance & Typography:** 14 matte color palettes, ambient background modes (`Standard`, `Art`, `Art+`, `Palette`), 8 font families, adjustable editor font size, interface scaling, and optional rounded window corners.
- **Music Sync (Windows SMTC):** Top-bar beat indicator, playback controls, optional animated headphone buddy (`Nod`, `Sway`, `Bounce`), and a live writing companion beside it synced with typing activity and active Windows media sessions (prioritizing FOLIO when running).
- **Discord Rich Presence:** Local Windows named-pipe integration with privacy modes (`Minimal`, `Book Title`, `Book + Chapter`), animated writing indicator dots, active music listening status, and an optional custom Client ID override in Settings.
- **App Lock & Encrypted Backup:** Standalone passphrase lock and `AES-256-GCM` + `Argon2id` single-file `.noteva` backup export and restore.

## Project Structure

- `src/main.rs` — Win32 host window, message loop, input handling, and modal/lock UI
- `src/core/` — Config (`config.rs`), Markdown vault & wikilinks (`vault.rs`), passphrase hashing & encrypted backups (`crypto.rs`)
- `src/integrations/` — Windows SMTC session reader (`smtc_reader.rs`) and background Discord Rich Presence worker (`discord_rpc.rs`)
- `src/ui/` — Direct2D renderer (`d2d.rs`), themes (`theme.rs`), icon-only top bar (`topbar.rs`), editor/reader (`editor.rs`), Home, Books, Journal, Board/Graph, side panel with scroll-linked attachment previews, and Settings views
- `assets/icon.ico` — Application icon embedded via `build.rs`

## Build & Test

Prerequisites: Windows with Rust (MSVC toolchain).

```powershell
cargo test
cargo build --release
```

Release binary: `target\release\noteva.exe`.

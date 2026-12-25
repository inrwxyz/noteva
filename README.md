# Noteva

An offline Windows desktop app for writing books, chapters, daily journals, stories, scripts, and Markdown notes.

Built with Rust, Win32, Direct2D, and DirectWrite.

## What It Does

- **Markdown Vault & External Folders:** Stores notes as plain `.md` files in `Documents\Noteva` (`books/`, `journal/`, `stories/`, `scripts/`, `documents/`), readable by any Markdown editor. Link external folders with automatic duplicate protection and `.noteva-done.json` sidecar `Draft` / `Done` status. Deleted items move to recoverable `.trash/`.
- **Rich Markdown, Live Preview & Chat Mode:** YAML properties cards, callouts, aligned tables, syntax-highlighted code blocks, Mermaid diagrams (subgraphs, `LR` flows, edge labels), interactive task checkboxes, 8-color inline text spans, inline Live Preview editing, smart autocomplete (`/`, `#`, `[[`, `![[`), and offline Chat Mode with companion states.
- **Books & Document Bundling:** Bundle existing documents into books sequentially without moving originals, multi-select to create books, use the editor `⋮` menu, navigate `<` / `>`, track word goals, and inspect `Info | Links | Outline` tabs in the side panel.
- **Whiteboard, Graph & Spatial Canvas:** Sketch canvas with partial Eraser, an interactive `Local | Book | All` Graph with force layout and custom query color groups, and persistent named spatial Canvases with resizable cards, linked `.md` note cards, pan/zoom, and grid snap.
- **Image Attachments:** Attach or drag-and-drop PNG/JPG/WEBP/BMP images directly into the editor to pin `![[filename]]` tags with scroll-linked side-panel previews.
- **Themes & Focus Mode:** Multiple matte themes (default `Graphite`), 4 background styles, customizable fonts and scaling, color emoji rendering, and distraction-free Focus Mode (`F11`).
- **Privacy & Backups:** App Lock passphrase, optional per-book `AES-256-GCM` encryption (`.md.enc`), single-file encrypted `.noteva` backups with rolling `.prev.noteva` safety copies, backup folder support, and optional GitHub CLI sync.
- **Music Sync & Discord RPC:** Optional Windows SMTC playback bar and companion indicator, plus local Discord Rich Presence with clean disconnect on disable or exit.

## Build & Test

Requires Windows with the Rust MSVC toolchain.

```powershell
cargo test
cargo clippy --all-targets
cargo run --bin golden_harness -- --verify
cargo build --release
```

Output binary: `target\release\noteva.exe`.

## License

Licensed under the [GNU General Public License v3.0 or later](LICENSE).

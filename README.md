# Noteva

An offline Windows desktop app for writing books, chapters, daily journals, stories, scripts, and Markdown notes.

Built with Rust, Win32, Direct2D, and DirectWrite.

![Noteva](docs/showcase.gif)

## Features

- **Markdown Vault & External Folders:** Stores notes as plain `.md` files in `Documents\Noteva` (`books/`, `journal/`, `stories/`, `scripts/`, `documents/`). Link external folders with duplicate protection and `.noteva-done.json` sidecar `Draft` / `Done` status. Deleted items move to `.trash/`.
- **Rich Markdown, Live Preview & Chat Mode:** YAML properties cards with tag pills, callouts, aligned tables, syntax-highlighted code blocks, Mermaid diagrams (subgraphs, `LR` flows, edge labels), interactive task checkboxes, 8-color inline text spans, inline Live Preview editing, autocomplete (`/`, `#`, `[[`, `![[`), and offline single-border Chat Mode with companion status indicators.
- **Books & Document Bundling:** Bundle existing documents into books sequentially without moving originals, multi-select to create books, use the editor `⋮` menu, navigate `<` / `>`, track word goals, and inspect `Info | Links | Outline` side-panel tabs (plus `AI` when Local AI is enabled).
- **Whiteboard, Graph & Spatial Canvas:** Sketch canvas with partial Eraser, a `Local | Book | All` Graph with force layout and custom query color groups, and persistent named spatial Canvases with resizable cards, linked `.md` note cards, pan/zoom, and grid snap.
- **Optional Local AI (Loopback Only):** Off by default. Connects only to `127.0.0.1`, `localhost`, or `::1` over plain TCP — no cloud APIs and no bundled model weights. Supports `Organize`, `Summary`, and `Translate` (12 target languages including Bengali and Hindi), `Fast` / `Think` / `Deep` modes, side-by-side `Compare` preview before replacing, optional Ollama auto-start, Stop Ollama, and one-click Windows setup via `winget`.
- **Image Attachments & Spellcheck:** Attach or drag-and-drop PNG/JPG/WEBP/BMP images as `![[filename]]` tags with scroll-linked side-panel previews. Optional Windows spellcheck ignores frontmatter, code, links, tags, and non-Latin scripts under Latin dictionaries.
- **Themes, Typography & Focus Mode:** 15 matte themes (default `Matte Metal`), 4 background styles (`Standard`, `Horizon`, `Glow`, `Palette`), 12 font choices with adjustable size and UI scale, rounded window corners, color emoji rendering, and Focus Mode (`F11`).
- **Privacy & Backups:** App Lock passphrase, optional per-book `AES-256-GCM` encryption (`.md.enc`), single-file encrypted `.noteva` backups with rolling `.prev.noteva` copies, backup folder support, and optional GitHub CLI sync.
- **Music Sync & Discord RPC:** Optional Windows SMTC playback bar and companion indicator, plus local Discord Rich Presence that disconnects on disable or exit.

## Build & Test

Requires Windows with the Rust MSVC toolchain.

```powershell
cargo test
cargo clippy --all-targets -- -D warnings
cargo run --bin golden_harness -- --verify
cargo build --release
```

Output binary: `target\release\noteva.exe`.

## License

Licensed under the [GNU General Public License v3.0 or later](LICENSE).

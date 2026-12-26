//! Headless offscreen Direct2D Golden UI Harness.
//! Renders core Noteva screens using the exact same `render_ui_to_d2d` pipeline as the live app,
//! verifies structural UI invariants, writes PNGs into `test-output/current/`, and compares pixels
//! against committed baselines in `test-output/golden/`.

use noteva::app::render_ui_to_d2d;
use noteva::core::config::{AppConfig, BgStyle, FlowFeedbackStyle};
use noteva::core::sync::{GitHubProbe, SyncStatus, SyncWorker};
use noteva::core::vault::{NoteKind, Vault};
use noteva::integrations::discord_rpc::DiscordRpc;
use noteva::integrations::smtc_reader::{MediaSnapshot, SmtcReader};
use noteva::integrations::spellcheck::SpellChecker;
use noteva::ui::d2d::D2d;
use noteva::ui::flow_mode::FlowState;
use noteva::ui::state::{
    AppState, BoardMode, BoardTool, EditorMode, GraphScope, HitAction, InputFocus, Rect,
    SettingsTab, SideTab, View, SPEC_BINS,
};
use noteva::ui::theme::get_theme;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppBGRA, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnLoad,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
};
use windows::core::HSTRING;

const VIEW_W: u32 = 1120;
const VIEW_H: u32 = 660;
const MAX_DIFF_RATIO: f64 = 0.0025;
const CHANNEL_TOL: i32 = 6;

fn build_state(vault_dir: PathBuf) -> AppState {
    let cfg = AppConfig {
        vault_dir: vault_dir.clone(),
        theme_name: "Graphite".to_string(),
        bg_style: BgStyle::Standard,
        font_family: "Georgia".to_string(),
        editor_font_size: 14.5,
        rounded_corners: true,
        ui_scale: 1.0,
        show_side_panel: true,
        spellcheck_enabled: false,
        flow_enabled: true,
        flow_style: FlowFeedbackStyle::Nudges,
        smtc_enabled: false,
        buddy_enabled: true,
        writing_buddy_enabled: true,
        discord_rpc_enabled: false,
        ..AppConfig::default()
    };

    let vault = Vault::open(vault_dir);
    let theme = get_theme(&cfg.theme_name);
    let active = vault.notes.first().map(|n| n.path.clone());
    let text = active
        .as_ref()
        .and_then(|p| vault.read_note_with_keys(p, &HashMap::new()).ok())
        .unwrap_or_default();

    AppState {
        cfg,
        theme,
        vault,
        view: View::Home,
        prev_view: View::Home,
        editor_mode: EditorMode::Write,
        side_tab: SideTab::Info,
        board_mode: BoardMode::Graph,
        board_tool: BoardTool::Pen,
        graph_scope: GraphScope::AllVault,
        settings_tab: SettingsTab::Appearance,
        focus_mode: false,
        active_note: active,
        active_book_slug: None,
        caret: text.chars().count(),
        sel_anchor: text.chars().count(),
        editor_text: text,
        editor_scroll: 0.0,
        editor_max_scroll: 0.0,
        editor_rect: Rect::new(0.0, 0.0, 600.0, 400.0),
        editor_dirty: false,
        editor_toolbar_open: false,
        mode_menu_open: false,
        toolbar_toggle_rect: Rect::new(-200.0, -200.0, 0.0, 0.0),
        toolbar_popover_rect: Rect::new(-200.0, -200.0, 0.0, 0.0),
        color_picker_open: false,
        color_picker_btn_rect: Rect::new(-200.0, -200.0, 0.0, 0.0),
        color_picker_rect: Rect::new(-200.0, -200.0, 0.0, 0.0),
        mode_toggle_rect: Rect::new(-200.0, -200.0, 0.0, 0.0),
        mode_menu_rect: Rect::new(-200.0, -200.0, 0.0, 0.0),
        popup_selected: 0,
        popup_rect: Rect::new(-200.0, -200.0, 0.0, 0.0),
        last_edit_at: None,
        undo_stack: Vec::new(),
        redo_stack: Vec::new(),
        dragging_editor: false,
        caret_blink_at: Instant::now() - std::time::Duration::from_millis(800),
        ime_composing: String::new(),
        active_ghost: None,
        title_edit_text: String::new(),
        title_edit_rect: Rect::new(-200.0, -200.0, 0.0, 0.0),
        flow: FlowState::default(),
        ai: noteva::ui::ai_composer::AiState::new(),
        select_mode: false,
        selected_docs: Vec::new(),
        home_folder_menu_open: false,
        home_folder_btn_rect: Rect::new(-200.0, -200.0, 0.0, 0.0),
        home_folder_menu_rect: Rect::new(-200.0, -200.0, 0.0, 0.0),
        home_folder_filter: None,
        scroll_list: 0.0,
        scroll_side: 0.0,
        side_max_scroll: 0.0,
        side_panel_rect: Rect::new(-200.0, -200.0, 0.0, 0.0),
        scroll_settings: 0.0,
        settings_max_scroll: 0.0,
        cover_cache: HashMap::new(),
        cover_ambient: HashMap::new(),
        image_cache: HashMap::new(),
        attach_preview_rect: Rect::new(-200.0, -200.0, 0.0, 0.0),
        ctx_menu: None,
        board_items: Vec::new(),
        board_undo: Vec::new(),
        board_redo: Vec::new(),
        board_color_idx: 0,
        board_erased_in_drag: false,
        drawing_board: false,
        board_drag_start: (0.0, 0.0),
        board_rect: Rect::new(0.0, 0.0, 400.0, 300.0),
        canvas: noteva::core::canvas::CanvasDoc::default(),
        canvas_name: noteva::core::canvas::DEFAULT_CANVAS_NAME.to_string(),
        canvas_drag_card: None,
        canvas_resize_card: None,
        canvas_link_from: None,
        canvas_pan: (0.0, 0.0),
        canvas_zoom: 1.0,
        canvas_snap: true,
        canvas_pan_drag: None,
        graph_filters_open: false,
        graph_show_orphans: true,
        graph_show_arrows: true,
        graph_group_by_kind: true,
        graph_node_scale: 1.0,
        graph_link_dist: 135.0,
        input_focus: InputFocus::None,
        modal: None,
        modal_text: String::new(),
        modal_error: String::new(),
        show_modal_pass: false,
        locked: false,
        lock_input: String::new(),
        lock_error: String::new(),
        show_lock_pass: false,
        auth_checking: false,
        auth_rx: None,
        session_passphrase: None,
        book_keys: HashMap::new(),
        last_activity_at: Instant::now(),
        spell: SpellChecker::new("en-US"),
        sync_worker: SyncWorker::start(),
        sync_status: SyncStatus::Idle,
        sync_dirty: false,
        gh_probe: GitHubProbe::default(),
        home_anim_start: None,
        view_anim_start: None,
        hover_x: -1.0,
        hover_y: -1.0,
        hover_tip: None,
        hit_zones: Vec::new(),
        toast: None,
        smtc: SmtcReader::start(),
        media: MediaSnapshot::default(),
        spec_phase: 0.0,
        spec_bars: [0.0; SPEC_BINS],
        spec_rect: Rect::new(-200.0, -200.0, 0.0, 0.0),
        write_phase: 1.0,
        write_buddy_was_active: false,
        top_drag_max_x: (VIEW_W as f32 - 140.0),
        discord: DiscordRpc::new(),
        rpc_start_s: 1766653800,
        rpc_anim_step: 0,
        rpc_anim_at: Instant::now(),
        last_rpc_key: String::new(),
    }
}

fn seed_rich_vault(dir: &Path) -> (PathBuf, PathBuf, String) {
    let _ = fs::remove_dir_all(dir);
    let mut v = Vault::open(dir.to_path_buf());
    let rich_doc = v.create_typed_note(NoteKind::Document, "System Overview", false).unwrap();
    let rich_md = "\
---
title: System Overview
author: Writer
date: 2026-12-25
active: true
modules: 6
tags: [rust, direct2d, design, markdown]
---
# System Overview

> [!NOTE] Offline Architecture
> Everything renders natively with **zero external runtime** and `atomic` file writes.

> [!TIP] Quick Shortcuts
> Type `/` for commands, `#` for tags, or `[[` to link notes.

| Module | Purpose | State |
| :--- | :---: | ---: |
| Core | Storage & AST | Ready |
| UI | Matte Renderer | ==Active== |

```rust
// Deterministic parser entry
pub fn parse_count(src: &str) -> usize {
    src.lines().count()
}
```

```mermaid
graph TD
subgraph Phase1[\"Intake\"]
A[Markdown] -->|parse| B[AST]
end
subgraph Phase2[\"Render\"]
C[Layout] -->|draw| D[Direct2D]
end
B --> C
```

- [x] Properties card with tag pills
- [ ] Review bundled chapter tabs

Connected to [[01-beginnings|Beginnings]] with {color:teal}clean contrast{/color} and #design.
";
    v.save_note_with_keys(&rich_doc, rich_md, &HashMap::new()).unwrap();

    let script = v.create_typed_note(NoteKind::Script, "Station Scene", false).unwrap();
    v.save_note_with_keys(&script, "## Logline\nA quiet conversation before sunrise.\n\nINT. STATION - DAWN\n", &HashMap::new()).unwrap();

    let d2 = v.create_typed_note(NoteKind::Document, "Field Notes", false).unwrap();
    v.save_note_with_keys(&d2, "# Field Notes\nSecond bundled document.", &HashMap::new()).unwrap();

    let (bundle_slug, _) = v.create_book_from_docs("Architecture Notes", &[rich_doc.clone(), d2]).unwrap();
    v.reload();
    // Normalize note dates in fixture for deterministic pixel comparisons.
    (rich_doc, script, bundle_slug)
}

fn normalize_dates(st: &mut AppState) {
    for n in &mut st.vault.notes {
        n.date = "2026-12-25".to_string();
    }
}

fn load_png_bgra(path: &Path) -> Result<(u32, u32, Vec<u8>), String> {
    unsafe {
        let wic: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| format!("WIC factory: {e}"))?;
        let wide = HSTRING::from(path.to_string_lossy().as_ref());
        let dec = wic
            .CreateDecoderFromFilename(&wide, None, windows::Win32::Foundation::GENERIC_READ, WICDecodeMetadataCacheOnLoad)
            .map_err(|e| format!("CreateDecoderFromFilename: {e}"))?;
        let frame = dec.GetFrame(0).map_err(|e| format!("GetFrame: {e}"))?;
        let mut w = 0u32;
        let mut h = 0u32;
        frame.GetSize(&mut w, &mut h).map_err(|e| format!("GetSize: {e}"))?;
        let conv = wic.CreateFormatConverter().map_err(|e| format!("CreateFormatConverter: {e}"))?;
        conv.Initialize(
            &frame,
            &GUID_WICPixelFormat32bppBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )
        .map_err(|e| format!("conv.Initialize: {e}"))?;
        let stride = w * 4;
        let mut pixels = vec![0u8; (stride * h) as usize];
        conv.CopyPixels(std::ptr::null(), stride, &mut pixels)
            .map_err(|e| format!("CopyPixels: {e}"))?;
        Ok((w, h, pixels))
    }
}

fn compare_images(cur: &[u8], gold: &[u8], w: u32, h: u32) -> (usize, Vec<u8>) {
    let mut diff_px = 0usize;
    let mut diff = vec![0u8; cur.len()];
    let total = (w * h) as usize;
    for i in 0..total {
        let o = i * 4;
        let db = (cur[o] as i32 - gold[o] as i32).abs();
        let dg = (cur[o + 1] as i32 - gold[o + 1] as i32).abs();
        let dr = (cur[o + 2] as i32 - gold[o + 2] as i32).abs();
        if db > CHANNEL_TOL || dg > CHANNEL_TOL || dr > CHANNEL_TOL {
            diff_px += 1;
            diff[o] = 64;
            diff[o + 1] = 64;
            diff[o + 2] = 240;
            diff[o + 3] = 255;
        } else {
            diff[o] = (cur[o] as u16 / 3) as u8;
            diff[o + 1] = (cur[o + 1] as u16 / 3) as u8;
            diff[o + 2] = (cur[o + 2] as u16 / 3) as u8;
            diff[o + 3] = 255;
        }
    }
    (diff_px, diff)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let capture_mode = args.iter().any(|a| a == "--capture");

    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let golden_dir = root.join("test-output").join("golden");
    let current_dir = root.join("test-output").join("current");
    let diff_dir = root.join("test-output").join("diff");
    fs::create_dir_all(&golden_dir).unwrap();
    fs::create_dir_all(&current_dir).unwrap();
    fs::create_dir_all(&diff_dir).unwrap();

    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }

    let tmp_rich = std::env::temp_dir().join(format!("noteva_golden_rich_{}", std::process::id()));
    let tmp_empty = std::env::temp_dir().join(format!("noteva_golden_empty_{}", std::process::id()));
    let (rich_doc, _script, bundle_slug) = seed_rich_vault(&tmp_rich);

    // Prepare empty vault (remove seeded book so Books empty state is exercised).
    let _ = fs::remove_dir_all(&tmp_empty);
    fs::create_dir_all(tmp_empty.join("documents")).unwrap();
    fs::write(tmp_empty.join("documents").join("solo.md"), "# Solo Doc\nReady to write.").unwrap();

    let mut d2d = D2d::new_offscreen(VIEW_W, VIEW_H).expect("offscreen Direct2D");
    d2d.set_font_family("Georgia");

    let mut failures = Vec::new();
    let mut scenes: Vec<(&str, Vec<u8>)> = Vec::new();

    let mut snap = |name: &str, st: &mut AppState, d2d: &mut D2d| {
        render_ui_to_d2d(d2d, st, VIEW_W as f32, VIEW_H as f32);
        let ok = d2d.end();
        assert!(ok, "Direct2D EndDraw failed for {name}");
        let (w, h, bgra) = d2d.read_offscreen_bgra().expect("read_offscreen_bgra");
        assert_eq!((w, h), (VIEW_W, VIEW_H));
        let cur_path = current_dir.join(format!("{name}.png"));
        d2d.write_bgra_png(&cur_path, w, h, &bgra).expect("write current PNG");
        if capture_mode {
            let gold_path = golden_dir.join(format!("{name}.png"));
            d2d.write_bgra_png(&gold_path, w, h, &bgra).expect("write golden PNG");
        }
        scenes.push((name_to_static(name), bgra));
    };

    // 1. Home view with clean vector icons and bundled books.
    let mut st = build_state(tmp_rich.clone());
    normalize_dates(&mut st);
    st.view = View::Home;
    st.active_note = Some(rich_doc.clone());
    st.editor_text = fs::read_to_string(&rich_doc).unwrap();
    snap("01_home", &mut st, &mut d2d);
    assert!(!st.editor_toolbar_open, "toolbar must start collapsed");

    // 2. Empty Books & Scripts view (must expose create actions, never blank).
    let mut st_empty = build_state(tmp_empty.clone());
    normalize_dates(&mut st_empty);
    st_empty.view = View::Books;
    snap("02_books_empty", &mut st_empty, &mut d2d);
    let has_create_book = st_empty.hit_zones.iter().any(|(_, a)| matches!(a, HitAction::PromptNewBook));
    let has_create_script = st_empty.hit_zones.iter().any(|(_, a)| matches!(a, HitAction::PromptNewScript));
    assert!(has_create_book && has_create_script, "Empty Books view must expose Create Book and Create Script");

    // 3. Populated Books & Scripts view.
    st.view = View::Books;
    snap("03_books_populated", &mut st, &mut d2d);

    // 4. Rich Markdown Read view inside bundled book (Properties, Callouts, Table, Code, Diagram, Tasks).
    st.view = View::Write;
    st.editor_mode = EditorMode::Read;
    st.editor_toolbar_open = false;
    st.flow.active = false;
    st.active_book_slug = Some(bundle_slug.clone());
    st.active_note = Some(rich_doc.clone());
    st.editor_text = fs::read_to_string(&rich_doc).unwrap();
    st.editor_scroll = 0.0;
    snap("04_editor_read_rich", &mut st, &mut d2d);
    assert!(st.toolbar_popover_rect.w == 0.0, "collapsed toolbar must keep popover hidden");
    let has_task_hit = st.hit_zones.iter().any(|(_, a)| matches!(a, HitAction::ToggleTaskCheckbox(_)));
    let has_unlink_hit = st.hit_zones.iter().any(|(_, a)| matches!(a, HitAction::RemoveDocFromBook(_, _)));
    let has_open_in_book = st.hit_zones.iter().any(|(_, a)| matches!(a, HitAction::OpenNoteInBook(_, _)));
    assert!(has_open_in_book && has_unlink_hit, "Bundled book side panel must expose sequential doc tabs and unlink");
    let _ = has_task_hit; // Tasks may sit below initial viewport scroll.

    // Scrolled rich view verifying Code, Diagram & interactive Task checkboxes.
    st.editor_scroll = 460.0;
    snap("05_editor_read_scrolled", &mut st, &mut d2d);
    assert!(
        st.hit_zones.iter().any(|(_, a)| matches!(a, HitAction::ToggleTaskCheckbox(_))),
        "Scrolled rich view must expose clickable task checkboxes"
    );

    // 6. Write mode with expanded collapsible toolbar popover + slash autocomplete menu.
    st.editor_scroll = 0.0;
    st.editor_mode = EditorMode::Write;
    st.input_focus = InputFocus::Editor;
    st.editor_text = "# Draft Notes\n\nSome text with ==highlight==, `inline()`, #rust and [[01-beginnings]].\n\n/".to_string();
    st.caret = st.editor_text.chars().count();
    st.sel_anchor = st.caret;
    st.editor_toolbar_open = true;
    snap("06_editor_write_popover", &mut st, &mut d2d);
    assert!(st.toolbar_popover_rect.w > 200.0, "expanded popover must be visible");
    assert!(st.hit_zones.iter().any(|(_, a)| matches!(a, HitAction::ToggleChatMode)), "popover must contain Chat mode button");
    assert!(st.popup_rect.w > 100.0, "slash autocomplete popup must render");

    // 7. Chat Mode active on a document with Thinking companion & side nudge.
    st.editor_toolbar_open = false;
    st.flow.active = true;
    st.flow.draft = "todo: finalize architecture notes".to_string();
    st.flow.thinking_started = Some(Instant::now() - std::time::Duration::from_millis(120));
    st.flow.quote_text = "Keep momentum — structure follows thought.";
    st.flow.quote_started = Some(Instant::now() - std::time::Duration::from_millis(450));
    st.input_focus = InputFocus::FlowChat;
    st.editor_text = fs::read_to_string(&rich_doc).unwrap();
    st.editor_scroll = 0.0;
    snap("07_editor_chat_mode", &mut st, &mut d2d);
    assert!(st.hit_zones.iter().any(|(_, a)| matches!(a, HitAction::FlowSubmit)), "Chat mode must render Send action");

    // 8. Journal & Library multi-select mode (strictly Create Book from Selected, zero bulk delete).
    st.flow.active = false;
    st.flow.clear_runtime();
    st.view = View::Journal;
    st.select_mode = true;
    st.selected_docs = vec![rich_doc.clone()];
    snap("08_journal_select_mode", &mut st, &mut d2d);
    assert!(st.hit_zones.iter().any(|(_, a)| matches!(a, HitAction::PromptCreateBookFromSelected)));
    assert!(
        !st.hit_zones.iter().any(|(_, a)| matches!(a, HitAction::PromptDeleteNote(_, _) | HitAction::PromptDeleteBook(_, _))),
        "Multi-select mode must never expose bulk delete buttons"
    );

    // 9. Settings Appearance showcasing default Graphite theme & rounded corners ON.
    st.select_mode = false;
    st.view = View::Settings;
    st.settings_tab = SettingsTab::Appearance;
    snap("09_settings_onyx", &mut st, &mut d2d);

    // 10. Settings Typography showcasing 12 font styles + live preview card.
    st.settings_tab = SettingsTab::Typography;
    snap("10_settings_typography", &mut st, &mut d2d);

    // 11. Add Document to Book modal when vault has no books (must show + Create Book button).
    st_empty.view = View::Home;
    let solo = tmp_empty.join("documents").join("solo.md");
    st_empty.modal = Some(noteva::ui::state::ModalKind::AddDocToBook(solo));
    st_empty.modal_text.clear();
    st_empty.modal_error.clear();
    snap("11_modal_add_to_book", &mut st_empty, &mut d2d);
    assert!(
        st_empty.hit_zones.iter().any(|(_, a)| matches!(a, HitAction::ModalSubmit)),
        "Add Document to Book modal must expose + Create Book button"
    );

    // 12. Live Preview editing mode (formatted blocks with active line inline raw editor).
    st.modal = None;
    st.view = View::Write;
    st.editor_mode = EditorMode::Write;
    st.cfg.live_preview_edit = true;
    st.input_focus = InputFocus::Editor;
    st.editor_text = fs::read_to_string(&rich_doc).unwrap();
    st.caret = st
        .editor_text
        .find("# System Overview")
        .map(|b| st.editor_text[..b].chars().count())
        .unwrap_or(0);
    st.sel_anchor = st.caret;
    st.editor_scroll = 0.0;
    snap("12_editor_live_preview", &mut st, &mut d2d);
    assert!(
        st.hit_zones.iter().any(|(_, a)| matches!(a, HitAction::JumpEditorToLine(_))),
        "Live Preview mode must make non-active blocks clickable to edit inline"
    );
    st.cfg.live_preview_edit = false;

    // 13. Spatial Canvas mode with connected cards on matte dot grid.
    st.view = View::Board;
    st.board_mode = BoardMode::Canvas;
    st.canvas = noteva::core::canvas::CanvasDoc::default();
    let c1 = st.canvas.add_card(44.0, 64.0, "Research", "Collect core notes & links", 3);
    let c2 = st.canvas.add_card(304.0, 48.0, "Outline", "Structure chapters & flow", 4);
    let c3 = st.canvas.add_card(304.0, 198.0, "Draft", "Write cleanly offline", 0);
    st.canvas.connect(c1, c2, "plan");
    st.canvas.connect(c1, c3, "write");
    snap("13_board_canvas", &mut st, &mut d2d);
    assert!(st.hit_zones.iter().any(|(_, a)| matches!(a, HitAction::CanvasAddCard)));

    // 14. Interactive Graph view with collapsible Filters / Groups / Display inspector panel open.
    st.board_mode = BoardMode::Graph;
    st.graph_scope = GraphScope::AllVault;
    st.graph_filters_open = true;
    snap("14_board_graph_filters", &mut st, &mut d2d);
    assert!(st.hit_zones.iter().any(|(_, a)| matches!(a, HitAction::ToggleGraphOrphans)));

    // 15. Multi-color picker popover + Links side-panel tab.
    st.view = View::Write;
    st.editor_mode = EditorMode::Write;
    st.flow.active = false;
    st.side_tab = SideTab::Links;
    st.editor_toolbar_open = true;
    st.color_picker_open = true;
    st.editor_text = fs::read_to_string(&rich_doc).unwrap();
    st.caret = 0;
    st.sel_anchor = 0;
    snap("15_color_picker", &mut st, &mut d2d);
    assert!(st.color_picker_rect.w > 80.0, "color picker popover must render");
    assert!(st.hit_zones.iter().any(|(_, a)| matches!(a, HitAction::InsertColorSpan("coral"))));
    assert!(st.hit_zones.iter().any(|(_, a)| matches!(a, HitAction::OpenLocalGraph)));
    assert!(st.hit_zones.iter().any(|(_, a)| matches!(a, HitAction::OpenActiveNoteMenu(_, _))));
    st.color_picker_open = false;
    st.editor_toolbar_open = false;
    st.side_tab = SideTab::Info;

    // 16. Local Graph scope with custom Color Group filter and Forces inspector controls.
    st.view = View::Board;
    st.board_mode = BoardMode::Graph;
    st.graph_scope = GraphScope::Local;
    st.graph_filters_open = true;
    st.cfg.graph_groups = vec![noteva::core::config::GraphGroup {
        query: "tag:rust".to_string(),
        color_idx: 3,
    }];
    st.active_note = Some(rich_doc.clone());
    snap("16_graph_local_groups", &mut st, &mut d2d);
    assert!(st.hit_zones.iter().any(|(_, a)| matches!(a, HitAction::AddGraphGroup)));
    assert!(st.hit_zones.iter().any(|(_, a)| matches!(a, HitAction::GraphAdjLinkDist(_))));
    st.cfg.graph_groups.clear();

    // 17. Canvas bidirectional file workflow (linked MD card + text card + named switcher).
    st.view = View::Board;
    st.board_mode = BoardMode::Canvas;
    st.canvas = noteva::core::canvas::CanvasDoc::default();
    let n1 = st.canvas.add_note_card(48.0, 56.0, "System Overview", "Offline architecture & core spec", &rich_doc.to_string_lossy(), 3);
    let n2 = st.canvas.add_card(320.0, 64.0, "Scratch Idea", "Right-click to create .md file", 0);
    st.canvas.connect(n1, n2, "draft");
    snap("17_canvas_note_cards", &mut st, &mut d2d);
    assert!(st.hit_zones.iter().any(|(_, a)| matches!(a, HitAction::CanvasPromptAddNote)));
    assert!(st.hit_zones.iter().any(|(_, a)| matches!(a, HitAction::CanvasOpenCardNote(_))));
    assert!(st.hit_zones.iter().any(|(_, a)| matches!(a, HitAction::CanvasPromptNew)));

    // 18 & 19. New Matte Metal theme (pure black top bar, dark metal body, crimson accent).
    st.cfg.theme_name = "Matte Metal".to_string();
    st.theme = get_theme("Matte Metal");
    st.view = View::Write;
    st.editor_mode = EditorMode::Read;
    st.side_tab = SideTab::Info;
    st.active_book_slug = Some(bundle_slug.clone());
    st.active_note = Some(rich_doc.clone());
    st.editor_text = fs::read_to_string(&rich_doc).unwrap();
    st.editor_scroll = 0.0;
    snap("18_theme_matte_metal", &mut st, &mut d2d);

    st.view = View::Settings;
    st.settings_tab = SettingsTab::Appearance;
    st.scroll_settings = 0.0;
    snap("19_settings_matte_metal", &mut st, &mut d2d);
    assert!(st.hit_zones.iter().any(|(_, a)| matches!(a, HitAction::SetTheme(ref nm) if nm == "Matte Metal")));

    // 20. Matte Metal Write mode showcasing the anodized top-silver-to-black editor gradient.
    st.view = View::Write;
    st.editor_mode = EditorMode::Write;
    st.cfg.show_side_panel = false;
    st.active_book_slug = None;
    st.editor_text = "Hi\n\nSo let's start writing cleanly.\n".to_string();
    st.caret = st.editor_text.chars().count();
    st.sel_anchor = st.caret;
    st.input_focus = InputFocus::Editor;
    snap("20_editor_write_matte_metal", &mut st, &mut d2d);

    // 21. Option A: Pure single-border Chat bar + Right Side AI tab (`Info | Links | Outline | AI`)
    // with dark Translate target popover open (zero Bengali) and Fast CPU speed default.
    st.cfg.show_side_panel = true;
    st.cfg.local_ai_enabled = true;
    st.cfg.local_ai_model = "qwen3.5:2b".to_string();
    st.cfg.local_ai_think = noteva::integrations::local_llm::AiThinkLevel::Fast;
    st.ai.status = noteva::integrations::local_llm::LlmServerStatus::Online(vec![
        "qwen3.5:2b".to_string(),
        "qwen3.5:4b".to_string(),
    ]);
    st.side_tab = SideTab::Ai;
    st.flow.active = true;
    st.flow.draft.clear();
    st.flow.clear_runtime();
    st.ai.result_open = false;
    st.ai.running = false;
    st.ai.action = noteva::integrations::local_llm::AiAction::Translate;
    st.ai.target_lang = "Spanish".to_string();
    st.ai.prompt.clear();
    st.ai.popup = noteva::ui::ai_composer::AiPopup::TargetLang;
    st.input_focus = InputFocus::FlowChat;
    st.editor_text = fs::read_to_string(&rich_doc).unwrap();
    st.editor_scroll = 0.0;
    snap("21_ai_composer_mode", &mut st, &mut d2d);
    assert!(st.ai.popup_rect.w > 80.0, "dark Translate popover must render inside side AI tab");
    assert!(
        st.hit_zones.iter().any(|(_, a)| matches!(
            a,
            HitAction::AiSetTargetLang(l) if l.eq_ignore_ascii_case("bengali")
        )),
        "Translate target popover must include Bengali"
    );

    // 22. Option A running state: original note stays visible & untouched, shared Thinking pill appears
    // above the single-border Chat bar AND orbiting Thinking companion animates in top bar; single Stop button.
    st.ai.close_popup();
    st.ai.action = noteva::integrations::local_llm::AiAction::Organize;
    st.ai.running = true;
    st.ai.result_open = false;
    st.ai.started_at = Some(Instant::now() - std::time::Duration::from_millis(3100));
    st.ai.thinking_text.clear();
    st.ai.result_text.clear();
    snap("22_ai_running_state", &mut st, &mut d2d);
    assert!(st.hit_zones.iter().any(|(_, a)| matches!(a, HitAction::AiStop)));
    assert_eq!(
        st.hit_zones.iter().filter(|(_, a)| matches!(a, HitAction::AiStop)).count(),
        1,
        "Running AI state must render exactly ONE Stop button (no duplicate Cancel)"
    );

    // 23. Option A finished result layer (divider-free canvas preview + 2x2 actions in right AI tab).
    st.ai.running = false;
    st.ai.started_at = None;
    st.ai.result_open = true;
    st.ai.show_trace = true;
    st.ai.last_meta = "Organized · 3.4s · Fast · qwen3.5:2b".to_string();
    st.ai.thinking_text = "Detected headings, key constraints, and two action items. Preserved original wording while structuring Markdown sections.".to_string();
    st.ai.result_text = "# System Overview\n\n## Core Architecture\n- Offline desktop rendering with zero cloud dependency.\n- Atomic `.md` file writes keep local notes safe.\n\n## Next Steps\n- [ ] Review bundled chapter tabs.\n- [ ] Verify local model selection.".to_string();
    st.ai.result_scroll = 0.0;
    snap("22_ai_result_layer", &mut st, &mut d2d);
    assert!(st.hit_zones.iter().any(|(_, a)| matches!(a, HitAction::AiApplyReplace)));
    assert!(st.hit_zones.iter().any(|(_, a)| matches!(a, HitAction::AiToggleCompare)));
    assert!(st.hit_zones.iter().any(|(_, a)| matches!(a, HitAction::AiCopyResult)));
    assert!(st.hit_zones.iter().any(|(_, a)| matches!(a, HitAction::AiDiscard)));

    // 23b. Side-by-side Compare view (Original left | AI Result right).
    st.ai.compare_mode = true;
    st.ai.result_scroll = 0.0;
    snap("25_ai_compare_view", &mut st, &mut d2d);
    st.ai.compare_mode = false;

    // 24. Settings → Local AI tab showing detected loopback models.
    st.flow.active = false;
    st.side_tab = SideTab::Info;
    st.ai.clear_result();
    st.cfg.show_side_panel = true;
    st.view = View::Settings;
    st.settings_tab = SettingsTab::LocalAi;
    st.scroll_settings = 0.0;
    snap("23_settings_local_ai", &mut st, &mut d2d);
    assert!(st.hit_zones.iter().any(|(_, a)| matches!(a, HitAction::ToggleLocalAiEnabled)));
    assert!(st.hit_zones.iter().any(|(_, a)| matches!(a, HitAction::ToggleLocalAiAutostart)));
    assert!(st.hit_zones.iter().any(|(_, a)| matches!(a, HitAction::ProbeLocalAi)));

    // 25. Beginner 1-click model setup inside AI side tab (server online, zero models yet).
    st.view = View::Write;
    st.side_tab = SideTab::Ai;
    st.ai.status = noteva::integrations::local_llm::LlmServerStatus::Online(Vec::new());
    st.cfg.local_ai_model.clear();
    snap("24_ai_beginner_setup", &mut st, &mut d2d);
    assert!(st.hit_zones.iter().any(|(_, a)| matches!(a, HitAction::PullStarterModel)));
    assert!(st.hit_zones.iter().any(|(_, a)| matches!(a, HitAction::CopyPullCommand)));

    let mut failed = false;
    if !capture_mode {
        for (name, cur) in &scenes {
            let gold_path = golden_dir.join(format!("{name}.png"));
            if !gold_path.exists() {
                failures.push(format!("{name}: missing golden baseline (run with --capture)"));
                failed = true;
                continue;
            }
            let (gw, gh, gold) = load_png_bgra(&gold_path).expect("load golden PNG");
            if (gw, gh) != (VIEW_W, VIEW_H) {
                failures.push(format!("{name}: dimension mismatch {gw}x{gh} vs {VIEW_W}x{VIEW_H}"));
                failed = true;
                continue;
            }
            let (diff_px, diff_img) = compare_images(cur, &gold, VIEW_W, VIEW_H);
            let ratio = diff_px as f64 / (VIEW_W as f64 * VIEW_H as f64);
            let diff_path = diff_dir.join(format!("{name}.png"));
            if ratio > MAX_DIFF_RATIO {
                d2d.write_bgra_png(&diff_path, VIEW_W, VIEW_H, &diff_img).expect("write diff PNG");
                failures.push(format!("{name}: pixel drift {:.3}% ({diff_px} px)", ratio * 100.0));
                failed = true;
            } else {
                let _ = fs::remove_file(&diff_path);
                println!("PASS {name} (drift {:.4}%)", ratio * 100.0);
            }
        }
    } else {
        println!("Captured {} Golden UI baselines to {}", scenes.len(), golden_dir.display());
    }

    let _ = fs::remove_dir_all(&tmp_rich);
    let _ = fs::remove_dir_all(&tmp_empty);
    unsafe { CoUninitialize(); }

    if failed {
        for f in &failures {
            eprintln!("FAIL {f}");
        }
        std::process::exit(1);
    }
}

fn name_to_static(s: &str) -> &'static str {
    match s {
        "01_home" => "01_home",
        "02_books_empty" => "02_books_empty",
        "03_books_populated" => "03_books_populated",
        "04_editor_read_rich" => "04_editor_read_rich",
        "05_editor_read_scrolled" => "05_editor_read_scrolled",
        "06_editor_write_popover" => "06_editor_write_popover",
        "07_editor_chat_mode" => "07_editor_chat_mode",
        "08_journal_select_mode" => "08_journal_select_mode",
        "09_settings_onyx" => "09_settings_onyx",
        "10_settings_typography" => "10_settings_typography",
        "11_modal_add_to_book" => "11_modal_add_to_book",
        "12_editor_live_preview" => "12_editor_live_preview",
        "13_board_canvas" => "13_board_canvas",
        "14_board_graph_filters" => "14_board_graph_filters",
        "15_color_picker" => "15_color_picker",
        "16_graph_local_groups" => "16_graph_local_groups",
        "17_canvas_note_cards" => "17_canvas_note_cards",
        "18_theme_matte_metal" => "18_theme_matte_metal",
        "19_settings_matte_metal" => "19_settings_matte_metal",
        "20_editor_write_matte_metal" => "20_editor_write_matte_metal",
        "21_ai_composer_mode" => "21_ai_composer_mode",
        "22_ai_running_state" => "22_ai_running_state",
        "22_ai_result_layer" => "22_ai_result_layer",
        "23_settings_local_ai" => "23_settings_local_ai",
        "24_ai_beginner_setup" => "24_ai_beginner_setup",
        "25_ai_compare_view" => "25_ai_compare_view",
        _ => "scene",
    }
}

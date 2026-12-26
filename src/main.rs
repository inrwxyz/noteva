#![windows_subsystem = "windows"]

use noteva::app::{
    apply_window_attrs, exit_cleanup, load_app_icon, preload_covers, sync_discord, wnd_proc,
    AppCtx, APP_PTR, TIMER_ID,
};
use noteva::core::config::AppConfig;
use noteva::core::sync::{GitHubProbe, SyncStatus, SyncWorker};
use noteva::core::vault::Vault;
use noteva::integrations::discord_rpc::{now_unix_s, DiscordRpc};
use noteva::integrations::smtc_reader::{MediaSnapshot, SmtcReader};
use noteva::integrations::spellcheck::SpellChecker;
use noteva::ui::d2d::D2d;
use noteva::ui::state::{
    AppState, BoardMode, BoardTool, EditorMode, GraphScope, InputFocus, Rect, SettingsTab, SideTab,
    View, SPEC_BINS,
};
use noteva::ui::theme::get_theme;
use std::collections::HashMap;
use std::time::Instant;
use windows::core::w;
use windows::Win32::Foundation::{LPARAM, RECT, WPARAM};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::DragAcceptFiles;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DispatchMessageW, GetClientRect, GetMessageW, GetSystemMetrics, LoadCursorW,
    RegisterClassExW, SendMessageW, SetTimer, SetWindowPos, ShowWindow, TranslateMessage, ICON_BIG,
    ICON_SMALL, IDC_ARROW, MSG, SM_CXSCREEN, SM_CYSCREEN, SWP_FRAMECHANGED, SWP_NOMOVE, SWP_NOSIZE,
    SWP_NOZORDER, SW_SHOW, WM_SETICON, WNDCLASSEXW, WS_OVERLAPPEDWINDOW,
};

fn main() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    let cfg = AppConfig::load();
    let mut vault = Vault::open(cfg.vault_dir.clone());
    vault.auto_detect_external = cfg.auto_detect_external_md;
    if !cfg.external_folders.is_empty() {
        vault.set_external_folders(&cfg.external_folders, &HashMap::new());
    }
    let theme = get_theme(&cfg.theme_name);
    let spell = SpellChecker::new(&cfg.spellcheck_lang);
    let init_note = cfg
        .last_note_path
        .clone()
        .filter(|p| p.is_file() && vault.notes.iter().any(|n| &n.path == p))
        .or_else(|| vault.notes.iter().find(|n| !n.encrypted).map(|n| n.path.clone()))
        .or_else(|| vault.notes.first().map(|n| n.path.clone()));
    let init_text = init_note
        .as_ref()
        .and_then(|p| vault.read_note_with_keys(p, &HashMap::new()).ok())
        .unwrap_or_default();
    let init_locked = cfg.vault_lock_hash.is_some();
    let (scr_w, scr_h) = unsafe {
        (GetSystemMetrics(SM_CXSCREEN).max(1024), GetSystemMetrics(SM_CYSCREEN).max(640))
    };
    let max_w = (scr_w - 48).max(760);
    let max_h = (scr_h - 64).max(460);
    // Keep a spacious centered default launch footprint even if an older config saved smaller values.
    let init_w = cfg.window_w.max(1220).min(max_w);
    let init_h = cfg.window_h.max(740).min(max_h);
    let init_x = ((scr_w - init_w) / 2).max(16);
    let init_y = ((scr_h - init_h) / 2 - 12).max(16);

    unsafe {
        let hinst = GetModuleHandleW(None).unwrap();
        let icon_big = load_app_icon(hinst.into(), true);
        let icon_sm = load_app_icon(hinst.into(), false);
        let class_name = w!("NotevaNativeWindowClass");
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            hIcon: icon_big,
            hIconSm: icon_sm,
            hInstance: hinst.into(),
            lpszClassName: class_name,
            lpfnWndProc: Some(wnd_proc),
            ..Default::default()
        };
        RegisterClassExW(&wc);

        let hwnd = CreateWindowExW(
            Default::default(),
            class_name,
            w!("Noteva"),
            WS_OVERLAPPEDWINDOW,
            init_x,
            init_y,
            init_w,
            init_h,
            None,
            None,
            hinst,
            None,
        )
        .expect("Failed to create Noteva window");

        if !icon_big.is_invalid() {
            let _ = SendMessageW(hwnd, WM_SETICON, WPARAM(ICON_BIG as usize), LPARAM(icon_big.0 as isize));
        }
        if !icon_sm.is_invalid() {
            let _ = SendMessageW(hwnd, WM_SETICON, WPARAM(ICON_SMALL as usize), LPARAM(icon_sm.0 as isize));
        }
        apply_window_attrs(hwnd, cfg.rounded_corners);
        let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER);
        DragAcceptFiles(hwnd, true);

        let mut rc = RECT::default();
        let _ = GetClientRect(hwnd, &mut rc);
        let cw = (rc.right - rc.left).max(1) as u32;
        let ch = (rc.bottom - rc.top).max(1) as u32;
        let canvas = noteva::core::canvas::CanvasDoc::load(&vault.root);
    let mut d2d = D2d::new(hwnd, cw, ch).expect("Failed to initialize Direct2D");
        d2d.set_font_family(&cfg.font_family);

        let mut st = AppState {
            cfg,
            theme,
            vault,
            view: View::Write,
            prev_view: View::Write,
            editor_mode: EditorMode::Write,
            side_tab: SideTab::Info,
            board_mode: BoardMode::Whiteboard,
            board_tool: BoardTool::Pen,
            graph_scope: GraphScope::CurrentBook,
            settings_tab: SettingsTab::Appearance,
            focus_mode: false,
            active_note: init_note,
            active_book_slug: None,
            caret: init_text.chars().count(),
            sel_anchor: init_text.chars().count(),
            editor_text: init_text,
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
            caret_blink_at: Instant::now(),
            ime_composing: String::new(),
            active_ghost: None,
            title_edit_text: String::new(),
            title_edit_rect: Rect::new(-200.0, -200.0, 0.0, 0.0),
            flow: noteva::ui::flow_mode::FlowState::default(),
            ai: noteva::ui::ai_composer::AiState::new(),
            scroll_list: 0.0,
            select_mode: false,
            selected_docs: Vec::new(),
            home_folder_menu_open: false,
            home_folder_btn_rect: Rect::new(-200.0, -200.0, 0.0, 0.0),
            home_folder_menu_rect: Rect::new(-200.0, -200.0, 0.0, 0.0),
            home_folder_filter: None,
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
            canvas,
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
            input_focus: if init_locked { InputFocus::LockPass } else { InputFocus::Editor },
            modal: None,
            modal_text: String::new(),
            modal_error: String::new(),
            show_modal_pass: false,
            locked: init_locked,
            lock_input: String::new(),
            lock_error: String::new(),
            show_lock_pass: false,
            auth_checking: false,
            auth_rx: None,
            session_passphrase: None,
            book_keys: HashMap::new(),
            last_activity_at: Instant::now(),
            spell,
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
            write_phase: 0.0,
            write_buddy_was_active: false,
            top_drag_max_x: (init_w as f32 - 252.0).max(240.0),
            discord: DiscordRpc::new(),
            rpc_start_s: now_unix_s(),
            rpc_anim_step: 0,
            rpc_anim_at: Instant::now(),
            last_rpc_key: String::new(),
        };
        preload_covers(&d2d, &mut st);

        let ctx = Box::new(AppCtx {
            hwnd,
            d2d,
            st,
            win_w: cw as f32,
            win_h: ch as f32,
            in_render: false,
        });
        APP_PTR = Box::into_raw(ctx);

        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetTimer(hwnd, TIMER_ID, 60, None);
        if !APP_PTR.is_null() {
            sync_discord(&mut *APP_PTR);
        }

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).into() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        if !APP_PTR.is_null() {
            let mut boxed = Box::from_raw(APP_PTR);
            exit_cleanup(&mut boxed);
            APP_PTR = std::ptr::null_mut();
        }
        CoUninitialize();
    }
}
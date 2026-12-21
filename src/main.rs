#![windows_subsystem = "windows"]

mod core;
mod integrations;
mod ui;

use crate::core::config::{AppConfig, BgStyle};
use crate::core::crypto::{
    export_encrypted_backup, hash_passphrase, restore_encrypted_backup, verify_passphrase,
};
use crate::core::sync::{GitHubProbe, SyncEvent, SyncJob, SyncStatus, SyncWorker};
use crate::core::templates::list_continuation;
use crate::core::vault::{active_image_tag_index, count_words, extract_image_tags, now_stamp, NoteKind, Vault};
use crate::integrations::discord_rpc::{now_unix_s, DiscordRpc, RpcPayload};
use crate::integrations::smtc_reader::{MediaCmd, MediaSnapshot, SmtcReader};
use crate::integrations::spellcheck::SpellChecker;
use crate::ui::d2d::{D2d, TextAlign};
use crate::ui::editor::{char_to_byte, hit_test_editor};
use crate::ui::side_panel::SIDE_PANEL_W;
use crate::ui::state::{
    AppState, BoardItem, BoardMode, BoardTool, ContextMenuKind, EditorMode, GraphScope, HitAction,
    InputFocus, ModalKind, Rect, SettingsTab, SideTab, View, SPEC_BINS,
};
use crate::ui::theme::get_theme;
use crate::ui::topbar::TOP_BAR_H;
use crate::ui::{
    board_view, books_view, editor, home_view, journal_view, settings_view, side_panel, topbar,
};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_TRANSITIONS_FORCEDISABLED, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_DONOTROUND, DWMWCP_ROUND,
};
use windows::Win32::Graphics::Gdi::{InvalidateRect, ScreenToClient, ValidateRect};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::UI::Input::Ime::{
    ImmGetCompositionStringW, ImmGetContext, ImmReleaseContext, GCS_COMPSTR, GCS_RESULTSTR,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, VK_A, VK_B, VK_BACK, VK_C, VK_CONTROL, VK_DELETE,
    VK_DOWN, VK_END, VK_ESCAPE, VK_F11, VK_H, VK_HOME, VK_I, VK_LEFT, VK_RETURN, VK_RIGHT,
    VK_S, VK_SHIFT, VK_TAB, VK_UP, VK_V, VK_X, VK_Y, VK_Z,
};
use windows::Win32::UI::Shell::{DragAcceptFiles, DragFinish, DragQueryFileW, DragQueryPoint, ShellExecuteW, HDROP};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, GetMessageW,
    GetSystemMetrics, GetWindowRect, IsZoomed, LoadCursorW, LoadImageW, PostQuitMessage,
    RegisterClassExW, SendMessageW, SetTimer, SetWindowPos, ShowWindow, TranslateMessage, HICON,
    HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT, HTCAPTION, HTCLIENT, HTLEFT, HTRIGHT, HTTOP,
    HTTOPLEFT, HTTOPRIGHT, ICON_BIG, ICON_SMALL, IDC_ARROW, IMAGE_ICON, LR_DEFAULTSIZE,
    LR_LOADFROMFILE, MSG, NCCALCSIZE_PARAMS, SM_CXFRAME, SM_CXICON, SM_CXPADDEDBORDER,
    SM_CXSMICON, SM_CYFRAME, SM_CYICON, SM_CYSMICON, SWP_FRAMECHANGED, SWP_NOMOVE, SWP_NOSIZE,
    SWP_NOZORDER, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SW_SHOW, WM_CHAR, WM_DESTROY,
    WM_DROPFILES, WM_ERASEBKGND, WM_IME_COMPOSITION, WM_IME_ENDCOMPOSITION, WM_IME_STARTCOMPOSITION,
    WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCACTIVATE,
    WM_NCCALCSIZE, WM_NCHITTEST, WM_PAINT, WM_RBUTTONDOWN, WM_SETICON, WM_SIZE, WM_TIMER,
    WNDCLASSEXW, WS_OVERLAPPEDWINDOW,
};
use zeroize::Zeroizing;

const TIMER_ID: usize = 1;
const CF_UNICODETEXT: u32 = 13;
const BOTTOM_BAR_H: f32 = 28.0;

struct AppCtx {
    hwnd: HWND,
    d2d: D2d,
    st: AppState,
    win_w: f32,
    win_h: f32,
    in_render: bool,
}

static mut APP_PTR: *mut AppCtx = std::ptr::null_mut();

unsafe fn load_app_icon(hinst: windows::Win32::Foundation::HINSTANCE, big: bool) -> HICON {
    let cx = GetSystemMetrics(if big { SM_CXICON } else { SM_CXSMICON });
    let cy = GetSystemMetrics(if big { SM_CYICON } else { SM_CYSMICON });
    if let Ok(h) = LoadImageW(hinst, PCWSTR(1 as *const u16), IMAGE_ICON, cx, cy, LR_DEFAULTSIZE) {
        if !h.is_invalid() {
            return HICON(h.0);
        }
    }
    let mut cands = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            cands.push(dir.join("assets").join("icon.ico"));
            cands.push(dir.join("icon.ico"));
        }
    }
    cands.push(PathBuf::from("assets").join("icon.ico"));
    for p in cands {
        if p.is_file() {
            let wide: Vec<u16> = p.to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect();
            if let Ok(h) = LoadImageW(None, PCWSTR(wide.as_ptr()), IMAGE_ICON, cx, cy, LR_LOADFROMFILE) {
                if !h.is_invalid() {
                    return HICON(h.0);
                }
            }
        }
    }
    HICON::default()
}

fn open_folder_in_explorer(path: &std::path::Path) {
    let _ = fs::create_dir_all(path);
    let target = HSTRING::from(path.to_string_lossy().as_ref());
    unsafe {
        let _ = ShellExecuteW(None, w!("open"), &target, None, None, SW_SHOW);
    }
}

fn apply_window_attrs(hwnd: HWND, rounded: bool) {
    let pref = if rounded { DWMWCP_ROUND } else { DWMWCP_DONOTROUND };
    let disable_transitions: i32 = 0;
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &pref as *const _ as *const _,
            std::mem::size_of_val(&pref) as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_TRANSITIONS_FORCEDISABLED,
            &disable_transitions as *const _ as *const _,
            std::mem::size_of_val(&disable_transitions) as u32,
        );
    }
}

fn req_redraw(hwnd: HWND) {
    unsafe {
        let _ = InvalidateRect(hwnd, None, false);
    }
}

fn main() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    let cfg = AppConfig::load();
    let vault = Vault::open(cfg.vault_dir.clone());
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
    let init_w = cfg.window_w.max(760);
    let init_h = cfg.window_h.max(460);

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
            130,
            76,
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
            caret: init_text.chars().count(),
            sel_anchor: init_text.chars().count(),
            editor_text: init_text,
            editor_scroll: 0.0,
            editor_max_scroll: 0.0,
            editor_rect: Rect::new(0.0, 0.0, 600.0, 400.0),
            editor_dirty: false,
            last_edit_at: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            dragging_editor: false,
            caret_blink_at: Instant::now(),
            ime_composing: String::new(),
            active_ghost: None,
            title_edit_text: String::new(),
            title_edit_rect: Rect::new(-200.0, -200.0, 0.0, 0.0),
            scroll_list: 0.0,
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
            // Clear and close Discord RPC immediately before optional exit sync runs.
            boxed.st.discord.shutdown();
            if boxed.st.editor_dirty {
                if let Some(p) = boxed.st.active_note.clone() {
                    let _ = boxed.st.vault.save_note_with_keys(&p, &boxed.st.editor_text, &boxed.st.book_keys);
                    boxed.st.sync_dirty = true;
                }
            }
            if boxed.st.cfg.sync_on_close && boxed.st.sync_dirty {
                if let Some(ref gdir) = boxed.st.cfg.gdrive_backup_dir.clone() {
                    boxed.st.sync_worker.send(SyncJob::GDriveBackup {
                        source_dir: boxed.st.vault.root.clone(),
                        gdrive_dir: gdir.clone(),
                        archive_name: "noteva-vault-backup.noteva".to_string(),
                        passphrase: boxed.st.session_passphrase.as_ref().map(|z| z.to_string()),
                    });
                    let _ = boxed.st.sync_worker.rx.recv_timeout(Duration::from_secs(3));
                }
                if boxed.st.cfg.github_sync_enabled && !boxed.st.cfg.github_repo.trim().is_empty() {
                    boxed.st.sync_worker.send(SyncJob::GitHubSync {
                        vault_dir: boxed.st.vault.root.clone(),
                        repo: boxed.st.cfg.github_repo.clone(),
                        expected_account: boxed.st.cfg.github_account.clone(),
                    });
                    let _ = boxed.st.sync_worker.rx.recv_timeout(Duration::from_secs(4));
                }
            }
            // Clear decrypted buffers and keys in memory on exit.
            boxed.st.book_keys.clear();
            boxed.st.session_passphrase = None;
            boxed.st.editor_text.clear();
            boxed.st.cfg.save();
            APP_PTR = std::ptr::null_mut();
        }
        CoUninitialize();
    }
}

fn preload_covers(d2d: &D2d, st: &mut AppState) {
    st.cover_cache.clear();
    st.cover_ambient.clear();
    for b in &st.vault.books {
        if let Some(ref cp) = b.cover_path {
            if let Ok(bytes) = fs::read(cp) {
                let bmp = d2d.decode_bitmap(&bytes, 420, 420);
                if let Some(amb) = d2d.decode_ambient_and_palette(&bytes) {
                    st.cover_ambient.insert(b.slug.clone(), amb);
                }
                st.cover_cache.insert(b.slug.clone(), bmp);
            }
        }
    }
}

fn lock_all_and_zeroize(st: &mut AppState) {
    if st.editor_dirty {
        if let Some(p) = st.active_note.clone() {
            let _ = st.vault.save_note_with_keys(&p, &st.editor_text, &st.book_keys);
        }
        st.editor_dirty = false;
    }
    if st
        .active_note_entry()
        .map(|n| n.encrypted)
        .unwrap_or(false)
    {
        st.editor_text.clear();
        st.undo_stack.clear();
        st.redo_stack.clear();
        st.image_cache.clear();
    }
    st.book_keys.clear();
    st.session_passphrase = None;
    st.vault.reload();
}

fn save_active(ctx: &mut AppCtx, show_toast: bool) {
    if let Some(p) = ctx.st.active_note.clone() {
        match ctx.st.vault.save_note_with_keys(&p, &ctx.st.editor_text, &ctx.st.book_keys) {
            Ok(()) => {
                ctx.st.editor_dirty = false;
                ctx.st.sync_dirty = true;
                if show_toast {
                    ctx.st.show_toast("Saved");
                }
            }
            Err(e) => ctx.st.show_toast(format!("Save failed: {e}")),
        }
    }
}

fn open_note(ctx: &mut AppCtx, path: PathBuf) {
    if ctx.st.editor_dirty {
        save_active(ctx, false);
    }
    // Automatically derive book key from session passphrase if unlocked for this session.
    if let Some(slug) = ctx.st.vault.book_slug_for_path(&path) {
        if ctx.st.vault.is_book_encrypted(&slug) && !ctx.st.book_keys.contains_key(&slug) {
            if let Some(pass) = ctx.st.session_passphrase.clone() {
                if let Ok(key) = ctx.st.vault.derive_book_key(&slug, &pass) {
                    if ctx.st.vault.verify_book_key(&slug, &key).is_ok() {
                        ctx.st.book_keys.insert(slug, key);
                        ctx.st.vault.reload_with_keys(&ctx.st.book_keys);
                    }
                }
            }
        }
    }

    let text = match ctx.st.vault.read_note_with_keys(&path, &ctx.st.book_keys) {
        Ok(t) => t,
        Err(_) => String::new(),
    };
    let len = text.chars().count();
    ctx.st.active_note = Some(path.clone());
    ctx.st.cfg.last_note_path = Some(path);
    ctx.st.cfg.save();
    ctx.st.editor_text = text;
    ctx.st.caret = len;
    ctx.st.sel_anchor = len;
    ctx.st.editor_scroll = 0.0;
    ctx.st.editor_dirty = false;
    ctx.st.undo_stack.clear();
    ctx.st.redo_stack.clear();
    ctx.st.ime_composing.clear();
    ctx.st.active_ghost = None;
    ctx.st.view = View::Write;
    ctx.st.view_anim_start = Some(Instant::now());
    ctx.st.input_focus = InputFocus::Editor;
    ctx.st.caret_blink_at = Instant::now();
    sync_discord(ctx);
}

fn sync_discord(ctx: &mut AppCtx) {
    if !ctx.st.cfg.discord_rpc_enabled || ctx.st.locked {
        if !ctx.st.last_rpc_key.is_empty() {
            ctx.st.discord.clear();
            ctx.st.last_rpc_key.clear();
        }
        return;
    }
    let view_label = match ctx.st.view {
        View::Write => match ctx.st.editor_mode {
            EditorMode::Write => "Writing",
            EditorMode::Read => "Reading",
        },
        View::Books => "Browsing Books",
        View::Journal => "Reading Journal",
        View::Board => "Sketching",
        View::Home => "In Noteva",
        View::Settings => "Configuring Noteva",
    };
    let (book_title, note_title, is_enc) = ctx
        .st
        .active_note_entry()
        .map(|n| (n.book_title.clone(), n.title.clone(), n.encrypted))
        .unwrap_or_default();
    let safe_note = if is_enc { "Encrypted Chapter".to_string() } else { note_title };
    let safe_book = if is_enc { "Locked Book".to_string() } else { book_title };
    let words = if is_enc { 0 } else { count_words(&ctx.st.editor_text) };
    let anim_active = ctx.st.cfg.discord_rpc_animated
        && ctx.st.view == View::Write
        && ctx.st.editor_mode == EditorMode::Write;
    let step = if anim_active { ctx.st.rpc_anim_step % 4 } else { 0 };
    let key = format!(
        "{}|{}|{:?}|{}|{}|{}|{}|{}|{}|{}|{}",
        ctx.st.cfg.discord_rpc_enabled,
        ctx.st.cfg.discord_client_id.trim(),
        ctx.st.cfg.discord_rpc_mode,
        anim_active,
        step,
        ctx.st.media.playing,
        ctx.st.media.title,
        view_label,
        safe_book,
        safe_note,
        words
    );
    if key == ctx.st.last_rpc_key {
        return;
    }
    ctx.st.last_rpc_key = key;
    ctx.st.discord.update(RpcPayload {
        enabled: true,
        client_id: ctx.st.cfg.discord_client_id.clone(),
        mode: ctx.st.cfg.discord_rpc_mode,
        animated: anim_active,
        anim_step: step,
        music_playing: ctx.st.media.playing,
        music_title: ctx.st.media.title.clone(),
        view_label: view_label.to_string(),
        book_title: safe_book,
        note_title: safe_note,
        words,
        start_epoch_s: ctx.st.rpc_start_s,
    });
}

fn draw_ambient(ctx: &AppCtx, w: f32, h: f32) -> bool {
    let t = &ctx.st.theme;
    let style = ctx.st.cfg.bg_style;
    if style == BgStyle::Standard || ctx.st.view == View::Settings {
        return false;
    }
    let bh = (h - TOP_BAR_H - BOTTOM_BAR_H).max(1.0);
    match style {
        BgStyle::Standard => false,
        BgStyle::Horizon => {
            let a = if t.is_light { 0.08 } else { 0.11 };
            ctx.d2d.fill_linear_gradient(0.0, TOP_BAR_H, w, bh, t.title_text.with_alpha(a), t.main_bg.with_alpha(0.0), false);
            true
        }
        BgStyle::Glow => {
            let a = if t.is_light { 0.11 } else { 0.16 };
            ctx.d2d.fill_radial_glow(w * 0.80, h * 0.24, w * 0.56, h * 0.56, t.title_text.with_alpha(a), 0.0, TOP_BAR_H, w, bh);
            ctx.d2d.fill_radial_glow(w * 0.20, h * 0.80, w * 0.48, h * 0.48, t.artist_text.with_alpha(a * 0.72), 0.0, TOP_BAR_H, w, bh);
            true
        }
        BgStyle::Palette => {
            let slug = ctx.st.active_note_entry().map(|n| n.book_slug.as_str()).unwrap_or("");
            let a = if t.is_light { 0.12 } else { 0.18 };
            if let Some((_, pal)) = ctx.st.cover_ambient.get(slug) {
                ctx.d2d.fill_radial_glow(w * 0.78, h * 0.28, w * 0.52, h * 0.52, pal.with_alpha(a), 0.0, TOP_BAR_H, w, bh);
            } else {
                ctx.d2d.fill_radial_glow(w * 0.78, h * 0.28, w * 0.52, h * 0.52, t.title_text.with_alpha(a * 0.8), 0.0, TOP_BAR_H, w, bh);
            }
            true
        }
    }
}

fn draw_bottom_bar(ctx: &mut AppCtx, w: f32, h: f32) {
    let t = ctx.st.theme.clone();
    let y = h - BOTTOM_BAR_H;
    ctx.d2d.fill_rect(0.0, y, w, BOTTOM_BAR_H, t.bottom_bg);
    ctx.d2d.draw_line(0.0, y + 0.5, w, y + 0.5, t.divider, 1.0);

    let is_enc = ctx.st.active_note_entry().map(|n| n.encrypted).unwrap_or(false);
    let ext = if is_enc { ".md.enc" } else { ".md" };
    let save_lbl = if ctx.st.editor_dirty {
        format!("Editing · {ext}")
    } else {
        format!("Saved · {ext}")
    };
    ctx.d2d.draw_ui_text(&save_lbl, 16.0, y, 126.0, BOTTOM_BAR_H, 10.5, t.text_muted, false, TextAlign::Left, true);

    if ctx.st.cfg.smtc_enabled && ctx.st.media.active {
        let track = if ctx.st.media.artist.is_empty() {
            format!("{}  {}", if ctx.st.media.playing { "♪" } else { "❚❚" }, ctx.st.media.title)
        } else {
            format!("{}  {} — {}", if ctx.st.media.playing { "♪" } else { "❚❚" }, ctx.st.media.title, ctx.st.media.artist)
        };
        let r = Rect::new(146.0, y, (w - 390.0).max(80.0), BOTTOM_BAR_H);
        ctx.d2d.draw_ui_text(&track, r.x, r.y, r.w, r.h, 10.5, t.playing_time, false, TextAlign::Left, true);
        ctx.st.push_hit(r, HitAction::ToggleSmtcPlay);
    }

    let words = count_words(&ctx.st.editor_text);
    let read_m = (words / 200).max(1);
    let sync_tag = match &ctx.st.sync_status {
        SyncStatus::Syncing(_) => " · Syncing",
        SyncStatus::Error(_) => " · Sync err",
        _ if ctx.st.sync_dirty => " · Unsynced",
        _ => "",
    };
    ctx.d2d.draw_ui_text(
        &format!("{words}w · {read_m}m{sync_tag}   |   {}", ctx.st.cfg.theme_name),
        w - 250.0,
        y,
        234.0,
        BOTTOM_BAR_H,
        10.5,
        t.text_dim,
        false,
        TextAlign::Right,
        true,
    );
}

fn draw_modal(ctx: &mut AppCtx, w: f32, h: f32) {
    let Some(kind) = ctx.st.modal.clone() else {
        return;
    };
    let t = ctx.st.theme.clone();
    ctx.d2d.fill_rect(0.0, 0.0, w, h, t.top_bg.with_alpha(0.74));
    let is_confirm = matches!(kind, ModalKind::ConfirmDeleteBook(_, _) | ModalKind::ConfirmDeleteNote(_, _));
    let mw = 390.0;
    let mh = if is_confirm { 138.0 } else { 174.0 };
    let mx = (w - mw) * 0.5;
    let my = (h - mh) * 0.5;
    ctx.d2d.fill_rect(mx, my, mw, mh, t.side_bg);
    ctx.d2d.stroke_rect(mx, my, mw, mh, t.border_focus, 1.0);

    let (title, subtitle, is_secret) = match &kind {
        ModalKind::NewBook => ("New Book Title", "Creates a clean book folder and starter chapter.", false),
        ModalKind::NewChapter(_) => ("New Chapter Title", "Adds a chapter inside the selected book.", false),
        ModalKind::NewStory => ("New Story Title", "Saves under stories/ with optional template.", false),
        ModalKind::NewScript => ("New Script Title", "Saves under scripts/ with Act I–III starter.", false),
        ModalKind::NewDocument => ("New Document Title", "Saves under documents/.", false),
        ModalKind::RenameBook(_) => ("Rename Book", "Updates book display title.", false),
        ModalKind::RenameNote(_) => ("Rename Note", "Renames the Markdown file cleanly.", false),
        ModalKind::ConfirmDeleteBook(_, name) => ("Move Book to Trash?", name.as_str(), false),
        ModalKind::ConfirmDeleteNote(_, name) => ("Move Note to Trash?", name.as_str(), false),
        ModalKind::SetLockPass => ("Set App Password", "Used for App Lock and optional per-book encryption.", true),
        ModalKind::VerifyOldPassForChange => ("Current Password", "Verify current password before re-encrypting books.", true),
        ModalKind::NewLockPassAfterVerify(_) => ("New Password", "All encrypted books will be re-encrypted cleanly.", true),
        ModalKind::EncryptBook(_) => ("Encrypt Book (AES-256-GCM)", "Warning: forgotten password cannot be recovered.", true),
        ModalKind::UnlockBook(_) => ("Unlock Encrypted Book", "Decrypted in memory only; locks on close or idle.", true),
        ModalKind::RemoveBookEncryption(_) => ("Remove Book Encryption", "Enter passphrase to restore plain .md files.", true),
        ModalKind::ExportBackup => ("Backup Passphrase (AES-256-GCM)", "Encrypts full vault into one .noteva file.", true),
        ModalKind::ExportBookBackup(_) => ("Book Backup Passphrase", "Exports this book into an encrypted .noteva file.", true),
        ModalKind::RestoreBackup(_) => ("Enter Backup Passphrase", "Restores files safely into active vault.", true),
        ModalKind::LinkNoteFromGraph(_) => ("Connect Note", "Type target note title or filename stem to add [[link]].", false),
    };
    ctx.d2d.draw_ui_text(title, mx + 20.0, my + 14.0, mw - 40.0, 22.0, 13.0, t.title_text, true, TextAlign::Left, true);
    let sub_lbl = if is_confirm {
        format!("\"{subtitle}\" will move to Recoverable Trash.")
    } else {
        subtitle.to_string()
    };
    ctx.d2d.draw_ui_text(&sub_lbl, mx + 20.0, my + 36.0, mw - 40.0, 18.0, 10.6, t.text_dim, false, TextAlign::Left, true);

    if !is_confirm {
        let ir = Rect::new(mx + 20.0, my + 62.0, mw - 40.0, 32.0);
        ctx.d2d.fill_rect(ir.x, ir.y, ir.w, ir.h, t.control_bg);
        ctx.d2d.stroke_rect(ir.x, ir.y, ir.w, ir.h, t.border_focus, 1.0);
        let text_w = if is_secret { ir.w - 44.0 } else { ir.w - 20.0 };
        let shown = if is_secret && !ctx.st.show_modal_pass {
            "•".repeat(ctx.st.modal_text.chars().count())
        } else {
            ctx.st.modal_text.clone()
        };
        let caret = if (ctx.st.caret_blink_at.elapsed().as_millis() / 530) % 2 == 0 { "|" } else { "" };
        ctx.d2d.draw_ui_text(&format!("{shown}{caret}"), ir.x + 10.0, ir.y, text_w, ir.h, 12.2, t.text_bright, false, TextAlign::Left, true);
        if is_secret {
            let eye_r = Rect::new(ir.x + ir.w - 30.0, ir.y + 1.0, 28.0, ir.h - 2.0);
            if ctx.st.is_hovered(eye_r) {
                ctx.d2d.fill_rect(eye_r.x, eye_r.y, eye_r.w, eye_r.h, t.control_hover);
            }
            ctx.d2d.draw_eye_icon(
                eye_r.x + eye_r.w * 0.5,
                eye_r.y + eye_r.h * 0.5,
                ctx.st.show_modal_pass,
                if ctx.st.show_modal_pass || ctx.st.is_hovered(eye_r) { t.title_text } else { t.text_muted },
            );
            ctx.st.push_hit(eye_r, HitAction::ToggleShowModalPass);
            ctx.st.push_tip(eye_r, if ctx.st.show_modal_pass { "Hide password" } else { "Show password" });
        }
        if !ctx.st.modal_error.is_empty() {
            ctx.d2d.draw_ui_text(
                &ctx.st.modal_error,
                mx + 20.0,
                ir.y + ir.h + 6.0,
                mw - 40.0,
                18.0,
                10.6,
                crate::ui::theme::Rgba::rgb(232, 108, 108),
                false,
                TextAlign::Left,
                true,
            );
        }
    }

    let c_r = Rect::new(mx + mw - 186.0, my + mh - 40.0, 78.0, 26.0);
    let o_r = Rect::new(mx + mw - 100.0, my + mh - 40.0, 80.0, 26.0);
    ctx.d2d.fill_rounded(c_r.x, c_r.y, c_r.w, c_r.h, 2.0, t.control_bg);
    ctx.d2d.fill_rounded(o_r.x, o_r.y, o_r.w, o_r.h, 2.0, t.control_active);
    ctx.d2d.draw_ui_text("Cancel", c_r.x, c_r.y, c_r.w, c_r.h, 11.2, t.text_muted, false, TextAlign::Center, true);
    ctx.d2d.draw_ui_text(if is_confirm { "Delete" } else { "Confirm" }, o_r.x, o_r.y, o_r.w, o_r.h, 11.2, t.text_bright, true, TextAlign::Center, true);
    ctx.st.push_hit(c_r, HitAction::ModalCancel);
    ctx.st.push_hit(o_r, HitAction::ModalSubmit);
}

fn draw_lock_screen(ctx: &mut AppCtx, w: f32, h: f32) {
    let t = ctx.st.theme.clone();
    ctx.d2d.fill_rect(0.0, TOP_BAR_H, w, h - TOP_BAR_H, t.main_bg);
    let cx = w * 0.5;
    let cy = h * 0.48;
    ctx.d2d.draw_text("Noteva Locked", cx - 140.0, cy - 66.0, 280.0, 30.0, 20.0, t.title_text, true, TextAlign::Center, true);
    ctx.d2d.draw_ui_text("Enter your passphrase to continue", cx - 160.0, cy - 34.0, 320.0, 20.0, 11.5, t.text_muted, false, TextAlign::Center, true);

    let ir = Rect::new(cx - 140.0, cy - 2.0, 280.0, 32.0);
    ctx.d2d.fill_rect(ir.x, ir.y, ir.w, ir.h, t.control_bg);
    ctx.d2d.stroke_rect(ir.x, ir.y, ir.w, ir.h, if !ctx.st.lock_error.is_empty() { crate::ui::theme::Rgba::rgb(232, 108, 108) } else { t.border_focus }, 1.0);
    let shown = if ctx.st.show_lock_pass {
        ctx.st.lock_input.clone()
    } else {
        "•".repeat(ctx.st.lock_input.chars().count())
    };
    let caret = if !ctx.st.auth_checking && (ctx.st.caret_blink_at.elapsed().as_millis() / 530) % 2 == 0 { "|" } else { "" };
    ctx.d2d.draw_ui_text(&format!("{shown}{caret}"), ir.x + 10.0, ir.y, ir.w - 46.0, ir.h, 12.5, t.text_bright, false, TextAlign::Left, true);

    let eye_r = Rect::new(ir.x + ir.w - 30.0, ir.y + 1.0, 28.0, ir.h - 2.0);
    if ctx.st.is_hovered(eye_r) {
        ctx.d2d.fill_rect(eye_r.x, eye_r.y, eye_r.w, eye_r.h, t.control_hover);
    }
    ctx.d2d.draw_eye_icon(
        eye_r.x + eye_r.w * 0.5,
        eye_r.y + eye_r.h * 0.5,
        ctx.st.show_lock_pass,
        if ctx.st.show_lock_pass || ctx.st.is_hovered(eye_r) { t.title_text } else { t.text_muted },
    );
    ctx.st.push_hit(eye_r, HitAction::ToggleShowLockPass);

    let ur = Rect::new(cx - 58.0, cy + 42.0, 116.0, 28.0);
    ctx.d2d.fill_rounded(ur.x, ur.y, ur.w, ur.h, 2.0, if ctx.st.auth_checking { t.control_bg } else { t.control_active });
    ctx.d2d.draw_ui_text(
        if ctx.st.auth_checking { "Checking..." } else { "Unlock" },
        ur.x,
        ur.y,
        ur.w,
        ur.h,
        12.0,
        if ctx.st.auth_checking { t.text_muted } else { t.text_bright },
        true,
        TextAlign::Center,
        true,
    );
    if !ctx.st.auth_checking {
        ctx.st.push_hit(ur, HitAction::UnlockSubmit);
    }
    if !ctx.st.lock_error.is_empty() {
        ctx.d2d.draw_ui_text(
            &ctx.st.lock_error,
            cx - 160.0,
            cy + 80.0,
            320.0,
            20.0,
            11.0,
            crate::ui::theme::Rgba::rgb(232, 108, 108),
            false,
            TextAlign::Center,
            true,
        );
    }
}

fn draw_context_menu(ctx: &mut AppCtx, w: f32, h: f32) {
    let Some((mx, my, kind)) = ctx.st.ctx_menu.clone() else {
        return;
    };
    let t = ctx.st.theme.clone();
    let items: Vec<(String, HitAction)> = match kind {
        ContextMenuKind::Attachment(name) => vec![
            ("Pin at Cursor".into(), HitAction::TagAttachmentAtCaret(name.clone())),
            ("Attach Image...".into(), HitAction::AttachImage),
            ("Remove Tag".into(), HitAction::RemoveAttachmentTag(name)),
        ],
        ContextMenuKind::Editor { spell_span, suggestions } => {
            let mut v = Vec::new();
            if let Some((sc, lc, _)) = spell_span {
                for sg in suggestions {
                    v.push((format!("Fix → {sg}"), HitAction::ReplaceSpellWord(sc, lc, sg)));
                }
            }
            v.push(("Attach Screenshot...".into(), HitAction::AttachImage));
            v.push(("Insert Link [[ ]]".into(), HitAction::InsertLink));
            v.push(("Insert Timestamp".into(), HitAction::InsertDate));
            v.push(("Save Note".into(), HitAction::SaveNow));
            v
        }
        ContextMenuKind::Book(slug) => {
            let bk = ctx.st.vault.books.iter().find(|b| b.slug == slug).cloned();
            let title = bk.as_ref().map(|b| b.meta.title.clone()).unwrap_or_else(|| slug.clone());
            let enc = bk.as_ref().map(|b| b.meta.encrypted).unwrap_or(false);
            let sync_on = bk.as_ref().map(|b| b.meta.sync_enabled).unwrap_or(false);
            let unlocked = ctx.st.is_book_unlocked(&slug);
            let mut v = vec![
                ("Open".into(), HitAction::OpenBook(slug.clone())),
                ("New Chapter".into(), HitAction::PromptNewChapter(slug.clone())),
                ("Rename".into(), HitAction::PromptRenameBook(slug.clone())),
                ("Set Cover...".into(), HitAction::SetBookCover(slug.clone())),
            ];
            if enc {
                if unlocked {
                    v.push(("Lock Book".into(), HitAction::LockBookNow(slug.clone())));
                } else {
                    v.push(("Unlock Book...".into(), HitAction::PromptUnlockBook(slug.clone())));
                }
                v.push(("Remove Encryption...".into(), HitAction::PromptRemoveBookEncryption(slug.clone())));
            } else {
                v.push(("Encrypt & Lock Book...".into(), HitAction::PromptEncryptBook(slug.clone())));
            }
            v.push((
                if sync_on { "Sync Badge: On (toggle)".into() } else { "Sync Badge: Off (toggle)".into() },
                HitAction::ToggleBookSync(slug.clone()),
            ));
            v.push(("Backup Book (.noteva)...".into(), HitAction::PromptBackupBook(slug.clone())));
            v.push(("Delete Book...".into(), HitAction::PromptDeleteBook(slug, title)));
            v
        }
        ContextMenuKind::Note(path) => {
            let entry = ctx.st.vault.notes.iter().find(|n| n.path == path).cloned();
            let title = entry.as_ref().map(|n| n.title.clone()).unwrap_or_else(|| "Note".into());
            let done = entry.as_ref().map(|n| n.done).unwrap_or(false);
            vec![
                ("Open".into(), HitAction::OpenNote(path.clone())),
                ("Rename".into(), HitAction::PromptRenameNote(path.clone())),
                (if done { "Mark as Draft".into() } else { "Mark as Done".into() }, HitAction::ToggleNoteDone(path.clone())),
                ("Delete Note...".into(), HitAction::PromptDeleteNote(path, title)),
            ]
        }
    };
    let mw = 196.0;
    let row_h = 25.0;
    let mh = items.len() as f32 * row_h + 8.0;
    let x = mx.clamp(6.0, (w - mw - 6.0).max(6.0));
    let y = my.clamp(TOP_BAR_H + 2.0, (h - mh - 6.0).max(TOP_BAR_H + 2.0));
    ctx.d2d.fill_rect(x, y, mw, mh, t.top_bg.with_alpha(0.98));
    ctx.d2d.stroke_rect(x, y, mw, mh, t.border_focus, 1.0);
    for (i, (lbl, act)) in items.into_iter().enumerate() {
        let rr = Rect::new(x + 4.0, y + 4.0 + i as f32 * row_h, mw - 8.0, row_h);
        if ctx.st.is_hovered(rr) {
            ctx.d2d.fill_rect(rr.x, rr.y, rr.w, rr.h, t.control_active);
        }
        let col = if lbl.starts_with("Delete") { t.artist_text } else if lbl.starts_with("Fix →") { t.title_text } else { t.text_bright };
        ctx.d2d.draw_ui_text(&lbl, rr.x + 8.0, rr.y, rr.w - 16.0, rr.h, 11.0, col, false, TextAlign::Left, true);
        ctx.st.push_hit(rr, act);
    }
}

fn render(ctx: &mut AppCtx) {
    if ctx.in_render {
        return;
    }
    ctx.in_render = true;

    // Run COM-backed spellcheck before BeginDraw so STA message pumping cannot re-enter Direct2D.
    if !ctx.st.locked
        && ctx.st.view == View::Write
        && ctx.st.editor_mode == EditorMode::Write
        && ctx.st.active_note.is_some()
    {
        let enc_locked = ctx
            .st
            .active_note_entry()
            .map(|n| n.encrypted && !ctx.st.is_book_unlocked(&n.book_slug))
            .unwrap_or(false);
        if !enc_locked {
            ctx.st.spell.refresh(&ctx.st.editor_text, ctx.st.cfg.spellcheck_enabled);
        }
    }

    let scale = ctx.st.cfg.ui_scale.clamp(0.85, 1.35);
    let w = (ctx.win_w / scale).max(400.0);
    let h = (ctx.win_h / scale).max(300.0);
    ctx.st.hit_zones.clear();
    ctx.st.hover_tip = None;

    let bg = ctx.st.theme.main_bg;
    ctx.d2d.begin(bg);
    ctx.d2d.set_scale(scale);

    topbar::draw(&mut ctx.d2d, &mut ctx.st, w);

    if ctx.st.locked {
        draw_lock_screen(ctx, w, h);
    } else {
        let ambient = draw_ambient(ctx, w, h);
        let body_y = TOP_BAR_H;
        let body_h = (h - TOP_BAR_H - BOTTOM_BAR_H).max(120.0);
        let show_side = !ctx.st.focus_mode
            && matches!(ctx.st.view, View::Write | View::Home)
            && w >= 760.0;
        let side_w = if show_side { SIDE_PANEL_W } else { 0.0 };
        let main_r = Rect::new(0.0, body_y, (w - side_w).max(260.0), body_h);

        match ctx.st.view {
            View::Home => home_view::draw(&mut ctx.d2d, &mut ctx.st, main_r, ambient),
            View::Write => editor::draw(&mut ctx.d2d, &mut ctx.st, main_r, ambient),
            View::Books => books_view::draw(&mut ctx.d2d, &mut ctx.st, main_r, ambient),
            View::Journal => journal_view::draw(&mut ctx.d2d, &mut ctx.st, main_r, ambient),
            View::Board => board_view::draw(&mut ctx.d2d, &mut ctx.st, main_r, ambient),
            View::Settings => settings_view::draw(&mut ctx.d2d, &mut ctx.st, main_r, ambient),
        }

        if show_side {
            side_panel::draw(&mut ctx.d2d, &mut ctx.st, Rect::new(main_r.w, body_y, side_w, body_h), ambient);
        }
        draw_bottom_bar(ctx, w, h);
        draw_modal(ctx, w, h);
        draw_context_menu(ctx, w, h);
    }

    if let Some((msg, at)) = ctx.st.toast.clone() {
        if at.elapsed() < Duration::from_secs(3) {
            let t = ctx.st.theme.clone();
            let tw = (msg.chars().count() as f32 * 6.8 + 30.0).clamp(110.0, w - 40.0);
            let tx = (w - tw) * 0.5;
            let ty = h - BOTTOM_BAR_H - 38.0;
            ctx.d2d.fill_rect(tx, ty, tw, 26.0, t.top_bg.with_alpha(0.95));
            ctx.d2d.stroke_rect(tx, ty, tw, 26.0, t.border_focus, 1.0);
            ctx.d2d.draw_ui_text(&msg, tx + 8.0, ty, tw - 16.0, 26.0, 11.0, t.text_bright, false, TextAlign::Center, true);
        } else {
            ctx.st.toast = None;
        }
    }

    if !ctx.st.locked {
        if let Some((tip, anchor)) = ctx.st.hover_tip.clone() {
            if ctx.st.modal.is_none() && ctx.st.ctx_menu.is_none() {
                let tw = (tip.chars().count() as f32 * 6.2 + 18.0).clamp(44.0, 320.0);
                let tx = (anchor.x + anchor.w * 0.5 - tw * 0.5).clamp(6.0, (w - tw - 6.0).max(6.0));
                let ty = (anchor.y + anchor.h + 5.0).min(h - 26.0);
                let t = ctx.st.theme.clone();
                ctx.d2d.fill_rect(tx, ty, tw, 21.0, t.top_bg.with_alpha(0.96));
                ctx.d2d.stroke_rect(tx, ty, tw, 21.0, t.border_focus, 1.0);
                ctx.d2d.draw_ui_text(&tip, tx + 6.0, ty, tw - 12.0, 21.0, 10.5, t.text_bright, false, TextAlign::Center, true);
            }
        }
    }

    if !ctx.d2d.end() {
        let _ = D2d::new(ctx.hwnd, ctx.win_w.max(1.0) as u32, ctx.win_h.max(1.0) as u32).map(|mut nd| {
            nd.set_font_family(&ctx.st.cfg.font_family);
            ctx.d2d = nd;
            // Rebuild all GPU bitmaps so none belong to the discarded Direct2D factory.
            ctx.st.image_cache.clear();
            preload_covers(&ctx.d2d, &mut ctx.st);
        });
    }
    ctx.in_render = false;
}

fn replace_selection(ctx: &mut AppCtx, insert: &str) {
    ctx.st.push_undo();
    let (a, b) = if ctx.st.caret < ctx.st.sel_anchor {
        (ctx.st.caret, ctx.st.sel_anchor)
    } else {
        (ctx.st.sel_anchor, ctx.st.caret)
    };
    let ba = char_to_byte(&ctx.st.editor_text, a);
    let bb = char_to_byte(&ctx.st.editor_text, b);
    ctx.st.editor_text.replace_range(ba..bb, insert);
    let next = a + insert.chars().count();
    ctx.st.caret = next;
    ctx.st.sel_anchor = next;
    ctx.st.editor_dirty = true;
    ctx.st.last_edit_at = Some(Instant::now());
    ctx.st.caret_blink_at = Instant::now();
}

fn wrap_selection(ctx: &mut AppCtx, before: &str, after: &str) {
    ctx.st.push_undo();
    let (a, b) = if ctx.st.caret < ctx.st.sel_anchor {
        (ctx.st.caret, ctx.st.sel_anchor)
    } else {
        (ctx.st.sel_anchor, ctx.st.caret)
    };
    let ba = char_to_byte(&ctx.st.editor_text, a);
    let bb = char_to_byte(&ctx.st.editor_text, b);
    let inner = if a == b { "text".to_string() } else { ctx.st.editor_text[ba..bb].to_string() };
    let wrapped = format!("{before}{inner}{after}");
    ctx.st.editor_text.replace_range(ba..bb, &wrapped);
    ctx.st.caret = a + before.chars().count() + inner.chars().count();
    ctx.st.sel_anchor = a + before.chars().count();
    ctx.st.editor_dirty = true;
    ctx.st.last_edit_at = Some(Instant::now());
}

fn prefix_current_line(ctx: &mut AppCtx, prefix: &str) {
    ctx.st.push_undo();
    let bpos = char_to_byte(&ctx.st.editor_text, ctx.st.caret);
    let ls = ctx.st.editor_text[..bpos].rfind('\n').map(|i| i + 1).unwrap_or(0);
    ctx.st.editor_text.insert_str(ls, prefix);
    let delta = prefix.chars().count();
    ctx.st.caret += delta;
    ctx.st.sel_anchor = ctx.st.caret;
    ctx.st.editor_dirty = true;
    ctx.st.last_edit_at = Some(Instant::now());
}

fn handle_smart_enter(ctx: &mut AppCtx) {
    let bpos = char_to_byte(&ctx.st.editor_text, ctx.st.caret);
    let ls = ctx.st.editor_text[..bpos].rfind('\n').map(|i| i + 1).unwrap_or(0);
    let line = ctx.st.editor_text[ls..bpos].to_string();
    if let Some(next_prefix) = list_continuation(&line) {
        if next_prefix.is_empty() {
            // Empty list marker: clear the marker instead of nesting another blank bullet.
            ctx.st.push_undo();
            ctx.st.editor_text.replace_range(ls..bpos, "");
            ctx.st.caret = ctx.st.editor_text[..ls].chars().count();
            ctx.st.sel_anchor = ctx.st.caret;
            ctx.st.editor_dirty = true;
            ctx.st.last_edit_at = Some(Instant::now());
            return;
        }
        replace_selection(ctx, &format!("\n{next_prefix}"));
        return;
    }
    replace_selection(ctx, "\n");
}

fn handle_smart_tab(ctx: &mut AppCtx) {
    if ctx.st.cfg.spellcheck_enabled {
        ctx.st.spell.refresh(&ctx.st.editor_text, true);
        if let Some(err) = ctx.st.spell.error_at_char(ctx.st.caret).cloned() {
            if let Some(first) = ctx.st.spell.suggestions(&err.word, 1).into_iter().next() {
                replace_char_range(ctx, err.start_char, err.len_char, &first);
                return;
            }
        }
    }
    if ctx.st.cfg.templates_enabled {
        if let Some(ghost) = ctx.st.active_ghost {
            replace_selection(ctx, ghost);
            return;
        }
    }
    replace_selection(ctx, "  ");
}

fn commit_title_edit(ctx: &mut AppCtx) {
    let new_title = ctx.st.title_edit_text.trim().to_string();
    ctx.st.input_focus = InputFocus::Editor;
    ctx.st.caret_blink_at = Instant::now();
    let Some(ap) = ctx.st.active_note.clone() else {
        return;
    };
    let cur_title = ctx
        .st
        .active_note_entry()
        .map(|n| n.title.clone())
        .unwrap_or_default();
    if new_title.is_empty() || new_title == cur_title {
        return;
    }
    if ctx.st.editor_dirty {
        save_active(ctx, false);
    }
    match ctx.st.vault.rename_note(&ap, &new_title, &ctx.st.book_keys) {
        Ok(new_p) => {
            ctx.st.active_note = Some(new_p.clone());
            ctx.st.cfg.last_note_path = Some(new_p.clone());
            ctx.st.cfg.save();
            if let Ok(t) = ctx.st.vault.read_note_with_keys(&new_p, &ctx.st.book_keys) {
                ctx.st.editor_text = t;
                let max_c = ctx.st.editor_text.chars().count();
                ctx.st.caret = ctx.st.caret.min(max_c);
                ctx.st.sel_anchor = ctx.st.caret;
            }
            ctx.st.sync_dirty = true;
            ctx.st.show_toast("Renamed");
            sync_discord(ctx);
        }
        Err(e) => ctx.st.show_toast(e),
    }
}

fn is_supported_image_ext(path: &std::path::Path) -> bool {
    matches!(
        path.extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
            .as_deref(),
        Some("png" | "jpg" | "jpeg" | "webp" | "bmp")
    )
}

fn insert_image_tag_at_caret(ctx: &mut AppCtx, name: &str) -> usize {
    let cb = char_to_byte(&ctx.st.editor_text, ctx.st.caret);
    let prefix = if cb == 0 || ctx.st.editor_text[..cb].ends_with('\n') {
        ""
    } else {
        "\n"
    };
    let snippet = format!("{prefix}![[{name}]]\n");
    replace_selection(ctx, &snippet);
    let after = char_to_byte(&ctx.st.editor_text, ctx.st.caret);
    let before = &ctx.st.editor_text[..after.min(ctx.st.editor_text.len())];
    before.lines().count().max(1)
}

fn handle_dropped_files(ctx: &mut AppCtx, paths: Vec<PathBuf>, drop_x: f32, drop_y: f32) {
    if ctx.st.locked {
        ctx.st.show_toast("Unlock Noteva first");
        return;
    }
    let Some(ap) = ctx.st.active_note.clone() else {
        ctx.st.show_toast("Open a note first to pin screenshots");
        return;
    };
    let images: Vec<PathBuf> = paths.into_iter().filter(|p| p.is_file() && is_supported_image_ext(p)).collect();
    if images.is_empty() {
        ctx.st.show_toast("Drop PNG, JPG, WEBP, or BMP images");
        return;
    }
    // Snap insertion to the dropped line when dragging directly over the editor canvas.
    if ctx.st.view == View::Write && ctx.st.editor_mode == EditorMode::Write && ctx.st.editor_rect.contains(drop_x, drop_y) {
        let hit = hit_test_editor(&mut ctx.d2d, &ctx.st, drop_x, drop_y);
        let bpos = char_to_byte(&ctx.st.editor_text, hit);
        let le = ctx.st.editor_text[bpos..]
            .find('\n')
            .map(|i| bpos + i)
            .unwrap_or(ctx.st.editor_text.len());
        let line_end_char = ctx.st.editor_text[..le].chars().count();
        ctx.st.caret = line_end_char;
        ctx.st.sel_anchor = line_end_char;
        ctx.st.input_focus = InputFocus::Editor;
    }

    let mut pinned = 0usize;
    let mut last_name = String::new();
    let mut last_line = 1usize;
    let mut last_err: Option<String> = None;
    for img in images {
        match ctx.st.vault.attach_image_for_note(Some(&ap), &img, &ctx.st.book_keys) {
            Ok(name) => {
                ctx.st.image_cache.clear();
                last_line = insert_image_tag_at_caret(ctx, &name);
                last_name = name;
                pinned += 1;
            }
            Err(e) => last_err = Some(e),
        }
    }
    if pinned > 0 {
        save_active(ctx, false);
        if pinned == 1 {
            ctx.st.show_toast(format!("Pinned {last_name} at line {last_line}"));
        } else {
            ctx.st.show_toast(format!("Pinned {pinned} images"));
        }
    } else if let Some(e) = last_err {
        ctx.st.show_toast(e);
    }
}

fn replace_char_range(ctx: &mut AppCtx, start_char: usize, len_char: usize, repl: &str) {
    ctx.st.push_undo();
    let ba = char_to_byte(&ctx.st.editor_text, start_char);
    let bb = char_to_byte(&ctx.st.editor_text, start_char + len_char);
    ctx.st.editor_text.replace_range(ba..bb, repl);
    let next = start_char + repl.chars().count();
    ctx.st.caret = next;
    ctx.st.sel_anchor = next;
    ctx.st.editor_dirty = true;
    ctx.st.last_edit_at = Some(Instant::now());
    ctx.st.caret_blink_at = Instant::now();
}

fn handle_action(ctx: &mut AppCtx, act: HitAction) {
    ctx.st.ctx_menu = None;
    ctx.st.touch_activity();
    match act {
        HitAction::NavHome => {
            ctx.st.home_anim_start = Some(Instant::now());
            ctx.st.focus_mode = false;
            ctx.st.view = View::Home;
            ctx.st.input_focus = InputFocus::None;
        }
        HitAction::NavWrite => {
            ctx.st.view = View::Write;
            ctx.st.input_focus = InputFocus::Editor;
            ctx.st.caret_blink_at = Instant::now();
        }
        HitAction::NavBooks => {
            ctx.st.view = View::Books;
            ctx.st.focus_mode = false;
            ctx.st.scroll_list = 0.0;
        }
        HitAction::NavJournal => {
            ctx.st.view = View::Journal;
            ctx.st.focus_mode = false;
            ctx.st.scroll_list = 0.0;
        }
        HitAction::NavBoard => {
            ctx.st.view = View::Board;
            ctx.st.focus_mode = false;
        }
        HitAction::NavSettings => {
            if ctx.st.view == View::Settings {
                ctx.st.view = ctx.st.prev_view;
            } else {
                ctx.st.prev_view = ctx.st.view;
                ctx.st.view = View::Settings;
            }
            ctx.st.focus_mode = false;
            ctx.st.scroll_settings = 0.0;
        }
        HitAction::ToggleFocus => {
            ctx.st.focus_mode = !ctx.st.focus_mode;
            if ctx.st.focus_mode {
                ctx.st.view = View::Write;
                ctx.st.input_focus = InputFocus::Editor;
            }
        }
        HitAction::ToggleSmtcPlay => ctx.st.smtc.send(MediaCmd::TogglePlayPause),
        HitAction::SmtcPrev => ctx.st.smtc.send(MediaCmd::Prev),
        HitAction::SmtcNext => ctx.st.smtc.send(MediaCmd::Next),
        HitAction::WinMinimize => unsafe { let _ = ShowWindow(ctx.hwnd, SW_MINIMIZE); },
        HitAction::WinMaximize => unsafe {
            let _ = ShowWindow(ctx.hwnd, if IsZoomed(ctx.hwnd).as_bool() { SW_RESTORE } else { SW_MAXIMIZE });
        },
        HitAction::WinClose => unsafe { let _ = DestroyWindow(ctx.hwnd); },
        HitAction::OpenNote(p) => open_note(ctx, p),
        HitAction::OpenBook(slug) => {
            if ctx.st.vault.is_book_encrypted(&slug) && !ctx.st.book_keys.contains_key(&slug) {
                if let Some(pass) = ctx.st.session_passphrase.clone() {
                    if let Ok(key) = ctx.st.vault.derive_book_key(&slug, &pass) {
                        if ctx.st.vault.verify_book_key(&slug, &key).is_ok() {
                            ctx.st.book_keys.insert(slug.clone(), key);
                            ctx.st.vault.reload_with_keys(&ctx.st.book_keys);
                        }
                    }
                }
            }
            if let Some(n) = ctx.st.vault.notes.iter().find(|n| n.book_slug == slug).cloned() {
                open_note(ctx, n.path);
            } else {
                ctx.st.show_toast("Book has no chapters yet");
            }
        }
        HitAction::SetBookCover(slug) => {
            if let Some(img) = rfd::FileDialog::new().add_filter("Images", &["png", "jpg", "jpeg", "webp"]).pick_file() {
                match ctx.st.vault.set_book_cover(&slug, &img) {
                    Ok(()) => {
                        ctx.st.vault.reload_with_keys(&ctx.st.book_keys);
                        preload_covers(&ctx.d2d, &mut ctx.st);
                        ctx.st.show_toast("Cover updated");
                    }
                    Err(e) => ctx.st.show_toast(e),
                }
            }
        }
        HitAction::PromptNewBook => open_modal(ctx, ModalKind::NewBook, ""),
        HitAction::PromptNewChapter(slug) => open_modal(ctx, ModalKind::NewChapter(slug), ""),
        HitAction::PromptNewStory => open_modal(ctx, ModalKind::NewStory, ""),
        HitAction::PromptNewScript => open_modal(ctx, ModalKind::NewScript, ""),
        HitAction::PromptNewDocument => open_modal(ctx, ModalKind::NewDocument, ""),
        HitAction::NewTodayJournal => match ctx.st.vault.create_today_journal(ctx.st.cfg.templates_enabled) {
            Ok(p) => {
                ctx.st.vault.reload_with_keys(&ctx.st.book_keys);
                open_note(ctx, p);
            }
            Err(e) => ctx.st.show_toast(e),
        },
        HitAction::PromptRenameBook(slug) => {
            let cur = ctx.st.vault.read_book_meta(&slug).title;
            open_modal(ctx, ModalKind::RenameBook(slug), &cur);
        }
        HitAction::PromptRenameNote(p) => {
            let cur = ctx.st.vault.notes.iter().find(|n| n.path == p).map(|n| n.title.clone()).unwrap_or_default();
            open_modal(ctx, ModalKind::RenameNote(p), &cur);
        }
        HitAction::PromptDeleteBook(slug, title) => open_modal(ctx, ModalKind::ConfirmDeleteBook(slug, title), ""),
        HitAction::PromptDeleteNote(p, title) => open_modal(ctx, ModalKind::ConfirmDeleteNote(p, title), ""),
        HitAction::ToggleNoteDone(p) => {
            if ctx.st.active_note.as_ref() == Some(&p) && ctx.st.editor_dirty {
                save_active(ctx, false);
            }
            match ctx.st.vault.toggle_note_done(&p, &ctx.st.book_keys) {
                Ok(done) => {
                    if ctx.st.active_note.as_ref() == Some(&p) {
                        if let Ok(t) = ctx.st.vault.read_note_with_keys(&p, &ctx.st.book_keys) {
                            ctx.st.editor_text = t;
                        }
                    }
                    ctx.st.sync_dirty = true;
                    ctx.st.show_toast(if done { "Marked as Done" } else { "Marked as Draft" });
                }
                Err(e) => ctx.st.show_toast(e),
            }
        }
        HitAction::ToggleBookSync(slug) => match ctx.st.vault.toggle_book_sync(&slug) {
            Ok(on) => {
                ctx.st.vault.reload_with_keys(&ctx.st.book_keys);
                ctx.st.show_toast(if on { "Book sync badge enabled" } else { "Book sync badge off" });
            }
            Err(e) => ctx.st.show_toast(e),
        },
        HitAction::PromptEncryptBook(slug) => {
            if let Some(pass) = ctx.st.session_passphrase.clone() {
                if ctx.st.editor_dirty {
                    save_active(ctx, false);
                }
                match ctx.st.vault.encrypt_book(&slug, &pass) {
                    Ok(key) => {
                        ctx.st.book_keys.insert(slug.clone(), key);
                        ctx.st.vault.reload_with_keys(&ctx.st.book_keys);
                        ctx.st.image_cache.clear();
                        if let Some(ap) = ctx.st.active_note.clone() {
                            if let Some(n) = ctx.st.vault.notes.iter().find(|x| x.book_slug == slug && x.path.with_extension("") == ap.with_extension("")).cloned() {
                                ctx.st.active_note = Some(n.path);
                            }
                        }
                        ctx.st.sync_dirty = true;
                        ctx.st.show_toast("Book encrypted (AES-256-GCM)");
                    }
                    Err(e) => ctx.st.show_toast(e),
                }
            } else {
                open_modal(ctx, ModalKind::EncryptBook(slug), "");
            }
        }
        HitAction::PromptUnlockBook(slug) => open_modal(ctx, ModalKind::UnlockBook(slug), ""),
        HitAction::LockBookNow(slug) => {
            if ctx.st.editor_dirty {
                save_active(ctx, false);
            }
            ctx.st.book_keys.remove(&slug);
            ctx.st.image_cache.clear();
            if ctx.st.active_note_entry().map(|n| n.book_slug == slug).unwrap_or(false) {
                ctx.st.editor_text.clear();
                ctx.st.undo_stack.clear();
                ctx.st.redo_stack.clear();
            }
            ctx.st.vault.reload_with_keys(&ctx.st.book_keys);
            ctx.st.show_toast("Book locked");
        }
        HitAction::PromptRemoveBookEncryption(slug) => open_modal(ctx, ModalKind::RemoveBookEncryption(slug), ""),
        HitAction::PromptBackupBook(slug) => open_modal(ctx, ModalKind::ExportBookBackup(slug), ""),
        HitAction::OpenBookMenu(slug, mx, my) => {
            ctx.st.ctx_menu = Some((mx, my, ContextMenuKind::Book(slug)));
        }
        HitAction::OpenNoteMenu(p, mx, my) => {
            ctx.st.ctx_menu = Some((mx, my, ContextMenuKind::Note(p)));
        }
        HitAction::SetEditorMode(m) => {
            ctx.st.editor_mode = m;
            ctx.st.editor_scroll = 0.0;
        }
        HitAction::SetSideTab(tab) => ctx.st.side_tab = tab,
        HitAction::FormatBold => wrap_selection(ctx, "**", "**"),
        HitAction::FormatItalic => wrap_selection(ctx, "*", "*"),
        HitAction::FormatHighlight => wrap_selection(ctx, "==", "=="),
        HitAction::FormatH1 => prefix_current_line(ctx, "# "),
        HitAction::FormatH2 => prefix_current_line(ctx, "## "),
        HitAction::FormatQuote => prefix_current_line(ctx, "> "),
        HitAction::FormatBullet => prefix_current_line(ctx, "- "),
        HitAction::FormatNumbered => prefix_current_line(ctx, "1. "),
        HitAction::FormatCheck => prefix_current_line(ctx, "- [ ] "),
        HitAction::InsertDivider => replace_selection(ctx, "\n---\n"),
        HitAction::InsertDate => replace_selection(ctx, &now_stamp()),
        HitAction::InsertLink => wrap_selection(ctx, "[[", "]]"),
        HitAction::AttachImage => {
            if let Some(img) = rfd::FileDialog::new()
                .add_filter("Images", &["png", "jpg", "jpeg", "webp", "bmp"])
                .pick_file()
            {
                let ap = ctx.st.active_note.clone();
                match ctx.st.vault.attach_image_for_note(ap.as_deref(), &img, &ctx.st.book_keys) {
                    Ok(name) => {
                        ctx.st.image_cache.clear();
                        let snippet = format!("\n![[{name}]]\n");
                        replace_selection(ctx, &snippet);
                        save_active(ctx, false);
                        ctx.st.show_toast(format!("Tagged {name}"));
                    }
                    Err(e) => ctx.st.show_toast(e),
                }
            }
        }
        HitAction::TagAttachmentAtCaret(name) => {
            let snippet = format!("\n![[{name}]]\n");
            replace_selection(ctx, &snippet);
            save_active(ctx, false);
            ctx.st.show_toast(format!("Tagged {name} here"));
        }
        HitAction::RemoveAttachmentTag(name) => {
            let pat = format!("![[{name}]]");
            if ctx.st.editor_text.contains(&pat) {
                ctx.st.push_undo();
                ctx.st.editor_text = ctx
                    .st
                    .editor_text
                    .lines()
                    .filter(|l| l.trim() != pat)
                    .map(|l| l.replace(&pat, ""))
                    .collect::<Vec<_>>()
                    .join("\n");
                let max_c = ctx.st.editor_text.chars().count();
                ctx.st.caret = ctx.st.caret.min(max_c);
                ctx.st.sel_anchor = ctx.st.caret;
                ctx.st.editor_dirty = true;
                ctx.st.last_edit_at = Some(Instant::now());
                save_active(ctx, false);
                ctx.st.show_toast(format!("Removed tag {name}"));
            }
        }
        HitAction::ScrollToLine(line_idx) => {
            let total = ctx.st.editor_text.lines().count().max(1);
            let ratio = (line_idx as f32 / total.saturating_sub(1).max(1) as f32).clamp(0.0, 1.0);
            ctx.st.editor_scroll = ratio * ctx.st.editor_max_scroll;
        }
        HitAction::ReplaceSpellWord(sc, lc, repl) => replace_char_range(ctx, sc, lc, &repl),
        HitAction::AcceptGhostSuggestion => handle_smart_tab(ctx),
        HitAction::StartTitleEdit => {
            if let Some(entry) = ctx.st.active_note_entry() {
                ctx.st.title_edit_text = entry.title.clone();
                ctx.st.input_focus = InputFocus::TitleEdit;
                ctx.st.caret_blink_at = Instant::now();
            }
        }
        HitAction::SaveNow => save_active(ctx, true),

        HitAction::SetBoardMode(m) => ctx.st.board_mode = m,
        HitAction::SetBoardTool(t) => ctx.st.board_tool = t,
        HitAction::SetBoardColor(idx) => ctx.st.board_color_idx = idx % 6,
        HitAction::BoardUndo => {
            if let Some(prev) = ctx.st.board_undo.pop() {
                ctx.st.board_redo.push(ctx.st.board_items.clone());
                ctx.st.board_items = prev;
            }
        }
        HitAction::BoardRedo => {
            if let Some(next) = ctx.st.board_redo.pop() {
                ctx.st.board_undo.push(ctx.st.board_items.clone());
                ctx.st.board_items = next;
            }
        }
        HitAction::ClearBoard => {
            if !ctx.st.board_items.is_empty() {
                ctx.st.push_board_undo();
                ctx.st.board_items.clear();
            }
        }
        HitAction::SetGraphScope(sc) => ctx.st.graph_scope = sc,
        HitAction::PromptLinkNote(from_p) => open_modal(ctx, ModalKind::LinkNoteFromGraph(from_p), ""),

        HitAction::SettingsTab(t) => {
            ctx.st.settings_tab = t;
            ctx.st.scroll_settings = 0.0;
            if t == SettingsTab::SyncBackup && !ctx.st.gh_probe.checked {
                ctx.st.sync_worker.send(SyncJob::ProbeGitHub);
            }
        }
        HitAction::SetTheme(name) => {
            ctx.st.cfg.theme_name = name.clone();
            ctx.st.theme = get_theme(&name);
            ctx.st.cfg.save();
        }
        HitAction::SetBgStyle(bs) => {
            ctx.st.cfg.bg_style = bs;
            ctx.st.cfg.save();
        }
        HitAction::SetFont(f) => {
            ctx.st.cfg.font_family = f.clone();
            ctx.d2d.set_font_family(&f);
            ctx.st.cfg.save();
        }
        HitAction::AdjFontSize(d) => {
            ctx.st.cfg.editor_font_size = (ctx.st.cfg.editor_font_size + d as f32).clamp(12.0, 24.0);
            ctx.st.cfg.save();
        }
        HitAction::ToggleRounded => {
            ctx.st.cfg.rounded_corners = !ctx.st.cfg.rounded_corners;
            apply_window_attrs(ctx.hwnd, ctx.st.cfg.rounded_corners);
            ctx.st.cfg.save();
        }
        HitAction::AdjScale(d) => {
            ctx.st.cfg.ui_scale = (ctx.st.cfg.ui_scale + d as f32 * 0.05).clamp(0.85, 1.35);
            ctx.st.cfg.save();
        }
        HitAction::ToggleShowBoard => {
            ctx.st.cfg.show_board = !ctx.st.cfg.show_board;
            ctx.st.cfg.save();
        }
        HitAction::ToggleSpellcheck => {
            ctx.st.cfg.spellcheck_enabled = !ctx.st.cfg.spellcheck_enabled;
            ctx.st.cfg.save();
        }
        HitAction::CycleSpellLang => {
            let langs = ctx.st.spell.supported_languages();
            if langs.is_empty() {
                ctx.st.show_toast("No Windows spellcheck packs detected");
            } else {
                let cur = ctx.st.spell.active_language();
                let next_i = langs
                    .iter()
                    .position(|l| l.eq_ignore_ascii_case(cur))
                    .map(|i| (i + 1) % langs.len())
                    .unwrap_or(0);
                let next = langs[next_i].clone();
                ctx.st.spell.set_language(&next);
                ctx.st.cfg.spellcheck_lang = next.clone();
                ctx.st.cfg.save();
                ctx.st.show_toast(format!("Spellcheck: {next}"));
            }
        }
        HitAction::ToggleTemplates => {
            ctx.st.cfg.templates_enabled = !ctx.st.cfg.templates_enabled;
            ctx.st.cfg.save();
        }
        HitAction::ToggleChapterProgress => {
            ctx.st.cfg.show_chapter_progress = !ctx.st.cfg.show_chapter_progress;
            ctx.st.cfg.save();
        }
        HitAction::AdjWordGoal(delta) => {
            let next = (ctx.st.cfg.book_word_goal as i32 + delta).clamp(100, 10_000) as usize;
            ctx.st.cfg.book_word_goal = next;
            ctx.st.cfg.save();
        }
        HitAction::ToggleSmtcEnabled => {
            ctx.st.cfg.smtc_enabled = !ctx.st.cfg.smtc_enabled;
            ctx.st.cfg.save();
        }
        HitAction::ToggleBuddyEnabled => {
            ctx.st.cfg.buddy_enabled = !ctx.st.cfg.buddy_enabled;
            ctx.st.cfg.save();
        }
        HitAction::SetBuddyStyle(bs) => {
            ctx.st.cfg.buddy_style = bs;
            ctx.st.cfg.save();
        }
        HitAction::ToggleWritingBuddyEnabled => {
            ctx.st.cfg.writing_buddy_enabled = !ctx.st.cfg.writing_buddy_enabled;
            ctx.st.cfg.save();
        }
        HitAction::ToggleRpcEnabled => {
            ctx.st.cfg.discord_rpc_enabled = !ctx.st.cfg.discord_rpc_enabled;
            ctx.st.cfg.save();
            if !ctx.st.cfg.discord_rpc_enabled {
                ctx.st.discord.clear();
                ctx.st.last_rpc_key.clear();
            } else {
                sync_discord(ctx);
            }
        }
        HitAction::SetRpcMode(m) => {
            ctx.st.cfg.discord_rpc_mode = m;
            ctx.st.cfg.save();
            sync_discord(ctx);
        }
        HitAction::ToggleRpcAnimated => {
            ctx.st.cfg.discord_rpc_animated = !ctx.st.cfg.discord_rpc_animated;
            ctx.st.cfg.save();
            sync_discord(ctx);
        }
        HitAction::FocusRpcClientId => {
            ctx.st.input_focus = InputFocus::RpcClientId;
            ctx.st.caret_blink_at = Instant::now();
        }
        HitAction::ChangeVaultDir => {
            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                if ctx.st.editor_dirty {
                    save_active(ctx, false);
                }
                lock_all_and_zeroize(&mut ctx.st);
                ctx.st.cfg.vault_dir = dir.clone();
                ctx.st.cfg.save();
                ctx.st.vault = Vault::open(dir);
                preload_covers(&ctx.d2d, &mut ctx.st);
                if let Some(first) = ctx.st.vault.notes.first().cloned() {
                    open_note(ctx, first.path);
                }
                ctx.st.show_toast("Vault folder switched");
            }
        }
        HitAction::OpenVaultFolder => open_folder_in_explorer(&ctx.st.vault.root),
        HitAction::OpenTemplatesFolder => open_folder_in_explorer(&ctx.st.vault.root.join("templates")),
        HitAction::ReloadVault => {
            ctx.st.vault.reload_with_keys(&ctx.st.book_keys);
            preload_covers(&ctx.d2d, &mut ctx.st);
            ctx.st.show_toast("Vault reloaded");
        }
        HitAction::RestoreTrashItem(id) => match ctx.st.vault.restore_trash(&id) {
            Ok(()) => {
                ctx.st.vault.reload_with_keys(&ctx.st.book_keys);
                preload_covers(&ctx.d2d, &mut ctx.st);
                ctx.st.show_toast("Restored from Trash");
            }
            Err(e) => ctx.st.show_toast(e),
        },
        HitAction::EmptyTrash => match ctx.st.vault.empty_trash() {
            Ok(()) => ctx.st.show_toast("Trash emptied"),
            Err(e) => ctx.st.show_toast(e),
        },
        HitAction::AdjAutoLockMinutes(d) => {
            let next = (ctx.st.cfg.auto_lock_minutes as i32 + d).clamp(0, 120) as u32;
            ctx.st.cfg.auto_lock_minutes = next;
            ctx.st.cfg.save();
        }
        HitAction::PickGDriveFolder => {
            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                ctx.st.cfg.gdrive_backup_dir = Some(dir);
                ctx.st.cfg.save();
                ctx.st.show_toast("Backup folder saved");
            }
        }
        HitAction::ClearGDriveFolder => {
            ctx.st.cfg.gdrive_backup_dir = None;
            ctx.st.cfg.save();
        }
        HitAction::BackupGDriveNow(encrypted) => {
            let Some(gdir) = ctx.st.cfg.gdrive_backup_dir.clone() else {
                ctx.st.show_toast("Pick a backup folder first");
                return;
            };
            if ctx.st.editor_dirty {
                save_active(ctx, false);
            }
            if encrypted {
                if let Some(pass) = ctx.st.session_passphrase.clone() {
                    ctx.st.sync_status = SyncStatus::Syncing("Backing up (encrypted)...".into());
                    ctx.st.sync_worker.send(SyncJob::GDriveBackup {
                        source_dir: ctx.st.vault.root.clone(),
                        gdrive_dir: gdir,
                        archive_name: "noteva-vault-backup.noteva".into(),
                        passphrase: Some(pass.to_string()),
                    });
                } else {
                    open_modal(ctx, ModalKind::ExportBackup, "");
                }
            } else {
                ctx.st.sync_status = SyncStatus::Syncing("Copying vault...".into());
                ctx.st.sync_worker.send(SyncJob::GDriveBackup {
                    source_dir: ctx.st.vault.root.clone(),
                    gdrive_dir: gdir,
                    archive_name: "noteva-vault".into(),
                    passphrase: None,
                });
            }
        }
        HitAction::ToggleGitHubSync => {
            ctx.st.cfg.github_sync_enabled = !ctx.st.cfg.github_sync_enabled;
            ctx.st.cfg.save();
            if ctx.st.cfg.github_sync_enabled {
                ctx.st.sync_worker.send(SyncJob::ProbeGitHub);
            }
        }
        HitAction::FocusGitHubRepo => {
            ctx.st.input_focus = InputFocus::GitHubRepo;
            ctx.st.caret_blink_at = Instant::now();
        }
        HitAction::FocusGitHubAccount => {
            ctx.st.input_focus = InputFocus::GitHubAccount;
            ctx.st.caret_blink_at = Instant::now();
        }
        HitAction::ProbeGitHub => {
            ctx.st.sync_status = SyncStatus::Syncing("Checking git/gh CLI...".into());
            ctx.st.sync_worker.send(SyncJob::ProbeGitHub);
        }
        HitAction::SyncGitHubNow => {
            if ctx.st.editor_dirty {
                save_active(ctx, false);
            }
            ctx.st.sync_status = SyncStatus::Syncing("Syncing GitHub...".into());
            ctx.st.sync_worker.send(SyncJob::GitHubSync {
                vault_dir: ctx.st.vault.root.clone(),
                repo: ctx.st.cfg.github_repo.clone(),
                expected_account: ctx.st.cfg.github_account.clone(),
            });
        }
        HitAction::SyncNow => {
            let has_gdrive = ctx.st.cfg.gdrive_backup_dir.is_some();
            let has_gh = ctx.st.cfg.github_sync_enabled && !ctx.st.cfg.github_repo.trim().is_empty();
            if !has_gdrive && !has_gh {
                ctx.st.show_toast("Pick a backup folder or enable GitHub sync first");
                ctx.st.sync_status = SyncStatus::Error("No sync target configured".into());
                return;
            }
            if ctx.st.editor_dirty {
                save_active(ctx, false);
            }
            if let Some(gdir) = ctx.st.cfg.gdrive_backup_dir.clone() {
                ctx.st.sync_status = SyncStatus::Syncing("Syncing backup folder...".into());
                ctx.st.sync_worker.send(SyncJob::GDriveBackup {
                    source_dir: ctx.st.vault.root.clone(),
                    gdrive_dir: gdir,
                    archive_name: "noteva-vault-backup.noteva".into(),
                    passphrase: ctx.st.session_passphrase.as_ref().map(|z| z.to_string()),
                });
            }
            if has_gh {
                ctx.st.sync_status = SyncStatus::Syncing("Syncing GitHub...".into());
                ctx.st.sync_worker.send(SyncJob::GitHubSync {
                    vault_dir: ctx.st.vault.root.clone(),
                    repo: ctx.st.cfg.github_repo.clone(),
                    expected_account: ctx.st.cfg.github_account.clone(),
                });
            }
        }
        HitAction::ToggleSyncOnClose => {
            ctx.st.cfg.sync_on_close = !ctx.st.cfg.sync_on_close;
            ctx.st.cfg.save();
        }
        HitAction::PromptSetLock => open_modal(ctx, ModalKind::SetLockPass, ""),
        HitAction::PromptChangeLock => open_modal(ctx, ModalKind::VerifyOldPassForChange, ""),
        HitAction::RemoveLock => {
            if ctx.st.vault.encrypted_book_count() > 0 {
                ctx.st.show_toast("Remove encryption from locked books first");
            } else {
                ctx.st.cfg.vault_lock_hash = None;
                ctx.st.locked = false;
                ctx.st.session_passphrase = None;
                ctx.st.cfg.save();
                ctx.st.show_toast("Password lock removed");
            }
        }
        HitAction::LockNow => {
            if ctx.st.cfg.vault_lock_hash.is_some() {
                lock_all_and_zeroize(&mut ctx.st);
                ctx.st.locked = true;
                ctx.st.lock_input.clear();
                ctx.st.lock_error.clear();
                ctx.st.show_lock_pass = false;
                ctx.st.auth_checking = false;
                ctx.st.auth_rx = None;
                ctx.st.input_focus = InputFocus::LockPass;
            }
        }
        HitAction::PromptExportBackup => open_modal(ctx, ModalKind::ExportBackup, ""),
        HitAction::PickRestoreBackup => {
            if let Some(file) = rfd::FileDialog::new().add_filter("Noteva Backup", &["noteva"]).pick_file() {
                open_modal(ctx, ModalKind::RestoreBackup(file), "");
            }
        }
        HitAction::ModalCancel => {
            ctx.st.modal = None;
            ctx.st.modal_text.clear();
            ctx.st.modal_error.clear();
            ctx.st.show_modal_pass = false;
            ctx.st.input_focus = InputFocus::Editor;
        }
        HitAction::ModalSubmit => submit_modal(ctx),
        HitAction::ToggleShowLockPass => {
            ctx.st.show_lock_pass = !ctx.st.show_lock_pass;
            ctx.st.caret_blink_at = Instant::now();
        }
        HitAction::ToggleShowModalPass => {
            ctx.st.show_modal_pass = !ctx.st.show_modal_pass;
            ctx.st.caret_blink_at = Instant::now();
        }
        HitAction::UnlockSubmit => {
            if ctx.st.auth_checking {
                return;
            }
            let Some(hash) = ctx.st.cfg.vault_lock_hash.clone() else {
                ctx.st.locked = false;
                ctx.st.show_lock_pass = false;
                ctx.st.input_focus = InputFocus::Editor;
                return;
            };
            if ctx.st.lock_input.is_empty() {
                ctx.st.lock_error = "Enter your passphrase".to_string();
                return;
            }
            let pass = Zeroizing::new(ctx.st.lock_input.clone());
            let (tx, rx) = std::sync::mpsc::channel();
            ctx.st.auth_checking = true;
            ctx.st.lock_error.clear();
            ctx.st.auth_rx = Some(rx);
            // Verify Argon2id off the UI thread so wrong/repeated attempts never freeze Win32.
            std::thread::spawn(move || {
                let ok = verify_passphrase(&pass, &hash);
                let _ = tx.send((ok, pass));
            });
        }
    }
    req_redraw(ctx.hwnd);
    sync_discord(ctx);
}

fn open_modal(ctx: &mut AppCtx, kind: ModalKind, initial: &str) {
    ctx.st.modal = Some(kind);
    ctx.st.modal_text = initial.to_string();
    ctx.st.modal_error.clear();
    ctx.st.show_modal_pass = false;
    ctx.st.input_focus = InputFocus::ModalText;
    ctx.st.caret_blink_at = Instant::now();
}

fn submit_modal(ctx: &mut AppCtx) {
    let Some(kind) = ctx.st.modal.take() else {
        return;
    };
    let val = ctx.st.modal_text.trim().to_string();
    let keep_on_err_text = ctx.st.modal_text.clone();
    ctx.st.modal_text.clear();
    ctx.st.modal_error.clear();
    ctx.st.input_focus = InputFocus::Editor;
    let tpl = ctx.st.cfg.templates_enabled;

    match kind {
        ModalKind::NewBook => match ctx.st.vault.create_book(&val, tpl) {
            Ok(p) => {
                ctx.st.vault.reload_with_keys(&ctx.st.book_keys);
                open_note(ctx, p);
                ctx.st.sync_dirty = true;
                ctx.st.show_toast("Book created");
            }
            Err(e) => ctx.st.show_toast(e),
        },
        ModalKind::NewChapter(slug) => match ctx.st.vault.create_chapter_with_keys(&slug, &val, tpl, &ctx.st.book_keys) {
            Ok(p) => {
                open_note(ctx, p);
                ctx.st.sync_dirty = true;
                ctx.st.show_toast("Chapter created");
            }
            Err(e) => ctx.st.show_toast(e),
        },
        ModalKind::NewStory => match ctx.st.vault.create_typed_note(NoteKind::Story, &val, tpl) {
            Ok(p) => {
                ctx.st.vault.reload_with_keys(&ctx.st.book_keys);
                open_note(ctx, p);
                ctx.st.sync_dirty = true;
                ctx.st.show_toast("Story created");
            }
            Err(e) => ctx.st.show_toast(e),
        },
        ModalKind::NewScript => match ctx.st.vault.create_typed_note(NoteKind::Script, &val, tpl) {
            Ok(p) => {
                ctx.st.vault.reload_with_keys(&ctx.st.book_keys);
                open_note(ctx, p);
                ctx.st.sync_dirty = true;
                ctx.st.show_toast("Script created");
            }
            Err(e) => ctx.st.show_toast(e),
        },
        ModalKind::NewDocument => match ctx.st.vault.create_typed_note(NoteKind::Document, &val, tpl) {
            Ok(p) => {
                ctx.st.vault.reload_with_keys(&ctx.st.book_keys);
                open_note(ctx, p);
                ctx.st.sync_dirty = true;
                ctx.st.show_toast("Document created");
            }
            Err(e) => ctx.st.show_toast(e),
        },
        ModalKind::RenameBook(slug) => match ctx.st.vault.rename_book(&slug, &val) {
            Ok(()) => {
                ctx.st.vault.reload_with_keys(&ctx.st.book_keys);
                ctx.st.sync_dirty = true;
                ctx.st.show_toast("Book renamed");
            }
            Err(e) => ctx.st.show_toast(e),
        },
        ModalKind::RenameNote(p) => {
            let was_active = ctx.st.active_note.as_ref() == Some(&p);
            if was_active && ctx.st.editor_dirty {
                save_active(ctx, false);
            }
            match ctx.st.vault.rename_note(&p, &val, &ctx.st.book_keys) {
                Ok(new_p) => {
                    if was_active {
                        ctx.st.active_note = Some(new_p.clone());
                        ctx.st.cfg.last_note_path = Some(new_p.clone());
                        ctx.st.cfg.save();
                        if let Ok(t) = ctx.st.vault.read_note_with_keys(&new_p, &ctx.st.book_keys) {
                            ctx.st.editor_text = t;
                            let max_c = ctx.st.editor_text.chars().count();
                            ctx.st.caret = ctx.st.caret.min(max_c);
                            ctx.st.sel_anchor = ctx.st.caret;
                        }
                    }
                    ctx.st.sync_dirty = true;
                    ctx.st.show_toast("Note renamed");
                }
                Err(e) => ctx.st.show_toast(e),
            }
        }
        ModalKind::ConfirmDeleteBook(slug, _) => {
            if ctx.st.active_note_entry().map(|n| n.book_slug == slug).unwrap_or(false) {
                ctx.st.active_note = None;
                ctx.st.editor_text.clear();
                ctx.st.editor_dirty = false;
            }
            ctx.st.book_keys.remove(&slug);
            match ctx.st.vault.trash_book(&slug) {
                Ok(()) => {
                    ctx.st.vault.reload_with_keys(&ctx.st.book_keys);
                    preload_covers(&ctx.d2d, &mut ctx.st);
                    ctx.st.sync_dirty = true;
                    ctx.st.show_toast("Moved book to Trash");
                }
                Err(e) => ctx.st.show_toast(e),
            }
        }
        ModalKind::ConfirmDeleteNote(p, _) => {
            if ctx.st.active_note.as_ref() == Some(&p) {
                ctx.st.active_note = None;
                ctx.st.editor_text.clear();
                ctx.st.editor_dirty = false;
            }
            match ctx.st.vault.trash_note(&p) {
                Ok(()) => {
                    ctx.st.vault.reload_with_keys(&ctx.st.book_keys);
                    ctx.st.sync_dirty = true;
                    ctx.st.show_toast("Moved note to Trash");
                }
                Err(e) => ctx.st.show_toast(e),
            }
        }
        ModalKind::SetLockPass => {
            if val.len() < 4 {
                ctx.st.show_toast("Password needs 4+ characters");
            } else if let Ok(h) = hash_passphrase(&val) {
                ctx.st.cfg.vault_lock_hash = Some(h);
                ctx.st.session_passphrase = Some(Zeroizing::new(val));
                ctx.st.cfg.save();
                ctx.st.show_toast("Password lock enabled");
            }
        }
        ModalKind::VerifyOldPassForChange => {
            let ok = ctx
                .st
                .cfg
                .vault_lock_hash
                .as_deref()
                .map(|h| verify_passphrase(&val, h))
                .unwrap_or(false);
            if ok {
                open_modal(ctx, ModalKind::NewLockPassAfterVerify(val), "");
            } else {
                ctx.st.modal = Some(ModalKind::VerifyOldPassForChange);
                ctx.st.modal_text = keep_on_err_text;
                ctx.st.modal_error = "Current password did not match".to_string();
                ctx.st.input_focus = InputFocus::ModalText;
            }
        }
        ModalKind::NewLockPassAfterVerify(old_pass) => {
            if val.len() < 4 {
                ctx.st.show_toast("Password needs 4+ characters");
            } else {
                if ctx.st.editor_dirty {
                    save_active(ctx, false);
                }
                if let Err(e) = ctx.st.vault.rekey_all_encrypted_books(&old_pass, &val) {
                    ctx.st.show_toast(format!("Re-encrypt failed: {e}"));
                } else if let Ok(h) = hash_passphrase(&val) {
                    ctx.st.cfg.vault_lock_hash = Some(h);
                    ctx.st.session_passphrase = Some(Zeroizing::new(val.clone()));
                    ctx.st.book_keys.clear();
                    for b in ctx.st.vault.books.clone() {
                        if b.meta.encrypted {
                            if let Ok(k) = ctx.st.vault.derive_book_key(&b.slug, &val) {
                                ctx.st.book_keys.insert(b.slug, k);
                            }
                        }
                    }
                    ctx.st.vault.reload_with_keys(&ctx.st.book_keys);
                    ctx.st.cfg.save();
                    ctx.st.show_toast("Password updated and books re-encrypted");
                }
            }
        }
        ModalKind::EncryptBook(slug) => {
            if ctx.st.editor_dirty {
                save_active(ctx, false);
            }
            match ctx.st.vault.encrypt_book(&slug, &val) {
                Ok(key) => {
                    ctx.st.book_keys.insert(slug.clone(), key);
                    ctx.st.vault.reload_with_keys(&ctx.st.book_keys);
                    ctx.st.image_cache.clear();
                    ctx.st.sync_dirty = true;
                    ctx.st.show_toast("Book encrypted on disk");
                }
                Err(e) => ctx.st.show_toast(e),
            }
        }
        ModalKind::UnlockBook(slug) => match ctx.st.vault.derive_book_key(&slug, &val) {
            Ok(key) => match ctx.st.vault.verify_book_key(&slug, &key) {
                Ok(()) => {
                    ctx.st.book_keys.insert(slug.clone(), key);
                    ctx.st.show_modal_pass = false;
                    ctx.st.vault.reload_with_keys(&ctx.st.book_keys);
                    if let Some(n) = ctx.st.vault.notes.iter().find(|n| n.book_slug == slug).cloned() {
                        open_note(ctx, n.path);
                    }
                    ctx.st.show_toast("Book unlocked in memory");
                }
                Err(_) => {
                    ctx.st.modal = Some(ModalKind::UnlockBook(slug));
                    ctx.st.modal_text = keep_on_err_text;
                    ctx.st.modal_error = "Incorrect book passphrase".to_string();
                    ctx.st.input_focus = InputFocus::ModalText;
                }
            },
            Err(e) => {
                ctx.st.modal = Some(ModalKind::UnlockBook(slug));
                ctx.st.modal_text = keep_on_err_text;
                ctx.st.modal_error = e;
                ctx.st.input_focus = InputFocus::ModalText;
            }
        },
        ModalKind::RemoveBookEncryption(slug) => match ctx.st.vault.derive_book_key(&slug, &val) {
            Ok(key) => match ctx.st.vault.remove_book_encryption(&slug, &key) {
                Ok(()) => {
                    ctx.st.book_keys.remove(&slug);
                    ctx.st.show_modal_pass = false;
                    ctx.st.vault.reload_with_keys(&ctx.st.book_keys);
                    ctx.st.image_cache.clear();
                    ctx.st.sync_dirty = true;
                    ctx.st.show_toast("Encryption removed (plain .md restored)");
                }
                Err(e) => {
                    ctx.st.modal = Some(ModalKind::RemoveBookEncryption(slug));
                    ctx.st.modal_text = keep_on_err_text;
                    ctx.st.modal_error = e;
                    ctx.st.input_focus = InputFocus::ModalText;
                }
            },
            Err(e) => {
                ctx.st.modal = Some(ModalKind::RemoveBookEncryption(slug));
                ctx.st.modal_text = keep_on_err_text;
                ctx.st.modal_error = e;
                ctx.st.input_focus = InputFocus::ModalText;
            }
        },
        ModalKind::ExportBackup => {
            if let Some(dest) = rfd::FileDialog::new()
                .add_filter("Noteva Backup", &["noteva"])
                .set_file_name("noteva-backup.noteva")
                .save_file()
            {
                match export_encrypted_backup(&ctx.st.vault.root, &dest, &val) {
                    Ok(n) => ctx.st.show_toast(format!("Exported {n} encrypted files")),
                    Err(e) => ctx.st.show_toast(e),
                }
            }
        }
        ModalKind::ExportBookBackup(slug) => {
            let bdir = ctx.st.vault.root.join("books").join(&slug);
            if let Some(dest) = rfd::FileDialog::new()
                .add_filter("Noteva Backup", &["noteva"])
                .set_file_name(format!("{slug}.noteva"))
                .save_file()
            {
                match export_encrypted_backup(&bdir, &dest, &val) {
                    Ok(n) => ctx.st.show_toast(format!("Backed up {n} book files")),
                    Err(e) => ctx.st.show_toast(e),
                }
            }
        }
        ModalKind::RestoreBackup(file) => match restore_encrypted_backup(&file, &ctx.st.vault.root, &val) {
            Ok(n) => {
                ctx.st.vault.reload_with_keys(&ctx.st.book_keys);
                preload_covers(&ctx.d2d, &mut ctx.st);
                ctx.st.show_toast(format!("Restored {n} files"));
            }
            Err(e) => ctx.st.show_toast(e),
        },
        ModalKind::LinkNoteFromGraph(from_p) => {
            if !val.is_empty() {
                if let Some(target_p) = ctx.st.vault.resolve_wikilink(&val) {
                    let stem = ctx
                        .st
                        .vault
                        .notes
                        .iter()
                        .find(|n| n.path == target_p)
                        .map(|n| n.stem.clone())
                        .unwrap_or(val);
                    match ctx.st.vault.add_manual_link(&from_p, &stem, &ctx.st.book_keys) {
                        Ok(()) => {
                            if ctx.st.active_note.as_ref() == Some(&from_p) {
                                if let Ok(t) = ctx.st.vault.read_note_with_keys(&from_p, &ctx.st.book_keys) {
                                    ctx.st.editor_text = t;
                                }
                            }
                            ctx.st.sync_dirty = true;
                            ctx.st.show_toast(format!("Linked [[{stem}]]"));
                        }
                        Err(e) => ctx.st.show_toast(e),
                    }
                } else {
                    ctx.st.show_toast("Note not found — match title or stem");
                }
            }
        }
    }
}

unsafe fn set_clipboard_text(hwnd: HWND, text: &str) {
    if !OpenClipboard(hwnd).is_ok() {
        return;
    }
    let _ = EmptyClipboard();
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    if let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2) {
        let ptr = GlobalLock(hmem) as *mut u16;
        if !ptr.is_null() {
            std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
            let _ = GlobalUnlock(hmem);
            let _ = SetClipboardData(CF_UNICODETEXT, windows::Win32::Foundation::HANDLE(hmem.0));
        }
    }
    let _ = CloseClipboard();
}

unsafe fn get_clipboard_text(hwnd: HWND) -> Option<String> {
    if !OpenClipboard(hwnd).is_ok() {
        return None;
    }
    let res = GetClipboardData(CF_UNICODETEXT).ok().and_then(|h| {
        let hmem = windows::Win32::Foundation::HGLOBAL(h.0);
        let ptr = GlobalLock(hmem) as *const u16;
        if ptr.is_null() {
            return None;
        }
        let mut len = 0usize;
        while *ptr.add(len) != 0 {
            len += 1;
        }
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len));
        let _ = GlobalUnlock(hmem);
        Some(s)
    });
    let _ = CloseClipboard();
    res
}

unsafe fn ime_read_string(hwnd: HWND, kind: windows::Win32::UI::Input::Ime::IME_COMPOSITION_STRING) -> Option<String> {
    let himc = ImmGetContext(hwnd);
    if himc.is_invalid() {
        return None;
    }
    let byte_len = ImmGetCompositionStringW(himc, kind, None, 0);
    let out = if byte_len > 0 {
        let mut buf = vec![0u16; (byte_len as usize + 1) / 2];
        let got = ImmGetCompositionStringW(himc, kind, Some(buf.as_mut_ptr() as *mut _), byte_len as u32);
        if got > 0 {
            let n = got as usize / 2;
            Some(String::from_utf16_lossy(&buf[..n]))
        } else {
            None
        }
    } else {
        None
    };
    let _ = ImmReleaseContext(hwnd, himc);
    out
}

fn mouse_xy(lparam: LPARAM, scale: f32) -> (f32, f32) {
    let x = (lparam.0 & 0xFFFF) as i16 as f32 / scale;
    let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32 / scale;
    (x, y)
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_NCCALCSIZE {
        if wparam.0 != 0 {
            if IsZoomed(hwnd).as_bool() {
                let params = &mut *(lparam.0 as *mut NCCALCSIZE_PARAMS);
                let fx = GetSystemMetrics(SM_CXFRAME) + GetSystemMetrics(SM_CXPADDEDBORDER);
                let fy = GetSystemMetrics(SM_CYFRAME) + GetSystemMetrics(SM_CXPADDEDBORDER);
                params.rgrc[0].left += fx;
                params.rgrc[0].right -= fx;
                params.rgrc[0].top += fy;
                params.rgrc[0].bottom -= fy;
            }
            return LRESULT(0);
        }
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    if msg == WM_NCACTIVATE {
        return LRESULT(1);
    }
    if APP_PTR.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let ctx = &mut *APP_PTR;
    let scale = ctx.st.cfg.ui_scale.clamp(0.85, 1.35);

    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            render(ctx);
            let _ = ValidateRect(hwnd, None);
            LRESULT(0)
        }
        WM_SIZE => {
            let w = (lparam.0 & 0xFFFF) as u32;
            let h = ((lparam.0 >> 16) & 0xFFFF) as u32;
            if w > 0 && h > 0 {
                ctx.win_w = w as f32;
                ctx.win_h = h as f32;
                if !IsZoomed(hwnd).as_bool() {
                    ctx.st.cfg.window_w = w as i32;
                    ctx.st.cfg.window_h = h as i32;
                }
                ctx.d2d.resize(w, h);
                req_redraw(hwnd);
            }
            LRESULT(0)
        }
        WM_NCHITTEST => {
            let mut pt = POINT {
                x: (lparam.0 & 0xFFFF) as i16 as i32,
                y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
            };
            let _ = ScreenToClient(hwnd, &mut pt);
            let mut wrc = RECT::default();
            let _ = GetWindowRect(hwnd, &mut wrc);
            let w = (wrc.right - wrc.left) as f32;
            let h = (wrc.bottom - wrc.top) as f32;
            let (x, y) = (pt.x as f32, pt.y as f32);
            if !IsZoomed(hwnd).as_bool() {
                let b = 6.0;
                let left = x < b;
                let right = x >= w - b;
                let top = y < b;
                let bottom = y >= h - b;
                if top && left { return LRESULT(HTTOPLEFT as isize); }
                if top && right { return LRESULT(HTTOPRIGHT as isize); }
                if bottom && left { return LRESULT(HTBOTTOMLEFT as isize); }
                if bottom && right { return LRESULT(HTBOTTOMRIGHT as isize); }
                if left { return LRESULT(HTLEFT as isize); }
                if right { return LRESULT(HTRIGHT as isize); }
                if top { return LRESULT(HTTOP as isize); }
                if bottom { return LRESULT(HTBOTTOM as isize); }
            }
            let (lx, ly) = (x / scale, y / scale);
            let min_drag_x = if ctx.st.locked { 0.0 } else { 236.0 };
            if ly >= 0.0 && ly < TOP_BAR_H && lx >= min_drag_x && lx < ctx.st.top_drag_max_x {
                return LRESULT(HTCAPTION as isize);
            }
            LRESULT(HTCLIENT as isize)
        }
        WM_MOUSEMOVE => {
            let (x, y) = mouse_xy(lparam, scale);
            ctx.st.hover_x = x;
            ctx.st.hover_y = y;
            ctx.st.touch_activity();
            if ctx.st.dragging_editor && ctx.st.editor_mode == EditorMode::Write && ctx.st.view == View::Write {
                ctx.st.caret = hit_test_editor(&mut ctx.d2d, &ctx.st, x, y);
            }
            if ctx.st.drawing_board && ctx.st.board_rect.contains(x, y) {
                let lx = x - ctx.st.board_rect.x;
                let ly = y - ctx.st.board_rect.y;
                match ctx.st.board_tool {
                    BoardTool::Pen => {
                        if let Some(BoardItem::Stroke { pts, .. }) = ctx.st.board_items.last_mut() {
                            board_view::push_stroke_point(pts, lx, ly);
                        }
                    }
                    BoardTool::Eraser => {
                        if !ctx.st.board_erased_in_drag {
                            let snap = ctx.st.board_items.clone();
                            if board_view::erase_near(&mut ctx.st.board_items, lx, ly, board_view::ERASER_RADIUS) {
                                ctx.st.board_undo.push(snap);
                                if ctx.st.board_undo.len() > 40 {
                                    ctx.st.board_undo.remove(0);
                                }
                                ctx.st.board_redo.clear();
                                ctx.st.board_erased_in_drag = true;
                            }
                        } else {
                            let _ = board_view::erase_near(&mut ctx.st.board_items, lx, ly, board_view::ERASER_RADIUS);
                        }
                    }
                    BoardTool::Line => {
                        if let Some(BoardItem::Line { b, .. }) = ctx.st.board_items.last_mut() {
                            *b = (lx, ly);
                        }
                    }
                    BoardTool::Box => {
                        if let Some(BoardItem::BoxRect { b, .. }) = ctx.st.board_items.last_mut() {
                            *b = (lx, ly);
                        }
                    }
                }
            }
            req_redraw(hwnd);
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let (x, y) = mouse_xy(lparam, scale);
            ctx.st.hover_x = x;
            ctx.st.hover_y = y;
            ctx.st.touch_activity();
            if ctx.st.input_focus == InputFocus::TitleEdit && !ctx.st.title_edit_rect.contains(x, y) {
                commit_title_edit(ctx);
            }
            for (r, act) in ctx.st.hit_zones.clone().into_iter().rev() {
                if r.contains(x, y) {
                    handle_action(ctx, act);
                    return LRESULT(0);
                }
            }
            if ctx.st.ctx_menu.is_some() {
                ctx.st.ctx_menu = None;
                req_redraw(hwnd);
                return LRESULT(0);
            }
            if !ctx.st.locked && ctx.st.modal.is_none() {
                if ctx.st.view == View::Write && ctx.st.editor_mode == EditorMode::Write && ctx.st.editor_rect.contains(x, y) {
                    let pos = hit_test_editor(&mut ctx.d2d, &ctx.st, x, y);
                    ctx.st.caret = pos;
                    ctx.st.sel_anchor = pos;
                    ctx.st.input_focus = InputFocus::Editor;
                    ctx.st.dragging_editor = true;
                    ctx.st.caret_blink_at = Instant::now();
                    SetCapture(hwnd);
                    req_redraw(hwnd);
                } else if ctx.st.view == View::Board && ctx.st.board_mode == BoardMode::Whiteboard && ctx.st.board_rect.contains(x, y) {
                    let lx = x - ctx.st.board_rect.x;
                    let ly = y - ctx.st.board_rect.y;
                    let col = board_view::active_color(&ctx.st.theme, ctx.st.board_color_idx);
                    ctx.st.board_drag_start = (lx, ly);
                    ctx.st.board_erased_in_drag = false;
                    match ctx.st.board_tool {
                        BoardTool::Pen => {
                            ctx.st.push_board_undo();
                            ctx.st.board_items.push(BoardItem::Stroke {
                                color: col,
                                pts: vec![(lx, ly)],
                            });
                        }
                        BoardTool::Eraser => {
                            let snap = ctx.st.board_items.clone();
                            if board_view::erase_near(&mut ctx.st.board_items, lx, ly, board_view::ERASER_RADIUS) {
                                ctx.st.board_undo.push(snap);
                                if ctx.st.board_undo.len() > 40 {
                                    ctx.st.board_undo.remove(0);
                                }
                                ctx.st.board_redo.clear();
                                ctx.st.board_erased_in_drag = true;
                            }
                        }
                        BoardTool::Line => {
                            ctx.st.push_board_undo();
                            ctx.st.board_items.push(BoardItem::Line {
                                color: col,
                                a: (lx, ly),
                                b: (lx, ly),
                            });
                        }
                        BoardTool::Box => {
                            ctx.st.push_board_undo();
                            ctx.st.board_items.push(BoardItem::BoxRect {
                                color: col,
                                a: (lx, ly),
                                b: (lx, ly),
                            });
                        }
                    }
                    ctx.st.drawing_board = true;
                    SetCapture(hwnd);
                    req_redraw(hwnd);
                }
            }
            LRESULT(0)
        }
        WM_RBUTTONDOWN => {
            let (x, y) = mouse_xy(lparam, scale);
            ctx.st.hover_x = x;
            ctx.st.hover_y = y;
            ctx.st.touch_activity();
            if !ctx.st.locked && ctx.st.modal.is_none() {
                // Allow right-clicking a Book card or Note row to open its ⋮ context menu directly.
                let hit_menu = ctx.st.hit_zones.clone().into_iter().rev().find_map(|(r, act)| {
                    if !r.contains(x, y) {
                        return None;
                    }
                    match act {
                        HitAction::OpenBook(slug) => Some(ContextMenuKind::Book(slug)),
                        HitAction::OpenNote(p) => Some(ContextMenuKind::Note(p)),
                        _ => None,
                    }
                });
                if let Some(kind) = hit_menu {
                    ctx.st.ctx_menu = Some((x, y, kind));
                    req_redraw(hwnd);
                    return LRESULT(0);
                }
                if ctx.st.attach_preview_rect.contains(x, y) {
                    let tags = extract_image_tags(&ctx.st.editor_text);
                    let ratio = if ctx.st.editor_max_scroll > 1.0 {
                        (ctx.st.editor_scroll / ctx.st.editor_max_scroll).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let idx = active_image_tag_index(&ctx.st.editor_text, ratio).unwrap_or(0);
                    if let Some((_, name)) = tags.get(idx).cloned() {
                        ctx.st.ctx_menu = Some((x, y, ContextMenuKind::Attachment(name)));
                        req_redraw(hwnd);
                        return LRESULT(0);
                    }
                }
                if ctx.st.view == View::Write && ctx.st.editor_rect.contains(x, y) {
                    let mut spell_span = None;
                    let mut suggestions = Vec::new();
                    if ctx.st.editor_mode == EditorMode::Write {
                        let pos = hit_test_editor(&mut ctx.d2d, &ctx.st, x, y);
                        ctx.st.caret = pos;
                        ctx.st.sel_anchor = pos;
                        ctx.st.input_focus = InputFocus::Editor;
                        if ctx.st.cfg.spellcheck_enabled {
                            ctx.st.spell.refresh(&ctx.st.editor_text, true);
                            if let Some(err) = ctx.st.spell.error_at_char(pos).cloned() {
                                suggestions = ctx.st.spell.suggestions(&err.word, 5);
                                spell_span = Some((err.start_char, err.len_char, err.word));
                            }
                        }
                    }
                    ctx.st.ctx_menu = Some((x, y, ContextMenuKind::Editor { spell_span, suggestions }));
                    req_redraw(hwnd);
                } else {
                    ctx.st.ctx_menu = None;
                    req_redraw(hwnd);
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            if ctx.st.dragging_editor || ctx.st.drawing_board {
                ctx.st.dragging_editor = false;
                ctx.st.drawing_board = false;
                ctx.st.board_erased_in_drag = false;
                let _ = ReleaseCapture();
            }
            LRESULT(0)
        }
        WM_DROPFILES => {
            let hdrop = HDROP(wparam.0 as *mut _);
            let mut pt = POINT::default();
            let _ = DragQueryPoint(hdrop, &mut pt);
            let count = DragQueryFileW(hdrop, u32::MAX, None);
            let mut paths = Vec::with_capacity(count as usize);
            for i in 0..count {
                let len = DragQueryFileW(hdrop, i, None);
                if len > 0 {
                    let mut buf = vec![0u16; len as usize + 1];
                    let got = DragQueryFileW(hdrop, i, Some(&mut buf));
                    if got > 0 {
                        let s = String::from_utf16_lossy(&buf[..got as usize]);
                        paths.push(PathBuf::from(s));
                    }
                }
            }
            DragFinish(hdrop);
            ctx.st.touch_activity();
            handle_dropped_files(ctx, paths, pt.x as f32 / scale, pt.y as f32 / scale);
            req_redraw(hwnd);
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) as i16) as f32 / 120.0;
            let step = delta * 44.0;
            ctx.st.touch_activity();
            match ctx.st.view {
                View::Write => ctx.st.editor_scroll = (ctx.st.editor_scroll - step).clamp(0.0, ctx.st.editor_max_scroll),
                View::Settings => ctx.st.scroll_settings = (ctx.st.scroll_settings - step).clamp(0.0, ctx.st.settings_max_scroll),
                View::Books | View::Journal => ctx.st.scroll_list = (ctx.st.scroll_list - step).max(0.0),
                _ => {}
            }
            req_redraw(hwnd);
            LRESULT(0)
        }
        WM_IME_STARTCOMPOSITION => {
            ctx.st.ime_composing.clear();
            LRESULT(0)
        }
        WM_IME_COMPOSITION => {
            let flags = lparam.0 as u32;
            if (flags & GCS_RESULTSTR.0) != 0 {
                if let Some(committed) = ime_read_string(hwnd, GCS_RESULTSTR) {
                    ctx.st.ime_composing.clear();
                    if ctx.st.locked {
                        if !ctx.st.auth_checking {
                            ctx.st.lock_input.push_str(&committed);
                            ctx.st.lock_error.clear();
                        }
                    } else if ctx.st.modal.is_some() {
                        ctx.st.modal_text.push_str(&committed);
                        ctx.st.modal_error.clear();
                    } else if ctx.st.input_focus == InputFocus::TitleEdit {
                        ctx.st.title_edit_text.push_str(&committed.replace(['\r', '\n'], ""));
                    } else if ctx.st.view == View::Write && ctx.st.editor_mode == EditorMode::Write && ctx.st.input_focus == InputFocus::Editor {
                        replace_selection(ctx, &committed);
                    }
                }
                req_redraw(hwnd);
                return LRESULT(0);
            }
            if (flags & GCS_COMPSTR.0) != 0 {
                ctx.st.ime_composing = ime_read_string(hwnd, GCS_COMPSTR).unwrap_or_default();
                req_redraw(hwnd);
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_IME_ENDCOMPOSITION => {
            ctx.st.ime_composing.clear();
            req_redraw(hwnd);
            LRESULT(0)
        }
        WM_CHAR => {
            let ch_val = wparam.0 as u16;
            if let Some(ch) = char::from_u32(ch_val as u32) {
                let ctrl = (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
                if ctrl || ch == '\r' || ch == '\x08' || ch == '\x1b' || ch == '\t' {
                    return LRESULT(0);
                }
                ctx.st.touch_activity();
                if ctx.st.locked {
                    if !ctx.st.auth_checking {
                        ctx.st.lock_input.push(ch);
                        ctx.st.lock_error.clear();
                    }
                } else if ctx.st.modal.is_some() {
                    ctx.st.modal_text.push(ch);
                    ctx.st.modal_error.clear();
                } else if ctx.st.input_focus == InputFocus::TitleEdit {
                    if ctx.st.title_edit_text.chars().count() < 120 {
                        ctx.st.title_edit_text.push(ch);
                    }
                } else if ctx.st.input_focus == InputFocus::RpcClientId {
                    if ch.is_ascii_digit() && ctx.st.cfg.discord_client_id.len() < 32 {
                        ctx.st.cfg.discord_client_id.push(ch);
                        ctx.st.cfg.save();
                        sync_discord(ctx);
                    }
                } else if ctx.st.input_focus == InputFocus::GitHubRepo {
                    if ctx.st.cfg.github_repo.len() < 120 {
                        ctx.st.cfg.github_repo.push(ch);
                        ctx.st.cfg.save();
                    }
                } else if ctx.st.input_focus == InputFocus::GitHubAccount {
                    if ctx.st.cfg.github_account.len() < 64 {
                        ctx.st.cfg.github_account.push(ch);
                        ctx.st.cfg.save();
                    }
                } else if ctx.st.view == View::Write && ctx.st.editor_mode == EditorMode::Write && ctx.st.input_focus == InputFocus::Editor {
                    replace_selection(ctx, &ch.to_string());
                }
                ctx.st.caret_blink_at = Instant::now();
                req_redraw(hwnd);
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let vk = wparam.0 as u16;
            let ctrl = (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
            let shift = (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;
            ctx.st.touch_activity();

            if vk == VK_F11.0 && !ctx.st.locked {
                handle_action(ctx, HitAction::ToggleFocus);
                return LRESULT(0);
            }
            if vk == VK_ESCAPE.0 {
                if ctx.st.ctx_menu.is_some() {
                    ctx.st.ctx_menu = None;
                } else if ctx.st.modal.is_some() {
                    handle_action(ctx, HitAction::ModalCancel);
                } else if ctx.st.input_focus == InputFocus::TitleEdit {
                    ctx.st.input_focus = InputFocus::Editor;
                } else if ctx.st.focus_mode {
                    ctx.st.focus_mode = false;
                } else if ctx.st.view == View::Settings {
                    ctx.st.view = ctx.st.prev_view;
                }
                req_redraw(hwnd);
                return LRESULT(0);
            }

            if ctx.st.locked {
                if !ctx.st.auth_checking {
                    if vk == VK_BACK.0 {
                        ctx.st.lock_input.pop();
                        ctx.st.lock_error.clear();
                    } else if vk == VK_RETURN.0 {
                        handle_action(ctx, HitAction::UnlockSubmit);
                    } else if ctrl && vk == VK_V.0 {
                        if let Some(s) = get_clipboard_text(hwnd) {
                            ctx.st.lock_input.push_str(&s.replace(['\r', '\n'], ""));
                            ctx.st.lock_error.clear();
                        }
                    }
                }
                req_redraw(hwnd);
                return LRESULT(0);
            }
            if ctx.st.modal.is_some() {
                if vk == VK_BACK.0 {
                    ctx.st.modal_text.pop();
                    ctx.st.modal_error.clear();
                } else if vk == VK_RETURN.0 {
                    submit_modal(ctx);
                } else if ctrl && vk == VK_V.0 {
                    if let Some(s) = get_clipboard_text(hwnd) {
                        ctx.st.modal_text.push_str(&s.replace(['\r', '\n'], ""));
                        ctx.st.modal_error.clear();
                    }
                }
                req_redraw(hwnd);
                return LRESULT(0);
            }
            if ctx.st.input_focus == InputFocus::TitleEdit {
                if vk == VK_BACK.0 {
                    ctx.st.title_edit_text.pop();
                } else if vk == VK_RETURN.0 {
                    commit_title_edit(ctx);
                } else if vk == VK_ESCAPE.0 {
                    ctx.st.input_focus = InputFocus::Editor;
                } else if ctrl && vk == VK_V.0 {
                    if let Some(s) = get_clipboard_text(hwnd) {
                        let clean: String = s.replace(['\r', '\n'], "").chars().take(120).collect();
                        ctx.st.title_edit_text.push_str(&clean);
                    }
                }
                req_redraw(hwnd);
                return LRESULT(0);
            }
            if matches!(ctx.st.input_focus, InputFocus::RpcClientId | InputFocus::GitHubRepo | InputFocus::GitHubAccount) {
                let target_focus = ctx.st.input_focus;
                if vk == VK_BACK.0 {
                    match target_focus {
                        InputFocus::RpcClientId => { ctx.st.cfg.discord_client_id.pop(); sync_discord(ctx); }
                        InputFocus::GitHubRepo => { ctx.st.cfg.github_repo.pop(); }
                        InputFocus::GitHubAccount => { ctx.st.cfg.github_account.pop(); }
                        _ => {}
                    }
                    ctx.st.cfg.save();
                } else if vk == VK_RETURN.0 {
                    ctx.st.input_focus = InputFocus::None;
                    ctx.st.cfg.save();
                    sync_discord(ctx);
                    ctx.st.show_toast("Saved");
                } else if ctrl && vk == VK_V.0 {
                    if let Some(s) = get_clipboard_text(hwnd) {
                        let clean = s.trim().to_string();
                        match target_focus {
                            InputFocus::RpcClientId => {
                                let d: String = clean.chars().filter(|c| c.is_ascii_digit()).take(32).collect();
                                if !d.is_empty() { ctx.st.cfg.discord_client_id = d; sync_discord(ctx); }
                            }
                            InputFocus::GitHubRepo => ctx.st.cfg.github_repo = clean.chars().take(120).collect(),
                            InputFocus::GitHubAccount => ctx.st.cfg.github_account = clean.chars().take(64).collect(),
                            _ => {}
                        }
                        ctx.st.cfg.save();
                    }
                }
                req_redraw(hwnd);
                return LRESULT(0);
            }
            if ctx.st.view != View::Write || ctx.st.editor_mode != EditorMode::Write || ctx.st.input_focus != InputFocus::Editor {
                return LRESULT(0);
            }

            let len = ctx.st.editor_text.chars().count();
            if ctrl {
                match vk {
                    x if x == VK_S.0 => save_active(ctx, true),
                    x if x == VK_B.0 => wrap_selection(ctx, "**", "**"),
                    x if x == VK_I.0 => wrap_selection(ctx, "*", "*"),
                    x if x == VK_H.0 => wrap_selection(ctx, "==", "=="),
                    x if x == VK_A.0 => {
                        ctx.st.sel_anchor = 0;
                        ctx.st.caret = len;
                    }
                    x if x == VK_C.0 => {
                        let (a, b) = if ctx.st.caret < ctx.st.sel_anchor { (ctx.st.caret, ctx.st.sel_anchor) } else { (ctx.st.sel_anchor, ctx.st.caret) };
                        if a != b {
                            let s = ctx.st.editor_text[char_to_byte(&ctx.st.editor_text, a)..char_to_byte(&ctx.st.editor_text, b)].to_string();
                            set_clipboard_text(hwnd, &s);
                        }
                    }
                    x if x == VK_X.0 => {
                        let (a, b) = if ctx.st.caret < ctx.st.sel_anchor { (ctx.st.caret, ctx.st.sel_anchor) } else { (ctx.st.sel_anchor, ctx.st.caret) };
                        if a != b {
                            let s = ctx.st.editor_text[char_to_byte(&ctx.st.editor_text, a)..char_to_byte(&ctx.st.editor_text, b)].to_string();
                            set_clipboard_text(hwnd, &s);
                            replace_selection(ctx, "");
                        }
                    }
                    x if x == VK_V.0 => {
                        if let Some(s) = get_clipboard_text(hwnd) {
                            replace_selection(ctx, &s.replace("\r\n", "\n").replace('\r', "\n"));
                        }
                    }
                    x if x == VK_Z.0 => {
                        if let Some((prev_txt, prev_caret)) = ctx.st.undo_stack.pop() {
                            ctx.st.redo_stack.push((ctx.st.editor_text.clone(), ctx.st.caret));
                            ctx.st.editor_text = prev_txt;
                            ctx.st.caret = prev_caret.min(ctx.st.editor_text.chars().count());
                            ctx.st.sel_anchor = ctx.st.caret;
                            ctx.st.editor_dirty = true;
                            ctx.st.last_edit_at = Some(Instant::now());
                        }
                    }
                    x if x == VK_Y.0 => {
                        if let Some((next_txt, next_caret)) = ctx.st.redo_stack.pop() {
                            ctx.st.undo_stack.push((ctx.st.editor_text.clone(), ctx.st.caret));
                            ctx.st.editor_text = next_txt;
                            ctx.st.caret = next_caret.min(ctx.st.editor_text.chars().count());
                            ctx.st.sel_anchor = ctx.st.caret;
                            ctx.st.editor_dirty = true;
                            ctx.st.last_edit_at = Some(Instant::now());
                        }
                    }
                    _ => {}
                }
                req_redraw(hwnd);
                return LRESULT(0);
            }

            match vk {
                x if x == VK_BACK.0 => {
                    if ctx.st.caret != ctx.st.sel_anchor {
                        replace_selection(ctx, "");
                    } else if ctx.st.caret > 0 {
                        ctx.st.push_undo();
                        let b1 = char_to_byte(&ctx.st.editor_text, ctx.st.caret - 1);
                        let b2 = char_to_byte(&ctx.st.editor_text, ctx.st.caret);
                        ctx.st.editor_text.replace_range(b1..b2, "");
                        ctx.st.caret -= 1;
                        ctx.st.sel_anchor = ctx.st.caret;
                        ctx.st.editor_dirty = true;
                        ctx.st.last_edit_at = Some(Instant::now());
                    }
                }
                x if x == VK_DELETE.0 => {
                    if ctx.st.caret != ctx.st.sel_anchor {
                        replace_selection(ctx, "");
                    } else if ctx.st.caret < len {
                        ctx.st.push_undo();
                        let b1 = char_to_byte(&ctx.st.editor_text, ctx.st.caret);
                        let b2 = char_to_byte(&ctx.st.editor_text, ctx.st.caret + 1);
                        ctx.st.editor_text.replace_range(b1..b2, "");
                        ctx.st.editor_dirty = true;
                        ctx.st.last_edit_at = Some(Instant::now());
                    }
                }
                x if x == VK_RETURN.0 => handle_smart_enter(ctx),
                x if x == VK_TAB.0 => handle_smart_tab(ctx),
                x if x == VK_LEFT.0 => {
                    ctx.st.caret = ctx.st.caret.saturating_sub(1);
                    if !shift { ctx.st.sel_anchor = ctx.st.caret; }
                }
                x if x == VK_RIGHT.0 => {
                    ctx.st.caret = (ctx.st.caret + 1).min(len);
                    if !shift { ctx.st.sel_anchor = ctx.st.caret; }
                }
                x if x == VK_HOME.0 => {
                    let bpos = char_to_byte(&ctx.st.editor_text, ctx.st.caret);
                    let ls = ctx.st.editor_text[..bpos].rfind('\n').map(|i| i + 1).unwrap_or(0);
                    ctx.st.caret = ctx.st.editor_text[..ls].chars().count();
                    if !shift { ctx.st.sel_anchor = ctx.st.caret; }
                }
                x if x == VK_END.0 => {
                    let bpos = char_to_byte(&ctx.st.editor_text, ctx.st.caret);
                    let le = ctx.st.editor_text[bpos..].find('\n').map(|i| bpos + i).unwrap_or(ctx.st.editor_text.len());
                    ctx.st.caret = ctx.st.editor_text[..le].chars().count();
                    if !shift { ctx.st.sel_anchor = ctx.st.caret; }
                }
                x if x == VK_UP.0 || x == VK_DOWN.0 => {
                    let step = if x == VK_UP.0 { -1 } else { 1 };
                    let bpos = char_to_byte(&ctx.st.editor_text, ctx.st.caret);
                    let line_start = ctx.st.editor_text[..bpos].rfind('\n').map(|i| i + 1).unwrap_or(0);
                    let col = ctx.st.editor_text[line_start..bpos].chars().count();
                    if step < 0 && line_start > 0 {
                        let prev_end = line_start - 1;
                        let prev_start = ctx.st.editor_text[..prev_end].rfind('\n').map(|i| i + 1).unwrap_or(0);
                        let prev_len = ctx.st.editor_text[prev_start..prev_end].chars().count();
                        ctx.st.caret = ctx.st.editor_text[..prev_start].chars().count() + col.min(prev_len);
                    } else if step > 0 {
                        if let Some(rel) = ctx.st.editor_text[bpos..].find('\n') {
                            let next_start = bpos + rel + 1;
                            let next_end = ctx.st.editor_text[next_start..].find('\n').map(|i| next_start + i).unwrap_or(ctx.st.editor_text.len());
                            let next_len = ctx.st.editor_text[next_start..next_end].chars().count();
                            ctx.st.caret = ctx.st.editor_text[..next_start].chars().count() + col.min(next_len);
                        }
                    }
                    if !shift { ctx.st.sel_anchor = ctx.st.caret; }
                }
                _ => {}
            }
            ctx.st.caret_blink_at = Instant::now();
            req_redraw(hwnd);
            LRESULT(0)
        }
        WM_TIMER => {
            let mut dirty = false;
            // Poll off-thread password unlock result so Argon2 never blocks the UI thread.
            if let Some(rx) = ctx.st.auth_rx.take() {
                match rx.try_recv() {
                    Ok((true, pass)) => {
                        ctx.st.auth_checking = false;
                        ctx.st.locked = false;
                        ctx.st.show_lock_pass = false;
                        ctx.st.session_passphrase = Some(pass);
                        ctx.st.lock_input.clear();
                        ctx.st.lock_error.clear();
                        ctx.st.input_focus = InputFocus::Editor;
                        ctx.st.touch_activity();
                        if let Some(ap) = ctx.st.active_note.clone() {
                            open_note(ctx, ap);
                        }
                        sync_discord(ctx);
                        dirty = true;
                    }
                    Ok((false, _)) => {
                        ctx.st.auth_checking = false;
                        ctx.st.lock_error = "Incorrect passphrase — click eye icon to check".to_string();
                        dirty = true;
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => {
                        ctx.st.auth_rx = Some(rx);
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        ctx.st.auth_checking = false;
                        ctx.st.lock_error = "Verification error — try again".to_string();
                        dirty = true;
                    }
                }
            }
            while let Ok(snap) = ctx.st.smtc.state_rx.try_recv() {
                ctx.st.media = snap;
                sync_discord(ctx);
                dirty = true;
            }
            while let Ok(ev) = ctx.st.sync_worker.rx.try_recv() {
                match ev {
                    SyncEvent::ProbeResult(probe) => {
                        ctx.st.gh_probe = probe;
                        ctx.st.sync_status = SyncStatus::Idle;
                    }
                    SyncEvent::Done(Ok(msg)) => {
                        ctx.st.sync_dirty = false;
                        ctx.st.sync_status = SyncStatus::Synced(msg.clone());
                        ctx.st.show_toast(msg);
                    }
                    SyncEvent::Done(Err(e)) => {
                        ctx.st.sync_status = SyncStatus::Error(e.clone());
                        ctx.st.show_toast(format!("Sync error: {e}"));
                    }
                }
                dirty = true;
            }
            // Idle auto-lock watchdog for both App Lock and in-memory book keys.
            let auto_min = ctx.st.cfg.auto_lock_minutes;
            if auto_min > 0
                && !ctx.st.locked
                && (ctx.st.cfg.vault_lock_hash.is_some() || !ctx.st.book_keys.is_empty())
                && ctx.st.last_activity_at.elapsed() >= Duration::from_secs(auto_min as u64 * 60)
            {
                lock_all_and_zeroize(&mut ctx.st);
                if ctx.st.cfg.vault_lock_hash.is_some() {
                    ctx.st.locked = true;
                    ctx.st.input_focus = InputFocus::LockPass;
                }
                ctx.st.show_toast("Auto-locked due to inactivity");
                dirty = true;
            }
            if ctx.st.cfg.smtc_enabled && ctx.st.media.playing {
                ctx.st.spec_phase += 0.15;
                // Generate multi-peak organic bands matching FOLIO's calm spectrum shape.
                let mut raw = [0.0f32; SPEC_BINS];
                let ph = ctx.st.spec_phase;
                for i in 0..SPEC_BINS {
                    let norm = i as f32 / (SPEC_BINS - 1) as f32;
                    let fi = i as f32;
                    let lobe1 = (-((norm - (0.20 + (ph * 0.23).sin() * 0.10)) / 0.18).powi(2)).exp();
                    let lobe2 = (-((norm - (0.54 + (ph * 0.19 + 1.4).sin() * 0.14)) / 0.16).powi(2)).exp();
                    let lobe3 = (-((norm - (0.82 + (ph * 0.29 + 2.6).cos() * 0.09)) / 0.14).powi(2)).exp();
                    let body = 0.18 + 0.52 * lobe1 + 0.44 * lobe2 + 0.26 * lobe3;
                    let flutter = 0.55
                        + 0.25 * (ph * 1.45 + fi * 0.73).sin()
                        + 0.20 * (ph * 2.15 - fi * 1.19).cos();
                    let env = (1.0 - norm * 0.32).max(0.45);
                    raw[i] = (body * flutter * env).clamp(0.0, 1.0).powf(1.12);
                }
                for i in 0..SPEC_BINS {
                    let l = if i > 0 { raw[i - 1] } else { raw[i] * 0.65 };
                    let c = raw[i];
                    let r = if i + 1 < SPEC_BINS { raw[i + 1] } else { raw[i] * 0.65 };
                    let target = l * 0.22 + c * 0.56 + r * 0.22;
                    let cur = ctx.st.spec_bars[i];
                    ctx.st.spec_bars[i] = if target >= cur {
                        cur + (target - cur) * 0.52
                    } else {
                        cur * 0.78 + target * 0.22
                    };
                }
                dirty = true;
            } else if ctx.st.spec_bars.iter().any(|&v| v > 0.001) {
                for v in &mut ctx.st.spec_bars {
                    *v *= 0.72;
                    if *v < 0.005 {
                        *v = 0.0;
                    }
                }
                dirty = true;
            }
            let writing_now = ctx.st.cfg.writing_buddy_enabled && ctx.st.is_writing_active();
            if writing_now {
                ctx.st.write_phase += 0.18;
                ctx.st.write_buddy_was_active = true;
                dirty = true;
            } else if ctx.st.write_buddy_was_active {
                ctx.st.write_buddy_was_active = false;
                dirty = true;
            }
            if ctx.st.home_anim_start.is_some() {
                if ctx.st.home_anim_progress().is_none() {
                    ctx.st.home_anim_start = None;
                }
                dirty = true;
            }
            if ctx.st.view_anim_start.is_some() {
                if ctx.st.view_anim_progress().is_none() {
                    ctx.st.view_anim_start = None;
                }
                dirty = true;
            }
            if ctx.st.needs_autosave() {
                save_active(ctx, false);
                sync_discord(ctx);
                dirty = true;
            }
            if ctx.st.cfg.discord_rpc_enabled
                && ctx.st.cfg.discord_rpc_animated
                && !ctx.st.locked
                && ctx.st.view == View::Write
                && ctx.st.editor_mode == EditorMode::Write
                && ctx.st.rpc_anim_at.elapsed() >= Duration::from_millis(1800)
            {
                ctx.st.rpc_anim_at = Instant::now();
                ctx.st.rpc_anim_step = ctx.st.rpc_anim_step.wrapping_add(1);
                sync_discord(ctx);
            }
            if ctx.st.toast.is_some() || ctx.st.input_focus != InputFocus::None {
                dirty = true;
            }
            if dirty {
                req_redraw(hwnd);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

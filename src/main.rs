#![windows_subsystem = "windows"]

mod core;
mod integrations;
mod ui;

use crate::core::config::{AppConfig, BgStyle};
use crate::core::crypto::{
    export_encrypted_backup, hash_passphrase, restore_encrypted_backup, verify_passphrase,
};
use crate::core::vault::{active_image_tag_index, count_words, extract_image_tags, now_stamp, Vault};
use crate::integrations::discord_rpc::{now_unix_s, DiscordRpc, RpcPayload};
use crate::integrations::smtc_reader::{MediaCmd, MediaSnapshot, SmtcReader};
use crate::ui::d2d::{D2d, TextAlign};
use crate::ui::editor::{char_to_byte, hit_test_editor};
use crate::ui::side_panel::SIDE_PANEL_W;
use crate::ui::state::{
    AppState, BoardMode, EditorMode, HitAction, InputFocus, ModalKind, Rect, SettingsTab, View,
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
use windows::core::{w, PCWSTR};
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
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, VK_A, VK_B, VK_BACK, VK_C, VK_CONTROL, VK_DELETE,
    VK_DOWN, VK_END, VK_ESCAPE, VK_F11, VK_H, VK_HOME, VK_I, VK_LEFT, VK_RETURN, VK_RIGHT,
    VK_S, VK_SHIFT, VK_TAB, VK_UP, VK_V, VK_X, VK_Y, VK_Z,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, GetMessageW,
    GetSystemMetrics, GetWindowRect, IsZoomed, LoadCursorW, LoadImageW, PostQuitMessage,
    RegisterClassExW, SendMessageW, SetTimer, SetWindowPos, ShowWindow, TranslateMessage, HICON,
    HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT, HTCAPTION, HTCLIENT, HTLEFT, HTRIGHT, HTTOP,
    HTTOPLEFT, HTTOPRIGHT, ICON_BIG, ICON_SMALL, IDC_ARROW, IMAGE_ICON, LR_DEFAULTSIZE,
    LR_LOADFROMFILE, MSG, NCCALCSIZE_PARAMS, SM_CXFRAME, SM_CXICON, SM_CXPADDEDBORDER,
    SM_CXSMICON, SM_CYFRAME, SM_CYICON, SM_CYSMICON, SWP_FRAMECHANGED, SWP_NOMOVE, SWP_NOSIZE,
    SWP_NOZORDER, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SW_SHOW, WM_CHAR, WM_DESTROY,
    WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL,
    WM_NCACTIVATE, WM_NCCALCSIZE, WM_NCHITTEST, WM_PAINT, WM_RBUTTONDOWN, WM_SETICON, WM_SIZE,
    WM_TIMER,
    WNDCLASSEXW, WS_OVERLAPPEDWINDOW,
};

const TIMER_ID: usize = 1;
const CF_UNICODETEXT: u32 = 13;
const BOTTOM_BAR_H: f32 = 28.0;

struct AppCtx {
    hwnd: HWND,
    d2d: D2d,
    st: AppState,
    win_w: f32,
    win_h: f32,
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
    let init_note = cfg
        .last_note_path
        .clone()
        .filter(|p| p.is_file())
        .or_else(|| vault.notes.first().map(|n| n.path.clone()));
    let init_text = init_note
        .as_ref()
        .map(|p| vault.read_note(p))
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
            board_mode: BoardMode::Whiteboard,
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
            scroll_list: 0.0,
            scroll_settings: 0.0,
            settings_max_scroll: 0.0,
            cover_cache: HashMap::new(),
            cover_ambient: HashMap::new(),
            image_cache: HashMap::new(),
            attach_preview_rect: Rect::new(-200.0, -200.0, 0.0, 0.0),
            ctx_menu: None,
            strokes: Vec::new(),
            drawing_board: false,
            board_rect: Rect::new(0.0, 0.0, 400.0, 300.0),
            input_focus: if init_locked { InputFocus::LockPass } else { InputFocus::Editor },
            modal: None,
            modal_text: String::new(),
            locked: init_locked,
            lock_input: String::new(),
            lock_error: String::new(),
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
            if boxed.st.editor_dirty {
                if let Some(p) = boxed.st.active_note.clone() {
                    let _ = boxed.st.vault.save_note(&p, &boxed.st.editor_text);
                }
            }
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

fn save_active(ctx: &mut AppCtx, show_toast: bool) {
    if let Some(p) = ctx.st.active_note.clone() {
        match ctx.st.vault.save_note(&p, &ctx.st.editor_text) {
            Ok(()) => {
                ctx.st.editor_dirty = false;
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
    let text = ctx.st.vault.read_note(&path);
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
    let (book_title, note_title) = ctx
        .st
        .active_note_entry()
        .map(|n| (n.book_title.clone(), n.title.clone()))
        .unwrap_or_default();
    let words = count_words(&ctx.st.editor_text);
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
        book_title,
        note_title,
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
        book_title,
        note_title,
        words,
        start_epoch_s: ctx.st.rpc_start_s,
    });
}

fn draw_ambient(ctx: &AppCtx, w: f32, h: f32) -> bool {
    let t = &ctx.st.theme;
    let style = ctx.st.cfg.bg_style;
    if style == BgStyle::Standard {
        return false;
    }
    let slug = ctx.st.active_note_entry().map(|n| n.book_slug.as_str()).unwrap_or("");
    let cov = ctx.st.cover_ambient.get(slug);
    let alpha_glow = match style {
        BgStyle::Art => if t.is_light { 0.16 } else { 0.22 },
        BgStyle::ArtPlus => if t.is_light { 0.26 } else { 0.34 },
        BgStyle::Palette => if t.is_light { 0.18 } else { 0.24 },
        BgStyle::Standard => 0.0,
    };
    if let Some((bmp, pal)) = cov {
        if matches!(style, BgStyle::Art | BgStyle::ArtPlus) {
            ctx.d2d.draw_bitmap(bmp, 0.0, TOP_BAR_H, w, h - TOP_BAR_H - BOTTOM_BAR_H, alpha_glow + 0.16);
        } else {
            ctx.d2d.fill_radial_glow(w * 0.78, h * 0.28, w * 0.52, h * 0.52, pal.with_alpha(alpha_glow), 0.0, TOP_BAR_H, w, h - TOP_BAR_H - BOTTOM_BAR_H);
        }
    } else {
        ctx.d2d.fill_radial_glow(w * 0.78, h * 0.28, w * 0.55, h * 0.55, t.title_text.with_alpha(alpha_glow), 0.0, TOP_BAR_H, w, h - TOP_BAR_H - BOTTOM_BAR_H);
        ctx.d2d.fill_radial_glow(w * 0.22, h * 0.78, w * 0.50, h * 0.50, t.artist_text.with_alpha(alpha_glow * 0.72), 0.0, TOP_BAR_H, w, h - TOP_BAR_H - BOTTOM_BAR_H);
    }
    true
}

fn draw_bottom_bar(ctx: &mut AppCtx, w: f32, h: f32) {
    let t = ctx.st.theme.clone();
    let y = h - BOTTOM_BAR_H;
    ctx.d2d.fill_rect(0.0, y, w, BOTTOM_BAR_H, t.bottom_bg);
    ctx.d2d.draw_line(0.0, y + 0.5, w, y + 0.5, t.divider, 1.0);

    let save_lbl = if ctx.st.editor_dirty { "Editing · .md" } else { "Saved · .md" };
    ctx.d2d.draw_ui_text(save_lbl, 16.0, y, 100.0, BOTTOM_BAR_H, 10.5, t.text_muted, false, TextAlign::Left, true);

    if ctx.st.cfg.smtc_enabled && ctx.st.media.active {
        let track = if ctx.st.media.artist.is_empty() {
            format!("{}  {}", if ctx.st.media.playing { "♪" } else { "❚❚" }, ctx.st.media.title)
        } else {
            format!("{}  {} — {}", if ctx.st.media.playing { "♪" } else { "❚❚" }, ctx.st.media.title, ctx.st.media.artist)
        };
        let r = Rect::new(118.0, y, (w - 320.0).max(80.0), BOTTOM_BAR_H);
        ctx.d2d.draw_ui_text(&track, r.x, r.y, r.w, r.h, 10.5, t.playing_time, false, TextAlign::Left, true);
        ctx.st.push_hit(r, HitAction::ToggleSmtcPlay);
    }

    let words = count_words(&ctx.st.editor_text);
    let read_m = (words / 200).max(1);
    ctx.d2d.draw_ui_text(
        &format!("{words} words · {read_m}m   |   {}", ctx.st.cfg.theme_name),
        w - 220.0,
        y,
        204.0,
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
    ctx.d2d.fill_rect(0.0, 0.0, w, h, t.top_bg.with_alpha(0.72));
    let mw = 360.0;
    let mh = 148.0;
    let mx = (w - mw) * 0.5;
    let my = (h - mh) * 0.5;
    ctx.d2d.fill_rect(mx, my, mw, mh, t.side_bg);
    ctx.d2d.stroke_rect(mx, my, mw, mh, t.border_focus, 1.0);

    let (title, is_secret) = match kind {
        ModalKind::NewBook => ("New Book Title", false),
        ModalKind::NewChapter(_) => ("New Chapter Title", false),
        ModalKind::NewStory => ("New Story Title", false),
        ModalKind::SetLockPass => ("Set App Password", true),
        ModalKind::ExportBackup => ("Backup Passphrase (AES-256-GCM)", true),
        ModalKind::RestoreBackup(_) => ("Enter Backup Passphrase", true),
    };
    ctx.d2d.draw_ui_text(title, mx + 20.0, my + 16.0, mw - 40.0, 22.0, 13.0, t.title_text, true, TextAlign::Left, true);
    let ir = Rect::new(mx + 20.0, my + 50.0, mw - 40.0, 32.0);
    ctx.d2d.fill_rect(ir.x, ir.y, ir.w, ir.h, t.control_bg);
    ctx.d2d.stroke_rect(ir.x, ir.y, ir.w, ir.h, t.border_focus, 1.0);
    let shown = if is_secret {
        "•".repeat(ctx.st.modal_text.chars().count())
    } else {
        ctx.st.modal_text.clone()
    };
    let caret = if (ctx.st.caret_blink_at.elapsed().as_millis() / 530) % 2 == 0 { "|" } else { "" };
    ctx.d2d.draw_ui_text(&format!("{shown}{caret}"), ir.x + 10.0, ir.y, ir.w - 20.0, ir.h, 12.5, t.text_bright, false, TextAlign::Left, true);

    let c_r = Rect::new(mx + mw - 180.0, my + mh - 42.0, 74.0, 26.0);
    let o_r = Rect::new(mx + mw - 98.0, my + mh - 42.0, 78.0, 26.0);
    ctx.d2d.fill_rounded(c_r.x, c_r.y, c_r.w, c_r.h, 2.0, t.control_bg);
    ctx.d2d.fill_rounded(o_r.x, o_r.y, o_r.w, o_r.h, 2.0, t.control_active);
    ctx.d2d.draw_ui_text("Cancel", c_r.x, c_r.y, c_r.w, c_r.h, 11.5, t.text_muted, false, TextAlign::Center, true);
    ctx.d2d.draw_ui_text("Confirm", o_r.x, o_r.y, o_r.w, o_r.h, 11.5, t.text_bright, true, TextAlign::Center, true);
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

    let ir = Rect::new(cx - 130.0, cy - 2.0, 260.0, 32.0);
    ctx.d2d.fill_rect(ir.x, ir.y, ir.w, ir.h, t.control_bg);
    ctx.d2d.stroke_rect(ir.x, ir.y, ir.w, ir.h, t.border_focus, 1.0);
    let shown = "•".repeat(ctx.st.lock_input.chars().count());
    let caret = if (ctx.st.caret_blink_at.elapsed().as_millis() / 530) % 2 == 0 { "|" } else { "" };
    ctx.d2d.draw_ui_text(&format!("{shown}{caret}"), ir.x + 10.0, ir.y, ir.w - 20.0, ir.h, 13.0, t.text_bright, false, TextAlign::Center, true);

    let ur = Rect::new(cx - 58.0, cy + 42.0, 116.0, 28.0);
    ctx.d2d.fill_rounded(ur.x, ur.y, ur.w, ur.h, 2.0, t.control_active);
    ctx.d2d.draw_ui_text("Unlock", ur.x, ur.y, ur.w, ur.h, 12.0, t.text_bright, true, TextAlign::Center, true);
    ctx.st.push_hit(ur, HitAction::UnlockSubmit);
    if !ctx.st.lock_error.is_empty() {
        ctx.d2d.draw_ui_text(&ctx.st.lock_error, cx - 150.0, cy + 80.0, 300.0, 20.0, 11.0, t.artist_text, false, TextAlign::Center, true);
    }
}

fn draw_context_menu(ctx: &mut AppCtx, w: f32, h: f32) {
    let Some((mx, my, target)) = ctx.st.ctx_menu.clone() else {
        return;
    };
    let t = ctx.st.theme.clone();
    let items: Vec<(&str, HitAction)> = if let Some(name) = target {
        vec![
            ("Tag at Cursor", HitAction::TagAttachmentAtCaret(name.clone())),
            ("Attach Image...", HitAction::AttachImage),
            ("Remove Tag", HitAction::RemoveAttachmentTag(name)),
        ]
    } else {
        vec![
            ("Attach Screenshot...", HitAction::AttachImage),
            ("Insert Link [[ ]]", HitAction::InsertLink),
            ("Insert Timestamp", HitAction::InsertDate),
            ("Save Note", HitAction::SaveNow),
        ]
    };
    let mw = 166.0;
    let row_h = 26.0;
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
        ctx.d2d.draw_ui_text(lbl, rr.x + 8.0, rr.y, rr.w - 16.0, rr.h, 11.0, t.text_bright, false, TextAlign::Left, true);
        ctx.st.push_hit(rr, act);
    }
}

fn render(ctx: &mut AppCtx) {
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

    // Centered toast above bottom bar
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

    // Hover tooltip pill
    if let Some((tip, anchor)) = ctx.st.hover_tip.clone() {
        if ctx.st.modal.is_none() {
            let tw = (tip.chars().count() as f32 * 6.2 + 18.0).clamp(44.0, 320.0);
            let tx = (anchor.x + anchor.w * 0.5 - tw * 0.5).clamp(6.0, (w - tw - 6.0).max(6.0));
            let ty = (anchor.y + anchor.h + 5.0).min(h - 26.0);
            let t = ctx.st.theme.clone();
            ctx.d2d.fill_rect(tx, ty, tw, 21.0, t.top_bg.with_alpha(0.96));
            ctx.d2d.stroke_rect(tx, ty, tw, 21.0, t.border_focus, 1.0);
            ctx.d2d.draw_ui_text(&tip, tx + 6.0, ty, tw - 12.0, 21.0, 10.5, t.text_bright, false, TextAlign::Center, true);
        }
    }

    if !ctx.d2d.end() {
        let _ = D2d::new(ctx.hwnd, ctx.win_w.max(1.0) as u32, ctx.win_h.max(1.0) as u32).map(|mut nd| {
            nd.set_font_family(&ctx.st.cfg.font_family);
            ctx.d2d = nd;
        });
    }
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

fn handle_action(ctx: &mut AppCtx, act: HitAction) {
    ctx.st.ctx_menu = None;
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
            if let Some(n) = ctx.st.vault.notes.iter().find(|n| n.book_slug == slug).cloned() {
                open_note(ctx, n.path);
            }
        }
        HitAction::SetBookCover(slug) => {
            if let Some(img) = rfd::FileDialog::new().add_filter("Images", &["png", "jpg", "jpeg", "webp"]).pick_file() {
                match ctx.st.vault.set_book_cover(&slug, &img) {
                    Ok(()) => {
                        preload_covers(&ctx.d2d, &mut ctx.st);
                        ctx.st.show_toast("Cover updated");
                    }
                    Err(e) => ctx.st.show_toast(e),
                }
            }
        }
        HitAction::PromptNewBook => {
            ctx.st.modal = Some(ModalKind::NewBook);
            ctx.st.modal_text.clear();
            ctx.st.input_focus = InputFocus::ModalText;
        }
        HitAction::PromptNewChapter(slug) => {
            ctx.st.modal = Some(ModalKind::NewChapter(slug));
            ctx.st.modal_text.clear();
            ctx.st.input_focus = InputFocus::ModalText;
        }
        HitAction::PromptNewStory => {
            ctx.st.modal = Some(ModalKind::NewStory);
            ctx.st.modal_text.clear();
            ctx.st.input_focus = InputFocus::ModalText;
        }
        HitAction::NewTodayJournal => match ctx.st.vault.create_today_journal() {
            Ok(p) => open_note(ctx, p),
            Err(e) => ctx.st.show_toast(e),
        },
        HitAction::DeleteNote(p) => {
            if ctx.st.active_note.as_ref() == Some(&p) {
                ctx.st.active_note = None;
                ctx.st.editor_text.clear();
                ctx.st.editor_dirty = false;
            }
            match ctx.st.vault.delete_note(&p) {
                Ok(()) => ctx.st.show_toast("Deleted note"),
                Err(e) => ctx.st.show_toast(e),
            }
        }
        HitAction::SetEditorMode(m) => {
            ctx.st.editor_mode = m;
            ctx.st.editor_scroll = 0.0;
        }
        HitAction::FormatBold => wrap_selection(ctx, "**", "**"),
        HitAction::FormatItalic => wrap_selection(ctx, "*", "*"),
        HitAction::FormatHighlight => wrap_selection(ctx, "==", "=="),
        HitAction::FormatH1 => prefix_current_line(ctx, "# "),
        HitAction::FormatH2 => prefix_current_line(ctx, "## "),
        HitAction::FormatQuote => prefix_current_line(ctx, "> "),
        HitAction::InsertDate => replace_selection(ctx, &now_stamp()),
        HitAction::InsertLink => wrap_selection(ctx, "[[", "]]"),
        HitAction::AttachImage => {
            if let Some(img) = rfd::FileDialog::new()
                .add_filter("Images", &["png", "jpg", "jpeg", "webp", "bmp"])
                .pick_file()
            {
                match ctx.st.vault.attach_image(&img) {
                    Ok(name) => {
                        ctx.st.image_cache.remove(&name);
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
        HitAction::ScrollToAttachment(line_idx) => {
            let total = ctx.st.editor_text.lines().count().max(1);
            let ratio = (line_idx as f32 / total.saturating_sub(1).max(1) as f32).clamp(0.0, 1.0);
            ctx.st.editor_scroll = ratio * ctx.st.editor_max_scroll;
        }
        HitAction::SaveNow => save_active(ctx, true),
        HitAction::SetBoardMode(m) => ctx.st.board_mode = m,
        HitAction::ClearBoard => ctx.st.strokes.clear(),
        HitAction::SettingsTab(t) => {
            ctx.st.settings_tab = t;
            ctx.st.scroll_settings = 0.0;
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
            sync_discord(ctx);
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
        HitAction::ReloadVault => {
            ctx.st.vault.reload();
            preload_covers(&ctx.d2d, &mut ctx.st);
            ctx.st.show_toast("Vault reloaded");
        }
        HitAction::PromptSetLock => {
            ctx.st.modal = Some(ModalKind::SetLockPass);
            ctx.st.modal_text.clear();
            ctx.st.input_focus = InputFocus::ModalText;
        }
        HitAction::RemoveLock => {
            ctx.st.cfg.vault_lock_hash = None;
            ctx.st.locked = false;
            ctx.st.cfg.save();
            ctx.st.show_toast("Password lock removed");
        }
        HitAction::LockNow => {
            if ctx.st.cfg.vault_lock_hash.is_some() {
                if ctx.st.editor_dirty {
                    save_active(ctx, false);
                }
                ctx.st.locked = true;
                ctx.st.lock_input.clear();
                ctx.st.lock_error.clear();
                ctx.st.input_focus = InputFocus::LockPass;
            }
        }
        HitAction::PromptExportBackup => {
            ctx.st.modal = Some(ModalKind::ExportBackup);
            ctx.st.modal_text.clear();
            ctx.st.input_focus = InputFocus::ModalText;
        }
        HitAction::PickRestoreBackup => {
            if let Some(file) = rfd::FileDialog::new().add_filter("Noteva Backup", &["noteva"]).pick_file() {
                ctx.st.modal = Some(ModalKind::RestoreBackup(file));
                ctx.st.modal_text.clear();
                ctx.st.input_focus = InputFocus::ModalText;
            }
        }
        HitAction::ModalCancel => {
            ctx.st.modal = None;
            ctx.st.modal_text.clear();
            ctx.st.input_focus = InputFocus::Editor;
        }
        HitAction::ModalSubmit => submit_modal(ctx),
        HitAction::UnlockSubmit => {
            let ok = ctx
                .st
                .cfg
                .vault_lock_hash
                .as_deref()
                .map(|h| verify_passphrase(&ctx.st.lock_input, h))
                .unwrap_or(true);
            if ok {
                ctx.st.locked = false;
                ctx.st.lock_input.clear();
                ctx.st.lock_error.clear();
                ctx.st.input_focus = InputFocus::Editor;
            } else {
                ctx.st.lock_error = "Incorrect passphrase".to_string();
                ctx.st.lock_input.clear();
            }
        }
    }
    req_redraw(ctx.hwnd);
    sync_discord(ctx);
}

fn submit_modal(ctx: &mut AppCtx) {
    let Some(kind) = ctx.st.modal.take() else {
        return;
    };
    let val = ctx.st.modal_text.trim().to_string();
    ctx.st.modal_text.clear();
    ctx.st.input_focus = InputFocus::Editor;

    match kind {
        ModalKind::NewBook => match ctx.st.vault.create_book(&val) {
            Ok(p) => {
                open_note(ctx, p);
                ctx.st.show_toast("Book created");
            }
            Err(e) => ctx.st.show_toast(e),
        },
        ModalKind::NewChapter(slug) => match ctx.st.vault.create_chapter(&slug, &val) {
            Ok(p) => {
                open_note(ctx, p);
                ctx.st.show_toast("Chapter created");
            }
            Err(e) => ctx.st.show_toast(e),
        },
        ModalKind::NewStory => match ctx.st.vault.create_story(&val) {
            Ok(p) => {
                open_note(ctx, p);
                ctx.st.show_toast("Story created");
            }
            Err(e) => ctx.st.show_toast(e),
        },
        ModalKind::SetLockPass => {
            if val.len() < 4 {
                ctx.st.show_toast("Password needs 4+ characters");
            } else if let Ok(h) = hash_passphrase(&val) {
                ctx.st.cfg.vault_lock_hash = Some(h);
                ctx.st.cfg.save();
                ctx.st.show_toast("Password lock enabled");
            }
        }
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
        ModalKind::RestoreBackup(file) => {
            match restore_encrypted_backup(&file, &ctx.st.vault.root, &val) {
                Ok(n) => {
                    ctx.st.vault.reload();
                    preload_covers(&ctx.d2d, &mut ctx.st);
                    ctx.st.show_toast(format!("Restored {n} files"));
                }
                Err(e) => ctx.st.show_toast(e),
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

fn mouse_xy(lparam: LPARAM, scale: f32) -> (f32, f32) {
    let x = (lparam.0 & 0xFFFF) as i16 as f32 / scale;
    let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32 / scale;
    (x, y)
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // Handle WM_NCCALCSIZE before APP_PTR initialization so SWP_FRAMECHANGED never restores a default title bar.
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
            if ly >= 0.0 && ly < TOP_BAR_H && lx > 236.0 && lx < ctx.st.top_drag_max_x {
                return LRESULT(HTCAPTION as isize);
            }
            LRESULT(HTCLIENT as isize)
        }
        WM_MOUSEMOVE => {
            let (x, y) = mouse_xy(lparam, scale);
            ctx.st.hover_x = x;
            ctx.st.hover_y = y;
            if ctx.st.dragging_editor && ctx.st.editor_mode == EditorMode::Write && ctx.st.view == View::Write {
                ctx.st.caret = hit_test_editor(&mut ctx.d2d, &ctx.st, x, y);
            }
            if ctx.st.drawing_board && ctx.st.board_rect.contains(x, y) {
                if let Some(last) = ctx.st.strokes.last_mut() {
                    last.push((x - ctx.st.board_rect.x, y - ctx.st.board_rect.y));
                }
            }
            req_redraw(hwnd);
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let (x, y) = mouse_xy(lparam, scale);
            ctx.st.hover_x = x;
            ctx.st.hover_y = y;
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
                    ctx.st.strokes.push(vec![(x - ctx.st.board_rect.x, y - ctx.st.board_rect.y)]);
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
            if !ctx.st.locked && ctx.st.modal.is_none() {
                if ctx.st.attach_preview_rect.contains(x, y) {
                    let tags = extract_image_tags(&ctx.st.editor_text);
                    let ratio = if ctx.st.editor_max_scroll > 1.0 {
                        (ctx.st.editor_scroll / ctx.st.editor_max_scroll).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let idx = active_image_tag_index(&ctx.st.editor_text, ratio).unwrap_or(0);
                    let target = tags.get(idx).map(|(_, n)| n.clone());
                    ctx.st.ctx_menu = Some((x, y, target));
                    req_redraw(hwnd);
                } else if ctx.st.view == View::Write && ctx.st.editor_rect.contains(x, y) {
                    if ctx.st.editor_mode == EditorMode::Write {
                        let pos = hit_test_editor(&mut ctx.d2d, &ctx.st, x, y);
                        ctx.st.caret = pos;
                        ctx.st.sel_anchor = pos;
                        ctx.st.input_focus = InputFocus::Editor;
                    }
                    ctx.st.ctx_menu = Some((x, y, None));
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
                let _ = ReleaseCapture();
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) as i16) as f32 / 120.0;
            let step = delta * 44.0;
            match ctx.st.view {
                View::Write => {
                    ctx.st.editor_scroll = (ctx.st.editor_scroll - step).clamp(0.0, ctx.st.editor_max_scroll);
                }
                View::Settings => {
                    ctx.st.scroll_settings = (ctx.st.scroll_settings - step).clamp(0.0, ctx.st.settings_max_scroll);
                }
                View::Books | View::Journal => {
                    ctx.st.scroll_list = (ctx.st.scroll_list - step).max(0.0);
                }
                _ => {}
            }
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
                if ctx.st.locked {
                    ctx.st.lock_input.push(ch);
                } else if ctx.st.modal.is_some() {
                    ctx.st.modal_text.push(ch);
                } else if ctx.st.input_focus == InputFocus::RpcClientId {
                    if ch.is_ascii_digit() && ctx.st.cfg.discord_client_id.len() < 32 {
                        ctx.st.cfg.discord_client_id.push(ch);
                        ctx.st.cfg.save();
                        sync_discord(ctx);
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

            if vk == VK_F11.0 && !ctx.st.locked {
                handle_action(ctx, HitAction::ToggleFocus);
                return LRESULT(0);
            }
            if vk == VK_ESCAPE.0 {
                if ctx.st.ctx_menu.is_some() {
                    ctx.st.ctx_menu = None;
                } else if ctx.st.modal.is_some() {
                    handle_action(ctx, HitAction::ModalCancel);
                } else if ctx.st.focus_mode {
                    ctx.st.focus_mode = false;
                } else if ctx.st.view == View::Settings {
                    ctx.st.view = ctx.st.prev_view;
                }
                req_redraw(hwnd);
                return LRESULT(0);
            }

            if ctx.st.locked {
                if vk == VK_BACK.0 { ctx.st.lock_input.pop(); }
                else if vk == VK_RETURN.0 { handle_action(ctx, HitAction::UnlockSubmit); }
                req_redraw(hwnd);
                return LRESULT(0);
            }
            if ctx.st.modal.is_some() {
                if vk == VK_BACK.0 { ctx.st.modal_text.pop(); }
                else if vk == VK_RETURN.0 { submit_modal(ctx); }
                req_redraw(hwnd);
                return LRESULT(0);
            }
            if ctx.st.input_focus == InputFocus::RpcClientId {
                if vk == VK_BACK.0 {
                    ctx.st.cfg.discord_client_id.pop();
                    ctx.st.cfg.save();
                    sync_discord(ctx);
                } else if vk == VK_RETURN.0 {
                    ctx.st.input_focus = InputFocus::None;
                    ctx.st.cfg.save();
                    sync_discord(ctx);
                    ctx.st.show_toast("Discord Client ID saved");
                } else if ctrl && vk == VK_V.0 {
                    if let Some(s) = get_clipboard_text(hwnd) {
                        let digits: String = s.chars().filter(|c| c.is_ascii_digit()).take(32).collect();
                        if !digits.is_empty() {
                            ctx.st.cfg.discord_client_id = digits;
                            ctx.st.cfg.save();
                            sync_discord(ctx);
                        }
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
                x if x == VK_RETURN.0 => replace_selection(ctx, "\n"),
                x if x == VK_TAB.0 => replace_selection(ctx, "  "),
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
            while let Ok(snap) = ctx.st.smtc.state_rx.try_recv() {
                ctx.st.media = snap;
                sync_discord(ctx);
                dirty = true;
            }
            if ctx.st.cfg.smtc_enabled && ctx.st.media.playing {
                ctx.st.spec_phase += 0.14;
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

pub mod actions;
pub mod editor_input;
pub mod modals;
pub mod notes_ops;
pub mod overlays;
pub mod wndproc;

#[allow(unused_imports)]
pub(crate) use actions::*;
#[allow(unused_imports)]
pub(crate) use editor_input::*;
#[allow(unused_imports)]
pub(crate) use modals::*;
pub use notes_ops::{exit_cleanup, preload_covers, sync_discord};
pub(crate) use notes_ops::{lock_all_and_zeroize, open_note, open_note_in_book, save_active};
pub use wndproc::wnd_proc;

#[allow(unused_imports)]
pub(crate) use overlays::*;
pub use overlays::render_ui_to_d2d;
pub(crate) use crate::core::config::BgStyle;
pub(crate) use crate::core::crypto::{
    export_encrypted_backup, hash_passphrase, restore_encrypted_backup, verify_passphrase,
};
pub(crate) use crate::core::sync::{SyncEvent, SyncJob, SyncStatus};
pub(crate) use crate::core::templates::list_continuation;
pub(crate) use crate::core::vault::{active_image_tag_index, count_words, extract_image_tags, now_stamp, NoteKind, Vault};
pub(crate) use crate::integrations::discord_rpc::RpcPayload;
pub(crate) use crate::integrations::smtc_reader::MediaCmd;
pub(crate) use crate::ui::d2d::{D2d, TextAlign};
pub(crate) use crate::ui::editor::{char_to_byte, hit_test_editor};
pub(crate) use crate::ui::side_panel::SIDE_PANEL_W;
pub(crate) use crate::ui::state::{
    AppState, BoardItem, BoardMode, BoardTool, ContextMenuKind, EditorMode, GraphScope, HitAction,
    InputFocus, ModalKind, Rect, SettingsTab, SideTab, View, SPEC_BINS,
};
pub(crate) use crate::ui::theme::get_theme;
pub(crate) use crate::ui::topbar::TOP_BAR_H;
pub(crate) use crate::ui::{
    board_view, books_view, editor, home_view, journal_view, settings_view, side_panel, topbar,
};
pub(crate) use std::fs;
pub(crate) use std::path::PathBuf;
pub(crate) use std::time::{Duration, Instant};
pub(crate) use windows::core::{w, HSTRING, PCWSTR};
pub(crate) use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
pub(crate) use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_TRANSITIONS_FORCEDISABLED, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_DONOTROUND, DWMWCP_ROUND,
};
pub(crate) use windows::Win32::Graphics::Gdi::{InvalidateRect, ScreenToClient, ValidateRect};
pub(crate) use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
pub(crate) use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
pub(crate) use windows::Win32::UI::Input::Ime::{
    ImmGetCompositionStringW, ImmGetContext, ImmReleaseContext, GCS_COMPSTR, GCS_RESULTSTR,
};
pub(crate) use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, VK_A, VK_B, VK_BACK, VK_C, VK_CONTROL, VK_DELETE,
    VK_DOWN, VK_E, VK_END, VK_ESCAPE, VK_F11, VK_H, VK_HOME, VK_I, VK_K, VK_LEFT, VK_N, VK_O,
    VK_OEM_2, VK_P, VK_RETURN, VK_RIGHT,
    VK_S, VK_SHIFT, VK_TAB, VK_UP, VK_V, VK_X, VK_Y, VK_Z,
};
pub(crate) use windows::Win32::UI::Shell::{DragFinish, DragQueryFileW, DragQueryPoint, ShellExecuteW, HDROP};
pub(crate) use windows::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, DestroyWindow, GetSystemMetrics, GetWindowRect, IsZoomed, LoadImageW, PostQuitMessage,
    ShowWindow, HICON,
    HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT, HTCAPTION, HTCLIENT, HTLEFT, HTRIGHT, HTTOP,
    HTTOPLEFT, HTTOPRIGHT, IMAGE_ICON, LR_DEFAULTSIZE,
    LR_LOADFROMFILE, NCCALCSIZE_PARAMS, SM_CXFRAME, SM_CXICON, SM_CXPADDEDBORDER,
    SM_CXSMICON, SM_CYFRAME, SM_CYICON, SM_CYSMICON, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SW_SHOW, WM_CHAR, WM_DESTROY,
    WM_DROPFILES, WM_ERASEBKGND, WM_IME_COMPOSITION, WM_IME_ENDCOMPOSITION, WM_IME_STARTCOMPOSITION,
    WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCACTIVATE,
    WM_NCCALCSIZE, WM_NCHITTEST, WM_PAINT, WM_RBUTTONDOWN, WM_SIZE, WM_TIMER,
};
pub(crate) use zeroize::Zeroizing;

pub const TIMER_ID: usize = 1;
pub(crate) const FLOW_TIMER_ID: usize = 2;
pub(crate) const CF_UNICODETEXT: u32 = 13;
pub(crate) const BOTTOM_BAR_H: f32 = 28.0;


pub struct AppCtx {
    pub hwnd: HWND,
    pub d2d: D2d,
    pub st: AppState,
    pub win_w: f32,
    pub win_h: f32,
    pub in_render: bool,
}

pub static mut APP_PTR: *mut AppCtx = std::ptr::null_mut();

/// Loads the Noteva application icon from embedded resources or the adjacent `assets/` directory.
///
/// # Safety
/// `hinst` must be a valid module instance handle (or default/null when falling back to files).
pub unsafe fn load_app_icon(hinst: windows::Win32::Foundation::HINSTANCE, big: bool) -> HICON {
    let cx = GetSystemMetrics(if big { SM_CXICON } else { SM_CXSMICON });
    let cy = GetSystemMetrics(if big { SM_CYICON } else { SM_CYSMICON });
    if let Ok(h) = LoadImageW(hinst, PCWSTR(std::ptr::without_provenance::<u16>(1)), IMAGE_ICON, cx, cy, LR_DEFAULTSIZE) {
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

pub(crate) fn open_folder_in_explorer(path: &std::path::Path) {
    let _ = fs::create_dir_all(path);
    let target = HSTRING::from(path.to_string_lossy().as_ref());
    unsafe {
        let _ = ShellExecuteW(None, w!("open"), &target, None, None, SW_SHOW);
    }
}

pub fn apply_window_attrs(hwnd: HWND, rounded: bool) {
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

pub(crate) fn req_redraw(hwnd: HWND) {
    unsafe {
        let _ = InvalidateRect(hwnd, None, false);
    }
}
use crate::core::config::{AppConfig, BgStyle, BuddyStyle};
use crate::core::vault::Vault;
use crate::integrations::discord_rpc::{DiscordRpc, RpcMode};
use crate::integrations::smtc_reader::{MediaSnapshot, SmtcReader};
use crate::ui::theme::{Rgba, Theme};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;

#[derive(Debug, Clone, Copy)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Home,
    Write,
    Books,
    Journal,
    Board,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorMode {
    Write,
    Read,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoardMode {
    Whiteboard,
    Graph,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    Appearance,
    Typography,
    Vault,
    MusicSync,
    Discord,
    Security,
    About,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputFocus {
    None,
    Editor,
    ModalText,
    LockPass,
    RpcClientId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModalKind {
    NewBook,
    NewChapter(String),
    NewStory,
    SetLockPass,
    ExportBackup,
    RestoreBackup(PathBuf),
}

#[derive(Debug, Clone)]
pub enum HitAction {
    NavHome,
    NavWrite,
    NavBooks,
    NavJournal,
    NavBoard,
    NavSettings,
    ToggleFocus,
    ToggleSmtcPlay,
    SmtcPrev,
    SmtcNext,
    WinMinimize,
    WinMaximize,
    WinClose,

    OpenNote(PathBuf),
    OpenBook(String),
    SetBookCover(String),
    PromptNewBook,
    PromptNewChapter(String),
    PromptNewStory,
    NewTodayJournal,
    DeleteNote(PathBuf),

    SetEditorMode(EditorMode),
    FormatBold,
    FormatItalic,
    FormatHighlight,
    FormatH1,
    FormatH2,
    FormatQuote,
    InsertDate,
    InsertLink,
    AttachImage,
    TagAttachmentAtCaret(String),
    RemoveAttachmentTag(String),
    ScrollToAttachment(usize),
    SaveNow,

    SetBoardMode(BoardMode),
    ClearBoard,

    SettingsTab(SettingsTab),
    SetTheme(String),
    SetBgStyle(BgStyle),
    SetFont(String),
    AdjFontSize(i8),
    ToggleRounded,
    AdjScale(i8),
    ToggleShowBoard,
    ToggleSmtcEnabled,
    ToggleBuddyEnabled,
    SetBuddyStyle(BuddyStyle),
    ToggleWritingBuddyEnabled,
    ToggleRpcEnabled,
    SetRpcMode(RpcMode),
    ToggleRpcAnimated,
    FocusRpcClientId,
    ChangeVaultDir,
    ReloadVault,
    PromptSetLock,
    RemoveLock,
    LockNow,
    PromptExportBackup,
    PickRestoreBackup,

    ModalCancel,
    ModalSubmit,
    UnlockSubmit,
}

pub struct AppState {
    pub cfg: AppConfig,
    pub theme: Theme,
    pub vault: Vault,
    pub view: View,
    pub prev_view: View,
    pub editor_mode: EditorMode,
    pub board_mode: BoardMode,
    pub settings_tab: SettingsTab,
    pub focus_mode: bool,

    // Active note buffer + undo/redo stacks
    pub active_note: Option<PathBuf>,
    pub editor_text: String,
    pub caret: usize,       // UTF-8 char index
    pub sel_anchor: usize,  // UTF-8 char index
    pub editor_scroll: f32,
    pub editor_max_scroll: f32,
    pub editor_rect: Rect,
    pub editor_dirty: bool,
    pub last_edit_at: Option<Instant>,
    pub undo_stack: Vec<(String, usize)>,
    pub redo_stack: Vec<(String, usize)>,
    pub dragging_editor: bool,
    pub caret_blink_at: Instant,

    // Scrolls
    pub scroll_list: f32,
    pub scroll_settings: f32,
    pub settings_max_scroll: f32,

    // Cover and attachment image caches
    pub cover_cache: HashMap<String, Option<ID2D1Bitmap>>,
    pub cover_ambient: HashMap<String, (ID2D1Bitmap, Rgba)>,
    pub image_cache: HashMap<String, Option<ID2D1Bitmap>>,
    pub attach_preview_rect: Rect,
    pub ctx_menu: Option<(f32, f32, Option<String>)>,

    // Whiteboard strokes
    pub strokes: Vec<Vec<(f32, f32)>>,
    pub drawing_board: bool,
    pub board_rect: Rect,

    // Modal & Lock screen
    pub input_focus: InputFocus,
    pub modal: Option<ModalKind>,
    pub modal_text: String,
    pub locked: bool,
    pub lock_input: String,
    pub lock_error: String,

    // Animations, tooltips, hit zones, toast
    pub home_anim_start: Option<Instant>,
    pub view_anim_start: Option<Instant>,
    pub hover_x: f32,
    pub hover_y: f32,
    pub hover_tip: Option<(String, Rect)>,
    pub hit_zones: Vec<(Rect, HitAction)>,
    pub toast: Option<(String, Instant)>,

    // SMTC music sync
    pub smtc: SmtcReader,
    pub media: MediaSnapshot,
    pub spec_phase: f32,
    pub spec_rect: Rect,
    pub write_phase: f32,
    pub write_buddy_was_active: bool,
    pub top_drag_max_x: f32,

    // Discord Rich Presence
    pub discord: DiscordRpc,
    pub rpc_start_s: i64,
    pub rpc_anim_step: u8,
    pub rpc_anim_at: Instant,
    pub last_rpc_key: String,
}

impl AppState {
    pub fn is_hovered(&self, r: Rect) -> bool {
        r.contains(self.hover_x, self.hover_y)
    }

    pub fn push_hit(&mut self, r: Rect, act: HitAction) {
        self.hit_zones.push((r, act));
    }

    pub fn push_tip(&mut self, r: Rect, label: &str) {
        if self.is_hovered(r) {
            self.hover_tip = Some((label.to_string(), r));
        }
    }

    pub fn show_toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now()));
    }

    pub fn home_anim_progress(&self) -> Option<f32> {
        let start = self.home_anim_start?;
        let ms = start.elapsed().as_secs_f32() * 1000.0;
        if ms >= 520.0 {
            None
        } else {
            Some((ms / 520.0).clamp(0.0, 1.0))
        }
    }

    pub fn view_anim_progress(&self) -> Option<f32> {
        let start = self.view_anim_start?;
        let p = start.elapsed().as_secs_f32() / 0.19;
        if p >= 1.0 {
            None
        } else {
            Some(p)
        }
    }

    pub fn needs_autosave(&self) -> bool {
        self.editor_dirty
            && self
                .last_edit_at
                .map(|t| t.elapsed() >= Duration::from_millis(900))
                .unwrap_or(false)
    }

    pub fn push_undo(&mut self) {
        let snap = (self.editor_text.clone(), self.caret);
        if self.undo_stack.last().map(|s| s.0 == snap.0).unwrap_or(false) {
            return;
        }
        self.undo_stack.push(snap);
        if self.undo_stack.len() > 80 {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    pub fn active_note_entry(&self) -> Option<&crate::core::vault::NoteEntry> {
        let p = self.active_note.as_ref()?;
        self.vault.notes.iter().find(|n| &n.path == p)
    }

    pub fn is_writing_active(&self) -> bool {
        !self.locked
            && self.view == View::Write
            && self.editor_mode == EditorMode::Write
            && self
                .last_edit_at
                .map(|t| t.elapsed() < Duration::from_millis(1800))
                .unwrap_or(false)
    }
}

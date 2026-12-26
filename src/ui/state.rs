use crate::core::config::{AppConfig, BgStyle, BuddyStyle, FlowFeedbackStyle};
use crate::core::sync::{GitHubProbe, SyncStatus, SyncWorker};
use crate::core::vault::Vault;
use crate::integrations::discord_rpc::{DiscordRpc, RpcMode};
use crate::integrations::smtc_reader::{MediaSnapshot, SmtcReader};
use crate::integrations::spellcheck::SpellChecker;
use crate::ui::theme::{Rgba, Theme};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;
use zeroize::Zeroizing;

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
pub enum SideTab {
    Info,
    Links,
    Outline,
    Ai,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoardMode {
    Whiteboard,
    Graph,
    Canvas,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoardTool {
    Pen,
    Eraser,
    Line,
    Box,
}

pub const SPEC_BINS: usize = 36;

#[derive(Debug, Clone)]
pub enum BoardItem {
    Stroke {
        color: Rgba,
        pts: Vec<(f32, f32)>,
    },
    Line {
        color: Rgba,
        a: (f32, f32),
        b: (f32, f32),
    },
    BoxRect {
        color: Rgba,
        a: (f32, f32),
        b: (f32, f32),
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphScope {
    Local,
    CurrentBook,
    AllVault,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    Appearance,
    Typography,
    Writing,
    LocalAi,
    Vault,
    MusicSync,
    Discord,
    SyncBackup,
    Security,
    About,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputFocus {
    None,
    Editor,
    FlowChat,
    AiPrompt,
    LocalAiUrl,
    TitleEdit,
    ModalText,
    LockPass,
    RpcClientId,
    GitHubRepo,
    GitHubAccount,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompanionState {
    Idle,
    Writing,
    Thinking,
    Listening,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModalKind {
    NewBook,
    NewChapter(String),
    NewStory,
    NewScript,
    NewDocument,
    RenameBook(String),
    RenameNote(PathBuf),
    ConfirmDeleteBook(String, String),
    ConfirmDeleteNote(PathBuf, String),
    AddDocToBook(PathBuf),
    PickDocsForBook(String),
    CreateBookFromSelected(Vec<PathBuf>),
    QuickOpen,
    SetLockPass,
    VerifyOldPassForChange,
    NewLockPassAfterVerify(String),
    EncryptBook(String),
    UnlockBook(String),
    RemoveBookEncryption(String),
    ExportBackup,
    ExportBookBackup(String),
    RestoreBackup(PathBuf),
    LinkNoteFromGraph(PathBuf),
    EditCanvasCard(u64),
    NewGraphGroup,
    AddNoteToCanvas,
    NewCanvas,
}

#[derive(Debug, Clone)]
pub enum ContextMenuKind {
    Attachment(String),
    Editor {
        spell_span: Option<(usize, usize, String)>,
        suggestions: Vec<String>,
    },
    Book(String),
    Note(PathBuf),
    ActiveNote,
    CanvasCard(u64),
    CanvasEmpty,
}

#[derive(Debug, Clone)]
pub enum HitAction {
    NavHome,
    NavBack,
    NavWrite,
    NavBooks,
    NavJournal,
    NavBoard,
    NavSettings,
    ToggleFocus,
    ToggleSidePanel,
    ToggleSmtcPlay,
    SmtcPrev,
    SmtcNext,
    WinMinimize,
    WinMaximize,
    WinClose,

    OpenNote(PathBuf),
    OpenNoteInBook(String, PathBuf),
    OpenBook(String),
    SetBookCover(String),
    PromptNewBook,
    PromptNewChapter(String),
    PromptNewStory,
    PromptNewScript,
    PromptNewDocument,
    NewTodayJournal,
    PromptRenameBook(String),
    PromptRenameNote(PathBuf),
    PromptDeleteBook(String, String),
    PromptDeleteNote(PathBuf, String),
    PromptAddDocToBook(PathBuf),
    AddDocToBook(String, PathBuf),
    PromptPickDocsForBook(String),
    RemoveDocFromBook(String, PathBuf),
    ToggleSelectMode,
    ToggleSelectDoc(PathBuf),
    PromptCreateBookFromSelected,
    PromptQuickOpen,
    ToggleNoteDone(PathBuf),
    ToggleBookSync(String),
    PromptEncryptBook(String),
    PromptUnlockBook(String),
    LockBookNow(String),
    PromptRemoveBookEncryption(String),
    PromptBackupBook(String),
    OpenBookMenu(String, f32, f32),
    OpenNoteMenu(PathBuf, f32, f32),
    OpenActiveNoteMenu(f32, f32),
    OpenLocalGraph,
    OpenSideTab(SideTab),
    OpenSettingsTab(SettingsTab),
    CopyActiveNotePath,
    ShowActiveNoteInFolder,
    ToggleColorPicker,

    SetEditorMode(EditorMode),
    SetLivePreview(bool),
    ToggleLivePreview,
    JumpEditorToLine(usize),
    ToggleEditorToolbar,
    ToggleModeMenu,
    ToggleTaskCheckbox(usize),
    ApplyAutocomplete(usize),
    InsertSymbol(&'static str),
    InsertColorSpan(&'static str),
    ToggleChatMode,
    FocusFlowInput,
    FlowSubmit,
    FlowInsertPrefix(&'static str),
    FlowInsertDate,

    ToggleAiMode,
    ToggleLocalAiEnabled,
    ToggleLocalAiAutostart,
    StartOllamaServer,
    StopOllamaServer,
    InstallOllamaOneClick,
    OpenOllamaDownload,
    PullStarterModel,
    CopyPullCommand,
    FocusLocalAiUrl,
    ProbeLocalAi,
    FocusAiPrompt,
    AiSubmit,
    AiStop,
    AiTogglePopup(crate::ui::ai_composer::AiPopup),
    AiClosePopup,
    AiSetAction(crate::integrations::local_llm::AiAction),
    AiSetTargetLang(String),
    AiSelectModel(String),
    AiSetThink(crate::integrations::local_llm::AiThinkLevel),
    AiApplyReplace,
    AiToggleCompare,
    AiCopyResult,
    AiDiscard,
    AiToggleTrace,
    SetSideTab(SideTab),
    FormatBold,
    FormatItalic,
    FormatHighlight,
    FormatCode,
    FormatH1,
    FormatH2,
    FormatQuote,
    FormatBullet,
    FormatNumbered,
    FormatCheck,
    InsertDivider,
    InsertTable,
    InsertCallout,
    InsertCodeBlock,
    InsertDate,
    InsertLink,
    AttachImage,
    TagAttachmentAtCaret(String),
    RemoveAttachmentTag(String),
    ScrollToLine(usize),
    ReplaceSpellWord(usize, usize, String),
    AcceptGhostSuggestion,
    StartTitleEdit,
    SaveNow,

    SetBoardMode(BoardMode),
    SetBoardTool(BoardTool),
    SetBoardColor(usize),
    BoardUndo,
    BoardRedo,
    ClearBoard,
    SetGraphScope(GraphScope),
    PromptLinkNote(PathBuf),
    CanvasAddCard,
    CanvasPromptAddNote,
    CanvasAddNote(PathBuf),
    CanvasCreateNoteFromCard(u64),
    CanvasOpenCardNote(PathBuf),
    CanvasPromptNew,
    CanvasSelectNamed(String),
    AddNoteToCanvasAction(PathBuf),
    CanvasStartLink(u64),
    CanvasEditCard(u64),
    CanvasCycleColor(u64),
    CanvasDeleteCard(u64),
    CanvasClear,
    OpenCanvas,
    ToggleCanvasSnap,
    CanvasAdjZoom(i8),
    ToggleGraphFilters,
    ToggleGraphOrphans,
    ToggleGraphArrows,
    ToggleGraphGroupColor,
    GraphAdjNodeSize(i8),
    GraphAdjLinkDist(i8),
    AddGraphGroup,
    RemoveGraphGroup(usize),
    CycleGraphGroupColor(usize),

    SettingsTab(SettingsTab),
    SetTheme(String),
    SetBgStyle(BgStyle),
    SetFont(String),
    AdjFontSize(i8),
    ToggleRounded,
    AdjScale(i8),
    ToggleShowBoard,
    ToggleSpellcheck,
    CycleSpellLang,
    ToggleTemplates,
    ToggleChapterProgress,
    AdjWordGoal(i32),
    ToggleFlowEnabled,
    SetFlowStyle(FlowFeedbackStyle),
    SetFlowSpeed(u32),
    SetFlowFade(u32),
    ToggleSmtcEnabled,
    ToggleBuddyEnabled,
    SetBuddyStyle(BuddyStyle),
    ToggleWritingBuddyEnabled,
    ToggleRpcEnabled,
    SetRpcMode(RpcMode),
    ToggleRpcAnimated,
    FocusRpcClientId,
    ChangeVaultDir,
    AddExternalFolder,
    RemoveExternalFolder(usize),
    ToggleAutoDetectExternal,
    ToggleHomeFolderMenu,
    SetHomeFolderFilter(Option<PathBuf>),
    OpenVaultFolder,
    OpenTemplatesFolder,
    ReloadVault,
    RestoreTrashItem(String),
    EmptyTrash,

    AdjAutoLockMinutes(i32),
    PickGDriveFolder,
    ClearGDriveFolder,
    BackupGDriveNow(bool),
    ToggleGitHubSync,
    FocusGitHubRepo,
    FocusGitHubAccount,
    ProbeGitHub,
    SyncGitHubNow,
    SyncNow,
    ToggleSyncOnClose,

    PromptSetLock,
    PromptChangeLock,
    RemoveLock,
    LockNow,
    PromptExportBackup,
    PickRestoreBackup,

    ModalCancel,
    ModalSubmit,
    UnlockSubmit,
    ToggleShowLockPass,
    ToggleShowModalPass,
}

pub struct AppState {
    pub cfg: AppConfig,
    pub theme: Theme,
    pub vault: Vault,
    pub view: View,
    pub prev_view: View,
    pub editor_mode: EditorMode,
    pub side_tab: SideTab,
    pub board_mode: BoardMode,
    pub board_tool: BoardTool,
    pub graph_scope: GraphScope,
    pub settings_tab: SettingsTab,
    pub focus_mode: bool,

    // Active note buffer + undo/redo stacks
    pub active_note: Option<PathBuf>,
    pub active_book_slug: Option<String>,
    pub editor_text: String,
    pub caret: usize,       // UTF-8 char index
    pub sel_anchor: usize,  // UTF-8 char index
    pub editor_scroll: f32,
    pub editor_max_scroll: f32,
    pub editor_rect: Rect,
    pub editor_dirty: bool,
    pub editor_toolbar_open: bool,
    pub mode_menu_open: bool,
    pub color_picker_open: bool,
    pub toolbar_toggle_rect: Rect,
    pub toolbar_popover_rect: Rect,
    pub mode_toggle_rect: Rect,
    pub mode_menu_rect: Rect,
    pub color_picker_btn_rect: Rect,
    pub color_picker_rect: Rect,
    pub popup_selected: usize,
    pub popup_rect: Rect,
    pub last_edit_at: Option<Instant>,
    pub undo_stack: Vec<(String, usize)>,
    pub redo_stack: Vec<(String, usize)>,
    pub dragging_editor: bool,
    pub caret_blink_at: Instant,
    pub ime_composing: String,
    pub active_ghost: Option<&'static str>,
    pub title_edit_text: String,
    pub title_edit_rect: Rect,
    pub flow: crate::ui::flow_mode::FlowState,
    pub ai: crate::ui::ai_composer::AiState,

    // Multi-select bundling mode in Library view
    pub select_mode: bool,
    pub selected_docs: Vec<PathBuf>,

    // Home folder selector dropdown state
    pub home_folder_menu_open: bool,
    pub home_folder_btn_rect: Rect,
    pub home_folder_menu_rect: Rect,
    pub home_folder_filter: Option<PathBuf>,

    // Scrolls
    pub scroll_list: f32,
    pub scroll_side: f32,
    pub side_max_scroll: f32,
    pub side_panel_rect: Rect,
    pub scroll_settings: f32,
    pub settings_max_scroll: f32,

    // Cover and attachment image caches
    pub cover_cache: HashMap<String, Option<ID2D1Bitmap>>,
    pub cover_ambient: HashMap<String, (ID2D1Bitmap, Rgba)>,
    pub image_cache: HashMap<String, Option<ID2D1Bitmap>>,
    pub attach_preview_rect: Rect,
    pub ctx_menu: Option<(f32, f32, ContextMenuKind)>,

    // Whiteboard & spatial Canvas state
    pub board_items: Vec<BoardItem>,
    pub board_undo: Vec<Vec<BoardItem>>,
    pub board_redo: Vec<Vec<BoardItem>>,
    pub board_color_idx: usize,
    pub board_erased_in_drag: bool,
    pub drawing_board: bool,
    pub board_drag_start: (f32, f32),
    pub board_rect: Rect,
    pub canvas: crate::core::canvas::CanvasDoc,
    pub canvas_name: String,
    pub canvas_drag_card: Option<(u64, f32, f32)>,
    pub canvas_resize_card: Option<(u64, f32, f32)>,
    pub canvas_link_from: Option<u64>,
    pub canvas_pan: (f32, f32),
    pub canvas_zoom: f32,
    pub canvas_snap: bool,
    pub canvas_pan_drag: Option<(f32, f32, f32, f32)>,
    pub graph_filters_open: bool,
    pub graph_show_orphans: bool,
    pub graph_show_arrows: bool,
    pub graph_group_by_kind: bool,
    pub graph_node_scale: f32,
    pub graph_link_dist: f32,

    // Modal, App Lock, and Per-Book In-Memory Encryption Keys
    pub input_focus: InputFocus,
    pub modal: Option<ModalKind>,
    pub modal_text: String,
    pub modal_error: String,
    pub show_modal_pass: bool,
    pub locked: bool,
    pub lock_input: String,
    pub lock_error: String,
    pub show_lock_pass: bool,
    pub auth_checking: bool,
    pub auth_rx: Option<std::sync::mpsc::Receiver<(bool, Zeroizing<String>)>>,
    pub session_passphrase: Option<Zeroizing<String>>,
    pub book_keys: HashMap<String, Zeroizing<[u8; 32]>>,
    pub last_activity_at: Instant,

    // Spellchecker (Windows built-in COM API)
    pub spell: SpellChecker,

    // Background Sync & Backup Worker
    pub sync_worker: SyncWorker,
    pub sync_status: SyncStatus,
    pub sync_dirty: bool,
    pub gh_probe: GitHubProbe,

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
    pub spec_bars: [f32; SPEC_BINS],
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

    pub fn touch_activity(&mut self) {
        self.last_activity_at = Instant::now();
    }

    pub fn is_book_unlocked(&self, slug: &str) -> bool {
        !self.vault.is_book_encrypted(slug) || self.book_keys.contains_key(slug)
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

    pub fn push_board_undo(&mut self) {
        self.board_undo.push(self.board_items.clone());
        if self.board_undo.len() > 40 {
            self.board_undo.remove(0);
        }
        self.board_redo.clear();
    }

    pub fn active_note_entry(&self) -> Option<&crate::core::vault::NoteEntry> {
        let p = self.active_note.as_ref()?;
        self.vault.notes.iter().find(|n| &n.path == p)
    }

    pub fn is_writing_active(&self) -> bool {
        self.companion_state() == CompanionState::Writing
    }

    pub fn is_thinking_active(&self) -> bool {
        self.companion_state() == CompanionState::Thinking
    }

    /// Resolves the single top-bar companion state: Writing while typing, Thinking during
    /// short writing pauses or Chat organizing, Listening when media plays, else Idle.
    pub fn companion_state(&self) -> CompanionState {
        if self.locked {
            return CompanionState::Idle;
        }
        let in_write_ctx = self.view == View::Write && (self.editor_mode == EditorMode::Write || self.flow.active);
        if self.flow.active && self.flow.is_thinking(self.cfg.flow_speed_ms.max(300)) {
            return CompanionState::Thinking;
        }
        if self.ai.running {
            return CompanionState::Thinking;
        }
        if in_write_ctx {
            if let Some(t) = self.last_edit_at {
                let ms = t.elapsed().as_millis();
                if ms < 2000 {
                    return CompanionState::Writing;
                }
                if ms < 14_000 {
                    return CompanionState::Thinking;
                }
            }
        }
        if self.media.playing && self.cfg.buddy_enabled {
            CompanionState::Listening
        } else {
            CompanionState::Idle
        }
    }

    pub fn effective_book_slug(&self) -> Option<String> {
        if let Some(ref s) = self.active_book_slug {
            if self.vault.books.iter().any(|b| &b.slug == s) {
                return Some(s.clone());
            }
        }
        self.active_note_entry()
            .filter(|n| self.vault.books.iter().any(|b| b.slug == n.book_slug))
            .map(|n| n.book_slug.clone())
    }
}

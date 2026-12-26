use crate::integrations::discord_rpc::RpcMode;
use crate::integrations::local_llm::AiThinkLevel;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

pub fn data_dir() -> PathBuf {
    if let Ok(custom) = std::env::var("NOTEVA_DATA_DIR") {
        let p = PathBuf::from(custom);
        let _ = fs::create_dir_all(&p);
        return p;
    }
    let base = dirs::data_local_dir().unwrap_or_else(|| PathBuf::from("."));
    let p = base.join("Noteva");
    let _ = fs::create_dir_all(&p);
    p
}

pub fn legacy_vault_dir() -> PathBuf {
    data_dir().join("vault")
}

pub fn default_vault_dir() -> PathBuf {
    if std::env::var("NOTEVA_DATA_DIR").is_ok() {
        let p = data_dir().join("vault");
        let _ = fs::create_dir_all(&p);
        return p;
    }
    let p = dirs::document_dir()
        .map(|d| d.join("Noteva"))
        .unwrap_or_else(legacy_vault_dir);
    let _ = fs::create_dir_all(&p);
    p
}

fn dir_has_entries(dir: &Path) -> bool {
    fs::read_dir(dir)
        .map(|mut rd| rd.next().is_some())
        .unwrap_or(false)
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if from.is_dir() {
            copy_dir_recursive(&from, &to)?;
        } else if !to.exists() {
            fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

/// Safely copies notes from the legacy %LOCALAPPDATA%\Noteva\vault path to Documents\Noteva
/// when the destination is empty. Never deletes the legacy folder.
pub fn migrate_legacy_vault_if_needed(target: &Path) -> bool {
    let legacy = legacy_vault_dir();
    if legacy == target || !legacy.is_dir() || !dir_has_entries(&legacy) {
        return false;
    }
    if dir_has_entries(target) {
        return false;
    }
    copy_dir_recursive(&legacy, target).is_ok()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BgStyle {
    Standard,
    #[serde(alias = "art")]
    Horizon,
    #[serde(alias = "artplus")]
    Glow,
    Palette,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BuddyStyle {
    Nod,
    Sway,
    Bounce,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FlowFeedbackStyle {
    Pulse,
    Quotes,
    Nudges,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphGroup {
    pub query: String,
    pub color_idx: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub vault_dir: PathBuf,
    pub theme_name: String,
    pub bg_style: BgStyle,
    pub font_family: String,
    pub editor_font_size: f32,
    pub rounded_corners: bool,
    pub ui_scale: f32,
    pub show_board: bool,
    pub show_side_panel: bool,
    pub external_folders: Vec<PathBuf>,
    pub auto_detect_external_md: bool,
    pub smtc_enabled: bool,
    pub buddy_enabled: bool,
    pub buddy_style: BuddyStyle,
    pub writing_buddy_enabled: bool,
    pub spellcheck_enabled: bool,
    pub spellcheck_lang: String,
    pub live_preview_edit: bool,
    pub templates_enabled: bool,
    pub show_chapter_progress: bool,
    pub book_word_goal: usize,
    pub flow_enabled: bool,
    pub flow_style: FlowFeedbackStyle,
    pub flow_speed_ms: u32,
    pub flow_fade_ms: u32,
    pub auto_lock_minutes: u32,
    pub gdrive_backup_dir: Option<PathBuf>,
    pub github_sync_enabled: bool,
    pub github_repo: String,
    pub github_account: String,
    pub sync_on_close: bool,
    pub discord_rpc_enabled: bool,
    pub discord_rpc_mode: RpcMode,
    pub discord_rpc_animated: bool,
    pub discord_client_id: String,
    pub vault_lock_hash: Option<String>,
    pub last_note_path: Option<PathBuf>,
    pub window_w: i32,
    pub window_h: i32,
    pub graph_groups: Vec<GraphGroup>,
    pub local_ai_enabled: bool,
    pub local_ai_autostart: bool,
    pub local_ai_url: String,
    pub local_ai_model: String,
    pub local_ai_think: AiThinkLevel,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            vault_dir: default_vault_dir(),
            theme_name: "Matte Metal".to_string(),
            bg_style: BgStyle::Standard,
            font_family: "Georgia".to_string(),
            editor_font_size: 15.0,
            rounded_corners: true,
            ui_scale: 1.0,
            show_board: true,
            show_side_panel: true,
            external_folders: Vec::new(),
            auto_detect_external_md: true,
            smtc_enabled: true,
            buddy_enabled: true,
            buddy_style: BuddyStyle::Nod,
            writing_buddy_enabled: true,
            spellcheck_enabled: false,
            spellcheck_lang: "en-US".to_string(),
            live_preview_edit: false,
            templates_enabled: true,
            show_chapter_progress: true,
            book_word_goal: 500,
            flow_enabled: true,
            flow_style: FlowFeedbackStyle::Pulse,
            flow_speed_ms: 850,
            flow_fade_ms: 3200,
            auto_lock_minutes: 15,
            gdrive_backup_dir: None,
            github_sync_enabled: false,
            github_repo: String::new(),
            github_account: String::new(),
            sync_on_close: true,
            discord_rpc_enabled: true,
            discord_rpc_mode: RpcMode::Book,
            discord_rpc_animated: true,
            discord_client_id: String::new(),
            vault_lock_hash: None,
            last_note_path: None,
            window_w: 1440,
            window_h: 860,
            graph_groups: Vec::new(),
            local_ai_enabled: false,
            local_ai_autostart: false,
            local_ai_url: "http://127.0.0.1:11434".to_string(),
            local_ai_model: String::new(),
            local_ai_think: AiThinkLevel::Fast,
        }
    }
}

impl AppConfig {
    pub fn load() -> Self {
        let path = data_dir().join("config.json");
        let is_custom_env = std::env::var("NOTEVA_DATA_DIR").is_ok();
        if let Ok(raw) = fs::read_to_string(&path) {
            let clean = raw.trim_start_matches('\u{feff}');
            if let Ok(mut cfg) = serde_json::from_str::<AppConfig>(clean) {
                if !crate::ui::theme::THEME_NAMES.iter().any(|n| *n == cfg.theme_name) {
                    cfg.theme_name = "Onyx".to_string();
                }
                cfg.editor_font_size = cfg.editor_font_size.clamp(12.0, 24.0);
                cfg.ui_scale = cfg.ui_scale.clamp(0.85, 1.35);
                cfg.book_word_goal = cfg.book_word_goal.clamp(50, 50_000);
                if cfg.spellcheck_lang.trim().is_empty() {
                    cfg.spellcheck_lang = "en-US".to_string();
                }
                if cfg.vault_dir.as_os_str().is_empty() {
                    cfg.vault_dir = default_vault_dir();
                } else if !is_custom_env && cfg.vault_dir == legacy_vault_dir() {
                    let docs_vault = default_vault_dir();
                    if migrate_legacy_vault_if_needed(&docs_vault) {
                        cfg.vault_dir = docs_vault;
                        cfg.save();
                    }
                }
                let _ = fs::create_dir_all(&cfg.vault_dir);
                return cfg;
            }
        }
        let cfg = Self::default();
        if !is_custom_env {
            migrate_legacy_vault_if_needed(&cfg.vault_dir);
        }
        cfg.save();
        cfg
    }

    pub fn save(&self) {
        let path = data_dir().join("config.json");
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = fs::write(path, json);
        }
    }
}

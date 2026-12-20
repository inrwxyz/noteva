use crate::integrations::discord_rpc::RpcMode;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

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

pub fn default_vault_dir() -> PathBuf {
    let p = data_dir().join("vault");
    let _ = fs::create_dir_all(&p);
    p
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BgStyle {
    Standard,
    Art,
    ArtPlus,
    Palette,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BuddyStyle {
    Nod,
    Sway,
    Bounce,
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
    pub smtc_enabled: bool,
    pub buddy_enabled: bool,
    pub buddy_style: BuddyStyle,
    pub writing_buddy_enabled: bool,
    pub discord_rpc_enabled: bool,
    pub discord_rpc_mode: RpcMode,
    pub discord_rpc_animated: bool,
    pub discord_client_id: String,
    pub vault_lock_hash: Option<String>,
    pub last_note_path: Option<PathBuf>,
    pub window_w: i32,
    pub window_h: i32,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            vault_dir: default_vault_dir(),
            theme_name: "Obsidian".to_string(),
            bg_style: BgStyle::Palette,
            font_family: "Georgia".to_string(),
            editor_font_size: 15.0,
            rounded_corners: false,
            ui_scale: 1.0,
            show_board: true,
            smtc_enabled: true,
            buddy_enabled: true,
            buddy_style: BuddyStyle::Nod,
            writing_buddy_enabled: true,
            discord_rpc_enabled: true,
            discord_rpc_mode: RpcMode::Book,
            discord_rpc_animated: true,
            discord_client_id: String::new(),
            vault_lock_hash: None,
            last_note_path: None,
            window_w: 1120,
            window_h: 660,
        }
    }
}

impl AppConfig {
    pub fn load() -> Self {
        let path = data_dir().join("config.json");
        if let Ok(raw) = fs::read_to_string(&path) {
            let clean = raw.trim_start_matches('\u{feff}');
            if let Ok(mut cfg) = serde_json::from_str::<AppConfig>(clean) {
                cfg.editor_font_size = cfg.editor_font_size.clamp(12.0, 24.0);
                cfg.ui_scale = cfg.ui_scale.clamp(0.85, 1.35);
                if cfg.vault_dir.as_os_str().is_empty() {
                    cfg.vault_dir = default_vault_dir();
                }
                let _ = fs::create_dir_all(&cfg.vault_dir);
                return cfg;
            }
        }
        let cfg = Self::default();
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

//! Persistent spatial card-and-arrow canvases saved atomically in `vault/canvas.json`
//! (default) and `vault/canvases/<slug>.json` (named boards).

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

const CANVAS_FILE: &str = "canvas.json";
const CANVASES_DIR: &str = "canvases";
pub const DEFAULT_CANVAS_NAME: &str = "default";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CanvasCard {
    pub id: u64,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub title: String,
    pub body: String,
    pub color_idx: usize,
    #[serde(default)]
    pub note_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CanvasEdge {
    pub from: u64,
    pub to: u64,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct CanvasDoc {
    pub next_id: u64,
    pub cards: Vec<CanvasCard>,
    pub edges: Vec<CanvasEdge>,
}

impl Default for CanvasDoc {
    fn default() -> Self {
        Self {
            next_id: 1,
            cards: Vec::new(),
            edges: Vec::new(),
        }
    }
}

fn canvas_file_path(vault_root: &Path, name: &str) -> PathBuf {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case(DEFAULT_CANVAS_NAME) {
        vault_root.join(CANVAS_FILE)
    } else {
        let slug = crate::core::vault::slugify(trimmed);
        let safe = if slug.is_empty() { "board".to_string() } else { slug };
        vault_root.join(CANVASES_DIR).join(format!("{safe}.json"))
    }
}

impl CanvasDoc {
    pub fn list_canvases(vault_root: &Path) -> Vec<String> {
        let mut names = vec![DEFAULT_CANVAS_NAME.to_string()];
        let dir = vault_root.join(CANVASES_DIR);
        if let Ok(rd) = fs::read_dir(dir) {
            let mut extra: Vec<String> = rd
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_file() && p.extension().and_then(|s| s.to_str()).map(|s| s.eq_ignore_ascii_case("json")).unwrap_or(false))
                .filter_map(|p| p.file_stem().and_then(|s| s.to_str()).map(|s| s.to_string()))
                .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case(DEFAULT_CANVAS_NAME))
                .collect();
            extra.sort();
            names.extend(extra);
        }
        names
    }

    pub fn load(vault_root: &Path) -> Self {
        Self::load_named(vault_root, DEFAULT_CANVAS_NAME)
    }

    pub fn load_named(vault_root: &Path, name: &str) -> Self {
        let p = canvas_file_path(vault_root, name);
        fs::read_to_string(&p)
            .ok()
            .and_then(|s| serde_json::from_str::<CanvasDoc>(s.trim_start_matches('\u{feff}')).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, vault_root: &Path) -> Result<(), String> {
        self.save_named(vault_root, DEFAULT_CANVAS_NAME)
    }

    pub fn save_named(&self, vault_root: &Path, name: &str) -> Result<(), String> {
        let p = canvas_file_path(vault_root, name);
        if let Some(parent) = p.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        crate::core::atomic::write_atomic(&p, json.as_bytes())
    }

    pub fn add_card(&mut self, x: f32, y: f32, title: &str, body: &str, color_idx: usize) -> u64 {
        self.add_card_inner(x, y, title, body, color_idx, None)
    }

    pub fn add_note_card(
        &mut self,
        x: f32,
        y: f32,
        title: &str,
        body: &str,
        note_path: &str,
        color_idx: usize,
    ) -> u64 {
        self.add_card_inner(x, y, title, body, color_idx, Some(note_path.to_string()))
    }

    fn add_card_inner(
        &mut self,
        x: f32,
        y: f32,
        title: &str,
        body: &str,
        color_idx: usize,
        note_path: Option<String>,
    ) -> u64 {
        let id = self.next_id.max(1);
        self.next_id = id + 1;
        let h = if note_path.is_some() { 108.0 } else { 92.0 };
        self.cards.push(CanvasCard {
            id,
            x: x.max(12.0),
            y: y.max(12.0),
            w: 196.0,
            h,
            title: title.to_string(),
            body: body.to_string(),
            color_idx,
            note_path,
        });
        id
    }

    pub fn delete_card(&mut self, id: u64) {
        self.cards.retain(|c| c.id != id);
        self.edges.retain(|e| e.from != id && e.to != id);
    }

    pub fn connect(&mut self, from: u64, to: u64, label: &str) -> bool {
        if from == to {
            return false;
        }
        let has_from = self.cards.iter().any(|c| c.id == from);
        let has_to = self.cards.iter().any(|c| c.id == to);
        if !has_from || !has_to {
            return false;
        }
        if self.edges.iter().any(|e| e.from == from && e.to == to) {
            return false;
        }
        self.edges.push(CanvasEdge {
            from,
            to,
            label: label.to_string(),
        });
        true
    }

    pub fn card_mut(&mut self, id: u64) -> Option<&mut CanvasCard> {
        self.cards.iter_mut().find(|c| c.id == id)
    }

    pub fn clear(&mut self) {
        self.cards.clear();
        self.edges.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canvas_round_trip_connect_and_delete_cleanup() {
        let dir = std::env::temp_dir().join(format!("noteva_canvas_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let mut doc = CanvasDoc::default();
        let a = doc.add_card(24.0, 32.0, "Idea", "Outline core architecture", 0);
        let b = doc.add_note_card(260.0, 96.0, "Spec", "Linked note preview", "documents/spec.md", 3);
        assert!(doc.connect(a, b, "next"));
        assert!(!doc.connect(a, b, "dup"));
        assert!(!doc.connect(a, a, "self"));
        doc.save(&dir).unwrap();
        doc.save_named(&dir, "Story Arc").unwrap();

        let loaded = CanvasDoc::load(&dir);
        assert_eq!(loaded.cards.len(), 2);
        assert_eq!(loaded.cards[1].note_path.as_deref(), Some("documents/spec.md"));
        assert_eq!(loaded.edges.len(), 1);
        assert_eq!(loaded.edges[0].label, "next");

        let names = CanvasDoc::list_canvases(&dir);
        assert_eq!(names, vec!["default".to_string(), "story-arc".to_string()]);
        assert_eq!(CanvasDoc::load_named(&dir, "story-arc").cards.len(), 2);

        // Legacy canvas JSON without `note_path` must still deserialize cleanly.
        let legacy = r#"{"next_id":2,"cards":[{"id":1,"x":12,"y":12,"w":184,"h":92,"title":"Old","body":"","color_idx":0}],"edges":[]}"#;
        let parsed: CanvasDoc = serde_json::from_str(legacy).unwrap();
        assert_eq!(parsed.cards[0].note_path, None);

        let mut edited = loaded;
        edited.delete_card(a);
        assert_eq!(edited.cards.len(), 1);
        assert!(edited.edges.is_empty());

        let _ = fs::remove_dir_all(&dir);
    }
}

//! Persistent spatial card-and-arrow canvas saved atomically to `vault/canvas.json`.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

const CANVAS_FILE: &str = "canvas.json";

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

impl CanvasDoc {
    pub fn load(vault_root: &Path) -> Self {
        let p = vault_root.join(CANVAS_FILE);
        fs::read_to_string(&p)
            .ok()
            .and_then(|s| serde_json::from_str::<CanvasDoc>(s.trim_start_matches('\u{feff}')).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, vault_root: &Path) -> Result<(), String> {
        let p = vault_root.join(CANVAS_FILE);
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        crate::core::atomic::write_atomic(&p, json.as_bytes())
    }

    pub fn add_card(&mut self, x: f32, y: f32, title: &str, body: &str, color_idx: usize) -> u64 {
        let id = self.next_id.max(1);
        self.next_id = id + 1;
        self.cards.push(CanvasCard {
            id,
            x: x.max(12.0),
            y: y.max(12.0),
            w: 184.0,
            h: 92.0,
            title: title.to_string(),
            body: body.to_string(),
            color_idx,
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
        let b = doc.add_card(260.0, 96.0, "Draft", "Write first section", 3);
        assert!(doc.connect(a, b, "next"));
        assert!(!doc.connect(a, b, "dup"));
        assert!(!doc.connect(a, a, "self"));
        doc.save(&dir).unwrap();

        let loaded = CanvasDoc::load(&dir);
        assert_eq!(loaded.cards.len(), 2);
        assert_eq!(loaded.edges.len(), 1);
        assert_eq!(loaded.edges[0].label, "next");

        let mut edited = loaded;
        edited.delete_card(a);
        assert_eq!(edited.cards.len(), 1);
        assert!(edited.edges.is_empty());

        let _ = fs::remove_dir_all(&dir);
    }
}

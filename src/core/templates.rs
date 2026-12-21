use crate::core::vault::NoteKind;
use std::fs;
use std::path::Path;

pub const DEFAULT_CHAPTER_TPL: &str = "\n## Scene\n\n\n## Key Moment\n\n\n## Notes\n\n";
pub const DEFAULT_STORY_TPL: &str = "## Setting\n\n\n## Conflict\n\n\n## Turning Point\n\n\n## Ending\n\n";
pub const DEFAULT_SCRIPT_TPL: &str = "## Logline\n\n\n## Act I — Setup\n\nINT. LOCATION - DAY\n\n\n## Act II — Conflict\n\n\n## Act III — Resolution\n\n";
pub const DEFAULT_DOCUMENT_TPL: &str = "## Summary\n\n\n## Details\n\n- \n\n## Next Steps\n\n- [ ] \n";
pub const DEFAULT_JOURNAL_TPL: &str = "## Today\n\n\n## Notes\n\n- \n\n## Tomorrow\n\n- [ ] \n";

/// Writes starter Markdown templates under `<vault>/templates/` without overwriting user edits.
pub fn ensure_default_templates(vault_root: &Path) {
    let dir = vault_root.join("templates");
    let _ = fs::create_dir_all(&dir);
    let defaults = [
        ("book-chapter.md", DEFAULT_CHAPTER_TPL),
        ("story.md", DEFAULT_STORY_TPL),
        ("movie-script.md", DEFAULT_SCRIPT_TPL),
        ("document.md", DEFAULT_DOCUMENT_TPL),
        ("daily-journal.md", DEFAULT_JOURNAL_TPL),
    ];
    for (name, body) in defaults {
        let p = dir.join(name);
        if !p.exists() {
            let _ = fs::write(p, body);
        }
    }
}

pub fn load_template(vault_root: &Path, kind: NoteKind, enabled: bool) -> String {
    if !enabled {
        return String::new();
    }
    ensure_default_templates(vault_root);
    let (file, fallback) = match kind {
        NoteKind::BookChapter => ("book-chapter.md", DEFAULT_CHAPTER_TPL),
        NoteKind::Story => ("story.md", DEFAULT_STORY_TPL),
        NoteKind::Script => ("movie-script.md", DEFAULT_SCRIPT_TPL),
        NoteKind::Document | NoteKind::General => ("document.md", DEFAULT_DOCUMENT_TPL),
        NoteKind::Journal => ("daily-journal.md", DEFAULT_JOURNAL_TPL),
    };
    fs::read_to_string(vault_root.join("templates").join(file))
        .unwrap_or_else(|_| fallback.to_string())
}

/// Returns ordered section suggestions for a document kind to guide structure without external models.
pub fn section_sequence(kind: NoteKind) -> &'static [&'static str] {
    match kind {
        NoteKind::BookChapter => &["## Scene", "## Key Moment", "## Reflection", "## Transition"],
        NoteKind::Story => &["## Setting", "## Conflict", "## Turning Point", "## Ending"],
        NoteKind::Script => &[
            "## Logline",
            "## Act I — Setup",
            "INT. LOCATION - DAY",
            "## Act II — Conflict",
            "EXT. LOCATION - NIGHT",
            "## Act III — Resolution",
        ],
        NoteKind::Journal => &["## Today", "## Notes", "## Tomorrow"],
        NoteKind::Document | NoteKind::General => &["## Summary", "## Details", "## Next Steps"],
    }
}

/// Returns a short inline ghost suggestion accepted with Tab when the caret sits on an empty line
/// or finishes a line prefix.
pub fn ghost_suggestion(kind: NoteKind, text: &str, caret_byte: usize) -> Option<&'static str> {
    let before = &text[..caret_byte.min(text.len())];
    let after = &text[caret_byte.min(text.len())..];
    // Only suggest at the end of the current line.
    if let Some(ch) = after.chars().next() {
        if ch != '\n' {
            return None;
        }
    }
    let line_start = before.rfind('\n').map(|i| i + 1).unwrap_or(0);
    let line = &before[line_start..];
    let trimmed = line.trim();

    if trimmed == "INT" || trimmed == "int" {
        return Some(". LOCATION - DAY");
    }
    if trimmed == "EXT" || trimmed == "ext" {
        return Some(". LOCATION - NIGHT");
    }
    if !trimmed.is_empty() {
        return None;
    }

    // Suggest the first heading in this kind's sequence that is not yet present in the note.
    for heading in section_sequence(kind) {
        if !text.contains(heading) {
            return Some(heading);
        }
    }
    None
}

/// Extracts clickable headings as `(line_idx, level, label)`.
pub fn extract_outline(text: &str) -> Vec<(usize, u8, String)> {
    let mut out = Vec::new();
    for (idx, line) in text.lines().enumerate() {
        let tr = line.trim();
        if let Some(h) = tr.strip_prefix("### ") {
            if !h.trim().is_empty() {
                out.push((idx, 3, h.trim().to_string()));
            }
        } else if let Some(h) = tr.strip_prefix("## ") {
            if !h.trim().is_empty() {
                out.push((idx, 2, h.trim().to_string()));
            }
        } else if let Some(h) = tr.strip_prefix("# ") {
            if !h.trim().is_empty() {
                out.push((idx, 1, h.trim().to_string()));
            }
        }
    }
    out
}

/// Computes the automatic prefix to insert after Enter on a list or checklist line.
/// Returns `Some("")` when the line holds only an empty marker (caller should clear the marker).
pub fn list_continuation(line: &str) -> Option<String> {
    let indent_len = line.len() - line.trim_start().len();
    let indent = &line[..indent_len];
    let rest = &line[indent_len..];

    for marker in ["- [ ] ", "- [x] ", "- [X] "] {
        if let Some(body) = rest.strip_prefix(marker) {
            return if body.trim().is_empty() {
                Some(String::new())
            } else {
                Some(format!("{indent}- [ ] "))
            };
        }
    }
    for marker in ["- ", "* "] {
        if let Some(body) = rest.strip_prefix(marker) {
            return if body.trim().is_empty() {
                Some(String::new())
            } else {
                Some(format!("{indent}{marker}"))
            };
        }
    }
    // Numbered list: `12. item` -> `13. `
    if let Some(dot_pos) = rest.find(". ") {
        let digits = &rest[..dot_pos];
        if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
            let body = &rest[dot_pos + 2..];
            if body.trim().is_empty() {
                return Some(String::new());
            }
            if let Ok(num) = digits.parse::<usize>() {
                return Some(format!("{indent}{}. ", num + 1));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggests_missing_structure_and_slugs() {
        let doc = "## Setting\nSome place\n\n";
        assert_eq!(ghost_suggestion(NoteKind::Story, doc, doc.len()), Some("## Conflict"));
        assert_eq!(ghost_suggestion(NoteKind::Script, "INT", 3), Some(". LOCATION - DAY"));
        assert_eq!(ghost_suggestion(NoteKind::Story, "Typing text", 11), None);
    }

    #[test]
    fn extracts_outline_and_continues_lists() {
        let md = "# Title\n## Part A\n- [x] done\n### Sub";
        let outline = extract_outline(md);
        assert_eq!(outline.len(), 3);
        assert_eq!(outline[1], (1, 2, "Part A".to_string()));
        assert_eq!(list_continuation("- [x] done"), Some("- [ ] ".to_string()));
        assert_eq!(list_continuation("  3. item"), Some("  4. ".to_string()));
        assert_eq!(list_continuation("- "), Some(String::new()));
        assert_eq!(list_continuation("plain text"), None);
    }
}

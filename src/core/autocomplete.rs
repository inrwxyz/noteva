//! Inline autocomplete triggers for quick-insert commands (`/`), tags (`#`),
//! note links (`[[`), and attached images (`![[`).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriggerKind {
    Slash,
    Tag,
    WikiLink,
    ImageEmbed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveTrigger {
    pub kind: TriggerKind,
    pub start_char: usize,
    pub end_char: usize,
    pub query: String,
}

#[derive(Debug, Clone, Copy)]
pub struct SlashCommand {
    pub label: &'static str,
    pub hint: &'static str,
    pub insert: &'static str,
    pub action: SlashAction,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlashAction {
    InsertText,
    AttachImage,
    OpenLink,
    InsertDate,
}

pub const SLASH_COMMANDS: &[SlashCommand] = &[
    SlashCommand { label: "Heading 1", hint: "# Title", insert: "# ", action: SlashAction::InsertText },
    SlashCommand { label: "Heading 2", hint: "## Section", insert: "## ", action: SlashAction::InsertText },
    SlashCommand { label: "Heading 3", hint: "### Sub", insert: "### ", action: SlashAction::InsertText },
    SlashCommand { label: "Task List", hint: "- [ ] Item", insert: "- [ ] ", action: SlashAction::InsertText },
    SlashCommand { label: "Bullet List", hint: "- Item", insert: "- ", action: SlashAction::InsertText },
    SlashCommand { label: "Numbered List", hint: "1. Item", insert: "1. ", action: SlashAction::InsertText },
    SlashCommand { label: "Callout Note", hint: "[!NOTE]", insert: "> [!NOTE] Title\n> ", action: SlashAction::InsertText },
    SlashCommand { label: "Callout Tip", hint: "[!TIP]", insert: "> [!TIP] Tip\n> ", action: SlashAction::InsertText },
    SlashCommand { label: "Callout Warning", hint: "[!WARNING]", insert: "> [!WARNING] Warning\n> ", action: SlashAction::InsertText },
    SlashCommand { label: "Table", hint: "2-col grid", insert: "| Column A | Column B |\n| :--- | :--- |\n| Value 1 | Value 2 |\n", action: SlashAction::InsertText },
    SlashCommand { label: "Code Block", hint: "```", insert: "```rust\n\n```\n", action: SlashAction::InsertText },
    SlashCommand { label: "Flow Diagram", hint: "graph TD", insert: "```mermaid\ngraph TD\nA[Start] --> B[Next]\n```\n", action: SlashAction::InsertText },
    SlashCommand { label: "Quote", hint: "> Text", insert: "> ", action: SlashAction::InsertText },
    SlashCommand { label: "Divider", hint: "---", insert: "\n---\n", action: SlashAction::InsertText },
    SlashCommand { label: "Timestamp", hint: "YYYY-MM-DD", insert: "", action: SlashAction::InsertDate },
    SlashCommand { label: "Attach Image", hint: "![[img]]", insert: "", action: SlashAction::AttachImage },
    SlashCommand { label: "Link Note", hint: "[[note]]", insert: "[[", action: SlashAction::OpenLink },
    SlashCommand { label: "Highlight", hint: "==text==", insert: "==highlight==", action: SlashAction::InsertText },
    SlashCommand { label: "Color: Blue", hint: "blue span", insert: "{color:blue}text{/color}", action: SlashAction::InsertText },
    SlashCommand { label: "Color: Green", hint: "green span", insert: "{color:green}text{/color}", action: SlashAction::InsertText },
    SlashCommand { label: "Color: Amber", hint: "amber span", insert: "{color:amber}text{/color}", action: SlashAction::InsertText },
    SlashCommand { label: "Color: Rose", hint: "rose span", insert: "{color:rose}text{/color}", action: SlashAction::InsertText },
    SlashCommand { label: "Color: Purple", hint: "purple span", insert: "{color:purple}text{/color}", action: SlashAction::InsertText },
    SlashCommand { label: "Icon: Star", hint: "★ symbol", insert: "★ ", action: SlashAction::InsertText },
    SlashCommand { label: "Icon: Bolt", hint: "⚡ symbol", insert: "⚡ ", action: SlashAction::InsertText },
    SlashCommand { label: "Icon: Check", hint: "✓ symbol", insert: "✓ ", action: SlashAction::InsertText },
    SlashCommand { label: "Icon: Info", hint: "ℹ symbol", insert: "ℹ ", action: SlashAction::InsertText },
    SlashCommand { label: "Icon: Warn", hint: "⚠ symbol", insert: "⚠ ", action: SlashAction::InsertText },
    SlashCommand { label: "Icon: Diamond", hint: "◆ symbol", insert: "◆ ", action: SlashAction::InsertText },
    SlashCommand { label: "Icon: Arrow", hint: "→ symbol", insert: "→ ", action: SlashAction::InsertText },
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suggestion {
    pub label: String,
    pub detail: String,
    pub replacement: String,
    pub action: SlashAction,
}

/// Detects an active inline trigger immediately before `caret_char`.
pub fn detect_trigger(text: &str, caret_char: usize) -> Option<ActiveTrigger> {
    let chars: Vec<char> = text.chars().collect();
    let end = caret_char.min(chars.len());
    if end == 0 {
        return None;
    }

    // Walk back to start of current line (max 64 chars back).
    let mut line_start = end;
    while line_start > 0 && chars[line_start - 1] != '\n' {
        line_start -= 1;
    }
    let slice = &chars[line_start..end];
    let slice_len = slice.len();

    // Check `![[` and `[[` first (can contain spaces).
    let mut pos = slice_len;
    while pos >= 2 {
        if slice[pos - 2] == '[' && slice[pos - 1] == '[' {
            let query_chars = &slice[pos..];
            if query_chars.iter().any(|&c| c == ']') {
                break;
            }
            let is_img = pos >= 3 && slice[pos - 3] == '!';
            let start_char = line_start + pos - if is_img { 3 } else { 2 };
            return Some(ActiveTrigger {
                kind: if is_img { TriggerKind::ImageEmbed } else { TriggerKind::WikiLink },
                start_char,
                end_char: end,
                query: query_chars.iter().collect(),
            });
        }
        pos -= 1;
    }

    // Scan current token back to whitespace for `#tag` or `/cmd`.
    let mut tok_start = slice_len;
    while tok_start > 0 && !slice[tok_start - 1].is_whitespace() {
        tok_start -= 1;
    }
    let tok: String = slice[tok_start..].iter().collect();
    if let Some(q) = tok.strip_prefix('/') {
        if tok_start == 0 || slice[tok_start - 1].is_whitespace() {
            if !q.contains('/') {
                return Some(ActiveTrigger {
                    kind: TriggerKind::Slash,
                    start_char: line_start + tok_start,
                    end_char: end,
                    query: q.to_string(),
                });
            }
        }
    }
    if let Some(q) = tok.strip_prefix('#') {
        if (tok_start == 0 || slice[tok_start - 1].is_whitespace())
            && !q.chars().any(|c| c == '#')
        {
            return Some(ActiveTrigger {
                kind: TriggerKind::Tag,
                start_char: line_start + tok_start,
                end_char: end,
                query: q.to_string(),
            });
        }
    }
    None
}

fn is_subsequence(needle: &str, haystack: &str) -> bool {
    let mut hi = haystack.chars();
    for nc in needle.chars() {
        if !hi.any(|hc| hc == nc) {
            return false;
        }
    }
    true
}

pub fn rank_matches(query: &str, items: Vec<Suggestion>, max_items: usize) -> Vec<Suggestion> {
    let q = query.trim().to_ascii_lowercase();
    let mut prefix = Vec::new();
    let mut contains = Vec::new();
    let mut fuzzy = Vec::new();
    for item in items {
        let lbl = item.label.trim_start_matches('#').to_ascii_lowercase();
        let det = item.detail.to_ascii_lowercase();
        if q.is_empty() || lbl.starts_with(&q) {
            prefix.push(item);
        } else if lbl.contains(&q) || det.contains(&q) {
            contains.push(item);
        } else if is_subsequence(&q, &lbl) || is_subsequence(&q, &det) {
            fuzzy.push(item);
        }
    }
    prefix.extend(contains);
    prefix.extend(fuzzy);
    prefix.truncate(max_items);
    prefix
}

pub fn build_suggestions(
    trigger: &ActiveTrigger,
    tags: &[String],
    notes: &[(String, String)], // (title, stem)
    attachments: &[String],
) -> Vec<Suggestion> {
    match trigger.kind {
        TriggerKind::Slash => {
            let items = SLASH_COMMANDS
                .iter()
                .map(|c| Suggestion {
                    label: c.label.to_string(),
                    detail: c.hint.to_string(),
                    replacement: c.insert.to_string(),
                    action: c.action,
                })
                .collect();
            rank_matches(&trigger.query, items, 9)
        }
        TriggerKind::Tag => {
            let items: Vec<Suggestion> = tags
                .iter()
                .map(|tg| Suggestion {
                    label: format!("#{tg}"),
                    detail: "tag".to_string(),
                    replacement: format!("#{tg} "),
                    action: SlashAction::InsertText,
                })
                .collect();
            let mut ranked = rank_matches(&trigger.query, items, 8);
            let q = trigger.query.trim();
            if !q.is_empty() && !tags.iter().any(|t| t.eq_ignore_ascii_case(q)) && ranked.len() < 8 {
                ranked.push(Suggestion {
                    label: format!("#{q}"),
                    detail: "new tag".to_string(),
                    replacement: format!("#{q} "),
                    action: SlashAction::InsertText,
                });
            }
            ranked
        }
        TriggerKind::WikiLink => {
            let items = notes
                .iter()
                .map(|(title, stem)| Suggestion {
                    label: title.clone(),
                    detail: stem.clone(),
                    replacement: format!("[[{stem}]]"),
                    action: SlashAction::InsertText,
                })
                .collect();
            rank_matches(&trigger.query, items, 8)
        }
        TriggerKind::ImageEmbed => {
            let items = attachments
                .iter()
                .map(|name| Suggestion {
                    label: name.clone(),
                    detail: "image".to_string(),
                    replacement: format!("![[{name}]]"),
                    action: SlashAction::InsertText,
                })
                .collect();
            rank_matches(&trigger.query, items, 8)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_all_four_trigger_kinds() {
        assert_eq!(detect_trigger("/ta", 3).unwrap().kind, TriggerKind::Slash);
        assert_eq!(detect_trigger("hello #ru", 9).unwrap().kind, TriggerKind::Tag);
        assert_eq!(detect_trigger("see [[ch", 8).unwrap().query, "ch");
        assert_eq!(detect_trigger("![[shot", 7).unwrap().kind, TriggerKind::ImageEmbed);
        assert!(detect_trigger("https://example.com/path", 24).is_none());
        assert!(detect_trigger("done [[note]] ", 14).is_none());
    }
}

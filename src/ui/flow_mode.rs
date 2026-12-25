//! Offline Flow / Chat Mode: bottom chat-style input bar, deterministic Markdown auto-organizer,
//! non-blocking thinking/organizing pulse, and side motivational quote / micro-nudge cues.
//! Keeps zero file pollution — visual feedback never enters the note buffer or `.md` files.

use crate::core::config::FlowFeedbackStyle;
use crate::ui::d2d::{D2d, TextAlign};
use crate::ui::state::{AppState, HitAction, InputFocus, Rect};
use std::time::Instant;

const QUOTES: &[&str] = &[
    "Say it plainly first; polish later.",
    "One honest line beats a blank page.",
    "Write how you think, not how you perform.",
    "Keep momentum — structure follows thought.",
    "Small notes stack into real chapters.",
    "Capture the moment while it is clear.",
    "Done thoughts matter more than perfect ones.",
    "Let the next sentence be simple.",
    "Stay with the thread.",
    "Clarity comes after writing, not before.",
];

const NUDGES: &[&str] = &[
    "Keep going…",
    "Next thought…",
    "Added cleanly.",
    "Noted.",
    "Continue…",
    "Go on…",
    "Captured.",
    "What happened next?",
    "Stay in flow…",
    "Ready for the next line.",
];

pub struct FlowState {
    pub active: bool,
    pub draft: String,
    pub input_rect: Rect,
    pub thinking_started: Option<Instant>,
    pub pending_entry: Option<String>,
    pub quote_text: &'static str,
    pub quote_started: Option<Instant>,
    pub quote_idx: usize,
    pub scroll_to_end: bool,
}

impl Default for FlowState {
    fn default() -> Self {
        Self {
            active: false,
            draft: String::new(),
            input_rect: Rect::new(-200.0, -200.0, 0.0, 0.0),
            thinking_started: None,
            pending_entry: None,
            quote_text: "",
            quote_started: None,
            quote_idx: 0,
            scroll_to_end: false,
        }
    }
}

impl FlowState {
    pub fn is_animating(&self, speed_ms: u32, fade_ms: u32) -> bool {
        let t_active = self
            .thinking_started
            .map(|t0| t0.elapsed().as_millis() < speed_ms as u128 + 120)
            .unwrap_or(false);
        let q_active = self
            .quote_started
            .map(|t0| t0.elapsed().as_millis() < fade_ms as u128 + 120)
            .unwrap_or(false);
        t_active || q_active
    }

    pub fn is_thinking(&self, speed_ms: u32) -> bool {
        self.thinking_started
            .map(|t0| t0.elapsed().as_millis() < speed_ms as u128)
            .unwrap_or(false)
    }

    pub fn start_feedback(&mut self, style: FlowFeedbackStyle) {
        let now = Instant::now();
        self.thinking_started = Some(now);
        match style {
            FlowFeedbackStyle::Pulse => {
                self.quote_text = "";
                self.quote_started = None;
            }
            FlowFeedbackStyle::Quotes | FlowFeedbackStyle::Nudges => {
                // Debounce quote swaps during rapid Enter bursts (>= 1.8s) to prevent flicker/overlap.
                let allow_rotate = self
                    .quote_started
                    .map(|q0| q0.elapsed().as_millis() >= 1800)
                    .unwrap_or(true);
                if allow_rotate {
                    let pool = if style == FlowFeedbackStyle::Quotes { QUOTES } else { NUDGES };
                    self.quote_text = pool[self.quote_idx % pool.len()];
                    self.quote_idx = self.quote_idx.wrapping_add(1);
                }
                self.quote_started = Some(now);
            }
        }
    }

    pub fn clear_runtime(&mut self) {
        self.thinking_started = None;
        self.pending_entry = None;
        self.quote_text = "";
        self.quote_started = None;
    }
}

fn capitalize_first(line: &str) -> String {
    let mut chars = line.chars();
    match chars.next() {
        Some(c) if c.is_ascii_lowercase() => {
            let mut s = c.to_ascii_uppercase().to_string();
            s.push_str(chars.as_str());
            s
        }
        _ => line.to_string(),
    }
}

fn is_markdown_prefixed(line: &str) -> bool {
    line.starts_with('#')
        || line.starts_with("- ")
        || line.starts_with("* ")
        || line.starts_with("> ")
        || line.starts_with("```")
        || line.starts_with("[[")
        || line.starts_with("![[")
        || line == "---"
        || line.chars().take_while(|c| c.is_ascii_digit()).count() > 0
            && line.trim_start_matches(|c: char| c.is_ascii_digit()).starts_with(". ")
}

/// Deterministic offline Markdown organizer: preserves user wording verbatim while cleaning
/// whitespace, structuring task/Q&A prefixes, and capitalizing plain English sentence starts.
/// Intentionally avoids guessing commas or rewriting grammar without a language model.
pub fn auto_organize_entry(raw: &str) -> String {
    let mut out_lines = Vec::new();
    let mut in_code = false;
    for raw_line in raw.replace("\r\n", "\n").replace('\r', "\n").lines() {
        let trimmed = raw_line.trim();
        if trimmed.starts_with("```") {
            in_code = !in_code;
            out_lines.push(trimmed.to_string());
            continue;
        }
        if in_code {
            out_lines.push(raw_line.to_string());
            continue;
        }
        if trimmed.is_empty() {
            if out_lines.last().map(|l: &String| !l.is_empty()).unwrap_or(false) {
                out_lines.push(String::new());
            }
            continue;
        }
        let low = trimmed.to_ascii_lowercase();
        if let Some(rest) = low
            .strip_prefix("todo:")
            .or_else(|| low.strip_prefix("task:"))
            .or_else(|| low.strip_prefix("[] "))
        {
            let offset = trimmed.len() - rest.len();
            let body = trimmed[offset..].trim();
            if !body.is_empty() {
                out_lines.push(format!("- [ ] {}", capitalize_first(body)));
                continue;
            }
        }
        if let Some(rest) = low.strip_prefix("note:") {
            let offset = trimmed.len() - rest.len();
            let body = trimmed[offset..].trim();
            if !body.is_empty() {
                out_lines.push(format!("> [!NOTE] Note\n> {}", capitalize_first(body)));
                continue;
            }
        }
        if let Some(rest) = low.strip_prefix("q:") {
            let offset = trimmed.len() - rest.len();
            let body = trimmed[offset..].trim();
            if !body.is_empty() {
                out_lines.push(format!("**Q:** {}", capitalize_first(body)));
                continue;
            }
        }
        if let Some(rest) = low.strip_prefix("a:") {
            let offset = trimmed.len() - rest.len();
            let body = trimmed[offset..].trim();
            if !body.is_empty() {
                out_lines.push(format!("**A:** {}", capitalize_first(body)));
                continue;
            }
        }
        let collapsed = trimmed.split_whitespace().collect::<Vec<_>>().join(" ");
        if is_markdown_prefixed(&collapsed) {
            out_lines.push(collapsed);
        } else {
            out_lines.push(capitalize_first(&collapsed));
        }
    }
    while out_lines.last().map(|l| l.is_empty()).unwrap_or(false) {
        out_lines.pop();
    }
    out_lines.join("\n")
}

/// Computes the separator when appending an organized entry to existing note Markdown.
pub fn join_separator(existing: &str, entry: &str) -> &'static str {
    let ex = existing.trim_end();
    if ex.is_empty() {
        return "";
    }
    let last_line = ex.lines().next_back().unwrap_or("");
    let entry_is_list = entry.starts_with("- ") || entry.starts_with("* ");
    let last_is_list = last_line.starts_with("- ") || last_line.starts_with("* ");
    if entry_is_list && last_is_list {
        "\n"
    } else {
        "\n\n"
    }
}

pub fn chat_bar_height(draft: &str) -> f32 {
    let lines = draft.lines().count().max(1)
        + usize::from(draft.ends_with('\n'));
    let clamped = lines.clamp(1, 3) as f32;
    48.0 + (clamped - 1.0) * 18.0
}

pub fn draw_chat_overlay(d2d: &mut D2d, st: &mut AppState, area: Rect, bar_h: f32) {
    let t = st.theme.clone();
    let pad_x = if st.focus_mode { ((area.w - 680.0) * 0.5).max(26.0) } else { 26.0 };
    let bar_w = (area.w - pad_x * 2.0).max(220.0);
    let bar_x = area.x + pad_x;
    let bar_y = area.y + area.h - bar_h - 10.0;

    // 1. Optional side quote / micro-nudge cue (non-intrusive right zone above input bar, never saved!)
    let fade_ms = st.cfg.flow_fade_ms.max(1200) as f32;
    if let Some(q0) = st.flow.quote_started {
        let el_ms = q0.elapsed().as_secs_f32() * 1000.0;
        if el_ms < fade_ms && !st.flow.quote_text.is_empty() {
            let alpha = if el_ms < 220.0 {
                el_ms / 220.0
            } else if el_ms > fade_ms - 650.0 {
                ((fade_ms - el_ms) / 650.0).clamp(0.0, 1.0)
            } else {
                1.0
            };
            let qt = st.flow.quote_text;
            let qw = (qt.chars().count() as f32 * 6.4 + 26.0).clamp(110.0, (bar_w * 0.65).max(120.0));
            let qx = bar_x + bar_w - qw;
            let qy = bar_y - 30.0;
            d2d.fill_rounded(qx, qy, qw, 24.0, 2.0, t.side_bg.with_alpha(0.90 * alpha));
            d2d.stroke_rounded(qx, qy, qw, 24.0, 2.0, t.divider.with_alpha(alpha), 1.0);
            d2d.draw_ui_text(qt, qx + 10.0, qy, qw - 20.0, 24.0, 10.8, t.text_muted.with_alpha(alpha), false, TextAlign::Center, true);
        }
    }

    // 2. Subtle organizing / thinking pulse indicator (3 smooth pulsing dots, left side above input bar)
    let speed_ms = st.cfg.flow_speed_ms.max(300) as f32;
    if let Some(t0) = st.flow.thinking_started {
        let el_ms = t0.elapsed().as_secs_f32() * 1000.0;
        if el_ms < speed_ms + 80.0 {
            let fade = if el_ms > speed_ms {
                ((speed_ms + 80.0 - el_ms) / 80.0).clamp(0.0, 1.0)
            } else {
                1.0
            };
            let py = bar_y - 26.0;
            let phase = el_ms / 160.0;
            for i in 0..3 {
                let s = ((phase - i as f32 * 0.7).sin() * 0.5 + 0.5).clamp(0.25, 1.0);
                let cx = bar_x + 8.0 + i as f32 * 9.0;
                d2d.fill_circle(cx, py + 10.0, 2.4, t.title_text.with_alpha(s * fade));
            }
            d2d.draw_ui_text(
                "Thinking…",
                bar_x + 34.0,
                py,
                110.0,
                20.0,
                10.5,
                t.text_dim.with_alpha(fade),
                false,
                TextAlign::Left,
                true,
            );
        }
    }

    // 3. Compact bottom Chat / Flow input container
    let box_r = Rect::new(bar_x, bar_y, bar_w, bar_h);
    let focused = st.input_focus == InputFocus::FlowChat;
    d2d.fill_rounded(box_r.x, box_r.y, box_r.w, box_r.h, 2.0, t.control_bg);
    d2d.stroke_rounded(box_r.x, box_r.y, box_r.w, box_r.h, 2.0, if focused { t.border_focus } else { t.divider }, 1.0);
    st.flow.input_rect = box_r;

    // Quick template/format chips inside left side of top bar row
    let chips: &[(&str, f32, HitAction, &str)] = &[
        ("•", 20.0, HitAction::FlowInsertPrefix("- "), "Bullet"),
        ("☐", 20.0, HitAction::FlowInsertPrefix("- [ ] "), "Task"),
        (">", 20.0, HitAction::FlowInsertPrefix("> "), "Quote"),
        ("Date", 34.0, HitAction::FlowInsertDate, "Insert timestamp"),
    ];
    let mut chip_x = box_r.x + 8.0;
    let chip_y = box_r.y + 6.0;
    for (lbl, cw, act, tip) in chips {
        let cr = Rect::new(chip_x, chip_y, *cw, 18.0);
        let hov = st.is_hovered(cr);
        if hov {
            d2d.fill_rounded(cr.x, cr.y, cr.w, cr.h, 2.0, t.control_active);
        }
        d2d.draw_ui_text(lbl, cr.x, cr.y, cr.w, cr.h, 9.8, if hov { t.text_bright } else { t.text_dim }, false, TextAlign::Center, true);
        st.push_hit(cr, act.clone());
        st.push_tip(cr, tip);
        chip_x += *cw + 2.0;
    }
    d2d.draw_ui_text(
        "Enter to add  ·  Shift+Enter newline",
        chip_x + 8.0,
        chip_y,
        (box_r.w - (chip_x - box_r.x) - 82.0).max(80.0),
        18.0,
        9.4,
        t.text_dim.with_alpha(0.70),
        false,
        TextAlign::Right,
        true,
    );

    // Send button on right side
    let send_r = Rect::new(box_r.x + box_r.w - 58.0, box_r.y + box_r.h - 27.0, 50.0, 21.0);
    let can_send = !st.flow.draft.trim().is_empty();
    let shov = st.is_hovered(send_r);
    d2d.fill_rounded(
        send_r.x,
        send_r.y,
        send_r.w,
        send_r.h,
        2.0,
        if can_send && shov { t.control_active } else if can_send { t.title_text.with_alpha(0.18) } else { t.control_bg },
    );
    d2d.stroke_rounded(send_r.x, send_r.y, send_r.w, send_r.h, 2.0, if can_send { t.border_focus } else { t.divider }, 1.0);
    d2d.draw_ui_text("Send", send_r.x, send_r.y, send_r.w, send_r.h, 10.2, if can_send { t.text_bright } else { t.text_dim }, can_send, TextAlign::Center, true);
    st.push_hit(send_r, HitAction::FlowSubmit);

    // Draft text area
    let tx = box_r.x + 12.0;
    let ty = box_r.y + 25.0;
    let tw = (box_r.w - 82.0).max(80.0);
    let th = (box_r.h - 29.0).max(18.0);
    let show = if st.flow.draft.is_empty() {
        "Write a thought and press Enter…"
    } else {
        st.flow.draft.as_str()
    };
    let scol = if st.flow.draft.is_empty() { t.text_dim } else { t.text_bright };
    let caret_on = focused && (st.caret_blink_at.elapsed().as_millis() / 530) % 2 == 0;
    let disp = if caret_on && !st.flow.draft.is_empty() {
        format!("{show}|")
    } else {
        show.to_string()
    };
    d2d.draw_text(&disp, tx, ty, tw, th, 12.0, scol, false, TextAlign::Left, false);
    if caret_on && st.flow.draft.is_empty() {
        d2d.fill_rect(tx, ty + 2.0, 1.4, 15.0, t.title_text);
    }
    st.push_hit(Rect::new(box_r.x, ty - 2.0, box_r.w - 62.0, th + 6.0), HitAction::FocusFlowInput);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_organizes_prose_tasks_and_preserves_markdown() {
        assert_eq!(auto_organize_entry("  hello   world "), "Hello world");
        assert_eq!(auto_organize_entry("todo: fix vault sync"), "- [ ] Fix vault sync");
        assert_eq!(auto_organize_entry("[] call mom"), "- [ ] Call mom");
        assert_eq!(auto_organize_entry("# heading stays"), "# heading stays");
        assert_eq!(auto_organize_entry("[[Note One]] #idea"), "[[Note One]] #idea");
        assert_eq!(auto_organize_entry("> [!NOTE] keep callout"), "> [!NOTE] keep callout");
    }

    #[test]
    fn joins_list_entries_tightly_and_prose_with_blank_line() {
        assert_eq!(join_separator("", "Hello"), "");
        assert_eq!(join_separator("- first", "- second"), "\n");
        assert_eq!(join_separator("First paragraph.", "Second paragraph."), "\n\n");
    }
}

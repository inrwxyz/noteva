//! Pure single-border offline Chat composer, shared Thinking status pill,
//! right-side `AI` panel tab (one-click Organize / Summarize / Translate),
//! and clean divider-free result preview layer for Local AI.

use crate::integrations::local_llm::{
    AiAction, AiThinkLevel, LlmServerStatus, LocalLlmWorker, TRANSLATE_TARGET_LANGS,
};
use crate::ui::d2d::{D2d, TextAlign, TextStyle};
use crate::ui::state::{AppState, HitAction, InputFocus, Rect, SettingsTab};
use crate::ui::theme::Rgba;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiPopup {
    None,
    TargetLang,
    Model,
}

pub struct AiState {
    pub worker: LocalLlmWorker,
    pub status: LlmServerStatus,
    pub result_open: bool,
    pub running: bool,
    pub action: AiAction,
    pub target_lang: String,
    pub prompt: String,
    pub popup: AiPopup,
    pub popup_anchor: Rect,
    pub popup_rect: Rect,
    pub started_at: Option<Instant>,
    pub stage_phase: f32,
    pub result_text: String,
    pub thinking_text: String,
    pub show_trace: bool,
    pub compare_mode: bool,
    pub result_scroll: f32,
    pub result_max_scroll: f32,
    pub error_msg: String,
    pub cancel_flag: Option<Arc<AtomicBool>>,
    pub last_meta: String,
    pub auto_probed: bool,
    pub ollama_found: bool,
    pub starting_server: bool,
    pub installing_ollama: bool,
    pub pulling: bool,
    pub pull_pct: Option<f32>,
    pub pull_status: String,
    pub auto_started: bool,
}

impl AiState {
    pub fn new() -> Self {
        Self {
            worker: LocalLlmWorker::start(),
            status: LlmServerStatus::Unknown,
            result_open: false,
            running: false,
            action: AiAction::Organize,
            target_lang: "Spanish".to_string(),
            prompt: String::new(),
            popup: AiPopup::None,
            popup_anchor: Rect::new(-200.0, -200.0, 0.0, 0.0),
            popup_rect: Rect::new(-200.0, -200.0, 0.0, 0.0),
            started_at: None,
            stage_phase: 0.0,
            result_text: String::new(),
            thinking_text: String::new(),
            show_trace: false,
            compare_mode: false,
            result_scroll: 0.0,
            result_max_scroll: 0.0,
            error_msg: String::new(),
            cancel_flag: None,
            last_meta: String::new(),
            auto_probed: false,
            ollama_found: crate::integrations::local_llm::find_ollama_exe().is_some(),
            starting_server: false,
            installing_ollama: false,
            pulling: false,
            pull_pct: None,
            pull_status: String::new(),
            auto_started: false,
        }
    }

    pub fn is_online(&self) -> bool {
        matches!(self.status, LlmServerStatus::Online(ref m) if !m.is_empty())
    }

    pub fn models(&self) -> &[String] {
        match self.status {
            LlmServerStatus::Online(ref m) => m.as_slice(),
            _ => &[],
        }
    }

    pub fn clear_result(&mut self) {
        self.result_open = false;
        self.result_text.clear();
        self.thinking_text.clear();
        self.error_msg.clear();
        self.show_trace = false;
        self.compare_mode = false;
        self.result_scroll = 0.0;
        self.result_max_scroll = 0.0;
        self.started_at = None;
    }

    pub fn close_popup(&mut self) {
        self.popup = AiPopup::None;
        self.popup_rect = Rect::new(-200.0, -200.0, 0.0, 0.0);
    }
}

impl Default for AiState {
    fn default() -> Self {
        Self::new()
    }
}

pub fn chat_composer_height() -> f32 {
    44.0
}

pub fn draw_ai_spark_icon(d2d: &D2d, cx: f32, cy: f32, r: f32, col: Rgba) {
    let inner = r * 0.34;
    d2d.draw_line(cx, cy - r, cx + inner, cy - inner, col, 1.3);
    d2d.draw_line(cx + inner, cy - inner, cx + r, cy, col, 1.3);
    d2d.draw_line(cx + r, cy, cx + inner, cy + inner, col, 1.3);
    d2d.draw_line(cx + inner, cy + inner, cx, cy + r, col, 1.3);
    d2d.draw_line(cx, cy + r, cx - inner, cy + inner, col, 1.3);
    d2d.draw_line(cx - inner, cy + inner, cx - r, cy, col, 1.3);
    d2d.draw_line(cx - r, cy, cx - inner, cy - inner, col, 1.3);
    d2d.draw_line(cx - inner, cy - inner, cx, cy - r, col, 1.3);
    d2d.fill_circle(cx, cy, (r * 0.19).max(0.9), col);
}

fn draw_enter_arrow(d2d: &D2d, cx: f32, cy: f32, col: Rgba) {
    d2d.draw_line(cx, cy + 5.0, cx, cy - 4.5, col, 1.8);
    d2d.draw_line(cx - 4.0, cy - 0.8, cx, cy - 4.8, col, 1.8);
    d2d.draw_line(cx + 4.0, cy - 0.8, cx, cy - 4.8, col, 1.8);
}

fn draw_down_chevron(d2d: &D2d, cx: f32, cy: f32, col: Rgba) {
    d2d.draw_line(cx - 3.0, cy - 1.5, cx, cy + 1.5, col, 1.2);
    d2d.draw_line(cx, cy + 1.5, cx + 3.0, cy - 1.5, col, 1.2);
}

fn draw_replace_icon(d2d: &D2d, cx: f32, cy: f32, col: Rgba) {
    d2d.draw_line(cx - 4.0, cy + 0.2, cx - 1.2, cy + 3.2, col, 1.5);
    d2d.draw_line(cx - 1.2, cy + 3.2, cx + 4.2, cy - 3.0, col, 1.5);
}

fn draw_compare_icon(d2d: &D2d, cx: f32, cy: f32, col: Rgba) {
    d2d.stroke_rounded(Rect::new(cx - 5.0, cy - 4.0, 10.0, 8.0), 1.5, col, 1.2);
    d2d.draw_line(cx, cy - 3.8, cx, cy + 3.8, col, 1.2);
}

fn draw_copy_icon(d2d: &D2d, cx: f32, cy: f32, col: Rgba) {
    d2d.stroke_rounded(Rect::new(cx - 4.2, cy - 4.2, 6.2, 6.2), 1.2, col, 1.15);
    d2d.stroke_rounded(Rect::new(cx - 1.8, cy - 1.8, 6.2, 6.2), 1.2, col, 1.15);
}

fn draw_discard_icon(d2d: &D2d, cx: f32, cy: f32, col: Rgba) {
    d2d.draw_line(cx - 3.4, cy - 3.4, cx + 3.4, cy + 3.4, col, 1.3);
    d2d.draw_line(cx + 3.4, cy - 3.4, cx - 3.4, cy + 3.4, col, 1.3);
}

fn draw_icon_btn(
    d2d: &mut D2d,
    st: &mut AppState,
    r: Rect,
    lbl: &str,
    colors: (Rgba, Rgba, Rgba),
    bold: bool,
    icon_kind: u8,
) {
    let (bg, border, fg) = colors;
    d2d.fill_rounded(r.x, r.y, r.w, r.h, 7.0, bg);
    if border.a > 0.01 {
        d2d.stroke_rounded(r, 7.0, border, 1.0);
    }
    let icx = r.x + 14.0;
    let icy = r.y + r.h * 0.5;
    match icon_kind {
        0 => draw_replace_icon(d2d, icx, icy, fg),
        1 => draw_compare_icon(d2d, icx, icy, fg),
        2 => draw_copy_icon(d2d, icx, icy, fg),
        _ => draw_discard_icon(d2d, icx, icy, fg),
    }
    d2d.draw_ui_text(
        lbl,
        Rect::new(r.x + 22.0, r.y, (r.w - 26.0).max(16.0), r.h),
        10.0,
        fg,
        TextStyle::new(bold, TextAlign::Center, true),
    );
    let _ = st;
}

/// Shared calm Thinking pill anchored right above the Chat composer slot.
/// Displays for both offline Chat Mode organizing pauses and active Local AI runs.
pub fn draw_thinking_pill(d2d: &mut D2d, st: &AppState, x: f32, bottom_y: f32) {
    let t = &st.theme;
    let speed_ms = st.cfg.flow_speed_ms.max(300) as f32;

    let (show, label, fade, el_ms) = if st.ai.running {
        let elapsed_s = st.ai.started_at.map(|s| s.elapsed().as_secs_f32()).unwrap_or(0.0);
        let el_ms = elapsed_s * 1000.0;
        let dots = match ((el_ms / 280.0) as usize) % 4 {
            0 => "",
            1 => ".",
            2 => "..",
            _ => "...",
        };
        let stage = if !st.ai.thinking_text.is_empty() && st.ai.result_text.is_empty() {
            format!("Thinking{dots}  {elapsed_s:.1}s")
        } else {
            let verb = match st.ai.action {
                AiAction::Organize => "Organizing",
                AiAction::Summarize => "Summarizing",
                AiAction::Translate => "Translating",
            };
            format!("{verb}{dots}  {elapsed_s:.1}s")
        };
        (true, stage, 1.0_f32, el_ms)
    } else if st.flow.active {
        if let Some(t0) = st.flow.thinking_started {
            let el_ms = t0.elapsed().as_secs_f32() * 1000.0;
            let total_ms = speed_ms + 320.0;
            if el_ms < total_ms {
                let fade = if el_ms < 140.0 {
                    (el_ms / 140.0).clamp(0.0, 1.0)
                } else if el_ms > speed_ms {
                    ((total_ms - el_ms) / 320.0).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                let dots = match ((el_ms / 240.0) as usize) % 4 {
                    0 => "",
                    1 => ".",
                    2 => "..",
                    _ => "...",
                };
                (true, format!("Thinking{dots}"), fade, el_ms)
            } else {
                (false, String::new(), 0.0, 0.0)
            }
        } else {
            (false, String::new(), 0.0, 0.0)
        }
    } else {
        (false, String::new(), 0.0, 0.0)
    };

    if !show {
        return;
    }

    let pill_w = (label.chars().count() as f32 * 6.4 + 40.0).clamp(112.0, 198.0);
    let pill_r = Rect::new(x, bottom_y - 24.0, pill_w, 24.0);
    let phase = el_ms / 150.0;
    d2d.fill_rounded(pill_r.x, pill_r.y, pill_r.w, pill_r.h, 12.0, t.side_bg.with_alpha(0.96 * fade));
    d2d.stroke_rounded(pill_r, 12.0, t.settings_accent.with_alpha(0.45 * fade), 1.0);
    let ocx = pill_r.x + 15.0;
    let ocy = pill_r.y + 12.0;
    let deg = (el_ms * 0.38) % 360.0;
    let pulse = 0.55 + 0.45 * (phase * 1.1).sin();
    d2d.stroke_circle(ocx, ocy, 6.2, t.settings_accent.with_alpha(0.22 * fade), 1.0);
    d2d.stroke_arc((ocx, ocy), 6.2, deg, 125.0, t.settings_accent.with_alpha(0.95 * fade), 1.6);
    d2d.fill_circle(ocx, ocy, 1.6 + pulse * 0.9, t.text_bright.with_alpha(0.90 * fade));
    d2d.draw_ui_text(
        &label,
        Rect::new(pill_r.x + 28.0, pill_r.y, pill_w - 36.0, 24.0),
        10.4,
        t.text_bright.with_alpha(0.92 * fade),
        TextStyle::new(true, TextAlign::Left, true),
    );
}

/// Renders the pure single-border rounded offline Chat Mode bar (zero double borders, zero AI chrome).
pub fn draw_chat_composer(d2d: &mut D2d, st: &mut AppState, area: Rect) {
    let t = st.theme.clone();
    let pad_x = if st.focus_mode { ((area.w - 740.0) * 0.5).max(24.0) } else { 24.0 };
    let cw = (area.w - pad_x * 2.0).max(220.0);
    let ch = chat_composer_height();
    let cx = area.x + pad_x;
    let cy = area.y + area.h - ch - 12.0;
    let bar_r = Rect::new(cx, cy, cw, ch);
    let focused = st.input_focus == InputFocus::FlowChat;

    // Shared Thinking pill floats cleanly above the single-border Chat bar.
    draw_thinking_pill(d2d, st, cx + 2.0, cy - 8.0);

    // Exactly ONE rounded border (no nested outer card + inner input box).
    d2d.fill_rounded(bar_r.x, bar_r.y, bar_r.w, bar_r.h, 12.0, t.code_bg());
    d2d.stroke_rounded(
        bar_r,
        12.0,
        if focused { t.border_focus.with_alpha(0.92) } else { t.divider },
        1.0,
    );
    st.flow.input_rect = bar_r;

    let btn_sz = 30.0;
    st.push_hit(Rect::new(bar_r.x, bar_r.y, bar_r.w - btn_sz - 12.0, bar_r.h), HitAction::FocusFlowInput);

    let draft = &st.flow.draft;
    let placeholder = "Write a thought — Enter appends offline instantly…";
    let caret = if focused && (st.caret_blink_at.elapsed().as_millis() / 530).is_multiple_of(2) {
        "|"
    } else {
        ""
    };
    let disp = if draft.is_empty() {
        format!("{caret}{placeholder}")
    } else {
        format!("{draft}{caret}")
    };
    d2d.draw_ui_text(
        &disp,
        Rect::new(bar_r.x + 14.0, bar_r.y, (bar_r.w - btn_sz - 30.0).max(40.0), bar_r.h),
        11.6,
        if draft.is_empty() { t.text_dim } else { t.text_bright },
        TextStyle::new(false, TextAlign::Left, true),
    );

    let send_r = Rect::new(bar_r.x + bar_r.w - btn_sz - 7.0, bar_r.y + (bar_r.h - btn_sz) * 0.5, btn_sz, btn_sz);
    d2d.fill_rounded(send_r.x, send_r.y, send_r.w, send_r.h, 8.0, t.settings_accent);
    draw_enter_arrow(d2d, send_r.x + btn_sz * 0.5, send_r.y + btn_sz * 0.5, t.main_bg);
    st.push_hit(send_r, HitAction::FlowSubmit);
    st.push_tip(send_r, "Append offline (Enter)");
}

/// Clean divider-free in-place AI result layer shown on the editor canvas once a run finishes (or errors).
/// While running, the original note stays visible and untouched while the shared Thinking pill runs.
pub fn draw_result_layer(d2d: &mut D2d, st: &mut AppState, body_r: Rect) {
    let t = st.theme.clone();
    let accent = t.settings_accent;
    let hdr_h = 22.0;

    if !st.ai.error_msg.is_empty() {
        d2d.draw_ui_text(
            &format!("Local AI error: {}", st.ai.error_msg),
            Rect::new(body_r.x, body_r.y, body_r.w, hdr_h),
            11.0,
            Rgba::rgb(232, 108, 108),
            TextStyle::new(true, TextAlign::Left, true),
        );
    } else {
        d2d.draw_ui_text(
            &st.ai.last_meta,
            Rect::new(body_r.x, body_r.y, body_r.w * 0.68, hdr_h),
            10.4,
            t.text_muted,
            TextStyle::new(false, TextAlign::Left, true),
        );
        d2d.draw_ui_text(
            "Original safe",
            Rect::new(body_r.x + body_r.w * 0.68, body_r.y, body_r.w * 0.32, hdr_h),
            10.2,
            t.inline_color("green"),
            TextStyle::new(false, TextAlign::Right, true),
        );
    }

    // Optional collapsible subtle thinking trace (strictly excluded from saved Markdown).
    let mut content_y = body_r.y + hdr_h + 8.0;
    if !st.ai.thinking_text.trim().is_empty() {
        let tr_r = Rect::new(body_r.x, content_y, body_r.w, 22.0);
        let arrow = if st.ai.show_trace { "▾" } else { "▸" };
        let preview_snip: String = st
            .ai
            .thinking_text
            .lines()
            .last()
            .unwrap_or("")
            .trim()
            .chars()
            .take(72)
            .collect();
        let lbl = if st.ai.show_trace {
            format!("{arrow} Thinking trace (excluded from note)")
        } else {
            format!("{arrow} Thinking: {preview_snip}")
        };
        d2d.fill_rounded(tr_r.x, tr_r.y, tr_r.w, tr_r.h, 6.0, t.control_bg.with_alpha(0.62));
        d2d.draw_ui_text(
            &lbl,
            Rect::new(tr_r.x + 10.0, tr_r.y, tr_r.w - 20.0, tr_r.h),
            10.0,
            t.text_dim,
            TextStyle::new(false, TextAlign::Left, true),
        );
        st.push_hit(tr_r, HitAction::AiToggleTrace);
        content_y += 28.0;
        if st.ai.show_trace {
            let tw_wide: Vec<u16> = st.ai.thinking_text.encode_utf16().collect();
            let measured_h = d2d
                .create_layout(&tw_wide, (body_r.w - 20.0).max(80.0), 400.0, 9.8, false, false)
                .map(|lo| {
                    let mut lm = windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_METRICS::default();
                    let _ = unsafe { lo.GetMetrics(&mut lm) };
                    (lm.height + 14.0).clamp(32.0, 96.0)
                })
                .unwrap_or(52.0);
            let tr_box = Rect::new(body_r.x, content_y, body_r.w, measured_h);
            d2d.fill_rounded(tr_box.x, tr_box.y, tr_box.w, tr_box.h, 6.0, t.code_bg());
            d2d.stroke_rounded(tr_box, 6.0, t.divider, 1.0);
            d2d.draw_ui_text(
                &st.ai.thinking_text,
                Rect::new(tr_box.x + 10.0, tr_box.y + 7.0, tr_box.w - 20.0, tr_box.h - 14.0),
                9.8,
                t.text_dim,
                TextStyle::new(false, TextAlign::Left, false),
            );
            content_y += measured_h + 8.0;
        }
    }

    // Only draw inline footer actions when the right side panel is hidden, avoiding duplicate controls.
    let show_inline_footer = !st.cfg.show_side_panel;
    let footer_h = if show_inline_footer { 36.0 } else { 0.0 };
    let text_h = (body_r.y + body_r.h - content_y - footer_h - 4.0).max(40.0);
    let font_sz = st.cfg.editor_font_size;

    if st.ai.compare_mode && !st.ai.result_text.trim().is_empty() {
        // Side-by-side Compare view: Original note (left) vs AI Result (right).
        let split_gap = 18.0;
        let col_w = ((body_r.w - split_gap) * 0.5).max(80.0);
        let left_x = body_r.x;
        let right_x = body_r.x + col_w + split_gap;
        let mid_x = body_r.x + col_w + split_gap * 0.5;
        let col_lbl_h = 18.0;
        d2d.draw_ui_text("Original", Rect::new(left_x, content_y, col_w, col_lbl_h), 9.8, t.text_dim, TextStyle::new(true, TextAlign::Left, true));
        d2d.draw_ui_text("AI Result", Rect::new(right_x, content_y, col_w, col_lbl_h), 9.8, accent, TextStyle::new(true, TextAlign::Left, true));
        d2d.draw_line(mid_x, content_y, mid_x, content_y + text_h, t.divider, 1.0);
        let body_y = content_y + col_lbl_h + 6.0;
        let body_h = (text_h - col_lbl_h - 6.0).max(32.0);
        let orig_wide: Vec<u16> = st.editor_text.encode_utf16().collect();
        let res_wide: Vec<u16> = st.ai.result_text.encode_utf16().collect();
        let mut max_lh = 0.0_f32;
        d2d.push_clip(body_r.x, body_y, body_r.w, body_h);
        if let Some(lo_l) = d2d.create_layout(&orig_wide, (col_w - 4.0).max(40.0), 20_000.0, (font_sz - 0.8).max(11.5), false, false) {
            let mut lm = windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_METRICS::default();
            let _ = unsafe { lo_l.GetMetrics(&mut lm) };
            max_lh = max_lh.max(lm.height);
            d2d.draw_layout(&lo_l, left_x, body_y - st.ai.result_scroll, t.text_muted);
        }
        if let Some(lo_r) = d2d.create_layout(&res_wide, (col_w - 4.0).max(40.0), 20_000.0, (font_sz - 0.8).max(11.5), false, false) {
            let mut lm = windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_METRICS::default();
            let _ = unsafe { lo_r.GetMetrics(&mut lm) };
            max_lh = max_lh.max(lm.height);
            d2d.draw_layout(&lo_r, right_x, body_y - st.ai.result_scroll, t.text_bright);
        }
        st.ai.result_max_scroll = (max_lh + 24.0 - body_h).max(0.0);
        st.ai.result_scroll = st.ai.result_scroll.clamp(0.0, st.ai.result_max_scroll);
        d2d.pop_clip();
    } else {
        let wide: Vec<u16> = st.ai.result_text.encode_utf16().collect();
        d2d.push_clip(body_r.x, content_y, body_r.w, text_h);
        if let Some(lo) = d2d.create_layout(&wide, (body_r.w - 6.0).max(80.0), 20_000.0, font_sz, false, false) {
            let mut lm = windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_METRICS::default();
            let _ = unsafe { lo.GetMetrics(&mut lm) };
            st.ai.result_max_scroll = (lm.height + 24.0 - text_h).max(0.0);
            st.ai.result_scroll = st.ai.result_scroll.clamp(0.0, st.ai.result_max_scroll);
            d2d.draw_layout(&lo, body_r.x, content_y - st.ai.result_scroll, t.text_bright);
        }
        d2d.pop_clip();
    }

    if show_inline_footer {
        let fy = body_r.y + body_r.h - footer_h + 6.0;
        let can_apply = !st.ai.result_text.trim().is_empty();
        let mut bx = body_r.x;
        if can_apply {
            let rep_r = Rect::new(bx, fy, 108.0, 26.0);
            draw_icon_btn(d2d, st, rep_r, "Replace", (accent, Rgba::from_rgba(0, 0, 0, 0), t.main_bg), true, 0);
            st.push_hit(rep_r, HitAction::AiApplyReplace);
            bx += rep_r.w + 6.0;

            let cmp_on = st.ai.compare_mode;
            let cmp_r = Rect::new(bx, fy, 92.0, 26.0);
            draw_icon_btn(
                d2d,
                st,
                cmp_r,
                "Compare",
                (if cmp_on { accent.with_alpha(0.18) } else { t.control_active }, if cmp_on { accent } else { t.border_focus }, if cmp_on { accent } else { t.text_bright }),
                cmp_on,
                1,
            );
            st.push_hit(cmp_r, HitAction::AiToggleCompare);
            bx += cmp_r.w + 6.0;

            let cpy_r = Rect::new(bx, fy, 74.0, 26.0);
            draw_icon_btn(d2d, st, cpy_r, "Copy", (t.control_bg, t.divider, t.text_muted), false, 2);
            st.push_hit(cpy_r, HitAction::AiCopyResult);
        }
        let dr = Rect::new(body_r.x + body_r.w - 82.0, fy, 82.0, 26.0);
        draw_icon_btn(d2d, st, dr, "Discard", (t.control_bg, t.divider, t.text_muted), false, 3);
        st.push_hit(dr, HitAction::AiDiscard);
    }
}

/// Option A right-side `AI` panel tab: one-click note actions (`Organize | Summary | Translate`),
/// `Fast` default speed toggle with honest CPU timing hint, optional note hint, and single `Stop`.
pub fn draw_side_ai_tab(d2d: &mut D2d, st: &mut AppState, area: Rect, pad: f32, cw: f32, start_y: f32) {
    let t = st.theme.clone();
    let accent = t.settings_accent;
    let mut y = start_y + 2.0;
    let online = st.ai.is_online();
    st.ai.popup_anchor = Rect::new(-200.0, -200.0, 0.0, 0.0);

    // 1. Compact connection status + refresh trigger
    let (dot_col, status_lbl) = if st.ai.installing_ollama {
        (accent, "Installing Ollama…".to_string())
    } else if st.ai.starting_server {
        (accent, "Starting Ollama…".to_string())
    } else if st.ai.pulling {
        let pct_txt = st.ai.pull_pct.map(|p| format!("{}%", (p * 100.0).round() as u32)).unwrap_or_else(|| "…".to_string());
        (accent, format!("Downloading… {pct_txt}"))
    } else {
        match &st.ai.status {
            LlmServerStatus::Online(mods) if !mods.is_empty() => (
                t.inline_color("green"),
                format!("Connected · {} model{}", mods.len(), if mods.len() == 1 { "" } else { "s" }),
            ),
            LlmServerStatus::Online(_) => (t.inline_color("amber"), "Online · no models".to_string()),
            LlmServerStatus::Checking => (accent, "Checking 127.0.0.1…".to_string()),
            _ if !st.ai.ollama_found => (t.text_dim, "Ollama not found".to_string()),
            _ => (t.text_dim, "Offline · 127.0.0.1".to_string()),
        }
    };
    d2d.fill_circle(area.x + pad + 4.0, y + 9.0, 3.2, dot_col);
    d2d.draw_ui_text(
        &status_lbl,
        Rect::new(area.x + pad + 13.0, y, cw - 58.0, 18.0),
        10.2,
        t.text_muted,
        TextStyle::new(false, TextAlign::Left, true),
    );
    let ref_r = Rect::new(area.x + area.w - pad - 44.0, y, 44.0, 18.0);
    d2d.fill_rounded(ref_r.x, ref_r.y, ref_r.w, ref_r.h, 4.0, if st.is_hovered(ref_r) { t.control_active } else { t.control_bg });
    d2d.draw_ui_text("Check", ref_r, 9.5, t.text_muted, TextStyle::new(false, TextAlign::Center, true));
    st.push_hit(ref_r, HitAction::ProbeLocalAi);
    y += 28.0;

    // 2. Action selector (Organize | Summary | Translate)
    d2d.draw_ui_text(
        "Action on current note",
        Rect::new(area.x + pad, y, cw, 16.0),
        10.0,
        t.text_dim,
        TextStyle::new(true, TextAlign::Left, true),
    );
    y += 20.0;
    let gap = 4.0;
    let aw = (cw - gap * 2.0) / 3.0;
    for (i, (act, lbl)) in [
        (AiAction::Organize, "Organize"),
        (AiAction::Summarize, "Summary"),
        (AiAction::Translate, "Translate"),
    ]
    .into_iter()
    .enumerate()
    {
        let ar = Rect::new(area.x + pad + i as f32 * (aw + gap), y, aw, 26.0);
        let active = st.ai.action == act;
        d2d.fill_rounded(ar.x, ar.y, ar.w, ar.h, 6.0, if active { accent.with_alpha(0.16) } else { t.control_bg });
        d2d.stroke_rounded(ar, 6.0, if active { accent } else { t.divider }, 1.0);
        d2d.draw_ui_text(
            lbl,
            ar,
            9.8,
            if active { t.text_bright } else { t.text_muted },
            TextStyle::new(active, TextAlign::Center, true),
        );
        st.push_hit(ar, HitAction::AiSetAction(act));
    }
    y += 34.0;

    // 3. Target language selector when Translate is active (strictly NO Bengali).
    if st.ai.action == AiAction::Translate {
        let lr = Rect::new(area.x + pad, y, cw, 26.0);
        let open = st.ai.popup == AiPopup::TargetLang;
        d2d.fill_rounded(lr.x, lr.y, lr.w, lr.h, 6.0, if open { t.control_active } else { t.control_bg });
        d2d.stroke_rounded(lr, 6.0, if open { accent } else { t.divider }, 1.0);
        d2d.draw_ui_text(
            &format!("Auto → {}", st.ai.target_lang),
            Rect::new(lr.x + 10.0, lr.y, lr.w - 28.0, lr.h),
            10.4,
            t.text_bright,
            TextStyle::new(false, TextAlign::Left, true),
        );
        draw_down_chevron(d2d, lr.x + lr.w - 12.0, lr.y + lr.h * 0.5, t.text_muted);
        st.push_hit(lr, HitAction::AiTogglePopup(AiPopup::TargetLang));
        if open {
            st.ai.popup_anchor = lr;
        }
        y += 34.0;
    }

    // 4. Model selector
    d2d.draw_ui_text(
        "Model",
        Rect::new(area.x + pad, y, 48.0, 16.0),
        10.0,
        t.text_dim,
        TextStyle::new(true, TextAlign::Left, true),
    );
    y += 19.0;
    let cur_model = if st.cfg.local_ai_model.trim().is_empty() {
        "No model detected"
    } else {
        st.cfg.local_ai_model.as_str()
    };
    let mr = Rect::new(area.x + pad, y, cw, 26.0);
    let m_open = st.ai.popup == AiPopup::Model;
    d2d.fill_rounded(mr.x, mr.y, mr.w, mr.h, 6.0, if m_open { t.control_active } else { t.control_bg });
    d2d.stroke_rounded(mr, 6.0, if m_open { accent } else { t.divider }, 1.0);
    d2d.draw_ui_text(
        cur_model,
        Rect::new(mr.x + 10.0, mr.y, mr.w - 28.0, mr.h),
        10.2,
        if st.cfg.local_ai_model.trim().is_empty() { t.text_dim } else { t.text_bright },
        TextStyle::new(false, TextAlign::Left, true),
    );
    draw_down_chevron(d2d, mr.x + mr.w - 12.0, mr.y + mr.h * 0.5, t.text_muted);
    st.push_hit(mr, HitAction::AiTogglePopup(AiPopup::Model));
    if m_open {
        st.ai.popup_anchor = mr;
    }
    y += 34.0;

    // 5. Speed / reasoning level (Fast default for crisp CPU speed)
    d2d.draw_ui_text(
        "Speed",
        Rect::new(area.x + pad, y, cw, 16.0),
        10.0,
        t.text_dim,
        TextStyle::new(true, TextAlign::Left, true),
    );
    y += 19.0;
    let th_box = Rect::new(area.x + pad, y, cw, 26.0);
    d2d.fill_rounded(th_box.x, th_box.y, th_box.w, th_box.h, 6.0, t.code_bg());
    d2d.stroke_rounded(th_box, 6.0, t.divider, 1.0);
    let seg_w = (cw - 4.0) / 3.0;
    for (i, lvl) in [AiThinkLevel::Fast, AiThinkLevel::Think, AiThinkLevel::Deep].into_iter().enumerate() {
        let sr = Rect::new(th_box.x + 2.0 + i as f32 * seg_w, th_box.y + 2.0, seg_w, 22.0);
        let active = st.cfg.local_ai_think == lvl;
        if active {
            d2d.fill_rounded(sr.x, sr.y, sr.w, sr.h, 5.0, t.control_active);
        }
        d2d.draw_ui_text(
            lvl.label(),
            sr,
            10.0,
            if active { t.text_bright } else { t.text_dim },
            TextStyle::new(active, TextAlign::Center, true),
        );
        st.push_hit(sr, HitAction::AiSetThink(lvl));
    }
    y += 30.0;
    let (hint_txt, hint_col) = match st.cfg.local_ai_think {
        AiThinkLevel::Fast => ("Default · ~5–15s on CPU", t.inline_color("green")),
        AiThinkLevel::Think => ("Reasoning · slower on CPU", t.inline_color("amber")),
        AiThinkLevel::Deep => ("Deep · may take 30–60s+ on CPU", t.inline_color("amber")),
    };
    d2d.draw_ui_text(
        hint_txt,
        Rect::new(area.x + pad, y, cw, 16.0),
        9.6,
        hint_col,
        TextStyle::new(false, TextAlign::Left, true),
    );
    y += 26.0;

    // 6. Optional brief note instruction (never a chatbot prompt!)
    d2d.draw_ui_text(
        "Optional hint",
        Rect::new(area.x + pad, y, cw, 16.0),
        10.0,
        t.text_dim,
        TextStyle::new(true, TextAlign::Left, true),
    );
    y += 19.0;
    let hr = Rect::new(area.x + pad, y, cw, 28.0);
    let h_focused = st.input_focus == InputFocus::AiPrompt;
    d2d.fill_rounded(hr.x, hr.y, hr.w, hr.h, 6.0, t.code_bg());
    d2d.stroke_rounded(hr, 6.0, if h_focused { t.border_focus } else { t.divider }, 1.0);
    let caret = if h_focused && (st.caret_blink_at.elapsed().as_millis() / 530).is_multiple_of(2) {
        "|"
    } else {
        ""
    };
    let h_disp = if st.ai.prompt.is_empty() {
        format!("{caret}e.g. concise bullet list…")
    } else {
        format!("{}{caret}", st.ai.prompt)
    };
    d2d.draw_ui_text(
        &h_disp,
        Rect::new(hr.x + 8.0, hr.y, hr.w - 16.0, hr.h),
        10.0,
        if st.ai.prompt.is_empty() { t.text_dim } else { t.text_bright },
        TextStyle::new(false, TextAlign::Left, true),
    );
    st.push_hit(hr, HitAction::FocusAiPrompt);

    // 7. Bottom sticky footer: ONE Stop button while running, 2x2 actions when done, primary Run when idle.
    let fy_bottom = area.y + area.h - 14.0;
    if st.ai.running {
        let elapsed_s = st.ai.started_at.map(|s| s.elapsed().as_secs_f32()).unwrap_or(0.0);
        let verb = match st.ai.action {
            AiAction::Organize => "Organizing…",
            AiAction::Summarize => "Summarizing…",
            AiAction::Translate => "Translating…",
        };
        let stop_r = Rect::new(area.x + pad, fy_bottom - 30.0, cw, 30.0);
        let sy = stop_r.y - 22.0;
        d2d.fill_circle(area.x + pad + 5.0, sy + 8.0, 3.2, accent);
        d2d.draw_ui_text(verb, Rect::new(area.x + pad + 14.0, sy, cw - 56.0, 16.0), 10.2, t.text_bright, TextStyle::new(true, TextAlign::Left, true));
        d2d.draw_ui_text(
            &format!("{elapsed_s:.1}s"),
            Rect::new(area.x + area.w - pad - 48.0, sy, 48.0, 16.0),
            10.0,
            t.text_dim,
            TextStyle::new(false, TextAlign::Right, true),
        );
        d2d.fill_rounded(stop_r.x, stop_r.y, stop_r.w, stop_r.h, 8.0, accent.with_alpha(0.16));
        d2d.stroke_rounded(stop_r, 8.0, accent, 1.0);
        d2d.draw_ui_text("■ Stop", stop_r, 10.8, accent, TextStyle::new(true, TextAlign::Center, true));
        st.push_hit(stop_r, HitAction::AiStop);
    } else if st.ai.result_open && !st.ai.result_text.trim().is_empty() {
        let hw = (cw - 6.0) * 0.5;
        let r2_y = fy_bottom - 26.0;
        let r1_y = r2_y - 34.0;
        let rep_r = Rect::new(area.x + pad, r1_y, hw, 28.0);
        draw_icon_btn(d2d, st, rep_r, "Replace", (accent, Rgba::from_rgba(0, 0, 0, 0), t.main_bg), true, 0);
        st.push_hit(rep_r, HitAction::AiApplyReplace);
        st.push_tip(rep_r, "Replace editor text (Ctrl+Z Undo-safe)");

        let cmp_on = st.ai.compare_mode;
        let cmp_r = Rect::new(area.x + pad + hw + 6.0, r1_y, hw, 28.0);
        draw_icon_btn(
            d2d,
            st,
            cmp_r,
            "Compare",
            (if cmp_on { accent.with_alpha(0.18) } else { t.control_active }, if cmp_on { accent } else { t.border_focus }, if cmp_on { accent } else { t.text_bright }),
            cmp_on,
            1,
        );
        st.push_hit(cmp_r, HitAction::AiToggleCompare);
        st.push_tip(cmp_r, "Compare original & AI result side-by-side");

        let cpy_r = Rect::new(area.x + pad, r2_y, hw, 26.0);
        draw_icon_btn(d2d, st, cpy_r, "Copy", (t.control_bg, t.divider, t.text_muted), false, 2);
        st.push_hit(cpy_r, HitAction::AiCopyResult);

        let dis_r = Rect::new(area.x + pad + hw + 6.0, r2_y, hw, 26.0);
        draw_icon_btn(d2d, st, dis_r, "Discard", (t.control_bg, t.divider, t.text_muted), false, 3);
        st.push_hit(dis_r, HitAction::AiDiscard);
    } else if st.ai.result_open && !st.ai.error_msg.is_empty() {
        let dis_r = Rect::new(area.x + pad, fy_bottom - 28.0, cw, 28.0);
        d2d.fill_rounded(dis_r.x, dis_r.y, dis_r.w, dis_r.h, 7.0, t.control_bg);
        d2d.stroke_rounded(dis_r, 7.0, t.divider, 1.0);
        d2d.draw_ui_text("Dismiss Error", dis_r, 10.4, t.text_muted, TextStyle::new(false, TextAlign::Center, true));
        st.push_hit(dis_r, HitAction::AiDiscard);
    } else if st.ai.pulling {
        let stop_r = Rect::new(area.x + pad, fy_bottom - 30.0, cw, 30.0);
        let pct = st.ai.pull_pct.unwrap_or(0.0).clamp(0.0, 1.0);
        let bar_y = stop_r.y - 12.0;
        d2d.fill_rounded(area.x + pad, bar_y, cw, 4.0, 2.0, t.control_bg);
        if pct > 0.01 {
            d2d.fill_rounded(area.x + pad, bar_y, cw * pct, 4.0, 2.0, accent);
        }
        let lbl = if st.ai.pull_status.is_empty() {
            "Downloading qwen3.5:2b…".to_string()
        } else {
            st.ai.pull_status.clone()
        };
        d2d.draw_ui_text(&lbl, Rect::new(area.x + pad, bar_y - 18.0, cw, 16.0), 9.6, t.text_muted, TextStyle::new(false, TextAlign::Left, true));
        d2d.fill_rounded(stop_r.x, stop_r.y, stop_r.w, stop_r.h, 8.0, accent.with_alpha(0.16));
        d2d.stroke_rounded(stop_r, 8.0, accent, 1.0);
        d2d.draw_ui_text("■ Cancel Download", stop_r, 10.4, accent, TextStyle::new(true, TextAlign::Center, true));
        st.push_hit(stop_r, HitAction::AiStop);
    } else if st.ai.installing_ollama {
        let run_r = Rect::new(area.x + pad, fy_bottom - 30.0, cw, 30.0);
        d2d.fill_rounded(run_r.x, run_r.y, run_r.w, run_r.h, 8.0, t.control_bg);
        d2d.stroke_rounded(run_r, 8.0, accent.with_alpha(0.6), 1.0);
        d2d.draw_ui_text("Installing via winget…", run_r, 10.4, t.text_bright, TextStyle::new(true, TextAlign::Center, true));
    } else if st.ai.starting_server {
        let run_r = Rect::new(area.x + pad, fy_bottom - 30.0, cw, 30.0);
        d2d.fill_rounded(run_r.x, run_r.y, run_r.w, run_r.h, 8.0, t.control_bg);
        d2d.stroke_rounded(run_r, 8.0, accent.with_alpha(0.6), 1.0);
        d2d.draw_ui_text("Starting Ollama…", run_r, 10.6, t.text_bright, TextStyle::new(true, TextAlign::Center, true));
    } else if matches!(st.ai.status, LlmServerStatus::Online(ref mods) if mods.is_empty()) {
        let dl_r = Rect::new(area.x + pad, fy_bottom - 30.0, cw, 30.0);
        let cp_r = Rect::new(area.x + pad, dl_r.y - 26.0, cw, 22.0);
        d2d.draw_ui_text("No model yet — 1-click starter:", Rect::new(area.x + pad, cp_r.y - 18.0, cw, 16.0), 9.6, t.text_dim, TextStyle::new(false, TextAlign::Left, true));
        d2d.fill_rounded(cp_r.x, cp_r.y, cp_r.w, cp_r.h, 6.0, t.control_bg);
        d2d.draw_ui_text("Copy: ollama pull qwen3.5:2b", cp_r, 9.6, t.text_muted, TextStyle::new(false, TextAlign::Center, true));
        st.push_hit(cp_r, HitAction::CopyPullCommand);
        d2d.fill_rounded(dl_r.x, dl_r.y, dl_r.w, dl_r.h, 8.0, accent);
        d2d.draw_ui_text("Install qwen3.5:2b (2.7 GB)", dl_r, 10.2, t.main_bg, TextStyle::new(true, TextAlign::Center, true));
        st.push_hit(dl_r, HitAction::PullStarterModel);
    } else if !online {
        let run_r = Rect::new(area.x + pad, fy_bottom - 30.0, cw, 30.0);
        let (lbl, act, tip) = if st.ai.ollama_found {
            ("Start Ollama", HitAction::StartOllamaServer, "Launch local Ollama server in background")
        } else {
            ("1-Click Setup (winget)", HitAction::InstallOllamaOneClick, "Install Ollama silently via winget and start it")
        };
        d2d.fill_rounded(run_r.x, run_r.y, run_r.w, run_r.h, 8.0, accent);
        d2d.draw_ui_text(lbl, run_r, 10.4, t.main_bg, TextStyle::new(true, TextAlign::Center, true));
        st.push_hit(run_r, act);
        st.push_tip(run_r, tip);
        let sub_r = Rect::new(area.x + pad, run_r.y - 24.0, cw, 18.0);
        if st.ai.ollama_found {
            d2d.draw_ui_text("Open Local AI Settings", sub_r, 9.6, t.text_dim, TextStyle::new(false, TextAlign::Center, true));
            st.push_hit(sub_r, HitAction::OpenSettingsTab(SettingsTab::LocalAi));
        } else {
            d2d.draw_ui_text("Manual download (ollama.com)", sub_r, 9.6, t.text_dim, TextStyle::new(false, TextAlign::Center, true));
            st.push_hit(sub_r, HitAction::OpenOllamaDownload);
        }
    } else {
        let run_r = Rect::new(area.x + pad, fy_bottom - 30.0, cw, 30.0);
        let can_run = st.active_note.is_some();
        let lbl = match st.ai.action {
            AiAction::Organize => "Organize Note",
            AiAction::Summarize => "Summarize Note",
            AiAction::Translate => "Translate Note",
        };
        d2d.fill_rounded(run_r.x, run_r.y, run_r.w, run_r.h, 8.0, if can_run { accent } else { t.control_bg });
        if !can_run {
            d2d.stroke_rounded(run_r, 8.0, t.divider, 1.0);
        }
        d2d.draw_ui_text(
            lbl,
            run_r,
            10.8,
            if can_run { t.main_bg } else { t.text_dim },
            TextStyle::new(can_run, TextAlign::Center, true),
        );
        if can_run {
            st.push_hit(run_r, HitAction::AiSubmit);
        }
    }

    // 8. Solid dark popover list drawn last over the side panel (never clips off-screen or bleeds white).
    if st.ai.popup != AiPopup::None {
        draw_side_popup(d2d, st, area);
    } else {
        st.ai.popup_rect = Rect::new(-200.0, -200.0, 0.0, 0.0);
    }
}

fn draw_side_popup(d2d: &mut D2d, st: &mut AppState, area: Rect) {
    let t = st.theme.clone();
    let anchor = st.ai.popup_anchor;
    let items: Vec<(String, bool, HitAction)> = match st.ai.popup {
        AiPopup::TargetLang => TRANSLATE_TARGET_LANGS
            .iter()
            .map(|l| ((*l).to_string(), st.ai.target_lang == *l, HitAction::AiSetTargetLang((*l).to_string())))
            .collect(),
        AiPopup::Model => {
            let mods = st.ai.models();
            if mods.is_empty() {
                vec![("No models found".into(), false, HitAction::AiClosePopup)]
            } else {
                mods.iter()
                    .map(|m| (m.clone(), st.cfg.local_ai_model == *m, HitAction::AiSelectModel(m.clone())))
                    .collect()
            }
        }
        AiPopup::None => return,
    };
    let row_h = 22.0;
    let mw = anchor.w.max(160.0);
    let mh = items.len() as f32 * row_h + 10.0;
    let mx = anchor.x.clamp(area.x + 8.0, (area.x + area.w - mw - 8.0).max(area.x + 8.0));
    let below_space = (area.y + area.h) - (anchor.y + anchor.h) - 10.0;
    let my = if below_space >= mh {
        anchor.y + anchor.h + 4.0
    } else {
        (anchor.y - mh - 4.0).max(area.y + 8.0)
    };
    let pr = Rect::new(mx, my, mw, mh);
    st.ai.popup_rect = pr;

    d2d.fill_rounded(pr.x, pr.y, pr.w, pr.h, 8.0, t.top_bg);
    d2d.stroke_rounded(pr, 8.0, t.border_focus, 1.0);
    for (i, (lbl, active, act)) in items.into_iter().enumerate() {
        let rr = Rect::new(pr.x + 4.0, pr.y + 5.0 + i as f32 * row_h, pr.w - 8.0, row_h);
        if active || st.is_hovered(rr) {
            d2d.fill_rounded(rr.x, rr.y, rr.w, rr.h, 5.0, t.control_active);
        }
        d2d.draw_ui_text(
            &lbl,
            Rect::new(rr.x + 8.0, rr.y, rr.w - 16.0, rr.h),
            10.2,
            if active { t.settings_accent } else { t.text_bright },
            TextStyle::new(active, TextAlign::Left, true),
        );
        st.push_hit(rr, act);
    }
}

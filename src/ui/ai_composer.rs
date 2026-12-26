//! Unified rounded floating bottom composer (shared by Chat Mode and Local AI Mode),
//! upward-opening dark Matte Metal popovers, and full-canvas in-place AI result layer.

use crate::integrations::local_llm::{
    AiAction, AiThinkLevel, LlmServerStatus, LocalLlmWorker, TRANSLATE_TARGET_LANGS,
};
use crate::ui::d2d::{D2d, TextAlign};
use crate::ui::state::{AppState, HitAction, InputFocus, Rect};
use crate::ui::theme::Rgba;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiPopup {
    None,
    Action,
    TargetLang,
    Model,
}

pub struct AiState {
    pub worker: LocalLlmWorker,
    pub status: LlmServerStatus,
    pub active: bool,
    pub result_open: bool,
    pub running: bool,
    pub action: AiAction,
    pub target_lang: String,
    pub prompt: String,
    pub prompt_rect: Rect,
    pub popup: AiPopup,
    pub popup_anchor: Rect,
    pub popup_rect: Rect,
    pub started_at: Option<Instant>,
    pub stage_phase: f32,
    pub result_text: String,
    pub thinking_text: String,
    pub show_trace: bool,
    pub result_scroll: f32,
    pub result_max_scroll: f32,
    pub error_msg: String,
    pub cancel_flag: Option<Arc<AtomicBool>>,
    pub last_meta: String,
    pub auto_probed: bool,
}

impl AiState {
    pub fn new() -> Self {
        Self {
            worker: LocalLlmWorker::start(),
            status: LlmServerStatus::Unknown,
            active: false,
            result_open: false,
            running: false,
            action: AiAction::Organize,
            target_lang: "Spanish".to_string(),
            prompt: String::new(),
            prompt_rect: Rect::new(-200.0, -200.0, 0.0, 0.0),
            popup: AiPopup::None,
            popup_anchor: Rect::new(-200.0, -200.0, 0.0, 0.0),
            popup_rect: Rect::new(-200.0, -200.0, 0.0, 0.0),
            started_at: None,
            stage_phase: 0.0,
            result_text: String::new(),
            thinking_text: String::new(),
            show_trace: false,
            result_scroll: 0.0,
            result_max_scroll: 0.0,
            error_msg: String::new(),
            cancel_flag: None,
            last_meta: String::new(),
            auto_probed: false,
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

pub fn composer_height(ai_mode: bool) -> f32 {
    if ai_mode {
        92.0
    } else {
        54.0
    }
}

pub fn draw_ai_spark_icon(d2d: &D2d, cx: f32, cy: f32, r: f32, col: Rgba) {
    // Minimal 4-point geometric sparkle icon drawn directly with Direct2D strokes.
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

fn draw_up_chevron(d2d: &D2d, cx: f32, cy: f32, col: Rgba) {
    d2d.draw_line(cx - 3.0, cy + 1.5, cx, cy - 1.5, col, 1.2);
    d2d.draw_line(cx, cy - 1.5, cx + 3.0, cy + 1.5, col, 1.2);
}

fn draw_enter_arrow(d2d: &D2d, cx: f32, cy: f32, col: Rgba) {
    d2d.draw_line(cx, cy + 5.0, cx, cy - 4.5, col, 1.8);
    d2d.draw_line(cx - 4.0, cy - 0.8, cx, cy - 4.8, col, 1.8);
    d2d.draw_line(cx + 4.0, cy - 0.8, cx, cy - 4.8, col, 1.8);
}

fn draw_thinking_wave(d2d: &D2d, x: f32, cy: f32, phase: f32, col: Rgba) {
    for i in 0..4 {
        let wave = ((phase * 3.0 + i as f32 * 0.95).sin() * 0.5 + 0.5).clamp(0.15, 1.0);
        let bh = 3.5 + wave * 9.5;
        d2d.fill_rounded(x + i as f32 * 4.5, cy - bh * 0.5, 2.4, bh, 1.2, col.with_alpha(0.48 + wave * 0.52));
    }
}

/// Full-canvas in-place result layer displayed over the note body while Local AI runs or previews output.
pub fn draw_result_layer(d2d: &mut D2d, st: &mut AppState, body_r: Rect) {
    let t = st.theme.clone();
    let accent = t.settings_accent;
    let footer_h = 38.0;
    let hdr_h = 28.0;

    // Header status line (live pulsing thinking cues while running, clean summary when complete).
    let elapsed_s = st
        .ai
        .started_at
        .map(|s| s.elapsed().as_secs_f32())
        .unwrap_or(0.0);

    if st.ai.running {
        draw_thinking_wave(d2d, body_r.x, body_r.y + hdr_h * 0.5, st.ai.stage_phase, accent);
        let stage = if !st.ai.thinking_text.is_empty() && st.ai.result_text.is_empty() {
            "Thinking…"
        } else if st.ai.result_text.is_empty() {
            match st.ai.action {
                AiAction::Organize => "Reading & organizing…",
                AiAction::Summarize => "Summarizing note…",
                AiAction::Translate => "Translating…",
            }
        } else {
            "Writing output…"
        };
        d2d.draw_ui_text(
            stage,
            body_r.x + 24.0,
            body_r.y,
            240.0,
            hdr_h,
            11.2,
            t.text_bright,
            true,
            TextAlign::Left,
            true,
        );
        d2d.draw_ui_text(
            &format!("{elapsed_s:.1}s · {} · {}", st.cfg.local_ai_model, st.cfg.local_ai_think.label()),
            body_r.x + 200.0,
            body_r.y,
            (body_r.w - 200.0).max(80.0),
            hdr_h,
            10.2,
            t.text_dim,
            false,
            TextAlign::Right,
            true,
        );
    } else if !st.ai.error_msg.is_empty() {
        d2d.draw_ui_text(
            &format!("Local AI error: {}", st.ai.error_msg),
            body_r.x,
            body_r.y,
            body_r.w,
            hdr_h,
            11.2,
            Rgba::rgb(232, 108, 108),
            true,
            TextAlign::Left,
            true,
        );
    } else {
        d2d.draw_ui_text(
            &st.ai.last_meta,
            body_r.x,
            body_r.y,
            body_r.w * 0.65,
            hdr_h,
            10.6,
            t.text_muted,
            false,
            TextAlign::Left,
            true,
        );
        d2d.draw_ui_text(
            "Original hidden & safe",
            body_r.x + body_r.w * 0.6,
            body_r.y,
            body_r.w * 0.4,
            hdr_h,
            10.4,
            t.inline_color("green"),
            false,
            TextAlign::Right,
            true,
        );
    }

    d2d.draw_line(body_r.x, body_r.y + hdr_h + 2.0, body_r.x + body_r.w, body_r.y + hdr_h + 2.0, t.divider, 1.0);

    // Optional collapsible subtle thinking trace line (kept strictly outside the Markdown note file).
    let mut content_y = body_r.y + hdr_h + 10.0;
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
        d2d.draw_ui_text(&lbl, tr_r.x + 10.0, tr_r.y, tr_r.w - 20.0, tr_r.h, 10.0, t.text_dim, false, TextAlign::Left, true);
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
            d2d.stroke_rounded(tr_box.x, tr_box.y, tr_box.w, tr_box.h, 6.0, t.divider, 1.0);
            d2d.draw_ui_text(&st.ai.thinking_text, tr_box.x + 10.0, tr_box.y + 7.0, tr_box.w - 20.0, tr_box.h - 14.0, 9.8, t.text_dim, false, TextAlign::Left, false);
            content_y += measured_h + 8.0;
        }
    }

    let text_h = (body_r.y + body_r.h - content_y - footer_h - 6.0).max(40.0);
    let shown_text = if st.ai.result_text.is_empty() && st.ai.running {
        "Preparing response from local model…"
    } else {
        st.ai.result_text.as_str()
    };
    let wide: Vec<u16> = shown_text.encode_utf16().collect();
    let font_sz = st.cfg.editor_font_size;
    d2d.push_clip(body_r.x, content_y, body_r.w, text_h);
    if let Some(lo) = d2d.create_layout(&wide, (body_r.w - 6.0).max(80.0), 20_000.0, font_sz, false, false) {
        let mut lm = windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_METRICS::default();
        let _ = unsafe { lo.GetMetrics(&mut lm) };
        st.ai.result_max_scroll = (lm.height + 24.0 - text_h).max(0.0);
        st.ai.result_scroll = st.ai.result_scroll.clamp(0.0, st.ai.result_max_scroll);
        let txt_col = if st.ai.result_text.is_empty() && st.ai.running {
            t.text_dim
        } else {
            t.text_bright
        };
        d2d.draw_layout(&lo, body_r.x, content_y - st.ai.result_scroll, txt_col);
    }
    d2d.pop_clip();

    // Sticky action footer right above the floating bottom composer.
    let fy = body_r.y + body_r.h - footer_h + 6.0;
    d2d.draw_line(body_r.x, fy - 6.0, body_r.x + body_r.w, fy - 6.0, t.divider, 1.0);
    let can_apply = !st.ai.running && !st.ai.result_text.trim().is_empty();
    let mut bx = body_r.x;
    if can_apply {
        let rep_r = Rect::new(bx, fy, 102.0, 26.0);
        d2d.fill_rounded(rep_r.x, rep_r.y, rep_r.w, rep_r.h, 8.0, accent);
        d2d.draw_ui_text("Replace Note", rep_r.x, rep_r.y, rep_r.w, rep_r.h, 10.6, t.main_bg, true, TextAlign::Center, true);
        st.push_hit(rep_r, HitAction::AiApplyReplace);
        st.push_tip(rep_r, "Replace editor text (Ctrl+Z Undo-safe)");
        bx += rep_r.w + 6.0;

        let ins_r = Rect::new(bx, fy, 92.0, 26.0);
        d2d.fill_rounded(ins_r.x, ins_r.y, ins_r.w, ins_r.h, 8.0, t.control_active);
        d2d.stroke_rounded(ins_r.x, ins_r.y, ins_r.w, ins_r.h, 8.0, t.border_focus, 1.0);
        d2d.draw_ui_text("Insert Below", ins_r.x, ins_r.y, ins_r.w, ins_r.h, 10.6, t.text_bright, false, TextAlign::Center, true);
        st.push_hit(ins_r, HitAction::AiApplyInsert);
        bx += ins_r.w + 6.0;

        let cpy_r = Rect::new(bx, fy, 56.0, 26.0);
        d2d.fill_rounded(cpy_r.x, cpy_r.y, cpy_r.w, cpy_r.h, 8.0, t.control_bg);
        d2d.stroke_rounded(cpy_r.x, cpy_r.y, cpy_r.w, cpy_r.h, 8.0, t.divider, 1.0);
        d2d.draw_ui_text("Copy", cpy_r.x, cpy_r.y, cpy_r.w, cpy_r.h, 10.6, t.text_muted, false, TextAlign::Center, true);
        st.push_hit(cpy_r, HitAction::AiCopyResult);
    }

    let keep_lbl = if st.ai.running { "Cancel" } else { "Keep Original" };
    let keep_w = if st.ai.running { 68.0 } else { 96.0 };
    let kr = Rect::new(body_r.x + body_r.w - keep_w, fy, keep_w, 26.0);
    d2d.fill_rounded(kr.x, kr.y, kr.w, kr.h, 8.0, if st.is_hovered(kr) { t.control_active } else { t.control_bg });
    d2d.stroke_rounded(kr.x, kr.y, kr.w, kr.h, 8.0, t.divider, 1.0);
    d2d.draw_ui_text(keep_lbl, kr.x, kr.y, kr.w, kr.h, 10.4, t.text_muted, false, TextAlign::Center, true);
    st.push_hit(kr, if st.ai.running { HitAction::AiStop } else { HitAction::AiDiscard });
}

/// Renders the single unified floating rounded bottom composer shared by Chat Mode and AI Mode.
pub fn draw_composer(d2d: &mut D2d, st: &mut AppState, area: Rect, ai_mode: bool) {
    let t = st.theme.clone();
    let pad_x = if st.focus_mode { ((area.w - 740.0) * 0.5).max(24.0) } else { 24.0 };
    let cw = (area.w - pad_x * 2.0).max(220.0);
    let ch = composer_height(ai_mode);
    let cx = area.x + pad_x;
    let cy = area.y + area.h - ch - 12.0;
    let shell = Rect::new(cx, cy, cw, ch);

    // Chat Mode calm animated Thinking pill floating neatly above the unified rounded composer.
    if !ai_mode {
        let speed_ms = st.cfg.flow_speed_ms.max(300) as f32;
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
                let pill_w = 112.0;
                let pill_r = Rect::new(cx + 2.0, cy - 30.0, pill_w, 24.0);
                let phase = el_ms / 150.0;
                d2d.fill_rounded(pill_r.x, pill_r.y, pill_r.w, pill_r.h, 12.0, t.side_bg.with_alpha(0.96 * fade));
                d2d.stroke_rounded(pill_r.x, pill_r.y, pill_r.w, pill_r.h, 12.0, t.settings_accent.with_alpha(0.45 * fade), 1.0);
                let ocx = pill_r.x + 15.0;
                let ocy = pill_r.y + 12.0;
                let deg = (el_ms * 0.38) % 360.0;
                let pulse = 0.55 + 0.45 * (phase * 1.1).sin();
                d2d.stroke_circle(ocx, ocy, 6.2, t.settings_accent.with_alpha(0.22 * fade), 1.0);
                d2d.stroke_arc(ocx, ocy, 6.2, deg, 125.0, t.settings_accent.with_alpha(0.95 * fade), 1.6);
                d2d.fill_circle(ocx, ocy, 1.6 + pulse * 0.9, t.text_bright.with_alpha(0.90 * fade));
                let dots = match ((el_ms / 240.0) as usize) % 4 {
                    0 => "",
                    1 => ".",
                    2 => "..",
                    _ => "...",
                };
                d2d.draw_ui_text(
                    &format!("Thinking{dots}"),
                    pill_r.x + 28.0,
                    pill_r.y,
                    pill_w - 36.0,
                    24.0,
                    10.6,
                    t.text_bright.with_alpha(0.92 * fade),
                    true,
                    TextAlign::Left,
                    true,
                );
            }
        }
    }

    d2d.fill_rounded(shell.x, shell.y, shell.w, shell.h, 12.0, t.card_bg().with_alpha(0.97));
    d2d.stroke_rounded(shell.x, shell.y, shell.w, shell.h, 12.0, t.border_focus.with_alpha(0.75), 1.0);

    let mut input_y = shell.y + 8.0;
    if ai_mode {
        let ry = shell.y + 8.0;
        let bh = 24.0;
        let mut lx = shell.x + 10.0;

        // 1. Action dropdown pill (opens upward)
        let act_lbl = st.ai.action.label();
        let act_w = 88.0;
        let act_r = Rect::new(lx, ry, act_w, bh);
        let a_open = st.ai.popup == AiPopup::Action;
        d2d.fill_rounded(act_r.x, act_r.y, act_r.w, act_r.h, 8.0, if a_open || st.is_hovered(act_r) { t.control_active } else { t.control_bg });
        d2d.stroke_rounded(act_r.x, act_r.y, act_r.w, act_r.h, 8.0, if a_open { t.settings_accent } else { t.divider }, 1.0);
        d2d.draw_ui_text(act_lbl, act_r.x + 8.0, act_r.y, act_r.w - 22.0, bh, 10.4, t.text_bright, true, TextAlign::Left, true);
        draw_up_chevron(d2d, act_r.x + act_r.w - 10.0, act_r.y + bh * 0.5, t.text_muted);
        st.push_hit(act_r, HitAction::AiTogglePopup(AiPopup::Action));
        if a_open {
            st.ai.popup_anchor = act_r;
        }
        lx += act_w + 6.0;

        // 2. Translate Auto -> Target pill (strictly NO Bengali)
        if st.ai.action == AiAction::Translate {
            let l_lbl = format!("Auto → {}", st.ai.target_lang);
            let lw = (l_lbl.chars().count() as f32 * 6.0 + 26.0).clamp(96.0, 140.0);
            let lr = Rect::new(lx, ry, lw, bh);
            let l_open = st.ai.popup == AiPopup::TargetLang;
            d2d.fill_rounded(lr.x, lr.y, lr.w, lr.h, 8.0, if l_open || st.is_hovered(lr) { t.control_active } else { t.control_bg });
            d2d.stroke_rounded(lr.x, lr.y, lr.w, lr.h, 8.0, if l_open { t.settings_accent } else { t.divider }, 1.0);
            d2d.draw_ui_text(&l_lbl, lr.x + 8.0, lr.y, lr.w - 22.0, bh, 10.0, t.text_bright, false, TextAlign::Left, true);
            draw_up_chevron(d2d, lr.x + lr.w - 10.0, lr.y + bh * 0.5, t.text_muted);
            st.push_hit(lr, HitAction::AiTogglePopup(AiPopup::TargetLang));
            if l_open {
                st.ai.popup_anchor = lr;
            }
        }

        // Right side: Thinking pills + Model dropdown (opens upward)
        let mut rx = shell.x + shell.w - 10.0;
        let tw = 132.0;
        let th_box = Rect::new(rx - tw, ry, tw, bh);
        d2d.fill_rounded(th_box.x, th_box.y, th_box.w, th_box.h, 8.0, t.code_bg());
        d2d.stroke_rounded(th_box.x, th_box.y, th_box.w, th_box.h, 8.0, t.divider, 1.0);
        let seg_w = (tw - 4.0) / 3.0;
        for (i, lvl) in [AiThinkLevel::Fast, AiThinkLevel::Think, AiThinkLevel::Deep].into_iter().enumerate() {
            let sr = Rect::new(th_box.x + 2.0 + i as f32 * seg_w, th_box.y + 2.0, seg_w, bh - 4.0);
            let active = st.cfg.local_ai_think == lvl;
            if active {
                d2d.fill_rounded(sr.x, sr.y, sr.w, sr.h, 6.0, t.control_active);
            }
            d2d.draw_ui_text(lvl.label(), sr.x, sr.y, sr.w, sr.h, 9.6, if active { t.text_bright } else { t.text_dim }, active, TextAlign::Center, true);
            st.push_hit(sr, HitAction::AiSetThink(lvl));
        }
        rx = th_box.x - 6.0;

        let cur_model = if st.cfg.local_ai_model.trim().is_empty() {
            "No model"
        } else {
            st.cfg.local_ai_model.as_str()
        };
        let mw = (cur_model.chars().count() as f32 * 6.0 + 28.0).clamp(84.0, 150.0);
        let mr = Rect::new((rx - mw).max(lx + 8.0), ry, mw.min((rx - lx - 8.0).max(54.0)), bh);
        let m_open = st.ai.popup == AiPopup::Model;
        d2d.fill_rounded(mr.x, mr.y, mr.w, mr.h, 8.0, if m_open || st.is_hovered(mr) { t.control_active } else { t.control_bg });
        d2d.stroke_rounded(mr.x, mr.y, mr.w, mr.h, 8.0, if m_open { t.settings_accent } else { t.divider }, 1.0);
        d2d.draw_ui_text(cur_model, mr.x + 8.0, mr.y, mr.w - 22.0, bh, 9.8, t.text_bright, false, TextAlign::Left, true);
        draw_up_chevron(d2d, mr.x + mr.w - 10.0, mr.y + bh * 0.5, t.text_muted);
        st.push_hit(mr, HitAction::AiTogglePopup(AiPopup::Model));
        if m_open {
            st.ai.popup_anchor = mr;
        }

        input_y = shell.y + 40.0;
    }

    // Shared input box + rounded Enter arrow icon button (NO "Run" text).
    let in_h = 38.0;
    let btn_sz = 30.0;
    let in_r = Rect::new(shell.x + 8.0, input_y, shell.w - 16.0, in_h);
    let focused = if ai_mode {
        st.input_focus == InputFocus::AiPrompt
    } else {
        st.input_focus == InputFocus::FlowChat
    };
    d2d.fill_rounded(in_r.x, in_r.y, in_r.w, in_r.h, 9.0, t.code_bg());
    d2d.stroke_rounded(in_r.x, in_r.y, in_r.w, in_r.h, 9.0, if focused { t.border_focus } else { t.divider }, 1.0);
    if ai_mode {
        st.ai.prompt_rect = in_r;
        st.push_hit(Rect::new(in_r.x, in_r.y, in_r.w - btn_sz - 10.0, in_r.h), HitAction::FocusAiPrompt);
    } else {
        st.flow.input_rect = in_r;
        st.push_hit(Rect::new(in_r.x, in_r.y, in_r.w - btn_sz - 10.0, in_r.h), HitAction::FocusFlowInput);
    }

    let draft = if ai_mode { &st.ai.prompt } else { &st.flow.draft };
    let placeholder = if ai_mode {
        "Optional instruction — press Enter…"
    } else {
        "Write a thought — press Enter to append cleanly…"
    };
    let caret = if focused && (st.caret_blink_at.elapsed().as_millis() / 530) % 2 == 0 { "|" } else { "" };
    let disp = if draft.is_empty() {
        format!("{caret}{placeholder}")
    } else {
        format!("{draft}{caret}")
    };
    d2d.draw_ui_text(
        &disp,
        in_r.x + 12.0,
        in_r.y,
        (in_r.w - btn_sz - 24.0).max(40.0),
        in_r.h,
        11.6,
        if draft.is_empty() { t.text_dim } else { t.text_bright },
        false,
        TextAlign::Left,
        true,
    );

    let send_r = Rect::new(in_r.x + in_r.w - btn_sz - 4.0, in_r.y + 4.0, btn_sz, btn_sz);
    let stop_mode = ai_mode && st.ai.running;
    d2d.fill_rounded(send_r.x, send_r.y, send_r.w, send_r.h, 8.0, t.settings_accent);
    if stop_mode {
        d2d.fill_rounded(send_r.x + 9.5, send_r.y + 9.5, 11.0, 11.0, 2.0, t.main_bg);
        st.push_hit(send_r, HitAction::AiStop);
        st.push_tip(send_r, "Stop");
    } else {
        draw_enter_arrow(d2d, send_r.x + btn_sz * 0.5, send_r.y + btn_sz * 0.5, t.main_bg);
        st.push_hit(send_r, if ai_mode { HitAction::AiSubmit } else { HitAction::FlowSubmit });
        st.push_tip(send_r, "Enter");
    }

    // Draw upward-opening custom dark Matte Metal popover above the anchor button.
    if ai_mode && st.ai.popup != AiPopup::None {
        draw_upward_popup(d2d, st, area);
    } else {
        st.ai.popup_rect = Rect::new(-200.0, -200.0, 0.0, 0.0);
    }
}

fn draw_upward_popup(d2d: &mut D2d, st: &mut AppState, area: Rect) {
    let t = st.theme.clone();
    let anchor = st.ai.popup_anchor;
    let items: Vec<(String, bool, HitAction)> = match st.ai.popup {
        AiPopup::Action => vec![
            ("Organize".into(), st.ai.action == AiAction::Organize, HitAction::AiSetAction(AiAction::Organize)),
            ("Summarize".into(), st.ai.action == AiAction::Summarize, HitAction::AiSetAction(AiAction::Summarize)),
            ("Translate".into(), st.ai.action == AiAction::Translate, HitAction::AiSetAction(AiAction::Translate)),
        ],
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
    let row_h = 24.0;
    let mw = match st.ai.popup {
        AiPopup::Model => 176.0,
        _ => 136.0,
    };
    let mh = items.len() as f32 * row_h + 10.0;
    let mx = match st.ai.popup {
        AiPopup::Model => (anchor.x + anchor.w - mw).clamp(area.x + 8.0, (area.x + area.w - mw - 8.0).max(area.x + 8.0)),
        _ => anchor.x.clamp(area.x + 8.0, (area.x + area.w - mw - 8.0).max(area.x + 8.0)),
    };
    let my = (anchor.y - mh - 6.0).max(area.y + 8.0);
    let pr = Rect::new(mx, my, mw, mh);
    st.ai.popup_rect = pr;

    d2d.fill_rounded(pr.x, pr.y, pr.w, pr.h, 10.0, t.top_bg);
    d2d.stroke_rounded(pr.x, pr.y, pr.w, pr.h, 10.0, t.border_focus, 1.0);
    for (i, (lbl, active, act)) in items.into_iter().enumerate() {
        let rr = Rect::new(pr.x + 4.0, pr.y + 5.0 + i as f32 * row_h, pr.w - 8.0, row_h);
        if active || st.is_hovered(rr) {
            d2d.fill_rounded(rr.x, rr.y, rr.w, rr.h, 6.0, t.control_active);
        }
        d2d.draw_ui_text(&lbl, rr.x + 10.0, rr.y, rr.w - 18.0, rr.h, 10.6, if active { t.settings_accent } else { t.text_bright }, active, TextAlign::Left, true);
        st.push_hit(rr, act);
    }
}

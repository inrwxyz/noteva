use crate::core::autocomplete::{build_suggestions, detect_trigger, ActiveTrigger, Suggestion};
use crate::core::markdown::{
    collect_tags_from_text, parse_document, parse_inline_rich, tokenize_code_line, Block,
    CalloutKind, CodeTokenKind, ColAlign, DiagramDir, DiagramEdge, DiagramNode, PropValue,
    PropertyEntry, RichLine, SpanStyle,
};
use crate::core::templates::ghost_suggestion;
use crate::ui::d2d::{D2d, TextAlign};
use crate::ui::icons::{draw_callout_icon, draw_chat_icon, draw_check_box, draw_prop_icon, draw_sliders_icon};
use crate::ui::state::{AppState, EditorMode, HitAction, InputFocus, Rect};
use crate::ui::theme::{Rgba, Theme};
use std::collections::HashMap;
use windows::core::HSTRING;
use windows::Win32::Graphics::DirectWrite::{
    IDWriteTextLayout, DWRITE_FONT_STYLE_ITALIC, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_HIT_TEST_METRICS, DWRITE_TEXT_RANGE,
};

pub fn char_to_utf16(text: &str, char_idx: usize) -> u32 {
    text.chars().take(char_idx).map(|c| c.len_utf16() as u32).sum()
}

pub fn utf16_to_char(text: &str, u16_idx: u32) -> usize {
    let mut acc = 0u32;
    for (ci, ch) in text.chars().enumerate() {
        let len = ch.len_utf16() as u32;
        if acc + len > u16_idx {
            return ci;
        }
        acc += len;
    }
    text.chars().count()
}

pub fn char_to_byte(text: &str, char_idx: usize) -> usize {
    text.char_indices()
        .nth(char_idx)
        .map(|(i, _)| i)
        .unwrap_or(text.len())
}

pub fn hit_test_editor(d2d: &mut D2d, st: &AppState, px: f32, py: f32) -> usize {
    let wide: Vec<u16> = st.editor_text.encode_utf16().collect();
    let max_w = (st.editor_rect.w - 4.0).max(40.0);
    let Some(layout) = d2d.create_layout(&wide, max_w, 20_000.0, st.cfg.editor_font_size, false, false) else {
        return st.editor_text.chars().count();
    };
    let lx = (px - st.editor_rect.x).max(0.0);
    let ly = (py - st.editor_rect.y + st.editor_scroll).max(0.0);
    let mut trailing = windows::Win32::Foundation::BOOL(0);
    let mut inside = windows::Win32::Foundation::BOOL(0);
    let mut metrics = DWRITE_HIT_TEST_METRICS::default();
    let ok = unsafe { layout.HitTestPoint(lx, ly, &mut trailing, &mut inside, &mut metrics).is_ok() };
    if !ok {
        return st.editor_text.chars().count();
    }
    let pos = metrics.textPosition + if trailing.as_bool() { metrics.length } else { 0 };
    utf16_to_char(&st.editor_text, pos)
}

/// Computes the active inline autocomplete trigger and ranked suggestions for the editor caret.
pub fn current_autocomplete(st: &AppState) -> Option<(ActiveTrigger, Vec<Suggestion>)> {
    if st.view != crate::ui::state::View::Write
        || st.editor_mode != EditorMode::Write
        || st.flow.active
        || st.input_focus != InputFocus::Editor
        || !st.ime_composing.is_empty()
    {
        return None;
    }
    let trig = detect_trigger(&st.editor_text, st.caret)?;
    let mut tags = st.vault.all_vault_tags(&st.book_keys);
    for tg in collect_tags_from_text(&st.editor_text) {
        if !tags.iter().any(|e| e.eq_ignore_ascii_case(&tg)) {
            tags.push(tg);
        }
    }
    let notes: Vec<(String, String)> = st
        .vault
        .notes
        .iter()
        .map(|n| (n.title.clone(), n.stem.clone()))
        .collect();
    let atts = st.vault.list_attachments_for_note(st.active_note.as_deref());
    let items = build_suggestions(&trig, &tags, &notes, &atts);
    if items.is_empty() {
        None
    } else {
        Some((trig, items))
    }
}

fn hash_tag_seed(tag: &str) -> usize {
    tag.bytes().fold(0usize, |acc, b| acc.wrapping_mul(31).wrapping_add(b as usize))
}

fn draw_save_icon(d2d: &D2d, cx: f32, cy: f32, col: Rgba) {
    d2d.stroke_rounded(Rect::new(cx - 5.2, cy - 5.2, 10.4, 10.4), 1.2, col, 1.2);
    d2d.stroke_rect(cx - 3.0, cy - 5.2, 6.0, 3.6, col, 1.0);
    d2d.stroke_rect(cx - 2.8, cy + 1.0, 5.6, 4.2, col, 1.0);
}

fn draw_toolbar(d2d: &mut D2d, st: &mut AppState, area: Rect) {
    let t = st.theme.clone();
    let ty = area.y + 8.0;
    let bh = 24.0;
    let left_x = area.x + 22.0;

    let entry = st.active_note_entry().cloned();
    let entry_title = entry
        .as_ref()
        .map(|n| n.title.clone())
        .unwrap_or_else(|| "Untitled".to_string());

    // Right side inline controls (right-to-left): ⋮ Menu | Tools | Save icon | Chat pill | Write/Live/Read dropdown
    let mut rx = area.x + area.w - 22.0;

    let menu_r = Rect::new(rx - 24.0, ty, 24.0, bh);
    let menuhov = st.is_hovered(menu_r);
    d2d.fill_rounded(menu_r.x, menu_r.y, menu_r.w, menu_r.h, 2.0, if menuhov { t.control_active } else { t.control_bg });
    d2d.stroke_rounded(Rect::new(menu_r.x, menu_r.y, menu_r.w, menu_r.h), 2.0, t.divider, 1.0);
    d2d.draw_dots_icon(menu_r.x + 12.0, menu_r.y + bh * 0.5, if menuhov { t.text_bright } else { t.text_muted });
    st.push_hit(menu_r, HitAction::OpenActiveNoteMenu(menu_r.x + menu_r.w, menu_r.y + menu_r.h + 2.0));
    st.push_tip(menu_r, "Note Options (Graph, Links, Path, Export)");
    rx = menu_r.x - 4.0;

    let tools_r = Rect::new(rx - 26.0, ty, 26.0, bh);
    st.toolbar_toggle_rect = tools_r;
    let thov = st.is_hovered(tools_r);
    d2d.fill_rounded(tools_r.x, tools_r.y, tools_r.w, tools_r.h, 2.0, if st.editor_toolbar_open || thov { t.control_active } else { t.control_bg });
    d2d.stroke_rounded(Rect::new(tools_r.x, tools_r.y, tools_r.w, tools_r.h), 2.0, if st.editor_toolbar_open { t.border_focus } else { t.divider }, 1.0);
    draw_sliders_icon(d2d, tools_r.x + 13.0, tools_r.y + bh * 0.5, if st.editor_toolbar_open { t.title_text } else { t.text_muted });
    st.push_hit(tools_r, HitAction::ToggleEditorToolbar);
    st.push_tip(tools_r, "Formatting & Insert Tools");
    rx = tools_r.x - 4.0;

    let save_r = Rect::new(rx - 26.0, ty, 26.0, bh);
    let shov = st.is_hovered(save_r);
    d2d.fill_rounded(save_r.x, save_r.y, save_r.w, save_r.h, 2.0, if shov { t.control_active } else { t.control_bg });
    d2d.stroke_rounded(Rect::new(save_r.x, save_r.y, save_r.w, save_r.h), 2.0, if st.editor_dirty { t.settings_accent } else { t.divider }, 1.0);
    draw_save_icon(d2d, save_r.x + 13.0, save_r.y + bh * 0.5, if st.editor_dirty { t.settings_accent } else { t.text_muted });
    st.push_hit(save_r, HitAction::SaveNow);
    st.push_tip(save_r, "Save (Ctrl+S)");
    rx = save_r.x - 4.0;

    let chat_on = st.flow.active && st.cfg.flow_enabled;
    let ai_on = st.ai.active && st.cfg.local_ai_enabled && st.ai.is_online();
    if st.cfg.local_ai_enabled {
        // 3-state AI button: hidden when disabled in Settings, grayed when server is offline, active when online.
        let online = st.ai.is_online();
        let ai_r = Rect::new(rx - 48.0, ty, 48.0, bh);
        let ahov = online && st.is_hovered(ai_r);
        let bg = if !online {
            t.control_bg.with_alpha(0.45)
        } else if ai_on || ahov {
            t.control_active
        } else {
            t.control_bg
        };
        let border = if !online {
            t.divider.with_alpha(0.55)
        } else if ai_on {
            t.settings_accent
        } else {
            t.divider
        };
        let fg = if !online {
            t.text_dim.with_alpha(0.5)
        } else if ai_on {
            t.text_bright
        } else {
            t.text_muted
        };
        d2d.fill_rounded(ai_r.x, ai_r.y, ai_r.w, ai_r.h, 6.0, bg);
        d2d.stroke_rounded(Rect::new(ai_r.x, ai_r.y, ai_r.w, ai_r.h), 6.0, border, 1.0);
        crate::ui::ai_composer::draw_ai_spark_icon(
            d2d,
            ai_r.x + 12.0,
            ai_r.y + bh * 0.5,
            4.6,
            if !online { t.text_dim.with_alpha(0.45) } else { t.settings_accent },
        );
        d2d.draw_ui_text("AI", Rect::new(ai_r.x + 19.0, ai_r.y, ai_r.w - 23.0, bh), 10.2, fg, crate::ui::d2d::TextStyle::new(ai_on, TextAlign::Center, true));
        st.push_hit(ai_r, HitAction::ToggleAiMode);
        st.push_tip(
            ai_r,
            if online {
                "Toggle Local AI mode"
            } else {
                "Local AI server not running (Settings → Local AI)"
            },
        );
        rx = ai_r.x - 4.0;
    }
    if st.cfg.flow_enabled {
        let chat_r = Rect::new(rx - 58.0, ty, 58.0, bh);
        let chov = st.is_hovered(chat_r);
        d2d.fill_rounded(chat_r.x, chat_r.y, chat_r.w, chat_r.h, 2.0, if chat_on || chov { t.control_active } else { t.control_bg });
        d2d.stroke_rounded(Rect::new(chat_r.x, chat_r.y, chat_r.w, chat_r.h), 2.0, if chat_on { t.settings_accent } else { t.divider }, 1.0);
        draw_chat_icon(d2d, chat_r.x + 14.0, chat_r.y + bh * 0.5, if chat_on { t.settings_accent } else { t.text_muted });
        d2d.draw_ui_text("Chat", Rect::new(chat_r.x + 22.0, chat_r.y, chat_r.w - 26.0, bh), 10.6, if chat_on { t.text_bright } else { t.text_muted }, crate::ui::d2d::TextStyle::new(chat_on, TextAlign::Center, true));
        st.push_hit(chat_r, HitAction::ToggleChatMode);
        st.push_tip(chat_r, "Toggle Chat Mode (Ctrl+Shift+C)");
        rx = chat_r.x - 4.0;
    }

    let mode_lbl = if st.editor_mode == EditorMode::Read {
        "Read"
    } else if st.cfg.live_preview_edit {
        "Live"
    } else {
        "Write"
    };
    let mode_r = Rect::new(rx - 66.0, ty, 66.0, bh);
    st.mode_toggle_rect = mode_r;
    let mhov = st.is_hovered(mode_r);
    d2d.fill_rounded(mode_r.x, mode_r.y, mode_r.w, mode_r.h, 2.0, if st.mode_menu_open || mhov { t.control_active } else { t.control_bg });
    d2d.stroke_rounded(Rect::new(mode_r.x, mode_r.y, mode_r.w, mode_r.h), 2.0, if st.mode_menu_open { t.border_focus } else { t.divider }, 1.0);
    d2d.draw_ui_text(mode_lbl, Rect::new(mode_r.x + 6.0, mode_r.y, mode_r.w - 22.0, bh), 10.6, t.text_bright, crate::ui::d2d::TextStyle::new(true, TextAlign::Center, true));
    let cx = mode_r.x + mode_r.w - 11.0;
    let cy = mode_r.y + bh * 0.5;
    d2d.draw_line(cx - 2.6, cy - 1.2, cx, cy + 1.5, t.text_muted, 1.15);
    d2d.draw_line(cx, cy + 1.5, cx + 2.6, cy - 1.2, t.text_muted, 1.15);
    st.push_hit(mode_r, HitAction::ToggleModeMenu);
    st.push_tip(mode_r, "Switch Write / Read (Ctrl+E)");

    let mut right_limit = mode_r.x - 10.0;
    if st.editor_toolbar_open {
        // Reserve inline space on the same toolbar row for the expanded formatting strip.
        let strip_w = draw_inline_tools_strip(d2d, st, left_x, ty, bh, mode_r.x - 6.0);
        right_limit = mode_r.x - 6.0 - strip_w - 10.0;
    }

    let title_w = (right_limit - left_x).max(0.0);
    if title_w >= 48.0 {
        let title_r = Rect::new(left_x - 4.0, ty - 1.0, title_w.clamp(48.0, 340.0), bh + 2.0);
        st.title_edit_rect = title_r;
        if st.input_focus == InputFocus::TitleEdit {
            d2d.fill_rounded(title_r.x, title_r.y, title_r.w, title_r.h, 2.0, t.control_bg);
            d2d.stroke_rounded(Rect::new(title_r.x, title_r.y, title_r.w, title_r.h), 2.0, t.border_focus, 1.0);
            let caret = if (st.caret_blink_at.elapsed().as_millis() / 530).is_multiple_of(2) { "|" } else { "" };
            d2d.draw_text(&format!("{}{caret}", st.title_edit_text), Rect::new(title_r.x + 6.0, title_r.y, title_r.w - 12.0, title_r.h), 12.4, t.text_bright, crate::ui::d2d::TextStyle::new(true, TextAlign::Left, true));
        } else {
            if st.is_hovered(title_r) {
                d2d.fill_rounded(title_r.x, title_r.y, title_r.w, title_r.h, 2.0, t.control_hover);
            }
            d2d.draw_text(&entry_title, Rect::new(left_x, ty, title_w, bh), 12.8, t.title_text, crate::ui::d2d::TextStyle::new(true, TextAlign::Left, true));
            st.push_hit(title_r, HitAction::StartTitleEdit);
            st.push_tip(title_r, "Click to rename");
        }
    } else {
        st.title_edit_rect = Rect::new(-200.0, -200.0, 0.0, 0.0);
    }

    d2d.draw_line(area.x + 22.0, area.y + 40.0, area.x + area.w - 22.0, area.y + 40.0, t.divider, 1.0);
}

fn draw_inline_tools_strip(d2d: &mut D2d, st: &mut AppState, left_x: f32, ty: f32, bh: f32, right_x: f32) -> f32 {
    let t = st.theme.clone();
    // Compact single-row inline strip sitting right beside Write/Read on the top toolbar line.
    let strip_btns: &[(&str, f32, HitAction, &str)] = &[
        ("H1", 23.0, HitAction::FormatH1, "Heading 1"),
        ("H2", 23.0, HitAction::FormatH2, "Heading 2"),
        ("B", 20.0, HitAction::FormatBold, "Bold (Ctrl+B)"),
        ("I", 19.0, HitAction::FormatItalic, "Italic (Ctrl+I)"),
        ("==", 23.0, HitAction::FormatHighlight, "Highlight (Ctrl+H)"),
        ("`", 19.0, HitAction::FormatCode, "Inline Code"),
        (">", 19.0, HitAction::FormatQuote, "Quote"),
        ("•", 19.0, HitAction::FormatBullet, "Bullet List"),
        ("1.", 20.0, HitAction::FormatNumbered, "Numbered List"),
        ("☐", 20.0, HitAction::FormatCheck, "Task Item"),
        ("---", 23.0, HitAction::InsertDivider, "Divider"),
        ("Tbl", 25.0, HitAction::InsertTable, "Table"),
        ("Note", 31.0, HitAction::InsertCallout, "Callout"),
        ("Code", 31.0, HitAction::InsertCodeBlock, "Code Block"),
        ("Date", 29.0, HitAction::InsertDate, "Timestamp"),
        ("Img", 25.0, HitAction::AttachImage, "Attach Image"),
        ("[[]]", 23.0, HitAction::InsertLink, "Link Note"),
        ("★", 20.0, HitAction::InsertSymbol("★ "), "Insert Star Icon"),
        ("Clr", 26.0, HitAction::ToggleColorPicker, "Choose Text Color"),
    ];
    let gap = 2.0_f32;
    let total_btn_w: f32 = strip_btns.iter().map(|(_, w, _, _)| *w).sum::<f32>()
        + (strip_btns.len().saturating_sub(1) as f32) * gap;
    let max_avail = (right_x - left_x - 84.0).max(160.0);
    let pw = (total_btn_w + 8.0).min(max_avail);
    let px = (right_x - pw).max(left_x + 4.0);
    let pr = Rect::new(px, ty, pw, bh);
    st.toolbar_popover_rect = pr;

    d2d.fill_rounded(pr.x, pr.y, pr.w, pr.h, 2.0, t.control_bg.with_alpha(0.95));
    d2d.stroke_rounded(Rect::new(pr.x, pr.y, pr.w, pr.h), 2.0, t.divider, 1.0);

    st.color_picker_btn_rect = Rect::new(-200.0, -200.0, 0.0, 0.0);
    let mut bx = pr.x + 4.0;
    for (lbl, bw, act, tip) in strip_btns {
        if bx + *bw > pr.x + pr.w - 3.0 {
            break;
        }
        let br = Rect::new(bx, pr.y + 2.0, *bw, bh - 4.0);
        if *lbl == "Clr" {
            st.color_picker_btn_rect = br;
        }
        let hov = st.is_hovered(br) || (*lbl == "Clr" && st.color_picker_open);
        if hov {
            d2d.fill_rounded(br.x, br.y, br.w, br.h, 2.0, t.control_active);
        }
        let col = if *lbl == "Clr" {
            t.inline_color("teal")
        } else if hov {
            t.text_bright
        } else {
            t.text_muted
        };
        d2d.draw_ui_text(lbl, Rect::new(br.x, br.y, br.w, br.h), 9.4, col, crate::ui::d2d::TextStyle::new(*lbl == "B", TextAlign::Center, true));
        st.push_hit(br, act.clone());
        st.push_tip(br, tip);
        bx += *bw + gap;
    }
    pw
}

fn draw_toolbar_popover(d2d: &mut D2d, st: &mut AppState, area: Rect) {
    let t = st.theme.clone();

    // Write / Live / Read dropdown directly under the mode pill.
    if st.mode_menu_open {
        let mw = 96.0;
        let mh = 80.0;
        let mx = (st.mode_toggle_rect.x + st.mode_toggle_rect.w - mw).clamp(area.x + 8.0, (area.x + area.w - mw - 8.0).max(area.x + 8.0));
        let my = st.mode_toggle_rect.y + st.mode_toggle_rect.h + 4.0;
        let mr = Rect::new(mx, my, mw, mh);
        st.mode_menu_rect = mr;
        d2d.fill_rounded(mr.x, mr.y, mr.w, mr.h, 2.0, t.top_bg.with_alpha(0.98));
        d2d.stroke_rounded(Rect::new(mr.x, mr.y, mr.w, mr.h), 2.0, t.border_focus, 1.0);
        let opts = [
            ("Write", st.editor_mode == EditorMode::Write && !st.cfg.live_preview_edit && !st.flow.active, HitAction::SetEditorMode(EditorMode::Write)),
            ("Live", st.editor_mode == EditorMode::Write && st.cfg.live_preview_edit && !st.flow.active, HitAction::SetLivePreview(true)),
            ("Read", st.editor_mode == EditorMode::Read && !st.flow.active, HitAction::SetEditorMode(EditorMode::Read)),
        ];
        for (i, (lbl, active, act)) in opts.into_iter().enumerate() {
            let rr = Rect::new(mr.x + 4.0, mr.y + 4.0 + i as f32 * 24.0, mw - 8.0, 24.0);
            if active || st.is_hovered(rr) {
                d2d.fill_rounded(rr.x, rr.y, rr.w, rr.h, 2.0, t.control_active);
            }
            d2d.draw_ui_text(lbl, Rect::new(rr.x + 8.0, rr.y, rr.w - 16.0, rr.h), 11.0, if active { t.settings_accent } else { t.text_bright }, crate::ui::d2d::TextStyle::new(active, TextAlign::Left, true));
            st.push_hit(rr, act);
        }
    } else {
        st.mode_menu_rect = Rect::new(-200.0, -200.0, 0.0, 0.0);
    }

    if !st.editor_toolbar_open {
        st.toolbar_popover_rect = Rect::new(-200.0, -200.0, 0.0, 0.0);
        st.color_picker_rect = Rect::new(-200.0, -200.0, 0.0, 0.0);
        st.color_picker_open = false;
        return;
    }

    if st.color_picker_open && st.color_picker_btn_rect.w > 0.0 {
        let swatches: &[(&str, &str)] = &[
            ("teal", "Teal"),
            ("blue", "Blue"),
            ("green", "Green"),
            ("amber", "Amber"),
            ("rose", "Rose"),
            ("purple", "Purple"),
            ("coral", "Coral"),
            ("silver", "Silver"),
        ];
        let cols = 4usize;
        let sw = 24.0;
        let gap = 6.0;
        let pw = 16.0 + cols as f32 * sw + (cols - 1) as f32 * gap;
        let ph = 84.0;
        let px = (st.color_picker_btn_rect.x + st.color_picker_btn_rect.w - pw)
            .clamp(area.x + 8.0, (area.x + area.w - pw - 8.0).max(area.x + 8.0));
        let py = st.color_picker_btn_rect.y + st.color_picker_btn_rect.h + 6.0;
        let pr = Rect::new(px, py, pw, ph);
        st.color_picker_rect = pr;
        d2d.fill_rounded(pr.x, pr.y, pr.w, pr.h, 4.0, t.top_bg.with_alpha(0.98));
        d2d.stroke_rounded(Rect::new(pr.x, pr.y, pr.w, pr.h), 4.0, t.border_focus, 1.0);
        d2d.draw_ui_text("TEXT COLOR", Rect::new(pr.x + 8.0, pr.y + 5.0, pw - 16.0, 14.0), 8.8, t.text_dim, crate::ui::d2d::TextStyle::new(true, TextAlign::Left, true));
        for (i, (cname, label)) in swatches.iter().enumerate() {
            let c = i % cols;
            let r = i / cols;
            let sr = Rect::new(pr.x + 8.0 + c as f32 * (sw + gap), pr.y + 22.0 + r as f32 * (sw + gap), sw, sw);
            let sc = t.inline_color(cname);
            let shov = st.is_hovered(sr);
            d2d.fill_rounded(sr.x, sr.y, sr.w, sr.h, 4.0, sc.with_alpha(if shov { 0.34 } else { 0.22 }));
            d2d.stroke_rounded(Rect::new(sr.x, sr.y, sr.w, sr.h), 4.0, if shov { t.text_bright } else { sc.with_alpha(0.55) }, 1.0);
            d2d.fill_circle(sr.x + sw * 0.5, sr.y + sw * 0.5, 5.5, sc);
            st.push_hit(sr, HitAction::InsertColorSpan(cname));
            st.push_tip(sr, label);
        }
    } else {
        st.color_picker_rect = Rect::new(-200.0, -200.0, 0.0, 0.0);
    }
}

fn draw_chapter_nav(
    d2d: &mut D2d,
    st: &mut AppState,
    area: Rect,
    book_slug: Option<String>,
    prev_ch: Option<std::path::PathBuf>,
    next_ch: Option<std::path::PathBuf>,
) {
    if prev_ch.is_none() && next_ch.is_none() {
        return;
    }
    let t = st.theme.clone();
    let bh = 22.0;
    let bw = 24.0;
    let ny = area.y + area.h - 30.0;
    let nx = area.x + area.w - 22.0 - bw;
    let px = nx - bw - 4.0;
    let pr = Rect::new(px, ny, bw, bh);
    let nr = Rect::new(nx, ny, bw, bh);

    let p_hov = prev_ch.is_some() && st.is_hovered(pr);
    let n_hov = next_ch.is_some() && st.is_hovered(nr);
    d2d.fill_rounded(pr.x, pr.y, pr.w, pr.h, 2.0, if p_hov { t.control_active } else { t.control_bg });
    d2d.fill_rounded(nr.x, nr.y, nr.w, nr.h, 2.0, if n_hov { t.control_active } else { t.control_bg });
    d2d.stroke_rounded(Rect::new(pr.x, pr.y, pr.w, pr.h), 2.0, t.divider, 1.0);
    d2d.stroke_rounded(Rect::new(nr.x, nr.y, nr.w, nr.h), 2.0, t.divider, 1.0);
    d2d.draw_ui_text("<", Rect::new(pr.x, pr.y, pr.w, pr.h), 11.5, if prev_ch.is_some() { t.text_bright } else { t.text_dim.with_alpha(0.38) }, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
    d2d.draw_ui_text(">", Rect::new(nr.x, nr.y, nr.w, nr.h), 11.5, if next_ch.is_some() { t.text_bright } else { t.text_dim.with_alpha(0.38) }, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
    if let Some(p) = prev_ch {
        let act = match book_slug {
            Some(ref s) => HitAction::OpenNoteInBook(s.clone(), p),
            None => HitAction::OpenNote(p),
        };
        st.push_hit(pr, act);
        st.push_tip(pr, "Previous item");
    }
    if let Some(n) = next_ch {
        let act = match book_slug {
            Some(ref s) => HitAction::OpenNoteInBook(s.clone(), n),
            None => HitAction::OpenNote(n),
        };
        st.push_hit(nr, act);
        st.push_tip(nr, "Next item");
    }
}

fn find_inline_spans(text: &str, marker: &str) -> Vec<(u32, u32)> {
    let mut out = Vec::new();
    let mlen = marker.len();
    let mut idx = 0usize;
    while let Some(rel) = text[idx..].find(marker) {
        let start = idx + rel;
        let inner_start = start + mlen;
        let Some(end_rel) = text[inner_start..].find(marker) else {
            break;
        };
        let end = inner_start + end_rel + mlen;
        if end_rel > 0 && !text[inner_start..inner_start + end_rel].contains('\n') {
            let s16: u32 = text[..start].encode_utf16().count() as u32;
            let len16: u32 = text[start..end].encode_utf16().count() as u32;
            out.push((s16, len16));
        }
        idx = end;
    }
    out
}

fn find_bracket_spans(text: &str) -> Vec<(u32, u32)> {
    let mut out = Vec::new();
    let mut idx = 0usize;
    while let Some(rel) = text[idx..].find("[[") {
        let start = idx + rel;
        let inner = start + 2;
        let Some(end_rel) = text[inner..].find("]]") else {
            break;
        };
        let end = inner + end_rel + 2;
        let s16: u32 = text[..start].encode_utf16().count() as u32;
        let len16: u32 = text[start..end].encode_utf16().count() as u32;
        out.push((s16, len16));
        idx = end;
    }
    out
}

fn find_hash_tag_spans(text: &str) -> Vec<(u32, u32, usize)> {
    let mut out = Vec::new();
    let mut byte_idx = 0usize;
    for line in text.split('\n') {
        let mut i = 0usize;
        while i < line.len() {
            let rest = &line[i..];
            if let Some(after) = rest.strip_prefix('#') {
                let prev_ok = i == 0
                    || line[..i]
                        .chars()
                        .next_back()
                        .map(|c| c.is_whitespace() || c == '(' || c == '[')
                        .unwrap_or(true);
                if prev_ok {
                    let tag_len: usize = after
                        .chars()
                        .take_while(|&c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '/')
                        .map(char::len_utf8)
                        .sum();
                    if tag_len > 0 && after[..tag_len].chars().any(|c| c.is_ascii_alphabetic()) {
                        let start_byte = byte_idx + i;
                        let s16 = text[..start_byte].encode_utf16().count() as u32;
                        let len16 = rest[..1 + tag_len].encode_utf16().count() as u32;
                        out.push((s16, len16, hash_tag_seed(&after[..tag_len])));
                        i += 1 + tag_len;
                        continue;
                    }
                }
            }
            let ch = rest.chars().next().unwrap();
            i += ch.len_utf8();
        }
        byte_idx += line.len() + 1;
    }
    out
}

fn draw_range_bg(
    d2d: &D2d,
    layout: &IDWriteTextLayout,
    range: (u32, u32),
    origin: (f32, f32),
    col: Rgba,
    pad_x: f32,
) {
    let (s16, len16) = range;
    let (origin_x, origin_y) = origin;
    if len16 == 0 {
        return;
    }
    let mut count = 0u32;
    unsafe {
        let _ = layout.HitTestTextRange(s16, len16, origin_x, origin_y, None, &mut count);
        if count > 0 {
            let mut metrics = vec![DWRITE_HIT_TEST_METRICS::default(); count as usize];
            if layout.HitTestTextRange(s16, len16, origin_x, origin_y, Some(&mut metrics), &mut count).is_ok() {
                for m in metrics.iter().take(count as usize) {
                    d2d.fill_rounded(m.left - pad_x, m.top + 0.5, m.width + pad_x * 2.0, (m.height - 1.0).max(2.0), 2.0, col);
                }
            }
        }
    }
}

fn draw_range_underline(
    d2d: &D2d,
    layout: &IDWriteTextLayout,
    s16: u32,
    len16: u32,
    origin_x: f32,
    origin_y: f32,
    col: Rgba,
) -> Vec<Rect> {
    let mut rects = Vec::new();
    if len16 == 0 {
        return rects;
    }
    let mut count = 0u32;
    unsafe {
        let _ = layout.HitTestTextRange(s16, len16, origin_x, origin_y, None, &mut count);
        if count > 0 {
            let mut metrics = vec![DWRITE_HIT_TEST_METRICS::default(); count as usize];
            if layout.HitTestTextRange(s16, len16, origin_x, origin_y, Some(&mut metrics), &mut count).is_ok() {
                for m in metrics.iter().take(count as usize) {
                    d2d.draw_line(m.left, m.top + m.height - 1.5, m.left + m.width, m.top + m.height - 1.5, col, 1.15);
                    rects.push(Rect::new(m.left, m.top, m.width, m.height));
                }
            }
        }
    }
    rects
}

pub fn draw(d2d: &mut D2d, st: &mut AppState, area: Rect, ambient: bool) {
    let t = st.theme.clone();
    if t.name == "Matte Metal" {
        // Restrained brushed-metal finish strictly on the note-taking editor surface:
        // deep anodized black body with a subtle light sheen tucked softly into the upper corners.
        d2d.fill_vertical_gradient_stops(
            area.x,
            area.y,
            area.w,
            area.h,
            &[
                (0.00, Rgba::rgb(23, 23, 28)),
                (0.06, Rgba::rgb(16, 16, 21)),
                (0.18, Rgba::rgb(11, 10, 15)),
                (0.42, Rgba::rgb(8, 7, 11)),
                (1.00, Rgba::rgb(5, 5, 8)),
            ],
        );
        // Primary soft light catch tucked into the first (top-left) corner.
        d2d.fill_radial_glow((area.x + 26.0, area.y + 4.0), ((area.w * 0.28).clamp(160.0, 290.0), (area.h * 0.14).clamp(64.0, 104.0)), Rgba::from_rgba(222, 226, 238, 22), Rect::new(area.x, area.y, area.w, area.h));
        // Faint matching secondary catch in the top-right corner.
        d2d.fill_radial_glow((area.x + area.w - 26.0, area.y + 4.0), ((area.w * 0.20).clamp(120.0, 210.0), (area.h * 0.11).clamp(52.0, 84.0)), Rgba::from_rgba(210, 214, 228, 12), Rect::new(area.x, area.y, area.w, area.h));
        // Subtle silver top hairline fading cleanly at the center instead of a bright white band.
        d2d.draw_line(
            area.x,
            area.y + 0.5,
            area.x + area.w,
            area.y + 0.5,
            Rgba::from_rgba(224, 228, 240, 38),
            1.0,
        );
        d2d.fill_linear_gradient(Rect::new(area.x, area.y + 1.0, 1.0, (area.h * 0.28).clamp(80.0, 180.0)), Rgba::from_rgba(222, 226, 238, 36), Rgba::from_rgba(222, 226, 238, 0), false);
        d2d.fill_linear_gradient(Rect::new(area.x + area.w - 1.0, area.y + 1.0, 1.0, (area.h * 0.22).clamp(64.0, 140.0)), Rgba::from_rgba(214, 218, 230, 24), Rgba::from_rgba(214, 218, 230, 0), false);
    } else {
        d2d.fill_rect(area.x, area.y, area.w, area.h, if ambient { t.main_bg.with_alpha(0.76) } else { t.main_bg });
    }

    let Some(active_entry) = st.active_note_entry().cloned() else {
        st.active_ghost = None;
        st.popup_rect = Rect::new(-200.0, -200.0, 0.0, 0.0);
        st.toolbar_popover_rect = Rect::new(-200.0, -200.0, 0.0, 0.0);
        d2d.draw_ui_text("Open a note from Home, Books, or Library.", Rect::new(area.x, area.y, area.w, area.h), 13.0, t.text_dim, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
        return;
    };

    if active_entry.encrypted && !st.is_book_unlocked(&active_entry.book_slug) {
        st.active_ghost = None;
        st.popup_rect = Rect::new(-200.0, -200.0, 0.0, 0.0);
        st.toolbar_popover_rect = Rect::new(-200.0, -200.0, 0.0, 0.0);
        let cx = area.x + area.w * 0.5;
        let cy = area.y + area.h * 0.45;
        d2d.draw_lock_icon(cx, cy - 26.0, true, t.title_text);
        d2d.draw_text("Book Encrypted", Rect::new(area.x, cy - 8.0, area.w, 26.0), 16.0, t.title_text, crate::ui::d2d::TextStyle::new(true, TextAlign::Center, true));
        d2d.draw_ui_text("Unlock this book to view and edit its chapters in memory.", Rect::new(area.x, cy + 20.0, area.w, 20.0), 11.5, t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
        let br = Rect::new(cx - 64.0, cy + 50.0, 128.0, 28.0);
        d2d.fill_rounded(br.x, br.y, br.w, br.h, 2.0, t.control_active);
        d2d.draw_ui_text("Unlock Book", Rect::new(br.x, br.y, br.w, br.h), 11.5, t.text_bright, crate::ui::d2d::TextStyle::new(true, TextAlign::Center, true));
        st.push_hit(br, HitAction::PromptUnlockBook(active_entry.book_slug));
        return;
    }

    draw_toolbar(d2d, st, area);

    let eff_book = st.effective_book_slug();
    let (prev_ch, next_ch) = st.vault.chapter_neighbors_in_book(&active_entry.path, eff_book.as_deref());
    let has_nav = prev_ch.is_some() || next_ch.is_some();
    let chat_active = st.flow.active && st.cfg.flow_enabled;
    let ai_active = st.ai.active && st.cfg.local_ai_enabled && st.ai.is_online();
    let composer_h = if ai_active {
        crate::ui::ai_composer::composer_height(true) + 22.0
    } else if chat_active {
        crate::ui::ai_composer::composer_height(false) + 22.0
    } else {
        0.0
    };
    let bottom_pad = if composer_h > 0.0 {
        composer_h
    } else if has_nav {
        36.0
    } else {
        12.0
    };

    let pad_x = if st.focus_mode { ((area.w - 720.0) * 0.5).max(32.0) } else { 32.0 };
    let body_r = Rect::new(
        area.x + pad_x,
        area.y + 52.0,
        (area.w - pad_x * 2.0).max(160.0),
        (area.h - 52.0 - bottom_pad).max(80.0),
    );
    st.editor_rect = body_r;

    if ai_active && st.ai.result_open {
        st.active_ghost = None;
        st.popup_rect = Rect::new(-200.0, -200.0, 0.0, 0.0);
        crate::ui::ai_composer::draw_result_layer(d2d, st, body_r);
        crate::ui::ai_composer::draw_composer(d2d, st, area, true);
        draw_toolbar_popover(d2d, st, area);
        return;
    }

    let is_live = !chat_active && !ai_active && st.editor_mode == EditorMode::Write && st.cfg.live_preview_edit;
    if chat_active || ai_active || st.editor_mode == EditorMode::Read || is_live {
        st.active_ghost = None;
        st.popup_rect = Rect::new(-200.0, -200.0, 0.0, 0.0);
        draw_reader_ex(d2d, st, body_r, is_live);
        if ai_active {
            crate::ui::ai_composer::draw_composer(d2d, st, area, true);
        } else if chat_active {
            crate::ui::ai_composer::draw_composer(d2d, st, area, false);
        } else {
            draw_chapter_nav(d2d, st, area, eff_book, prev_ch, next_ch);
        }
        draw_toolbar_popover(d2d, st, area);
        return;
    }

    let cb = char_to_byte(&st.editor_text, st.caret);
    st.active_ghost = if st.cfg.templates_enabled && st.ime_composing.is_empty() && st.caret == st.sel_anchor {
        ghost_suggestion(active_entry.kind, &st.editor_text, cb)
    } else {
        None
    };

    let wide: Vec<u16> = st.editor_text.encode_utf16().collect();
    let max_w = (body_r.w - 4.0).max(40.0);
    let size = st.cfg.editor_font_size;
    let Some(layout) = d2d.create_layout(&wide, max_w, 20_000.0, size, false, false) else {
        draw_toolbar_popover(d2d, st, area);
        return;
    };

    // Subtle live syntax color grading directly on the Write-mode DirectWrite layout.
    let mut byte_off = 0usize;
    for line in st.editor_text.split('\n') {
        let trimmed = line.trim_start();
        if trimmed.starts_with("# ") || trimmed.starts_with("## ") || trimmed.starts_with("### ") {
            let s16 = st.editor_text[..byte_off].encode_utf16().count() as u32;
            let len16 = line.encode_utf16().count() as u32;
            if len16 > 0 {
                unsafe {
                    let _ = layout.SetFontWeight(
                        DWRITE_FONT_WEIGHT_SEMI_BOLD,
                        DWRITE_TEXT_RANGE { startPosition: s16, length: len16 },
                    );
                }
            }
        }
        byte_off += line.len() + 1;
    }

    let mut lm = windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_METRICS::default();
    let _ = unsafe { layout.GetMetrics(&mut lm) };
    let total_h = lm.height + 44.0;
    st.editor_max_scroll = (total_h - body_r.h).max(0.0);
    st.editor_scroll = st.editor_scroll.clamp(0.0, st.editor_max_scroll);

    let draw_y = body_r.y - st.editor_scroll;
    d2d.push_clip(body_r.x - 4.0, body_r.y - 4.0, body_r.w + 8.0, body_r.h + 8.0);

    // Subtle syntax washes for highlights, inline code, tags, and wikilinks.
    for (s16, len16) in find_inline_spans(&st.editor_text, "==") {
        draw_range_bg(d2d, &layout, (s16, len16), (body_r.x, draw_y), t.settings_accent.with_alpha(if t.is_light { 0.24 } else { 0.20 }), 1.0);
    }
    for (s16, len16) in find_inline_spans(&st.editor_text, "`") {
        draw_range_bg(d2d, &layout, (s16, len16), (body_r.x, draw_y), t.control_active.with_alpha(0.85), 2.0);
    }
    for (s16, len16, seed) in find_hash_tag_spans(&st.editor_text) {
        draw_range_bg(d2d, &layout, (s16, len16), (body_r.x, draw_y), t.tag_color(seed).with_alpha(if t.is_light { 0.16 } else { 0.18 }), 2.5);
    }
    for (s16, len16) in find_bracket_spans(&st.editor_text) {
        let _ = draw_range_underline(d2d, &layout, s16, len16, body_r.x, draw_y, t.settings_accent.with_alpha(0.68));
    }

    // Selection highlight
    let (sa, sb) = if st.caret < st.sel_anchor { (st.caret, st.sel_anchor) } else { (st.sel_anchor, st.caret) };
    if sa != sb {
        let s16 = char_to_utf16(&st.editor_text, sa);
        let e16 = char_to_utf16(&st.editor_text, sb);
        draw_range_bg(d2d, &layout, (s16, e16 - s16), (body_r.x, draw_y), t.settings_accent.with_alpha(if t.is_light { 0.24 } else { 0.28 }), 0.0);
    }

    if st.editor_text.is_empty() && st.ime_composing.is_empty() {
        d2d.draw_text("Start writing...   Type / for commands, # for tags, [[ to link", Rect::new(body_r.x, body_r.y, body_r.w, 28.0), size, t.text_dim, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, false));
    } else if !st.editor_text.is_empty() {
        d2d.draw_layout(&layout, body_r.x, draw_y, t.text_bright);
    }

    // Spellcheck wavy underlines
    if st.cfg.spellcheck_enabled && !st.spell.cached_errors.is_empty() {
        let err_col = Rgba::rgb(218, 86, 86).with_alpha(0.9);
        for err in &st.spell.cached_errors {
            let mut count = 0u32;
            unsafe {
                let _ = layout.HitTestTextRange(err.start_u16, err.len_u16, body_r.x, draw_y, None, &mut count);
                if count > 0 {
                    let mut metrics = vec![DWRITE_HIT_TEST_METRICS::default(); count as usize];
                    if layout.HitTestTextRange(err.start_u16, err.len_u16, body_r.x, draw_y, Some(&mut metrics), &mut count).is_ok() {
                        for m in metrics.iter().take(count as usize) {
                            if m.top + m.height >= body_r.y - 4.0 && m.top <= body_r.y + body_r.h + 4.0 {
                                d2d.draw_squiggly_underline(m.left, m.top + m.height - 2.0, m.width, err_col);
                            }
                        }
                    }
                }
            }
        }
    }

    // Caret + IME preview + Tab ghost suggestion
    let c16 = char_to_utf16(&st.editor_text, st.caret);
    let mut px = 0.0f32;
    let mut py = 0.0f32;
    let mut hm = DWRITE_HIT_TEST_METRICS::default();
    let ok = unsafe { layout.HitTestTextPosition(c16, false, &mut px, &mut py, &mut hm).is_ok() };
    let (cx, cy, ch) = if ok {
        (body_r.x + px, draw_y + py, hm.height.max(size * 1.25))
    } else {
        (body_r.x, draw_y, size * 1.25)
    };

    let auto_popup = current_autocomplete(st);

    if !st.ime_composing.is_empty() {
        let iw = (st.ime_composing.chars().count() as f32 * size * 0.62 + 8.0).clamp(18.0, body_r.w);
        d2d.fill_rect(cx, cy, iw, ch, t.control_active);
        d2d.draw_text(&st.ime_composing, Rect::new(cx + 2.0, cy, iw, ch), size, t.title_text, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, false));
        d2d.draw_line(cx, cy + ch - 1.0, cx + iw, cy + ch - 1.0, t.title_text, 1.2);
    } else if auto_popup.is_none() {
        if let Some(ghost) = st.active_ghost {
            let gx = if st.editor_text.is_empty() { body_r.x } else { cx + 2.0 };
            let gy = if st.editor_text.is_empty() { body_r.y + 26.0 } else { cy };
            let label = format!("{ghost}   [Tab]");
            let gw = (label.chars().count() as f32 * size * 0.56 + 10.0).clamp(60.0, (body_r.x + body_r.w - gx).max(60.0));
            let gr = Rect::new(gx, gy, gw, ch);
            let hov = st.is_hovered(gr);
            if hov {
                d2d.fill_rounded(gr.x - 2.0, gr.y, gr.w + 4.0, gr.h, 2.0, t.control_bg.with_alpha(0.75));
            }
            d2d.draw_text(&label, Rect::new(gr.x, gr.y, gr.w, gr.h), (size - 0.5).max(11.0), if hov { t.title_text } else { t.text_dim.with_alpha(0.72) }, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, false));
            st.push_hit(gr, HitAction::AcceptGhostSuggestion);
        }
    }

    if st.input_focus == InputFocus::Editor && (st.caret_blink_at.elapsed().as_millis() / 530).is_multiple_of(2) {
        d2d.fill_rect(cx, cy + 1.0, 1.6, ch - 2.0, t.title_text);
    }

    d2d.pop_clip();
    draw_chapter_nav(d2d, st, area, eff_book, prev_ch, next_ch);

    // Draw inline autocomplete popup near the caret (above body clip).
    if let Some((_trig, items)) = auto_popup {
        let row_h = 25.0;
        let pw = 256.0;
        let ph = items.len() as f32 * row_h + 8.0;
        let p_x = cx.clamp(area.x + 12.0, (area.x + area.w - pw - 12.0).max(area.x + 12.0));
        let p_y = if cy + ch + ph + 8.0 <= area.y + area.h {
            cy + ch + 4.0
        } else {
            (cy - ph - 4.0).max(area.y + 44.0)
        };
        let pr = Rect::new(p_x, p_y, pw, ph);
        st.popup_rect = pr;
        let sel = st.popup_selected.min(items.len().saturating_sub(1));
        d2d.fill_rounded(pr.x, pr.y, pr.w, pr.h, 2.0, t.top_bg.with_alpha(0.98));
        d2d.stroke_rounded(Rect::new(pr.x, pr.y, pr.w, pr.h), 2.0, t.border_focus, 1.0);
        for (i, item) in items.iter().enumerate() {
            let rr = Rect::new(pr.x + 4.0, pr.y + 4.0 + i as f32 * row_h, pr.w - 8.0, row_h);
            let is_sel = i == sel || st.is_hovered(rr);
            if is_sel {
                d2d.fill_rounded(rr.x, rr.y, rr.w, rr.h, 2.0, t.control_active);
            }
            d2d.draw_ui_text(&item.label, Rect::new(rr.x + 8.0, rr.y, rr.w - 92.0, rr.h), 11.0, if is_sel { t.text_bright } else { t.text_muted }, crate::ui::d2d::TextStyle::new(i == sel, TextAlign::Left, true));
            d2d.draw_ui_text(&item.detail, Rect::new(rr.x + rr.w - 84.0, rr.y, 76.0, rr.h), 9.8, t.text_dim, crate::ui::d2d::TextStyle::new(false, TextAlign::Right, true));
            st.push_hit(rr, HitAction::ApplyAutocomplete(i));
        }
    } else {
        st.popup_rect = Rect::new(-200.0, -200.0, 0.0, 0.0);
    }

    draw_toolbar_popover(d2d, st, area);
}

fn apply_rich_style_ranges(layout: &IDWriteTextLayout, rich: &RichLine) {
    let mono = HSTRING::from("Cascadia Mono");
    unsafe {
        for sp in &rich.spans {
            if sp.len_u16 == 0 {
                continue;
            }
            let range = DWRITE_TEXT_RANGE {
                startPosition: sp.start_u16,
                length: sp.len_u16,
            };
            match &sp.style {
                SpanStyle::Bold => {
                    let _ = layout.SetFontWeight(DWRITE_FONT_WEIGHT_SEMI_BOLD, range);
                }
                SpanStyle::Italic => {
                    let _ = layout.SetFontStyle(DWRITE_FONT_STYLE_ITALIC, range);
                }
                SpanStyle::Strike => {
                    let _ = layout.SetStrikethrough(true, range);
                }
                SpanStyle::Code => {
                    let _ = layout.SetFontFamilyName(&mono, range);
                }
                SpanStyle::Link { .. } | SpanStyle::Tag { .. } => {
                    let _ = layout.SetFontWeight(DWRITE_FONT_WEIGHT_SEMI_BOLD, range);
                }
                SpanStyle::Highlight | SpanStyle::Color(_) => {}
            }
        }
    }
}

fn draw_rich_layout(
    d2d: &mut D2d,
    st: &mut AppState,
    text: &str,
    bounds: (f32, f32, f32),
    size: f32,
    base_col: Rgba,
    flags: (bool, bool, bool),
) -> f32 {
    draw_rich_layout_aligned(d2d, st, text, bounds, size, base_col, (flags.0, flags.1, flags.2, ColAlign::Left))
}

fn draw_rich_layout_aligned(
    d2d: &mut D2d,
    st: &mut AppState,
    text: &str,
    bounds: (f32, f32, f32),
    size: f32,
    base_col: Rgba,
    style: (bool, bool, bool, ColAlign),
) -> f32 {
    let (x, y, max_w) = bounds;
    let (bold, italic, strike_all, align) = style;
    let t = st.theme.clone();
    let rich = parse_inline_rich(text);
    let wide: Vec<u16> = rich.plain.encode_utf16().collect();
    if wide.is_empty() {
        return size * 1.35;
    }
    let Some(layout) = d2d.create_layout(&wide, max_w.max(20.0), 4_000.0, size, bold, italic) else {
        return size * 1.35;
    };
    unsafe {
        let ta = match align {
            ColAlign::Left => windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_ALIGNMENT_LEADING,
            ColAlign::Center => windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_ALIGNMENT_CENTER,
            ColAlign::Right => windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_ALIGNMENT_TRAILING,
        };
        let _ = layout.SetTextAlignment(ta);
    }
    apply_rich_style_ranges(&layout, &rich);
    if strike_all {
        unsafe {
            let _ = layout.SetStrikethrough(true, DWRITE_TEXT_RANGE { startPosition: 0, length: wide.len() as u32 });
        }
    }

    // Background washes for highlight, inline code, and color-graded tags.
    for sp in &rich.spans {
        match &sp.style {
            SpanStyle::Highlight => {
                draw_range_bg(d2d, &layout, (sp.start_u16, sp.len_u16), (x, y), t.settings_accent.with_alpha(if t.is_light { 0.28 } else { 0.24 }), 1.5);
            }
            SpanStyle::Code => {
                draw_range_bg(d2d, &layout, (sp.start_u16, sp.len_u16), (x, y), t.control_active.with_alpha(if t.is_light { 0.85 } else { 0.92 }), 2.5);
            }
            SpanStyle::Tag { name } => {
                let tc = t.tag_color(hash_tag_seed(name));
                draw_range_bg(d2d, &layout, (sp.start_u16, sp.len_u16), (x, y), tc.with_alpha(if t.is_light { 0.16 } else { 0.20 }), 3.0);
            }
            _ => {}
        }
    }

    // Per-span foreground brushes (Direct2D uses the drawing effect brush on IDWriteTextLayout).
    unsafe {
        for sp in &rich.spans {
            let fg = match &sp.style {
                SpanStyle::Code => Some(if t.is_light { Rgba::rgb(154, 48, 86) } else { Rgba::rgb(166, 206, 242) }),
                SpanStyle::Link { .. } => Some(t.settings_accent),
                SpanStyle::Tag { name } => Some(t.tag_color(hash_tag_seed(name))),
                SpanStyle::Color(cname) => Some(t.inline_color(cname)),
                _ => None,
            };
            if let Some(col) = fg {
                if let Ok(br) = d2d.rt.CreateSolidColorBrush(&col.d2d(), None) {
                    let _ = layout.SetDrawingEffect(&br, DWRITE_TEXT_RANGE { startPosition: sp.start_u16, length: sp.len_u16 });
                }
            }
        }
    }

    d2d.draw_layout(&layout, x, y, base_col);

    // Interactive underline hits for [[wikilinks]].
    for sp in &rich.spans {
        if let SpanStyle::Link { target } = &sp.style {
            let rects = draw_range_underline(d2d, &layout, sp.start_u16, sp.len_u16, x, y, t.settings_accent.with_alpha(0.7));
            if let Some(resolved) = st.vault.resolve_wikilink(target) {
                for r in rects {
                    st.push_hit(r, HitAction::OpenNote(resolved.clone()));
                }
            }
        }
    }

    let mut lm = windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_METRICS::default();
    let _ = unsafe { layout.GetMetrics(&mut lm) };
    lm.height.max(size * 1.35)
}

fn draw_properties_card(d2d: &mut D2d, props: &[PropertyEntry], t: &Theme, x: f32, y: f32, w: f32) -> f32 {
    let pad = 12.0;
    let key_w = 124.0;
    let row_h = 24.0;
    let mut inner_h = 26.0; // header

    // Pre-calculate wrapped tag pill heights.
    let val_w = (w - key_w - pad * 2.0 - 12.0).max(80.0);
    let mut row_heights = Vec::with_capacity(props.len());
    for p in props {
        if let PropValue::List(items) = &p.value {
            if items.is_empty() {
                row_heights.push(row_h);
                continue;
            }
            let mut rx = 0.0f32;
            let mut lines = 1usize;
            for item in items {
                let pw = (item.chars().count() as f32 * 6.4 + 16.0).clamp(32.0, val_w);
                if rx > 0.0 && rx + pw > val_w {
                    lines += 1;
                    rx = 0.0;
                }
                rx += pw + 6.0;
            }
            row_heights.push((lines as f32 * 22.0 + 4.0).max(row_h));
        } else {
            row_heights.push(row_h);
        }
    }
    for h in &row_heights {
        inner_h += *h;
    }
    inner_h += 6.0;

    d2d.fill_rounded(x, y, w, inner_h, 2.0, t.card_bg());
    d2d.stroke_rounded(Rect::new(x, y, w, inner_h), 2.0, t.divider, 1.0);
    d2d.draw_ui_text("PROPERTIES", Rect::new(x + pad, y + 6.0, w - pad * 2.0, 16.0), 9.5, t.text_dim, crate::ui::d2d::TextStyle::new(true, TextAlign::Left, true));

    let mut ry = y + 24.0;
    for (p, rh) in props.iter().zip(row_heights) {
        d2d.draw_line(x + pad, ry, x + w - pad, ry, t.divider.with_alpha(0.65), 1.0);
        draw_prop_icon(d2d, p.is_tags, &p.value, x + pad + 7.0, ry + 12.0, t.text_dim);
        d2d.draw_ui_text(&p.key, Rect::new(x + pad + 20.0, ry, key_w - 22.0, row_h), 10.6, t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));

        let vx = x + pad + key_w;
        match &p.value {
            PropValue::List(items) => {
                let mut px = vx;
                let mut py = ry + 3.0;
                for item in items {
                    let pw = (item.chars().count() as f32 * 6.4 + 16.0).clamp(32.0, val_w);
                    if px > vx && px + pw > vx + val_w {
                        py += 22.0;
                        px = vx;
                    }
                    let pc = if p.is_tags {
                        t.tag_color(hash_tag_seed(item))
                    } else {
                        t.settings_accent
                    };
                    d2d.fill_rounded(px, py, pw, 19.0, 9.5, pc.with_alpha(if t.is_light { 0.14 } else { 0.17 }));
                    d2d.stroke_rounded(Rect::new(px, py, pw, 19.0), 9.5, pc.with_alpha(0.42), 1.0);
                    d2d.draw_ui_text(item, Rect::new(px + 5.0, py, pw - 10.0, 19.0), 9.8, pc, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
                    px += pw + 6.0;
                }
            }
            PropValue::Bool(b) => {
                let label = if *b { "true" } else { "false" };
                let col = if *b { t.inline_color("green") } else { t.text_dim };
                d2d.draw_ui_text(label, Rect::new(vx, ry, val_w, row_h), 10.8, col, crate::ui::d2d::TextStyle::new(true, TextAlign::Left, true));
            }
            PropValue::Date(s) => {
                d2d.draw_ui_text(s, Rect::new(vx, ry, val_w, row_h), 10.8, t.playing_time, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
            }
            PropValue::Number(s) => {
                d2d.draw_ui_text(s, Rect::new(vx, ry, val_w, row_h), 10.8, t.inline_color("amber"), crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
            }
            PropValue::Text(s) => {
                d2d.draw_ui_text(s, Rect::new(vx, ry, val_w, row_h), 10.8, t.text_bright, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
            }
        }
        ry += rh;
    }

    inner_h + 14.0
}

fn draw_code_block(d2d: &mut D2d, lang: &str, lines: &[String], t: &Theme, bounds: (f32, f32, f32), size: f32) -> f32 {
    let (x, y, w) = bounds;
    let hdr_h = 22.0;
    let lh = (size - 1.5).max(11.0) * 1.48;
    let body_h = (lines.len().max(1) as f32 * lh) + 14.0;
    let total_h = hdr_h + body_h;
    let code_size = (size - 1.8).max(10.8);

    d2d.fill_rounded(x, y, w, total_h, 2.0, t.code_bg());
    d2d.stroke_rounded(Rect::new(x, y, w, total_h), 2.0, t.divider, 1.0);
    d2d.fill_rect(x + 1.0, y + 1.0, (w - 2.0).max(1.0), hdr_h - 1.0, t.control_bg.with_alpha(0.7));
    d2d.draw_line(x, y + hdr_h, x + w, y + hdr_h, t.divider, 1.0);
    let badge = if lang.is_empty() { "CODE".to_string() } else { lang.to_ascii_uppercase() };
    d2d.draw_ui_text(&badge, Rect::new(x + 10.0, y, w - 20.0, hdr_h), 9.4, t.text_dim, crate::ui::d2d::TextStyle::new(true, TextAlign::Left, true));
    d2d.push_clip(x + 1.0, y + hdr_h, (w - 2.0).max(1.0), body_h);

    let mut cy = y + hdr_h + 7.0;
    for line in lines {
        let toks = tokenize_code_line(line, lang);
        let full = line.clone();
        let wide: Vec<u16> = full.encode_utf16().collect();
        if !wide.is_empty() {
            if let Some(fmt) = d2d.format_with_family("Cascadia Mono", code_size, crate::ui::d2d::FontSpec::new(false, false, false, TextAlign::Left, true)) {
                if let Ok(layout) = unsafe { d2d.dwrite.CreateTextLayout(&wide, &fmt, (w - 20.0).max(40.0), lh) } {
                    let mut pos16 = 0u32;
                    for (seg, kind) in toks {
                        let len16 = seg.encode_utf16().count() as u32;
                        let col = match kind {
                            CodeTokenKind::Keyword => t.inline_color("purple"),
                            CodeTokenKind::StringLit => t.inline_color("green"),
                            CodeTokenKind::Comment => t.text_dim,
                            CodeTokenKind::Number => t.inline_color("amber"),
                            CodeTokenKind::TypeName => t.inline_color("blue"),
                            CodeTokenKind::Plain => t.text_bright,
                        };
                        if len16 > 0 {
                            unsafe {
                                if let Ok(br) = d2d.rt.CreateSolidColorBrush(&col.d2d(), None) {
                                    let _ = layout.SetDrawingEffect(&br, DWRITE_TEXT_RANGE { startPosition: pos16, length: len16 });
                                }
                            }
                        }
                        pos16 += len16;
                    }
                    d2d.draw_layout(&layout, x + 10.0, cy, t.text_bright);
                }
            }
        }
        cy += lh;
    }
    d2d.pop_clip();

    total_h + 12.0
}

fn draw_diagram_block(
    d2d: &mut D2d,
    direction: DiagramDir,
    nodes: &[DiagramNode],
    edges: &[DiagramEdge],
    t: &Theme,
    bounds: (f32, f32, f32),
) -> f32 {
    let (x, y, w) = bounds;
    // Layered topological layout supporting TopDown and LeftRight flows, subgraphs, and edge labels.
    let mut depth: HashMap<&str, usize> = HashMap::new();
    for n in nodes {
        depth.insert(n.id.as_str(), 0);
    }
    for _ in 0..nodes.len() {
        let mut changed = false;
        for e in edges {
            let d_from = *depth.get(e.from.as_str()).unwrap_or(&0);
            let d_to = *depth.get(e.to.as_str()).unwrap_or(&0);
            if d_from + 1 > d_to && d_from + 1 < nodes.len() {
                depth.insert(e.to.as_str(), d_from + 1);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    let max_d = depth.values().copied().max().unwrap_or(0);
    let mut layers: Vec<Vec<&DiagramNode>> = vec![Vec::new(); max_d + 1];
    for n in nodes {
        layers[*depth.get(n.id.as_str()).unwrap_or(&0)].push(n);
    }

    let hdr_h = 22.0;
    let pad_x = 18.0;
    let pad_top = 20.0;
    let pad_bot = 22.0;
    let mut pos: HashMap<&str, Rect> = HashMap::new();

    // Group order preserved from diagram definition for clean non-overlapping subgraph lanes.
    let mut group_order: Vec<&str> = Vec::new();
    for n in nodes {
        if let Some(ref g) = n.group {
            if !group_order.contains(&g.as_str()) {
                group_order.push(g.as_str());
            }
        }
    }
    let has_groups = !group_order.is_empty();

    let body_h = match direction {
        DiagramDir::TopDown if group_order.len() >= 2 => {
            // Place each subgraph in its own horizontal lane so group boxes never collide.
            let lane_gap = 20.0;
            let lane_cnt = group_order.len();
            let lane_w = ((w - pad_x * 2.0 - lane_gap * (lane_cnt - 1) as f32) / lane_cnt as f32).max(110.0);
            let mut max_bottom = y + hdr_h + pad_top;
            let box_h = 34.0;
            let row_gap = 26.0;
            for (li, gname) in group_order.iter().enumerate() {
                let lx0 = x + pad_x + li as f32 * (lane_w + lane_gap);
                let g_nodes: Vec<&DiagramNode> = nodes.iter().filter(|n| n.group.as_deref() == Some(*gname)).collect();
                let mut g_layers: Vec<Vec<&DiagramNode>> = vec![Vec::new(); max_d + 1];
                for gn in g_nodes {
                    g_layers[*depth.get(gn.id.as_str()).unwrap_or(&0)].push(gn);
                }
                let mut ly = y + hdr_h + pad_top + 14.0;
                for layer in g_layers.into_iter().filter(|l| !l.is_empty()) {
                    let n_cnt = layer.len().max(1);
                    let inner_gap = 8.0;
                    let bw = ((lane_w - 18.0 - inner_gap * (n_cnt - 1) as f32) / n_cnt as f32).clamp(62.0, lane_w - 18.0);
                    let rw = bw * n_cnt as f32 + inner_gap * (n_cnt - 1) as f32;
                    let mut bx = lx0 + (lane_w - rw) * 0.5;
                    for node in layer {
                        pos.insert(node.id.as_str(), Rect::new(bx, ly, bw, box_h));
                        bx += bw + inner_gap;
                    }
                    max_bottom = max_bottom.max(ly + box_h);
                    ly += box_h + row_gap;
                }
            }
            // Place any ungrouped nodes below the lanes centered.
            let ungrouped: Vec<&DiagramNode> = nodes.iter().filter(|n| n.group.is_none()).collect();
            if !ungrouped.is_empty() {
                let ly = max_bottom + 28.0;
                let n_cnt = ungrouped.len().max(1);
                let gap = 14.0;
                let bw = ((w - pad_x * 2.0 - gap * (n_cnt - 1) as f32) / n_cnt as f32).clamp(78.0, 210.0);
                let rw = bw * n_cnt as f32 + gap * (n_cnt - 1) as f32;
                let mut bx = x + (w - rw) * 0.5;
                for node in ungrouped {
                    pos.insert(node.id.as_str(), Rect::new(bx, ly, bw, box_h));
                    bx += bw + gap;
                }
                max_bottom = ly + box_h;
            }
            (max_bottom - (y + hdr_h + pad_top)).max(box_h)
        }
        DiagramDir::TopDown => {
            let box_h = 34.0;
            let row_gap = 36.0;
            let mut ly = y + hdr_h + pad_top + if has_groups { 12.0 } else { 0.0 };
            let mut max_bottom = ly;
            for layer in &layers {
                let n_cnt = layer.len().max(1);
                let gap = 14.0;
                let box_w = ((w - pad_x * 2.0 - gap * (n_cnt - 1) as f32) / n_cnt as f32).clamp(78.0, 210.0);
                let total_rw = box_w * n_cnt as f32 + gap * (n_cnt - 1) as f32;
                let mut lx = x + (w - total_rw) * 0.5;
                for node in layer {
                    pos.insert(node.id.as_str(), Rect::new(lx, ly, box_w, box_h));
                    lx += box_w + gap;
                }
                max_bottom = ly + box_h;
                ly += box_h + row_gap;
            }
            (max_bottom - (y + hdr_h + pad_top)).max(box_h)
        }
        DiagramDir::LeftRight => {
            let max_rows = layers.iter().map(|l| l.len()).max().unwrap_or(1).max(1);
            let box_h = 34.0;
            let row_gap = 16.0;
            let col_cnt = layers.len().max(1);
            let col_gap = 28.0;
            let box_w = ((w - pad_x * 2.0 - col_gap * (col_cnt - 1) as f32) / col_cnt as f32).clamp(74.0, 176.0);
            let total_cw = box_w * col_cnt as f32 + col_gap * (col_cnt - 1) as f32;
            let mut lx = x + (w - total_cw) * 0.5;
            let content_h = max_rows as f32 * box_h + max_rows.saturating_sub(1) as f32 * row_gap;
            for layer in &layers {
                let col_h = layer.len() as f32 * box_h + layer.len().saturating_sub(1) as f32 * row_gap;
                let mut ly = y + hdr_h + pad_top + (content_h - col_h) * 0.5;
                for node in layer {
                    pos.insert(node.id.as_str(), Rect::new(lx, ly, box_w, box_h));
                    ly += box_h + row_gap;
                }
                lx += box_w + col_gap;
            }
            content_h
        }
    };

    let group_extra = if has_groups { 12.0 } else { 0.0 };
    let total_h = hdr_h + pad_top + body_h + pad_bot + group_extra;

    d2d.fill_rounded(x, y, w, total_h, 3.0, t.code_bg());
    d2d.stroke_rounded(Rect::new(x, y, w, total_h), 3.0, t.divider, 1.0);
    d2d.fill_rect(x + 1.0, y + 1.0, (w - 2.0).max(1.0), hdr_h - 1.0, t.control_bg.with_alpha(0.75));
    d2d.draw_line(x, y + hdr_h, x + w, y + hdr_h, t.divider, 1.0);
    let badge = if direction == DiagramDir::LeftRight { "DIAGRAM · LR" } else { "DIAGRAM" };
    d2d.draw_ui_text(badge, Rect::new(x + 10.0, y, w - 20.0, hdr_h), 9.2, t.text_dim, crate::ui::d2d::TextStyle::new(true, TextAlign::Left, true));

    // Subtle subgraph group containers behind child nodes.
    for (gi, gname) in group_order.iter().enumerate() {
        let mut min_x = f32::MAX;
        let mut min_y = f32::MAX;
        let mut max_x = f32::MIN;
        let mut max_y = f32::MIN;
        for n in nodes {
            if n.group.as_deref() == Some(*gname) {
                if let Some(r) = pos.get(n.id.as_str()) {
                    min_x = min_x.min(r.x);
                    min_y = min_y.min(r.y);
                    max_x = max_x.max(r.x + r.w);
                    max_y = max_y.max(r.y + r.h);
                }
            }
        }
        if min_x < max_x {
            let gc = t.tag_color(gi);
            let gx = (min_x - 8.0).max(x + 8.0);
            let gy = (min_y - 16.0).max(y + hdr_h + 4.0);
            let gw = (max_x + 8.0).min(x + w - 8.0) - gx;
            let gh = (max_y + 8.0).min(y + total_h - 6.0) - gy;
            d2d.fill_rounded(gx, gy, gw, gh, 4.0, gc.with_alpha(if t.is_light { 0.06 } else { 0.07 }));
            d2d.stroke_rounded(Rect::new(gx, gy, gw, gh), 4.0, gc.with_alpha(0.32), 1.0);
            d2d.draw_ui_text(gname, Rect::new(gx + 7.0, gy + 1.0, (gw - 14.0).max(20.0), 14.0), 8.8, gc.with_alpha(0.88), crate::ui::d2d::TextStyle::new(true, TextAlign::Left, true));
        }
    }

    // Orthogonal stepped connectors underneath node cards for crisp visual routing.
    for e in edges {
        if let (Some(a), Some(b)) = (pos.get(e.from.as_str()), pos.get(e.to.as_str())) {
            let col = t.settings_accent.with_alpha(0.68);
            match direction {
                DiagramDir::TopDown => {
                    let x0 = a.x + a.w * 0.5;
                    let y0 = a.y + a.h;
                    let x1 = b.x + b.w * 0.5;
                    let y1 = b.y;
                    let same_lane_back = y1 <= y0 + 2.0 && (a.x - b.x).abs() > a.w * 0.6;
                    if same_lane_back {
                        // Cross-lane edge: route cleanly through the inter-lane gutter right-to-left (or left-to-right).
                        let (sx, tx) = if b.x >= a.x + a.w {
                            (a.x + a.w, b.x)
                        } else {
                            (a.x, b.x + b.w)
                        };
                        let sy = a.y + a.h * 0.5;
                        let ty = b.y + b.h * 0.5;
                        let mx = (sx + tx) * 0.5;
                        d2d.draw_line(sx, sy, mx, sy, col, 1.3);
                        d2d.draw_line(mx, sy, mx, ty, col, 1.3);
                        d2d.draw_line(mx, ty, tx, ty, col, 1.3);
                        let dir = if tx >= mx { 1.0 } else { -1.0 };
                        d2d.draw_line(tx - 5.2 * dir, ty - 3.6, tx, ty, col, 1.3);
                        d2d.draw_line(tx - 5.2 * dir, ty + 3.6, tx, ty, col, 1.3);
                        if !e.label.is_empty() {
                            let lw = (e.label.chars().count() as f32 * 5.8 + 12.0).clamp(28.0, 120.0);
                            let lx = mx - lw * 0.5;
                            let ly = (sy + ty) * 0.5 - 8.0;
                            d2d.fill_rounded(lx, ly, lw, 15.0, 7.0, t.side_bg);
                            d2d.stroke_rounded(Rect::new(lx, ly, lw, 15.0), 7.0, t.divider, 1.0);
                            d2d.draw_ui_text(&e.label, Rect::new(lx + 4.0, ly, lw - 8.0, 15.0), 8.6, t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
                        }
                    } else {
                        let mid_y = (y0 + y1) * 0.5;
                        if (x0 - x1).abs() < 2.0 {
                            d2d.draw_line(x0, y0, x1, y1, col, 1.3);
                        } else {
                            d2d.draw_line(x0, y0, x0, mid_y, col, 1.3);
                            d2d.draw_line(x0, mid_y, x1, mid_y, col, 1.3);
                            d2d.draw_line(x1, mid_y, x1, y1, col, 1.3);
                        }
                        d2d.draw_line(x1 - 3.6, y1 - 5.2, x1, y1, col, 1.3);
                        d2d.draw_line(x1 + 3.6, y1 - 5.2, x1, y1, col, 1.3);
                        if !e.label.is_empty() {
                            let lw = (e.label.chars().count() as f32 * 5.8 + 12.0).clamp(28.0, 120.0);
                            let lx = (x0 + x1) * 0.5 - lw * 0.5;
                            let ly = mid_y - 8.0;
                            d2d.fill_rounded(lx, ly, lw, 15.0, 7.0, t.side_bg);
                            d2d.stroke_rounded(Rect::new(lx, ly, lw, 15.0), 7.0, t.divider, 1.0);
                            d2d.draw_ui_text(&e.label, Rect::new(lx + 4.0, ly, lw - 8.0, 15.0), 8.6, t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
                        }
                    }
                }
                DiagramDir::LeftRight => {
                    let x0 = a.x + a.w;
                    let y0 = a.y + a.h * 0.5;
                    let x1 = b.x;
                    let y1 = b.y + b.h * 0.5;
                    let mid_x = (x0 + x1) * 0.5;
                    if (y0 - y1).abs() < 2.0 {
                        d2d.draw_line(x0, y0, x1, y1, col, 1.3);
                    } else {
                        d2d.draw_line(x0, y0, mid_x, y0, col, 1.3);
                        d2d.draw_line(mid_x, y0, mid_x, y1, col, 1.3);
                        d2d.draw_line(mid_x, y1, x1, y1, col, 1.3);
                    }
                    d2d.draw_line(x1 - 5.2, y1 - 3.6, x1, y1, col, 1.3);
                    d2d.draw_line(x1 - 5.2, y1 + 3.6, x1, y1, col, 1.3);
                    if !e.label.is_empty() {
                        let lw = (e.label.chars().count() as f32 * 5.8 + 12.0).clamp(28.0, 120.0);
                        let lx = mid_x - lw * 0.5;
                        let ly = (y0 + y1) * 0.5 - 8.0;
                        d2d.fill_rounded(lx, ly, lw, 15.0, 7.0, t.side_bg);
                        d2d.stroke_rounded(Rect::new(lx, ly, lw, 15.0), 7.0, t.divider, 1.0);
                        d2d.draw_ui_text(&e.label, Rect::new(lx + 4.0, ly, lw - 8.0, 15.0), 8.6, t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
                    }
                }
            }
        }
    }

    // Node cards with crisp matte borders.
    for node in nodes {
        if let Some(r) = pos.get(node.id.as_str()) {
            d2d.fill_rounded(r.x, r.y, r.w, r.h, 3.0, t.card_bg());
            d2d.stroke_rounded(Rect::new(r.x, r.y, r.w, r.h), 3.0, t.border_focus, 1.0);
            d2d.draw_ui_text(&node.label, Rect::new(r.x + 6.0, r.y, r.w - 12.0, r.h), 10.0, t.text_bright, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
        }
    }

    total_h + 14.0
}

fn draw_callout(
    d2d: &mut D2d,
    st: &mut AppState,
    kind: &CalloutKind,
    title: &str,
    lines: &[String],
    bounds: (f32, f32, f32),
    size: f32,
) -> f32 {
    let (x, y, w) = bounds;
    let t = st.theme.clone();
    let accent = t.callout_accent(kind);
    let hdr_h = (size + 12.0).max(26.0);
    let body_size = (size - 0.5).max(11.5);
    let body_w = (w - 26.0).max(20.0);

    // Measure wrapped line heights before drawing the backing card so nothing ever overflows.
    let mut body_h = 0.0f32;
    if !lines.is_empty() {
        body_h += 6.0;
        for bl in lines {
            if bl.trim().is_empty() {
                body_h += size * 0.65;
            } else {
                let rich = parse_inline_rich(bl);
                let wide: Vec<u16> = rich.plain.encode_utf16().collect();
                let mut lh = body_size * 1.38;
                if let Some(layout) = d2d.create_layout(&wide, body_w, 2_000.0, body_size, false, false) {
                    apply_rich_style_ranges(&layout, &rich);
                    let mut m = windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_METRICS::default();
                    let _ = unsafe { layout.GetMetrics(&mut m) };
                    lh = lh.max(m.height);
                }
                body_h += lh + 4.0;
            }
        }
        body_h += 6.0;
    }
    let total_h = hdr_h + body_h;

    d2d.fill_rounded(x, y, w, total_h, 2.0, accent.with_alpha(if t.is_light { 0.08 } else { 0.09 }));
    d2d.fill_rect(x, y, w, hdr_h, accent.with_alpha(if t.is_light { 0.11 } else { 0.12 }));
    d2d.fill_rect(x, y, 3.0, total_h, accent);
    draw_callout_icon(d2d, kind, x + 18.0, y + hdr_h * 0.5, accent);
    d2d.draw_ui_text(title, Rect::new(x + 30.0, y, w - 40.0, hdr_h), (size - 1.0).max(11.2), accent, crate::ui::d2d::TextStyle::new(true, TextAlign::Left, true));

    let mut cy = y + hdr_h + 6.0;
    for bl in lines {
        if bl.trim().is_empty() {
            cy += size * 0.65;
        } else {
            let lh = draw_rich_layout(d2d, st, bl, (x + 14.0, cy, body_w), body_size, t.text_bright, (false, false, false));
            cy += lh + 4.0;
        }
    }
    total_h + 10.0
}

fn draw_table(
    d2d: &mut D2d,
    st: &mut AppState,
    table: (&[String], &[Vec<String>], &[ColAlign]),
    bounds: (f32, f32, f32),
    size: f32,
) -> f32 {
    let (headers, rows, aligns) = table;
    let (x, y, w) = bounds;
    let t = st.theme.clone();
    let cols = headers.len().max(1);
    let col_w = w / cols as f32;
    let cell_pad_x = 10.0;
    let cell_pad_y = 8.0;
    let cell_size = (size - 1.2).max(11.0);
    let mut cy = y;

    // Measure wrapped cell height WITH inline rich styling (e.g. monospace code widths).
    let measure_cell = |d2d: &mut D2d, txt: &str, bold: bool| -> f32 {
        let rich = parse_inline_rich(txt);
        let wide: Vec<u16> = rich.plain.encode_utf16().collect();
        if wide.is_empty() {
            return cell_size * 1.45;
        }
        if let Some(layout) = d2d.create_layout(&wide, (col_w - cell_pad_x * 2.0).max(20.0), 800.0, cell_size, bold, false) {
            apply_rich_style_ranges(&layout, &rich);
            let mut m = windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_METRICS::default();
            let _ = unsafe { layout.GetMetrics(&mut m) };
            (m.height + 2.5).max(cell_size * 1.45)
        } else {
            cell_size * 1.45
        }
    };

    let mut hdr_h = cell_size * 1.45 + cell_pad_y * 2.0;
    for h in headers {
        hdr_h = hdr_h.max(measure_cell(d2d, h, true) + cell_pad_y * 2.0);
    }
    d2d.fill_rect(x, cy, w, hdr_h, t.control_bg);
    d2d.stroke_rect(x, cy, w, hdr_h, t.divider, 1.0);
    for (ci, h) in headers.iter().enumerate() {
        let cx = x + ci as f32 * col_w;
        if ci > 0 {
            d2d.draw_line(cx, cy, cx, cy + hdr_h, t.divider, 1.0);
        }
        let al = aligns.get(ci).copied().unwrap_or(ColAlign::Left);
        let _ = draw_rich_layout_aligned(d2d, st, h, (cx + cell_pad_x, cy + cell_pad_y, (col_w - cell_pad_x * 2.0).max(20.0)), cell_size, t.title_text, (true, false, false, al));
    }
    cy += hdr_h;

    for (ri, row) in rows.iter().enumerate() {
        let mut rh = cell_size * 1.45 + cell_pad_y * 2.0;
        for cell in row.iter().take(cols) {
            rh = rh.max(measure_cell(d2d, cell, false) + cell_pad_y * 2.0);
        }
        if ri % 2 == 1 {
            d2d.fill_rect(x, cy, w, rh, t.hover_row_bg);
        }
        d2d.stroke_rect(x, cy, w, rh, t.divider, 1.0);
        for (ci, cell) in row.iter().take(cols).enumerate() {
            let cx = x + ci as f32 * col_w;
            if ci > 0 {
                d2d.draw_line(cx, cy, cx, cy + rh, t.divider, 1.0);
            }
            let al = aligns.get(ci).copied().unwrap_or(ColAlign::Left);
            let _ = draw_rich_layout_aligned(d2d, st, cell, (cx + cell_pad_x, cy + cell_pad_y, (col_w - cell_pad_x * 2.0).max(20.0)), cell_size, t.text_bright, (false, false, false, al));
        }
        cy += rh;
    }

    (cy - y) + 16.0
}

fn draw_live_inline_block(d2d: &mut D2d, st: &mut AppState, range: (usize, usize), bounds: (f32, f32, f32), size: f32) -> f32 {
    let (start_line, end_line) = range;
    let (x, y, w) = bounds;
    let t = st.theme.clone();
    let raw_lines: Vec<&str> = st.editor_text.split('\n').map(|l| l.trim_end_matches('\r')).collect();
    if raw_lines.is_empty() || start_line >= raw_lines.len() {
        return 0.0;
    }
    let last = end_line.min(raw_lines.len().saturating_sub(1));
    let slice_text = raw_lines[start_line..=last].join("\n");
    let display = if slice_text.is_empty() { " " } else { slice_text.as_str() };
    let wide: Vec<u16> = display.encode_utf16().collect();
    let first_trim = raw_lines[start_line].trim_start();
    let is_fenced = first_trim.starts_with("```") || first_trim.starts_with("~~~");
    let fence_lang = if is_fenced {
        first_trim
            .trim_start_matches('`')
            .trim_start_matches('~')
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_ascii_lowercase()
    } else {
        String::new()
    };

    let layout = if is_fenced {
        let code_sz = (size - 1.5).max(11.0);
        let Some(fmt) = d2d.format_with_family("Cascadia Mono", code_sz, crate::ui::d2d::FontSpec::new(false, false, false, TextAlign::Left, false)) else {
            return size * 1.4;
        };
        let Ok(lo) = (unsafe { d2d.dwrite.CreateTextLayout(&wide, &fmt, (w - 20.0).max(40.0), 1_600.0) }) else {
            return size * 1.4;
        };
        // Apply subtle monospace syntax tinting inside active fenced code and Mermaid blocks.
        let mut pos16 = 0u32;
        for (li, raw_l) in raw_lines[start_line..=last].iter().enumerate() {
            let line_len16 = raw_l.encode_utf16().count() as u32;
            let tr = raw_l.trim();
            if li == 0 || tr.starts_with("```") || tr.starts_with("~~~") {
                unsafe {
                    if let Ok(br) = d2d.rt.CreateSolidColorBrush(&t.text_dim.d2d(), None) {
                        let _ = lo.SetDrawingEffect(&br, DWRITE_TEXT_RANGE { startPosition: pos16, length: line_len16 });
                    }
                }
            } else if fence_lang == "mermaid" {
                let col = if tr.starts_with("%%") {
                    t.text_dim
                } else if tr.starts_with("graph ") || tr.starts_with("flowchart ") || tr.starts_with("subgraph ") || tr == "end" {
                    t.inline_color("purple")
                } else if tr.contains("-->") || tr.contains("->") || tr.contains("|") {
                    t.settings_accent
                } else {
                    t.text_bright
                };
                unsafe {
                    if let Ok(br) = d2d.rt.CreateSolidColorBrush(&col.d2d(), None) {
                        let _ = lo.SetDrawingEffect(&br, DWRITE_TEXT_RANGE { startPosition: pos16, length: line_len16 });
                    }
                }
            } else {
                let mut cur16 = pos16;
                for (seg, kind) in tokenize_code_line(raw_l, &fence_lang) {
                    let seg16 = seg.encode_utf16().count() as u32;
                    let col = match kind {
                        CodeTokenKind::Keyword => t.inline_color("purple"),
                        CodeTokenKind::StringLit => t.inline_color("green"),
                        CodeTokenKind::Comment => t.text_dim,
                        CodeTokenKind::Number => t.inline_color("amber"),
                        CodeTokenKind::TypeName => t.inline_color("blue"),
                        CodeTokenKind::Plain => t.text_bright,
                    };
                    if seg16 > 0 {
                        unsafe {
                            if let Ok(br) = d2d.rt.CreateSolidColorBrush(&col.d2d(), None) {
                                let _ = lo.SetDrawingEffect(&br, DWRITE_TEXT_RANGE { startPosition: cur16, length: seg16 });
                            }
                        }
                    }
                    cur16 += seg16;
                }
            }
            pos16 += line_len16 + 1;
        }
        lo
    } else {
        let Some(lo) = d2d.create_layout(&wide, (w - 20.0).max(40.0), 1_600.0, size, false, false) else {
            return size * 1.4;
        };
        lo
    };
    let mut lm = windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_METRICS::default();
    let _ = unsafe { layout.GetMetrics(&mut lm) };
    let h = (lm.height + 12.0).max(size * 1.65);

    d2d.fill_rounded(x - 4.0, y - 2.0, w + 8.0, h, 3.0, if is_fenced { t.code_bg() } else { t.card_bg() });
    d2d.fill_rect(x - 4.0, y - 2.0, 2.5, h, t.settings_accent);
    d2d.stroke_rounded(Rect::new(x - 4.0, y - 2.0, w + 8.0, h), 3.0, t.border_focus.with_alpha(0.55), 1.0);
    d2d.draw_layout(&layout, x + 6.0, y + 4.0, t.text_bright);

    // Map caret within this active block slice.
    let mut block_start_chars = 0usize;
    for seg in st.editor_text.split_inclusive('\n').take(start_line) {
        block_start_chars += seg.chars().count();
    }
    let local_caret = st.caret.saturating_sub(block_start_chars).min(slice_text.chars().count());
    let c16 = char_to_utf16(&slice_text, local_caret);
    let mut px = 0.0f32;
    let mut py = 0.0f32;
    let mut hm = DWRITE_HIT_TEST_METRICS::default();
    let ok = unsafe { layout.HitTestTextPosition(c16, false, &mut px, &mut py, &mut hm).is_ok() };
    let (cx, cy, ch) = if ok {
        (x + 6.0 + px, y + 4.0 + py, hm.height.max(size * 1.25))
    } else {
        (x + 6.0, y + 4.0, size * 1.25)
    };
    if st.input_focus == InputFocus::Editor && (st.caret_blink_at.elapsed().as_millis() / 530).is_multiple_of(2) {
        d2d.fill_rect(cx, cy + 1.0, 1.6, ch - 2.0, t.settings_accent);
    }
    h + 4.0
}

fn draw_reader_ex(d2d: &mut D2d, st: &mut AppState, body_r: Rect, live_mode: bool) {
    let t = st.theme.clone();
    let size = st.cfg.editor_font_size;
    let raw_text = st.editor_text.clone();
    let active_line = if live_mode {
        let cb = char_to_byte(&raw_text, st.caret);
        Some(raw_text[..cb.min(raw_text.len())].matches('\n').count())
    } else {
        None
    };
    let blocks = parse_document(&raw_text);
    let active_path = st.active_note.clone();
    let fm_end_line = if raw_text.starts_with("---\n") || raw_text.starts_with("---\r\n") {
        let after_open = raw_text.find('\n').map(|i| i + 1).unwrap_or(0);
        raw_text[after_open..]
            .find("\n---")
            .map(|rel| raw_text[..after_open + rel + 4].matches('\n').count())
            .unwrap_or(0)
    } else {
        0
    };

    d2d.push_clip(body_r.x - 6.0, body_r.y - 4.0, body_r.w + 12.0, body_r.h + 8.0);
    let mut y = body_r.y - st.editor_scroll;
    let start_y = y;

    for block in blocks {
        let blk_range = match &block {
            Block::Properties(_) => Some((0, fm_end_line)),
            Block::Heading { line_idx, .. } => Some((*line_idx, *line_idx)),
            Block::Callout { line_idx, lines, .. } => Some((*line_idx, line_idx + lines.len())),
            Block::Table { line_idx, rows, .. } => Some((*line_idx, line_idx + 1 + rows.len())),
            Block::CodeBlock { line_idx, lines, .. } => Some((*line_idx, line_idx + lines.len() + 1)),
            Block::Diagram { line_idx, raw_lines, .. } => Some((*line_idx, line_idx + raw_lines.len() + 1)),
            Block::Divider { line_idx } => Some((*line_idx, *line_idx)),
            Block::ImageEmbed { line_idx, .. } => Some((*line_idx, *line_idx)),
            Block::Quote { line_idx, lines, .. } => Some((*line_idx, line_idx + lines.len().saturating_sub(1))),
            Block::TaskItem { line_idx, .. } => Some((*line_idx, *line_idx)),
            Block::BulletItem { line_idx, .. } => Some((*line_idx, *line_idx)),
            Block::NumberedItem { line_idx, .. } => Some((*line_idx, *line_idx)),
            Block::Paragraph { line_idx, lines } => Some((*line_idx, line_idx + lines.len().saturating_sub(1))),
            Block::Blank => None,
        };
        if let (Some(al), Some((ls, le))) = (active_line, blk_range) {
            if al >= ls && al <= le {
                y += draw_live_inline_block(d2d, st, (ls, le), (body_r.x, y, body_r.w), size);
                continue;
            }
        }
        let block_y0 = y;
        let before_hits = st.hit_zones.len();
        match block {
            Block::Blank => {
                y += size * 0.56;
            }
            Block::Properties(props) => {
                y += draw_properties_card(d2d, &props, &t, body_r.x, y, body_r.w);
            }
            Block::Heading { level, text, .. } => {
                let (hsize, col, rule) = match level {
                    1 => (size + 8.0, t.title_text, true),
                    2 => (size + 4.0, t.text_bright, false),
                    3 => (size + 1.5, t.artist_text, false),
                    _ => (size, t.text_muted, false),
                };
                if level == 1 {
                    y += 4.0;
                }
                let lh = draw_rich_layout(d2d, st, &text, (body_r.x, y, body_r.w), hsize, col, (true, false, false));
                y += lh + 6.0;
                if rule {
                    d2d.draw_line(body_r.x, y - 2.0, body_r.x + body_r.w, y - 2.0, t.divider, 1.0);
                    y += 8.0;
                }
            }
            Block::Callout { kind, title, lines, .. } => {
                y += draw_callout(d2d, st, &kind, &title, &lines, (body_r.x, y, body_r.w), size);
            }
            Block::Table { headers, rows, alignments, .. } => {
                y += draw_table(d2d, st, (&headers, &rows, &alignments), (body_r.x, y, body_r.w), size);
            }
            Block::CodeBlock { lang, lines, .. } => {
                y += draw_code_block(d2d, &lang, &lines, &t, (body_r.x, y, body_r.w), size);
            }
            Block::Diagram { direction, nodes, edges, .. } => {
                y += draw_diagram_block(d2d, direction, &nodes, &edges, &t, (body_r.x, y, body_r.w));
            }
            Block::Divider { .. } => {
                d2d.draw_line(body_r.x, y + 7.0, body_r.x + body_r.w, y + 7.0, t.divider, 1.0);
                y += 16.0;
            }
            Block::ImageEmbed { name, .. } => {
                let cache_key = format!(
                    "{}:{name}",
                    st.active_note_entry().map(|n| n.book_slug.as_str()).unwrap_or("")
                );
                if !st.image_cache.contains_key(&cache_key) {
                    let bmp = st
                        .vault
                        .read_attachment_bytes(active_path.as_deref(), &name, &st.book_keys)
                        .and_then(|bytes| d2d.decode_bitmap(&bytes, 720, 420));
                    st.image_cache.insert(cache_key.clone(), bmp);
                }
                let card_w = (body_r.w - 8.0).clamp(160.0, 520.0);
                let card_h = 180.0;
                d2d.fill_rounded(body_r.x, y, card_w, card_h, 2.0, t.control_bg);
                if let Some(Some(bmp)) = st.image_cache.get(&cache_key) {
                    d2d.draw_bitmap(bmp, body_r.x, y, card_w, card_h, 1.0);
                } else {
                    d2d.draw_ui_text(&format!("Missing image: {name}"), Rect::new(body_r.x + 12.0, y, card_w - 24.0, card_h), 11.0, t.text_dim, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
                }
                d2d.stroke_rounded(Rect::new(body_r.x, y, card_w, card_h), 2.0, t.divider, 1.0);
                d2d.draw_ui_text(&name, Rect::new(body_r.x, y + card_h + 3.0, card_w, 16.0), 10.0, t.text_dim, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
                y += card_h + 26.0;
            }
            Block::Quote { lines, .. } => {
                let q_start = y;
                for ql in &lines {
                    if ql.is_empty() {
                        y += size * 0.5;
                    } else {
                        let lh = draw_rich_layout(d2d, st, ql, (body_r.x + 16.0, y, body_r.w - 20.0), size, t.text_muted, (false, true, false));
                        y += lh + 3.0;
                    }
                }
                d2d.fill_rect(body_r.x + 2.0, q_start + 2.0, 2.5, (y - q_start - 4.0).max(12.0), t.settings_accent.with_alpha(0.75));
                y += 6.0;
            }
            Block::TaskItem { checked, indent, text, line_idx } => {
                let ix = (indent as f32 * 8.0).min(48.0);
                let cbr = Rect::new(body_r.x + ix + 2.0, y + 3.0, 14.0, 14.0);
                draw_check_box(d2d, cbr, checked, (t.settings_accent, t.border_focus, t.main_bg));
                st.push_hit(Rect::new(cbr.x - 3.0, cbr.y - 3.0, 20.0, 20.0), HitAction::ToggleTaskCheckbox(line_idx));
                let lh = draw_rich_layout(d2d, st, &text, (body_r.x + ix + 24.0, y, body_r.w - ix - 26.0), size, if checked { t.text_dim } else { t.text_bright }, (false, false, checked));
                y += lh + 4.0;
            }
            Block::BulletItem { indent, text, .. } => {
                let ix = (indent as f32 * 8.0).min(48.0);
                d2d.fill_circle(body_r.x + ix + 7.0, y + size * 0.62, 2.1, t.settings_accent.with_alpha(0.8));
                let lh = draw_rich_layout(d2d, st, &text, (body_r.x + ix + 18.0, y, body_r.w - ix - 20.0), size, t.text_bright, (false, false, false));
                y += lh + 4.0;
            }
            Block::NumberedItem { indent, num, text, .. } => {
                let ix = (indent as f32 * 8.0).min(48.0);
                d2d.draw_ui_text(&format!("{num}."), Rect::new(body_r.x + ix, y, 22.0, size * 1.4), (size - 1.0).max(11.0), t.settings_accent, crate::ui::d2d::TextStyle::new(true, TextAlign::Right, false));
                let lh = draw_rich_layout(d2d, st, &text, (body_r.x + ix + 28.0, y, body_r.w - ix - 30.0), size, t.text_bright, (false, false, false));
                y += lh + 4.0;
            }
            Block::Paragraph { lines, .. } => {
                let joined = lines.join(" ");
                let lh = draw_rich_layout(d2d, st, &joined, (body_r.x, y, body_r.w), size, t.text_bright, (false, false, false));
                y += lh + 6.0;
            }
        }
        // In Live Preview mode, clicking any non-active block jumps the caret into its raw lines.
        if let Some((ls, _)) = blk_range {
            if live_mode && y > body_r.y && block_y0 < body_r.y + body_r.h {
                let ry0 = block_y0.max(body_r.y);
                let ry1 = y.min(body_r.y + body_r.h);
                if ry1 > ry0 + 2.0 {
                    st.hit_zones.insert(
                        before_hits,
                        (Rect::new(body_r.x, ry0, body_r.w, ry1 - ry0), HitAction::JumpEditorToLine(ls)),
                    );
                }
            }
        }
    }

    let total_h = (y - start_y) + 40.0;
    st.editor_max_scroll = (total_h - body_r.h).max(0.0);
    if st.flow.scroll_to_end {
        st.flow.scroll_to_end = false;
        st.editor_scroll = st.editor_max_scroll;
    } else {
        st.editor_scroll = st.editor_scroll.clamp(0.0, st.editor_max_scroll);
    }
    d2d.pop_clip();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf16_conversion_handles_multibyte_text() {
        let s = "বাংলা ok";
        assert_eq!(char_to_utf16(s, 5), 5);
        assert_eq!(utf16_to_char(s, 6), 6);
        assert_eq!(char_to_byte(s, 5), "বাংলা".len());
    }
}

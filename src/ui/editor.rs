use crate::core::templates::ghost_suggestion;
use crate::core::vault::NoteKind;
use crate::ui::d2d::{D2d, TextAlign};
use crate::ui::state::{AppState, EditorMode, HitAction, Rect};
use crate::ui::theme::Rgba;
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FONT_STYLE_ITALIC, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_HIT_TEST_METRICS,
    DWRITE_TEXT_RANGE,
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

fn draw_toolbar(d2d: &mut D2d, st: &mut AppState, area: Rect) {
    let t = st.theme.clone();
    let ty = area.y + 8.0;
    let bh = 22.0;

    let entry = st.active_note_entry().cloned();
    let entry_title = entry
        .as_ref()
        .map(|n| n.title.clone())
        .unwrap_or_else(|| "Untitled".to_string());
    let entry_date = entry.as_ref().map(|n| n.date.clone()).unwrap_or_default();

    let left_x = area.x + 22.0;
    let mut rx = area.x + area.w - 22.0;
    let read_r = Rect::new(rx - 42.0, ty, 42.0, bh);
    rx -= 44.0;
    let chat_on = st.flow.active;
    if st.cfg.flow_enabled {
        let chat_r = Rect::new(rx - 42.0, ty, 42.0, bh);
        rx -= 44.0;
        d2d.fill_rounded(chat_r.x, chat_r.y, chat_r.w, chat_r.h, 2.0, if chat_on { t.control_active } else { t.control_bg });
        d2d.draw_ui_text("Chat", chat_r.x, chat_r.y, chat_r.w, chat_r.h, 10.8, if chat_on { t.text_bright } else { t.text_muted }, chat_on, TextAlign::Center, true);
        st.push_hit(chat_r, HitAction::ToggleChatMode);
        st.push_tip(chat_r, "Toggle Chat / Flow Mode");
    }
    let write_r = Rect::new(rx - 42.0, ty, 42.0, bh);
    rx -= 52.0;

    let w_act = st.editor_mode == EditorMode::Write && !chat_on;
    let r_act = st.editor_mode == EditorMode::Read && !chat_on;
    d2d.fill_rounded(write_r.x, write_r.y, write_r.w, write_r.h, 2.0, if w_act { t.control_active } else { t.control_bg });
    d2d.draw_ui_text("Write", write_r.x, write_r.y, write_r.w, write_r.h, 10.8, if w_act { t.text_bright } else { t.text_muted }, w_act, TextAlign::Center, true);
    d2d.fill_rounded(read_r.x, read_r.y, read_r.w, read_r.h, 2.0, if r_act { t.control_active } else { t.control_bg });
    d2d.draw_ui_text("Read", read_r.x, read_r.y, read_r.w, read_r.h, 10.8, if r_act { t.text_bright } else { t.text_muted }, r_act, TextAlign::Center, true);
    st.push_hit(write_r, HitAction::SetEditorMode(EditorMode::Write));
    st.push_hit(read_r, HitAction::SetEditorMode(EditorMode::Read));

    if w_act {
        let tools: &[(&str, f32, HitAction, &str)] = &[
            ("Save", 34.0, HitAction::SaveNow, "Save (Ctrl+S)"),
            ("Img", 28.0, HitAction::AttachImage, "Attach & Tag Image"),
            ("[[]]", 28.0, HitAction::InsertLink, "Connect Note [[link]]"),
            ("Date", 32.0, HitAction::InsertDate, "Insert Timestamp"),
            ("---", 24.0, HitAction::InsertDivider, "Section Divider"),
            ("☐", 22.0, HitAction::FormatCheck, "Checklist Item"),
            ("1.", 22.0, HitAction::FormatNumbered, "Numbered List"),
            ("•", 20.0, HitAction::FormatBullet, "Bullet List"),
            ("==", 22.0, HitAction::FormatHighlight, "Highlight (Ctrl+H)"),
            ("I", 20.0, HitAction::FormatItalic, "Italic (Ctrl+I)"),
            ("B", 20.0, HitAction::FormatBold, "Bold (Ctrl+B)"),
            ("H2", 24.0, HitAction::FormatH2, "Heading 2"),
            ("H1", 24.0, HitAction::FormatH1, "Heading 1"),
            (">", 20.0, HitAction::FormatQuote, "Quote"),
        ];
        for (lbl, w, act, tip) in tools {
            if rx - *w < left_x + 120.0 {
                break;
            }
            let r = Rect::new(rx - *w, ty, *w, bh);
            let hov = st.is_hovered(r);
            d2d.fill_rounded(r.x, r.y, r.w, r.h, 2.0, if hov { t.control_active } else { t.control_bg });
            d2d.draw_ui_text(lbl, r.x, r.y, r.w, r.h, 10.2, if hov || *lbl == "==" { t.title_text } else { t.text_muted }, *lbl == "B", TextAlign::Center, true);
            st.push_hit(r, act.clone());
            st.push_tip(r, tip);
            rx -= *w + 3.0;
        }
    } else if !entry_date.is_empty() {
        d2d.draw_ui_text(&entry_date, rx - 90.0, ty, 84.0, bh, 11.0, t.playing_time, false, TextAlign::Right, true);
    }

    let title_w = (rx - left_x - 8.0).max(90.0);
    let title_r = Rect::new(left_x - 4.0, ty - 1.0, title_w.min(260.0).max(90.0), bh + 2.0);
    st.title_edit_rect = title_r;
    if st.input_focus == crate::ui::state::InputFocus::TitleEdit {
        d2d.fill_rounded(title_r.x, title_r.y, title_r.w, title_r.h, 2.0, t.control_bg);
        d2d.stroke_rounded(title_r.x, title_r.y, title_r.w, title_r.h, 2.0, t.border_focus, 1.0);
        let caret = if (st.caret_blink_at.elapsed().as_millis() / 530) % 2 == 0 { "|" } else { "" };
        d2d.draw_text(
            &format!("{}{caret}", st.title_edit_text),
            title_r.x + 6.0,
            title_r.y,
            title_r.w - 12.0,
            title_r.h,
            12.2,
            t.text_bright,
            true,
            TextAlign::Left,
            true,
        );
    } else {
        let hov = st.is_hovered(title_r);
        if hov {
            d2d.fill_rounded(title_r.x, title_r.y, title_r.w, title_r.h, 2.0, t.control_hover);
        }
        d2d.draw_text(
            &entry_title,
            left_x,
            ty,
            title_w,
            bh,
            12.5,
            t.title_text,
            true,
            TextAlign::Left,
            true,
        );
        st.push_hit(title_r, HitAction::StartTitleEdit);
        st.push_tip(title_r, "Click to rename chapter");
    }

    d2d.draw_line(area.x + 22.0, area.y + 38.0, area.x + area.w - 22.0, area.y + 38.0, t.divider, 1.0);
}

fn draw_chapter_nav(d2d: &mut D2d, st: &mut AppState, area: Rect, prev_ch: Option<std::path::PathBuf>, next_ch: Option<std::path::PathBuf>) {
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
    d2d.stroke_rounded(pr.x, pr.y, pr.w, pr.h, 2.0, t.divider, 1.0);
    d2d.stroke_rounded(nr.x, nr.y, nr.w, nr.h, 2.0, t.divider, 1.0);
    d2d.draw_ui_text("<", pr.x, pr.y, pr.w, pr.h, 11.5, if prev_ch.is_some() { t.text_bright } else { t.text_dim.with_alpha(0.38) }, false, TextAlign::Center, true);
    d2d.draw_ui_text(">", nr.x, nr.y, nr.w, nr.h, 11.5, if next_ch.is_some() { t.text_bright } else { t.text_dim.with_alpha(0.38) }, false, TextAlign::Center, true);
    if let Some(p) = prev_ch {
        st.push_hit(pr, HitAction::OpenNote(p));
        st.push_tip(pr, "Previous chapter");
    }
    if let Some(n) = next_ch {
        st.push_hit(nr, HitAction::OpenNote(n));
        st.push_tip(nr, "Next chapter");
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

pub fn draw(d2d: &mut D2d, st: &mut AppState, area: Rect, ambient: bool) {
    let t = st.theme.clone();
    d2d.fill_rect(area.x, area.y, area.w, area.h, if ambient { t.main_bg.with_alpha(0.76) } else { t.main_bg });

    let Some(active_entry) = st.active_note_entry().cloned() else {
        st.active_ghost = None;
        d2d.draw_ui_text("Open a note from Home, Books, or Journal.", area.x, area.y, area.w, area.h, 13.0, t.text_dim, false, TextAlign::Center, true);
        return;
    };

    if active_entry.encrypted && !st.is_book_unlocked(&active_entry.book_slug) {
        st.active_ghost = None;
        let cx = area.x + area.w * 0.5;
        let cy = area.y + area.h * 0.45;
        d2d.draw_lock_icon(cx, cy - 26.0, true, t.title_text);
        d2d.draw_text("Book Encrypted", area.x, cy - 8.0, area.w, 26.0, 16.0, t.title_text, true, TextAlign::Center, true);
        d2d.draw_ui_text("Unlock this book to view and edit its chapters in memory.", area.x, cy + 20.0, area.w, 20.0, 11.5, t.text_muted, false, TextAlign::Center, true);
        let br = Rect::new(cx - 64.0, cy + 50.0, 128.0, 28.0);
        d2d.fill_rounded(br.x, br.y, br.w, br.h, 2.0, t.control_active);
        d2d.draw_ui_text("Unlock Book", br.x, br.y, br.w, br.h, 11.5, t.text_bright, true, TextAlign::Center, true);
        st.push_hit(br, HitAction::PromptUnlockBook(active_entry.book_slug));
        return;
    }

    draw_toolbar(d2d, st, area);

    let (prev_ch, next_ch) = st.vault.chapter_neighbors(&active_entry.path);
    let has_nav = prev_ch.is_some() || next_ch.is_some();
    let chat_active = st.flow.active && st.cfg.flow_enabled;
    let chat_bar_h = if chat_active {
        crate::ui::flow_mode::chat_bar_height(&st.flow.draft)
    } else {
        0.0
    };
    let bottom_pad = if chat_active {
        chat_bar_h + 44.0
    } else if has_nav {
        36.0
    } else {
        10.0
    };

    let pad_x = if st.focus_mode { ((area.w - 680.0) * 0.5).max(32.0) } else { 32.0 };
    let body_r = Rect::new(
        area.x + pad_x,
        area.y + 52.0,
        (area.w - pad_x * 2.0).max(160.0),
        (area.h - 52.0 - bottom_pad).max(80.0),
    );
    st.editor_rect = body_r;

    if chat_active || st.editor_mode == EditorMode::Read {
        st.active_ghost = None;
        draw_reader(d2d, st, body_r);
        if chat_active {
            crate::ui::flow_mode::draw_chat_overlay(d2d, st, area, chat_bar_h);
        } else {
            draw_chapter_nav(d2d, st, area, prev_ch, next_ch);
        }
        return;
    }

    // Spellcheck results are refreshed outside Direct2D BeginDraw/EndDraw to avoid COM re-entrancy.
    // Compute inline ghost suggestion when templates are enabled.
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
        return;
    };

    let mut lm = windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_METRICS::default();
    let _ = unsafe { layout.GetMetrics(&mut lm) };
    let total_h = lm.height + 44.0;
    st.editor_max_scroll = (total_h - body_r.h).max(0.0);
    st.editor_scroll = st.editor_scroll.clamp(0.0, st.editor_max_scroll);

    let draw_y = body_r.y - st.editor_scroll;
    d2d.push_clip(body_r.x - 4.0, body_r.y - 4.0, body_r.w + 8.0, body_r.h + 8.0);

    // Highlight ==...== background washes
    for (s16, len16) in find_inline_spans(&st.editor_text, "==") {
        let mut count = 0u32;
        unsafe {
            let _ = layout.HitTestTextRange(s16, len16, body_r.x, draw_y, None, &mut count);
            if count > 0 {
                let mut metrics = vec![DWRITE_HIT_TEST_METRICS::default(); count as usize];
                if layout.HitTestTextRange(s16, len16, body_r.x, draw_y, Some(&mut metrics), &mut count).is_ok() {
                    for m in metrics.iter().take(count as usize) {
                        d2d.fill_rect(m.left, m.top, m.width, m.height, t.settings_accent.with_alpha(if t.is_light { 0.24 } else { 0.20 }));
                    }
                }
            }
        }
    }

    // Subtle accent underline under [[wikilinks]]
    for (s16, len16) in find_bracket_spans(&st.editor_text) {
        let mut count = 0u32;
        unsafe {
            let _ = layout.HitTestTextRange(s16, len16, body_r.x, draw_y, None, &mut count);
            if count > 0 {
                let mut metrics = vec![DWRITE_HIT_TEST_METRICS::default(); count as usize];
                if layout.HitTestTextRange(s16, len16, body_r.x, draw_y, Some(&mut metrics), &mut count).is_ok() {
                    for m in metrics.iter().take(count as usize) {
                        d2d.draw_line(m.left, m.top + m.height - 1.5, m.left + m.width, m.top + m.height - 1.5, t.title_text.with_alpha(0.65), 1.2);
                    }
                }
            }
        }
    }

    // Selection highlight
    let (sa, sb) = if st.caret < st.sel_anchor { (st.caret, st.sel_anchor) } else { (st.sel_anchor, st.caret) };
    if sa != sb {
        let s16 = char_to_utf16(&st.editor_text, sa);
        let e16 = char_to_utf16(&st.editor_text, sb);
        let mut count = 0u32;
        unsafe {
            let _ = layout.HitTestTextRange(s16, e16 - s16, body_r.x, draw_y, None, &mut count);
            if count > 0 {
                let mut metrics = vec![DWRITE_HIT_TEST_METRICS::default(); count as usize];
                if layout.HitTestTextRange(s16, e16 - s16, body_r.x, draw_y, Some(&mut metrics), &mut count).is_ok() {
                    for m in metrics.iter().take(count as usize) {
                        d2d.fill_rect(m.left, m.top, m.width.max(3.0), m.height, t.title_text.with_alpha(if t.is_light { 0.25 } else { 0.28 }));
                    }
                }
            }
        }
    }

    // Editor text or subtle placeholder
    if st.editor_text.is_empty() && st.ime_composing.is_empty() {
        d2d.draw_text("Start writing...", body_r.x, body_r.y, body_r.w, 28.0, size, t.text_dim, false, TextAlign::Left, false);
    } else if !st.editor_text.is_empty() {
        d2d.draw_layout(&layout, body_r.x, draw_y, t.text_bright);
    }

    // Spellcheck red wavy underlines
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

    // Caret + IME composition preview + inline Tab-accept ghost suggestion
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

    if !st.ime_composing.is_empty() {
        let iw = (st.ime_composing.chars().count() as f32 * size * 0.62 + 8.0).clamp(18.0, body_r.w);
        d2d.fill_rect(cx, cy, iw, ch, t.control_active);
        d2d.draw_text(&st.ime_composing, cx + 2.0, cy, iw, ch, size, t.title_text, false, TextAlign::Left, false);
        d2d.draw_line(cx, cy + ch - 1.0, cx + iw, cy + ch - 1.0, t.title_text, 1.2);
    } else if let Some(ghost) = st.active_ghost {
        let gx = if st.editor_text.is_empty() { body_r.x } else { cx + 2.0 };
        let gy = if st.editor_text.is_empty() { body_r.y + 26.0 } else { cy };
        let label = format!("{ghost}   [Tab]");
        let gw = (label.chars().count() as f32 * size * 0.56 + 10.0).clamp(60.0, (body_r.x + body_r.w - gx).max(60.0));
        let gr = Rect::new(gx, gy, gw, ch);
        let hov = st.is_hovered(gr);
        if hov {
            d2d.fill_rounded(gr.x - 2.0, gr.y, gr.w + 4.0, gr.h, 2.0, t.control_bg.with_alpha(0.75));
        }
        d2d.draw_text(&label, gr.x, gr.y, gr.w, gr.h, (size - 0.5).max(11.0), if hov { t.title_text } else { t.text_dim.with_alpha(0.72) }, false, TextAlign::Left, false);
        st.push_hit(gr, HitAction::AcceptGhostSuggestion);
    }

    if st.input_focus == crate::ui::state::InputFocus::Editor {
        let blink = (st.caret_blink_at.elapsed().as_millis() / 530) % 2 == 0;
        if blink {
            d2d.fill_rect(cx, cy + 1.0, 1.6, ch - 2.0, t.title_text);
        }
    }

    let _ = NoteKind::General;
    d2d.pop_clip();
    draw_chapter_nav(d2d, st, area, prev_ch, next_ch);
}

struct ParsedLine {
    plain: String,
    bold: Vec<(u32, u32)>,
    italic: Vec<(u32, u32)>,
    highlight: Vec<(u32, u32)>,
}

fn parse_inline_md(src: &str) -> ParsedLine {
    let mut plain = String::with_capacity(src.len());
    let mut bold = Vec::new();
    let mut italic = Vec::new();
    let mut highlight = Vec::new();
    let mut pos16 = 0u32;
    let mut i = 0usize;

    while i < src.len() {
        let rest = &src[i..];
        if let Some(after) = rest.strip_prefix("**") {
            if let Some(end) = after.find("**") {
                if end > 0 {
                    let inner = &after[..end];
                    let len16 = inner.encode_utf16().count() as u32;
                    bold.push((pos16, len16));
                    plain.push_str(inner);
                    pos16 += len16;
                    i += 2 + end + 2;
                    continue;
                }
            }
        }
        if let Some(after) = rest.strip_prefix("==") {
            if let Some(end) = after.find("==") {
                if end > 0 {
                    let inner = &after[..end];
                    let len16 = inner.encode_utf16().count() as u32;
                    highlight.push((pos16, len16));
                    plain.push_str(inner);
                    pos16 += len16;
                    i += 2 + end + 2;
                    continue;
                }
            }
        }
        if let Some(after) = rest.strip_prefix('*') {
            if let Some(end) = after.find('*') {
                if end > 0 && !after.starts_with(' ') {
                    let inner = &after[..end];
                    let len16 = inner.encode_utf16().count() as u32;
                    italic.push((pos16, len16));
                    plain.push_str(inner);
                    pos16 += len16;
                    i += 1 + end + 1;
                    continue;
                }
            }
        }
        if let Some(after) = rest.strip_prefix("[[") {
            if let Some(end) = after.find("]]") {
                let raw = &after[..end];
                let label = raw.split('|').next_back().unwrap_or(raw).trim();
                let len16 = label.encode_utf16().count() as u32;
                plain.push_str(label);
                pos16 += len16;
                i += 2 + end + 2;
                continue;
            }
        }
        let ch = rest.chars().next().unwrap();
        plain.push(ch);
        pos16 += ch.len_utf16() as u32;
        i += ch.len_utf8();
    }

    ParsedLine { plain, bold, italic, highlight }
}

fn strip_yaml_frontmatter(text: &str) -> &str {
    let trimmed = text.strip_prefix('\u{feff}').unwrap_or(text);
    if !trimmed.starts_with("---\n") && !trimmed.starts_with("---\r\n") {
        return text;
    }
    let after_open = if let Some(r) = trimmed.strip_prefix("---\r\n") { r } else { &trimmed[4..] };
    for (idx, _) in after_open.match_indices("---") {
        let before_ok = idx == 0 || after_open.as_bytes()[idx - 1] == b'\n';
        let tail = &after_open[idx + 3..];
        let after_ok = tail.is_empty() || tail.starts_with('\n') || tail.starts_with("\r\n");
        if before_ok && after_ok {
            return tail.strip_prefix("\r\n").or_else(|| tail.strip_prefix('\n')).unwrap_or(tail);
        }
    }
    text
}

fn draw_reader(d2d: &mut D2d, st: &mut AppState, body_r: Rect) {
    let t = st.theme.clone();
    let size = st.cfg.editor_font_size;
    let raw_text = st.editor_text.clone();
    let text = strip_yaml_frontmatter(&raw_text);
    let active_path = st.active_note.clone();

    d2d.push_clip(body_r.x - 4.0, body_r.y - 4.0, body_r.w + 8.0, body_r.h + 8.0);
    let mut y = body_r.y - st.editor_scroll;
    let start_y = y;
    let mut in_code_block = false;
    let mut callout_title: Option<String> = None;

    for raw in text.lines() {
        let line = raw.trim_end();
        if line.trim_start().starts_with("```") {
            in_code_block = !in_code_block;
            y += 6.0;
            continue;
        }
        if in_code_block {
            let lh = size * 1.38;
            d2d.fill_rect(body_r.x, y, body_r.w, lh + 4.0, t.control_bg.with_alpha(0.75));
            d2d.draw_ui_text(line, body_r.x + 10.0, y + 2.0, body_r.w - 20.0, lh, (size - 1.5).max(11.0), t.artist_text, false, TextAlign::Left, true);
            y += lh + 4.0;
            continue;
        }
        // Callout header: `> [!NOTE] Optional title`
        if let Some(after_q) = line.strip_prefix("> [!") {
            if let Some(end) = after_q.find(']') {
                let kind_tag = after_q[..end].trim().to_ascii_uppercase();
                let custom = after_q[end + 1..].trim();
                let title = if custom.is_empty() { kind_tag } else { custom.to_string() };
                callout_title = Some(title.clone());
                let ch = size + 10.0;
                d2d.fill_rect(body_r.x, y, body_r.w, ch, t.control_bg);
                d2d.fill_rect(body_r.x, y, 3.0, ch, t.settings_accent.with_alpha(0.85));
                d2d.draw_ui_text(&title, body_r.x + 12.0, y, body_r.w - 20.0, ch, (size - 1.0).max(11.5), t.title_text, true, TextAlign::Left, true);
                y += ch;
                continue;
            }
        }
        if callout_title.is_some() {
            if let Some(cbody) = line.strip_prefix("> ") {
                let ch = size * 1.48;
                d2d.fill_rect(body_r.x, y, body_r.w, ch, t.control_bg.with_alpha(0.68));
                d2d.fill_rect(body_r.x, y, 3.0, ch, t.settings_accent.with_alpha(0.85));
                d2d.draw_text(cbody, body_r.x + 12.0, y + 2.0, body_r.w - 22.0, ch, (size - 0.5).max(11.5), t.text_bright, false, TextAlign::Left, false);
                y += ch;
                continue;
            } else {
                callout_title = None;
                y += 6.0;
            }
        }
        if line.trim().is_empty() || line.trim().starts_with("<!--") {
            y += size * 0.72;
            continue;
        }
        if line.trim() == "---" {
            d2d.draw_line(body_r.x, y + 6.0, body_r.x + body_r.w, y + 6.0, t.divider, 1.0);
            y += 16.0;
            continue;
        }
        if let Some(rest) = line.trim().strip_prefix("![[") {
            if let Some(end) = rest.find("]]") {
                let raw_name = rest[..end].trim();
                let img_name = raw_name.split('|').next().unwrap_or(raw_name).trim().to_string();
                let cache_key = format!(
                    "{}:{img_name}",
                    st.active_note_entry().map(|n| n.book_slug.as_str()).unwrap_or("")
                );
                if !st.image_cache.contains_key(&cache_key) {
                    let bmp = st
                        .vault
                        .read_attachment_bytes(active_path.as_deref(), &img_name, &st.book_keys)
                        .and_then(|bytes| d2d.decode_bitmap(&bytes, 720, 420));
                    st.image_cache.insert(cache_key.clone(), bmp);
                }
                let card_w = (body_r.w - 8.0).clamp(160.0, 520.0);
                let card_h = 180.0;
                d2d.fill_rect(body_r.x, y, card_w, card_h, t.control_bg);
                if let Some(Some(bmp)) = st.image_cache.get(&cache_key) {
                    d2d.draw_bitmap(bmp, body_r.x, y, card_w, card_h, 1.0);
                } else {
                    d2d.draw_ui_text(&format!("Missing image: {img_name}"), body_r.x + 12.0, y, card_w - 24.0, card_h, 11.0, t.text_dim, false, TextAlign::Center, true);
                }
                d2d.stroke_rect(body_r.x, y, card_w, card_h, t.divider, 1.0);
                d2d.draw_ui_text(&img_name, body_r.x, y + card_h + 3.0, card_w, 16.0, 10.0, t.text_dim, false, TextAlign::Left, true);
                y += card_h + 26.0;
                continue;
            }
        }

        let (display, lsize, bold, italic, col, x_off, is_quote, is_h1) = if let Some(h) = line.strip_prefix("# ") {
            (h.to_string(), size + 7.0, true, false, t.title_text, 0.0, false, true)
        } else if let Some(h) = line.strip_prefix("## ") {
            (h.to_string(), size + 3.0, true, false, t.text_bright, 0.0, false, false)
        } else if let Some(h) = line.strip_prefix("### ") {
            (h.to_string(), size + 1.0, true, false, t.artist_text, 0.0, false, false)
        } else if let Some(q) = line.strip_prefix("> ") {
            (q.to_string(), size, false, true, t.text_muted, 16.0, true, false)
        } else if let Some(item) = line.strip_prefix("- [x] ").or_else(|| line.strip_prefix("- [X] ")) {
            (format!("☑  {item}"), size, false, false, t.text_muted, 10.0, false, false)
        } else if let Some(item) = line.strip_prefix("- [ ] ") {
            (format!("☐  {item}"), size, false, false, t.text_bright, 10.0, false, false)
        } else if let Some(item) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
            (format!("•  {item}"), size, false, false, t.text_bright, 10.0, false, false)
        } else {
            (line.to_string(), size, false, false, t.text_bright, 0.0, false, false)
        };

        let found_links = crate::core::vault::extract_wikilinks(&display);
        let parsed = parse_inline_md(&display);
        let wide: Vec<u16> = parsed.plain.encode_utf16().collect();
        let max_w = (body_r.w - x_off - 4.0).max(40.0);
        let Some(layout) = d2d.create_layout(&wide, max_w, 4_000.0, lsize, bold, italic) else {
            continue;
        };

        unsafe {
            for (s, len) in &parsed.bold {
                let _ = layout.SetFontWeight(
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    DWRITE_TEXT_RANGE { startPosition: *s, length: *len },
                );
            }
            for (s, len) in &parsed.italic {
                let _ = layout.SetFontStyle(
                    DWRITE_FONT_STYLE_ITALIC,
                    DWRITE_TEXT_RANGE { startPosition: *s, length: *len },
                );
            }
        }

        let mut lm = windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_METRICS::default();
        let _ = unsafe { layout.GetMetrics(&mut lm) };
        let lh = lm.height.max(lsize * 1.35);

        if is_quote {
            d2d.fill_rect(body_r.x + 2.0, y + 2.0, 2.5, lh - 4.0, t.settings_accent.with_alpha(0.75));
        }

        for (s16, len16) in &parsed.highlight {
            if *len16 > 0 {
                let mut count = 0u32;
                unsafe {
                    let _ = layout.HitTestTextRange(*s16, *len16, body_r.x + x_off, y, None, &mut count);
                    if count > 0 {
                        let mut metrics = vec![DWRITE_HIT_TEST_METRICS::default(); count as usize];
                        if layout.HitTestTextRange(*s16, *len16, body_r.x + x_off, y, Some(&mut metrics), &mut count).is_ok() {
                            for m in metrics.iter().take(count as usize) {
                                d2d.fill_rect(m.left - 1.0, m.top, m.width + 2.0, m.height, t.settings_accent.with_alpha(if t.is_light { 0.28 } else { 0.24 }));
                            }
                        }
                    }
                }
            }
        }

        d2d.draw_layout(&layout, body_r.x + x_off, y, col);
        y += lh + 6.0;
        if is_h1 {
            d2d.draw_line(body_r.x, y - 2.0, body_r.x + body_r.w, y - 2.0, t.divider, 1.0);
            y += 6.0;
        }
        if !found_links.is_empty() {
            let mut lx = body_r.x + x_off;
            for lk in found_links {
                if let Some(target) = st.vault.resolve_wikilink(&lk) {
                    let lw = (lk.chars().count() as f32 * 6.8 + 18.0).clamp(50.0, 220.0);
                    let lr = Rect::new(lx, y - 2.0, lw, 20.0);
                    let hov = st.is_hovered(lr);
                    d2d.fill_rounded(lr.x, lr.y, lr.w, lr.h, 2.0, if hov { t.control_active } else { t.control_bg });
                    d2d.draw_ui_text(&format!("→ {lk}"), lr.x + 6.0, lr.y, lr.w - 12.0, lr.h, 10.5, t.title_text, false, TextAlign::Left, true);
                    st.push_hit(lr, HitAction::OpenNote(target));
                    lx += lw + 6.0;
                }
            }
            y += 24.0;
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
    fn parses_inline_markdown_ranges_in_utf16() {
        let p = parse_inline_md("Use **bold**, *italic*, or ==highlight== with [[01-note|Note 1]].");
        assert_eq!(p.plain, "Use bold, italic, or highlight with Note 1.");
        assert_eq!(p.bold, vec![(4, 4)]);
        assert_eq!(p.italic, vec![(10, 6)]);
        assert_eq!(p.highlight, vec![(21, 9)]);
    }
}

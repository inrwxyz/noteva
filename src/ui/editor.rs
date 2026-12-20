use crate::ui::d2d::{D2d, TextAlign};
use crate::ui::state::{AppState, EditorMode, HitAction, Rect};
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

    let entry_title = st
        .active_note_entry()
        .map(|n| n.title.clone())
        .unwrap_or_else(|| "Untitled".to_string());
    let entry_date = st
        .active_note_entry()
        .map(|n| n.date.clone())
        .unwrap_or_default();

    let left_x = area.x + 26.0;
    d2d.draw_text(&entry_title, left_x, ty, (area.w - 390.0).max(80.0), bh, 12.5, t.title_text, true, TextAlign::Left, true);

    // Compact right-aligned editing tools (only shown in Write mode) + Write/Read switch
    let mut rx = area.x + area.w - 24.0;

    let read_r = Rect::new(rx - 44.0, ty, 44.0, bh);
    rx -= 46.0;
    let write_r = Rect::new(rx - 44.0, ty, 44.0, bh);
    rx -= 56.0;

    let w_act = st.editor_mode == EditorMode::Write;
    d2d.fill_rounded(write_r.x, write_r.y, write_r.w, write_r.h, 2.0, if w_act { t.control_active } else { t.control_bg });
    d2d.draw_ui_text("Write", write_r.x, write_r.y, write_r.w, write_r.h, 11.0, if w_act { t.text_bright } else { t.text_muted }, w_act, TextAlign::Center, true);
    d2d.fill_rounded(read_r.x, read_r.y, read_r.w, read_r.h, 2.0, if !w_act { t.control_active } else { t.control_bg });
    d2d.draw_ui_text("Read", read_r.x, read_r.y, read_r.w, read_r.h, 11.0, if !w_act { t.text_bright } else { t.text_muted }, !w_act, TextAlign::Center, true);
    st.push_hit(write_r, HitAction::SetEditorMode(EditorMode::Write));
    st.push_hit(read_r, HitAction::SetEditorMode(EditorMode::Read));

    if w_act {
        let tools: &[(&str, f32, HitAction, &str)] = &[
            ("Save", 36.0, HitAction::SaveNow, "Save (Ctrl+S)"),
            ("Img", 30.0, HitAction::AttachImage, "Attach & Tag Image"),
            ("[[ ]]", 34.0, HitAction::InsertLink, "Connect Note [[link]]"),
            ("Date", 36.0, HitAction::InsertDate, "Insert Timestamp"),
            ("==", 24.0, HitAction::FormatHighlight, "Highlight (Ctrl+H)"),
            ("I", 22.0, HitAction::FormatItalic, "Italic (Ctrl+I)"),
            ("B", 22.0, HitAction::FormatBold, "Bold (Ctrl+B)"),
            ("H2", 26.0, HitAction::FormatH2, "Heading 2"),
            ("H1", 26.0, HitAction::FormatH1, "Heading 1"),
            (">", 22.0, HitAction::FormatQuote, "Quote"),
        ];
        for (lbl, w, act, tip) in tools {
            if rx - w < left_x + 90.0 {
                break;
            }
            let r = Rect::new(rx - *w, ty, *w, bh);
            let hov = st.is_hovered(r);
            d2d.fill_rounded(r.x, r.y, r.w, r.h, 2.0, if hov { t.control_active } else { t.control_bg });
            d2d.draw_ui_text(lbl, r.x, r.y, r.w, r.h, 10.5, if hov || *lbl == "==" { t.title_text } else { t.text_muted }, *lbl == "B", TextAlign::Center, true);
            st.push_hit(r, act.clone());
            st.push_tip(r, tip);
            rx -= *w + 4.0;
        }
    } else if !entry_date.is_empty() {
        d2d.draw_ui_text(&entry_date, rx - 90.0, ty, 84.0, bh, 11.0, t.playing_time, false, TextAlign::Right, true);
    }

    d2d.draw_line(area.x + 22.0, area.y + 38.0, area.x + area.w - 22.0, area.y + 38.0, t.divider, 1.0);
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

    if st.active_note.is_none() {
        d2d.draw_ui_text("Open a note from Home, Books, or Journal.", area.x, area.y, area.w, area.h, 13.0, t.text_dim, false, TextAlign::Center, true);
        return;
    }

    draw_toolbar(d2d, st, area);

    let pad_x = if st.focus_mode { ((area.w - 680.0) * 0.5).max(32.0) } else { 32.0 };
    let body_r = Rect::new(area.x + pad_x, area.y + 52.0, (area.w - pad_x * 2.0).max(160.0), (area.h - 62.0).max(80.0));
    st.editor_rect = body_r;

    if st.editor_mode == EditorMode::Read {
        draw_reader(d2d, st, body_r);
        return;
    }

    let wide: Vec<u16> = st.editor_text.encode_utf16().collect();
    let max_w = (body_r.w - 4.0).max(40.0);
    let size = st.cfg.editor_font_size;
    let Some(layout) = d2d.create_layout(&wide, max_w, 20_000.0, size, false, false) else {
        return;
    };

    let mut lm = windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_METRICS::default();
    let _ = unsafe { layout.GetMetrics(&mut lm) };
    let total_h = lm.height + 40.0;
    st.editor_max_scroll = (total_h - body_r.h).max(0.0);
    st.editor_scroll = st.editor_scroll.clamp(0.0, st.editor_max_scroll);

    let draw_y = body_r.y - st.editor_scroll;
    d2d.push_clip(body_r.x - 4.0, body_r.y - 4.0, body_r.w + 8.0, body_r.h + 8.0);

    // Highlight ==...== background washes directly inside the live editor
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

    // Subtle accent tint under [[wikilinks]]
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

    // Draw placeholder or real text
    if st.editor_text.is_empty() {
        d2d.draw_text("Start writing...", body_r.x, body_r.y, body_r.w, 28.0, size, t.text_dim, false, TextAlign::Left, false);
    } else {
        d2d.draw_layout(&layout, body_r.x, draw_y, t.text_bright);
    }

    // Crisp blinking caret
    if st.input_focus == crate::ui::state::InputFocus::Editor {
        let blink = (st.caret_blink_at.elapsed().as_millis() / 530) % 2 == 0;
        if blink {
            let c16 = char_to_utf16(&st.editor_text, st.caret);
            let mut px = 0.0f32;
            let mut py = 0.0f32;
            let mut hm = DWRITE_HIT_TEST_METRICS::default();
            let ok = unsafe { layout.HitTestTextPosition(c16, false, &mut px, &mut py, &mut hm).is_ok() };
            if ok {
                let ch = hm.height.max(size * 1.25);
                d2d.fill_rect(body_r.x + px, draw_y + py + 1.0, 1.6, ch - 2.0, t.title_text);
            } else {
                d2d.fill_rect(body_r.x, draw_y + 1.0, 1.6, size * 1.25, t.title_text);
            }
        }
    }

    d2d.pop_clip();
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

    ParsedLine {
        plain,
        bold,
        italic,
        highlight,
    }
}

fn draw_reader(d2d: &mut D2d, st: &mut AppState, body_r: Rect) {
    let t = st.theme.clone();
    let size = st.cfg.editor_font_size;
    let text = st.editor_text.clone();

    d2d.push_clip(body_r.x - 4.0, body_r.y - 4.0, body_r.w + 8.0, body_r.h + 8.0);
    let mut y = body_r.y - st.editor_scroll;
    let start_y = y;

    for raw in text.lines() {
        let line = raw.trim_end();
        if line.trim().is_empty() {
            y += size * 0.85;
            continue;
        }
        if let Some(rest) = line.trim().strip_prefix("![[") {
            if let Some(end) = rest.find("]]") {
                let raw_name = rest[..end].trim();
                let img_name = raw_name.split('|').next().unwrap_or(raw_name).trim().to_string();
                if !st.image_cache.contains_key(&img_name) {
                    let bmp = st
                        .vault
                        .attachment_path(&img_name)
                        .and_then(|p| std::fs::read(p).ok())
                        .and_then(|bytes| d2d.decode_bitmap(&bytes, 720, 420));
                    st.image_cache.insert(img_name.clone(), bmp);
                }
                let card_w = (body_r.w - 8.0).clamp(160.0, 520.0);
                let card_h = 180.0;
                d2d.fill_rect(body_r.x, y, card_w, card_h, t.control_bg);
                if let Some(Some(bmp)) = st.image_cache.get(&img_name) {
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
        } else if let Some(q) = line.strip_prefix("> ") {
            (q.to_string(), size, false, true, t.text_muted, 16.0, true, false)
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
    st.editor_scroll = st.editor_scroll.clamp(0.0, st.editor_max_scroll);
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

use crate::core::vault::{active_image_tag_index, count_words, extract_image_tags};
use crate::ui::d2d::{D2d, TextAlign};
use crate::ui::state::{AppState, HitAction, Rect};

pub const SIDE_PANEL_W: f32 = 244.0;

pub fn draw_cover_card(d2d: &mut D2d, st: &AppState, slug: &str, title: &str, sub: &str, r: Rect) {
    let t = &st.theme;
    if let Some(Some(bmp)) = st.cover_cache.get(slug) {
        d2d.draw_bitmap(bmp, r.x, r.y, r.w, r.h, 1.0);
        d2d.fill_linear_gradient(
            r.x,
            r.y + r.h * 0.50,
            r.w,
            r.h * 0.50,
            t.main_bg.with_alpha(0.0),
            t.main_bg.with_alpha(0.84),
            false,
        );
    } else {
        d2d.fill_rect(r.x, r.y, r.w, r.h, t.rail_bg);
        d2d.fill_linear_gradient(
            r.x,
            r.y,
            r.w,
            r.h,
            t.title_text.with_alpha(if t.is_light { 0.16 } else { 0.18 }),
            t.artist_text.with_alpha(if t.is_light { 0.12 } else { 0.16 }),
            true,
        );
        d2d.fill_radial_glow(
            r.x + r.w * 0.25,
            r.y + r.h * 0.22,
            r.w * 0.65,
            r.h * 0.65,
            t.title_text.with_alpha(if t.is_light { 0.18 } else { 0.22 }),
            r.x,
            r.y,
            r.w,
            r.h,
        );
        d2d.stroke_rect(r.x + 0.5, r.y + 0.5, (r.w - 1.0).max(1.0), (r.h - 1.0).max(1.0), t.divider, 1.0);
        d2d.draw_line(r.x + 14.0, r.y + 18.0, r.x + 40.0, r.y + 18.0, t.title_text.with_alpha(0.55), 1.4);
    }
    d2d.draw_text(title, r.x + 14.0, r.y + r.h - 46.0, r.w - 28.0, 22.0, 14.5, t.text_bright, true, TextAlign::Left, true);
    d2d.draw_ui_text(sub, r.x + 14.0, r.y + r.h - 24.0, r.w - 28.0, 16.0, 10.5, t.artist_text, false, TextAlign::Left, true);
}

pub fn draw(d2d: &mut D2d, st: &mut AppState, area: Rect, ambient: bool) {
    let t = st.theme.clone();
    d2d.fill_rect(area.x, area.y, area.w, area.h, if ambient { t.side_bg.with_alpha(0.84) } else { t.side_bg });
    d2d.draw_line(area.x + 0.5, area.y, area.x + 0.5, area.y + area.h, t.divider, 1.0);

    let pad = 16.0;
    let cw = area.w - pad * 2.0;
    let tags = extract_image_tags(&st.editor_text);
    let cover_h = if tags.is_empty() { cw } else { 92.0 };
    let cover_r = Rect::new(area.x + pad, area.y + pad, cw, cover_h);
    st.attach_preview_rect = Rect::new(-200.0, -200.0, 0.0, 0.0);

    let Some(entry) = st.active_note_entry().cloned() else {
        draw_cover_card(d2d, st, "", "Noteva", "Select or create a note", cover_r);
        return;
    };

    draw_cover_card(d2d, st, &entry.book_slug, &entry.book_title, &entry.date, cover_r);
    if !entry.book_slug.is_empty() && st.vault.books.iter().any(|b| b.slug == entry.book_slug) {
        let cov_btn = Rect::new(cover_r.x + cw - 54.0, cover_r.y + 8.0, 46.0, 20.0);
        if st.is_hovered(cover_r) {
            d2d.fill_rounded(cov_btn.x, cov_btn.y, cov_btn.w, cov_btn.h, 2.0, t.top_bg.with_alpha(0.86));
            d2d.draw_ui_text("Cover", cov_btn.x, cov_btn.y, cov_btn.w, cov_btn.h, 10.5, t.text_bright, false, TextAlign::Center, true);
            st.push_hit(cov_btn, HitAction::SetBookCover(entry.book_slug.clone()));
        }
    }

    let mut y = cover_r.y + cover_h + 14.0;
    d2d.draw_text(&entry.title, area.x + pad, y, cw, 22.0, 14.0, t.title_text, true, TextAlign::Left, true);
    y += 22.0;
    d2d.draw_ui_text(&entry.book_title, area.x + pad, y, cw, 18.0, 11.5, t.artist_text, false, TextAlign::Left, true);
    y += 26.0;

    d2d.draw_line(area.x + pad, y, area.x + area.w - pad, y, t.divider, 1.0);
    y += 10.0;

    let words = count_words(&st.editor_text);
    let read_m = (words / 200).max(1);
    let backlinks = st.vault.backlinks_for(&entry);
    for (k, v) in [
        ("Date", entry.date.clone()),
        ("Words", format!("{words} ({read_m}m)")),
        ("Links", format!("{} out · {} in", entry.links.len(), backlinks.len())),
    ] {
        d2d.draw_ui_text(k, area.x + pad, y, 56.0, 18.0, 11.0, t.text_dim, false, TextAlign::Left, true);
        d2d.draw_ui_text(&v, area.x + pad + 58.0, y, cw - 58.0, 18.0, 11.0, if k == "Date" { t.playing_time } else { t.text_muted }, false, TextAlign::Right, true);
        y += 20.0;
    }

    y += 10.0;
    d2d.draw_line(area.x + pad, y, area.x + area.w - pad, y, t.divider, 1.0);
    y += 10.0;

    // Scroll-linked tagged screenshot preview
    if !tags.is_empty() {
        let ratio = if st.editor_max_scroll > 1.0 {
            (st.editor_scroll / st.editor_max_scroll).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let active_i = active_image_tag_index(&st.editor_text, ratio).unwrap_or(0);
        let (active_line, active_name) = tags[active_i].clone();
        if !st.image_cache.contains_key(&active_name) {
            let bmp = st
                .vault
                .attachment_path(&active_name)
                .and_then(|p| std::fs::read(p).ok())
                .and_then(|bytes| d2d.decode_bitmap(&bytes, 420, 280));
            st.image_cache.insert(active_name.clone(), bmp);
        }

        d2d.draw_ui_text(
            &format!("Attached ({}/{})", active_i + 1, tags.len()),
            area.x + pad,
            y,
            cw - 48.0,
            16.0,
            10.5,
            t.text_dim,
            true,
            TextAlign::Left,
            true,
        );
        if tags.len() > 1 {
            let prev_i = if active_i == 0 { tags.len() - 1 } else { active_i - 1 };
            let next_i = (active_i + 1) % tags.len();
            let pr = Rect::new(area.x + area.w - pad - 42.0, y, 18.0, 16.0);
            let nr = Rect::new(area.x + area.w - pad - 20.0, y, 18.0, 16.0);
            d2d.fill_rounded(pr.x, pr.y, pr.w, pr.h, 2.0, t.control_bg);
            d2d.fill_rounded(nr.x, nr.y, nr.w, nr.h, 2.0, t.control_bg);
            d2d.draw_ui_text("<", pr.x, pr.y, pr.w, pr.h, 10.5, t.text_muted, false, TextAlign::Center, true);
            d2d.draw_ui_text(">", nr.x, nr.y, nr.w, nr.h, 10.5, t.text_muted, false, TextAlign::Center, true);
            st.push_hit(pr, HitAction::ScrollToAttachment(tags[prev_i].0));
            st.push_hit(nr, HitAction::ScrollToAttachment(tags[next_i].0));
        }
        y += 20.0;

        let ph = 112.0;
        let pr = Rect::new(area.x + pad, y, cw, ph);
        st.attach_preview_rect = pr;
        d2d.fill_rect(pr.x, pr.y, pr.w, pr.h, t.control_bg);
        if let Some(Some(bmp)) = st.image_cache.get(&active_name) {
            d2d.draw_bitmap(bmp, pr.x, pr.y, pr.w, pr.h, 1.0);
        } else {
            d2d.draw_ui_text(&active_name, pr.x + 8.0, pr.y, pr.w - 16.0, pr.h, 10.5, t.text_dim, false, TextAlign::Center, true);
        }
        d2d.stroke_rect(pr.x, pr.y, pr.w, pr.h, if st.is_hovered(pr) { t.border_focus } else { t.divider }, 1.0);
        st.push_hit(pr, HitAction::ScrollToAttachment(active_line));
        st.push_tip(pr, &format!("{active_name} · Right-click for options"));
        y += ph + 6.0;
        d2d.draw_ui_text(&active_name, area.x + pad, y, cw, 15.0, 10.0, t.text_dim, false, TextAlign::Left, true);
        y += 20.0;
        d2d.draw_line(area.x + pad, y, area.x + area.w - pad, y, t.divider, 1.0);
        y += 10.0;
    }

    // Sibling chapters/notes inside the active book
    let is_book = st.vault.books.iter().any(|b| b.slug == entry.book_slug);
    let hdr = if is_book { "Chapters" } else { "Connected" };
    d2d.draw_ui_text(hdr, area.x + pad, y, cw - 40.0, 18.0, 10.5, t.text_dim, true, TextAlign::Left, true);
    if is_book {
        let add_r = Rect::new(area.x + area.w - pad - 24.0, y, 24.0, 18.0);
        if st.is_hovered(add_r) {
            d2d.fill_rounded(add_r.x, add_r.y, add_r.w, add_r.h, 2.0, t.control_hover);
        }
        d2d.draw_ui_text("+", add_r.x, add_r.y, add_r.w, add_r.h, 13.0, t.title_text, true, TextAlign::Center, true);
        st.push_hit(add_r, HitAction::PromptNewChapter(entry.book_slug.clone()));
    }
    y += 22.0;

    let siblings: Vec<_> = if is_book {
        st.vault.notes.iter().filter(|n| n.book_slug == entry.book_slug).cloned().collect()
    } else {
        let mut out = Vec::new();
        for l in &entry.links {
            if let Some(p) = st.vault.resolve_wikilink(l) {
                if let Some(n) = st.vault.notes.iter().find(|x| x.path == p) {
                    out.push(n.clone());
                }
            }
        }
        for bp in &backlinks {
            if !out.iter().any(|x| &x.path == bp) {
                if let Some(n) = st.vault.notes.iter().find(|x| &x.path == bp) {
                    out.push(n.clone());
                }
            }
        }
        out
    };

    for sib in siblings.iter().take(10) {
        if y + 24.0 > area.y + area.h - 10.0 {
            break;
        }
        let rr = Rect::new(area.x + 8.0, y, area.w - 16.0, 24.0);
        let active = sib.path == entry.path;
        if active {
            d2d.fill_rect(rr.x, rr.y, rr.w, rr.h, t.playing_row_bg);
        } else if st.is_hovered(rr) {
            d2d.fill_rect(rr.x, rr.y, rr.w, rr.h, t.hover_row_bg);
        }
        d2d.draw_ui_text(
            &sib.title,
            rr.x + 8.0,
            rr.y,
            rr.w - 16.0,
            rr.h,
            11.5,
            if active { t.title_text } else { t.text_muted },
            active,
            TextAlign::Left,
            true,
        );
        st.push_hit(rr, HitAction::OpenNote(sib.path.clone()));
        y += 25.0;
    }
}

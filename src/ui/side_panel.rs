use crate::core::templates::{extract_outline, section_sequence};
use crate::core::vault::{active_image_tag_index, count_words, extract_image_tags};
use crate::ui::d2d::{D2d, TextAlign};
use crate::ui::icons::{draw_close_x, draw_kind_icon};
use crate::ui::state::{AppState, HitAction, Rect, SideTab};

pub const SIDE_PANEL_W: f32 = 244.0;

pub fn draw_cover_card(d2d: &mut D2d, st: &AppState, slug: &str, title: &str, sub: &str, r: Rect) {
    let t = &st.theme;
    if let Some(Some(bmp)) = st.cover_cache.get(slug) {
        d2d.draw_bitmap(bmp, r.x, r.y, r.w, r.h, 1.0);
        d2d.fill_linear_gradient(Rect::new(r.x, r.y + r.h * 0.50, r.w, r.h * 0.50), t.main_bg.with_alpha(0.0), t.main_bg.with_alpha(0.84), false);
    } else {
        // Uniform matte hardcover fallback blending cleanly with the active surface palette.
        d2d.fill_rounded(r.x, r.y, r.w, r.h, 2.0, t.control_bg);
        d2d.fill_linear_gradient(Rect::new(r.x, r.y, r.w, r.h), t.title_text.with_alpha(if t.is_light { 0.08 } else { 0.07 }), t.control_bg.with_alpha(0.0), true);
        // Subtle left spine crease without high-contrast dark blocks.
        let spine_w = (r.w * 0.06).clamp(6.0, 11.0);
        d2d.draw_line(r.x + spine_w, r.y + 4.0, r.x + spine_w, r.y + r.h - 4.0, t.divider.with_alpha(0.55), 1.0);
        // Minimal centered open-book emblem when the card is tall enough.
        if r.h >= 120.0 {
            let ex = r.x + spine_w + (r.w - spine_w) * 0.5;
            let ey = r.y + r.h * 0.37;
            let wing = (r.w * 0.13).clamp(13.0, 22.0);
            let hh = (wing * 0.62).clamp(8.0, 14.0);
            let ec = t.text_dim.with_alpha(0.68);
            d2d.draw_line(ex, ey - hh * 0.7, ex - wing, ey - hh, ec, 1.2);
            d2d.draw_line(ex - wing, ey - hh, ex - wing, ey + hh, ec, 1.1);
            d2d.draw_line(ex - wing, ey + hh, ex, ey + hh * 0.75, ec, 1.1);
            d2d.draw_line(ex, ey - hh * 0.7, ex + wing, ey - hh, ec.with_alpha(0.52), 1.2);
            d2d.draw_line(ex + wing, ey - hh, ex + wing, ey + hh, ec.with_alpha(0.52), 1.1);
            d2d.draw_line(ex + wing, ey + hh, ex, ey + hh * 0.75, ec.with_alpha(0.52), 1.1);
            d2d.draw_line(ex, ey - hh * 0.75, ex, ey + hh * 0.78, ec, 1.2);
        }
        d2d.stroke_rounded(Rect::new(r.x + 0.5, r.y + 0.5, (r.w - 1.0).max(1.0), (r.h - 1.0).max(1.0)), 2.0, t.divider.with_alpha(0.85), 1.0);
    }
    let title_sz = if r.w < 155.0 { 12.2 } else { 13.0 };
    d2d.draw_text(title, Rect::new(r.x + 12.0, r.y + r.h - 44.0, (r.w - 22.0).max(20.0), 21.0), title_sz, t.text_bright, crate::ui::d2d::TextStyle::new(true, TextAlign::Left, true));
    d2d.draw_ui_text(sub, Rect::new(r.x + 12.0, r.y + r.h - 23.0, (r.w - 22.0).max(20.0), 16.0), 10.2, t.artist_text, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
}

pub fn draw(d2d: &mut D2d, st: &mut AppState, area: Rect, ambient: bool) {
    let t = st.theme.clone();
    st.side_panel_rect = area;
    d2d.fill_rect(area.x, area.y, area.w, area.h, if ambient { t.side_bg.with_alpha(0.84) } else { t.side_bg });
    d2d.draw_line(area.x + 0.5, area.y, area.x + 0.5, area.y + area.h, t.divider, 1.0);

    let pad = 16.0;
    let cw = area.w - pad * 2.0;

    // Compact Info / Links / Outline (/ AI when Local AI is enabled in Settings) tab switcher.
    if !st.cfg.local_ai_enabled && st.side_tab == SideTab::Ai {
        st.side_tab = SideTab::Info;
    }
    let tab_y = area.y + 10.0;
    let tabs: Vec<(&str, SideTab)> = if st.cfg.local_ai_enabled {
        vec![("Info", SideTab::Info), ("Links", SideTab::Links), ("Outline", SideTab::Outline), ("AI", SideTab::Ai)]
    } else {
        vec![("Info", SideTab::Info), ("Links", SideTab::Links), ("Outline", SideTab::Outline)]
    };
    let gap = if tabs.len() == 4 { 3.0 } else { 4.0 };
    let tab_w = (cw - gap * (tabs.len() - 1) as f32) / tabs.len() as f32;
    let tab_fs = if tabs.len() == 4 { 9.8 } else { 10.2 };
    for (idx, (lbl, tab)) in tabs.into_iter().enumerate() {
        let tr = Rect::new(area.x + pad + idx as f32 * (tab_w + gap), tab_y, tab_w, 22.0);
        let active = st.side_tab == tab;
        d2d.fill_rounded(
            tr.x,
            tr.y,
            tr.w,
            tr.h,
            if tab == SideTab::Ai { 5.0 } else { 2.0 },
            if active { t.control_active } else { t.control_bg },
        );
        if tab == SideTab::Ai && active {
            d2d.stroke_rounded(tr, 5.0, t.settings_accent.with_alpha(0.75), 1.0);
        }
        let fg = if tab == SideTab::Ai && active {
            t.settings_accent
        } else if active {
            t.text_bright
        } else {
            t.text_muted
        };
        d2d.draw_ui_text(lbl, tr, tab_fs, fg, crate::ui::d2d::TextStyle::new(active, TextAlign::Center, true));
        st.push_hit(tr, HitAction::SetSideTab(tab));
    }

    if st.side_tab == SideTab::Ai && st.cfg.local_ai_enabled {
        crate::ui::ai_composer::draw_side_ai_tab(d2d, st, area, pad, cw, tab_y + 32.0);
        return;
    }

    let Some(entry) = st.active_note_entry().cloned() else {
        let cr = Rect::new(area.x + pad, tab_y + 30.0, cw, cw);
        draw_cover_card(d2d, st, "", "Noteva", "Select or create a note", cr);
        return;
    };

    match st.side_tab {
        SideTab::Info => {}
        SideTab::Links => {
            draw_links_tab(d2d, st, area, pad, cw, tab_y + 34.0, &entry);
            return;
        }
        SideTab::Outline => {
            draw_outline_tab(d2d, st, area, pad, cw, tab_y + 34.0, &entry);
            return;
        }
        SideTab::Ai => return,
    }

    let tags = extract_image_tags(&st.editor_text);
    let cover_h = if tags.is_empty() { cw } else { 92.0 };
    let cover_r = Rect::new(area.x + pad, tab_y + 30.0, cw, cover_h);
    st.attach_preview_rect = Rect::new(-200.0, -200.0, 0.0, 0.0);

    let eff_book_hdr = st.effective_book_slug();
    let (cov_slug, cov_title, cov_sub) = if let Some(ref bslug) = eff_book_hdr {
        if let Some(bk) = st.vault.books.iter().find(|b| &b.slug == bslug) {
            let sub = if bk.chapter_count == 0 && bk.doc_ref_count > 0 {
                format!("{} docs", bk.doc_ref_count)
            } else if bk.doc_ref_count > 0 {
                format!("{} ch · +{} docs", bk.chapter_count, bk.doc_ref_count)
            } else {
                entry.date.clone()
            };
            (bk.slug.clone(), bk.meta.title.clone(), sub)
        } else {
            (entry.book_slug.clone(), entry.book_title.clone(), entry.date.clone())
        }
    } else {
        (entry.book_slug.clone(), entry.book_title.clone(), entry.date.clone())
    };
    draw_cover_card(d2d, st, &cov_slug, &cov_title, &cov_sub, cover_r);
    if !cov_slug.is_empty() && st.vault.books.iter().any(|b| b.slug == cov_slug) && st.is_hovered(cover_r) {
        let cov_btn = Rect::new(cover_r.x + cw - 54.0, cover_r.y + 8.0, 46.0, 20.0);
        d2d.fill_rounded(cov_btn.x, cov_btn.y, cov_btn.w, cov_btn.h, 2.0, t.top_bg.with_alpha(0.86));
        d2d.draw_ui_text("Cover", Rect::new(cov_btn.x, cov_btn.y, cov_btn.w, cov_btn.h), 10.5, t.text_bright, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
        st.push_hit(cov_btn, HitAction::SetBookCover(cov_slug));
    }

    let mut y = cover_r.y + cover_h + 12.0;
    d2d.draw_text(&entry.title, Rect::new(area.x + pad, y, cw, 22.0), 14.0, t.title_text, crate::ui::d2d::TextStyle::new(true, TextAlign::Left, true));
    y += 21.0;
    d2d.draw_ui_text(&entry.book_title, Rect::new(area.x + pad, y, cw, 17.0), 11.2, t.artist_text, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
    y += 22.0;

    // Optional word goal progress bar
    let words = count_words(&st.editor_text);
    if st.cfg.show_chapter_progress && (!entry.encrypted || st.is_book_unlocked(&entry.book_slug)) {
        let goal = st.cfg.book_word_goal.max(50);
        let pct = (words as f32 / goal as f32).clamp(0.0, 1.0);
        d2d.fill_rect(area.x + pad, y, cw, 3.5, t.control_bg);
        if pct > 0.0 {
            d2d.fill_rect(area.x + pad, y, cw * pct, 3.5, t.settings_accent);
        }
        d2d.draw_ui_text(&format!("{words} / {goal} words"), Rect::new(area.x + pad, y + 6.0, cw, 14.0), 9.8, t.text_dim, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
        y += 25.0;
    }

    d2d.draw_line(area.x + pad, y, area.x + area.w - pad, y, t.divider.with_alpha(0.7), 1.0);
    y += 8.0;

    let read_m = (words / 200).max(1);
    let backlinks = st.vault.backlinks_for(&entry);
    for (k, v) in [
        ("Date", entry.date.clone()),
        ("Words", format!("{words} ({read_m}m)")),
        ("Links", format!("{} out · {} in", entry.links.len(), backlinks.len())),
    ] {
        d2d.draw_ui_text(k, Rect::new(area.x + pad, y, 56.0, 18.0), 11.0, t.text_dim, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
        d2d.draw_ui_text(&v, Rect::new(area.x + pad + 58.0, y, cw - 58.0, 18.0), 11.0, if k == "Date" { t.playing_time } else { t.text_muted }, crate::ui::d2d::TextStyle::new(false, TextAlign::Right, true));
        y += 19.0;
    }
    if !entry.encrypted || st.is_book_unlocked(&entry.book_slug) {
        d2d.draw_ui_text("Status", Rect::new(area.x + pad, y, 56.0, 20.0), 11.0, t.text_dim, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
        let done_r = Rect::new(area.x + area.w - pad - 56.0, y + 1.0, 56.0, 18.0);
        let dhov = st.is_hovered(done_r);
        d2d.fill_rounded(done_r.x, done_r.y, done_r.w, done_r.h, 2.0, if entry.done || dhov { t.control_active } else { t.control_bg });
        d2d.stroke_rounded(Rect::new(done_r.x, done_r.y, done_r.w, done_r.h), 2.0, if entry.done { t.settings_accent.with_alpha(0.7) } else { t.divider }, 1.0);
        d2d.draw_ui_text(if entry.done { "Done" } else { "Draft" }, Rect::new(done_r.x, done_r.y, done_r.w, done_r.h), 9.8, if entry.done { t.settings_accent } else { t.text_muted }, crate::ui::d2d::TextStyle::new(entry.done, TextAlign::Center, true));
        st.push_hit(done_r, HitAction::ToggleNoteDone(entry.path.clone()));
        st.push_tip(done_r, "Toggle Draft / Done (stored outside Markdown text)");
        y += 22.0;
    }

    y += 8.0;
    d2d.draw_line(area.x + pad, y, area.x + area.w - pad, y, t.divider, 1.0);
    y += 8.0;

    // Scroll-linked tagged screenshot preview
    if !tags.is_empty() {
        let ratio = if st.editor_max_scroll > 1.0 {
            (st.editor_scroll / st.editor_max_scroll).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let active_i = active_image_tag_index(&st.editor_text, ratio).unwrap_or(0);
        let (active_line, active_name) = tags[active_i].clone();
        let cache_key = format!("{}:{active_name}", entry.book_slug);
        if !st.image_cache.contains_key(&cache_key) {
            let bmp = st
                .vault
                .read_attachment_bytes(Some(&entry.path), &active_name, &st.book_keys)
                .and_then(|bytes| d2d.decode_bitmap(&bytes, 420, 280));
            st.image_cache.insert(cache_key.clone(), bmp);
        }

        d2d.draw_ui_text(&format!("Attached ({}/{})", active_i + 1, tags.len()), Rect::new(area.x + pad, y, cw - 48.0, 16.0), 10.5, t.text_dim, crate::ui::d2d::TextStyle::new(true, TextAlign::Left, true));
        if tags.len() > 1 {
            let prev_i = if active_i == 0 { tags.len() - 1 } else { active_i - 1 };
            let next_i = (active_i + 1) % tags.len();
            let pr = Rect::new(area.x + area.w - pad - 42.0, y, 18.0, 16.0);
            let nr = Rect::new(area.x + area.w - pad - 20.0, y, 18.0, 16.0);
            d2d.fill_rounded(pr.x, pr.y, pr.w, pr.h, 2.0, t.control_bg);
            d2d.fill_rounded(nr.x, nr.y, nr.w, nr.h, 2.0, t.control_bg);
            d2d.draw_ui_text("<", Rect::new(pr.x, pr.y, pr.w, pr.h), 10.5, t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
            d2d.draw_ui_text(">", Rect::new(nr.x, nr.y, nr.w, nr.h), 10.5, t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
            st.push_hit(pr, HitAction::ScrollToLine(tags[prev_i].0));
            st.push_hit(nr, HitAction::ScrollToLine(tags[next_i].0));
        }
        y += 18.0;
        let ph = 104.0;
        let pr = Rect::new(area.x + pad, y, cw, ph);
        st.attach_preview_rect = pr;
        d2d.fill_rect(pr.x, pr.y, pr.w, pr.h, t.control_bg);
        if let Some(Some(bmp)) = st.image_cache.get(&cache_key) {
            d2d.draw_bitmap(bmp, pr.x, pr.y, pr.w, pr.h, 1.0);
        } else {
            d2d.draw_ui_text(&active_name, Rect::new(pr.x + 8.0, pr.y, pr.w - 16.0, pr.h), 10.5, t.text_dim, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
        }
        d2d.stroke_rect(pr.x, pr.y, pr.w, pr.h, if st.is_hovered(pr) { t.border_focus } else { t.divider }, 1.0);
        st.push_hit(pr, HitAction::ScrollToLine(active_line));
        st.push_tip(pr, &format!("{active_name} · Right-click for options"));
        y += ph + 6.0;
        d2d.draw_ui_text(&active_name, Rect::new(area.x + pad, y, cw, 15.0), 10.0, t.text_dim, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
        y += 18.0;
        d2d.draw_line(area.x + pad, y, area.x + area.w - pad, y, t.divider, 1.0);
        y += 8.0;
    }

    // Sibling chapters and bundled document tabs (scrollable for large collections).
    let eff_book = st.effective_book_slug();
    let is_book = eff_book.is_some();
    let hdr = if is_book { "Chapters & Docs" } else { "Connected" };
    d2d.draw_ui_text(hdr, Rect::new(area.x + pad, y, cw - 72.0, 18.0), 10.5, t.text_dim, crate::ui::d2d::TextStyle::new(true, TextAlign::Left, true));
    if let Some(ref bslug) = eff_book {
        let doc_r = Rect::new(area.x + area.w - pad - 68.0, y, 42.0, 18.0);
        if st.is_hovered(doc_r) {
            d2d.fill_rounded(doc_r.x, doc_r.y, doc_r.w, doc_r.h, 2.0, t.control_hover);
        }
        d2d.draw_ui_text("+ Doc", Rect::new(doc_r.x, doc_r.y, doc_r.w, doc_r.h), 9.8, t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
        st.push_hit(doc_r, HitAction::PromptPickDocsForBook(bslug.clone()));

        let add_r = Rect::new(area.x + area.w - pad - 22.0, y, 22.0, 18.0);
        if st.is_hovered(add_r) {
            d2d.fill_rounded(add_r.x, add_r.y, add_r.w, add_r.h, 2.0, t.control_hover);
        }
        d2d.draw_ui_text("+", Rect::new(add_r.x, add_r.y, add_r.w, add_r.h), 13.0, t.title_text, crate::ui::d2d::TextStyle::new(true, TextAlign::Center, true));
        st.push_hit(add_r, HitAction::PromptNewChapter(bslug.clone()));
    }
    y += 22.0;

    let siblings: Vec<_> = if let Some(ref bslug) = eff_book {
        st.vault.book_items(bslug)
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

    let list_top = y;
    let list_h = (area.y + area.h - list_top - 8.0).max(24.0);
    let row_h = 25.0;
    let total_h = siblings.len() as f32 * row_h;
    st.side_max_scroll = (total_h - list_h).max(0.0);
    st.scroll_side = st.scroll_side.clamp(0.0, st.side_max_scroll);

    d2d.push_clip(area.x, list_top, area.w, list_h);
    let mut sy = list_top - st.scroll_side;
    for sib in &siblings {
        if sy + row_h >= list_top && sy <= list_top + list_h {
            let rr = Rect::new(area.x + 8.0, sy, area.w - 16.0, 24.0);
            let active = sib.path == entry.path;
            let is_ref = eff_book.as_deref().map(|bs| sib.book_slug != bs).unwrap_or(false);
            if active {
                d2d.fill_rect(rr.x, rr.y, rr.w, rr.h, t.playing_row_bg);
                d2d.fill_rect(rr.x, rr.y + 4.0, 2.0, rr.h - 8.0, t.settings_accent);
            } else if st.is_hovered(rr) {
                d2d.fill_rect(rr.x, rr.y, rr.w, rr.h, t.hover_row_bg);
            }
            draw_kind_icon(
                d2d,
                sib.kind,
                rr.x + 12.0,
                rr.y + 12.0,
                if active { t.title_text } else { t.text_dim },
            );
            let label = if sib.done { format!("✓ {}", sib.title) } else { sib.title.clone() };
            let txt_w = if is_ref { rr.w - 46.0 } else { rr.w - 28.0 };
            d2d.draw_ui_text(&label, Rect::new(rr.x + 24.0, rr.y, txt_w, rr.h), 11.0, if active { t.title_text } else { t.text_muted }, crate::ui::d2d::TextStyle::new(active, TextAlign::Left, true));
            let open_act = if let Some(ref bslug) = eff_book {
                HitAction::OpenNoteInBook(bslug.clone(), sib.path.clone())
            } else {
                HitAction::OpenNote(sib.path.clone())
            };
            st.push_hit(Rect::new(rr.x, rr.y, if is_ref { rr.w - 22.0 } else { rr.w }, rr.h), open_act);
            if is_ref {
                if let Some(ref bslug) = eff_book {
                    let xr = Rect::new(rr.x + rr.w - 20.0, rr.y + 2.0, 18.0, 20.0);
                    let xhov = st.is_hovered(xr);
                    if st.is_hovered(rr) || xhov {
                        draw_close_x(d2d, xr.x + 9.0, xr.y + 10.0, 3.2, if xhov { t.text_bright } else { t.text_dim });
                    }
                    st.push_hit(xr, HitAction::RemoveDocFromBook(bslug.clone(), sib.path.clone()));
                    st.push_tip(xr, "Remove from book (keeps original file)");
                }
            }
        }
        sy += row_h;
    }
    d2d.pop_clip();
}

fn draw_links_tab(
    d2d: &mut D2d,
    st: &mut AppState,
    area: Rect,
    pad: f32,
    cw: f32,
    start_y: f32,
    entry: &crate::core::vault::NoteEntry,
) {
    let t = st.theme.clone();
    let mut y = start_y;

    let graph_btn = Rect::new(area.x + pad, y, cw, 26.0);
    let ghov = st.is_hovered(graph_btn);
    d2d.fill_rounded(
        graph_btn.x,
        graph_btn.y,
        graph_btn.w,
        graph_btn.h,
        2.0,
        if ghov { t.control_active } else { t.control_bg },
    );
    d2d.stroke_rounded(Rect::new(graph_btn.x, graph_btn.y, graph_btn.w, graph_btn.h), 2.0, if ghov { t.border_focus } else { t.divider }, 1.0);
    d2d.draw_ui_text("Open Local Graph", Rect::new(graph_btn.x, graph_btn.y, graph_btn.w, graph_btn.h), 10.8, t.text_bright, crate::ui::d2d::TextStyle::new(true, TextAlign::Center, true));
    st.push_hit(graph_btn, HitAction::OpenLocalGraph);
    y += 36.0;

    let outgoing: Vec<(String, Option<crate::core::vault::NoteEntry>)> = entry
        .links
        .iter()
        .map(|l| {
            let resolved = st
                .vault
                .resolve_wikilink(l)
                .and_then(|p| st.vault.notes.iter().find(|n| n.path == p).cloned());
            (l.clone(), resolved)
        })
        .collect();
    let backlinks: Vec<_> = st
        .vault
        .backlinks_for(entry)
        .into_iter()
        .filter_map(|p| st.vault.notes.iter().find(|n| n.path == p).cloned())
        .collect();

    let list_h = (area.y + area.h - y - 8.0).max(24.0);
    let row_h = 24.0;
    let total_h = 22.0
        + outgoing.len().max(1) as f32 * row_h
        + 18.0
        + 22.0
        + backlinks.len().max(1) as f32 * row_h
        + 12.0;
    st.side_max_scroll = (total_h - list_h).max(0.0);
    st.scroll_side = st.scroll_side.clamp(0.0, st.side_max_scroll);

    d2d.push_clip(area.x, y, area.w, list_h);
    let mut sy = y - st.scroll_side;

    d2d.draw_ui_text(&format!("Outgoing Links ({})", outgoing.len()), Rect::new(area.x + pad, sy, cw, 18.0), 10.4, t.text_dim, crate::ui::d2d::TextStyle::new(true, TextAlign::Left, true));
    sy += 22.0;
    if outgoing.is_empty() {
        d2d.draw_ui_text("No outgoing [[links]].", Rect::new(area.x + pad, sy, cw, 18.0), 10.6, t.text_dim, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
        sy += row_h;
    } else {
        for (raw, resolved) in &outgoing {
            let rr = Rect::new(area.x + 8.0, sy, area.w - 16.0, 22.0);
            if let Some(target) = resolved {
                if st.is_hovered(rr) {
                    d2d.fill_rect(rr.x, rr.y, rr.w, rr.h, t.hover_row_bg);
                }
                draw_kind_icon(d2d, target.kind, rr.x + 12.0, rr.y + 11.0, t.settings_accent);
                d2d.draw_ui_text(&target.title, Rect::new(rr.x + 24.0, rr.y, rr.w - 28.0, rr.h), 10.8, t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
                st.push_hit(rr, HitAction::OpenNote(target.path.clone()));
                st.push_tip(rr, &format!("Open {}", target.title));
            } else {
                d2d.draw_ui_text(&format!("[[{raw}]] (missing)"), Rect::new(rr.x + 8.0, rr.y, rr.w - 12.0, rr.h), 10.2, t.text_dim.with_alpha(0.75), crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
            }
            sy += row_h;
        }
    }

    sy += 8.0;
    d2d.draw_line(area.x + pad, sy, area.x + area.w - pad, sy, t.divider, 1.0);
    sy += 10.0;

    d2d.draw_ui_text(&format!("Backlinks ({})", backlinks.len()), Rect::new(area.x + pad, sy, cw, 18.0), 10.4, t.text_dim, crate::ui::d2d::TextStyle::new(true, TextAlign::Left, true));
    sy += 22.0;
    if backlinks.is_empty() {
        d2d.draw_ui_text("No notes link here yet.", Rect::new(area.x + pad, sy, cw, 18.0), 10.6, t.text_dim, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
    } else {
        for src in &backlinks {
            let rr = Rect::new(area.x + 8.0, sy, area.w - 16.0, 22.0);
            if st.is_hovered(rr) {
                d2d.fill_rect(rr.x, rr.y, rr.w, rr.h, t.hover_row_bg);
            }
            draw_kind_icon(d2d, src.kind, rr.x + 12.0, rr.y + 11.0, t.title_text);
            d2d.draw_ui_text(&src.title, Rect::new(rr.x + 24.0, rr.y, rr.w - 28.0, rr.h), 10.8, t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
            st.push_hit(rr, HitAction::OpenNote(src.path.clone()));
            st.push_tip(rr, &format!("Open {}", src.title));
            sy += row_h;
        }
    }
    d2d.pop_clip();
}

fn draw_outline_tab(
    d2d: &mut D2d,
    st: &mut AppState,
    area: Rect,
    pad: f32,
    cw: f32,
    start_y: f32,
    entry: &crate::core::vault::NoteEntry,
) {
    let t = st.theme.clone();
    let mut y = start_y;
    d2d.draw_ui_text("Document Outline", Rect::new(area.x + pad, y, cw, 18.0), 10.8, t.text_dim, crate::ui::d2d::TextStyle::new(true, TextAlign::Left, true));
    y += 22.0;

    let outline = extract_outline(&st.editor_text);
    if outline.is_empty() {
        d2d.draw_ui_text("No headings yet.", Rect::new(area.x + pad, y, cw, 18.0), 11.0, t.text_dim, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
        y += 24.0;
    } else {
        for (line_idx, level, label) in outline.iter().take(16) {
            if y + 22.0 > area.y + area.h - 100.0 {
                break;
            }
            let indent = ((*level as f32) - 1.0) * 10.0;
            let rr = Rect::new(area.x + pad + indent, y, (cw - indent).max(60.0), 21.0);
            if st.is_hovered(rr) {
                d2d.fill_rect(rr.x, rr.y, rr.w, rr.h, t.hover_row_bg);
            }
            d2d.draw_ui_text(label, Rect::new(rr.x + 4.0, rr.y, rr.w - 8.0, rr.h), if *level == 1 { 11.5 } else { 10.8 }, if *level == 1 { t.title_text } else { t.text_muted }, crate::ui::d2d::TextStyle::new(*level == 1, TextAlign::Left, true));
            st.push_hit(rr, HitAction::ScrollToLine(*line_idx));
            y += 22.0;
        }
    }

    y += 12.0;
    d2d.draw_line(area.x + pad, y, area.x + area.w - pad, y, t.divider, 1.0);
    y += 12.0;

    if st.cfg.templates_enabled {
        d2d.draw_ui_text("Structure Guide", Rect::new(area.x + pad, y, cw, 18.0), 10.8, t.text_dim, crate::ui::d2d::TextStyle::new(true, TextAlign::Left, true));
        y += 20.0;
        for step in section_sequence(entry.kind) {
            if y + 20.0 > area.y + area.h - 12.0 {
                break;
            }
            let done = st.editor_text.contains(step);
            let txt = format!("{}  {}", if done { "✓" } else { "○" }, step.trim_start_matches("# "));
            d2d.draw_ui_text(&txt, Rect::new(area.x + pad, y, cw, 18.0), 10.8, if done { t.title_text } else { t.text_muted }, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
            y += 20.0;
        }
        y += 8.0;
        d2d.draw_ui_text("Press Tab on an empty line", Rect::new(area.x + pad, y, cw, 15.0), 10.0, t.text_dim, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
        d2d.draw_ui_text("to insert the next section.", Rect::new(area.x + pad, y + 14.0, cw, 15.0), 10.0, t.text_dim, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
    } else {
        d2d.draw_ui_text("Templates & structure hints are off (Settings → Writing Tools).", Rect::new(area.x + pad, y, cw, 32.0), 10.2, t.text_dim, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, false));
    }
}

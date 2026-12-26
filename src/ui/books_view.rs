use crate::core::vault::NoteKind;
use crate::ui::d2d::{D2d, TextAlign};
use crate::ui::icons::draw_kind_icon;
use crate::ui::side_panel::draw_cover_card;
use crate::ui::state::{AppState, HitAction, Rect};

pub fn draw(d2d: &mut D2d, st: &mut AppState, area: Rect, ambient: bool) {
    let t = st.theme.clone();
    d2d.fill_rect(
        area.x,
        area.y,
        area.w,
        area.h,
        if ambient { t.main_bg.with_alpha(0.76) } else { t.main_bg },
    );

    let pad = 28.0;
    let cw = (area.w - pad * 2.0).max(200.0);
    let mut y = area.y + 22.0;

    d2d.draw_text("Books & Scripts", Rect::new(area.x + pad, y, (cw - 220.0).max(120.0), 28.0), 19.0, t.title_text, crate::ui::d2d::TextStyle::new(true, TextAlign::Left, true));

    let ns_r = Rect::new(area.x + area.w - pad - 104.0, y, 104.0, 28.0);
    let nb_r = Rect::new(ns_r.x - 108.0, y, 100.0, 28.0);
    for (r, lbl, act) in [
        (nb_r, "+ New Book", HitAction::PromptNewBook),
        (ns_r, "+ New Script", HitAction::PromptNewScript),
    ] {
        let h = st.is_hovered(r);
        d2d.fill_rounded(r.x, r.y, r.w, r.h, 2.0, if h { t.control_active } else { t.control_bg });
        d2d.stroke_rounded(Rect::new(r.x, r.y, r.w, r.h), 2.0, if h { t.border_focus } else { t.divider }, 1.0);
        d2d.draw_ui_text(lbl, Rect::new(r.x, r.y, r.w, r.h), 11.2, t.text_bright, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
        st.push_hit(r, act);
    }
    y += 42.0;

    let books = st.vault.books.clone();
    let scripts = st.vault.script_notes();

    d2d.push_clip(area.x, y, area.w, area.y + area.h - y);
    let mut row_y = y - st.scroll_list;

    // Books section (always shows an actionable empty state when there are no books yet).
    d2d.draw_ui_text("Books", Rect::new(area.x + pad, row_y, cw, 18.0), 11.5, t.text_dim, crate::ui::d2d::TextStyle::new(true, TextAlign::Left, true));
    row_y += 24.0;

    if books.is_empty() {
        let er = Rect::new(area.x + pad, row_y, cw, 148.0);
        d2d.fill_rounded(er.x, er.y, er.w, er.h, 2.0, t.card_bg());
        d2d.stroke_rounded(Rect::new(er.x, er.y, er.w, er.h), 2.0, t.divider, 1.0);
        let ecx = er.x + er.w * 0.5;
        draw_kind_icon(d2d, NoteKind::BookChapter, ecx, er.y + 34.0, t.text_muted);
        d2d.draw_text("No books yet", Rect::new(er.x, er.y + 48.0, er.w, 22.0), 14.0, t.title_text, crate::ui::d2d::TextStyle::new(true, TextAlign::Center, true));
        d2d.draw_ui_text("Create a book or script to organize chapters and bundle existing documents.", Rect::new(er.x + 20.0, er.y + 72.0, er.w - 40.0, 18.0), 11.0, t.text_dim, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
        let cb_r = Rect::new(ecx - 122.0, er.y + 102.0, 116.0, 28.0);
        let cs_r = Rect::new(ecx + 6.0, er.y + 102.0, 116.0, 28.0);
        for (r, lbl, act, primary) in [
            (cb_r, "+ Create Book", HitAction::PromptNewBook, true),
            (cs_r, "+ Create Script", HitAction::PromptNewScript, false),
        ] {
            let hov = st.is_hovered(r);
            d2d.fill_rounded(
                r.x,
                r.y,
                r.w,
                r.h,
                2.0,
                if hov || primary { t.control_active } else { t.control_bg },
            );
            d2d.stroke_rounded(Rect::new(r.x, r.y, r.w, r.h), 2.0, if hov || primary { t.border_focus } else { t.divider }, 1.0);
            d2d.draw_ui_text(lbl, Rect::new(r.x, r.y, r.w, r.h), 11.2, t.text_bright, crate::ui::d2d::TextStyle::new(primary, TextAlign::Center, true));
            st.push_hit(r, act);
        }
        row_y += er.h + 28.0;
    } else {
        let card_w = 166.0;
        let card_h = 166.0;
        let gap = 18.0;
        let cols = ((cw + gap) / (card_w + gap)).floor().max(1.0) as usize;

        for (i, bk) in books.iter().enumerate() {
            let col = i % cols;
            if col == 0 && i > 0 {
                row_y += card_h + 68.0;
            }
            let cx = area.x + pad + col as f32 * (card_w + gap);
            let cr = Rect::new(cx, row_y, card_w, card_h);
            let unlocked = st.is_book_unlocked(&bk.slug);
            let sub = if bk.meta.encrypted && !unlocked {
                "Encrypted · Locked".to_string()
            } else if bk.chapter_count == 0 && bk.doc_ref_count > 0 {
                format!("{} docs", bk.doc_ref_count)
            } else if bk.doc_ref_count > 0 {
                format!("{} ch · +{} docs", bk.chapter_count, bk.doc_ref_count)
            } else if !bk.meta.subtitle.is_empty() {
                bk.meta.subtitle.clone()
            } else {
                format!("{} ch", bk.chapter_count)
            };
            draw_cover_card(d2d, st, &bk.slug, &bk.meta.title, &sub, cr);
            if st.is_hovered(cr) {
                d2d.stroke_rect(cr.x, cr.y, cr.w, cr.h, t.border_focus, 1.0);
            }

            if bk.meta.encrypted {
                let br = Rect::new(cr.x + 8.0, cr.y + 8.0, 20.0, 20.0);
                d2d.fill_rounded(br.x, br.y, br.w, br.h, 2.0, t.top_bg.with_alpha(0.84));
                d2d.draw_lock_icon(br.x + 10.0, br.y + 10.5, !unlocked, if unlocked { t.artist_text } else { t.title_text });
            }
            if bk.meta.sync_enabled {
                let dx = if bk.meta.encrypted { cr.x + 35.0 } else { cr.x + 13.0 };
                d2d.fill_circle(dx, cr.y + 18.0, 3.2, t.settings_accent);
            }
            let total_items = bk.chapter_count + bk.doc_ref_count;
            if st.cfg.show_chapter_progress && total_items > 0 && (!bk.meta.encrypted || unlocked) {
                let pct = (bk.done_count as f32 / total_items as f32).clamp(0.0, 1.0);
                d2d.fill_rect(cr.x, cr.y + cr.h - 3.0, cr.w, 3.0, t.divider.with_alpha(0.7));
                if pct > 0.0 {
                    d2d.fill_rect(cr.x, cr.y + cr.h - 3.0, cr.w * pct, 3.0, t.settings_accent);
                }
            }

            let dot_r = Rect::new(cr.x + cr.w - 26.0, cr.y + 6.0, 20.0, 22.0);
            if st.is_hovered(cr) || st.is_hovered(dot_r) {
                d2d.fill_rounded(dot_r.x, dot_r.y, dot_r.w, dot_r.h, 2.0, t.top_bg.with_alpha(0.88));
            }
            d2d.draw_dots_icon(dot_r.x + 10.0, dot_r.y + 11.0, if st.is_hovered(dot_r) { t.text_bright } else { t.text_muted });

            st.push_hit(cr, HitAction::OpenBook(bk.slug.clone()));
            st.push_hit(dot_r, HitAction::OpenBookMenu(bk.slug.clone(), dot_r.x + dot_r.w, dot_r.y + dot_r.h));

            let stat = if st.cfg.show_chapter_progress && (!bk.meta.encrypted || unlocked) {
                format!("{total_items} items · {}/{} done · {}w", bk.done_count, total_items, bk.total_words)
            } else {
                format!("{total_items} items")
            };
            d2d.draw_ui_text(&stat, Rect::new(cx, row_y + card_h + 6.0, card_w, 16.0), 10.8, t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));

            let b1 = Rect::new(cx, row_y + card_h + 26.0, 80.0, 22.0);
            let b2 = Rect::new(cx + 86.0, row_y + card_h + 26.0, 80.0, 22.0);
            d2d.fill_rounded(b1.x, b1.y, b1.w, b1.h, 2.0, if st.is_hovered(b1) { t.control_active } else { t.control_bg });
            d2d.draw_ui_text("+ Chapter", Rect::new(b1.x, b1.y, b1.w, b1.h), 10.5, t.text_bright, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
            d2d.fill_rounded(b2.x, b2.y, b2.w, b2.h, 2.0, if st.is_hovered(b2) { t.control_active } else { t.control_bg });
            d2d.draw_ui_text("+ Add Doc", Rect::new(b2.x, b2.y, b2.w, b2.h), 10.5, t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
            st.push_hit(b1, HitAction::PromptNewChapter(bk.slug.clone()));
            st.push_hit(b2, HitAction::PromptPickDocsForBook(bk.slug.clone()));
        }
        row_y += card_h + 72.0;
    }

    // Scripts section (always scoped strictly to Scripts alongside Books).
    d2d.draw_line(area.x + pad, row_y - 8.0, area.x + area.w - pad, row_y - 8.0, t.divider, 1.0);
    d2d.draw_ui_text("Scripts", Rect::new(area.x + pad, row_y, cw - 110.0, 18.0), 11.5, t.text_dim, crate::ui::d2d::TextStyle::new(true, TextAlign::Left, true));
    row_y += 24.0;

    if scripts.is_empty() {
        let sr = Rect::new(area.x + pad, row_y, cw, 56.0);
        d2d.fill_rounded(sr.x, sr.y, sr.w, sr.h, 2.0, t.card_bg());
        d2d.stroke_rounded(Rect::new(sr.x, sr.y, sr.w, sr.h), 2.0, t.divider, 1.0);
        draw_kind_icon(d2d, NoteKind::Script, sr.x + 22.0, sr.y + 28.0, t.text_dim);
        d2d.draw_ui_text("No scripts yet.", Rect::new(sr.x + 40.0, sr.y, sr.w - 170.0, sr.h), 11.2, t.text_dim, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
        let btn = Rect::new(sr.x + sr.w - 118.0, sr.y + 15.0, 106.0, 26.0);
        d2d.fill_rounded(btn.x, btn.y, btn.w, btn.h, 2.0, if st.is_hovered(btn) { t.control_active } else { t.control_bg });
        d2d.stroke_rounded(Rect::new(btn.x, btn.y, btn.w, btn.h), 2.0, t.divider, 1.0);
        d2d.draw_ui_text("+ Create Script", Rect::new(btn.x, btn.y, btn.w, btn.h), 10.8, t.text_bright, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
        st.push_hit(btn, HitAction::PromptNewScript);
    } else {
        for sc in &scripts {
            let rr = Rect::new(area.x + pad - 6.0, row_y, cw + 12.0, 36.0);
            if st.is_hovered(rr) {
                d2d.fill_rect(rr.x, rr.y, rr.w, rr.h, t.hover_row_bg);
            }
            draw_kind_icon(d2d, NoteKind::Script, rr.x + 16.0, rr.y + 18.0, t.artist_text);
            d2d.draw_text(&sc.title, Rect::new(rr.x + 34.0, rr.y + 3.0, rr.w - 160.0, 16.0), 12.6, t.title_text, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
            d2d.draw_ui_text(&format!("Script · {} words", sc.word_count), Rect::new(rr.x + 34.0, rr.y + 19.0, rr.w - 160.0, 13.0), 10.2, t.text_dim, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
            d2d.draw_ui_text(&sc.date, Rect::new(rr.x + rr.w - 120.0, rr.y, 82.0, rr.h), 10.8, t.playing_time, crate::ui::d2d::TextStyle::new(false, TextAlign::Right, true));
            let dot_r = Rect::new(rr.x + rr.w - 28.0, rr.y + 8.0, 20.0, 20.0);
            if st.is_hovered(dot_r) {
                d2d.fill_rounded(dot_r.x, dot_r.y, dot_r.w, dot_r.h, 2.0, t.control_active);
            }
            d2d.draw_dots_icon(dot_r.x + 10.0, dot_r.y + 10.0, if st.is_hovered(dot_r) { t.text_bright } else { t.text_dim });
            st.push_hit(Rect::new(rr.x, rr.y, rr.w - 32.0, rr.h), HitAction::OpenNote(sc.path.clone()));
            st.push_hit(dot_r, HitAction::OpenNoteMenu(sc.path.clone(), dot_r.x + dot_r.w, dot_r.y + dot_r.h));
            row_y += 38.0;
        }
    }

    d2d.pop_clip();
}

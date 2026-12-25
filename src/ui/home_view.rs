use crate::ui::d2d::{D2d, TextAlign};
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
    let mut y = area.y + 24.0;

    d2d.draw_text("Noteva", area.x + pad, y, cw, 30.0, 22.0, t.title_text, true, TextAlign::Left, true);
    y += 28.0;
    let total_words: usize = st.vault.notes.iter().map(|n| n.word_count).sum();
    let book_lbl = if st.vault.books.len() == 1 { "book" } else { "books" };
    let page_lbl = if st.vault.notes.len() == 1 { "page" } else { "pages" };
    let sub = format!(
        "{} {book_lbl} · {} {page_lbl} · {} words",
        st.vault.books.len(),
        st.vault.notes.len(),
        total_words
    );
    d2d.draw_ui_text(&sub, area.x + pad, y, cw, 18.0, 11.5, t.artist_text, false, TextAlign::Left, true);
    y += 30.0;

    // Quick creation pills (type-based starters powered by optional templates)
    let actions = [
        ("Today's Note", 102.0, HitAction::NewTodayJournal),
        ("+ Book", 76.0, HitAction::PromptNewBook),
        ("+ Story", 78.0, HitAction::PromptNewStory),
        ("+ Script", 80.0, HitAction::PromptNewScript),
        ("+ Doc", 72.0, HitAction::PromptNewDocument),
    ];
    let mut ax = area.x + pad;
    for (lbl, bw, act) in actions {
        if ax + bw > area.x + area.w - pad + 4.0 {
            break;
        }
        let br = Rect::new(ax, y, bw, 28.0);
        let hov = st.is_hovered(br);
        d2d.fill_rounded(br.x, br.y, br.w, br.h, 2.0, if hov { t.control_active } else { t.control_bg });
        d2d.draw_ui_text(
            lbl,
            br.x,
            br.y,
            br.w,
            br.h,
            11.0,
            if hov { t.text_bright } else { t.text_muted },
            hov,
            TextAlign::Center,
            true,
        );
        st.push_hit(br, act);
        ax += bw + 8.0;
    }
    y += 44.0;

    // Books row with cover cards, lock/sync badges, optional progress bar, and ⋮ menu
    d2d.draw_ui_text("Books", area.x + pad, y, cw, 18.0, 11.5, t.text_dim, true, TextAlign::Left, true);
    y += 22.0;
    let books = st.vault.books.clone();
    let card_w = 138.0;
    let card_h = 138.0;
    let mut bx = area.x + pad;
    for bk in books.iter().take(5) {
        if bx + card_w > area.x + area.w - pad + 4.0 {
            break;
        }
        let cr = Rect::new(bx, y, card_w, card_h);
        let unlocked = st.is_book_unlocked(&bk.slug);
        let sub_lbl = if bk.meta.encrypted && !unlocked {
            format!("{} ch · Locked", bk.chapter_count)
        } else {
            format!("{} ch", bk.chapter_count)
        };
        draw_cover_card(d2d, st, &bk.slug, &bk.meta.title, &sub_lbl, cr);
        if st.is_hovered(cr) {
            d2d.stroke_rect(cr.x, cr.y, cr.w, cr.h, t.border_focus, 1.0);
        }

        // Top-left status badge: padlock if encrypted, sync dot if sync enabled
        if bk.meta.encrypted {
            let br = Rect::new(cr.x + 7.0, cr.y + 7.0, 18.0, 18.0);
            d2d.fill_rounded(br.x, br.y, br.w, br.h, 2.0, t.top_bg.with_alpha(0.84));
            d2d.draw_lock_icon(br.x + 9.0, br.y + 9.5, !unlocked, if unlocked { t.artist_text } else { t.title_text });
        }
        if bk.meta.sync_enabled {
            let dx = if bk.meta.encrypted { cr.x + 31.0 } else { cr.x + 12.0 };
            d2d.fill_circle(dx, cr.y + 16.0, 3.0, t.settings_accent);
        }

        // Optional chapter progress bar along bottom edge of card
        if st.cfg.show_chapter_progress && bk.chapter_count > 0 && (!bk.meta.encrypted || unlocked) {
            let pct = (bk.done_count as f32 / bk.chapter_count as f32).clamp(0.0, 1.0);
            d2d.fill_rect(cr.x, cr.y + cr.h - 3.0, cr.w, 3.0, t.divider.with_alpha(0.7));
            if pct > 0.0 {
                d2d.fill_rect(cr.x, cr.y + cr.h - 3.0, cr.w * pct, 3.0, t.settings_accent);
            }
        }

        // Triple-dot ⋮ action menu trigger (top-right corner)
        let dot_r = Rect::new(cr.x + cr.w - 24.0, cr.y + 6.0, 18.0, 20.0);
        if st.is_hovered(cr) || st.is_hovered(dot_r) {
            d2d.fill_rounded(dot_r.x, dot_r.y, dot_r.w, dot_r.h, 2.0, t.top_bg.with_alpha(0.88));
        }
        d2d.draw_dots_icon(
            dot_r.x + 9.0,
            dot_r.y + 10.0,
            if st.is_hovered(dot_r) { t.text_bright } else { t.text_muted },
        );
        st.push_hit(cr, HitAction::OpenBook(bk.slug.clone()));
        st.push_hit(dot_r, HitAction::OpenBookMenu(bk.slug.clone(), dot_r.x + dot_r.w, dot_r.y + dot_r.h));
        bx += card_w + 14.0;
    }
    y += card_h + 24.0;

    // Standalone Notes section (keeps stories, scripts, journal, and documents separate from book chapters)
    let standalone_notes: Vec<_> = st
        .vault
        .notes
        .iter()
        .filter(|n| n.kind != crate::core::vault::NoteKind::BookChapter)
        .take(5)
        .cloned()
        .collect();
    let recent_notes: Vec<_> = st.vault.notes.iter().take(6).cloned().collect();

    if !standalone_notes.is_empty() {
        d2d.draw_ui_text("Notes", area.x + pad, y, cw, 18.0, 11.5, t.text_dim, true, TextAlign::Left, true);
        y += 22.0;
        for n in &standalone_notes {
            if y + 32.0 > area.y + area.h - 10.0 {
                break;
            }
            let rr = Rect::new(area.x + pad - 6.0, y, cw + 12.0, 30.0);
            if st.is_hovered(rr) {
                d2d.fill_rect(rr.x, rr.y, rr.w, rr.h, t.hover_row_bg);
            }
            let kind_lbl = match n.kind {
                crate::core::vault::NoteKind::Journal => "JRN",
                crate::core::vault::NoteKind::Story => "STY",
                crate::core::vault::NoteKind::Script => "SCR",
                crate::core::vault::NoteKind::Document => "DOC",
                _ => "NOTE",
            };
            d2d.fill_rounded(rr.x + 6.0, rr.y + 7.0, 34.0, 16.0, 2.0, t.control_bg);
            d2d.draw_ui_text(kind_lbl, rr.x + 6.0, rr.y + 7.0, 34.0, 16.0, 8.5, t.text_dim, true, TextAlign::Center, true);
            d2d.draw_text(&n.title, rr.x + 48.0, rr.y, rr.w - 178.0, rr.h, 12.0, t.title_text, false, TextAlign::Left, true);
            d2d.draw_ui_text(&format!("{}w", n.word_count), rr.x + rr.w - 110.0, rr.y, 72.0, rr.h, 10.5, t.text_dim, false, TextAlign::Right, true);
            let dot_r = Rect::new(rr.x + rr.w - 28.0, rr.y + 5.0, 20.0, 20.0);
            if st.is_hovered(dot_r) {
                d2d.fill_rounded(dot_r.x, dot_r.y, dot_r.w, dot_r.h, 2.0, t.control_active);
            }
            d2d.draw_dots_icon(dot_r.x + 10.0, dot_r.y + 10.0, if st.is_hovered(dot_r) { t.text_bright } else { t.text_dim.with_alpha(0.65) });
            st.push_hit(Rect::new(rr.x, rr.y, rr.w - 32.0, rr.h), HitAction::OpenNote(n.path.clone()));
            st.push_hit(dot_r, HitAction::OpenNoteMenu(n.path.clone(), dot_r.x + dot_r.w, dot_r.y + dot_r.h));
            y += 32.0;
        }
        y += 14.0;
    }

    // Recent pages list with ⋮ menu
    if y + 40.0 <= area.y + area.h - 10.0 {
        d2d.draw_ui_text("Recent", area.x + pad, y, cw, 18.0, 11.5, t.text_dim, true, TextAlign::Left, true);
        y += 22.0;
        for (i, n) in recent_notes.iter().enumerate() {
            if y + 36.0 > area.y + area.h - 10.0 {
                break;
            }
            let rr = Rect::new(area.x + pad - 6.0, y, cw + 12.0, 34.0);
            if st.is_hovered(rr) {
                d2d.fill_rect(rr.x, rr.y, rr.w, rr.h, t.hover_row_bg);
            }
            d2d.draw_ui_text(&format!("{}", i + 1), rr.x + 6.0, rr.y, 24.0, rr.h, 11.0, t.text_dim, false, TextAlign::Left, true);
            let title_x = rr.x + 32.0;
            if n.encrypted {
                let locked = !st.is_book_unlocked(&n.book_slug);
                d2d.draw_lock_icon(title_x + 4.0, rr.y + 11.0, locked, if locked { t.title_text } else { t.artist_text });
            }
            let tx = if n.encrypted { title_x + 14.0 } else { title_x };
            d2d.draw_text(&n.title, tx, rr.y + 3.0, rr.w - 178.0, 16.0, 12.5, t.title_text, false, TextAlign::Left, true);
            let meta_lbl = if n.encrypted && !st.is_book_unlocked(&n.book_slug) {
                format!("{} · Encrypted", n.book_title)
            } else if n.done {
                format!("{} · {} words · Done", n.book_title, n.word_count)
            } else {
                format!("{} · {} words", n.book_title, n.word_count)
            };
            d2d.draw_ui_text(&meta_lbl, tx, rr.y + 18.0, rr.w - 178.0, 13.0, 10.5, t.artist_text, false, TextAlign::Left, true);
            d2d.draw_ui_text(&n.date, rr.x + rr.w - 122.0, rr.y, 86.0, rr.h, 11.0, t.playing_time, false, TextAlign::Right, true);

            let dot_r = Rect::new(rr.x + rr.w - 28.0, rr.y + 7.0, 20.0, 20.0);
            let row_hov = st.is_hovered(rr) || st.is_hovered(dot_r);
            if st.is_hovered(dot_r) {
                d2d.fill_rounded(dot_r.x, dot_r.y, dot_r.w, dot_r.h, 2.0, t.control_active);
            }
            let dot_col = if st.is_hovered(dot_r) {
                t.text_bright
            } else if row_hov {
                t.text_muted
            } else {
                t.text_dim.with_alpha(0.55)
            };
            d2d.draw_dots_icon(dot_r.x + 10.0, dot_r.y + 10.0, dot_col);
            st.push_hit(Rect::new(rr.x, rr.y, rr.w - 32.0, rr.h), HitAction::OpenNote(n.path.clone()));
            st.push_hit(dot_r, HitAction::OpenNoteMenu(n.path.clone(), dot_r.x + dot_r.w, dot_r.y + dot_r.h));
            y += 36.0;
        }
    }
}

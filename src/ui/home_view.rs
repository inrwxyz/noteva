use crate::ui::d2d::{D2d, TextAlign};
use crate::ui::side_panel::draw_cover_card;
use crate::ui::state::{AppState, HitAction, Rect};

pub fn draw(d2d: &mut D2d, st: &mut AppState, area: Rect, ambient: bool) {
    let t = st.theme.clone();
    d2d.fill_rect(area.x, area.y, area.w, area.h, if ambient { t.main_bg.with_alpha(0.76) } else { t.main_bg });

    let pad = 28.0;
    let cw = (area.w - pad * 2.0).max(200.0);
    let mut y = area.y + 24.0;

    d2d.draw_text("Noteva", area.x + pad, y, cw, 30.0, 22.0, t.title_text, true, TextAlign::Left, true);
    y += 28.0;
    let total_words: usize = st.vault.notes.iter().map(|n| n.word_count).sum();
    let sub = format!("{} books · {} pages · {} words", st.vault.books.len(), st.vault.notes.len(), total_words);
    d2d.draw_ui_text(&sub, area.x + pad, y, cw, 18.0, 11.5, t.artist_text, false, TextAlign::Left, true);
    y += 30.0;

    // Quick action pills (soft matte surface, zero loud wireframes)
    let actions = [
        ("Today's Note", HitAction::NewTodayJournal),
        ("+ New Book", HitAction::PromptNewBook),
        ("+ New Story", HitAction::PromptNewStory),
    ];
    let mut ax = area.x + pad;
    for (lbl, act) in actions {
        let bw = 108.0;
        let br = Rect::new(ax, y, bw, 28.0);
        let hov = st.is_hovered(br);
        d2d.fill_rounded(br.x, br.y, br.w, br.h, 2.0, if hov { t.control_active } else { t.control_bg });
        d2d.draw_ui_text(lbl, br.x, br.y, br.w, br.h, 11.5, if hov { t.text_bright } else { t.text_muted }, hov, TextAlign::Center, true);
        st.push_hit(br, act);
        ax += bw + 10.0;
    }
    y += 46.0;

    // Books row (album-art style covers)
    d2d.draw_ui_text("Books", area.x + pad, y, cw, 18.0, 11.5, t.text_dim, true, TextAlign::Left, true);
    y += 24.0;
    let books = st.vault.books.clone();
    let card_w = 138.0;
    let card_h = 138.0;
    let mut bx = area.x + pad;
    for bk in books.iter().take(4) {
        if bx + card_w > area.x + area.w - pad + 4.0 {
            break;
        }
        let cr = Rect::new(bx, y, card_w, card_h);
        draw_cover_card(d2d, st, &bk.slug, &bk.meta.title, &format!("{} ch", bk.chapter_count), cr);
        if st.is_hovered(cr) {
            d2d.stroke_rect(cr.x, cr.y, cr.w, cr.h, t.border_focus, 1.0);
        }
        st.push_hit(cr, HitAction::OpenBook(bk.slug.clone()));
        bx += card_w + 14.0;
    }
    y += card_h + 26.0;

    // Recent pages list (exact FOLIO matte row rhythm)
    d2d.draw_ui_text("Recent Notes", area.x + pad, y, cw, 18.0, 11.5, t.text_dim, true, TextAlign::Left, true);
    y += 22.0;
    let notes = st.vault.notes.clone();
    for (i, n) in notes.iter().take(10).enumerate() {
        if y + 36.0 > area.y + area.h - 10.0 {
            break;
        }
        let rr = Rect::new(area.x + pad - 6.0, y, cw + 12.0, 34.0);
        if st.is_hovered(rr) {
            d2d.fill_rect(rr.x, rr.y, rr.w, rr.h, t.hover_row_bg);
        }
        d2d.draw_ui_text(&format!("{}", i + 1), rr.x + 6.0, rr.y, 24.0, rr.h, 11.0, t.text_dim, false, TextAlign::Left, true);
        d2d.draw_text(&n.title, rr.x + 32.0, rr.y + 3.0, rr.w - 140.0, 16.0, 12.5, t.title_text, false, TextAlign::Left, true);
        d2d.draw_ui_text(&format!("{} · {} words", n.book_title, n.word_count), rr.x + 32.0, rr.y + 18.0, rr.w - 140.0, 13.0, 10.5, t.artist_text, false, TextAlign::Left, true);
        d2d.draw_ui_text(&n.date, rr.x + rr.w - 98.0, rr.y, 88.0, rr.h, 11.0, t.playing_time, false, TextAlign::Right, true);
        st.push_hit(rr, HitAction::OpenNote(n.path.clone()));
        y += 36.0;
    }
}

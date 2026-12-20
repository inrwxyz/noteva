use crate::ui::d2d::{D2d, TextAlign};
use crate::ui::side_panel::draw_cover_card;
use crate::ui::state::{AppState, HitAction, Rect};

pub fn draw(d2d: &mut D2d, st: &mut AppState, area: Rect, ambient: bool) {
    let t = st.theme.clone();
    d2d.fill_rect(area.x, area.y, area.w, area.h, if ambient { t.main_bg.with_alpha(0.76) } else { t.main_bg });

    let pad = 28.0;
    let cw = (area.w - pad * 2.0).max(200.0);
    let mut y = area.y + 22.0;

    d2d.draw_text("Books", area.x + pad, y, cw - 120.0, 28.0, 19.0, t.title_text, true, TextAlign::Left, true);
    let nb_r = Rect::new(area.x + area.w - pad - 104.0, y, 104.0, 28.0);
    let nb_h = st.is_hovered(nb_r);
    d2d.fill_rounded(nb_r.x, nb_r.y, nb_r.w, nb_r.h, 2.0, if nb_h { t.control_active } else { t.control_bg });
    d2d.draw_ui_text("+ New Book", nb_r.x, nb_r.y, nb_r.w, nb_r.h, 11.5, t.text_bright, false, TextAlign::Center, true);
    st.push_hit(nb_r, HitAction::PromptNewBook);
    y += 42.0;

    let books = st.vault.books.clone();
    let card_w = 166.0;
    let card_h = 166.0;
    let gap = 18.0;
    let cols = ((cw + gap) / (card_w + gap)).floor().max(1.0) as usize;

    d2d.push_clip(area.x, y, area.w, area.y + area.h - y);
    let mut row_y = y - st.scroll_list;
    for (i, bk) in books.iter().enumerate() {
        let col = i % cols;
        if col == 0 && i > 0 {
            row_y += card_h + 62.0;
        }
        let cx = area.x + pad + col as f32 * (card_w + gap);
        let cr = Rect::new(cx, row_y, card_w, card_h);
        draw_cover_card(d2d, st, &bk.slug, &bk.meta.title, &bk.meta.subtitle, cr);
        if st.is_hovered(cr) {
            d2d.stroke_rect(cr.x, cr.y, cr.w, cr.h, t.border_focus, 1.0);
        }
        st.push_hit(cr, HitAction::OpenBook(bk.slug.clone()));

        d2d.draw_ui_text(
            &format!("{} chapters", bk.chapter_count),
            cx,
            row_y + card_h + 6.0,
            card_w,
            16.0,
            11.0,
            t.text_muted,
            false,
            TextAlign::Left,
            true,
        );

        let b1 = Rect::new(cx, row_y + card_h + 25.0, 80.0, 22.0);
        let b2 = Rect::new(cx + 86.0, row_y + card_h + 25.0, 80.0, 22.0);
        d2d.fill_rounded(b1.x, b1.y, b1.w, b1.h, 2.0, if st.is_hovered(b1) { t.control_active } else { t.control_bg });
        d2d.draw_ui_text("+ Chapter", b1.x, b1.y, b1.w, b1.h, 10.5, t.text_bright, false, TextAlign::Center, true);
        d2d.fill_rounded(b2.x, b2.y, b2.w, b2.h, 2.0, if st.is_hovered(b2) { t.control_active } else { t.control_bg });
        d2d.draw_ui_text("Set Cover", b2.x, b2.y, b2.w, b2.h, 10.5, t.text_muted, false, TextAlign::Center, true);
        st.push_hit(b1, HitAction::PromptNewChapter(bk.slug.clone()));
        st.push_hit(b2, HitAction::SetBookCover(bk.slug.clone()));
    }
    d2d.pop_clip();
}

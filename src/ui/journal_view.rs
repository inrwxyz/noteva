use crate::core::vault::NoteKind;
use crate::ui::d2d::{D2d, TextAlign};
use crate::ui::state::{AppState, HitAction, Rect};

pub fn draw(d2d: &mut D2d, st: &mut AppState, area: Rect, ambient: bool) {
    let t = st.theme.clone();
    d2d.fill_rect(area.x, area.y, area.w, area.h, if ambient { t.main_bg.with_alpha(0.76) } else { t.main_bg });

    let pad = 28.0;
    let cw = (area.w - pad * 2.0).max(200.0);
    let mut y = area.y + 22.0;

    d2d.draw_text("Journal & Stories", area.x + pad, y, cw - 220.0, 28.0, 19.0, t.title_text, true, TextAlign::Left, true);
    let b1 = Rect::new(area.x + area.w - pad - 208.0, y, 100.0, 28.0);
    let b2 = Rect::new(area.x + area.w - pad - 100.0, y, 100.0, 28.0);
    d2d.fill_rounded(b1.x, b1.y, b1.w, b1.h, 2.0, if st.is_hovered(b1) { t.control_active } else { t.control_bg });
    d2d.draw_ui_text("+ Today", b1.x, b1.y, b1.w, b1.h, 11.5, t.text_bright, false, TextAlign::Center, true);
    d2d.fill_rounded(b2.x, b2.y, b2.w, b2.h, 2.0, if st.is_hovered(b2) { t.control_active } else { t.control_bg });
    d2d.draw_ui_text("+ Story", b2.x, b2.y, b2.w, b2.h, 11.5, t.text_bright, false, TextAlign::Center, true);
    st.push_hit(b1, HitAction::NewTodayJournal);
    st.push_hit(b2, HitAction::PromptNewStory);
    y += 42.0;

    let mut entries: Vec<_> = st.vault.notes.clone();
    entries.sort_by(|a, b| b.date.cmp(&a.date).then_with(|| a.title.cmp(&b.title)));

    d2d.push_clip(area.x, y, area.w, area.y + area.h - y);
    let mut ry = y - st.scroll_list;
    for (idx, n) in entries.iter().enumerate() {
        if ry + 40.0 > y && ry < area.y + area.h {
            let rr = Rect::new(area.x + pad - 6.0, ry, cw + 12.0, 38.0);
            let active = st.active_note.as_ref() == Some(&n.path);
            if active {
                d2d.fill_rect(rr.x, rr.y, rr.w, rr.h, t.playing_row_bg);
            } else if st.is_hovered(rr) {
                d2d.fill_rect(rr.x, rr.y, rr.w, rr.h, t.hover_row_bg);
            }
            let kind_lbl = match n.kind {
                NoteKind::BookChapter => "Book",
                NoteKind::Journal => "Journal",
                NoteKind::Story => "Story",
                NoteKind::General => "Note",
            };
            d2d.draw_ui_text(&format!("{}", idx + 1), rr.x + 8.0, rr.y, 24.0, rr.h, 11.0, t.text_dim, false, TextAlign::Left, true);
            d2d.draw_text(&n.title, rr.x + 34.0, rr.y + 4.0, rr.w - 190.0, 17.0, 13.0, t.title_text, active, TextAlign::Left, true);
            d2d.draw_ui_text(
                &format!("{} · {} · {} words", kind_lbl, n.book_title, n.word_count),
                rr.x + 34.0,
                rr.y + 21.0,
                rr.w - 190.0,
                14.0,
                10.5,
                t.artist_text,
                false,
                TextAlign::Left,
                true,
            );
            d2d.draw_ui_text(&n.date, rr.x + rr.w - 134.0, rr.y, 82.0, rr.h, 11.0, t.playing_time, false, TextAlign::Right, true);

            let del_r = Rect::new(rr.x + rr.w - 40.0, rr.y + 9.0, 30.0, 20.0);
            if st.is_hovered(rr) {
                if st.is_hovered(del_r) {
                    d2d.fill_rounded(del_r.x, del_r.y, del_r.w, del_r.h, 2.0, t.control_hover);
                }
                d2d.draw_ui_text("Del", del_r.x, del_r.y, del_r.w, del_r.h, 10.0, t.text_dim, false, TextAlign::Center, true);
                st.push_hit(del_r, HitAction::DeleteNote(n.path.clone()));
            }
            st.push_hit(Rect::new(rr.x, rr.y, rr.w - 46.0, rr.h), HitAction::OpenNote(n.path.clone()));
        }
        ry += 40.0;
    }
    d2d.pop_clip();
}

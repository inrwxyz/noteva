use crate::core::vault::NoteKind;
use crate::ui::d2d::{D2d, TextAlign};
use crate::ui::icons::{draw_check_box, draw_kind_icon};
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

    let title = if st.select_mode {
        format!("Select Documents ({})", st.selected_docs.len())
    } else {
        "Journal & Library".to_string()
    };
    d2d.draw_text(&title, Rect::new(area.x + pad, y, (cw - 390.0).max(120.0), 28.0), 19.0, t.title_text, crate::ui::d2d::TextStyle::new(true, TextAlign::Left, true));

    let mut rx = area.x + area.w - pad;
    if st.select_mode {
        // Multi-select mode offers strictly Create Book from Selected + Cancel (no bulk delete).
        let can_create = !st.selected_docs.is_empty();
        let create_r = Rect::new(rx - 178.0, y, 178.0, 28.0);
        rx -= 186.0;
        let cancel_r = Rect::new(rx - 68.0, y, 68.0, 28.0);
        d2d.fill_rounded(
            create_r.x,
            create_r.y,
            create_r.w,
            create_r.h,
            2.0,
            if can_create { t.control_active } else { t.control_bg },
        );
        d2d.stroke_rounded(Rect::new(create_r.x, create_r.y, create_r.w, create_r.h), 2.0, if can_create { t.border_focus } else { t.divider }, 1.0);
        d2d.draw_ui_text("Create Book from Selected", Rect::new(create_r.x, create_r.y, create_r.w, create_r.h), 10.8, if can_create { t.text_bright } else { t.text_dim }, crate::ui::d2d::TextStyle::new(can_create, TextAlign::Center, true));
        if can_create {
            st.push_hit(create_r, HitAction::PromptCreateBookFromSelected);
        }
        d2d.fill_rounded(cancel_r.x, cancel_r.y, cancel_r.w, cancel_r.h, 2.0, t.control_bg);
        d2d.stroke_rounded(Rect::new(cancel_r.x, cancel_r.y, cancel_r.w, cancel_r.h), 2.0, t.divider, 1.0);
        d2d.draw_ui_text("Cancel", Rect::new(cancel_r.x, cancel_r.y, cancel_r.w, cancel_r.h), 11.0, t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
        st.push_hit(cancel_r, HitAction::ToggleSelectMode);
    } else {
        for (lbl, bw, act) in [
            ("Select", 62.0, HitAction::ToggleSelectMode),
            ("+ Doc", 64.0, HitAction::PromptNewDocument),
            ("+ Script", 72.0, HitAction::PromptNewScript),
            ("+ Story", 70.0, HitAction::PromptNewStory),
            ("+ Today", 74.0, HitAction::NewTodayJournal),
        ] {
            let br = Rect::new(rx - bw, y, bw, 28.0);
            let hov = st.is_hovered(br);
            d2d.fill_rounded(br.x, br.y, br.w, br.h, 2.0, if hov { t.control_active } else { t.control_bg });
            d2d.draw_ui_text(lbl, Rect::new(br.x, br.y, br.w, br.h), 11.0, t.text_bright, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
            st.push_hit(br, act);
            rx -= bw + 7.0;
        }
    }
    y += 42.0;

    let mut entries: Vec<_> = st
        .vault
        .notes
        .iter()
        .filter(|n| !st.select_mode || !n.external)
        .cloned()
        .collect();
    entries.sort_by(|a, b| b.date.cmp(&a.date).then_with(|| a.title.cmp(&b.title)));

    d2d.push_clip(area.x, y, area.w, area.y + area.h - y);
    let mut ry = y - st.scroll_list;
    for n in &entries {
        if ry + 40.0 > y && ry < area.y + area.h {
            let rr = Rect::new(area.x + pad - 6.0, ry, cw + 12.0, 38.0);
            let selected = st.selected_docs.contains(&n.path);
            let active = !st.select_mode && st.active_note.as_ref() == Some(&n.path);
            if active || selected {
                d2d.fill_rect(rr.x, rr.y, rr.w, rr.h, t.playing_row_bg);
            } else if st.is_hovered(rr) {
                d2d.fill_rect(rr.x, rr.y, rr.w, rr.h, t.hover_row_bg);
            }

            if st.select_mode {
                draw_check_box(
                    d2d,
                    Rect::new(rr.x + 8.0, rr.y + 11.5, 15.0, 15.0),
                    selected,
                    (t.settings_accent, t.border_focus, t.main_bg),
                );
            } else {
                draw_kind_icon(d2d, n.kind, rr.x + 16.0, rr.y + 19.0, t.artist_text);
            }

            let kind_lbl = match n.kind {
                NoteKind::BookChapter => "Book",
                NoteKind::Journal => "Journal",
                NoteKind::Story => "Story",
                NoteKind::Script => "Script",
                NoteKind::Document => "Doc",
                NoteKind::General => "Note",
            };
            let mut tx = rr.x + 34.0;
            if n.encrypted {
                let locked = !st.is_book_unlocked(&n.book_slug);
                d2d.draw_lock_icon(tx + 4.0, rr.y + 12.0, locked, if locked { t.title_text } else { t.artist_text });
                tx += 14.0;
            }
            d2d.draw_text(&n.title, Rect::new(tx, rr.y + 4.0, rr.w - 198.0, 17.0), 13.0, t.title_text, crate::ui::d2d::TextStyle::new(active || selected, TextAlign::Left, true));
            let sub = if n.encrypted && !st.is_book_unlocked(&n.book_slug) {
                format!("{kind_lbl} · {} · Encrypted", n.book_title)
            } else if n.done {
                format!("{kind_lbl} · {} · {} words · Done", n.book_title, n.word_count)
            } else {
                format!("{kind_lbl} · {} · {} words", n.book_title, n.word_count)
            };
            d2d.draw_ui_text(&sub, Rect::new(tx, rr.y + 21.0, rr.w - 198.0, 14.0), 10.5, t.artist_text, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
            d2d.draw_ui_text(&n.date, Rect::new(rr.x + rr.w - 122.0, rr.y, 82.0, rr.h), 11.0, t.playing_time, crate::ui::d2d::TextStyle::new(false, TextAlign::Right, true));

            if st.select_mode {
                st.push_hit(rr, HitAction::ToggleSelectDoc(n.path.clone()));
            } else {
                let dot_r = Rect::new(rr.x + rr.w - 30.0, rr.y + 9.0, 20.0, 20.0);
                if st.is_hovered(rr) || st.is_hovered(dot_r) {
                    if st.is_hovered(dot_r) {
                        d2d.fill_rounded(dot_r.x, dot_r.y, dot_r.w, dot_r.h, 2.0, t.control_active);
                    }
                    d2d.draw_dots_icon(dot_r.x + 10.0, dot_r.y + 10.0, if st.is_hovered(dot_r) { t.text_bright } else { t.text_muted });
                }
                st.push_hit(dot_r, HitAction::OpenNoteMenu(n.path.clone(), dot_r.x + dot_r.w, dot_r.y + dot_r.h));
                st.push_hit(Rect::new(rr.x, rr.y, rr.w - 34.0, rr.h), HitAction::OpenNote(n.path.clone()));
            }
        }
        ry += 40.0;
    }
    d2d.pop_clip();
}

use crate::core::vault::NoteKind;
use crate::ui::d2d::{D2d, TextAlign};
use crate::ui::icons::draw_kind_icon;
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
    let doc_count = st.vault.notes.iter().filter(|n| n.kind != NoteKind::BookChapter).count();
    let page_lbl = if doc_count == 1 { "note" } else { "notes" };
    let sub = format!("{doc_count} {page_lbl} · {total_words} words");
    d2d.draw_ui_text(&sub, area.x + pad, y, cw, 18.0, 11.5, t.artist_text, false, TextAlign::Left, true);
    y += 32.0;

    // Larger template-style quick creation cards with vector icons.
    let actions = [
        ("Today's Note", "Daily entry", NoteKind::Journal, HitAction::NewTodayJournal),
        ("New Book", "Chapters & docs", NoteKind::BookChapter, HitAction::PromptNewBook),
        ("New Story", "Scene starter", NoteKind::Story, HitAction::PromptNewStory),
        ("New Script", "Act structure", NoteKind::Script, HitAction::PromptNewScript),
        ("New Doc", "Blank or template", NoteKind::Document, HitAction::PromptNewDocument),
    ];
    let gap = 10.0;
    let cols = actions.len() as f32;
    let card_w = ((cw - gap * (cols - 1.0)) / cols).clamp(96.0, 178.0);
    let card_h = 62.0;
    let mut ax = area.x + pad;
    for (lbl, hint, kind, act) in actions {
        if ax + card_w > area.x + area.w - pad + 4.0 {
            break;
        }
        let br = Rect::new(ax, y, card_w, card_h);
        let hov = st.is_hovered(br);
        d2d.fill_rounded(br.x, br.y, br.w, br.h, 2.0, if hov { t.control_active } else { t.card_bg() });
        d2d.stroke_rounded(br.x, br.y, br.w, br.h, 2.0, if hov { t.border_focus } else { t.divider }, 1.0);
        draw_kind_icon(d2d, kind, br.x + 18.0, br.y + 22.0, if hov { t.settings_accent } else { t.title_text });
        d2d.draw_ui_text(
            "+",
            br.x + br.w - 22.0,
            br.y + 8.0,
            14.0,
            16.0,
            12.5,
            if hov { t.text_bright } else { t.text_dim },
            false,
            TextAlign::Center,
            true,
        );
        d2d.draw_ui_text(lbl, br.x + 12.0, br.y + 34.0, br.w - 20.0, 14.0, 11.2, t.text_bright, true, TextAlign::Left, true);
        d2d.draw_ui_text(hint, br.x + 12.0, br.y + 47.0, br.w - 20.0, 12.0, 9.4, t.text_dim, false, TextAlign::Left, true);
        st.push_hit(br, act);
        ax += card_w + gap;
    }
    y += card_h + 26.0;

    // Documents & Notes section (Books & Scripts live in the dedicated Books & Scripts tab).
    let docs_notes: Vec<_> = st
        .vault
        .notes
        .iter()
        .filter(|n| n.kind != NoteKind::BookChapter)
        .cloned()
        .collect();

    d2d.draw_ui_text("Notes & Documents", area.x + pad, y, cw, 18.0, 11.5, t.text_dim, true, TextAlign::Left, true);
    y += 24.0;

    if docs_notes.is_empty() {
        let er = Rect::new(area.x + pad, y, cw, 64.0);
        d2d.fill_rounded(er.x, er.y, er.w, er.h, 2.0, t.card_bg());
        d2d.stroke_rounded(er.x, er.y, er.w, er.h, 2.0, t.divider, 1.0);
        d2d.draw_ui_text(
            "No documents yet — use the quick cards above to create one.",
            er.x + 16.0,
            er.y,
            er.w - 32.0,
            er.h,
            11.2,
            t.text_dim,
            false,
            TextAlign::Center,
            true,
        );
        return;
    }

    for n in docs_notes.iter().take(12) {
        if y + 36.0 > area.y + area.h - 10.0 {
            break;
        }
        let rr = Rect::new(area.x + pad - 6.0, y, cw + 12.0, 34.0);
        if st.is_hovered(rr) {
            d2d.fill_rounded(rr.x, rr.y, rr.w, rr.h, 2.0, t.hover_row_bg);
        }
        draw_kind_icon(d2d, n.kind, rr.x + 16.0, rr.y + 17.0, t.artist_text);
        d2d.draw_text(&n.title, rr.x + 34.0, rr.y + 3.0, rr.w - 178.0, 16.0, 12.5, t.title_text, false, TextAlign::Left, true);
        let scope = if n.external {
            format!("{} · External · {} words", n.book_title, n.word_count)
        } else if n.done {
            format!("{} · {} words · Done", n.book_title, n.word_count)
        } else {
            format!("{} · {} words", n.book_title, n.word_count)
        };
        d2d.draw_ui_text(&scope, rr.x + 34.0, rr.y + 18.0, rr.w - 178.0, 13.0, 10.2, t.artist_text, false, TextAlign::Left, true);
        d2d.draw_ui_text(&n.date, rr.x + rr.w - 122.0, rr.y, 86.0, rr.h, 10.8, t.playing_time, false, TextAlign::Right, true);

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

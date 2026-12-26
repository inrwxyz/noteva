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

    // Header row: Noteva title left, Folder dropdown + Add Folder right.
    let add_f_w = 92.0;
    let drop_w = 136.0;
    let add_f_r = Rect::new(area.x + area.w - pad - add_f_w, y + 2.0, add_f_w, 26.0);
    let drop_r = Rect::new(add_f_r.x - drop_w - 6.0, y + 2.0, drop_w, 26.0);
    st.home_folder_btn_rect = drop_r;

    d2d.draw_text("Noteva", Rect::new(area.x + pad, y, (drop_r.x - (area.x + pad) - 12.0).max(80.0), 30.0), 22.0, t.title_text, crate::ui::d2d::TextStyle::new(true, TextAlign::Left, true));

    let filter_label = match &st.home_folder_filter {
        None => "All Folders".to_string(),
        Some(p) => p
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("Folder")
            .to_string(),
    };
    let dhov = st.is_hovered(drop_r) || st.home_folder_menu_open;
    d2d.fill_rounded(drop_r.x, drop_r.y, drop_r.w, drop_r.h, 2.0, if dhov { t.control_active } else { t.control_bg });
    d2d.stroke_rounded(Rect::new(drop_r.x, drop_r.y, drop_r.w, drop_r.h), 2.0, if st.home_folder_menu_open { t.border_focus } else { t.divider }, 1.0);
    d2d.draw_ui_text(&filter_label, Rect::new(drop_r.x + 10.0, drop_r.y, drop_r.w - 26.0, drop_r.h), 10.6, t.text_bright, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
    let dcx = drop_r.x + drop_r.w - 11.0;
    let dcy = drop_r.y + drop_r.h * 0.5;
    d2d.draw_line(dcx - 2.6, dcy - 1.2, dcx, dcy + 1.5, t.text_muted, 1.15);
    d2d.draw_line(dcx, dcy + 1.5, dcx + 2.6, dcy - 1.2, t.text_muted, 1.15);
    st.push_hit(drop_r, HitAction::ToggleHomeFolderMenu);

    let ahov = st.is_hovered(add_f_r);
    d2d.fill_rounded(add_f_r.x, add_f_r.y, add_f_r.w, add_f_r.h, 2.0, if ahov { t.control_active } else { t.control_bg });
    d2d.stroke_rounded(Rect::new(add_f_r.x, add_f_r.y, add_f_r.w, add_f_r.h), 2.0, if ahov { t.border_focus } else { t.divider }, 1.0);
    d2d.draw_ui_text("+ Add Folder", Rect::new(add_f_r.x, add_f_r.y, add_f_r.w, add_f_r.h), 10.6, t.text_bright, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
    st.push_hit(add_f_r, HitAction::AddExternalFolder);

    y += 28.0;
    let docs_notes: Vec<_> = st
        .vault
        .notes
        .iter()
        .filter(|n| n.kind != NoteKind::BookChapter)
        .filter(|n| match &st.home_folder_filter {
            None => true,
            Some(fp) => n.path.starts_with(fp),
        })
        .cloned()
        .collect();
    let total_words: usize = docs_notes.iter().map(|n| n.word_count).sum();
    let doc_count = docs_notes.len();
    let page_lbl = if doc_count == 1 { "note" } else { "notes" };
    let sub = format!("{doc_count} {page_lbl} · {total_words} words");
    d2d.draw_ui_text(&sub, Rect::new(area.x + pad, y, cw, 18.0), 11.5, t.artist_text, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
    y += 30.0;

    // Minimal template-style quick creation cards (no subtitle clutter).
    let actions = [
        ("Today's Note", NoteKind::Journal, HitAction::NewTodayJournal),
        ("New Book", NoteKind::BookChapter, HitAction::PromptNewBook),
        ("New Story", NoteKind::Story, HitAction::PromptNewStory),
        ("New Script", NoteKind::Script, HitAction::PromptNewScript),
        ("New Doc", NoteKind::Document, HitAction::PromptNewDocument),
        ("Canvas", NoteKind::General, HitAction::OpenCanvas),
    ];
    let gap = 10.0;
    let cols = actions.len() as f32;
    let card_w = ((cw - gap * (cols - 1.0)) / cols).clamp(96.0, 178.0);
    let card_h = 46.0;
    let mut ax = area.x + pad;
    for (lbl, kind, act) in actions {
        if ax + card_w > area.x + area.w - pad + 4.0 {
            break;
        }
        let br = Rect::new(ax, y, card_w, card_h);
        let hov = st.is_hovered(br);
        d2d.fill_rounded(br.x, br.y, br.w, br.h, 2.0, if hov { t.control_active } else { t.card_bg() });
        d2d.stroke_rounded(Rect::new(br.x, br.y, br.w, br.h), 2.0, if hov { t.border_focus } else { t.divider }, 1.0);
        draw_kind_icon(d2d, kind, br.x + 16.0, br.y + card_h * 0.5, if hov { t.settings_accent } else { t.title_text });
        d2d.draw_ui_text(lbl, Rect::new(br.x + 30.0, br.y, br.w - 48.0, card_h), 11.2, t.text_bright, crate::ui::d2d::TextStyle::new(true, TextAlign::Left, true));
        d2d.draw_ui_text("+", Rect::new(br.x + br.w - 20.0, br.y, 14.0, card_h), 12.5, if hov { t.text_bright } else { t.text_dim }, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
        st.push_hit(br, act);
        ax += card_w + gap;
    }
    y += card_h + 24.0;

    d2d.draw_ui_text("Notes & Documents", Rect::new(area.x + pad, y, cw, 18.0), 11.5, t.text_dim, crate::ui::d2d::TextStyle::new(true, TextAlign::Left, true));
    y += 24.0;

    if docs_notes.is_empty() {
        let er = Rect::new(area.x + pad, y, cw, 64.0);
        d2d.fill_rounded(er.x, er.y, er.w, er.h, 2.0, t.card_bg());
        d2d.stroke_rounded(Rect::new(er.x, er.y, er.w, er.h), 2.0, t.divider, 1.0);
        d2d.draw_ui_text("No documents yet — use the quick cards above or link a folder.", Rect::new(er.x + 16.0, er.y, er.w - 32.0, er.h), 11.2, t.text_dim, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
    } else {
        for n in docs_notes.iter().take(12) {
            if y + 36.0 > area.y + area.h - 10.0 {
                break;
            }
            let rr = Rect::new(area.x + pad - 6.0, y, cw + 12.0, 34.0);
            if st.is_hovered(rr) {
                d2d.fill_rounded(rr.x, rr.y, rr.w, rr.h, 2.0, t.hover_row_bg);
            }
            draw_kind_icon(d2d, n.kind, rr.x + 16.0, rr.y + 17.0, t.artist_text);
            d2d.draw_text(&n.title, Rect::new(rr.x + 34.0, rr.y + 3.0, rr.w - 178.0, 16.0), 12.5, t.title_text, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
            let scope = if n.external {
                format!("{} · External · {} words", n.book_title, n.word_count)
            } else if n.done {
                format!("{} · {} words · Done", n.book_title, n.word_count)
            } else {
                format!("{} · {} words", n.book_title, n.word_count)
            };
            d2d.draw_ui_text(&scope, Rect::new(rr.x + 34.0, rr.y + 18.0, rr.w - 178.0, 13.0), 10.2, t.artist_text, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
            d2d.draw_ui_text(&n.date, Rect::new(rr.x + rr.w - 122.0, rr.y, 86.0, rr.h), 10.8, t.playing_time, crate::ui::d2d::TextStyle::new(false, TextAlign::Right, true));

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

    // Folder switcher dropdown menu drawn last on top of Home content.
    if st.home_folder_menu_open {
        let mut items: Vec<(String, bool, HitAction)> = Vec::new();
        items.push(("All Folders".to_string(), st.home_folder_filter.is_none(), HitAction::SetHomeFolderFilter(None)));
        let vname = st.vault.root.file_name().and_then(|s| s.to_str()).unwrap_or("Main Vault").to_string();
        items.push((format!("{vname} (Vault)"), st.home_folder_filter.as_ref() == Some(&st.vault.root), HitAction::SetHomeFolderFilter(Some(st.vault.root.clone()))));
        for fp in &st.cfg.external_folders {
            let lbl = fp.file_name().and_then(|s| s.to_str()).unwrap_or("External").to_string();
            items.push((lbl, st.home_folder_filter.as_ref() == Some(fp), HitAction::SetHomeFolderFilter(Some(fp.clone()))));
        }
        items.push(("+ Add External Folder…".to_string(), false, HitAction::AddExternalFolder));
        items.push(("Switch Active Vault…".to_string(), false, HitAction::ChangeVaultDir));

        let mw = 212.0;
        let row_h = 25.0;
        let mh = items.len() as f32 * row_h + 8.0;
        let mx = (drop_r.x + drop_r.w - mw).max(area.x + 8.0);
        let my = drop_r.y + drop_r.h + 4.0;
        let mr = Rect::new(mx, my, mw, mh);
        st.home_folder_menu_rect = mr;
        d2d.fill_rounded(mr.x, mr.y, mr.w, mr.h, 2.0, t.top_bg.with_alpha(0.98));
        d2d.stroke_rounded(Rect::new(mr.x, mr.y, mr.w, mr.h), 2.0, t.border_focus, 1.0);
        for (i, (lbl, active, act)) in items.into_iter().enumerate() {
            let rr = Rect::new(mr.x + 4.0, mr.y + 4.0 + i as f32 * row_h, mw - 8.0, row_h);
            if active || st.is_hovered(rr) {
                d2d.fill_rounded(rr.x, rr.y, rr.w, rr.h, 2.0, t.control_active);
            }
            d2d.draw_ui_text(&lbl, Rect::new(rr.x + 8.0, rr.y, rr.w - 16.0, rr.h), 10.8, if active { t.settings_accent } else { t.text_bright }, crate::ui::d2d::TextStyle::new(active, TextAlign::Left, true));
            st.push_hit(rr, act);
        }
    } else {
        st.home_folder_menu_rect = Rect::new(-200.0, -200.0, 0.0, 0.0);
    }
}

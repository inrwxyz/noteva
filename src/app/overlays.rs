use super::*;

pub(crate) fn draw_ambient(d2d: &D2d, st: &AppState, w: f32, h: f32) -> bool {
    let t = &st.theme;
    let style = st.cfg.bg_style;
    if style == BgStyle::Standard || st.view == View::Settings {
        return false;
    }
    let bh = (h - TOP_BAR_H - BOTTOM_BAR_H).max(1.0);
    match style {
        BgStyle::Standard => false,
        BgStyle::Horizon => {
            let a = if t.is_light { 0.08 } else { 0.11 };
            d2d.fill_linear_gradient(crate::ui::state::Rect::new(0.0, TOP_BAR_H, w, bh), t.title_text.with_alpha(a), t.main_bg.with_alpha(0.0), false);
            true
        }
        BgStyle::Glow => {
            let a = if t.is_light { 0.11 } else { 0.16 };
            d2d.fill_radial_glow((w * 0.80, h * 0.24), (w * 0.56, h * 0.56), t.title_text.with_alpha(a), crate::ui::state::Rect::new(0.0, TOP_BAR_H, w, bh));
            d2d.fill_radial_glow((w * 0.20, h * 0.80), (w * 0.48, h * 0.48), t.artist_text.with_alpha(a * 0.72), crate::ui::state::Rect::new(0.0, TOP_BAR_H, w, bh));
            true
        }
        BgStyle::Palette => {
            let slug = st.active_note_entry().map(|n| n.book_slug.as_str()).unwrap_or("");
            let a = if t.is_light { 0.12 } else { 0.18 };
            if let Some((_, pal)) = st.cover_ambient.get(slug) {
                d2d.fill_radial_glow((w * 0.78, h * 0.28), (w * 0.52, h * 0.52), pal.with_alpha(a), crate::ui::state::Rect::new(0.0, TOP_BAR_H, w, bh));
            } else {
                d2d.fill_radial_glow((w * 0.78, h * 0.28), (w * 0.52, h * 0.52), t.title_text.with_alpha(a * 0.8), crate::ui::state::Rect::new(0.0, TOP_BAR_H, w, bh));
            }
            true
        }
    }
}

pub(crate) fn draw_bottom_bar(d2d: &mut D2d, st: &mut AppState, w: f32, h: f32) {
    let t = st.theme.clone();
    let y = h - BOTTOM_BAR_H;
    d2d.fill_rect(0.0, y, w, BOTTOM_BAR_H, t.bottom_bg);
    d2d.draw_line(0.0, y + 0.5, w, y + 0.5, t.divider, 1.0);

    let is_enc = st.active_note_entry().map(|n| n.encrypted).unwrap_or(false);
    let ext = if is_enc { ".md.enc" } else { ".md" };
    let save_lbl = if st.editor_dirty {
        format!("Editing · {ext}")
    } else {
        format!("Saved · {ext}")
    };
    d2d.draw_ui_text(&save_lbl, crate::ui::state::Rect::new(16.0, y, 126.0, BOTTOM_BAR_H), 10.5, t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));

    let words = count_words(&st.editor_text);
    let read_m = (words / 200).max(1);
    let sync_tag = match &st.sync_status {
        SyncStatus::Syncing(_) => " · Syncing",
        SyncStatus::Error(_) => " · Sync err",
        _ if st.sync_dirty => " · Unsynced",
        _ => "",
    };
    d2d.draw_ui_text(&format!("{words}w · {read_m}m{sync_tag}   |   {}", st.cfg.theme_name), crate::ui::state::Rect::new(w - 250.0, y, 234.0, BOTTOM_BAR_H), 10.5, t.text_dim, crate::ui::d2d::TextStyle::new(false, TextAlign::Right, true));
}

pub(crate) fn draw_modal(d2d: &mut D2d, st: &mut AppState, w: f32, h: f32) {
    let Some(kind) = st.modal.clone() else {
        return;
    };
    let t = st.theme.clone();
    d2d.fill_rect(0.0, 0.0, w, h, t.top_bg.with_alpha(0.74));

    let is_picker = matches!(
        kind,
        ModalKind::AddDocToBook(_)
            | ModalKind::PickDocsForBook(_)
            | ModalKind::QuickOpen
            | ModalKind::AddNoteToCanvas
    );
    let is_confirm = matches!(kind, ModalKind::ConfirmDeleteBook(_, _) | ModalKind::ConfirmDeleteNote(_, _));

    if is_picker {
        let mw = 440.0;
        let q = st.modal_text.to_ascii_lowercase();
        let rows: Vec<(String, String, HitAction)> = match &kind {
            ModalKind::AddDocToBook(doc_p) => st
                .vault
                .books
                .iter()
                .filter(|b| q.is_empty() || b.meta.title.to_ascii_lowercase().contains(&q))
                .take(8)
                .map(|b| {
                    let sub = format!("{} ch · +{} docs", b.chapter_count, b.doc_ref_count);
                    (b.meta.title.clone(), sub, HitAction::AddDocToBook(b.slug.clone(), doc_p.clone()))
                })
                .collect(),
            ModalKind::PickDocsForBook(slug) => st
                .vault
                .standalone_docs()
                .into_iter()
                .filter(|n| q.is_empty() || n.title.to_ascii_lowercase().contains(&q) || n.stem.to_ascii_lowercase().contains(&q))
                .take(8)
                .map(|n| {
                    let sub = format!("{} · {}w", n.book_title, n.word_count);
                    (n.title, sub, HitAction::AddDocToBook(slug.clone(), n.path))
                })
                .collect(),
            ModalKind::QuickOpen => st
                .vault
                .notes
                .iter()
                .filter(|n| q.is_empty() || n.title.to_ascii_lowercase().contains(&q) || n.stem.to_ascii_lowercase().contains(&q))
                .take(9)
                .map(|n| (n.title.clone(), n.book_title.clone(), HitAction::OpenNote(n.path.clone())))
                .collect(),
            ModalKind::AddNoteToCanvas => st
                .vault
                .notes
                .iter()
                .filter(|n| q.is_empty() || n.title.to_ascii_lowercase().contains(&q) || n.stem.to_ascii_lowercase().contains(&q))
                .take(9)
                .map(|n| (n.title.clone(), n.book_title.clone(), HitAction::CanvasAddNote(n.path.clone())))
                .collect(),
            _ => Vec::new(),
        };
        let list_h = (rows.len().max(1) as f32) * 30.0;
        let err_extra = if !st.modal_error.is_empty() { 18.0 } else { 0.0 };
        let mh = 132.0 + list_h + err_extra;
        let mx = (w - mw) * 0.5;
        let my = (h - mh) * 0.5;
        d2d.fill_rounded(mx, my, mw, mh, 2.0, t.side_bg);
        d2d.stroke_rounded(crate::ui::state::Rect::new(mx, my, mw, mh), 2.0, t.border_focus, 1.0);

        let is_add_book = matches!(kind, ModalKind::AddDocToBook(_));
        let (title, hint) = match &kind {
            ModalKind::AddDocToBook(_) => ("Add Document to Book", "Click a book below, or type a new book title and click + Create Book."),
            ModalKind::PickDocsForBook(_) => ("Add Existing Documents", "Click a document to bundle it sequentially (original stays intact)."),
            ModalKind::QuickOpen => ("Quick Open", "Search any note, book chapter, script, or document."),
            ModalKind::AddNoteToCanvas => ("Add Note to Canvas", "Pick a Markdown note to pin as a linked card on this canvas."),
            _ => ("", ""),
        };
        d2d.draw_ui_text(title, crate::ui::state::Rect::new(mx + 20.0, my + 14.0, mw - 40.0, 22.0), 13.0, t.title_text, crate::ui::d2d::TextStyle::new(true, TextAlign::Left, true));
        d2d.draw_ui_text(hint, crate::ui::state::Rect::new(mx + 20.0, my + 34.0, mw - 40.0, 18.0), 10.4, t.text_dim, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));

        let ir = Rect::new(mx + 20.0, my + 58.0, mw - 40.0, 30.0);
        d2d.fill_rect(ir.x, ir.y, ir.w, ir.h, t.control_bg);
        d2d.stroke_rect(ir.x, ir.y, ir.w, ir.h, t.border_focus, 1.0);
        let caret = if (st.caret_blink_at.elapsed().as_millis() / 530).is_multiple_of(2) { "|" } else { "" };
        let ph = if is_add_book && st.vault.books.is_empty() {
            "Enter new book title..."
        } else if is_add_book {
            "Filter books or enter new title..."
        } else {
            "Filter..."
        };
        let disp = if st.modal_text.is_empty() { format!("{ph}{caret}") } else { format!("{}{caret}", st.modal_text) };
        d2d.draw_ui_text(&disp, crate::ui::state::Rect::new(ir.x + 10.0, ir.y, ir.w - 20.0, ir.h), 11.8, if st.modal_text.is_empty() { t.text_dim } else { t.text_bright }, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));

        let mut ry = my + 96.0;
        if rows.is_empty() {
            let empty_msg = if is_add_book {
                "No books yet — type a title above and click + Create Book."
            } else {
                "No matching items."
            };
            d2d.draw_ui_text(empty_msg, crate::ui::state::Rect::new(mx + 20.0, ry, mw - 40.0, 28.0), 10.8, t.text_dim, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
        } else {
            for (lbl, sub, act) in rows {
                let rr = Rect::new(mx + 20.0, ry, mw - 40.0, 28.0);
                let hov = st.is_hovered(rr);
                d2d.fill_rounded(rr.x, rr.y, rr.w, rr.h, 2.0, if hov { t.control_active } else { t.control_bg.with_alpha(0.55) });
                d2d.draw_ui_text(&lbl, crate::ui::state::Rect::new(rr.x + 10.0, rr.y, rr.w - 130.0, rr.h), 11.2, t.text_bright, crate::ui::d2d::TextStyle::new(hov, TextAlign::Left, true));
                d2d.draw_ui_text(&sub, crate::ui::state::Rect::new(rr.x + rr.w - 118.0, rr.y, 108.0, rr.h), 10.0, t.text_dim, crate::ui::d2d::TextStyle::new(false, TextAlign::Right, true));
                st.push_hit(rr, act);
                ry += 30.0;
            }
        }

        if !st.modal_error.is_empty() {
            d2d.draw_ui_text(&st.modal_error, crate::ui::state::Rect::new(mx + 20.0, my + mh - 56.0, mw - 40.0, 16.0), 10.4, crate::ui::theme::Rgba::rgb(232, 108, 108), crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
        }

        let c_r = Rect::new(mx + mw - 102.0, my + mh - 34.0, 82.0, 24.0);
        if is_add_book {
            let create_r = Rect::new(mx + 20.0, my + mh - 34.0, 126.0, 24.0);
            let highlight = st.vault.books.is_empty() || !st.modal_text.trim().is_empty();
            let chov = st.is_hovered(create_r);
            d2d.fill_rounded(create_r.x, create_r.y, create_r.w, create_r.h, 2.0, if highlight || chov { t.control_active } else { t.control_bg });
            d2d.stroke_rounded(crate::ui::state::Rect::new(create_r.x, create_r.y, create_r.w, create_r.h), 2.0, if highlight || chov { t.settings_accent } else { t.divider }, 1.0);
            d2d.draw_ui_text("+ Create Book", crate::ui::state::Rect::new(create_r.x, create_r.y, create_r.w, create_r.h), 10.8, if highlight || chov { t.text_bright } else { t.text_muted }, crate::ui::d2d::TextStyle::new(highlight, TextAlign::Center, true));
            st.push_hit(create_r, HitAction::ModalSubmit);
        }
        d2d.fill_rounded(c_r.x, c_r.y, c_r.w, c_r.h, 2.0, t.control_bg);
        d2d.draw_ui_text("Close", crate::ui::state::Rect::new(c_r.x, c_r.y, c_r.w, c_r.h), 10.8, t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
        st.push_hit(c_r, HitAction::ModalCancel);
        return;
    }

    let mw = 390.0;
    let mh = if is_confirm { 138.0 } else { 174.0 };
    let mx = (w - mw) * 0.5;
    let my = (h - mh) * 0.5;
    d2d.fill_rect(mx, my, mw, mh, t.side_bg);
    d2d.stroke_rect(mx, my, mw, mh, t.border_focus, 1.0);

    let (title, subtitle, is_secret) = match &kind {
        ModalKind::NewBook => ("New Book Title", "Creates a clean book folder and starter chapter.", false),
        ModalKind::CreateBookFromSelected(docs) => (
            "Create Book from Selected",
            if docs.len() == 1 { "Bundles 1 document without moving the original." } else { "Bundles selected documents sequentially in a new book." },
            false,
        ),
        ModalKind::NewChapter(_) => ("New Chapter Title", "Adds a chapter inside the selected book.", false),
        ModalKind::NewStory => ("New Story Title", "Saves under stories/ with optional template.", false),
        ModalKind::NewScript => ("New Script Title", "Saves under scripts/ with Act I–III starter.", false),
        ModalKind::NewDocument => ("New Document Title", "Saves under documents/.", false),
        ModalKind::RenameBook(_) => ("Rename Book", "Updates book display title.", false),
        ModalKind::RenameNote(_) => ("Rename Note", "Renames the Markdown file cleanly.", false),
        ModalKind::ConfirmDeleteBook(_, name) => ("Move Book to Trash?", name.as_str(), false),
        ModalKind::ConfirmDeleteNote(_, name) => ("Move Note to Trash?", name.as_str(), false),
        ModalKind::SetLockPass => ("Set App Password", "Used for App Lock and optional per-book encryption.", true),
        ModalKind::VerifyOldPassForChange => ("Current Password", "Verify current password before re-encrypting books.", true),
        ModalKind::NewLockPassAfterVerify(_) => ("New Password", "All encrypted books will be re-encrypted cleanly.", true),
        ModalKind::EncryptBook(_) => ("Encrypt Book (AES-256-GCM)", "Warning: forgotten password cannot be recovered.", true),
        ModalKind::UnlockBook(_) => ("Unlock Encrypted Book", "Decrypted in memory only; locks on close or idle.", true),
        ModalKind::RemoveBookEncryption(_) => ("Remove Book Encryption", "Enter passphrase to restore plain .md files.", true),
        ModalKind::ExportBackup => ("Backup Passphrase (AES-256-GCM)", "Encrypts full vault into one .noteva file.", true),
        ModalKind::ExportBookBackup(_) => ("Book Backup Passphrase", "Exports this book into an encrypted .noteva file.", true),
        ModalKind::RestoreBackup(_) => ("Enter Backup Passphrase", "Restores files safely into active vault.", true),
        ModalKind::LinkNoteFromGraph(_) => ("Connect Note", "Type target note title or filename stem to add [[link]].", false),
        ModalKind::EditCanvasCard(_) => ("Edit Canvas Card", "Use \"Title | Short description\" to update both.", false),
        ModalKind::NewGraphGroup => ("New Color Group", "Filter by tag:name, path:folder, or title keyword.", false),
        ModalKind::NewCanvas => ("New Canvas", "Creates a named spatial board in canvases/.", false),
        _ => ("", "", false),
    };
    d2d.draw_ui_text(title, crate::ui::state::Rect::new(mx + 20.0, my + 14.0, mw - 40.0, 22.0), 13.0, t.title_text, crate::ui::d2d::TextStyle::new(true, TextAlign::Left, true));
    let sub_lbl = if is_confirm {
        format!("\"{subtitle}\" will move to Recoverable Trash.")
    } else {
        subtitle.to_string()
    };
    d2d.draw_ui_text(&sub_lbl, crate::ui::state::Rect::new(mx + 20.0, my + 36.0, mw - 40.0, 18.0), 10.6, t.text_dim, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));

    if !is_confirm {
        let ir = Rect::new(mx + 20.0, my + 62.0, mw - 40.0, 32.0);
        d2d.fill_rect(ir.x, ir.y, ir.w, ir.h, t.control_bg);
        d2d.stroke_rect(ir.x, ir.y, ir.w, ir.h, t.border_focus, 1.0);
        let text_w = if is_secret { ir.w - 44.0 } else { ir.w - 20.0 };
        let shown = if is_secret && !st.show_modal_pass {
            "•".repeat(st.modal_text.chars().count())
        } else {
            st.modal_text.clone()
        };
        let caret = if (st.caret_blink_at.elapsed().as_millis() / 530).is_multiple_of(2) { "|" } else { "" };
        d2d.draw_ui_text(&format!("{shown}{caret}"), crate::ui::state::Rect::new(ir.x + 10.0, ir.y, text_w, ir.h), 12.2, t.text_bright, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
        if is_secret {
            let eye_r = Rect::new(ir.x + ir.w - 30.0, ir.y + 1.0, 28.0, ir.h - 2.0);
            if st.is_hovered(eye_r) {
                d2d.fill_rect(eye_r.x, eye_r.y, eye_r.w, eye_r.h, t.control_hover);
            }
            d2d.draw_eye_icon(
                eye_r.x + eye_r.w * 0.5,
                eye_r.y + eye_r.h * 0.5,
                st.show_modal_pass,
                if st.show_modal_pass || st.is_hovered(eye_r) { t.title_text } else { t.text_muted },
            );
            st.push_hit(eye_r, HitAction::ToggleShowModalPass);
            st.push_tip(eye_r, if st.show_modal_pass { "Hide password" } else { "Show password" });
        }
        if !st.modal_error.is_empty() {
            d2d.draw_ui_text(&st.modal_error, crate::ui::state::Rect::new(mx + 20.0, ir.y + ir.h + 6.0, mw - 40.0, 18.0), 10.6, crate::ui::theme::Rgba::rgb(232, 108, 108), crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
        }
    }

    let c_r = Rect::new(mx + mw - 186.0, my + mh - 40.0, 78.0, 26.0);
    let o_r = Rect::new(mx + mw - 100.0, my + mh - 40.0, 80.0, 26.0);
    d2d.fill_rounded(c_r.x, c_r.y, c_r.w, c_r.h, 2.0, t.control_bg);
    d2d.fill_rounded(o_r.x, o_r.y, o_r.w, o_r.h, 2.0, t.control_active);
    d2d.draw_ui_text("Cancel", crate::ui::state::Rect::new(c_r.x, c_r.y, c_r.w, c_r.h), 11.2, t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
    d2d.draw_ui_text(if is_confirm { "Delete" } else { "Confirm" }, crate::ui::state::Rect::new(o_r.x, o_r.y, o_r.w, o_r.h), 11.2, t.text_bright, crate::ui::d2d::TextStyle::new(true, TextAlign::Center, true));
    st.push_hit(c_r, HitAction::ModalCancel);
    st.push_hit(o_r, HitAction::ModalSubmit);
}

pub(crate) fn draw_lock_screen(d2d: &mut D2d, st: &mut AppState, w: f32, h: f32) {
    let t = st.theme.clone();
    d2d.fill_rect(0.0, TOP_BAR_H, w, h - TOP_BAR_H, t.main_bg);
    let cx = w * 0.5;
    let cy = h * 0.48;
    d2d.draw_text("Noteva Locked", crate::ui::state::Rect::new(cx - 140.0, cy - 66.0, 280.0, 30.0), 20.0, t.title_text, crate::ui::d2d::TextStyle::new(true, TextAlign::Center, true));
    d2d.draw_ui_text("Enter your passphrase to continue", crate::ui::state::Rect::new(cx - 160.0, cy - 34.0, 320.0, 20.0), 11.5, t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));

    let ir = Rect::new(cx - 140.0, cy - 2.0, 280.0, 32.0);
    d2d.fill_rect(ir.x, ir.y, ir.w, ir.h, t.control_bg);
    d2d.stroke_rect(ir.x, ir.y, ir.w, ir.h, if !st.lock_error.is_empty() { crate::ui::theme::Rgba::rgb(232, 108, 108) } else { t.border_focus }, 1.0);
    let shown = if st.show_lock_pass {
        st.lock_input.clone()
    } else {
        "•".repeat(st.lock_input.chars().count())
    };
    let caret = if !st.auth_checking && (st.caret_blink_at.elapsed().as_millis() / 530).is_multiple_of(2) { "|" } else { "" };
    d2d.draw_ui_text(&format!("{shown}{caret}"), crate::ui::state::Rect::new(ir.x + 10.0, ir.y, ir.w - 46.0, ir.h), 12.5, t.text_bright, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));

    let eye_r = Rect::new(ir.x + ir.w - 30.0, ir.y + 1.0, 28.0, ir.h - 2.0);
    if st.is_hovered(eye_r) {
        d2d.fill_rect(eye_r.x, eye_r.y, eye_r.w, eye_r.h, t.control_hover);
    }
    d2d.draw_eye_icon(
        eye_r.x + eye_r.w * 0.5,
        eye_r.y + eye_r.h * 0.5,
        st.show_lock_pass,
        if st.show_lock_pass || st.is_hovered(eye_r) { t.title_text } else { t.text_muted },
    );
    st.push_hit(eye_r, HitAction::ToggleShowLockPass);

    let ur = Rect::new(cx - 58.0, cy + 42.0, 116.0, 28.0);
    d2d.fill_rounded(ur.x, ur.y, ur.w, ur.h, 2.0, if st.auth_checking { t.control_bg } else { t.control_active });
    d2d.draw_ui_text(if st.auth_checking { "Checking..." } else { "Unlock" }, crate::ui::state::Rect::new(ur.x, ur.y, ur.w, ur.h), 12.0, if st.auth_checking { t.text_muted } else { t.text_bright }, crate::ui::d2d::TextStyle::new(true, TextAlign::Center, true));
    if !st.auth_checking {
        st.push_hit(ur, HitAction::UnlockSubmit);
    }
    if !st.lock_error.is_empty() {
        d2d.draw_ui_text(&st.lock_error, crate::ui::state::Rect::new(cx - 160.0, cy + 80.0, 320.0, 20.0), 11.0, crate::ui::theme::Rgba::rgb(232, 108, 108), crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
    }
}

pub(crate) fn draw_context_menu(d2d: &mut D2d, st: &mut AppState, w: f32, h: f32) {
    let Some((mx, my, kind)) = st.ctx_menu.clone() else {
        return;
    };
    let t = st.theme.clone();
    let items: Vec<(String, HitAction)> = match kind {
        ContextMenuKind::Attachment(name) => vec![
            ("Pin at Cursor".into(), HitAction::TagAttachmentAtCaret(name.clone())),
            ("Attach Image...".into(), HitAction::AttachImage),
            ("Remove Tag".into(), HitAction::RemoveAttachmentTag(name)),
        ],
        ContextMenuKind::Editor { spell_span, suggestions } => {
            let mut v = Vec::new();
            if let Some((sc, lc, _)) = spell_span {
                for sg in suggestions {
                    v.push((format!("Fix → {sg}"), HitAction::ReplaceSpellWord(sc, lc, sg)));
                }
            }
            v.push(("Attach Screenshot...".into(), HitAction::AttachImage));
            v.push(("Insert Link [[ ]]".into(), HitAction::InsertLink));
            v.push(("Insert Table".into(), HitAction::InsertTable));
            v.push(("Insert Callout".into(), HitAction::InsertCallout));
            v.push(("Insert Timestamp".into(), HitAction::InsertDate));
            v.push(("Save Note".into(), HitAction::SaveNow));
            v
        }
        ContextMenuKind::Book(slug) => {
            let bk = st.vault.books.iter().find(|b| b.slug == slug).cloned();
            let title = bk.as_ref().map(|b| b.meta.title.clone()).unwrap_or_else(|| slug.clone());
            let enc = bk.as_ref().map(|b| b.meta.encrypted).unwrap_or(false);
            let sync_on = bk.as_ref().map(|b| b.meta.sync_enabled).unwrap_or(false);
            let unlocked = st.is_book_unlocked(&slug);
            let mut v = vec![
                ("Open".into(), HitAction::OpenBook(slug.clone())),
                ("New Chapter".into(), HitAction::PromptNewChapter(slug.clone())),
                ("Add Existing Docs...".into(), HitAction::PromptPickDocsForBook(slug.clone())),
                ("Rename".into(), HitAction::PromptRenameBook(slug.clone())),
                ("Set Cover...".into(), HitAction::SetBookCover(slug.clone())),
            ];
            if enc {
                if unlocked {
                    v.push(("Lock Book".into(), HitAction::LockBookNow(slug.clone())));
                } else {
                    v.push(("Unlock Book...".into(), HitAction::PromptUnlockBook(slug.clone())));
                }
                v.push(("Remove Encryption...".into(), HitAction::PromptRemoveBookEncryption(slug.clone())));
            } else {
                v.push(("Encrypt & Lock Book...".into(), HitAction::PromptEncryptBook(slug.clone())));
            }
            v.push((
                if sync_on { "Sync Badge: On (toggle)".into() } else { "Sync Badge: Off (toggle)".into() },
                HitAction::ToggleBookSync(slug.clone()),
            ));
            v.push(("Backup Book (.noteva)...".into(), HitAction::PromptBackupBook(slug.clone())));
            v.push(("Delete Book...".into(), HitAction::PromptDeleteBook(slug, title)));
            v
        }
        ContextMenuKind::Note(path) => {
            let entry = st.vault.notes.iter().find(|n| n.path == path).cloned();
            let title = entry.as_ref().map(|n| n.title.clone()).unwrap_or_else(|| "Note".into());
            let done = entry.as_ref().map(|n| n.done).unwrap_or(false);
            let is_chapter = entry.as_ref().map(|n| n.kind == NoteKind::BookChapter).unwrap_or(false);
            let is_external = entry.as_ref().map(|n| n.external).unwrap_or(false);
            let mut v = vec![
                ("Open".into(), HitAction::OpenNote(path.clone())),
                ("Rename".into(), HitAction::PromptRenameNote(path.clone())),
                (if done { "Mark as Draft".into() } else { "Mark as Done".into() }, HitAction::ToggleNoteDone(path.clone())),
            ];
            if !is_chapter && !is_external {
                v.push(("Add to Book...".into(), HitAction::PromptAddDocToBook(path.clone())));
            }
            v.push(("Add to Canvas".into(), HitAction::AddNoteToCanvasAction(path.clone())));
            if !is_external {
                v.push(("Delete Note...".into(), HitAction::PromptDeleteNote(path, title)));
            }
            v
        }
        ContextMenuKind::ActiveNote => {
            let Some(entry) = st.active_note_entry().cloned() else {
                return;
            };
            let path = entry.path.clone();
            let mut v = vec![
                ("Open Local Graph".into(), HitAction::OpenLocalGraph),
                ("Open Backlinks".into(), HitAction::OpenSideTab(SideTab::Links)),
                ("Open Outgoing Links".into(), HitAction::OpenSideTab(SideTab::Links)),
                ("Open Outline".into(), HitAction::OpenSideTab(SideTab::Outline)),
            ];
            if entry.kind != NoteKind::BookChapter && !entry.external {
                v.push(("Add to Book...".into(), HitAction::PromptAddDocToBook(path.clone())));
            }
            v.push(("Add to Canvas".into(), HitAction::AddNoteToCanvasAction(path.clone())));
            v.push(("Copy File Path".into(), HitAction::CopyActiveNotePath));
            v.push(("Show in Folder".into(), HitAction::ShowActiveNoteInFolder));
            v.push(("Rename Note...".into(), HitAction::PromptRenameNote(path.clone())));
            if !entry.external {
                v.push(("Delete Note...".into(), HitAction::PromptDeleteNote(path, entry.title)));
            }
            v
        }
        ContextMenuKind::CanvasCard(id) => {
            let linked = st
                .canvas
                .cards
                .iter()
                .find(|c| c.id == id)
                .and_then(|c| c.note_path.clone());
            let mut v = vec![("Edit Card...".into(), HitAction::CanvasEditCard(id))];
            if let Some(np) = linked {
                v.push(("Open Linked Note".into(), HitAction::CanvasOpenCardNote(PathBuf::from(np))));
            } else {
                v.push(("Create .md from Card".into(), HitAction::CanvasCreateNoteFromCard(id)));
            }
            v.push(("Link Arrow...".into(), HitAction::CanvasStartLink(id)));
            v.push(("Cycle Color".into(), HitAction::CanvasCycleColor(id)));
            v.push(("Delete Card".into(), HitAction::CanvasDeleteCard(id)));
            v
        }
        ContextMenuKind::CanvasEmpty => vec![
            ("+ Add Note from Vault".into(), HitAction::CanvasPromptAddNote),
            ("+ New Text Card".into(), HitAction::CanvasAddCard),
            ("+ New Canvas...".into(), HitAction::CanvasPromptNew),
        ],
    };
    let mw = 212.0;
    let row_h = 25.0;
    let mh = items.len() as f32 * row_h + 8.0;
    let x = mx.clamp(6.0, (w - mw - 6.0).max(6.0));
    let y = my.clamp(TOP_BAR_H + 2.0, (h - mh - 6.0).max(TOP_BAR_H + 2.0));
    d2d.fill_rect(x, y, mw, mh, t.top_bg.with_alpha(0.98));
    d2d.stroke_rect(x, y, mw, mh, t.border_focus, 1.0);
    for (i, (lbl, act)) in items.into_iter().enumerate() {
        let rr = Rect::new(x + 4.0, y + 4.0 + i as f32 * row_h, mw - 8.0, row_h);
        if st.is_hovered(rr) {
            d2d.fill_rect(rr.x, rr.y, rr.w, rr.h, t.control_active);
        }
        let col = if lbl.starts_with("Delete") { t.artist_text } else if lbl.starts_with("Fix →") { t.title_text } else { t.text_bright };
        d2d.draw_ui_text(&lbl, crate::ui::state::Rect::new(rr.x + 8.0, rr.y, rr.w - 16.0, rr.h), 11.0, col, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
        st.push_hit(rr, act);
    }
}

/// Shared render entrypoint used by both the live Win32 window and headless Golden UI captures.
pub fn render_ui_to_d2d(d2d: &mut D2d, st: &mut AppState, win_w: f32, win_h: f32) {
    let scale = st.cfg.ui_scale.clamp(0.85, 1.35);
    let w = (win_w / scale).max(400.0);
    let h = (win_h / scale).max(300.0);
    st.hit_zones.clear();
    st.hover_tip = None;

    let bg = st.theme.main_bg;
    d2d.begin(bg);
    d2d.set_scale(scale);

    topbar::draw(d2d, st, w);

    if st.locked {
        draw_lock_screen(d2d, st, w, h);
    } else {
        let ambient = draw_ambient(d2d, st, w, h);
        let body_y = TOP_BAR_H;
        let body_h = (h - TOP_BAR_H - BOTTOM_BAR_H).max(120.0);
        let show_side = !st.focus_mode
            && st.cfg.show_side_panel
            && matches!(st.view, View::Write | View::Home)
            && w >= 760.0;
        let side_w = if show_side { SIDE_PANEL_W } else { 0.0 };
        let main_r = Rect::new(0.0, body_y, (w - side_w).max(260.0), body_h);

        match st.view {
            View::Home => home_view::draw(d2d, st, main_r, ambient),
            View::Write => editor::draw(d2d, st, main_r, ambient),
            View::Books => books_view::draw(d2d, st, main_r, ambient),
            View::Journal => journal_view::draw(d2d, st, main_r, ambient),
            View::Board => board_view::draw(d2d, st, main_r, ambient),
            View::Settings => settings_view::draw(d2d, st, main_r, ambient),
        }

        if show_side {
            side_panel::draw(d2d, st, Rect::new(main_r.w, body_y, side_w, body_h), ambient);
        }
        draw_bottom_bar(d2d, st, w, h);
        // Prevent clicks outside an open modal or context menu from triggering views underneath.
        if st.modal.is_some() {
            st.hit_zones.clear();
            draw_modal(d2d, st, w, h);
        } else if st.ctx_menu.is_some() {
            st.hit_zones.clear();
            draw_context_menu(d2d, st, w, h);
        }
    }

    if let Some((msg, at)) = st.toast.clone() {
        if at.elapsed() < Duration::from_secs(3) {
            let t = st.theme.clone();
            let tw = (msg.chars().count() as f32 * 6.8 + 30.0).clamp(110.0, w - 40.0);
            let tx = (w - tw) * 0.5;
            let ty = h - BOTTOM_BAR_H - 38.0;
            d2d.fill_rect(tx, ty, tw, 26.0, t.top_bg.with_alpha(0.95));
            d2d.stroke_rect(tx, ty, tw, 26.0, t.border_focus, 1.0);
            d2d.draw_ui_text(&msg, crate::ui::state::Rect::new(tx + 8.0, ty, tw - 16.0, 26.0), 11.0, t.text_bright, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
        } else {
            st.toast = None;
        }
    }

    if !st.locked {
        if let Some((tip, anchor)) = st.hover_tip.clone() {
            if st.modal.is_none() && st.ctx_menu.is_none() {
                let tw = (tip.chars().count() as f32 * 6.2 + 18.0).clamp(44.0, 320.0);
                let tx = (anchor.x + anchor.w * 0.5 - tw * 0.5).clamp(6.0, (w - tw - 6.0).max(6.0));
                let ty = (anchor.y + anchor.h + 5.0).min(h - 26.0);
                let t = st.theme.clone();
                d2d.fill_rect(tx, ty, tw, 21.0, t.top_bg.with_alpha(0.96));
                d2d.stroke_rect(tx, ty, tw, 21.0, t.border_focus, 1.0);
                d2d.draw_ui_text(&tip, crate::ui::state::Rect::new(tx + 6.0, ty, tw - 12.0, 21.0), 10.5, t.text_bright, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
            }
        }
    }
}

pub(crate) fn render(ctx: &mut AppCtx) {
    if ctx.in_render {
        return;
    }
    ctx.in_render = true;

    // Run COM-backed spellcheck before BeginDraw so STA message pumping cannot re-enter Direct2D.
    if !ctx.st.locked
        && ctx.st.view == View::Write
        && ctx.st.editor_mode == EditorMode::Write
        && !ctx.st.flow.active
        && ctx.st.active_note.is_some()
    {
        let enc_locked = ctx
            .st
            .active_note_entry()
            .map(|n| n.encrypted && !ctx.st.is_book_unlocked(&n.book_slug))
            .unwrap_or(false);
        if !enc_locked {
            ctx.st.spell.refresh(&ctx.st.editor_text, ctx.st.cfg.spellcheck_enabled);
        }
    }

    render_ui_to_d2d(&mut ctx.d2d, &mut ctx.st, ctx.win_w, ctx.win_h);

    if !ctx.d2d.end() {
        let _ = D2d::new(ctx.hwnd, ctx.win_w.max(1.0) as u32, ctx.win_h.max(1.0) as u32).map(|mut nd| {
            nd.set_font_family(&ctx.st.cfg.font_family);
            ctx.d2d = nd;
            ctx.st.image_cache.clear();
            preload_covers(&ctx.d2d, &mut ctx.st);
        });
    }
    ctx.in_render = false;
}

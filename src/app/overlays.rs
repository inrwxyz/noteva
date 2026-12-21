use super::*;

pub(crate) fn draw_ambient(ctx: &AppCtx, w: f32, h: f32) -> bool {
    let t = &ctx.st.theme;
    let style = ctx.st.cfg.bg_style;
    if style == BgStyle::Standard || ctx.st.view == View::Settings {
        return false;
    }
    let bh = (h - TOP_BAR_H - BOTTOM_BAR_H).max(1.0);
    match style {
        BgStyle::Standard => false,
        BgStyle::Horizon => {
            let a = if t.is_light { 0.08 } else { 0.11 };
            ctx.d2d.fill_linear_gradient(0.0, TOP_BAR_H, w, bh, t.title_text.with_alpha(a), t.main_bg.with_alpha(0.0), false);
            true
        }
        BgStyle::Glow => {
            let a = if t.is_light { 0.11 } else { 0.16 };
            ctx.d2d.fill_radial_glow(w * 0.80, h * 0.24, w * 0.56, h * 0.56, t.title_text.with_alpha(a), 0.0, TOP_BAR_H, w, bh);
            ctx.d2d.fill_radial_glow(w * 0.20, h * 0.80, w * 0.48, h * 0.48, t.artist_text.with_alpha(a * 0.72), 0.0, TOP_BAR_H, w, bh);
            true
        }
        BgStyle::Palette => {
            let slug = ctx.st.active_note_entry().map(|n| n.book_slug.as_str()).unwrap_or("");
            let a = if t.is_light { 0.12 } else { 0.18 };
            if let Some((_, pal)) = ctx.st.cover_ambient.get(slug) {
                ctx.d2d.fill_radial_glow(w * 0.78, h * 0.28, w * 0.52, h * 0.52, pal.with_alpha(a), 0.0, TOP_BAR_H, w, bh);
            } else {
                ctx.d2d.fill_radial_glow(w * 0.78, h * 0.28, w * 0.52, h * 0.52, t.title_text.with_alpha(a * 0.8), 0.0, TOP_BAR_H, w, bh);
            }
            true
        }
    }
}

pub(crate) fn draw_bottom_bar(ctx: &mut AppCtx, w: f32, h: f32) {
    let t = ctx.st.theme.clone();
    let y = h - BOTTOM_BAR_H;
    ctx.d2d.fill_rect(0.0, y, w, BOTTOM_BAR_H, t.bottom_bg);
    ctx.d2d.draw_line(0.0, y + 0.5, w, y + 0.5, t.divider, 1.0);

    let is_enc = ctx.st.active_note_entry().map(|n| n.encrypted).unwrap_or(false);
    let ext = if is_enc { ".md.enc" } else { ".md" };
    let save_lbl = if ctx.st.editor_dirty {
        format!("Editing · {ext}")
    } else {
        format!("Saved · {ext}")
    };
    ctx.d2d.draw_ui_text(&save_lbl, 16.0, y, 126.0, BOTTOM_BAR_H, 10.5, t.text_muted, false, TextAlign::Left, true);

    if ctx.st.cfg.smtc_enabled && ctx.st.media.active {
        let track = if ctx.st.media.artist.is_empty() {
            format!("{}  {}", if ctx.st.media.playing { "♪" } else { "❚❚" }, ctx.st.media.title)
        } else {
            format!("{}  {} — {}", if ctx.st.media.playing { "♪" } else { "❚❚" }, ctx.st.media.title, ctx.st.media.artist)
        };
        let r = Rect::new(146.0, y, (w - 390.0).max(80.0), BOTTOM_BAR_H);
        ctx.d2d.draw_ui_text(&track, r.x, r.y, r.w, r.h, 10.5, t.playing_time, false, TextAlign::Left, true);
        ctx.st.push_hit(r, HitAction::ToggleSmtcPlay);
    }

    let words = count_words(&ctx.st.editor_text);
    let read_m = (words / 200).max(1);
    let sync_tag = match &ctx.st.sync_status {
        SyncStatus::Syncing(_) => " · Syncing",
        SyncStatus::Error(_) => " · Sync err",
        _ if ctx.st.sync_dirty => " · Unsynced",
        _ => "",
    };
    ctx.d2d.draw_ui_text(
        &format!("{words}w · {read_m}m{sync_tag}   |   {}", ctx.st.cfg.theme_name),
        w - 250.0,
        y,
        234.0,
        BOTTOM_BAR_H,
        10.5,
        t.text_dim,
        false,
        TextAlign::Right,
        true,
    );
}

pub(crate) fn draw_modal(ctx: &mut AppCtx, w: f32, h: f32) {
    let Some(kind) = ctx.st.modal.clone() else {
        return;
    };
    let t = ctx.st.theme.clone();
    ctx.d2d.fill_rect(0.0, 0.0, w, h, t.top_bg.with_alpha(0.74));
    let is_confirm = matches!(kind, ModalKind::ConfirmDeleteBook(_, _) | ModalKind::ConfirmDeleteNote(_, _));
    let mw = 390.0;
    let mh = if is_confirm { 138.0 } else { 174.0 };
    let mx = (w - mw) * 0.5;
    let my = (h - mh) * 0.5;
    ctx.d2d.fill_rect(mx, my, mw, mh, t.side_bg);
    ctx.d2d.stroke_rect(mx, my, mw, mh, t.border_focus, 1.0);

    let (title, subtitle, is_secret) = match &kind {
        ModalKind::NewBook => ("New Book Title", "Creates a clean book folder and starter chapter.", false),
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
    };
    ctx.d2d.draw_ui_text(title, mx + 20.0, my + 14.0, mw - 40.0, 22.0, 13.0, t.title_text, true, TextAlign::Left, true);
    let sub_lbl = if is_confirm {
        format!("\"{subtitle}\" will move to Recoverable Trash.")
    } else {
        subtitle.to_string()
    };
    ctx.d2d.draw_ui_text(&sub_lbl, mx + 20.0, my + 36.0, mw - 40.0, 18.0, 10.6, t.text_dim, false, TextAlign::Left, true);

    if !is_confirm {
        let ir = Rect::new(mx + 20.0, my + 62.0, mw - 40.0, 32.0);
        ctx.d2d.fill_rect(ir.x, ir.y, ir.w, ir.h, t.control_bg);
        ctx.d2d.stroke_rect(ir.x, ir.y, ir.w, ir.h, t.border_focus, 1.0);
        let text_w = if is_secret { ir.w - 44.0 } else { ir.w - 20.0 };
        let shown = if is_secret && !ctx.st.show_modal_pass {
            "•".repeat(ctx.st.modal_text.chars().count())
        } else {
            ctx.st.modal_text.clone()
        };
        let caret = if (ctx.st.caret_blink_at.elapsed().as_millis() / 530) % 2 == 0 { "|" } else { "" };
        ctx.d2d.draw_ui_text(&format!("{shown}{caret}"), ir.x + 10.0, ir.y, text_w, ir.h, 12.2, t.text_bright, false, TextAlign::Left, true);
        if is_secret {
            let eye_r = Rect::new(ir.x + ir.w - 30.0, ir.y + 1.0, 28.0, ir.h - 2.0);
            if ctx.st.is_hovered(eye_r) {
                ctx.d2d.fill_rect(eye_r.x, eye_r.y, eye_r.w, eye_r.h, t.control_hover);
            }
            ctx.d2d.draw_eye_icon(
                eye_r.x + eye_r.w * 0.5,
                eye_r.y + eye_r.h * 0.5,
                ctx.st.show_modal_pass,
                if ctx.st.show_modal_pass || ctx.st.is_hovered(eye_r) { t.title_text } else { t.text_muted },
            );
            ctx.st.push_hit(eye_r, HitAction::ToggleShowModalPass);
            ctx.st.push_tip(eye_r, if ctx.st.show_modal_pass { "Hide password" } else { "Show password" });
        }
        if !ctx.st.modal_error.is_empty() {
            ctx.d2d.draw_ui_text(
                &ctx.st.modal_error,
                mx + 20.0,
                ir.y + ir.h + 6.0,
                mw - 40.0,
                18.0,
                10.6,
                crate::ui::theme::Rgba::rgb(232, 108, 108),
                false,
                TextAlign::Left,
                true,
            );
        }
    }

    let c_r = Rect::new(mx + mw - 186.0, my + mh - 40.0, 78.0, 26.0);
    let o_r = Rect::new(mx + mw - 100.0, my + mh - 40.0, 80.0, 26.0);
    ctx.d2d.fill_rounded(c_r.x, c_r.y, c_r.w, c_r.h, 2.0, t.control_bg);
    ctx.d2d.fill_rounded(o_r.x, o_r.y, o_r.w, o_r.h, 2.0, t.control_active);
    ctx.d2d.draw_ui_text("Cancel", c_r.x, c_r.y, c_r.w, c_r.h, 11.2, t.text_muted, false, TextAlign::Center, true);
    ctx.d2d.draw_ui_text(if is_confirm { "Delete" } else { "Confirm" }, o_r.x, o_r.y, o_r.w, o_r.h, 11.2, t.text_bright, true, TextAlign::Center, true);
    ctx.st.push_hit(c_r, HitAction::ModalCancel);
    ctx.st.push_hit(o_r, HitAction::ModalSubmit);
}

pub(crate) fn draw_lock_screen(ctx: &mut AppCtx, w: f32, h: f32) {
    let t = ctx.st.theme.clone();
    ctx.d2d.fill_rect(0.0, TOP_BAR_H, w, h - TOP_BAR_H, t.main_bg);
    let cx = w * 0.5;
    let cy = h * 0.48;
    ctx.d2d.draw_text("Noteva Locked", cx - 140.0, cy - 66.0, 280.0, 30.0, 20.0, t.title_text, true, TextAlign::Center, true);
    ctx.d2d.draw_ui_text("Enter your passphrase to continue", cx - 160.0, cy - 34.0, 320.0, 20.0, 11.5, t.text_muted, false, TextAlign::Center, true);

    let ir = Rect::new(cx - 140.0, cy - 2.0, 280.0, 32.0);
    ctx.d2d.fill_rect(ir.x, ir.y, ir.w, ir.h, t.control_bg);
    ctx.d2d.stroke_rect(ir.x, ir.y, ir.w, ir.h, if !ctx.st.lock_error.is_empty() { crate::ui::theme::Rgba::rgb(232, 108, 108) } else { t.border_focus }, 1.0);
    let shown = if ctx.st.show_lock_pass {
        ctx.st.lock_input.clone()
    } else {
        "•".repeat(ctx.st.lock_input.chars().count())
    };
    let caret = if !ctx.st.auth_checking && (ctx.st.caret_blink_at.elapsed().as_millis() / 530) % 2 == 0 { "|" } else { "" };
    ctx.d2d.draw_ui_text(&format!("{shown}{caret}"), ir.x + 10.0, ir.y, ir.w - 46.0, ir.h, 12.5, t.text_bright, false, TextAlign::Left, true);

    let eye_r = Rect::new(ir.x + ir.w - 30.0, ir.y + 1.0, 28.0, ir.h - 2.0);
    if ctx.st.is_hovered(eye_r) {
        ctx.d2d.fill_rect(eye_r.x, eye_r.y, eye_r.w, eye_r.h, t.control_hover);
    }
    ctx.d2d.draw_eye_icon(
        eye_r.x + eye_r.w * 0.5,
        eye_r.y + eye_r.h * 0.5,
        ctx.st.show_lock_pass,
        if ctx.st.show_lock_pass || ctx.st.is_hovered(eye_r) { t.title_text } else { t.text_muted },
    );
    ctx.st.push_hit(eye_r, HitAction::ToggleShowLockPass);

    let ur = Rect::new(cx - 58.0, cy + 42.0, 116.0, 28.0);
    ctx.d2d.fill_rounded(ur.x, ur.y, ur.w, ur.h, 2.0, if ctx.st.auth_checking { t.control_bg } else { t.control_active });
    ctx.d2d.draw_ui_text(
        if ctx.st.auth_checking { "Checking..." } else { "Unlock" },
        ur.x,
        ur.y,
        ur.w,
        ur.h,
        12.0,
        if ctx.st.auth_checking { t.text_muted } else { t.text_bright },
        true,
        TextAlign::Center,
        true,
    );
    if !ctx.st.auth_checking {
        ctx.st.push_hit(ur, HitAction::UnlockSubmit);
    }
    if !ctx.st.lock_error.is_empty() {
        ctx.d2d.draw_ui_text(
            &ctx.st.lock_error,
            cx - 160.0,
            cy + 80.0,
            320.0,
            20.0,
            11.0,
            crate::ui::theme::Rgba::rgb(232, 108, 108),
            false,
            TextAlign::Center,
            true,
        );
    }
}

pub(crate) fn draw_context_menu(ctx: &mut AppCtx, w: f32, h: f32) {
    let Some((mx, my, kind)) = ctx.st.ctx_menu.clone() else {
        return;
    };
    let t = ctx.st.theme.clone();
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
            v.push(("Insert Timestamp".into(), HitAction::InsertDate));
            v.push(("Save Note".into(), HitAction::SaveNow));
            v
        }
        ContextMenuKind::Book(slug) => {
            let bk = ctx.st.vault.books.iter().find(|b| b.slug == slug).cloned();
            let title = bk.as_ref().map(|b| b.meta.title.clone()).unwrap_or_else(|| slug.clone());
            let enc = bk.as_ref().map(|b| b.meta.encrypted).unwrap_or(false);
            let sync_on = bk.as_ref().map(|b| b.meta.sync_enabled).unwrap_or(false);
            let unlocked = ctx.st.is_book_unlocked(&slug);
            let mut v = vec![
                ("Open".into(), HitAction::OpenBook(slug.clone())),
                ("New Chapter".into(), HitAction::PromptNewChapter(slug.clone())),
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
            let entry = ctx.st.vault.notes.iter().find(|n| n.path == path).cloned();
            let title = entry.as_ref().map(|n| n.title.clone()).unwrap_or_else(|| "Note".into());
            let done = entry.as_ref().map(|n| n.done).unwrap_or(false);
            vec![
                ("Open".into(), HitAction::OpenNote(path.clone())),
                ("Rename".into(), HitAction::PromptRenameNote(path.clone())),
                (if done { "Mark as Draft".into() } else { "Mark as Done".into() }, HitAction::ToggleNoteDone(path.clone())),
                ("Delete Note...".into(), HitAction::PromptDeleteNote(path, title)),
            ]
        }
    };
    let mw = 196.0;
    let row_h = 25.0;
    let mh = items.len() as f32 * row_h + 8.0;
    let x = mx.clamp(6.0, (w - mw - 6.0).max(6.0));
    let y = my.clamp(TOP_BAR_H + 2.0, (h - mh - 6.0).max(TOP_BAR_H + 2.0));
    ctx.d2d.fill_rect(x, y, mw, mh, t.top_bg.with_alpha(0.98));
    ctx.d2d.stroke_rect(x, y, mw, mh, t.border_focus, 1.0);
    for (i, (lbl, act)) in items.into_iter().enumerate() {
        let rr = Rect::new(x + 4.0, y + 4.0 + i as f32 * row_h, mw - 8.0, row_h);
        if ctx.st.is_hovered(rr) {
            ctx.d2d.fill_rect(rr.x, rr.y, rr.w, rr.h, t.control_active);
        }
        let col = if lbl.starts_with("Delete") { t.artist_text } else if lbl.starts_with("Fix →") { t.title_text } else { t.text_bright };
        ctx.d2d.draw_ui_text(&lbl, rr.x + 8.0, rr.y, rr.w - 16.0, rr.h, 11.0, col, false, TextAlign::Left, true);
        ctx.st.push_hit(rr, act);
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

    let scale = ctx.st.cfg.ui_scale.clamp(0.85, 1.35);
    let w = (ctx.win_w / scale).max(400.0);
    let h = (ctx.win_h / scale).max(300.0);
    ctx.st.hit_zones.clear();
    ctx.st.hover_tip = None;

    let bg = ctx.st.theme.main_bg;
    ctx.d2d.begin(bg);
    ctx.d2d.set_scale(scale);

    topbar::draw(&mut ctx.d2d, &mut ctx.st, w);

    if ctx.st.locked {
        draw_lock_screen(ctx, w, h);
    } else {
        let ambient = draw_ambient(ctx, w, h);
        let body_y = TOP_BAR_H;
        let body_h = (h - TOP_BAR_H - BOTTOM_BAR_H).max(120.0);
        let show_side = !ctx.st.focus_mode
            && matches!(ctx.st.view, View::Write | View::Home)
            && w >= 760.0;
        let side_w = if show_side { SIDE_PANEL_W } else { 0.0 };
        let main_r = Rect::new(0.0, body_y, (w - side_w).max(260.0), body_h);

        match ctx.st.view {
            View::Home => home_view::draw(&mut ctx.d2d, &mut ctx.st, main_r, ambient),
            View::Write => editor::draw(&mut ctx.d2d, &mut ctx.st, main_r, ambient),
            View::Books => books_view::draw(&mut ctx.d2d, &mut ctx.st, main_r, ambient),
            View::Journal => journal_view::draw(&mut ctx.d2d, &mut ctx.st, main_r, ambient),
            View::Board => board_view::draw(&mut ctx.d2d, &mut ctx.st, main_r, ambient),
            View::Settings => settings_view::draw(&mut ctx.d2d, &mut ctx.st, main_r, ambient),
        }

        if show_side {
            side_panel::draw(&mut ctx.d2d, &mut ctx.st, Rect::new(main_r.w, body_y, side_w, body_h), ambient);
        }
        draw_bottom_bar(ctx, w, h);
        draw_modal(ctx, w, h);
        draw_context_menu(ctx, w, h);
    }

    if let Some((msg, at)) = ctx.st.toast.clone() {
        if at.elapsed() < Duration::from_secs(3) {
            let t = ctx.st.theme.clone();
            let tw = (msg.chars().count() as f32 * 6.8 + 30.0).clamp(110.0, w - 40.0);
            let tx = (w - tw) * 0.5;
            let ty = h - BOTTOM_BAR_H - 38.0;
            ctx.d2d.fill_rect(tx, ty, tw, 26.0, t.top_bg.with_alpha(0.95));
            ctx.d2d.stroke_rect(tx, ty, tw, 26.0, t.border_focus, 1.0);
            ctx.d2d.draw_ui_text(&msg, tx + 8.0, ty, tw - 16.0, 26.0, 11.0, t.text_bright, false, TextAlign::Center, true);
        } else {
            ctx.st.toast = None;
        }
    }

    if !ctx.st.locked {
        if let Some((tip, anchor)) = ctx.st.hover_tip.clone() {
            if ctx.st.modal.is_none() && ctx.st.ctx_menu.is_none() {
                let tw = (tip.chars().count() as f32 * 6.2 + 18.0).clamp(44.0, 320.0);
                let tx = (anchor.x + anchor.w * 0.5 - tw * 0.5).clamp(6.0, (w - tw - 6.0).max(6.0));
                let ty = (anchor.y + anchor.h + 5.0).min(h - 26.0);
                let t = ctx.st.theme.clone();
                ctx.d2d.fill_rect(tx, ty, tw, 21.0, t.top_bg.with_alpha(0.96));
                ctx.d2d.stroke_rect(tx, ty, tw, 21.0, t.border_focus, 1.0);
                ctx.d2d.draw_ui_text(&tip, tx + 6.0, ty, tw - 12.0, 21.0, 10.5, t.text_bright, false, TextAlign::Center, true);
            }
        }
    }

    if !ctx.d2d.end() {
        let _ = D2d::new(ctx.hwnd, ctx.win_w.max(1.0) as u32, ctx.win_h.max(1.0) as u32).map(|mut nd| {
            nd.set_font_family(&ctx.st.cfg.font_family);
            ctx.d2d = nd;
            // Rebuild all GPU bitmaps so none belong to the discarded Direct2D factory.
            ctx.st.image_cache.clear();
            preload_covers(&ctx.d2d, &mut ctx.st);
        });
    }
    ctx.in_render = false;
}


use super::*;

pub fn preload_covers(d2d: &D2d, st: &mut AppState) {
    st.cover_cache.clear();
    st.cover_ambient.clear();
    for b in &st.vault.books {
        if let Some(ref cp) = b.cover_path {
            if let Ok(bytes) = fs::read(cp) {
                let bmp = d2d.decode_bitmap(&bytes, 420, 420);
                if let Some(amb) = d2d.decode_ambient_and_palette(&bytes) {
                    st.cover_ambient.insert(b.slug.clone(), amb);
                }
                st.cover_cache.insert(b.slug.clone(), bmp);
            }
        }
    }
}

pub(crate) fn lock_all_and_zeroize(st: &mut AppState) {
    if st.editor_dirty {
        if let Some(p) = st.active_note.clone() {
            let _ = st.vault.save_note_with_keys(&p, &st.editor_text, &st.book_keys);
        }
        st.editor_dirty = false;
    }
    if st
        .active_note_entry()
        .map(|n| n.encrypted)
        .unwrap_or(false)
    {
        st.editor_text.clear();
        st.undo_stack.clear();
        st.redo_stack.clear();
        st.image_cache.clear();
    }
    st.book_keys.clear();
    st.session_passphrase = None;
    st.vault.reload();
}

pub(crate) fn save_active(ctx: &mut AppCtx, show_toast: bool) {
    if let Some(p) = ctx.st.active_note.clone() {
        match ctx.st.vault.save_note_with_keys(&p, &ctx.st.editor_text, &ctx.st.book_keys) {
            Ok(()) => {
                ctx.st.editor_dirty = false;
                ctx.st.sync_dirty = true;
                if show_toast {
                    ctx.st.show_toast("Saved");
                }
            }
            Err(e) => ctx.st.show_toast(format!("Save failed: {e}")),
        }
    }
}

pub(crate) fn open_note(ctx: &mut AppCtx, path: PathBuf) {
    open_note_with_book(ctx, path, None);
}

pub(crate) fn open_note_in_book(ctx: &mut AppCtx, slug: String, path: PathBuf) {
    open_note_with_book(ctx, path, Some(slug));
}

pub(crate) fn open_note_with_book(ctx: &mut AppCtx, path: PathBuf, book_slug: Option<String>) {
    if ctx.st.editor_dirty {
        save_active(ctx, false);
    }
    // Automatically derive book key from session passphrase if unlocked for this session.
    if let Some(slug) = ctx.st.vault.book_slug_for_path(&path) {
        if ctx.st.vault.is_book_encrypted(&slug) && !ctx.st.book_keys.contains_key(&slug) {
            if let Some(pass) = ctx.st.session_passphrase.clone() {
                if let Ok(key) = ctx.st.vault.derive_book_key(&slug, &pass) {
                    if ctx.st.vault.verify_book_key(&slug, &key).is_ok() {
                        ctx.st.book_keys.insert(slug, key);
                        ctx.st.vault.reload_with_keys(&ctx.st.book_keys);
                    }
                }
            }
        }
    }

    let text = match ctx.st.vault.read_note_with_keys(&path, &ctx.st.book_keys) {
        Ok(t) => t,
        Err(e) => {
            ctx.st.show_toast(format!("Could not open note: {e}"));
            return;
        }
    };
    let len = text.chars().count();
    ctx.st.active_note = Some(path.clone());
    ctx.st.active_book_slug = book_slug;
    ctx.st.cfg.last_note_path = Some(path);
    ctx.st.cfg.save();
    ctx.st.editor_text = text;
    ctx.st.caret = len;
    ctx.st.sel_anchor = len;
    ctx.st.editor_scroll = 0.0;
    ctx.st.editor_dirty = false;
    ctx.st.editor_toolbar_open = false;
    ctx.st.popup_selected = 0;
    ctx.st.undo_stack.clear();
    ctx.st.redo_stack.clear();
    ctx.st.ime_composing.clear();
    ctx.st.active_ghost = None;
    ctx.st.view = View::Write;
    ctx.st.view_anim_start = Some(Instant::now());
    ctx.st.input_focus = if ctx.st.flow.active {
        InputFocus::FlowChat
    } else {
        InputFocus::Editor
    };
    ctx.st.caret_blink_at = Instant::now();
    sync_discord(ctx);
}

pub fn exit_cleanup(boxed: &mut AppCtx) {
    // Clear and close Discord RPC immediately before optional exit sync runs.
    boxed.st.discord.shutdown();
    if boxed.st.editor_dirty {
        if let Some(p) = boxed.st.active_note.clone() {
            if boxed
                .st
                .vault
                .save_note_with_keys(&p, &boxed.st.editor_text, &boxed.st.book_keys)
                .is_ok()
            {
                boxed.st.sync_dirty = true;
            }
        }
    }
    if boxed.st.cfg.sync_on_close && boxed.st.sync_dirty {
        if let Some(ref gdir) = boxed.st.cfg.gdrive_backup_dir.clone() {
            if let Some(pass) = boxed
                .st
                .session_passphrase
                .as_ref()
                .map(|z| z.to_string())
                .filter(|p| p.len() >= 4)
            {
                boxed.st.sync_worker.send(SyncJob::GDriveBackup {
                    source_dir: boxed.st.vault.root.clone(),
                    gdrive_dir: gdir.clone(),
                    archive_name: "noteva-vault-backup.noteva".to_string(),
                    passphrase: Some(pass),
                    allow_plain: false,
                });
                let _ = boxed.st.sync_worker.wait_done(Duration::from_secs(20));
            }
        }
        if boxed.st.cfg.github_sync_enabled && !boxed.st.cfg.github_repo.trim().is_empty() {
            boxed.st.sync_worker.send(SyncJob::GitHubSync {
                vault_dir: boxed.st.vault.root.clone(),
                repo: boxed.st.cfg.github_repo.clone(),
                expected_account: boxed.st.cfg.github_account.clone(),
            });
            let _ = boxed.st.sync_worker.wait_done(Duration::from_secs(20));
        }
    }
    // Clear decrypted buffers and keys in memory on exit.
    boxed.st.book_keys.clear();
    boxed.st.session_passphrase = None;
    boxed.st.editor_text.clear();
    boxed.st.cfg.save();
}

pub fn sync_discord(ctx: &mut AppCtx) {
    if !ctx.st.cfg.discord_rpc_enabled || ctx.st.locked {
        if !ctx.st.last_rpc_key.is_empty() {
            ctx.st.discord.clear();
            ctx.st.last_rpc_key.clear();
        }
        return;
    }
    let view_label = match ctx.st.view {
        View::Write => match ctx.st.editor_mode {
            EditorMode::Write => "Writing",
            EditorMode::Read => "Reading",
        },
        View::Books => "Browsing Books",
        View::Journal => "Reading Journal",
        View::Board => "Sketching",
        View::Home => "In Noteva",
        View::Settings => "Configuring Noteva",
    };
    let (book_title, note_title, is_enc) = ctx
        .st
        .active_note_entry()
        .map(|n| (n.book_title.clone(), n.title.clone(), n.encrypted))
        .unwrap_or_default();
    let safe_note = if is_enc { "Encrypted Chapter".to_string() } else { note_title };
    let safe_book = if is_enc { "Locked Book".to_string() } else { book_title };
    let words = if is_enc { 0 } else { count_words(&ctx.st.editor_text) };
    let anim_active = ctx.st.cfg.discord_rpc_animated
        && ctx.st.view == View::Write
        && ctx.st.editor_mode == EditorMode::Write;
    let step = if anim_active { ctx.st.rpc_anim_step % 4 } else { 0 };
    let key = format!(
        "{}|{}|{:?}|{}|{}|{}|{}|{}|{}|{}|{}",
        ctx.st.cfg.discord_rpc_enabled,
        ctx.st.cfg.discord_client_id.trim(),
        ctx.st.cfg.discord_rpc_mode,
        anim_active,
        step,
        ctx.st.media.playing,
        ctx.st.media.title,
        view_label,
        safe_book,
        safe_note,
        words
    );
    if key == ctx.st.last_rpc_key {
        return;
    }
    ctx.st.last_rpc_key = key;
    ctx.st.discord.update(RpcPayload {
        enabled: true,
        client_id: ctx.st.cfg.discord_client_id.clone(),
        mode: ctx.st.cfg.discord_rpc_mode,
        animated: anim_active,
        anim_step: step,
        music_playing: ctx.st.media.playing,
        music_title: ctx.st.media.title.clone(),
        view_label: view_label.to_string(),
        book_title: safe_book,
        note_title: safe_note,
        words,
        start_epoch_s: ctx.st.rpc_start_s,
    });
}


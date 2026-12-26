use super::*;

pub(crate) fn open_modal(ctx: &mut AppCtx, kind: ModalKind, initial: &str) {
    ctx.st.modal = Some(kind);
    ctx.st.modal_text = initial.to_string();
    ctx.st.modal_error.clear();
    ctx.st.show_modal_pass = false;
    ctx.st.input_focus = InputFocus::ModalText;
    ctx.st.caret_blink_at = Instant::now();
}

pub(crate) fn submit_modal(ctx: &mut AppCtx) {
    let Some(kind) = ctx.st.modal.take() else {
        return;
    };
    let val = ctx.st.modal_text.trim().to_string();
    let keep_on_err_text = ctx.st.modal_text.clone();
    ctx.st.modal_text.clear();
    ctx.st.modal_error.clear();
    ctx.st.input_focus = InputFocus::Editor;
    let tpl = ctx.st.cfg.templates_enabled;

    match kind {
        ModalKind::NewBook => match ctx.st.vault.create_book(&val, tpl) {
            Ok(p) => {
                ctx.st.vault.reload_with_keys(&ctx.st.book_keys);
                open_note(ctx, p);
                ctx.st.sync_dirty = true;
                ctx.st.show_toast("Book created");
            }
            Err(e) => ctx.st.show_toast(e),
        },
        ModalKind::NewChapter(slug) => match ctx.st.vault.create_chapter_with_keys(&slug, &val, tpl, &ctx.st.book_keys) {
            Ok(p) => {
                open_note(ctx, p);
                ctx.st.sync_dirty = true;
                ctx.st.show_toast("Chapter created");
            }
            Err(e) => ctx.st.show_toast(e),
        },
        ModalKind::NewStory => match ctx.st.vault.create_typed_note(NoteKind::Story, &val, tpl) {
            Ok(p) => {
                ctx.st.vault.reload_with_keys(&ctx.st.book_keys);
                open_note(ctx, p);
                ctx.st.sync_dirty = true;
                ctx.st.show_toast("Story created");
            }
            Err(e) => ctx.st.show_toast(e),
        },
        ModalKind::NewScript => match ctx.st.vault.create_typed_note(NoteKind::Script, &val, tpl) {
            Ok(p) => {
                ctx.st.vault.reload_with_keys(&ctx.st.book_keys);
                open_note(ctx, p);
                ctx.st.sync_dirty = true;
                ctx.st.show_toast("Script created");
            }
            Err(e) => ctx.st.show_toast(e),
        },
        ModalKind::NewDocument => match ctx.st.vault.create_typed_note(NoteKind::Document, &val, tpl) {
            Ok(p) => {
                ctx.st.vault.reload_with_keys(&ctx.st.book_keys);
                open_note(ctx, p);
                ctx.st.sync_dirty = true;
                ctx.st.show_toast("Document created");
            }
            Err(e) => ctx.st.show_toast(e),
        },
        ModalKind::RenameBook(slug) => match ctx.st.vault.rename_book(&slug, &val) {
            Ok(()) => {
                ctx.st.vault.reload_with_keys(&ctx.st.book_keys);
                ctx.st.sync_dirty = true;
                ctx.st.show_toast("Book renamed");
            }
            Err(e) => ctx.st.show_toast(e),
        },
        ModalKind::RenameNote(p) => {
            let was_active = ctx.st.active_note.as_ref() == Some(&p);
            if was_active && ctx.st.editor_dirty {
                save_active(ctx, false);
            }
            match ctx.st.vault.rename_note(&p, &val, &ctx.st.book_keys) {
                Ok(new_p) => {
                    if was_active {
                        ctx.st.active_note = Some(new_p.clone());
                        ctx.st.cfg.last_note_path = Some(new_p.clone());
                        ctx.st.cfg.save();
                        if let Ok(t) = ctx.st.vault.read_note_with_keys(&new_p, &ctx.st.book_keys) {
                            ctx.st.editor_text = t;
                            let max_c = ctx.st.editor_text.chars().count();
                            ctx.st.caret = ctx.st.caret.min(max_c);
                            ctx.st.sel_anchor = ctx.st.caret;
                        }
                    }
                    ctx.st.sync_dirty = true;
                    ctx.st.show_toast("Note renamed");
                }
                Err(e) => ctx.st.show_toast(e),
            }
        }
        ModalKind::ConfirmDeleteBook(slug, _) => {
            if ctx.st.active_note_entry().map(|n| n.book_slug == slug).unwrap_or(false) {
                ctx.st.active_note = None;
                ctx.st.editor_text.clear();
                ctx.st.editor_dirty = false;
            }
            ctx.st.book_keys.remove(&slug);
            match ctx.st.vault.trash_book(&slug) {
                Ok(()) => {
                    ctx.st.vault.reload_with_keys(&ctx.st.book_keys);
                    preload_covers(&ctx.d2d, &mut ctx.st);
                    ctx.st.sync_dirty = true;
                    ctx.st.show_toast("Moved book to Trash");
                }
                Err(e) => ctx.st.show_toast(e),
            }
        }
        ModalKind::ConfirmDeleteNote(p, _) => {
            if ctx.st.active_note.as_ref() == Some(&p) {
                ctx.st.active_note = None;
                ctx.st.editor_text.clear();
                ctx.st.editor_dirty = false;
            }
            match ctx.st.vault.trash_note(&p) {
                Ok(()) => {
                    ctx.st.vault.reload_with_keys(&ctx.st.book_keys);
                    ctx.st.sync_dirty = true;
                    ctx.st.show_toast("Moved note to Trash");
                }
                Err(e) => ctx.st.show_toast(e),
            }
        }
        ModalKind::CreateBookFromSelected(docs) => match ctx.st.vault.create_book_from_docs(&val, &docs) {
            Ok((slug, first_doc)) => {
                ctx.st.vault.reload_with_keys(&ctx.st.book_keys);
                ctx.st.select_mode = false;
                ctx.st.selected_docs.clear();
                if let Some(p) = first_doc {
                    open_note_in_book(ctx, slug, p);
                }
                ctx.st.sync_dirty = true;
                ctx.st.show_toast("Book created from selected documents");
            }
            Err(e) => ctx.st.show_toast(e),
        },
        ModalKind::AddDocToBook(doc_p) => {
            if val.is_empty() {
                ctx.st.modal = Some(ModalKind::AddDocToBook(doc_p));
                ctx.st.modal_error = "Type a book title above first".to_string();
                ctx.st.input_focus = InputFocus::ModalText;
            } else {
                match ctx.st.vault.create_book_from_docs(&val, &[doc_p]) {
                    Ok((slug, first_doc)) => {
                        ctx.st.vault.reload_with_keys(&ctx.st.book_keys);
                        if let Some(p) = first_doc {
                            open_note_in_book(ctx, slug, p);
                        }
                        ctx.st.sync_dirty = true;
                        ctx.st.show_toast("Created book and added document");
                    }
                    Err(e) => ctx.st.show_toast(e),
                }
            }
        }
        ModalKind::PickDocsForBook(slug) => {
            let q = val.to_ascii_lowercase();
            let first = ctx
                .st
                .vault
                .standalone_docs()
                .into_iter()
                .find(|n| q.is_empty() || n.title.to_ascii_lowercase().contains(&q) || n.stem.to_ascii_lowercase().contains(&q));
            if let Some(doc) = first {
                match ctx.st.vault.add_doc_ref_to_book(&slug, &doc.path) {
                    Ok(added) => {
                        ctx.st.vault.reload_with_keys(&ctx.st.book_keys);
                        ctx.st.sync_dirty = true;
                        ctx.st.show_toast(if added { "Added document to book" } else { "Already in book" });
                    }
                    Err(e) => ctx.st.show_toast(e),
                }
            }
        }
        ModalKind::QuickOpen => {
            let q = val.to_ascii_lowercase();
            let found = ctx
                .st
                .vault
                .notes
                .iter()
                .find(|n| q.is_empty() || n.title.to_ascii_lowercase().contains(&q) || n.stem.to_ascii_lowercase().contains(&q))
                .cloned();
            if let Some(n) = found {
                open_note(ctx, n.path);
            } else {
                ctx.st.show_toast("No matching note found");
            }
        }
        ModalKind::SetLockPass => {
            if val.len() < 4 {
                ctx.st.show_toast("Password needs 4+ characters");
            } else if let Ok(h) = hash_passphrase(&val) {
                ctx.st.cfg.vault_lock_hash = Some(h);
                ctx.st.session_passphrase = Some(Zeroizing::new(val));
                ctx.st.cfg.save();
                ctx.st.show_toast("Password lock enabled");
            }
        }
        ModalKind::VerifyOldPassForChange => {
            let ok = ctx
                .st
                .cfg
                .vault_lock_hash
                .as_deref()
                .map(|h| verify_passphrase(&val, h))
                .unwrap_or(false);
            if ok {
                open_modal(ctx, ModalKind::NewLockPassAfterVerify(val), "");
            } else {
                ctx.st.modal = Some(ModalKind::VerifyOldPassForChange);
                ctx.st.modal_text = keep_on_err_text;
                ctx.st.modal_error = "Current password did not match".to_string();
                ctx.st.input_focus = InputFocus::ModalText;
            }
        }
        ModalKind::NewLockPassAfterVerify(old_pass) => {
            if val.len() < 4 {
                ctx.st.show_toast("Password needs 4+ characters");
            } else {
                if ctx.st.editor_dirty {
                    save_active(ctx, false);
                }
                if let Err(e) = ctx.st.vault.rekey_all_encrypted_books(&old_pass, &val) {
                    ctx.st.show_toast(format!("Re-encrypt failed: {e}"));
                } else if let Ok(h) = hash_passphrase(&val) {
                    ctx.st.cfg.vault_lock_hash = Some(h);
                    ctx.st.session_passphrase = Some(Zeroizing::new(val.clone()));
                    ctx.st.book_keys.clear();
                    for b in ctx.st.vault.books.clone() {
                        if b.meta.encrypted {
                            if let Ok(k) = ctx.st.vault.derive_book_key(&b.slug, &val) {
                                ctx.st.book_keys.insert(b.slug, k);
                            }
                        }
                    }
                    ctx.st.vault.reload_with_keys(&ctx.st.book_keys);
                    ctx.st.cfg.save();
                    ctx.st.show_toast("Password updated and books re-encrypted");
                }
            }
        }
        ModalKind::EncryptBook(slug) => {
            if ctx.st.editor_dirty {
                save_active(ctx, false);
            }
            match ctx.st.vault.encrypt_book(&slug, &val) {
                Ok(key) => {
                    ctx.st.book_keys.insert(slug.clone(), key);
                    ctx.st.vault.reload_with_keys(&ctx.st.book_keys);
                    ctx.st.image_cache.clear();
                    ctx.st.sync_dirty = true;
                    ctx.st.show_toast("Book encrypted on disk");
                }
                Err(e) => ctx.st.show_toast(e),
            }
        }
        ModalKind::UnlockBook(slug) => match ctx.st.vault.derive_book_key(&slug, &val) {
            Ok(key) => match ctx.st.vault.verify_book_key(&slug, &key) {
                Ok(()) => {
                    ctx.st.book_keys.insert(slug.clone(), key);
                    ctx.st.show_modal_pass = false;
                    ctx.st.vault.reload_with_keys(&ctx.st.book_keys);
                    if let Some(n) = ctx.st.vault.notes.iter().find(|n| n.book_slug == slug).cloned() {
                        open_note(ctx, n.path);
                    }
                    ctx.st.show_toast("Book unlocked in memory");
                }
                Err(_) => {
                    ctx.st.modal = Some(ModalKind::UnlockBook(slug));
                    ctx.st.modal_text = keep_on_err_text;
                    ctx.st.modal_error = "Incorrect book passphrase".to_string();
                    ctx.st.input_focus = InputFocus::ModalText;
                }
            },
            Err(e) => {
                ctx.st.modal = Some(ModalKind::UnlockBook(slug));
                ctx.st.modal_text = keep_on_err_text;
                ctx.st.modal_error = e;
                ctx.st.input_focus = InputFocus::ModalText;
            }
        },
        ModalKind::RemoveBookEncryption(slug) => match ctx.st.vault.derive_book_key(&slug, &val) {
            Ok(key) => match ctx.st.vault.remove_book_encryption(&slug, &key) {
                Ok(()) => {
                    ctx.st.book_keys.remove(&slug);
                    ctx.st.show_modal_pass = false;
                    ctx.st.vault.reload_with_keys(&ctx.st.book_keys);
                    ctx.st.image_cache.clear();
                    ctx.st.sync_dirty = true;
                    ctx.st.show_toast("Encryption removed (plain .md restored)");
                }
                Err(e) => {
                    ctx.st.modal = Some(ModalKind::RemoveBookEncryption(slug));
                    ctx.st.modal_text = keep_on_err_text;
                    ctx.st.modal_error = e;
                    ctx.st.input_focus = InputFocus::ModalText;
                }
            },
            Err(e) => {
                ctx.st.modal = Some(ModalKind::RemoveBookEncryption(slug));
                ctx.st.modal_text = keep_on_err_text;
                ctx.st.modal_error = e;
                ctx.st.input_focus = InputFocus::ModalText;
            }
        },
        ModalKind::ExportBackup => {
            if let Some(dest) = rfd::FileDialog::new()
                .add_filter("Noteva Backup", &["noteva"])
                .set_file_name("noteva-backup.noteva")
                .save_file()
            {
                match export_encrypted_backup(&ctx.st.vault.root, &dest, &val) {
                    Ok(n) => ctx.st.show_toast(format!("Exported {n} encrypted files")),
                    Err(e) => ctx.st.show_toast(e),
                }
            }
        }
        ModalKind::ExportBookBackup(slug) => {
            let bdir = ctx.st.vault.root.join("books").join(&slug);
            if let Some(dest) = rfd::FileDialog::new()
                .add_filter("Noteva Backup", &["noteva"])
                .set_file_name(format!("{slug}.noteva"))
                .save_file()
            {
                match export_encrypted_backup(&bdir, &dest, &val) {
                    Ok(n) => ctx.st.show_toast(format!("Backed up {n} book files")),
                    Err(e) => ctx.st.show_toast(e),
                }
            }
        }
        ModalKind::RestoreBackup(file) => match restore_encrypted_backup(&file, &ctx.st.vault.root, &val) {
            Ok(n) => {
                ctx.st.vault.reload_with_keys(&ctx.st.book_keys);
                preload_covers(&ctx.d2d, &mut ctx.st);
                ctx.st.show_toast(format!("Restored {n} files"));
            }
            Err(e) => ctx.st.show_toast(e),
        },
        ModalKind::LinkNoteFromGraph(from_p) => {
            if !val.is_empty() {
                if let Some(target_p) = ctx.st.vault.resolve_wikilink(&val) {
                    let stem = ctx
                        .st
                        .vault
                        .notes
                        .iter()
                        .find(|n| n.path == target_p)
                        .map(|n| n.stem.clone())
                        .unwrap_or(val);
                    match ctx.st.vault.add_manual_link(&from_p, &stem, &ctx.st.book_keys) {
                        Ok(()) => {
                            if ctx.st.active_note.as_ref() == Some(&from_p) {
                                if let Ok(t) = ctx.st.vault.read_note_with_keys(&from_p, &ctx.st.book_keys) {
                                    ctx.st.editor_text = t;
                                }
                            }
                            ctx.st.sync_dirty = true;
                            ctx.st.show_toast(format!("Linked [[{stem}]]"));
                        }
                        Err(e) => ctx.st.show_toast(e),
                    }
                } else {
                    ctx.st.show_toast("Note not found — match title or stem");
                }
            }
        }
        ModalKind::EditCanvasCard(id) => {
            if let Some(c) = ctx.st.canvas.card_mut(id) {
                if let Some((t, b)) = val.split_once('|') {
                    let nt = t.trim();
                    if !nt.is_empty() {
                        c.title = nt.to_string();
                    }
                    c.body = b.trim().to_string();
                } else if !val.is_empty() {
                    c.title = val;
                }
                let _ = ctx.st.canvas.save_named(&ctx.st.vault.root, &ctx.st.canvas_name);
            }
        }
        ModalKind::NewGraphGroup => {
            if !val.is_empty() {
                let color_idx = ctx.st.cfg.graph_groups.len() % 6;
                ctx.st.cfg.graph_groups.push(crate::core::config::GraphGroup {
                    query: val,
                    color_idx,
                });
                ctx.st.cfg.save();
                ctx.st.graph_filters_open = true;
                ctx.st.show_toast("Color group added");
            }
        }
        ModalKind::AddNoteToCanvas => {}
        ModalKind::NewCanvas => {
            let slug = crate::core::vault::slugify(&val);
            if !slug.is_empty() {
                ctx.st.canvas_name = slug.clone();
                ctx.st.canvas = crate::core::canvas::CanvasDoc::load_named(&ctx.st.vault.root, &slug);
                ctx.st.canvas_pan = (0.0, 0.0);
                ctx.st.canvas_link_from = None;
                ctx.st.canvas_drag_card = None;
                ctx.st.canvas_resize_card = None;
                let _ = ctx.st.canvas.save_named(&ctx.st.vault.root, &slug);
                ctx.st.show_toast(format!("Switched to canvas \"{slug}\""));
            }
        }
    }
}

pub(crate) unsafe fn set_clipboard_text(hwnd: HWND, text: &str) {
    if !OpenClipboard(hwnd).is_ok() {
        return;
    }
    let _ = EmptyClipboard();
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    if let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2) {
        let ptr = GlobalLock(hmem) as *mut u16;
        if !ptr.is_null() {
            std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
            let _ = GlobalUnlock(hmem);
            let _ = SetClipboardData(CF_UNICODETEXT, windows::Win32::Foundation::HANDLE(hmem.0));
        }
    }
    let _ = CloseClipboard();
}

pub(crate) unsafe fn get_clipboard_text(hwnd: HWND) -> Option<String> {
    if !OpenClipboard(hwnd).is_ok() {
        return None;
    }
    let res = GetClipboardData(CF_UNICODETEXT).ok().and_then(|h| {
        let hmem = windows::Win32::Foundation::HGLOBAL(h.0);
        let ptr = GlobalLock(hmem) as *const u16;
        if ptr.is_null() {
            return None;
        }
        let mut len = 0usize;
        while *ptr.add(len) != 0 {
            len += 1;
        }
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len));
        let _ = GlobalUnlock(hmem);
        Some(s)
    });
    let _ = CloseClipboard();
    res
}

pub(crate) unsafe fn ime_read_string(hwnd: HWND, kind: windows::Win32::UI::Input::Ime::IME_COMPOSITION_STRING) -> Option<String> {
    let himc = ImmGetContext(hwnd);
    if himc.is_invalid() {
        return None;
    }
    let byte_len = ImmGetCompositionStringW(himc, kind, None, 0);
    let out = if byte_len > 0 {
        let mut buf = vec![0u16; (byte_len as usize).div_ceil(2)];
        let got = ImmGetCompositionStringW(himc, kind, Some(buf.as_mut_ptr() as *mut _), byte_len as u32);
        if got > 0 {
            let n = got as usize / 2;
            Some(String::from_utf16_lossy(&buf[..n]))
        } else {
            None
        }
    } else {
        None
    };
    let _ = ImmReleaseContext(hwnd, himc);
    out
}


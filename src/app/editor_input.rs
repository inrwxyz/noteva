use super::*;

pub(crate) fn replace_selection(ctx: &mut AppCtx, insert: &str) {
    if ctx.st.editor_mode == EditorMode::Read {
        ctx.st.editor_mode = EditorMode::Write;
        ctx.st.input_focus = InputFocus::Editor;
    }
    ctx.st.push_undo();
    let (a, b) = if ctx.st.caret < ctx.st.sel_anchor {
        (ctx.st.caret, ctx.st.sel_anchor)
    } else {
        (ctx.st.sel_anchor, ctx.st.caret)
    };
    let ba = char_to_byte(&ctx.st.editor_text, a);
    let bb = char_to_byte(&ctx.st.editor_text, b);
    ctx.st.editor_text.replace_range(ba..bb, insert);
    let next = a + insert.chars().count();
    ctx.st.caret = next;
    ctx.st.sel_anchor = next;
    ctx.st.editor_dirty = true;
    ctx.st.last_edit_at = Some(Instant::now());
    ctx.st.caret_blink_at = Instant::now();
}

pub(crate) fn wrap_selection(ctx: &mut AppCtx, before: &str, after: &str) {
    if ctx.st.editor_mode == EditorMode::Read {
        ctx.st.editor_mode = EditorMode::Write;
        ctx.st.input_focus = InputFocus::Editor;
    }
    ctx.st.push_undo();
    let (a, b) = if ctx.st.caret < ctx.st.sel_anchor {
        (ctx.st.caret, ctx.st.sel_anchor)
    } else {
        (ctx.st.sel_anchor, ctx.st.caret)
    };
    let ba = char_to_byte(&ctx.st.editor_text, a);
    let bb = char_to_byte(&ctx.st.editor_text, b);
    // Avoid double-wrapping identical delimiters (e.g. clicking the same color twice).
    if a != b && ctx.st.editor_text[..ba].ends_with(before) && ctx.st.editor_text[bb..].starts_with(after) {
        let rem_a = ba - before.len();
        let rem_b = bb + after.len();
        let inner = ctx.st.editor_text[ba..bb].to_string();
        ctx.st.editor_text.replace_range(rem_a..rem_b, &inner);
        let new_a = ctx.st.editor_text[..rem_a].chars().count();
        ctx.st.sel_anchor = new_a;
        ctx.st.caret = new_a + inner.chars().count();
        ctx.st.editor_dirty = true;
        ctx.st.last_edit_at = Some(Instant::now());
        return;
    }
    // Replace an existing surrounding color tag instead of nesting `{color:a}{color:b}...{/color}{/color}`.
    if before.starts_with("{color:") && after == "{/color}" && a != b && ctx.st.editor_text[bb..].starts_with("{/color}") {
        if let Some(open_rel) = ctx.st.editor_text[..ba].rfind("{color:") {
            let open_slice = &ctx.st.editor_text[open_rel..ba];
            if open_slice.ends_with('}') && !open_slice.contains('\n') {
                let inner = ctx.st.editor_text[ba..bb].to_string();
                let wrapped = format!("{before}{inner}{after}");
                ctx.st.editor_text.replace_range(open_rel..bb + after.len(), &wrapped);
                let new_a = ctx.st.editor_text[..open_rel].chars().count() + before.chars().count();
                ctx.st.sel_anchor = new_a;
                ctx.st.caret = new_a + inner.chars().count();
                ctx.st.editor_dirty = true;
                ctx.st.last_edit_at = Some(Instant::now());
                return;
            }
        }
    }
    let inner = if a == b { "text".to_string() } else { ctx.st.editor_text[ba..bb].to_string() };
    let wrapped = format!("{before}{inner}{after}");
    ctx.st.editor_text.replace_range(ba..bb, &wrapped);
    ctx.st.caret = a + before.chars().count() + inner.chars().count();
    ctx.st.sel_anchor = a + before.chars().count();
    ctx.st.editor_dirty = true;
    ctx.st.last_edit_at = Some(Instant::now());
}

pub(crate) fn prefix_current_line(ctx: &mut AppCtx, prefix: &str) {
    ctx.st.push_undo();
    let bpos = char_to_byte(&ctx.st.editor_text, ctx.st.caret);
    let ls = ctx.st.editor_text[..bpos].rfind('\n').map(|i| i + 1).unwrap_or(0);
    ctx.st.editor_text.insert_str(ls, prefix);
    let delta = prefix.chars().count();
    ctx.st.caret += delta;
    ctx.st.sel_anchor = ctx.st.caret;
    ctx.st.editor_dirty = true;
    ctx.st.last_edit_at = Some(Instant::now());
}

pub(crate) fn flush_pending_flow(ctx: &mut AppCtx) {
    if let Some(entry) = ctx.st.flow.pending_entry.take() {
        if !entry.is_empty() {
            let sep = crate::ui::flow_mode::join_separator(&ctx.st.editor_text, &entry);
            ctx.st.push_undo();
            if ctx.st.editor_text.ends_with('\n') && sep == "\n" {
                // Avoid double newline when buffer already ended with a single newline.
            } else {
                let trimmed = ctx.st.editor_text.trim_end().len();
                ctx.st.editor_text.truncate(trimmed);
                ctx.st.editor_text.push_str(sep);
            }
            ctx.st.editor_text.push_str(&entry);
            ctx.st.editor_text.push('\n');
            let max_c = ctx.st.editor_text.chars().count();
            ctx.st.caret = max_c;
            ctx.st.sel_anchor = max_c;
            ctx.st.editor_dirty = true;
            ctx.st.last_edit_at = Some(Instant::now());
            ctx.st.flow.scroll_to_end = true;
            save_active(ctx, false);
        }
    }
}

pub(crate) fn submit_flow_draft(ctx: &mut AppCtx) {
    let raw = std::mem::take(&mut ctx.st.flow.draft);
    let organized = crate::ui::flow_mode::auto_organize_entry(&raw);
    if organized.is_empty() {
        return;
    }
    // Flush any previous entry immediately so rapid Enter dumps never lose or reorder text.
    flush_pending_flow(ctx);
    ctx.st.flow.pending_entry = Some(organized);
    ctx.st.flow.start_feedback(ctx.st.cfg.flow_style);
    ctx.st.last_edit_at = Some(Instant::now());
    ctx.st.caret_blink_at = Instant::now();
    unsafe {
        let _ = windows::Win32::UI::WindowsAndMessaging::SetTimer(ctx.hwnd, FLOW_TIMER_ID, 16, None);
    }
}

pub(crate) fn handle_smart_enter(ctx: &mut AppCtx) {
    let bpos = char_to_byte(&ctx.st.editor_text, ctx.st.caret);
    let ls = ctx.st.editor_text[..bpos].rfind('\n').map(|i| i + 1).unwrap_or(0);
    let line = ctx.st.editor_text[ls..bpos].to_string();
    if let Some(next_prefix) = list_continuation(&line) {
        if next_prefix.is_empty() {
            // Empty list marker: clear the marker instead of nesting another blank bullet.
            ctx.st.push_undo();
            ctx.st.editor_text.replace_range(ls..bpos, "");
            ctx.st.caret = ctx.st.editor_text[..ls].chars().count();
            ctx.st.sel_anchor = ctx.st.caret;
            ctx.st.editor_dirty = true;
            ctx.st.last_edit_at = Some(Instant::now());
            return;
        }
        replace_selection(ctx, &format!("\n{next_prefix}"));
        return;
    }
    replace_selection(ctx, "\n");
}

pub(crate) fn handle_smart_tab(ctx: &mut AppCtx) {
    if ctx.st.cfg.spellcheck_enabled {
        ctx.st.spell.refresh(&ctx.st.editor_text, true);
        if let Some(err) = ctx.st.spell.error_at_char(ctx.st.caret).cloned() {
            if let Some(first) = ctx.st.spell.suggestions(&err.word, 1).into_iter().next() {
                replace_char_range(ctx, err.start_char, err.len_char, &first);
                return;
            }
        }
    }
    if ctx.st.cfg.templates_enabled {
        if let Some(ghost) = ctx.st.active_ghost {
            replace_selection(ctx, ghost);
            return;
        }
    }
    replace_selection(ctx, "  ");
}

pub(crate) fn commit_title_edit(ctx: &mut AppCtx) {
    let new_title = ctx.st.title_edit_text.trim().to_string();
    ctx.st.input_focus = InputFocus::Editor;
    ctx.st.caret_blink_at = Instant::now();
    let Some(ap) = ctx.st.active_note.clone() else {
        return;
    };
    let cur_title = ctx
        .st
        .active_note_entry()
        .map(|n| n.title.clone())
        .unwrap_or_default();
    if new_title.is_empty() || new_title == cur_title {
        return;
    }
    if ctx.st.editor_dirty {
        save_active(ctx, false);
    }
    match ctx.st.vault.rename_note(&ap, &new_title, &ctx.st.book_keys) {
        Ok(new_p) => {
            ctx.st.active_note = Some(new_p.clone());
            ctx.st.cfg.last_note_path = Some(new_p.clone());
            ctx.st.cfg.save();
            if let Ok(t) = ctx.st.vault.read_note_with_keys(&new_p, &ctx.st.book_keys) {
                ctx.st.editor_text = t;
                let max_c = ctx.st.editor_text.chars().count();
                ctx.st.caret = ctx.st.caret.min(max_c);
                ctx.st.sel_anchor = ctx.st.caret;
            }
            ctx.st.sync_dirty = true;
            ctx.st.show_toast("Renamed");
            sync_discord(ctx);
        }
        Err(e) => ctx.st.show_toast(e),
    }
}

pub(crate) fn is_supported_image_ext(path: &std::path::Path) -> bool {
    matches!(
        path.extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
            .as_deref(),
        Some("png" | "jpg" | "jpeg" | "webp" | "bmp")
    )
}

pub(crate) fn insert_image_tag_at_caret(ctx: &mut AppCtx, name: &str) -> usize {
    let cb = char_to_byte(&ctx.st.editor_text, ctx.st.caret);
    let prefix = if cb == 0 || ctx.st.editor_text[..cb].ends_with('\n') {
        ""
    } else {
        "\n"
    };
    let snippet = format!("{prefix}![[{name}]]\n");
    replace_selection(ctx, &snippet);
    let after = char_to_byte(&ctx.st.editor_text, ctx.st.caret);
    let before = &ctx.st.editor_text[..after.min(ctx.st.editor_text.len())];
    before.lines().count().max(1)
}

pub(crate) fn handle_dropped_files(ctx: &mut AppCtx, paths: Vec<PathBuf>, drop_x: f32, drop_y: f32) {
    if ctx.st.locked {
        ctx.st.show_toast("Unlock Noteva first");
        return;
    }
    let Some(ap) = ctx.st.active_note.clone() else {
        ctx.st.show_toast("Open a note first to pin screenshots");
        return;
    };
    let images: Vec<PathBuf> = paths.into_iter().filter(|p| p.is_file() && is_supported_image_ext(p)).collect();
    if images.is_empty() {
        ctx.st.show_toast("Drop PNG, JPG, WEBP, or BMP images");
        return;
    }
    // Snap insertion to the dropped line when dragging directly over the editor canvas.
    if ctx.st.view == View::Write && ctx.st.editor_mode == EditorMode::Write && ctx.st.editor_rect.contains(drop_x, drop_y) {
        let hit = hit_test_editor(&mut ctx.d2d, &ctx.st, drop_x, drop_y);
        let bpos = char_to_byte(&ctx.st.editor_text, hit);
        let le = ctx.st.editor_text[bpos..]
            .find('\n')
            .map(|i| bpos + i)
            .unwrap_or(ctx.st.editor_text.len());
        let line_end_char = ctx.st.editor_text[..le].chars().count();
        ctx.st.caret = line_end_char;
        ctx.st.sel_anchor = line_end_char;
        ctx.st.input_focus = InputFocus::Editor;
    }

    let mut pinned = 0usize;
    let mut last_name = String::new();
    let mut last_line = 1usize;
    let mut last_err: Option<String> = None;
    for img in images {
        match ctx.st.vault.attach_image_for_note(Some(&ap), &img, &ctx.st.book_keys) {
            Ok(name) => {
                ctx.st.image_cache.clear();
                last_line = insert_image_tag_at_caret(ctx, &name);
                last_name = name;
                pinned += 1;
            }
            Err(e) => last_err = Some(e),
        }
    }
    if pinned > 0 {
        save_active(ctx, false);
        if pinned == 1 {
            ctx.st.show_toast(format!("Pinned {last_name} at line {last_line}"));
        } else {
            ctx.st.show_toast(format!("Pinned {pinned} images"));
        }
    } else if let Some(e) = last_err {
        ctx.st.show_toast(e);
    }
}

pub(crate) fn apply_autocomplete_idx(ctx: &mut AppCtx, idx: usize) -> bool {
    let Some((trig, items)) = crate::ui::editor::current_autocomplete(&ctx.st) else {
        return false;
    };
    let Some(item) = items.get(idx).or_else(|| items.first()) else {
        return false;
    };
    ctx.st.popup_selected = 0;
    match item.action {
        crate::core::autocomplete::SlashAction::InsertText => {
            replace_char_range(ctx, trig.start_char, trig.end_char - trig.start_char, &item.replacement);
        }
        crate::core::autocomplete::SlashAction::InsertDate => {
            let stamp = now_stamp();
            replace_char_range(ctx, trig.start_char, trig.end_char - trig.start_char, &stamp);
        }
        crate::core::autocomplete::SlashAction::OpenLink => {
            replace_char_range(ctx, trig.start_char, trig.end_char - trig.start_char, "[[");
        }
        crate::core::autocomplete::SlashAction::AttachImage => {
            replace_char_range(ctx, trig.start_char, trig.end_char - trig.start_char, "");
            handle_action(ctx, HitAction::AttachImage);
        }
    }
    true
}

pub(crate) fn replace_char_range(ctx: &mut AppCtx, start_char: usize, len_char: usize, repl: &str) {
    ctx.st.push_undo();
    let ba = char_to_byte(&ctx.st.editor_text, start_char);
    let bb = char_to_byte(&ctx.st.editor_text, start_char + len_char);
    ctx.st.editor_text.replace_range(ba..bb, repl);
    let next = start_char + repl.chars().count();
    ctx.st.caret = next;
    ctx.st.sel_anchor = next;
    ctx.st.editor_dirty = true;
    ctx.st.last_edit_at = Some(Instant::now());
    ctx.st.caret_blink_at = Instant::now();
}


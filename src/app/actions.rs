use super::*;

pub(crate) fn handle_action(ctx: &mut AppCtx, act: HitAction) {
    ctx.st.ctx_menu = None;
    ctx.st.touch_activity();
    match act {
        HitAction::NavHome => {
            ctx.st.home_anim_start = Some(Instant::now());
            ctx.st.home_folder_menu_open = false;
            ctx.st.focus_mode = false;
            ctx.st.view = View::Home;
            ctx.st.input_focus = InputFocus::None;
        }
        HitAction::NavBack => {
            ctx.st.view = ctx.st.prev_view;
            ctx.st.focus_mode = false;
            if ctx.st.view == View::Write && !ctx.st.flow.active {
                ctx.st.input_focus = InputFocus::Editor;
            }
        }
        HitAction::NavWrite => {
            ctx.st.view = View::Write;
            ctx.st.input_focus = InputFocus::Editor;
            ctx.st.caret_blink_at = Instant::now();
        }
        HitAction::NavBooks => {
            ctx.st.view = View::Books;
            ctx.st.focus_mode = false;
            ctx.st.scroll_list = 0.0;
        }
        HitAction::NavJournal => {
            ctx.st.view = View::Journal;
            ctx.st.focus_mode = false;
            ctx.st.scroll_list = 0.0;
        }
        HitAction::NavBoard => {
            ctx.st.view = View::Board;
            ctx.st.focus_mode = false;
        }
        HitAction::NavSettings => {
            if ctx.st.view == View::Settings {
                ctx.st.view = ctx.st.prev_view;
            } else {
                ctx.st.prev_view = ctx.st.view;
                ctx.st.view = View::Settings;
            }
            ctx.st.focus_mode = false;
            ctx.st.scroll_settings = 0.0;
        }
        HitAction::ToggleFocus => {
            ctx.st.focus_mode = !ctx.st.focus_mode;
            if ctx.st.focus_mode {
                ctx.st.view = View::Write;
                ctx.st.input_focus = InputFocus::Editor;
            }
        }
        HitAction::ToggleSidePanel => {
            ctx.st.cfg.show_side_panel = !ctx.st.cfg.show_side_panel;
            ctx.st.cfg.save();
        }
        HitAction::ToggleSmtcPlay => ctx.st.smtc.send(MediaCmd::TogglePlayPause),
        HitAction::SmtcPrev => ctx.st.smtc.send(MediaCmd::Prev),
        HitAction::SmtcNext => ctx.st.smtc.send(MediaCmd::Next),
        HitAction::WinMinimize => unsafe { let _ = ShowWindow(ctx.hwnd, SW_MINIMIZE); },
        HitAction::WinMaximize => unsafe {
            let _ = ShowWindow(ctx.hwnd, if IsZoomed(ctx.hwnd).as_bool() { SW_RESTORE } else { SW_MAXIMIZE });
        },
        HitAction::WinClose => unsafe { let _ = DestroyWindow(ctx.hwnd); },
        HitAction::OpenNote(p) => open_note(ctx, p),
        HitAction::OpenNoteInBook(slug, p) => open_note_in_book(ctx, slug, p),
        HitAction::OpenBook(slug) => {
            if ctx.st.vault.is_book_encrypted(&slug) && !ctx.st.book_keys.contains_key(&slug) {
                if let Some(pass) = ctx.st.session_passphrase.clone() {
                    if let Ok(key) = ctx.st.vault.derive_book_key(&slug, &pass) {
                        if ctx.st.vault.verify_book_key(&slug, &key).is_ok() {
                            ctx.st.book_keys.insert(slug.clone(), key);
                            ctx.st.vault.reload_with_keys(&ctx.st.book_keys);
                        }
                    }
                }
            }
            if let Some(n) = ctx.st.vault.book_items(&slug).into_iter().next() {
                open_note_in_book(ctx, slug, n.path);
            } else {
                ctx.st.show_toast("Book has no chapters or documents yet");
            }
        }
        HitAction::SetBookCover(slug) => {
            if let Some(img) = rfd::FileDialog::new().add_filter("Images", &["png", "jpg", "jpeg", "webp"]).pick_file() {
                match ctx.st.vault.set_book_cover(&slug, &img) {
                    Ok(()) => {
                        ctx.st.vault.reload_with_keys(&ctx.st.book_keys);
                        preload_covers(&ctx.d2d, &mut ctx.st);
                        ctx.st.show_toast("Cover updated");
                    }
                    Err(e) => ctx.st.show_toast(e),
                }
            }
        }
        HitAction::PromptNewBook => open_modal(ctx, ModalKind::NewBook, ""),
        HitAction::PromptNewChapter(slug) => open_modal(ctx, ModalKind::NewChapter(slug), ""),
        HitAction::PromptNewStory => open_modal(ctx, ModalKind::NewStory, ""),
        HitAction::PromptNewScript => open_modal(ctx, ModalKind::NewScript, ""),
        HitAction::PromptNewDocument => open_modal(ctx, ModalKind::NewDocument, ""),
        HitAction::NewTodayJournal => match ctx.st.vault.create_today_journal(ctx.st.cfg.templates_enabled) {
            Ok(p) => {
                ctx.st.vault.reload_with_keys(&ctx.st.book_keys);
                open_note(ctx, p);
            }
            Err(e) => ctx.st.show_toast(e),
        },
        HitAction::PromptRenameBook(slug) => {
            let cur = ctx.st.vault.read_book_meta(&slug).title;
            open_modal(ctx, ModalKind::RenameBook(slug), &cur);
        }
        HitAction::PromptRenameNote(p) => {
            let cur = ctx.st.vault.notes.iter().find(|n| n.path == p).map(|n| n.title.clone()).unwrap_or_default();
            open_modal(ctx, ModalKind::RenameNote(p), &cur);
        }
        HitAction::PromptDeleteBook(slug, title) => open_modal(ctx, ModalKind::ConfirmDeleteBook(slug, title), ""),
        HitAction::PromptDeleteNote(p, title) => open_modal(ctx, ModalKind::ConfirmDeleteNote(p, title), ""),
        HitAction::PromptAddDocToBook(doc_p) => open_modal(ctx, ModalKind::AddDocToBook(doc_p), ""),
        HitAction::AddDocToBook(slug, doc_p) => match ctx.st.vault.add_doc_ref_to_book(&slug, &doc_p) {
            Ok(added) => {
                ctx.st.vault.reload_with_keys(&ctx.st.book_keys);
                ctx.st.modal = None;
                ctx.st.modal_text.clear();
                ctx.st.input_focus = InputFocus::Editor;
                ctx.st.sync_dirty = true;
                ctx.st.show_toast(if added { "Added to book" } else { "Already in that book" });
            }
            Err(e) => ctx.st.show_toast(e),
        },
        HitAction::PromptPickDocsForBook(slug) => open_modal(ctx, ModalKind::PickDocsForBook(slug), ""),
        HitAction::RemoveDocFromBook(slug, doc_p) => match ctx.st.vault.remove_doc_ref_from_book(&slug, &doc_p) {
            Ok(true) => {
                ctx.st.vault.reload_with_keys(&ctx.st.book_keys);
                ctx.st.sync_dirty = true;
                ctx.st.show_toast("Removed from book (file kept)");
            }
            Ok(false) => {}
            Err(e) => ctx.st.show_toast(e),
        },
        HitAction::ToggleSelectMode => {
            ctx.st.select_mode = !ctx.st.select_mode;
            ctx.st.selected_docs.clear();
        }
        HitAction::ToggleSelectDoc(p) => {
            if let Some(pos) = ctx.st.selected_docs.iter().position(|x| x == &p) {
                ctx.st.selected_docs.remove(pos);
            } else {
                ctx.st.selected_docs.push(p);
            }
        }
        HitAction::PromptCreateBookFromSelected => {
            if !ctx.st.selected_docs.is_empty() {
                let docs = ctx.st.selected_docs.clone();
                open_modal(ctx, ModalKind::CreateBookFromSelected(docs), "");
            }
        }
        HitAction::PromptQuickOpen => open_modal(ctx, ModalKind::QuickOpen, ""),
        HitAction::ToggleNoteDone(p) => {
            if ctx.st.active_note.as_ref() == Some(&p) && ctx.st.editor_dirty {
                save_active(ctx, false);
            }
            match ctx.st.vault.toggle_note_done(&p, &ctx.st.book_keys) {
                Ok(done) => {
                    if ctx.st.active_note.as_ref() == Some(&p) {
                        if let Ok(t) = ctx.st.vault.read_note_with_keys(&p, &ctx.st.book_keys) {
                            ctx.st.editor_text = t;
                        }
                    }
                    ctx.st.sync_dirty = true;
                    ctx.st.show_toast(if done { "Marked as Done" } else { "Marked as Draft" });
                }
                Err(e) => ctx.st.show_toast(e),
            }
        }
        HitAction::ToggleBookSync(slug) => match ctx.st.vault.toggle_book_sync(&slug) {
            Ok(on) => {
                ctx.st.vault.reload_with_keys(&ctx.st.book_keys);
                ctx.st.show_toast(if on { "Book sync badge enabled" } else { "Book sync badge off" });
            }
            Err(e) => ctx.st.show_toast(e),
        },
        HitAction::PromptEncryptBook(slug) => {
            if let Some(pass) = ctx.st.session_passphrase.clone() {
                if ctx.st.editor_dirty {
                    save_active(ctx, false);
                }
                match ctx.st.vault.encrypt_book(&slug, &pass) {
                    Ok(key) => {
                        ctx.st.book_keys.insert(slug.clone(), key);
                        ctx.st.vault.reload_with_keys(&ctx.st.book_keys);
                        ctx.st.image_cache.clear();
                        if let Some(ap) = ctx.st.active_note.clone() {
                            if let Some(n) = ctx.st.vault.notes.iter().find(|x| x.book_slug == slug && x.path.with_extension("") == ap.with_extension("")).cloned() {
                                ctx.st.active_note = Some(n.path);
                            }
                        }
                        ctx.st.sync_dirty = true;
                        ctx.st.show_toast("Book encrypted (AES-256-GCM)");
                    }
                    Err(e) => ctx.st.show_toast(e),
                }
            } else {
                open_modal(ctx, ModalKind::EncryptBook(slug), "");
            }
        }
        HitAction::PromptUnlockBook(slug) => open_modal(ctx, ModalKind::UnlockBook(slug), ""),
        HitAction::LockBookNow(slug) => {
            if ctx.st.editor_dirty {
                save_active(ctx, false);
            }
            ctx.st.book_keys.remove(&slug);
            ctx.st.image_cache.clear();
            if ctx.st.active_note_entry().map(|n| n.book_slug == slug).unwrap_or(false) {
                ctx.st.editor_text.clear();
                ctx.st.undo_stack.clear();
                ctx.st.redo_stack.clear();
            }
            ctx.st.vault.reload_with_keys(&ctx.st.book_keys);
            ctx.st.show_toast("Book locked");
        }
        HitAction::PromptRemoveBookEncryption(slug) => open_modal(ctx, ModalKind::RemoveBookEncryption(slug), ""),
        HitAction::PromptBackupBook(slug) => open_modal(ctx, ModalKind::ExportBookBackup(slug), ""),
        HitAction::OpenBookMenu(slug, mx, my) => {
            ctx.st.ctx_menu = Some((mx, my, ContextMenuKind::Book(slug)));
        }
        HitAction::OpenNoteMenu(p, mx, my) => {
            ctx.st.ctx_menu = Some((mx, my, ContextMenuKind::Note(p)));
        }
        HitAction::OpenActiveNoteMenu(mx, my) => {
            ctx.st.editor_toolbar_open = false;
            ctx.st.color_picker_open = false;
            ctx.st.mode_menu_open = false;
            ctx.st.ctx_menu = Some((mx, my, ContextMenuKind::ActiveNote));
        }
        HitAction::OpenLocalGraph => {
            ctx.st.focus_mode = false;
            ctx.st.view = View::Board;
            ctx.st.board_mode = BoardMode::Graph;
            ctx.st.graph_scope = GraphScope::Local;
        }
        HitAction::OpenSideTab(tab) => {
            ctx.st.side_tab = tab;
            ctx.st.scroll_side = 0.0;
            ctx.st.cfg.show_side_panel = true;
            ctx.st.cfg.save();
            ctx.st.focus_mode = false;
            if ctx.st.view != View::Write {
                ctx.st.view = View::Write;
            }
        }
        HitAction::OpenSettingsTab(tab) => {
            ctx.st.settings_tab = tab;
            ctx.st.scroll_settings = 0.0;
            ctx.st.view = View::Settings;
            if tab == SettingsTab::LocalAi && ctx.st.cfg.local_ai_enabled {
                ctx.st.ai.status = crate::integrations::local_llm::LlmServerStatus::Checking;
                ctx.st.ai.worker.send(crate::integrations::local_llm::LlmJob::Probe {
                    url: ctx.st.cfg.local_ai_url.clone(),
                });
            }
        }
        HitAction::CopyActiveNotePath => {
            if let Some(p) = ctx.st.active_note.clone() {
                unsafe {
                    set_clipboard_text(ctx.hwnd, &p.to_string_lossy());
                }
                ctx.st.show_toast("File path copied");
            }
        }
        HitAction::ShowActiveNoteInFolder => {
            if let Some(p) = ctx.st.active_note.clone() {
                let _ = std::process::Command::new("explorer")
                    .arg(format!("/select,{}", p.display()))
                    .spawn();
            }
        }
        HitAction::ToggleColorPicker => {
            ctx.st.mode_menu_open = false;
            ctx.st.color_picker_open = !ctx.st.color_picker_open;
        }
        HitAction::SetEditorMode(m) => {
            flush_pending_flow(ctx);
            ctx.st.flow.active = false;
            ctx.st.flow.clear_runtime();
            ctx.st.editor_mode = m;
            if m == EditorMode::Write {
                ctx.st.cfg.live_preview_edit = false;
                ctx.st.cfg.save();
            }
            ctx.st.editor_toolbar_open = false;
            ctx.st.mode_menu_open = false;
            ctx.st.editor_scroll = 0.0;
            if m == EditorMode::Write {
                ctx.st.input_focus = InputFocus::Editor;
            }
        }
        HitAction::SetLivePreview(on) => {
            flush_pending_flow(ctx);
            ctx.st.flow.active = false;
            ctx.st.flow.clear_runtime();
            ctx.st.editor_mode = EditorMode::Write;
            ctx.st.cfg.live_preview_edit = on;
            ctx.st.cfg.save();
            ctx.st.editor_toolbar_open = false;
            ctx.st.mode_menu_open = false;
            ctx.st.input_focus = InputFocus::Editor;
            ctx.st.caret_blink_at = Instant::now();
        }
        HitAction::ToggleLivePreview => {
            let next = !ctx.st.cfg.live_preview_edit;
            ctx.st.cfg.live_preview_edit = next;
            ctx.st.cfg.save();
        }
        HitAction::JumpEditorToLine(line_idx) => {
            let mut byte_off = 0usize;
            for (idx, seg) in ctx.st.editor_text.split_inclusive('\n').enumerate() {
                if idx == line_idx {
                    break;
                }
                byte_off += seg.len();
            }
            let c_idx = ctx.st.editor_text[..byte_off.min(ctx.st.editor_text.len())].chars().count();
            ctx.st.caret = c_idx;
            ctx.st.sel_anchor = c_idx;
            ctx.st.input_focus = InputFocus::Editor;
            ctx.st.caret_blink_at = Instant::now();
        }
        HitAction::ToggleEditorToolbar => {
            ctx.st.mode_menu_open = false;
            ctx.st.editor_toolbar_open = !ctx.st.editor_toolbar_open;
            if !ctx.st.editor_toolbar_open {
                ctx.st.color_picker_open = false;
            }
        }
        HitAction::ToggleModeMenu => {
            ctx.st.editor_toolbar_open = false;
            ctx.st.color_picker_open = false;
            ctx.st.mode_menu_open = !ctx.st.mode_menu_open;
        }
        HitAction::InsertSymbol(sym) => {
            replace_selection(ctx, sym);
        }
        HitAction::InsertColorSpan(cname) => {
            ctx.st.color_picker_open = false;
            wrap_selection(ctx, &format!("{{color:{cname}}}"), "{/color}");
        }
        HitAction::ToggleTaskCheckbox(line_idx) => {
            if let Some(updated) = crate::core::markdown::toggle_task_line(&ctx.st.editor_text, line_idx) {
                ctx.st.push_undo();
                ctx.st.editor_text = updated;
                ctx.st.editor_dirty = true;
                ctx.st.last_edit_at = Some(Instant::now());
                save_active(ctx, false);
            }
        }
        HitAction::ApplyAutocomplete(idx) => {
            apply_autocomplete_idx(ctx, idx);
        }
        HitAction::ToggleChatMode => {
            if !ctx.st.cfg.flow_enabled {
                return;
            }
            ctx.st.editor_toolbar_open = false;
            if ctx.st.flow.active {
                flush_pending_flow(ctx);
                ctx.st.flow.active = false;
                ctx.st.flow.clear_runtime();
                ctx.st.input_focus = InputFocus::Editor;
            } else {
                ctx.st.flow.active = true;
                ctx.st.flow.scroll_to_end = true;
                ctx.st.input_focus = InputFocus::FlowChat;
                ctx.st.caret_blink_at = Instant::now();
            }
        }
        HitAction::ToggleAiMode => {
            if !ctx.st.cfg.local_ai_enabled {
                return;
            }
            ctx.st.side_tab = SideTab::Ai;
            ctx.st.cfg.show_side_panel = true;
            ctx.st.cfg.save();
            ctx.st.focus_mode = false;
            if !ctx.st.ai.is_online() {
                ctx.st.ai.worker.send(crate::integrations::local_llm::LlmJob::Probe {
                    url: ctx.st.cfg.local_ai_url.clone(),
                });
            }
        }
        HitAction::ToggleLocalAiEnabled => {
            ctx.st.cfg.local_ai_enabled = !ctx.st.cfg.local_ai_enabled;
            ctx.st.cfg.save();
            ctx.st.ai.ollama_found = crate::integrations::local_llm::find_ollama_exe().is_some();
            if ctx.st.cfg.local_ai_enabled {
                ctx.st.ai.status = crate::integrations::local_llm::LlmServerStatus::Checking;
                ctx.st.ai.worker.send(crate::integrations::local_llm::LlmJob::Probe {
                    url: ctx.st.cfg.local_ai_url.clone(),
                });
            } else {
                if let Some(flag) = ctx.st.ai.cancel_flag.take() {
                    flag.store(true, std::sync::atomic::Ordering::Relaxed);
                }
                ctx.st.ai.running = false;
                ctx.st.ai.pulling = false;
                ctx.st.ai.starting_server = false;
                ctx.st.ai.clear_result();
                ctx.st.ai.close_popup();
                if ctx.st.side_tab == SideTab::Ai {
                    ctx.st.side_tab = SideTab::Info;
                }
            }
        }
        HitAction::ToggleLocalAiAutostart => {
            ctx.st.cfg.local_ai_autostart = !ctx.st.cfg.local_ai_autostart;
            ctx.st.cfg.save();
        }
        HitAction::StartOllamaServer => {
            ctx.st.ai.ollama_found = crate::integrations::local_llm::find_ollama_exe().is_some();
            if !ctx.st.ai.ollama_found {
                ctx.st.show_toast("Ollama is not installed on this PC");
                return;
            }
            if ctx.st.ai.starting_server {
                return;
            }
            ctx.st.ai.starting_server = true;
            ctx.st.ai.worker.send(crate::integrations::local_llm::LlmJob::StartServer {
                url: ctx.st.cfg.local_ai_url.clone(),
            });
        }
        HitAction::OpenOllamaDownload => {
            let url = HSTRING::from(crate::integrations::local_llm::OLLAMA_DOWNLOAD_URL);
            unsafe {
                let _ = ShellExecuteW(None, w!("open"), &url, None, None, SW_SHOW);
            }
            ctx.st.show_toast("Opened ollama.com/download");
        }
        HitAction::PullStarterModel => {
            if ctx.st.ai.pulling {
                return;
            }
            let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            ctx.st.ai.pulling = true;
            ctx.st.ai.pull_pct = Some(0.0);
            ctx.st.ai.pull_status = "Starting download…".to_string();
            ctx.st.ai.cancel_flag = Some(cancel.clone());
            ctx.st.ai.worker.send(crate::integrations::local_llm::LlmJob::PullModel {
                url: ctx.st.cfg.local_ai_url.clone(),
                model: crate::integrations::local_llm::DEFAULT_STARTER_MODEL.to_string(),
                cancel,
            });
        }
        HitAction::CopyPullCommand => {
            unsafe {
                set_clipboard_text(ctx.hwnd, "ollama pull qwen3.5:2b");
            }
            ctx.st.show_toast("Copied: ollama pull qwen3.5:2b");
        }
        HitAction::FocusLocalAiUrl => {
            ctx.st.input_focus = InputFocus::LocalAiUrl;
            ctx.st.caret_blink_at = Instant::now();
        }
        HitAction::ProbeLocalAi => {
            ctx.st.ai.status = crate::integrations::local_llm::LlmServerStatus::Checking;
            ctx.st.ai.worker.send(crate::integrations::local_llm::LlmJob::Probe {
                url: ctx.st.cfg.local_ai_url.clone(),
            });
        }
        HitAction::FocusAiPrompt => {
            ctx.st.ai.close_popup();
            ctx.st.input_focus = InputFocus::AiPrompt;
            ctx.st.caret_blink_at = Instant::now();
        }
        HitAction::AiTogglePopup(pop) => {
            if ctx.st.ai.popup == pop {
                ctx.st.ai.close_popup();
            } else {
                ctx.st.ai.popup = pop;
            }
        }
        HitAction::AiClosePopup => {
            ctx.st.ai.close_popup();
        }
        HitAction::AiSetAction(a) => {
            ctx.st.ai.action = a;
            ctx.st.ai.close_popup();
        }
        HitAction::AiSetTargetLang(lang) => {
            ctx.st.ai.target_lang = lang;
            ctx.st.ai.close_popup();
        }
        HitAction::AiSelectModel(m) => {
            ctx.st.cfg.local_ai_model = m;
            ctx.st.cfg.save();
            ctx.st.ai.close_popup();
        }
        HitAction::AiSetThink(lvl) => {
            ctx.st.cfg.local_ai_think = lvl;
            ctx.st.cfg.save();
        }
        HitAction::AiSubmit => {
            if !ctx.st.cfg.local_ai_enabled || !ctx.st.ai.is_online() {
                ctx.st.show_toast("Local AI server not running on 127.0.0.1");
                return;
            }
            if ctx.st.ai.running {
                return;
            }
            if ctx.st.active_note.is_none() {
                ctx.st.show_toast("Open a note first");
                return;
            }
            if ctx.st.cfg.local_ai_model.trim().is_empty() {
                if let Some(first) = ctx.st.ai.models().first().cloned() {
                    ctx.st.cfg.local_ai_model = first;
                    ctx.st.cfg.save();
                } else {
                    ctx.st.show_toast("Pull a local model first");
                    return;
                }
            }
            let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            ctx.st.ai.close_popup();
            ctx.st.ai.clear_result();
            ctx.st.ai.running = true;
            ctx.st.ai.started_at = Some(Instant::now());
            ctx.st.ai.stage_phase = 0.0;
            ctx.st.ai.cancel_flag = Some(cancel.clone());
            ctx.st.ai.last_meta = format!(
                "{} · {} · {}",
                match ctx.st.ai.action {
                    crate::integrations::local_llm::AiAction::Organize => "Organized",
                    crate::integrations::local_llm::AiAction::Summarize => "Summarized",
                    crate::integrations::local_llm::AiAction::Translate => "Translated",
                },
                ctx.st.cfg.local_ai_think.label(),
                ctx.st.cfg.local_ai_model,
            );
            let note_text = ctx.st.editor_text.clone();
            let instruction = ctx.st.ai.prompt.clone();
            ctx.st.ai.worker.send(crate::integrations::local_llm::LlmJob::Generate {
                url: ctx.st.cfg.local_ai_url.clone(),
                model: ctx.st.cfg.local_ai_model.clone(),
                action: ctx.st.ai.action,
                target_lang: ctx.st.ai.target_lang.clone(),
                think: ctx.st.cfg.local_ai_think,
                note_text,
                instruction,
                cancel,
            });
        }
        HitAction::AiStop => {
            if let Some(flag) = ctx.st.ai.cancel_flag.take() {
                flag.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            ctx.st.ai.running = false;
            ctx.st.ai.pulling = false;
            ctx.st.ai.pull_pct = None;
            ctx.st.ai.clear_result();
        }
        HitAction::AiApplyReplace => {
            if !ctx.st.ai.result_text.trim().is_empty() {
                ctx.st.push_undo();
                ctx.st.editor_text = ctx.st.ai.result_text.clone();
                let max_c = ctx.st.editor_text.chars().count();
                ctx.st.caret = max_c;
                ctx.st.sel_anchor = max_c;
                ctx.st.editor_dirty = true;
                ctx.st.last_edit_at = Some(Instant::now());
                ctx.st.ai.clear_result();
                ctx.st.ai.prompt.clear();
                save_active(ctx, false);
                ctx.st.show_toast("Note replaced (Ctrl+Z to undo)");
            }
        }
        HitAction::AiApplyInsert => {
            if !ctx.st.ai.result_text.trim().is_empty() {
                ctx.st.push_undo();
                let base = ctx.st.editor_text.trim_end().to_string();
                ctx.st.editor_text = if base.is_empty() {
                    ctx.st.ai.result_text.clone()
                } else {
                    format!("{base}\n\n{}", ctx.st.ai.result_text)
                };
                let max_c = ctx.st.editor_text.chars().count();
                ctx.st.caret = max_c;
                ctx.st.sel_anchor = max_c;
                ctx.st.editor_dirty = true;
                ctx.st.last_edit_at = Some(Instant::now());
                ctx.st.ai.clear_result();
                ctx.st.ai.prompt.clear();
                save_active(ctx, false);
                ctx.st.show_toast("Inserted below (Ctrl+Z to undo)");
            }
        }
        HitAction::AiCopyResult => {
            if !ctx.st.ai.result_text.is_empty() {
                unsafe {
                    set_clipboard_text(ctx.hwnd, &ctx.st.ai.result_text);
                }
                ctx.st.show_toast("Preview copied");
            }
        }
        HitAction::AiDiscard => {
            ctx.st.ai.clear_result();
        }
        HitAction::AiToggleTrace => {
            ctx.st.ai.show_trace = !ctx.st.ai.show_trace;
        }
        HitAction::FocusFlowInput => {
            ctx.st.input_focus = InputFocus::FlowChat;
            ctx.st.caret_blink_at = Instant::now();
        }
        HitAction::FlowInsertPrefix(prefix) => {
            if ctx.st.flow.draft.is_empty() || ctx.st.flow.draft.ends_with('\n') {
                ctx.st.flow.draft.push_str(prefix);
            } else {
                ctx.st.flow.draft.push('\n');
                ctx.st.flow.draft.push_str(prefix);
            }
            ctx.st.input_focus = InputFocus::FlowChat;
            ctx.st.caret_blink_at = Instant::now();
        }
        HitAction::FlowInsertDate => {
            let stamp = now_stamp();
            if !ctx.st.flow.draft.is_empty() && !ctx.st.flow.draft.ends_with(' ') && !ctx.st.flow.draft.ends_with('\n') {
                ctx.st.flow.draft.push(' ');
            }
            ctx.st.flow.draft.push_str(&stamp);
            ctx.st.input_focus = InputFocus::FlowChat;
            ctx.st.caret_blink_at = Instant::now();
        }
        HitAction::FlowSubmit => {
            submit_flow_draft(ctx);
        }
        HitAction::ToggleFlowEnabled => {
            ctx.st.cfg.flow_enabled = !ctx.st.cfg.flow_enabled;
            if !ctx.st.cfg.flow_enabled {
                flush_pending_flow(ctx);
                ctx.st.flow.active = false;
                ctx.st.flow.clear_runtime();
            }
            ctx.st.cfg.save();
        }
        HitAction::SetFlowStyle(s) => {
            ctx.st.cfg.flow_style = s;
            ctx.st.cfg.save();
        }
        HitAction::SetFlowSpeed(ms) => {
            ctx.st.cfg.flow_speed_ms = ms;
            ctx.st.cfg.save();
        }
        HitAction::SetFlowFade(ms) => {
            ctx.st.cfg.flow_fade_ms = ms;
            ctx.st.cfg.save();
        }
        HitAction::SetSideTab(tab) => ctx.st.side_tab = tab,
        HitAction::FormatBold => wrap_selection(ctx, "**", "**"),
        HitAction::FormatItalic => wrap_selection(ctx, "*", "*"),
        HitAction::FormatHighlight => wrap_selection(ctx, "==", "=="),
        HitAction::FormatCode => wrap_selection(ctx, "`", "`"),
        HitAction::FormatH1 => prefix_current_line(ctx, "# "),
        HitAction::FormatH2 => prefix_current_line(ctx, "## "),
        HitAction::FormatQuote => prefix_current_line(ctx, "> "),
        HitAction::FormatBullet => prefix_current_line(ctx, "- "),
        HitAction::FormatNumbered => prefix_current_line(ctx, "1. "),
        HitAction::FormatCheck => prefix_current_line(ctx, "- [ ] "),
        HitAction::InsertDivider => replace_selection(ctx, "\n---\n"),
        HitAction::InsertTable => {
            replace_selection(ctx, "\n| Column A | Column B |\n| :--- | :--- |\n| Value 1 | Value 2 |\n");
            ctx.st.editor_toolbar_open = false;
        }
        HitAction::InsertCallout => {
            replace_selection(ctx, "\n> [!NOTE] Note\n> \n");
            ctx.st.editor_toolbar_open = false;
        }
        HitAction::InsertCodeBlock => {
            replace_selection(ctx, "\n```rust\n\n```\n");
            ctx.st.editor_toolbar_open = false;
        }
        HitAction::InsertDate => replace_selection(ctx, &now_stamp()),
        HitAction::InsertLink => wrap_selection(ctx, "[[", "]]"),
        HitAction::AttachImage => {
            if let Some(img) = rfd::FileDialog::new()
                .add_filter("Images", &["png", "jpg", "jpeg", "webp", "bmp"])
                .pick_file()
            {
                let ap = ctx.st.active_note.clone();
                match ctx.st.vault.attach_image_for_note(ap.as_deref(), &img, &ctx.st.book_keys) {
                    Ok(name) => {
                        ctx.st.image_cache.clear();
                        let snippet = format!("\n![[{name}]]\n");
                        replace_selection(ctx, &snippet);
                        save_active(ctx, false);
                        ctx.st.show_toast(format!("Tagged {name}"));
                    }
                    Err(e) => ctx.st.show_toast(e),
                }
            }
        }
        HitAction::TagAttachmentAtCaret(name) => {
            let snippet = format!("\n![[{name}]]\n");
            replace_selection(ctx, &snippet);
            save_active(ctx, false);
            ctx.st.show_toast(format!("Tagged {name} here"));
        }
        HitAction::RemoveAttachmentTag(name) => {
            let pat = format!("![[{name}]]");
            if ctx.st.editor_text.contains(&pat) {
                ctx.st.push_undo();
                ctx.st.editor_text = ctx
                    .st
                    .editor_text
                    .lines()
                    .filter(|l| l.trim() != pat)
                    .map(|l| l.replace(&pat, ""))
                    .collect::<Vec<_>>()
                    .join("\n");
                let max_c = ctx.st.editor_text.chars().count();
                ctx.st.caret = ctx.st.caret.min(max_c);
                ctx.st.sel_anchor = ctx.st.caret;
                ctx.st.editor_dirty = true;
                ctx.st.last_edit_at = Some(Instant::now());
                save_active(ctx, false);
                ctx.st.show_toast(format!("Removed tag {name}"));
            }
        }
        HitAction::ScrollToLine(line_idx) => {
            let total = ctx.st.editor_text.lines().count().max(1);
            let ratio = (line_idx as f32 / total.saturating_sub(1).max(1) as f32).clamp(0.0, 1.0);
            ctx.st.editor_scroll = ratio * ctx.st.editor_max_scroll;
        }
        HitAction::ReplaceSpellWord(sc, lc, repl) => replace_char_range(ctx, sc, lc, &repl),
        HitAction::AcceptGhostSuggestion => handle_smart_tab(ctx),
        HitAction::StartTitleEdit => {
            if let Some(entry) = ctx.st.active_note_entry() {
                ctx.st.title_edit_text = entry.title.clone();
                ctx.st.input_focus = InputFocus::TitleEdit;
                ctx.st.caret_blink_at = Instant::now();
            }
        }
        HitAction::SaveNow => {
            ctx.st.editor_toolbar_open = false;
            save_active(ctx, true);
        }

        HitAction::SetBoardMode(m) => {
            ctx.st.board_mode = m;
            ctx.st.canvas_link_from = None;
            ctx.st.canvas_drag_card = None;
        }
        HitAction::CanvasAddCard => {
            let n = ctx.st.canvas.cards.len();
            let x = 28.0 + ((n % 3) as f32) * 224.0;
            let y = 28.0 + ((n / 3) as f32) * 132.0;
            let id = ctx.st.canvas.add_card(x, y, &format!("Card {}", n + 1), "Click title to edit", n % 6);
            let _ = ctx.st.canvas.save_named(&ctx.st.vault.root, &ctx.st.canvas_name);
            ctx.st.show_toast(format!("Added card #{id}"));
        }
        HitAction::CanvasPromptAddNote => open_modal(ctx, ModalKind::AddNoteToCanvas, ""),
        HitAction::CanvasAddNote(p) | HitAction::AddNoteToCanvasAction(p) => {
            let note_title = ctx
                .st
                .vault
                .notes
                .iter()
                .find(|n| n.path == p)
                .map(|n| n.title.clone())
                .unwrap_or_else(|| {
                    p.file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("Note")
                        .to_string()
                });
            let raw = ctx
                .st
                .vault
                .read_note_with_keys(&p, &ctx.st.book_keys)
                .unwrap_or_default();
            let (_, body, _) = crate::core::markdown::parse_frontmatter(&raw);
            let preview: String = body
                .lines()
                .map(|l| l.trim())
                .find(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with("```"))
                .unwrap_or("Linked Markdown note")
                .chars()
                .take(92)
                .collect();
            let path_s = p.to_string_lossy().into_owned();
            if ctx.st.canvas.cards.iter().any(|c| c.note_path.as_deref() == Some(path_s.as_str())) {
                ctx.st.show_toast("Note is already pinned on this canvas");
            } else {
                let n = ctx.st.canvas.cards.len();
                let x = 28.0 + ((n % 3) as f32) * 224.0;
                let y = 28.0 + ((n / 3) as f32) * 132.0;
                ctx.st.canvas.add_note_card(x, y, &note_title, &preview, &path_s, (n + 3) % 6);
                let _ = ctx.st.canvas.save_named(&ctx.st.vault.root, &ctx.st.canvas_name);
                ctx.st.show_toast("Pinned note to Canvas");
            }
            ctx.st.modal = None;
            ctx.st.modal_text.clear();
            ctx.st.focus_mode = false;
            ctx.st.view = View::Board;
            ctx.st.board_mode = BoardMode::Canvas;
        }
        HitAction::CanvasCreateNoteFromCard(id) => {
            let Some((title, body)) = ctx
                .st
                .canvas
                .cards
                .iter()
                .find(|c| c.id == id)
                .map(|c| (c.title.clone(), c.body.clone()))
            else {
                return;
            };
            match ctx.st.vault.create_typed_note(NoteKind::Document, &title, false) {
                Ok(new_p) => {
                    let md = if body.trim().is_empty() {
                        format!("# {title}\n\n")
                    } else {
                        format!("# {title}\n\n{body}\n")
                    };
                    let _ = ctx.st.vault.save_note_with_keys(&new_p, &md, &ctx.st.book_keys);
                    ctx.st.vault.reload_with_keys(&ctx.st.book_keys);
                    if let Some(c) = ctx.st.canvas.card_mut(id) {
                        c.note_path = Some(new_p.to_string_lossy().into_owned());
                    }
                    let _ = ctx.st.canvas.save_named(&ctx.st.vault.root, &ctx.st.canvas_name);
                    ctx.st.sync_dirty = true;
                    ctx.st.show_toast("Created .md note from card");
                }
                Err(e) => ctx.st.show_toast(e),
            }
        }
        HitAction::CanvasOpenCardNote(p) => {
            if p.is_file() {
                open_note(ctx, p);
            } else {
                ctx.st.show_toast("Linked file not found");
            }
        }
        HitAction::CanvasPromptNew => open_modal(ctx, ModalKind::NewCanvas, ""),
        HitAction::CanvasSelectNamed(name) => {
            ctx.st.canvas_name = name.clone();
            ctx.st.canvas = crate::core::canvas::CanvasDoc::load_named(&ctx.st.vault.root, &name);
            ctx.st.canvas_pan = (0.0, 0.0);
            ctx.st.canvas_link_from = None;
            ctx.st.canvas_drag_card = None;
            ctx.st.canvas_resize_card = None;
        }
        HitAction::CanvasStartLink(id) => {
            if ctx.st.canvas_link_from == Some(id) {
                ctx.st.canvas_link_from = None;
            } else {
                ctx.st.canvas_link_from = Some(id);
                ctx.st.show_toast("Click another card to connect");
            }
        }
        HitAction::CanvasEditCard(id) => {
            if let Some(src) = ctx.st.canvas_link_from.take() {
                if ctx.st.canvas.connect(src, id, "") {
                    let _ = ctx.st.canvas.save_named(&ctx.st.vault.root, &ctx.st.canvas_name);
                    ctx.st.show_toast("Arrow connected");
                }
            } else if let Some(c) = ctx.st.canvas.cards.iter().find(|c| c.id == id) {
                let init = if c.body.trim().is_empty() {
                    c.title.clone()
                } else {
                    format!("{} | {}", c.title, c.body)
                };
                open_modal(ctx, ModalKind::EditCanvasCard(id), &init);
            }
        }
        HitAction::CanvasCycleColor(id) => {
            if let Some(c) = ctx.st.canvas.card_mut(id) {
                c.color_idx = (c.color_idx + 1) % 6;
                let _ = ctx.st.canvas.save_named(&ctx.st.vault.root, &ctx.st.canvas_name);
            }
        }
        HitAction::CanvasDeleteCard(id) => {
            if ctx.st.canvas_link_from == Some(id) {
                ctx.st.canvas_link_from = None;
            }
            ctx.st.canvas.delete_card(id);
            let _ = ctx.st.canvas.save_named(&ctx.st.vault.root, &ctx.st.canvas_name);
        }
        HitAction::CanvasClear => {
            ctx.st.canvas_link_from = None;
            ctx.st.canvas.clear();
            let _ = ctx.st.canvas.save_named(&ctx.st.vault.root, &ctx.st.canvas_name);
            ctx.st.show_toast("Canvas cleared");
        }
        HitAction::OpenCanvas => {
            ctx.st.home_folder_menu_open = false;
            ctx.st.focus_mode = false;
            ctx.st.view = View::Board;
            ctx.st.board_mode = BoardMode::Canvas;
        }
        HitAction::ToggleCanvasSnap => {
            ctx.st.canvas_snap = !ctx.st.canvas_snap;
        }
        HitAction::CanvasAdjZoom(delta) => {
            ctx.st.canvas_zoom = (ctx.st.canvas_zoom + delta as f32 * 0.1).clamp(0.65, 1.6);
        }
        HitAction::ToggleGraphFilters => {
            ctx.st.graph_filters_open = !ctx.st.graph_filters_open;
        }
        HitAction::ToggleGraphOrphans => {
            ctx.st.graph_show_orphans = !ctx.st.graph_show_orphans;
        }
        HitAction::ToggleGraphArrows => {
            ctx.st.graph_show_arrows = !ctx.st.graph_show_arrows;
        }
        HitAction::ToggleGraphGroupColor => {
            ctx.st.graph_group_by_kind = !ctx.st.graph_group_by_kind;
        }
        HitAction::GraphAdjNodeSize(delta) => {
            ctx.st.graph_node_scale = (ctx.st.graph_node_scale + delta as f32 * 0.1).clamp(0.7, 1.6);
        }
        HitAction::GraphAdjLinkDist(delta) => {
            ctx.st.graph_link_dist = (ctx.st.graph_link_dist + delta as f32 * 15.0).clamp(75.0, 240.0);
        }
        HitAction::AddGraphGroup => open_modal(ctx, ModalKind::NewGraphGroup, ""),
        HitAction::RemoveGraphGroup(idx) => {
            if idx < ctx.st.cfg.graph_groups.len() {
                ctx.st.cfg.graph_groups.remove(idx);
                ctx.st.cfg.save();
            }
        }
        HitAction::CycleGraphGroupColor(idx) => {
            if let Some(g) = ctx.st.cfg.graph_groups.get_mut(idx) {
                g.color_idx = (g.color_idx + 1) % 6;
                ctx.st.cfg.save();
            }
        }
        HitAction::SetBoardTool(t) => ctx.st.board_tool = t,
        HitAction::SetBoardColor(idx) => ctx.st.board_color_idx = idx % 6,
        HitAction::BoardUndo => {
            if let Some(prev) = ctx.st.board_undo.pop() {
                ctx.st.board_redo.push(ctx.st.board_items.clone());
                ctx.st.board_items = prev;
            }
        }
        HitAction::BoardRedo => {
            if let Some(next) = ctx.st.board_redo.pop() {
                ctx.st.board_undo.push(ctx.st.board_items.clone());
                ctx.st.board_items = next;
            }
        }
        HitAction::ClearBoard => {
            if !ctx.st.board_items.is_empty() {
                ctx.st.push_board_undo();
                ctx.st.board_items.clear();
            }
        }
        HitAction::SetGraphScope(sc) => ctx.st.graph_scope = sc,
        HitAction::PromptLinkNote(from_p) => open_modal(ctx, ModalKind::LinkNoteFromGraph(from_p), ""),

        HitAction::SettingsTab(t) => {
            ctx.st.settings_tab = t;
            ctx.st.scroll_settings = 0.0;
            if t == SettingsTab::SyncBackup && !ctx.st.gh_probe.checked {
                ctx.st.sync_worker.send(SyncJob::ProbeGitHub);
            }
            if t == SettingsTab::LocalAi && ctx.st.cfg.local_ai_enabled {
                ctx.st.ai.status = crate::integrations::local_llm::LlmServerStatus::Checking;
                ctx.st.ai.worker.send(crate::integrations::local_llm::LlmJob::Probe {
                    url: ctx.st.cfg.local_ai_url.clone(),
                });
            }
        }
        HitAction::SetTheme(name) => {
            ctx.st.cfg.theme_name = name.clone();
            ctx.st.theme = get_theme(&name);
            ctx.st.cfg.save();
        }
        HitAction::SetBgStyle(bs) => {
            ctx.st.cfg.bg_style = bs;
            ctx.st.cfg.save();
        }
        HitAction::SetFont(f) => {
            ctx.st.cfg.font_family = f.clone();
            ctx.d2d.set_font_family(&f);
            ctx.st.cfg.save();
        }
        HitAction::AdjFontSize(d) => {
            ctx.st.cfg.editor_font_size = (ctx.st.cfg.editor_font_size + d as f32).clamp(12.0, 24.0);
            ctx.st.cfg.save();
        }
        HitAction::ToggleRounded => {
            ctx.st.cfg.rounded_corners = !ctx.st.cfg.rounded_corners;
            apply_window_attrs(ctx.hwnd, ctx.st.cfg.rounded_corners);
            ctx.st.cfg.save();
        }
        HitAction::AdjScale(d) => {
            ctx.st.cfg.ui_scale = (ctx.st.cfg.ui_scale + d as f32 * 0.05).clamp(0.85, 1.35);
            ctx.st.cfg.save();
        }
        HitAction::ToggleShowBoard => {
            ctx.st.cfg.show_board = !ctx.st.cfg.show_board;
            ctx.st.cfg.save();
        }
        HitAction::ToggleSpellcheck => {
            ctx.st.cfg.spellcheck_enabled = !ctx.st.cfg.spellcheck_enabled;
            ctx.st.cfg.save();
        }
        HitAction::CycleSpellLang => {
            let langs = ctx.st.spell.supported_languages();
            if langs.is_empty() {
                ctx.st.show_toast("No Windows spellcheck packs detected");
            } else {
                let cur = ctx.st.spell.active_language();
                let next_i = langs
                    .iter()
                    .position(|l| l.eq_ignore_ascii_case(cur))
                    .map(|i| (i + 1) % langs.len())
                    .unwrap_or(0);
                let next = langs[next_i].clone();
                ctx.st.spell.set_language(&next);
                ctx.st.cfg.spellcheck_lang = next.clone();
                ctx.st.cfg.save();
                ctx.st.show_toast(format!("Spellcheck: {next}"));
            }
        }
        HitAction::ToggleTemplates => {
            ctx.st.cfg.templates_enabled = !ctx.st.cfg.templates_enabled;
            ctx.st.cfg.save();
        }
        HitAction::ToggleChapterProgress => {
            ctx.st.cfg.show_chapter_progress = !ctx.st.cfg.show_chapter_progress;
            ctx.st.cfg.save();
        }
        HitAction::AdjWordGoal(delta) => {
            let next = (ctx.st.cfg.book_word_goal as i32 + delta).clamp(100, 10_000) as usize;
            ctx.st.cfg.book_word_goal = next;
            ctx.st.cfg.save();
        }
        HitAction::ToggleSmtcEnabled => {
            ctx.st.cfg.smtc_enabled = !ctx.st.cfg.smtc_enabled;
            ctx.st.cfg.save();
        }
        HitAction::ToggleBuddyEnabled => {
            ctx.st.cfg.buddy_enabled = !ctx.st.cfg.buddy_enabled;
            ctx.st.cfg.save();
        }
        HitAction::SetBuddyStyle(bs) => {
            ctx.st.cfg.buddy_style = bs;
            ctx.st.cfg.save();
        }
        HitAction::ToggleWritingBuddyEnabled => {
            ctx.st.cfg.writing_buddy_enabled = !ctx.st.cfg.writing_buddy_enabled;
            ctx.st.cfg.save();
        }
        HitAction::ToggleRpcEnabled => {
            ctx.st.cfg.discord_rpc_enabled = !ctx.st.cfg.discord_rpc_enabled;
            ctx.st.cfg.save();
            if !ctx.st.cfg.discord_rpc_enabled {
                ctx.st.discord.clear();
                ctx.st.last_rpc_key.clear();
            } else {
                sync_discord(ctx);
            }
        }
        HitAction::SetRpcMode(m) => {
            ctx.st.cfg.discord_rpc_mode = m;
            ctx.st.cfg.save();
            sync_discord(ctx);
        }
        HitAction::ToggleRpcAnimated => {
            ctx.st.cfg.discord_rpc_animated = !ctx.st.cfg.discord_rpc_animated;
            ctx.st.cfg.save();
            sync_discord(ctx);
        }
        HitAction::FocusRpcClientId => {
            ctx.st.input_focus = InputFocus::RpcClientId;
            ctx.st.caret_blink_at = Instant::now();
        }
        HitAction::ChangeVaultDir => {
            ctx.st.home_folder_menu_open = false;
            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                if ctx.st.editor_dirty {
                    save_active(ctx, false);
                }
                lock_all_and_zeroize(&mut ctx.st);
                ctx.st.cfg.vault_dir = dir.clone();
                ctx.st.cfg.save();
                ctx.st.home_folder_filter = None;
                ctx.st.vault = Vault::open(dir.clone());
                ctx.st.vault.auto_detect_external = ctx.st.cfg.auto_detect_external_md;
                ctx.st.vault.set_external_folders(&ctx.st.cfg.external_folders, &ctx.st.book_keys);
                ctx.st.canvas_name = crate::core::canvas::DEFAULT_CANVAS_NAME.to_string();
                ctx.st.canvas = crate::core::canvas::CanvasDoc::load(&ctx.st.vault.root);
                ctx.st.canvas_link_from = None;
                ctx.st.canvas_drag_card = None;
                ctx.st.canvas_resize_card = None;
                preload_covers(&ctx.d2d, &mut ctx.st);
                if let Some(first) = ctx.st.vault.notes.first().cloned() {
                    open_note(ctx, first.path);
                }
                ctx.st.show_toast("Vault folder switched");
            }
        }
        HitAction::AddExternalFolder => {
            ctx.st.home_folder_menu_open = false;
            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                if dir == ctx.st.vault.root {
                    ctx.st.show_toast("That folder is already your active vault");
                } else if !ctx.st.cfg.external_folders.iter().any(|p| p == &dir) {
                    ctx.st.cfg.external_folders.push(dir.clone());
                    ctx.st.cfg.save();
                    ctx.st.vault.auto_detect_external = ctx.st.cfg.auto_detect_external_md;
                    ctx.st.vault.set_external_folders(&ctx.st.cfg.external_folders, &ctx.st.book_keys);
                    ctx.st.show_toast("External Markdown folder linked");
                } else {
                    ctx.st.show_toast("Folder already linked");
                }
            }
        }
        HitAction::RemoveExternalFolder(idx) => {
            if idx < ctx.st.cfg.external_folders.len() {
                let removed = ctx.st.cfg.external_folders.remove(idx);
                if ctx.st.home_folder_filter.as_ref() == Some(&removed) {
                    ctx.st.home_folder_filter = None;
                }
                ctx.st.cfg.save();
                ctx.st.vault.set_external_folders(&ctx.st.cfg.external_folders, &ctx.st.book_keys);
                ctx.st.show_toast("Folder unlinked (files kept)");
            }
        }
        HitAction::ToggleAutoDetectExternal => {
            ctx.st.cfg.auto_detect_external_md = !ctx.st.cfg.auto_detect_external_md;
            ctx.st.cfg.save();
            ctx.st.vault.set_auto_detect_external(ctx.st.cfg.auto_detect_external_md, &ctx.st.book_keys);
            if !ctx.st.cfg.auto_detect_external_md {
                if let Some(ref f) = ctx.st.home_folder_filter {
                    if f != &ctx.st.vault.root {
                        ctx.st.home_folder_filter = None;
                    }
                }
            }
        }
        HitAction::ToggleHomeFolderMenu => {
            ctx.st.home_folder_menu_open = !ctx.st.home_folder_menu_open;
        }
        HitAction::SetHomeFolderFilter(filter) => {
            ctx.st.home_folder_filter = filter;
            ctx.st.home_folder_menu_open = false;
        }
        HitAction::OpenVaultFolder => open_folder_in_explorer(&ctx.st.vault.root),
        HitAction::OpenTemplatesFolder => open_folder_in_explorer(&ctx.st.vault.root.join("templates")),
        HitAction::ReloadVault => {
            ctx.st.vault.reload_with_keys(&ctx.st.book_keys);
            preload_covers(&ctx.d2d, &mut ctx.st);
            ctx.st.show_toast("Vault reloaded");
        }
        HitAction::RestoreTrashItem(id) => match ctx.st.vault.restore_trash(&id) {
            Ok(()) => {
                ctx.st.vault.reload_with_keys(&ctx.st.book_keys);
                preload_covers(&ctx.d2d, &mut ctx.st);
                ctx.st.show_toast("Restored from Trash");
            }
            Err(e) => ctx.st.show_toast(e),
        },
        HitAction::EmptyTrash => match ctx.st.vault.empty_trash() {
            Ok(()) => ctx.st.show_toast("Trash emptied"),
            Err(e) => ctx.st.show_toast(e),
        },
        HitAction::AdjAutoLockMinutes(d) => {
            let next = (ctx.st.cfg.auto_lock_minutes as i32 + d).clamp(0, 120) as u32;
            ctx.st.cfg.auto_lock_minutes = next;
            ctx.st.cfg.save();
        }
        HitAction::PickGDriveFolder => {
            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                ctx.st.cfg.gdrive_backup_dir = Some(dir);
                ctx.st.cfg.save();
                ctx.st.show_toast("Backup folder saved");
            }
        }
        HitAction::ClearGDriveFolder => {
            ctx.st.cfg.gdrive_backup_dir = None;
            ctx.st.cfg.save();
        }
        HitAction::BackupGDriveNow(encrypted) => {
            let Some(gdir) = ctx.st.cfg.gdrive_backup_dir.clone() else {
                ctx.st.show_toast("Pick a backup folder first");
                return;
            };
            if ctx.st.editor_dirty {
                save_active(ctx, false);
            }
            if encrypted {
                if let Some(pass) = ctx.st.session_passphrase.clone() {
                    ctx.st.sync_status = SyncStatus::Syncing("Backing up (encrypted)...".into());
                    ctx.st.sync_worker.send(SyncJob::GDriveBackup {
                        source_dir: ctx.st.vault.root.clone(),
                        gdrive_dir: gdir,
                        archive_name: "noteva-vault-backup.noteva".into(),
                        passphrase: Some(pass.to_string()),
                        allow_plain: false,
                    });
                } else {
                    open_modal(ctx, ModalKind::ExportBackup, "");
                }
            } else {
                ctx.st.sync_status = SyncStatus::Syncing("Copying plain vault...".into());
                ctx.st.sync_worker.send(SyncJob::GDriveBackup {
                    source_dir: ctx.st.vault.root.clone(),
                    gdrive_dir: gdir,
                    archive_name: "noteva-vault".into(),
                    passphrase: None,
                    allow_plain: true,
                });
            }
        }
        HitAction::ToggleGitHubSync => {
            ctx.st.cfg.github_sync_enabled = !ctx.st.cfg.github_sync_enabled;
            ctx.st.cfg.save();
            if ctx.st.cfg.github_sync_enabled {
                ctx.st.sync_worker.send(SyncJob::ProbeGitHub);
            }
        }
        HitAction::FocusGitHubRepo => {
            ctx.st.input_focus = InputFocus::GitHubRepo;
            ctx.st.caret_blink_at = Instant::now();
        }
        HitAction::FocusGitHubAccount => {
            ctx.st.input_focus = InputFocus::GitHubAccount;
            ctx.st.caret_blink_at = Instant::now();
        }
        HitAction::ProbeGitHub => {
            ctx.st.sync_status = SyncStatus::Syncing("Checking git/gh CLI...".into());
            ctx.st.sync_worker.send(SyncJob::ProbeGitHub);
        }
        HitAction::SyncGitHubNow => {
            if ctx.st.editor_dirty {
                save_active(ctx, false);
            }
            ctx.st.sync_status = SyncStatus::Syncing("Syncing GitHub...".into());
            ctx.st.sync_worker.send(SyncJob::GitHubSync {
                vault_dir: ctx.st.vault.root.clone(),
                repo: ctx.st.cfg.github_repo.clone(),
                expected_account: ctx.st.cfg.github_account.clone(),
            });
        }
        HitAction::SyncNow => {
            let has_gdrive = ctx.st.cfg.gdrive_backup_dir.is_some();
            let has_gh = ctx.st.cfg.github_sync_enabled && !ctx.st.cfg.github_repo.trim().is_empty();
            if !has_gdrive && !has_gh {
                ctx.st.show_toast("Pick a backup folder or enable GitHub sync first");
                ctx.st.sync_status = SyncStatus::Error("No sync target configured".into());
                return;
            }
            if ctx.st.editor_dirty {
                save_active(ctx, false);
            }
            if let Some(gdir) = ctx.st.cfg.gdrive_backup_dir.clone() {
                ctx.st.sync_status = SyncStatus::Syncing("Syncing backup folder...".into());
                ctx.st.sync_worker.send(SyncJob::GDriveBackup {
                    source_dir: ctx.st.vault.root.clone(),
                    gdrive_dir: gdir,
                    archive_name: "noteva-vault-backup.noteva".into(),
                    passphrase: ctx.st.session_passphrase.as_ref().map(|z| z.to_string()),
                    allow_plain: false,
                });
            }
            if has_gh {
                ctx.st.sync_status = SyncStatus::Syncing("Syncing GitHub...".into());
                ctx.st.sync_worker.send(SyncJob::GitHubSync {
                    vault_dir: ctx.st.vault.root.clone(),
                    repo: ctx.st.cfg.github_repo.clone(),
                    expected_account: ctx.st.cfg.github_account.clone(),
                });
            }
        }
        HitAction::ToggleSyncOnClose => {
            ctx.st.cfg.sync_on_close = !ctx.st.cfg.sync_on_close;
            ctx.st.cfg.save();
        }
        HitAction::PromptSetLock => open_modal(ctx, ModalKind::SetLockPass, ""),
        HitAction::PromptChangeLock => open_modal(ctx, ModalKind::VerifyOldPassForChange, ""),
        HitAction::RemoveLock => {
            if ctx.st.vault.encrypted_book_count() > 0 {
                ctx.st.show_toast("Remove encryption from locked books first");
            } else {
                ctx.st.cfg.vault_lock_hash = None;
                ctx.st.locked = false;
                ctx.st.session_passphrase = None;
                ctx.st.cfg.save();
                ctx.st.show_toast("Password lock removed");
            }
        }
        HitAction::LockNow => {
            if ctx.st.cfg.vault_lock_hash.is_some() {
                lock_all_and_zeroize(&mut ctx.st);
                ctx.st.locked = true;
                ctx.st.lock_input.clear();
                ctx.st.lock_error.clear();
                ctx.st.show_lock_pass = false;
                ctx.st.auth_checking = false;
                ctx.st.auth_rx = None;
                ctx.st.input_focus = InputFocus::LockPass;
            }
        }
        HitAction::PromptExportBackup => open_modal(ctx, ModalKind::ExportBackup, ""),
        HitAction::PickRestoreBackup => {
            if let Some(file) = rfd::FileDialog::new().add_filter("Noteva Backup", &["noteva"]).pick_file() {
                open_modal(ctx, ModalKind::RestoreBackup(file), "");
            }
        }
        HitAction::ModalCancel => {
            ctx.st.modal = None;
            ctx.st.modal_text.clear();
            ctx.st.modal_error.clear();
            ctx.st.show_modal_pass = false;
            ctx.st.input_focus = InputFocus::Editor;
        }
        HitAction::ModalSubmit => submit_modal(ctx),
        HitAction::ToggleShowLockPass => {
            ctx.st.show_lock_pass = !ctx.st.show_lock_pass;
            ctx.st.caret_blink_at = Instant::now();
        }
        HitAction::ToggleShowModalPass => {
            ctx.st.show_modal_pass = !ctx.st.show_modal_pass;
            ctx.st.caret_blink_at = Instant::now();
        }
        HitAction::UnlockSubmit => {
            if ctx.st.auth_checking {
                return;
            }
            let Some(hash) = ctx.st.cfg.vault_lock_hash.clone() else {
                ctx.st.locked = false;
                ctx.st.show_lock_pass = false;
                ctx.st.input_focus = InputFocus::Editor;
                return;
            };
            if ctx.st.lock_input.is_empty() {
                ctx.st.lock_error = "Enter your passphrase".to_string();
                return;
            }
            let pass = Zeroizing::new(ctx.st.lock_input.clone());
            let (tx, rx) = std::sync::mpsc::channel();
            ctx.st.auth_checking = true;
            ctx.st.lock_error.clear();
            ctx.st.auth_rx = Some(rx);
            // Verify Argon2id off the UI thread so wrong/repeated attempts never freeze Win32.
            std::thread::spawn(move || {
                let ok = verify_passphrase(&pass, &hash);
                let _ = tx.send((ok, pass));
            });
        }
    }
    req_redraw(ctx.hwnd);
    sync_discord(ctx);
}


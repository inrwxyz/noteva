use super::*;

pub(crate) fn mouse_xy(lparam: LPARAM, scale: f32) -> (f32, f32) {
    let x = (lparam.0 & 0xFFFF) as i16 as f32 / scale;
    let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32 / scale;
    (x, y)
}

/// Main Win32 window procedure for Noteva.
///
/// # Safety
/// Must be invoked by the OS window dispatch loop with valid `hwnd` and message parameters
/// while `APP_PTR`, if non-null, points to a live, exclusively accessed `AppCtx`.
pub unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_NCCALCSIZE {
        if wparam.0 != 0 {
            if IsZoomed(hwnd).as_bool() {
                let params = &mut *(lparam.0 as *mut NCCALCSIZE_PARAMS);
                let fx = GetSystemMetrics(SM_CXFRAME) + GetSystemMetrics(SM_CXPADDEDBORDER);
                let fy = GetSystemMetrics(SM_CYFRAME) + GetSystemMetrics(SM_CXPADDEDBORDER);
                params.rgrc[0].left += fx;
                params.rgrc[0].right -= fx;
                params.rgrc[0].top += fy;
                params.rgrc[0].bottom -= fy;
            }
            return LRESULT(0);
        }
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    if msg == WM_NCACTIVATE {
        return LRESULT(1);
    }
    if APP_PTR.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let ctx = &mut *APP_PTR;
    let scale = ctx.st.cfg.ui_scale.clamp(0.85, 1.35);

    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            render(ctx);
            let _ = ValidateRect(hwnd, None);
            LRESULT(0)
        }
        WM_SIZE => {
            let w = (lparam.0 & 0xFFFF) as u32;
            let h = ((lparam.0 >> 16) & 0xFFFF) as u32;
            if w > 0 && h > 0 {
                ctx.win_w = w as f32;
                ctx.win_h = h as f32;
                if !IsZoomed(hwnd).as_bool() {
                    ctx.st.cfg.window_w = w as i32;
                    ctx.st.cfg.window_h = h as i32;
                }
                ctx.d2d.resize(w, h);
                req_redraw(hwnd);
            }
            LRESULT(0)
        }
        WM_NCHITTEST => {
            let mut pt = POINT {
                x: (lparam.0 & 0xFFFF) as i16 as i32,
                y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
            };
            let _ = ScreenToClient(hwnd, &mut pt);
            let mut wrc = RECT::default();
            let _ = GetWindowRect(hwnd, &mut wrc);
            let w = (wrc.right - wrc.left) as f32;
            let h = (wrc.bottom - wrc.top) as f32;
            let (x, y) = (pt.x as f32, pt.y as f32);
            if !IsZoomed(hwnd).as_bool() {
                let b = 6.0;
                let left = x < b;
                let right = x >= w - b;
                let top = y < b;
                let bottom = y >= h - b;
                if top && left { return LRESULT(HTTOPLEFT as isize); }
                if top && right { return LRESULT(HTTOPRIGHT as isize); }
                if bottom && left { return LRESULT(HTBOTTOMLEFT as isize); }
                if bottom && right { return LRESULT(HTBOTTOMRIGHT as isize); }
                if left { return LRESULT(HTLEFT as isize); }
                if right { return LRESULT(HTRIGHT as isize); }
                if top { return LRESULT(HTTOP as isize); }
                if bottom { return LRESULT(HTBOTTOM as isize); }
            }
            let (lx, ly) = (x / scale, y / scale);
            let min_drag_x = if ctx.st.locked { 0.0 } else { 236.0 };
            if (0.0..TOP_BAR_H).contains(&ly) && lx >= min_drag_x && lx < ctx.st.top_drag_max_x {
                return LRESULT(HTCAPTION as isize);
            }
            LRESULT(HTCLIENT as isize)
        }
        WM_MOUSEMOVE => {
            let (x, y) = mouse_xy(lparam, scale);
            ctx.st.hover_x = x;
            ctx.st.hover_y = y;
            ctx.st.touch_activity();
            if ctx.st.dragging_editor && ctx.st.editor_mode == EditorMode::Write && ctx.st.view == View::Write {
                ctx.st.caret = hit_test_editor(&mut ctx.d2d, &ctx.st, x, y);
            }
            if let Some((cid, dx, dy)) = ctx.st.canvas_resize_card {
                let zoom = ctx.st.canvas_zoom.clamp(0.65, 1.6);
                let (pan_x, pan_y) = ctx.st.canvas_pan;
                let wx = (x - ctx.st.board_rect.x - pan_x) / zoom;
                let wy = (y - ctx.st.board_rect.y - pan_y) / zoom;
                if let Some(c) = ctx.st.canvas.card_mut(cid) {
                    let mut nw = (wx + dx - c.x).clamp(130.0, 560.0);
                    let mut nh = (wy + dy - c.y).clamp(72.0, 420.0);
                    if ctx.st.canvas_snap {
                        nw = ((nw / 14.0).round() * 14.0).clamp(130.0, 560.0);
                        nh = ((nh / 14.0).round() * 14.0).clamp(72.0, 420.0);
                    }
                    c.w = nw;
                    c.h = nh;
                }
            } else if let Some((cid, gx, gy)) = ctx.st.canvas_drag_card {
                let zoom = ctx.st.canvas_zoom.clamp(0.65, 1.6);
                let (pan_x, pan_y) = ctx.st.canvas_pan;
                let mut wx = ((x - ctx.st.board_rect.x - pan_x) / zoom - gx).max(8.0);
                let mut wy = ((y - ctx.st.board_rect.y - pan_y) / zoom - gy).max(8.0);
                if ctx.st.canvas_snap {
                    wx = ((wx / 28.0).round() * 28.0).max(0.0);
                    wy = ((wy / 28.0).round() * 28.0).max(0.0);
                }
                if let Some(c) = ctx.st.canvas.card_mut(cid) {
                    c.x = wx;
                    c.y = wy;
                }
            } else if let Some((sx, sy, px0, py0)) = ctx.st.canvas_pan_drag {
                ctx.st.canvas_pan = (px0 + (x - sx), py0 + (y - sy));
            }
            if ctx.st.drawing_board && ctx.st.board_rect.contains(x, y) {
                let lx = x - ctx.st.board_rect.x;
                let ly = y - ctx.st.board_rect.y;
                match ctx.st.board_tool {
                    BoardTool::Pen => {
                        if let Some(BoardItem::Stroke { pts, .. }) = ctx.st.board_items.last_mut() {
                            board_view::push_stroke_point(pts, lx, ly);
                        }
                    }
                    BoardTool::Eraser => {
                        if !ctx.st.board_erased_in_drag {
                            let snap = ctx.st.board_items.clone();
                            if board_view::erase_near(&mut ctx.st.board_items, lx, ly, board_view::ERASER_RADIUS) {
                                ctx.st.board_undo.push(snap);
                                if ctx.st.board_undo.len() > 40 {
                                    ctx.st.board_undo.remove(0);
                                }
                                ctx.st.board_redo.clear();
                                ctx.st.board_erased_in_drag = true;
                            }
                        } else {
                            let _ = board_view::erase_near(&mut ctx.st.board_items, lx, ly, board_view::ERASER_RADIUS);
                        }
                    }
                    BoardTool::Line => {
                        if let Some(BoardItem::Line { b, .. }) = ctx.st.board_items.last_mut() {
                            *b = (lx, ly);
                        }
                    }
                    BoardTool::Box => {
                        if let Some(BoardItem::BoxRect { b, .. }) = ctx.st.board_items.last_mut() {
                            *b = (lx, ly);
                        }
                    }
                }
            }
            req_redraw(hwnd);
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let (x, y) = mouse_xy(lparam, scale);
            ctx.st.hover_x = x;
            ctx.st.hover_y = y;
            ctx.st.touch_activity();
            if ctx.st.input_focus == InputFocus::TitleEdit && !ctx.st.title_edit_rect.contains(x, y) {
                commit_title_edit(ctx);
            }
            // Clicking outside an open toolbar strip or mode dropdown dismisses it without clicking through.
            if ctx.st.mode_menu_open
                && !ctx.st.mode_toggle_rect.contains(x, y)
                && !ctx.st.mode_menu_rect.contains(x, y)
            {
                ctx.st.mode_menu_open = false;
                req_redraw(hwnd);
                return LRESULT(0);
            }
            if ctx.st.home_folder_menu_open
                && !ctx.st.home_folder_btn_rect.contains(x, y)
                && !ctx.st.home_folder_menu_rect.contains(x, y)
            {
                ctx.st.home_folder_menu_open = false;
                req_redraw(hwnd);
                return LRESULT(0);
            }
            if ctx.st.ai.popup != crate::ui::ai_composer::AiPopup::None
                && !ctx.st.ai.popup_rect.contains(x, y)
                && !ctx.st.ai.popup_anchor.contains(x, y)
            {
                ctx.st.ai.close_popup();
                req_redraw(hwnd);
                return LRESULT(0);
            }
            if ctx.st.color_picker_open
                && !ctx.st.color_picker_btn_rect.contains(x, y)
                && !ctx.st.color_picker_rect.contains(x, y)
            {
                ctx.st.color_picker_open = false;
                req_redraw(hwnd);
                return LRESULT(0);
            }
            if ctx.st.editor_toolbar_open
                && !ctx.st.toolbar_toggle_rect.contains(x, y)
                && !ctx.st.toolbar_popover_rect.contains(x, y)
            {
                ctx.st.editor_toolbar_open = false;
                ctx.st.color_picker_open = false;
                req_redraw(hwnd);
                return LRESULT(0);
            }
            for (r, act) in ctx.st.hit_zones.clone().into_iter().rev() {
                if r.contains(x, y) {
                    handle_action(ctx, act);
                    return LRESULT(0);
                }
            }
            if ctx.st.ctx_menu.is_some() {
                ctx.st.ctx_menu = None;
                req_redraw(hwnd);
                return LRESULT(0);
            }
            if !ctx.st.locked && ctx.st.modal.is_none() {
                if ctx.st.view == View::Write && !ctx.st.flow.active && ctx.st.editor_mode == EditorMode::Write && ctx.st.editor_rect.contains(x, y) {
                    let pos = hit_test_editor(&mut ctx.d2d, &ctx.st, x, y);
                    ctx.st.caret = pos;
                    ctx.st.sel_anchor = pos;
                    ctx.st.input_focus = InputFocus::Editor;
                    ctx.st.dragging_editor = true;
                    ctx.st.caret_blink_at = Instant::now();
                    SetCapture(hwnd);
                    req_redraw(hwnd);
                } else if ctx.st.view == View::Board && ctx.st.board_mode == BoardMode::Whiteboard && ctx.st.board_rect.contains(x, y) {
                    let lx = x - ctx.st.board_rect.x;
                    let ly = y - ctx.st.board_rect.y;
                    let col = board_view::active_color(&ctx.st.theme, ctx.st.board_color_idx);
                    ctx.st.board_drag_start = (lx, ly);
                    ctx.st.board_erased_in_drag = false;
                    match ctx.st.board_tool {
                        BoardTool::Pen => {
                            ctx.st.push_board_undo();
                            ctx.st.board_items.push(BoardItem::Stroke {
                                color: col,
                                pts: vec![(lx, ly)],
                            });
                        }
                        BoardTool::Eraser => {
                            let snap = ctx.st.board_items.clone();
                            if board_view::erase_near(&mut ctx.st.board_items, lx, ly, board_view::ERASER_RADIUS) {
                                ctx.st.board_undo.push(snap);
                                if ctx.st.board_undo.len() > 40 {
                                    ctx.st.board_undo.remove(0);
                                }
                                ctx.st.board_redo.clear();
                                ctx.st.board_erased_in_drag = true;
                            }
                        }
                        BoardTool::Line => {
                            ctx.st.push_board_undo();
                            ctx.st.board_items.push(BoardItem::Line {
                                color: col,
                                a: (lx, ly),
                                b: (lx, ly),
                            });
                        }
                        BoardTool::Box => {
                            ctx.st.push_board_undo();
                            ctx.st.board_items.push(BoardItem::BoxRect {
                                color: col,
                                a: (lx, ly),
                                b: (lx, ly),
                            });
                        }
                    }
                    ctx.st.drawing_board = true;
                    SetCapture(hwnd);
                    req_redraw(hwnd);
                } else if ctx.st.view == View::Board && ctx.st.board_mode == BoardMode::Canvas && ctx.st.board_rect.contains(x, y) {
                    let zoom = ctx.st.canvas_zoom.clamp(0.65, 1.6);
                    let (pan_x, pan_y) = ctx.st.canvas_pan;
                    let wx = (x - ctx.st.board_rect.x - pan_x) / zoom;
                    let wy = (y - ctx.st.board_rect.y - pan_y) / zoom;
                    let hit_resize = ctx.st.canvas.cards.iter().rev().find(|c| {
                        wx >= c.x + c.w - 16.0
                            && wx <= c.x + c.w + 2.0
                            && wy >= c.y + c.h - 16.0
                            && wy <= c.y + c.h + 2.0
                    }).map(|c| (c.id, (c.x + c.w) - wx, (c.y + c.h) - wy));
                    let hit_card = ctx.st.canvas.cards.iter().rev().find(|c| {
                        wx >= c.x && wx <= c.x + c.w && wy >= c.y && wy <= c.y + c.h
                    }).map(|c| (c.id, wx - c.x, wy - c.y));
                    if let Some((cid, dx, dy)) = hit_resize {
                        ctx.st.canvas_resize_card = Some((cid, dx, dy));
                        SetCapture(hwnd);
                    } else if let Some((cid, ox, oy)) = hit_card {
                        if let Some(src) = ctx.st.canvas_link_from.take() {
                            if ctx.st.canvas.connect(src, cid, "") {
                                let _ = ctx.st.canvas.save_named(&ctx.st.vault.root, &ctx.st.canvas_name);
                                ctx.st.show_toast("Arrow connected");
                            }
                        } else {
                            ctx.st.canvas_drag_card = Some((cid, ox, oy));
                            SetCapture(hwnd);
                        }
                    } else {
                        ctx.st.canvas_link_from = None;
                        ctx.st.canvas_pan_drag = Some((x, y, pan_x, pan_y));
                        SetCapture(hwnd);
                    }
                    req_redraw(hwnd);
                }
            }
            LRESULT(0)
        }
        WM_RBUTTONDOWN => {
            let (x, y) = mouse_xy(lparam, scale);
            ctx.st.hover_x = x;
            ctx.st.hover_y = y;
            ctx.st.touch_activity();
            if !ctx.st.locked && ctx.st.modal.is_none() {
                // Allow right-clicking a Book card or Note row to open its ⋮ context menu directly.
                let hit_menu = ctx.st.hit_zones.clone().into_iter().rev().find_map(|(r, act)| {
                    if !r.contains(x, y) {
                        return None;
                    }
                    match act {
                        HitAction::OpenBook(slug) => Some(ContextMenuKind::Book(slug)),
                        HitAction::OpenNote(p) => Some(ContextMenuKind::Note(p)),
                        _ => None,
                    }
                });
                if let Some(kind) = hit_menu {
                    ctx.st.ctx_menu = Some((x, y, kind));
                    req_redraw(hwnd);
                    return LRESULT(0);
                }
                if ctx.st.attach_preview_rect.contains(x, y) {
                    let tags = extract_image_tags(&ctx.st.editor_text);
                    let ratio = if ctx.st.editor_max_scroll > 1.0 {
                        (ctx.st.editor_scroll / ctx.st.editor_max_scroll).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let idx = active_image_tag_index(&ctx.st.editor_text, ratio).unwrap_or(0);
                    if let Some((_, name)) = tags.get(idx).cloned() {
                        ctx.st.ctx_menu = Some((x, y, ContextMenuKind::Attachment(name)));
                        req_redraw(hwnd);
                        return LRESULT(0);
                    }
                }
                if ctx.st.view == View::Board && ctx.st.board_mode == BoardMode::Canvas && ctx.st.board_rect.contains(x, y) {
                    let zoom = ctx.st.canvas_zoom.clamp(0.65, 1.6);
                    let (pan_x, pan_y) = ctx.st.canvas_pan;
                    let wx = (x - ctx.st.board_rect.x - pan_x) / zoom;
                    let wy = (y - ctx.st.board_rect.y - pan_y) / zoom;
                    let hit_id = ctx.st.canvas.cards.iter().rev().find(|c| {
                        wx >= c.x && wx <= c.x + c.w && wy >= c.y && wy <= c.y + c.h
                    }).map(|c| c.id);
                    let kind = match hit_id {
                        Some(cid) => ContextMenuKind::CanvasCard(cid),
                        None => ContextMenuKind::CanvasEmpty,
                    };
                    ctx.st.ctx_menu = Some((x, y, kind));
                    req_redraw(hwnd);
                    return LRESULT(0);
                }
                if ctx.st.view == View::Write && ctx.st.editor_rect.contains(x, y) {
                    let mut spell_span = None;
                    let mut suggestions = Vec::new();
                    if ctx.st.editor_mode == EditorMode::Write {
                        let pos = hit_test_editor(&mut ctx.d2d, &ctx.st, x, y);
                        ctx.st.caret = pos;
                        ctx.st.sel_anchor = pos;
                        ctx.st.input_focus = InputFocus::Editor;
                        if ctx.st.cfg.spellcheck_enabled {
                            ctx.st.spell.refresh(&ctx.st.editor_text, true);
                            if let Some(err) = ctx.st.spell.error_at_char(pos).cloned() {
                                suggestions = ctx.st.spell.suggestions(&err.word, 5);
                                spell_span = Some((err.start_char, err.len_char, err.word));
                            }
                        }
                    }
                    ctx.st.ctx_menu = Some((x, y, ContextMenuKind::Editor { spell_span, suggestions }));
                    req_redraw(hwnd);
                } else {
                    ctx.st.ctx_menu = None;
                    req_redraw(hwnd);
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            if ctx.st.canvas_drag_card.is_some() || ctx.st.canvas_resize_card.is_some() {
                ctx.st.canvas_drag_card = None;
                ctx.st.canvas_resize_card = None;
                let _ = ctx.st.canvas.save_named(&ctx.st.vault.root, &ctx.st.canvas_name);
                let _ = ReleaseCapture();
            }
            if ctx.st.canvas_pan_drag.is_some() {
                ctx.st.canvas_pan_drag = None;
                let _ = ReleaseCapture();
            }
            if ctx.st.dragging_editor || ctx.st.drawing_board {
                ctx.st.dragging_editor = false;
                ctx.st.drawing_board = false;
                ctx.st.board_erased_in_drag = false;
                let _ = ReleaseCapture();
            }
            LRESULT(0)
        }
        WM_DROPFILES => {
            let hdrop = HDROP(wparam.0 as *mut _);
            let mut pt = POINT::default();
            let _ = DragQueryPoint(hdrop, &mut pt);
            let count = DragQueryFileW(hdrop, u32::MAX, None);
            let mut paths = Vec::with_capacity(count as usize);
            for i in 0..count {
                let len = DragQueryFileW(hdrop, i, None);
                if len > 0 {
                    let mut buf = vec![0u16; len as usize + 1];
                    let got = DragQueryFileW(hdrop, i, Some(&mut buf));
                    if got > 0 {
                        let s = String::from_utf16_lossy(&buf[..got as usize]);
                        paths.push(PathBuf::from(s));
                    }
                }
            }
            DragFinish(hdrop);
            ctx.st.touch_activity();
            handle_dropped_files(ctx, paths, pt.x as f32 / scale, pt.y as f32 / scale);
            req_redraw(hwnd);
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) as i16) as f32 / 120.0;
            let step = delta * 44.0;
            ctx.st.touch_activity();
            match ctx.st.view {
                View::Write | View::Home if ctx.st.side_panel_rect.contains(ctx.st.hover_x, ctx.st.hover_y) => {
                    ctx.st.scroll_side = (ctx.st.scroll_side - step).clamp(0.0, ctx.st.side_max_scroll);
                }
                View::Write if ctx.st.cfg.local_ai_enabled && ctx.st.ai.result_open && !ctx.st.ai.running => {
                    ctx.st.ai.result_scroll = (ctx.st.ai.result_scroll - step).clamp(0.0, ctx.st.ai.result_max_scroll);
                }
                View::Write => ctx.st.editor_scroll = (ctx.st.editor_scroll - step).clamp(0.0, ctx.st.editor_max_scroll),
                View::Settings => ctx.st.scroll_settings = (ctx.st.scroll_settings - step).clamp(0.0, ctx.st.settings_max_scroll),
                View::Books | View::Journal => ctx.st.scroll_list = (ctx.st.scroll_list - step).max(0.0),
                _ => {}
            }
            req_redraw(hwnd);
            LRESULT(0)
        }
        WM_IME_STARTCOMPOSITION => {
            ctx.st.ime_composing.clear();
            LRESULT(0)
        }
        WM_IME_COMPOSITION => {
            let flags = lparam.0 as u32;
            if (flags & GCS_RESULTSTR.0) != 0 {
                if let Some(committed) = ime_read_string(hwnd, GCS_RESULTSTR) {
                    ctx.st.ime_composing.clear();
                    if ctx.st.locked {
                        if !ctx.st.auth_checking {
                            ctx.st.lock_input.push_str(&committed);
                            ctx.st.lock_error.clear();
                        }
                    } else if ctx.st.modal.is_some() {
                        ctx.st.modal_text.push_str(&committed);
                        ctx.st.modal_error.clear();
                    } else if ctx.st.input_focus == InputFocus::TitleEdit {
                        ctx.st.title_edit_text.push_str(&committed.replace(['\r', '\n'], ""));
                    } else if ctx.st.view == View::Write && ctx.st.flow.active && ctx.st.input_focus == InputFocus::FlowChat {
                        ctx.st.flow.draft.push_str(&committed);
                    } else if ctx.st.view == View::Write && ctx.st.cfg.local_ai_enabled && ctx.st.side_tab == SideTab::Ai && ctx.st.input_focus == InputFocus::AiPrompt {
                        ctx.st.ai.prompt.push_str(&committed.replace(['\r', '\n'], ""));
                    } else if ctx.st.input_focus == InputFocus::LocalAiUrl {
                        ctx.st.cfg.local_ai_url.push_str(&committed.replace(['\r', '\n'], ""));
                        ctx.st.cfg.save();
                    } else if ctx.st.view == View::Write && ctx.st.editor_mode == EditorMode::Write && ctx.st.input_focus == InputFocus::Editor {
                        replace_selection(ctx, &committed);
                    }
                }
                req_redraw(hwnd);
                return LRESULT(0);
            }
            if (flags & GCS_COMPSTR.0) != 0 {
                ctx.st.ime_composing = ime_read_string(hwnd, GCS_COMPSTR).unwrap_or_default();
                req_redraw(hwnd);
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_IME_ENDCOMPOSITION => {
            ctx.st.ime_composing.clear();
            req_redraw(hwnd);
            LRESULT(0)
        }
        WM_CHAR => {
            let ch_val = wparam.0 as u16;
            if let Some(ch) = char::from_u32(ch_val as u32) {
                let ctrl = (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
                if ctrl || ch == '\r' || ch == '\x08' || ch == '\x1b' || ch == '\t' {
                    return LRESULT(0);
                }
                ctx.st.touch_activity();
                if ctx.st.locked {
                    if !ctx.st.auth_checking {
                        ctx.st.lock_input.push(ch);
                        ctx.st.lock_error.clear();
                    }
                } else if ctx.st.modal.is_some() {
                    ctx.st.modal_text.push(ch);
                    ctx.st.modal_error.clear();
                } else if ctx.st.input_focus == InputFocus::TitleEdit {
                    if ctx.st.title_edit_text.chars().count() < 120 {
                        ctx.st.title_edit_text.push(ch);
                    }
                } else if ctx.st.input_focus == InputFocus::RpcClientId {
                    if ch.is_ascii_digit() && ctx.st.cfg.discord_client_id.len() < 32 {
                        ctx.st.cfg.discord_client_id.push(ch);
                        ctx.st.cfg.save();
                        sync_discord(ctx);
                    }
                } else if ctx.st.input_focus == InputFocus::GitHubRepo {
                    if ctx.st.cfg.github_repo.len() < 120 {
                        ctx.st.cfg.github_repo.push(ch);
                        ctx.st.cfg.save();
                    }
                } else if ctx.st.input_focus == InputFocus::GitHubAccount {
                    if ctx.st.cfg.github_account.len() < 64 {
                        ctx.st.cfg.github_account.push(ch);
                        ctx.st.cfg.save();
                    }
                } else if ctx.st.view == View::Write && ctx.st.flow.active && ctx.st.input_focus == InputFocus::FlowChat {
                    ctx.st.flow.draft.push(ch);
                } else if ctx.st.view == View::Write && ctx.st.cfg.local_ai_enabled && ctx.st.side_tab == SideTab::Ai && ctx.st.input_focus == InputFocus::AiPrompt {
                    ctx.st.ai.prompt.push(ch);
                } else if ctx.st.input_focus == InputFocus::LocalAiUrl {
                    if ctx.st.cfg.local_ai_url.len() < 120 {
                        ctx.st.cfg.local_ai_url.push(ch);
                        ctx.st.cfg.save();
                    }
                } else if ctx.st.view == View::Write && ctx.st.editor_mode == EditorMode::Write && ctx.st.input_focus == InputFocus::Editor {
                    replace_selection(ctx, &ch.to_string());
                }
                ctx.st.caret_blink_at = Instant::now();
                req_redraw(hwnd);
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let vk = wparam.0 as u16;
            let ctrl = (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
            let shift = (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;
            ctx.st.touch_activity();

            if vk == VK_F11.0 && !ctx.st.locked {
                handle_action(ctx, HitAction::ToggleFocus);
                return LRESULT(0);
            }
            if vk == VK_ESCAPE.0 {
                if ctx.st.ctx_menu.is_some() {
                    ctx.st.ctx_menu = None;
                } else if ctx.st.mode_menu_open {
                    ctx.st.mode_menu_open = false;
                } else if ctx.st.home_folder_menu_open {
                    ctx.st.home_folder_menu_open = false;
                } else if ctx.st.canvas_link_from.is_some() {
                    ctx.st.canvas_link_from = None;
                } else if ctx.st.ai.popup != crate::ui::ai_composer::AiPopup::None {
                    ctx.st.ai.close_popup();
                } else if ctx.st.color_picker_open {
                    ctx.st.color_picker_open = false;
                } else if ctx.st.editor_toolbar_open {
                    ctx.st.editor_toolbar_open = false;
                } else if ctx.st.modal.is_some() {
                    handle_action(ctx, HitAction::ModalCancel);
                } else if ctx.st.select_mode {
                    ctx.st.select_mode = false;
                    ctx.st.selected_docs.clear();
                } else if ctx.st.input_focus == InputFocus::TitleEdit {
                    ctx.st.input_focus = InputFocus::Editor;
                } else if ctx.st.focus_mode {
                    ctx.st.focus_mode = false;
                } else if ctx.st.view == View::Settings {
                    ctx.st.view = ctx.st.prev_view;
                }
                req_redraw(hwnd);
                return LRESULT(0);
            }
            if ctrl && !ctx.st.locked && ctx.st.modal.is_none() {
                if vk == VK_P.0 || vk == VK_O.0 {
                    open_modal(ctx, ModalKind::QuickOpen, "");
                    req_redraw(hwnd);
                    return LRESULT(0);
                }
                if vk == VK_N.0 {
                    open_modal(ctx, ModalKind::NewDocument, "");
                    req_redraw(hwnd);
                    return LRESULT(0);
                }
                if vk == VK_E.0 && ctx.st.view == View::Write {
                    let next = if ctx.st.editor_mode == EditorMode::Read {
                        EditorMode::Write
                    } else {
                        EditorMode::Read
                    };
                    handle_action(ctx, HitAction::SetEditorMode(next));
                    return LRESULT(0);
                }
                if vk == VK_C.0 && shift && ctx.st.view == View::Write && ctx.st.cfg.flow_enabled {
                    handle_action(ctx, HitAction::ToggleChatMode);
                    return LRESULT(0);
                }
            }

            if ctx.st.locked {
                if !ctx.st.auth_checking {
                    if vk == VK_BACK.0 {
                        ctx.st.lock_input.pop();
                        ctx.st.lock_error.clear();
                    } else if vk == VK_RETURN.0 {
                        handle_action(ctx, HitAction::UnlockSubmit);
                    } else if ctrl && vk == VK_V.0 {
                        if let Some(s) = get_clipboard_text(hwnd) {
                            ctx.st.lock_input.push_str(&s.replace(['\r', '\n'], ""));
                            ctx.st.lock_error.clear();
                        }
                    }
                }
                req_redraw(hwnd);
                return LRESULT(0);
            }
            if ctx.st.modal.is_some() {
                if vk == VK_BACK.0 {
                    ctx.st.modal_text.pop();
                    ctx.st.modal_error.clear();
                } else if vk == VK_RETURN.0 {
                    submit_modal(ctx);
                } else if ctrl && vk == VK_V.0 {
                    if let Some(s) = get_clipboard_text(hwnd) {
                        ctx.st.modal_text.push_str(&s.replace(['\r', '\n'], ""));
                        ctx.st.modal_error.clear();
                    }
                }
                req_redraw(hwnd);
                return LRESULT(0);
            }
            if ctx.st.input_focus == InputFocus::TitleEdit {
                if vk == VK_BACK.0 {
                    ctx.st.title_edit_text.pop();
                } else if vk == VK_RETURN.0 {
                    commit_title_edit(ctx);
                } else if vk == VK_ESCAPE.0 {
                    ctx.st.input_focus = InputFocus::Editor;
                } else if ctrl && vk == VK_V.0 {
                    if let Some(s) = get_clipboard_text(hwnd) {
                        let clean: String = s.replace(['\r', '\n'], "").chars().take(120).collect();
                        ctx.st.title_edit_text.push_str(&clean);
                    }
                }
                req_redraw(hwnd);
                return LRESULT(0);
            }
            if matches!(ctx.st.input_focus, InputFocus::RpcClientId | InputFocus::GitHubRepo | InputFocus::GitHubAccount | InputFocus::LocalAiUrl) {
                let target_focus = ctx.st.input_focus;
                if vk == VK_BACK.0 {
                    match target_focus {
                        InputFocus::RpcClientId => { ctx.st.cfg.discord_client_id.pop(); sync_discord(ctx); }
                        InputFocus::GitHubRepo => { ctx.st.cfg.github_repo.pop(); }
                        InputFocus::GitHubAccount => { ctx.st.cfg.github_account.pop(); }
                        InputFocus::LocalAiUrl => { ctx.st.cfg.local_ai_url.pop(); }
                        _ => {}
                    }
                    ctx.st.cfg.save();
                } else if vk == VK_RETURN.0 {
                    ctx.st.input_focus = InputFocus::None;
                    ctx.st.cfg.save();
                    if target_focus == InputFocus::LocalAiUrl {
                        handle_action(ctx, HitAction::ProbeLocalAi);
                    } else {
                        sync_discord(ctx);
                        ctx.st.show_toast("Saved");
                    }
                } else if ctrl && vk == VK_V.0 {
                    if let Some(s) = get_clipboard_text(hwnd) {
                        let clean = s.trim().to_string();
                        match target_focus {
                            InputFocus::RpcClientId => {
                                let d: String = clean.chars().filter(|c| c.is_ascii_digit()).take(32).collect();
                                if !d.is_empty() { ctx.st.cfg.discord_client_id = d; sync_discord(ctx); }
                            }
                            InputFocus::GitHubRepo => ctx.st.cfg.github_repo = clean.chars().take(120).collect(),
                            InputFocus::GitHubAccount => ctx.st.cfg.github_account = clean.chars().take(64).collect(),
                            InputFocus::LocalAiUrl => ctx.st.cfg.local_ai_url = clean.chars().take(120).collect(),
                            _ => {}
                        }
                        ctx.st.cfg.save();
                    }
                }
                req_redraw(hwnd);
                return LRESULT(0);
            }
            if ctx.st.view == View::Write && ctx.st.cfg.local_ai_enabled && ctx.st.side_tab == SideTab::Ai && ctx.st.input_focus == InputFocus::AiPrompt {
                if vk == VK_BACK.0 {
                    ctx.st.ai.prompt.pop();
                } else if vk == VK_RETURN.0 {
                    if ctx.st.ai.running {
                        handle_action(ctx, HitAction::AiStop);
                    } else {
                        handle_action(ctx, HitAction::AiSubmit);
                    }
                } else if ctrl && vk == VK_V.0 {
                    if let Some(s) = get_clipboard_text(hwnd) {
                        ctx.st.ai.prompt.push_str(&s.replace(['\r', '\n'], " "));
                    }
                }
                req_redraw(hwnd);
                return LRESULT(0);
            }
            if ctx.st.view == View::Write && ctx.st.flow.active && ctx.st.input_focus == InputFocus::FlowChat {
                if vk == VK_BACK.0 {
                    ctx.st.flow.draft.pop();
                } else if vk == VK_RETURN.0 {
                    if shift {
                        ctx.st.flow.draft.push('\n');
                    } else {
                        submit_flow_draft(ctx);
                    }
                } else if ctrl && vk == VK_V.0 {
                    if let Some(s) = get_clipboard_text(hwnd) {
                        ctx.st.flow.draft.push_str(&s.replace("\r\n", "\n").replace('\r', "\n"));
                    }
                }
                ctx.st.caret_blink_at = Instant::now();
                req_redraw(hwnd);
                return LRESULT(0);
            }
            if ctx.st.view != View::Write || ctx.st.editor_mode != EditorMode::Write || ctx.st.input_focus != InputFocus::Editor {
                return LRESULT(0);
            }

            let len = ctx.st.editor_text.chars().count();
            if ctrl {
                match vk {
                    x if x == VK_S.0 => save_active(ctx, true),
                    x if x == VK_B.0 => wrap_selection(ctx, "**", "**"),
                    x if x == VK_I.0 => wrap_selection(ctx, "*", "*"),
                    x if x == VK_H.0 => wrap_selection(ctx, "==", "=="),
                    x if x == VK_K.0 => wrap_selection(ctx, "[[", "]]"),
                    x if x == VK_OEM_2.0 => replace_selection(ctx, "/"),
                    x if x == VK_A.0 => {
                        ctx.st.sel_anchor = 0;
                        ctx.st.caret = len;
                    }
                    x if x == VK_C.0 => {
                        let (a, b) = if ctx.st.caret < ctx.st.sel_anchor { (ctx.st.caret, ctx.st.sel_anchor) } else { (ctx.st.sel_anchor, ctx.st.caret) };
                        if a != b {
                            let s = ctx.st.editor_text[char_to_byte(&ctx.st.editor_text, a)..char_to_byte(&ctx.st.editor_text, b)].to_string();
                            set_clipboard_text(hwnd, &s);
                        }
                    }
                    x if x == VK_X.0 => {
                        let (a, b) = if ctx.st.caret < ctx.st.sel_anchor { (ctx.st.caret, ctx.st.sel_anchor) } else { (ctx.st.sel_anchor, ctx.st.caret) };
                        if a != b {
                            let s = ctx.st.editor_text[char_to_byte(&ctx.st.editor_text, a)..char_to_byte(&ctx.st.editor_text, b)].to_string();
                            set_clipboard_text(hwnd, &s);
                            replace_selection(ctx, "");
                        }
                    }
                    x if x == VK_V.0 => {
                        if let Some(s) = get_clipboard_text(hwnd) {
                            replace_selection(ctx, &s.replace("\r\n", "\n").replace('\r', "\n"));
                        }
                    }
                    x if x == VK_Z.0 => {
                        if let Some((prev_txt, prev_caret)) = ctx.st.undo_stack.pop() {
                            ctx.st.redo_stack.push((ctx.st.editor_text.clone(), ctx.st.caret));
                            ctx.st.editor_text = prev_txt;
                            ctx.st.caret = prev_caret.min(ctx.st.editor_text.chars().count());
                            ctx.st.sel_anchor = ctx.st.caret;
                            ctx.st.editor_dirty = true;
                            ctx.st.last_edit_at = Some(Instant::now());
                        }
                    }
                    x if x == VK_Y.0 => {
                        if let Some((next_txt, next_caret)) = ctx.st.redo_stack.pop() {
                            ctx.st.undo_stack.push((ctx.st.editor_text.clone(), ctx.st.caret));
                            ctx.st.editor_text = next_txt;
                            ctx.st.caret = next_caret.min(ctx.st.editor_text.chars().count());
                            ctx.st.sel_anchor = ctx.st.caret;
                            ctx.st.editor_dirty = true;
                            ctx.st.last_edit_at = Some(Instant::now());
                        }
                    }
                    _ => {}
                }
                req_redraw(hwnd);
                return LRESULT(0);
            }

            if let Some((_trig, items)) = crate::ui::editor::current_autocomplete(&ctx.st) {
                if vk == VK_UP.0 {
                    ctx.st.popup_selected = if ctx.st.popup_selected == 0 {
                        items.len().saturating_sub(1)
                    } else {
                        ctx.st.popup_selected - 1
                    };
                    req_redraw(hwnd);
                    return LRESULT(0);
                }
                if vk == VK_DOWN.0 {
                    ctx.st.popup_selected = (ctx.st.popup_selected + 1) % items.len().max(1);
                    req_redraw(hwnd);
                    return LRESULT(0);
                }
                if (vk == VK_RETURN.0 || vk == VK_TAB.0) && apply_autocomplete_idx(ctx, ctx.st.popup_selected) {
                    req_redraw(hwnd);
                    return LRESULT(0);
                }
            }

            match vk {
                x if x == VK_BACK.0 => {
                    if ctx.st.caret != ctx.st.sel_anchor {
                        replace_selection(ctx, "");
                    } else if ctx.st.caret > 0 {
                        ctx.st.push_undo();
                        let b1 = char_to_byte(&ctx.st.editor_text, ctx.st.caret - 1);
                        let b2 = char_to_byte(&ctx.st.editor_text, ctx.st.caret);
                        ctx.st.editor_text.replace_range(b1..b2, "");
                        ctx.st.caret -= 1;
                        ctx.st.sel_anchor = ctx.st.caret;
                        ctx.st.editor_dirty = true;
                        ctx.st.last_edit_at = Some(Instant::now());
                    }
                }
                x if x == VK_DELETE.0 => {
                    if ctx.st.caret != ctx.st.sel_anchor {
                        replace_selection(ctx, "");
                    } else if ctx.st.caret < len {
                        ctx.st.push_undo();
                        let b1 = char_to_byte(&ctx.st.editor_text, ctx.st.caret);
                        let b2 = char_to_byte(&ctx.st.editor_text, ctx.st.caret + 1);
                        ctx.st.editor_text.replace_range(b1..b2, "");
                        ctx.st.editor_dirty = true;
                        ctx.st.last_edit_at = Some(Instant::now());
                    }
                }
                x if x == VK_RETURN.0 => handle_smart_enter(ctx),
                x if x == VK_TAB.0 => handle_smart_tab(ctx),
                x if x == VK_LEFT.0 => {
                    ctx.st.caret = ctx.st.caret.saturating_sub(1);
                    if !shift { ctx.st.sel_anchor = ctx.st.caret; }
                }
                x if x == VK_RIGHT.0 => {
                    ctx.st.caret = (ctx.st.caret + 1).min(len);
                    if !shift { ctx.st.sel_anchor = ctx.st.caret; }
                }
                x if x == VK_HOME.0 => {
                    let bpos = char_to_byte(&ctx.st.editor_text, ctx.st.caret);
                    let ls = ctx.st.editor_text[..bpos].rfind('\n').map(|i| i + 1).unwrap_or(0);
                    ctx.st.caret = ctx.st.editor_text[..ls].chars().count();
                    if !shift { ctx.st.sel_anchor = ctx.st.caret; }
                }
                x if x == VK_END.0 => {
                    let bpos = char_to_byte(&ctx.st.editor_text, ctx.st.caret);
                    let le = ctx.st.editor_text[bpos..].find('\n').map(|i| bpos + i).unwrap_or(ctx.st.editor_text.len());
                    ctx.st.caret = ctx.st.editor_text[..le].chars().count();
                    if !shift { ctx.st.sel_anchor = ctx.st.caret; }
                }
                x if x == VK_UP.0 || x == VK_DOWN.0 => {
                    let step = if x == VK_UP.0 { -1 } else { 1 };
                    let bpos = char_to_byte(&ctx.st.editor_text, ctx.st.caret);
                    let line_start = ctx.st.editor_text[..bpos].rfind('\n').map(|i| i + 1).unwrap_or(0);
                    let col = ctx.st.editor_text[line_start..bpos].chars().count();
                    if step < 0 && line_start > 0 {
                        let prev_end = line_start - 1;
                        let prev_start = ctx.st.editor_text[..prev_end].rfind('\n').map(|i| i + 1).unwrap_or(0);
                        let prev_len = ctx.st.editor_text[prev_start..prev_end].chars().count();
                        ctx.st.caret = ctx.st.editor_text[..prev_start].chars().count() + col.min(prev_len);
                    } else if step > 0 {
                        if let Some(rel) = ctx.st.editor_text[bpos..].find('\n') {
                            let next_start = bpos + rel + 1;
                            let next_end = ctx.st.editor_text[next_start..].find('\n').map(|i| next_start + i).unwrap_or(ctx.st.editor_text.len());
                            let next_len = ctx.st.editor_text[next_start..next_end].chars().count();
                            ctx.st.caret = ctx.st.editor_text[..next_start].chars().count() + col.min(next_len);
                        }
                    }
                    if !shift { ctx.st.sel_anchor = ctx.st.caret; }
                }
                _ => {}
            }
            ctx.st.caret_blink_at = Instant::now();
            req_redraw(hwnd);
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == FLOW_TIMER_ID {
                let speed = ctx.st.cfg.flow_speed_ms.max(300);
                let fade = ctx.st.cfg.flow_fade_ms.max(1200);
                if ctx.st.flow.pending_entry.is_some() && !ctx.st.flow.is_thinking(speed) {
                    flush_pending_flow(ctx);
                }
                if !ctx.st.flow.is_animating(speed, fade) {
                    ctx.st.flow.thinking_started = None;
                    ctx.st.flow.quote_started = None;
                    ctx.st.flow.quote_text = "";
                    let _ = windows::Win32::UI::WindowsAndMessaging::KillTimer(hwnd, FLOW_TIMER_ID);
                }
                req_redraw(hwnd);
                return LRESULT(0);
            }
            let mut dirty = false;
            // Poll off-thread password unlock result so Argon2 never blocks the UI thread.
            if let Some(rx) = ctx.st.auth_rx.take() {
                match rx.try_recv() {
                    Ok((true, pass)) => {
                        ctx.st.auth_checking = false;
                        ctx.st.locked = false;
                        ctx.st.show_lock_pass = false;
                        ctx.st.session_passphrase = Some(pass);
                        ctx.st.lock_input.clear();
                        ctx.st.lock_error.clear();
                        ctx.st.input_focus = InputFocus::Editor;
                        ctx.st.touch_activity();
                        if let Some(ap) = ctx.st.active_note.clone() {
                            open_note(ctx, ap);
                        }
                        sync_discord(ctx);
                        dirty = true;
                    }
                    Ok((false, _)) => {
                        ctx.st.auth_checking = false;
                        ctx.st.lock_error = "Incorrect passphrase — click eye icon to check".to_string();
                        dirty = true;
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => {
                        ctx.st.auth_rx = Some(rx);
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        ctx.st.auth_checking = false;
                        ctx.st.lock_error = "Verification error — try again".to_string();
                        dirty = true;
                    }
                }
            }
            while let Ok(snap) = ctx.st.smtc.state_rx.try_recv() {
                ctx.st.media = snap;
                sync_discord(ctx);
                dirty = true;
            }
            while let Ok(ev) = ctx.st.sync_worker.rx.try_recv() {
                match ev {
                    SyncEvent::ProbeResult(probe) => {
                        ctx.st.gh_probe = probe;
                        ctx.st.sync_status = SyncStatus::Idle;
                    }
                    SyncEvent::Done(Ok(msg)) => {
                        ctx.st.sync_dirty = false;
                        ctx.st.sync_status = SyncStatus::Synced(msg.clone());
                        ctx.st.show_toast(msg);
                    }
                    SyncEvent::Done(Err(e)) => {
                        ctx.st.sync_status = SyncStatus::Error(e.clone());
                        ctx.st.show_toast(format!("Sync error: {e}"));
                    }
                }
                dirty = true;
            }
            if !ctx.st.ai.auto_probed && ctx.st.cfg.local_ai_enabled && !ctx.st.locked {
                ctx.st.ai.auto_probed = true;
                ctx.st.ai.status = crate::integrations::local_llm::LlmServerStatus::Checking;
                ctx.st.ai.worker.send(crate::integrations::local_llm::LlmJob::Probe {
                    url: ctx.st.cfg.local_ai_url.clone(),
                });
            }
            for ev in ctx.st.ai.worker.drain() {
                use crate::integrations::local_llm::{LlmEvent, LlmServerStatus};
                match ev {
                    LlmEvent::Status(status) => {
                        ctx.st.ai.starting_server = false;
                        ctx.st.ai.installing_ollama = false;
                        ctx.st.ai.ollama_found = crate::integrations::local_llm::find_ollama_exe().is_some();
                        if let LlmServerStatus::Online(ref mods) = status {
                            if !mods.is_empty() && !mods.iter().any(|m| m == &ctx.st.cfg.local_ai_model) {
                                ctx.st.cfg.local_ai_model = mods[0].clone();
                                ctx.st.cfg.save();
                            }
                        } else if matches!(status, LlmServerStatus::Offline)
                            && ctx.st.cfg.local_ai_autostart
                            && ctx.st.ai.ollama_found
                            && !ctx.st.ai.auto_started
                        {
                            ctx.st.ai.auto_started = true;
                            ctx.st.ai.starting_server = true;
                            ctx.st.ai.worker.send(crate::integrations::local_llm::LlmJob::StartServer {
                                url: ctx.st.cfg.local_ai_url.clone(),
                            });
                        }
                        ctx.st.ai.status = status;
                    }
                    LlmEvent::StartingServer => {
                        ctx.st.ai.starting_server = true;
                    }
                    LlmEvent::InstallingOllama => {
                        ctx.st.ai.installing_ollama = true;
                    }
                    LlmEvent::PullProgress { status, pct } => {
                        ctx.st.ai.pulling = true;
                        ctx.st.ai.pull_status = status;
                        if pct.is_some() {
                            ctx.st.ai.pull_pct = pct;
                        }
                    }
                    LlmEvent::PullDone { model } => {
                        ctx.st.ai.pulling = false;
                        ctx.st.ai.pull_pct = None;
                        ctx.st.ai.cancel_flag = None;
                        ctx.st.cfg.local_ai_model = model.clone();
                        ctx.st.cfg.save();
                        ctx.st.show_toast(format!("Installed {model}"));
                    }
                    LlmEvent::StreamStarted => {
                        ctx.st.ai.running = true;
                    }
                    LlmEvent::ThinkingDelta(th) => {
                        ctx.st.ai.thinking_text.push_str(&th);
                    }
                    LlmEvent::ContentDelta(ct) => {
                        ctx.st.ai.result_text.push_str(&ct);
                    }
                    LlmEvent::Done { content, thinking } => {
                        let elapsed_s = ctx.st.ai.started_at.map(|s| s.elapsed().as_secs_f32()).unwrap_or(0.0);
                        ctx.st.ai.running = false;
                        ctx.st.ai.result_open = true;
                        ctx.st.ai.result_scroll = 0.0;
                        ctx.st.ai.cancel_flag = None;
                        if !content.is_empty() {
                            ctx.st.ai.result_text = content;
                        }
                        if !thinking.is_empty() {
                            ctx.st.ai.thinking_text = thinking;
                        }
                        ctx.st.ai.last_meta = format!(
                            "{} · {elapsed_s:.1}s · {} · {}",
                            match ctx.st.ai.action {
                                crate::integrations::local_llm::AiAction::Organize => "Organized",
                                crate::integrations::local_llm::AiAction::Summarize => "Summarized",
                                crate::integrations::local_llm::AiAction::Translate => "Translated",
                            },
                            ctx.st.cfg.local_ai_think.label(),
                            ctx.st.cfg.local_ai_model,
                        );
                    }
                    LlmEvent::Cancelled => {
                        ctx.st.ai.running = false;
                        ctx.st.ai.pulling = false;
                        ctx.st.ai.pull_pct = None;
                        ctx.st.ai.result_open = false;
                        ctx.st.ai.cancel_flag = None;
                    }
                    LlmEvent::Error(e) => {
                        ctx.st.ai.running = false;
                        ctx.st.ai.pulling = false;
                        ctx.st.ai.pull_pct = None;
                        ctx.st.ai.starting_server = false;
                        ctx.st.ai.installing_ollama = false;
                        ctx.st.ai.result_open = true;
                        ctx.st.ai.cancel_flag = None;
                        ctx.st.ai.error_msg = e;
                    }
                }
                dirty = true;
            }
            if ctx.st.ai.running {
                ctx.st.ai.stage_phase += 0.16;
                dirty = true;
            }
            // Idle auto-lock watchdog for both App Lock and in-memory book keys.
            let auto_min = ctx.st.cfg.auto_lock_minutes;
            if auto_min > 0
                && !ctx.st.locked
                && (ctx.st.cfg.vault_lock_hash.is_some() || !ctx.st.book_keys.is_empty())
                && ctx.st.last_activity_at.elapsed() >= Duration::from_secs(auto_min as u64 * 60)
            {
                lock_all_and_zeroize(&mut ctx.st);
                if ctx.st.cfg.vault_lock_hash.is_some() {
                    ctx.st.locked = true;
                    ctx.st.input_focus = InputFocus::LockPass;
                }
                ctx.st.show_toast("Auto-locked due to inactivity");
                dirty = true;
            }
            if ctx.st.cfg.smtc_enabled && ctx.st.media.playing {
                ctx.st.spec_phase += 0.15;
                // Generate multi-peak organic bands for a calm top-bar spectrum.
                let mut raw = [0.0f32; SPEC_BINS];
                let ph = ctx.st.spec_phase;
                for (i, slot) in raw.iter_mut().enumerate() {
                    let norm = i as f32 / (SPEC_BINS - 1) as f32;
                    let fi = i as f32;
                    let lobe1 = (-((norm - (0.20 + (ph * 0.23).sin() * 0.10)) / 0.18).powi(2)).exp();
                    let lobe2 = (-((norm - (0.54 + (ph * 0.19 + 1.4).sin() * 0.14)) / 0.16).powi(2)).exp();
                    let lobe3 = (-((norm - (0.82 + (ph * 0.29 + 2.6).cos() * 0.09)) / 0.14).powi(2)).exp();
                    let body = 0.18 + 0.52 * lobe1 + 0.44 * lobe2 + 0.26 * lobe3;
                    let flutter = 0.55
                        + 0.25 * (ph * 1.45 + fi * 0.73).sin()
                        + 0.20 * (ph * 2.15 - fi * 1.19).cos();
                    let env = (1.0 - norm * 0.32).max(0.45);
                    *slot = (body * flutter * env).clamp(0.0, 1.0).powf(1.12);
                }
                for i in 0..SPEC_BINS {
                    let l = if i > 0 { raw[i - 1] } else { raw[i] * 0.65 };
                    let c = raw[i];
                    let r = if i + 1 < SPEC_BINS { raw[i + 1] } else { raw[i] * 0.65 };
                    let target = l * 0.22 + c * 0.56 + r * 0.22;
                    let cur = ctx.st.spec_bars[i];
                    ctx.st.spec_bars[i] = if target >= cur {
                        cur + (target - cur) * 0.52
                    } else {
                        cur * 0.78 + target * 0.22
                    };
                }
                dirty = true;
            } else if ctx.st.spec_bars.iter().any(|&v| v > 0.001) {
                for v in &mut ctx.st.spec_bars {
                    *v *= 0.72;
                    if *v < 0.005 {
                        *v = 0.0;
                    }
                }
                dirty = true;
            }
            let cstate = ctx.st.companion_state();
            let anim_companion = ctx.st.cfg.writing_buddy_enabled
                && matches!(cstate, crate::ui::state::CompanionState::Writing | crate::ui::state::CompanionState::Thinking);
            if anim_companion {
                ctx.st.write_phase += if cstate == crate::ui::state::CompanionState::Thinking { 0.10 } else { 0.18 };
                ctx.st.write_buddy_was_active = true;
                dirty = true;
            } else if ctx.st.write_buddy_was_active {
                ctx.st.write_buddy_was_active = false;
                dirty = true;
            }
            if ctx.st.home_anim_start.is_some() {
                if ctx.st.home_anim_progress().is_none() {
                    ctx.st.home_anim_start = None;
                }
                dirty = true;
            }
            if ctx.st.view_anim_start.is_some() {
                if ctx.st.view_anim_progress().is_none() {
                    ctx.st.view_anim_start = None;
                }
                dirty = true;
            }
            if ctx.st.needs_autosave() {
                save_active(ctx, false);
                sync_discord(ctx);
                dirty = true;
            }
            if ctx.st.cfg.discord_rpc_enabled
                && ctx.st.cfg.discord_rpc_animated
                && !ctx.st.locked
                && ctx.st.view == View::Write
                && ctx.st.editor_mode == EditorMode::Write
                && ctx.st.rpc_anim_at.elapsed() >= Duration::from_millis(1800)
            {
                ctx.st.rpc_anim_at = Instant::now();
                ctx.st.rpc_anim_step = ctx.st.rpc_anim_step.wrapping_add(1);
                sync_discord(ctx);
            }
            if ctx.st.toast.is_some() || ctx.st.input_focus != InputFocus::None {
                dirty = true;
            }
            if dirty {
                req_redraw(hwnd);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

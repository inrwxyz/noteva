use crate::core::config::GraphGroup;
use crate::core::vault::NoteEntry;
use crate::ui::d2d::{D2d, TextAlign};
use crate::ui::icons::draw_close_x;
use crate::ui::state::{AppState, BoardItem, BoardMode, BoardTool, GraphScope, HitAction, Rect};
use crate::ui::theme::{Rgba, Theme};
use std::collections::HashSet;
use std::path::Path;

pub fn note_matches_link(note: &NoteEntry, link: &str) -> bool {
    let low = link.to_ascii_lowercase();
    note.stem.to_ascii_lowercase() == low || note.title.to_ascii_lowercase() == low
}

pub fn filter_graph_notes(
    all: &[NoteEntry],
    scope: GraphScope,
    active_path: Option<&Path>,
    active_slug: &str,
    show_orphans: bool,
) -> Vec<NoteEntry> {
    let scoped: Vec<NoteEntry> = match scope {
        GraphScope::Local => {
            if let Some(ap) = active_path {
                if let Some(active) = all.iter().find(|n| n.path == ap) {
                    let mut keep = HashSet::new();
                    keep.insert(ap.to_path_buf());
                    for lk in &active.links {
                        if let Some(t) = all.iter().find(|n| note_matches_link(n, lk)) {
                            keep.insert(t.path.clone());
                        }
                    }
                    for n in all {
                        if n.links.iter().any(|lk| note_matches_link(active, lk)) {
                            keep.insert(n.path.clone());
                        }
                    }
                    all.iter().filter(|n| keep.contains(&n.path)).cloned().collect()
                } else {
                    Vec::new()
                }
            } else {
                Vec::new()
            }
        }
        GraphScope::CurrentBook if !active_slug.is_empty() => all
            .iter()
            .filter(|n| n.book_slug == active_slug)
            .cloned()
            .collect(),
        _ => all.to_vec(),
    };

    if show_orphans || scope == GraphScope::Local {
        return scoped;
    }
    let mut connected = HashSet::new();
    for (i, n) in scoped.iter().enumerate() {
        for lk in &n.links {
            if let Some(j) = scoped.iter().position(|o| note_matches_link(o, lk)) {
                if i != j {
                    connected.insert(i);
                    connected.insert(j);
                }
            }
        }
    }
    scoped
        .into_iter()
        .enumerate()
        .filter(|(i, _)| connected.contains(i))
        .map(|(_, n)| n)
        .collect()
}

pub fn graph_group_color_idx(note: &NoteEntry, groups: &[GraphGroup]) -> Option<usize> {
    for g in groups {
        let q = g.query.trim().to_ascii_lowercase();
        if q.is_empty() {
            continue;
        }
        if let Some(tag_q) = q.strip_prefix("tag:") {
            let tq = tag_q.trim().trim_start_matches('#');
            if !tq.is_empty()
                && note.tags.iter().any(|t| {
                    let tl = t.to_ascii_lowercase();
                    tl == tq || tl.starts_with(&format!("{tq}/"))
                })
            {
                return Some(g.color_idx);
            }
        } else if let Some(path_q) = q.strip_prefix("path:") {
            let pq = path_q.trim().replace('\\', "/");
            let np = note.path.to_string_lossy().to_ascii_lowercase().replace('\\', "/");
            if !pq.is_empty() && np.contains(&pq) {
                return Some(g.color_idx);
            }
        } else if note.title.to_ascii_lowercase().contains(&q)
            || note.stem.to_ascii_lowercase().contains(&q)
            || note.book_title.to_ascii_lowercase().contains(&q)
        {
            return Some(g.color_idx);
        }
    }
    None
}

/// Deterministic force-relaxed graph layout that spreads dense clusters without label collisions.
pub fn compute_graph_layout(
    count: usize,
    edges: &[(usize, usize)],
    cx: f32,
    cy: f32,
    half_w: f32,
    half_h: f32,
    link_dist: f32,
) -> Vec<(f32, f32)> {
    if count == 0 {
        return Vec::new();
    }
    if count == 1 {
        return vec![(cx, cy)];
    }
    let hw = half_w.max(60.0);
    let hh = half_h.max(50.0);
    let target = link_dist.clamp(75.0, 240.0);
    let mut pos: Vec<(f32, f32)> = Vec::with_capacity(count);
    let base_r = hw.min(hh);
    if count <= 6 {
        let r = (base_r * 0.62).max(52.0);
        for i in 0..count {
            let ang = (i as f32 / count as f32) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
            pos.push((cx + r * ang.cos(), cy + r * ang.sin()));
        }
    } else {
        const GOLDEN: f32 = 2.399_963_2;
        for i in 0..count {
            let frac = ((i as f32 + 0.5) / count as f32).sqrt();
            let ang = i as f32 * GOLDEN;
            pos.push((cx + hw * 0.84 * frac * ang.cos(), cy + hh * 0.84 * frac * ang.sin()));
        }
    }

    let rep_k = target * target * 0.55;
    let iters = 48usize;
    for step in 0..iters {
        let cool = 1.0 - (step as f32 / iters as f32) * 0.78;
        let mut disp = vec![(0.0_f32, 0.0_f32); count];

        for i in 0..count {
            for j in (i + 1)..count {
                let mut dx = pos[j].0 - pos[i].0;
                let mut dy = pos[j].1 - pos[i].1;
                if dx.abs() < 0.01 && dy.abs() < 0.01 {
                    dx = 0.5 + (i as f32) * 0.07;
                    dy = 0.5;
                }
                let dist = (dx * dx + dy * dy).sqrt().max(1.0);
                let ux = dx / dist;
                let uy = dy / dist;
                let mut force = rep_k / (dist * dist);
                // Extra near-field repulsion keeps node title labels separated horizontally.
                let min_sep = if (dy).abs() < 28.0 { 104.0 } else { 70.0 };
                if dist < min_sep {
                    force += (min_sep - dist) * 0.28;
                }
                let fx = ux * force;
                let fy = uy * force;
                disp[i].0 -= fx;
                disp[i].1 -= fy;
                disp[j].0 += fx;
                disp[j].1 += fy;
            }
        }

        for &(u, v) in edges {
            if u >= count || v >= count || u == v {
                continue;
            }
            let dx = pos[v].0 - pos[u].0;
            let dy = pos[v].1 - pos[u].1;
            let dist = (dx * dx + dy * dy).sqrt().max(1.0);
            let pull = (dist - target) * 0.09;
            let fx = (dx / dist) * pull;
            let fy = (dy / dist) * pull;
            disp[u].0 += fx;
            disp[u].1 += fy;
            disp[v].0 -= fx;
            disp[v].1 -= fy;
        }

        for i in 0..count {
            // Mild gravity keeps disconnected clusters centered inside the viewport.
            disp[i].0 += (cx - pos[i].0) * 0.04;
            disp[i].1 += (cy - pos[i].1) * 0.04;
            let dlen = (disp[i].0 * disp[i].0 + disp[i].1 * disp[i].1).sqrt();
            let max_step = 20.0 * cool;
            let (sx, sy) = if dlen > max_step && dlen > 0.001 {
                (disp[i].0 / dlen * max_step, disp[i].1 / dlen * max_step)
            } else {
                disp[i]
            };
            pos[i].0 = (pos[i].0 + sx).clamp(cx - hw, cx + hw);
            pos[i].1 = (pos[i].1 + sy).clamp(cy - hh, cy + hh);
        }
    }
    pos
}

pub const ERASER_RADIUS: f32 = 14.0;
const ERASE_SAMPLE_STEP: f32 = 3.0;
const DRAW_SAMPLE_STEP: f32 = 3.5;

pub fn active_color(theme: &Theme, idx: usize) -> Rgba {
    let ink = if theme.is_light {
        Rgba::rgb(36, 38, 46)
    } else {
        Rgba::rgb(236, 236, 240)
    };
    let palette = [
        theme.title_text,
        ink,
        Rgba::rgb(232, 96, 96),
        Rgba::rgb(96, 174, 238),
        Rgba::rgb(94, 206, 146),
        Rgba::rgb(238, 148, 80),
    ];
    palette[idx % palette.len()]
}

fn palette_swatches(theme: &Theme) -> [(&'static str, Rgba); 6] {
    let ink = if theme.is_light {
        Rgba::rgb(36, 38, 46)
    } else {
        Rgba::rgb(236, 236, 240)
    };
    [
        ("Accent", theme.title_text),
        ("Ink", ink),
        ("Red", Rgba::rgb(232, 96, 96)),
        ("Blue", Rgba::rgb(96, 174, 238)),
        ("Green", Rgba::rgb(94, 206, 146)),
        ("Orange", Rgba::rgb(238, 148, 80)),
    ]
}

pub fn push_stroke_point(pts: &mut Vec<(f32, f32)>, lx: f32, ly: f32) {
    if let Some(&(px, py)) = pts.last() {
        let dx = lx - px;
        let dy = ly - py;
        let dist = (dx * dx + dy * dy).sqrt();
        if dist < 1.0 {
            return;
        }
        if dist > DRAW_SAMPLE_STEP {
            let steps = (dist / DRAW_SAMPLE_STEP).ceil() as usize;
            for i in 1..steps {
                let f = i as f32 / steps as f32;
                pts.push((px + dx * f, py + dy * f));
            }
        }
    }
    pts.push((lx, ly));
}

fn draw_tool_icon(d2d: &D2d, tool: BoardTool, cx: f32, cy: f32, col: Rgba) {
    match tool {
        BoardTool::Pen => {
            d2d.draw_line(cx - 4.0, cy + 4.0, cx + 3.5, cy - 3.5, col, 1.5);
            d2d.draw_line(cx - 4.0, cy + 4.0, cx - 1.5, cy + 4.0, col, 1.1);
            d2d.draw_line(cx + 2.0, cy - 5.0, cx + 5.0, cy - 2.0, col, 1.2);
        }
        BoardTool::Eraser => {
            d2d.draw_line(cx - 4.0, cy + 1.5, cx + 1.0, cy - 3.5, col, 1.4);
            d2d.draw_line(cx + 1.0, cy - 3.5, cx + 4.8, cy + 0.3, col, 1.4);
            d2d.draw_line(cx + 4.8, cy + 0.3, cx - 0.2, cy + 5.0, col, 1.4);
            d2d.draw_line(cx - 4.0, cy + 1.5, cx - 0.2, cy + 5.0, col, 1.4);
            d2d.draw_line(cx - 4.5, cy + 5.2, cx + 4.8, cy + 5.2, col.with_alpha(0.55), 1.0);
        }
        BoardTool::Line => {
            d2d.draw_line(cx - 4.5, cy + 4.0, cx + 4.5, cy - 4.0, col, 1.5);
        }
        BoardTool::Box => {
            d2d.stroke_rect(cx - 4.5, cy - 4.0, 9.0, 8.0, col, 1.3);
        }
    }
}

pub fn draw(d2d: &mut D2d, st: &mut AppState, area: Rect, ambient: bool) {
    let t = st.theme.clone();
    d2d.fill_rect(
        area.x,
        area.y,
        area.w,
        area.h,
        if ambient { t.main_bg.with_alpha(0.76) } else { t.main_bg },
    );

    let pad = 24.0;
    let ty = area.y + 14.0;
    let wb_act = st.board_mode == BoardMode::Whiteboard;
    let graph_act = st.board_mode == BoardMode::Graph;
    let canvas_act = st.board_mode == BoardMode::Canvas;
    let hdr_title = match st.board_mode {
        BoardMode::Whiteboard => "Whiteboard",
        BoardMode::Graph => "Connectors Graph",
        BoardMode::Canvas => "Canvas",
    };
    d2d.draw_text(hdr_title, Rect::new(area.x + pad, ty, 220.0, 26.0), 16.0, t.title_text, crate::ui::d2d::TextStyle::new(true, TextAlign::Left, true));

    let mut rx = area.x + area.w - pad;
    let cv_r = Rect::new(rx - 64.0, ty + 2.0, 64.0, 24.0);
    rx -= 68.0;
    let graph_r = Rect::new(rx - 60.0, ty + 2.0, 60.0, 24.0);
    rx -= 64.0;
    let wb_r = Rect::new(rx - 84.0, ty + 2.0, 84.0, 24.0);
    rx -= 92.0;

    d2d.fill_rounded(wb_r.x, wb_r.y, wb_r.w, wb_r.h, 2.0, if wb_act { t.control_active } else { t.control_bg });
    d2d.draw_ui_text("Whiteboard", Rect::new(wb_r.x, wb_r.y, wb_r.w, wb_r.h), 11.0, if wb_act { t.text_bright } else { t.text_muted }, crate::ui::d2d::TextStyle::new(wb_act, TextAlign::Center, true));
    d2d.fill_rounded(graph_r.x, graph_r.y, graph_r.w, graph_r.h, 2.0, if graph_act { t.control_active } else { t.control_bg });
    d2d.draw_ui_text("Graph", Rect::new(graph_r.x, graph_r.y, graph_r.w, graph_r.h), 11.0, if graph_act { t.text_bright } else { t.text_muted }, crate::ui::d2d::TextStyle::new(graph_act, TextAlign::Center, true));
    d2d.fill_rounded(cv_r.x, cv_r.y, cv_r.w, cv_r.h, 2.0, if canvas_act { t.control_active } else { t.control_bg });
    d2d.draw_ui_text("Canvas", Rect::new(cv_r.x, cv_r.y, cv_r.w, cv_r.h), 11.0, if canvas_act { t.text_bright } else { t.text_muted }, crate::ui::d2d::TextStyle::new(canvas_act, TextAlign::Center, true));
    st.push_hit(wb_r, HitAction::SetBoardMode(BoardMode::Whiteboard));
    st.push_hit(graph_r, HitAction::SetBoardMode(BoardMode::Graph));
    st.push_hit(cv_r, HitAction::SetBoardMode(BoardMode::Canvas));

    if canvas_act {
        draw_canvas_mode(d2d, st, area, pad, ambient);
        return;
    }

    let canvas_top = if wb_act {
        // Dedicated second toolbar row keeps tools, color swatches, and Undo/Redo/Clear clear at all widths.
        let r2y = area.y + 48.0;
        let mut lx = area.x + pad;
        for (tool, lbl, w) in [
            (BoardTool::Pen, "Pen", 58.0),
            (BoardTool::Eraser, "Eraser", 70.0),
            (BoardTool::Line, "Line", 58.0),
            (BoardTool::Box, "Box", 54.0),
        ] {
            let r = Rect::new(lx, r2y, w, 24.0);
            let act = st.board_tool == tool;
            d2d.fill_rounded(r.x, r.y, r.w, r.h, 2.0, if act { t.control_active } else { t.control_bg });
            if act {
                d2d.stroke_rounded(Rect::new(r.x, r.y, r.w, r.h), 2.0, t.border_focus, 1.0);
            }
            let ic = if act { t.title_text } else { t.text_muted };
            draw_tool_icon(d2d, tool, r.x + 12.0, r.y + 12.0, ic);
            d2d.draw_ui_text(lbl, Rect::new(r.x + 21.0, r.y, r.w - 25.0, r.h), 10.6, if act { t.text_bright } else { t.text_muted }, crate::ui::d2d::TextStyle::new(act, TextAlign::Left, true));
            st.push_hit(r, HitAction::SetBoardTool(tool));
            lx += w + 5.0;
        }

        d2d.draw_line(lx + 4.0, r2y + 4.0, lx + 4.0, r2y + 20.0, t.divider, 1.0);
        lx += 14.0;
        for (idx, (name, col)) in palette_swatches(&t).into_iter().enumerate() {
            let sw_r = Rect::new(lx, r2y + 2.0, 20.0, 20.0);
            let cx = sw_r.x + 10.0;
            let cy = sw_r.y + 10.0;
            let sel = st.board_color_idx == idx;
            if sel || st.is_hovered(sw_r) {
                d2d.stroke_circle(cx, cy, 8.8, if sel { t.text_bright } else { t.text_muted }, if sel { 1.4 } else { 1.0 });
            }
            d2d.fill_circle(cx, cy, 6.2, col);
            st.push_hit(sw_r, HitAction::SetBoardColor(idx));
            st.push_tip(sw_r, name);
            lx += 23.0;
        }

        let mut hrx = area.x + area.w - pad;
        let clr_r = Rect::new(hrx - 48.0, r2y, 48.0, 24.0);
        hrx -= 52.0;
        let redo_r = Rect::new(hrx - 46.0, r2y, 46.0, 24.0);
        hrx -= 50.0;
        let undo_r = Rect::new(hrx - 46.0, r2y, 46.0, 24.0);
        let can_undo = !st.board_undo.is_empty();
        let can_redo = !st.board_redo.is_empty();
        let can_clear = !st.board_items.is_empty();
        for (r, lbl, act, enabled) in [
            (undo_r, "Undo", HitAction::BoardUndo, can_undo),
            (redo_r, "Redo", HitAction::BoardRedo, can_redo),
            (clr_r, "Clear", HitAction::ClearBoard, can_clear),
        ] {
            d2d.fill_rounded(r.x, r.y, r.w, r.h, 2.0, if enabled && st.is_hovered(r) { t.control_active } else { t.control_bg });
            d2d.draw_ui_text(lbl, Rect::new(r.x, r.y, r.w, r.h), 10.6, if enabled { t.text_bright } else { t.text_dim.with_alpha(0.5) }, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
            if enabled {
                st.push_hit(r, act);
            }
        }
        area.y + 80.0
    } else {
        // Graph scope toggle + manual link button
        let all_r = Rect::new(rx - 36.0, ty + 2.0, 36.0, 24.0);
        rx -= 40.0;
        let bk_r = Rect::new(rx - 42.0, ty + 2.0, 42.0, 24.0);
        rx -= 46.0;
        let loc_r = Rect::new(rx - 46.0, ty + 2.0, 46.0, 24.0);
        rx -= 52.0;
        let flt_r = Rect::new(rx - 54.0, ty + 2.0, 54.0, 24.0);
        rx -= 60.0;
        let is_loc = st.graph_scope == GraphScope::Local;
        let is_bk = st.graph_scope == GraphScope::CurrentBook;
        let is_all = st.graph_scope == GraphScope::AllVault;
        d2d.fill_rounded(flt_r.x, flt_r.y, flt_r.w, flt_r.h, 2.0, if st.graph_filters_open { t.control_active } else { t.control_bg });
        d2d.stroke_rounded(Rect::new(flt_r.x, flt_r.y, flt_r.w, flt_r.h), 2.0, if st.graph_filters_open { t.border_focus } else { t.divider }, 1.0);
        d2d.draw_ui_text("Filters", Rect::new(flt_r.x, flt_r.y, flt_r.w, flt_r.h), 10.4, if st.graph_filters_open { t.settings_accent } else { t.text_muted }, crate::ui::d2d::TextStyle::new(st.graph_filters_open, TextAlign::Center, true));
        d2d.fill_rounded(loc_r.x, loc_r.y, loc_r.w, loc_r.h, 2.0, if is_loc { t.control_active } else { t.control_bg });
        d2d.draw_ui_text("Local", Rect::new(loc_r.x, loc_r.y, loc_r.w, loc_r.h), 10.4, if is_loc { t.text_bright } else { t.text_muted }, crate::ui::d2d::TextStyle::new(is_loc, TextAlign::Center, true));
        d2d.fill_rounded(bk_r.x, bk_r.y, bk_r.w, bk_r.h, 2.0, if is_bk { t.control_active } else { t.control_bg });
        d2d.draw_ui_text("Book", Rect::new(bk_r.x, bk_r.y, bk_r.w, bk_r.h), 10.4, if is_bk { t.text_bright } else { t.text_muted }, crate::ui::d2d::TextStyle::new(is_bk, TextAlign::Center, true));
        d2d.fill_rounded(all_r.x, all_r.y, all_r.w, all_r.h, 2.0, if is_all { t.control_active } else { t.control_bg });
        d2d.draw_ui_text("All", Rect::new(all_r.x, all_r.y, all_r.w, all_r.h), 10.4, if is_all { t.text_bright } else { t.text_muted }, crate::ui::d2d::TextStyle::new(is_all, TextAlign::Center, true));
        st.push_hit(flt_r, HitAction::ToggleGraphFilters);
        st.push_hit(loc_r, HitAction::SetGraphScope(GraphScope::Local));
        st.push_hit(bk_r, HitAction::SetGraphScope(GraphScope::CurrentBook));
        st.push_hit(all_r, HitAction::SetGraphScope(GraphScope::AllVault));

        if let Some(active_p) = st.active_note.clone() {
            let lk_r = Rect::new(rx - 56.0, ty + 2.0, 56.0, 24.0);
            d2d.fill_rounded(lk_r.x, lk_r.y, lk_r.w, lk_r.h, 2.0, if st.is_hovered(lk_r) { t.control_active } else { t.control_bg });
            d2d.draw_ui_text("+ Link", Rect::new(lk_r.x, lk_r.y, lk_r.w, lk_r.h), 10.4, t.text_bright, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
            st.push_hit(lk_r, HitAction::PromptLinkNote(active_p));
        }
        area.y + 52.0
    };

    let canvas = Rect::new(
        area.x + pad,
        canvas_top,
        area.w - pad * 2.0,
        (area.y + area.h - canvas_top - 18.0).max(80.0),
    );
    st.board_rect = canvas;
    d2d.fill_rect(canvas.x, canvas.y, canvas.w, canvas.h, t.side_bg.with_alpha(if ambient { 0.72 } else { 1.0 }));
    d2d.stroke_rect(canvas.x, canvas.y, canvas.w, canvas.h, t.divider, 1.0);

    if wb_act {
        if st.board_items.is_empty() {
            d2d.draw_ui_text("Pick a color and use Pen, Line, Box, or Eraser to sketch story maps.", Rect::new(canvas.x, canvas.y, canvas.w, canvas.h), 12.0, t.text_dim, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
        }
        d2d.push_clip(canvas.x, canvas.y, canvas.w, canvas.h);
        for item in &st.board_items {
            match item {
                BoardItem::Stroke { color, pts } => {
                    if pts.len() == 1 {
                        d2d.fill_circle(canvas.x + pts[0].0, canvas.y + pts[0].1, 1.1, *color);
                    } else {
                        for win in pts.windows(2) {
                            d2d.draw_line(
                                canvas.x + win[0].0,
                                canvas.y + win[0].1,
                                canvas.x + win[1].0,
                                canvas.y + win[1].1,
                                *color,
                                2.0,
                            );
                        }
                    }
                }
                BoardItem::Line { color, a, b } => {
                    d2d.draw_line(canvas.x + a.0, canvas.y + a.1, canvas.x + b.0, canvas.y + b.1, *color, 2.0);
                }
                BoardItem::BoxRect { color, a, b } => {
                    let x0 = canvas.x + a.0.min(b.0);
                    let y0 = canvas.y + a.1.min(b.1);
                    let bw = (b.0 - a.0).abs().max(2.0);
                    let bh = (b.1 - a.1).abs().max(2.0);
                    d2d.stroke_rect(x0, y0, bw, bh, *color, 1.8);
                }
            }
        }
        // Visual eraser ring showing exact erase radius under the cursor.
        if st.board_tool == BoardTool::Eraser && canvas.contains(st.hover_x, st.hover_y) {
            d2d.fill_circle(st.hover_x, st.hover_y, ERASER_RADIUS, t.text_bright.with_alpha(0.08));
            d2d.stroke_circle(st.hover_x, st.hover_y, ERASER_RADIUS, t.text_bright.with_alpha(0.75), 1.2);
        }
        d2d.pop_clip();
        return;
    }

    // Connectors Graph scoped to Local, CurrentBook, or AllVault with force layout & custom color groups.
    let active_slug = st.active_note_entry().map(|n| n.book_slug.clone()).unwrap_or_default();
    let notes = filter_graph_notes(
        &st.vault.notes,
        st.graph_scope,
        st.active_note.as_deref(),
        &active_slug,
        st.graph_show_orphans,
    );

    if notes.is_empty() {
        d2d.draw_ui_text(if st.graph_scope == GraphScope::Local {
                "Open a note to inspect its direct links and backlinks."
            } else if st.graph_show_orphans {
                "No notes in this view yet."
            } else {
                "No connected notes yet — enable Orphans in Filters."
            }, Rect::new(canvas.x, canvas.y, canvas.w, canvas.h), 12.0, t.text_dim, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
    } else {
        if st.cfg.show_chapter_progress {
            let done_n = notes.iter().filter(|n| n.done).count();
            let total_w: usize = notes.iter().map(|n| n.word_count).sum();
            let bar_lbl = format!("{}/{} done · {} words", done_n, notes.len(), total_w);
            d2d.draw_ui_text(&bar_lbl, Rect::new(canvas.x + 12.0, canvas.y + 8.0, 220.0, 16.0), 10.2, t.text_dim, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
        }

        let mut edges: Vec<(usize, usize)> = Vec::new();
        for (i, n) in notes.iter().enumerate() {
            for lk in &n.links {
                if let Some(j) = notes.iter().position(|o| note_matches_link(o, lk)) {
                    if i != j && !edges.contains(&(i, j)) {
                        edges.push((i, j));
                    }
                }
            }
        }

        let panel_reserve = if st.graph_filters_open { 216.0 } else { 0.0 };
        let avail_w = (canvas.w - panel_reserve).max(180.0);
        let cx = canvas.x + avail_w * 0.5;
        let cy = canvas.y + canvas.h * 0.5;
        let half_w = (avail_w * 0.5 - 64.0).max(56.0);
        let half_h = (canvas.h * 0.5 - 52.0).max(48.0);
        let coords = compute_graph_layout(
            notes.len(),
            &edges,
            cx,
            cy,
            half_w,
            half_h,
            st.graph_link_dist,
        );

        let nscale = st.graph_node_scale.clamp(0.7, 1.6);
        for &(i, j) in &edges {
            let (x0, y0) = coords[i];
            let (x1, y1) = coords[j];
            let col = t.title_text.with_alpha(0.42);
            d2d.draw_line(x0, y0, x1, y1, col, 1.3);
            if st.graph_show_arrows {
                let dx = x1 - x0;
                let dy = y1 - y0;
                let len = (dx * dx + dy * dy).sqrt().max(1.0);
                let ux = dx / len;
                let uy = dy / len;
                let tip_x = x1 - ux * (9.0 * nscale);
                let tip_y = y1 - uy * (9.0 * nscale);
                d2d.draw_line(tip_x - ux * 6.0 - uy * 3.5, tip_y - uy * 6.0 + ux * 3.5, tip_x, tip_y, col, 1.25);
                d2d.draw_line(tip_x - ux * 6.0 + uy * 3.5, tip_y - uy * 6.0 - ux * 3.5, tip_x, tip_y, col, 1.25);
            }
        }

        for (i, n) in notes.iter().enumerate() {
            let (nx, ny) = coords[i];
            let active = st.active_note.as_ref() == Some(&n.path);
            let rad = (if active { 7.8 } else { 5.8 }) * nscale;
            let nr = Rect::new(nx - 14.0 * nscale, ny - 14.0 * nscale, 28.0 * nscale, 28.0 * nscale);
            let hov = st.is_hovered(nr);
            if active || hov {
                d2d.stroke_circle(nx, ny, rad + 4.5, t.title_text.with_alpha(0.5), 1.2);
            }
            let col = if let Some(g_idx) = graph_group_color_idx(n, &st.cfg.graph_groups) {
                active_color(&t, g_idx)
            } else if active {
                t.title_text
            } else if n.done {
                t.settings_accent
            } else if st.graph_group_by_kind {
                match n.kind {
                    crate::core::vault::NoteKind::BookChapter => t.tag_color(0),
                    crate::core::vault::NoteKind::Document => t.tag_color(1),
                    crate::core::vault::NoteKind::Script => t.tag_color(2),
                    crate::core::vault::NoteKind::Story => t.tag_color(3),
                    crate::core::vault::NoteKind::Journal => t.tag_color(4),
                    crate::core::vault::NoteKind::General => t.artist_text,
                }
            } else {
                t.artist_text
            };
            d2d.fill_circle(nx, ny, rad, col);
            if n.encrypted && !st.is_book_unlocked(&n.book_slug) {
                d2d.draw_lock_icon(nx + 10.0, ny - 10.0, true, t.text_muted);
            }
            d2d.draw_ui_text(&n.title, Rect::new(nx - 82.0, ny + rad + 5.0, 164.0, 18.0), 10.2, if active || hov { t.text_bright } else { t.text_muted }, crate::ui::d2d::TextStyle::new(active, TextAlign::Center, true));
            st.push_hit(nr, HitAction::OpenNote(n.path.clone()));
        }
    }

    // Collapsible floating Graph Inspector panel (Filters / Groups / Forces / Display).
    if st.graph_filters_open {
        let pw = 204.0;
        let grp_rows = st.cfg.graph_groups.len().min(6);
        let legend_h = if st.graph_group_by_kind { 52.0 } else { 4.0 };
        let ph = (254.0 + grp_rows as f32 * 24.0 + legend_h).min(canvas.h - 24.0).max(240.0);
        let pr = Rect::new(canvas.x + canvas.w - pw - 12.0, canvas.y + 12.0, pw, ph);
        d2d.fill_rounded(pr.x, pr.y, pr.w, pr.h, 4.0, t.top_bg.with_alpha(0.95));
        d2d.stroke_rounded(Rect::new(pr.x, pr.y, pr.w, pr.h), 4.0, t.border_focus, 1.0);
        d2d.push_clip(pr.x, pr.y, pr.w, pr.h);
        let mut py = pr.y + 10.0;
        d2d.draw_ui_text("FILTERS", Rect::new(pr.x + 12.0, py, pw - 24.0, 14.0), 9.2, t.text_dim, crate::ui::d2d::TextStyle::new(true, TextAlign::Left, true));
        py += 18.0;
        let orp_r = Rect::new(pr.x + 10.0, py, pw - 20.0, 22.0);
        d2d.fill_rounded(orp_r.x, orp_r.y, orp_r.w, orp_r.h, 2.0, if st.graph_show_orphans { t.control_active } else { t.control_bg });
        d2d.draw_ui_text(if st.graph_show_orphans { "✓ Show Orphans" } else { "Show Orphans" }, Rect::new(orp_r.x + 8.0, orp_r.y, orp_r.w - 16.0, orp_r.h), 10.2, t.text_bright, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
        st.push_hit(orp_r, HitAction::ToggleGraphOrphans);
        py += 30.0;

        d2d.draw_line(pr.x + 10.0, py, pr.x + pw - 10.0, py, t.divider, 1.0);
        py += 8.0;
        d2d.draw_ui_text("GROUPS", Rect::new(pr.x + 12.0, py, 90.0, 18.0), 9.2, t.text_dim, crate::ui::d2d::TextStyle::new(true, TextAlign::Left, true));
        let add_g = Rect::new(pr.x + pw - 86.0, py - 2.0, 76.0, 19.0);
        d2d.fill_rounded(add_g.x, add_g.y, add_g.w, add_g.h, 2.0, if st.is_hovered(add_g) { t.control_active } else { t.control_bg });
        d2d.stroke_rounded(Rect::new(add_g.x, add_g.y, add_g.w, add_g.h), 2.0, t.divider, 1.0);
        d2d.draw_ui_text("+ New group", Rect::new(add_g.x, add_g.y, add_g.w, add_g.h), 9.0, t.text_bright, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
        st.push_hit(add_g, HitAction::AddGraphGroup);
        py += 20.0;

        for gi in 0..grp_rows {
            let g = st.cfg.graph_groups[gi].clone();
            let row_r = Rect::new(pr.x + 10.0, py, pw - 20.0, 21.0);
            d2d.fill_rounded(row_r.x, row_r.y, row_r.w, row_r.h, 2.0, t.control_bg.with_alpha(0.75));
            let dot_r = Rect::new(row_r.x + 4.0, row_r.y + 3.0, 15.0, 15.0);
            d2d.fill_circle(dot_r.x + 7.5, dot_r.y + 7.5, 4.6, active_color(&t, g.color_idx));
            d2d.draw_ui_text(&g.query, Rect::new(row_r.x + 22.0, row_r.y, row_r.w - 44.0, row_r.h), 9.8, t.text_bright, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
            let del_r = Rect::new(row_r.x + row_r.w - 19.0, row_r.y + 2.0, 17.0, 17.0);
            draw_close_x(d2d, del_r.x + 8.5, del_r.y + 8.5, 2.8, if st.is_hovered(del_r) { t.text_bright } else { t.text_dim });
            st.push_hit(dot_r, HitAction::CycleGraphGroupColor(gi));
            st.push_tip(dot_r, "Cycle group color");
            st.push_hit(del_r, HitAction::RemoveGraphGroup(gi));
            st.push_tip(del_r, "Remove group");
            py += 24.0;
        }

        let grp_r = Rect::new(pr.x + 10.0, py, pw - 20.0, 22.0);
        d2d.fill_rounded(grp_r.x, grp_r.y, grp_r.w, grp_r.h, 2.0, if st.graph_group_by_kind { t.control_active } else { t.control_bg });
        d2d.draw_ui_text(if st.graph_group_by_kind { "✓ Color by Kind" } else { "Color by Kind" }, Rect::new(grp_r.x + 8.0, grp_r.y, grp_r.w - 16.0, grp_r.h), 10.2, t.text_bright, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
        st.push_hit(grp_r, HitAction::ToggleGraphGroupColor);
        py += 26.0;
        if st.graph_group_by_kind {
            for (idx, lbl) in [(0usize, "Book"), (1, "Doc"), (2, "Script"), (3, "Story"), (4, "Journal")] {
                let col_idx = idx % 2;
                let row_idx = idx / 2;
                let lx = pr.x + 14.0 + col_idx as f32 * 88.0;
                let ly = py + row_idx as f32 * 16.0;
                d2d.fill_circle(lx + 4.0, ly + 7.0, 3.2, t.tag_color(idx));
                d2d.draw_ui_text(lbl, Rect::new(lx + 12.0, ly, 68.0, 14.0), 9.6, t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
            }
            py += 50.0;
        }

        d2d.draw_line(pr.x + 10.0, py, pr.x + pw - 10.0, py, t.divider, 1.0);
        py += 8.0;
        d2d.draw_ui_text("FORCES", Rect::new(pr.x + 12.0, py, pw - 24.0, 14.0), 9.2, t.text_dim, crate::ui::d2d::TextStyle::new(true, TextAlign::Left, true));
        py += 18.0;
        d2d.draw_ui_text(&format!("Link Dist: {}px", st.graph_link_dist.round() as i32), Rect::new(pr.x + 12.0, py, 114.0, 20.0), 9.8, t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
        let lm = Rect::new(pr.x + pw - 62.0, py, 24.0, 20.0);
        let lp = Rect::new(pr.x + pw - 34.0, py, 24.0, 20.0);
        d2d.fill_rounded(lm.x, lm.y, lm.w, lm.h, 2.0, t.control_bg);
        d2d.fill_rounded(lp.x, lp.y, lp.w, lp.h, 2.0, t.control_bg);
        d2d.draw_ui_text("-", Rect::new(lm.x, lm.y, lm.w, lm.h), 12.0, t.text_bright, crate::ui::d2d::TextStyle::new(true, TextAlign::Center, true));
        d2d.draw_ui_text("+", Rect::new(lp.x, lp.y, lp.w, lp.h), 12.0, t.text_bright, crate::ui::d2d::TextStyle::new(true, TextAlign::Center, true));
        st.push_hit(lm, HitAction::GraphAdjLinkDist(-1));
        st.push_hit(lp, HitAction::GraphAdjLinkDist(1));
        py += 28.0;

        d2d.draw_line(pr.x + 10.0, py, pr.x + pw - 10.0, py, t.divider, 1.0);
        py += 8.0;
        d2d.draw_ui_text("DISPLAY", Rect::new(pr.x + 12.0, py, pw - 24.0, 14.0), 9.2, t.text_dim, crate::ui::d2d::TextStyle::new(true, TextAlign::Left, true));
        py += 18.0;
        let arr_r = Rect::new(pr.x + 10.0, py, pw - 20.0, 22.0);
        d2d.fill_rounded(arr_r.x, arr_r.y, arr_r.w, arr_r.h, 2.0, if st.graph_show_arrows { t.control_active } else { t.control_bg });
        d2d.draw_ui_text(if st.graph_show_arrows { "✓ Link Arrows" } else { "Link Arrows" }, Rect::new(arr_r.x + 8.0, arr_r.y, arr_r.w - 16.0, arr_r.h), 10.2, t.text_bright, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
        st.push_hit(arr_r, HitAction::ToggleGraphArrows);
        py += 26.0;
        d2d.draw_ui_text(&format!("Node Size: {}%", (st.graph_node_scale * 100.0).round() as i32), Rect::new(pr.x + 12.0, py, 114.0, 20.0), 9.8, t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
        let gm = Rect::new(pr.x + pw - 62.0, py, 24.0, 20.0);
        let gp = Rect::new(pr.x + pw - 34.0, py, 24.0, 20.0);
        d2d.fill_rounded(gm.x, gm.y, gm.w, gm.h, 2.0, t.control_bg);
        d2d.fill_rounded(gp.x, gp.y, gp.w, gp.h, 2.0, t.control_bg);
        d2d.draw_ui_text("-", Rect::new(gm.x, gm.y, gm.w, gm.h), 12.0, t.text_bright, crate::ui::d2d::TextStyle::new(true, TextAlign::Center, true));
        d2d.draw_ui_text("+", Rect::new(gp.x, gp.y, gp.w, gp.h), 12.0, t.text_bright, crate::ui::d2d::TextStyle::new(true, TextAlign::Center, true));
        st.push_hit(gm, HitAction::GraphAdjNodeSize(-1));
        st.push_hit(gp, HitAction::GraphAdjNodeSize(1));
        d2d.pop_clip();
    }
}

fn draw_canvas_mode(d2d: &mut D2d, st: &mut AppState, area: Rect, pad: f32, ambient: bool) {
    let t = st.theme.clone();
    let r2y = area.y + 48.0;
    let mut lx = area.x + pad;
    let add_r = Rect::new(lx, r2y, 64.0, 24.0);
    let ahov = st.is_hovered(add_r);
    d2d.fill_rounded(add_r.x, add_r.y, add_r.w, add_r.h, 2.0, if ahov { t.control_active } else { t.control_bg });
    d2d.stroke_rounded(Rect::new(add_r.x, add_r.y, add_r.w, add_r.h), 2.0, if ahov { t.border_focus } else { t.divider }, 1.0);
    d2d.draw_ui_text("+ Card", Rect::new(add_r.x, add_r.y, add_r.w, add_r.h), 10.4, t.text_bright, crate::ui::d2d::TextStyle::new(true, TextAlign::Center, true));
    st.push_hit(add_r, HitAction::CanvasAddCard);
    lx += add_r.w + 6.0;

    let note_r = Rect::new(lx, r2y, 66.0, 24.0);
    let nhov = st.is_hovered(note_r);
    d2d.fill_rounded(note_r.x, note_r.y, note_r.w, note_r.h, 2.0, if nhov { t.control_active } else { t.control_bg });
    d2d.stroke_rounded(Rect::new(note_r.x, note_r.y, note_r.w, note_r.h), 2.0, if nhov { t.settings_accent } else { t.divider }, 1.0);
    d2d.draw_ui_text("+ Note", Rect::new(note_r.x, note_r.y, note_r.w, note_r.h), 10.4, t.settings_accent, crate::ui::d2d::TextStyle::new(true, TextAlign::Center, true));
    st.push_hit(note_r, HitAction::CanvasPromptAddNote);
    st.push_tip(note_r, "Pin an existing Markdown note onto this canvas");
    lx += note_r.w + 10.0;

    d2d.draw_line(lx, r2y + 4.0, lx, r2y + 20.0, t.divider, 1.0);
    lx += 10.0;

    // Named canvas board switcher (default + vault/canvases/*.json)
    let board_names = crate::core::canvas::CanvasDoc::list_canvases(&st.vault.root);
    for bname in board_names.iter().take(4) {
        let bw = (bname.chars().count() as f32 * 6.4 + 18.0).clamp(52.0, 108.0);
        let br = Rect::new(lx, r2y, bw, 24.0);
        let act = st.canvas_name.eq_ignore_ascii_case(bname);
        d2d.fill_rounded(br.x, br.y, br.w, br.h, 2.0, if act { t.control_active } else { t.control_bg });
        if act {
            d2d.stroke_rounded(Rect::new(br.x, br.y, br.w, br.h), 2.0, t.border_focus, 1.0);
        }
        d2d.draw_ui_text(bname, Rect::new(br.x + 4.0, br.y, br.w - 8.0, br.h), 10.0, if act { t.text_bright } else { t.text_muted }, crate::ui::d2d::TextStyle::new(act, TextAlign::Center, true));
        st.push_hit(br, HitAction::CanvasSelectNamed(bname.clone()));
        lx += bw + 4.0;
    }
    let new_b = Rect::new(lx, r2y, 48.0, 24.0);
    d2d.fill_rounded(new_b.x, new_b.y, new_b.w, new_b.h, 2.0, if st.is_hovered(new_b) { t.control_active } else { t.control_bg });
    d2d.draw_ui_text("+ New", Rect::new(new_b.x, new_b.y, new_b.w, new_b.h), 9.8, t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
    st.push_hit(new_b, HitAction::CanvasPromptNew);
    st.push_tip(new_b, "Create a new named canvas board");
    lx += 56.0;

    if st.canvas_link_from.is_some() {
        d2d.draw_ui_text("Click a target card to connect · Esc cancels", Rect::new(lx, r2y, (area.x + area.w - pad - 188.0 - lx).max(60.0), 24.0), 10.0, t.settings_accent, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
    }

    let mut rx_r2 = area.x + area.w - pad;
    let can_clear = !st.canvas.cards.is_empty();
    let clr_r = Rect::new(rx_r2 - 50.0, r2y, 50.0, 24.0);
    rx_r2 -= 56.0;
    let zp_r = Rect::new(rx_r2 - 24.0, r2y, 24.0, 24.0);
    rx_r2 -= 26.0;
    let zpct_w = 40.0;
    let zpct_r = Rect::new(rx_r2 - zpct_w, r2y, zpct_w, 24.0);
    rx_r2 -= zpct_w + 2.0;
    let zm_r = Rect::new(rx_r2 - 24.0, r2y, 24.0, 24.0);
    rx_r2 -= 30.0;
    let snap_r = Rect::new(rx_r2 - 48.0, r2y, 48.0, 24.0);

    d2d.fill_rounded(snap_r.x, snap_r.y, snap_r.w, snap_r.h, 2.0, if st.canvas_snap { t.control_active } else { t.control_bg });
    d2d.stroke_rounded(Rect::new(snap_r.x, snap_r.y, snap_r.w, snap_r.h), 2.0, if st.canvas_snap { t.border_focus } else { t.divider }, 1.0);
    d2d.draw_ui_text("Grid", Rect::new(snap_r.x, snap_r.y, snap_r.w, snap_r.h), 10.2, if st.canvas_snap { t.settings_accent } else { t.text_muted }, crate::ui::d2d::TextStyle::new(st.canvas_snap, TextAlign::Center, true));
    st.push_hit(snap_r, HitAction::ToggleCanvasSnap);

    d2d.fill_rounded(zm_r.x, zm_r.y, zm_r.w, zm_r.h, 2.0, t.control_bg);
    d2d.draw_ui_text("-", Rect::new(zm_r.x, zm_r.y, zm_r.w, zm_r.h), 12.0, t.text_bright, crate::ui::d2d::TextStyle::new(true, TextAlign::Center, true));
    d2d.draw_ui_text(&format!("{}%", (st.canvas_zoom * 100.0).round() as i32), Rect::new(zpct_r.x, zpct_r.y, zpct_r.w, zpct_r.h), 9.8, t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
    d2d.fill_rounded(zp_r.x, zp_r.y, zp_r.w, zp_r.h, 2.0, t.control_bg);
    d2d.draw_ui_text("+", Rect::new(zp_r.x, zp_r.y, zp_r.w, zp_r.h), 12.0, t.text_bright, crate::ui::d2d::TextStyle::new(true, TextAlign::Center, true));
    st.push_hit(zm_r, HitAction::CanvasAdjZoom(-1));
    st.push_hit(zp_r, HitAction::CanvasAdjZoom(1));

    d2d.fill_rounded(clr_r.x, clr_r.y, clr_r.w, clr_r.h, 2.0, if can_clear && st.is_hovered(clr_r) { t.control_active } else { t.control_bg });
    d2d.draw_ui_text("Clear", Rect::new(clr_r.x, clr_r.y, clr_r.w, clr_r.h), 10.6, if can_clear { t.text_bright } else { t.text_dim.with_alpha(0.5) }, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
    if can_clear {
        st.push_hit(clr_r, HitAction::CanvasClear);
    }

    let canvas_top = area.y + 80.0;
    let canvas = Rect::new(
        area.x + pad,
        canvas_top,
        area.w - pad * 2.0,
        (area.y + area.h - canvas_top - 18.0).max(80.0),
    );
    st.board_rect = canvas;
    d2d.fill_rounded(canvas.x, canvas.y, canvas.w, canvas.h, 3.0, t.side_bg.with_alpha(if ambient { 0.72 } else { 1.0 }));
    d2d.stroke_rounded(Rect::new(canvas.x, canvas.y, canvas.w, canvas.h), 3.0, t.divider, 1.0);

    d2d.push_clip(canvas.x, canvas.y, canvas.w, canvas.h);

    let zoom = st.canvas_zoom.clamp(0.65, 1.6);
    let (pan_x, pan_y) = st.canvas_pan;
    let to_sx = |wx: f32| canvas.x + pan_x + wx * zoom;
    let to_sy = |wy: f32| canvas.y + pan_y + wy * zoom;

    // Spatial dot grid moving smoothly with pan & zoom.
    let step = (28.0_f32 * zoom).max(12.0);
    let dot_col = t.text_dim.with_alpha(if t.is_light { 0.25 } else { 0.20 });
    let off_x = (pan_x % step + step) % step;
    let off_y = (pan_y % step + step) % step;
    let mut gy = canvas.y + off_y;
    while gy < canvas.y + canvas.h - 2.0 {
        let mut gx = canvas.x + off_x;
        while gx < canvas.x + canvas.w - 2.0 {
            d2d.fill_circle(gx, gy, 1.0, dot_col);
            gx += step;
        }
        gy += step;
    }

    if st.canvas.cards.is_empty() {
        let ew = 372.0;
        let eh = 136.0;
        let ex = canvas.x + (canvas.w - ew) * 0.5;
        let ey = canvas.y + (canvas.h - eh) * 0.5;
        d2d.fill_rounded(ex, ey, ew, eh, 6.0, t.card_bg());
        d2d.stroke_rounded(Rect::new(ex, ey, ew, eh), 6.0, t.divider, 1.0);
        d2d.draw_text("Spatial Canvas", Rect::new(ex, ey + 20.0, ew, 24.0), 14.5, t.title_text, crate::ui::d2d::TextStyle::new(true, TextAlign::Center, true));
        d2d.draw_ui_text("Pin existing Markdown notes or arrange freeform cards with arrows.", Rect::new(ex + 20.0, ey + 48.0, ew - 40.0, 20.0), 10.6, t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
        let b1 = Rect::new(ex + 24.0, ey + 82.0, 168.0, 30.0);
        let b2 = Rect::new(ex + 204.0, ey + 82.0, 144.0, 30.0);
        d2d.fill_rounded(b1.x, b1.y, b1.w, b1.h, 3.0, if st.is_hovered(b1) { t.control_active } else { t.control_bg });
        d2d.stroke_rounded(Rect::new(b1.x, b1.y, b1.w, b1.h), 3.0, t.settings_accent, 1.0);
        d2d.draw_ui_text("+ Add Note from Vault", Rect::new(b1.x, b1.y, b1.w, b1.h), 10.6, t.text_bright, crate::ui::d2d::TextStyle::new(true, TextAlign::Center, true));
        d2d.fill_rounded(b2.x, b2.y, b2.w, b2.h, 3.0, if st.is_hovered(b2) { t.control_active } else { t.control_bg });
        d2d.stroke_rounded(Rect::new(b2.x, b2.y, b2.w, b2.h), 3.0, t.divider, 1.0);
        d2d.draw_ui_text("+ New Text Card", Rect::new(b2.x, b2.y, b2.w, b2.h), 10.6, t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
        st.push_hit(b1, HitAction::CanvasPromptAddNote);
        st.push_hit(b2, HitAction::CanvasAddCard);
    }

    // Draw orthogonal stepped connectors beneath cards.
    let cards = st.canvas.cards.clone();
    let edges = st.canvas.edges.clone();
    for e in &edges {
        let (Some(a), Some(b)) = (cards.iter().find(|c| c.id == e.from), cards.iter().find(|c| c.id == e.to)) else {
            continue;
        };
        let x0 = to_sx(a.x + a.w);
        let y0 = to_sy(a.y + a.h * 0.5);
        let x1 = to_sx(b.x);
        let y1 = to_sy(b.y + b.h * 0.5);
        let col = t.settings_accent.with_alpha(0.75);
        if x1 >= x0 + 14.0 {
            let mx = (x0 + x1) * 0.5;
            d2d.draw_line(x0, y0, mx, y0, col, 1.5);
            d2d.draw_line(mx, y0, mx, y1, col, 1.5);
            d2d.draw_line(mx, y1, x1, y1, col, 1.5);
            d2d.draw_line(x1 - 5.5, y1 - 3.8, x1, y1, col, 1.5);
            d2d.draw_line(x1 - 5.5, y1 + 3.8, x1, y1, col, 1.5);
        } else {
            let sx = to_sx(a.x + a.w * 0.5);
            let sy = to_sy(a.y + a.h);
            let tx = to_sx(b.x + b.w * 0.5);
            let ty = to_sy(b.y);
            let my = (sy + ty) * 0.5;
            d2d.draw_line(sx, sy, sx, my, col, 1.5);
            d2d.draw_line(sx, my, tx, my, col, 1.5);
            d2d.draw_line(tx, my, tx, ty, col, 1.5);
            d2d.draw_line(tx - 3.8, ty - 5.5, tx, ty, col, 1.5);
            d2d.draw_line(tx + 3.8, ty - 5.5, tx, ty, col, 1.5);
        }
        if !e.label.is_empty() {
            let lx = (x0 + x1) * 0.5 - 24.0;
            let ly = (y0 + y1) * 0.5 - 8.0;
            d2d.fill_rounded(lx, ly, 48.0, 15.0, 7.0, t.side_bg);
            d2d.stroke_rounded(Rect::new(lx, ly, 48.0, 15.0), 7.0, t.divider, 1.0);
            d2d.draw_ui_text(&e.label, Rect::new(lx + 4.0, ly, 40.0, 15.0), 8.6, t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
        }
    }

    // Draw movable cards with accent bars, edit/color/delete controls, and right-edge link port.
    for c in &cards {
        let cr = Rect::new(to_sx(c.x), to_sy(c.y), c.w * zoom, c.h * zoom);
        let accent = active_color(&t, c.color_idx);
        let is_src = st.canvas_link_from == Some(c.id);
        let hov = st.is_hovered(cr);
        d2d.fill_rounded(cr.x, cr.y, cr.w, cr.h, 4.0, t.card_bg());
        d2d.fill_rect(cr.x + 2.0, cr.y + 1.0, (cr.w - 4.0).max(1.0), 2.5, accent);
        d2d.stroke_rounded(Rect::new(cr.x, cr.y, cr.w, cr.h), 4.0, if is_src { t.settings_accent } else if hov { t.border_focus } else { t.divider }, if is_src { 1.5 } else { 1.0 });

        let has_note = c.note_path.is_some();
        let title_r = Rect::new(cr.x + 10.0 * zoom, cr.y + 10.0 * zoom, (cr.w - (if has_note { 84.0 } else { 58.0 }) * zoom).max(20.0), 20.0 * zoom);
        d2d.draw_text(&c.title, Rect::new(title_r.x, title_r.y, title_r.w, title_r.h), (12.0 * zoom).clamp(9.0, 16.0), t.title_text, crate::ui::d2d::TextStyle::new(true, TextAlign::Left, true));
        let body_bot_pad = if has_note { 28.0 } else { 14.0 };
        if !c.body.trim().is_empty() {
            d2d.draw_ui_text(&c.body, Rect::new(cr.x + 10.0 * zoom, cr.y + 34.0 * zoom, (cr.w - 26.0 * zoom).max(20.0), (cr.h - (34.0 + body_bot_pad) * zoom).max(12.0)), (10.2 * zoom).clamp(8.0, 14.0), t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, false));
        }

        if let Some(ref np) = c.note_path {
            let md_r = Rect::new(cr.x + cr.w - 72.0 * zoom, cr.y + 10.0 * zoom, 26.0 * zoom, 15.0 * zoom);
            d2d.fill_rounded(md_r.x, md_r.y, md_r.w, md_r.h, 3.0, t.settings_accent.with_alpha(0.18));
            d2d.stroke_rounded(Rect::new(md_r.x, md_r.y, md_r.w, md_r.h), 3.0, t.settings_accent.with_alpha(0.5), 1.0);
            d2d.draw_ui_text("MD", Rect::new(md_r.x, md_r.y, md_r.w, md_r.h), (8.2 * zoom).clamp(7.0, 10.0), t.settings_accent, crate::ui::d2d::TextStyle::new(true, TextAlign::Center, true));

            let open_r = Rect::new(cr.x + 10.0 * zoom, cr.y + cr.h - 24.0 * zoom, 48.0 * zoom, 17.0 * zoom);
            let ohov = st.is_hovered(open_r);
            d2d.fill_rounded(open_r.x, open_r.y, open_r.w, open_r.h, 2.0, if ohov { t.control_active } else { t.control_bg });
            d2d.stroke_rounded(Rect::new(open_r.x, open_r.y, open_r.w, open_r.h), 2.0, if ohov { t.settings_accent } else { t.divider }, 1.0);
            d2d.draw_ui_text("Open", Rect::new(open_r.x, open_r.y, open_r.w, open_r.h), (9.0 * zoom).clamp(7.5, 11.0), t.text_bright, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
            st.push_hit(open_r, HitAction::CanvasOpenCardNote(std::path::PathBuf::from(np)));
            st.push_tip(open_r, "Open linked Markdown note");
        }

        // Bottom-right resize grip indicator
        let gx = cr.x + cr.w - 4.0;
        let gy = cr.y + cr.h - 4.0;
        d2d.draw_line(gx - 6.0, gy, gx, gy - 6.0, t.text_dim.with_alpha(0.55), 1.0);
        d2d.draw_line(gx - 2.5, gy, gx, gy - 2.5, t.text_dim.with_alpha(0.55), 1.0);

        // Color dot, Delete X
        let col_r = Rect::new(cr.x + cr.w - 42.0 * zoom, cr.y + 12.0 * zoom, 14.0 * zoom, 14.0 * zoom);
        d2d.fill_circle(col_r.x + 7.0 * zoom, col_r.y + 7.0 * zoom, 4.2 * zoom, accent);
        let del_r = Rect::new(cr.x + cr.w - 22.0 * zoom, cr.y + 10.0 * zoom, 16.0 * zoom, 16.0 * zoom);
        draw_close_x(d2d, del_r.x + 8.0 * zoom, del_r.y + 8.0 * zoom, 3.2 * zoom, if st.is_hovered(del_r) { t.text_bright } else { t.text_dim });

        // Right-edge link port dot
        let port_r = Rect::new(cr.x + cr.w - 7.0, cr.y + cr.h * 0.5 - 7.0, 14.0, 14.0);
        let phov = st.is_hovered(port_r) || is_src;
        d2d.fill_circle(port_r.x + 7.0, port_r.y + 7.0, if phov { 5.2 } else { 3.8 }, if phov { t.settings_accent } else { t.border_focus });

        st.push_hit(title_r, HitAction::CanvasEditCard(c.id));
        st.push_hit(col_r, HitAction::CanvasCycleColor(c.id));
        st.push_tip(col_r, "Cycle card color");
        st.push_hit(del_r, HitAction::CanvasDeleteCard(c.id));
        st.push_tip(del_r, "Delete card");
        st.push_hit(port_r, HitAction::CanvasStartLink(c.id));
        st.push_tip(port_r, if is_src { "Cancel link" } else { "Link arrow from this card" });
    }
    d2d.pop_clip();
}

fn subdivide_polyline(pts: &[(f32, f32)], max_len: f32) -> Vec<(f32, f32)> {
    if pts.len() < 2 {
        return pts.to_vec();
    }
    let mut out = Vec::with_capacity(pts.len() * 2);
    out.push(pts[0]);
    for win in pts.windows(2) {
        let (x0, y0) = win[0];
        let (x1, y1) = win[1];
        let dx = x1 - x0;
        let dy = y1 - y0;
        let dist = (dx * dx + dy * dy).sqrt();
        if dist > max_len {
            let steps = (dist / max_len).ceil() as usize;
            for i in 1..=steps {
                let f = i as f32 / steps as f32;
                out.push((x0 + dx * f, y0 + dy * f));
            }
        } else {
            out.push((x1, y1));
        }
    }
    out
}

fn split_polyline_by_eraser(pts: &[(f32, f32)], color: Rgba, px: f32, py: f32, r2: f32, out: &mut Vec<BoardItem>) {
    let dense = subdivide_polyline(pts, ERASE_SAMPLE_STEP);
    let mut current: Vec<(f32, f32)> = Vec::new();
    for &(x, y) in &dense {
        let dx = x - px;
        let dy = y - py;
        if dx * dx + dy * dy <= r2 {
            if current.len() >= 2 {
                out.push(BoardItem::Stroke {
                    color,
                    pts: std::mem::take(&mut current),
                });
            } else {
                current.clear();
            }
        } else {
            current.push((x, y));
        }
    }
    if current.len() >= 2 {
        out.push(BoardItem::Stroke { color, pts: current });
    }
}

fn polyline_touches_circle(pts: &[(f32, f32)], px: f32, py: f32, r2: f32) -> bool {
    if pts.len() == 1 {
        let dx = pts[0].0 - px;
        let dy = pts[0].1 - py;
        return dx * dx + dy * dy <= r2;
    }
    pts.windows(2)
        .any(|w| dist_to_seg_sq(px, py, w[0].0, w[0].1, w[1].0, w[1].1) <= r2)
}

/// Partially erases only the portion of strokes, lines, or box edges inside the eraser circle.
pub fn erase_near(items: &mut Vec<BoardItem>, px: f32, py: f32, radius: f32) -> bool {
    let r2 = radius * radius;
    let mut changed = false;
    let mut next: Vec<BoardItem> = Vec::with_capacity(items.len());

    for item in items.drain(..) {
        match item {
            BoardItem::Stroke { color, pts } => {
                if polyline_touches_circle(&pts, px, py, r2) {
                    changed = true;
                    split_polyline_by_eraser(&pts, color, px, py, r2, &mut next);
                } else {
                    next.push(BoardItem::Stroke { color, pts });
                }
            }
            BoardItem::Line { color, a, b } => {
                if dist_to_seg_sq(px, py, a.0, a.1, b.0, b.1) <= r2 {
                    changed = true;
                    split_polyline_by_eraser(&[a, b], color, px, py, r2, &mut next);
                } else {
                    next.push(BoardItem::Line { color, a, b });
                }
            }
            BoardItem::BoxRect { color, a, b } => {
                let x0 = a.0.min(b.0);
                let x1 = a.0.max(b.0);
                let y0 = a.1.min(b.1);
                let y1 = a.1.max(b.1);
                let edges = [
                    [(x0, y0), (x1, y0)],
                    [(x1, y0), (x1, y1)],
                    [(x1, y1), (x0, y1)],
                    [(x0, y1), (x0, y0)],
                ];
                let hit = edges
                    .iter()
                    .any(|e| dist_to_seg_sq(px, py, e[0].0, e[0].1, e[1].0, e[1].1) <= r2);
                if hit {
                    changed = true;
                    for edge in edges {
                        split_polyline_by_eraser(&edge, color, px, py, r2, &mut next);
                    }
                } else {
                    next.push(BoardItem::BoxRect { color, a, b });
                }
            }
        }
    }

    *items = next;
    changed
}

fn dist_to_seg_sq(px: f32, py: f32, x0: f32, y0: f32, x1: f32, y1: f32) -> f32 {
    let vx = x1 - x0;
    let vy = y1 - y0;
    let wx = px - x0;
    let wy = py - y0;
    let len2 = vx * vx + vy * vy;
    let t = if len2 <= 0.001 { 0.0 } else { (wx * vx + wy * vy) / len2 }.clamp(0.0, 1.0);
    let dx = px - (x0 + t * vx);
    let dy = py - (y0 + t * vy);
    dx * dx + dy * dy
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_eraser_splits_stroke_and_line_instead_of_deleting_all() {
        let col = Rgba::rgb(220, 180, 90);
        let mut items = vec![BoardItem::Stroke {
            color: col,
            pts: vec![(0.0, 0.0), (100.0, 0.0)],
        }];
        assert!(erase_near(&mut items, 50.0, 0.0, 12.0));
        assert_eq!(items.len(), 2, "erasing middle should split stroke into 2 segments");
        for it in &items {
            if let BoardItem::Stroke { pts, .. } = it {
                assert!(pts.iter().all(|&(x, _)| (x - 50.0).abs() > 11.5));
            } else {
                panic!("expected split Stroke");
            }
        }

        let mut line_items = vec![BoardItem::Line {
            color: col,
            a: (0.0, 0.0),
            b: (100.0, 0.0),
        }];
        assert!(erase_near(&mut line_items, 50.0, 0.0, 10.0));
        assert_eq!(line_items.len(), 2);

        let mut untouched = vec![BoardItem::Stroke {
            color: col,
            pts: vec![(0.0, 50.0), (100.0, 50.0)],
        }];
        assert!(!erase_near(&mut untouched, 50.0, 0.0, 12.0));
        assert_eq!(untouched.len(), 1);
    }

    #[test]
    fn partial_eraser_slices_only_touched_box_edge() {
        let col = Rgba::rgb(96, 174, 238);
        let mut items = vec![BoardItem::BoxRect {
            color: col,
            a: (0.0, 0.0),
            b: (100.0, 100.0),
        }];
        assert!(erase_near(&mut items, 50.0, 0.0, 10.0));
        // Top edge splits into 2 + remaining 3 intact edges = 5 stroke segments.
        assert_eq!(items.len(), 5);
    }
}

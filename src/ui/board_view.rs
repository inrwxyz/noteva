use crate::ui::d2d::{D2d, TextAlign};
use crate::ui::state::{AppState, BoardMode, HitAction, Rect};

pub fn draw(d2d: &mut D2d, st: &mut AppState, area: Rect, ambient: bool) {
    let t = st.theme.clone();
    d2d.fill_rect(area.x, area.y, area.w, area.h, if ambient { t.main_bg.with_alpha(0.76) } else { t.main_bg });

    let pad = 24.0;
    let ty = area.y + 16.0;
    d2d.draw_text(
        if st.board_mode == BoardMode::Whiteboard { "Whiteboard" } else { "Connectors Graph" },
        area.x + pad,
        ty,
        240.0,
        26.0,
        16.0,
        t.title_text,
        true,
        TextAlign::Left,
        true,
    );

    let mut rx = area.x + area.w - pad;
    let graph_r = Rect::new(rx - 68.0, ty + 2.0, 68.0, 24.0);
    rx -= 72.0;
    let wb_r = Rect::new(rx - 86.0, ty + 2.0, 86.0, 24.0);
    rx -= 96.0;

    let wb_act = st.board_mode == BoardMode::Whiteboard;
    d2d.fill_rounded(wb_r.x, wb_r.y, wb_r.w, wb_r.h, 2.0, if wb_act { t.control_active } else { t.control_bg });
    d2d.draw_ui_text("Whiteboard", wb_r.x, wb_r.y, wb_r.w, wb_r.h, 11.0, if wb_act { t.text_bright } else { t.text_muted }, wb_act, TextAlign::Center, true);
    d2d.fill_rounded(graph_r.x, graph_r.y, graph_r.w, graph_r.h, 2.0, if !wb_act { t.control_active } else { t.control_bg });
    d2d.draw_ui_text("Graph", graph_r.x, graph_r.y, graph_r.w, graph_r.h, 11.0, if !wb_act { t.text_bright } else { t.text_muted }, !wb_act, TextAlign::Center, true);
    st.push_hit(wb_r, HitAction::SetBoardMode(BoardMode::Whiteboard));
    st.push_hit(graph_r, HitAction::SetBoardMode(BoardMode::Graph));

    if wb_act {
        let clr_r = Rect::new(rx - 54.0, ty + 2.0, 54.0, 24.0);
        d2d.fill_rounded(clr_r.x, clr_r.y, clr_r.w, clr_r.h, 2.0, if st.is_hovered(clr_r) { t.control_active } else { t.control_bg });
        d2d.draw_ui_text("Clear", clr_r.x, clr_r.y, clr_r.w, clr_r.h, 11.0, t.text_muted, false, TextAlign::Center, true);
        st.push_hit(clr_r, HitAction::ClearBoard);
    }

    let canvas = Rect::new(area.x + pad, area.y + 54.0, area.w - pad * 2.0, area.h - 72.0);
    st.board_rect = canvas;
    d2d.fill_rect(canvas.x, canvas.y, canvas.w, canvas.h, t.side_bg.with_alpha(if ambient { 0.72 } else { 1.0 }));
    d2d.stroke_rect(canvas.x, canvas.y, canvas.w, canvas.h, t.divider, 1.0);

    if wb_act {
        if st.strokes.is_empty() {
            d2d.draw_ui_text("Drag to sketch story maps or outlines.", canvas.x, canvas.y, canvas.w, canvas.h, 12.0, t.text_dim, false, TextAlign::Center, true);
        }
        d2d.push_clip(canvas.x, canvas.y, canvas.w, canvas.h);
        for stroke in &st.strokes {
            for win in stroke.windows(2) {
                d2d.draw_line(
                    canvas.x + win[0].0,
                    canvas.y + win[0].1,
                    canvas.x + win[1].0,
                    canvas.y + win[1].1,
                    t.title_text,
                    2.0,
                );
            }
        }
        d2d.pop_clip();
        return;
    }

    // Obsidian-style wikilink connector graph (clickable nodes)
    let notes = st.vault.notes.clone();
    if notes.is_empty() {
        d2d.draw_ui_text("No notes in vault yet.", canvas.x, canvas.y, canvas.w, canvas.h, 12.0, t.text_dim, false, TextAlign::Center, true);
        return;
    }

    let cx = canvas.x + canvas.w * 0.5;
    let cy = canvas.y + canvas.h * 0.5;
    let rx_orb = (canvas.w * 0.34).max(70.0);
    let ry_orb = (canvas.h * 0.34).max(60.0);
    let count = notes.len();
    let mut coords: Vec<(f32, f32)> = Vec::with_capacity(count);
    for i in 0..count {
        let ang = (i as f32 / count.max(1) as f32) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
        coords.push((cx + rx_orb * ang.cos(), cy + ry_orb * ang.sin()));
    }

    // Edges first
    for (i, n) in notes.iter().enumerate() {
        for lk in &n.links {
            let low = lk.to_ascii_lowercase();
            if let Some(j) = notes.iter().position(|o| o.stem.to_ascii_lowercase() == low || o.title.to_ascii_lowercase() == low) {
                if i != j {
                    d2d.draw_line(coords[i].0, coords[i].1, coords[j].0, coords[j].1, t.title_text.with_alpha(0.35), 1.3);
                }
            }
        }
    }

    // Nodes + labels
    for (i, n) in notes.iter().enumerate() {
        let (nx, ny) = coords[i];
        let active = st.active_note.as_ref() == Some(&n.path);
        let nr = Rect::new(nx - 14.0, ny - 14.0, 28.0, 28.0);
        let hov = st.is_hovered(nr);
        if active || hov {
            d2d.stroke_circle(nx, ny, 12.0, t.title_text.with_alpha(0.5), 1.2);
        }
        d2d.fill_circle(nx, ny, if active { 7.5 } else { 5.5 }, if active { t.title_text } else { t.artist_text });
        d2d.draw_ui_text(&n.title, nx - 92.0, ny + 12.0, 184.0, 18.0, 10.5, if active || hov { t.text_bright } else { t.text_muted }, active, TextAlign::Center, true);
        st.push_hit(nr, HitAction::OpenNote(n.path.clone()));
    }
}

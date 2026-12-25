use crate::core::config::BuddyStyle;
use crate::ui::state::{AppState, HitAction, Rect, View};
use crate::ui::theme::Rgba;

pub const TOP_BAR_H: f32 = 32.0;

pub fn draw(d2d: &mut crate::ui::d2d::D2d, st: &mut AppState, win_w: f32) {
    let t = st.theme.clone();
    d2d.fill_rect(0.0, 0.0, win_w, TOP_BAR_H, t.top_bg);
    d2d.draw_line(0.0, TOP_BAR_H - 0.5, win_w, TOP_BAR_H - 0.5, t.divider, 1.0);

    // On the lock screen, hide all app icons, buddies, beat bar, and tooltips; keep only — □ ×.
    if st.locked {
        st.spec_rect = Rect::new(-200.0, -200.0, 0.0, 0.0);
        st.top_drag_max_x = (win_w - 110.0).max(120.0);
        draw_window_controls(d2d, st, win_w);
        return;
    }

    // 1. Minimal open-book Home icon
    let home_r = Rect::new(4.0, 3.0, 30.0, 26.0);
    let home_hov = st.is_hovered(home_r);
    let home_act = st.view == View::Home || home_hov;
    if home_act {
        d2d.fill_rounded(home_r.x, home_r.y, home_r.w, home_r.h, 2.0, t.control_active);
    }
    let cx = home_r.x + home_r.w * 0.5;
    let cy = home_r.y + home_r.h * 0.5;
    let anim = st.home_anim_progress();
    let spread = if let Some(p) = anim {
        2.6 * (p * std::f32::consts::PI).sin()
    } else if home_hov {
        1.4
    } else {
        0.0
    };
    if let Some(p) = anim {
        let a = (1.0 - p) * 0.65;
        let rw = 16.0 + p * 12.0;
        let rh = 12.0 + p * 10.0;
        d2d.stroke_rounded(cx - rw * 0.5, cy - rh * 0.5, rw, rh, 2.0, t.title_text.with_alpha(a), 1.1);
    }
    let ink = if home_act { t.title_text } else { t.text_muted };
    let spine = if home_act { t.text_bright } else { t.text_muted };
    let ly_top = cy - 6.0;
    let ly_bot = cy + 6.0;
    let wing = 7.5 + spread * 0.6;
    d2d.draw_line(cx, ly_top + 1.5, cx - wing, ly_top - spread * 0.3, ink, 1.5);
    d2d.draw_line(cx - wing, ly_top - spread * 0.3, cx - wing, ly_bot - spread * 0.3, ink, 1.4);
    d2d.draw_line(cx - wing, ly_bot - spread * 0.3, cx, ly_bot + 1.2, ink, 1.4);
    d2d.draw_line(cx, ly_top + 1.5, cx + wing, ly_top - spread * 0.3, t.artist_text, 1.5);
    d2d.draw_line(cx + wing, ly_top - spread * 0.3, cx + wing, ly_bot - spread * 0.3, t.artist_text, 1.4);
    d2d.draw_line(cx + wing, ly_bot - spread * 0.3, cx, ly_bot + 1.2, t.artist_text, 1.4);
    d2d.draw_line(cx, ly_top + 1.2, cx, ly_bot + 1.2, spine, 1.6);
    if home_hov || anim.is_some() {
        let line_len = 3.8 + spread * 0.4;
        d2d.draw_line(cx - wing + 2.0, cy - 1.5, cx - wing + 2.0 + line_len, cy - 1.5, spine.with_alpha(0.75), 1.0);
        d2d.draw_line(cx + 2.2, cy - 1.5, cx + 2.2 + line_len, cy - 1.5, spine.with_alpha(0.75), 1.0);
    }
    st.push_hit(home_r, HitAction::NavHome);
    st.push_tip(home_r, "Home");

    // 2. Settings gear icon
    let set_r = Rect::new(37.0, 3.0, 28.0, 26.0);
    let set_act = st.view == View::Settings || st.is_hovered(set_r);
    if set_act {
        d2d.fill_rounded(set_r.x, set_r.y, set_r.w, set_r.h, 2.0, t.control_active);
    }
    let gx = set_r.x + set_r.w * 0.5;
    let gy = set_r.y + set_r.h * 0.5;
    let gcol = if set_act { t.text_bright } else { t.text_muted };
    for i in 0..8 {
        let a = (i as f32 * 45.0).to_radians();
        d2d.draw_line(gx + a.cos() * 4.4, gy + a.sin() * 4.4, gx + a.cos() * 7.0, gy + a.sin() * 7.0, gcol, 1.9);
    }
    d2d.fill_circle(gx, gy, 5.0, gcol);
    d2d.fill_circle(gx, gy, 2.1, if set_act { t.control_active } else { t.top_bg });
    st.push_hit(set_r, HitAction::NavSettings);
    st.push_tip(set_r, "Settings");

    // 3. Focus Mode icon
    let foc_r = Rect::new(68.0, 3.0, 28.0, 26.0);
    let foc_act = st.focus_mode || st.is_hovered(foc_r);
    if foc_act {
        d2d.fill_rounded(foc_r.x, foc_r.y, foc_r.w, foc_r.h, 2.0, t.control_active);
    }
    let fx = foc_r.x + foc_r.w * 0.5;
    let fy = foc_r.y + foc_r.h * 0.5;
    let fcol = if st.focus_mode { t.title_text } else if foc_act { t.text_bright } else { t.text_muted };
    let e = 6.2;
    let leg = 3.2;
    d2d.draw_line(fx - e, fy - e, fx - e + leg, fy - e, fcol, 1.5);
    d2d.draw_line(fx - e, fy - e, fx - e, fy - e + leg, fcol, 1.5);
    d2d.draw_line(fx + e, fy - e, fx + e - leg, fy - e, fcol, 1.5);
    d2d.draw_line(fx + e, fy - e, fx + e, fy - e + leg, fcol, 1.5);
    d2d.draw_line(fx - e, fy + e, fx - e + leg, fy + e, fcol, 1.5);
    d2d.draw_line(fx - e, fy + e, fx - e, fy + e - leg, fcol, 1.5);
    d2d.draw_line(fx + e, fy + e, fx + e - leg, fy + e, fcol, 1.5);
    d2d.draw_line(fx + e, fy + e, fx + e, fy + e - leg, fcol, 1.5);
    d2d.fill_circle(fx, fy, 1.8, fcol);
    st.push_hit(foc_r, HitAction::ToggleFocus);
    st.push_tip(foc_r, "Focus Mode (F11)");

    d2d.draw_line(101.0, 8.0, 101.0, 24.0, t.divider, 1.0);

    // 4. Icon-only navigation tabs: Write, Books, Journal, Board/Graph
    let mut x = 107.0;
    let w_r = Rect::new(x, 3.0, 28.0, 26.0);
    let w_act = st.view == View::Write || st.is_hovered(w_r);
    if w_act {
        d2d.fill_rounded(w_r.x, w_r.y, w_r.w, w_r.h, 2.0, t.control_active);
    }
    let wx = w_r.x + 14.0;
    let wy = w_r.y + 13.0;
    let wc = if st.view == View::Write { t.title_text } else if w_act { t.text_bright } else { t.text_muted };
    d2d.draw_line(wx - 5.5, wy + 5.5, wx + 4.5, wy - 4.5, wc, 1.8);
    d2d.draw_line(wx - 5.5, wy + 5.5, wx - 2.0, wy + 5.5, wc, 1.3);
    d2d.draw_line(wx + 2.5, wy - 6.0, wx + 6.0, wy - 2.5, wc, 1.4);
    d2d.draw_line(wx - 5.5, wy + 7.2, wx + 6.0, wy + 7.2, wc.with_alpha(0.45), 1.0);
    st.push_hit(w_r, HitAction::NavWrite);
    st.push_tip(w_r, "Write");
    x += 31.0;

    let b_r = Rect::new(x, 3.0, 28.0, 26.0);
    let b_act = st.view == View::Books || st.is_hovered(b_r);
    if b_act {
        d2d.fill_rounded(b_r.x, b_r.y, b_r.w, b_r.h, 2.0, t.control_active);
    }
    let bx = b_r.x + 14.0;
    let by = b_r.y + 13.0;
    let bc = if st.view == View::Books { t.title_text } else if b_act { t.text_bright } else { t.text_muted };
    d2d.stroke_rect(bx - 7.0, by - 5.5, 3.8, 11.5, bc, 1.3);
    d2d.stroke_rect(bx - 2.0, by - 6.5, 3.8, 12.5, bc, 1.3);
    d2d.draw_line(bx + 3.2, by - 5.0, bx + 6.8, by + 5.5, bc, 1.5);
    d2d.draw_line(bx + 5.2, by - 5.8, bx + 8.6, by + 4.8, bc, 1.2);
    st.push_hit(b_r, HitAction::NavBooks);
    st.push_tip(b_r, "Books");
    x += 31.0;

    let j_r = Rect::new(x, 3.0, 28.0, 26.0);
    let j_act = st.view == View::Journal || st.is_hovered(j_r);
    if j_act {
        d2d.fill_rounded(j_r.x, j_r.y, j_r.w, j_r.h, 2.0, t.control_active);
    }
    let jx = j_r.x + 14.0;
    let jy = j_r.y + 13.0;
    let jc = if st.view == View::Journal { t.title_text } else if j_act { t.text_bright } else { t.text_muted };
    d2d.stroke_rounded(jx - 6.0, jy - 5.0, 12.0, 11.0, 1.5, jc, 1.3);
    d2d.draw_line(jx - 6.0, jy - 1.5, jx + 6.0, jy - 1.5, jc, 1.2);
    d2d.draw_line(jx - 3.0, jy - 7.0, jx - 3.0, jy - 4.0, jc, 1.3);
    d2d.draw_line(jx + 3.0, jy - 7.0, jx + 3.0, jy - 4.0, jc, 1.3);
    d2d.fill_circle(jx - 2.2, jy + 2.2, 1.1, jc);
    d2d.fill_circle(jx + 2.2, jy + 2.2, 1.1, jc);
    st.push_hit(j_r, HitAction::NavJournal);
    st.push_tip(j_r, "Journal");
    x += 31.0;

    if st.cfg.show_board {
        let g_r = Rect::new(x, 3.0, 28.0, 26.0);
        let g_act = st.view == View::Board || st.is_hovered(g_r);
        if g_act {
            d2d.fill_rounded(g_r.x, g_r.y, g_r.w, g_r.h, 2.0, t.control_active);
        }
        let cx_g = g_r.x + 14.0;
        let cy_g = g_r.y + 13.0;
        let gc = if st.view == View::Board { t.title_text } else if g_act { t.text_bright } else { t.text_muted };
        d2d.draw_line(cx_g - 5.0, cy_g - 3.5, cx_g + 4.5, cy_g - 4.0, gc.with_alpha(0.65), 1.1);
        d2d.draw_line(cx_g - 5.0, cy_g - 3.5, cx_g + 0.5, cy_g + 5.0, gc.with_alpha(0.65), 1.1);
        d2d.draw_line(cx_g + 4.5, cy_g - 4.0, cx_g + 0.5, cy_g + 5.0, gc.with_alpha(0.65), 1.1);
        d2d.fill_circle(cx_g - 5.0, cy_g - 3.5, 2.2, gc);
        d2d.fill_circle(cx_g + 4.5, cy_g - 4.0, 2.2, gc);
        d2d.fill_circle(cx_g + 0.5, cy_g + 5.0, 2.2, gc);
        st.push_hit(g_r, HitAction::NavBoard);
        st.push_tip(g_r, "Board & Graph");
    }

    // Right side: optional single unified companion buddy + SMTC beat visualizer + sidebar toggle
    st.spec_rect = Rect::new(-200.0, -200.0, 0.0, 0.0);
    let mut right_edge = win_w - 110.0;

    // Collapsible right inspector toggle button (available on Home and Write views).
    if matches!(st.view, View::Write | View::Home) && !st.focus_mode {
        let sp_r = Rect::new(right_edge - 28.0, 3.0, 26.0, 26.0);
        let sp_on = st.cfg.show_side_panel;
        let sp_hov = st.is_hovered(sp_r);
        if sp_on || sp_hov {
            d2d.fill_rounded(sp_r.x, sp_r.y, sp_r.w, sp_r.h, 2.0, if sp_hov { t.control_active } else { t.control_bg });
        }
        let sc = if sp_on { t.title_text } else { t.text_muted };
        d2d.stroke_rounded(sp_r.x + 6.0, sp_r.y + 6.5, 14.0, 13.0, 1.5, sc, 1.2);
        d2d.draw_line(sp_r.x + 15.0, sp_r.y + 6.5, sp_r.x + 15.0, sp_r.y + 19.5, sc, 1.2);
        if sp_on {
            d2d.fill_rect(sp_r.x + 15.5, sp_r.y + 7.5, 4.0, 11.0, sc.with_alpha(0.35));
        }
        st.push_hit(sp_r, HitAction::ToggleSidePanel);
        st.push_tip(sp_r, if sp_on { "Hide side panel" } else { "Show side panel" });
        right_edge = sp_r.x - 4.0;
    }
    let playing = st.media.playing;

    if st.cfg.smtc_enabled && playing {
        // 36-bar top-bar spectrum (display-only, hidden when idle/paused).
        let bars = st.spec_bars.len();
        let pitch = 2.8_f32;
        let bw = 1.25_f32;
        let total_w = bars as f32 * pitch;
        let sx = right_edge - total_w - 4.0;
        right_edge = sx;
        let sr = Rect::new(sx, 3.0, total_w, 26.0);
        st.spec_rect = sr;
        let base_y = 24.0;
        let max_h = 16.5;
        d2d.draw_line(
            sx,
            base_y + 0.5,
            sx + total_w - (pitch - bw),
            base_y + 0.5,
            t.vis_bar.with_alpha(0.16),
            1.0,
        );
        let denom = (bars.saturating_sub(1)).max(1) as f32;
        for (i, v) in st.spec_bars.iter().enumerate() {
            let norm = i as f32 / denom;
            let taper = 0.80 + 0.20 * (norm * std::f32::consts::PI).sin();
            let bh = (v.clamp(0.0, 1.0) * taper * max_h).max(1.0);
            d2d.fill_rect(sx + i as f32 * pitch, base_y - bh, bw, bh, t.vis_bar);
        }
        if st.media.active {
            let label = if st.media.artist.is_empty() {
                st.media.title.clone()
            } else {
                format!("{} — {}", st.media.title, st.media.artist)
            };
            st.push_tip(sr, &label);
        }
    }

    // Single merged companion slot: passive status animation (Writing, Thinking, Listening, Idle).
    let show_companion = st.cfg.buddy_enabled || st.cfg.writing_buddy_enabled;
    if show_companion {
        let cstate = st.companion_state();
        let show_write_mode = cstate == crate::ui::state::CompanionState::Writing && st.cfg.writing_buddy_enabled;
        let show_think_mode = cstate == crate::ui::state::CompanionState::Thinking && st.cfg.writing_buddy_enabled;
        let bud_w = if show_write_mode || show_think_mode { 30.0 } else { 24.0 };
        let bud_r = Rect::new(right_edge - bud_w - 6.0, 3.0, bud_w, 26.0);
        right_edge = bud_r.x;

        if show_think_mode {
            let ph = st.write_phase;
            let hcx = bud_r.x + 10.0;
            let hcy = bud_r.y + 14.0 + (ph * 0.9).sin() * 0.7;
            d2d.stroke_circle(hcx, hcy, 4.4, t.text_bright, 1.3);
            // Slightly raised gaze dots during quiet thinking pause.
            d2d.fill_circle(hcx - 1.1, hcy - 0.9, 0.85, t.text_bright);
            d2d.fill_circle(hcx + 1.5, hcy - 0.9, 0.85, t.text_bright);
            if playing && st.cfg.buddy_enabled {
                d2d.stroke_arc(hcx, hcy - 0.4, 5.5, 195.0, 150.0, t.title_text, 1.2);
                d2d.fill_rounded(hcx - 6.3, hcy - 1.6, 2.0, 3.8, 0.8, t.title_text);
                d2d.fill_rounded(hcx + 4.3, hcy - 1.6, 2.0, 3.8, 0.8, t.title_text);
            }
            // Three gentle rising thought dots beside the companion.
            for i in 0..3 {
                let s = ((ph * 1.4 - i as f32 * 0.85).sin() * 0.5 + 0.5).clamp(0.25, 1.0);
                let dx = bud_r.x + 18.0 + i as f32 * 3.8;
                let dy = bud_r.y + 11.5 - i as f32 * 2.2 - s * 1.2;
                let rad = 1.05 + i as f32 * 0.28;
                d2d.fill_circle(dx, dy, rad, t.settings_accent.with_alpha(s));
            }
            st.push_tip(
                bud_r,
                if playing {
                    "Thinking + Listening"
                } else {
                    "Thinking..."
                },
            );
        } else if show_write_mode {
            let ph = st.write_phase;
            let dx = 0.4 + (ph * 1.4).sin() * 0.4;
            let dy = (ph * 2.2).sin().abs() * 0.85;
            let hcx = bud_r.x + 8.0 + dx * 0.55;
            let hcy = bud_r.y + 11.4 + dy;
            let page_y = bud_r.y + 21.8;

            d2d.stroke_circle(hcx, hcy, 4.1, t.text_bright, 1.3);
            d2d.fill_circle(hcx - 0.8, hcy + 0.1, 0.8, t.text_bright);
            d2d.fill_circle(hcx + 1.8, hcy + 0.1, 0.8, t.text_bright);
            // Add tiny headphones on the writer when music is also playing.
            if playing && st.cfg.buddy_enabled {
                d2d.stroke_arc(hcx, hcy - 0.4, 5.2, 195.0, 150.0, t.title_text, 1.2);
                d2d.fill_rounded(hcx - 6.0, hcy - 1.6, 2.0, 3.8, 0.8, t.title_text);
                d2d.fill_rounded(hcx + 4.0, hcy - 1.6, 2.0, 3.8, 0.8, t.title_text);
            }
            let sweep = (ph * 0.95).sin().abs();
            let tip_x = bud_r.x + 14.0 + sweep * 5.8;
            let tip_y = page_y - 0.8 - (ph * 5.2).cos().abs() * 1.3;
            d2d.draw_line(bud_r.x + 3.0, page_y, bud_r.x + 24.5, page_y, t.text_dim.with_alpha(0.38), 1.0);
            d2d.draw_line(bud_r.x + 3.0, page_y, tip_x, page_y, t.title_text, 1.35);
            d2d.draw_line(tip_x, tip_y, tip_x + 4.2, tip_y - 6.6, t.title_text, 1.5);
            d2d.fill_circle(tip_x, tip_y, 0.95, t.text_bright);
            st.push_tip(
                bud_r,
                if playing {
                    "Writing + Listening"
                } else {
                    "Writing..."
                },
            );
        } else {
            let ph = st.spec_phase;
            let (dx, dy, pulse_a) = if playing {
                match st.cfg.buddy_style {
                    BuddyStyle::Nod => (0.0, (ph * 1.65).sin().abs() * 2.4 - 0.6, 0.0),
                    BuddyStyle::Sway => ((ph * 1.05).sin() * 2.3, (ph * 2.1).cos().abs() * 0.9, 0.0),
                    BuddyStyle::Bounce => (0.0, -((ph * 2.1).sin().abs() * 3.0) + 1.1, (ph * 2.1).sin().abs()),
                }
            } else {
                (0.0, 0.0, 0.0)
            };
            let hcx = bud_r.x + 12.0 + dx * 0.85;
            let hcy = bud_r.y + 14.0 + dy;
            let head_col = if playing { t.text_bright } else { t.text_muted };
            let phone_col = if playing { t.title_text } else { t.text_dim };

            if playing && pulse_a > 0.15 {
                d2d.stroke_circle(hcx, hcy, 7.6 + pulse_a * 2.8, t.title_text.with_alpha(pulse_a * 0.35), 1.0);
            }
            d2d.stroke_circle(hcx, hcy + 0.8, 5.0, head_col, 1.35);
            let ex = dx * 0.3;
            d2d.fill_circle(hcx - 1.8 + ex, hcy + 0.7, 0.9, head_col);
            d2d.fill_circle(hcx + 1.8 + ex, hcy + 0.7, 0.9, head_col);
            d2d.stroke_arc(hcx, hcy + 0.4, 6.4, 195.0, 150.0, phone_col, 1.65);
            d2d.fill_rounded(hcx - 7.8, hcy - 1.7, 2.8, 5.2, 1.2, phone_col);
            d2d.fill_rounded(hcx + 5.0, hcy - 1.7, 2.8, 5.2, 1.2, phone_col);
            if playing && st.cfg.buddy_style == BuddyStyle::Sway {
                let lift = (ph * 1.4).sin().abs() * 3.0;
                d2d.fill_circle(hcx + 7.2, hcy - 6.8 - lift, 1.2, t.artist_text.with_alpha(0.85));
            }
            let tip = if playing {
                "Companion · Listening"
            } else {
                "Companion · Idle"
            };
            st.push_tip(bud_r, tip);
        }
    }

    st.top_drag_max_x = (right_edge - 6.0).max(240.0);
    draw_window_controls(d2d, st, win_w);
}

fn draw_window_controls(d2d: &mut crate::ui::d2d::D2d, st: &mut AppState, win_w: f32) {
    let t = st.theme.clone();
    let min_r = Rect::new(win_w - 102.0, 0.0, 34.0, TOP_BAR_H);
    let max_r = Rect::new(win_w - 68.0, 0.0, 34.0, TOP_BAR_H);
    let cls_r = Rect::new(win_w - 34.0, 0.0, 34.0, TOP_BAR_H);
    if st.is_hovered(min_r) {
        d2d.fill_rect(min_r.x, min_r.y, min_r.w, min_r.h, t.control_hover);
    }
    if st.is_hovered(max_r) {
        d2d.fill_rect(max_r.x, max_r.y, max_r.w, max_r.h, t.control_hover);
    }
    if st.is_hovered(cls_r) {
        d2d.fill_rect(cls_r.x, cls_r.y, cls_r.w, cls_r.h, Rgba::rgb(178, 48, 48));
    }
    d2d.draw_line(min_r.x + 12.0, 16.0, min_r.x + 22.0, 16.0, t.text_muted, 1.2);
    d2d.stroke_rect(max_r.x + 12.0, 11.0, 10.0, 10.0, t.text_muted, 1.2);
    let ccol = if st.is_hovered(cls_r) {
        Rgba::rgb(255, 255, 255)
    } else {
        t.text_muted
    };
    d2d.draw_line(cls_r.x + 12.0, 11.0, cls_r.x + 22.0, 21.0, ccol, 1.3);
    d2d.draw_line(cls_r.x + 22.0, 11.0, cls_r.x + 12.0, 21.0, ccol, 1.3);
    st.push_hit(min_r, HitAction::WinMinimize);
    st.push_hit(max_r, HitAction::WinMaximize);
    st.push_hit(cls_r, HitAction::WinClose);
}

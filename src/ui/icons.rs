//! Minimal vector icons drawn directly with Direct2D primitives across views and cards.

use crate::core::markdown::{CalloutKind, PropValue};
use crate::core::vault::NoteKind;
use crate::ui::d2d::D2d;
use crate::ui::theme::Rgba;

pub fn draw_kind_icon(d2d: &D2d, kind: NoteKind, cx: f32, cy: f32, col: Rgba) {
    match kind {
        NoteKind::BookChapter => {
            // Open book silhouette
            d2d.draw_line(cx, cy - 3.6, cx - 5.2, cy - 4.8, col, 1.25);
            d2d.draw_line(cx - 5.2, cy - 4.8, cx - 5.2, cy + 4.0, col, 1.2);
            d2d.draw_line(cx - 5.2, cy + 4.0, cx, cy + 4.8, col, 1.2);
            d2d.draw_line(cx, cy - 3.6, cx + 5.2, cy - 4.8, col, 1.25);
            d2d.draw_line(cx + 5.2, cy - 4.8, cx + 5.2, cy + 4.0, col, 1.2);
            d2d.draw_line(cx + 5.2, cy + 4.0, cx, cy + 4.8, col, 1.2);
            d2d.draw_line(cx, cy - 3.6, cx, cy + 4.8, col, 1.15);
        }
        NoteKind::Script => {
            // Clapper / screenplay slate
            d2d.stroke_rounded(crate::ui::state::Rect::new(cx - 5.0, cy - 3.8, 10.0, 8.6), 1.0, col, 1.2);
            d2d.draw_line(cx - 5.0, cy - 1.2, cx + 5.0, cy - 1.2, col, 1.1);
            d2d.draw_line(cx - 2.6, cy - 3.8, cx - 1.0, cy - 1.2, col, 1.1);
            d2d.draw_line(cx + 1.4, cy - 3.8, cx + 3.0, cy - 1.2, col, 1.1);
        }
        NoteKind::Story => {
            // Feather / nib diamond
            d2d.draw_line(cx - 4.0, cy + 4.5, cx + 3.8, cy - 3.8, col, 1.35);
            d2d.draw_line(cx - 1.5, cy - 1.0, cx + 3.8, cy - 3.8, col, 1.1);
            d2d.draw_line(cx - 1.5, cy - 1.0, cx - 3.5, cy + 4.0, col, 1.1);
            d2d.draw_line(cx - 4.5, cy + 4.5, cx + 4.2, cy + 4.5, col.with_alpha(0.55), 1.0);
        }
        NoteKind::Journal => {
            // Calendar badge
            d2d.stroke_rounded(crate::ui::state::Rect::new(cx - 4.8, cy - 3.8, 9.6, 8.8), 1.2, col, 1.2);
            d2d.draw_line(cx - 4.8, cy - 1.0, cx + 4.8, cy - 1.0, col, 1.1);
            d2d.draw_line(cx - 2.4, cy - 5.4, cx - 2.4, cy - 2.8, col, 1.2);
            d2d.draw_line(cx + 2.4, cy - 5.4, cx + 2.4, cy - 2.8, col, 1.2);
            d2d.fill_circle(cx - 1.6, cy + 2.0, 0.9, col);
            d2d.fill_circle(cx + 1.6, cy + 2.0, 0.9, col);
        }
        NoteKind::Document | NoteKind::General => {
            // Page with folded corner & two lines
            d2d.stroke_rect(cx - 4.2, cy - 5.0, 8.4, 10.2, col, 1.2);
            d2d.draw_line(cx - 2.2, cy - 1.6, cx + 2.2, cy - 1.6, col, 1.0);
            d2d.draw_line(cx - 2.2, cy + 0.8, cx + 2.2, cy + 0.8, col, 1.0);
            d2d.draw_line(cx - 2.2, cy + 3.0, cx + 0.8, cy + 3.0, col, 1.0);
        }
    }
}

pub fn draw_callout_icon(d2d: &D2d, kind: &CalloutKind, cx: f32, cy: f32, col: Rgba) {
    match kind {
        CalloutKind::Note => {
            d2d.stroke_circle(cx, cy, 5.2, col, 1.25);
            d2d.fill_circle(cx, cy - 2.1, 0.9, col);
            d2d.draw_line(cx, cy - 0.3, cx, cy + 2.8, col, 1.3);
        }
        CalloutKind::Tip => {
            d2d.stroke_circle(cx, cy - 1.2, 3.6, col, 1.25);
            d2d.draw_line(cx - 1.8, cy + 3.2, cx + 1.8, cy + 3.2, col, 1.2);
            d2d.draw_line(cx - 1.2, cy + 4.8, cx + 1.2, cy + 4.8, col, 1.1);
        }
        CalloutKind::Important => {
            d2d.stroke_circle(cx, cy, 5.2, col, 1.25);
            d2d.draw_line(cx, cy - 2.7, cx, cy + 0.9, col, 1.4);
            d2d.fill_circle(cx, cy + 2.8, 0.95, col);
        }
        CalloutKind::Warning | CalloutKind::Caution => {
            d2d.draw_line(cx, cy - 4.8, cx - 5.2, cy + 4.2, col, 1.25);
            d2d.draw_line(cx, cy - 4.8, cx + 5.2, cy + 4.2, col, 1.25);
            d2d.draw_line(cx - 5.2, cy + 4.2, cx + 5.2, cy + 4.2, col, 1.25);
            d2d.draw_line(cx, cy - 1.4, cx, cy + 1.6, col, 1.25);
            d2d.fill_circle(cx, cy + 3.0, 0.75, col);
        }
        CalloutKind::Custom(_) => {
            d2d.fill_circle(cx, cy, 3.2, col);
        }
    }
}

pub fn draw_prop_icon(d2d: &D2d, is_tags: bool, value: &PropValue, cx: f32, cy: f32, col: Rgba) {
    if is_tags {
        // Minimal label tag silhouette
        d2d.draw_line(cx - 4.2, cy - 3.0, cx + 0.5, cy - 3.0, col, 1.15);
        d2d.draw_line(cx + 0.5, cy - 3.0, cx + 4.4, cy, col, 1.15);
        d2d.draw_line(cx + 4.4, cy, cx + 0.5, cy + 3.0, col, 1.15);
        d2d.draw_line(cx + 0.5, cy + 3.0, cx - 4.2, cy + 3.0, col, 1.15);
        d2d.draw_line(cx - 4.2, cy + 3.0, cx - 4.2, cy - 3.0, col, 1.15);
        d2d.fill_circle(cx - 1.8, cy, 0.85, col);
        return;
    }
    match value {
        PropValue::Date(_) => draw_kind_icon(d2d, NoteKind::Journal, cx, cy, col),
        PropValue::Bool(b) => {
            d2d.stroke_rounded(crate::ui::state::Rect::new(cx - 4.2, cy - 4.2, 8.4, 8.4), 1.4, col, 1.1);
            if *b {
                d2d.draw_line(cx - 2.2, cy + 0.2, cx - 0.4, cy + 2.1, col, 1.2);
                d2d.draw_line(cx - 0.4, cy + 2.1, cx + 2.4, cy - 2.0, col, 1.2);
            }
        }
        PropValue::Number(_) => {
            d2d.draw_line(cx - 1.6, cy - 3.6, cx - 2.4, cy + 3.6, col, 1.1);
            d2d.draw_line(cx + 1.8, cy - 3.6, cx + 1.0, cy + 3.6, col, 1.1);
            d2d.draw_line(cx - 3.6, cy, cx + 3.4, cy, col, 1.1);
        }
        PropValue::List(_) => {
            for dy in [-2.6, 0.0, 2.6] {
                d2d.fill_circle(cx - 3.0, cy + dy, 0.85, col);
                d2d.draw_line(cx - 0.8, cy + dy, cx + 3.8, cy + dy, col, 1.0);
            }
        }
        PropValue::Text(_) => {
            d2d.draw_line(cx - 3.8, cy - 2.4, cx + 3.8, cy - 2.4, col, 1.1);
            d2d.draw_line(cx - 3.8, cy + 0.2, cx + 2.8, cy + 0.2, col, 1.1);
            d2d.draw_line(cx - 3.8, cy + 2.8, cx + 1.2, cy + 2.8, col, 1.1);
        }
    }
}

pub fn draw_sliders_icon(d2d: &D2d, cx: f32, cy: f32, col: Rgba) {
    d2d.draw_line(cx - 5.5, cy - 3.6, cx + 5.5, cy - 3.6, col, 1.2);
    d2d.draw_line(cx - 5.5, cy, cx + 5.5, cy, col, 1.2);
    d2d.draw_line(cx - 5.5, cy + 3.6, cx + 5.5, cy + 3.6, col, 1.2);
    d2d.fill_circle(cx - 2.0, cy - 3.6, 1.6, col);
    d2d.fill_circle(cx + 2.2, cy, 1.6, col);
    d2d.fill_circle(cx - 1.2, cy + 3.6, 1.6, col);
}

pub fn draw_chat_icon(d2d: &D2d, cx: f32, cy: f32, col: Rgba) {
    d2d.stroke_rounded(crate::ui::state::Rect::new(cx - 5.2, cy - 4.0, 10.4, 7.2), 1.6, col, 1.2);
    d2d.draw_line(cx - 2.0, cy + 3.2, cx - 3.8, cy + 5.4, col, 1.15);
    d2d.draw_line(cx - 3.8, cy + 5.4, cx + 0.4, cy + 3.2, col, 1.15);
}

pub fn draw_check_box(
    d2d: &D2d,
    r: crate::ui::state::Rect,
    checked: bool,
    colors: (Rgba, Rgba, Rgba),
) {
    let (accent, border, tick) = colors;
    if checked {
        d2d.fill_rounded(r.x, r.y, r.w, r.h, 2.0, accent);
        d2d.draw_line(r.x + r.w * 0.22, r.y + r.h * 0.52, r.x + r.w * 0.43, r.y + r.h * 0.74, tick, 1.45);
        d2d.draw_line(r.x + r.w * 0.43, r.y + r.h * 0.74, r.x + r.w * 0.79, r.y + r.h * 0.28, tick, 1.45);
    } else {
        d2d.stroke_rounded(crate::ui::state::Rect::new(r.x + 0.5, r.y + 0.5, r.w - 1.0, r.h - 1.0), 2.0, border, 1.2);
    }
}

pub fn draw_close_x(d2d: &D2d, cx: f32, cy: f32, half: f32, col: Rgba) {
    d2d.draw_line(cx - half, cy - half, cx + half, cy + half, col, 1.2);
    d2d.draw_line(cx + half, cy - half, cx - half, cy + half, col, 1.2);
}

use crate::core::config::{BgStyle, BuddyStyle, FlowFeedbackStyle};
use crate::core::sync::SyncStatus;
use crate::integrations::discord_rpc::RpcMode;
use crate::ui::d2d::{D2d, TextAlign};
use crate::ui::state::{AppState, HitAction, InputFocus, Rect, SettingsTab};
use crate::ui::theme::{get_theme, Rgba, FONT_NAMES, THEME_NAMES};

fn clip_rect(clip: Rect, r: Rect) -> Option<Rect> {
    let x0 = r.x.max(clip.x);
    let y0 = r.y.max(clip.y);
    let x1 = (r.x + r.w).min(clip.x + clip.w);
    let y1 = (r.y + r.h).min(clip.y + clip.h);
    if x1 > x0 && y1 > y0 { Some(Rect::new(x0, y0, x1 - x0, y1 - y0)) } else { None }
}

fn push_clipped(st: &mut AppState, clip: Rect, r: Rect, act: HitAction) {
    if let Some(v) = clip_rect(clip, r) {
        st.push_hit(v, act);
    }
}

fn draw_toggle(d2d: &mut D2d, st: &mut AppState, clip: Rect, row: (f32, f32, f32), labels: (&str, &str), on: bool, act: HitAction) {
    let (x, y, w) = row;
    let (title, sub) = labels;
    let t = st.theme.clone();
    let row_r = Rect::new(x - 4.0, y - 2.0, w + 8.0, 38.0);
    if clip_rect(clip, row_r).map(|c| st.is_hovered(c)).unwrap_or(false) {
        d2d.fill_rounded(row_r.x, row_r.y, row_r.w, row_r.h, 2.0, t.hover_row_bg);
    }
    d2d.draw_ui_text(title, Rect::new(x, y, w - 50.0, 18.0), 12.0, t.text_bright, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
    d2d.draw_ui_text(sub, Rect::new(x, y + 17.0, w - 50.0, 16.0), 10.5, t.text_dim, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
    let sr = Rect::new(x + w - 36.0, y + 7.0, 34.0, 18.0);
    d2d.fill_rounded(sr.x, sr.y, sr.w, sr.h, 2.0, if on { t.settings_accent } else { t.control_hover });
    let kx = if on { sr.x + 19.0 } else { sr.x + 3.0 };
    d2d.fill_rect(kx, sr.y + 3.0, 12.0, 12.0, if on { t.main_bg } else { t.text_muted });
    // Entire row is clickable so toggles respond reliably without pixel-hunting the knob.
    push_clipped(st, clip, row_r, act);
    d2d.draw_line(x, y + 40.0, x + w, y + 40.0, t.divider, 1.0);
}

fn draw_tab_icon(d2d: &D2d, tab: SettingsTab, cx: f32, cy: f32, col: Rgba) {
    match tab {
        SettingsTab::Appearance => {
            d2d.stroke_circle(cx, cy, 5.2, col, 1.2);
            d2d.fill_circle(cx - 1.8, cy - 1.2, 1.0, col);
            d2d.fill_circle(cx + 1.8, cy - 1.0, 1.0, col);
            d2d.fill_circle(cx + 0.2, cy + 2.1, 1.0, col);
        }
        SettingsTab::Typography => {
            d2d.draw_line(cx - 4.5, cy - 4.5, cx + 4.5, cy - 4.5, col, 1.3);
            d2d.draw_line(cx, cy - 4.5, cx, cy + 5.0, col, 1.3);
            d2d.draw_line(cx - 2.4, cy + 5.0, cx + 2.4, cy + 5.0, col, 1.1);
        }
        SettingsTab::Writing => {
            d2d.draw_line(cx - 4.5, cy + 4.5, cx + 4.0, cy - 4.0, col, 1.4);
            d2d.draw_line(cx - 4.5, cy + 4.5, cx - 1.8, cy + 4.5, col, 1.1);
            d2d.draw_line(cx - 4.5, cy + 6.0, cx + 4.5, cy + 6.0, col.with_alpha(0.55), 1.0);
        }
        SettingsTab::LocalAi => {
            crate::ui::ai_composer::draw_ai_spark_icon(d2d, cx, cy, 5.2, col);
        }
        SettingsTab::Vault => {
            d2d.stroke_rect(cx - 5.5, cy - 3.0, 11.0, 7.8, col, 1.2);
            d2d.draw_line(cx - 5.5, cy - 3.0, cx - 1.2, cy - 5.0, col, 1.2);
            d2d.draw_line(cx - 1.2, cy - 5.0, cx + 1.0, cy - 3.0, col, 1.2);
        }
        SettingsTab::MusicSync => {
            d2d.stroke_arc((cx, cy + 0.4), 4.8, 195.0, 150.0, col, 1.3);
            d2d.fill_rounded(cx - 5.8, cy - 0.8, 2.2, 4.2, 0.8, col);
            d2d.fill_rounded(cx + 3.6, cy - 0.8, 2.2, 4.2, 0.8, col);
        }
        SettingsTab::Discord => {
            d2d.stroke_rounded(Rect::new(cx - 5.4, cy - 3.8, 10.8, 7.6), 2.2, col, 1.2);
            d2d.fill_circle(cx - 2.0, cy, 1.0, col);
            d2d.fill_circle(cx + 2.0, cy, 1.0, col);
        }
        SettingsTab::SyncBackup => {
            d2d.stroke_arc((cx, cy), 4.8, 30.0, 130.0, col, 1.25);
            d2d.stroke_arc((cx, cy), 4.8, 210.0, 130.0, col, 1.25);
            d2d.fill_circle(cx, cy, 1.3, col);
        }
        SettingsTab::Security => {
            d2d.draw_lock_icon(cx, cy + 0.5, true, col);
        }
        SettingsTab::About => {
            d2d.stroke_circle(cx, cy, 5.2, col, 1.2);
            d2d.fill_circle(cx, cy - 2.3, 0.9, col);
            d2d.draw_line(cx, cy - 0.4, cx, cy + 3.0, col, 1.3);
        }
    }
}

fn draw_input_box(
    d2d: &mut D2d,
    st: &mut AppState,
    clip: Rect,
    row: (f32, f32, f32),
    field: (&str, &str, bool),
    act: HitAction,
) {
    let (x, y, w) = row;
    let (value, placeholder, focused) = field;
    let t = st.theme.clone();
    let ir = Rect::new(x, y, w, 28.0);
    d2d.fill_rect(ir.x, ir.y, ir.w, ir.h, t.control_bg);
    d2d.stroke_rect(ir.x, ir.y, ir.w, ir.h, if focused { t.title_text } else { t.divider }, 1.0);
    let caret = if focused && (st.caret_blink_at.elapsed().as_millis() / 530).is_multiple_of(2) { "|" } else { "" };
    let disp = if value.is_empty() && !focused {
        placeholder.to_string()
    } else {
        format!("{value}{caret}")
    };
    d2d.draw_ui_text(&disp, Rect::new(ir.x + 10.0, ir.y, ir.w - 20.0, ir.h), 11.2, if value.is_empty() && !focused { t.text_dim } else { t.text_bright }, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
    push_clipped(st, clip, ir, act);
}

pub fn draw(d2d: &mut D2d, st: &mut AppState, area: Rect, ambient: bool) {
    let t = st.theme.clone();
    d2d.fill_rect(
        area.x,
        area.y,
        area.w,
        area.h,
        if ambient { t.main_bg.with_alpha(0.84) } else { t.main_bg },
    );

    let rail_w = 152.0;
    d2d.fill_rect(area.x, area.y, rail_w, area.h, if ambient { t.rail_bg.with_alpha(0.88) } else { t.rail_bg });
    d2d.draw_line(area.x + rail_w - 0.5, area.y, area.x + rail_w - 0.5, area.y + area.h, t.divider, 1.0);

    let back_r = Rect::new(area.x + 8.0, area.y + 10.0, rail_w - 16.0, 28.0);
    let bhov = st.is_hovered(back_r);
    d2d.fill_rounded(back_r.x, back_r.y, back_r.w, back_r.h, 2.0, if bhov { t.control_active } else { t.control_bg.with_alpha(0.55) });
    if bhov {
        d2d.stroke_rounded(Rect::new(back_r.x, back_r.y, back_r.w, back_r.h), 2.0, t.border_focus, 1.0);
    }
    let ax = back_r.x + 14.0;
    let ay = back_r.y + back_r.h * 0.5;
    d2d.draw_line(ax + 4.0, ay, ax - 3.5, ay, t.text_bright, 1.3);
    d2d.draw_line(ax - 3.5, ay, ax, ay - 3.5, t.text_bright, 1.3);
    d2d.draw_line(ax - 3.5, ay, ax, ay + 3.5, t.text_bright, 1.3);
    d2d.draw_ui_text("Back", Rect::new(back_r.x + 24.0, back_r.y, back_r.w - 30.0, back_r.h), 11.4, t.text_bright, crate::ui::d2d::TextStyle::new(true, TextAlign::Left, true));
    st.push_hit(back_r, HitAction::NavBack);

    let tabs = [
        (SettingsTab::Appearance, "Appearance"),
        (SettingsTab::Typography, "Typography"),
        (SettingsTab::Writing, "Writing Tools"),
        (SettingsTab::LocalAi, "Local AI"),
        (SettingsTab::Vault, "Vault & Trash"),
        (SettingsTab::MusicSync, "Music Sync"),
        (SettingsTab::Discord, "Discord RPC"),
        (SettingsTab::SyncBackup, "Sync & Backup"),
        (SettingsTab::Security, "Lock & Security"),
        (SettingsTab::About, "About"),
    ];
    let mut ty = area.y + 46.0;
    for (tab, lbl) in tabs {
        let rr = Rect::new(area.x + 8.0, ty, rail_w - 16.0, 28.0);
        let active = st.settings_tab == tab;
        if active {
            d2d.fill_rect(rr.x, rr.y, rr.w, rr.h, t.control_active);
            d2d.fill_rect(rr.x, rr.y + 5.0, 2.5, rr.h - 10.0, t.settings_accent);
        } else if st.is_hovered(rr) {
            d2d.fill_rect(rr.x, rr.y, rr.w, rr.h, t.hover_row_bg);
        }
        let col = if active { t.text_bright } else { t.text_muted };
        draw_tab_icon(d2d, tab, rr.x + 15.0, rr.y + 14.0, if active { t.title_text } else { t.text_dim });
        d2d.draw_ui_text(lbl, Rect::new(rr.x + 28.0, rr.y, rr.w - 32.0, rr.h), 11.2, col, crate::ui::d2d::TextStyle::new(active, TextAlign::Left, true));
        st.push_hit(rr, HitAction::SettingsTab(tab));
        ty += 29.0;
    }

    let clip = Rect::new(area.x + rail_w, area.y, area.w - rail_w, area.h);
    let trash_items = if st.settings_tab == SettingsTab::Vault {
        st.vault.list_trash()
    } else {
        Vec::new()
    };
    let content_h: f32 = match st.settings_tab {
        SettingsTab::Appearance => 560.0,
        SettingsTab::Typography => 430.0,
        SettingsTab::Writing => 640.0,
        SettingsTab::LocalAi => 520.0 + st.ai.models().len() as f32 * 34.0,
        SettingsTab::Vault => 480.0 + (st.cfg.external_folders.len() + trash_items.len()) as f32 * 34.0,
        SettingsTab::MusicSync => 290.0,
        SettingsTab::Discord => 340.0,
        SettingsTab::SyncBackup => 538.0,
        SettingsTab::Security => 320.0,
        SettingsTab::About => 200.0,
    };
    st.settings_max_scroll = (content_h - clip.h).max(0.0);
    st.scroll_settings = st.scroll_settings.clamp(0.0, st.settings_max_scroll);

    let cx = clip.x + 28.0;
    let cw = (clip.w - 56.0).clamp(200.0, 640.0);
    let mut y = clip.y + 22.0 - st.scroll_settings;

    d2d.push_clip(clip.x, clip.y, clip.w, clip.h);
    match st.settings_tab {
        SettingsTab::Appearance => {
            d2d.draw_text("Appearance", Rect::new(cx, y, cw, 26.0), 17.0, t.text_bright, crate::ui::d2d::TextStyle::new(true, TextAlign::Left, true));
            y += 34.0;
            d2d.draw_ui_text("Theme", Rect::new(cx, y, cw, 18.0), 11.5, t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
            y += 22.0;

            let col_w = (cw - 10.0) * 0.5;
            for (i, nm) in THEME_NAMES.iter().enumerate() {
                let col = i % 2;
                let row = i / 2;
                let rx = cx + col as f32 * (col_w + 10.0);
                let ry = y + row as f32 * 34.0;
                let r = Rect::new(rx, ry, col_w, 28.0);
                let p = get_theme(nm);
                let active = st.cfg.theme_name == *nm;
                d2d.fill_rounded(r.x, r.y, r.w, r.h, 2.0, if active { t.control_active } else { t.control_bg });
                if active {
                    d2d.stroke_rounded(Rect::new(r.x, r.y, r.w, r.h), 2.0, t.border_focus, 1.0);
                }
                d2d.fill_rect(r.x + 8.0, r.y + 7.0, 14.0, 14.0, p.main_bg);
                d2d.fill_rect(r.x + 22.0, r.y + 7.0, 10.0, 14.0, p.title_text);
                d2d.draw_ui_text(nm, Rect::new(r.x + 40.0, r.y, r.w - 48.0, r.h), 11.5, if active { t.text_bright } else { t.text_muted }, crate::ui::d2d::TextStyle::new(active, TextAlign::Left, true));
                push_clipped(st, clip, r, HitAction::SetTheme((*nm).to_string()));
            }
            y += THEME_NAMES.len().div_ceil(2) as f32 * 34.0 + 16.0;

            d2d.draw_ui_text("Background style", Rect::new(cx, y, cw, 18.0), 11.5, t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
            y += 24.0;
            let modes = [
                (BgStyle::Standard, "Standard"),
                (BgStyle::Horizon, "Horizon"),
                (BgStyle::Glow, "Glow"),
                (BgStyle::Palette, "Palette"),
            ];
            let mw = (cw - 24.0) / 4.0;
            for (i, (m, lbl)) in modes.iter().enumerate() {
                let r = Rect::new(cx + i as f32 * (mw + 8.0), y, mw, 28.0);
                let active = st.cfg.bg_style == *m;
                d2d.fill_rounded(r.x, r.y, r.w, r.h, 2.0, if active { t.control_active } else { t.control_bg });
                d2d.draw_ui_text(lbl, Rect::new(r.x, r.y, r.w, r.h), 11.5, if active { t.text_bright } else { t.text_muted }, crate::ui::d2d::TextStyle::new(active, TextAlign::Center, true));
                push_clipped(st, clip, r, HitAction::SetBgStyle(*m));
            }
            y += 46.0;

            draw_toggle(d2d, st, clip, (cx, y, cw), ("Rounded window corners", "Enable Windows 11 rounded corner preference"), st.cfg.rounded_corners, HitAction::ToggleRounded);
            y += 50.0;
            d2d.draw_ui_text(&format!("Interface scale: {}%", (st.cfg.ui_scale * 100.0).round() as i32), Rect::new(cx, y, cw - 90.0, 26.0), 12.0, t.text_bright, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
            let m_r = Rect::new(cx + cw - 76.0, y, 34.0, 26.0);
            let p_r = Rect::new(cx + cw - 36.0, y, 34.0, 26.0);
            d2d.fill_rounded(m_r.x, m_r.y, m_r.w, m_r.h, 2.0, t.control_bg);
            d2d.fill_rounded(p_r.x, p_r.y, p_r.w, p_r.h, 2.0, t.control_bg);
            d2d.draw_ui_text("-", Rect::new(m_r.x, m_r.y, m_r.w, m_r.h), 14.0, t.text_bright, crate::ui::d2d::TextStyle::new(true, TextAlign::Center, true));
            d2d.draw_ui_text("+", Rect::new(p_r.x, p_r.y, p_r.w, p_r.h), 14.0, t.text_bright, crate::ui::d2d::TextStyle::new(true, TextAlign::Center, true));
            push_clipped(st, clip, m_r, HitAction::AdjScale(-1));
            push_clipped(st, clip, p_r, HitAction::AdjScale(1));
        }
        SettingsTab::Typography => {
            d2d.draw_text("Typography", Rect::new(cx, y, cw, 26.0), 17.0, t.text_bright, crate::ui::d2d::TextStyle::new(true, TextAlign::Left, true));
            y += 34.0;
            let fw = (cw - 24.0) / 4.0;
            for (i, nm) in FONT_NAMES.iter().enumerate() {
                let col = i % 4;
                let row = i / 4;
                let r = Rect::new(cx + col as f32 * (fw + 8.0), y + row as f32 * 36.0, fw, 28.0);
                let active = st.cfg.font_family == *nm;
                d2d.fill_rounded(r.x, r.y, r.w, r.h, 2.0, if active { t.control_active } else { t.control_bg });
                if active {
                    d2d.stroke_rounded(Rect::new(r.x, r.y, r.w, r.h), 2.0, t.border_focus, 1.0);
                }
                if let Some(fmt) = d2d.format_with_family(nm, 11.2, crate::ui::d2d::FontSpec::new(active, false, false, TextAlign::Center, true)) {
                    let wide: Vec<u16> = nm.encode_utf16().collect();
                    unsafe {
                        d2d.brush.SetColor(&if active { t.text_bright } else { t.text_muted }.d2d());
                        d2d.rt.DrawText(
                            &wide,
                            &fmt,
                            &windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F {
                                left: r.x + 4.0,
                                top: r.y,
                                right: r.x + r.w - 4.0,
                                bottom: r.y + r.h,
                            },
                            &d2d.brush,
                            windows::Win32::Graphics::Direct2D::D2D1_DRAW_TEXT_OPTIONS_CLIP,
                            windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
                        );
                    }
                }
                push_clipped(st, clip, r, HitAction::SetFont((*nm).to_string()));
            }
            y += FONT_NAMES.len().div_ceil(4) as f32 * 36.0 + 18.0;
            d2d.draw_ui_text(&format!("Editor font size: {:.0} px", st.cfg.editor_font_size), Rect::new(cx, y, cw - 90.0, 26.0), 12.0, t.text_bright, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
            let m_r = Rect::new(cx + cw - 76.0, y, 34.0, 26.0);
            let p_r = Rect::new(cx + cw - 36.0, y, 34.0, 26.0);
            d2d.fill_rounded(m_r.x, m_r.y, m_r.w, m_r.h, 2.0, t.control_bg);
            d2d.fill_rounded(p_r.x, p_r.y, p_r.w, p_r.h, 2.0, t.control_bg);
            d2d.draw_ui_text("-", Rect::new(m_r.x, m_r.y, m_r.w, m_r.h), 14.0, t.text_bright, crate::ui::d2d::TextStyle::new(true, TextAlign::Center, true));
            d2d.draw_ui_text("+", Rect::new(p_r.x, p_r.y, p_r.w, p_r.h), 14.0, t.text_bright, crate::ui::d2d::TextStyle::new(true, TextAlign::Center, true));
            push_clipped(st, clip, m_r, HitAction::AdjFontSize(-1));
            push_clipped(st, clip, p_r, HitAction::AdjFontSize(1));
            y += 42.0;

            // Live font preview card rendered in the currently selected typeface & size.
            let pr = Rect::new(cx, y, cw, 112.0);
            d2d.fill_rounded(pr.x, pr.y, pr.w, pr.h, 2.0, t.card_bg());
            d2d.stroke_rounded(Rect::new(pr.x, pr.y, pr.w, pr.h), 2.0, t.divider, 1.0);
            d2d.draw_ui_text(&format!("PREVIEW  ·  {}  ·  {:.0}px", st.cfg.font_family, st.cfg.editor_font_size), Rect::new(pr.x + 14.0, pr.y + 10.0, pr.w - 28.0, 16.0), 9.5, t.text_dim, crate::ui::d2d::TextStyle::new(true, TextAlign::Left, true));
            let sample = "Quiet pages turn raw thoughts into clear writing.\nThe quick brown fox jumps over the lazy dog — 0123456789.";
            let sample_wide: Vec<u16> = sample.encode_utf16().collect();
            if let Some(layout) = d2d.create_layout(&sample_wide, pr.w - 28.0, 74.0, st.cfg.editor_font_size, false, false) {
                d2d.draw_layout(&layout, pr.x + 14.0, pr.y + 34.0, t.text_bright);
            }
        }
        SettingsTab::Writing => {
            d2d.draw_text("Writing Tools", Rect::new(cx, y, cw, 26.0), 17.0, t.text_bright, crate::ui::d2d::TextStyle::new(true, TextAlign::Left, true));
            y += 36.0;
            draw_toggle(d2d, st, clip, (cx, y, cw), ("Spellcheck (Windows built-in)", "Underline misspelled words; right-click or press Tab for suggestions"), st.cfg.spellcheck_enabled, HitAction::ToggleSpellcheck);
            y += 50.0;
            let active_lang = st.spell.active_language().to_string();
            let lang_lbl = format!("Spellcheck language: {active_lang}");
            d2d.draw_ui_text(&lang_lbl, Rect::new(cx, y, cw - 120.0, 26.0), 11.5, t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
            let lr = Rect::new(cx + cw - 114.0, y, 112.0, 26.0);
            d2d.fill_rounded(lr.x, lr.y, lr.w, lr.h, 2.0, t.control_bg);
            d2d.draw_ui_text("Switch Language", Rect::new(lr.x, lr.y, lr.w, lr.h), 10.5, t.text_bright, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
            push_clipped(st, clip, lr, HitAction::CycleSpellLang);
            y += 42.0;

            draw_toggle(d2d, st, clip, (cx, y, cw), ("Live Preview while editing", "Show formatted Markdown blocks in Write mode; click any block to edit raw text"), st.cfg.live_preview_edit, HitAction::ToggleLivePreview);
            y += 50.0;
            draw_toggle(d2d, st, clip, (cx, y, cw), ("Smart templates & Tab suggestions", "Seed starters in vault/templates/ and show inline next-section hints"), st.cfg.templates_enabled, HitAction::ToggleTemplates);
            y += 50.0;
            let tr = Rect::new(cx, y, 152.0, 26.0);
            d2d.fill_rounded(tr.x, tr.y, tr.w, tr.h, 2.0, t.control_bg);
            d2d.draw_ui_text("Open Templates Folder", Rect::new(tr.x, tr.y, tr.w, tr.h), 10.8, t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
            push_clipped(st, clip, tr, HitAction::OpenTemplatesFolder);
            y += 42.0;

            draw_toggle(d2d, st, clip, (cx, y, cw), ("Show chapter progress", "Display Done progress bars on book cards, side panel, and Graph"), st.cfg.show_chapter_progress, HitAction::ToggleChapterProgress);
            y += 50.0;
            d2d.draw_ui_text(&format!("Chapter word goal: {} words", st.cfg.book_word_goal), Rect::new(cx, y, cw - 90.0, 26.0), 12.0, t.text_bright, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
            let m_r = Rect::new(cx + cw - 76.0, y, 34.0, 26.0);
            let p_r = Rect::new(cx + cw - 36.0, y, 34.0, 26.0);
            d2d.fill_rounded(m_r.x, m_r.y, m_r.w, m_r.h, 2.0, t.control_bg);
            d2d.fill_rounded(p_r.x, p_r.y, p_r.w, p_r.h, 2.0, t.control_bg);
            d2d.draw_ui_text("-", Rect::new(m_r.x, m_r.y, m_r.w, m_r.h), 14.0, t.text_bright, crate::ui::d2d::TextStyle::new(true, TextAlign::Center, true));
            d2d.draw_ui_text("+", Rect::new(p_r.x, p_r.y, p_r.w, p_r.h), 14.0, t.text_bright, crate::ui::d2d::TextStyle::new(true, TextAlign::Center, true));
            push_clipped(st, clip, m_r, HitAction::AdjWordGoal(-100));
            push_clipped(st, clip, p_r, HitAction::AdjWordGoal(100));
            y += 46.0;

            draw_toggle(d2d, st, clip, (cx, y, cw), ("Chat / Flow Mode", "Show Chat input mode in editor toolbar (auto-formats entries offline)"), st.cfg.flow_enabled, HitAction::ToggleFlowEnabled);
            y += 48.0;
            d2d.draw_ui_text("Flow feedback style", Rect::new(cx, y, cw, 18.0), 11.2, t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
            y += 22.0;
            let sw = (cw - 16.0) / 3.0;
            for (i, (fs, flbl)) in [
                (FlowFeedbackStyle::Pulse, "Pulse Only"),
                (FlowFeedbackStyle::Quotes, "Quotes"),
                (FlowFeedbackStyle::Nudges, "Micro-Nudges"),
            ]
            .iter()
            .enumerate()
            {
                let r = Rect::new(cx + i as f32 * (sw + 8.0), y, sw, 26.0);
                let act = st.cfg.flow_style == *fs;
                d2d.fill_rounded(r.x, r.y, r.w, r.h, 2.0, if act { t.control_active } else { t.control_bg });
                d2d.draw_ui_text(flbl, Rect::new(r.x, r.y, r.w, r.h), 10.8, if act { t.text_bright } else { t.text_muted }, crate::ui::d2d::TextStyle::new(act, TextAlign::Center, true));
                push_clipped(st, clip, r, HitAction::SetFlowStyle(*fs));
            }
            y += 36.0;
            d2d.draw_ui_text("Thinking pulse speed", Rect::new(cx, y, cw, 18.0), 11.2, t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
            y += 22.0;
            for (i, (ms, mlbl)) in [(420u32, "Fast"), (650u32, "Normal"), (900u32, "Calm")].iter().enumerate() {
                let r = Rect::new(cx + i as f32 * (sw + 8.0), y, sw, 26.0);
                let act = st.cfg.flow_speed_ms == *ms;
                d2d.fill_rounded(r.x, r.y, r.w, r.h, 2.0, if act { t.control_active } else { t.control_bg });
                d2d.draw_ui_text(mlbl, Rect::new(r.x, r.y, r.w, r.h), 10.8, if act { t.text_bright } else { t.text_muted }, crate::ui::d2d::TextStyle::new(act, TextAlign::Center, true));
                push_clipped(st, clip, r, HitAction::SetFlowSpeed(*ms));
            }
            y += 36.0;
            d2d.draw_ui_text("Side cue fade duration", Rect::new(cx, y, cw, 18.0), 11.2, t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
            y += 22.0;
            for (i, (ms, mlbl)) in [(2000u32, "2s"), (3200u32, "3.2s"), (5000u32, "5s")].iter().enumerate() {
                let r = Rect::new(cx + i as f32 * (sw + 8.0), y, sw, 26.0);
                let act = st.cfg.flow_fade_ms == *ms;
                d2d.fill_rounded(r.x, r.y, r.w, r.h, 2.0, if act { t.control_active } else { t.control_bg });
                d2d.draw_ui_text(mlbl, Rect::new(r.x, r.y, r.w, r.h), 10.8, if act { t.text_bright } else { t.text_muted }, crate::ui::d2d::TextStyle::new(act, TextAlign::Center, true));
                push_clipped(st, clip, r, HitAction::SetFlowFade(*ms));
            }
        }
        SettingsTab::Vault => {
            d2d.draw_text("Vault & Trash", Rect::new(cx, y, cw, 26.0), 17.0, t.text_bright, crate::ui::d2d::TextStyle::new(true, TextAlign::Left, true));
            y += 36.0;
            d2d.draw_ui_text("Active Markdown vault folder", Rect::new(cx, y, cw, 18.0), 11.5, t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
            y += 22.0;
            d2d.fill_rect(cx, y, cw, 30.0, t.control_bg);
            d2d.draw_ui_text(&st.vault.root.to_string_lossy(), Rect::new(cx + 10.0, y, cw - 20.0, 30.0), 11.0, t.text_bright, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
            y += 38.0;
            let b0 = Rect::new(cx, y, 108.0, 28.0);
            let b1 = Rect::new(cx + 116.0, y, 128.0, 28.0);
            let b2 = Rect::new(cx + 252.0, y, 96.0, 28.0);
            d2d.fill_rounded(b0.x, b0.y, b0.w, b0.h, 2.0, t.control_active);
            d2d.fill_rounded(b1.x, b1.y, b1.w, b1.h, 2.0, t.control_bg);
            d2d.fill_rounded(b2.x, b2.y, b2.w, b2.h, 2.0, t.control_bg);
            d2d.draw_ui_text("Open Folder", Rect::new(b0.x, b0.y, b0.w, b0.h), 11.0, t.text_bright, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
            d2d.draw_ui_text("Change Vault Folder", Rect::new(b1.x, b1.y, b1.w, b1.h), 11.0, t.text_bright, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
            d2d.draw_ui_text("Reload Vault", Rect::new(b2.x, b2.y, b2.w, b2.h), 11.0, t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
            push_clipped(st, clip, b0, HitAction::OpenVaultFolder);
            push_clipped(st, clip, b1, HitAction::ChangeVaultDir);
            push_clipped(st, clip, b2, HitAction::ReloadVault);
            y += 44.0;
            draw_toggle(d2d, st, clip, (cx, y, cw), ("Show Board & Connectors icon", "Display the Whiteboard and Graph tab in the top bar"), st.cfg.show_board, HitAction::ToggleShowBoard);
            y += 48.0;
            draw_toggle(d2d, st, clip, (cx, y, cw), ("Auto-detect Markdown files", "Automatically scan linked external folders for .md files"), st.cfg.auto_detect_external_md, HitAction::ToggleAutoDetectExternal);
            y += 54.0;

            d2d.draw_ui_text("External Markdown Folders", Rect::new(cx, y, cw - 110.0, 22.0), 12.0, t.text_bright, crate::ui::d2d::TextStyle::new(true, TextAlign::Left, true));
            let add_f = Rect::new(cx + cw - 96.0, y, 94.0, 22.0);
            d2d.fill_rounded(add_f.x, add_f.y, add_f.w, add_f.h, 2.0, t.control_active);
            d2d.draw_ui_text("+ Add Folder", Rect::new(add_f.x, add_f.y, add_f.w, add_f.h), 10.5, t.text_bright, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
            push_clipped(st, clip, add_f, HitAction::AddExternalFolder);
            y += 24.0;
            d2d.draw_ui_text("Linked folders auto-detect .md files for reading/writing (password locking applies only to your main vault).", Rect::new(cx, y, cw, 16.0), 10.0, t.text_dim, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
            y += 22.0;
            if st.cfg.external_folders.is_empty() {
                d2d.draw_ui_text("No external folders linked.", Rect::new(cx, y, cw, 20.0), 10.8, t.text_dim, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
                y += 28.0;
            } else {
                let ext_folders = st.cfg.external_folders.clone();
                for (i, fp) in ext_folders.iter().enumerate() {
                    let rr = Rect::new(cx, y, cw, 30.0);
                    d2d.fill_rounded(rr.x, rr.y, rr.w, rr.h, 2.0, t.control_bg);
                    d2d.draw_ui_text(&format!("{}  ·  Read/Write", fp.to_string_lossy()), Rect::new(rr.x + 10.0, rr.y, rr.w - 86.0, rr.h), 10.8, t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
                    let rm_r = Rect::new(rr.x + rr.w - 68.0, rr.y + 4.0, 62.0, 22.0);
                    d2d.fill_rounded(rm_r.x, rm_r.y, rm_r.w, rm_r.h, 2.0, t.control_hover);
                    d2d.draw_ui_text("Remove", Rect::new(rm_r.x, rm_r.y, rm_r.w, rm_r.h), 10.2, t.artist_text, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
                    push_clipped(st, clip, rm_r, HitAction::RemoveExternalFolder(i));
                    y += 34.0;
                }
                y += 8.0;
            }

            d2d.draw_ui_text(&format!("Trash ({})", trash_items.len()), Rect::new(cx, y, cw - 110.0, 22.0), 12.0, t.text_bright, crate::ui::d2d::TextStyle::new(true, TextAlign::Left, true));
            if !trash_items.is_empty() {
                let er = Rect::new(cx + cw - 92.0, y, 90.0, 22.0);
                d2d.fill_rounded(er.x, er.y, er.w, er.h, 2.0, t.control_bg);
                d2d.draw_ui_text("Empty Trash", Rect::new(er.x, er.y, er.w, er.h), 10.5, t.artist_text, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
                push_clipped(st, clip, er, HitAction::EmptyTrash);
            }
            y += 28.0;
            if trash_items.is_empty() {
                d2d.draw_ui_text("Deleted notes and books appear here for recovery.", Rect::new(cx, y, cw, 20.0), 11.0, t.text_dim, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
            } else {
                for item in trash_items {
                    let rr = Rect::new(cx, y, cw, 30.0);
                    d2d.fill_rect(rr.x, rr.y, rr.w, rr.h, t.control_bg);
                    let tag = if item.is_book { "Book" } else { "Note" };
                    d2d.draw_ui_text(&format!("{} · {tag} · {}", item.display_name, item.deleted_at), Rect::new(rr.x + 10.0, rr.y, rr.w - 86.0, rr.h), 11.0, t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
                    let res_r = Rect::new(rr.x + rr.w - 68.0, rr.y + 4.0, 62.0, 22.0);
                    d2d.fill_rounded(res_r.x, res_r.y, res_r.w, res_r.h, 2.0, t.control_active);
                    d2d.draw_ui_text("Restore", Rect::new(res_r.x, res_r.y, res_r.w, res_r.h), 10.5, t.text_bright, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
                    push_clipped(st, clip, res_r, HitAction::RestoreTrashItem(item.id));
                    y += 34.0;
                }
            }
        }
        SettingsTab::MusicSync => {
            d2d.draw_text("Music Sync", Rect::new(cx, y, cw, 26.0), 17.0, t.text_bright, crate::ui::d2d::TextStyle::new(true, TextAlign::Left, true));
            y += 36.0;
            draw_toggle(d2d, st, clip, (cx, y, cw), ("Top-bar SMTC beat indicator", "Sync playback state with the active Windows media session"), st.cfg.smtc_enabled, HitAction::ToggleSmtcEnabled);
            y += 50.0;
            draw_toggle(d2d, st, clip, (cx, y, cw), ("Companion headphone mode", "Show dancing headphones in the single companion slot when music plays"), st.cfg.buddy_enabled, HitAction::ToggleBuddyEnabled);
            y += 50.0;
            draw_toggle(d2d, st, clip, (cx, y, cw), ("Companion writing mode", "Switch that same slot to the live pen animation while typing"), st.cfg.writing_buddy_enabled, HitAction::ToggleWritingBuddyEnabled);
            y += 48.0;
            d2d.draw_ui_text("Companion groove style", Rect::new(cx, y, cw, 18.0), 11.5, t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
            y += 24.0;
            let bmodes = [
                (BuddyStyle::Nod, "Nod"),
                (BuddyStyle::Sway, "Sway"),
                (BuddyStyle::Bounce, "Bounce"),
            ];
            let bmw = (cw - 16.0) / 3.0;
            for (i, (m, lbl)) in bmodes.iter().enumerate() {
                let r = Rect::new(cx + i as f32 * (bmw + 8.0), y, bmw, 28.0);
                let active = st.cfg.buddy_style == *m;
                d2d.fill_rounded(r.x, r.y, r.w, r.h, 2.0, if active { t.control_active } else { t.control_bg });
                if active {
                    d2d.stroke_rounded(Rect::new(r.x, r.y, r.w, r.h), 2.0, t.border_focus, 1.0);
                }
                d2d.draw_ui_text(lbl, Rect::new(r.x, r.y, r.w, r.h), 11.0, if active { t.text_bright } else { t.text_muted }, crate::ui::d2d::TextStyle::new(active, TextAlign::Center, true));
                push_clipped(st, clip, r, HitAction::SetBuddyStyle(*m));
            }
        }
        SettingsTab::Discord => {
            d2d.draw_text("Discord Rich Presence", Rect::new(cx, y, cw, 26.0), 17.0, t.text_bright, crate::ui::d2d::TextStyle::new(true, TextAlign::Left, true));
            y += 36.0;
            draw_toggle(d2d, st, clip, (cx, y, cw), ("Show status on Discord", "Broadcast active Noteva activity over the local Discord desktop pipe"), st.cfg.discord_rpc_enabled, HitAction::ToggleRpcEnabled);
            y += 50.0;
            d2d.draw_ui_text("Status detail", Rect::new(cx, y, cw, 18.0), 11.5, t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
            y += 24.0;
            let modes = [
                (RpcMode::Minimal, "Minimal"),
                (RpcMode::Book, "Book Title"),
                (RpcMode::Full, "Book + Chapter"),
            ];
            let mw = (cw - 16.0) / 3.0;
            for (i, (m, lbl)) in modes.iter().enumerate() {
                let r = Rect::new(cx + i as f32 * (mw + 8.0), y, mw, 28.0);
                let active = st.cfg.discord_rpc_mode == *m;
                d2d.fill_rounded(r.x, r.y, r.w, r.h, 2.0, if active { t.control_active } else { t.control_bg });
                if active {
                    d2d.stroke_rounded(Rect::new(r.x, r.y, r.w, r.h), 2.0, t.border_focus, 1.0);
                }
                d2d.draw_ui_text(lbl, Rect::new(r.x, r.y, r.w, r.h), 11.0, if active { t.text_bright } else { t.text_muted }, crate::ui::d2d::TextStyle::new(active, TextAlign::Center, true));
                push_clipped(st, clip, r, HitAction::SetRpcMode(*m));
            }
            y += 44.0;
            draw_toggle(d2d, st, clip, (cx, y, cw), ("Animated writing dots", "Cycle Writing / Writing. / Writing.. / Writing... while drafting"), st.cfg.discord_rpc_animated, HitAction::ToggleRpcAnimated);
            y += 52.0;
            d2d.draw_ui_text("Custom Client ID override (optional)", Rect::new(cx, y, cw, 18.0), 11.5, t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
            d2d.draw_ui_text("Built-in Noteva Discord app is active by default.", Rect::new(cx, y + 17.0, cw, 16.0), 10.5, t.text_dim, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
            y += 38.0;
            draw_input_box(d2d, st, clip, (cx, y, cw.min(340.0)), (&st.cfg.discord_client_id.clone(), "Leave blank for built-in ID", st.input_focus == InputFocus::RpcClientId), HitAction::FocusRpcClientId);
        }
        SettingsTab::SyncBackup => {
            d2d.draw_text("Sync & Backup", Rect::new(cx, y, cw, 26.0), 17.0, t.text_bright, crate::ui::d2d::TextStyle::new(true, TextAlign::Left, true));
            y += 32.0;
            let status_txt = match &st.sync_status {
                SyncStatus::Idle => if st.sync_dirty { "Status: Pending local changes" } else { "Status: Ready" },
                SyncStatus::Syncing(m) => m.as_str(),
                SyncStatus::Synced(m) => m.as_str(),
                SyncStatus::Error(e) => e.as_str(),
            };
            d2d.draw_ui_text(status_txt, Rect::new(cx, y, cw - 110.0, 24.0), 11.0, t.title_text, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
            let sn_r = Rect::new(cx + cw - 98.0, y, 98.0, 24.0);
            d2d.fill_rounded(sn_r.x, sn_r.y, sn_r.w, sn_r.h, 2.0, if st.is_hovered(sn_r) { t.settings_accent } else { t.control_active });
            d2d.draw_ui_text("Sync Now", Rect::new(sn_r.x, sn_r.y, sn_r.w, sn_r.h), 10.8, if st.is_hovered(sn_r) { t.main_bg } else { t.text_bright }, crate::ui::d2d::TextStyle::new(true, TextAlign::Center, true));
            push_clipped(st, clip, sn_r, HitAction::SyncNow);
            y += 34.0;

            // Google Drive / Desktop Backup Folder
            d2d.draw_ui_text("Google Drive / Local Backup Folder", Rect::new(cx, y, cw, 18.0), 12.0, t.text_bright, crate::ui::d2d::TextStyle::new(true, TextAlign::Left, true));
            d2d.draw_ui_text("Point at a Google Drive for Desktop folder to save encrypted .noteva archives or synced copies.", Rect::new(cx, y + 17.0, cw, 16.0), 10.5, t.text_dim, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
            y += 38.0;
            let gd_txt = st
                .cfg
                .gdrive_backup_dir
                .as_ref()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_else(|| "Not selected".to_string());
            d2d.fill_rect(cx, y, cw, 28.0, t.control_bg);
            d2d.draw_ui_text(&gd_txt, Rect::new(cx + 10.0, y, cw - 20.0, 28.0), 11.0, t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
            y += 34.0;
            let mut gx = cx;
            let pick_r = Rect::new(gx, y, 104.0, 26.0);
            d2d.fill_rounded(pick_r.x, pick_r.y, pick_r.w, pick_r.h, 2.0, t.control_bg);
            d2d.draw_ui_text("Pick Folder", Rect::new(pick_r.x, pick_r.y, pick_r.w, pick_r.h), 10.8, t.text_bright, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
            push_clipped(st, clip, pick_r, HitAction::PickGDriveFolder);
            gx += 112.0;
            if st.cfg.gdrive_backup_dir.is_some() {
                let enc_r = Rect::new(gx, y, 132.0, 26.0);
                let cp_r = Rect::new(gx + 140.0, y, 102.0, 26.0);
                let cl_r = Rect::new(gx + 250.0, y, 64.0, 26.0);
                d2d.fill_rounded(enc_r.x, enc_r.y, enc_r.w, enc_r.h, 2.0, t.control_active);
                d2d.fill_rounded(cp_r.x, cp_r.y, cp_r.w, cp_r.h, 2.0, t.control_bg);
                d2d.fill_rounded(cl_r.x, cl_r.y, cl_r.w, cl_r.h, 2.0, t.control_bg);
                d2d.draw_ui_text("Backup Encrypted", Rect::new(enc_r.x, enc_r.y, enc_r.w, enc_r.h), 10.8, t.text_bright, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
                d2d.draw_ui_text("Copy Plain", Rect::new(cp_r.x, cp_r.y, cp_r.w, cp_r.h), 10.8, t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
                d2d.draw_ui_text("Clear", Rect::new(cl_r.x, cl_r.y, cl_r.w, cl_r.h), 10.8, t.text_dim, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
                push_clipped(st, clip, enc_r, HitAction::BackupGDriveNow(true));
                push_clipped(st, clip, cp_r, HitAction::BackupGDriveNow(false));
                push_clipped(st, clip, cl_r, HitAction::ClearGDriveFolder);
                y += 30.0;
                d2d.draw_ui_text("Copy Plain is unencrypted. Auto backup on close only runs encrypted while unlocked.", Rect::new(cx, y, cw, 15.0), 9.8, t.text_dim, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
            }
            y += 26.0;
            d2d.draw_line(cx, y, cx + cw, y, t.divider, 1.0);
            y += 14.0;

            // Manual single-file archive export / restore
            d2d.draw_ui_text("Single Encrypted Archive (.noteva)", Rect::new(cx, y, cw, 18.0), 12.0, t.text_bright, crate::ui::d2d::TextStyle::new(true, TextAlign::Left, true));
            y += 24.0;
            let ex_r = Rect::new(cx, y, 144.0, 26.0);
            let rs_r = Rect::new(cx + 152.0, y, 134.0, 26.0);
            d2d.fill_rounded(ex_r.x, ex_r.y, ex_r.w, ex_r.h, 2.0, t.control_active);
            d2d.fill_rounded(rs_r.x, rs_r.y, rs_r.w, rs_r.h, 2.0, t.control_bg);
            d2d.draw_ui_text("Export Encrypted", Rect::new(ex_r.x, ex_r.y, ex_r.w, ex_r.h), 10.8, t.text_bright, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
            d2d.draw_ui_text("Restore Backup", Rect::new(rs_r.x, rs_r.y, rs_r.w, rs_r.h), 10.8, t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
            push_clipped(st, clip, ex_r, HitAction::PromptExportBackup);
            push_clipped(st, clip, rs_r, HitAction::PickRestoreBackup);
            y += 42.0;
            d2d.draw_line(cx, y, cx + cw, y, t.divider, 1.0);
            y += 14.0;

            // Optional GitHub CLI sync
            draw_toggle(d2d, st, clip, (cx, y, cw), ("GitHub CLI sync (optional)", "Uses local git / gh CLI on demand — never stores tokens inside Noteva"), st.cfg.github_sync_enabled, HitAction::ToggleGitHubSync);
            y += 48.0;
            let probe_lbl = if !st.gh_probe.checked {
                "CLI status: click Check CLI"
            } else if !st.gh_probe.git_available {
                "git not detected"
            } else if !st.gh_probe.gh_available {
                "git ready · gh CLI not installed"
            } else if st.gh_probe.active_account.is_empty() {
                "git + gh ready · not signed in"
            } else {
                "Active gh CLI account"
            };
            d2d.draw_ui_text(&if st.gh_probe.active_account.is_empty() { probe_lbl.to_string() } else { format!("{probe_lbl}: {}", st.gh_probe.active_account) }, Rect::new(cx, y, cw - 110.0, 22.0), 10.8, t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
            let chk_r = Rect::new(cx + cw - 92.0, y, 90.0, 22.0);
            d2d.fill_rounded(chk_r.x, chk_r.y, chk_r.w, chk_r.h, 2.0, t.control_bg);
            d2d.draw_ui_text("Check CLI", Rect::new(chk_r.x, chk_r.y, chk_r.w, chk_r.h), 10.5, t.text_bright, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
            push_clipped(st, clip, chk_r, HitAction::ProbeGitHub);
            y += 28.0;

            let hw = (cw - 10.0) * 0.5;
            d2d.draw_ui_text("Repo (owner/name)", Rect::new(cx, y, hw, 15.0), 10.2, t.text_dim, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
            d2d.draw_ui_text("Expected gh account (optional)", Rect::new(cx + hw + 10.0, y, hw, 15.0), 10.2, t.text_dim, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
            y += 17.0;
            draw_input_box(d2d, st, clip, (cx, y, hw), (&st.cfg.github_repo.clone(), "owner/private-notes", st.input_focus == InputFocus::GitHubRepo), HitAction::FocusGitHubRepo);
            draw_input_box(d2d, st, clip, (cx + hw + 10.0, y, hw), (&st.cfg.github_account.clone(), "username", st.input_focus == InputFocus::GitHubAccount), HitAction::FocusGitHubAccount);
            y += 38.0;
            draw_toggle(d2d, st, clip, (cx, y, cw), ("Auto-sync on app close", "Run background backup/sync once when exiting if notes changed"), st.cfg.sync_on_close, HitAction::ToggleSyncOnClose);
            y += 48.0;
            let sy_r = Rect::new(cx, y, 114.0, 26.0);
            d2d.fill_rounded(sy_r.x, sy_r.y, sy_r.w, sy_r.h, 2.0, t.control_active);
            d2d.draw_ui_text("Sync GitHub Now", Rect::new(sy_r.x, sy_r.y, sy_r.w, sy_r.h), 10.8, t.text_bright, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
            push_clipped(st, clip, sy_r, HitAction::SyncGitHubNow);
        }
        SettingsTab::Security => {
            d2d.draw_text("Lock & Security", Rect::new(cx, y, cw, 26.0), 17.0, t.text_bright, crate::ui::d2d::TextStyle::new(true, TextAlign::Left, true));
            y += 34.0;
            let locked_cfg = st.cfg.vault_lock_hash.is_some();
            d2d.draw_ui_text(if locked_cfg { "App password lock is enabled." } else { "App password lock is off." }, Rect::new(cx, y, cw, 20.0), 12.0, t.text_bright, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
            let enc_n = st.vault.encrypted_book_count();
            d2d.draw_ui_text(&format!("{enc_n} encrypted book(s) on disk (AES-256-GCM). Lock individual books from their ⋮ menu."), Rect::new(cx, y + 20.0, cw, 18.0), 10.5, t.text_dim, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
            y += 48.0;
            let mut bx = cx;
            let b_set = Rect::new(bx, y, 134.0, 28.0);
            d2d.fill_rounded(b_set.x, b_set.y, b_set.w, b_set.h, 2.0, t.control_bg);
            d2d.draw_ui_text(if locked_cfg { "Change Password" } else { "Set Password" }, Rect::new(b_set.x, b_set.y, b_set.w, b_set.h), 11.0, t.text_bright, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
            push_clipped(st, clip, b_set, if locked_cfg { HitAction::PromptChangeLock } else { HitAction::PromptSetLock });
            bx += 142.0;
            if locked_cfg {
                let b_lk = Rect::new(bx, y, 88.0, 28.0);
                d2d.fill_rounded(b_lk.x, b_lk.y, b_lk.w, b_lk.h, 2.0, t.control_bg);
                d2d.draw_ui_text("Lock Now", Rect::new(b_lk.x, b_lk.y, b_lk.w, b_lk.h), 11.0, t.title_text, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
                push_clipped(st, clip, b_lk, HitAction::LockNow);
                bx += 96.0;
                let b_rm = Rect::new(bx, y, 108.0, 28.0);
                d2d.fill_rounded(b_rm.x, b_rm.y, b_rm.w, b_rm.h, 2.0, t.control_bg);
                d2d.draw_ui_text("Remove Lock", Rect::new(b_rm.x, b_rm.y, b_rm.w, b_rm.h), 11.0, t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
                push_clipped(st, clip, b_rm, HitAction::RemoveLock);
            }
            y += 48.0;
            d2d.draw_line(cx, y, cx + cw, y, t.divider, 1.0);
            y += 18.0;
            let lock_lbl = if st.cfg.auto_lock_minutes == 0 {
                "Idle auto-lock: Off (manual only)".to_string()
            } else {
                format!("Idle auto-lock: {} min", st.cfg.auto_lock_minutes)
            };
            d2d.draw_ui_text(&lock_lbl, Rect::new(cx, y, cw - 90.0, 26.0), 12.0, t.text_bright, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
            let m_r = Rect::new(cx + cw - 76.0, y, 34.0, 26.0);
            let p_r = Rect::new(cx + cw - 36.0, y, 34.0, 26.0);
            d2d.fill_rounded(m_r.x, m_r.y, m_r.w, m_r.h, 2.0, t.control_bg);
            d2d.fill_rounded(p_r.x, p_r.y, p_r.w, p_r.h, 2.0, t.control_bg);
            d2d.draw_ui_text("-", Rect::new(m_r.x, m_r.y, m_r.w, m_r.h), 14.0, t.text_bright, crate::ui::d2d::TextStyle::new(true, TextAlign::Center, true));
            d2d.draw_ui_text("+", Rect::new(p_r.x, p_r.y, p_r.w, p_r.h), 14.0, t.text_bright, crate::ui::d2d::TextStyle::new(true, TextAlign::Center, true));
            push_clipped(st, clip, m_r, HitAction::AdjAutoLockMinutes(-5));
            push_clipped(st, clip, p_r, HitAction::AdjAutoLockMinutes(5));
        }
        SettingsTab::LocalAi => {
            use crate::integrations::local_llm::{AiThinkLevel, LlmServerStatus};
            d2d.draw_text("Local AI", Rect::new(cx, y, cw, 26.0), 17.0, t.text_bright, crate::ui::d2d::TextStyle::new(true, TextAlign::Left, true));
            y += 30.0;
            d2d.draw_ui_text("Strict loopback connector (127.0.0.1 only). Zero cloud APIs and zero bundled model bloat.", Rect::new(cx, y, cw, 18.0), 10.8, t.text_dim, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
            y += 28.0;

            draw_toggle(d2d, st, clip, (cx, y, cw), ("Enable Local AI", "Default Off — hides the AI side tab completely when turned Off"), st.cfg.local_ai_enabled, HitAction::ToggleLocalAiEnabled);
            y += 50.0;
            draw_toggle(d2d, st, clip, (cx, y, cw), ("Auto-start Ollama when needed", "Automatically launches local ollama.exe serve in the background if offline"), st.cfg.local_ai_autostart, HitAction::ToggleLocalAiAutostart);
            y += 52.0;

            d2d.draw_ui_text("Loopback server URL", Rect::new(cx, y, cw, 16.0), 11.2, t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
            y += 20.0;
            let url_w = (cw - 122.0).max(120.0);
            let url_val = st.cfg.local_ai_url.clone();
            draw_input_box(d2d, st, clip, (cx, y, url_w), (&url_val, "http://127.0.0.1:11434", st.input_focus == InputFocus::LocalAiUrl), HitAction::FocusLocalAiUrl);
            let det_r = Rect::new(cx + url_w + 8.0, y, 114.0, 28.0);
            let dhov = clip_rect(clip, det_r).map(|c| st.is_hovered(c)).unwrap_or(false);
            d2d.fill_rounded(det_r.x, det_r.y, det_r.w, det_r.h, 6.0, if dhov { t.control_active } else { t.control_bg });
            d2d.stroke_rounded(Rect::new(det_r.x, det_r.y, det_r.w, det_r.h), 6.0, t.border_focus, 1.0);
            d2d.draw_ui_text("Detect Models", Rect::new(det_r.x, det_r.y, det_r.w, det_r.h), 10.8, t.text_bright, crate::ui::d2d::TextStyle::new(true, TextAlign::Center, true));
            push_clipped(st, clip, det_r, HitAction::ProbeLocalAi);
            y += 36.0;

            let (status_txt, status_col) = if st.ai.installing_ollama {
                ("Installing Ollama via winget (takes a minute)…".to_string(), t.settings_accent)
            } else if st.ai.starting_server {
                ("Starting Ollama in background…".to_string(), t.settings_accent)
            } else if st.ai.pulling {
                let pct = st.ai.pull_pct.map(|p| format!(" ({}%)", (p * 100.0).round() as u32)).unwrap_or_default();
                (format!("Downloading {}{pct}…", st.ai.pull_status), t.settings_accent)
            } else {
                match &st.ai.status {
                    LlmServerStatus::Unknown => ("Not checked yet — click Detect Models.".to_string(), t.text_dim),
                    LlmServerStatus::Checking => ("Checking 127.0.0.1…".to_string(), t.settings_accent),
                    LlmServerStatus::Online(mods) if mods.is_empty() => ("Server online, no models installed yet.".to_string(), t.inline_color("amber")),
                    LlmServerStatus::Online(mods) => (format!("Connected · {} model(s) detected", mods.len()), t.inline_color("green")),
                    LlmServerStatus::Offline if st.ai.ollama_found => ("Offline — Ollama is installed on this PC and ready to start.".to_string(), t.text_muted),
                    LlmServerStatus::Offline => ("Ollama not installed — use 1-Click Setup for quick install.".to_string(), t.text_muted),
                    LlmServerStatus::Error(e) => (e.clone(), Rgba::rgb(232, 108, 108)),
                }
            };
            d2d.draw_ui_text(&status_txt, Rect::new(cx, y, cw, 18.0), 10.6, status_col, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
            y += 24.0;
            if matches!(st.ai.status, LlmServerStatus::Offline | LlmServerStatus::Unknown) && !st.ai.starting_server && !st.ai.installing_ollama {
                if st.ai.ollama_found {
                    let br = Rect::new(cx, y, 148.0, 26.0);
                    d2d.fill_rounded(br.x, br.y, br.w, br.h, 6.0, t.settings_accent);
                    d2d.draw_ui_text("Start Ollama", br, 10.6, t.main_bg, crate::ui::d2d::TextStyle::new(true, TextAlign::Center, true));
                    push_clipped(st, clip, br, HitAction::StartOllamaServer);
                } else {
                    let setup_r = Rect::new(cx, y, 198.0, 26.0);
                    d2d.fill_rounded(setup_r.x, setup_r.y, setup_r.w, setup_r.h, 6.0, t.settings_accent);
                    d2d.draw_ui_text("1-Click Setup (winget)", setup_r, 10.4, t.main_bg, crate::ui::d2d::TextStyle::new(true, TextAlign::Center, true));
                    push_clipped(st, clip, setup_r, HitAction::InstallOllamaOneClick);
                    let dl_r = Rect::new(cx + 206.0, y, 146.0, 26.0);
                    d2d.fill_rounded(dl_r.x, dl_r.y, dl_r.w, dl_r.h, 6.0, t.control_bg);
                    d2d.stroke_rounded(dl_r, 6.0, t.divider, 1.0);
                    d2d.draw_ui_text("Download manually", dl_r, 10.0, t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
                    push_clipped(st, clip, dl_r, HitAction::OpenOllamaDownload);
                }
                y += 36.0;
            } else if matches!(st.ai.status, LlmServerStatus::Online(ref mods) if mods.is_empty()) && !st.ai.pulling {
                let dl = Rect::new(cx, y, 198.0, 26.0);
                d2d.fill_rounded(dl.x, dl.y, dl.w, dl.h, 6.0, t.settings_accent);
                d2d.draw_ui_text("Install qwen3.5:2b (2.7 GB)", dl, 10.4, t.main_bg, crate::ui::d2d::TextStyle::new(true, TextAlign::Center, true));
                push_clipped(st, clip, dl, HitAction::PullStarterModel);
                let cp = Rect::new(cx + 206.0, y, 134.0, 26.0);
                d2d.fill_rounded(cp.x, cp.y, cp.w, cp.h, 6.0, t.control_bg);
                d2d.stroke_rounded(cp, 6.0, t.divider, 1.0);
                d2d.draw_ui_text("Copy pull command", cp, 10.0, t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
                push_clipped(st, clip, cp, HitAction::CopyPullCommand);
                let stop = Rect::new(cx + 348.0, y, 92.0, 26.0);
                d2d.fill_rounded(stop.x, stop.y, stop.w, stop.h, 6.0, t.control_bg);
                d2d.stroke_rounded(stop, 6.0, t.divider, 1.0);
                d2d.draw_ui_text("Stop Ollama", stop, 10.0, t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
                push_clipped(st, clip, stop, HitAction::StopOllamaServer);
                y += 36.0;
            } else if matches!(st.ai.status, LlmServerStatus::Online(_)) {
                let stop = Rect::new(cx, y, 112.0, 24.0);
                d2d.fill_rounded(stop.x, stop.y, stop.w, stop.h, 6.0, t.control_bg);
                d2d.stroke_rounded(stop, 6.0, t.divider, 1.0);
                d2d.draw_ui_text("Stop Ollama", stop, 10.0, t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Center, true));
                push_clipped(st, clip, stop, HitAction::StopOllamaServer);
                y += 34.0;
            } else {
                y += 8.0;
            }

            d2d.draw_ui_text("Default thinking level", Rect::new(cx, y, cw, 18.0), 11.2, t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
            y += 22.0;
            let tw = (cw - 16.0) / 3.0;
            for (i, lvl) in [AiThinkLevel::Fast, AiThinkLevel::Think, AiThinkLevel::Deep].into_iter().enumerate() {
                let r = Rect::new(cx + i as f32 * (tw + 8.0), y, tw, 28.0);
                let active = st.cfg.local_ai_think == lvl;
                d2d.fill_rounded(r.x, r.y, r.w, r.h, 6.0, if active { t.control_active } else { t.control_bg });
                if active {
                    d2d.stroke_rounded(Rect::new(r.x, r.y, r.w, r.h), 6.0, t.settings_accent, 1.0);
                }
                d2d.draw_ui_text(lvl.label(), Rect::new(r.x, r.y, r.w, r.h), 11.2, if active { t.text_bright } else { t.text_muted }, crate::ui::d2d::TextStyle::new(active, TextAlign::Center, true));
                push_clipped(st, clip, r, HitAction::AiSetThink(lvl));
            }
            y += 42.0;

            let models: Vec<String> = st.ai.models().to_vec();
            d2d.draw_ui_text("Installed models", Rect::new(cx, y, cw, 18.0), 11.2, t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
            y += 22.0;
            if models.is_empty() {
                d2d.draw_ui_text("No local models detected yet.", Rect::new(cx, y, cw, 22.0), 10.6, t.text_dim, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
            } else {
                for m in models {
                    let active = st.cfg.local_ai_model == m;
                    let mr = Rect::new(cx, y, cw, 28.0);
                    d2d.fill_rounded(mr.x, mr.y, mr.w, mr.h, 6.0, if active { t.control_active } else { t.control_bg });
                    if active {
                        d2d.stroke_rounded(Rect::new(mr.x, mr.y, mr.w, mr.h), 6.0, t.settings_accent, 1.0);
                    }
                    d2d.draw_ui_text(&m, Rect::new(mr.x + 10.0, mr.y, mr.w - 72.0, mr.h), 11.0, if active { t.text_bright } else { t.text_muted }, crate::ui::d2d::TextStyle::new(active, TextAlign::Left, true));
                    if active {
                        d2d.draw_ui_text("Selected", Rect::new(mr.x + mr.w - 64.0, mr.y, 56.0, mr.h), 9.8, t.settings_accent, crate::ui::d2d::TextStyle::new(true, TextAlign::Right, true));
                    }
                    push_clipped(st, clip, mr, HitAction::AiSelectModel(m));
                    y += 34.0;
                }
            }
        }
        SettingsTab::About => {
            d2d.draw_text("About Noteva", Rect::new(cx, y, cw, 26.0), 17.0, t.text_bright, crate::ui::d2d::TextStyle::new(true, TextAlign::Left, true));
            y += 34.0;
            d2d.draw_ui_text(concat!("Version ", env!("CARGO_PKG_VERSION")), Rect::new(cx, y, cw, 20.0), 12.0, t.text_bright, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
            y += 24.0;
            d2d.draw_ui_text("Offline desktop writing, journaling, and book-drafting app using Markdown files.", Rect::new(cx, y, cw, 20.0), 11.5, t.text_muted, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
            y += 24.0;
            d2d.draw_ui_text("Built with Rust, Win32, Direct2D, and DirectWrite.", Rect::new(cx, y, cw, 20.0), 11.5, t.text_dim, crate::ui::d2d::TextStyle::new(false, TextAlign::Left, true));
        }
    }
    d2d.pop_clip();
}

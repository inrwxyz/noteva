use crate::core::config::{BgStyle, BuddyStyle};
use crate::integrations::discord_rpc::RpcMode;
use crate::ui::d2d::{D2d, TextAlign};
use crate::ui::state::{AppState, HitAction, InputFocus, Rect, SettingsTab};
use crate::ui::theme::{get_theme, FONT_NAMES, THEME_NAMES};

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

fn draw_toggle(d2d: &mut D2d, st: &mut AppState, clip: Rect, x: f32, y: f32, w: f32, title: &str, sub: &str, on: bool, act: HitAction) {
    let t = st.theme.clone();
    d2d.draw_ui_text(title, x, y, w - 50.0, 18.0, 12.0, t.text_bright, false, TextAlign::Left, true);
    d2d.draw_ui_text(sub, x, y + 17.0, w - 50.0, 16.0, 10.5, t.text_dim, false, TextAlign::Left, true);
    let sr = Rect::new(x + w - 36.0, y + 7.0, 34.0, 18.0);
    d2d.fill_rounded(sr.x, sr.y, sr.w, sr.h, 2.0, if on { t.settings_accent } else { t.control_hover });
    let kx = if on { sr.x + 19.0 } else { sr.x + 3.0 };
    d2d.fill_rect(kx, sr.y + 3.0, 12.0, 12.0, if on { t.main_bg } else { t.text_muted });
    push_clipped(st, clip, sr, act);
    d2d.draw_line(x, y + 40.0, x + w, y + 40.0, t.divider, 1.0);
}

pub fn draw(d2d: &mut D2d, st: &mut AppState, area: Rect, ambient: bool) {
    let t = st.theme.clone();
    d2d.fill_rect(area.x, area.y, area.w, area.h, if ambient { t.main_bg.with_alpha(0.84) } else { t.main_bg });

    let rail_w = 138.0;
    d2d.fill_rect(area.x, area.y, rail_w, area.h, if ambient { t.rail_bg.with_alpha(0.88) } else { t.rail_bg });
    d2d.draw_line(area.x + rail_w - 0.5, area.y, area.x + rail_w - 0.5, area.y + area.h, t.divider, 1.0);

    let back_r = Rect::new(area.x + 8.0, area.y + 10.0, rail_w - 16.0, 26.0);
    if st.is_hovered(back_r) {
        d2d.fill_rect(back_r.x, back_r.y, back_r.w, back_r.h, t.control_hover);
    }
    d2d.draw_ui_text("<  Back", back_r.x + 8.0, back_r.y, back_r.w - 12.0, back_r.h, 11.5, t.text_bright, false, TextAlign::Left, true);
    st.push_hit(back_r, HitAction::NavWrite);

    let tabs = [
        (SettingsTab::Appearance, "Appearance"),
        (SettingsTab::Typography, "Typography"),
        (SettingsTab::Vault, "Vault & Board"),
        (SettingsTab::MusicSync, "Music Sync"),
        (SettingsTab::Discord, "Discord RPC"),
        (SettingsTab::Security, "Lock & Backup"),
        (SettingsTab::About, "About"),
    ];
    let mut ty = area.y + 48.0;
    for (tab, lbl) in tabs {
        let rr = Rect::new(area.x + 8.0, ty, rail_w - 16.0, 28.0);
        let active = st.settings_tab == tab;
        if active {
            d2d.fill_rect(rr.x, rr.y, rr.w, rr.h, t.control_active);
            d2d.fill_rect(rr.x, rr.y + 5.0, 2.5, rr.h - 10.0, t.settings_accent);
        } else if st.is_hovered(rr) {
            d2d.fill_rect(rr.x, rr.y, rr.w, rr.h, t.hover_row_bg);
        }
        d2d.draw_ui_text(lbl, rr.x + 10.0, rr.y, rr.w - 14.0, rr.h, 11.5, if active { t.text_bright } else { t.text_muted }, active, TextAlign::Left, true);
        st.push_hit(rr, HitAction::SettingsTab(tab));
        ty += 30.0;
    }

    let clip = Rect::new(area.x + rail_w, area.y, area.w - rail_w, area.h);
    let content_h: f32 = match st.settings_tab {
        SettingsTab::Appearance => 520.0,
        SettingsTab::Typography => 280.0,
        SettingsTab::Vault => 260.0,
        SettingsTab::MusicSync => 360.0,
        SettingsTab::Discord => 340.0,
        SettingsTab::Security => 280.0,
        SettingsTab::About => 180.0,
    };
    st.settings_max_scroll = (content_h - clip.h).max(0.0);
    st.scroll_settings = st.scroll_settings.clamp(0.0, st.settings_max_scroll);

    let cx = clip.x + 28.0;
    let cw = (clip.w - 56.0).min(640.0).max(200.0);
    let mut y = clip.y + 22.0 - st.scroll_settings;

    d2d.push_clip(clip.x, clip.y, clip.w, clip.h);
    match st.settings_tab {
        SettingsTab::Appearance => {
            d2d.draw_text("Appearance", cx, y, cw, 26.0, 17.0, t.text_bright, true, TextAlign::Left, true);
            y += 34.0;
            d2d.draw_ui_text("Theme", cx, y, cw, 18.0, 11.5, t.text_muted, false, TextAlign::Left, true);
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
                    d2d.stroke_rounded(r.x, r.y, r.w, r.h, 2.0, t.border_focus, 1.0);
                }
                d2d.fill_rect(r.x + 8.0, r.y + 7.0, 14.0, 14.0, p.main_bg);
                d2d.fill_rect(r.x + 22.0, r.y + 7.0, 10.0, 14.0, p.title_text);
                d2d.draw_ui_text(nm, r.x + 40.0, r.y, r.w - 48.0, r.h, 11.5, if active { t.text_bright } else { t.text_muted }, active, TextAlign::Left, true);
                push_clipped(st, clip, r, HitAction::SetTheme((*nm).to_string()));
            }
            y += ((THEME_NAMES.len() + 1) / 2) as f32 * 34.0 + 16.0;

            d2d.draw_ui_text("Background style", cx, y, cw, 18.0, 11.5, t.text_muted, false, TextAlign::Left, true);
            y += 24.0;
            let modes = [
                (BgStyle::Standard, "Standard"),
                (BgStyle::Art, "Art"),
                (BgStyle::ArtPlus, "Art+"),
                (BgStyle::Palette, "Palette"),
            ];
            let mw = (cw - 24.0) / 4.0;
            for (i, (m, lbl)) in modes.iter().enumerate() {
                let r = Rect::new(cx + i as f32 * (mw + 8.0), y, mw, 28.0);
                let active = st.cfg.bg_style == *m;
                d2d.fill_rounded(r.x, r.y, r.w, r.h, 2.0, if active { t.control_active } else { t.control_bg });
                d2d.draw_ui_text(lbl, r.x, r.y, r.w, r.h, 11.5, if active { t.text_bright } else { t.text_muted }, active, TextAlign::Center, true);
                push_clipped(st, clip, r, HitAction::SetBgStyle(*m));
            }
            y += 46.0;

            draw_toggle(d2d, st, clip, cx, y, cw, "Rounded window corners", "Enable Windows 11 rounded corner preference", st.cfg.rounded_corners, HitAction::ToggleRounded);
            y += 50.0;
            d2d.draw_ui_text(&format!("Interface scale: {}%", (st.cfg.ui_scale * 100.0).round() as i32), cx, y, cw - 90.0, 26.0, 12.0, t.text_bright, false, TextAlign::Left, true);
            let m_r = Rect::new(cx + cw - 76.0, y, 34.0, 26.0);
            let p_r = Rect::new(cx + cw - 36.0, y, 34.0, 26.0);
            d2d.fill_rounded(m_r.x, m_r.y, m_r.w, m_r.h, 2.0, t.control_bg);
            d2d.fill_rounded(p_r.x, p_r.y, p_r.w, p_r.h, 2.0, t.control_bg);
            d2d.draw_ui_text("-", m_r.x, m_r.y, m_r.w, m_r.h, 14.0, t.text_bright, true, TextAlign::Center, true);
            d2d.draw_ui_text("+", p_r.x, p_r.y, p_r.w, p_r.h, 14.0, t.text_bright, true, TextAlign::Center, true);
            push_clipped(st, clip, m_r, HitAction::AdjScale(-1));
            push_clipped(st, clip, p_r, HitAction::AdjScale(1));
        }
        SettingsTab::Typography => {
            d2d.draw_text("Typography", cx, y, cw, 26.0, 17.0, t.text_bright, true, TextAlign::Left, true);
            y += 34.0;
            let fw = (cw - 24.0) / 4.0;
            for (i, nm) in FONT_NAMES.iter().enumerate() {
                let col = i % 4;
                let row = i / 4;
                let r = Rect::new(cx + col as f32 * (fw + 8.0), y + row as f32 * 36.0, fw, 28.0);
                let active = st.cfg.font_family == *nm;
                d2d.fill_rounded(r.x, r.y, r.w, r.h, 2.0, if active { t.control_active } else { t.control_bg });
                d2d.draw_ui_text(nm, r.x, r.y, r.w, r.h, 11.0, if active { t.text_bright } else { t.text_muted }, active, TextAlign::Center, true);
                push_clipped(st, clip, r, HitAction::SetFont((*nm).to_string()));
            }
            y += ((FONT_NAMES.len() + 3) / 4) as f32 * 36.0 + 22.0;
            d2d.draw_ui_text(&format!("Editor font size: {:.0} px", st.cfg.editor_font_size), cx, y, cw - 90.0, 26.0, 12.0, t.text_bright, false, TextAlign::Left, true);
            let m_r = Rect::new(cx + cw - 76.0, y, 34.0, 26.0);
            let p_r = Rect::new(cx + cw - 36.0, y, 34.0, 26.0);
            d2d.fill_rounded(m_r.x, m_r.y, m_r.w, m_r.h, 2.0, t.control_bg);
            d2d.fill_rounded(p_r.x, p_r.y, p_r.w, p_r.h, 2.0, t.control_bg);
            d2d.draw_ui_text("-", m_r.x, m_r.y, m_r.w, m_r.h, 14.0, t.text_bright, true, TextAlign::Center, true);
            d2d.draw_ui_text("+", p_r.x, p_r.y, p_r.w, p_r.h, 14.0, t.text_bright, true, TextAlign::Center, true);
            push_clipped(st, clip, m_r, HitAction::AdjFontSize(-1));
            push_clipped(st, clip, p_r, HitAction::AdjFontSize(1));
        }
        SettingsTab::Vault => {
            d2d.draw_text("Vault & Board", cx, y, cw, 26.0, 17.0, t.text_bright, true, TextAlign::Left, true);
            y += 36.0;
            d2d.draw_ui_text("Active Markdown vault folder", cx, y, cw, 18.0, 11.5, t.text_muted, false, TextAlign::Left, true);
            y += 22.0;
            d2d.fill_rect(cx, y, cw, 30.0, t.control_bg);
            d2d.draw_ui_text(&st.vault.root.to_string_lossy(), cx + 10.0, y, cw - 20.0, 30.0, 11.0, t.text_bright, false, TextAlign::Left, true);
            y += 38.0;
            let b1 = Rect::new(cx, y, 130.0, 28.0);
            let b2 = Rect::new(cx + 138.0, y, 96.0, 28.0);
            d2d.fill_rounded(b1.x, b1.y, b1.w, b1.h, 2.0, t.control_bg);
            d2d.fill_rounded(b2.x, b2.y, b2.w, b2.h, 2.0, t.control_bg);
            d2d.draw_ui_text("Change Vault Folder", b1.x, b1.y, b1.w, b1.h, 11.0, t.text_bright, false, TextAlign::Center, true);
            d2d.draw_ui_text("Reload Vault", b2.x, b2.y, b2.w, b2.h, 11.0, t.text_muted, false, TextAlign::Center, true);
            push_clipped(st, clip, b1, HitAction::ChangeVaultDir);
            push_clipped(st, clip, b2, HitAction::ReloadVault);
            y += 46.0;
            draw_toggle(d2d, st, clip, cx, y, cw, "Show Board & Connectors icon", "Display the Whiteboard and Graph tab in the top bar", st.cfg.show_board, HitAction::ToggleShowBoard);
        }
        SettingsTab::MusicSync => {
            d2d.draw_text("Music Sync", cx, y, cw, 26.0, 17.0, t.text_bright, true, TextAlign::Left, true);
            y += 36.0;
            draw_toggle(d2d, st, clip, cx, y, cw, "Top-bar SMTC beat indicator", "Sync playback state with FOLIO or active Windows media session", st.cfg.smtc_enabled, HitAction::ToggleSmtcEnabled);
            y += 50.0;
            draw_toggle(d2d, st, clip, cx, y, cw, "Headphone buddy animation", "Show a compact dancing headphone icon beside the beat visualizer", st.cfg.buddy_enabled, HitAction::ToggleBuddyEnabled);
            y += 50.0;
            draw_toggle(d2d, st, clip, cx, y, cw, "Writing buddy animation", "Show a live writing companion beside the headphone buddy while typing", st.cfg.writing_buddy_enabled, HitAction::ToggleWritingBuddyEnabled);
            y += 48.0;
            d2d.draw_ui_text("Buddy animation style", cx, y, cw, 18.0, 11.5, t.text_muted, false, TextAlign::Left, true);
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
                    d2d.stroke_rounded(r.x, r.y, r.w, r.h, 2.0, t.border_focus, 1.0);
                }
                d2d.draw_ui_text(lbl, r.x, r.y, r.w, r.h, 11.0, if active { t.text_bright } else { t.text_muted }, active, TextAlign::Center, true);
                push_clipped(st, clip, r, HitAction::SetBuddyStyle(*m));
            }
            y += 46.0;
            let track_info = if st.media.active {
                format!("{} — {} ({})", st.media.title, st.media.artist, if st.media.playing { "Playing" } else { "Paused" })
            } else {
                "No active Windows media session".to_string()
            };
            d2d.draw_ui_text(&track_info, cx, y, cw, 20.0, 11.5, t.title_text, false, TextAlign::Left, true);
            y += 30.0;
            for (i, (lbl, act)) in [
                ("Prev", HitAction::SmtcPrev),
                ("Play / Pause", HitAction::ToggleSmtcPlay),
                ("Next", HitAction::SmtcNext),
            ]
            .into_iter()
            .enumerate()
            {
                let r = Rect::new(cx + i as f32 * 102.0, y, 94.0, 28.0);
                d2d.fill_rounded(r.x, r.y, r.w, r.h, 2.0, t.control_bg);
                d2d.draw_ui_text(lbl, r.x, r.y, r.w, r.h, 11.0, t.text_bright, false, TextAlign::Center, true);
                push_clipped(st, clip, r, act);
            }
        }
        SettingsTab::Discord => {
            d2d.draw_text("Discord Rich Presence", cx, y, cw, 26.0, 17.0, t.text_bright, true, TextAlign::Left, true);
            y += 36.0;
            draw_toggle(
                d2d,
                st,
                clip,
                cx,
                y,
                cw,
                "Show status on Discord",
                "Broadcast active Noteva activity over the local Discord desktop pipe",
                st.cfg.discord_rpc_enabled,
                HitAction::ToggleRpcEnabled,
            );
            y += 50.0;
            d2d.draw_ui_text("Status detail", cx, y, cw, 18.0, 11.5, t.text_muted, false, TextAlign::Left, true);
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
                    d2d.stroke_rounded(r.x, r.y, r.w, r.h, 2.0, t.border_focus, 1.0);
                }
                d2d.draw_ui_text(lbl, r.x, r.y, r.w, r.h, 11.0, if active { t.text_bright } else { t.text_muted }, active, TextAlign::Center, true);
                push_clipped(st, clip, r, HitAction::SetRpcMode(*m));
            }
            y += 44.0;
            draw_toggle(
                d2d,
                st,
                clip,
                cx,
                y,
                cw,
                "Animated writing dots",
                "Cycle Writing / Writing. / Writing.. / Writing... while drafting",
                st.cfg.discord_rpc_animated,
                HitAction::ToggleRpcAnimated,
            );
            y += 52.0;
            d2d.draw_ui_text("Custom Client ID override (optional)", cx, y, cw, 18.0, 11.5, t.text_muted, false, TextAlign::Left, true);
            d2d.draw_ui_text("Built-in Noteva Discord app is active by default.", cx, y + 17.0, cw, 16.0, 10.5, t.text_dim, false, TextAlign::Left, true);
            y += 38.0;
            let ir = Rect::new(cx, y, cw.min(340.0), 30.0);
            let focused = st.input_focus == InputFocus::RpcClientId;
            d2d.fill_rect(ir.x, ir.y, ir.w, ir.h, t.control_bg);
            d2d.stroke_rect(ir.x, ir.y, ir.w, ir.h, if focused { t.title_text } else { t.divider }, 1.0);
            let caret = if focused && (st.caret_blink_at.elapsed().as_millis() / 530) % 2 == 0 { "|" } else { "" };
            let disp = if st.cfg.discord_client_id.is_empty() && !focused {
                "Leave blank for built-in ID".to_string()
            } else {
                format!("{}{caret}", st.cfg.discord_client_id)
            };
            d2d.draw_ui_text(
                &disp,
                ir.x + 10.0,
                ir.y,
                ir.w - 20.0,
                ir.h,
                11.5,
                if st.cfg.discord_client_id.is_empty() && !focused { t.text_dim } else { t.text_bright },
                false,
                TextAlign::Left,
                true,
            );
            push_clipped(st, clip, ir, HitAction::FocusRpcClientId);
        }
        SettingsTab::Security => {
            d2d.draw_text("Lock & Backup", cx, y, cw, 26.0, 17.0, t.text_bright, true, TextAlign::Left, true);
            y += 36.0;
            let locked_cfg = st.cfg.vault_lock_hash.is_some();
            d2d.draw_ui_text(
                if locked_cfg { "App password lock is enabled." } else { "App password lock is off." },
                cx,
                y,
                cw,
                20.0,
                12.0,
                t.text_bright,
                false,
                TextAlign::Left,
                true,
            );
            y += 28.0;
            let mut bx = cx;
            let b_set = Rect::new(bx, y, 128.0, 28.0);
            d2d.fill_rounded(b_set.x, b_set.y, b_set.w, b_set.h, 2.0, t.control_bg);
            d2d.draw_ui_text(if locked_cfg { "Change Password" } else { "Set Password" }, b_set.x, b_set.y, b_set.w, b_set.h, 11.0, t.text_bright, false, TextAlign::Center, true);
            push_clipped(st, clip, b_set, HitAction::PromptSetLock);
            bx += 136.0;
            if locked_cfg {
                let b_lk = Rect::new(bx, y, 88.0, 28.0);
                d2d.fill_rounded(b_lk.x, b_lk.y, b_lk.w, b_lk.h, 2.0, t.control_bg);
                d2d.draw_ui_text("Lock Now", b_lk.x, b_lk.y, b_lk.w, b_lk.h, 11.0, t.title_text, false, TextAlign::Center, true);
                push_clipped(st, clip, b_lk, HitAction::LockNow);
                bx += 96.0;
                let b_rm = Rect::new(bx, y, 108.0, 28.0);
                d2d.fill_rounded(b_rm.x, b_rm.y, b_rm.w, b_rm.h, 2.0, t.control_bg);
                d2d.draw_ui_text("Remove Lock", b_rm.x, b_rm.y, b_rm.w, b_rm.h, 11.0, t.text_muted, false, TextAlign::Center, true);
                push_clipped(st, clip, b_rm, HitAction::RemoveLock);
            }
            y += 48.0;
            d2d.draw_line(cx, y, cx + cw, y, t.divider, 1.0);
            y += 18.0;
            d2d.draw_ui_text("Encrypted Vault Backup (.noteva)", cx, y, cw, 20.0, 12.0, t.text_bright, false, TextAlign::Left, true);
            d2d.draw_ui_text("AES-256-GCM + Argon2id single archive safe for Google Drive or private Git.", cx, y + 18.0, cw, 18.0, 10.5, t.text_dim, false, TextAlign::Left, true);
            y += 44.0;
            let ex_r = Rect::new(cx, y, 148.0, 28.0);
            let rs_r = Rect::new(cx + 156.0, y, 138.0, 28.0);
            d2d.fill_rounded(ex_r.x, ex_r.y, ex_r.w, ex_r.h, 2.0, t.control_active);
            d2d.fill_rounded(rs_r.x, rs_r.y, rs_r.w, rs_r.h, 2.0, t.control_bg);
            d2d.draw_ui_text("Export Encrypted", ex_r.x, ex_r.y, ex_r.w, ex_r.h, 11.0, t.text_bright, false, TextAlign::Center, true);
            d2d.draw_ui_text("Restore Backup", rs_r.x, rs_r.y, rs_r.w, rs_r.h, 11.0, t.text_muted, false, TextAlign::Center, true);
            push_clipped(st, clip, ex_r, HitAction::PromptExportBackup);
            push_clipped(st, clip, rs_r, HitAction::PickRestoreBackup);
        }
        SettingsTab::About => {
            d2d.draw_text("About Noteva", cx, y, cw, 26.0, 17.0, t.text_bright, true, TextAlign::Left, true);
            y += 34.0;
            d2d.draw_ui_text("Version 1.0.0", cx, y, cw, 20.0, 12.0, t.text_bright, false, TextAlign::Left, true);
            y += 24.0;
            d2d.draw_ui_text("Offline desktop writing, journaling, and book-drafting app using plain Markdown files.", cx, y, cw, 20.0, 11.5, t.text_muted, false, TextAlign::Left, true);
            y += 24.0;
            d2d.draw_ui_text("Built with Rust, Win32, Direct2D, and DirectWrite.", cx, y, cw, 20.0, 11.5, t.text_dim, false, TextAlign::Left, true);
        }
    }
    d2d.pop_clip();
}

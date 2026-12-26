use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;

#[derive(Debug, Clone, Copy)]
pub struct Rgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Rgba {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self {
            r: r as f32 / 255.0,
            g: g as f32 / 255.0,
            b: b as f32 / 255.0,
            a: 1.0,
        }
    }

    pub const fn from_rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self {
            r: r as f32 / 255.0,
            g: g as f32 / 255.0,
            b: b as f32 / 255.0,
            a: a as f32 / 255.0,
        }
    }

    pub const fn d2d(self) -> D2D1_COLOR_F {
        D2D1_COLOR_F {
            r: self.r,
            g: self.g,
            b: self.b,
            a: self.a,
        }
    }

    pub fn with_alpha(self, a: f32) -> Rgba {
        Rgba {
            r: self.r,
            g: self.g,
            b: self.b,
            a: a.clamp(0.0, 1.0),
        }
    }
}

pub fn extract_dominant_color(bgra: &[u8]) -> Rgba {
    let mut r_sum = 0.0_f32;
    let mut g_sum = 0.0_f32;
    let mut b_sum = 0.0_f32;
    let mut w_sum = 0.0_f32;
    for px in bgra.as_chunks::<4>().0 {
        let b = px[0] as f32 / 255.0;
        let g = px[1] as f32 / 255.0;
        let r = px[2] as f32 / 255.0;
        let max_c = r.max(g).max(b);
        let min_c = r.min(g).min(b);
        let sat = if max_c > 0.001 { (max_c - min_c) / max_c } else { 0.0 };
        let lum = 0.299 * r + 0.587 * g + 0.114 * b;
        let weight = if lum < 0.07 || lum > 0.94 { 0.05 } else { 0.15 + sat * sat * 2.5 };
        r_sum += r * weight;
        g_sum += g * weight;
        b_sum += b * weight;
        w_sum += weight;
    }
    if w_sum <= 0.001 {
        return Rgba::rgb(64, 78, 92);
    }
    Rgba {
        r: (r_sum / w_sum).clamp(0.0, 1.0),
        g: (g_sum / w_sum).clamp(0.0, 1.0),
        b: (b_sum / w_sum).clamp(0.0, 1.0),
        a: 1.0,
    }
}

#[derive(Debug, Clone)]
pub struct Theme {
    #[allow(dead_code)]
    pub name: &'static str,
    pub is_light: bool,
    pub top_bg: Rgba,
    pub main_bg: Rgba,
    pub side_bg: Rgba,
    pub bottom_bg: Rgba,
    pub rail_bg: Rgba,
    pub border_focus: Rgba,
    pub divider: Rgba,
    pub title_text: Rgba,
    pub artist_text: Rgba,
    pub text_bright: Rgba,
    pub text_muted: Rgba,
    pub text_dim: Rgba,
    pub playing_time: Rgba,
    pub playing_row_bg: Rgba,
    pub hover_row_bg: Rgba,
    pub control_bg: Rgba,
    pub control_hover: Rgba,
    pub control_active: Rgba,
    pub settings_accent: Rgba,
    pub vis_bar: Rgba,
}

const fn shift_rgb(c: (u8, u8, u8), d: i16) -> Rgba {
    let r = c.0 as i16 + d;
    let g = c.1 as i16 + d;
    let b = c.2 as i16 + d;
    Rgba::rgb(
        if r < 0 { 0 } else if r > 255 { 255 } else { r as u8 },
        if g < 0 { 0 } else if g > 255 { 255 } else { g as u8 },
        if b < 0 { 0 } else if b > 255 { 255 } else { b as u8 },
    )
}

#[allow(clippy::too_many_arguments)]
fn make_dark(
    name: &'static str,
    top: (u8, u8, u8),
    main: (u8, u8, u8),
    side: (u8, u8, u8),
    title: (u8, u8, u8),
    artist: (u8, u8, u8),
    time: (u8, u8, u8),
    accent: (u8, u8, u8),
) -> Theme {
    let shift = shift_rgb;
    Theme {
        name,
        is_light: false,
        top_bg: Rgba::rgb(top.0, top.1, top.2),
        main_bg: Rgba::rgb(main.0, main.1, main.2),
        side_bg: Rgba::rgb(side.0, side.1, side.2),
        bottom_bg: Rgba::rgb(top.0, top.1, top.2),
        rail_bg: shift(top, -2),
        border_focus: shift(main, 58),
        divider: shift(main, 12),
        title_text: Rgba::rgb(title.0, title.1, title.2),
        artist_text: Rgba::rgb(artist.0, artist.1, artist.2),
        text_bright: Rgba::rgb(226, 228, 232),
        text_muted: Rgba::rgb(148, 152, 160),
        text_dim: Rgba::rgb(98, 102, 110),
        playing_time: Rgba::rgb(time.0, time.1, time.2),
        playing_row_bg: Rgba::from_rgba(255, 255, 255, 16),
        hover_row_bg: Rgba::from_rgba(255, 255, 255, 9),
        control_bg: shift(main, 10),
        control_hover: shift(main, 23),
        control_active: shift(main, 30),
        settings_accent: Rgba::rgb(accent.0, accent.1, accent.2),
        vis_bar: Rgba::rgb(190, 194, 200),
    }
}

#[allow(clippy::too_many_arguments)]
fn make_light(
    name: &'static str,
    top: (u8, u8, u8),
    main: (u8, u8, u8),
    side: (u8, u8, u8),
    title: (u8, u8, u8),
    artist: (u8, u8, u8),
    time: (u8, u8, u8),
    accent: (u8, u8, u8),
) -> Theme {
    let shift = shift_rgb;
    Theme {
        name,
        is_light: true,
        top_bg: Rgba::rgb(top.0, top.1, top.2),
        main_bg: Rgba::rgb(main.0, main.1, main.2),
        side_bg: Rgba::rgb(side.0, side.1, side.2),
        bottom_bg: Rgba::rgb(top.0, top.1, top.2),
        rail_bg: shift(top, -6),
        border_focus: shift(main, -74),
        divider: shift(main, -22),
        title_text: Rgba::rgb(title.0, title.1, title.2),
        artist_text: Rgba::rgb(artist.0, artist.1, artist.2),
        text_bright: Rgba::rgb(26, 28, 32),
        text_muted: Rgba::rgb(82, 86, 94),
        text_dim: Rgba::rgb(122, 126, 134),
        playing_time: Rgba::rgb(time.0, time.1, time.2),
        playing_row_bg: Rgba::from_rgba(0, 0, 0, 18),
        hover_row_bg: Rgba::from_rgba(0, 0, 0, 10),
        control_bg: shift(main, -14),
        control_hover: shift(main, -26),
        control_active: shift(main, -34),
        settings_accent: Rgba::rgb(accent.0, accent.1, accent.2),
        vis_bar: Rgba::rgb(68, 72, 80),
    }
}

pub const THEME_NAMES: &[&str] = &[
    "Matte Metal", "Graphite", "Onyx", "Nocturne", "Carbon", "Charcoal", "Slate", "Abyss",
    "Indigo", "Espresso", "Forest", "Plum", "Nordic", "Sand", "Paper",
];

pub const FONT_NAMES: &[&str] = &[
    "Georgia",
    "Palatino Linotype",
    "Garamond",
    "Times New Roman",
    "Segoe UI",
    "Bahnschrift",
    "Calibri",
    "Verdana",
    "Trebuchet MS",
    "Segoe Print",
    "Cascadia Mono",
    "Consolas",
];

pub fn get_theme(name: &str) -> Theme {
    match name {
        "Carbon" => make_dark("Carbon", (13, 15, 20), (18, 21, 27), (15, 18, 23), (126, 182, 244), (168, 152, 224), (168, 198, 126), (126, 182, 244)),
        "Charcoal" => make_dark("Charcoal", (17, 17, 17), (24, 24, 24), (20, 20, 20), (226, 226, 226), (156, 156, 156), (188, 198, 128), (208, 208, 208)),
        "Nocturne" => make_dark("Nocturne", (14, 14, 15), (21, 21, 22), (17, 17, 18), (92, 208, 212), (196, 126, 232), (178, 194, 110), (92, 208, 212)),
        "Slate" => make_dark("Slate", (19, 23, 30), (26, 31, 40), (22, 27, 35), (144, 204, 224), (180, 164, 214), (174, 206, 138), (144, 204, 224)),
        "Abyss" => make_dark("Abyss", (9, 17, 24), (13, 24, 34), (11, 20, 29), (104, 216, 208), (144, 184, 236), (178, 212, 136), (104, 216, 208)),
        "Indigo" => make_dark("Indigo", (15, 15, 27), (21, 21, 37), (18, 18, 32), (174, 168, 246), (222, 146, 206), (184, 204, 136), (174, 168, 246)),
        "Espresso" => make_dark("Espresso", (20, 16, 14), (29, 23, 20), (24, 19, 17), (226, 184, 142), (194, 152, 142), (182, 196, 128), (226, 184, 142)),
        "Forest" => make_dark("Forest", (12, 18, 15), (17, 26, 22), (14, 22, 18), (134, 212, 164), (174, 196, 148), (196, 212, 128), (134, 212, 164)),
        "Plum" => make_dark("Plum", (20, 14, 22), (28, 20, 31), (24, 17, 26), (226, 152, 192), (184, 152, 232), (186, 198, 132), (226, 152, 192)),
        "Nordic" => make_dark("Nordic", (26, 30, 38), (34, 40, 50), (30, 35, 44), (136, 196, 208), (180, 158, 184), (168, 196, 140), (136, 196, 208)),
        "Matte Metal" => Theme {
            // Pure-black top/bottom chrome with dark brushed-metal slate surfaces and hairline rims.
            name: "Matte Metal",
            is_light: false,
            top_bg: Rgba::rgb(3, 3, 5),
            main_bg: Rgba::rgb(11, 11, 15),
            side_bg: Rgba::rgb(7, 7, 10),
            bottom_bg: Rgba::rgb(3, 3, 5),
            rail_bg: Rgba::rgb(0, 0, 0),
            border_focus: Rgba::rgb(74, 76, 86),
            divider: Rgba::rgb(30, 31, 38),
            title_text: Rgba::rgb(238, 240, 245),
            artist_text: Rgba::rgb(158, 162, 174),
            text_bright: Rgba::rgb(232, 235, 240),
            text_muted: Rgba::rgb(150, 154, 166),
            text_dim: Rgba::rgb(96, 100, 112),
            playing_time: Rgba::rgb(176, 184, 198),
            playing_row_bg: Rgba::from_rgba(220, 224, 235, 18),
            hover_row_bg: Rgba::from_rgba(220, 224, 235, 10),
            control_bg: Rgba::rgb(25, 26, 32),
            control_hover: Rgba::rgb(36, 38, 46),
            control_active: Rgba::rgb(44, 46, 54),
            settings_accent: Rgba::rgb(226, 86, 82),
            vis_bar: Rgba::rgb(206, 210, 218),
        },
        "Graphite" => Theme {
            // Deep sculpted matte-metallic graphite surface hierarchy with crisp hairlines.
            name: "Graphite",
            is_light: false,
            top_bg: Rgba::rgb(17, 19, 23),
            main_bg: Rgba::rgb(23, 25, 30),
            side_bg: Rgba::rgb(19, 21, 26),
            bottom_bg: Rgba::rgb(17, 19, 23),
            rail_bg: Rgba::rgb(15, 16, 20),
            border_focus: Rgba::rgb(88, 96, 112),
            divider: Rgba::rgb(39, 43, 51),
            title_text: Rgba::rgb(232, 236, 242),
            artist_text: Rgba::rgb(156, 164, 178),
            text_bright: Rgba::rgb(228, 231, 237),
            text_muted: Rgba::rgb(150, 156, 168),
            text_dim: Rgba::rgb(100, 106, 118),
            playing_time: Rgba::rgb(184, 204, 146),
            playing_row_bg: Rgba::from_rgba(196, 210, 235, 18),
            hover_row_bg: Rgba::from_rgba(196, 210, 235, 10),
            control_bg: Rgba::rgb(31, 34, 41),
            control_hover: Rgba::rgb(42, 46, 55),
            control_active: Rgba::rgb(50, 55, 66),
            settings_accent: Rgba::rgb(138, 184, 232),
            vis_bar: Rgba::rgb(194, 200, 210),
        },
        "Sand" => make_light("Sand", (232, 226, 216), (242, 238, 230), (236, 231, 222), (28, 114, 122), (128, 66, 124), (82, 116, 42), (28, 114, 122)),
        "Paper" => make_light("Paper", (234, 236, 240), (246, 247, 249), (240, 242, 245), (26, 98, 184), (122, 68, 158), (74, 118, 42), (26, 98, 184)),
        _ => Theme {
            // Layered matte-metallic dark graphite surface hierarchy with crisp hairlines.
            name: "Onyx",
            is_light: false,
            top_bg: Rgba::rgb(13, 14, 17),
            main_bg: Rgba::rgb(18, 19, 23),
            side_bg: Rgba::rgb(15, 16, 20),
            bottom_bg: Rgba::rgb(13, 14, 17),
            rail_bg: Rgba::rgb(11, 12, 15),
            border_focus: Rgba::rgb(82, 88, 102),
            divider: Rgba::rgb(34, 37, 44),
            title_text: Rgba::rgb(232, 236, 242),
            artist_text: Rgba::rgb(148, 156, 172),
            text_bright: Rgba::rgb(228, 231, 236),
            text_muted: Rgba::rgb(146, 152, 164),
            text_dim: Rgba::rgb(96, 102, 114),
            playing_time: Rgba::rgb(166, 182, 204),
            playing_row_bg: Rgba::from_rgba(196, 210, 235, 18),
            hover_row_bg: Rgba::from_rgba(196, 210, 235, 10),
            control_bg: Rgba::rgb(26, 28, 34),
            control_hover: Rgba::rgb(38, 41, 49),
            control_active: Rgba::rgb(46, 50, 60),
            settings_accent: Rgba::rgb(132, 172, 224),
            vis_bar: Rgba::rgb(186, 194, 208),
        },
    }
}

impl Theme {
    pub fn code_bg(&self) -> Rgba {
        if self.is_light {
            Rgba::from_rgba(18, 24, 36, 16)
        } else if self.name == "Matte Metal" {
            Rgba::rgb(6, 6, 9)
        } else {
            Rgba::rgb(13, 14, 18)
        }
    }

    pub fn card_bg(&self) -> Rgba {
        if self.is_light {
            Rgba::from_rgba(255, 255, 255, 185)
        } else if self.name == "Matte Metal" {
            Rgba::rgb(19, 20, 26)
        } else {
            Rgba::rgb(22, 24, 29)
        }
    }

    pub fn tag_color(&self, seed: usize) -> Rgba {
        if self.is_light {
            const LIGHT: [Rgba; 6] = [
                Rgba::rgb(38, 102, 178),
                Rgba::rgb(112, 68, 168),
                Rgba::rgb(28, 128, 114),
                Rgba::rgb(176, 98, 28),
                Rgba::rgb(166, 58, 96),
                Rgba::rgb(78, 124, 48),
            ];
            LIGHT[seed % LIGHT.len()]
        } else {
            const DARK: [Rgba; 6] = [
                Rgba::rgb(122, 178, 244),
                Rgba::rgb(178, 144, 242),
                Rgba::rgb(98, 202, 188),
                Rgba::rgb(232, 176, 104),
                Rgba::rgb(228, 128, 162),
                Rgba::rgb(148, 204, 128),
            ];
            DARK[seed % DARK.len()]
        }
    }

    pub fn inline_color(&self, name: &str) -> Rgba {
        let low = name.trim().to_ascii_lowercase();
        match (self.is_light, low.as_str()) {
            (false, "blue") => Rgba::rgb(116, 176, 248),
            (false, "teal" | "cyan") => Rgba::rgb(96, 206, 202),
            (false, "green") => Rgba::rgb(128, 208, 142),
            (false, "amber" | "yellow" | "orange") => Rgba::rgb(236, 182, 98),
            (false, "rose" | "pink" | "red") => Rgba::rgb(236, 124, 142),
            (false, "coral") => Rgba::rgb(240, 144, 114),
            (false, "purple" | "violet") => Rgba::rgb(184, 148, 246),
            (false, "silver") => Rgba::rgb(196, 202, 214),
            (true, "blue") => Rgba::rgb(28, 96, 182),
            (true, "teal" | "cyan") => Rgba::rgb(22, 126, 122),
            (true, "green") => Rgba::rgb(42, 128, 62),
            (true, "amber" | "yellow" | "orange") => Rgba::rgb(168, 98, 18),
            (true, "rose" | "pink" | "red") => Rgba::rgb(174, 48, 72),
            (true, "coral") => Rgba::rgb(184, 78, 48),
            (true, "purple" | "violet") => Rgba::rgb(108, 64, 168),
            (true, "silver") => Rgba::rgb(92, 98, 110),
            _ => self.title_text,
        }
    }

    pub fn callout_accent(&self, kind: &crate::core::markdown::CalloutKind) -> Rgba {
        use crate::core::markdown::CalloutKind;
        if self.is_light {
            match kind {
                CalloutKind::Note => Rgba::rgb(32, 102, 186),
                CalloutKind::Tip => Rgba::rgb(26, 132, 114),
                CalloutKind::Important => Rgba::rgb(118, 66, 178),
                CalloutKind::Warning => Rgba::rgb(184, 108, 18),
                CalloutKind::Caution => Rgba::rgb(182, 52, 62),
                CalloutKind::Custom(_) => self.settings_accent,
            }
        } else {
            match kind {
                CalloutKind::Note => Rgba::rgb(104, 168, 242),
                CalloutKind::Tip => Rgba::rgb(82, 198, 176),
                CalloutKind::Important => Rgba::rgb(178, 138, 242),
                CalloutKind::Warning => Rgba::rgb(236, 178, 86),
                CalloutKind::Caution => Rgba::rgb(232, 104, 112),
                CalloutKind::Custom(_) => self.settings_accent,
            }
        }
    }
}

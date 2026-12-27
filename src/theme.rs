//! Built-in color themes and live opacity/transparency engine for ADI Code.

use eframe::egui::{self, Color32, Stroke};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    pub id: &'static str,
    pub name: &'static str,
    pub is_dark: bool,
    pub bg_panel: Color32,
    pub bg_editor: Color32,
    pub bg_elevated: Color32,
    pub bg_code_inline: Color32,
    pub bg_code_block: Color32,
    pub border: Color32,
    pub text_primary: Color32,
    pub text_muted: Color32,
    pub text_code: Color32,
    pub accent: Color32,
    pub accent_secondary: Color32,
    pub green: Color32,
    pub amber: Color32,
    pub red: Color32,
    // Syntax highlighting
    pub syn_keyword: Color32,
    pub syn_string: Color32,
    pub syn_comment: Color32,
    pub syn_number: Color32,
    pub syn_builtin: Color32,
    pub syn_func: Color32,
    pub syn_type: Color32,
    pub syn_operator: Color32,
    pub syn_param: Color32,
    pub syn_property: Color32,
    pub syn_vars: [Color32; 5],
}

impl Theme {
    pub fn with_opacity(&self, opacity: f32) -> Self {
        let a = (opacity.clamp(0.55, 1.0) * 255.0).round() as u8;
        let apply = |c: Color32| Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a);
        let apply_soft = |c: Color32| {
            let sa = ((opacity.clamp(0.55, 1.0) * 0.92 + 0.08).clamp(0.6, 1.0) * 255.0).round() as u8;
            Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), sa)
        };
        Self {
            bg_panel: apply(self.bg_panel),
            bg_editor: apply(self.bg_editor),
            bg_elevated: apply_soft(self.bg_elevated),
            bg_code_inline: apply_soft(self.bg_code_inline),
            bg_code_block: apply_soft(self.bg_code_block),
            ..*self
        }
    }
}

pub const THEMES: &[Theme] = &[
    Theme {
        id: "omarchy-midnight",
        name: "Omarchy Midnight",
        is_dark: true,
        bg_panel: Color32::from_rgb(16, 19, 28),
        bg_editor: Color32::from_rgb(11, 14, 21),
        bg_elevated: Color32::from_rgb(26, 31, 45),
        bg_code_inline: Color32::from_rgb(33, 42, 60),
        bg_code_block: Color32::from_rgb(18, 22, 33),
        border: Color32::from_rgb(44, 52, 72),
        text_primary: Color32::from_rgb(230, 237, 247),
        text_muted: Color32::from_rgb(138, 149, 173),
        text_code: Color32::from_rgb(121, 218, 232),
        accent: Color32::from_rgb(86, 212, 221),
        accent_secondary: Color32::from_rgb(163, 113, 247),
        green: Color32::from_rgb(56, 211, 159),
        amber: Color32::from_rgb(245, 194, 73),
        red: Color32::from_rgb(247, 118, 142),
        syn_keyword: Color32::from_rgb(198, 120, 255),
        syn_string: Color32::from_rgb(152, 224, 145),
        syn_comment: Color32::from_rgb(102, 114, 140),
        syn_number: Color32::from_rgb(245, 182, 92),
        syn_builtin: Color32::from_rgb(86, 212, 221),
        syn_func: Color32::from_rgb(115, 178, 255),
        syn_type: Color32::from_rgb(245, 202, 102),
        syn_operator: Color32::from_rgb(247, 132, 168),
        syn_param: Color32::from_rgb(255, 172, 128),
        syn_property: Color32::from_rgb(138, 228, 204),
        syn_vars: [
            Color32::from_rgb(142, 212, 255),
            Color32::from_rgb(255, 176, 204),
            Color32::from_rgb(164, 232, 178),
            Color32::from_rgb(255, 208, 132),
            Color32::from_rgb(198, 178, 255),
        ],
    },
    Theme {
        id: "tokyo-night",
        name: "Tokyo Night",
        is_dark: true,
        bg_panel: Color32::from_rgb(26, 27, 38),
        bg_editor: Color32::from_rgb(20, 21, 30),
        bg_elevated: Color32::from_rgb(36, 40, 59),
        bg_code_inline: Color32::from_rgb(45, 51, 74),
        bg_code_block: Color32::from_rgb(24, 26, 38),
        border: Color32::from_rgb(59, 66, 97),
        text_primary: Color32::from_rgb(192, 202, 245),
        text_muted: Color32::from_rgb(122, 132, 170),
        text_code: Color32::from_rgb(125, 207, 255),
        accent: Color32::from_rgb(122, 162, 247),
        accent_secondary: Color32::from_rgb(187, 154, 247),
        green: Color32::from_rgb(158, 206, 106),
        amber: Color32::from_rgb(224, 175, 104),
        red: Color32::from_rgb(247, 118, 142),
        syn_keyword: Color32::from_rgb(187, 154, 247),
        syn_string: Color32::from_rgb(158, 206, 106),
        syn_comment: Color32::from_rgb(86, 95, 137),
        syn_number: Color32::from_rgb(255, 158, 100),
        syn_builtin: Color32::from_rgb(125, 207, 255),
        syn_func: Color32::from_rgb(122, 162, 247),
        syn_type: Color32::from_rgb(224, 175, 104),
        syn_operator: Color32::from_rgb(137, 221, 255),
        syn_param: Color32::from_rgb(255, 158, 100),
        syn_property: Color32::from_rgb(115, 218, 202),
        syn_vars: [
            Color32::from_rgb(154, 198, 255),
            Color32::from_rgb(247, 158, 186),
            Color32::from_rgb(164, 222, 148),
            Color32::from_rgb(255, 204, 132),
            Color32::from_rgb(206, 178, 255),
        ],
    },
    Theme {
        id: "catppuccin-mocha",
        name: "Catppuccin Mocha",
        is_dark: true,
        bg_panel: Color32::from_rgb(30, 30, 46),
        bg_editor: Color32::from_rgb(24, 24, 37),
        bg_elevated: Color32::from_rgb(49, 50, 68),
        bg_code_inline: Color32::from_rgb(56, 58, 79),
        bg_code_block: Color32::from_rgb(27, 27, 41),
        border: Color32::from_rgb(69, 71, 90),
        text_primary: Color32::from_rgb(205, 214, 244),
        text_muted: Color32::from_rgb(147, 153, 178),
        text_code: Color32::from_rgb(137, 220, 235),
        accent: Color32::from_rgb(137, 180, 250),
        accent_secondary: Color32::from_rgb(203, 166, 247),
        green: Color32::from_rgb(166, 227, 161),
        amber: Color32::from_rgb(249, 226, 175),
        red: Color32::from_rgb(243, 139, 168),
        syn_keyword: Color32::from_rgb(203, 166, 247),
        syn_string: Color32::from_rgb(166, 227, 161),
        syn_comment: Color32::from_rgb(108, 112, 134),
        syn_number: Color32::from_rgb(250, 179, 135),
        syn_builtin: Color32::from_rgb(148, 226, 213),
        syn_func: Color32::from_rgb(137, 180, 250),
        syn_type: Color32::from_rgb(249, 226, 175),
        syn_operator: Color32::from_rgb(137, 220, 235),
        syn_param: Color32::from_rgb(235, 160, 172),
        syn_property: Color32::from_rgb(116, 199, 236),
        syn_vars: [
            Color32::from_rgb(180, 190, 254),
            Color32::from_rgb(245, 194, 231),
            Color32::from_rgb(148, 226, 213),
            Color32::from_rgb(250, 179, 135),
            Color32::from_rgb(137, 220, 235),
        ],
    },
    Theme {
        id: "gruvbox-dark",
        name: "Gruvbox Dark",
        is_dark: true,
        bg_panel: Color32::from_rgb(40, 40, 40),
        bg_editor: Color32::from_rgb(29, 32, 33),
        bg_elevated: Color32::from_rgb(60, 56, 54),
        bg_code_inline: Color32::from_rgb(68, 63, 59),
        bg_code_block: Color32::from_rgb(35, 36, 36),
        border: Color32::from_rgb(80, 73, 69),
        text_primary: Color32::from_rgb(235, 219, 178),
        text_muted: Color32::from_rgb(168, 153, 132),
        text_code: Color32::from_rgb(131, 165, 152),
        accent: Color32::from_rgb(250, 189, 47),
        accent_secondary: Color32::from_rgb(254, 128, 25),
        green: Color32::from_rgb(184, 187, 38),
        amber: Color32::from_rgb(250, 189, 47),
        red: Color32::from_rgb(251, 73, 52),
        syn_keyword: Color32::from_rgb(251, 73, 52),
        syn_string: Color32::from_rgb(184, 187, 38),
        syn_comment: Color32::from_rgb(146, 131, 116),
        syn_number: Color32::from_rgb(211, 134, 155),
        syn_builtin: Color32::from_rgb(142, 192, 124),
        syn_func: Color32::from_rgb(250, 189, 47),
        syn_type: Color32::from_rgb(254, 128, 25),
        syn_operator: Color32::from_rgb(211, 134, 155),
        syn_param: Color32::from_rgb(131, 165, 152),
        syn_property: Color32::from_rgb(184, 187, 38),
        syn_vars: [
            Color32::from_rgb(131, 165, 152),
            Color32::from_rgb(211, 134, 155),
            Color32::from_rgb(250, 189, 47),
            Color32::from_rgb(142, 192, 124),
            Color32::from_rgb(254, 158, 72),
        ],
    },
    Theme {
        id: "nord-frost",
        name: "Nord Frost",
        is_dark: true,
        bg_panel: Color32::from_rgb(46, 52, 64),
        bg_editor: Color32::from_rgb(36, 41, 51),
        bg_elevated: Color32::from_rgb(59, 66, 82),
        bg_code_inline: Color32::from_rgb(67, 76, 94),
        bg_code_block: Color32::from_rgb(42, 47, 58),
        border: Color32::from_rgb(76, 86, 106),
        text_primary: Color32::from_rgb(236, 239, 244),
        text_muted: Color32::from_rgb(165, 174, 190),
        text_code: Color32::from_rgb(136, 192, 208),
        accent: Color32::from_rgb(136, 192, 208),
        accent_secondary: Color32::from_rgb(129, 161, 193),
        green: Color32::from_rgb(163, 190, 140),
        amber: Color32::from_rgb(235, 203, 139),
        red: Color32::from_rgb(191, 97, 106),
        syn_keyword: Color32::from_rgb(129, 161, 193),
        syn_string: Color32::from_rgb(163, 190, 140),
        syn_comment: Color32::from_rgb(97, 110, 136),
        syn_number: Color32::from_rgb(180, 142, 173),
        syn_builtin: Color32::from_rgb(143, 188, 187),
        syn_func: Color32::from_rgb(136, 192, 208),
        syn_type: Color32::from_rgb(235, 203, 139),
        syn_operator: Color32::from_rgb(129, 161, 193),
        syn_param: Color32::from_rgb(208, 135, 112),
        syn_property: Color32::from_rgb(163, 190, 140),
        syn_vars: [
            Color32::from_rgb(136, 192, 208),
            Color32::from_rgb(180, 142, 173),
            Color32::from_rgb(163, 190, 140),
            Color32::from_rgb(235, 203, 139),
            Color32::from_rgb(208, 158, 132),
        ],
    },
    Theme {
        id: "dracula",
        name: "Dracula",
        is_dark: true,
        bg_panel: Color32::from_rgb(40, 42, 54),
        bg_editor: Color32::from_rgb(31, 33, 43),
        bg_elevated: Color32::from_rgb(56, 58, 74),
        bg_code_inline: Color32::from_rgb(68, 71, 90),
        bg_code_block: Color32::from_rgb(34, 36, 48),
        border: Color32::from_rgb(76, 80, 102),
        text_primary: Color32::from_rgb(248, 248, 242),
        text_muted: Color32::from_rgb(156, 162, 192),
        text_code: Color32::from_rgb(139, 233, 253),
        accent: Color32::from_rgb(189, 147, 249),
        accent_secondary: Color32::from_rgb(255, 121, 198),
        green: Color32::from_rgb(80, 250, 123),
        amber: Color32::from_rgb(241, 250, 140),
        red: Color32::from_rgb(255, 85, 85),
        syn_keyword: Color32::from_rgb(255, 121, 198),
        syn_string: Color32::from_rgb(241, 250, 140),
        syn_comment: Color32::from_rgb(98, 114, 164),
        syn_number: Color32::from_rgb(189, 147, 249),
        syn_builtin: Color32::from_rgb(139, 233, 253),
        syn_func: Color32::from_rgb(80, 250, 123),
        syn_type: Color32::from_rgb(241, 250, 140),
        syn_operator: Color32::from_rgb(255, 121, 198),
        syn_param: Color32::from_rgb(255, 184, 108),
        syn_property: Color32::from_rgb(139, 233, 253),
        syn_vars: [
            Color32::from_rgb(139, 233, 253),
            Color32::from_rgb(255, 184, 108),
            Color32::from_rgb(189, 147, 249),
            Color32::from_rgb(146, 255, 178),
            Color32::from_rgb(255, 158, 214),
        ],
    },
    Theme {
        id: "solarized-dark",
        name: "Solarized Dark",
        is_dark: true,
        bg_panel: Color32::from_rgb(0, 43, 54),
        bg_editor: Color32::from_rgb(0, 34, 43),
        bg_elevated: Color32::from_rgb(7, 54, 66),
        bg_code_inline: Color32::from_rgb(12, 66, 80),
        bg_code_block: Color32::from_rgb(3, 39, 49),
        border: Color32::from_rgb(26, 76, 89),
        text_primary: Color32::from_rgb(220, 230, 226),
        text_muted: Color32::from_rgb(131, 148, 150),
        text_code: Color32::from_rgb(42, 161, 152),
        accent: Color32::from_rgb(38, 139, 210),
        accent_secondary: Color32::from_rgb(42, 161, 152),
        green: Color32::from_rgb(133, 153, 0),
        amber: Color32::from_rgb(181, 137, 0),
        red: Color32::from_rgb(220, 50, 47),
        syn_keyword: Color32::from_rgb(133, 153, 0),
        syn_string: Color32::from_rgb(42, 161, 152),
        syn_comment: Color32::from_rgb(88, 110, 117),
        syn_number: Color32::from_rgb(211, 54, 130),
        syn_builtin: Color32::from_rgb(181, 137, 0),
        syn_func: Color32::from_rgb(38, 139, 210),
        syn_type: Color32::from_rgb(203, 75, 22),
        syn_operator: Color32::from_rgb(108, 113, 196),
        syn_param: Color32::from_rgb(211, 54, 130),
        syn_property: Color32::from_rgb(42, 161, 152),
        syn_vars: [
            Color32::from_rgb(88, 176, 230),
            Color32::from_rgb(220, 118, 168),
            Color32::from_rgb(146, 186, 62),
            Color32::from_rgb(224, 168, 56),
            Color32::from_rgb(154, 148, 224),
        ],
    },
    Theme {
        id: "light-paper",
        name: "Light Paper",
        is_dark: false,
        bg_panel: Color32::from_rgb(246, 248, 250),
        bg_editor: Color32::from_rgb(255, 255, 255),
        bg_elevated: Color32::from_rgb(235, 239, 245),
        bg_code_inline: Color32::from_rgb(232, 236, 242),
        bg_code_block: Color32::from_rgb(241, 244, 248),
        border: Color32::from_rgb(208, 215, 222),
        text_primary: Color32::from_rgb(31, 35, 40),
        text_muted: Color32::from_rgb(99, 108, 118),
        text_code: Color32::from_rgb(9, 105, 218),
        accent: Color32::from_rgb(9, 105, 218),
        accent_secondary: Color32::from_rgb(130, 80, 223),
        green: Color32::from_rgb(26, 127, 55),
        amber: Color32::from_rgb(154, 103, 0),
        red: Color32::from_rgb(207, 34, 46),
        syn_keyword: Color32::from_rgb(207, 34, 46),
        syn_string: Color32::from_rgb(10, 48, 105),
        syn_comment: Color32::from_rgb(110, 119, 129),
        syn_number: Color32::from_rgb(5, 80, 174),
        syn_builtin: Color32::from_rgb(149, 56, 0),
        syn_func: Color32::from_rgb(130, 80, 223),
        syn_type: Color32::from_rgb(17, 99, 41),
        syn_operator: Color32::from_rgb(207, 34, 46),
        syn_param: Color32::from_rgb(188, 76, 0),
        syn_property: Color32::from_rgb(5, 80, 174),
        syn_vars: [
            Color32::from_rgb(9, 105, 218),
            Color32::from_rgb(164, 14, 110),
            Color32::from_rgb(17, 99, 41),
            Color32::from_rgb(154, 103, 0),
            Color32::from_rgb(102, 57, 186),
        ],
    },
];

pub fn get_theme(id: &str) -> &'static Theme {
    THEMES.iter().find(|t| t.id == id).unwrap_or(&THEMES[0])
}

pub fn apply_theme(ctx: &egui::Context, base: &Theme, opacity: f32) {
    let t = base.with_opacity(opacity);
    let mut visuals = if t.is_dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    visuals.panel_fill = t.bg_panel;
    visuals.window_fill = t.bg_panel;
    visuals.extreme_bg_color = t.bg_editor;
    visuals.faint_bg_color = t.bg_elevated;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, t.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, t.text_primary);
    visuals.widgets.inactive.bg_fill = t.bg_elevated;
    visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(5);
    visuals.widgets.hovered.bg_fill = t.bg_code_inline;
    visuals.widgets.hovered.corner_radius = egui::CornerRadius::same(5);
    visuals.widgets.active.bg_fill = t.accent;
    visuals.widgets.active.corner_radius = egui::CornerRadius::same(5);
    visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(
        t.accent.r(),
        t.accent.g(),
        t.accent.b(),
        70,
    );
    visuals.window_corner_radius = egui::CornerRadius::same(10);
    visuals.window_stroke = Stroke::new(1.0_f32, t.border);
    ctx.set_visuals(visuals);

    // Sleek slim scrollbars and balanced control padding
    ctx.style_mut(|style| {
        style.spacing.button_padding = egui::vec2(9.0, 4.0);
        style.spacing.item_spacing = egui::vec2(7.0, 5.0);
        style.spacing.scroll.floating = true;
        style.spacing.scroll.bar_width = 7.0;
        style.spacing.scroll.floating_width = 5.0;
        style.spacing.scroll.handle_min_length = 28.0;
        style.spacing.scroll.bar_inner_margin = 2.0;
    });
}

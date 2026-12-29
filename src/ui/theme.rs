//! Application color schemes (Tokyo Night dark / crisp light) and egui style.

use egui::{Color32, CornerRadius, Margin, Stroke, Theme, Vec2};

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Color32,
    pub panel: Color32,
    pub surface: Color32,
    pub surface_hover: Color32,
    pub code_bg: Color32,
    pub border: Color32,
    pub text: Color32,
    pub text_dim: Color32,
    pub heading: Color32,
    pub accent: Color32,
    pub code_fg: Color32,
    pub quote_bar: Color32,
    pub match_bg: Color32,
    pub success: Color32,
    pub warning: Color32,
    pub danger: Color32,
}

pub const DARK: Palette = Palette {
    bg: Color32::from_rgb(0x13, 0x14, 0x1c),
    panel: Color32::from_rgb(0x1a, 0x1b, 0x26),
    surface: Color32::from_rgb(0x24, 0x26, 0x36),
    surface_hover: Color32::from_rgb(0x2f, 0x33, 0x4d),
    code_bg: Color32::from_rgb(0x16, 0x17, 0x21),
    border: Color32::from_rgb(0x29, 0x2e, 0x42),
    text: Color32::from_rgb(0xc0, 0xca, 0xf5),
    text_dim: Color32::from_rgb(0x73, 0x7a, 0xa2),
    heading: Color32::from_rgb(0xdc, 0xe3, 0xff),
    accent: Color32::from_rgb(0x7a, 0xa2, 0xf7),
    code_fg: Color32::from_rgb(0x9e, 0xce, 0x6a),
    quote_bar: Color32::from_rgb(0x56, 0x5f, 0x89),
    match_bg: Color32::from_rgb(0x3d, 0x36, 0x1f),
    success: Color32::from_rgb(0x9e, 0xce, 0x6a),
    warning: Color32::from_rgb(0xe0, 0xaf, 0x68),
    danger: Color32::from_rgb(0xf7, 0x76, 0x8e),
};

pub const LIGHT: Palette = Palette {
    bg: Color32::from_rgb(0xff, 0xff, 0xff),
    panel: Color32::from_rgb(0xf4, 0xf5, 0xf8),
    surface: Color32::from_rgb(0xe8, 0xeb, 0xf2),
    surface_hover: Color32::from_rgb(0xdc, 0xe1, 0xec),
    code_bg: Color32::from_rgb(0xf5, 0xf7, 0xfa),
    border: Color32::from_rgb(0xd4, 0xd8, 0xe4),
    text: Color32::from_rgb(0x24, 0x29, 0x38),
    text_dim: Color32::from_rgb(0x64, 0x6d, 0x82),
    heading: Color32::from_rgb(0x13, 0x17, 0x24),
    accent: Color32::from_rgb(0x2e, 0x5d, 0xc7),
    code_fg: Color32::from_rgb(0x26, 0x6d, 0x3a),
    quote_bar: Color32::from_rgb(0x9a, 0xa5, 0xc2),
    match_bg: Color32::from_rgb(0xff, 0xf0, 0xb8),
    success: Color32::from_rgb(0x2e, 0x7d, 0x32),
    warning: Color32::from_rgb(0xb2, 0x6a, 0x00),
    danger: Color32::from_rgb(0xc6, 0x28, 0x28),
};

pub fn palette(dark: bool) -> &'static Palette {
    if dark { &DARK } else { &LIGHT }
}

pub fn apply(ctx: &egui::Context, dark: bool) {
    let p = palette(dark);
    let mut v = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    v.panel_fill = p.panel;
    v.window_fill = p.panel;
    v.window_stroke = Stroke::new(1.0, p.border);
    v.window_corner_radius = CornerRadius::same(10);
    v.menu_corner_radius = CornerRadius::same(8);
    v.extreme_bg_color = p.bg;
    v.faint_bg_color = p.surface;
    v.override_text_color = Some(p.text);
    v.hyperlink_color = p.accent;
    v.selection.bg_fill = p.accent.linear_multiply(0.35);
    v.selection.stroke = Stroke::new(1.0, p.accent);
    v.warn_fg_color = p.warning;
    v.error_fg_color = p.danger;

    let radius = CornerRadius::same(6);
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = p.panel;
    w.noninteractive.weak_bg_fill = p.panel;
    w.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    w.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
    for (state, fill) in [
        (&mut w.inactive, p.surface),
        (&mut w.hovered, p.surface_hover),
        (&mut w.active, p.surface_hover),
    ] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke = Stroke::NONE;
        state.fg_stroke = Stroke::new(1.0, p.text);
        state.corner_radius = radius;
        state.expansion = 0.0;
    }
    w.hovered.bg_stroke = Stroke::new(1.0, p.border);
    w.active.bg_stroke = Stroke::new(1.0, p.accent);
    w.open = w.active;

    let target = if dark { Theme::Dark } else { Theme::Light };
    ctx.set_theme(target);
    ctx.set_visuals_of(target, v);
    ctx.style_mut_of(target, |s| {
        s.spacing.item_spacing = Vec2::new(8.0, 6.0);
        s.spacing.button_padding = Vec2::new(10.0, 4.0);
        s.spacing.window_margin = Margin::same(14);
        s.spacing.menu_margin = Margin::same(6);
        s.spacing.interact_size.y = 24.0;
    });
    ctx.options_mut(|o| o.zoom_with_keyboard = false);
}

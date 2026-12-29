//! Small reusable widgets.

use egui::{Response, Stroke, Ui};

use super::theme::Palette;

pub fn section_header(ui: &mut Ui, p: &Palette, text: &str) {
    ui.add_space(6.0);
    ui.label(egui::RichText::new(text).size(11.0).color(p.text_dim).strong());
}

pub fn flat_button(ui: &mut Ui, text: &str) -> Response {
    ui.add(egui::Button::new(egui::RichText::new(text).size(12.5)).frame_when_inactive(false))
}

pub fn active_button(ui: &mut Ui, p: &Palette, text: &str, active: bool) -> Response {
    let mut btn = egui::Button::new(
        egui::RichText::new(text)
            .size(12.5)
            .color(if active { p.accent } else { p.text }),
    );
    if active {
        btn = btn.fill(p.surface_hover);
    } else {
        btn = btn.frame_when_inactive(false);
    }
    ui.add(btn)
}

pub fn primary_button(ui: &mut Ui, p: &Palette, text: &str) -> Response {
    ui.add(
        egui::Button::new(egui::RichText::new(text).color(p.bg).strong())
            .fill(p.accent)
            .stroke(Stroke::NONE),
    )
}

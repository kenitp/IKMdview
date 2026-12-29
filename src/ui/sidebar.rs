//! Sidebar with heading outline (TOC) and sibling Markdown files.

use std::path::{Path, PathBuf};

use egui::{Align2, FontId, Margin, Sense, Stroke, Vec2};

use crate::markdown::HeadingEntry;

use super::theme::Palette;
use super::widgets;

pub enum SidebarAction {
    JumpToBlock(usize),
    OpenFile(PathBuf),
}

pub fn show(
    ui: &mut egui::Ui,
    p: &Palette,
    headings: &[HeadingEntry],
    siblings: &[PathBuf],
    active_path: Option<&Path>,
) -> Option<SidebarAction> {
    let mut action = None;
    let frame = egui::Frame::NONE
        .fill(p.panel)
        .inner_margin(Margin::symmetric(10, 8))
        .stroke(Stroke::new(1.0, p.border));

    egui::Panel::left("sidebar")
        .default_size(240.0)
        .min_size(170.0)
        .max_size(420.0)
        .frame(frame)
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    widgets::section_header(ui, p, "アウトライン");
                    ui.add_space(4.0);
                    if headings.is_empty() {
                        ui.label(
                            egui::RichText::new("見出しはありません")
                                .size(12.0)
                                .color(p.text_dim),
                        );
                    } else {
                        for h in headings {
                            let indent = f32::from(h.level.saturating_sub(1)) * 12.0;
                            let (rect, resp) = ui.allocate_exact_size(
                                Vec2::new(ui.available_width(), 24.0),
                                Sense::click(),
                            );
                            if ui.is_rect_visible(rect) {
                                if resp.hovered() {
                                    ui.painter().rect_filled(rect, 5.0, p.surface);
                                }
                                let color = if h.level <= 2 { p.text } else { p.text_dim };
                                let clip = rect.shrink2(Vec2::new(4.0, 0.0));
                                ui.painter().with_clip_rect(clip).text(
                                    egui::pos2(rect.min.x + 6.0 + indent, rect.center().y),
                                    Align2::LEFT_CENTER,
                                    &h.title,
                                    FontId::proportional(if h.level == 1 { 13.0 } else { 12.5 }),
                                    color,
                                );
                            }
                            if resp.clicked() {
                                action = Some(SidebarAction::JumpToBlock(h.block_index));
                            }
                        }
                    }

                    if !siblings.is_empty() {
                        ui.add_space(12.0);
                        ui.separator();
                        widgets::section_header(ui, p, "同フォルダの Markdown");
                        ui.add_space(4.0);
                        for path in siblings {
                            let is_current = active_path.is_some_and(|a| a == path.as_path());
                            let name = path
                                .file_name()
                                .map_or_else(|| path.display().to_string(), |s| s.to_string_lossy().into_owned());
                            let (rect, resp) = ui.allocate_exact_size(
                                Vec2::new(ui.available_width(), 24.0),
                                Sense::click(),
                            );
                            if ui.is_rect_visible(rect) {
                                if is_current {
                                    ui.painter().rect_filled(rect, 5.0, p.surface_hover);
                                } else if resp.hovered() {
                                    ui.painter().rect_filled(rect, 5.0, p.surface);
                                }
                                let clip = rect.shrink2(Vec2::new(4.0, 0.0));
                                ui.painter().with_clip_rect(clip).text(
                                    egui::pos2(rect.min.x + 6.0, rect.center().y),
                                    Align2::LEFT_CENTER,
                                    &name,
                                    FontId::proportional(12.5),
                                    if is_current { p.accent } else { p.text },
                                );
                            }
                            if resp.clicked() {
                                action = Some(SidebarAction::OpenFile(path.clone()));
                            }
                        }
                    }
                });
        });

    action
}

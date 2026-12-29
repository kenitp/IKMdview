//! Settings dialog with update check controls.

use crate::settings::Settings;

use super::theme::Palette;
use super::widgets;

pub enum SettingsResult {
    Save(Settings),
    Close,
    CheckUpdate,
    ApplyUpdate,
}

pub struct SettingsDialog {
    draft: Settings,
    checking_update: bool,
    update_ready: bool,
    update_message: Option<String>,
}

impl SettingsDialog {
    pub fn new(current: &Settings) -> Self {
        Self {
            draft: current.clone(),
            checking_update: false,
            update_ready: false,
            update_message: None,
        }
    }

    pub fn finish_update_check(&mut self, message: String, ready: bool) {
        self.checking_update = false;
        self.update_ready = ready;
        self.update_message = Some(message);
    }

    pub fn show(&mut self, ctx: &egui::Context, p: &Palette) -> Option<SettingsResult> {
        let mut result = None;
        let mut open = true;
        egui::Window::new("設定")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .fixed_size([440.0, 0.0])
            .show(ctx, |ui| {
                egui::Grid::new("settings_grid")
                    .num_columns(2)
                    .spacing([14.0, 10.0])
                    .show(ui, |ui| {
                        ui.label("テーマ");
                        ui.horizontal(|ui| {
                            ui.selectable_value(&mut self.draft.dark_mode, true, "ダーク");
                            ui.selectable_value(&mut self.draft.dark_mode, false, "ライト");
                        });
                        ui.end_row();

                        ui.label("フォントサイズ");
                        ui.add(
                            egui::Slider::new(&mut self.draft.font_size, Settings::FONT_SIZE_RANGE)
                                .step_by(1.0)
                                .suffix(" pt"),
                        );
                        ui.end_row();

                        ui.label("本文の最大幅");
                        ui.horizontal(|ui| {
                            ui.selectable_value(&mut self.draft.max_width, 720.0, "狭め");
                            ui.selectable_value(&mut self.draft.max_width, 860.0, "標準");
                            ui.selectable_value(&mut self.draft.max_width, 1080.0, "広め");
                            ui.selectable_value(&mut self.draft.max_width, 0.0, "全幅");
                        });
                        ui.end_row();

                        ui.label("自動再読込");
                        ui.checkbox(&mut self.draft.auto_reload, "ファイル更新時に自動で再読込する");
                        ui.end_row();

                        ui.label("フォントファイル");
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.draft.font_path)
                                    .hint_text("空欄で自動選択")
                                    .desired_width(210.0),
                            );
                            if ui.button("参照").clicked()
                                && let Some(path) = rfd::FileDialog::new()
                                    .add_filter("Font", &["ttf", "otf", "ttc"])
                                    .pick_file()
                            {
                                self.draft.font_path = path.display().to_string();
                            }
                        });
                        ui.end_row();
                    });

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(format!("バージョン {}", env!("CARGO_PKG_VERSION")))
                            .color(p.text_dim),
                    );
                    if ui
                        .add_enabled(!self.checking_update, egui::Button::new("更新を確認"))
                        .clicked()
                    {
                        self.checking_update = true;
                        self.update_ready = false;
                        self.update_message = Some("確認しています".to_owned());
                        result = Some(SettingsResult::CheckUpdate);
                    }
                    if self.update_ready && widgets::primary_button(ui, p, "Ver.Up").clicked() {
                        result = Some(SettingsResult::ApplyUpdate);
                    }
                });
                if let Some(message) = &self.update_message {
                    ui.label(egui::RichText::new(message).size(11.5).color(p.text_dim));
                }

                ui.add_space(10.0);
                ui.separator();
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if widgets::primary_button(ui, p, "保存").clicked() {
                            result = Some(SettingsResult::Save(self.draft.clone()));
                        }
                        if ui.button("キャンセル").clicked() {
                            result = Some(SettingsResult::Close);
                        }
                    });
                });
            });

        if !open && result.is_none() {
            result = Some(SettingsResult::Close);
        }
        result
    }
}

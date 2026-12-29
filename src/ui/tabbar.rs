//! Custom frameless tab bar with window controls, tab reordering, and actions.

use egui::{Align, Align2, FontId, Id, Layout, Margin, Rect, Sense, Stroke, Ui, Vec2, ViewportCommand};

use super::theme::Palette;
use super::widgets;

pub struct TabEntry<'a> {
    pub id: u64,
    pub title: &'a str,
    pub tooltip: &'a str,
    pub active: bool,
    pub has_error: bool,
}

pub enum TabAction {
    ToggleSidebar,
    Select(usize),
    Close(usize),
    Reorder { from: usize, to: usize },
    OpenFile,
    ToggleSearch,
    ToggleSource,
    Reload,
    OpenSettings,
}

pub struct TabBarState<'a> {
    pub sidebar_open: bool,
    pub search_open: bool,
    pub show_source: bool,
    pub has_active: bool,
    pub tabs: &'a [TabEntry<'a>],
}

pub fn show(ui: &mut Ui, p: &Palette, state: &TabBarState<'_>) -> Option<TabAction> {
    let ctx = ui.ctx().clone();
    let mut action = None;
    let frame = egui::Frame::NONE
        .fill(p.panel)
        .inner_margin(Margin {
            left: 8,
            right: 4,
            top: 4,
            bottom: 4,
        })
        .stroke(Stroke::new(1.0, p.border));

    egui::Panel::top("tabbar")
        .exact_size(36.0)
        .frame(frame)
        .show(ui, |ui| {
            let full = ui.max_rect();
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;

                if widgets::active_button(ui, p, "目次", state.sidebar_open)
                    .on_hover_text("サイドバー切替 (Ctrl+B)")
                    .clicked()
                {
                    action = Some(TabAction::ToggleSidebar);
                }

                // Tabs
                let tab_count = state.tabs.len();
                let mut drag_move_window = false;
                let max_tab_area = (ui.available_width() - 260.0).max(80.0);
                let tab_width = if tab_count > 0 {
                    (max_tab_area / tab_count as f32).clamp(90.0, 200.0)
                } else {
                    140.0
                };

                let mut tab_rects = Vec::with_capacity(tab_count);
                let mut dragged_index = None;

                for (i, tab) in state.tabs.iter().enumerate() {
                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::new(tab_width, 26.0), Sense::click_and_drag());
                    tab_rects.push(rect);

                    let fill = if tab.active {
                        p.bg
                    } else if resp.hovered() {
                        p.surface
                    } else {
                        p.panel
                    };
                    ui.painter().rect_filled(rect, 6.0, fill);
                    if tab.active {
                        ui.painter().rect_stroke(
                            rect,
                            6.0,
                            Stroke::new(1.0, p.border),
                            egui::StrokeKind::Inside,
                        );
                    }

                    // Status dot
                    let dot_color = if tab.has_error {
                        p.danger
                    } else if tab.active {
                        p.accent
                    } else {
                        p.text_dim
                    };
                    let dot = Rect::from_center_size(
                        egui::pos2(rect.min.x + 11.0, rect.center().y),
                        Vec2::splat(6.0),
                    );
                    ui.painter().rect_filled(dot, 3.0, dot_color);

                    // Close button area
                    let close_rect = Rect::from_center_size(
                        egui::pos2(rect.max.x - 13.0, rect.center().y),
                        Vec2::splat(16.0),
                    );
                    let close_resp = ui.interact(
                        close_rect,
                        Id::new(("tab_close", tab.id)),
                        Sense::click(),
                    );
                    if close_resp.hovered() {
                        ui.painter().rect_filled(close_rect, 4.0, p.surface_hover);
                    }
                    let cross_color = if close_resp.hovered() {
                        p.text
                    } else {
                        p.text_dim
                    };
                    draw_cross(ui.painter(), close_rect.center(), 3.5, cross_color);

                    // Title text
                    let text_clip = Rect::from_min_max(
                        egui::pos2(rect.min.x + 20.0, rect.min.y),
                        egui::pos2(close_rect.min.x - 2.0, rect.max.y),
                    );
                    ui.painter().with_clip_rect(text_clip).text(
                        egui::pos2(text_clip.min.x, rect.center().y),
                        Align2::LEFT_CENTER,
                        tab.title,
                        FontId::proportional(12.5),
                        if tab.active { p.text } else { p.text_dim },
                    );

                    if close_resp.clicked() || resp.middle_clicked() {
                        action = Some(TabAction::Close(i));
                    } else if resp.clicked() {
                        action = Some(TabAction::Select(i));
                    }

                    if resp.drag_started() && tab_count == 1 {
                        drag_move_window = true;
                    } else if resp.drag_stopped() && tab_count > 1 {
                        dragged_index = Some(i);
                    }

                    resp.on_hover_text(tab.tooltip);
                }

                if drag_move_window {
                    ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                }

                if let Some(from) = dragged_index
                    && let Some(pos) = ctx.pointer_latest_pos()
                    && let Some(to) = tab_rects
                        .iter()
                        .position(|r| pos.x >= r.min.x && pos.x <= r.max.x)
                    && from != to
                {
                    action = Some(TabAction::Reorder { from, to });
                }

                if widgets::flat_button(ui, "+")
                    .on_hover_text("ファイルを開く (Ctrl+O)")
                    .clicked()
                {
                    action = Some(TabAction::OpenFile);
                }

                // Right-aligned controls
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;

                    // Window close / maximize / minimize
                    if window_button(ui, p, WindowBtn::Close) {
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                    }
                    let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
                    if window_button(ui, p, WindowBtn::Maximize(maximized)) {
                        ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
                    }
                    if window_button(ui, p, WindowBtn::Minimize) {
                        ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                    }

                    ui.add_space(4.0);

                    if widgets::flat_button(ui, "設定")
                        .on_hover_text("設定")
                        .clicked()
                    {
                        action = Some(TabAction::OpenSettings);
                    }

                    if state.has_active {
                        if widgets::flat_button(ui, "更新")
                            .on_hover_text("再読込 (F5 / Ctrl+R)")
                            .clicked()
                        {
                            action = Some(TabAction::Reload);
                        }
                        if widgets::active_button(ui, p, "ソース", state.show_source)
                            .on_hover_text("ソース表示切替 (Ctrl+U)")
                            .clicked()
                        {
                            action = Some(TabAction::ToggleSource);
                        }
                        if widgets::active_button(ui, p, "検索", state.search_open)
                            .on_hover_text("ページ内検索 (Ctrl+F)")
                            .clicked()
                        {
                            action = Some(TabAction::ToggleSearch);
                        }
                    }

                    // Remaining empty space acts as window drag handle
                    let avail = ui.available_size();
                    if avail.x > 8.0 {
                        let (_, drag_resp) = ui.allocate_exact_size(
                            Vec2::new(avail.x, full.height() - 8.0),
                            Sense::click_and_drag(),
                        );
                        if drag_resp.drag_started() {
                            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                        }
                        if drag_resp.double_clicked() {
                            ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
                        }
                    }
                });
            });
        });

    action
}

enum WindowBtn {
    Minimize,
    Maximize(bool),
    Close,
}

fn window_button(ui: &mut Ui, p: &Palette, kind: WindowBtn) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(30.0, 26.0), Sense::click());
    let hovered = resp.hovered();
    if hovered {
        let fill = match kind {
            WindowBtn::Close => p.danger,
            _ => p.surface_hover,
        };
        ui.painter().rect_filled(rect, 5.0, fill);
    }
    let fg = match kind {
        WindowBtn::Close if hovered => p.bg,
        _ if hovered => p.text,
        _ => p.text_dim,
    };
    let c = rect.center();
    let stroke = Stroke::new(1.3, fg);
    match kind {
        WindowBtn::Minimize => {
            ui.painter()
                .line_segment([egui::pos2(c.x - 5.0, c.y + 2.0), egui::pos2(c.x + 5.0, c.y + 2.0)], stroke);
        }
        WindowBtn::Maximize(is_max) => {
            if is_max {
                let back = Rect::from_center_size(egui::pos2(c.x + 1.5, c.y - 1.5), Vec2::splat(8.0));
                let front = Rect::from_center_size(egui::pos2(c.x - 1.5, c.y + 1.5), Vec2::splat(8.0));
                ui.painter().rect_stroke(back, 1.0, stroke, egui::StrokeKind::Inside);
                ui.painter().rect_filled(front, 1.0, if hovered { p.surface_hover } else { p.panel });
                ui.painter().rect_stroke(front, 1.0, stroke, egui::StrokeKind::Inside);
            } else {
                let r = Rect::from_center_size(c, Vec2::splat(9.0));
                ui.painter().rect_stroke(r, 1.0, stroke, egui::StrokeKind::Inside);
            }
        }
        WindowBtn::Close => {
            draw_cross(ui.painter(), c, 4.5, fg);
        }
    }
    resp.clicked()
}

fn draw_cross(painter: &egui::Painter, center: egui::Pos2, half: f32, color: egui::Color32) {
    let stroke = Stroke::new(1.3, color);
    painter.line_segment(
        [
            egui::pos2(center.x - half, center.y - half),
            egui::pos2(center.x + half, center.y + half),
        ],
        stroke,
    );
    painter.line_segment(
        [
            egui::pos2(center.x + half, center.y - half),
            egui::pos2(center.x - half, center.y + half),
        ],
        stroke,
    );
}

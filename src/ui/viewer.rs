//! Markdown document renderer, virtualized source view, search bar, and welcome screen.

use egui::text::{LayoutJob, TextFormat};
use egui::{Align, Color32, CornerRadius, FontFamily, FontId, Margin, Sense, Stroke, Ui, Vec2};

use crate::document::TabDocument;
use crate::markdown::{Block, ListItem, Span, TableAlign};

use super::diagram;
use super::theme::Palette;
use super::widgets;

pub enum ViewerAction {
    OpenFile,
    OpenLink(String),
    CopyText(String),
    SearchNext,
    SearchPrev,
    CloseSearch,
}

pub struct SearchState<'a> {
    pub open: bool,
    pub query: &'a mut String,
    pub focus_input: &'a mut bool,
    pub match_blocks: &'a [usize],
    pub active_match: usize,
}

pub fn show_welcome(ui: &mut Ui, p: &Palette) -> Option<ViewerAction> {
    let mut action = None;
    ui.vertical_centered(|ui| {
        let top_pad = (ui.available_height() * 0.28).max(40.0);
        ui.add_space(top_pad);
        ui.label(
            egui::RichText::new("IkMdView")
                .size(28.0)
                .color(p.heading)
                .strong(),
        );
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new("軽量 Markdown ビューア")
                .size(14.0)
                .color(p.text_dim),
        );
        ui.add_space(20.0);
        if widgets::primary_button(ui, p, "ファイルを開く (Ctrl+O)").clicked() {
            action = Some(ViewerAction::OpenFile);
        }
        ui.add_space(12.0);
        ui.label(
            egui::RichText::new("Markdown ファイルをウィンドウへドラッグ & ドロップしても開けます")
                .size(12.5)
                .color(p.text_dim),
        );
    });
    action
}

pub fn show_search_bar(
    ui: &mut Ui,
    p: &Palette,
    search: &mut SearchState<'_>,
) -> Option<ViewerAction> {
    if !search.open {
        return None;
    }
    let mut action = None;
    let frame = egui::Frame::NONE
        .fill(p.panel)
        .inner_margin(Margin::symmetric(12, 6))
        .stroke(Stroke::new(1.0, p.border));

    frame.show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("検索:").size(12.5).color(p.text_dim));
            let resp = ui.add(
                egui::TextEdit::singleline(search.query)
                    .hint_text("キーワードを入力...")
                    .desired_width(240.0),
            );
            if *search.focus_input {
                resp.request_focus();
                *search.focus_input = false;
            }
            if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                if ui.input(|i| i.modifiers.shift) {
                    action = Some(ViewerAction::SearchPrev);
                } else {
                    action = Some(ViewerAction::SearchNext);
                }
                resp.request_focus();
            }

            let count_text = if search.query.trim().is_empty() {
                String::new()
            } else if search.match_blocks.is_empty() {
                "0 件".to_owned()
            } else {
                format!("{} / {} ブロック", search.active_match + 1, search.match_blocks.len())
            };
            if !count_text.is_empty() {
                ui.label(egui::RichText::new(count_text).size(12.0).color(p.text_dim));
            }

            if widgets::flat_button(ui, "前へ").clicked() {
                action = Some(ViewerAction::SearchPrev);
            }
            if widgets::flat_button(ui, "次へ").clicked() {
                action = Some(ViewerAction::SearchNext);
            }
            if widgets::flat_button(ui, "閉じる").clicked() {
                action = Some(ViewerAction::CloseSearch);
            }
        });
    });

    action
}

pub fn show_document(
    ui: &mut Ui,
    p: &Palette,
    doc: &mut TabDocument,
    font_size: f32,
    max_width: f32,
    search_query: &str,
    focused_match_block: Option<usize>,
) -> Option<ViewerAction> {
    let mut action = None;

    if let Some(err) = &doc.error {
        let banner = egui::Frame::NONE
            .fill(p.danger.linear_multiply(0.18))
            .inner_margin(Margin::symmetric(12, 8))
            .stroke(Stroke::new(1.0, p.danger));
        banner.show(ui, |ui| {
            ui.label(egui::RichText::new(err).color(p.danger));
        });
    }

    if doc.show_source {
        show_source_view(ui, p, doc, font_size);
        return None;
    }

    let scroll_target = doc.scroll_to_block.take();
    let needle_lower = search_query.trim().to_lowercase();

    egui::ScrollArea::vertical()
        .id_salt(("doc_scroll", doc.id))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let avail = ui.available_width();
            let content_w = if max_width > 0.0 && avail > max_width + 48.0 {
                max_width
            } else {
                (avail - 48.0).max(200.0)
            };
            let side_pad = ((avail - content_w) * 0.5).max(24.0);

            egui::Frame::NONE
                .inner_margin(Margin {
                    left: side_pad as i8,
                    right: side_pad as i8,
                    top: 20,
                    bottom: 48,
                })
                .show(ui, |ui| {
                    ui.set_width(content_w);
                    let mut ctx_render = RenderCtx {
                        p,
                        base_size: font_size,
                        needle_lower: &needle_lower,
                        action: &mut action,
                        code_id_counter: 0,
                    };

                    for (idx, block) in doc.parsed.blocks.iter().enumerate() {
                        let is_match = !needle_lower.is_empty() && block.contains_query(&needle_lower);
                        let is_focused = focused_match_block == Some(idx);

                        let resp = if is_match {
                            let bg = if is_focused {
                                p.accent.linear_multiply(0.18)
                            } else {
                                p.match_bg
                            };
                            let stroke = if is_focused {
                                Stroke::new(1.5, p.accent)
                            } else {
                                Stroke::NONE
                            };
                            egui::Frame::NONE
                                .fill(bg)
                                .stroke(stroke)
                                .corner_radius(CornerRadius::same(6))
                                .inner_margin(Margin::symmetric(8, 4))
                                .show(ui, |ui| {
                                    ctx_render.render_block(ui, block, idx);
                                })
                                .response
                        } else {
                            ui.scope(|ui| {
                                ctx_render.render_block(ui, block, idx);
                            })
                            .response
                        };

                        if scroll_target == Some(idx) {
                            resp.scroll_to_me(Some(Align::TOP));
                        }
                    }
                });
        });

    action
}

fn show_source_view(ui: &mut Ui, p: &Palette, doc: &TabDocument, font_size: f32) {
    let lines: Vec<&str> = doc.source.lines().collect();
    let row_height = (font_size * 1.45).max(18.0);
    let mono = FontId::new((font_size * 0.92).max(10.0), FontFamily::Monospace);

    egui::Frame::NONE
        .fill(p.code_bg)
        .inner_margin(Margin::symmetric(16, 12))
        .show(ui, |ui| {
            egui::ScrollArea::both()
                .id_salt(("src_scroll", doc.id))
                .auto_shrink([false, false])
                .show_rows(ui, row_height, lines.len(), |ui, row_range| {
                    let gutter_width = ((lines.len().max(1).ilog10() + 2) as f32) * font_size * 0.6;
                    for row in row_range {
                        ui.horizontal(|ui| {
                            ui.allocate_ui_with_layout(
                                Vec2::new(gutter_width, row_height),
                                egui::Layout::right_to_left(Align::Center),
                                |ui| {
                                    ui.label(
                                        egui::RichText::new(format!("{}", row + 1))
                                            .font(mono.clone())
                                            .color(p.text_dim),
                                    );
                                },
                            );
                            ui.add_space(10.0);
                            ui.label(
                                egui::RichText::new(lines[row])
                                    .font(mono.clone())
                                    .color(p.text),
                            );
                        });
                    }
                });
        });
}

struct RenderCtx<'a> {
    p: &'a Palette,
    base_size: f32,
    needle_lower: &'a str,
    action: &'a mut Option<ViewerAction>,
    code_id_counter: usize,
}

impl RenderCtx<'_> {
    fn render_block(&mut self, ui: &mut Ui, block: &Block, block_idx: usize) {
        match block {
            Block::Heading { level, spans, .. } => {
                let scale = match level {
                    1 => 1.85,
                    2 => 1.48,
                    3 => 1.24,
                    4 => 1.08,
                    5 => 0.98,
                    _ => 0.92,
                };
                let size = self.base_size * scale;
                let top_space = match level {
                    1 => 14.0,
                    2 => 12.0,
                    _ => 8.0,
                };
                if block_idx > 0 {
                    ui.add_space(top_space);
                }
                let color = if *level <= 4 {
                    self.p.heading
                } else {
                    self.p.text_dim
                };
                self.render_spans(ui, spans, size, color, true);
                if *level <= 2 {
                    ui.add_space(3.0);
                    let (rect, _) = ui.allocate_exact_size(
                        Vec2::new(ui.available_width(), 1.0),
                        Sense::hover(),
                    );
                    ui.painter().rect_filled(rect, 0.0, self.p.border);
                }
                ui.add_space(6.0);
            }
            Block::Paragraph(spans) => {
                self.render_spans(ui, spans, self.base_size, self.p.text, false);
                ui.add_space(8.0);
            }
            Block::Code {
                lang,
                code,
                diagram: parsed_diagram,
            } => {
                self.code_id_counter += 1;
                let code_id = (block_idx, self.code_id_counter);
                let toggle_id = egui::Id::new(("diagram_show_src", code_id));
                let mut show_src = if parsed_diagram.is_some() {
                    ui.data(|d| d.get_temp::<bool>(toggle_id).unwrap_or(false))
                } else {
                    true
                };

                let frame = egui::Frame::NONE
                    .fill(self.p.code_bg)
                    .stroke(Stroke::new(1.0, self.p.border))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::symmetric(12, 8));

                frame.show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        if !lang.is_empty() {
                            ui.label(
                                egui::RichText::new(lang)
                                    .size(11.5)
                                    .color(self.p.text_dim)
                                    .monospace(),
                            );
                        }
                        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                            if widgets::flat_button(ui, "コピー").clicked() {
                                *self.action = Some(ViewerAction::CopyText(code.clone()));
                            }
                            if parsed_diagram.is_some() {
                                let label = if show_src { "図を表示" } else { "ソース" };
                                if widgets::flat_button(ui, label).clicked() {
                                    show_src = !show_src;
                                    ui.data_mut(|d| d.insert_temp(toggle_id, show_src));
                                }
                            }
                        });
                    });
                    ui.add_space(2.0);
                    if let Some(diag) = parsed_diagram.as_ref().filter(|_| !show_src) {
                        egui::ScrollArea::horizontal()
                            .id_salt(("diag_hscroll", code_id))
                            .show(ui, |ui| {
                                diagram::show(ui, self.p, diag, self.base_size);
                            });
                    } else {
                        egui::ScrollArea::horizontal()
                            .id_salt(("code_hscroll", code_id))
                            .show(ui, |ui| {
                                let mono = FontId::new(
                                    (self.base_size * 0.88).max(10.0),
                                    FontFamily::Monospace,
                                );
                                ui.label(egui::RichText::new(code).font(mono).color(self.p.text));
                            });
                    }
                });
                ui.add_space(10.0);
            }
            Block::Quote(blocks) => {
                let quote_start = ui.cursor().min;
                let frame = egui::Frame::NONE
                    .fill(self.p.surface.linear_multiply(0.45))
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(Margin {
                        left: 14,
                        right: 10,
                        top: 6,
                        bottom: 2,
                    });
                let resp = frame
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        for (i, b) in blocks.iter().enumerate() {
                            self.render_block(ui, b, i);
                        }
                    })
                    .response;
                let bar = egui::Rect::from_min_max(
                    quote_start,
                    egui::pos2(quote_start.x + 3.0, resp.rect.max.y),
                );
                ui.painter().rect_filled(bar, 1.5, self.p.quote_bar);
                ui.add_space(8.0);
            }
            Block::List { start, items } => {
                for (i, item) in items.iter().enumerate() {
                    self.render_list_item(ui, *start, i, item);
                }
                ui.add_space(6.0);
            }
            Block::Table {
                alignments,
                headers,
                rows,
            } => {
                self.render_table(ui, block_idx, alignments, headers, rows);
                ui.add_space(10.0);
            }
            Block::Rule => {
                ui.add_space(6.0);
                let (rect, _) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), 1.0),
                    Sense::hover(),
                );
                ui.painter().rect_filled(rect, 0.0, self.p.border);
                ui.add_space(10.0);
            }
        }
    }

    fn render_list_item(
        &mut self,
        ui: &mut Ui,
        start: Option<u64>,
        index: usize,
        item: &ListItem,
    ) {
        ui.horizontal_top(|ui| {
            ui.add_space(6.0);
            let marker = if let Some(checked) = item.checked {
                if checked { "[x]" } else { "[ ]" }.to_owned()
            } else if let Some(first) = start {
                format!("{}.", first + index as u64)
            } else {
                "-".to_owned()
            };
            let marker_color = match item.checked {
                Some(true) => self.p.success,
                Some(false) => self.p.text_dim,
                None => self.p.accent,
            };
            ui.label(
                egui::RichText::new(marker)
                    .size(self.base_size)
                    .monospace()
                    .color(marker_color),
            );
            ui.vertical(|ui| {
                ui.set_width(ui.available_width());
                for (bi, b) in item.blocks.iter().enumerate() {
                    self.render_block(ui, b, bi);
                }
            });
        });
    }

    fn render_table(
        &mut self,
        ui: &mut Ui,
        block_idx: usize,
        alignments: &[TableAlign],
        headers: &[Vec<Span>],
        rows: &[Vec<Vec<Span>>],
    ) {
        let cols = headers
            .len()
            .max(rows.iter().map(Vec::len).max().unwrap_or(0));
        if cols == 0 {
            return;
        }
        let frame = egui::Frame::NONE
            .stroke(Stroke::new(1.0, self.p.border))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::same(6));

        frame.show(ui, |ui| {
            egui::ScrollArea::horizontal()
                .id_salt(("table_hscroll", block_idx))
                .show(ui, |ui| {
                    egui::Grid::new(("md_table", block_idx))
                        .num_columns(cols)
                        .striped(true)
                        .spacing([14.0, 6.0])
                        .show(ui, |ui| {
                            if !headers.is_empty() {
                                for (c, cell) in headers.iter().enumerate() {
                                    let align = alignments.get(c).copied().unwrap_or(TableAlign::None);
                                    self.render_table_cell(ui, cell, align, true);
                                }
                                ui.end_row();
                            }
                            for row in rows {
                                for c in 0..cols {
                                    let align = alignments.get(c).copied().unwrap_or(TableAlign::None);
                                    if let Some(cell) = row.get(c) {
                                        self.render_table_cell(ui, cell, align, false);
                                    } else {
                                        ui.label("");
                                    }
                                }
                                ui.end_row();
                            }
                        });
                });
        });
    }

    fn render_table_cell(&mut self, ui: &mut Ui, spans: &[Span], align: TableAlign, header: bool) {
        let layout = match align {
            TableAlign::Right => egui::Layout::right_to_left(Align::Center),
            TableAlign::Center => egui::Layout::top_down(Align::Center),
            TableAlign::Left | TableAlign::None => egui::Layout::left_to_right(Align::Center),
        };
        let color = if header { self.p.heading } else { self.p.text };
        ui.with_layout(layout, |ui| {
            self.render_spans(ui, spans, self.base_size * 0.94, color, header);
        });
    }

    fn render_spans(
        &mut self,
        ui: &mut Ui,
        spans: &[Span],
        size: f32,
        default_color: Color32,
        force_bold: bool,
    ) {
        let has_links = spans.iter().any(|s| s.link.is_some());
        if !has_links {
            let job = self.build_layout_job(spans, size, default_color, force_bold);
            ui.add(egui::Label::new(job).wrap());
            return;
        }

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for span in spans {
                let mut format = self.span_format(span, size, default_color, force_bold);
                if let Some(url) = &span.link {
                    format.color = self.p.accent;
                    format.underline = Stroke::new(1.0, self.p.accent);
                    let mut job = LayoutJob::default();
                    job.append(&span.text, 0.0, format);
                    let resp = ui
                        .add(egui::Label::new(job).sense(Sense::click()).wrap())
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(url);
                    if resp.clicked() {
                        *self.action = Some(ViewerAction::OpenLink(url.clone()));
                    }
                } else {
                    let mut job = LayoutJob::default();
                    self.append_highlighted(&mut job, &span.text, format);
                    ui.add(egui::Label::new(job).wrap());
                }
            }
        });
    }

    fn build_layout_job(
        &self,
        spans: &[Span],
        size: f32,
        default_color: Color32,
        force_bold: bool,
    ) -> LayoutJob {
        let mut job = LayoutJob::default();
        for span in spans {
            let format = self.span_format(span, size, default_color, force_bold);
            self.append_highlighted(&mut job, &span.text, format);
        }
        job
    }

    fn span_format(
        &self,
        span: &Span,
        size: f32,
        default_color: Color32,
        force_bold: bool,
    ) -> TextFormat {
        let family = if span.style.code {
            FontFamily::Monospace
        } else {
            FontFamily::Proportional
        };
        let effective_size = if span.style.code {
            (size * 0.9).max(10.0)
        } else {
            size
        };
        let color = if span.style.code {
            self.p.code_fg
        } else if span.style.bold || force_bold {
            self.p.heading
        } else {
            default_color
        };
        let bg = if span.style.code {
            self.p.surface
        } else {
            Color32::TRANSPARENT
        };
        let strikethrough = if span.style.strikethrough {
            Stroke::new(1.2, color)
        } else {
            Stroke::NONE
        };
        TextFormat {
            font_id: FontId::new(effective_size, family),
            color,
            background: bg,
            italics: span.style.italic,
            strikethrough,
            ..Default::default()
        }
    }

    fn append_highlighted(&self, job: &mut LayoutJob, text: &str, base: TextFormat) {
        if self.needle_lower.is_empty() {
            job.append(text, 0.0, base);
            return;
        }
        let lower = text.to_lowercase();
        if lower.len() != text.len() {
            // Non-1:1 case folding byte length: fall back to whole span formatting.
            job.append(text, 0.0, base);
            return;
        }
        let mut cursor = 0;
        while let Some(rel) = lower[cursor..].find(self.needle_lower) {
            let start = cursor + rel;
            let end = start + self.needle_lower.len();
            if start > cursor {
                job.append(&text[cursor..start], 0.0, base.clone());
            }
            let mut hi = base.clone();
            hi.background = self.p.accent.linear_multiply(0.45);
            job.append(&text[start..end], 0.0, hi);
            cursor = end;
        }
        if cursor < text.len() {
            job.append(&text[cursor..], 0.0, base);
        }
    }
}

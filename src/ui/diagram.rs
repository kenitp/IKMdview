//! Native Pure-Rust vector renderer for Mermaid and PlantUML diagrams via `egui::Painter`.

use egui::{Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2};

use crate::diagram::{Diagram, Direction, Flowchart, NodeShape, SeqStep, Sequence};

use super::theme::Palette;

pub fn show(ui: &mut Ui, p: &Palette, diagram: &Diagram, base_size: f32) {
    match diagram {
        Diagram::Flowchart(fc) => show_flowchart(ui, p, fc, base_size),
        Diagram::Sequence(seq) => show_sequence(ui, p, seq, base_size),
    }
}

fn show_flowchart(ui: &mut Ui, p: &Palette, fc: &Flowchart, base_size: f32) {
    if fc.nodes.is_empty() {
        return;
    }
    let font_size = (base_size * 0.86).clamp(11.0, 18.0);
    let font = FontId::proportional(font_size);
    let label_font = FontId::proportional((font_size * 0.88).max(10.0));

    // Measure each node
    let node_sizes: Vec<Vec2> = fc
        .nodes
        .iter()
        .map(|node| {
            let galley = ui
                .painter()
                .layout_no_wrap(node.label.clone(), font.clone(), p.text);
            let text_sz = galley.size();
            match node.shape {
                NodeShape::Circle => {
                    let d = (text_sz.x.max(text_sz.y) + 20.0).max(34.0);
                    Vec2::splat(d)
                }
                NodeShape::Diamond => Vec2::new(
                    (text_sz.x * 1.45 + 28.0).max(86.0),
                    (text_sz.y * 1.65 + 24.0).max(52.0),
                ),
                NodeShape::Rect | NodeShape::Round => {
                    Vec2::new((text_sz.x + 28.0).max(76.0), (text_sz.y + 18.0).max(34.0))
                }
            }
        })
        .collect();

    // Assign layers via topological rank (cycle-safe)
    let layers = assign_layers(fc);
    let max_layer = layers.iter().copied().max().unwrap_or(0);
    let mut by_layer: Vec<Vec<usize>> = vec![Vec::new(); max_layer + 1];
    for (i, &l) in layers.iter().enumerate() {
        by_layer[l].push(i);
    }

    let horizontal = matches!(fc.direction, Direction::LeftRight | Direction::RightLeft);
    let reverse = matches!(fc.direction, Direction::BottomUp | Direction::RightLeft);
    if reverse {
        by_layer.reverse();
    }

    let layer_gap = if horizontal { 58.0 } else { 48.0 };
    let sibling_gap = 26.0;
    let pad = 20.0;

    // Compute per-layer primary extent and cross extent
    let mut layer_primary = Vec::with_capacity(by_layer.len());
    let mut layer_cross = Vec::with_capacity(by_layer.len());
    for group in &by_layer {
        let mut p_max = 0.0f32;
        let mut c_sum = 0.0f32;
        for (idx, &n) in group.iter().enumerate() {
            let sz = node_sizes[n];
            if horizontal {
                p_max = p_max.max(sz.x);
                c_sum += sz.y;
            } else {
                p_max = p_max.max(sz.y);
                c_sum += sz.x;
            }
            if idx > 0 {
                c_sum += sibling_gap;
            }
        }
        layer_primary.push(p_max);
        layer_cross.push(c_sum);
    }

    let total_primary: f32 = layer_primary.iter().sum::<f32>()
        + layer_gap * (by_layer.len().saturating_sub(1) as f32);
    let total_cross: f32 = layer_cross.iter().copied().fold(0.0f32, f32::max);

    let has_back_edge = fc.edges.iter().any(|e| layers[e.from] >= layers[e.to]);
    let extra_margin = if has_back_edge { 34.0 } else { 0.0 };

    let canvas_size = if horizontal {
        Vec2::new(total_primary + pad * 2.0, total_cross + pad * 2.0 + extra_margin)
    } else {
        Vec2::new(total_cross + pad * 2.0 + extra_margin, total_primary + pad * 2.0)
    };

    let (rect, _) = ui.allocate_exact_size(canvas_size, Sense::hover());
    let painter = ui.painter_at(rect);

    // Position nodes
    let mut rects = vec![Rect::NOTHING; fc.nodes.len()];
    let mut p_cursor = pad;
    for (li, group) in by_layer.iter().enumerate() {
        let p_extent = layer_primary[li];
        let mut c_cursor = pad + (total_cross - layer_cross[li]) * 0.5;
        for &n in group {
            let sz = node_sizes[n];
            let center = if horizontal {
                Pos2::new(
                    rect.min.x + p_cursor + p_extent * 0.5,
                    rect.min.y + c_cursor + sz.y * 0.5,
                )
            } else {
                Pos2::new(
                    rect.min.x + c_cursor + sz.x * 0.5,
                    rect.min.y + p_cursor + p_extent * 0.5,
                )
            };
            rects[n] = Rect::from_center_size(center, sz);
            c_cursor += (if horizontal { sz.y } else { sz.x }) + sibling_gap;
        }
        p_cursor += p_extent + layer_gap;
    }

    // Draw edges first (behind nodes)
    let edge_stroke = Stroke::new(1.5, p.quote_bar);
    for edge in &fc.edges {
        let from_r = rects[edge.from];
        let to_r = rects[edge.to];
        if edge.from == edge.to {
            // Self-loop on right side
            let start = Pos2::new(from_r.max.x, from_r.center().y - 6.0);
            let p1 = Pos2::new(from_r.max.x + 22.0, from_r.center().y - 14.0);
            let p2 = Pos2::new(from_r.max.x + 22.0, from_r.center().y + 14.0);
            let end = Pos2::new(from_r.max.x, from_r.center().y + 6.0);
            draw_polyline(&painter, &[start, p1, p2, end], edge_stroke, edge.dashed);
            if edge.arrow {
                draw_arrowhead(&painter, p2, end, p.quote_bar);
            }
            if !edge.label.is_empty() {
                draw_edge_label(
                    &painter,
                    p,
                    Pos2::new(from_r.max.x + 26.0, from_r.center().y),
                    &edge.label,
                    &label_font,
                );
            }
            continue;
        }

        let is_backward = if reverse {
            layers[edge.from] <= layers[edge.to]
        } else {
            layers[edge.from] >= layers[edge.to]
        };

        if is_backward {
            // Route around outside to avoid overlapping forward nodes
            let (start, mid1, mid2, end, label_pos) = if horizontal {
                let y = rect.max.y - pad * 0.5 - 8.0;
                let s = Pos2::new(from_r.center().x, from_r.max.y);
                let e = Pos2::new(to_r.center().x, to_r.max.y);
                let m1 = Pos2::new(s.x, y);
                let m2 = Pos2::new(e.x, y);
                (s, m1, m2, e, Pos2::new((m1.x + m2.x) * 0.5, y))
            } else {
                let x = rect.max.x - pad * 0.5 - 8.0;
                let s = Pos2::new(from_r.max.x, from_r.center().y);
                let e = Pos2::new(to_r.max.x, to_r.center().y);
                let m1 = Pos2::new(x, s.y);
                let m2 = Pos2::new(x, e.y);
                (s, m1, m2, e, Pos2::new(x, (m1.y + m2.y) * 0.5))
            };
            draw_polyline(&painter, &[start, mid1, mid2, end], edge_stroke, edge.dashed);
            if edge.arrow {
                draw_arrowhead(&painter, mid2, end, p.quote_bar);
            }
            if !edge.label.is_empty() {
                draw_edge_label(&painter, p, label_pos, &edge.label, &label_font);
            }
        } else {
            let (start, end) = connect_rects(from_r, to_r, horizontal);
            draw_segment(&painter, start, end, edge_stroke, edge.dashed);
            if edge.arrow {
                draw_arrowhead(&painter, start, end, p.quote_bar);
            }
            if !edge.label.is_empty() {
                let mid = Pos2::new((start.x + end.x) * 0.5, (start.y + end.y) * 0.5);
                draw_edge_label(&painter, p, mid, &edge.label, &label_font);
            }
        }
    }

    // Draw nodes
    let node_stroke = Stroke::new(1.4, p.accent);
    for (i, node) in fc.nodes.iter().enumerate() {
        let r = rects[i];
        match node.shape {
            NodeShape::Rect => {
                painter.rect(r, CornerRadius::same(4), p.surface, node_stroke, egui::StrokeKind::Inside);
            }
            NodeShape::Round => {
                painter.rect(
                    r,
                    CornerRadius::same((r.height() * 0.45) as u8),
                    p.surface,
                    node_stroke,
                    egui::StrokeKind::Inside,
                );
            }
            NodeShape::Circle => {
                let radius = r.width().min(r.height()) * 0.5;
                painter.circle(r.center(), radius, p.surface, node_stroke);
            }
            NodeShape::Diamond => {
                let pts = vec![
                    Pos2::new(r.center().x, r.min.y),
                    Pos2::new(r.max.x, r.center().y),
                    Pos2::new(r.center().x, r.max.y),
                    Pos2::new(r.min.x, r.center().y),
                ];
                painter.add(Shape::convex_polygon(pts, p.surface, node_stroke));
            }
        }
        painter.text(r.center(), Align2::CENTER_CENTER, &node.label, font.clone(), p.heading);
    }
}

fn show_sequence(ui: &mut Ui, p: &Palette, seq: &Sequence, base_size: f32) {
    if seq.participants.is_empty() || seq.steps.is_empty() {
        return;
    }
    let font_size = (base_size * 0.86).clamp(11.0, 18.0);
    let font = FontId::proportional(font_size);
    let msg_font = FontId::proportional((font_size * 0.9).max(10.0));

    let box_h = 32.0;
    let box_widths: Vec<f32> = seq
        .participants
        .iter()
        .map(|part| {
            let w = ui
                .painter()
                .layout_no_wrap(part.label.clone(), font.clone(), p.text)
                .size()
                .x;
            (w + 26.0).max(84.0)
        })
        .collect();

    // Ensure enough spacing between adjacent participants for message labels
    let mut min_gap = 130.0f32;
    for step in &seq.steps {
        if let SeqStep::Message {
            from, to, label, ..
        } = step
            && from != to
            && !label.is_empty()
        {
            let w = ui
                .painter()
                .layout_no_wrap(label.clone(), msg_font.clone(), p.text)
                .size()
                .x;
            let span = from.abs_diff(*to) as f32;
            min_gap = min_gap.max((w + 36.0) / span);
        }
    }

    let pad = 20.0;
    let mut col_x = Vec::with_capacity(seq.participants.len());
    let mut cursor = pad + box_widths[0] * 0.5;
    col_x.push(cursor);
    for i in 1..seq.participants.len() {
        let spacing = min_gap.max((box_widths[i - 1] + box_widths[i]) * 0.5 + 24.0);
        cursor += spacing;
        col_x.push(cursor);
    }
    let total_w = cursor + box_widths.last().copied().unwrap_or(84.0) * 0.5 + pad + 40.0;

    let step_h = 42.0;
    let top_y = pad;
    let steps_start_y = top_y + box_h + 24.0;
    let steps_end_y = steps_start_y + (seq.steps.len() as f32) * step_h;
    let bottom_box_y = steps_end_y + 12.0;
    let total_h = bottom_box_y + box_h + pad;

    let (rect, _) = ui.allocate_exact_size(Vec2::new(total_w, total_h), Sense::hover());
    let painter = ui.painter_at(rect);

    let box_stroke = Stroke::new(1.3, p.accent);
    let lifeline_stroke = Stroke::new(1.0, p.border);

    // Lifelines and top/bottom participant boxes
    for (i, part) in seq.participants.iter().enumerate() {
        let cx = rect.min.x + col_x[i];
        draw_segment(
            &painter,
            Pos2::new(cx, rect.min.y + top_y + box_h),
            Pos2::new(cx, rect.min.y + bottom_box_y),
            lifeline_stroke,
            true,
        );
        for &y in &[top_y, bottom_box_y] {
            let r = Rect::from_center_size(
                Pos2::new(cx, rect.min.y + y + box_h * 0.5),
                Vec2::new(box_widths[i], box_h),
            );
            painter.rect(r, CornerRadius::same(5), p.surface, box_stroke, egui::StrokeKind::Inside);
            painter.text(r.center(), Align2::CENTER_CENTER, &part.label, font.clone(), p.heading);
        }
    }

    // Steps
    let arrow_stroke = Stroke::new(1.5, p.text);
    for (si, step) in seq.steps.iter().enumerate() {
        let y = rect.min.y + steps_start_y + (si as f32) * step_h + 14.0;
        match step {
            SeqStep::Message {
                from,
                to,
                label,
                dashed,
            } => {
                let x1 = rect.min.x + col_x[*from];
                let x2 = rect.min.x + col_x[*to];
                if from == to {
                    let loop_w = 34.0;
                    let loop_h = 18.0;
                    let p0 = Pos2::new(x1, y - 4.0);
                    let p1 = Pos2::new(x1 + loop_w, y - 4.0);
                    let p2 = Pos2::new(x1 + loop_w, y - 4.0 + loop_h);
                    let p3 = Pos2::new(x1, y - 4.0 + loop_h);
                    draw_polyline(&painter, &[p0, p1, p2, p3], arrow_stroke, *dashed);
                    draw_arrowhead(&painter, p2, p3, p.text);
                    if !label.is_empty() {
                        painter.text(
                            Pos2::new(x1 + loop_w + 6.0, y + 4.0),
                            Align2::LEFT_CENTER,
                            label,
                            msg_font.clone(),
                            p.text,
                        );
                    }
                } else {
                    let start = Pos2::new(x1, y);
                    let end = Pos2::new(x2, y);
                    draw_segment(&painter, start, end, arrow_stroke, *dashed);
                    draw_arrowhead(&painter, start, end, p.text);
                    if !label.is_empty() {
                        painter.text(
                            Pos2::new((x1 + x2) * 0.5, y - 10.0),
                            Align2::CENTER_BOTTOM,
                            label,
                            msg_font.clone(),
                            p.text,
                        );
                    }
                }
            }
            SeqStep::Note { target, text } => {
                let cx = rect.min.x + col_x[*target];
                let sz = painter
                    .layout_no_wrap(text.clone(), msg_font.clone(), p.text)
                    .size();
                let note_r = Rect::from_center_size(
                    Pos2::new(cx, y),
                    Vec2::new((sz.x + 18.0).max(60.0), (sz.y + 10.0).max(22.0)),
                );
                painter.rect(
                    note_r,
                    CornerRadius::same(4),
                    p.panel,
                    Stroke::new(1.0, p.warning),
                    egui::StrokeKind::Inside,
                );
                painter.text(
                    note_r.center(),
                    Align2::CENTER_CENTER,
                    text,
                    msg_font.clone(),
                    p.text,
                );
            }
        }
    }
}

fn assign_layers(fc: &Flowchart) -> Vec<usize> {
    let n = fc.nodes.len();
    let mut indeg = vec![0usize; n];
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    for e in &fc.edges {
        if e.from != e.to {
            adj[e.from].push(e.to);
            indeg[e.to] += 1;
        }
    }
    let mut layers = vec![0usize; n];
    let mut visited = vec![false; n];
    let mut queue: Vec<usize> = (0..n).filter(|&i| indeg[i] == 0).collect();

    let mut head = 0;
    loop {
        while head < queue.len() {
            let u = queue[head];
            head += 1;
            visited[u] = true;
            for &v in &adj[u] {
                if !visited[v] {
                    layers[v] = layers[v].max(layers[u] + 1);
                    indeg[v] = indeg[v].saturating_sub(1);
                    if indeg[v] == 0 {
                        queue.push(v);
                    }
                }
            }
        }
        // Break cycles if any unvisited nodes remain
        if let Some(next) = (0..n).find(|&i| !visited[i]) {
            queue.push(next);
        } else {
            break;
        }
    }
    layers
}

fn connect_rects(from: Rect, to: Rect, horizontal: bool) -> (Pos2, Pos2) {
    if horizontal {
        if to.center().x >= from.center().x {
            (
                Pos2::new(from.max.x, from.center().y),
                Pos2::new(to.min.x, to.center().y),
            )
        } else {
            (
                Pos2::new(from.min.x, from.center().y),
                Pos2::new(to.max.x, to.center().y),
            )
        }
    } else if to.center().y >= from.center().y {
        (
            Pos2::new(from.center().x, from.max.y),
            Pos2::new(to.center().x, to.min.y),
        )
    } else {
        (
            Pos2::new(from.center().x, from.min.y),
            Pos2::new(to.center().x, to.max.y),
        )
    }
}

fn draw_polyline(painter: &egui::Painter, pts: &[Pos2], stroke: Stroke, dashed: bool) {
    for pair in pts.windows(2) {
        draw_segment(painter, pair[0], pair[1], stroke, dashed);
    }
}

fn draw_segment(painter: &egui::Painter, a: Pos2, b: Pos2, stroke: Stroke, dashed: bool) {
    if !dashed {
        painter.line_segment([a, b], stroke);
        return;
    }
    let delta = b - a;
    let len = delta.length();
    if len < 0.5 {
        return;
    }
    let dir = delta / len;
    let dash = 6.0;
    let gap = 4.0;
    let mut dist = 0.0;
    while dist < len {
        let end = (dist + dash).min(len);
        painter.line_segment([a + dir * dist, a + dir * end], stroke);
        dist += dash + gap;
    }
}

fn draw_arrowhead(painter: &egui::Painter, from: Pos2, tip: Pos2, color: Color32) {
    let delta = tip - from;
    let len = delta.length();
    if len < 0.5 {
        return;
    }
    let dir = delta / len;
    let perp = Vec2::new(-dir.y, dir.x);
    let size = 7.5;
    let half_w = 4.0;
    let base = tip - dir * size;
    let pts = vec![tip, base + perp * half_w, base - perp * half_w];
    painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
}

fn draw_edge_label(
    painter: &egui::Painter,
    p: &Palette,
    center: Pos2,
    text: &str,
    font: &FontId,
) {
    let sz = painter
        .layout_no_wrap(text.to_owned(), font.clone(), p.text)
        .size();
    let r = Rect::from_center_size(center, sz + Vec2::new(10.0, 4.0));
    painter.rect(
        r,
        CornerRadius::same(4),
        p.panel,
        Stroke::new(1.0, p.border),
        egui::StrokeKind::Inside,
    );
    painter.text(center, Align2::CENTER_CENTER, text, font.clone(), p.text_dim);
}

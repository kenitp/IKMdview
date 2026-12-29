//! Lightweight Pure-Rust parsers for Mermaid and PlantUML diagrams.
//!
//! Covers the most common diagram types (flowcharts, state diagrams, and
//! sequence diagrams) with zero external dependencies. Unsupported syntax
//! returns `None` so the viewer cleanly falls back to a normal code block.

use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Diagram {
    Flowchart(Flowchart),
    Sequence(Sequence),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    TopDown,
    BottomUp,
    LeftRight,
    RightLeft,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeShape {
    Rect,
    Round,
    Diamond,
    Circle,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlowNode {
    pub id: String,
    pub label: String,
    pub shape: NodeShape,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlowEdge {
    pub from: usize,
    pub to: usize,
    pub label: String,
    pub dashed: bool,
    pub arrow: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Flowchart {
    pub direction: Direction,
    pub nodes: Vec<FlowNode>,
    pub edges: Vec<FlowEdge>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Participant {
    pub id: String,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SeqStep {
    Message {
        from: usize,
        to: usize,
        label: String,
        dashed: bool,
    },
    Note {
        target: usize,
        text: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sequence {
    pub participants: Vec<Participant>,
    pub steps: Vec<SeqStep>,
}

pub fn parse(lang: &str, code: &str) -> Option<Diagram> {
    let lang = lang.trim().to_ascii_lowercase();
    match lang.as_str() {
        "mermaid" => parse_mermaid(code),
        "plantuml" | "puml" | "uml" => parse_plantuml(code),
        _ => None,
    }
}

fn parse_mermaid(code: &str) -> Option<Diagram> {
    let first = code
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with("%%"))?;
    let lower = first.to_ascii_lowercase();
    if lower.starts_with("flowchart") || lower.starts_with("graph") {
        parse_mermaid_flowchart(code).map(Diagram::Flowchart)
    } else if lower.starts_with("sequencediagram") {
        parse_mermaid_sequence(code).map(Diagram::Sequence)
    } else if lower.starts_with("statediagram") {
        parse_mermaid_state(code).map(Diagram::Flowchart)
    } else {
        None
    }
}

fn parse_mermaid_flowchart(code: &str) -> Option<Flowchart> {
    let mut direction = Direction::TopDown;
    let mut builder = FlowBuilder::default();
    let mut header_seen = false;

    for raw in code.lines() {
        let line = strip_mermaid_comment(raw).trim();
        if line.is_empty() {
            continue;
        }
        if !header_seen {
            header_seen = true;
            let mut parts = line.split_whitespace();
            let _kw = parts.next();
            if let Some(dir) = parts.next() {
                direction = parse_direction(dir);
            }
            continue;
        }
        let lower = line.to_ascii_lowercase();
        if lower.starts_with("subgraph ")
            || lower == "subgraph"
            || lower == "end"
            || lower.starts_with("classdef ")
            || lower.starts_with("class ")
            || lower.starts_with("style ")
            || lower.starts_with("linkstyle ")
            || lower.starts_with("click ")
            || lower.starts_with("direction ")
        {
            if let Some(dir) = lower.strip_prefix("direction ") {
                direction = parse_direction(dir.trim());
            }
            continue;
        }

        for stmt in line.split(';') {
            let stmt = stmt.trim();
            if !stmt.is_empty() {
                parse_flow_statement(stmt, &mut builder);
            }
        }
    }

    builder.finish(direction)
}

fn parse_mermaid_state(code: &str) -> Option<Flowchart> {
    let mut direction = Direction::TopDown;
    let mut builder = FlowBuilder::default();
    let mut header_seen = false;

    for raw in code.lines() {
        let line = strip_mermaid_comment(raw).trim();
        if line.is_empty() {
            continue;
        }
        if !header_seen {
            header_seen = true;
            continue;
        }
        let lower = line.to_ascii_lowercase();
        if let Some(dir) = lower.strip_prefix("direction ") {
            direction = parse_direction(dir.trim());
            continue;
        }
        if lower.starts_with("note ") || lower == "end note" || lower == "{" || lower == "}" {
            continue;
        }
        if let Some(rest) = line.strip_prefix("state ") {
            parse_state_alias(rest.trim(), &mut builder);
            continue;
        }
        if let Some((lhs, rhs)) = line.split_once("-->") {
            let (target, label) = split_colon_label(rhs);
            let from = ensure_state_node(&mut builder, lhs.trim());
            let to = ensure_state_node(&mut builder, target.trim());
            builder.add_edge(from, to, label, false, true);
        }
    }

    builder.finish(direction)
}

fn parse_mermaid_sequence(code: &str) -> Option<Sequence> {
    let mut builder = SeqBuilder::default();
    let mut header_seen = false;

    for raw in code.lines() {
        let line = strip_mermaid_comment(raw).trim();
        if line.is_empty() {
            continue;
        }
        if !header_seen {
            header_seen = true;
            continue;
        }
        let lower = line.to_ascii_lowercase();
        if lower.starts_with("participant ") || lower.starts_with("actor ") {
            let rest = line.split_once(' ').map_or("", |(_, r)| r).trim();
            parse_participant_decl(rest, &mut builder);
            continue;
        }
        if lower.starts_with("note ") {
            parse_seq_note(line, &mut builder);
            continue;
        }
        if lower.starts_with("activate ")
            || lower.starts_with("deactivate ")
            || lower.starts_with("loop ")
            || lower.starts_with("alt ")
            || lower.starts_with("else")
            || lower.starts_with("opt ")
            || lower.starts_with("par ")
            || lower.starts_with("and ")
            || lower.starts_with("rect ")
            || lower == "end"
            || lower == "autonumber"
            || lower.starts_with("title ")
        {
            continue;
        }
        parse_mermaid_seq_arrow(line, &mut builder);
    }

    builder.finish()
}

fn parse_plantuml(code: &str) -> Option<Diagram> {
    let mut lines = Vec::new();
    for raw in code.lines() {
        let trimmed = raw.trim();
        if trimmed.is_empty()
            || trimmed.starts_with('\'')
            || trimmed.starts_with("/'")
            || trimmed.starts_with("@start")
            || trimmed.starts_with("@end")
            || trimmed.to_ascii_lowercase().starts_with("skinparam")
            || trimmed.to_ascii_lowercase().starts_with("hide ")
            || trimmed.to_ascii_lowercase().starts_with("show ")
            || trimmed.to_ascii_lowercase().starts_with("title ")
            || trimmed.eq_ignore_ascii_case("autonumber")
        {
            continue;
        }
        lines.push(trimmed);
    }
    if lines.is_empty() {
        return None;
    }

    let is_state_or_flow = lines.iter().any(|l| {
        let low = l.to_ascii_lowercase();
        l.contains("[*]")
            || low.starts_with("state ")
            || l.starts_with('[')
            || l.starts_with('(')
            || low.starts_with("component ")
            || low.starts_with("rectangle ")
    });
    let is_sequence = !is_state_or_flow
        && lines.iter().any(|l| {
            let low = l.to_ascii_lowercase();
            low.starts_with("participant ")
                || low.starts_with("actor ")
                || low.starts_with("database ")
                || low.starts_with("boundary ")
                || low.starts_with("control ")
                || low.starts_with("entity ")
                || l.contains("->")
                || l.contains("<-")
        });

    if is_sequence {
        parse_plantuml_sequence(&lines).map(Diagram::Sequence)
    } else {
        parse_plantuml_flow(&lines).map(Diagram::Flowchart)
    }
}

fn parse_plantuml_sequence(lines: &[&str]) -> Option<Sequence> {
    let mut builder = SeqBuilder::default();

    for &line in lines {
        let lower = line.to_ascii_lowercase();
        if [
            "participant ",
            "actor ",
            "database ",
            "boundary ",
            "control ",
            "entity ",
            "collections ",
            "queue ",
        ]
        .iter()
        .any(|kw| lower.starts_with(kw))
        {
            let rest = line.split_once(' ').map_or("", |(_, r)| r).trim();
            parse_plantuml_participant(rest, &mut builder);
            continue;
        }
        if lower.starts_with("note ") {
            parse_seq_note(line, &mut builder);
            continue;
        }
        if lower.starts_with("activate ")
            || lower.starts_with("deactivate ")
            || lower.starts_with("alt ")
            || lower.starts_with("else")
            || lower.starts_with("opt ")
            || lower.starts_with("loop ")
            || lower.starts_with("group ")
            || lower == "end"
            || lower.starts_with("==")
        {
            continue;
        }
        parse_plantuml_seq_arrow(line, &mut builder);
    }

    builder.finish()
}

fn parse_plantuml_flow(lines: &[&str]) -> Option<Flowchart> {
    let mut builder = FlowBuilder::default();
    let mut direction = Direction::TopDown;

    for &line in lines {
        let lower = line.to_ascii_lowercase();
        if lower.contains("left to right direction") {
            direction = Direction::LeftRight;
            continue;
        }
        if lower.contains("top to bottom direction") {
            direction = Direction::TopDown;
            continue;
        }
        if let Some(rest) = line.strip_prefix("state ") {
            parse_state_alias(rest.trim(), &mut builder);
            continue;
        }
        if let Some((lhs, arrow, rhs)) = split_plantuml_flow_edge(line) {
            let (target, label) = split_colon_label(rhs);
            let from = ensure_plantuml_node(&mut builder, lhs.trim());
            let to = ensure_plantuml_node(&mut builder, target.trim());
            let dashed = arrow.contains("..");
            let reverse = arrow.starts_with('<');
            if reverse {
                builder.add_edge(to, from, label, dashed, true);
            } else {
                builder.add_edge(from, to, label, dashed, true);
            }
        }
    }

    builder.finish(direction)
}

#[derive(Default)]
struct FlowBuilder {
    nodes: Vec<FlowNode>,
    index: HashMap<String, usize>,
    edges: Vec<FlowEdge>,
}

impl FlowBuilder {
    fn upsert(&mut self, id: &str, label: Option<String>, shape: Option<NodeShape>) -> usize {
        if let Some(&idx) = self.index.get(id) {
            if let Some(lbl) = label
                && !lbl.is_empty()
            {
                self.nodes[idx].label = lbl;
            }
            if let Some(sh) = shape {
                self.nodes[idx].shape = sh;
            }
            return idx;
        }
        let idx = self.nodes.len();
        self.nodes.push(FlowNode {
            id: id.to_owned(),
            label: label.filter(|s| !s.is_empty()).unwrap_or_else(|| id.to_owned()),
            shape: shape.unwrap_or(NodeShape::Rect),
        });
        self.index.insert(id.to_owned(), idx);
        idx
    }

    fn add_edge(&mut self, from: usize, to: usize, label: String, dashed: bool, arrow: bool) {
        self.edges.push(FlowEdge {
            from,
            to,
            label,
            dashed,
            arrow,
        });
    }

    fn finish(self, direction: Direction) -> Option<Flowchart> {
        if self.nodes.is_empty() {
            return None;
        }
        Some(Flowchart {
            direction,
            nodes: self.nodes,
            edges: self.edges,
        })
    }
}

#[derive(Default)]
struct SeqBuilder {
    participants: Vec<Participant>,
    index: HashMap<String, usize>,
    steps: Vec<SeqStep>,
}

impl SeqBuilder {
    fn ensure(&mut self, id: &str, label: Option<String>) -> usize {
        if let Some(&idx) = self.index.get(id) {
            if let Some(lbl) = label
                && !lbl.is_empty()
            {
                self.participants[idx].label = lbl;
            }
            return idx;
        }
        let idx = self.participants.len();
        self.participants.push(Participant {
            id: id.to_owned(),
            label: label.filter(|s| !s.is_empty()).unwrap_or_else(|| id.to_owned()),
        });
        self.index.insert(id.to_owned(), idx);
        idx
    }

    fn finish(self) -> Option<Sequence> {
        if self.participants.is_empty() || self.steps.is_empty() {
            return None;
        }
        Some(Sequence {
            participants: self.participants,
            steps: self.steps,
        })
    }
}

fn strip_mermaid_comment(line: &str) -> &str {
    match line.find("%%") {
        Some(pos) => &line[..pos],
        None => line,
    }
}

fn parse_direction(token: &str) -> Direction {
    match token.trim_end_matches(';').to_ascii_uppercase().as_str() {
        "LR" => Direction::LeftRight,
        "RL" => Direction::RightLeft,
        "BT" | "BU" => Direction::BottomUp,
        _ => Direction::TopDown,
    }
}

fn parse_flow_statement(stmt: &str, builder: &mut FlowBuilder) {
    let mut rest = stmt.trim();
    let mut prev_node: Option<usize> = None;

    while !rest.is_empty() {
        if let Some((lhs, edge, rhs)) = split_mermaid_edge(rest) {
            let from = if !lhs.trim().is_empty() {
                parse_node_spec(lhs.trim(), builder)
            } else {
                prev_node
            };
            let (next_node_str, tail) = split_next_node_and_tail(rhs.trim());
            let to = parse_node_spec(next_node_str.trim(), builder);
            if let (Some(f), Some(t)) = (from, to) {
                builder.add_edge(f, t, edge.label, edge.dashed, edge.arrow);
            }
            prev_node = to;
            rest = tail.trim();
        } else {
            if prev_node.is_none() {
                let _ = parse_node_spec(rest, builder);
            }
            break;
        }
    }
}

struct EdgeSpec {
    label: String,
    dashed: bool,
    arrow: bool,
}

fn split_mermaid_edge(s: &str) -> Option<(&str, EdgeSpec, &str)> {
    let bytes = s.as_bytes();
    let mut i = 0;
    let mut bracket_depth = 0usize;
    let mut paren_depth = 0usize;
    let mut brace_depth = 0usize;
    let mut in_quotes = false;

    while i < bytes.len() {
        let ch = bytes[i];
        if in_quotes {
            if ch == b'"' {
                in_quotes = false;
            }
            i += 1;
            continue;
        }
        match ch {
            b'"' => in_quotes = true,
            b'[' => bracket_depth += 1,
            b']' => bracket_depth = bracket_depth.saturating_sub(1),
            b'(' => paren_depth += 1,
            b')' => paren_depth = paren_depth.saturating_sub(1),
            b'{' => brace_depth += 1,
            b'}' => brace_depth = brace_depth.saturating_sub(1),
            _ => {}
        }
        if bracket_depth == 0 && paren_depth == 0 && brace_depth == 0 {
            let tail = &s[i..];
            // Inline labeled edge: `-- text -->` or `-. text .->`
            if let Some(after) = tail.strip_prefix("-- ")
                && let Some(end) = after.find(" -->")
            {
                let label = after[..end].trim().trim_matches('"').to_owned();
                let rhs = &after[end + 4..];
                return Some((
                    &s[..i],
                    EdgeSpec {
                        label,
                        dashed: false,
                        arrow: true,
                    },
                    rhs,
                ));
            }
            if let Some(after) = tail.strip_prefix("-. ")
                && let Some(end) = after.find(" .->")
            {
                let label = after[..end].trim().trim_matches('"').to_owned();
                let rhs = &after[end + 4..];
                return Some((
                    &s[..i],
                    EdgeSpec {
                        label,
                        dashed: true,
                        arrow: true,
                    },
                    rhs,
                ));
            }
            for (pat, dashed, arrow) in [
                ("-.->", true, true),
                ("-.-", true, false),
                ("==>", false, true),
                ("-->", false, true),
                ("---", false, false),
            ] {
                if let Some(after) = tail.strip_prefix(pat) {
                    let (label, rhs) = parse_pipe_label(after);
                    return Some((
                        &s[..i],
                        EdgeSpec {
                            label,
                            dashed,
                            arrow,
                        },
                        rhs,
                    ));
                }
            }
        }
        i += 1;
    }
    None
}

fn parse_pipe_label(after: &str) -> (String, &str) {
    let trimmed = after.trim_start();
    if let Some(rest) = trimmed.strip_prefix('|')
        && let Some(end) = rest.find('|')
    {
        let label = rest[..end].trim().trim_matches('"').to_owned();
        return (label, &rest[end + 1..]);
    }
    (String::new(), after)
}

fn split_next_node_and_tail(s: &str) -> (&str, &str) {
    if let Some((lhs, _, _)) = split_mermaid_edge(s) {
        let split_at = lhs.len();
        (&s[..split_at], &s[split_at..])
    } else {
        (s, "")
    }
}

fn parse_node_spec(spec: &str, builder: &mut FlowBuilder) -> Option<usize> {
    let spec = spec.trim();
    if spec.is_empty() {
        return None;
    }
    let delim_pos = spec.find(['[', '(', '{']);
    let Some(pos) = delim_pos else {
        let id = spec.split_whitespace().next()?;
        return Some(builder.upsert(id, None, None));
    };
    let id = spec[..pos].trim();
    if id.is_empty() {
        return None;
    }
    let rest = spec[pos..].trim();
    let (label, shape) = if let Some(inner) = rest.strip_prefix("((").and_then(|r| r.strip_suffix("))")) {
        (inner, NodeShape::Circle)
    } else if let Some(inner) = rest.strip_prefix("([").and_then(|r| r.strip_suffix("])")) {
        (inner, NodeShape::Round)
    } else if let Some(inner) = rest.strip_prefix("[[").and_then(|r| r.strip_suffix("]]")) {
        (inner, NodeShape::Rect)
    } else if let Some(inner) = rest.strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
        (inner, NodeShape::Rect)
    } else if let Some(inner) = rest.strip_prefix('(').and_then(|r| r.strip_suffix(')')) {
        (inner, NodeShape::Round)
    } else if let Some(inner) = rest.strip_prefix('{').and_then(|r| r.strip_suffix('}')) {
        (inner, NodeShape::Diamond)
    } else {
        (rest, NodeShape::Rect)
    };
    let clean = label.trim().trim_matches('"').replace("<br/>", "\n").replace("<br>", "\n");
    Some(builder.upsert(id, Some(clean), Some(shape)))
}

fn parse_state_alias(rest: &str, builder: &mut FlowBuilder) {
    if let Some((left, right)) = rest.split_once(" as ") {
        let label = left.trim().trim_matches('"').to_owned();
        let id = right.trim();
        if !id.is_empty() {
            builder.upsert(id, Some(label), Some(NodeShape::Round));
        }
    }
}

fn ensure_state_node(builder: &mut FlowBuilder, raw: &str) -> usize {
    if raw == "[*]" {
        builder.upsert("[*]", Some("●".to_owned()), Some(NodeShape::Circle))
    } else {
        builder.upsert(raw, None, Some(NodeShape::Round))
    }
}

fn ensure_plantuml_node(builder: &mut FlowBuilder, raw: &str) -> usize {
    let raw = raw.trim();
    if raw == "[*]" {
        return builder.upsert("[*]", Some("●".to_owned()), Some(NodeShape::Circle));
    }
    if let Some(inner) = raw.strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
        return builder.upsert(inner, Some(inner.to_owned()), Some(NodeShape::Rect));
    }
    if let Some(inner) = raw.strip_prefix('(').and_then(|r| r.strip_suffix(')')) {
        return builder.upsert(inner, Some(inner.to_owned()), Some(NodeShape::Round));
    }
    let clean = raw.trim_matches('"');
    builder.upsert(clean, Some(clean.to_owned()), Some(NodeShape::Round))
}

fn split_colon_label(rhs: &str) -> (&str, String) {
    if let Some((target, label)) = rhs.split_once(':') {
        (target.trim(), label.trim().to_owned())
    } else {
        (rhs.trim(), String::new())
    }
}

fn split_plantuml_flow_edge(line: &str) -> Option<(&str, &str, &str)> {
    for pat in ["<--", "<..", "-->", "..>", "<-", "->"] {
        if let Some(pos) = line.find(pat) {
            return Some((&line[..pos], pat, &line[pos + pat.len()..]));
        }
    }
    None
}

fn parse_participant_decl(rest: &str, builder: &mut SeqBuilder) {
    if let Some((id, label)) = rest.split_once(" as ") {
        builder.ensure(id.trim(), Some(label.trim().trim_matches('"').to_owned()));
    } else if !rest.is_empty() {
        let id = rest.trim().trim_matches('"');
        builder.ensure(id, Some(id.to_owned()));
    }
}

fn parse_plantuml_participant(rest: &str, builder: &mut SeqBuilder) {
    if let Some((label, id)) = rest.split_once(" as ") {
        builder.ensure(id.trim(), Some(label.trim().trim_matches('"').to_owned()));
    } else if !rest.is_empty() {
        let id = rest.trim().trim_matches('"');
        builder.ensure(id, Some(id.to_owned()));
    }
}

fn parse_seq_note(line: &str, builder: &mut SeqBuilder) {
    let Some((head, text)) = line.split_once(':') else {
        return;
    };
    let text = text.trim().to_owned();
    let head_lower = head.to_ascii_lowercase();
    let target_str = if let Some(pos) = head_lower.find(" of ") {
        &head[pos + 4..]
    } else if let Some(pos) = head_lower.find(" over ") {
        &head[pos + 6..]
    } else {
        return;
    };
    let target_id = target_str
        .split(',')
        .next()
        .unwrap_or("")
        .trim()
        .trim_matches('"');
    if !target_id.is_empty() {
        let idx = builder.ensure(target_id, None);
        builder.steps.push(SeqStep::Note { target: idx, text });
    }
}

fn parse_mermaid_seq_arrow(line: &str, builder: &mut SeqBuilder) {
    let (head, label) = split_colon_label(line);
    for (pat, dashed) in [
        ("-->>", true),
        ("->>", false),
        ("-->", true),
        ("->", false),
        ("--)", true),
        ("-)", false),
        ("--x", true),
        ("-x", false),
    ] {
        if let Some((lhs, rhs)) = head.split_once(pat) {
            let from_id = lhs.trim().trim_matches('"');
            let to_id = rhs.trim().trim_start_matches(['+', '-']).trim_matches('"');
            if !from_id.is_empty() && !to_id.is_empty() {
                let from = builder.ensure(from_id, None);
                let to = builder.ensure(to_id, None);
                builder.steps.push(SeqStep::Message {
                    from,
                    to,
                    label,
                    dashed,
                });
            }
            return;
        }
    }
}

fn parse_plantuml_seq_arrow(line: &str, builder: &mut SeqBuilder) {
    let (head, label) = split_colon_label(line);
    for (pat, dashed, reverse) in [
        ("-->>", true, false),
        ("->>", false, false),
        ("-->", true, false),
        ("->", false, false),
        ("<<--", true, true),
        ("<<-", false, true),
        ("<--", true, true),
        ("<-", false, true),
    ] {
        if let Some((lhs, rhs)) = head.split_once(pat) {
            let left_id = lhs.trim().trim_matches('"');
            let right_id = rhs.trim().trim_matches('"');
            if !left_id.is_empty() && !right_id.is_empty() {
                let left = builder.ensure(left_id, None);
                let right = builder.ensure(right_id, None);
                let (from, to) = if reverse { (right, left) } else { (left, right) };
                builder.steps.push(SeqStep::Message {
                    from,
                    to,
                    label,
                    dashed,
                });
            }
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_mermaid_flowchart_shapes_and_edges() {
        let src = r#"
flowchart LR
    A[Start] --> B{Check?}
    B -->|Yes| C((Done))
    B -.->|No| A
"#;
        let Diagram::Flowchart(fc) = parse("mermaid", src).unwrap() else {
            panic!("expected flowchart");
        };
        assert_eq!(fc.direction, Direction::LeftRight);
        assert_eq!(fc.nodes.len(), 3);
        assert_eq!(fc.nodes[0].shape, NodeShape::Rect);
        assert_eq!(fc.nodes[1].shape, NodeShape::Diamond);
        assert_eq!(fc.nodes[2].shape, NodeShape::Circle);
        assert_eq!(fc.edges.len(), 3);
        assert_eq!(fc.edges[1].label, "Yes");
        assert!(fc.edges[2].dashed);
    }

    #[test]
    fn parses_mermaid_sequence_diagram() {
        let src = r#"
sequenceDiagram
    participant U as User
    participant S as Server
    U->>S: GET /index
    S-->>U: 200 OK
    Note right of S: Cached
"#;
        let Diagram::Sequence(seq) = parse("mermaid", src).unwrap() else {
            panic!("expected sequence");
        };
        assert_eq!(seq.participants.len(), 2);
        assert_eq!(seq.participants[0].label, "User");
        assert_eq!(seq.steps.len(), 3);
        assert!(matches!(
            seq.steps[1],
            SeqStep::Message {
                from: 1,
                to: 0,
                dashed: true,
                ..
            }
        ));
    }

    #[test]
    fn parses_plantuml_sequence_and_state() {
        let puml_seq = r#"
@startuml
actor "Client" as C
participant "API" as A
C -> A : Request
A --> C : Response
@enduml
"#;
        let Diagram::Sequence(seq) = parse("plantuml", puml_seq).unwrap() else {
            panic!("expected sequence");
        };
        assert_eq!(seq.participants.len(), 2);
        assert_eq!(seq.participants[0].label, "Client");
        assert_eq!(seq.steps.len(), 2);

        let puml_state = r#"
@startuml
[*] --> Idle
Idle --> Running : start
Running --> [*]
@enduml
"#;
        let Diagram::Flowchart(fc) = parse("puml", puml_state).unwrap() else {
            panic!("expected flowchart");
        };
        assert_eq!(fc.nodes.len(), 3);
        assert_eq!(fc.edges.len(), 3);
        assert_eq!(fc.edges[1].label, "start");
    }

    #[test]
    fn unsupported_diagram_returns_none() {
        assert!(parse("rust", "fn main() {}").is_none());
        assert!(parse("mermaid", "gantt\n  title A").is_none());
    }
}

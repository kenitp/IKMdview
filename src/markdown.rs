//! Lightweight GFM Markdown parser built on `pulldown-cmark`.
//!
//! Converts a Markdown string once into an immutable `Document` AST so that
//! immediate-mode UI frames only walk pre-parsed blocks without reparsing.

use std::collections::HashMap;

use pulldown_cmark::{Alignment as CmarkAlign, CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

use crate::diagram::{self, Diagram};

#[derive(Clone, Debug, Default)]
pub struct Document {
    pub blocks: Vec<Block>,
    pub headings: Vec<HeadingEntry>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeadingEntry {
    pub level: u8,
    pub title: String,
    pub anchor: String,
    pub block_index: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    Heading {
        level: u8,
        anchor: String,
        spans: Vec<Span>,
    },
    Paragraph(Vec<Span>),
    Code {
        lang: String,
        code: String,
        diagram: Option<Diagram>,
    },
    Quote(Vec<Block>),
    List {
        start: Option<u64>,
        items: Vec<ListItem>,
    },
    Table {
        alignments: Vec<TableAlign>,
        headers: Vec<Vec<Span>>,
        rows: Vec<Vec<Vec<Span>>>,
    },
    Rule,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableAlign {
    None,
    Left,
    Center,
    Right,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListItem {
    pub checked: Option<bool>,
    pub blocks: Vec<Block>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SpanStyle {
    pub bold: bool,
    pub italic: bool,
    pub strikethrough: bool,
    pub code: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub text: String,
    pub style: SpanStyle,
    pub link: Option<String>,
}

impl Block {
    /// Checks whether this block contains `needle` (ASCII/Unicode case-insensitive).
    pub fn contains_query(&self, needle_lower: &str) -> bool {
        if needle_lower.is_empty() {
            return false;
        }
        match self {
            Block::Heading { spans, .. } | Block::Paragraph(spans) => {
                spans_contain(spans, needle_lower)
            }
            Block::Code { code, lang, .. } => {
                code.to_lowercase().contains(needle_lower)
                    || lang.to_lowercase().contains(needle_lower)
            }
            Block::Quote(blocks) => blocks.iter().any(|b| b.contains_query(needle_lower)),
            Block::List { items, .. } => items
                .iter()
                .any(|item| item.blocks.iter().any(|b| b.contains_query(needle_lower))),
            Block::Table { headers, rows, .. } => {
                headers.iter().any(|c| spans_contain(c, needle_lower))
                    || rows
                        .iter()
                        .any(|r| r.iter().any(|c| spans_contain(c, needle_lower)))
            }
            Block::Rule => false,
        }
    }
}

fn spans_contain(spans: &[Span], needle_lower: &str) -> bool {
    let mut joined = String::new();
    for s in spans {
        joined.push_str(&s.text);
    }
    joined.to_lowercase().contains(needle_lower)
}

impl Document {
    pub fn find_anchor(&self, anchor: &str) -> Option<usize> {
        let target = anchor.trim_start_matches('#').to_lowercase();
        self.headings
            .iter()
            .find(|h| h.anchor == target)
            .map(|h| h.block_index)
    }

    pub fn matching_blocks(&self, query: &str) -> Vec<usize> {
        let needle = query.trim().to_lowercase();
        if needle.is_empty() {
            return Vec::new();
        }
        self.blocks
            .iter()
            .enumerate()
            .filter_map(|(idx, block)| block.contains_query(&needle).then_some(idx))
            .collect()
    }
}

pub fn parse(input: &str) -> Document {
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_HEADING_ATTRIBUTES;

    let mut builder = DocBuilder::default();
    for event in Parser::new_ext(input, options) {
        builder.push(event);
    }
    builder.finish()
}

enum Container {
    Root(Vec<Block>),
    Quote(Vec<Block>),
    List {
        start: Option<u64>,
        items: Vec<ListItem>,
    },
    Item {
        checked: Option<bool>,
        blocks: Vec<Block>,
        inline: Vec<Span>,
    },
    Heading {
        level: u8,
        explicit_id: Option<String>,
        spans: Vec<Span>,
    },
    Paragraph(Vec<Span>),
    Code {
        lang: String,
        code: String,
    },
    Table {
        alignments: Vec<TableAlign>,
        headers: Vec<Vec<Span>>,
        rows: Vec<Vec<Vec<Span>>>,
        in_head: bool,
        current_row: Vec<Vec<Span>>,
        current_cell: Option<Vec<Span>>,
    },
}

struct DocBuilder {
    stack: Vec<Container>,
    style: SpanStyle,
    bold_depth: usize,
    italic_depth: usize,
    strike_depth: usize,
    link_stack: Vec<String>,
    image_alt: Option<(String, String)>,
    headings: Vec<HeadingEntry>,
    slug_counts: HashMap<String, usize>,
}

impl Default for DocBuilder {
    fn default() -> Self {
        Self {
            stack: vec![Container::Root(Vec::new())],
            style: SpanStyle::default(),
            bold_depth: 0,
            italic_depth: 0,
            strike_depth: 0,
            link_stack: Vec::new(),
            image_alt: None,
            headings: Vec::new(),
            slug_counts: HashMap::new(),
        }
    }
}

impl DocBuilder {
    fn push(&mut self, event: Event<'_>) {
        match event {
            Event::Start(tag) => self.start_tag(tag),
            Event::End(tag) => self.end_tag(tag),
            Event::Text(text) => self.push_text(&text),
            Event::Code(code) => self.push_inline_code(&code),
            Event::SoftBreak => self.push_soft_break(),
            Event::HardBreak => self.push_text("\n"),
            Event::Rule => self.emit_block(Block::Rule),
            Event::TaskListMarker(checked) => {
                if let Some(Container::Item {
                    checked: slot, ..
                }) = self.stack.last_mut()
                {
                    *slot = Some(checked);
                }
            }
            Event::Html(html) | Event::InlineHtml(html) => {
                let trimmed = html.trim();
                if !trimmed.is_empty() && !trimmed.starts_with("<!--") {
                    self.push_text(trimmed);
                }
            }
            Event::FootnoteReference(name) => {
                self.push_text(&format!("[^{name}]"));
            }
            Event::InlineMath(math) | Event::DisplayMath(math) => {
                self.push_inline_code(&math);
            }
        }
    }

    fn start_tag(&mut self, tag: Tag<'_>) {
        match tag {
            Tag::Heading { level, id, .. } => {
                self.flush_item_inline();
                self.stack.push(Container::Heading {
                    level: heading_level(level),
                    explicit_id: id.map(|s| s.into_string()),
                    spans: Vec::new(),
                });
            }
            Tag::Paragraph => {
                self.flush_item_inline();
                self.stack.push(Container::Paragraph(Vec::new()));
            }
            Tag::BlockQuote(_) => {
                self.flush_item_inline();
                self.stack.push(Container::Quote(Vec::new()));
            }
            Tag::CodeBlock(kind) => {
                self.flush_item_inline();
                let lang = match kind {
                    CodeBlockKind::Fenced(info) => info
                        .split_whitespace()
                        .next()
                        .unwrap_or("")
                        .to_owned(),
                    CodeBlockKind::Indented => String::new(),
                };
                self.stack.push(Container::Code {
                    lang,
                    code: String::new(),
                });
            }
            Tag::List(start) => {
                self.flush_item_inline();
                self.stack.push(Container::List {
                    start,
                    items: Vec::new(),
                });
            }
            Tag::Item => {
                self.stack.push(Container::Item {
                    checked: None,
                    blocks: Vec::new(),
                    inline: Vec::new(),
                });
            }
            Tag::Table(aligns) => {
                self.flush_item_inline();
                self.stack.push(Container::Table {
                    alignments: aligns.into_iter().map(map_align).collect(),
                    headers: Vec::new(),
                    rows: Vec::new(),
                    in_head: false,
                    current_row: Vec::new(),
                    current_cell: None,
                });
            }
            Tag::TableHead => {
                if let Some(Container::Table {
                    in_head,
                    current_row,
                    ..
                }) = self.stack.last_mut()
                {
                    *in_head = true;
                    current_row.clear();
                }
            }
            Tag::TableRow => {
                if let Some(Container::Table { current_row, .. }) = self.stack.last_mut() {
                    current_row.clear();
                }
            }
            Tag::TableCell => {
                if let Some(Container::Table { current_cell, .. }) = self.stack.last_mut() {
                    *current_cell = Some(Vec::new());
                }
            }
            Tag::Strong => {
                self.bold_depth += 1;
                self.style.bold = true;
            }
            Tag::Emphasis => {
                self.italic_depth += 1;
                self.style.italic = true;
            }
            Tag::Strikethrough => {
                self.strike_depth += 1;
                self.style.strikethrough = true;
            }
            Tag::Link { dest_url, .. } => {
                self.link_stack.push(dest_url.into_string());
            }
            Tag::Image { dest_url, .. } => {
                self.image_alt = Some((String::new(), dest_url.into_string()));
            }
            Tag::FootnoteDefinition(_)
            | Tag::HtmlBlock
            | Tag::MetadataBlock(_)
            | Tag::DefinitionList
            | Tag::DefinitionListTitle
            | Tag::DefinitionListDefinition
            | Tag::Superscript
            | Tag::Subscript => {}
        }
    }

    fn end_tag(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Heading(_) => {
                if let Some(Container::Heading {
                    level,
                    explicit_id,
                    spans,
                }) = self.stack.pop()
                {
                    let title = plain_text(&spans);
                    let base = explicit_id
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| slugify(&title));
                    let anchor = self.unique_slug(&base);
                    let is_top_level = matches!(self.stack.last(), Some(Container::Root(_)));
                    let block_index = if let Some(Container::Root(blocks)) = self.stack.last() {
                        blocks.len()
                    } else {
                        0
                    };
                    if is_top_level {
                        self.headings.push(HeadingEntry {
                            level,
                            title,
                            anchor: anchor.clone(),
                            block_index,
                        });
                    }
                    self.emit_block(Block::Heading {
                        level,
                        anchor,
                        spans,
                    });
                }
            }
            TagEnd::Paragraph => {
                if let Some(Container::Paragraph(spans)) = self.stack.pop()
                    && !spans.is_empty()
                {
                    self.emit_block(Block::Paragraph(spans));
                }
            }
            TagEnd::BlockQuote(_) => {
                if let Some(Container::Quote(blocks)) = self.stack.pop() {
                    self.emit_block(Block::Quote(blocks));
                }
            }
            TagEnd::CodeBlock => {
                if let Some(Container::Code { lang, mut code }) = self.stack.pop() {
                    if code.ends_with('\n') {
                        code.pop();
                    }
                    let diagram = diagram::parse(&lang, &code);
                    self.emit_block(Block::Code {
                        lang,
                        code,
                        diagram,
                    });
                }
            }
            TagEnd::List(_) => {
                if let Some(Container::List { start, items }) = self.stack.pop() {
                    self.emit_block(Block::List { start, items });
                }
            }
            TagEnd::Item => {
                if let Some(Container::Item {
                    checked,
                    mut blocks,
                    inline,
                }) = self.stack.pop()
                {
                    if !inline.is_empty() {
                        blocks.push(Block::Paragraph(inline));
                    }
                    if let Some(Container::List { items, .. }) = self.stack.last_mut() {
                        items.push(ListItem { checked, blocks });
                    }
                }
            }
            TagEnd::TableCell => {
                if let Some(Container::Table {
                    current_row,
                    current_cell,
                    ..
                }) = self.stack.last_mut()
                    && let Some(cell) = current_cell.take()
                {
                    current_row.push(cell);
                }
            }
            TagEnd::TableHead => {
                if let Some(Container::Table {
                    headers,
                    in_head,
                    current_row,
                    ..
                }) = self.stack.last_mut()
                {
                    *headers = std::mem::take(current_row);
                    *in_head = false;
                }
            }
            TagEnd::TableRow => {
                if let Some(Container::Table {
                    headers,
                    rows,
                    in_head,
                    current_row,
                    ..
                }) = self.stack.last_mut()
                {
                    let row = std::mem::take(current_row);
                    if !row.is_empty() {
                        if *in_head {
                            *headers = row;
                        } else {
                            rows.push(row);
                        }
                    }
                }
            }
            TagEnd::Table => {
                if let Some(Container::Table {
                    alignments,
                    headers,
                    rows,
                    ..
                }) = self.stack.pop()
                {
                    self.emit_block(Block::Table {
                        alignments,
                        headers,
                        rows,
                    });
                }
            }
            TagEnd::Strong => {
                self.bold_depth = self.bold_depth.saturating_sub(1);
                self.style.bold = self.bold_depth > 0;
            }
            TagEnd::Emphasis => {
                self.italic_depth = self.italic_depth.saturating_sub(1);
                self.style.italic = self.italic_depth > 0;
            }
            TagEnd::Strikethrough => {
                self.strike_depth = self.strike_depth.saturating_sub(1);
                self.style.strikethrough = self.strike_depth > 0;
            }
            TagEnd::Link => {
                self.link_stack.pop();
            }
            TagEnd::Image => {
                if let Some((alt, url)) = self.image_alt.take() {
                    let label = if alt.is_empty() {
                        format!("[image: {url}]")
                    } else {
                        format!("[image: {alt}]")
                    };
                    self.push_span(Span {
                        text: label,
                        style: SpanStyle {
                            italic: true,
                            ..self.style
                        },
                        link: Some(url),
                    });
                }
            }
            TagEnd::FootnoteDefinition
            | TagEnd::HtmlBlock
            | TagEnd::MetadataBlock(_)
            | TagEnd::DefinitionList
            | TagEnd::DefinitionListTitle
            | TagEnd::DefinitionListDefinition
            | TagEnd::Superscript
            | TagEnd::Subscript => {}
        }
    }

    fn push_text(&mut self, text: &str) {
        if let Some((alt, _)) = &mut self.image_alt {
            alt.push_str(text);
            return;
        }
        if let Some(Container::Code { code, .. }) = self.stack.last_mut() {
            code.push_str(text);
            return;
        }
        let span = Span {
            text: text.to_owned(),
            style: self.style,
            link: self.link_stack.last().cloned(),
        };
        self.push_span(span);
    }

    fn push_inline_code(&mut self, text: &str) {
        if let Some((alt, _)) = &mut self.image_alt {
            alt.push_str(text);
            return;
        }
        let span = Span {
            text: text.to_owned(),
            style: SpanStyle {
                code: true,
                ..self.style
            },
            link: self.link_stack.last().cloned(),
        };
        self.push_span(span);
    }

    fn push_soft_break(&mut self) {
        if let Some(Container::Code { code, .. }) = self.stack.last_mut() {
            code.push('\n');
            return;
        }
        self.push_text(" ");
    }

    fn push_span(&mut self, span: Span) {
        if span.text.is_empty() {
            return;
        }
        if let Some(target) = self.current_spans_mut() {
            if let Some(last) = target.last_mut()
                && last.style == span.style
                && last.link == span.link
                && !last.style.code
            {
                last.text.push_str(&span.text);
                return;
            }
            target.push(span);
        }
    }

    fn current_spans_mut(&mut self) -> Option<&mut Vec<Span>> {
        match self.stack.last_mut()? {
            Container::Heading { spans, .. } | Container::Paragraph(spans) => Some(spans),
            Container::Item { inline, .. } => Some(inline),
            Container::Table { current_cell, .. } => current_cell.as_mut(),
            _ => None,
        }
    }

    fn flush_item_inline(&mut self) {
        if let Some(Container::Item { blocks, inline, .. }) = self.stack.last_mut()
            && !inline.is_empty()
        {
            blocks.push(Block::Paragraph(std::mem::take(inline)));
        }
    }

    fn emit_block(&mut self, block: Block) {
        match self.stack.last_mut() {
            Some(Container::Root(blocks))
            | Some(Container::Quote(blocks))
            | Some(Container::Item { blocks, .. }) => blocks.push(block),
            _ => {}
        }
    }

    fn unique_slug(&mut self, base: &str) -> String {
        let base = if base.is_empty() { "section" } else { base };
        let count = self.slug_counts.entry(base.to_owned()).or_insert(0);
        let slug = if *count == 0 {
            base.to_owned()
        } else {
            format!("{base}-{}", *count)
        };
        *count += 1;
        slug
    }

    fn finish(mut self) -> Document {
        let blocks = match self.stack.pop() {
            Some(Container::Root(blocks)) => blocks,
            _ => Vec::new(),
        };
        Document {
            blocks,
            headings: self.headings,
        }
    }
}

fn heading_level(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

fn map_align(align: CmarkAlign) -> TableAlign {
    match align {
        CmarkAlign::None => TableAlign::None,
        CmarkAlign::Left => TableAlign::Left,
        CmarkAlign::Center => TableAlign::Center,
        CmarkAlign::Right => TableAlign::Right,
    }
}

fn plain_text(spans: &[Span]) -> String {
    let mut out = String::new();
    for s in spans {
        out.push_str(&s.text);
    }
    out
}

pub fn slugify(text: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in text.trim().chars() {
        if ch.is_alphanumeric() {
            for lower in ch.to_lowercase() {
                out.push(lower);
            }
            prev_dash = false;
        } else if (ch.is_whitespace() || ch == '-' || ch == '_') && !out.is_empty() && !prev_dash {
            out.push('-');
            prev_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_headings_and_unique_anchors() {
        let doc = parse("# Intro\n\n## Setup\n\n## Setup\n\n### 日本語 見出し\n");
        assert_eq!(doc.headings.len(), 4);
        assert_eq!(doc.headings[0].anchor, "intro");
        assert_eq!(doc.headings[1].anchor, "setup");
        assert_eq!(doc.headings[2].anchor, "setup-1");
        assert_eq!(doc.headings[3].anchor, "日本語-見出し");
        assert_eq!(doc.find_anchor("#setup-1"), Some(2));
    }

    #[test]
    fn parses_gfm_table_and_tasklist() {
        let md = "| A | B |\n| :--- | ---: |\n| 1 | `x` |\n\n- [x] done\n- [ ] todo\n";
        let doc = parse(md);
        assert_eq!(doc.blocks.len(), 2);
        match &doc.blocks[0] {
            Block::Table {
                alignments,
                headers,
                rows,
            } => {
                assert_eq!(alignments, &[TableAlign::Left, TableAlign::Right]);
                assert_eq!(headers.len(), 2);
                assert_eq!(rows.len(), 1);
            }
            other => panic!("expected table, got {other:?}"),
        }
        match &doc.blocks[1] {
            Block::List { start, items } => {
                assert!(start.is_none());
                assert_eq!(items.len(), 2);
                assert_eq!(items[0].checked, Some(true));
                assert_eq!(items[1].checked, Some(false));
            }
            other => panic!("expected list, got {other:?}"),
        }
    }

    #[test]
    fn search_matches_case_insensitively() {
        let doc = parse("# Hello\n\nSome Rust code.\n\n```rs\nfn main() {}\n```\n");
        assert_eq!(doc.matching_blocks("rust"), vec![1]);
        assert_eq!(doc.matching_blocks("MAIN"), vec![2]);
        assert!(doc.matching_blocks("").is_empty());
    }
}

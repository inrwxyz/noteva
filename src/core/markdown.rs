//! Pure Markdown document model: YAML frontmatter properties, structured blocks
//! (headings, callouts, tables, code blocks, flow diagrams, lists, quotes, images),
//! and inline rich formatting spans with exact UTF-16 ranges.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PropValue {
    Text(String),
    Number(String),
    Bool(bool),
    Date(String),
    List(Vec<String>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropertyEntry {
    pub key: String,
    pub value: PropValue,
    pub is_tags: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CalloutKind {
    Note,
    Tip,
    Important,
    Warning,
    Caution,
    Custom(String),
}

impl CalloutKind {
    pub fn from_tag(tag: &str) -> Self {
        match tag.trim().to_ascii_uppercase().as_str() {
            "NOTE" | "INFO" | "ABSTRACT" | "SUMMARY" => Self::Note,
            "TIP" | "HINT" | "SUCCESS" | "CHECK" => Self::Tip,
            "IMPORTANT" | "TODO" | "QUESTION" => Self::Important,
            "WARNING" | "CAUTION" => Self::Warning,
            "DANGER" | "ERROR" | "BUG" | "FAILURE" => Self::Caution,
            other => Self::Custom(other.to_string()),
        }
    }

    pub fn default_title(&self) -> String {
        match self {
            Self::Note => "Note".to_string(),
            Self::Tip => "Tip".to_string(),
            Self::Important => "Important".to_string(),
            Self::Warning => "Warning".to_string(),
            Self::Caution => "Caution".to_string(),
            Self::Custom(s) => {
                let mut chars = s.chars();
                match chars.next() {
                    Some(c) => format!("{}{}", c.to_ascii_uppercase(), chars.as_str().to_ascii_lowercase()),
                    None => "Note".to_string(),
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColAlign {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagramDir {
    TopDown,
    LeftRight,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagramNode {
    pub id: String,
    pub label: String,
    pub group: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagramEdge {
    pub from: String,
    pub to: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    Properties(Vec<PropertyEntry>),
    Heading {
        level: u8,
        text: String,
        line_idx: usize,
    },
    Callout {
        kind: CalloutKind,
        title: String,
        lines: Vec<String>,
        line_idx: usize,
    },
    Table {
        headers: Vec<String>,
        rows: Vec<Vec<String>>,
        alignments: Vec<ColAlign>,
        line_idx: usize,
    },
    CodeBlock {
        lang: String,
        lines: Vec<String>,
        line_idx: usize,
    },
    Diagram {
        direction: DiagramDir,
        nodes: Vec<DiagramNode>,
        edges: Vec<DiagramEdge>,
        raw_lines: Vec<String>,
        line_idx: usize,
    },
    TaskItem {
        checked: bool,
        indent: usize,
        text: String,
        line_idx: usize,
    },
    BulletItem {
        indent: usize,
        text: String,
        line_idx: usize,
    },
    NumberedItem {
        indent: usize,
        num: String,
        text: String,
        line_idx: usize,
    },
    Quote {
        lines: Vec<String>,
        line_idx: usize,
    },
    ImageEmbed {
        name: String,
        line_idx: usize,
    },
    Divider {
        line_idx: usize,
    },
    Paragraph {
        lines: Vec<String>,
        line_idx: usize,
    },
    Blank,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpanStyle {
    Bold,
    Italic,
    Strike,
    Highlight,
    Code,
    Link { target: String },
    Tag { name: String },
    Color(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StyledSpan {
    pub start_u16: u32,
    pub len_u16: u32,
    pub style: SpanStyle,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RichLine {
    pub plain: String,
    pub spans: Vec<StyledSpan>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeTokenKind {
    Plain,
    Keyword,
    StringLit,
    Comment,
    Number,
    TypeName,
}

/// Parses optional leading YAML frontmatter, returning `(properties, body_slice, body_line_offset)`.
pub fn parse_frontmatter(text: &str) -> (Vec<PropertyEntry>, &str, usize) {
    let trimmed = text.strip_prefix('\u{feff}').unwrap_or(text);
    let after_open = if let Some(r) = trimmed.strip_prefix("---\r\n") {
        r
    } else if let Some(r) = trimmed.strip_prefix("---\n") {
        r
    } else {
        return (Vec::new(), text, 0);
    };

    let mut close_pos = None;
    let mut after_close_offset = 0usize;
    let mut offset = 0usize;
    for seg in after_open.split_inclusive('\n') {
        let stripped = seg.trim_end_matches(['\r', '\n']);
        if stripped == "---" {
            close_pos = Some(offset);
            after_close_offset = offset + seg.len();
            break;
        }
        offset += seg.len();
    }
    // Also accept closing `---` on the final line without trailing newline.
    if close_pos.is_none() && after_open[offset..].trim() == "---" {
        close_pos = Some(offset);
        after_close_offset = after_open.len();
    }

    let Some(end_yaml) = close_pos else {
        return (Vec::new(), text, 0);
    };
    let yaml_block = &after_open[..end_yaml];
    let body = &after_open[after_close_offset..];
    let prefix_bytes = trimmed.len() - body.len();
    let line_offset = trimmed[..prefix_bytes].matches('\n').count();
    let props = parse_yaml_properties(yaml_block);
    (props, body, line_offset)
}

fn is_iso_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b[..4].iter().all(|c| c.is_ascii_digit())
        && b[5..7].iter().all(|c| c.is_ascii_digit())
        && b[8..10].iter().all(|c| c.is_ascii_digit())
}

fn unquote_yaml(raw: &str) -> String {
    let s = raw.trim();
    if s.len() >= 2 && ((s.starts_with('"') && s.ends_with('"')) || (s.starts_with('\'') && s.ends_with('\''))) {
        s[1..s.len() - 1].to_string()
    } else {
        s.to_string()
    }
}

fn parse_yaml_properties(yaml: &str) -> Vec<PropertyEntry> {
    let mut props: Vec<PropertyEntry> = Vec::new();
    let mut current_list_idx: Option<usize> = None;

    for raw in yaml.lines() {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some(item) = trimmed.strip_prefix("- ") {
            if let Some(idx) = current_list_idx {
                if let PropValue::List(ref mut list) = props[idx].value {
                    let v = unquote_yaml(item);
                    if !v.is_empty() {
                        list.push(v);
                    }
                    continue;
                }
            }
        }
        current_list_idx = None;
        let Some(colon) = trimmed.find(':') else {
            continue;
        };
        let key = trimmed[..colon].trim().to_string();
        if key.is_empty() {
            continue;
        }
        let val_raw = trimmed[colon + 1..].trim();
        let is_tags = key.eq_ignore_ascii_case("tags") || key.eq_ignore_ascii_case("tag");

        let value = if val_raw.is_empty() {
            current_list_idx = Some(props.len());
            PropValue::List(Vec::new())
        } else if val_raw.starts_with('[') && val_raw.ends_with(']') {
            let items: Vec<String> = val_raw[1..val_raw.len() - 1]
                .split(',')
                .map(unquote_yaml)
                .filter(|s| !s.is_empty())
                .collect();
            PropValue::List(items)
        } else if is_tags {
            let items: Vec<String> = val_raw
                .split([',', ' '])
                .map(|s| s.trim().trim_start_matches('#'))
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect();
            PropValue::List(items)
        } else {
            let uq = unquote_yaml(val_raw);
            if uq.eq_ignore_ascii_case("true") {
                PropValue::Bool(true)
            } else if uq.eq_ignore_ascii_case("false") {
                PropValue::Bool(false)
            } else if is_iso_date(&uq) {
                PropValue::Date(uq)
            } else if !uq.is_empty() && uq.parse::<f64>().is_ok() {
                PropValue::Number(uq)
            } else {
                PropValue::Text(uq)
            }
        };
        props.push(PropertyEntry { key, value, is_tags });
    }
    props
}

fn is_table_separator(line: &str) -> Option<Vec<ColAlign>> {
    let trimmed = line.trim();
    if !trimmed.contains('|') && !trimmed.contains('-') {
        return None;
    }
    let cells = split_table_row(trimmed);
    if cells.is_empty() {
        return None;
    }
    let mut aligns = Vec::with_capacity(cells.len());
    for cell in cells {
        let c = cell.trim();
        let left = c.starts_with(':');
        let right = c.ends_with(':');
        let core = c.trim_matches(':');
        if core.len() < 3 || !core.bytes().all(|b| b == b'-') {
            return None;
        }
        aligns.push(match (left, right) {
            (true, true) => ColAlign::Center,
            (false, true) => ColAlign::Right,
            _ => ColAlign::Left,
        });
    }
    Some(aligns)
}

fn split_table_row(line: &str) -> Vec<String> {
    let s = line.trim();
    let s = s.strip_prefix('|').unwrap_or(s);
    let s = s.strip_suffix('|').unwrap_or(s);
    s.split('|').map(|c| c.trim().to_string()).collect()
}

fn parse_flow_diagram(raw_lines: &[String]) -> Option<(DiagramDir, Vec<DiagramNode>, Vec<DiagramEdge>)> {
    let first = raw_lines.first()?.trim().to_ascii_lowercase();
    if !first.starts_with("graph ") && !first.starts_with("flowchart ") && first != "graph" && first != "flowchart" {
        return None;
    }
    let direction = if first.ends_with(" lr") || first.ends_with(" rl") {
        DiagramDir::LeftRight
    } else {
        DiagramDir::TopDown
    };

    let mut nodes: Vec<DiagramNode> = Vec::new();
    let mut edges: Vec<DiagramEdge> = Vec::new();
    let mut current_group: Option<String> = None;

    fn upsert_node(nodes: &mut Vec<DiagramNode>, raw: &str, group: &Option<String>) -> Option<String> {
        let s = raw.trim();
        if s.is_empty() {
            return None;
        }
        let (id, label) = if let Some(bi) = s.find('[') {
            let id = s[..bi].trim().to_string();
            let rest = &s[bi + 1..];
            let lbl = rest.strip_suffix(']').unwrap_or(rest).trim().trim_matches('"').to_string();
            (id, lbl)
        } else if let Some(pi) = s.find('(') {
            let id = s[..pi].trim().to_string();
            let rest = &s[pi + 1..];
            let lbl = rest.strip_suffix(')').unwrap_or(rest).trim_matches(['(', ')', '"']).to_string();
            (id, lbl)
        } else {
            (s.to_string(), s.to_string())
        };
        if id.is_empty() {
            return None;
        }
        if let Some(existing) = nodes.iter_mut().find(|n| n.id == id) {
            if existing.label == existing.id && label != id {
                existing.label = label;
            }
            if existing.group.is_none() {
                existing.group = group.clone();
            }
        } else {
            nodes.push(DiagramNode {
                id: id.clone(),
                label: if label.is_empty() { id.clone() } else { label },
                group: group.clone(),
            });
        }
        Some(id)
    }

    for line in &raw_lines[1..] {
        let tr = line.trim();
        if tr.is_empty() || tr.starts_with("%%") {
            continue;
        }
        if let Some(rest) = tr.strip_prefix("subgraph ").or_else(|| tr.strip_prefix("SUBGRAPH ")) {
            let name = rest.trim();
            let gname = if let Some(bi) = name.find('[') {
                name[bi + 1..].trim_end_matches(']').trim_matches('"').to_string()
            } else {
                name.trim_matches('"').to_string()
            };
            current_group = Some(gname);
            continue;
        }
        if tr.eq_ignore_ascii_case("end") {
            current_group = None;
            continue;
        }
        if let Some(arrow_pos) = tr.find("-->").or_else(|| tr.find("->")) {
            let arrow_len = if tr[arrow_pos..].starts_with("-->") { 3 } else { 2 };
            let lhs = tr[..arrow_pos].trim();
            let mut rhs = tr[arrow_pos + arrow_len..].trim();
            let mut edge_lbl = String::new();
            if let Some(after_p) = rhs.strip_prefix('|') {
                if let Some(ep) = after_p.find('|') {
                    edge_lbl = after_p[..ep].trim().to_string();
                    rhs = after_p[ep + 1..].trim();
                }
            }
            if let (Some(fid), Some(tid)) = (
                upsert_node(&mut nodes, lhs, &current_group),
                upsert_node(&mut nodes, rhs, &current_group),
            ) {
                edges.push(DiagramEdge { from: fid, to: tid, label: edge_lbl });
            }
        }
    }

    if nodes.is_empty() {
        None
    } else {
        Some((direction, nodes, edges))
    }
}

/// Parses a full Markdown document into structured blocks for rendering and tests.
pub fn parse_document(text: &str) -> Vec<Block> {
    let mut blocks = Vec::new();
    let (props, body, line_offset) = parse_frontmatter(text);
    if !props.is_empty() {
        blocks.push(Block::Properties(props));
    }

    let lines: Vec<&str> = body.split('\n').map(|l| l.trim_end_matches('\r')).collect();
    let mut i = 0usize;

    while i < lines.len() {
        let raw = lines[i];
        let trimmed = raw.trim();
        let line_idx = line_offset + i;

        if trimmed.is_empty() || trimmed.starts_with("<!--") {
            blocks.push(Block::Blank);
            i += 1;
            continue;
        }

        // Fenced code or diagram block
        if let Some(fence_rest) = trimmed.strip_prefix("```") {
            let lang = fence_rest.trim().to_ascii_lowercase();
            let mut code_lines = Vec::new();
            i += 1;
            while i < lines.len() && !lines[i].trim().starts_with("```") {
                code_lines.push(lines[i].to_string());
                i += 1;
            }
            if i < lines.len() {
                i += 1;
            }
            if lang == "mermaid" || lang == "flow" || lang == "diagram" {
                if let Some((direction, nodes, edges)) = parse_flow_diagram(&code_lines) {
                    blocks.push(Block::Diagram {
                        direction,
                        nodes,
                        edges,
                        raw_lines: code_lines,
                        line_idx,
                    });
                    continue;
                }
            }
            blocks.push(Block::CodeBlock {
                lang,
                lines: code_lines,
                line_idx,
            });
            continue;
        }

        // Callout block: `> [!TYPE] optional title`
        if let Some(after_q) = trimmed.strip_prefix("> [!") {
            if let Some(end_b) = after_q.find(']') {
                let kind = CalloutKind::from_tag(&after_q[..end_b]);
                let custom = after_q[end_b + 1..].trim();
                let title = if custom.is_empty() {
                    kind.default_title()
                } else {
                    custom.to_string()
                };
                let mut body_lines = Vec::new();
                i += 1;
                while i < lines.len() {
                    let ql = lines[i].trim();
                    if let Some(rest) = ql.strip_prefix("> ") {
                        body_lines.push(rest.to_string());
                        i += 1;
                    } else if ql == ">" {
                        body_lines.push(String::new());
                        i += 1;
                    } else {
                        break;
                    }
                }
                blocks.push(Block::Callout {
                    kind,
                    title,
                    lines: body_lines,
                    line_idx,
                });
                continue;
            }
        }

        // Table block (header + separator row)
        if trimmed.contains('|') && i + 1 < lines.len() {
            if let Some(aligns) = is_table_separator(lines[i + 1]) {
                let headers = split_table_row(trimmed);
                let col_count = headers.len().max(aligns.len());
                let mut rows = Vec::new();
                i += 2;
                while i < lines.len() && lines[i].trim().contains('|') && !lines[i].trim().is_empty() {
                    let mut cells = split_table_row(lines[i]);
                    cells.resize(col_count, String::new());
                    rows.push(cells);
                    i += 1;
                }
                let mut hdr_norm = headers;
                hdr_norm.resize(col_count, String::new());
                let mut al_norm = aligns;
                al_norm.resize(col_count, ColAlign::Left);
                blocks.push(Block::Table {
                    headers: hdr_norm,
                    rows,
                    alignments: al_norm,
                    line_idx,
                });
                continue;
            }
        }

        // Horizontal divider
        if trimmed == "---" || trimmed == "***" || trimmed == "___" {
            blocks.push(Block::Divider { line_idx });
            i += 1;
            continue;
        }

        // Headings H1–H4
        if let Some(h) = trimmed.strip_prefix("#### ") {
            blocks.push(Block::Heading { level: 4, text: h.trim().to_string(), line_idx });
            i += 1;
            continue;
        }
        if let Some(h) = trimmed.strip_prefix("### ") {
            blocks.push(Block::Heading { level: 3, text: h.trim().to_string(), line_idx });
            i += 1;
            continue;
        }
        if let Some(h) = trimmed.strip_prefix("## ") {
            blocks.push(Block::Heading { level: 2, text: h.trim().to_string(), line_idx });
            i += 1;
            continue;
        }
        if let Some(h) = trimmed.strip_prefix("# ") {
            blocks.push(Block::Heading { level: 1, text: h.trim().to_string(), line_idx });
            i += 1;
            continue;
        }

        // Standalone image embed
        if let Some(rest) = trimmed.strip_prefix("![[") {
            if let Some(end_b) = rest.find("]]") {
                let raw_name = rest[..end_b].trim();
                let name = raw_name.split('|').next().unwrap_or(raw_name).trim().to_string();
                blocks.push(Block::ImageEmbed { name, line_idx });
                i += 1;
                continue;
            }
        }

        // Quote block
        if trimmed.starts_with("> ") || trimmed == ">" {
            let mut q_lines = Vec::new();
            while i < lines.len() {
                let ql = lines[i].trim();
                if let Some(rest) = ql.strip_prefix("> ") {
                    q_lines.push(rest.to_string());
                    i += 1;
                } else if ql == ">" {
                    q_lines.push(String::new());
                    i += 1;
                } else {
                    break;
                }
            }
            blocks.push(Block::Quote { lines: q_lines, line_idx });
            continue;
        }

        // List & task items
        let indent = raw.len() - raw.trim_start().len();
        let rest = raw.trim_start();
        if let Some(item) = rest.strip_prefix("- [x] ").or_else(|| rest.strip_prefix("- [X] ")) {
            blocks.push(Block::TaskItem { checked: true, indent, text: item.to_string(), line_idx });
            i += 1;
            continue;
        }
        if let Some(item) = rest.strip_prefix("- [ ] ") {
            blocks.push(Block::TaskItem { checked: false, indent, text: item.to_string(), line_idx });
            i += 1;
            continue;
        }
        if let Some(item) = rest.strip_prefix("- ").or_else(|| rest.strip_prefix("* ")) {
            blocks.push(Block::BulletItem { indent, text: item.to_string(), line_idx });
            i += 1;
            continue;
        }
        if let Some(dot_pos) = rest.find(". ") {
            let digits = &rest[..dot_pos];
            if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
                blocks.push(Block::NumberedItem {
                    indent,
                    num: digits.to_string(),
                    text: rest[dot_pos + 2..].to_string(),
                    line_idx,
                });
                i += 1;
                continue;
            }
        }

        // Paragraph lines (coalesce consecutive plain lines)
        let mut p_lines = vec![raw.to_string()];
        i += 1;
        while i < lines.len() {
            let nt = lines[i].trim();
            if nt.is_empty()
                || nt.starts_with('#')
                || nt.starts_with("```")
                || nt.starts_with("> ")
                || nt.starts_with("![[")
                || nt.starts_with("- ")
                || nt.starts_with("* ")
                || nt == "---"
                || nt.starts_with("<!--")
                || (nt.contains('|') && i + 1 < lines.len() && is_table_separator(lines[i + 1]).is_some())
            {
                break;
            }
            p_lines.push(lines[i].to_string());
            i += 1;
        }
        blocks.push(Block::Paragraph { lines: p_lines, line_idx });
    }

    blocks
}

fn is_tag_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' || ch == '/'
}

/// Parses inline Markdown into plain display text and exact UTF-16 styled spans.
pub fn parse_inline_rich(src: &str) -> RichLine {
    let mut plain = String::with_capacity(src.len());
    let mut spans = Vec::new();
    let mut pos16 = 0u32;
    let mut i = 0usize;

    while i < src.len() {
        let rest = &src[i..];

        // Inline color span: `{color:blue}text{/color}` (balanced depth handles repeated/nested wraps).
        if let Some(after_open) = rest.strip_prefix("{color:") {
            if let Some(brace) = after_open.find('}') {
                let cname = after_open[..brace].trim();
                let body_start = &after_open[brace + 1..];
                let mut depth = 1usize;
                let mut scan = 0usize;
                let mut close_pos = None;
                while scan < body_start.len() {
                    if body_start[scan..].starts_with("{color:") {
                        if let Some(nb) = body_start[scan + 7..].find('}') {
                            depth += 1;
                            scan += 7 + nb + 1;
                            continue;
                        }
                    } else if body_start[scan..].starts_with("{/color}") {
                        depth -= 1;
                        if depth == 0 {
                            close_pos = Some(scan);
                            break;
                        }
                        scan += 8;
                        continue;
                    }
                    let ch_len = body_start[scan..].chars().next().map(char::len_utf8).unwrap_or(1);
                    scan += ch_len;
                }
                if let Some(close) = close_pos {
                    let inner = &body_start[..close];
                    let sub = parse_inline_rich(inner);
                    let sub_len16 = sub.plain.encode_utf16().count() as u32;
                    if sub_len16 > 0 {
                        spans.push(StyledSpan {
                            start_u16: pos16,
                            len_u16: sub_len16,
                            style: SpanStyle::Color(cname.to_string()),
                        });
                    }
                    for mut s in sub.spans {
                        s.start_u16 += pos16;
                        spans.push(s);
                    }
                    plain.push_str(&sub.plain);
                    pos16 += sub_len16;
                    i += 7 + brace + 1 + close + 8;
                    continue;
                }
            }
        }

        // Inline code: `` `code` ``
        if let Some(after) = rest.strip_prefix('`') {
            if let Some(end) = after.find('`') {
                if end > 0 && !after[..end].contains('\n') {
                    let inner = &after[..end];
                    let len16 = inner.encode_utf16().count() as u32;
                    spans.push(StyledSpan {
                        start_u16: pos16,
                        len_u16: len16,
                        style: SpanStyle::Code,
                    });
                    plain.push_str(inner);
                    pos16 += len16;
                    i += 1 + end + 1;
                    continue;
                }
            }
        }

        // Bold: `**text**`
        if let Some(after) = rest.strip_prefix("**") {
            if let Some(end) = after.find("**") {
                if end > 0 && !after[..end].contains('\n') {
                    let inner = &after[..end];
                    let sub = parse_inline_rich(inner);
                    let sub_len16 = sub.plain.encode_utf16().count() as u32;
                    spans.push(StyledSpan {
                        start_u16: pos16,
                        len_u16: sub_len16,
                        style: SpanStyle::Bold,
                    });
                    for mut s in sub.spans {
                        s.start_u16 += pos16;
                        spans.push(s);
                    }
                    plain.push_str(&sub.plain);
                    pos16 += sub_len16;
                    i += 2 + end + 2;
                    continue;
                }
            }
        }

        // Strikethrough: `~~text~~`
        if let Some(after) = rest.strip_prefix("~~") {
            if let Some(end) = after.find("~~") {
                if end > 0 && !after[..end].contains('\n') {
                    let inner = &after[..end];
                    let len16 = inner.encode_utf16().count() as u32;
                    spans.push(StyledSpan {
                        start_u16: pos16,
                        len_u16: len16,
                        style: SpanStyle::Strike,
                    });
                    plain.push_str(inner);
                    pos16 += len16;
                    i += 2 + end + 2;
                    continue;
                }
            }
        }

        // Highlight: `==text==`
        if let Some(after) = rest.strip_prefix("==") {
            if let Some(end) = after.find("==") {
                if end > 0 && !after[..end].contains('\n') {
                    let inner = &after[..end];
                    let len16 = inner.encode_utf16().count() as u32;
                    spans.push(StyledSpan {
                        start_u16: pos16,
                        len_u16: len16,
                        style: SpanStyle::Highlight,
                    });
                    plain.push_str(inner);
                    pos16 += len16;
                    i += 2 + end + 2;
                    continue;
                }
            }
        }

        // Italic: `*text*`
        if let Some(after) = rest.strip_prefix('*') {
            if !after.starts_with(' ') && !after.starts_with('*') {
                if let Some(end) = after.find('*') {
                    if end > 0 && !after[..end].contains('\n') {
                        let inner = &after[..end];
                        let len16 = inner.encode_utf16().count() as u32;
                        spans.push(StyledSpan {
                            start_u16: pos16,
                            len_u16: len16,
                            style: SpanStyle::Italic,
                        });
                        plain.push_str(inner);
                        pos16 += len16;
                        i += 1 + end + 1;
                        continue;
                    }
                }
            }
        }

        // Wikilink: `[[target|label]]`
        if let Some(after) = rest.strip_prefix("[[") {
            if let Some(end) = after.find("]]") {
                let raw = &after[..end];
                let mut parts = raw.splitn(2, '|');
                let target = parts.next().unwrap_or("").trim();
                let label = parts.next().unwrap_or(target).trim();
                let len16 = label.encode_utf16().count() as u32;
                if len16 > 0 {
                    spans.push(StyledSpan {
                        start_u16: pos16,
                        len_u16: len16,
                        style: SpanStyle::Link { target: target.to_string() },
                    });
                }
                plain.push_str(label);
                pos16 += len16;
                i += 2 + end + 2;
                continue;
            }
        }

        // Inline tag: `#tag` preceded by start-of-string or whitespace
        if rest.starts_with('#') {
            let prev_ok = i == 0
                || src[..i]
                    .chars()
                    .next_back()
                    .map(|c| c.is_whitespace() || c == '(' || c == '[')
                    .unwrap_or(true);
            if prev_ok {
                let after = &rest[1..];
                let tag_len = after.chars().take_while(|&c| is_tag_char(c)).map(char::len_utf8).sum::<usize>();
                if tag_len > 0 {
                    let name = &after[..tag_len];
                    if name.chars().any(|c| c.is_ascii_alphabetic()) {
                        let shown = &rest[..1 + tag_len];
                        let len16 = shown.encode_utf16().count() as u32;
                        spans.push(StyledSpan {
                            start_u16: pos16,
                            len_u16: len16,
                            style: SpanStyle::Tag { name: name.to_string() },
                        });
                        plain.push_str(shown);
                        pos16 += len16;
                        i += 1 + tag_len;
                        continue;
                    }
                }
            }
        }

        let ch = rest.chars().next().unwrap();
        plain.push(ch);
        pos16 += ch.len_utf16() as u32;
        i += ch.len_utf8();
    }

    RichLine { plain, spans }
}

/// Lightweight code line tokenizer for readable syntax coloring without external parsers.
pub fn tokenize_code_line(line: &str, lang: &str) -> Vec<(String, CodeTokenKind)> {
    let trimmed = line.trim_start();
    let is_hash_comment = matches!(lang, "python" | "py" | "sh" | "bash" | "yaml" | "yml" | "toml");
    if trimmed.starts_with("//") || (is_hash_comment && trimmed.starts_with('#')) {
        return vec![(line.to_string(), CodeTokenKind::Comment)];
    }

    let mut tokens = Vec::new();
    let bytes = line.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let ch = line[i..].chars().next().unwrap();
        if ch == '"' || ch == '\'' {
            let q = ch;
            let start = i;
            i += ch.len_utf8();
            while i < bytes.len() {
                let c = line[i..].chars().next().unwrap();
                i += c.len_utf8();
                if c == '\\' && i < bytes.len() {
                    let esc = line[i..].chars().next().unwrap();
                    i += esc.len_utf8();
                    continue;
                }
                if c == q {
                    break;
                }
            }
            tokens.push((line[start..i].to_string(), CodeTokenKind::StringLit));
            continue;
        }
        if ch.is_ascii_digit() {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'.' || bytes[i] == b'_') {
                i += 1;
            }
            tokens.push((line[start..i].to_string(), CodeTokenKind::Number));
            continue;
        }
        if ch.is_ascii_alphabetic() || ch == '_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let word = &line[start..i];
            let kind = if matches!(
                word,
                "fn" | "let"
                    | "mut"
                    | "pub"
                    | "struct"
                    | "enum"
                    | "impl"
                    | "use"
                    | "mod"
                    | "if"
                    | "else"
                    | "match"
                    | "for"
                    | "while"
                    | "return"
                    | "const"
                    | "async"
                    | "await"
                    | "def"
                    | "class"
                    | "import"
                    | "from"
                    | "function"
                    | "true"
                    | "false"
                    | "None"
                    | "Some"
                    | "Ok"
                    | "Err"
            ) {
                CodeTokenKind::Keyword
            } else if word.chars().next().map(|c| c.is_ascii_uppercase()).unwrap_or(false) {
                CodeTokenKind::TypeName
            } else {
                CodeTokenKind::Plain
            };
            tokens.push((word.to_string(), kind));
            continue;
        }
        if line[i..].starts_with("//") {
            tokens.push((line[i..].to_string(), CodeTokenKind::Comment));
            break;
        }
        tokens.push((ch.to_string(), CodeTokenKind::Plain));
        i += ch.len_utf8();
    }
    tokens
}

/// Toggles `- [ ] ` <-> `- [x] ` on a specific 0-based line index.
pub fn toggle_task_line(text: &str, target_line: usize) -> Option<String> {
    let mut out = Vec::new();
    let mut changed = false;
    for (idx, line) in text.split('\n').enumerate() {
        let cr = line.ends_with('\r');
        let clean = line.trim_end_matches('\r');
        if idx == target_line {
            let indent_len = clean.len() - clean.trim_start().len();
            let indent = &clean[..indent_len];
            let rest = &clean[indent_len..];
            let next = if let Some(b) = rest.strip_prefix("- [ ] ") {
                changed = true;
                format!("{indent}- [x] {b}")
            } else if let Some(b) = rest.strip_prefix("- [x] ").or_else(|| rest.strip_prefix("- [X] ")) {
                changed = true;
                format!("{indent}- [ ] {b}")
            } else {
                clean.to_string()
            };
            if cr {
                out.push(format!("{next}\r"));
            } else {
                out.push(next);
            }
        } else {
            out.push(line.to_string());
        }
    }
    if changed { Some(out.join("\n")) } else { None }
}

/// Extracts unique sorted tags from both YAML frontmatter and inline `#tags`.
pub fn collect_tags_from_text(text: &str) -> Vec<String> {
    let mut tags = Vec::new();
    let (props, body, _) = parse_frontmatter(text);
    for p in props {
        if p.is_tags {
            if let PropValue::List(list) = p.value {
                for item in list {
                    let clean = item.trim().trim_start_matches('#').to_string();
                    if !clean.is_empty() && !tags.iter().any(|t: &String| t.eq_ignore_ascii_case(&clean)) {
                        tags.push(clean);
                    }
                }
            }
        }
    }
    let mut in_code = false;
    for line in body.lines() {
        if line.trim_start().starts_with("```") {
            in_code = !in_code;
            continue;
        }
        if in_code {
            continue;
        }
        let rich = parse_inline_rich(line);
        for span in rich.spans {
            if let SpanStyle::Tag { name } = span.style {
                if !tags.iter().any(|t: &String| t.eq_ignore_ascii_case(&name)) {
                    tags.push(name);
                }
            }
        }
    }
    tags.sort_by_key(|a| a.to_ascii_lowercase());
    tags
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_frontmatter_callout_table_diagram_and_tasks() {
        let md = "\
---
title: Architecture Overview
date: 2026-12-25
active: true
count: 4
tags:
  - rust/desktop
  - ui
---
# Main Heading

> [!TIP] Quick Hint
> Use **bold** and `code` inside callouts.

| Name | Status |
| :--- | ---: |
| Core | Ready |
| UI | Pending |

```mermaid
graph TD
A[Input] --> B[Parser]
B --> C[Renderer]
```

- [ ] First task
- [x] Done task
";
        let blocks = parse_document(md);
        assert!(matches!(blocks[0], Block::Properties(ref p) if p.len() == 5));
        assert!(blocks.iter().any(|b| matches!(b, Block::Callout { kind: CalloutKind::Tip, .. })));
        assert!(blocks.iter().any(|b| matches!(b, Block::Table { headers, rows, .. } if headers.len() == 2 && rows.len() == 2)));
        assert!(blocks.iter().any(|b| matches!(b, Block::Diagram { nodes, edges, .. } if nodes.len() == 3 && edges.len() == 2)));
        let tags = collect_tags_from_text(md);
        assert!(tags.contains(&"rust/desktop".to_string()));
        assert!(tags.contains(&"ui".to_string()));
    }

    #[test]
    fn parses_rich_inline_spans_and_unicode() {
        let s = "বাংলা **bold** `fn()` ~~old~~ ==hi== {color:blue}sky{/color} [[doc-1|Doc One]] #idea/v2";
        let r = parse_inline_rich(s);
        assert!(r.plain.contains("বাংলা bold fn() old hi sky Doc One #idea/v2"));
        assert!(r.spans.iter().any(|sp| sp.style == SpanStyle::Bold));
        assert!(r.spans.iter().any(|sp| sp.style == SpanStyle::Code));
        assert!(r.spans.iter().any(|sp| sp.style == SpanStyle::Strike));
        assert!(r.spans.iter().any(|sp| sp.style == SpanStyle::Highlight));
        assert!(r.spans.iter().any(|sp| sp.style == SpanStyle::Color("blue".to_string())));
        assert!(r.spans.iter().any(|sp| matches!(sp.style, SpanStyle::Link { ref target } if target == "doc-1")));
        assert!(r.spans.iter().any(|sp| matches!(sp.style, SpanStyle::Tag { ref name } if name == "idea/v2")));
    }

    #[test]
    fn toggles_task_checkbox_at_exact_line() {
        let md = "# Title\n- [ ] One\n- [x] Two\n";
        let t1 = toggle_task_line(md, 1).expect("toggle");
        assert_eq!(t1, "# Title\n- [x] One\n- [x] Two\n");
        let t2 = toggle_task_line(&t1, 2).expect("untoggle");
        assert_eq!(t2, "# Title\n- [x] One\n- [ ] Two\n");
        assert_eq!(toggle_task_line(md, 0), None);
    }

    #[test]
    fn nested_and_repeated_color_tags_render_cleanly() {
        let r = parse_inline_rich("Hi {color:teal}{color:teal}hello{/color}{/color} end");
        assert_eq!(r.plain, "Hi hello end");
        assert!(r.spans.iter().any(|sp| sp.style == SpanStyle::Color("teal".to_string()) && sp.len_u16 == 5));
    }
}

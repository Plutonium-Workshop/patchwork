//! Markdown renderer for READMEs, issues, pull requests and comments.
//!
//! Supported constructs:
//! - ATX headings (`#` … `######`), paragraphs with word wrapping, horizontal rules.
//! - Inline formatting: **bold**, *italic*, ***bold italic***, ~~strikethrough~~,
//!   `inline code`, `[links](url)`, bare URLs, `<https://autolinks>` with clickable spans.
//! - Fenced code blocks (with language label and a Copy button), ordered, unordered and
//!   task lists with indentation, blockquotes, tables.
//! - Images and linked images are downloaded and shown inline; SVG badges render as vector
//!   images. A failed download shows the alt text and an Open image link, never a placeholder
//!   such as "[image: name]".
//! - Common HTML: `<br>`, `<img>`, `<a href>`, `<summary>`/`<details>`, other tags are stripped.
//! - Relative links resolve against an optional base URL (`markdown_view_with_base`).

use crate::md_images::{self, Lookup};
use crate::message::Message;
use crate::state::CommandId;
use crate::theme::Colors;
use crate::ui::common::{btn_sm, card_pad, hfill, icons, text, El, MONO};
use crate::ui::style::ButtonKind;
use iced::font::{Style as FontStyle, Weight};
use iced::widget::text::{Span, Wrapping};
use iced::widget::{button, container, mouse_area, rich_text, Column, Row};
use iced::{Alignment, Background, Border, Color, Font, Length, Padding};

const BOLD: Font = Font { weight: Weight::Bold, ..Font::DEFAULT };
const SEMIBOLD: Font = Font { weight: Weight::Semibold, ..Font::DEFAULT };

/// Render Markdown without a base URL for relative links.
pub fn markdown_view<'a>(c: &Colors, source: &str) -> El<'a> {
    markdown_view_with_base(c, source, None)
}

/// Render Markdown, resolving relative links and image paths against `base`
/// (for example `https://github.com/owner/repo/blob/main/`).
pub fn markdown_view_with_base<'a>(c: &Colors, source: &str, base: Option<&str>) -> El<'a> {
    let source = preprocess(source);
    let lines: Vec<&str> = source.lines().collect();
    let mut col = Column::new().spacing(8).width(Length::Fill);
    let mut i = 0usize;
    while i < lines.len() {
        let raw = lines[i];
        let t = raw.trim_start();
        if t.is_empty() {
            i += 1;
            continue;
        }
        // Fenced code block.
        if t.starts_with("```") || t.starts_with("~~~") {
            let fence = &t[..3];
            let lang = t[3..].trim().split_whitespace().next().unwrap_or("").trim_matches(|ch| ch == '{' || ch == '}' || ch == '.').to_string();
            i += 1;
            let mut code_lines: Vec<&str> = Vec::new();
            while i < lines.len() && !lines[i].trim_start().starts_with(fence) {
                code_lines.push(lines[i]);
                i += 1;
            }
            let truncated = code_lines.len() > 300;
            let total = code_lines.len();
            let shown = code_lines.iter().take(300).copied().collect::<Vec<_>>().join("\n");
            let mut body = shown;
            if truncated {
                body.push_str(&format!("\n… ({} more lines)", total - 300));
            }
            if i < lines.len() {
                i += 1;
            }
            col = col.push(md_code_block(c, &lang, &body));
            continue;
        }
        // Horizontal rule.
        if matches!(t, "---" | "***" | "___") {
            let cc = *c;
            col = col.push(iced::widget::horizontal_rule(1).style(move |_t| crate::ui::style::rule_style(&cc)));
            i += 1;
            continue;
        }
        // Heading (ATX style: `#` followed by a space, or a line of only `#`).
        if is_atx_heading(t) {
            let level = t.chars().take_while(|ch| *ch == '#').count().min(6);
            let title = t[level..].trim().trim_end_matches('#').trim();
            let size = match level {
                1 => 24.0,
                2 => 20.0,
                3 => 16.5,
                4 => 14.5,
                5 => 13.5,
                _ => 12.5,
            };
            let heading: El<'a> = inline_block(
                c,
                title,
                base,
                size,
                if level <= 2 { BOLD } else { SEMIBOLD },
                InlineStyle { bold: true, ..InlineStyle::default() },
            );
            col = col.push(match level {
                1 => container(heading).padding(Padding { top: 6.0, ..Padding::ZERO }).into(),
                2 => container(heading).padding(Padding { top: 4.0, ..Padding::ZERO }).into(),
                _ => heading,
            });
            i += 1;
            continue;
        }
        // Blockquote (consecutive `>` lines and lazy continuation lines).
        if t.starts_with('>') {
            let mut parts: Vec<String> = Vec::new();
            let first = t.trim_start_matches('>').trim().to_string();
            parts.push(first);
            i += 1;
            while i < lines.len() {
                let nt = lines[i].trim_start();
                if let Some(rest) = nt.strip_prefix('>') {
                    parts.push(rest.trim().trim_start_matches('>').trim().to_string());
                    i += 1;
                } else if !nt.is_empty() && !starts_block(nt) && parts.last().map(|p| !p.is_empty()).unwrap_or(false) {
                    parts.push(nt.to_string());
                    i += 1;
                } else {
                    break;
                }
            }
            let cc = *c;
            let body: El<'a> = inline_block(c, &parts.join("\n"), base, 13.0, Font::DEFAULT, InlineStyle::default());
            let quote = container(Column::new().spacing(4).push(body))
                .padding([8, 12])
                .width(Length::Fill)
                .style(move |_t| container::Style {
                    background: Some(Background::Color(Color { a: 0.07, ..cc.accent })),
                    border: Border { color: Color { a: 0.45, ..cc.accent }, width: 1.0, radius: 6.0.into() },
                    ..container::Style::default()
                });
            col = col.push(quote);
            continue;
        }
        // Image or linked image as its own line.
        if t.starts_with("![") || t.starts_with("[![") {
            if let Some((alt, img, link)) = parse_image_block(t) {
                col = col.push(md_image_block(c, &alt, &img, link.as_deref(), base));
                i += 1;
                continue;
            }
        }
        // Table.
        if t.starts_with('|') {
            if i + 1 < lines.len() && is_table_separator(lines[i + 1].trim()) {
                let header = split_table_row(t);
                i += 2;
                let mut rows: Vec<Vec<String>> = Vec::new();
                while i < lines.len() && lines[i].trim_start().starts_with('|') {
                    rows.push(split_table_row(lines[i].trim()));
                    i += 1;
                }
                col = col.push(md_table(c, base, header, rows));
                continue;
            }
        }
        // Lists (unordered, ordered, task lists with indentation).
        if parse_list_item(t).is_some() {
            while i < lines.len() {
                let raw_line = lines[i];
                let lt = raw_line.trim_start();
                let Some(mut item) = parse_list_item(lt) else { break };
                let indent = raw_line.chars().take_while(|ch| *ch == ' ' || *ch == '\t').count();
                let depth = (indent / 2).min(4);
                i += 1;
                // Indented continuation lines that are not nested list items or new blocks
                // belong to the same list item.
                let mut extra: Vec<String> = Vec::new();
                while i < lines.len() {
                    let cont = lines[i];
                    let ct = cont.trim_start();
                    if ct.is_empty() || !(cont.starts_with("  ") || cont.starts_with('\t')) {
                        break;
                    }
                    if parse_list_item(ct).is_some() || starts_block(ct) {
                        break;
                    }
                    extra.push(ct.to_string());
                    i += 1;
                }
                if !extra.is_empty() {
                    item.text = format!("{} {}", item.text.trim(), extra.join(" "));
                }
                let body: El<'a> = inline_block(c, item.text.trim(), base, 13.0, Font::DEFAULT, InlineStyle::default());
                let marker: El<'a> = match item.marker {
                    ListMarker::Bullet => text(match depth {
                        0 => "•".to_string(),
                        1 => "◦".to_string(),
                        _ => "▪".to_string(),
                    })
                    .size(13.0)
                    .color(c.accent)
                    .into(),
                    ListMarker::Ordered(n) => text(format!("{n}.")).size(13.0).color(c.accent).font(SEMIBOLD).into(),
                    ListMarker::Task(checked) => task_box(c, checked),
                };
                let pad = Padding { left: 10.0 + depth as f32 * 18.0, ..Padding::ZERO };
                let row = Row::new()
                    .spacing(7)
                    .padding(pad)
                    .align_y(Alignment::Start)
                    .push(container(marker).width(Length::Fixed(20.0)))
                    .push(body);
                col = col.push(row);
            }
            continue;
        }
        // Paragraph: collect consecutive plain lines into one block.
        let mut combined = String::new();
        let mut hard_break = false;
        loop {
            let line = lines[i];
            let trimmed_end = line.trim_end();
            // Two trailing spaces (checked before trimming) or a trailing backslash force a line break.
            let hard = line.ends_with("  ") || trimmed_end.ends_with('\\');
            let content = if hard { trimmed_end.trim_end_matches('\\').trim_end_matches(' ').to_string() } else { line.trim().to_string() };
            if !combined.is_empty() {
                combined.push(if hard_break { '\n' } else { ' ' });
            }
            combined.push_str(&content);
            hard_break = hard;
            i += 1;
            if i >= lines.len() {
                break;
            }
            let nt = lines[i].trim_start();
            if nt.is_empty() || starts_block(nt) || lines[i].starts_with("    ") {
                break;
            }
        }
        col = col.push(inline_block(c, &combined, base, 13.5, Font::DEFAULT, InlineStyle::default()));
    }
    col.into()
}

// ---------- Preprocessing (HTML + entities) ----------

fn preprocess(source: &str) -> String {
    let mut s = source.replace("\r\n", "\n").replace('\r', "\n");
    for (from, to) in [
        ("<br />", "\n"),
        ("<br/>", "\n"),
        ("<br>", "\n"),
        ("<BR />", "\n"),
        ("<BR/>", "\n"),
        ("<BR>", "\n"),
        ("&nbsp;", " "),
        ("&amp;", "&"),
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&#39;", "'"),
        ("&apos;", "'"),
    ] {
        s = s.replace(from, to);
    }
    // Strip HTML comments.
    let mut cleaned = String::new();
    let mut rest = s.as_str();
    while let Some(start) = rest.find("<!--") {
        cleaned.push_str(&rest[..start]);
        match rest[start + 4..].find("-->") {
            Some(end) => rest = &rest[start + 4 + end + 3..],
            None => {
                rest = "";
                break;
            }
        }
    }
    cleaned.push_str(rest);
    let mut out = String::new();
    // Code fences are copied verbatim: entity decoding and HTML conversion must never touch code.
    let mut fence: Option<String> = None;
    for line in cleaned.lines() {
        let lt = line.trim_start();
        if let Some(f) = &fence {
            out.push_str(line);
            out.push('\n');
            if lt.starts_with(f.as_str()) {
                fence = None;
            }
            continue;
        }
        if lt.starts_with("```") || lt.starts_with("~~~") {
            fence = Some(lt[..3].to_string());
            out.push_str(line);
            out.push('\n');
            continue;
        }
        let mut l = convert_html_imgs(line);
        l = convert_html_anchors(&l);
        let trimmed = l.trim();
        if let Some(inner) = tag_content(trimmed, "summary") {
            out.push_str(&format!("**{}**\n\n", strip_tags(inner.trim())));
            continue;
        }
        let lower = trimmed.to_ascii_lowercase();
        if lower == "<details>" || lower == "</details>" || lower.starts_with("<details ") {
            out.push('\n');
            continue;
        }
        out.push_str(&l);
        out.push('\n');
    }
    out
}

fn find_ci(haystack: &str, needle: &str) -> Option<usize> {
    let h = haystack.to_ascii_lowercase();
    h.find(&needle.to_ascii_lowercase())
}

/// Extracts an attribute value from an HTML tag string.
fn html_attr(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let mut search = 0usize;
    while let Some(pos) = lower[search..].find(&format!("{name}=")) {
        let abs = search + pos;
        let boundary_ok = abs == 0 || !lower.as_bytes()[abs - 1].is_ascii_alphanumeric();
        if !boundary_ok {
            search = abs + 1;
            continue;
        }
        let after = &tag[abs + name.len() + 1..];
        let first = after.chars().next()?;
        if first == '"' || first == '\'' {
            let rest = &after[1..];
            let end = rest.find(first)?;
            return Some(rest[..end].to_string());
        }
        let end = after.find(|ch: char| ch.is_whitespace() || ch == '>').unwrap_or(after.len());
        return Some(after[..end].to_string());
    }
    None
}

fn convert_html_imgs(line: &str) -> String {
    let mut out = String::new();
    let mut rest = line;
    loop {
        let Some(start) = find_ci(rest, "<img") else {
            out.push_str(rest);
            break;
        };
        let Some(end_rel) = rest[start..].find('>') else {
            out.push_str(rest);
            break;
        };
        out.push_str(&rest[..start]);
        let tag = &rest[start..start + end_rel + 1];
        let src = html_attr(tag, "src").unwrap_or_default();
        let alt = html_attr(tag, "alt").unwrap_or_default();
        if !src.is_empty() {
            out.push_str(&format!("\n![{}]({})\n", alt.replace(['[', ']'], ""), src));
        }
        rest = &rest[start + end_rel + 1..];
    }
    out
}

fn convert_html_anchors(line: &str) -> String {
    let mut out = String::new();
    let mut rest = line;
    loop {
        let Some(start) = find_ci(rest, "<a ") else {
            out.push_str(rest);
            break;
        };
        let Some(open_end) = rest[start..].find('>') else {
            out.push_str(rest);
            break;
        };
        let close = match find_ci(&rest[start + open_end + 1..], "</a>") {
            Some(c) => start + open_end + 1 + c,
            None => {
                out.push_str(rest);
                break;
            }
        };
        let tag = &rest[start..start + open_end + 1];
        let href = html_attr(tag, "href").unwrap_or_default();
        let inner = strip_tags(&rest[start + open_end + 1..close]);
        let compact = inner.trim();
        out.push_str(&rest[..start]);
        if href.is_empty() {
            out.push_str(compact);
        } else if let Some((alt, img, _)) = parse_image_block(compact) {
            // `<a href="…"><img src="…" alt="…"></a>` becomes one linked-image markdown
            // line so the badge renders clickable instead of splitting into stray text.
            out.push_str(&format!("[![{}]({})]({})", alt, img, href));
        } else {
            let label = compact.replace('\n', " ");
            out.push_str(&format!("[{}]({})", label, href));
        }
        rest = &rest[close + 4..];
    }
    out
}

fn tag_content<'a>(line: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = line.to_ascii_lowercase().find(&open.to_ascii_lowercase())?;
    let after = &line[start + open.len()..];
    let end = after.to_ascii_lowercase().find(&close.to_ascii_lowercase())?;
    Some(&after[..end])
}

/// Removes HTML tags from a fragment while keeping text.
fn strip_tags(s: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for ch in s.chars() {
        match ch {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out
}

// ---------- URL resolution ----------

fn resolve_url(base: Option<&str>, url: &str) -> String {
    let url = url.trim();
    if url.is_empty() {
        return String::new();
    }
    let lower = url.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("mailto:") {
        return url.to_string();
    }
    let Some(base) = base else {
        return url.to_string();
    };
    if let Some(anchor) = url.strip_prefix('#') {
        return format!("{}#{anchor}", base.trim_end_matches('/'));
    }
    if let Some(root) = url.strip_prefix('/') {
        if let Some(scheme_end) = base.find("://") {
            let after = &base[scheme_end + 3..];
            let host_end = after.find('/').map(|idx| scheme_end + 3 + idx).unwrap_or(base.len());
            return format!("{}/{}", &base[..host_end], root);
        }
        return url.to_string();
    }
    let base_dir = if base.ends_with('/') { base.to_string() } else { format!("{base}/") };
    format!("{base_dir}{}", url.trim_start_matches("./"))
}

/// Resolves an image URL and turns GitHub `blob` links into raw file links.
fn resolve_image_url(base: Option<&str>, url: &str) -> String {
    github_blob_to_raw(&resolve_url(base, url))
}

fn github_blob_to_raw(url: &str) -> String {
    let Some(rest) = url.strip_prefix("https://github.com/") else {
        return url.to_string();
    };
    let (path_part, suffix) = match rest.find(['?', '#']) {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, ""),
    };
    let segments: Vec<&str> = path_part.split('/').collect();
    if segments.len() >= 5 && segments[2] == "blob" {
        let mut out = format!(
            "https://raw.githubusercontent.com/{}/{}/{}/{}",
            segments[0],
            segments[1],
            segments[3],
            segments[4..].join("/")
        );
        if let Some(query_start) = suffix.find('?') {
            let query = &suffix[query_start..];
            let query = query.split('#').next().unwrap_or("");
            out.push_str(query);
        }
        return out;
    }
    url.to_string()
}

// ---------- Inline parsing ----------

#[derive(Clone, Copy, Default)]
struct InlineStyle {
    bold: bool,
    italic: bool,
    strike: bool,
}

fn make_span<'a>(c: &Colors, text: String, st: InlineStyle, code: bool, link: Option<String>) -> Span<'a, Message, Font> {
    let mut font = Font::DEFAULT;
    if st.bold {
        font = Font { weight: Weight::Bold, ..Font::DEFAULT };
    }
    if st.italic {
        font = Font { style: FontStyle::Italic, ..font };
    }
    if code {
        font = MONO;
    }
    let has_link = link.is_some();
    let color = if code || has_link { c.accent } else { c.text };
    let mut sp = Span::<'a, Message, Font> {
        text: text.into(),
        size: None,
        line_height: None,
        font: Some(font),
        color: Some(color),
        link: link.map(Message::OpenUrl),
        highlight: None,
        padding: Padding::ZERO,
        underline: has_link,
        strikethrough: st.strike,
    };
    if code {
        sp.highlight = Some(iced::advanced::text::Highlight {
            background: Background::Color(c.elevated),
            border: Border { color: c.border, width: 1.0, radius: 4.0.into() },
        });
        sp.padding = Padding::from([1, 4]);
    }
    sp
}

fn flush_literal<'a>(buf: &mut String, out: &mut Vec<Span<'a, Message, Font>>, c: &Colors, st: InlineStyle) {
    if !buf.is_empty() {
        out.push(make_span(c, std::mem::take(buf), st, false, None));
    }
}

fn find_closing(haystack: &str, marker: &str) -> Option<usize> {
    let idx = haystack.find(marker)?;
    if idx == 0 {
        // Empty emphasis (`****`) is not emphasis.
        return None;
    }
    Some(idx)
}

/// Parses inline markdown into rich text spans.
fn push_inline<'a>(out: &mut Vec<Span<'a, Message, Font>>, c: &Colors, text: &str, base: Option<&str>, st: InlineStyle) {
    let mut buf = String::new();
    let mut i = 0usize;
    while i < text.len() {
        let rest = &text[i..];
        let ch = rest.chars().next().unwrap_or(' ');
        // Inline code: `code` or ``code with ` inside``.
        if ch == '`' {
            let ticks = rest.chars().take_while(|x| *x == '`').count();
            let fence: String = "`".repeat(ticks);
            if let Some(end) = rest[ticks..].find(&fence) {
                flush_literal(&mut buf, out, c, st);
                let code = &rest[ticks..ticks + end];
                let code_text = if ticks > 1 { code.trim().to_string() } else { code.to_string() };
                out.push(make_span(c, code_text, st, true, None));
                i += ticks + end + ticks;
                continue;
            }
        }
        // Image or link: ![alt](url) / [label](url).
        if rest.starts_with("![") || ch == '[' {
            let is_img = rest.starts_with("![");
            let start_off = if is_img { 1 } else { 0 };
            if let Some((label, url, consumed)) = parse_link(&rest[start_off..]) {
                flush_literal(&mut buf, out, c, st);
                let resolved = resolve_url(base, &url);
                let label_text = if is_img {
                    let clean = strip_tags(&strip_inline_markup(&label));
                    if clean.trim().is_empty() { "image".to_string() } else { clean.trim().to_string() }
                } else if let Some(rest) = label.strip_prefix("![") {
                    // Linked badge: [![alt](img)](link) → clickable alt text inside a paragraph.
                    match parse_link(&format!("[{rest}")) {
                        Some((alt, _img, used)) if 1 + used == label.len() => {
                            let clean = strip_tags(&strip_inline_markup(&alt));
                            if clean.trim().is_empty() { "image".to_string() } else { clean.trim().to_string() }
                        }
                        _ => strip_inline_markup(&label),
                    }
                } else {
                    strip_inline_markup(&label)
                };
                out.push(make_span(c, label_text, st, false, Some(resolved)));
                i += start_off + consumed;
                continue;
            }
        }
        // Autolink <https://…> or <mailto:…>.
        if ch == '<' {
            if let Some(end) = rest.find('>') {
                let inner = &rest[1..end];
                let lower = inner.to_ascii_lowercase();
                if lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("mailto:") {
                    flush_literal(&mut buf, out, c, st);
                    out.push(make_span(c, inner.to_string(), st, false, Some(resolve_url(base, inner))));
                    i += end + 1;
                    continue;
                }
                // Other HTML tags (e.g. <div>, </span>, <sup>) are dropped.
                if inner.starts_with('/') || inner.chars().next().map(|x| x.is_ascii_alphabetic() || x == '!').unwrap_or(false) {
                    i += end + 1;
                    continue;
                }
            }
        }
        // Bare URLs.
        if rest.starts_with("http://") || rest.starts_with("https://") {
            let boundary = i == 0
                || text[..i].chars().last().map(|x| x.is_whitespace() || matches!(x, '(' | '[' | '<' | '"' | '>' | '|')).unwrap_or(true);
            if boundary {
                let end = rest.find(|x: char| x.is_whitespace() || matches!(x, ')' | '>' | ']' | '"' | '<' | '|')).unwrap_or(rest.len());
                let url = rest[..end].trim_end_matches(['.', ',', ';', ':']);
                flush_literal(&mut buf, out, c, st);
                out.push(make_span(c, url.to_string(), st, false, Some(url.to_string())));
                i += url.len();
                continue;
            }
        }
        // Emphasis delimiters: ***, **, *, __, _, ~~.
        let prev_alnum = i > 0 && text[..i].chars().last().map(|x| x.is_alphanumeric()).unwrap_or(false);
        let delim: Option<(&str, InlineStyle)> = if rest.starts_with("***") || rest.starts_with("___") {
            Some((&rest[..3], InlineStyle { bold: true, italic: true, ..st }))
        } else if rest.starts_with("**") || rest.starts_with("__") {
            Some((&rest[..2], InlineStyle { bold: true, ..st }))
        } else if rest.starts_with("~~") {
            Some((&rest[..2], InlineStyle { strike: true, ..st }))
        } else if ch == '*' || ch == '_' {
            Some((&rest[..1], InlineStyle { italic: true, ..st }))
        } else {
            None
        };
        if let Some((marker, inner_st)) = delim {
            let word_ok = marker.starts_with('_') && prev_alnum && marker.len() <= 2 && !rest[marker.len()..].starts_with(char::is_whitespace);
            // Do not treat underscores inside identifiers (snake_case) as emphasis.
            if !word_ok {
                if let Some(end) = find_closing(&rest[marker.len()..], marker) {
                    let inner = &rest[marker.len()..marker.len() + end];
                    let next_is_space = rest[marker.len() + end + marker.len()..].chars().next().map(|x| x.is_whitespace()).unwrap_or(false);
                    // Closing `_` followed by alphanumeric is part of a word, not emphasis.
                    let closing_in_word = marker.starts_with('_') && rest[marker.len() + end + marker.len()..].chars().next().map(|x| x.is_alphanumeric()).unwrap_or(false);
                    if !inner.trim().is_empty() && !closing_in_word && !(marker.len() == 1 && next_is_space && ch == '_') {
                        flush_literal(&mut buf, out, c, st);
                        push_inline(out, c, inner, base, inner_st);
                        i += marker.len() + end + marker.len();
                        continue;
                    }
                }
            }
        }
        buf.push(ch);
        i += ch.len_utf8();
    }
    flush_literal(&mut buf, out, c, st);
}

/// Removes inline markdown markers for use inside link labels and image alt text.
fn strip_inline_markup(s: &str) -> String {
    s.replace("**", "").replace("__", "").replace("~~", "").replace('`', "")
}

/// Parses `[label](dest "title")` starting at `[`. Returns `(label, url, consumed_bytes)`.
fn parse_link(s: &str) -> Option<(String, String, usize)> {
    let mut chars = s.char_indices();
    if chars.next()?.1 != '[' {
        return None;
    }
    let mut depth = 0i32;
    let mut close = None;
    for (idx, ch) in s.char_indices().skip(1) {
        match ch {
            '[' => depth += 1,
            ']' => {
                if depth == 0 {
                    close = Some(idx);
                    break;
                }
                depth -= 1;
            }
            '\\' => {}
            _ => {}
        }
    }
    let close = close?;
    let label = &s[1..close];
    let after = s[close + 1..].strip_prefix('(')?;
    let mut pdepth = 0i32;
    let mut end = None;
    for (idx, ch) in after.char_indices() {
        match ch {
            '(' => pdepth += 1,
            ')' => {
                if pdepth == 0 {
                    end = Some(idx);
                    break;
                }
                pdepth -= 1;
            }
            _ => {}
        }
    }
    let end = end?;
    let dest = after[..end].trim();
    let url = if let Some(stripped) = dest.strip_prefix('<') {
        stripped.split('>').next().unwrap_or("").trim().to_string()
    } else {
        dest.split_whitespace().next().unwrap_or("").to_string()
    };
    let consumed = close + 1 + 1 + end + 1;
    Some((label.to_string(), url, consumed))
}

/// Recognises `![alt](img)` and `[![alt](img)](link)` lines.
fn parse_image_block(line: &str) -> Option<(String, String, Option<String>)> {
    let t = line.trim();
    if let Some(rest) = t.strip_prefix("![") {
        let (alt, url, consumed) = parse_link(&format!("[{}", rest))?;
        if 2 + consumed == t.len() && !url.is_empty() {
            return Some((alt, url, None));
        }
        return None;
    }
    if t.starts_with("[![") {
        let (label, link, consumed) = parse_link(t)?;
        if consumed == t.len() && label.starts_with("![") {
            let (alt, img, inner_consumed) = parse_link(&label[1..])?;
            if 1 + inner_consumed == label.len() && !img.is_empty() {
                return Some((alt, img, Some(link)));
            }
        }
    }
    None
}

// ---------- Block widgets ----------

fn md_code_block<'a>(c: &Colors, lang: &str, code: &str) -> El<'a> {
    let cc = *c;
    let label = if lang.trim().is_empty() { "code".to_string() } else { lang.trim().to_string() };
    let copy = btn_sm(
        c,
        "Copy",
        Some(Message::Command(CommandId::CopyText("Code block".into(), code.to_string()))),
        ButtonKind::Link,
    );
    let header = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .padding([5, 12])
        .width(Length::Fill)
        .push(text(label).size(11.0).color(c.text_muted).font(SEMIBOLD))
        .push(hfill())
        .push(copy);
    let body = container(text(code.trim_end().to_string()).size(12.5).color(c.text).font(MONO))
        .padding([10, 12])
        .width(Length::Fill);
    container(Column::new().width(Length::Fill).push(header).push(body))
        .width(Length::Fill)
        .style(move |_t| container::Style {
            background: Some(Background::Color(cc.input_bg)),
            border: Border { color: cc.border, width: 1.0, radius: 7.0.into() },
            ..container::Style::default()
        })
        .into()
}

fn image_title(alt: &str) -> String {
    let clean = strip_tags(&strip_inline_markup(alt));
    if clean.trim().is_empty() { "Image".to_string() } else { clean.trim().to_string() }
}

// ---------- Inline and downloaded images ----------

/// Parses a standalone image `![alt](img)` or a linked image `[![alt](img)](link)` at the start
/// of `s`. Returns `(consumed, alt, image_url, link_url)`.
fn parse_inline_image_at(s: &str) -> Option<(usize, String, String, Option<String>)> {
    if let Some(rest) = s.strip_prefix("!") {
        let (alt, img, consumed) = parse_link(rest)?;
        if img.is_empty() {
            return None;
        }
        return Some((1 + consumed, alt, img, None));
    }
    if s.starts_with("[![") {
        let (label, link, consumed) = parse_link(s)?;
        if label.starts_with("![") {
            let (alt, img, inner_consumed) = parse_link(&label[1..])?;
            if 1 + inner_consumed == label.len() && !img.is_empty() && !link.is_empty() {
                return Some((consumed, alt, img, Some(link)));
            }
        }
    }
    None
}

/// Finds the next parseable image after byte offset `from`.
fn next_inline_image(text: &str, from: usize) -> Option<(usize, usize, String, String, Option<String>)> {
    let mut pos = from;
    while pos < text.len() {
        let rest = &text[pos..];
        let rel = rest.char_indices().find_map(|(offset, _)| {
            let at = &rest[offset..];
            if at.starts_with("[![") || at.starts_with("![") {
                Some(offset)
            } else {
                None
            }
        })?;
        let abs = pos + rel;
        if let Some((consumed, alt, img, link)) = parse_inline_image_at(&text[abs..]) {
            return Some((abs, consumed, alt, img, link));
        }
        pos = abs + 1;
    }
    None
}

fn image_chip<'a>(c: &Colors, title: &str, detail: &str, target: Option<String>) -> El<'a> {
    let cc = *c;
    let mut row = Row::new()
        .spacing(6)
        .align_y(Alignment::Center)
        .push(icons::icon("eye", 14.0, c.text_muted))
        .push(text(title.to_string()).size(12.5).color(c.text_secondary).font(SEMIBOLD));
    if !detail.is_empty() {
        row = row.push(text(detail.to_string()).size(11.5).color(c.text_muted));
    }
    if let Some(url) = target {
        row = row.push(
            button(text("Open image").size(12).color(c.accent))
                .padding(0)
                .style(move |t, s| crate::ui::style::button_style(&cc, ButtonKind::Link)(t, s))
                .on_press(Message::OpenUrl(url)),
        );
    }
    container(row)
        .padding([2, 6])
        .style(move |_t| container::Style {
            background: Some(Background::Color(cc.elevated)),
            border: Border { color: cc.border, width: 1.0, radius: 5.0.into() },
            ..container::Style::default()
        })
        .into()
}

fn inline_image_el<'a>(c: &Colors, alt: &str, img: &str, link: Option<&str>, base: Option<&str>) -> El<'a> {
    let resolved_img = resolve_image_url(base, img);
    let target = match link {
        Some(l) => resolve_url(base, l),
        None => resolved_img.clone(),
    };
    let title = image_title(alt);
    match md_images::request(&resolved_img) {
        Lookup::Ready(image) => {
            let widget: El<'a> = image.widget(520.0, 40.0);
            if target.is_empty() {
                widget
            } else {
                mouse_area(widget).on_press(Message::OpenUrl(target)).into()
            }
        }
        Lookup::Loading => image_chip(c, &title, "loading…", None),
        Lookup::Failed(error) => image_chip(
            c,
            &title,
            &format!("could not load ({error})"),
            if target.is_empty() { None } else { Some(target) },
        ),
    }
}

fn md_image_block<'a>(c: &Colors, alt: &str, img: &str, link: Option<&str>, base: Option<&str>) -> El<'a> {
    let resolved_img = resolve_image_url(base, img);
    let target = match link {
        Some(l) => resolve_url(base, l),
        None => resolved_img.clone(),
    };
    let title = image_title(alt);
    match md_images::request(&resolved_img) {
        Lookup::Ready(image) => {
            let widget: El<'a> = image.widget(560.0, 380.0);
            if target.is_empty() {
                widget
            } else {
                mouse_area(widget).on_press(Message::OpenUrl(target)).into()
            }
        }
        Lookup::Loading => {
            let row = Row::new()
                .spacing(10)
                .align_y(Alignment::Center)
                .push(icons::icon("eye", 16.0, c.accent))
                .push(
                    Column::new()
                        .spacing(2)
                        .width(Length::Fill)
                        .push(text(title).size(13.0).color(c.text).font(SEMIBOLD))
                        .push(text("Loading image…").size(11.5).color(c.text_muted)),
                )
                .push(text(resolved_img).size(11.0).color(c.text_muted).font(MONO));
            card_pad(c, row)
        }
        Lookup::Failed(error) => {
            let row = Row::new()
                .spacing(10)
                .align_y(Alignment::Center)
                .push(icons::icon("eye", 16.0, c.accent))
                .push(
                    Column::new()
                        .spacing(2)
                        .width(Length::Fill)
                        .push(text(title).size(13.0).color(c.text).font(SEMIBOLD))
                        .push(text(format!("Image could not be loaded ({error}).")).size(11.5).color(c.text_secondary))
                        .push(text(resolved_img).size(11.0).color(c.text_muted).font(MONO)),
                )
                .push(btn_sm(c, "Open image", Some(Message::OpenUrl(target)), ButtonKind::Secondary));
            card_pad(c, row)
        }
    }
}

fn rich_segment<'a>(c: &Colors, text: &str, base: Option<&str>, size: f32, font: Font, st: InlineStyle) -> El<'a> {
    let mut spans = Vec::new();
    push_inline(&mut spans, c, text, base, st);
    let rich: iced::widget::text::Rich<'a, Message> = rich_text(spans);
    rich.size(size).font(font).wrapping(Wrapping::Word).into()
}

/// Renders text with inline images (badges) in a wrapping row when images are present.
fn inline_with_images<'a>(
    c: &Colors,
    text: &str,
    base: Option<&str>,
    size: f32,
    font: Font,
    st: InlineStyle,
) -> Option<El<'a>> {
    let mut row = Row::new().spacing(6).align_y(Alignment::Center);
    let mut parts = 0usize;
    let mut pos = 0usize;
    while let Some((abs, consumed, alt, img, link)) = next_inline_image(text, pos) {
        let before = text[pos..abs].trim();
        if !before.is_empty() {
            row = row.push(rich_segment(c, before, base, size, font, st));
            parts += 1;
        }
        row = row.push(inline_image_el(c, &alt, &img, link.as_deref(), base));
        parts += 1;
        pos = abs + consumed;
    }
    if parts == 0 {
        return None;
    }
    let tail = text[pos..].trim();
    if !tail.is_empty() {
        row = row.push(rich_segment(c, tail, base, size, font, st));
    }
    Some(row.width(Length::Fill).wrap().into())
}

/// Chooses inline images when present, otherwise the normal rich text line.
fn inline_block<'a>(c: &Colors, text: &str, base: Option<&str>, size: f32, font: Font, st: InlineStyle) -> El<'a> {
    if let Some(el) = inline_with_images(c, text, base, size, font, st) {
        return el;
    }
    rich_segment(c, text, base, size, font, st)
}


fn is_table_separator(line: &str) -> bool {
    let t = line.trim();
    !t.is_empty()
        && t.starts_with('|')
        && t.contains('-')
        && t.chars().all(|ch| matches!(ch, '|' | '-' | ':' | ' '))
}

fn split_table_row(line: &str) -> Vec<String> {
    line.trim()
        .trim_matches('|')
        .split('|')
        .map(|cell| cell.trim().to_string())
        .collect()
}

fn md_table<'a>(c: &Colors, base: Option<&str>, header: Vec<String>, rows: Vec<Vec<String>>) -> El<'a> {
    let cc = *c;
    let cols = header.len().max(rows.iter().map(|r| r.len()).max().unwrap_or(0)).max(1);
    let mut grid = Column::new().spacing(0).width(Length::Fill);

    let mut head = Row::new().width(Length::Fill);
    for ci in 0..cols {
        let cell = header.get(ci).cloned().unwrap_or_default();
        let content = inline_block(c, &cell, base, 12.5, SEMIBOLD, InlineStyle { bold: true, ..InlineStyle::default() });
        head = head.push(container(content).width(Length::Fill).padding([7, 9]));
    }
    grid = grid.push(
        container(head)
            .width(Length::Fill)
            .style(move |_t| container::Style {
                background: Some(Background::Color(cc.elevated)),
                ..container::Style::default()
            }),
    );

    for row_data in rows {
        let mut row_w = Row::new().width(Length::Fill).align_y(Alignment::Start);
        for ci in 0..cols {
            let cell = row_data.get(ci).cloned().unwrap_or_default();
            let content = inline_block(c, &cell, base, 12.5, Font::DEFAULT, InlineStyle::default());
            row_w = row_w.push(container(content).width(Length::Fill).padding([6, 9]));
        }
        grid = grid.push(
            container(row_w).width(Length::Fill).style(move |_t| container::Style {
                border: Border { color: cc.border, width: 1.0, radius: 0.0.into() },
                ..container::Style::default()
            }),
        );
    }

    container(grid)
        .width(Length::Fill)
        .style(move |_t| container::Style {
            background: Some(Background::Color(cc.surface)),
            border: Border { color: cc.border, width: 1.0, radius: 7.0.into() },
            ..container::Style::default()
        })
        .into()
}

fn task_box<'a>(c: &Colors, checked: bool) -> El<'a> {
    let cc = *c;
    let inner: El<'a> = if checked {
        icons::icon("check", 11.0, c.text_on_accent).into()
    } else {
        iced::widget::Space::new(Length::Fixed(11.0), Length::Fixed(11.0)).into()
    };
    container(inner)
        .width(15.0)
        .height(15.0)
        .center_x(15.0)
        .center_y(15.0)
        .style(move |_t| container::Style {
            background: Some(Background::Color(if checked { cc.accent } else { cc.input_bg })),
            border: Border { color: if checked { cc.accent } else { cc.border_strong }, width: 1.0, radius: 3.0.into() },
            ..container::Style::default()
        })
        .into()
}

// ---------- Block detection ----------

enum ListMarker {
    Bullet,
    Ordered(u64),
    Task(bool),
}

struct ListItem {
    marker: ListMarker,
    text: String,
}

fn parse_list_item(t: &str) -> Option<ListItem> {
    for prefix in ["- ", "* ", "+ "] {
        if let Some(rest) = t.strip_prefix(prefix) {
            if let Some(task) = rest.strip_prefix("[ ] ") {
                return Some(ListItem { marker: ListMarker::Task(false), text: task.to_string() });
            }
            if let Some(task) = rest.strip_prefix("[x] ").or_else(|| rest.strip_prefix("[X] ")) {
                return Some(ListItem { marker: ListMarker::Task(true), text: task.to_string() });
            }
            if rest.trim() == "[ ]" {
                return Some(ListItem { marker: ListMarker::Task(false), text: String::new() });
            }
            if rest.trim() == "[x]" || rest.trim() == "[X]" {
                return Some(ListItem { marker: ListMarker::Task(true), text: String::new() });
            }
            return Some(ListItem { marker: ListMarker::Bullet, text: rest.to_string() });
        }
    }
    let digits = t.chars().take_while(|ch| ch.is_ascii_digit()).count();
    if digits > 0 && digits <= 4 && t[digits..].starts_with(". ") {
        let n: u64 = t[..digits].parse().unwrap_or(1);
        return Some(ListItem { marker: ListMarker::Ordered(n), text: t[digits + 2..].to_string() });
    }
    if digits > 0 && digits <= 4 && t[digits..].starts_with(") ") {
        let n: u64 = t[..digits].parse().unwrap_or(1);
        return Some(ListItem { marker: ListMarker::Ordered(n), text: t[digits + 2..].to_string() });
    }
    None
}

fn is_atx_heading(t: &str) -> bool {
    let hashes = t.chars().take_while(|ch| *ch == '#').count();
    if hashes == 0 || hashes > 6 {
        return false;
    }
    match t[hashes..].chars().next() {
        None => true,
        Some(ch) => ch == ' ' || ch == '\t',
    }
}

fn starts_block(t: &str) -> bool {
    is_atx_heading(t)
        || t.starts_with("```")
        || t.starts_with("~~~")
        || t.starts_with('>')
        || t.starts_with('|')
        || matches!(t, "---" | "***" | "___")
        || t.starts_with("![")
        || t.starts_with("[![")
        || parse_list_item(t).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_urls_resolve_against_base() {
        let base = Some("https://github.com/acme/app/blob/main/");
        assert_eq!(resolve_url(base, "docs/guide.md"), "https://github.com/acme/app/blob/main/docs/guide.md");
        assert_eq!(resolve_url(base, "./img/logo.png"), "https://github.com/acme/app/blob/main/img/logo.png");
        assert_eq!(resolve_url(base, "/acme/app/issues"), "https://github.com/acme/app/issues");
        assert_eq!(resolve_url(base, "#install"), "https://github.com/acme/app/blob/main#install");
        assert_eq!(resolve_url(base, "https://example.com/x?y=1"), "https://example.com/x?y=1");
        assert_eq!(resolve_url(None, "docs/guide.md"), "docs/guide.md");
        // Images in a repository README load from raw content, not the GitHub HTML page.
        assert_eq!(
            resolve_image_url(base, "docs/logo.png"),
            "https://raw.githubusercontent.com/acme/app/main/docs/logo.png"
        );
        assert_eq!(
            resolve_image_url(base, "https://github.com/acme/app/blob/main/img/badge.svg?raw=1"),
            "https://raw.githubusercontent.com/acme/app/main/img/badge.svg?raw=1"
        );
        assert_eq!(
            resolve_image_url(None, "https://img.example/b.svg"),
            "https://img.example/b.svg"
        );
    }

    #[test]
    fn links_and_images_parse() {
        let (label, url, consumed) = parse_link("[docs](docs/readme.md) tail").unwrap();
        assert_eq!(label, "docs");
        assert_eq!(url, "docs/readme.md");
        assert_eq!(consumed, "[docs](docs/readme.md)".len());
        let (label, url, _) = parse_link("[a [nested] label](https://x.test \"title\")").unwrap();
        assert_eq!(label, "a [nested] label");
        assert_eq!(url, "https://x.test");
        let (alt, img, link) = parse_image_block("[![Build](https://img.example/b.svg)](https://ci.example/run)").unwrap();
        assert_eq!(alt, "Build");
        assert_eq!(img, "https://img.example/b.svg");
        assert_eq!(link.as_deref(), Some("https://ci.example/run"));
        assert!(parse_image_block("![alt](https://x.test/a.png) trailing").is_none());
    }

    #[test]
    fn inline_parser_emits_formatted_spans() {
        let c = Colors::build(&crate::config::Settings::default(), true);
        let mut spans = Vec::new();
        push_inline(&mut spans, &c, "plain **bold** `code` [link](https://example.com)", None, InlineStyle::default());
        assert!(spans.iter().any(|s| s.text.as_ref() == "bold" && s.font.as_ref().map(|f| f.weight) == Some(Weight::Bold)));
        assert!(spans.iter().any(|s| s.text.as_ref() == "code" && s.highlight.is_some()));
        assert!(spans.iter().any(|s| s.text.as_ref() == "link" && matches!(s.link, Some(Message::OpenUrl(ref u)) if u == "https://example.com")));
        // snake_case identifiers are not emphasis.
        let mut spans = Vec::new();
        push_inline(&mut spans, &c, "use patchwork_git_helpers here", None, InlineStyle::default());
        let joined: String = spans.iter().map(|s| s.text.as_ref()).collect();
        assert_eq!(joined, "use patchwork_git_helpers here");
    }

    #[test]
    fn lists_and_tables_are_detected() {
        assert!(matches!(parse_list_item("- item").map(|i| i.marker), Some(ListMarker::Bullet)));
        assert!(matches!(parse_list_item("12. item").map(|i| i.marker), Some(ListMarker::Ordered(12))));
        assert!(matches!(parse_list_item("- [x] done").map(|i| i.marker), Some(ListMarker::Task(true))));
        assert!(matches!(parse_list_item("- [ ] todo").map(|i| i.marker), Some(ListMarker::Task(false))));
        assert!(parse_list_item("plain text").is_none());
        assert!(is_table_separator("| --- | :---: |"));
        assert_eq!(split_table_row("| a | b |"), vec!["a".to_string(), "b".to_string()]);
    }

    #[test]
    fn headings_require_a_space_and_badges_render_as_links() {
        assert!(is_atx_heading("# Title"));
        assert!(is_atx_heading("###"));
        assert!(!is_atx_heading("#hashtag"));
        assert!(!is_atx_heading("####### too many"));
        let c = Colors::build(&crate::config::Settings::default(), true);
        // Two badges on one line: inline parsing picks them up as image elements, and the
        // fallback span parser never emits an "[image: …]" placeholder.
        let (consumed, alt, img, link) = parse_inline_image_at("[![CI](https://img.example/b.svg)](https://ci.example)").unwrap();
        assert_eq!(consumed, "[![CI](https://img.example/b.svg)](https://ci.example)".len());
        assert_eq!((alt.as_str(), img.as_str(), link.as_deref()), ("CI", "https://img.example/b.svg", Some("https://ci.example")));
        let (text, consumed, alt, img, link) = next_inline_image("see [![CI](https://img.example/b.svg)](https://ci.example) now", 0).unwrap();
        assert_eq!(text, 4);
        assert_eq!(alt, "CI");
        assert_eq!(img, "https://img.example/b.svg");
        assert_eq!(link.as_deref(), Some("https://ci.example"));
        assert_eq!(&"see [![CI](https://img.example/b.svg)](https://ci.example) now"[4..4 + consumed], "[![CI](https://img.example/b.svg)](https://ci.example)");
        let mut spans = Vec::new();
        push_inline(
            &mut spans,
            &c,
            "[![CI](https://img.example/b.svg)](https://ci.example) and ![shot](a.png)",
            None,
            InlineStyle::default(),
        );
        assert!(spans.iter().any(|s| s.text.as_ref() == "CI" && matches!(s.link, Some(Message::OpenUrl(ref u)) if u == "https://ci.example")));
        assert!(spans.iter().any(|s| s.text.as_ref() == "shot" && matches!(s.link, Some(Message::OpenUrl(ref u)) if u == "a.png")));
        assert!(!spans.iter().any(|s| s.text.as_ref().contains("[image")));
        // Single linked image still parses as an image block.
        let (alt, img, link) = parse_image_block("[![alt](img.svg)](https://ci.example)").unwrap();
        assert_eq!((alt.as_str(), img.as_str(), link.as_deref()), ("alt", "img.svg", Some("https://ci.example")));
        // Inline images are detected even when text surrounds them.
        assert!(next_inline_image("plain text only", 0).is_none());
        assert!(next_inline_image("before ![alt](https://x.test/a.png) after", 0).is_some());
    }

    #[test]
    fn html_linked_badges_convert_to_linked_markdown() {
        let html = "<a href=\"https://ci.example/run\"><img src=\"https://img.example/b.svg\" alt=\"CI\"></a>";
        let converted = preprocess(html);
        assert_eq!(
            converted.trim(),
            "[![CI](https://img.example/b.svg)](https://ci.example/run)"
        );
        // The common centered-badge paragraph pattern also stays on one line.
        let centered = "<p align=\"center\"><a href=\"https://ci.example\"><img src=\"https://img.example/b.svg\" alt=\"build\"></a></p>";
        let converted = preprocess(centered);
        let lines: Vec<&str> = converted.lines().filter(|line| !line.trim().is_empty()).collect();
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0], "<p align=\"center\">[![build](https://img.example/b.svg)](https://ci.example)</p>");
    }
}

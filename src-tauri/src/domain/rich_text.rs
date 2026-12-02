//! Rich-text handling for cheat-sheet entries (spec §9, §16).
//!
//! * [`sanitize_html`] — strict allowlist sanitizer applied on every write. The
//!   renderer also runs DOMPurify on display; this is defence in depth so stored
//!   HTML is always safe (exports, backups, future renderers).
//! * [`to_plain_text`] — plain-text fallback used for search and duplicate keys.
//! * [`to_markdown`] — Markdown export with escaping of Markdown syntax in text.
//! * [`normalize_key`] — duplicate-detection key.
//!
//! No external sanitizer crate is approved, so this is a small tokenizer that
//! only ever re-emits allowlisted tags and attributes it has parsed itself.

/// Tags whose content is dropped entirely (not just the tag).
const DROP_WITH_CONTENT: &[&str] = &[
    "script", "style", "iframe", "object", "embed", "svg", "math", "template", "noscript", "textarea", "title", "frame", "frameset",
    "applet", "head", "xml", "select", "option", "audio", "video", "canvas",
];

/// Allowed tags (TipTap StarterKit + Link + Mathematics output).
const ALLOWED: &[&str] = &[
    "p", "br", "strong", "b", "em", "i", "u", "s", "code", "pre", "blockquote", "ul", "ol", "li", "h2", "h3", "h4", "a", "span", "div", "hr",
];
const VOID: &[&str] = &["br", "hr"];
/// Dangerous elements that are void in HTML (no end tag): drop only the element.
const DROP_VOID: &[&str] = &["embed", "frame"];
const BLOCK: &[&str] = &["p", "pre", "blockquote", "ul", "ol", "li", "h2", "h3", "h4", "div", "hr", "br"];

#[derive(Debug, Clone, PartialEq)]
pub enum Token {
    Start { tag: String, attrs: Vec<(String, String)> },
    End { tag: String },
    Text(String),
}

fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest[1..].find(';').map(|j| j + 1).filter(|&j| j <= 12);
        let decoded = end.and_then(|j| {
            let name = &rest[1..j];
            let ch = match name {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" | "#39" => Some('\''),
                "nbsp" => Some('\u{a0}'),
                _ if name.starts_with("#x") || name.starts_with("#X") => u32::from_str_radix(&name[2..], 16).ok().and_then(char::from_u32),
                _ if name.starts_with('#') => name[1..].parse::<u32>().ok().and_then(char::from_u32),
                _ => None,
            };
            ch.map(|c| (c, j))
        });
        match decoded {
            Some((c, j)) => {
                out.push(c);
                rest = &rest[j + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn escape_text(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn escape_attr(s: &str) -> String {
    escape_text(s).replace('"', "&quot;")
}

fn parse_attrs(s: &str) -> Vec<(String, String)> {
    let b: Vec<char> = s.chars().collect();
    let mut i = 0;
    let mut out = Vec::new();
    while i < b.len() {
        while i < b.len() && (b[i].is_whitespace() || b[i] == '/') {
            i += 1;
        }
        let start = i;
        while i < b.len() && !b[i].is_whitespace() && b[i] != '=' && b[i] != '/' {
            i += 1;
        }
        if start == i {
            i += 1;
            continue;
        }
        let name: String = b[start..i].iter().collect::<String>().to_ascii_lowercase();
        while i < b.len() && b[i].is_whitespace() {
            i += 1;
        }
        let mut value = String::new();
        if i < b.len() && b[i] == '=' {
            i += 1;
            while i < b.len() && b[i].is_whitespace() {
                i += 1;
            }
            if i < b.len() && (b[i] == '"' || b[i] == '\'') {
                let q = b[i];
                i += 1;
                let vs = i;
                while i < b.len() && b[i] != q {
                    i += 1;
                }
                value = b[vs..i].iter().collect();
                i += 1;
            } else {
                let vs = i;
                while i < b.len() && !b[i].is_whitespace() {
                    i += 1;
                }
                value = b[vs..i].iter().collect();
            }
        }
        out.push((name, decode_entities(&value)));
    }
    out
}

/// Tokenize HTML. Comments, doctype and processing instructions are dropped.
pub fn tokenize(html: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let mut rest = html;
    while !rest.is_empty() {
        match rest.find('<') {
            None => {
                out.push(Token::Text(decode_entities(rest)));
                break;
            }
            Some(i) => {
                if i > 0 {
                    out.push(Token::Text(decode_entities(&rest[..i])));
                }
                rest = &rest[i..];
                // As in HTML, '<' only opens a tag when immediately followed by a letter, '/', '!' or '?'.
                let next = rest[1..].chars().next();
                if !matches!(next, Some(c) if c.is_ascii_alphabetic() || c == '/' || c == '!' || c == '?') {
                    out.push(Token::Text("<".into()));
                    rest = &rest[1..];
                    continue;
                }
                if rest.starts_with("<!--") {
                    rest = rest.find("-->").map(|j| &rest[j + 3..]).unwrap_or("");
                    continue;
                }
                if rest.starts_with("<!") || rest.starts_with("<?") {
                    rest = rest.find('>').map(|j| &rest[j + 1..]).unwrap_or("");
                    continue;
                }
                // Find the closing '>' while honouring quotes.
                let bytes: Vec<char> = rest.chars().collect();
                let mut j = 1;
                let mut quote: Option<char> = None;
                while j < bytes.len() {
                    let c = bytes[j];
                    match quote {
                        Some(q) if c == q => quote = None,
                        Some(_) => {}
                        None if c == '"' || c == '\'' => quote = Some(c),
                        None if c == '>' => break,
                        None => {}
                    }
                    j += 1;
                }
                let inner: String = bytes[1..j.min(bytes.len())].iter().collect();
                let consumed: usize = bytes[..(j + 1).min(bytes.len())].iter().map(|c| c.len_utf8()).sum();
                rest = &rest[consumed.min(rest.len())..];
                let inner = inner.trim();
                if let Some(name) = inner.strip_prefix('/') {
                    let tag: String = name.trim().split(|c: char| c.is_whitespace()).next().unwrap_or("").to_ascii_lowercase();
                    if !tag.is_empty() {
                        out.push(Token::End { tag });
                    }
                } else {
                    let tag_end = inner.find(|c: char| c.is_whitespace() || c == '/').unwrap_or(inner.len());
                    let tag = inner[..tag_end].to_ascii_lowercase();
                    if tag.is_empty() || !tag.chars().next().map(|c| c.is_ascii_alphabetic()).unwrap_or(false) {
                        // Not a tag ("< 3"): keep it as literal text.
                        out.push(Token::Text(format!("<{inner}>")));
                        continue;
                    }
                    let attrs = parse_attrs(&inner[tag_end..]);
                    let self_closing = inner.ends_with('/');
                    out.push(Token::Start { tag: tag.clone(), attrs });
                    if self_closing && !VOID.contains(&tag.as_str()) {
                        // `<svg/>`: an element with no content (review: must not swallow the body).
                        out.push(Token::End { tag });
                    }
                }
            }
        }
    }
    out
}

fn safe_href(v: &str) -> Option<String> {
    let cleaned: String = v.chars().filter(|c| !c.is_control() && !c.is_whitespace()).collect();
    let lower = cleaned.to_ascii_lowercase();
    if lower.starts_with("https://") || lower.starts_with("mailto:") {
        Some(cleaned)
    } else {
        None
    }
}

/// `http:` links can't be opened (the app only opens https/mailto), so they are shown
/// as plain text with the URL visible instead of as dead links.
fn http_href(v: &str) -> Option<String> {
    let cleaned: String = v.chars().filter(|c| !c.is_control() && !c.is_whitespace()).collect();
    cleaned.to_ascii_lowercase().starts_with("http://").then_some(cleaned)
}

fn allowed_attrs(tag: &str, attrs: &[(String, String)]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (k, v) in attrs {
        match (tag, k.as_str()) {
            ("a", "href") => {
                if let Some(h) = safe_href(v) {
                    out.push(("href".into(), h));
                }
            }
            ("span" | "div", "data-type") if v == "inline-math" || v == "block-math" => out.push((k.clone(), v.clone())),
            ("span" | "div", "data-latex") if v.chars().count() <= 2000 => out.push((k.clone(), v.clone())),
            _ => {}
        }
    }
    if tag == "a" && out.iter().any(|(k, _)| k == "href") {
        out.push(("rel".into(), "noopener noreferrer".into()));
        out.push(("target".into(), "_blank".into()));
    }
    out
}

/// Sanitize untrusted HTML down to the allowlist. Unknown tags are removed but
/// their text kept; dangerous containers are removed with their content.
pub fn sanitize_html(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut drop_depth: Vec<String> = Vec::new();
    // Open allowed elements; an `a` with an http URL is a pseudo-entry that closes as " (URL)".
    let mut open: Vec<(String, Option<String>)> = Vec::new();
    let tokens = tokenize(html);
    // A dangerous container without a matching end tag drops only itself (review:
    // an unclosed `<textarea>` must not delete the rest of the entry).
    let closes: Vec<bool> = tokens
        .iter()
        .enumerate()
        .map(|(i, t)| match t {
            Token::Start { tag, .. } if DROP_WITH_CONTENT.contains(&tag.as_str()) && !DROP_VOID.contains(&tag.as_str()) => {
                let mut depth = 0i32;
                tokens[i + 1..].iter().any(|u| match u {
                    Token::Start { tag: t2, .. } if t2 == tag => {
                        depth += 1;
                        false
                    }
                    Token::End { tag: t2 } if t2 == tag => {
                        if depth == 0 {
                            true
                        } else {
                            depth -= 1;
                            false
                        }
                    }
                    _ => false,
                })
            }
            _ => false,
        })
        .collect();
    let close_open = |out: &mut String, entry: (String, Option<String>)| match entry {
        (_, Some(url)) => out.push_str(&format!(" ({})", escape_text(&url))),
        (t, None) => out.push_str(&format!("</{t}>")),
    };
    for (i, t) in tokens.iter().cloned().enumerate() {
        match t {
            Token::Start { tag, attrs } => {
                if !drop_depth.is_empty() {
                    if DROP_WITH_CONTENT.contains(&tag.as_str()) && closes[i] {
                        drop_depth.push(tag);
                    }
                    continue;
                }
                if DROP_WITH_CONTENT.contains(&tag.as_str()) {
                    if closes[i] {
                        drop_depth.push(tag);
                    }
                    continue;
                }
                if !ALLOWED.contains(&tag.as_str()) {
                    continue;
                }
                if tag == "a" {
                    if let Some(url) = attrs.iter().find(|(k, _)| k == "href").and_then(|(_, v)| http_href(v)) {
                        open.push((tag, Some(url)));
                        continue;
                    }
                }
                out.push('<');
                out.push_str(&tag);
                for (k, v) in allowed_attrs(&tag, &attrs) {
                    out.push_str(&format!(" {k}=\"{}\"", escape_attr(&v)));
                }
                out.push('>');
                if !VOID.contains(&tag.as_str()) {
                    open.push((tag, None));
                }
            }
            Token::End { tag } => {
                if let Some(top) = drop_depth.last() {
                    if *top == tag {
                        drop_depth.pop();
                    }
                    continue;
                }
                if ALLOWED.contains(&tag.as_str()) && !VOID.contains(&tag.as_str()) {
                    if let Some(pos) = open.iter().rposition(|o| o.0 == tag) {
                        // Close anything left open inside it to keep the output well-formed.
                        while open.len() > pos {
                            let e = open.pop().unwrap();
                            close_open(&mut out, e);
                        }
                    }
                }
            }
            Token::Text(s) => {
                if drop_depth.is_empty() {
                    out.push_str(&escape_text(&s));
                }
            }
        }
    }
    while let Some(e) = open.pop() {
        close_open(&mut out, e);
    }
    out
}

/// Plain-text rendering (search, duplicate keys, fallback display).
pub fn to_plain_text(html: &str) -> String {
    let mut out = String::new();
    for t in tokenize(&sanitize_html(html)) {
        match t {
            Token::Start { tag, attrs } => {
                if BLOCK.contains(&tag.as_str()) && !out.ends_with('\n') && !out.is_empty() {
                    out.push('\n');
                }
                if tag == "li" {
                    out.push_str("• ");
                }
                if let Some((_, latex)) = attrs.iter().find(|(k, _)| k == "data-latex") {
                    out.push_str(latex);
                }
            }
            Token::End { tag } => {
                if BLOCK.contains(&tag.as_str()) && !out.ends_with('\n') {
                    out.push('\n');
                }
            }
            Token::Text(s) => out.push_str(&s),
        }
    }
    let lines: Vec<String> = out.lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|l| !l.is_empty()).collect();
    lines.join("\n")
}

/// Escape Markdown syntax in a text run so exported text renders literally.
pub fn escape_markdown(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if matches!(c, '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' | '|' | '$') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Escape characters that would start a Markdown block at the beginning of a line.
pub fn escape_line_start(line: &str) -> String {
    let trimmed = line.trim_start();
    let lead = &line[..line.len() - trimmed.len()];
    if trimmed.starts_with('#') || trimmed.starts_with("- ") || trimmed.starts_with("+ ") || trimmed.starts_with("= ") {
        return format!("{lead}\\{trimmed}");
    }
    // "1. text" would become an ordered list.
    let digits: String = trimmed.chars().take_while(|c| c.is_ascii_digit()).collect();
    if !digits.is_empty() && trimmed[digits.len()..].starts_with(". ") {
        return format!("{lead}{digits}\\{}", &trimmed[digits.len()..]);
    }
    line.to_string()
}

/// Convert sanitized HTML to Markdown.
pub fn to_markdown(html: &str) -> String {
    let mut out = String::new();
    let mut list: Vec<(String, usize)> = Vec::new(); // (ul|ol, counter)
    let mut href: Vec<Option<String>> = Vec::new();
    let mut in_pre = false;
    let mut quote = 0usize;
    let mut skip_text = 0usize; // inside math nodes (rendered from data-latex)
    let newline = |out: &mut String, quote: usize| {
        if !out.ends_with('\n') && !out.is_empty() {
            out.push('\n');
        }
        for _ in 0..quote {
            out.push_str("> ");
        }
    };
    for t in tokenize(&sanitize_html(html)) {
        match t {
            Token::Start { tag, attrs } => match tag.as_str() {
                "p" | "div" if attrs.iter().any(|(k, v)| k == "data-type" && v == "block-math") => {
                    let latex = attrs.iter().find(|(k, _)| k == "data-latex").map(|(_, v)| v.clone()).unwrap_or_default();
                    newline(&mut out, quote);
                    out.push_str(&format!("$$\n{latex}\n$$\n"));
                    skip_text += 1;
                }
                "span" if attrs.iter().any(|(k, v)| k == "data-type" && v == "inline-math") => {
                    let latex = attrs.iter().find(|(k, _)| k == "data-latex").map(|(_, v)| v.clone()).unwrap_or_default();
                    out.push_str(&format!("${latex}$"));
                    skip_text += 1;
                }
                "p" | "div" => newline(&mut out, quote),
                "h2" => {
                    newline(&mut out, quote);
                    out.push_str("## ");
                }
                "h3" | "h4" => {
                    newline(&mut out, quote);
                    out.push_str("### ");
                }
                "strong" | "b" => out.push_str("**"),
                "em" | "i" => out.push('*'),
                "s" => out.push_str("~~"),
                "code" if !in_pre => out.push('`'),
                "pre" => {
                    newline(&mut out, quote);
                    out.push_str("```\n");
                    in_pre = true;
                }
                "blockquote" => {
                    quote += 1;
                    newline(&mut out, quote);
                }
                "ul" => list.push(("ul".into(), 0)),
                "ol" => list.push(("ol".into(), 0)),
                "li" => {
                    newline(&mut out, quote);
                    let depth = list.len().saturating_sub(1);
                    out.push_str(&"  ".repeat(depth));
                    if let Some(l) = list.last_mut() {
                        l.1 += 1;
                        if l.0 == "ol" {
                            out.push_str(&format!("{}. ", l.1));
                        } else {
                            out.push_str("- ");
                        }
                    } else {
                        out.push_str("- ");
                    }
                }
                "a" => {
                    out.push('[');
                    href.push(attrs.iter().find(|(k, _)| k == "href").map(|(_, v)| v.clone()));
                }
                "br" => {
                    out.push_str("  ");
                    newline(&mut out, quote);
                }
                "hr" => {
                    newline(&mut out, quote);
                    out.push_str("---\n");
                }
                _ => {}
            },
            Token::End { tag } => match tag.as_str() {
                "span" | "p" | "div" if skip_text > 0 => {
                    skip_text -= 1;
                    if tag != "span" {
                        out.push('\n');
                    }
                }
                "p" | "div" | "h2" | "h3" | "h4" => out.push_str("\n\n"),
                "strong" | "b" => out.push_str("**"),
                "em" | "i" => out.push('*'),
                "s" => out.push_str("~~"),
                "code" if !in_pre => out.push('`'),
                "pre" => {
                    if !out.ends_with('\n') {
                        out.push('\n');
                    }
                    out.push_str("```\n\n");
                    in_pre = false;
                }
                "blockquote" => {
                    quote = quote.saturating_sub(1);
                    out.push('\n');
                }
                "ul" | "ol" => {
                    list.pop();
                    if list.is_empty() {
                        out.push('\n');
                    }
                }
                "a" => {
                    out.push(']');
                    match href.pop().flatten() {
                        Some(h) => out.push_str(&format!("({})", h.replace(')', "%29").replace(' ', "%20"))),
                        None => {}
                    }
                }
                _ => {}
            },
            Token::Text(s) => {
                if skip_text > 0 {
                    continue;
                }
                if in_pre {
                    out.push_str(&s.replace("```", "`\u{200b}``"));
                } else {
                    let collapsed = s.split_whitespace().collect::<Vec<_>>().join(" ");
                    let leading = s.starts_with(char::is_whitespace) && !out.ends_with(' ') && !out.ends_with('\n');
                    let trailing = s.ends_with(char::is_whitespace) && !collapsed.is_empty();
                    if leading {
                        out.push(' ');
                    }
                    let at_line_start = out.is_empty() || out.ends_with('\n') || out.ends_with("> ");
                    let esc = escape_markdown(&collapsed);
                    out.push_str(&if at_line_start { escape_line_start(&esc) } else { esc });
                    if trailing {
                        out.push(' ');
                    }
                }
            }
        }
    }
    // Normalize blank lines.
    let mut cleaned = String::new();
    let mut blank = 0;
    for line in out.lines() {
        let l = line.trim_end();
        if l.is_empty() {
            blank += 1;
            if blank > 1 {
                continue;
            }
        } else {
            blank = 0;
        }
        cleaned.push_str(l);
        cleaned.push('\n');
    }
    cleaned.trim().to_string()
}

/// Convert light Markdown / plain text (AI output) to safe HTML paragraphs and lists.
pub fn markdown_to_html(md: &str) -> String {
    fn inline(s: &str) -> String {
        // Escape first, then apply **bold**, *italic* and `code` on the escaped text.
        let e = escape_text(s);
        let mut out = String::new();
        let mut rest = e.as_str();
        while !rest.is_empty() {
            if let Some(stripped) = rest.strip_prefix("**") {
                if let Some(end) = stripped.find("**") {
                    out.push_str(&format!("<strong>{}</strong>", &stripped[..end]));
                    rest = &stripped[end + 2..];
                    continue;
                }
            }
            if let Some(stripped) = rest.strip_prefix('`') {
                if let Some(end) = stripped.find('`') {
                    out.push_str(&format!("<code>{}</code>", &stripped[..end]));
                    rest = &stripped[end + 1..];
                    continue;
                }
            }
            if let Some(stripped) = rest.strip_prefix('*') {
                if let Some(end) = stripped.find('*') {
                    if end > 0 {
                        out.push_str(&format!("<em>{}</em>", &stripped[..end]));
                        rest = &stripped[end + 1..];
                        continue;
                    }
                }
            }
            let c = rest.chars().next().unwrap();
            out.push(c);
            rest = &rest[c.len_utf8()..];
        }
        out
    }
    let mut html = String::new();
    let mut list: Option<&str> = None;
    let mut para: Vec<String> = Vec::new();
    let flush_para = |html: &mut String, para: &mut Vec<String>| {
        if !para.is_empty() {
            html.push_str(&format!("<p>{}</p>", para.iter().map(|l| inline(l)).collect::<Vec<_>>().join("<br>")));
            para.clear();
        }
    };
    for raw in md.lines() {
        let line = raw.trim_end();
        let t = line.trim_start();
        let bullet = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")).or_else(|| t.strip_prefix("• "));
        let numbered = {
            let d: String = t.chars().take_while(|c| c.is_ascii_digit()).collect();
            if !d.is_empty() { t[d.len()..].strip_prefix(". ") } else { None }
        };
        if let Some(item) = bullet {
            flush_para(&mut html, &mut para);
            if list != Some("ul") {
                if let Some(l) = list {
                    html.push_str(&format!("</{l}>"));
                }
                html.push_str("<ul>");
                list = Some("ul");
            }
            html.push_str(&format!("<li>{}</li>", inline(item)));
        } else if let Some(item) = numbered {
            flush_para(&mut html, &mut para);
            if list != Some("ol") {
                if let Some(l) = list {
                    html.push_str(&format!("</{l}>"));
                }
                html.push_str("<ol>");
                list = Some("ol");
            }
            html.push_str(&format!("<li>{}</li>", inline(item)));
        } else {
            if let Some(l) = list.take() {
                html.push_str(&format!("</{l}>"));
            }
            if t.is_empty() {
                flush_para(&mut html, &mut para);
            } else if let Some(h) = t.strip_prefix("## ").or_else(|| t.strip_prefix("### ")).or_else(|| t.strip_prefix("# ")) {
                flush_para(&mut html, &mut para);
                html.push_str(&format!("<h3>{}</h3>", inline(h)));
            } else {
                para.push(t.to_string());
            }
        }
    }
    if let Some(l) = list {
        html.push_str(&format!("</{l}>"));
    }
    flush_para(&mut html, &mut para);
    sanitize_html(&html)
}

/// Escape plain text into a single HTML paragraph block (keeps line breaks).
pub fn text_to_html(text: &str) -> String {
    text.split("\n\n")
        .map(|p| p.trim())
        .filter(|p| !p.is_empty())
        .map(|p| format!("<p>{}</p>", p.lines().map(escape_text).collect::<Vec<_>>().join("<br>")))
        .collect()
}

/// Normalized duplicate key: lowercase, alphanumerics only, single spaces.
pub fn normalize_key(title: &str, body_text: &str) -> String {
    let norm = |s: &str| -> String {
        s.to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
    };
    let body: String = norm(body_text).chars().take(600).collect();
    format!("{}|{}", norm(title), body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_script_and_event_handlers() {
        let out = sanitize_html(r#"<p onclick="alert(1)">Hi<script>alert('x')</script></p><img src=x onerror=alert(1)>"#);
        assert_eq!(out, "<p>Hi</p>");
    }

    #[test]
    fn neutralizes_dangerous_urls() {
        for href in ["javascript:alert(1)", " JaVaScRiPt:alert(1)", "java&#x09;script:alert(1)", "data:text/html,<script>", "vbscript:x"] {
            let out = sanitize_html(&format!(r#"<a href="{href}">x</a>"#));
            assert!(!out.to_lowercase().contains("href"), "{href} -> {out}");
            assert!(out.contains(">x</a>"));
        }
        let ok = sanitize_html(r#"<a href="https://example.org/a?b=1&amp;c=2">x</a>"#);
        assert!(ok.contains(r#"href="https://example.org/a?b=1&amp;c=2""#), "{ok}");
        assert!(ok.contains("noopener"));
    }

    #[test]
    fn drops_svg_iframe_style_with_content() {
        let out = sanitize_html(r#"<svg><script>x</script><a xlink:href="javascript:1">y</a></svg><iframe src="https://e.vil">z</iframe><style>p{}</style><p>ok</p>"#);
        assert_eq!(out, "<p>ok</p>");
    }

    #[test]
    fn keeps_allowed_structure_and_math() {
        let input = r#"<h2>Title</h2><ul><li><strong>A</strong> &amp; <em>B</em></li></ul><p><span data-type="inline-math" data-latex="x^2" class="evil">x²</span></p>"#;
        let out = sanitize_html(input);
        assert!(out.contains("<h2>Title</h2>"));
        assert!(out.contains("<li><strong>A</strong> &amp; <em>B</em></li>"));
        assert!(out.contains(r#"<span data-type="inline-math" data-latex="x^2">"#));
        assert!(!out.contains("class"));
    }

    #[test]
    fn attribute_breakout_is_escaped() {
        let out = sanitize_html(r#"<span data-type="inline-math" data-latex='"><script>alert(1)</script>'>m</span>"#);
        assert!(!out.contains("<script"), "{out}");
        assert!(out.contains("&quot;&gt;&lt;script&gt;"));
    }

    #[test]
    fn unclosed_and_misnested_tags_are_balanced() {
        let out = sanitize_html("<p><strong>bold<em>both</p>after");
        assert_eq!(out, "<p><strong>bold<em>both</em></strong></p>after");
        assert_eq!(sanitize_html("a < b and c > d"), "a &lt; b and c &gt; d");
    }

    #[test]
    fn plain_text_and_markdown() {
        let html = "<h2>WACC</h2><p>The <strong>weighted</strong> average cost of capital.</p><ul><li>debt</li><li>equity</li></ul>";
        assert_eq!(to_plain_text(html), "WACC\nThe weighted average cost of capital.\n• debt\n• equity");
        let md = to_markdown(html);
        assert_eq!(md, "## WACC\n\nThe **weighted** average cost of capital.\n\n- debt\n- equity");
    }

    #[test]
    fn markdown_escapes_syntax_in_text() {
        let md = to_markdown("<p># not a heading *and* 1. not a list [link](x)</p><p>2. also not</p>");
        assert!(md.starts_with("\\# not a heading \\*and\\* 1. not a list \\[link\\](x)"), "{md}");
        assert!(md.contains("2\\. also not"), "{md}");
        let link = to_markdown(r#"<p><a href="https://e.org/a b)">see</a></p>"#);
        assert_eq!(link, "[see](https://e.org/ab%29)");
    }

    #[test]
    fn markdown_math_and_code() {
        let md = to_markdown(r#"<p>Area <span data-type="inline-math" data-latex="\pi r^2">πr²</span></p><pre><code>let x = 1;</code></pre>"#);
        assert!(md.contains("Area $\\pi r^2$"), "{md}");
        assert!(md.contains("```\nlet x = 1;\n```"), "{md}");
    }

    #[test]
    fn markdown_to_html_is_safe() {
        let html = markdown_to_html("**Def.** <script>x</script>\n\n- one\n- two\n\n1. first");
        assert!(html.contains("<strong>Def.</strong> &lt;script&gt;x&lt;/script&gt;"), "{html}");
        assert!(html.contains("<ul><li>one</li><li>two</li></ul>"));
        assert!(html.contains("<ol><li>first</li></ol>"));
    }

    #[test]
    fn normalized_key_ignores_case_and_punctuation() {
        assert_eq!(normalize_key("WACC:", "The cost, of capital!"), normalize_key("wacc", "the cost of   capital"));
        assert_ne!(normalize_key("WACC", "a"), normalize_key("WACC", "b"));
    }

    /// Review (sanitizer lows): an unclosed or self-closing "drop" tag must remove only
    /// that element, never the rest of the entry.
    #[test]
    fn unclosed_and_self_closing_drop_tags_do_not_swallow_the_body() {
        for (html, kept) in [
            (r#"<p>before</p><embed src="x"><p>after</p>"#, "after"),
            (r#"<p>a</p><svg/><p>b</p>"#, "b"),
            (r#"<p>a</p><textarea><p>still here</p>"#, "still here"),
            (r#"<p>x</p><iframe src="https://e.vil"/><p>y</p>"#, "y"),
        ] {
            let out = sanitize_html(html);
            assert!(out.contains(kept), "{html} -> {out}");
            assert!(!out.contains("<embed") && !out.contains("<svg") && !out.contains("<iframe") && !out.contains("<textarea"), "{out}");
        }
        // Properly closed containers still drop their content.
        let out = sanitize_html("<script>alert(1)</script><p>c</p><svg><script>x</script></svg><p>d</p>");
        assert!(!out.contains("alert") && !out.contains(">x<") && out.contains("c") && out.contains("d"), "{out}");
    }

    /// Review (sanitizer lows): http links are not clickable (the opener only allows
    /// https/mailto), so they render as plain text with the URL visible.
    #[test]
    fn http_links_become_visible_text() {
        let out = sanitize_html(r#"<p>See <a href="http://example.org/x">the site</a>.</p>"#);
        assert!(!out.contains("<a"), "{out}");
        assert!(out.contains("the site") && out.contains("http://example.org/x"), "{out}");
        let ok = sanitize_html(r#"<a href="https://example.org">s</a>"#);
        assert!(ok.contains(r#"href="https://example.org""#), "{ok}");
    }
}

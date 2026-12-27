//! From nodes to Markdown. Held code and finished parts are numbers between two marks until the end.
use super::{
    address,
    entities::entity,
    media, read,
    scan::{El, Held, Node, Val},
};
use std::collections::HashMap;

pub const MARK: char = '\u{1}';
/// A line break where text has to stay on one line.
pub const BREAK: char = '\u{2}';

pub struct Render<'r, 'a> {
    pub held: Vec<Held>,
    pub imports: HashMap<String, String>,
    pub base: &'r str,
    pub include: &'r dyn Fn(&str) -> Option<&'a str>,
    pub deep: usize,
    /// Of the figure around.
    pub caption: String,
    /// The figure shows one medium, so its caption belongs to it.
    pub single: bool,
    pub refused: Vec<String>,
}

fn join(s: &str) -> String {
    let gap = |c: char| c.is_whitespace() || c == BREAK;
    s.split(gap)
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}
/// Takes away what all lines are indented by.
fn dedent(s: &str) -> String {
    let ws = |l: &str| l.len() - l.trim_start_matches([' ', '\t']).len();
    let lines = || s.lines().skip_while(|l| l.trim().is_empty());
    let least = lines()
        .filter(|l| !l.trim().is_empty())
        .map(ws)
        .min()
        .unwrap_or(0);
    let mut out = String::with_capacity(s.len());
    for line in lines() {
        out += line.get(least..).unwrap_or_default().trim_end();
        out.push('\n')
    }
    out.truncate(out.trim_end().len());
    out
}
fn indented(s: &str, by: usize, first: bool) -> String {
    let pad = " ".repeat(by.min(60));
    let mut out = String::with_capacity(s.len());
    for (i, line) in s.lines().enumerate() {
        if i > 0 {
            out.push('\n')
        }
        if !line.is_empty() && (i > 0 || first) {
            out += &pad
        }
        out += line
    }
    out
}
/// A block in the place of its element.
fn block(s: &str, el: &El, cell: bool) -> String {
    if cell {
        return format!("{BREAK}{}{BREAK}", s.trim());
    }
    let s = dedent(s);
    let after = " ".repeat(el.indent.min(60));
    if el.marked {
        return format!("{}\n\n{after}", indented(&s, el.indent, false));
    }
    format!("\n\n{}\n\n{after}", indented(&s, el.indent, true))
}
fn wrap(mark: &str, s: &str) -> String {
    let inner = s.trim();
    if inner.is_empty() || inner.contains("\n\n") {
        return s.into();
    }
    let bare;
    let inner = if inner.contains(mark) {
        if mark == "*" {
            return s.into();
        }
        bare = inner.replace("**", "");
        bare.trim()
    } else {
        inner
    };
    let lead = if s.starts_with(char::is_whitespace) {
        " "
    } else {
        ""
    };
    let tail = if s.ends_with(char::is_whitespace) {
        " "
    } else {
        ""
    };
    format!("{lead}{mark}{}{mark}{tail}", join(inner))
}

/// `Universe.DataStoresViewer.Label` names what the site shows as "Data Stores Viewer".
fn key_words(key: &str) -> String {
    let name = key
        .trim_end_matches(".Label")
        .rsplit('.')
        .next()
        .unwrap_or(key);
    let mut out = String::new();
    for c in name.chars() {
        if c.is_uppercase() && !out.is_empty() {
            out.push(' ')
        }
        out.push(c)
    }
    out
}

impl Render<'_, '_> {
    pub fn page(&mut self, nodes: &[Node]) -> String {
        self.many(nodes, false)
    }
    fn hold(&mut self, h: Held) -> String {
        self.held.push(h);
        format!("{MARK}{}{MARK}", self.held.len() - 1)
    }
    fn many(&mut self, nodes: &[Node], cell: bool) -> String {
        let mut out = String::new();
        for node in nodes {
            match node {
                Node::Text(t) if cell => out += &t.replace('\n', " "),
                Node::Text(t) => out += t,
                Node::Held(n) if cell && matches!(self.held[*n], Held::Fence(_)) => {
                    let Held::Fence(code) = &self.held[*n] else {
                        continue;
                    };
                    let lines: Vec<_> = code.lines().skip(1).collect();
                    let code = join(&lines[..lines.len().saturating_sub(1)].join(" "));
                    out += &self.hold(Held::Code(format!("`{code}`")))
                }
                Node::Held(n) => out += &format!("{MARK}{n}{MARK}"),
                Node::El(el) => out += &self.element(el, cell || el.row),
            }
        }
        out
    }
    fn element(&mut self, el: &El, cell: bool) -> String {
        match el.name {
            "style" | "script" | "svg" | "source" | "track" | "path" | "input" | "col"
            | "colgroup" | "meta" | "UseStudioButton" | "Icon" => String::new(),
            "img" | "RawImg" | "video" | "audio" | "iframe" | "CardMedia" => self.media(el, cell),
            "figure" => {
                let mut media = 0;
                let mut words = String::new();
                self.figure(&el.kids, &mut media, &mut words);
                let words = media::alt(&super::plain(&words));
                let outer = std::mem::replace(&mut self.caption, words);
                let single = std::mem::replace(&mut self.single, media == 1);
                let s = self.many(&el.kids, cell);
                self.caption = outer;
                self.single = single;
                block(&s, el, cell)
            }
            "wbr" => String::new(),
            "br" if cell => BREAK.into(),
            "br" => "\n".into(),
            "hr" => block("---", el, cell),
            "" | "span" | "u" | "small" | "font" | "big" | "mark" | "abbr" | "label" | "s"
            | "tbody" => self.many(&el.kids, cell),
            "b" | "strong" => {
                let s = self.many(&el.kids, cell);
                wrap("**", &s)
            }
            "i" | "em" | "var" => {
                let s = self.many(&el.kids, cell);
                wrap("*", &s)
            }
            "code" | "kbd" | "tt" | "samp" | "KeyboardInput" => self.code(el),
            "sup" | "sub" => {
                let s = self.many(&el.kids, true);
                let up = el.name == "sup";
                let small = |c: char| match c {
                    '1' if up => Some('\u{b9}'),
                    '2' if up => Some('\u{b2}'),
                    '3' if up => Some('\u{b3}'),
                    '0'..='9' => char::from_u32(if up { 0x2070 } else { 0x2080 } + c as u32 - 48),
                    _ => None,
                };
                s.trim()
                    .chars()
                    .map(small)
                    .collect::<Option<String>>()
                    .unwrap_or(s)
            }
            "a" | "Link" | "Button" | "button" | "LinkCard" => self.link(el, cell),
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => self.heading(el, el.name, cell),
            "Typography" => {
                let level = |v: Option<&str>| {
                    v.filter(|v| v.len() == 2 && v.starts_with('h'))
                        .map(String::from)
                };
                match level(el.text("component")).or_else(|| level(el.text("variant"))) {
                    Some(h) => self.heading(el, &h, cell),
                    None if el.text("component") == Some("span") => self.many(&el.kids, cell),
                    None => {
                        let s = self.many(&el.kids, cell);
                        block(&s, el, cell)
                    }
                }
            }
            "summary" | "AccordionSummary" | "AlertTitle" | "dt" | "caption" => {
                let s = self.many(&el.kids, true);
                block(&wrap("**", s.trim().trim_start_matches('#')), el, cell)
            }
            "figcaption" => {
                let s = self.many(&el.kids, true);
                let s = s.trim();
                let s = if s.contains(['*', '_']) {
                    s.to_owned()
                } else {
                    wrap("*", s)
                };
                block(&s, el, cell)
            }
            "ul" | "ol" | "menu" => {
                let s = self.list(el, cell);
                block(&s, el, cell)
            }
            "li" => {
                let s = self.many(&el.kids, cell);
                let s = if cell {
                    format!("\u{2022} {}", s.trim_matches(BREAK))
                } else {
                    format!("- {}", indented(&dedent(&s), 2, false))
                };
                block(&s, el, cell)
            }
            "table" | "Table" | "TableContainer" => self.table(el, cell),
            "Alert" => {
                let kind = match el.text("severity") {
                    Some("warning") => "WARNING",
                    Some("error") => "ERROR",
                    Some("success") => "SUCCESS",
                    _ => "INFO",
                };
                let s = self.many(&el.kids, cell);
                self.quote(kind, &s, el, cell)
            }
            "blockquote" => {
                let s = self.many(&el.kids, cell);
                self.quote("", &s, el, cell)
            }
            "pre" => {
                let s = self.many(&el.kids, false);
                if cell || s.contains(MARK) || s.trim().is_empty() {
                    return block(&s, el, cell);
                }
                let mut text = String::new();
                plain(&s, &mut text);
                let held = self.hold(Held::Fence(format!(
                    "```text\n{}\n```",
                    text.trim_matches('\n')
                )));
                block(&held, el, cell)
            }
            "Chip" => match el.text("label") {
                Some(s) => wrap("**", s),
                None => String::new(),
            },
            "ColorSwatch" => {
                let value = el.text("value").unwrap_or_default().to_owned();
                self.hold(Held::Code(format!("`{value}`")))
            }
            "Translation" => key_words(el.text("keyName").unwrap_or_default()),
            "StepLabel" | "Step" => {
                let mut s = self.many(&el.kids, cell);
                if let Some(more) = el.text("optional") {
                    s = format!("{}\n\n{more}", s.trim_end())
                }
                block(&s, el, cell)
            }
            "Placement" => {
                let mut s = format!("{}\n\n", self.media(el, true));
                for (key, label) in [
                    ("location", "Placement location"),
                    ("reward", "Reward type"),
                    ("rewardType", "Reward type"),
                    ("highlights", "Key highlights"),
                ] {
                    let value = self.prop(el, key);
                    if !value.is_empty() {
                        s += &format!("- **{label}:** {}\n", join(&value))
                    }
                }
                block(&s, el, cell)
            }
            "DetailField" => {
                let (label, value) = (self.prop(el, "label"), self.prop(el, "value"));
                block(&format!("**{}:** {}", label.trim(), value.trim()), el, cell)
            }
            "BrowseSampleCard" => {
                let s = format!(
                    "[{}]({})\n\n{}",
                    el.text("title").unwrap_or("Open the sample"),
                    address(el.text("href").unwrap_or_default(), self.base),
                    el.text("description").unwrap_or_default()
                );
                block(&s, el, cell)
            }
            name => {
                if let Some(s) = self.part(el, name) {
                    return block(&s, el, cell);
                }
                let mut s = String::new();
                if name.starts_with(|c: char| c.is_ascii_uppercase()) {
                    for key in ["overline", "title", "label", "heading"] {
                        let value = self.prop(el, key);
                        if !value.trim().is_empty() {
                            s += &format!("{}\n\n", wrap("**", &value))
                        }
                    }
                    for key in ["description", "text", "subtitle", "caption", "body"] {
                        let value = self.prop(el, key);
                        if !value.trim().is_empty() {
                            s += &format!("{value}\n\n")
                        }
                    }
                }
                let own = |v: &&str| media::media(v, self.base).is_some();
                if name.starts_with(|c: char| c.is_ascii_uppercase())
                    && el.text("src").filter(own).is_some()
                {
                    s += &format!("{}\n\n", self.media(el, true))
                }
                let kids = self.many(&el.kids, cell);
                if s.is_empty() {
                    s = kids
                } else {
                    s += &dedent(&kids)
                }
                block(&s, el, cell)
            }
        }
    }
    fn prop(&mut self, el: &El, name: &str) -> String {
        match el.attrs.iter().find(|(n, _)| *n == name) {
            Some((_, Val::Str(s))) => s.clone(),
            Some((_, Val::Nodes(nodes))) => self.many(nodes, true).trim().to_owned(),
            _ => String::new(),
        }
    }
    /// The text of a page part that this page imports.
    fn part(&mut self, el: &El, name: &str) -> Option<String> {
        if self.deep == 0 {
            return None;
        }
        let path = address(self.imports.get(name)?, self.base);
        let path = path.strip_prefix(super::DOCS)?.trim_matches('/').to_owned();
        let source = (self.include)(&path)?;
        let props = el.attrs.iter().filter_map(|(n, v)| match v {
            Val::Str(s) => Some((n.to_string(), s.clone())),
            _ => None,
        });
        let page = read(source, &path, self.include, &props.collect(), self.deep - 1);
        Some(self.hold(Held::Done(page.text)))
    }
    fn media(&mut self, el: &El, cell: bool) -> String {
        let inner = el.kids.iter().filter_map(|k| match k {
            Node::El(e) if e.name == "source" => e.text("src"),
            _ => None,
        });
        let sources: Vec<_> = el
            .text("src")
            .into_iter()
            .chain(inner)
            .filter(|s| !s.trim().is_empty())
            .collect();
        let mut words = String::new();
        plain(el.text("alt").unwrap_or_default(), &mut words);
        let words = media::alt(&words);
        if let Some(url) = sources.iter().find_map(|s| media::media(s, self.base)) {
            // The caption stands below anyway, so words that only repeat it are left out.
            let named = !self.caption.is_empty()
                && if words.is_empty() {
                    self.single
                } else {
                    media::same(&words, &self.caption)
                };
            let shown = if named {
                format!("![]({url}{})", media::NAMED)
            } else {
                format!("![{words}]({url})")
            };
            let film = matches!(el.name, "video" | "audio" | "iframe");
            return if film && !cell {
                block(&shown, el, cell)
            } else {
                shown
            };
        }
        self.refused.extend(sources.iter().map(|s| s.to_string()));
        words
    }
    /// How many media a figure shows, and what its caption says.
    fn figure(&self, nodes: &[Node], media: &mut usize, words: &mut String) {
        for node in nodes {
            let Node::El(el) = node else { continue };
            match el.name {
                "img" | "RawImg" | "video" | "audio" | "iframe" | "CardMedia" => *media += 1,
                "figcaption" => self.caption(&el.kids, words),
                _ => self.figure(&el.kids, media, words),
            }
        }
    }
    fn caption(&self, nodes: &[Node], out: &mut String) {
        for node in nodes {
            match node {
                Node::Text(t) => plain(t, out),
                Node::Held(n) => {
                    if let Held::Code(c) = &self.held[*n] {
                        *out += c
                    }
                }
                Node::El(el) if el.name == "br" => out.push(' '),
                Node::El(el) => self.caption(&el.kids, out),
            }
        }
    }
    fn code(&mut self, el: &El) -> String {
        let mut text = String::new();
        self.raw(&el.kids, &mut text);
        let text = join(&text);
        if text.is_empty() {
            return text;
        }
        if text.contains("](") {
            return text;
        }
        let code = match text.contains('`') {
            true => format!("`` {text} ``"),
            false => format!("`{text}`"),
        };
        self.hold(Held::Code(code))
    }
    fn raw(&self, nodes: &[Node], out: &mut String) {
        for node in nodes {
            match node {
                Node::Text(t) => plain(t, out),
                Node::Held(n) => match &self.held[*n] {
                    Held::Code(s) => *out += s.trim_matches('`'),
                    Held::Fence(s) | Held::Done(s) => *out += s,
                },
                Node::El(el) if el.name == "br" => out.push(' '),
                Node::El(el) => self.raw(&el.kids, out),
            }
        }
    }
    fn link(&mut self, el: &El, cell: bool) -> String {
        let s = self.many(&el.kids, true);
        let label = join(&s);
        let own = el.name != "a";
        let link = match el.text("href") {
            // A button inside a link brings the link along.
            Some(href) if !label.is_empty() && !label.contains("](http") => {
                format!(
                    "[{}]({})",
                    label.trim_matches('#').trim(),
                    address(href, self.base)
                )
            }
            _ => label,
        };
        if own && !cell {
            return block(&link, el, cell);
        }
        let lead = if s.starts_with(' ') { " " } else { "" };
        let tail = if s.ends_with(' ') { " " } else { "" };
        format!("{lead}{link}{tail}")
    }
    fn heading(&mut self, el: &El, name: &str, cell: bool) -> String {
        let s = self.many(&el.kids, true);
        let s = join(s.trim().trim_matches('#'));
        if s.is_empty() || s.starts_with("![") && s.ends_with(')') && !s.contains(") ") {
            return block(&s, el, cell);
        }
        if cell || el.indent > 0 && el.marked {
            return block(&wrap("**", &s), el, cell);
        }
        let level = name[1..].parse::<usize>().unwrap_or(3).clamp(1, 6);
        block(
            &format!("{} {}", "#".repeat(level), s.replace("**", "")),
            el,
            cell,
        )
    }
    fn quote(&mut self, kind: &str, s: &str, el: &El, cell: bool) -> String {
        if cell {
            return block(s, el, cell);
        }
        let s = dedent(s);
        if s.is_empty() {
            return block("", el, cell);
        }
        let mut out = String::new();
        if !kind.is_empty() {
            out = format!("> [!{kind}]\n")
        }
        for line in s.lines() {
            out += if line.is_empty() { ">" } else { "> " };
            out += line;
            out.push('\n')
        }
        block(&out, el, cell)
    }
    fn list(&mut self, el: &El, cell: bool) -> String {
        let mut out = String::new();
        let mut n = 0;
        for kid in &el.kids {
            let item = match kid {
                Node::El(e) if e.name == "li" => &e.kids[..],
                Node::Text(t) if t.trim().is_empty() => continue,
                other => std::slice::from_ref(other),
            };
            let s = self.many(item, cell);
            if s.trim().is_empty() {
                continue;
            }
            n += 1;
            if cell {
                let s = s.trim_matches([BREAK, ' ', '\n']);
                out += &format!("\u{2022} {s}{BREAK}");
                continue;
            }
            let mark = if el.name == "ol" {
                format!("{n}. ")
            } else {
                "- ".into()
            };
            out += &mark;
            out += &indented(&dedent(&s), mark.len(), false);
            out.push('\n')
        }
        out
    }

    fn rows<'n, 'b>(nodes: &'n [Node<'b>], head: bool, out: &mut Vec<(bool, Vec<&'n El<'b>>)>) {
        for node in nodes {
            let Node::El(el) = node else { continue };
            match el.name {
                "tr" | "TableRow" => {
                    let cells = el.kids.iter().filter_map(|k| match k {
                        Node::El(e) if matches!(e.name, "td" | "th" | "TableCell") => Some(e),
                        _ => None,
                    });
                    out.push((head, cells.collect()))
                }
                "table" => {}
                name => Self::rows(&el.kids, head || matches!(name, "thead" | "TableHead"), out),
            }
        }
    }
    fn table(&mut self, el: &El, cell: bool) -> String {
        let mut rows = Vec::new();
        Self::rows(&el.kids, false, &mut rows);
        if rows.is_empty() {
            let s = self.many(&el.kids, cell);
            return block(&s, el, cell);
        }
        let tall = !cell
            && rows
                .iter()
                .any(|(_, r)| r.iter().any(|c| self.has_block(&c.kids)));
        let mut down: HashMap<usize, (usize, String)> = HashMap::new();
        let mut grid: Vec<(bool, Vec<String>)> = Vec::new();
        for (head, cells) in rows {
            let mut line = Vec::new();
            let head = head || (!cells.is_empty() && cells.iter().all(|c| c.name == "th"));
            let mut from_above = |line: &mut Vec<String>| {
                while let Some((left, text)) = down.get_mut(&line.len()).filter(|d| d.0 > 0) {
                    *left -= 1;
                    line.push(text.clone())
                }
            };
            let mut spans = Vec::new();
            for c in cells {
                from_above(&mut line);
                let text = self.many(&c.kids, !tall);
                let text = if tall {
                    dedent(&text)
                } else {
                    self.cell(&text)
                };
                let span = |n: &str| {
                    c.text(n)
                        .and_then(|v| v.parse::<usize>().ok())
                        .unwrap_or(1)
                        .clamp(1, 40)
                };
                spans.push((
                    line.len(),
                    span("rowspan").max(span("rowSpan")) - 1,
                    text.clone(),
                ));
                line.push(text);
                for _ in 1..span("colspan").max(span("colSpan")) {
                    line.push(String::new())
                }
            }
            from_above(&mut line);
            for (at, left, text) in spans {
                if left > 0 {
                    down.insert(at, (left, text));
                }
            }
            if line.iter().any(|c| !c.is_empty()) {
                grid.push((head, line))
            }
        }
        let width = grid.iter().map(|r| r.1.len()).max().unwrap_or(0);
        let used: Vec<usize> = (0..width)
            .filter(|i| {
                grid.iter()
                    .any(|r| r.1.get(*i).is_some_and(|c| !c.is_empty()))
            })
            .collect();
        let get = |r: &[String], i: usize| r.get(i).cloned().unwrap_or_default();
        let head = grid.first().filter(|r| r.0).map(|r| r.1.clone());
        let body = &grid[usize::from(head.is_some())..];
        let mut out = String::new();
        if tall || cell || (used.len() == 1 && head.is_none()) {
            // Code blocks do not fit into cells, so every row becomes a part of its own.
            for (_, row) in body {
                for &i in &used {
                    let (label, text) = (
                        head.as_ref().map(|h| get(h, i)).unwrap_or_default(),
                        get(row, i),
                    );
                    if text.is_empty() {
                        continue;
                    }
                    if !label.is_empty() {
                        out += &wrap("**", &join(&label));
                        out += if cell { " " } else { "\n\n" }
                    }
                    out += &text;
                    out += "\n\n"
                }
            }
            return block(&out, el, cell);
        }
        let mut line = |cells: Vec<String>| out += &format!("| {} |\n", cells.join(" | "));
        line(
            used.iter()
                .map(|&i| head.as_ref().map(|h| get(h, i)).unwrap_or_default())
                .collect(),
        );
        line(used.iter().map(|_| "---".into()).collect());
        for (_, row) in body {
            line(used.iter().map(|&i| get(row, i)).collect())
        }
        block(&out, el, cell)
    }
    fn has_block(&self, nodes: &[Node]) -> bool {
        nodes.iter().any(|n| match n {
            Node::Text(_) => false,
            Node::Held(n) => matches!(self.held[*n], Held::Fence(_)),
            Node::El(el) => matches!(el.name, "table" | "pre") || self.has_block(&el.kids),
        })
    }
    /// One line without a bare column sign, also in its code.
    fn cell(&mut self, s: &str) -> String {
        let mut out = String::new();
        let lines = s.split(BREAK).map(join).filter(|l| !l.is_empty());
        let s = lines.collect::<Vec<_>>().join("<br>");
        for (i, part) in s.split(MARK).enumerate() {
            if i % 2 == 0 {
                let mut before = ' ';
                for c in part.chars() {
                    if c == '|' && before != '\\' {
                        out.push('\\')
                    }
                    out.push(c);
                    before = c
                }
                continue;
            }
            let code = match part.parse::<usize>().ok().and_then(|n| self.held.get(n)) {
                Some(Held::Code(c)) if c.replace("\\|", "").contains('|') => {
                    c.replace("\\|", "|").replace('|', "\\|")
                }
                _ => {
                    out += &format!("{MARK}{part}{MARK}");
                    continue;
                }
            };
            out += &self.hold(Held::Code(code))
        }
        out
    }
}

/// Text for a place that knows no markup.
pub fn plain(s: &str, out: &mut String) {
    let mut rest = s;
    while let Some(i) = rest.find(['&', '\\']) {
        *out += &rest[..i];
        let next = rest[i + 1..].chars().next();
        if rest.as_bytes()[i] == b'\\' {
            if let Some(c) = next.filter(char::is_ascii_punctuation) {
                out.push(c);
                rest = &rest[i + 2..];
                continue;
            }
        } else if let Some((c, n)) = entity(&rest[i + 1..]) {
            *out += &c;
            rest = &rest[i + 1 + n..];
            continue;
        }
        *out += &rest[i..i + 1];
        rest = &rest[i + 1..]
    }
    *out += rest
}

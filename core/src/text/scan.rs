//! From page source to nodes. Every look ahead is counted, so broken input costs no more than a fixed
//! number of passes and then counts as text.
use std::{borrow::Cow, collections::HashMap};

#[derive(Debug, Clone)]
pub enum Node<'a> {
    Text(Cow<'a, str>),
    /// Inline code, a code block or finished text, by its number in `held`.
    Held(usize),
    El(El<'a>),
}
#[derive(Debug, Clone, Default)]
pub struct El<'a> {
    pub name: &'a str,
    pub attrs: Vec<(&'a str, Val<'a>)>,
    pub kids: Vec<Node<'a>>,
    /// Column where the text of its line begins, after a list marker.
    pub indent: usize,
    /// Directly behind a list marker.
    pub marked: bool,
    /// In a row of a Markdown table, where everything has to stay on one line.
    pub row: bool,
}
#[derive(Debug, Clone)]
pub enum Val<'a> {
    Str(String),
    Nodes(Vec<Node<'a>>),
    Other,
}
#[derive(Debug, Clone)]
pub enum Held {
    Code(String),
    /// A code block without its own indent.
    Fence(String),
    /// Text that is already clean.
    Done(String),
}
impl<'a> El<'a> {
    pub fn text(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find_map(|(n, v)| match v {
            Val::Str(s) if *n == name => Some(s.as_str()),
            _ => None,
        })
    }
}

enum Tok<'a> {
    Node(Node<'a>),
    Open(El<'a>),
    Close(&'a str),
}
/// Where a tag stands in its line decides what its text may do there.
#[derive(Default)]
struct Line {
    body: usize,
    indent: usize,
    marker: bool,
    row: bool,
}
impl Line {
    fn read(src: &str, i: usize) -> Self {
        let text = src[i..].lines().next().unwrap_or_default();
        let body = text.trim_start();
        let ws = text.len() - body.len();
        let marker = marker(body);
        Self {
            body: i + ws + marker,
            indent: columns(&text[..ws]) + marker,
            marker: marker > 0,
            row: body.starts_with('|') || (marker == 0 && body.contains(" | ")),
        }
    }
    fn place(&self, el: &mut El, i: usize) {
        el.indent = self.indent;
        el.marked = self.marker && i == self.body;
        el.row = self.row
    }
}
struct Tag<'a> {
    el: El<'a>,
    close: bool,
    alone: bool,
}
#[derive(Clone, Copy, PartialEq)]
enum Until {
    /// The bracket that opened it.
    Close(u8),
    Statement,
}

pub struct Scan<'a> {
    src: &'a str,
    b: &'a [u8],
    steps: usize,
    limit: usize,
    depth: usize,
    consts: HashMap<&'a str, String>,
    props: &'a HashMap<String, String>,
    base: &'a str,
    /// What was searched to the end and is not there.
    missing: Vec<String>,
    pub held: Vec<Held>,
    pub imports: HashMap<String, String>,
    /// How many bytes were program.
    pub program: usize,
}

const VOID: &[&str] = &[
    "img",
    "RawImg",
    "br",
    "hr",
    "input",
    "source",
    "col",
    "track",
    "meta",
    "wbr",
    "ColorSwatch",
    "Chip",
];
const HTML: &[&str] = &[
    "a",
    "abbr",
    "audio",
    "b",
    "big",
    "blockquote",
    "br",
    "button",
    "caption",
    "center",
    "code",
    "col",
    "colgroup",
    "dd",
    "details",
    "div",
    "dl",
    "dt",
    "em",
    "figcaption",
    "figure",
    "font",
    "footer",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "header",
    "hr",
    "i",
    "iframe",
    "img",
    "input",
    "kbd",
    "label",
    "li",
    "main",
    "mark",
    "nav",
    "ol",
    "p",
    "path",
    "pre",
    "s",
    "samp",
    "script",
    "section",
    "small",
    "source",
    "span",
    "strong",
    "style",
    "sub",
    "summary",
    "sup",
    "svg",
    "table",
    "tbody",
    "td",
    "tfoot",
    "th",
    "thead",
    "tr",
    "tt",
    "u",
    "ul",
    "var",
    "video",
];

fn word(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'$'
}
/// Only a name, such as `Array<Instance>` in prose.
fn bare(el: &El) -> bool {
    el.attrs.is_empty() && !el.name.is_empty() && !HTML.contains(&el.name)
}

impl<'a> Scan<'a> {
    pub fn new(src: &'a str, props: &'a HashMap<String, String>, base: &'a str) -> Self {
        Self {
            src,
            b: src.as_bytes(),
            steps: 0,
            limit: src.len() * 12 + 20_000,
            depth: 0,
            consts: HashMap::new(),
            props,
            base,
            missing: Vec::new(),
            held: Vec::new(),
            imports: HashMap::new(),
            program: 0,
        }
    }
    fn at(&self, i: usize) -> u8 {
        self.b.get(i).copied().unwrap_or(0)
    }
    /// Counts work. False once broken input used up all of it.
    fn step(&mut self, n: usize) -> bool {
        self.steps += n;
        self.steps < self.limit
    }
    fn find(&mut self, from: usize, what: &str) -> Option<usize> {
        if self.missing.iter().any(|m| m == what) {
            return None;
        }
        let found = self.src.get(from..)?.find(what);
        let ok = self.step(found.unwrap_or(self.src.len() - from) / 8 + 1);
        if found.is_none() {
            self.missing.push(what.into())
        }
        found.filter(|_| ok).map(|i| from + i)
    }
    fn space(&self, mut i: usize) -> usize {
        while self.at(i).is_ascii_whitespace() {
            i += 1
        }
        i
    }
    fn hold(&mut self, h: Held) -> Node<'a> {
        self.held.push(h);
        Node::Held(self.held.len() - 1)
    }

    // ---- Markdown level

    pub fn page(&mut self) -> Vec<Node<'a>> {
        let mut toks = Vec::new();
        let (mut i, mut from) = (0, 0);
        let mut line = Line::default();
        let n = self.b.len();
        macro_rules! take {
            ($end:expr, $($tok:expr),*) => {{
                let end = $end;
                if from < i {
                    toks.push(Tok::Node(Node::Text(Cow::Borrowed(&self.src[from..i]))))
                }
                $(toks.push($tok);)*
                i = end;
                from = end;
                continue
            }};
        }
        while i < n {
            if i == 0 || self.b[i - 1] == b'\n' {
                line = Line::read(self.src, i);
                let start = i + self.src[i..]
                    .bytes()
                    .take_while(|b| matches!(b, b' ' | b'\t'))
                    .count();
                if let Some((fence, end)) = self.fence(i, start) {
                    i = start;
                    let held = self.hold(Held::Fence(fence));
                    take!(end, Tok::Node(held))
                }
                if self.src[start..].starts_with("import ")
                    || self.src[start..].starts_with("export ")
                {
                    if let Some((kids, end)) = self.module(start) {
                        let el = El {
                            name: "div",
                            kids,
                            ..El::default()
                        };
                        take!(end, Tok::Node(Node::El(el)))
                    }
                }
            }
            match self.b[i] {
                b'\\' => {
                    i += 1;
                    if i < n {
                        i += self.src[i..].chars().next().map_or(1, char::len_utf8)
                    }
                }
                b'`' => {
                    let run = self.b[i..].iter().take_while(|b| **b == b'`').count();
                    match self.code(i, run) {
                        Some(end) => {
                            let held = self.hold(Held::Code(self.src[i..end].replace('\n', " ")));
                            take!(end, Tok::Node(held))
                        }
                        None => i += run,
                    }
                }
                b'$' => {
                    let close = self.b[i + 1..].iter().take(800).position(|b| *b == b'$');
                    let tex = close.map(|c| &self.src[i + 1..i + 1 + c]);
                    let tex = tex.filter(|t| {
                        self.at(i + 1 + t.len()) == b'$' && is_formula(t) && !t.contains("\n\n")
                    });
                    match tex {
                        Some(t) => {
                            let text = formula(&t.replace('\n', " "));
                            take!(i + t.len() + 2, Tok::Node(Node::Text(text.into())))
                        }
                        None => i += 1,
                    }
                }
                b'<' if self.src[i..].starts_with("<!--") => match self.find(i, "-->") {
                    Some(end) => take!(end + 3,),
                    None => i += 4,
                },
                b'<' => match self.tag(i) {
                    Some((mut tag, end)) => {
                        line.place(&mut tag.el, i);
                        let raw = matches!(tag.el.name, "style" | "script" | "svg") && !tag.alone;
                        if tag.close {
                            take!(end, Tok::Close(tag.el.name))
                        } else if raw {
                            let close = format!("</{}>", tag.el.name);
                            let end = self.find(end, &close).map_or(end, |e| e + close.len());
                            take!(end,)
                        } else if tag.alone || VOID.contains(&tag.el.name) {
                            take!(end, Tok::Node(Node::El(tag.el)))
                        } else if self.src[end..].starts_with("`</kbd>") {
                            // The key itself, not the start of code.
                            let held = self.hold(Held::Code("`` ` ``".into()));
                            take!(end + 7, Tok::Node(held))
                        }
                        take!(end, Tok::Open(tag.el))
                    }
                    None => i += 1,
                },
                b'{' => match self.expression(i) {
                    Some((nodes, end)) => {
                        let el = El {
                            kids: nodes,
                            ..El::default()
                        };
                        take!(end, Tok::Node(Node::El(el)))
                    }
                    None => i += 1,
                },
                _ => i += 1,
            }
        }
        if from < n {
            toks.push(Tok::Node(Node::Text(Cow::Borrowed(&self.src[from..]))))
        }
        tree(toks)
    }
    fn fence(&mut self, line: usize, start: usize) -> Option<(String, usize)> {
        let mark = self.at(start);
        if mark != b'`' && mark != b'~' {
            return None;
        }
        let run = self.b[start..].iter().take_while(|b| **b == mark).count();
        let first = self.src[start..]
            .find('\n')
            .map_or(self.src.len(), |e| start + e);
        if run < 3 || (mark == b'`' && self.src[start + run..first].contains('`')) {
            return None;
        }
        let indent = start - line;
        let mut out = self.src[start..first].trim_end().to_owned();
        let mut at = first;
        while at < self.b.len() {
            let from = at + 1;
            let end = self.src[from..]
                .find('\n')
                .map_or(self.src.len(), |e| from + e);
            let text = &self.src[from..end];
            let bare = text.trim();
            out.push('\n');
            at = end;
            if bare.len() >= run && bare.bytes().all(|b| b == mark) {
                out += bare;
                return Some((out, end));
            }
            let ws = text
                .bytes()
                .take(indent)
                .take_while(|b| matches!(b, b' ' | b'\t'))
                .count();
            out += &text[ws..];
        }
        // Never closed: the rest of the page is code.
        out = out.trim_end().to_owned();
        out.push('\n');
        out.extend(std::iter::repeat_n(mark as char, run));
        Some((out, self.b.len()))
    }
    /// The end of inline code. It never crosses an empty line.
    fn code(&mut self, i: usize, run: usize) -> Option<usize> {
        let mut at = i + run;
        while at < self.b.len() && self.step(1) {
            match self.b[at] {
                b'`' => {
                    let n = self.b[at..].iter().take_while(|b| **b == b'`').count();
                    at += n;
                    if n == run {
                        return Some(at);
                    }
                }
                b'\n'
                    if self.src[at + 1..]
                        .trim_start_matches([' ', '\t'])
                        .starts_with('\n') =>
                {
                    return None
                }
                _ => at += 1,
            }
        }
        None
    }
    /// An import or a definition, with the texts its data holds.
    fn module(&mut self, i: usize) -> Option<(Vec<Node<'a>>, usize)> {
        let line = self.src[i..].lines().next()?;
        if let Some(rest) = line.strip_prefix("import ") {
            let (name, from) = rest.split_once(" from ").unwrap_or(("", rest));
            let quote = |c| matches!(c, '\'' | '"');
            let path = from.trim().trim_end_matches(';').trim();
            let path = path.strip_prefix(quote)?.strip_suffix(quote)?;
            if !name.trim().is_empty() {
                self.imports.insert(name.trim().into(), path.into());
            }
            return Some((Vec::new(), i + line.len()));
        }
        let next = line.strip_prefix("export ")?.trim_start();
        let word = next.split(|c: char| !c.is_alphanumeric()).next()?;
        if !matches!(
            word,
            "const" | "let" | "var" | "function" | "class" | "default"
        ) {
            return None;
        }
        let at = i + (line.len() - next.len());
        let (mut nodes, mut end) = self.js(at, Until::Statement)?;
        // Up to the next empty line everything is program, also without `export`.
        while self.at(end) == b'\n' && self.step(1) {
            let next = end
                + 1
                + self.src[end + 1..]
                    .bytes()
                    .take_while(|b| matches!(b, b' ' | b'\t'))
                    .count();
            let rest = &self.src[next..];
            if rest.starts_with("//") {
                end = rest.find('\n').map_or(self.b.len(), |e| next + e)
            } else if rest.starts_with("/*") {
                end = self.find(next + 2, "*/")? + 2
            } else if ["const ", "let ", "var ", "function "]
                .iter()
                .any(|w| rest.starts_with(w))
            {
                let (more, to) = self.js(next, Until::Statement)?;
                nodes.extend(more);
                end = to
            } else {
                break;
            }
        }
        self.program += end - i;
        Some((nodes, end))
    }
    /// `{...}` in running text.
    fn expression(&mut self, i: usize) -> Option<(Vec<Node<'a>>, usize)> {
        let start = self.space(i + 1);
        let first = self.at(start);
        if let Some(rest) = self.src[start..].strip_prefix("props.") {
            let name = rest.split(|c: char| !c.is_alphanumeric()).next()?;
            let end = self.space(start + 6 + name.len());
            if self.at(end) != b'}' {
                return None;
            }
            let value = self.props.get(name).cloned().unwrap_or_default();
            return Some((vec![Node::Text(value.into())], end + 1));
        }
        let (nodes, end) = self.js(i + 1, Until::Close(b'}'))?;
        let body = &self.src[start..end - 1];
        let comment = body.starts_with("/*") || body.starts_with("//");
        let program = body.contains("=>") || body.contains("</") || body.contains("/>");
        if !comment && !program && !matches!(first, b'\'' | b'"' | b'`') {
            let name = body.trim();
            let value = self.consts.get(name)?.clone();
            return Some((vec![Node::Text(value.into())], end));
        }
        if program {
            self.program += end - i
        }
        Some((nodes, end))
    }

    // ---- tags

    fn tag(&mut self, i: usize) -> Option<(Tag<'a>, usize)> {
        let mut at = i + 1;
        let close = self.at(at) == b'/';
        at += usize::from(close);
        let from = at;
        while word(self.at(at)) || (at > from && matches!(self.at(at), b'.' | b'-')) {
            at += 1
        }
        let name = &self.src[from..at];
        if name
            .bytes()
            .next()
            .is_some_and(|b| !b.is_ascii_alphabetic())
            || !(self.at(at).is_ascii_whitespace() || matches!(self.at(at), b'>' | b'/'))
            || (name.is_empty() && self.at(at) != b'>')
        {
            return None;
        }
        let mut el = El {
            name,
            ..El::default()
        };
        let known = HTML.contains(&name) || name.starts_with(|c: char| c.is_ascii_uppercase());
        loop {
            at = self.space(at);
            if at >= self.b.len() || !self.step(1) {
                return None;
            }
            match self.b[at] {
                b'>' => {
                    return Some((
                        Tag {
                            el,
                            close,
                            alone: false,
                        },
                        at + 1,
                    ))
                }
                b'/' if self.at(self.space(at + 1)) == b'>' => {
                    return Some((
                        Tag {
                            el,
                            close,
                            alone: true,
                        },
                        self.space(at + 1) + 1,
                    ))
                }
                b'{' => at = self.js(at + 1, Until::Close(b'}'))?.1,
                b if word(b) => {
                    let from = at;
                    while word(self.at(at)) || matches!(self.at(at), b'-' | b':') {
                        at += 1
                    }
                    let key = &self.src[from..at];
                    let eq = self.space(at);
                    if self.at(eq) != b'=' {
                        el.attrs.push((key, Val::Other));
                        continue;
                    }
                    let (val, end) = self.value(self.space(eq + 1))?;
                    el.attrs.push((key, val));
                    at = end
                }
                b'<' => return None,
                b if known && b.is_ascii() => at += 1,
                _ => return None,
            }
        }
    }
    fn value(&mut self, i: usize) -> Option<(Val<'a>, usize)> {
        match self.at(i) {
            q @ (b'"' | b'\'') => {
                let end = self.find(i + 1, if q == b'"' { "\"" } else { "'" })?;
                Some((Val::Str(self.src[i + 1..end].into()), end + 1))
            }
            b'{' => {
                let (mut nodes, end) = self.js(i + 1, Until::Close(b'}'))?;
                let body = self.src[i + 1..end - 1].trim();
                let quoted = body.starts_with(['\'', '"', '`']);
                let val = if let Some(s) = self.consts.get(body) {
                    Val::Str(s.clone())
                } else if nodes.len() == 1 && quoted {
                    match nodes.remove(0) {
                        Node::Text(t) => Val::Str(t.into_owned()),
                        n => Val::Nodes(vec![n]),
                    }
                } else if body.starts_with('<') && !nodes.is_empty() {
                    Val::Nodes(nodes)
                } else {
                    Val::Other
                };
                Some((val, end))
            }
            _ => {
                let mut end = i;
                while end < self.b.len()
                    && !self.b[end].is_ascii_whitespace()
                    && !matches!(self.b[end], b'>' | b'<')
                {
                    end += 1
                }
                (end > i && self.src.is_char_boundary(end))
                    .then(|| (Val::Str(self.src[i..end].into()), end))
            }
        }
    }

    // ---- program

    /// An element inside a program, where text is text and not Markdown.
    fn jsx(&mut self, i: usize) -> Option<(Node<'a>, usize)> {
        let (tag, mut at) = self.tag(i)?;
        let mut el = tag.el;
        if tag.close {
            return None;
        }
        if tag.alone || VOID.contains(&el.name) {
            return Some((Node::El(el), at));
        }
        if self.depth > 60 {
            return None;
        }
        self.depth += 1;
        let mut from = at;
        let done = loop {
            if at >= self.b.len() || !self.step(1) {
                break None;
            }
            let b = self.b[at];
            if b != b'<' && b != b'{' {
                at += 1;
                continue;
            }
            let text = flat(&self.src[from..at]);
            if !text.is_empty() {
                el.kids.push(Node::Text(text.into()))
            }
            if self.src[at..].starts_with("</") {
                break self.tag(at).map(|t| t.1);
            }
            if b == b'{' {
                let Some((nodes, end)) = self.js(at + 1, Until::Close(b'}')) else {
                    break None;
                };
                el.kids.extend(nodes);
                at = end
            } else if let Some((node, end)) = self.jsx(at) {
                el.kids.push(node);
                at = end
            } else {
                break None;
            }
            from = at
        };
        self.depth -= 1;
        Some((Node::El(el), done?))
    }

    /// Reads program text and keeps what people would read: elements, plain strings that are the whole
    /// expression, and the texts of named fields.
    fn js(&mut self, i: usize, until: Until) -> Option<(Vec<Node<'a>>, usize)> {
        if self.depth > 60 {
            return None;
        }
        self.depth += 1;
        let out = self.js_inner(i, until);
        self.depth -= 1;
        out
    }
    fn js_inner(&mut self, i: usize, until: Until) -> Option<(Vec<Node<'a>>, usize)> {
        let mut out: Vec<Node<'a>> = Vec::new();
        let mut open: Vec<u8> = Vec::new();
        let mut at = i;
        // The last sign before the current place, a word counts as `a`.
        let mut last = b'(';
        let mut key = "";
        let mut lone: Option<String> = None;
        let mut parts = 0;
        let mut name = "";
        loop {
            if at >= self.b.len() {
                let end = until == Until::Statement && open.is_empty();
                return end.then_some((out, at));
            }
            if !self.step(1) {
                return None;
            }
            let b = self.b[at];
            let starts = matches!(
                last,
                b'(' | b','
                    | b'='
                    | b':'
                    | b'['
                    | b'!'
                    | b'&'
                    | b'|'
                    | b'?'
                    | b'{'
                    | b'}'
                    | b';'
                    | b'>'
                    | b'r'
            );
            match b {
                b'\n' if until == Until::Statement && open.is_empty() && parts > 0 => {
                    let next = self.at(self.space(at));
                    let goes_on =
                        matches!(
                            last,
                            b'=' | b','
                                | b'+'
                                | b'-'
                                | b'*'
                                | b'?'
                                | b':'
                                | b'&'
                                | b'|'
                                | b'>'
                                | b'('
                                | b'.'
                        ) || matches!(next, b'.' | b'+' | b'?' | b':' | b'&' | b'|' | b')' | b'=');
                    if !goes_on {
                        return Some((out, at));
                    }
                    at += 1;
                }
                _ if b.is_ascii_whitespace() => at += 1,
                b'"' | b'\'' | b'`' => {
                    let Some((mut text, mut end)) = self.string(at) else {
                        at += 1;
                        continue;
                    };
                    let field = last == b':' && !open.is_empty();
                    let listed = matches!(last, b'[' | b',') && open.last() == Some(&b'[');
                    // 'a' + LINK + 'b'
                    loop {
                        let plus = self.space(end);
                        if self.at(plus) != b'+' {
                            break;
                        }
                        let next = self.space(plus + 1);
                        if let Some((more, e)) = self.string(next) {
                            text += &more;
                            end = e
                        } else {
                            let len = self.b[next.min(self.b.len())..]
                                .iter()
                                .take_while(|b| word(**b))
                                .count();
                            if len == 0 {
                                break;
                            }
                            text += self
                                .consts
                                .get(&self.src[next..next + len])
                                .map_or("", |s| s);
                            end = next + len
                        }
                        if !self.step(1) {
                            return None;
                        }
                    }
                    let number = matches!(key, "value" | "stat" | "number")
                        && text.len() < 12
                        && !text.contains("px")
                        && text.starts_with(|c: char| c.is_ascii_digit() || c == '$')
                        && text.ends_with(['M', 'K', 'B', '+', '%']);
                    if (field && (told(key) && human(&text) || number))
                        || (listed && human(&text) && text.split(' ').count() > 4)
                    {
                        let title = matches!(key, "title" | "q" | "question" | "heading") && field;
                        let shown = if text.contains("</") {
                            self.hold(Held::Done(super::clean(&text, self.base)))
                        } else {
                            Node::Text(text.clone().into())
                        };
                        out.push(said(shown, title));
                    }
                    if parts == 0 {
                        lone = Some(text.clone())
                    }
                    if !name.is_empty() && last == b'=' && open.is_empty() {
                        self.consts.insert(name, text);
                    }
                    parts += 1;
                    last = b'a';
                    at = end
                }
                b'/' if self.at(at + 1) == b'/' => {
                    at = self.src[at..].find('\n').map_or(self.b.len(), |e| at + e)
                }
                b'/' if self.at(at + 1) == b'*' => at = self.find(at + 2, "*/")? + 2,
                b'/' if starts => {
                    at = self.regex(at).unwrap_or(at + 1);
                    parts += 1;
                    last = b'a'
                }
                b'<' if starts
                    && (self.at(at + 1).is_ascii_alphabetic() || self.at(at + 1) == b'>') =>
                {
                    match self.jsx(at) {
                        Some((node, end)) => {
                            out.push(node);
                            at = end
                        }
                        None => at += 1,
                    }
                    parts += 1;
                    last = b'a'
                }
                b'(' | b'[' | b'{' => {
                    open.push(if b == b'(' { b')' } else { b + 2 });
                    last = b;
                    parts += 1;
                    at += 1
                }
                b')' | b']' | b'}' => {
                    if open.last() == Some(&b) {
                        open.pop();
                    } else if open.is_empty() {
                        return match until {
                            Until::Close(c) if c == b => {
                                if out.is_empty() && parts == 1 {
                                    out.extend(lone.map(|s| Node::Text(s.into())))
                                }
                                Some((out, at + 1))
                            }
                            Until::Statement => Some((out, at)),
                            _ => None,
                        };
                    } else {
                        return None;
                    }
                    last = if b == b'}' { b'}' } else { b'a' };
                    at += 1
                }
                b';' if until == Until::Statement && open.is_empty() => return Some((out, at + 1)),
                _ if word(b) => {
                    let from = at;
                    while word(self.at(at)) {
                        at += 1
                    }
                    let w = &self.src[from..at];
                    parts += 1;
                    last = b'a';
                    match w {
                        "return" | "case" => last = b'r',
                        "const" | "let" | "var" | "function" => {
                            let to = self.space(at);
                            let len = self.b[to..].iter().take_while(|b| word(**b)).count();
                            let id = &self.src[to..to + len];
                            // A component is a form, its words come where it is used.
                            let form = id.starts_with(|c: char| c.is_ascii_uppercase())
                                && id.contains(|c: char| c.is_ascii_lowercase());
                            if form && from > i {
                                at = self.js(to, Until::Statement)?.1.max(to + 1)
                            } else {
                                name = id;
                                at = to + len;
                                if form {
                                    // The whole statement is one component.
                                    let end = self.js(at, Until::Statement)?.1;
                                    return Some((Vec::new(), end));
                                }
                            }
                        }
                        _ => {
                            key = w;
                            if parts == 1 {
                                lone = self.consts.get(w).cloned()
                            }
                        }
                    }
                }
                b'>' => {
                    last = if self.at(at - 1) == b'=' { b'>' } else { b'<' };
                    parts += 1;
                    at += 1
                }
                _ => {
                    last = b;
                    parts += 1;
                    at += self.src[at..].chars().next().map_or(1, char::len_utf8)
                }
            }
        }
    }
    fn string(&mut self, i: usize) -> Option<(String, usize)> {
        let q = self.at(i);
        if !matches!(q, b'"' | b'\'' | b'`') {
            return None;
        }
        let mut out = String::new();
        let mut at = i + 1;
        while at < self.b.len() && self.step(1) {
            match self.b[at] {
                b if b == q => return Some((out, at + 1)),
                b'\n' if q != b'`' => return None,
                b'\\' => {
                    let c = self.src[at + 1..].chars().next()?;
                    match c {
                        'n' => out.push('\n'),
                        't' => out.push(' '),
                        '\n' => {}
                        'u' => {
                            let hex = self.src.get(at + 2..at + 6)?;
                            out.extend(u32::from_str_radix(hex, 16).ok().and_then(char::from_u32));
                            at += 4
                        }
                        c => out.push(c),
                    }
                    at += 1 + c.len_utf8()
                }
                b'$' if q == b'`' && self.at(at + 1) == b'{' => {
                    let (nodes, end) = self.js(at + 2, Until::Close(b'}'))?;
                    let value = self.consts.get(self.src[at + 2..end - 1].trim());
                    if let Some(v) = value {
                        out += v
                    } else if let [Node::Text(t)] = &nodes[..] {
                        out += t
                    }
                    at = end
                }
                _ => {
                    let c = self.src[at..].chars().next()?;
                    out.push(c);
                    at += c.len_utf8()
                }
            }
        }
        None
    }
    fn regex(&mut self, i: usize) -> Option<usize> {
        let mut at = i + 1;
        let mut class = false;
        while self.step(1) {
            match self.at(at) {
                b'\\' => at += 1,
                b'[' => class = true,
                b']' => class = false,
                b'/' if !class => return Some(at + 1),
                b'\n' | 0 => return None,
                _ => {}
            }
            at += 1
        }
        None
    }
}

/// Fields whose text a page shows.
fn told(key: &str) -> bool {
    matches!(
        key,
        "title"
            | "description"
            | "label"
            | "text"
            | "q"
            | "a"
            | "question"
            | "answer"
            | "body"
            | "subtitle"
            | "heading"
            | "caption"
            | "summary"
            | "note"
            | "copy"
            | "detail"
            | "details"
            | "intro"
            | "lead"
    )
}
fn human(s: &str) -> bool {
    let s = s.trim();
    s.contains(char::is_alphabetic)
        && !s.starts_with(['#', '/', '.', '-', '@'])
        && !s.starts_with("http")
        && !s.starts_with("var(")
        && !s.contains("px")
        && !(s.contains(';') && s.contains(':') && s.contains('{'))
}
fn said(text: Node<'_>, title: bool) -> Node<'_> {
    let kids = vec![text];
    let name = if title { "dt" } else { "p" };
    Node::El(El {
        name,
        kids,
        ..El::default()
    })
}

/// Line breaks around text in elements mean nothing, spaces inside a line do.
fn flat(s: &str) -> String {
    let mut out = String::new();
    let lines: Vec<_> = s.split('\n').collect();
    let last = lines.len() - 1;
    for (i, line) in lines.into_iter().enumerate() {
        let line = if i > 0 { line.trim_start() } else { line };
        let line = if i < last { line.trim_end() } else { line };
        if line.is_empty() {
            continue;
        }
        if i > 0 && !out.is_empty() {
            out.push(' ')
        }
        out += line
    }
    out
}

fn tree(toks: Vec<Tok<'_>>) -> Vec<Node<'_>> {
    let mut stack = vec![El::default()];
    let mut open: HashMap<&str, usize> = HashMap::new();
    fn leave<'a>(stack: &mut Vec<El<'a>>, open: &mut HashMap<&'a str, usize>, closed: bool) {
        let Some(mut el) = stack.pop() else { return };
        *open.entry(el.name).or_default() -= 1;
        let Some(up) = stack.last_mut() else { return };
        if !closed && bare(&el) {
            up.kids.push(Node::Text(format!("\\<{}>", el.name).into()));
            up.kids.append(&mut el.kids)
        } else {
            up.kids.push(Node::El(el))
        }
    }
    for tok in toks {
        match tok {
            Tok::Node(n) => stack.last_mut().unwrap().kids.push(n),
            Tok::Open(el) => {
                if stack.len() > 60 {
                    continue;
                }
                *open.entry(el.name).or_default() += 1;
                stack.push(el)
            }
            Tok::Close(name) => {
                if open.get(name).is_none_or(|n| *n == 0) {
                    continue;
                }
                while stack.last().is_some_and(|e| e.name != name) {
                    leave(&mut stack, &mut open, false)
                }
                leave(&mut stack, &mut open, true)
            }
        }
    }
    while stack.len() > 1 {
        leave(&mut stack, &mut open, false)
    }
    stack.pop().unwrap().kids
}

/// How wide a list marker with its space is.
pub fn marker(s: &str) -> usize {
    let b = s.as_bytes();
    let n = match b.first() {
        Some(b'-' | b'*' | b'+') => 1,
        Some(d) if d.is_ascii_digit() => {
            let n = b.iter().take_while(|b| b.is_ascii_digit()).count();
            if n > 9 || !matches!(b.get(n), Some(b'.' | b')')) {
                return 0;
            }
            n + 1
        }
        _ => return 0,
    };
    let spaces = b[n..].iter().take_while(|b| **b == b' ').count();
    if spaces == 0 {
        0
    } else {
        n + spaces.min(4)
    }
}
pub fn columns(ws: &str) -> usize {
    ws.chars().map(|c| if c == '\t' { 4 } else { 1 }).sum()
}

fn is_formula(tex: &str) -> bool {
    let b = tex.as_bytes();
    b.windows(2)
        .any(|w| w[0] == b'\\' && w[1].is_ascii_alphabetic())
}
/// The few formulas in the guides use words, a sign or two and an index.
fn formula(tex: &str) -> String {
    let mut out = String::new();
    let mut rest = tex;
    while let Some(i) = rest.find('\\') {
        out += &rest[..i];
        rest = &rest[i + 1..];
        let n = rest.bytes().take_while(u8::is_ascii_alphabetic).count();
        let name = &rest[..n];
        if n == 0 {
            // An escaped sign stands for itself.
            let c = rest.chars().next().unwrap_or(' ');
            out.push(c);
            rest = &rest[c.len_utf8().min(rest.len())..];
            continue;
        }
        rest = &rest[n..];
        let sign = match name {
            "times" => "\u{d7}",
            "cdot" => "\u{b7}",
            "ldots" | "dots" | "cdots" => "\u{2026}",
            "leq" | "le" => "\u{2264}",
            "geq" | "ge" => "\u{2265}",
            "approx" => "\u{2248}",
            "pi" => "\u{3c0}",
            "Delta" => "\u{394}",
            "sum" => "\u{2211}",
            "phantom" => {
                let mut depth = 0;
                let end = rest.bytes().position(|b| {
                    depth += i32::from(b == b'{') - i32::from(b == b'}');
                    depth == 0
                });
                rest = &rest[end.map_or(rest.len(), |e| e + 1)..];
                ""
            }
            "frac" => "\u{3}",
            // Keeps two groups apart that are no fraction.
            "text" | "textbf" | "mathbf" | "mathrm" | "vec" | "overline" | "displaystyle" => {
                "\u{4}"
            }
            "left" | "right" => "",
            "quad" | "qquad" => " ",
            name => name,
        };
        out += sign
    }
    out += rest;
    while let Some(i) = out.find('\u{3}') {
        let middle = out[i..].find("}{").map(|m| i + m);
        if let Some(m) = middle {
            out.replace_range(m..m + 2, " / ")
        }
        out.remove(i);
    }
    let mut plain = String::new();
    for c in out.chars().filter(|c| !matches!(c, '{' | '}')) {
        match c {
            '\u{4}' if plain.ends_with(char::is_alphanumeric) => plain.push(' '),
            '\u{4}' => {}
            c => plain.push(c),
        }
    }
    plain.replace('_', "\\_").replace('*', "\\*")
}

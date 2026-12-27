//! The last pass over the Markdown: links, characters, names, and the lines themselves.
use super::{
    address,
    entities::entity,
    media,
    render::{plain, BREAK, MARK},
    scan::{columns, marker, Held},
};
use std::collections::HashMap;

pub fn finish(marked: &str, held: &[Held], base: &str, refused: &mut Vec<String>) -> String {
    let mut targets = HashMap::new();
    let mut text = String::with_capacity(marked.len());
    for line in marked.split_inclusive('\n') {
        match target(line) {
            Some((id, url)) => {
                targets.insert(id.to_lowercase(), url);
            }
            None => text += line,
        }
    }
    let mut inline = Inline {
        targets,
        base,
        held,
        refused,
        steps: 0,
        limit: text.len() * 16 + 10_000,
    };
    let mut out = String::with_capacity(text.len());
    inline.run(&text, &mut out, 0);
    lines(&out, held)
}

/// `[id]: address`
fn target(line: &str) -> Option<(&str, &str)> {
    let (id, rest) = line.trim().strip_prefix('[')?.split_once("]:")?;
    let url = rest.split_whitespace().next()?;
    let ok = !id.is_empty() && !id.contains(['[', ']', MARK]) && rest.starts_with([' ', '\t']);
    (ok && (url.contains(['/', '#', '.']))).then_some((id, url))
}

struct Inline<'a> {
    targets: HashMap<String, &'a str>,
    base: &'a str,
    held: &'a [Held],
    refused: &'a mut Vec<String>,
    steps: usize,
    limit: usize,
}
impl Inline<'_> {
    fn run(&mut self, s: &str, out: &mut String, depth: usize) {
        let b = s.as_bytes();
        let mut i = 0;
        let mut from = 0;
        while i < b.len() {
            if !matches!(
                b[i],
                b'\\' | b'&' | b'<' | b'!' | b'[' | b'*' | b'`' | b'C' | b'D' | b'E' | b'L' | b'G'
            ) {
                i += 1;
                continue;
            }
            let before = if i > from {
                b[i - 1]
            } else {
                out.bytes().last().filter(|_| i > 0).unwrap_or(b' ')
            };
            let mut new = String::new();
            let end = match b[i] {
                b'\\' => match b.get(i + 1) {
                    Some(c) if b"${}\"':,&~=/%@^;?()".contains(c) => {
                        out.push_str(&s[from..i]);
                        // The sign itself stays, and nothing reads it as markup again.
                        if *c == b'&' && entity(&s[i + 2..]).is_some() {
                            out.push('\\')
                        }
                        out.push(*c as char);
                        i += 2;
                        from = i;
                        continue;
                    }
                    Some(b'\n') => Some(i + 1),
                    Some(c) if c.is_ascii() => {
                        i += 2;
                        continue;
                    }
                    _ => None,
                },
                b'&' => entity(&s[i + 1..]).map(|(c, n)| {
                    let next = s[i + 1 + n..].chars().next().unwrap_or(' ');
                    match c.as_str() {
                        // These would become markup.
                        "<" if next.is_ascii_alphabetic() || matches!(next, '/' | '!') => {
                            new.push_str("\\<")
                        }
                        "*" | "_" | "`" | "[" | "]" | "\\" => {
                            new.extend(['\\', c.chars().next().unwrap()])
                        }
                        "|" => new.push_str("\\|"),
                        "&" if entity(&s[i + 1 + n..]).is_some() => new.push_str("\\&"),
                        "\t" | "\n" => new.push(' '),
                        "\u{200b}" | "\u{200c}" | "\u{200d}" | "\u{ad}" => {}
                        "\u{a0}" => new.push(' '),
                        c => new.push_str(c),
                    }
                    i + 1 + n
                }),
                b'<' if s[i..].starts_with("<br>") => {
                    i += 4;
                    continue;
                }
                b'<' => self.stray(&s[i..], &mut new).map(|n| i + n),
                b'!' if b.get(i + 1) == Some(&b'[') => self.link(s, i + 1).map(|l| {
                    let mut words = String::new();
                    for (i, part) in l.label.split(MARK).enumerate() {
                        match part
                            .parse::<usize>()
                            .ok()
                            .filter(|_| i % 2 == 1)
                            .and_then(|n| self.held.get(n))
                        {
                            Some(Held::Code(c)) => words += c.trim_matches('`'),
                            _ => plain(part, &mut words),
                        }
                    }
                    let words = media::alt(&words);
                    let named = s[..l.end].ends_with(&format!("{})", media::NAMED));
                    let flag = if named { media::NAMED } else { "" };
                    new = match media::media(&l.url, self.base) {
                        Some(url) => format!("![{words}]({url}{flag})"),
                        None => {
                            self.refused.push(l.url.to_string());
                            words
                        }
                    };
                    l.end
                }),
                b'[' if depth < 3 => match self.link(s, i) {
                    Some(l) => {
                        self.linked(l.label, &l.url, &mut new, depth);
                        Some(l.end)
                    }
                    None => None,
                },
                b'*' => {
                    let run = b[i..].iter().take_while(|b| **b == b'*').count();
                    if run == 4 {
                        Some(i + 4)
                    } else {
                        i += run;
                        continue;
                    }
                }
                b'`' => {
                    let run = b[i..].iter().take_while(|b| **b == b'`').count();
                    i += run;
                    self.steps += 1;
                    if self.steps < self.limit {
                        let close = "`".repeat(run.min(8));
                        let near = &s[i..];
                        let near = near.find('\n').map_or(near, |e| &near[..e]);
                        self.steps += near.len() / 8;
                        i += near.find(&close).map_or(0, |e| e + run)
                    }
                    continue;
                }
                _ if before.is_ascii_alphanumeric()
                    || matches!(before, b'_' | b'.' | b'/' | b'-' | b':' | b'|') =>
                {
                    None
                }
                _ => reference(&b[i..], false).map(|(a, z, end)| {
                    new.push_str(&s[i + a..i + z]);
                    i + end
                }),
            };
            match end {
                Some(end) => {
                    out.push_str(&s[from..i]);
                    out.push_str(&new);
                    i = end;
                    from = end
                }
                None => i += 1,
            }
        }
        out.push_str(&s[from..]);
    }
    /// What is left of tags here belongs to no element.
    fn stray(&mut self, s: &str, new: &mut String) -> Option<usize> {
        let b = s.as_bytes();
        let next = *b.get(1)?;
        if s.starts_with("<http") || s.starts_with("<mailto:") {
            let end = s.find(['>', '\n', ' ']).filter(|e| b[*e] == b'>')?;
            new.push_str(&s[1..end]);
            return Some(end + 1);
        }
        if next.is_ascii_alphabetic() || matches!(next, b'/' | b'>' | b'!') {
            new.push_str("\\<");
            return Some(1);
        }
        None
    }
    fn linked(&mut self, label: &str, url: &str, new: &mut String, depth: usize) {
        let mut inner = String::new();
        self.run(label, &mut inner, depth + 1);
        let mut words = String::new();
        let mut rest = &inner[..];
        let mut alt = "";
        // A picture inside a link stands before it.
        while let Some(i) = rest.find("![") {
            let Some(end) = rest[i..].find(')') else {
                break;
            };
            words += &rest[..i];
            new.push_str(&rest[i..i + end + 1]);
            new.push(' ');
            alt = rest[i + 2..].split(']').next().unwrap_or_default();
            rest = &rest[i + end + 1..]
        }
        words += rest;
        let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
        let words = if words.is_empty() { alt } else { &words };
        if words.is_empty() {
            return;
        }
        if url.is_empty() || words.contains("](") {
            new.push_str(words)
        } else {
            new.push_str(&format!("[{words}]({})", address(url, self.base)))
        }
    }
    fn link<'s>(&mut self, s: &'s str, i: usize) -> Option<Link<'s>> {
        let b = s.as_bytes();
        let mut depth = 0;
        let mut at = i;
        loop {
            self.steps += 1;
            if self.steps > self.limit || at >= b.len() || at > i + 4000 {
                return None;
            }
            match b[at] {
                b'\\' => at += 1,
                b'[' => depth += 1,
                b']' => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                b'\n' if b.get(at + 1) == Some(&b'\n') => return None,
                _ => {}
            }
            at += 1
        }
        let label = &s[i + 1..at];
        match b.get(at + 1) {
            Some(b'(') => {
                let from = at + 2;
                let mut depth = 1;
                let mut end = from;
                loop {
                    self.steps += 1;
                    match *b.get(end)? {
                        b'(' => depth += 1,
                        b')' => depth -= 1,
                        b'\n' if b.get(end + 1) == Some(&b'\n') => return None,
                        _ if self.steps > self.limit || end > from + 2000 => return None,
                        _ => {}
                    }
                    if depth == 0 {
                        break;
                    }
                    end += 1
                }
                let inside = s[from..end].trim();
                let url = match inside.strip_prefix('<').and_then(|r| r.split_once('>')) {
                    Some((url, _)) => url,
                    None => inside.split([' ', '\n']).next().unwrap_or_default(),
                };
                Some(Link {
                    label,
                    url: url.into(),
                    end: end + 1,
                })
            }
            Some(b'[') => {
                let from = at + 2;
                let len = b[from..].iter().take(200).position(|b| *b == b']')?;
                let id = &s[from..from + len];
                let id = if id.is_empty() { label } else { id };
                let url = self.targets.get(&id.to_lowercase());
                // An unknown target leaves the words.
                let known = url.is_some() || (!self.targets.is_empty() && !label.is_empty());
                let url = url.copied().unwrap_or_default().to_owned();
                known.then(|| Link {
                    label,
                    url: url.into(),
                    end: from + len + 1,
                })
            }
            _ => {
                let url = self.targets.get(&label.to_lowercase())?.to_string();
                Some(Link {
                    label,
                    url: url.into(),
                    end: at + 1,
                })
            }
        }
    }
}
struct Link<'s> {
    label: &'s str,
    url: std::borrow::Cow<'s, str>,
    end: usize,
}

fn name(b: &[u8]) -> usize {
    b.iter()
        .take_while(|b| b.is_ascii_alphanumeric() || **b == b'_')
        .count()
}
/// `Class.Part.Size|label` at the start of a text: from where to where it reads, and where it ends.
pub fn reference(b: &[u8], code: bool) -> Option<(usize, usize, usize)> {
    let n = name(b);
    let kind = &b[..n];
    if b.get(n) != Some(&b'.')
        || !matches!(
            kind,
            b"Class" | b"Datatype" | b"Library" | b"Global" | b"Enum"
        )
    {
        return None;
    }
    let from = n + 1;
    let first = b.get(from)?;
    if !(first.is_ascii_uppercase() || (first.is_ascii_alphabetic() && kind == b"Library")) {
        return None;
    }
    let mut end = from + name(&b[from..]);
    while matches!(b.get(end), Some(b'.' | b':')) {
        let more = name(&b[end + 1..]);
        if more == 0 {
            break;
        }
        end += 1 + more
    }
    if b[end..].starts_with(b"()") {
        end += 2
    }
    let bar = if b[end..].starts_with(b"\\|") {
        2
    } else {
        usize::from(b.get(end) == Some(&b'|'))
    };
    if bar > 0 {
        let label = end + bar;
        let len = if code {
            b.len() - label
        } else {
            let part = |b: &u8| b.is_ascii_alphanumeric() || b"_.:()".contains(b);
            let len = b[label..].iter().take_while(|b| part(b)).count();
            len - usize::from(len > 0 && matches!(b[label + len - 1], b'.' | b':'))
        };
        if len > 0 {
            return Some((label, label + len, label + len));
        }
    }
    (kind != b"Enum").then_some((from, end, end))
}

/// Breaks inside a row of a table stay visible, others are spaces.
fn unbroken(line: &str) -> String {
    let row = line.trim_start().starts_with('|') || line.contains(" | ");
    let cells = line.split(" | ").map(|cell| {
        let (lead, cell) = match cell.trim_start().strip_prefix("| ") {
            Some(rest) => ("| ", rest),
            None => ("", cell),
        };
        let (cell, tail) = match cell.trim_end().strip_suffix(" |") {
            Some(rest) => (rest, " |"),
            None => (cell, ""),
        };
        let parts: Vec<_> = cell
            .split(BREAK)
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .collect();
        format!("{lead}{}{tail}", parts.join(if row { "<br>" } else { " " }))
    });
    let ws = &line[..line.len() - line.trim_start().len()];
    format!("{ws}{}", cells.collect::<Vec<_>>().join(" | "))
}

fn lines(s: &str, held: &[Held]) -> String {
    let mut out = String::with_capacity(s.len() + s.len() / 4);
    // How far the running block was moved left, and whether a list is open.
    let (mut shift, mut list, mut blank) = (0, false, true);
    // Where the text of the open list item begins, and whether a picture ended the paragraph.
    let (mut text_at, mut apart) = (0, false);
    for line in s.lines() {
        let broken;
        let line = if line.contains(BREAK) {
            broken = unbroken(line);
            &broken
        } else {
            line
        };
        let body = line.trim();
        if body.is_empty() {
            blank = true;
            continue;
        }
        let ws = columns(&line[..line.len() - line.trim_start().len()]);
        let item = marker(body);
        if list && blank && item == 0 && ws <= shift {
            list = false
        }
        if !list || ws < shift {
            shift = ws
        }
        let mut indent = if list { ws - shift } else { 0 };
        let shown = media::only(body[item..].trim_start_matches(['>', ' ']));
        if list && item == 0 && !blank && (apart || !shown.is_empty()) {
            // Still in the item, so its own paragraph has to stand below its text.
            indent = indent.max(text_at)
        }
        if !blank && (apart || !shown.is_empty() && item == 0) {
            if body.starts_with('>') {
                out += ">\n"
            } else {
                blank = true
            }
        }
        apart = false;
        if item > 0 {
            text_at = indent + item
        }
        list |= item > 0;
        let quote = body
            .bytes()
            .take_while(|b| matches!(b, b'>' | b' '))
            .count();
        let quote = if body.starts_with('>') { quote } else { 0 };
        let (lead, rest) = body.split_at(quote.max(item));
        let hashes = rest.bytes().take_while(|b| *b == b'#').count();
        let mut text = String::new();
        if (1..=6).contains(&hashes) && rest[hashes..].starts_with([' ', '\t']) {
            let words = rest[hashes..].trim().trim_end_matches('#').trim_end();
            let words = words.replace("**", "");
            if words.is_empty() {
                if lead.is_empty() {
                    continue;
                }
            } else if lead.is_empty() && indent == 0 {
                list = false;
                text = format!("{} {words}", &rest[..hashes])
            } else {
                text = format!("**{words}**")
            }
        } else if (1..=6).contains(&hashes) && hashes == rest.len() && lead.is_empty() {
            continue;
        } else {
            text += rest
        }
        if blank && !out.is_empty() {
            out.push('\n')
        }
        blank = false;
        let pad = " ".repeat(indent);
        let start = out.len();
        out += &pad;
        out += lead;
        let hang = " ".repeat(indent + if quote > 0 { 0 } else { lead.len() });
        let hang = if quote > 0 {
            format!("{hang}{lead}")
        } else {
            hang
        };
        if !shown.is_empty() {
            apart = true;
            out += &shown.join(&format!("\n{}\n{hang}", hang.trim_end()));
            out.push('\n');
            continue;
        }
        for (i, part) in text.split(MARK).enumerate() {
            match part
                .parse::<usize>()
                .ok()
                .filter(|_| i % 2 == 1)
                .and_then(|n| held.get(n))
            {
                None => out += part,
                Some(Held::Code(c)) => {
                    // Two codes without a space would read as one.
                    if out[start..].ends_with('`') && c.starts_with('`') {
                        out.push(' ')
                    }
                    out += c
                }
                Some(Held::Fence(c) | Held::Done(c)) => {
                    for (i, line) in c.lines().enumerate() {
                        if i > 0 {
                            out.push('\n');
                            out += if line.is_empty() {
                                hang.trim_end()
                            } else {
                                &hang
                            }
                        }
                        out += line
                    }
                }
            }
        }
        if out[start..].trim().is_empty() {
            out.truncate(start);
            blank = true;
            continue;
        }
        out.push('\n')
    }
    out.truncate(out.trim_end().len());
    out
}

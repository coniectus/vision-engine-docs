//! One plain message for the first place where Luau cannot read on, at the spot that has to change.
use super::{
    read::{Place, Problem},
    walk::Walk,
};
use regex::Regex;
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex},
};

const RESERVED: [&str; 21] = [
    "and", "break", "do", "else", "elseif", "end", "false", "for", "function", "if", "in", "local",
    "nil", "not", "or", "repeat", "return", "then", "true", "until", "while",
];
/// Patterns are made once. There are few, and making one takes longer than all the rest.
fn find(pattern: &str, text: &str) -> Option<Vec<String>> {
    static MADE: LazyLock<Mutex<HashMap<String, Regex>>> = LazyLock::new(Default::default);
    let made = MADE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .entry(pattern.into())
        .or_insert_with(|| Regex::new(pattern).expect("a fixed pattern"))
        .clone();
    let found = made.captures(text)?;
    Some(
        found
            .iter()
            .map(|g| g.map_or("", |g| g.as_str()).to_string())
            .collect(),
    )
}

impl Walk<'_> {
    pub fn grammar(&mut self, problems: &[Problem]) {
        let (line, text) = self.explain_problem(problems);
        self.mistake(line, text, vec![], "grammar")
    }
    fn explain_problem(&self, problems: &[Problem]) -> (usize, String) {
        let Some(first) = problems.first() else {
            return (0, "Luau cannot read this script.".into());
        };
        let msg = first.msg.as_str();
        let line = first.l[0].min(self.lines.len() - 1);
        let here = self.lines[line];
        let line_no = |n: &str| n.parse::<usize>().unwrap_or(1).saturating_sub(1);

        let name = find(
            r"^Expected identifier when parsing (?:variable|function|expression)(?: name)?, got '(\w+)'",
            msg,
        )
        .filter(|m| RESERVED.contains(&m[1].as_str()));
        if let Some(m) = &name {
            let ends = matches!(
                m[1].as_str(),
                "end" | "then" | "do" | "else" | "elseif" | "until" | "return"
            );
            if !ends || find(&format!(r"\blocal\s+{}\b", m[1]), here).is_some() {
                return (line, reserved(&m[1]));
            }
        }
        // The parser sometimes names the block that was left open.
        let open = problems
            .iter()
            .find_map(|p| find(r"did you forget to close '(\w+)' at line (\d+)", &p.msg))
            .or_else(|| find(r"^Expected 'end' \(to close '(\w+)' at line (\d+)\)", msg));
        if let Some(m) = open {
            let at = line_no(&m[2]);
            let begins = self.lines.get(at).copied().unwrap_or_default();
            if m[1] == "else" && find(r"\belse\s+if\b", begins).is_some() {
                return (at, "Write `elseif` as one word. `else if` starts a second `if` that needs its own `end`.".into());
            }
            return (at, never_closed(&m[1]));
        }
        if let Some(m) = find(
            r"^Expected '([)\]}])' \(to close '([(\[{])' at (line|column) (\d+)\)",
            msg,
        ) {
            let at = if m[3] == "line" { line_no(&m[4]) } else { line };
            let called = match m[1].as_str() {
                ")" => "parenthesis",
                "]" => "square bracket",
                _ => "curly bracket",
            };
            return (
                at,
                format!(
                    "A `{}` opened here is never closed. Add the missing `{}` ({called}).",
                    m[2], m[1]
                ),
            );
        }
        if let Some(m) = find(r"^Unexpected '(.+?)'; did you mean '(.+?)'\?", msg) {
            return (
                line,
                format!("Luau writes `{}` here, not `{}`.", m[2], m[1]),
            );
        }
        if msg.starts_with("Malformed string") {
            return (
                line,
                "This text (string) is never closed. Add the missing quote at its end.".into(),
            );
        }
        if let Some(m) = name.filter(|_| msg.contains(" name, got ")) {
            return (line, reserved(&m[1]));
        }
        if let Some(m) = find(r"^Expected <eof>, got '(end|until|elseif|else)'", msg) {
            return (
                line,
                format!("There is an extra `{}` here with nothing to close.", m[1]),
            );
        }
        if let Some(m) = find(
            r"^Expected '(then|do)' when parsing (?:if statement|for loop|while loop|elseif)",
            msg,
        ) {
            if m[1] == "then" && msg.contains("got '='") {
                return (
                    line,
                    "To compare two values, write `==`. A single `=` only stores a value.".into(),
                );
            }
            return (
                self.line_before(first.l),
                format!("This line needs `{}` at its end.", m[1]),
            );
        }
        if msg.contains("got '//'") || here.trim_start().starts_with("//") {
            return (line, "Comments in Luau start with `--`, not `//`.".into());
        }
        let bracket = self.open_bracket();
        if msg.starts_with("Expected ',' after table constructor element") {
            return match bracket {
                Some((at, '{')) => (at, "A `{` opened here is never closed. Add the missing `}`, or a comma if the table goes on.".into()),
                _ => (self.line_before(first.l), "Put a comma `,` after this entry of the table.".into()),
            };
        }
        // An open bracket hides behind many other messages.
        if let Some((at, ch)) = bracket {
            return (at, format!("A `{ch}` opened here is never closed."));
        }
        if msg.starts_with("Exceeded allowed recursion depth") {
            return (
                line,
                "This is nested too deeply. Luau refuses it too.".into(),
            );
        }
        let plain = msg
            .replace("<eof>", "the end of the script")
            .replace("identifier", "a name");
        (line, format!("Luau cannot read this line: {plain}"))
    }
    /// The line of code before a problem at the start of its line, else the line itself.
    fn line_before(&self, l: Place) -> usize {
        let line = l[0].min(self.lines.len() - 1);
        let before = self.lines[line].get(..l[1]).unwrap_or_default();
        if !before.trim().is_empty() {
            return line;
        }
        (0..line)
            .rev()
            .find(|n| {
                let t = self.lines[*n].trim();
                !t.is_empty() && !t.starts_with("--")
            })
            .unwrap_or(line)
    }
    /// The outermost bracket without its other half. None when brackets do not fit at all.
    fn open_bracket(&self) -> Option<(usize, char)> {
        let src = self.src.as_bytes();
        let mut open: Vec<(usize, char)> = Vec::new();
        let (mut i, mut line) = (0, 0);
        while i < src.len() {
            let comment = src[i..].starts_with(b"--");
            let at = if comment { i + 2 } else { i };
            // Long texts and comments: `[[ ... ]]`, `[=[ ... ]=]`.
            if src.get(at) == Some(&b'[') {
                let equals = src[at + 1..].iter().take_while(|c| **c == b'=').count();
                if src.get(at + 1 + equals) == Some(&b'[') {
                    let close = format!("]{}]", "=".repeat(equals));
                    let end = self
                        .src
                        .get(at..)
                        .and_then(|s| s.find(&close))
                        .map_or(src.len(), |n| at + n + close.len());
                    line += src[i..end].iter().filter(|c| **c == b'\n').count();
                    i = end;
                    continue;
                }
            }
            if comment {
                while i < src.len() && src[i] != b'\n' {
                    i += 1
                }
                continue;
            }
            match src[i] {
                b'\n' => line += 1,
                quote @ (b'"' | b'\'') => {
                    i += 1;
                    while i < src.len() && src[i] != quote && src[i] != b'\n' {
                        i += if src[i] == b'\\' { 2 } else { 1 }
                    }
                    if src.get(i) == Some(&b'\n') {
                        continue;
                    }
                }
                ch @ (b'(' | b'[' | b'{') => open.push((line, ch as char)),
                ch @ (b')' | b']' | b'}') => {
                    let fits = match ch {
                        b')' => '(',
                        b']' => '[',
                        _ => '{',
                    };
                    if open.pop().is_none_or(|o| o.1 != fits) {
                        return None;
                    }
                }
                _ => {}
            }
            i += 1
        }
        open.first().copied()
    }
}
fn reserved(word: &str) -> String {
    format!("`{word}` is a reserved word in Luau and cannot be used as a name.")
}
fn never_closed(word: &str) -> String {
    format!("This `{word}` block is never closed. Add an `end` where it should stop.")
}

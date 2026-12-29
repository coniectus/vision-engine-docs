//! One plain sentence for a line, built only from the script itself and from the documentation.
use super::{
    facts::{first_sentence, Found},
    read::{Kind, Node},
    walk::{text_of, Said, Ty, Walk},
};
use crate::{DocMember, DocParam, MemberKind};

fn only(text: impl Into<String>) -> Option<Said> {
    Some((text.into(), Vec::new()))
}
fn lines(f: &Node) -> String {
    format!("lines {} to {}", f.l[0] + 1, f.l[2] + 1)
}
fn with(args: &str) -> String {
    if args.is_empty() {
        String::new()
    } else {
        format!(" with {args}")
    }
}
fn plain_type(t: &str) -> &str {
    match t {
        "float" | "double" | "int" | "int64" => "number",
        "bool" | "boolean" => "true or false value",
        "string" => "text",
        "Tuple" => "list of values",
        "Variant" => "value",
        "Array" => "list",
        "Dictionary" => "table",
        "Instances" | "Objects" => "list of objects",
        _ => t,
    }
}
const NONE: &str = ", or nil if there is none";

impl Walk<'_> {
    /// The text itself when it is short enough to stand in a sentence.
    fn quote(&self, e: &Node, limit: usize) -> Option<String> {
        let t = self.text(e.l);
        (!t.contains('\n') && !t.is_empty() && t.chars().count() <= limit)
            .then(|| format!("`{}`", t.replace('`', "\"")))
    }
    fn doc(&self, page: &str, values: Option<usize>) -> Option<&DocMember> {
        let (owner, name) = page.rsplit_once('.')?;
        self.facts
            .own(owner, name)
            .and_then(|f| f.doc)
            .or_else(|| match values {
                Some(values) => self.facts.way(owner, name, values),
                None => self.facts.part(owner, name),
            })
            .or_else(|| {
                let list = self.facts.page("enum", owner)?;
                list.members.iter().find(|m| m.name == name)
            })
    }
    /// What the page says about it in one short sentence, with a space in front. `values` of a call are
    /// counted, because each way to call it has its own sentence.
    fn note(&self, page: &str, values: Option<usize>) -> String {
        let text = self
            .doc(page, values)
            .map(|d| first_sentence(&d.summary, 150))
            .unwrap_or_default();
        if text.is_empty() {
            text
        } else {
            format!(" {text}")
        }
    }

    pub fn describe(&self, e: &Node) -> Option<Said> {
        self.describe_known(e).or_else(|| {
            if e.k == Kind::Function {
                return None;
            }
            let q = self.quote(e, 45)?;
            only(if e.k == Kind::Call {
                format!("the result of {q}")
            } else {
                q
            })
        })
    }
    fn describe_known(&self, e: &Node) -> Option<Said> {
        match e.k {
            Kind::Group => self.describe(e.e.as_ref()?),
            Kind::String => only(if e.v.chars().count() <= 40 && !e.v.contains('\n') {
                format!("\"{}\"", e.v)
            } else {
                "a piece of text".into()
            }),
            Kind::Number | Kind::Bool | Kind::Nil => only(self.text(e.l)),
            Kind::Local => only(format!("`{}`", e.name)),
            Kind::Interp => only(match self.quote(e, 60) {
                Some(q) => format!("the text {} (braces filled in)", &q[1..q.len() - 1]),
                None => "a text built from several values".into(),
            }),
            Kind::Global => {
                let (text, page) = match e.name.as_str() {
                    "game" => ("the game", "Roblox globals.game"),
                    "workspace" => ("the Workspace", "Roblox globals.workspace"),
                    "script" => ("this script", "Roblox globals.script"),
                    name => return only(format!("`{name}`")),
                };
                Some((text.into(), vec![page.into()]))
            }
            Kind::Function => only(if e.l[2] > e.l[0] {
                format!("a function ({})", lines(e))
            } else {
                "a function".into()
            }),
            Kind::Table => self.describe_table(e),
            Kind::Cast => {
                let (text, mut pages) = self.describe(e.e.as_ref()?)?;
                let t = self.text(e.t.as_ref()?.l);
                let class = t.trim().trim_end_matches('?');
                if self.facts.is_class(class) {
                    pages.push(class.into())
                }
                Some((format!("{text} (treated as a {})", t.trim()), pages))
            }
            Kind::IndexName => self.describe_member(e),
            Kind::Call => self.describe_call(e),
            Kind::Binary => {
                let word = match e.op.as_str() {
                    "+" => "plus",
                    "-" => "minus",
                    "*" => "times",
                    "/" => "divided by",
                    ".." => "joined with",
                    "%" => "modulo",
                    "//" => "divided (whole part) by",
                    "^" => "to the power of",
                    _ => {
                        let (text, pages) = self.condition(e)?;
                        return Some((format!("whether {text}"), pages));
                    }
                };
                let sides = self
                    .describe(e.a.as_ref()?)
                    .zip(self.describe(e.b.as_ref()?))
                    .filter(|(a, b)| a.0.len() + b.0.len() < 90);
                match sides {
                    Some((a, b)) => Some((format!("{} {word} {}", a.0, b.0), [a.1, b.1].concat())),
                    None => only(format!("the value of {}", self.quote(e, 50)?)),
                }
            }
            Kind::Unary => {
                let (text, pages) = self.describe(e.e.as_ref()?)?;
                let lead = match e.op.as_str() {
                    "#" => "the number of items in",
                    "-" => "minus",
                    "not" => "the opposite of",
                    _ => return None,
                };
                Some((format!("{lead} {text}"), pages))
            }
            Kind::IfElse => only(format!("the value of {}", self.quote(e, 50)?)),
            _ => None,
        }
    }
    fn describe_table(&self, e: &Node) -> Option<Said> {
        let count = || match e.items.len() {
            0 => "an empty table".to_string(),
            1 => "a table with one entry".into(),
            n => format!("a table with {n} entries"),
        };
        if e.items.is_empty() || e.items.len() > 3 || e.items.iter().any(|i| i.kind != "record") {
            return only(count());
        }
        let parts: Option<Vec<_>> = e
            .items
            .iter()
            .map(|i| {
                let value = self.describe(i.value.as_ref()?)?.0;
                Some(format!("{} = {value}", i.key.as_ref()?.v))
            })
            .collect();
        only(parts.map_or_else(count, |p| format!("a table with {}", p.join(", "))))
    }
    fn describe_member(&self, e: &Node) -> Option<Said> {
        let on = e.e.as_ref()?;
        let name = &e.name;
        if on.k == Kind::Global && on.name == "script" && name == "Parent" {
            return Some((
                "the object this script is inside".into(),
                vec!["Instance.Parent".into(), "Roblox globals.script".into()],
            ));
        }
        let base = self.ty(on);
        match &base {
            Some(Ty::Enums) => {
                return self.facts.is_enum(name).then(|| {
                    (
                        format!("the {name} list of choices (Enum.{name})"),
                        vec![name.clone()],
                    )
                })
            }
            Some(Ty::Enum(list)) => {
                return self.has_choice(list, name).then(|| {
                    (
                        format!("`Enum.{list}.{name}`"),
                        vec![format!("{list}.{name}")],
                    )
                })
            }
            _ => {}
        }
        let (of, mut pages) = self.describe(on)?;
        let mut add = |text: String, more: Vec<String>| {
            pages.extend(more);
            Some((text, std::mem::take(&mut pages)))
        };
        match base? {
            base @ Ty::Object { .. } => {
                let Ty::Object { class, .. } = &base else {
                    return None;
                };
                let found = self.facts.member(class, name);
                if name == "Parent" && (found.is_some() || class == "Instance") {
                    return add(
                        format!("the object that {of} is inside"),
                        vec!["Instance.Parent".into()],
                    );
                }
                if let Some(found) = found {
                    let page = vec![format!("{}.{name}", found.owner)];
                    let kind = |k, word| {
                        found.is(k)
                            || (found.api.is_none()
                                && found.doc.is_some_and(|d| d.member_kind == word))
                    };
                    return if kind(MemberKind::Property, "property") {
                        add(format!("the {name} of {of}"), page)
                    } else if kind(MemberKind::Event, "event") {
                        add(format!("the {name} event of {of}"), page)
                    } else {
                        None
                    };
                }
                if !self.facts.known(name) {
                    return add(format!("the child named \"{name}\" of {of}"), vec![]);
                }
                let inner = self.inside(&base, name)?;
                matches!(inner, Ty::Event { .. }).then(|| {
                    add(
                        format!("the {name} event of {of}"),
                        self.event_pages(&inner),
                    )
                })?
            }
            Ty::Data(t) | Ty::Maker(t) => {
                let d = self.facts.part(&t, name)?;
                (d.member_kind == "property")
                    .then(|| add(format!("the {name} of {of}"), vec![format!("{t}.{name}")]))?
            }
            Ty::Library(lib) => {
                self.facts.part(&lib, name)?;
                let page = format!("{lib}.{name}");
                Some((format!("`{page}`"), vec![page]))
            }
            _ => None,
        }
    }
    /// All arguments in one phrase, empty when there are none.
    fn arguments(&self, args: &[Node], params: Option<&[DocParam]>) -> Option<Said> {
        // Many pages describe one way to call it only, so names count only when the number fits.
        let params = params.filter(|p| p.len() == args.len());
        let mut said = Vec::new();
        let mut pages = Vec::new();
        for (i, a) in args.iter().enumerate() {
            let (mut text, more) = self.describe(a)?;
            if args.len() > 1 && (text.contains(" and ") || text.contains(" with ")) {
                text = self.quote(a, 45)?
            }
            pages.extend(more);
            let bare = matches!(a.k, Kind::Number | Kind::Bool)
                || (a.k == Kind::String && text != "a piece of text");
            // `n` or `val` in front of a number says nothing.
            let useful = |n: &&str| !matches!(*n, "" | "n" | "n0" | "n1" | "val");
            match params.map(|p| p[i].name.as_str()).filter(useful) {
                Some(name) if bare => said.push(format!("{name} {text}")),
                _ => said.push(text),
            }
        }
        let last = said.pop().unwrap_or_default();
        Some(if said.is_empty() {
            (last, pages)
        } else {
            (format!("{} and {last}", said.join(", ")), pages)
        })
    }
    fn describe_call(&self, e: &Node) -> Option<Said> {
        let f = e.f.as_ref()?;
        let name = f.name.as_str();
        let args = |params| self.arguments(&e.args, params);
        let way = |owner: &str| {
            let d = self.facts.way(owner, name, e.args.len())?;
            Some(d.parameters.as_slice())
        };
        match f.k {
            Kind::Global if !self.own_globals.contains(name) => {
                if name == "require" && e.args.len() == 1 {
                    if let Some(module) = self.quote(&e.args[0], 60) {
                        return Some((
                            format!("what the module {module} gives back"),
                            vec!["Luau globals.require".into()],
                        ));
                    }
                }
                let owner = self.facts.n.globals.get(name)?;
                let (text, mut pages) = args(way(owner))?;
                pages.push(format!("{owner}.{name}"));
                Some((format!("the result of {name}{}", with(&text)), pages))
            }
            Kind::Local if self.functions.contains_key(&f.id) => {
                let (text, pages) = args(None)?;
                Some((
                    format!("the result of the function `{name}`{}", with(&text)),
                    pages,
                ))
            }
            Kind::IndexName => {
                let on = f.e.as_ref()?;
                match self.ty(on)? {
                    Ty::Object { class, .. } => self.describe_method(e, f, &class),
                    Ty::Event { .. } if name == "Wait" => {
                        let (event, mut pages) = self.describe(on)?;
                        pages.push("RBXScriptSignal.Wait".into());
                        Some((
                            format!("the values of {event}, waiting until it fires"),
                            pages,
                        ))
                    }
                    Ty::Maker(t) if t == "Instance" && name == "new" => {
                        let class = text_of(e.args.first()).filter(|s| self.facts.is_class(s))?;
                        let mut pages = vec![class.to_string(), "Instance.new".into()];
                        if let Some((parent, more)) = e.args.get(1).and_then(|p| self.describe(p)) {
                            pages.extend(more);
                            return Some((format!("a new {class} placed inside {parent}"), pages));
                        }
                        Some((format!("a new {class}"), pages))
                    }
                    Ty::Maker(owner) | Ty::Library(owner) => {
                        let d = self.facts.part(&owner, name)?;
                        let (text, mut pages) = args(way(&owner))?;
                        pages.push(format!("{owner}.{name}"));
                        if d.member_kind != "constructor" {
                            let text = format!("the result of {owner}.{name}{}", with(&text));
                            return Some((text, pages));
                        }
                        let from = if text.is_empty() {
                            text
                        } else {
                            format!(" made from {text}")
                        };
                        Some((format!("a {owner}{from}"), pages))
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }
    fn describe_method(&self, e: &Node, f: &Node, class: &str) -> Option<Said> {
        let name = f.name.as_str();
        let (on, mut pages) = self.describe(f.e.as_ref()?)?;
        let word = text_of(e.args.first());
        let known = word.filter(|w| self.facts.is_class(w));
        let mut page = format!("Instance.{name}");
        let text = match (name, word, known) {
            ("GetService" | "FindService", _, Some(service)) => {
                page = "ServiceProvider.GetService".into();
                pages.push(service.into());
                format!("the {service} service")
            }
            ("FindFirstChild", Some(child), _) => {
                format!("the child named \"{child}\" of {on}{NONE}")
            }
            ("WaitForChild", Some(child), _) => {
                format!("the child named \"{child}\" of {on}, waiting until it exists")
            }
            ("FindFirstChildOfClass", _, Some(of)) => {
                format!("the first {of} inside {on}{NONE}")
            }
            ("FindFirstChildWhichIsA", _, Some(of)) => {
                format!("the first child of {on} that is a {of}, or nil")
            }
            ("FindFirstAncestorOfClass", _, Some(of)) => {
                format!("the nearest {of} that {on} is inside, or nil")
            }
            ("GetChildren", ..) => format!("the list of children of {on}"),
            ("GetDescendants", ..) => format!("the list of everything inside {on}"),
            ("Clone", ..) => format!("a copy of {on}"),
            ("IsA", Some(of), _) => format!("whether {on} is a {of}"),
            _ => {
                let found = self.facts.member(class, name)?;
                let (text, more) =
                    self.arguments(&e.args, found.doc.map(|d| d.parameters.as_slice()))?;
                pages.extend(more);
                page = format!("{}.{name}", found.owner);
                format!("the result of calling {name} on {on}{}", with(&text))
            }
        };
        if name.starts_with("FindFirst") && name != "FindFirstChild" {
            pages.extend(known.map(Into::into))
        }
        pages.push(page);
        Some((text, pages))
    }
    fn condition(&self, e: &Node) -> Option<Said> {
        match e.k {
            Kind::Group => return self.condition(e.e.as_ref()?),
            Kind::Bool => return None,
            Kind::Binary => {
                let (a, b) = (e.a.as_ref()?, e.b.as_ref()?);
                let word = match e.op.as_str() {
                    "==" => "equals",
                    "~=" => "is not",
                    "<" => "is less than",
                    ">" => "is greater than",
                    "<=" => "is at most",
                    ">=" => "is at least",
                    "and" | "or" => {
                        let (a, b) = (self.condition(a)?, self.condition(b)?);
                        return Some((format!("{} {} {}", a.0, e.op, b.0), [a.1, b.1].concat()));
                    }
                    _ => return None,
                };
                let (a, b) = (self.describe(a)?, self.describe(b)?);
                return Some((format!("{} {word} {}", a.0, b.0), [a.1, b.1].concat()));
            }
            Kind::Unary if e.op == "not" => {
                let inner = e.e.as_ref()?;
                let (text, pages) = self.describe(inner)?;
                let is = if self.ty(inner) == Some(Ty::Plain("boolean")) {
                    "is false"
                } else {
                    "is nil or false"
                };
                return Some((format!("{} {is}", text.trim_end_matches(NONE)), pages));
            }
            _ => {}
        }
        let (text, pages) = self.describe(e)?;
        Some((
            match self.ty(e) {
                Some(Ty::Plain("boolean")) => format!("{text} is true"),
                Some(Ty::Object { .. }) => format!("{} exists", text.trim_end_matches(NONE)),
                _ if e.k == Kind::Call => format!("{} exists", text.trim_end_matches(NONE)),
                _ => format!("{text} is not nil or false"),
            },
            pages,
        ))
    }

    // Whole statements.

    pub(super) fn explain_local(&mut self, s: &Node) {
        let line = s.l[0];
        let names: Vec<_> = s.vars.iter().map(|v| format!("`{}`", v.name)).collect();
        let several = if names.len() > 1 { "s" } else { "" };
        if s.values.is_empty() {
            let text = format!(
                "Makes the local variable{several} {}, with no value yet.",
                names.join(", ")
            );
            return self.say(line, text, vec![]);
        }
        let ([v], [name]) = (s.values.as_slice(), names.as_slice()) else {
            if let [v] = s.values.as_slice() {
                if let Some((text, pages)) = self.describe(v) {
                    let text = format!("Stores the values of {text} in {}.", names.join(" and "));
                    self.say(line, text, pages)
                }
                return;
            }
            let all: Option<Vec<Said>> = s.values.iter().map(|v| self.describe(v)).collect();
            if let Some(all) = all.filter(|a| a.len() == names.len()) {
                let parts: Vec<_> = names
                    .iter()
                    .zip(&all)
                    .map(|(n, d)| format!("{n} = {}", d.0))
                    .collect();
                let pages = all.iter().flat_map(|d| d.1.clone()).collect();
                self.say(line, format!("Makes {}.", parts.join(", ")), pages)
            }
            return;
        };
        if v.k == Kind::Function {
            let text = format!(
                "Stores a function in {name} ({}); it runs only when called.",
                lines(v)
            );
            return self.say(line, text, vec![]);
        }
        if let (Kind::Binary, "or", Some(a), Some(b)) = (v.k, v.op.as_str(), &v.a, &v.b) {
            if let Some((a, b)) = self.describe(a).zip(self.describe(b)) {
                let text = format!("{name} gets {}, or {} if that is nil or false.", a.0, b.0);
                return self.say(line, text, [a.1, b.1].concat());
            }
        }
        let Some((text, pages)) = self.describe(v) else {
            return;
        };
        let mut text = format!("{name} gets {text}.");
        let made = text_of(v.args.first()).filter(|class| {
            v.f.as_ref()
                .is_some_and(|f| matches!(f.name.as_str(), "GetService" | "new"))
                && self.ty(v) == Some(Ty::object(class, true))
        });
        let about = made.map(|m| (m, self.facts.summary(m)));
        if let Some((made, about)) = about.filter(|a| !a.1.is_empty()) {
            text += &format!(" {made}: {about}")
        } else if matches!(v.k, Kind::IndexName | Kind::Call) {
            let page = pages.iter().rfind(|p| {
                p.contains('.') && !p.starts_with("Roblox globals") && *p != "Instance.Parent"
            });
            text += &page
                .map(|p| self.note(p, v.f.as_ref().map(|_| v.args.len())))
                .unwrap_or_default()
        }
        self.say(line, text, pages)
    }
    pub(super) fn explain_assign(&mut self, s: &Node) {
        let line = s.l[0];
        let ([to], [value]) = (s.vars.as_slice(), s.values.as_slice()) else {
            return;
        };
        let Some((text, more)) = self.describe(value) else {
            return;
        };
        let name = &to.name;
        let said = match to.k {
            Kind::Local => Some((format!("Changes `{name}` to {text}."), more)),
            Kind::Global => Some((
                format!("Sets the global variable `{name}` to {text}."),
                more,
            )),
            Kind::Index => {
                let on = to.e.as_ref().and_then(|e| self.describe(e));
                let key = to.i.as_ref().and_then(|e| self.describe(e));
                on.zip(key).map(|(on, key)| {
                    (
                        format!("Sets the entry {} of {} to {text}.", key.0, on.0),
                        [on.1, key.1, more].concat(),
                    )
                })
            }
            Kind::IndexName => self.explain_set(to, value, text, more),
            _ => None,
        };
        if let Some((text, pages)) = said {
            self.say(line, text, pages)
        }
    }
    fn explain_set(
        &self,
        to: &Node,
        value: &Node,
        text: String,
        more: Vec<String>,
    ) -> Option<Said> {
        let on = to.e.as_ref()?;
        let name = &to.name;
        let (of, mut pages) = self.describe(on)?;
        let class = match self.ty(on) {
            Some(Ty::Object { class, .. }) => class,
            Some(_) => return None,
            None => {
                pages.extend(more);
                return Some((format!("Sets `{name}` of {of} to {text}."), pages));
            }
        };
        let Some(found) = self.facts.member(&class, name) else {
            // Of an unknown class only what is sure.
            let property = class == "Instance" && self.facts.n.properties.contains(name);
            pages.extend(more);
            return property.then(|| (format!("Sets the {name} of {of} to {text}."), pages));
        };
        let page = format!("{}.{name}", found.owner);
        let note = self.note(&page, None);
        if found.is(MemberKind::Callback) && value.k == Kind::Function {
            pages.push(page);
            return Some((
                format!(
                    "Sets the {name} callback of {of} to the function on {}.{note}",
                    lines(value)
                ),
                pages,
            ));
        }
        if !found.is(MemberKind::Property) {
            return None;
        }
        pages.extend(more);
        pages.push(page);
        Some((
            if name == "Parent" {
                if value.k == Kind::Nil {
                    format!("Takes {of} out of the game's tree of objects.")
                } else {
                    format!("Puts {of} inside {text}.")
                }
            } else {
                format!("Sets the {name} of {of} to {text}.{note}")
            },
            pages,
        ))
    }
    pub(super) fn explain_compound(&mut self, s: &Node) {
        let (Some(to), Some(value)) = (
            s.var.as_ref().and_then(|v| self.describe(v)),
            s.value.as_ref().and_then(|v| self.describe(v)),
        ) else {
            return;
        };
        let text = match s.op.trim_end_matches('=') {
            "+" => format!("Adds {} to {}.", value.0, to.0),
            "-" => format!("Subtracts {} from {}.", value.0, to.0),
            "*" => format!("Multiplies {} by {}.", to.0, value.0),
            "/" => format!("Divides {} by {}.", to.0, value.0),
            ".." => format!("Appends {} to {}.", value.0, to.0),
            _ => return,
        };
        self.say(s.l[0], text, [value.1, to.1].concat())
    }
    /// A call that stands alone on its line.
    pub(super) fn explain_call(&mut self, s: &Node) {
        let Some(e) = s.e.as_ref().filter(|e| e.k == Kind::Call) else {
            return;
        };
        let Some(f) = &e.f else { return };
        let said = match f.k {
            Kind::IndexName if f.op == ":" && matches!(f.name.as_str(), "Connect" | "Once") => {
                self.explain_connect(e, f)
            }
            Kind::IndexName => self.explain_method(e, f),
            Kind::Local | Kind::Global => self.explain_plain_call(e, f),
            _ => None,
        };
        if let Some((text, pages)) = said {
            self.say(s.l[0], text, pages)
        }
    }
    fn explain_connect(&self, e: &Node, f: &Node) -> Option<Said> {
        let on = f.e.as_ref()?;
        let handler = e.args.first()?;
        let (event, mut pages) = self.describe(on)?;
        let when = if f.name == "Connect" {
            "Each time"
        } else {
            "The first time"
        };
        let what = match handler.k {
            Kind::Function if handler.l[2] > handler.l[0] => {
                format!("runs the function on {}", lines(handler))
            }
            Kind::Function => "runs the function on this line".into(),
            Kind::Local => format!("runs `{}`", handler.name),
            _ => return None,
        };
        let mut text = format!("{when} {event} fires, {what}.");
        let ty = self.ty(on);
        let Some(Ty::Event { owner, name }) = &ty else {
            return Some((text, pages));
        };
        let ty = ty.as_ref()?;
        let given: Vec<_> = handler
            .args
            .iter()
            .zip(self.event_values(ty))
            .map(|(a, (name, t))| {
                let t = plain_type(&t);
                if a.name == name || name == "value" {
                    format!("`{}` is a {t}", a.name)
                } else {
                    format!("`{}` is the {name} (a {t})", a.name)
                }
            })
            .collect();
        if !given.is_empty() {
            text += &format!(" {}.", given.join("; "))
        }
        if let Some(owner) = owner {
            let note = self.note(&format!("{owner}.{name}"), None);
            if !note.is_empty() {
                text += &format!(" {name}:{note}")
            }
        }
        pages.extend(self.event_pages(ty));
        pages.push(format!("RBXScriptSignal.{}", f.name));
        Some((text, pages))
    }
    fn explain_plain_call(&self, e: &Node, f: &Node) -> Option<Said> {
        let name = f.name.as_str();
        let built_in = (f.k == Kind::Global && !self.own_globals.contains(name))
            .then(|| self.facts.n.globals.get(name))
            .flatten();
        let Some(owner) = built_in else {
            let (args, pages) = self.arguments(&e.args, None)?;
            let at = (f.k == Kind::Local)
                .then(|| self.functions.get(&f.id))
                .flatten()
                .map(|at| format!(" (defined on line {})", at + 1))
                .unwrap_or_default();
            return Some((
                format!("Runs the function `{name}`{at}{}.", with(&args)),
                pages,
            ));
        };
        let page = format!("{owner}.{name}");
        if matches!(name, "print" | "warn") {
            let (args, mut pages) = self.arguments(&e.args, None)?;
            pages.push(page);
            let shown = if args.is_empty() {
                "an empty line"
            } else {
                &args
            };
            let how = if name == "warn" { " as a warning" } else { "" };
            return Some((format!("Shows {shown} in the Output window{how}."), pages));
        }
        let d = self.facts.way(owner, name, e.args.len());
        let (args, mut pages) = self.arguments(&e.args, d.map(|d| d.parameters.as_slice()))?;
        let text = format!(
            "Calls {name}{}.{}",
            with(&args),
            self.note(&page, Some(e.args.len()))
        );
        pages.push(page);
        Some((text, pages))
    }
    fn explain_method(&self, e: &Node, f: &Node) -> Option<Said> {
        let on = f.e.as_ref()?;
        let name = &f.name;
        let (of, mut pages) = self.describe(on)?;
        let base = self.ty(on);
        let (page, params, whole) = match &base {
            Some(Ty::Object { class, .. }) => {
                let found: Found = self
                    .facts
                    .member(class, name)
                    .filter(|m| m.is(MemberKind::Function))?;
                (
                    format!("{}.{name}", found.owner),
                    found.doc.map(|d| d.parameters.as_slice()),
                    format!("Calls {name} on {of}"),
                )
            }
            Some(Ty::Library(t) | Ty::Maker(t) | Ty::Data(t)) => {
                self.facts.part(t, name)?;
                let page = format!("{t}.{name}");
                let d = self.facts.way(t, name, e.args.len());
                (
                    page.clone(),
                    d.map(|d| d.parameters.as_slice()),
                    format!("Calls {page}"),
                )
            }
            _ => {
                let (args, more) = self.arguments(&e.args, None)?;
                pages.extend(more);
                return Some((format!("Calls {name} on {of}{}.", with(&args)), pages));
            }
        };
        let (args, more) = self.arguments(&e.args, params)?;
        pages.extend(more);
        let text = format!(
            "{whole}{}.{}",
            with(&args),
            self.note(&page, Some(e.args.len()))
        );
        pages.push(page);
        Some((text, pages))
    }
    pub(super) fn explain_function(
        &mut self,
        s: &Node,
        f: &Node,
        name: &str,
        event: Option<&(Ty, usize)>,
    ) {
        let params: Vec<_> = f.args.iter().map(|a| format!("`{}`", a.name)).collect();
        let params = match params.len() {
            0 => String::new(),
            1 => format!(" with parameter {}", params[0]),
            _ => format!(" with parameters {}", params.join(", ")),
        };
        let span = if s.l[2] > s.l[0] {
            lines(s)
        } else {
            "this line".into()
        };
        let mut text = format!("Defines the function `{name}`{params} ({span}).");
        let mut pages = Vec::new();
        if let Some((ty @ Ty::Event { owner, name }, at)) = event {
            let shown = match owner {
                Some(owner) => format!("{owner}.{name}"),
                None => format!("the {name} event"),
            };
            text += &format!(
                " It runs each time {shown} fires (connected on line {}).",
                at + 1
            );
            pages = self.event_pages(ty)
        } else {
            text += " It runs only when it is called."
        }
        self.say(s.l[0], text, pages)
    }
    /// Whether all it does is to stop here.
    pub(super) fn explain_if(&mut self, s: &Node, lead: &str) -> bool {
        let line = s.l[0];
        let check = s.c.as_ref().and_then(|c| self.condition(c));
        let leaves = s.then.as_ref().is_some_and(|t| {
            matches!(t.body.as_slice(), [r] if r.k == Kind::Return && r.list.is_empty() && r.l[0] == line)
        });
        let known = check.is_some();
        let (check, pages) =
            check.unwrap_or_else(|| ("the condition on this line holds".into(), vec![]));
        let text = match (leaves, known) {
            (true, true) => format!("Stops here if {check}."),
            (true, false) => format!("Stops here when {check}."),
            _ => format!("{lead} {check}, runs the lines below."),
        };
        self.say(line, text, pages);
        leaves
    }
    pub(super) fn explain_while(&mut self, s: &Node) {
        let Some(c) = &s.c else { return };
        let (text, pages) = if c.k == Kind::Bool && c.yes {
            (
                "Repeats the lines inside forever, until something stops the loop or the script."
                    .into(),
                vec![],
            )
        } else {
            let (check, pages) = self
                .condition(c)
                .unwrap_or_else(|| ("the condition on this line holds".into(), vec![]));
            (
                format!("Repeats the lines inside as long as {check}."),
                pages,
            )
        };
        self.say(s.l[0], text, pages)
    }
    pub(super) fn explain_repeat(&mut self, s: &Node) {
        let (check, pages) =
            s.c.as_ref()
                .and_then(|c| self.condition(c))
                .unwrap_or_else(|| ("the condition after `until` holds".into(), vec![]));
        self.say(
            s.l[0],
            format!("Runs the lines inside, again and again, until {check}."),
            pages,
        )
    }
    pub(super) fn explain_count(&mut self, s: &Node) {
        let part = |p: &Option<Box<Node>>| p.as_ref().and_then(|p| self.describe(p));
        let (Some(var), Some(a), Some(b)) = (&s.var, part(&s.from), part(&s.to)) else {
            return;
        };
        let step = part(&s.step)
            .map(|s| format!(", stepping by {}", s.0))
            .unwrap_or_default();
        let text = format!(
            "Repeats the lines inside with `{}` counting from {} to {}{step}.",
            var.name, a.0, b.0
        );
        self.say(s.l[0], text, [a.1, b.1].concat())
    }
    pub(super) fn explain_each(&mut self, s: &Node) {
        let [value] = s.values.as_slice() else { return };
        // `ipairs(list)` and `pairs(list)` go through the list itself.
        let walker = value
            .f
            .as_ref()
            .filter(|f| {
                value.k == Kind::Call
                    && f.k == Kind::Global
                    && matches!(f.name.as_str(), "ipairs" | "pairs")
            })
            .map(|f| f.name.as_str());
        let list = walker.and(value.args.first()).unwrap_or(value);
        let holds = match self.ty(list) {
            Some(Ty::List(of)) => Some(*of),
            _ => None,
        };
        if let Some(first) = s.vars.first() {
            self.bind(
                first,
                (walker == Some("ipairs")).then_some(Ty::Plain("number")),
            )
        }
        if let Some(second) = s.vars.get(1) {
            self.bind(second, holds)
        }
        let Some((text, pages)) = self.describe(list) else {
            return;
        };
        let key = if walker == Some("ipairs") {
            "position"
        } else {
            "key"
        };
        let names: Vec<_> = s.vars.iter().map(|v| format!("`{}`", v.name)).collect();
        let roles = match names.as_slice() {
            [first, item, ..] if first == "`_`" => format!("{item} as the item"),
            [first, item] => format!("{first} as its {key} and {item} as the item"),
            [first] if walker.is_some() => format!("{first} as its {key}"),
            _ => names.join(" and "),
        };
        self.say(
            s.l[0],
            format!("Goes through every item in {text}, with {roles}."),
            pages,
        )
    }
    pub(super) fn explain_return(&mut self, s: &Node) {
        let line = s.l[0];
        if s.list.is_empty() {
            let what = if self.outermost { "script" } else { "function" };
            return self.say(line, format!("Stops the {what} here."), vec![]);
        }
        let all: Option<Vec<Said>> = s.list.iter().map(|v| self.describe(v)).collect();
        let Some(all) = all else { return };
        let text: Vec<_> = all.iter().map(|d| d.0.as_str()).collect();
        let text = text.join(" and ");
        let text = if self.outermost {
            format!("Gives {text} to any script that requires this module.")
        } else {
            format!("Gives back {text} from the function.")
        };
        self.say(line, text, all.into_iter().flat_map(|d| d.1).collect())
    }
}

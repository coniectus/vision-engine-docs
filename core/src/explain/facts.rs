//! The documentation as the explainer sees it. Whatever it says about Roblox comes from here.
use crate::{catalog::Catalog, Class, DocEntity, DocMember, Member, MemberKind};
use regex::{Regex, RegexSet};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    sync::LazyLock,
};

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a fixed pattern")
}

/// Names the explainer needs in another order than the catalog keeps them.
#[derive(Default)]
pub struct Names {
    /// Every class that has a member of this name itself.
    pub owners: HashMap<String, Vec<String>>,
    pub properties: BTreeSet<String>,
    pub functions: BTreeSet<String>,
    children: HashMap<String, Vec<String>>,
    /// Global function or value to the page that describes it.
    pub globals: HashMap<String, String>,
}
impl Names {
    pub fn new(c: &Catalog) -> Self {
        let mut n = Self::default();
        let mut owners: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
        for (name, class) in &c.classes {
            if let Some(parent) = &class.superclass {
                n.children
                    .entry(parent.clone())
                    .or_default()
                    .push(name.clone())
            }
            for m in &class.members {
                owners.entry(&m.name).or_default().insert(name);
                match m.kind {
                    MemberKind::Property => n.properties.insert(m.name.clone()),
                    MemberKind::Function | MemberKind::Callback => {
                        n.functions.insert(m.name.clone())
                    }
                    MemberKind::Event => false,
                };
            }
        }
        for ((kind, name), doc) in &c.docs {
            for m in &doc.members {
                match kind.as_str() {
                    "class" => {
                        owners.entry(&m.name).or_default().insert(name);
                    }
                    "global" => {
                        n.globals.insert(m.name.clone(), name.clone());
                    }
                    _ => {}
                }
            }
        }
        n.owners = owners
            .into_iter()
            .map(|(k, v)| (k.into(), v.into_iter().map(Into::into).collect()))
            .collect();
        n
    }
}

/// A member as the engine lists it and as its page describes it. One of both can be missing.
#[derive(Clone, Copy)]
pub struct Found<'a> {
    pub owner: &'a str,
    pub api: Option<&'a Member>,
    pub doc: Option<&'a DocMember>,
}
impl Found<'_> {
    pub fn is(&self, kind: MemberKind) -> bool {
        self.api.is_some_and(|m| m.kind == kind)
    }
}

/// Why something is old, what to use now, and the page that says so.
#[derive(Clone)]
pub struct Old {
    pub text: String,
    pub now: Option<String>,
    pub page: String,
}

#[derive(Clone, Copy)]
pub struct Facts<'a> {
    pub c: &'a Catalog,
    pub n: &'a Names,
}

impl<'a> Facts<'a> {
    pub fn class(self, name: &str) -> Option<&'a Class> {
        self.c.classes.get(name)
    }
    pub fn is_class(self, name: &str) -> bool {
        self.c.classes.contains_key(name)
    }
    pub fn page(self, kind: &str, name: &str) -> Option<&'a DocEntity> {
        self.c.doc(kind, name)
    }
    pub fn is_library(self, name: &str) -> bool {
        self.page("library", name).is_some()
    }
    pub fn is_datatype(self, name: &str) -> bool {
        self.page("datatype", name).is_some()
    }
    pub fn is_enum(self, name: &str) -> bool {
        self.c.enums.contains_key(name)
    }
    pub fn is_a(self, class: &str, base: &str) -> bool {
        self.c.chain(class).contains(&base)
    }
    pub fn is_service(self, name: &str) -> bool {
        self.class(name).is_some_and(|c| c.caveats.has("Service"))
    }
    pub fn is_creatable(self, name: &str) -> bool {
        self.class(name)
            .is_some_and(|c| !c.caveats.has("Service") && !c.caveats.has("NotCreatable"))
    }
    /// A member of exactly this class.
    pub fn own(self, class: &str, name: &str) -> Option<Found<'a>> {
        let c = self.class(class);
        let api = c.and_then(|c| c.members.iter().find(|m| m.name == name));
        let page = self.page("class", class);
        let doc = page.and_then(|p| p.members.iter().find(|m| m.name == name));
        (api.is_some() || doc.is_some()).then(|| Found {
            owner: c
                .map(|c| c.name.as_str())
                .or(page.map(|p| p.name.as_str()))
                .unwrap_or_default(),
            api,
            doc,
        })
    }
    /// A member of this class or of one it is built on.
    pub fn member(self, class: &str, name: &str) -> Option<Found<'a>> {
        let class = &self.class(class)?.name;
        self.c
            .chain(class)
            .into_iter()
            .find_map(|c| self.own(c, name))
    }
    /// A member of a library, a datatype or the globals.
    pub fn part(self, owner: &str, name: &str) -> Option<&'a DocMember> {
        ["library", "datatype", "global"]
            .into_iter()
            .filter_map(|kind| self.page(kind, owner))
            .find_map(|p| p.members.iter().find(|m| m.name == name))
    }
    /// The same, but of several ways to call it the one with this many values, or none.
    pub fn way(self, owner: &str, name: &str, values: usize) -> Option<&'a DocMember> {
        let mut ways = ["library", "datatype", "global"]
            .into_iter()
            .filter_map(|kind| self.page(kind, owner))
            .flat_map(|p| p.members.iter().filter(|m| m.name == name));
        let first = ways.next()?;
        let Some(second) = ways.next() else {
            return Some(first);
        };
        [first, second]
            .into_iter()
            .chain(ways)
            .find(|m| m.parameters.len() == values)
    }
    pub fn parts(self, owner: &str) -> Vec<&'a str> {
        ["library", "datatype"]
            .into_iter()
            .filter_map(|kind| self.page(kind, owner))
            .flat_map(|p| p.members.iter().map(|m| m.name.as_str()))
            .collect()
    }
    /// Every class with this member, as far as the engine lists it.
    pub fn owners(self, name: &str) -> Vec<Found<'a>> {
        self.n
            .owners
            .get(name)
            .into_iter()
            .flatten()
            .filter_map(|c| self.own(c, name))
            .filter(|f| f.api.is_some())
            .collect()
    }
    pub fn known(self, name: &str) -> bool {
        self.n.owners.contains_key(name)
    }
    /// The member when every class that has it gives it the same kind and types.
    pub fn agreed(self, name: &str) -> Option<Found<'a>> {
        let all = self.owners(name);
        let first = all.first()?.api?;
        all.iter()
            .all(|f| {
                f.api
                    .is_some_and(|m| m.kind == first.kind && m.signature == first.signature)
            })
            .then(|| all.into_iter().min_by_key(|f| self.c.chain(f.owner).len()))?
    }
    pub fn below(self, class: &str) -> BTreeSet<&'a str> {
        let mut out = BTreeSet::new();
        let mut todo = vec![class];
        while let Some(c) = todo.pop() {
            for child in self.n.children.get(c).into_iter().flatten() {
                if out.insert(child.as_str()) {
                    todo.push(child)
                }
            }
        }
        out
    }
    /// The short text of a class, enum or any other page of this name.
    pub fn summary(self, name: &str) -> String {
        let page = ["class", "datatype", "library", "enum"]
            .into_iter()
            .find_map(|kind| self.page(kind, name));
        page.map(|p| first_sentence(&p.summary, 150))
            .unwrap_or_default()
    }

    pub fn class_is_old(self, class: &str) -> bool {
        self.class(class).is_some_and(|c| c.caveats.is_deprecated())
            || self
                .page("class", class)
                .is_some_and(|p| !p.deprecation_message.is_empty())
    }
    pub fn old_class(self, class: &str) -> Option<Old> {
        let page = self.page("class", class);
        let (reason, about) = page
            .map(|p| (p.deprecation_message.as_str(), p.description.as_str()))
            .unwrap_or_default();
        self.old(class, None, self.class_is_old(class), reason, about)
    }
    pub fn old_member(self, found: Found) -> Option<Old> {
        let doc = found.doc;
        let flag = found.api.is_some_and(|m| m.caveats.is_deprecated())
            || doc.is_some_and(|d| !d.deprecation_message.is_empty());
        let (reason, about) = doc
            .map(|d| (d.deprecation_message.as_str(), d.description.as_str()))
            .unwrap_or_default();
        let name = found
            .api
            .map(|m| m.name.as_str())
            .or(doc.map(|d| d.name.as_str()));
        self.old(found.owner, name, flag, reason, about)
    }
    pub fn old_part(self, owner: &str, name: &str) -> Option<Old> {
        let doc = self.part(owner, name)?;
        self.old(
            owner,
            Some(name),
            !doc.deprecation_message.is_empty(),
            &doc.deprecation_message,
            &doc.description,
        )
    }
    fn old(
        self,
        owner: &str,
        name: Option<&str>,
        flag: bool,
        reason: &str,
        about: &str,
    ) -> Option<Old> {
        static MOVED: LazyLock<Regex> = LazyLock::new(|| {
            re(
                r"(?i)(?:has been|is) superseded by `?(?:Class\.)?([A-Za-z0-9_.:]+)(?:\|[^`]*)?`?\s+which should be used",
            )
        });
        let page = name.map_or_else(|| owner.to_string(), |n| format!("{owner}.{n}"));
        let about = cut(about, 3000);
        if !flag {
            // Not marked, but the page itself says that new work should use something else.
            let mut now = MOVED.captures(about)?[1].replace(':', ".");
            if !now.contains('.') && name.is_some() {
                now = format!("{owner}.{now}")
            }
            return Some(Old {
                text: format!(
                    "Its page says it has been superseded by {}, which should be used for new work.",
                    last(&now)
                ),
                now: Some(now),
                page,
            });
        }
        let raw = if reason.is_empty() { about } else { reason };
        let now = self
            .replacement(raw, owner, name)
            .or_else(|| self.replacement(about, owner, name));
        let mut text = first_sentence(raw, 220);
        if text.is_empty() {
            text = "Its page marks it as deprecated.".into()
        }
        Some(Old { text, now, page })
    }
    /// The name the text points to. Only a sentence that speaks of a replacement counts.
    fn replacement(self, raw: &str, owner: &str, name: Option<&str>) -> Option<String> {
        static NAMED: LazyLock<Regex> = LazyLock::new(|| {
            re(
                r"`(?:(?:Class|Datatype|Library|Enum|Global)\.)?([A-Za-z_][A-Za-z0-9_.:]*)(?:\(\))?(?:\|[^`]*)?`",
            )
        });
        static SPEAKS: LazyLock<Regex> = LazyLock::new(|| {
            re(
                r"(?i)instead|in favor|favour|supersed|replac|variant of|original name of|\buse\b|migrat",
            )
        });
        for sentence in split(&raw.replace('\n', " "), |c| ".!?;".contains(c), |_| true) {
            if !SPEAKS.is_match(&sentence) {
                continue;
            }
            for m in NAMED.captures_iter(&sentence) {
                let to = m[1].replace(':', ".");
                let itself = to == owner
                    || name.is_some_and(|n| {
                        to == n
                            || to == format!("{owner}.{n}")
                            || (last(&to) == n && to.split('.').next() == Some(owner))
                    });
                if itself
                    || to.starts_with("LuaGlobals")
                    || matches!(to.as_str(), "nil" | "true" | "false")
                {
                    continue;
                }
                // A short name such as `AssemblyLinearVelocity` belongs to the same owner.
                if !to.contains('.')
                    && name.is_some()
                    && self.own(owner, &to).is_some_and(|f| f.api.is_some())
                {
                    return Some(format!("{owner}.{to}"));
                }
                return Some(to);
            }
        }
        None
    }

    /// `server` or `client` with the sentence of the page that says so. The sentence is empty
    /// for a known rule that no page states.
    pub fn side_of_class(self, class: &str) -> Option<(&'static str, String)> {
        let p = self.page("class", class)?;
        side(&p.summary, &p.description)
    }
    pub fn side_of_member(self, found: Found) -> Option<(&'static str, String)> {
        let doc = found.doc?;
        if found.owner == "StarterGui" && UNSAID_CLIENT.contains(&doc.name.as_str()) {
            return Some(("client", String::new()));
        }
        side(&doc.summary, &doc.description).or_else(|| {
            let now = self.old_member(found)?.now?;
            let name = now.strip_prefix(found.owner)?.strip_prefix('.')?;
            let doc = self.own(found.owner, name)?.doc?;
            let (place, says) = side(&doc.summary, &doc.description)?;
            Some((
                place,
                format!(
                    "{} has been superseded by {name}, and: {says}",
                    found.doc?.name
                ),
            ))
        })
    }
}

/// Members of StarterGui that talk to the screen of one player. Their pages do not say so.
const UNSAID_CLIENT: [&str; 3] = ["SetCore", "GetCore", "SetCoreGuiEnabled"];

fn side(summary: &str, about: &str) -> Option<(&'static str, String)> {
    static SERVER: LazyLock<RegexSet> = LazyLock::new(|| {
        RegexSet::new([
            r"(?i)only (?:works|work) when used in a (?:server )?Script\b",
            r"(?i)can only be accessed by game servers",
            r"(?i)only (?:be )?(?:used|called|accessed) (?:on|from|by) the server",
            r"(?i)server[- ]side only",
            r"(?i)only (?:works|fires) on the server",
            r"(?i)will only work when used in a Script\b",
            r"(?i)^Fires from a Script when",
        ])
        .expect("fixed patterns")
    });
    static CLIENT: LazyLock<RegexSet> = LazyLock::new(|| {
        RegexSet::new([
            r"(?i)only works when used in a (?:client script|LocalScript)",
            r"(?i)will only work when used in a LocalScript",
            r"(?i)intended for client-side usage only",
            r"(?i)can only use it in client-side",
            r"(?i)can only be used in a LocalScript",
            r"(?i)only (?:be )?(?:used|called|accessed) (?:on|from|by) the client",
            r"(?i)only fires (?:on|in) (?:the )?(?:client|LocalScript)",
            r"(?i)only works on the client",
            r"(?i)only defined for LocalScripts",
            r"(?i)only (?:fires|runs) on the client",
            r"(?i)can only be called from (?:a )?LocalScript",
            r"(?i)^Fires from a LocalScript when",
            r"(?i)must be called from client scripts",
            r"(?i)should (?:only )?be (?:called|used) (?:on the client|(?:in|from) a LocalScript)",
            r"(?i)\bbeing used by the (?:client|local player)\b",
        ])
        .expect("fixed patterns")
    });
    static CHUNK: LazyLock<Regex> = LazyLock::new(|| re(r"#+ |\s- "));
    let text = format!("{} {}", clean(summary), cut(&clean(about), 1500));
    for chunk in CHUNK.split(&text) {
        for s in sentences(chunk) {
            if s.len() > 260 || s.contains(" lua ") {
                continue;
            }
            // A sentence about both sides is no rule.
            let both = s
                .to_lowercase()
                .replace("client to the server", "")
                .contains("client");
            let server = SERVER.is_match(&s);
            if server && !both {
                return Some(("server", s));
            }
            if CLIENT.is_match(&s) {
                return Some(("client", s));
            }
            if server {
                return Some(("server", s));
            }
        }
    }
    None
}

pub fn last(name: &str) -> &str {
    name.rsplit('.').next().unwrap_or(name)
}
/// At most this many bytes, never through a letter.
fn cut(text: &str, limit: usize) -> &str {
    let mut end = limit.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1
    }
    &text[..end]
}

/// The text of a page in plain words: `Class.Humanoid.Health` becomes Humanoid.Health.
pub fn clean(text: &str) -> String {
    static LINK: LazyLock<Regex> = LazyLock::new(|| {
        re(r"`(?:Class|Datatype|Enum|Library|Global)\.([A-Za-z0-9_.:]+?)(?:\(\))?(?:\|([^`]+))?`")
    });
    static WEB: LazyLock<Regex> = LazyLock::new(|| re(r"\[([^\]]+)\]\([^)]*\)"));
    static TAG: LazyLock<Regex> = LazyLock::new(|| re(r"<[^>]+>"));
    let text = LINK.replace_all(text, |m: &regex::Captures| {
        m.get(2)
            .map_or_else(|| m[1].replace(':', "."), |shown| shown.as_str().into())
    });
    let text = WEB.replace_all(&text, "$1");
    let text = text.replace('`', "").replace("**", "").replace('\n', " ");
    TAG.replace_all(&text, "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Splits after an end mark that is followed by a space and a fitting start.
fn split(text: &str, ends: impl Fn(char) -> bool, starts: impl Fn(char) -> bool) -> Vec<String> {
    let mut out = Vec::new();
    let mut from = 0;
    let mut before = ' ';
    for (at, ch) in text.char_indices() {
        if ch.is_whitespace()
            && ends(before)
            && text[at..].trim_start().chars().next().is_some_and(&starts)
        {
            out.push(text[from..at].trim().to_string());
            from = at;
        }
        before = ch;
    }
    out.push(text[from..].trim().to_string());
    out.retain(|s| !s.is_empty());
    out
}
fn sentences(text: &str) -> Vec<String> {
    split(
        text,
        |c| ".!?".contains(c),
        |c| c.is_ascii_uppercase() || c == '`' || c == '(',
    )
}
/// The first sentence in plain words, or nothing when it is too long to stand beside a line.
pub fn first_sentence(text: &str, limit: usize) -> String {
    sentences(&clean(text))
        .into_iter()
        .next()
        .filter(|s| s.chars().count() <= limit)
        .unwrap_or_default()
}

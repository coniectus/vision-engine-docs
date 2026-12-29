//! Goes through a script twice: once to learn what every name holds, once to speak and to check.
//! Something counts as a mistake only when the documentation proves it.
use super::{
    facts::{Facts, Found, Old},
    near::closest,
    read::{Kind, Node, Place, Spot, Tree},
};
use crate::MemberKind;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// What a name or an expression holds, as far as the documentation tells.
#[derive(Debug, Clone, PartialEq)]
pub enum Ty {
    /// An object. `exact` when its class is certain, not just a class it is built on.
    Object {
        class: String,
        exact: bool,
    },
    Plain(&'static str),
    Data(String),
    /// The table that makes a datatype, such as `Vector3` in `Vector3.new`.
    Maker(String),
    Library(String),
    Enums,
    Enum(String),
    Choice(String),
    /// No owner when the class is unknown and only events have this name.
    Event {
        owner: Option<String>,
        name: String,
    },
    Method,
    List(Box<Ty>),
}
impl Ty {
    pub fn object(class: &str, exact: bool) -> Self {
        Self::Object {
            class: class.into(),
            exact,
        }
    }
}

/// A phrase and the pages it rests on.
pub type Said = (String, Vec<String>);

pub struct Mistake {
    pub line: usize,
    pub text: String,
    pub pages: Vec<String>,
    pub kind: &'static str,
}
pub struct Outdated {
    pub line: usize,
    pub name: String,
    pub now: Option<String>,
    pub text: String,
    pub pages: Vec<String>,
}

#[derive(Clone)]
pub struct Sided {
    pub line: usize,
    pub works: &'static str,
    pub label: String,
    pub page: String,
}

pub struct Walk<'a> {
    pub facts: Facts<'a>,
    pub src: &'a str,
    pub lines: Vec<&'a str>,
    /// `server`, `client`, or nothing when it is unknown.
    side: Option<&'a str>,
    pub said: BTreeMap<usize, Vec<Said>>,
    pub mistakes: Vec<Mistake>,
    pub old: Vec<Outdated>,
    /// What works only on one side, while the side of the script is unknown.
    sided: Vec<Sided>,
    /// The one line that says where the script has to run.
    pub only: Option<Sided>,
    types: HashMap<usize, Ty>,
    /// Locals that are written again later, so their first value says nothing.
    changed: HashSet<usize>,
    /// Functions given to an event by name: the event and the line of the connection.
    handlers: HashMap<usize, (Ty, usize)>,
    /// First line of every function in a local.
    pub functions: HashMap<usize, usize>,
    /// Globals the script defines itself. They hide the built-in ones.
    pub own_globals: HashSet<String>,
    own_types: HashSet<String>,
    speaking: bool,
    /// Whether the statement at hand is the outermost of the script.
    pub outermost: bool,
}

const SCALAR: [(&str, &[&str]); 5] = [
    (
        "number",
        &[
            "float", "double", "int", "int64", "number", "int32", "int16", "int8", "uint",
        ],
    ),
    ("boolean", &["bool", "boolean"]),
    ("string", &["string"]),
    ("nil", &["null", "()", "nil", "void"]),
    ("table", &["Array", "Dictionary", "table", "Map"]),
];

pub fn text_of(e: Option<&Node>) -> Option<&str> {
    e.filter(|e| e.k == Kind::String).map(|e| e.v.as_str())
}
/// Datatypes that are never made from a text, a number or each other.
const VALUES: [&str; 13] = [
    "Vector3",
    "Vector2",
    "CFrame",
    "UDim2",
    "UDim",
    "Color3",
    "BrickColor",
    "ColorSequence",
    "NumberSequence",
    "NumberRange",
    "Rect",
    "Faces",
    "Axes",
];
/// Services that people fill with their own things.
const HOLDERS: [&str; 10] = [
    "DataModel",
    "Workspace",
    "Lighting",
    "ReplicatedStorage",
    "ReplicatedFirst",
    "ServerStorage",
    "ServerScriptService",
    "StarterGui",
    "StarterPack",
    "SoundService",
];

/// `(otherPart: BasePart, x: int)` as names and types.
fn params(signature: &str) -> Vec<(String, String)> {
    signature
        .trim()
        .strip_prefix('(')
        .and_then(|s| s.strip_suffix(')'))
        .into_iter()
        .flat_map(|s| s.split(','))
        .filter_map(|p| p.split_once(':'))
        .map(|(n, t)| {
            let ty = t.split('=').next().unwrap_or_default();
            (n.trim().into(), ty.trim().into())
        })
        .collect()
}
fn result(signature: &str) -> Option<&str> {
    signature.split_once("->").map(|(_, r)| r.trim())
}
fn hint(near: Option<String>) -> String {
    near.map(|n| format!(" Did you mean {n}?"))
        .unwrap_or_default()
}

impl<'a> Walk<'a> {
    pub fn new(facts: Facts<'a>, src: &'a str, side: Option<&'a str>) -> Self {
        Self {
            facts,
            src,
            lines: src.split('\n').collect(),
            side,
            said: BTreeMap::new(),
            mistakes: Vec::new(),
            old: Vec::new(),
            sided: Vec::new(),
            only: None,
            types: HashMap::new(),
            changed: HashSet::new(),
            handlers: HashMap::new(),
            functions: HashMap::new(),
            own_globals: HashSet::new(),
            own_types: HashSet::new(),
            speaking: false,
            outermost: false,
        }
    }

    pub fn run(mut self, tree: &Tree) -> Self {
        if !tree.errors.is_empty() || tree.root.is_none() {
            self.speaking = true;
            self.grammar(&tree.errors);
        }
        let Some(root) = &tree.root else { return self };
        self.prepare(root);
        for speaking in [false, true] {
            self.speaking = speaking;
            self.types.clear();
            self.functions.clear();
            for s in &root.body {
                self.outermost = s.k == Kind::Return;
                self.statement(s);
            }
        }
        if let Some(first) = tree.errors.iter().map(|e| e.l[0]).min() {
            // What stands after the first error may be read wrongly.
            self.said.retain(|line, _| *line < first);
            self.mistakes.retain(|m| m.kind == "grammar");
            self.old.clear();
        } else {
            self.judge_side(tree)
        }
        self
    }
    /// Nobody said where the script runs, but what it uses can say it. One script is never on both sides. A module can
    /// be, and so can a script that asks where it is.
    fn judge_side(&mut self, tree: &Tree) {
        let module = tree
            .root
            .as_ref()
            .and_then(|r| r.body.last())
            .is_some_and(|s| s.k == Kind::Return);
        let asks = ["IsServer", "IsClient", "RunContext"];
        if module || asks.iter().any(|a| self.src.contains(a)) {
            return;
        }
        let on = |works: &str| self.sided.iter().find(|s| s.works == works).cloned();
        match (on("server"), on("client")) {
            (Some(server), Some(client)) => {
                self.speaking = true;
                let (first, last) = if client.line <= server.line {
                    (client, server)
                } else {
                    (server, client)
                };
                self.mistake(
                    last.line,
                    format!(
                        "{} only works on the {}, but {} in line {} only works on the {}. One script cannot do both.",
                        capital(&last.label), last.works, first.label, first.line + 1, first.works
                    ),
                    vec![last.page, first.page],
                    "place",
                )
            }
            (one, other) => self.only = one.or(other),
        }
    }

    pub fn text(&self, l: Place) -> String {
        let [a, from, b, to] = l;
        let line = |n: usize| self.lines.get(n).copied().unwrap_or_default();
        if a == b {
            return line(a).get(from..to).unwrap_or_default().into();
        }
        let mut out = line(a).get(from..).unwrap_or_default().to_string();
        for n in a + 1..=b {
            out.push('\n');
            out += if n == b {
                line(n).get(..to).unwrap_or_default()
            } else {
                line(n)
            }
        }
        out
    }
    pub fn say(&mut self, line: usize, text: String, mut pages: Vec<String>) {
        // Nobody reads a sentence of half a page.
        if !self.speaking || text.len() > 600 {
            return;
        }
        pages.sort();
        pages.dedup();
        self.said
            .entry(line)
            .or_default()
            .push((articles(&text), pages));
    }
    pub fn mistake(
        &mut self,
        line: usize,
        text: impl Into<String>,
        pages: Vec<String>,
        kind: &'static str,
    ) {
        let text = text.into();
        if self.speaking
            && !self
                .mistakes
                .iter()
                .any(|m| m.line == line && m.text == text)
        {
            self.mistakes.push(Mistake {
                line,
                text,
                pages,
                kind,
            })
        }
    }
    fn outdated(
        &mut self,
        line: usize,
        name: String,
        now: Option<String>,
        text: String,
        pages: Vec<String>,
    ) {
        if self.speaking && !self.old.iter().any(|m| m.line == line && m.name == name) {
            self.old.push(Outdated {
                line,
                name,
                now,
                text,
                pages,
            })
        }
    }
    fn note_old(&mut self, line: usize, name: String, old: Old) {
        self.outdated(line, name, old.now, old.text, vec![old.page])
    }

    /// Finds the locals that change later and the globals the script makes.
    fn prepare(&mut self, n: &Node) {
        match n.k {
            Kind::Assign => {
                for v in &n.vars {
                    match v.k {
                        Kind::Local => {
                            self.changed.insert(v.id);
                        }
                        Kind::Global => {
                            self.own_globals.insert(v.name.clone());
                        }
                        _ => {}
                    }
                }
            }
            // A script may call its own type `DataStore`.
            Kind::TypeAlias => {
                self.own_types.insert(n.name.clone());
            }
            Kind::Compound => {
                if let Some(v) = n.var.as_ref().filter(|v| v.k == Kind::Local) {
                    self.changed.insert(v.id);
                }
            }
            Kind::Func => {
                if let Some(t) = n.target.as_ref().filter(|t| t.k == Kind::Global) {
                    self.own_globals.insert(t.name.clone());
                }
            }
            _ => {}
        }
        for child in [
            &n.e, &n.f, &n.a, &n.b, &n.c, &n.i, &n.from, &n.to, &n.step, &n.var, &n.value,
            &n.target, &n.func, &n.then, &n.other,
        ]
        .into_iter()
        .flatten()
        {
            self.prepare(child)
        }
        for list in [
            &n.body, &n.args, &n.parts, &n.vars, &n.values, &n.list, &n.stats,
        ] {
            for child in list {
                self.prepare(child)
            }
        }
        for item in &n.items {
            for child in [&item.key, &item.value].into_iter().flatten() {
                self.prepare(child)
            }
        }
    }

    // What things hold.

    /// A type name of the documentation.
    fn named(&self, name: &str) -> Option<Ty> {
        let t = name.split(',').next()?.trim().trim_end_matches('?');
        if let Some((plain, _)) = SCALAR.iter().find(|(_, all)| all.contains(&t)) {
            return Some(Ty::Plain(plain));
        }
        match t {
            "Instances" | "Objects" => Some(Ty::List(Box::new(Ty::object("Instance", false)))),
            "Function" | "function" => Some(Ty::Plain("function")),
            _ if self.facts.is_class(t) => Some(Ty::object(t, false)),
            _ if self.facts.is_enum(t) => Some(Ty::Choice(t.into())),
            "RBXScriptSignal" | "RBXScriptConnection" => Some(Ty::Data(t.into())),
            _ if self.facts.is_datatype(t) => Some(Ty::Data(t.into())),
            _ => None,
        }
    }
    fn global(&self, name: &str) -> Option<Ty> {
        match name {
            "game" => Some(Ty::object("DataModel", true)),
            "workspace" | "Workspace" => Some(Ty::object("Workspace", true)),
            "script" => Some(Ty::object("LuaSourceContainer", false)),
            "Enum" => Some(Ty::Enums),
            _ if self.facts.is_library(name) => Some(Ty::Library(name.into())),
            _ if name == "Instance" || self.facts.is_datatype(name) => Some(Ty::Maker(name.into())),
            _ => None,
        }
    }
    pub fn ty(&self, e: &Node) -> Option<Ty> {
        match e.k {
            Kind::Group => self.ty(e.e.as_ref()?),
            Kind::String | Kind::Interp => Some(Ty::Plain("string")),
            Kind::Number => Some(Ty::Plain("number")),
            Kind::Bool => Some(Ty::Plain("boolean")),
            Kind::Nil => Some(Ty::Plain("nil")),
            Kind::Table => Some(Ty::Plain("table")),
            Kind::Function => Some(Ty::Plain("function")),
            Kind::Local => self.types.get(&e.id).cloned(),
            Kind::Global if self.own_globals.contains(&e.name) => None,
            Kind::Global => self.global(&e.name),
            Kind::Cast => self.written(e.t.as_ref()?),
            Kind::IndexName => self.inside(&self.ty(e.e.as_ref()?)?, &e.name),
            Kind::Call => self.given_back(e),
            Kind::Binary => matches!(e.op.as_str(), "==" | "~=" | "<" | ">" | "<=" | ">=")
                .then_some(Ty::Plain("boolean")),
            _ => None,
        }
    }
    /// A type the script itself writes down.
    fn written(&self, t: &Spot) -> Option<Ty> {
        let text = self.text(t.l);
        let name = text.trim().trim_end_matches('?').trim();
        let simple = name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        self.named(name)
            .filter(|_| simple && !self.own_types.contains(name))
    }
    fn documented(&self, owner: &str, name: &str) -> Option<Ty> {
        let d = self.facts.part(owner, name)?;
        (d.member_kind == "property")
            .then(|| self.named(d.member_type.as_deref()?))
            .flatten()
    }
    fn returned(&self, owner: &str, name: &str) -> Option<Ty> {
        self.named(&self.facts.part(owner, name)?.returns.first()?.return_type)
    }
    /// What `base.name` holds.
    pub fn inside(&self, base: &Ty, name: &str) -> Option<Ty> {
        let of = |f: Found| {
            let Some(m) = f.api else {
                return self.named(f.doc?.member_type.as_deref()?);
            };
            match m.kind {
                MemberKind::Property => self.named(&m.signature),
                MemberKind::Event => Some(Ty::Event {
                    owner: Some(f.owner.into()),
                    name: name.into(),
                }),
                _ => Some(Ty::Method),
            }
        };
        match base {
            Ty::Object { class, exact } => {
                if let Some(found) = self.facts.member(class, name) {
                    return of(found);
                }
                if *exact || self.facts.is_service(class) || !self.facts.known(name) {
                    // A child reached by its name.
                    return Some(Ty::object("Instance", false));
                }
                if class != "Instance" {
                    return None;
                }
                if let Some(found) = self
                    .facts
                    .agreed(name)
                    .filter(|f| f.is(MemberKind::Property) || f.is(MemberKind::Event))
                {
                    return of(found);
                }
                let owners = self.facts.owners(name);
                (!owners.is_empty() && owners.iter().all(|f| f.is(MemberKind::Event))).then(|| {
                    Ty::Event {
                        owner: None,
                        name: name.into(),
                    }
                })
            }
            Ty::Data(t) | Ty::Maker(t) => self.documented(t, name),
            Ty::Enums => self.facts.is_enum(name).then(|| Ty::Enum(name.into())),
            Ty::Enum(e) => self.has_choice(e, name).then(|| Ty::Choice(e.clone())),
            _ => None,
        }
    }
    pub fn has_choice(&self, list: &str, name: &str) -> bool {
        self.facts
            .c
            .enums
            .get(list)
            .is_some_and(|e| e.items.iter().any(|i| i.name == name))
    }
    fn given_back(&self, e: &Node) -> Option<Ty> {
        let f = e.f.as_ref()?;
        let s0 = text_of(e.args.first());
        let class = s0.filter(|s| self.facts.is_class(s));
        if f.k == Kind::Global {
            let unclear = [
                "require",
                "select",
                "unpack",
                "next",
                "pcall",
                "xpcall",
                "rawget",
                "getmetatable",
                "setmetatable",
            ];
            if self.own_globals.contains(&f.name) || unclear.contains(&f.name.as_str()) {
                return None;
            }
            return self.returned(self.facts.n.globals.get(&f.name)?, &f.name);
        }
        if f.k != Kind::IndexName {
            return None;
        }
        let name = f.name.as_str();
        let near = matches!(
            name,
            "FindFirstChildWhichIsA" | "FindFirstAncestorOfClass" | "FindFirstAncestorWhichIsA"
        );
        let Some(base) = self.ty(f.e.as_ref()?) else {
            // The object is unknown, but these methods say themselves what they find.
            return match name {
                _ if f.op != ":" => None,
                "FindFirstChildOfClass" => Some(Ty::object(class?, true)),
                _ if near => Some(Ty::object(class?, false)),
                "WaitForChild" | "FindFirstChild" | "FindFirstAncestor" => {
                    Some(Ty::object("Instance", false))
                }
                _ => None,
            };
        };
        match &base {
            Ty::Object { class: of, .. } => {
                if matches!(name, "GetService" | "FindService")
                    && self.facts.is_a(of, "ServiceProvider")
                {
                    let service = s0.filter(|s| self.facts.is_service(s))?;
                    return Some(Ty::object(service, true));
                }
                if let Some(class) = class {
                    if name == "FindFirstChildOfClass" {
                        return Some(Ty::object(class, true));
                    }
                    if near {
                        return Some(Ty::object(class, name == "FindFirstAncestorOfClass"));
                    }
                }
                if name == "Clone" {
                    return Some(base);
                }
                let found = self.facts.member(of, name)?;
                match found.api {
                    Some(m) if matches!(m.kind, MemberKind::Function | MemberKind::Callback) => {
                        self.named(result(&m.signature)?)
                    }
                    _ => self.named(&found.doc?.returns.first()?.return_type),
                }
            }
            Ty::Event { .. } => match name {
                "Connect" | "Once" | "ConnectParallel" => {
                    Some(Ty::Data("RBXScriptConnection".into()))
                }
                "Wait" => self.named(&self.event_values(&base).first()?.1),
                _ => None,
            },
            Ty::Maker(t) if t == "Instance" && name == "new" => Some(match class {
                Some(class) => Ty::object(class, true),
                None => Ty::object("Instance", false),
            }),
            Ty::Maker(t) | Ty::Library(t) | Ty::Data(t) => self.returned(t, name),
            _ => None,
        }
    }
    /// Name and type of what an event hands over. Of an unknown class only what every owner agrees on.
    pub fn event_values(&self, event: &Ty) -> Vec<(String, String)> {
        let Ty::Event { owner, name } = event else {
            return Vec::new();
        };
        if let Some(owner) = owner {
            return self
                .facts
                .own(owner, name)
                .and_then(|f| f.api)
                .map(|m| params(&m.signature))
                .unwrap_or_default();
        }
        let lists: Vec<_> = self
            .facts
            .owners(name)
            .iter()
            .filter_map(|f| f.api)
            .map(|m| params(&m.signature))
            .collect();
        let mut out = Vec::new();
        for i in 0..lists.iter().map(Vec::len).min().unwrap_or(0) {
            let (first, ty) = &lists[0][i];
            if lists.iter().any(|l| &l[i].1 != ty) {
                break;
            }
            let agreed = lists.iter().all(|l| &l[i].0 == first);
            out.push((
                if agreed { first.as_str() } else { "value" }.into(),
                ty.clone(),
            ));
        }
        out
    }
    pub fn event_pages(&self, event: &Ty) -> Vec<String> {
        match event {
            Ty::Event {
                owner: Some(owner),
                name,
            } => vec![format!("{owner}.{name}")],
            Ty::Event { owner: None, name } => self
                .facts
                .owners(name)
                .iter()
                .take(3)
                .map(|f| format!("{}.{name}", f.owner))
                .collect(),
            _ => Vec::new(),
        }
    }

    // Checks. Each one alarms only on proof.

    /// `part.Color = "Red"`: a property that takes nothing of this kind, on whatever class it is.
    fn check_value(&mut self, var: &Node, value: &Node) {
        if var.k != Kind::IndexName {
            return;
        }
        let Some(Ty::Object { class, .. }) = var.e.as_ref().and_then(|e| self.ty(e)) else {
            return;
        };
        let given = match self.ty(value) {
            Some(Ty::Plain("string")) => "a text".to_string(),
            Some(Ty::Plain("number")) => "a number".into(),
            Some(Ty::Plain("boolean")) => "true or false".into(),
            Some(Ty::Data(t)) if VALUES.contains(&t.as_str()) => format!("a {t}"),
            _ => return,
        };
        let name = var.name.as_str();
        let found = match self.facts.member(&class, name) {
            Some(f) => vec![f],
            None if class == "Instance" => self.facts.owners(name),
            None => return,
        };
        let mut takes = BTreeSet::new();
        for f in &found {
            let Some(m) = f.api.filter(|m| m.kind == MemberKind::Property) else {
                return;
            };
            let t = m.signature.trim().trim_end_matches('?');
            let what = match self.named(t) {
                Some(Ty::Data(t)) if VALUES.contains(&t.as_str()) => format!("a {t}"),
                Some(Ty::Plain("boolean")) => "true or false".into(),
                Some(Ty::Object { .. }) => "an object".into(),
                _ => return,
            };
            takes.insert(what);
        }
        if takes.is_empty() || takes.contains(&given) || takes.len() > 3 {
            return;
        }
        let takes: Vec<_> = takes.into_iter().collect();
        let shown = if given.starts_with("a text") || given == "a number" {
            self.text(value.l)
        } else {
            String::new()
        };
        let shown = if shown.is_empty() || shown.len() > 40 || shown.contains('\n') {
            given
        } else {
            format!("{given} like `{shown}`")
        };
        let takes = match takes.split_last() {
            Some((last, rest)) if !rest.is_empty() => format!("{} or {last}", rest.join(", ")),
            _ => takes.concat(),
        };
        self.mistake(
            var.il[0],
            format!("`{name}` takes {takes}, not {shown}."),
            found
                .iter()
                .take(1)
                .map(|f| format!("{}.{name}", f.owner))
                .collect(),
            "value",
        )
    }

    fn check_side(
        &mut self,
        line: usize,
        rule: Option<(&'static str, String)>,
        page: String,
        label: String,
    ) {
        let Some((works, says)) = rule else {
            return;
        };
        let Some(side) = self.side else {
            if self.speaking {
                self.sided.push(Sided {
                    line,
                    works,
                    label,
                    page,
                })
            }
            return;
        };
        if works != side {
            let here = if side == "server" {
                "a server Script"
            } else {
                "a LocalScript"
            };
            let why = if says.is_empty() {
                "It acts on the screen of one player.".into()
            } else {
                format!("The documentation says: \"{says}\"")
            };
            self.mistake(
                line,
                format!(
                    "{} only works on the {works}, but this is {here}. {why}",
                    capital(&label)
                ),
                vec![page],
                "place",
            )
        }
    }
    fn check_name(&mut self, e: &Node, write: bool, called: bool) {
        let Some(base) = e.e.as_ref().and_then(|b| self.ty(b)) else {
            return;
        };
        let (name, line, facts) = (e.name.as_str(), e.il[0], self.facts);
        match &base {
            Ty::Object { class, exact } => self.check_member(class, *exact, e, write, called),
            Ty::Enums if !facts.is_enum(name) => {
                let near = closest(name, facts.c.enums.keys().map(String::as_str), 0.75);
                self.mistake(
                    line,
                    format!(
                        "There is no enum called `Enum.{name}`.{}",
                        hint(near.map(|n| format!("`Enum.{n}`")))
                    ),
                    near.map(Into::into).into_iter().collect(),
                    "name",
                )
            }
            Ty::Enum(list) => {
                let Some(all) = facts.c.enums.get(list) else {
                    return;
                };
                if let Some(item) = all.items.iter().find(|i| i.name == name) {
                    if item.caveats.is_deprecated() {
                        self.outdated(
                            line,
                            format!("Enum.{list}.{name}"),
                            None,
                            "This enum item is marked deprecated.".into(),
                            vec![format!("{list}.{name}")],
                        )
                    }
                } else if facts.part("Enum", name).is_none() {
                    let near = closest(name, all.items.iter().map(|i| i.name.as_str()), 0.6);
                    let mut pages = vec![list.clone()];
                    pages.extend(near.map(|n| format!("{list}.{n}")));
                    self.mistake(
                        line,
                        format!(
                            "There is no item `{name}` in `Enum.{list}`.{}",
                            hint(near.map(|n| format!("`Enum.{list}.{n}`")))
                        ),
                        pages,
                        "name",
                    )
                }
            }
            Ty::Library(lib) => {
                if facts.part(lib, name).is_some() {
                    if let Some(old) = facts.old_part(lib, name) {
                        self.note_old(line, format!("{lib}.{name}"), old)
                    }
                    return;
                }
                let near = closest(name, facts.parts(lib), 0.75);
                let mut pages = vec![lib.clone()];
                pages.extend(near.map(|n| format!("{lib}.{n}")));
                self.mistake(
                    line,
                    format!(
                        "The {lib} library has no function called `{name}`.{}",
                        hint(near.map(|n| format!("`{lib}.{n}`")))
                    ),
                    pages,
                    "name",
                )
            }
            Ty::Maker(t) if t != "Instance" && facts.part(t, name).is_none() => {
                if let Some(near) = closest(name, facts.parts(t), 0.75) {
                    self.mistake(
                        line,
                        format!("{t} has no member called `{name}`. Did you mean `{t}.{near}`?"),
                        vec![format!("{t}.{near}")],
                        "name",
                    )
                }
            }
            Ty::Event { .. } if facts.part("RBXScriptSignal", name).is_none() => {
                let Some(near) = closest(name, facts.parts("RBXScriptSignal"), 0.75) else {
                    return;
                };
                let page = format!("RBXScriptSignal.{near}");
                if near.eq_ignore_ascii_case(name) {
                    self.outdated(
                        line,
                        format!("RBXScriptSignal.{name}"),
                        Some(page.clone()),
                        format!("Events document `{near}`, not the lowercase `{name}`."),
                        vec![page],
                    )
                } else {
                    self.mistake(
                        line,
                        format!("Events have no method called `{name}`. Did you mean `{near}`?"),
                        vec![page],
                        "name",
                    )
                }
            }
            _ => {}
        }
    }
    fn check_member(&mut self, class: &str, exact: bool, e: &Node, write: bool, called: bool) {
        let (name, line, facts) = (e.name.as_str(), e.il[0], self.facts);
        if let Some(found) = facts.member(class, name) {
            let page = format!("{}.{name}", found.owner);
            if let Some(old) = facts.old_member(found) {
                self.note_old(line, page.clone(), old)
            }
            let rule = facts.side_of_member(found);
            return self.check_side(line, rule, page.clone(), format!("`{page}`"));
        }
        if facts.class_is_old(class) {
            return;
        }
        let any = class == "Instance" && !exact;
        if any && facts.known(name) {
            return self.check_unknown_owner(line, name);
        }
        let every = || facts.n.properties.iter().chain(&facts.n.functions);
        let pool: BTreeSet<&str> = if any {
            every().map(String::as_str).collect()
        } else {
            if !exact {
                let below = facts.below(class);
                if facts.owners(name).iter().any(|f| below.contains(f.owner)) {
                    return;
                }
            }
            facts
                .c
                .chain(class)
                .into_iter()
                .filter_map(|c| facts.class(c))
                .flat_map(|c| c.members.iter().map(|m| m.name.as_str()))
                .collect()
        };
        let page = |near: &str| {
            facts
                .member(class, near)
                .map(|f| format!("{}.{near}", f.owner))
        };
        if write {
            let near = closest(name, pool.iter().copied(), 0.75);
            if near.is_none() && any {
                return;
            }
            let of = if class == "Instance" {
                "an Instance"
            } else {
                class
            };
            self.mistake(
                line,
                format!(
                    "`{name}` is not a property of {of}, so it cannot be set.{}",
                    hint(near.map(|n| format!("`{n}`")))
                ),
                vec![near.and_then(page).unwrap_or_else(|| class.into())],
                "name",
            )
        } else if called {
            let methods = pool.iter().copied().filter(|n| {
                facts
                    .member(class, n)
                    .is_some_and(|f| f.is(MemberKind::Function))
            });
            let near = if any {
                None
            } else {
                closest(name, methods, 0.75)
            };
            if exact || near.is_some() {
                self.mistake(
                    line,
                    format!(
                        "`{name}` is not a method of {class}.{}",
                        hint(near.map(|n| format!("`{n}`")))
                    ),
                    vec![class.into()],
                    "name",
                )
            }
        } else if !any {
            if let Some(near) = pool.iter().find(|n| n.eq_ignore_ascii_case(name)) {
                self.mistake(
                    line,
                    format!("Luau is case-sensitive: the name is `{near}`, not `{name}`."),
                    page(near).into_iter().collect(),
                    "name",
                )
            } else if exact && name.len() > 5 && !facts.known(name) {
                // A child may have any name, so only a slip of the fingers counts. A folder with
                // the name of a member and more letters is no slip.
                let holds = HOLDERS.contains(&class);
                let least = if holds { 0.88 } else { 0.8 };
                let near = closest(name, pool.iter().copied(), least)
                    .filter(|n| !holds || !(name.starts_with(n) || n.starts_with(name)));
                if let Some(near) = near {
                    self.mistake(
                        line,
                        format!("{class} has nothing called `{name}`. Did you mean `{near}`?"),
                        page(near).into_iter().collect(),
                        "name",
                    )
                }
            }
        }
    }
    /// The class is unknown, but every class with this member may say the same about it.
    fn check_unknown_owner(&mut self, line: usize, name: &str) {
        let facts = self.facts;
        let owners = facts.owners(name);
        let Some(first) = owners.first() else { return };
        let old: Vec<_> = owners
            .iter()
            .filter(|f| {
                f.api.is_some_and(|m| m.caveats.is_deprecated())
                    || f.doc.is_some_and(|d| !d.deprecation_message.is_empty())
            })
            .filter_map(|f| facts.old_member(*f))
            .collect();
        if old.len() == owners.len() {
            let pages = old.iter().map(|o| o.page.clone()).collect();
            let current = facts
                .n
                .properties
                .iter()
                .chain(&facts.n.functions)
                .find(|n| n.eq_ignore_ascii_case(name) && n.as_str() != name);
            if let Some(current) = current {
                let on: Vec<_> = owners.iter().take(3).map(|f| f.owner).collect();
                self.outdated(
                    line,
                    name.into(),
                    Some(current.clone()),
                    format!("Luau is case-sensitive. `{name}` is only documented as a deprecated old name (on {}); the current name is `{current}`.", on.join(", ")),
                    pages,
                )
            } else {
                self.outdated(
                    line,
                    format!("{}.{name}", first.owner),
                    old[0].now.clone(),
                    old[0].text.clone(),
                    pages,
                )
            }
        }
        let rules: Vec<_> = owners.iter().map(|f| facts.side_of_member(*f)).collect();
        let place = |r: &Option<(&'static str, String)>| r.as_ref().map(|r| r.0);
        if rules
            .iter()
            .all(|r| r.is_some() && place(r) == place(&rules[0]))
        {
            self.check_side(
                line,
                rules[0].clone(),
                format!("{}.{name}", first.owner),
                format!("`{name}`"),
            )
        }
    }
    fn check_call(&mut self, e: &Node) {
        let Some(f) = &e.f else { return };
        let (line, facts) = (e.l[0], self.facts);
        if f.k == Kind::Global && !self.own_globals.contains(&f.name) {
            let old = facts
                .n
                .globals
                .get(&f.name)
                .and_then(|page| facts.old_part(page, &f.name));
            if let Some(old) = old {
                self.note_old(line, f.name.clone(), old)
            }
            return;
        }
        let (Kind::IndexName, Some(on)) = (f.k, &f.e) else {
            return;
        };
        let name = f.name.as_str();
        let word = text_of(e.args.first());
        match self.ty(on) {
            Some(Ty::Object { class, .. }) => {
                if f.op == "." {
                    let found = facts.member(&class, name);
                    let method = match found {
                        Some(m) => m.is(MemberKind::Function),
                        None => {
                            let owners = facts.owners(name);
                            class == "Instance"
                                && !owners.is_empty()
                                && owners.iter().all(|m| m.is(MemberKind::Function))
                        }
                    };
                    let on = self.text(on.l);
                    let itself = e.args.first().is_some_and(|a| self.text(a.l) == on);
                    if method && !itself {
                        return self.mistake(
                            f.il[0],
                            format!("Use a colon to call a method: write `{on}:{name}(...)`, not `{on}.{name}(...)`."),
                            found.map(|m| format!("{}.{name}", m.owner)).into_iter().collect(),
                            "name",
                        );
                    }
                }
                let Some(service) = word.filter(|_| {
                    matches!(name, "GetService" | "FindService")
                        && facts.is_a(&class, "ServiceProvider")
                }) else {
                    return;
                };
                if facts.is_service(service) {
                    if let Some(old) = facts.old_class(service) {
                        self.note_old(line, service.into(), old)
                    }
                    let rule = facts.side_of_class(service);
                    return self.check_side(
                        line,
                        rule,
                        service.into(),
                        format!("the {service} service"),
                    );
                }
                let all = facts.c.classes.keys().map(String::as_str);
                let near = closest(service, all.filter(|c| facts.is_service(c)), 0.75);
                self.mistake(
                    line,
                    format!(
                        "There is no service named \"{service}\".{}",
                        hint(near.map(|n| format!("\"{n}\"")))
                    ),
                    vec![near.unwrap_or("ServiceProvider.GetService").into()],
                    "name",
                )
            }
            Some(Ty::Maker(t)) if t == "Instance" && name == "new" => {
                let Some(class) = word else { return };
                if !facts.is_class(class) {
                    let all = facts.c.classes.keys().map(String::as_str);
                    let near = closest(class, all.filter(|c| facts.is_creatable(c)), 0.75);
                    let mut pages = vec!["Instance.new".to_string()];
                    pages.extend(near.map(Into::into));
                    self.mistake(
                        line,
                        format!(
                            "There is no class named \"{class}\" to create.{}",
                            hint(near.map(|n| format!("\"{n}\"")))
                        ),
                        pages,
                        "name",
                    )
                } else if !facts.is_creatable(class) {
                    self.mistake(
                        line,
                        format!("\"{class}\" cannot be created with Instance.new."),
                        vec!["Instance.new".into(), class.into()],
                        "name",
                    )
                } else if let Some(old) = facts.old_class(class) {
                    self.note_old(line, class.into(), old)
                }
                let note = facts
                    .part("Instance", "new")
                    .and_then(|d| d.parameters.get(1))
                    .map(|p| super::facts::clean(&p.summary))
                    .filter(|n| e.args.len() > 1 && n.to_lowercase().contains("not recommended"));
                if note.is_some() {
                    self.outdated(
                        line,
                        // Not the name is old, only this way to call it.
                        String::new(),
                        None,
                        "Roblox does not recommend the second value of `Instance.new`. Set `Parent` in a line of its own, after the other properties.".into(),
                        vec!["Instance.new".into()],
                    )
                }
            }
            _ => {}
        }
    }
    /// The call and its page when the documentation says it gives back nothing.
    fn gives_nothing(&self, e: &Node) -> Option<(String, String)> {
        let f =
            e.f.as_ref()
                .filter(|f| e.k == Kind::Call && f.k == Kind::IndexName)?;
        let name = &f.name;
        match self.ty(f.e.as_ref()?)? {
            Ty::Object { class, .. } => {
                let found = self.facts.member(&class, name)?;
                let m = found.api.filter(|m| m.kind == MemberKind::Function)?;
                (result(&m.signature) == Some("null")).then(|| {
                    (
                        format!("{}:{name}", found.owner),
                        format!("{}.{name}", found.owner),
                    )
                })
            }
            Ty::Library(lib) => {
                let d = self.facts.part(&lib, name)?;
                let page = format!("{lib}.{name}");
                (d.returns.len() == 1 && d.returns[0].return_type == "()")
                    .then(|| (page.clone(), page))
            }
            _ => None,
        }
    }

    // The way through the script.

    fn all(&mut self, list: &[Node]) {
        for e in list {
            self.expression(e, false)
        }
    }
    fn maybe(&mut self, e: &Option<Box<Node>>) {
        if let Some(e) = e {
            self.expression(e, false)
        }
    }
    fn expression(&mut self, e: &Node, write: bool) {
        match e.k {
            Kind::IndexName => {
                self.maybe(&e.e);
                self.check_name(e, write, false)
            }
            Kind::Function => self.function(e, None),
            Kind::Call => {
                let Some(f) = &e.f else { return };
                let mut event = None;
                if f.k == Kind::IndexName {
                    self.maybe(&f.e);
                    self.check_name(f, false, true);
                    // The old `connect` hands over the same values.
                    if matches!(
                        f.name.as_str(),
                        "Connect" | "Once" | "ConnectParallel" | "connect"
                    ) {
                        event =
                            f.e.as_ref()
                                .and_then(|e| self.ty(e))
                                .filter(|t| matches!(t, Ty::Event { .. }))
                    }
                } else {
                    self.expression(f, false)
                }
                for a in &e.args {
                    if a.k == Kind::Function {
                        self.function(a, event.as_ref())
                    } else {
                        self.expression(a, false)
                    }
                }
                self.check_call(e);
                if let (Some(event), Some(h)) =
                    (event, e.args.first().filter(|h| h.k == Kind::Local))
                {
                    self.handlers.entry(h.id).or_insert((event, e.l[0]));
                }
            }
            _ => {
                for child in [&e.e, &e.a, &e.b, &e.c, &e.i] {
                    self.maybe(child)
                }
                self.all(&e.args);
                self.all(&e.parts);
                for item in &e.items {
                    if item.kind == "general" {
                        self.maybe(&item.key)
                    }
                    self.maybe(&item.value)
                }
            }
        }
    }
    pub fn bind(&mut self, var: &Node, ty: Option<Ty>) {
        let ty = ty.filter(|_| !self.changed.contains(&var.id));
        match var.ann.as_ref().and_then(|a| self.written(a)).or(ty) {
            Some(ty) => self.types.insert(var.id, ty),
            None => self.types.remove(&var.id),
        };
    }
    fn function(&mut self, f: &Node, event: Option<&Ty>) {
        let values = event.map(|e| self.event_values(e)).unwrap_or_default();
        for (i, a) in f.args.iter().enumerate() {
            let ty = values.get(i).and_then(|v| self.named(&v.1));
            self.bind(a, ty)
        }
        self.block(&f.body)
    }
    fn block(&mut self, body: &[Node]) {
        let outermost = std::mem::take(&mut self.outermost);
        for s in body {
            self.statement(s)
        }
        self.outermost = outermost
    }
    fn statement(&mut self, s: &Node) {
        let line = s.l[0];
        match s.k {
            Kind::Declare => {
                self.all(&s.values);
                for (i, var) in s.vars.iter().enumerate() {
                    let value = s.values.get(i);
                    let ty = match value {
                        // One call can fill many names. Which is which is not known here.
                        Some(_) if s.values.len() == 1 && s.vars.len() > 1 => None,
                        Some(v) => self.ty(v),
                        None if s.values.is_empty() => Some(Ty::Plain("nil")),
                        None => None,
                    };
                    if let Some(v) = value.filter(|v| v.k == Kind::Function) {
                        self.functions.insert(var.id, v.l[0]);
                    }
                    self.bind(var, ty)
                }
                self.explain_local(s);
                for (var, value) in s.vars.iter().zip(&s.values) {
                    if let Some((call, page)) = self.gives_nothing(value) {
                        let text = format!(
                            "`{call}` gives back nothing, so `{}` will always be nil.",
                            var.name
                        );
                        self.mistake(line, text, vec![page], "place")
                    }
                }
            }
            Kind::Assign => {
                self.all(&s.values);
                for v in &s.vars {
                    self.expression(v, true)
                }
                self.explain_assign(s);
                for (var, value) in s.vars.iter().zip(&s.values) {
                    self.check_value(var, value);
                    if let Some((call, page)) = self.gives_nothing(value) {
                        let text = format!("`{call}` gives back nothing, so this always sets nil.");
                        self.mistake(line, text, vec![page], "place")
                    }
                }
            }
            Kind::Compound => {
                self.maybe(&s.value);
                if let Some(v) = &s.var {
                    self.expression(v, true)
                }
                self.explain_compound(s)
            }
            Kind::Expr => {
                self.explain_call(s);
                self.maybe(&s.e)
            }
            Kind::LocalFunc => {
                let (Some(name), Some(f)) = (&s.target, &s.func) else {
                    return;
                };
                self.functions.insert(name.id, line);
                self.bind(name, Some(Ty::Plain("function")));
                let event = self.handlers.get(&name.id).cloned();
                self.explain_function(s, f, &name.name, event.as_ref());
                self.function(f, event.as_ref().map(|e| &e.0))
            }
            Kind::Func => {
                let (Some(name), Some(f)) = (&s.target, &s.func) else {
                    return;
                };
                self.expression(name, false);
                let shown = self.text(name.l);
                self.explain_function(s, f, &shown, None);
                self.function(f, None)
            }
            Kind::If => self.branch(s, "If"),
            Kind::While => {
                self.maybe(&s.c);
                self.explain_while(s);
                self.block(&s.body)
            }
            Kind::Repeat => {
                self.block(&s.body);
                self.maybe(&s.c);
                self.explain_repeat(s)
            }
            Kind::For => {
                for part in [&s.from, &s.to, &s.step] {
                    self.maybe(part)
                }
                if let Some(v) = &s.var {
                    self.bind(v, Some(Ty::Plain("number")))
                }
                self.explain_count(s);
                self.block(&s.body)
            }
            Kind::ForIn => {
                self.all(&s.values);
                self.explain_each(s);
                self.block(&s.body)
            }
            Kind::Return => {
                self.all(&s.list);
                self.explain_return(s)
            }
            Kind::Break => self.say(line, "Leaves the loop here.".into(), vec![]),
            Kind::Continue => self.say(
                line,
                "Skips the rest of this round of the loop.".into(),
                vec![],
            ),
            Kind::TypeAlias => self.say(
                line,
                format!("Defines a type named `{}` for checking the script.", s.name),
                vec![],
            ),
            Kind::Block => {
                self.say(
                    line,
                    "Starts a block of lines with its own local variables.".into(),
                    vec![],
                );
                self.block(&s.body)
            }
            _ => {}
        }
    }
    fn branch(&mut self, s: &Node, lead: &str) {
        self.maybe(&s.c);
        // `if x then return end` is one thought, so its return is not explained again.
        if !self.explain_if(s, lead) {
            if let Some(then) = &s.then {
                self.block(&then.body)
            }
        }
        match &s.other {
            Some(next) if next.k == Kind::If => self.branch(next, "Otherwise, if"),
            Some(other) => {
                let from = s.then.as_ref().map_or(s.l[0], |t| t.l[2]);
                let at = (from..=other.l[0]).find(|n| {
                    self.lines.get(*n).is_some_and(|l| {
                        l.trim_start().strip_prefix("else").is_some_and(|rest| {
                            !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_')
                        })
                    })
                });
                if let Some(at) = at {
                    self.say(
                        at,
                        "Otherwise, when the check above is false, runs the lines below.".into(),
                        vec![],
                    )
                }
                self.block(&other.body)
            }
            None => {}
        }
    }
}

/// `a Accessory` becomes `an Accessory`, but never inside a text or name of the script.
fn articles(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 4);
    let mut quoted = None;
    let mut rest = text;
    while let Some(ch) = rest.chars().next() {
        if quoted == Some(ch) {
            quoted = None
        } else if quoted.is_none() && (ch == '`' || ch == '"') {
            quoted = Some(ch)
        }
        let begins = !out.ends_with(|c: char| c.is_alphanumeric() || c == '_');
        if let Some(next) = rest
            .strip_prefix("a ")
            .filter(|_| quoted.is_none() && begins)
        {
            let vowel = next.starts_with(['A', 'E', 'I', 'O']) || next.starts_with("Un");
            if vowel && !next.starts_with("Union") {
                out += "an ";
                rest = next;
                continue;
            }
        }
        out.push(ch);
        rest = &rest[ch.len_utf8()..];
    }
    out
}

/// A name in code keeps its letters.
fn capital(text: &str) -> String {
    let mut rest = text.chars();
    rest.next()
        .map(|c| c.to_uppercase().chain(rest).collect())
        .unwrap_or_default()
}

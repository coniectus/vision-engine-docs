use crate::{
    api::ApiError,
    search::{popularity, Index},
    *,
};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};

pub(crate) struct Catalog {
    pub classes: BTreeMap<String, Class>,
    pub enums: BTreeMap<String, Enum>,
    pub docs: BTreeMap<(String, String), DocEntity>,
    links: BTreeMap<(String, String, String), Vec<String>>,
    pub index: Index,
    names: std::sync::OnceLock<crate::explain::Names>,
}
fn samples(items: &[DocCodeSample]) -> Vec<Value> {
    items.iter().filter(|s|s.resolved&&!s.code.trim().is_empty()).map(|s|json!({"title":s.title,"description":s.description,"code":s.code,"language":"luau"})).collect()
}
fn deprecated(tags: &[String], message: &str) -> Option<String> {
    if !message.trim().is_empty() {
        Some(message.into())
    } else if tags.iter().any(|s| s == "Deprecated") {
        Some("Deprecated".into())
    } else {
        None
    }
}
/// Whether no script outside of Roblox can use this member. The `Hidden` tag says less: it only keeps a
/// property such as `Position` out of the property list of Studio.
pub(crate) fn internal(m: &Member) -> bool {
    let read = m
        .security
        .strip_prefix("Read=")
        .and_then(|s| s.split(", ").next());
    m.caveats.has("NotScriptable")
        || matches!(level(read.unwrap_or(&m.security)), "roblox" | "none")
}
/// A class of which an ordinary script can use nothing.
pub(crate) fn closed(c: &Class) -> bool {
    !c.members.is_empty() && c.members.iter().all(restricted)
}
/// Whether an ordinary script of a game cannot use it. Plugins sometimes can.
pub(crate) fn restricted(m: &Member) -> bool {
    let read = m
        .security
        .strip_prefix("Read=")
        .and_then(|s| s.split(", ").next());
    m.caveats.has("NotScriptable") || level(read.unwrap_or(&m.security)) != "everyone"
}
fn level(security: &str) -> &'static str {
    match security {
        "None" | "" => "everyone",
        "LocalUserSecurity" | "PluginSecurity" => "plugin",
        "NotAccessibleSecurity" => "none",
        _ => "roblox",
    }
}
fn access(raw: &str, tags: &[String], kind: &str) -> Value {
    let (r, w) = raw
        .strip_prefix("Read=")
        .and_then(|s| s.split_once(", Write="))
        .unwrap_or((raw, raw));
    let has = |t: &str| tags.iter().any(|s| s == t);
    let read = if has("WriteOnly") || has("NotScriptable") {
        "none"
    } else {
        level(r)
    };
    let write = if has("ReadOnly") || has("NotScriptable") || kind == "constant" {
        "none"
    } else {
        level(w)
    };
    let mut value = json!({"read":read,"write":write});
    let note = match (read, write) {
        ("none", "none") => "Unavailable to scripts",
        ("roblox", _) => "Roblox only",
        ("plugin", _) => "Plugins only",
        ("none", _) => "Write only",
        (_, "none") => "Read only",
        (_, "plugin") => "Only plugins can write",
        (_, "roblox") => "Only Roblox can write",
        _ => "",
    };
    if !note.is_empty() {
        value["note"] = json!(note)
    }
    value
}
fn member(owner: &str, api: Option<&Member>, doc: Option<&DocMember>) -> Value {
    let empty = DocMember::default();
    let d = doc.unwrap_or(&empty);
    let mut tags = api.map(|a| a.caveats.flags.clone()).unwrap_or_default();
    for tag in &d.tags {
        if !tags.contains(tag) {
            tags.push(tag.clone())
        }
    }
    let mut params = d.parameters.clone();
    let mut returns = d.returns.clone();
    let (name, kind, signature, security) = if let Some(m) = api {
        let k = match m.kind {
            MemberKind::Function => "method",
            MemberKind::Property => "property",
            MemberKind::Event => "event",
            MemberKind::Callback => "callback",
        };
        if let Some((args, result)) = m
            .signature
            .strip_prefix('(')
            .and_then(|s| s.rsplit_once(')'))
        {
            params = args
                .split(", ")
                .filter_map(|arg| {
                    let (n, t) = arg.split_once(": ")?;
                    let (ty, default) = t
                        .split_once(" = ")
                        .map_or((t, None), |(t, v)| (t, Some(v.to_string())));
                    let doc = d.parameters.iter().find(|p| p.name == n);
                    Some(DocParam {
                        name: n.into(),
                        param_type: ty.into(),
                        default_val: default.or_else(|| doc.and_then(|p| p.default_val.clone())),
                        summary: doc.map(|p| p.summary.clone()).unwrap_or_default(),
                    })
                })
                .collect();
            if returns.is_empty() {
                returns = result
                    .trim_start_matches(" -> ")
                    .split(", ")
                    .filter(|t| !matches!(*t, "" | "null" | "()"))
                    .map(|t| DocReturn {
                        return_type: t.into(),
                        summary: String::new(),
                    })
                    .collect()
            }
        }
        (&m.name, k, m.signature.clone(), m.security.as_str())
    } else {
        (&d.name, d.member_kind.as_str(), d.signature(), "None")
    };
    let params: Vec<_> = params
        .iter()
        .map(|p| {
            let mut v = json!({"name":p.name,"type":p.param_type,"summary":p.summary});
            if let Some(val) = &p.default_val {
                v["default"] = json!(val)
            }
            v
        })
        .collect();
    let returns: Vec<_> = returns
        .iter()
        .map(|r| json!({"type":r.return_type,"summary":r.summary}))
        .collect();
    let mut v = json!({"name":name,"kind":kind,"from":owner,"signature":signature,"params":params,"returns":returns,"summary":d.summary,"description":d.description,
        "access":access(security,&tags,kind),"yields":tags.iter().any(|t|t=="Yields"),"tags":tags,"deprecated":deprecated(&tags,&d.deprecation_message),"samples":samples(&d.samples)});
    if matches!(kind, "property" | "constant") {
        v["type"] = json!(signature)
    }
    if let Some(m) = api {
        if let Some(t) = &m.caveats.thread_safety {
            v["threadSafety"] = json!(t)
        }
        if let Some(default) = m
            .default_value
            .as_ref()
            .filter(|s| !s.starts_with("__api_dump_"))
        {
            v["default"] = json!(default)
        }
    }
    v
}
impl Catalog {
    pub fn load(store: &Store) -> anyhow::Result<Self> {
        let mut docs = store.load_creator_docs()?.entities;
        crate::text::clean_docs(&mut docs);
        Ok(Self::build(store.load_dump()?, docs))
    }
    pub fn build(dump: Dump, docs: Vec<DocEntity>) -> Self {
        let mut c = Self {
            classes: dump
                .classes
                .into_iter()
                .map(|v| (v.name.clone(), v))
                .collect(),
            enums: dump
                .enums
                .into_iter()
                .map(|e| (e.name.clone(), e))
                .collect(),
            docs: docs
                .into_iter()
                .map(|mut d| {
                    d.kind.make_ascii_lowercase();
                    ((d.kind.clone(), d.name.clone()), d)
                })
                .collect(),
            links: BTreeMap::new(),
            index: Index::default(),
            names: Default::default(),
        };
        let mut types = HashMap::new();
        for n in c.enums.keys() {
            types.insert(n.as_str(), "enum");
        }
        for (k, n) in c.docs.keys() {
            if k == "datatype" {
                types.insert(n.as_str(), "datatype");
            }
        }
        for n in c.classes.keys() {
            types.insert(n.as_str(), "class");
        }
        let mut link = |from: &str, via: &str, sig: &str| {
            for to in sig.split(|ch: char| !ch.is_alphanumeric() && ch != '_') {
                if let Some(kind) = types.get(to).filter(|_| from != to) {
                    let list = c
                        .links
                        .entry((from.into(), to.into(), (*kind).into()))
                        .or_default();
                    if !list.iter().any(|s| s == via) {
                        list.push(via.into())
                    }
                }
            }
        };
        for (name, a) in &c.classes {
            for m in &a.members {
                link(name, &m.name, &m.signature)
            }
        }
        for ((k, name), d) in &c.docs {
            if k != "class" && k != "enum" {
                for m in &d.members {
                    link(name, &m.name, &m.signature())
                }
            }
        }
        c.index = Index::new(&c);
        c
    }
    pub fn doc(&self, k: &str, n: &str) -> Option<&DocEntity> {
        self.docs.get(&(k.into(), n.into()))
    }
    pub fn chain<'a>(&'a self, name: &'a str) -> Vec<&'a str> {
        let mut chain = Vec::new();
        let mut parent = name;
        while let Some(c) = self.classes.get(parent) {
            if chain.contains(&parent) {
                break;
            }
            chain.push(c.name.as_str());
            let Some(next) = &c.superclass else { break };
            parent = next;
        }
        chain
    }
    /// A script of another page that uses this name, or null.
    pub fn example(&self, name: &str, member: &str) -> Value {
        let names = self.names.get_or_init(|| crate::explain::Names::new(self));
        crate::example::find(self, names, name, member)
    }
    pub fn examples(&self, words: &str, limit: usize) -> Value {
        crate::example::list(self, words, limit)
    }
    pub fn explain(&self, text: &str, side: &str) -> Result<Value, ApiError> {
        let names = self.names.get_or_init(|| crate::explain::Names::new(self));
        crate::explain::explain(self, names, text, side)
    }
    /// Whether an ordinary script cannot use what this reference names.
    pub fn restricted(&self, r: &Value) -> bool {
        let text = |k: &str| r[k].as_str().unwrap_or_default();
        let class = |n: &str| self.classes.get(n);
        match text("kind") {
            "class" => class(text("name")).is_some_and(closed),
            "member" => class(text("owner"))
                .and_then(|c| c.members.iter().find(|m| m.name == text("name")))
                .is_some_and(restricted),
            _ => false,
        }
    }
    /// Guides link to each other by path.
    pub fn guide_path(&self, kind: &str, name: &str) -> Option<&str> {
        let d = self.doc(kind, name).filter(|_| kind == "guide")?;
        Some(&d.path)
    }
    fn children(&self, name: &str) -> Vec<&Class> {
        self.classes
            .values()
            .filter(|c| c.superclass.as_deref() == Some(name))
            .collect()
    }
    pub fn map(&self, name: &str) -> Value {
        let children: Vec<_> = self
            .children(name)
            .iter()
            .map(|c| json!({"name":c.name,"count":c.members.len()}))
            .collect();
        let links: Vec<_> = self
            .links
            .iter()
            .filter_map(|((from, to, k), via)| {
                if from == name {
                    Some(json!({"direction":"uses","to":to,"kind":k,"via":via}))
                } else if to == name {
                    Some(json!({"direction":"usedBy","to":from,"kind":self.kind(from),"via":via}))
                } else {
                    None
                }
            })
            .collect();
        json!({"center":name,"chain":self.chain(name),"children":children,"links":links})
    }
    fn kind(&self, name: &str) -> &str {
        if self.classes.contains_key(name) {
            return "class";
        }
        self.docs
            .keys()
            .find(|(_, n)| n == name)
            .map_or("enum", |(k, _)| k.as_str())
    }
    pub fn browse(&self, kind: &str, hidden: bool) -> Result<Value, ApiError> {
        if !matches!(
            kind,
            "class" | "enum" | "datatype" | "library" | "global" | "guide"
        ) {
            return Err(ApiError::invalid());
        }
        let items: Vec<_> = self
            .index
            .rows
            .iter()
            .filter(|r| r.kind == kind && (hidden || !r.hidden))
            .map(|r| {
                let group = if kind == "guide" {
                    self.doc(kind, &r.name)
                        .and_then(|d| d.path.split('/').next())
                        .unwrap_or_default()
                } else if let Some(c) = self.classes.get(&r.name) {
                    c.memory_category.as_deref().unwrap_or_default()
                } else {
                    ""
                };
                let mut item = json!({"name":r.name,"summary":crate::text::line(&r.summary),"group":group,"deprecated":r.deprecated});
                if let Some(c) = self.classes.get(&r.name).filter(|_| kind == "class") {
                    item["chain"] = json!(self.chain(&r.name));
                    item["tags"] = json!(c.caveats.flags)
                }
                if let Some(path) = self.guide_path(kind, &r.name) {
                    item["path"] = json!(path)
                }
                item
            })
            .collect();
        Ok(json!({"items":items}))
    }
    /// The members that the scripts of the documentation use most, and only when there are enough to choose from.
    fn most_used(&self, name: &str) -> Vec<&str> {
        type Used = HashMap<String, HashMap<String, usize>>;
        static USED: std::sync::LazyLock<Used> = std::sync::LazyLock::new(|| {
            serde_json::from_str(include_str!("used.json")).unwrap_or_default()
        });
        let mut all = Vec::new();
        let mut members = 0;
        // Every page would name the same members of the classes that all others are built on.
        let chain = self.chain(name).into_iter();
        for owner in chain.filter(|o| *o == name || !matches!(*o, "Instance" | "Object")) {
            let used = USED.get(owner);
            for m in &self.classes[owner].members {
                if restricted(m) || m.caveats.is_deprecated() {
                    continue;
                }
                members += 1;
                if let Some(n) = used.and_then(|u| u.get(&m.name)) {
                    // What the class itself brings says more about it.
                    all.push((n * if owner == name { 3 } else { 1 }, m.name.as_str()))
                }
            }
        }
        all.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(b.1)));
        all.dedup_by_key(|a| a.1);
        all.truncate(6);
        if all.len() < 3 || members < 10 {
            return Vec::new();
        }
        all.into_iter().map(|(_, m)| m).collect()
    }
    pub fn entry(&self, k: &str, name: &str) -> Value {
        let blank = DocEntity::default();
        let d = self.doc(k, name).or_else(|| {
            let path = name.trim_matches('/');
            let mut docs = self.docs.values().filter(|_| k == "guide");
            docs.find(|d| d.kind == "guide" && d.path == path)
        });
        let name = d.filter(|_| k == "guide").map_or(name, |d| &d.name);
        let class = self.classes.get(name).filter(|_| k == "class");
        let en = self.enums.get(name).filter(|_| k == "enum");
        if class.is_none() && en.is_none() && d.is_none() {
            return Value::Null;
        }
        let d = d.unwrap_or(&blank);
        let tags = class
            .map(|c| &c.caveats.flags)
            .or_else(|| en.map(|e| &e.caveats.flags))
            .unwrap_or(&d.tags);
        let path = if !d.path.is_empty() {
            d.path.clone()
        } else {
            format!(
                "reference/engine/{}/{name}",
                if k == "class" { "classes" } else { "enums" }
            )
        };
        let mut members = Vec::new();
        let mut seen = HashSet::new();
        let mut chain = Vec::new();
        let mut children = Vec::new();
        if class.is_some() {
            children = self.children(name).iter().map(|c| c.name.clone()).collect();
            chain = self.chain(name);
            for owner in &chain {
                let doc = self.doc(k, owner);
                let mut group = Vec::new();
                for m in &self.classes[*owner].members {
                    if !seen.insert((m.kind.as_str(), m.name.as_str())) {
                        continue;
                    }
                    let md = doc.and_then(|d| d.members.iter().find(|dm| dm.name == m.name));
                    group.push(member(owner, Some(m), md));
                }
                self.order(&mut group);
                members.extend(group)
            }
        } else if en.is_none() {
            members = d
                .members
                .iter()
                .map(|m| member(name, None, Some(m)))
                .collect();
            self.order(&mut members)
        }
        let used:Vec<_>=self.links.iter().filter(|((_,to,kind),_)|to==name&&kind==k).map(|((from,_,_),via)|json!({"name":from,"kind":self.kind(from),"how":via.join(", ")})).collect();
        let mut value = json!({"kind":k,"name":name,"summary":d.summary,"description":d.description,"url":format!("https://create.roblox.com/docs/{path}"),
            "deprecated":deprecated(tags,&d.deprecation_message),"tags":tags,"chain":chain,"children":children,"usedBy":used,"samples":samples(&d.samples),
            "media":crate::text::media(&d.description)});
        value["members"] = Value::Array(members);
        if class.is_some() {
            value["mostUsed"] = json!(self.most_used(name))
        }
        if let Some(category) = class
            .and_then(|c| c.memory_category.as_ref())
            .or(d.memory_category.as_ref())
        {
            value["memoryCategory"] = json!(category)
        }
        if k == "guide" {
            value["body"] = json!(d.description);
            value["path"] = json!(d.path);
            if d.interactive {
                value["interactive"] = json!(true)
            }
        }
        if let Some(e) = en {
            value["items"]=Value::Array(e.items.iter().map(|i|{
                let md=d.members.iter().find(|m|m.name==i.name);
                json!({"name":i.name,"value":i.value,"summary":md.map_or("",|m|m.summary.as_str()),"deprecated":i.caveats.is_deprecated()})
            }).collect())
        }
        value
    }
    /// What people use comes first: current, open to everyone, well known, explained, often seen in code.
    fn order(&self, items: &mut [Value]) {
        items.sort_by_cached_key(|m| {
            let name = m["name"].as_str().unwrap_or_default();
            (
                !m["deprecated"].is_null(),
                m["access"]["read"] != "everyone",
                popularity(name),
                m["summary"] == "",
                std::cmp::Reverse(self.index.uses(name)),
                name.to_lowercase(),
            )
        })
    }
}

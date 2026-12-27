use super::model::{split_top_level, Entry, Member, Selection};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

const LUAU_KEYWORDS: &[&str] = &[
    "and", "break", "continue", "do", "else", "elseif", "end", "false", "for", "function", "if",
    "in", "local", "nil", "not", "or", "repeat", "return", "then", "true", "until", "while",
    "self", "type", "export",
];

const ALL_KEYWORDS: &[&str] = &[
    "and",
    "break",
    "continue",
    "do",
    "else",
    "elseif",
    "end",
    "false",
    "for",
    "function",
    "if",
    "in",
    "local",
    "nil",
    "not",
    "or",
    "repeat",
    "return",
    "then",
    "true",
    "until",
    "while",
    "self",
    "class",
    "var",
    "const",
    "let",
    "new",
    "this",
    "default",
    "extends",
    "switch",
    "case",
    "delete",
    "export",
    "import",
    "typeof",
    "void",
    "try",
    "catch",
    "finally",
    "throw",
    "yield",
    "with",
    "debugger",
    "super",
    "enum",
    "public",
    "private",
    "protected",
    "interface",
    "static",
    "implements",
    "package",
    "arguments",
    "eval",
    "await",
    "instanceof",
    "as",
    "is",
    "infer",
    "keyof",
    "readonly",
    "unique",
    "abstract",
    "async",
    "declare",
    "from",
    "get",
    "set",
    "module",
    "namespace",
    "of",
    "out",
    "override",
    "require",
    "satisfies",
    "any",
    "unknown",
    "never",
    "number",
    "string",
    "boolean",
    "symbol",
    "object",
    "bigint",
    "undefined",
    "null",
    "type",
];

const LUAU_STDLIB_GLOBALS: &[&str] = &[
    "print",
    "pairs",
    "ipairs",
    "typeof",
    "type",
    "tostring",
    "tonumber",
    "require",
    "error",
    "assert",
    "pcall",
    "xpcall",
    "select",
    "next",
    "unpack",
    "rawget",
    "rawset",
    "rawequal",
    "rawlen",
    "getmetatable",
    "setmetatable",
    "newproxy",
    "collectgarbage",
    "gcinfo",
    "loadstring",
    "_G",
    "_VERSION",
];

fn metamethod_name(raw: &str) -> Option<&'static str> {
    match raw.trim() {
        "+" | "__add" => Some("__add"),
        "-" | "__sub" => Some("__sub"),
        "*" | "__mul" => Some("__mul"),
        "/" | "__div" => Some("__div"),
        "//" | "__idiv" => Some("__idiv"),
        "%" | "__mod" => Some("__mod"),
        "^" | "__pow" => Some("__pow"),
        "unary -" | "unaryminus" | "__unm" => Some("__unm"),
        _ => None,
    }
}

pub(super) fn is_luau_ident(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with(|c: char| c.is_ascii_digit())
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        && !LUAU_KEYWORDS.contains(&name)
}

pub(super) fn luau_key(name: &str) -> String {
    if is_luau_ident(name) {
        name.to_owned()
    } else {
        format!("[{name:?}]")
    }
}

pub(super) fn luau_prop_access(name: &str) -> String {
    if is_luau_ident(name) {
        format!(".{name}")
    } else {
        format!("[{name:?}]")
    }
}

pub(super) fn ident(name: &str) -> String {
    let mut out: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if out.is_empty()
        || out.starts_with(|c: char| c.is_ascii_digit())
        || ALL_KEYWORDS.contains(&out.as_str())
    {
        out.insert(0, '_')
    }
    out
}

pub(super) fn symbol(e: &Entry) -> String {
    match e.kind.as_str() {
        "enum" => format!("Enum{}", ident(&e.name)),
        "library" | "global" | "guide" => format!("Docs_{}_{}", e.kind, ident(&e.name)),
        _ => ident(&e.name),
    }
}

struct Names<'a> {
    ts: bool,
    classes: BTreeMap<&'a str, &'a Entry>,
    enums: BTreeSet<&'a str>,
    data: BTreeSet<&'a str>,
}

impl Names<'_> {
    fn ty(&self, raw: &str) -> String {
        let ts = self.ts;
        let raw = raw.trim();
        let is_opt = raw.ends_with('?');
        let t = raw.trim_end_matches('?').trim();
        if t.contains('|') {
            let parts = split_top_level(t, '|');
            if parts.len() > 1 {
                let mapped: Vec<_> = parts
                    .into_iter()
                    .map(|p| {
                        let m = self.ty(p);
                        if m == "...unknown" {
                            "unknown".to_string()
                        } else {
                            m
                        }
                    })
                    .collect();
                let joined = mapped.join(" | ");
                return if is_opt {
                    format!("({joined}){}", self.optional(true))
                } else {
                    joined
                };
            }
        }
        if let Some(inner) = t.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
            let inner = inner.trim();
            if !inner.is_empty() && !inner.contains(':') {
                let elem = self.ty(inner);
                let elem = if elem == "...unknown" || elem == "()" || elem == "void" {
                    "unknown".to_string()
                } else {
                    elem
                };
                let arr = if ts {
                    format!("{elem}[]")
                } else {
                    format!("{{{elem}}}")
                };
                return format!("{arr}{}", self.optional(is_opt));
            }
        }
        let t = t.trim_start_matches("Enum.");
        let base = match t {
            "float" | "double" | "int" | "int64" | "int32" | "int16" | "int8" | "uint"
            | "uint64" | "uint32" | "uint16" | "uint8" | "number" => "number",
            "bool" | "boolean" => "boolean",
            "string" | "ContentId" | "ProtectedString" | "BinaryString" | "SharedString" => {
                "string"
            }
            "Content" => {
                if self.data.contains("Content") {
                    return format!("Content{}", self.optional(is_opt));
                }
                "string"
            }
            "null" | "void" | "()" => {
                return if ts { "void" } else { "()" }.to_string();
            }
            "Array" => {
                if ts {
                    "unknown[]"
                } else {
                    "{unknown}"
                }
            }
            "Instances" if self.classes.contains_key("Instance") => {
                if ts {
                    "Instance[]"
                } else {
                    "{Instance}"
                }
            }
            "Dictionary" | "Map" | "table" => {
                if ts {
                    "{[key: string]: unknown}"
                } else {
                    "{[string]: unknown}"
                }
            }
            "Function" | "function" => {
                if ts {
                    "((...args: unknown[]) => unknown)"
                } else {
                    "((...any) -> ...any)"
                }
            }
            "RBXScriptSignal" => {
                if ts {
                    "RBXScriptSignal"
                } else {
                    "RBXScriptSignal<...unknown>"
                }
            }
            "Tuple" => {
                return if ts { "unknown[]" } else { "...unknown" }.to_string();
            }
            "Variant" | "any" => "unknown",
            _ if self.enums.contains(t) => {
                return format!("Enum{}{}", ident(t), self.optional(is_opt))
            }
            _ if self.classes.contains_key(t) || self.data.contains(t) => {
                return format!("{}{}", ident(t), self.optional(is_opt))
            }
            _ => "unknown",
        };
        format!("{base}{}", self.optional(is_opt))
    }

    fn value_ty(&self, raw: &str) -> String {
        let t = self.ty(raw);
        if t == "...unknown" {
            if self.ts {
                "unknown[]".into()
            } else {
                "unknown".into()
            }
        } else {
            t
        }
    }

    fn optional(&self, yes: bool) -> &'static str {
        if !yes {
            ""
        } else if self.ts {
            " | undefined"
        } else {
            "?"
        }
    }

    fn arguments(&self, m: &Member, event: bool) -> String {
        let mut args = Vec::new();
        for (i, p) in m.params.iter().enumerate() {
            if (p.variadic || p.ty == "Tuple") && i + 1 == m.params.len() {
                let elem = if p.ty == "Tuple" || p.ty == "unknown" {
                    "unknown".to_string()
                } else {
                    self.value_ty(&p.ty)
                };
                args.push(if !self.ts && m.kind == "method" {
                    format!("...: {elem}")
                } else if !self.ts {
                    format!("...{elem}")
                } else if event {
                    format!("...{elem}[]")
                } else {
                    format!("...args: {elem}[]")
                });
                continue;
            }
            let t = self.value_ty(&p.ty);
            let name = {
                let plain = ident(&p.name);
                let taken =
                    plain == "self" || m.params[..i].iter().any(|q| ident(&q.name) == plain);
                if taken {
                    format!("{plain}_{i}")
                } else {
                    plain
                }
            };
            let can_omit = p.optional
                && m.params[i..]
                    .iter()
                    .all(|a| a.optional || a.variadic || a.ty == "Tuple");
            args.push(if event {
                format!("{t}{}", self.optional(p.optional))
            } else if self.ts && can_omit {
                format!("{name}?: {t}")
            } else {
                format!("{name}: {t}{}", self.optional(p.optional))
            });
        }
        args.join(", ")
    }

    fn member(&self, out: &mut String, e: &Entry, m: &Member) {
        let ts = self.ts;
        let mut ty = self.ty(&m.result);
        if (m.name == "Parent" && e.name == "Instance")
            || (m.name.starts_with("FindFirst") && ty == "Instance")
        {
            ty.push_str(self.optional(true))
        }
        if m.kind == "method" {
            if ts && m.name == "GetService" {
                for service in self.classes.values().filter(|s| s.has("Service")) {
                    let class = ident(&service.name);
                    writeln!(out, "  GetService(name: {:?}): {class};", service.name).unwrap()
                }
            }
            let args = self.arguments(m, false);
            if ts {
                let n = format!("{:?}", m.name);
                writeln!(out, "  {n}({args}): {ty};").unwrap()
            } else if is_luau_ident(&m.name) {
                let comma = if args.is_empty() { "" } else { ", " };
                writeln!(out, "  function {}(self{comma}{args}): {ty}", m.name).unwrap()
            } else {
                let owner = symbol(e);
                let comma = if args.is_empty() { "" } else { ", " };
                let key = luau_key(&m.name);
                writeln!(out, "  {key}: (self: {owner}{comma}{args}) -> {ty}").unwrap()
            }
            return;
        }
        if m.kind == "event" {
            let args = self.arguments(m, true);
            ty = if ts {
                format!("RBXScriptSignal<[{args}]>")
            } else {
                format!(
                    "RBXScriptSignal<{}>",
                    if args.is_empty() { "()" } else { &args }
                )
            };
        } else if matches!(m.kind.as_str(), "callback" | "function" | "constructor") {
            let args = self.arguments(m, false);
            ty = format!("({args}) {} {ty}", if ts { "=>" } else { "->" });
        } else {
            ty = self.value_ty(&m.result);
            if m.name == "Parent" && e.name == "Instance" && !ty.ends_with('?') && !ts {
                ty.push('?');
            } else if m.name.starts_with("FindFirst") && ty == "Instance" {
                ty.push_str(self.optional(true));
            }
        }
        let key = if ts {
            format!("{:?}", m.name)
        } else {
            luau_key(&m.name)
        };
        let ro = if ts && (m.kind == "event" || m.tags.iter().any(|s| s == "ReadOnly")) {
            "readonly "
        } else if !ts && m.tags.iter().any(|s| s == "ReadOnly") && !key.starts_with('[') {
            "read "
        } else {
            ""
        };
        writeln!(out, "  {ro}{key}: {ty}{}", if ts { ";" } else { "" }).unwrap()
    }

    fn statics(&self, out: &mut String, e: &Entry) {
        if e.kind == "global" && e.name == "Roblox globals" {
            let mut globals: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
            for m in &e.members {
                if matches!(m.name.as_str(), "game" | "workspace" | "script" | "Enum")
                    || LUAU_STDLIB_GLOBALS.contains(&m.name.as_str())
                    || !is_luau_ident(&m.name)
                {
                    continue;
                }
                let ty = match m.kind.as_str() {
                    "property" | "constant" => self.value_ty(&m.result),
                    "function" => {
                        let args = if m.signature == "unknown" {
                            if self.ts {
                                "...args: unknown[]".into()
                            } else {
                                "...unknown".into()
                            }
                        } else {
                            self.arguments(m, false)
                        };
                        format!(
                            "(({args}) {} {})",
                            if self.ts { "=>" } else { "->" },
                            self.ty(&m.result)
                        )
                    }
                    _ => continue,
                };
                globals.entry(m.name.clone()).or_default().insert(ty);
            }
            // The reference describes these too loosely to check a script with them.
            if !self.ts {
                for (name, ty) in [
                    ("collectgarbage", "((mode: \"count\") -> number)"),
                    (
                        "loadstring",
                        "((src: string, chunkname: string?) -> (((...any) -> any)?, string?))",
                    ),
                    ("shared", "any"),
                    ("wait", "((seconds: number?) -> (number, number))"),
                    (
                        "ypcall",
                        "((f: (...any) -> ...any, ...any) -> (boolean, ...any))",
                    ),
                    ("warn", "((...any) -> ())"),
                ] {
                    globals.insert(name.into(), BTreeSet::from([ty.to_string()]));
                }
            }
            for (name, values) in globals {
                let joined = values.into_iter().collect::<Vec<_>>().join(" & ");
                if self.ts {
                    writeln!(out, "export declare const {name}: {joined};").unwrap();
                } else {
                    writeln!(out, "declare {name}: {joined}").unwrap();
                }
            }
            return;
        }
        let is_task_lib = e.kind == "library" && e.name == "task";
        if (e.kind != "datatype" || e.name == "Instance") && !is_task_lib {
            return;
        }
        let mut fields: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let n = if is_task_lib {
            "task".to_string()
        } else {
            symbol(e)
        };
        for m in &e.members {
            if metamethod_name(&m.name).is_some() {
                continue;
            }
            let ty = match m.kind.as_str() {
                "constant" => self.value_ty(&m.result),
                "property" if is_task_lib => self.value_ty(&m.result),
                "constructor" | "function" => {
                    let args = if m.signature == "unknown" {
                        if self.ts {
                            "...args: unknown[]".into()
                        } else {
                            "...unknown".into()
                        }
                    } else {
                        self.arguments(m, false)
                    };
                    let ret = if m.kind == "constructor" {
                        n.clone()
                    } else {
                        self.ty(&m.result)
                    };
                    format!("(({args}) {} {ret})", if self.ts { "=>" } else { "->" })
                }
                _ => continue,
            };
            let key = if self.ts {
                format!("{:?}", m.name)
            } else {
                luau_key(&m.name)
            };
            fields.entry(key).or_default().insert(ty);
        }
        if fields.is_empty() {
            return;
        }
        let prefix = if self.ts {
            "export declare const"
        } else {
            "declare"
        };
        writeln!(out, "{prefix} {n}: {{").unwrap();
        for (k, values) in fields {
            writeln!(
                out,
                "  {k}: {},",
                values.into_iter().collect::<Vec<_>>().join(" & ")
            )
            .unwrap();
        }
        out.push_str("}\n");
    }

    fn entry(&self, out: &mut String, e: &Entry) {
        let n = symbol(e);
        let parent = e
            .superclass
            .as_deref()
            .filter(|s| self.classes.contains_key(s));
        let mut extends = parent
            .map(|p| format!(" extends {}", ident(p)))
            .unwrap_or_default();
        let emitted = |m: &&Member| {
            !(matches!(
                m.kind.as_str(),
                "constructor" | "constant" | "mathoperation"
            ) || (e.kind == "datatype" && m.kind == "function")
                || metamethod_name(&m.name).is_some()
                || m.name.is_empty())
        };
        if self.ts {
            if let Some(p) = parent {
                let mut inherited = BTreeSet::new();
                let mut seen = BTreeSet::new();
                let mut base = Some(p);
                while let Some(c) = base.and_then(|s| self.classes.get(s)) {
                    if !seen.insert(&c.name) {
                        break;
                    }
                    inherited.extend(c.members.iter().filter(emitted).map(|m| &m.name));
                    base = c.superclass.as_deref();
                }
                let keys: BTreeSet<_> = e
                    .members
                    .iter()
                    .filter(emitted)
                    .filter(|m| inherited.contains(&m.name))
                    .map(|m| format!("{:?}", m.name))
                    .collect();
                if !keys.is_empty() {
                    let list: Vec<_> = keys.into_iter().collect();
                    extends = format!(" extends Omit<{}, {}>", ident(p), list.join(" | "))
                }
            }
            writeln!(out, "export interface {n}{extends} {{").unwrap();
        } else {
            writeln!(out, "declare extern type {n}{extends} with").unwrap()
        }
        let mut fields = BTreeSet::new();
        for m in e.members.iter().filter(emitted) {
            let dedup_key = if self.ts {
                m.name.clone()
            } else {
                luau_key(&m.name)
            };
            if !fields.insert(dedup_key) && !(self.ts && m.kind == "method") {
                continue;
            }
            self.member(out, e, m)
        }
        if !self.ts && e.kind == "datatype" {
            let mut metamethods: BTreeMap<&'static str, BTreeSet<String>> = BTreeMap::new();
            for m in &e.members {
                let Some(meta) = metamethod_name(&m.name) else {
                    continue;
                };
                if m.signature == "unknown" {
                    continue;
                }
                let ret = self.ty(&m.result);
                if meta == "__unm" {
                    metamethods
                        .entry(meta)
                        .or_default()
                        .insert(format!("((self: {n}) -> {ret})"));
                } else if m.params.len() == 2 && m.params[0].ty == e.name {
                    let rhs = self.value_ty(&m.params[1].ty);
                    metamethods
                        .entry(meta)
                        .or_default()
                        .insert(format!("((self: {n}, other: {rhs}) -> {ret})"));
                } else if m.params.len() == 1 {
                    let rhs = self.value_ty(&m.params[0].ty);
                    metamethods
                        .entry(meta)
                        .or_default()
                        .insert(format!("((self: {n}, other: {rhs}) -> {ret})"));
                }
            }
            for (meta, sigs) in metamethods {
                writeln!(
                    out,
                    "  {meta}: {}",
                    sigs.into_iter().collect::<Vec<_>>().join(" & ")
                )
                .unwrap();
            }
        }
        out.push_str(if self.ts { "}\n" } else { "end\n" });
    }
}

pub(super) fn declarations(s: &Selection<'_>, ts: bool) -> String {
    let mut names = Names {
        ts,
        classes: BTreeMap::new(),
        enums: BTreeSet::new(),
        data: BTreeSet::new(),
    };
    for e in &s.entries {
        match e.kind.as_str() {
            "class" => {
                names.classes.insert(&e.name, e);
            }
            "datatype" => {
                names.data.insert(&e.name);
            }
            "enum" => {
                names.enums.insert(&e.name);
            }
            _ => {}
        }
    }
    let mut out = format!(
        "{} Roblox engine {}\n",
        if ts { "//" } else { "--" },
        s.version
    );
    out.push_str(if ts {
        r#"export interface RBXScriptConnection { readonly Connected: boolean; Disconnect(): void; }
export interface RBXScriptSignal<T extends unknown[] = unknown[]> {
  Connect(callback: (...args: T) => void): RBXScriptConnection;
  ConnectParallel(callback: (...args: T) => void): RBXScriptConnection;
  Once(callback: (...args: T) => void): RBXScriptConnection;
  Wait(): T;
}
export interface EnumItem { readonly Name: string; readonly Value: number; }
"#
    } else {
        r#"declare extern type RBXScriptConnection with
  read Connected: boolean
  function Disconnect(self): ()
end
export type RBXScriptSignal<T... = ...unknown> = {
  Connect: (self: RBXScriptSignal<T...>, callback: (T...) -> ()) -> RBXScriptConnection,
  ConnectParallel: (self: RBXScriptSignal<T...>, callback: (T...) -> ()) -> RBXScriptConnection,
  Once: (self: RBXScriptSignal<T...>, callback: (T...) -> ()) -> RBXScriptConnection,
  Wait: (self: RBXScriptSignal<T...>) -> T...,
}
declare extern type Enum with
  function GetEnumItems(self): { any }
  function FromValue(self, Number: number): any
  function FromName(self, Name: string): any
end
declare extern type EnumItem with
  read Name: string
  read Value: number
  read EnumType: Enum
  function IsA(self, enumName: string): boolean
end
"#
    });
    let mut enums = String::new();
    for e in &s.entries {
        let n = symbol(e);
        match e.kind.as_str() {
            "enum" => {
                if ts {
                    writeln!(
                        out,
                        "export interface {n} extends EnumItem {{ readonly EnumType: {{ readonly Name: {:?} }} }}",
                        e.name
                    )
                    .unwrap();
                    writeln!(enums, "  readonly {:?}: {{", e.name).unwrap();
                    let mut seen_items = BTreeSet::new();
                    for item in &e.items {
                        if seen_items.insert(&item.name) {
                            writeln!(enums, "    readonly {:?}: {n},", item.name).unwrap()
                        }
                    }
                    enums.push_str("  },\n");
                } else {
                    writeln!(out, "declare extern type {n} extends EnumItem with end").unwrap();
                    writeln!(out, "declare extern type {n}_INTERNAL extends Enum with").unwrap();
                    let mut seen_items = BTreeSet::new();
                    for item in &e.items {
                        let key = luau_key(&item.name);
                        if seen_items.insert(key.clone()) {
                            writeln!(out, "  {key}: {n}").unwrap();
                        }
                    }
                    writeln!(out, "  function GetEnumItems(self): {{ {n} }}").unwrap();
                    writeln!(out, "  function FromName(self, Name: string): {n}?").unwrap();
                    writeln!(out, "  function FromValue(self, Value: number): {n}?").unwrap();
                    out.push_str("end\n");
                    writeln!(enums, "  {}: {n}_INTERNAL,", luau_key(&e.name)).unwrap();
                }
            }
            "class" => {}
            "datatype"
                if names.classes.contains_key(e.name.as_str())
                    || matches!(
                        n.as_str(),
                        "RBXScriptSignal" | "RBXScriptConnection" | "EnumItem" | "Enum"
                    ) => {}
            _ => {
                names.entry(&mut out, e);
                names.statics(&mut out, e)
            }
        }
    }
    if !enums.is_empty() {
        if ts {
            out.push_str("export declare const Enum: {\n");
            out.push_str(&enums);
            out.push_str("}\n");
        } else {
            out.push_str("type ENUM_LIST = {\n");
            out.push_str(&enums);
            out.push_str("}\ndeclare Enum: ENUM_LIST\n");
        }
    }
    // External types require their base to be declared first.
    let mut done = BTreeSet::new();
    for e in names.classes.values() {
        let mut chain = Vec::new();
        let mut base = Some(*e);
        while let Some(c) = base {
            if !done.insert(&c.name) {
                break;
            }
            chain.push(c);
            base = c
                .superclass
                .as_deref()
                .and_then(|p| names.classes.get(p).copied());
        }
        for c in chain.into_iter().rev() {
            names.entry(&mut out, c)
        }
    }
    if names.classes.contains_key("DataModel") {
        out.push_str(if ts {
            "export declare const game: DataModel;\n"
        } else {
            "declare game: DataModel\n"
        })
    }
    if names.classes.contains_key("Workspace") {
        out.push_str(if ts {
            "export declare const workspace: Workspace;\n"
        } else {
            "declare workspace: Workspace\n"
        })
    }
    if names.classes.contains_key("LuaSourceContainer") {
        out.push_str(if ts {
            "export declare const script: LuaSourceContainer;\n"
        } else {
            "declare script: LuaSourceContainer\n"
        })
    }
    let creators = names
        .classes
        .values()
        .filter(|e| !e.has("NotCreatable") && !e.has("Service"))
        .map(|e| e.name.as_str())
        .collect::<Vec<_>>();
    if ts {
        if !creators.is_empty() {
            let parent = if names.classes.contains_key("Instance") {
                ", parent?: Instance"
            } else {
                ""
            };
            out.push_str("export declare const Instance: {\n");
            for name in &creators {
                writeln!(out, "  \"new\"(name: {name:?}{parent}): {};", ident(name)).unwrap()
            }
            if names.classes.contains_key("Instance") {
                writeln!(out, "  \"new\"(name: string{parent}): Instance;").unwrap();
            }
            out.push_str("}\n");
        }
    } else {
        // luau-lsp resolves creatable class constructors and services from metadata.
        let services = names
            .classes
            .values()
            .filter(|e| e.has("Service"))
            .map(|e| e.name.as_str())
            .collect::<Vec<_>>();
        let metadata = serde_json::json!({"CREATABLE_INSTANCES":creators,"SERVICES":services});
        out.insert_str(0, &format!("--#METADATA#{metadata}\n"));
        if !creators.is_empty() {
            out.push_str(if names.classes.contains_key("Instance") {
                "declare Instance: { new: ((className: string, parent: Instance?) -> Instance) }\n"
            } else {
                "declare Instance: { new: ((className: string) -> unknown) }\n"
            });
        }
    }
    out
}

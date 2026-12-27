//! Data model for the distilled API. Caveats (tags) stay attached to every entry.

/// Caveats carried by a class, member, enum, or enum item.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Caveats {
    /// Plain tags, e.g. `Deprecated`, `ReadOnly`, `NotReplicated`, `Hidden`,
    /// `Yields`, `NotCreatable`, `Service`, `NotScriptable`, `WriteOnly`.
    pub flags: Vec<String>,
    /// Thread safety as reported upstream: `Safe`, `Unsafe`, `ReadSafe`, `Unknown`.
    pub thread_safety: Option<String>,
    /// Preferred descriptor name from object-valued tags, when upstream sets one.
    pub preferred_name: Option<String>,
}

impl Caveats {
    pub fn has(&self, flag: &str) -> bool {
        self.flags.iter().any(|f| f == flag)
    }

    pub fn is_deprecated(&self) -> bool {
        self.has("Deprecated")
    }

    /// Flags joined for storage. Flag names never contain commas.
    pub fn join_flags(&self) -> String {
        self.flags.join(",")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemberKind {
    Property,
    Function,
    Event,
    Callback,
}

impl MemberKind {
    pub fn as_str(self) -> &'static str {
        match self {
            MemberKind::Property => "Property",
            MemberKind::Function => "Function",
            MemberKind::Event => "Event",
            MemberKind::Callback => "Callback",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "Property" => Some(MemberKind::Property),
            "Function" => Some(MemberKind::Function),
            "Event" => Some(MemberKind::Event),
            "Callback" => Some(MemberKind::Callback),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Member {
    /// Owning class (inherited members are not copied into subclasses).
    pub class: String,
    pub kind: MemberKind,
    pub name: String,
    /// Property: value type. Function/Callback: `(params) -> return`. Event: `(params)`.
    pub signature: String,
    pub category: Option<String>,
    pub default_value: Option<String>,
    /// Rendered security context, e.g. `None`, `RobloxScriptSecurity`, or `Read=X, Write=Y`.
    pub security: String,
    /// Capabilities such as `Capture`, flattened (e.g. `Read:Capture`).
    pub capabilities: Vec<String>,
    pub caveats: Caveats,
}

#[derive(Debug, Clone)]
pub struct Class {
    pub name: String,
    pub superclass: Option<String>,
    pub memory_category: Option<String>,
    pub caveats: Caveats,
    pub members: Vec<Member>,
}

#[derive(Debug, Clone)]
pub struct EnumItem {
    pub name: String,
    pub value: i64,
    pub caveats: Caveats,
    pub legacy_names: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Enum {
    pub name: String,
    pub caveats: Caveats,
    pub items: Vec<EnumItem>,
}

/// A parsed API dump.
#[derive(Debug, Clone)]
pub struct Dump {
    /// The dump's own `Version` field, rendered as a string.
    pub version: String,
    pub classes: Vec<Class>,
    pub enums: Vec<Enum>,
}

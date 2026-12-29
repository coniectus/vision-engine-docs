//! The script as a tree, read by the official Luau parser. Nothing here can run a script.
use serde::Deserialize;
use std::ffi::{c_char, CStr};

extern "C" {
    fn luau_read(text: *const c_char, len: usize) -> *mut c_char;
    fn luau_free(text: *mut c_char);
}

/// First line, first column, last line, last column. All from 0, columns in bytes.
pub type Place = [usize; 4];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum Kind {
    // expressions
    Group,
    Nil,
    Bool,
    Number,
    String,
    Local,
    Global,
    Varargs,
    Call,
    IndexName,
    Index,
    Function,
    Table,
    Unary,
    Binary,
    Cast,
    IfElse,
    Interp,
    ErrorExpr,
    Other,
    // statements
    Block,
    If,
    While,
    Repeat,
    Break,
    Continue,
    Return,
    Expr,
    Declare,
    For,
    ForIn,
    Assign,
    Compound,
    Func,
    LocalFunc,
    TypeAlias,
    ErrorStat,
    OtherStat,
    Var,
}

type Child = Option<Box<Node>>;

#[derive(Debug, Deserialize)]
pub struct Spot {
    pub l: Place,
}

#[derive(Debug, Deserialize)]
pub struct Item {
    pub kind: String,
    pub key: Child,
    pub value: Child,
}

/// One expression or statement. Only the fields of its kind are filled.
#[derive(Debug, Deserialize)]
pub struct Node {
    pub k: Kind,
    pub l: Place,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub id: usize,
    /// The text of a string.
    #[serde(default)]
    pub v: String,
    /// The value of a true or false.
    #[serde(default)]
    pub yes: bool,
    #[serde(default)]
    pub op: String,
    /// Where the name after a dot or colon stands.
    #[serde(default)]
    pub il: Place,
    pub ann: Option<Spot>,
    pub t: Option<Spot>,
    pub e: Child,
    pub f: Child,
    pub a: Child,
    pub b: Child,
    pub c: Child,
    pub i: Child,
    pub from: Child,
    pub to: Child,
    pub step: Child,
    pub var: Child,
    pub value: Child,
    pub target: Child,
    pub func: Child,
    pub then: Child,
    #[serde(rename = "else")]
    pub other: Child,
    #[serde(default, deserialize_with = "present")]
    pub body: Vec<Node>,
    #[serde(default, deserialize_with = "present")]
    pub args: Vec<Node>,
    #[serde(default, deserialize_with = "present")]
    pub parts: Vec<Node>,
    #[serde(default, deserialize_with = "present")]
    pub vars: Vec<Node>,
    #[serde(default, deserialize_with = "present")]
    pub values: Vec<Node>,
    #[serde(default, deserialize_with = "present")]
    pub list: Vec<Node>,
    #[serde(default, deserialize_with = "present")]
    pub stats: Vec<Node>,
    #[serde(default)]
    pub items: Vec<Item>,
}

/// What stands too deep to read arrives as null and is left out.
fn present<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<Node>, D::Error> {
    Ok(Vec::<Option<Node>>::deserialize(d)?
        .into_iter()
        .flatten()
        .collect())
}
#[derive(Debug, Deserialize)]
pub struct Problem {
    pub l: Place,
    pub msg: String,
}
#[derive(Debug, Deserialize)]
pub struct Tree {
    pub errors: Vec<Problem>,
    pub root: Option<Node>,
}

/// None when the parser itself gave up.
pub fn read(text: &str) -> Option<Tree> {
    // SAFETY: the parser gets the length and only reads. Its answer is one text with an end mark, copied
    // before it is given back.
    let answer = unsafe {
        let raw = luau_read(text.as_ptr().cast(), text.len());
        if raw.is_null() {
            return None;
        }
        let copy = CStr::from_ptr(raw).to_bytes().to_vec();
        luau_free(raw);
        copy
    };
    let answer = String::from_utf8_lossy(&answer);
    let mut json = serde_json::Deserializer::from_str(&answer);
    json.disable_recursion_limit();
    Tree::deserialize(&mut json).ok()
}

//! Deserialize the API dump JSON into the model. Caveat tags are normalized, not dropped.
//!
//! Upstream quirks handled here (observed in Full-API-Dump.json, Version 1):
//! - `Tags` entries are either strings (`"Deprecated"`) or objects
//!   (`{"PreferredDescriptorName": "...", "ThreadSafety": "..."}`).
//! - Property `Security` and `Capabilities` are objects (`{"Read": ..., "Write": ...}`);
//!   Function/Event/Callback `Security` is a string.
//! - Function `ReturnType` is usually an object but occasionally a list.

use anyhow::{bail, Context, Result};
use serde::Deserialize;
use serde_json::Value;

use crate::model::{Caveats, Class, Dump, Enum, EnumItem, Member, MemberKind};

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawDump {
    #[serde(default)]
    version: Option<Value>,
    #[serde(default)]
    classes: Vec<RawClass>,
    #[serde(default)]
    enums: Vec<RawEnum>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawClass {
    name: String,
    #[serde(default)]
    superclass: Option<String>,
    #[serde(default)]
    memory_category: Option<String>,
    #[serde(default)]
    tags: Vec<Value>,
    #[serde(default)]
    members: Vec<RawMember>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawMember {
    member_type: String,
    name: String,
    #[serde(default)]
    category: Option<String>,
    #[serde(rename = "Default", default)]
    default_value: Option<Value>,
    #[serde(default)]
    security: Value,
    #[serde(default)]
    tags: Vec<Value>,
    #[serde(default)]
    thread_safety: Option<String>,
    #[serde(default)]
    value_type: Option<Value>,
    #[serde(default)]
    return_type: Option<Value>,
    #[serde(default)]
    parameters: Vec<RawParam>,
    #[serde(default)]
    capabilities: Value,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawParam {
    name: String,
    #[serde(rename = "Type", default)]
    ty: Option<Value>,
    #[serde(rename = "Default", default)]
    default_value: Option<Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawEnum {
    name: String,
    #[serde(default)]
    tags: Vec<Value>,
    #[serde(default)]
    items: Vec<RawEnumItem>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawEnumItem {
    name: String,
    value: i64,
    #[serde(default)]
    tags: Vec<Value>,
    #[serde(default)]
    legacy_names: Vec<String>,
}

/// Parse raw `Full-API-Dump.json` bytes into the model.
pub fn parse_dump(bytes: &[u8]) -> Result<Dump> {
    let raw: RawDump =
        serde_json::from_slice(bytes).context("input is not JSON in the API-dump shape")?;
    for c in &raw.classes {
        if c.name.is_empty()
            || c.members.iter().any(|m| {
                m.name.is_empty()
                    || MemberKind::parse(&m.member_type).is_none()
                    || (m.member_type == "Property" && m.value_type.is_none())
            })
        {
            bail!("Incomplete class")
        }
    }
    if raw
        .enums
        .iter()
        .any(|e| e.name.is_empty() || e.items.iter().any(|i| i.name.is_empty()))
    {
        bail!("Incomplete enum")
    }
    if raw.classes.is_empty() && raw.enums.is_empty() {
        bail!("dump has no Classes or Enums; is this Full-API-Dump.json?");
    }
    Ok(Dump {
        version: raw
            .version
            .as_ref()
            .map(render_value)
            .unwrap_or_else(|| "unknown".to_string()),
        classes: raw.classes.into_iter().map(convert_class).collect(),
        enums: raw.enums.into_iter().map(convert_enum).collect(),
    })
}

fn convert_class(c: RawClass) -> Class {
    let RawClass {
        name,
        superclass,
        memory_category,
        tags,
        members,
    } = c;
    let caveats = parse_caveats(&tags, None);
    let members = members
        .into_iter()
        .filter_map(|m| convert_member(&name, m))
        .collect();
    Class {
        name,
        superclass,
        memory_category,
        caveats,
        members,
    }
}

fn convert_member(class: &str, m: RawMember) -> Option<Member> {
    let kind = MemberKind::parse(&m.member_type)?;
    let (signature, default_value) = match kind {
        MemberKind::Property => (
            m.value_type
                .as_ref()
                .map(render_type)
                .unwrap_or_else(|| "?".to_string()),
            m.default_value.as_ref().map(render_value),
        ),
        MemberKind::Event => (format!("({})", render_params(&m.parameters)), None),
        MemberKind::Function | MemberKind::Callback => {
            let ret = m
                .return_type
                .as_ref()
                .map(render_type)
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "()".to_string());
            (
                format!("({}) -> {}", render_params(&m.parameters), ret),
                None,
            )
        }
    };
    Some(Member {
        class: class.to_string(),
        kind,
        name: m.name,
        signature,
        category: m.category,
        default_value,
        security: render_security(&m.security),
        capabilities: render_caps(&m.capabilities),
        caveats: parse_caveats(&m.tags, m.thread_safety.as_deref()),
    })
}

fn convert_enum(e: RawEnum) -> Enum {
    let RawEnum { name, tags, items } = e;
    let caveats = parse_caveats(&tags, None);
    let items = items
        .into_iter()
        .map(|i| EnumItem {
            caveats: parse_caveats(&i.tags, None),
            name: i.name,
            value: i.value,
            legacy_names: i.legacy_names,
        })
        .collect();
    Enum {
        name,
        caveats,
        items,
    }
}

/// Split raw tags into flags (strings) and object-valued metadata.
fn parse_caveats(tags: &[Value], thread_safety: Option<&str>) -> Caveats {
    let mut c = Caveats {
        thread_safety: thread_safety.filter(|s| !s.is_empty()).map(str::to_string),
        ..Default::default()
    };
    for tag in tags {
        match tag {
            Value::String(s) => c.flags.push(s.clone()),
            Value::Object(map) => {
                for (k, v) in map {
                    let v = render_value(v);
                    match k.as_str() {
                        "PreferredDescriptorName" => c.preferred_name = Some(v),
                        "ThreadSafety" => {
                            if c.thread_safety.is_none() {
                                c.thread_safety = Some(v);
                            }
                        }
                        other => c.flags.push(format!("{other}={v}")),
                    }
                }
            }
            other => c.flags.push(render_value(other)),
        }
    }
    c
}

fn render_value(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// A type reference is `{"Category": ..., "Name": ...}`, or a list of them.
fn render_type(v: &Value) -> String {
    match v {
        Value::Object(o) => o
            .get("Name")
            .map(render_value)
            .unwrap_or_else(|| "?".to_string()),
        Value::Array(items) => items.iter().map(render_type).collect::<Vec<_>>().join(", "),
        other => render_value(other),
    }
}

fn render_params(params: &[RawParam]) -> String {
    params
        .iter()
        .map(|p| {
            let ty =
                p.ty.as_ref()
                    .map(render_type)
                    .unwrap_or_else(|| "?".to_string());
            match p.default_value.as_ref() {
                Some(d) if !d.is_null() => format!("{}: {} = {}", p.name, ty, render_value(d)),
                _ => format!("{}: {}", p.name, ty),
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn render_security(v: &Value) -> String {
    match v {
        Value::Object(o) => {
            let read = o.get("Read").map(render_value).unwrap_or_default();
            let write = o.get("Write").map(render_value).unwrap_or_default();
            if read == write {
                read
            } else {
                format!("Read={read}, Write={write}")
            }
        }
        Value::Null => String::new(),
        other => render_value(other),
    }
}

/// Lists become plain names. Property objects like `{"Read": ["Capture"]}` become `Read:Capture`.
fn render_caps(v: &Value) -> Vec<String> {
    match v {
        Value::Array(items) => items.iter().map(render_value).collect(),
        Value::Object(o) => o
            .iter()
            .flat_map(|(k, v)| match v {
                Value::Array(items) => items
                    .iter()
                    .map(|i| format!("{k}:{}", render_value(i)))
                    .collect::<Vec<_>>(),
                other => vec![format!("{k}:{}", render_value(other))],
            })
            .collect(),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_caveats_and_renders_signatures() {
        let json = br#"{"Version":1,"Classes":[{"Name":"Part","Superclass":"BasePart","MemoryCategory":"Instances","Tags":["NotCreatable"],"Members":[
          {"MemberType":"Property","Name":"Size","Category":"Data","Default":"","Security":{"Read":"None","Write":"None"},"Tags":["ReadOnly",{"PreferredDescriptorName":"Size2","ThreadSafety":"Unknown"}],"ThreadSafety":"ReadSafe","ValueType":{"Category":"DataType","Name":"Vector3"},"Capabilities":{"Read":["Capture"]}},
          {"MemberType":"Function","Name":"Destroy","Parameters":[{"Name":"x","Type":{"Category":"Primitive","Name":"int"}}],"ReturnType":{"Category":"Primitive","Name":"null"},"Security":"None","Tags":["Deprecated"],"ThreadSafety":"Unsafe"}
        ]}],"Enums":[{"Name":"E","Items":[{"Name":"A","Value":0,"Tags":["Deprecated"]}]}]}"#;
        let d = parse_dump(json).unwrap();
        assert_eq!(d.version, "1");
        let p = &d.classes[0];
        assert!(p.caveats.has("NotCreatable"));
        let size = &p.members[0];
        assert_eq!(size.signature, "Vector3");
        assert_eq!(size.security, "None");
        assert_eq!(size.capabilities, vec!["Read:Capture".to_string()]);
        assert_eq!(size.caveats.preferred_name.as_deref(), Some("Size2"));
        assert_eq!(size.caveats.thread_safety.as_deref(), Some("ReadSafe"));
        assert!(size.caveats.has("ReadOnly"));
        let destroy = &p.members[1];
        assert!(destroy.caveats.is_deprecated());
        assert_eq!(destroy.signature, "(x: int) -> null");
        assert!(d.enums[0].items[0].caveats.is_deprecated());
    }

    #[test]
    fn rejects_unrelated_json() {
        assert!(parse_dump(b"{\"hello\": 1}").is_err());
    }
}

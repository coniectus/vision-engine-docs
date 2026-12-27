//! Model Context Protocol over standard input and output, read only.
use crate::{list, text};
use anyhow::Result;
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use vw_docs_core::api::Api;

const PROTOCOL: &str = "2024-11-05";

pub fn run(api: &Api) -> Result<()> {
    let mut out = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(Value::Array(batch)) => {
                let replies: Vec<_> = batch.iter().filter_map(|m| handle(api, m)).collect();
                (!replies.is_empty()).then_some(Value::Array(replies))
            }
            Ok(message) => handle(api, &message),
            Err(_) => Some(failure(&Value::Null, -32700, "The line is not valid JSON.")),
        };
        if let Some(reply) = reply {
            writeln!(out, "{reply}")?;
            out.flush()?;
        }
    }
    Ok(())
}
fn failure(id: &Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

fn tools() -> Value {
    let tool = |name: &str, about: &str, properties: Value, required: &[&str]| json!({"name": name, "description": about, "inputSchema": {"type": "object", "properties": properties, "required": required}});
    let name = json!({"type": "string"});
    json!([
        tool("roblox_search_api", "Search classes, members, enums, data types, libraries and guides by name, by parts of a name or by words.",
            json!({"query": name, "kind": {"type": "string", "enum": ["class", "enum", "datatype", "library", "global", "guide"]}, "limit": {"type": "integer", "minimum": 1, "maximum": 100}}), &["query"]),
        tool("roblox_get_class", "Get one class with its own members, description and examples.", json!({"name": name}), &["name"]),
        tool("roblox_get_properties", "List the properties of a class, with the inherited ones unless told otherwise.",
            json!({"class_name": name, "include_inherited": {"type": "boolean"}}), &["class_name"]),
        tool("roblox_get_hierarchy", "Get the parents of a class, its children and what uses it.", json!({"class_name": name}), &["class_name"]),
        tool("roblox_get_enum", "Get an enum with its items and values.", json!({"name": name}), &["name"]),
        tool("roblox_get_entry", "Get any entry: class, enum, datatype, library, global or guide.",
            json!({"kind": {"type": "string"}, "name": name}), &["kind", "name"]),
        tool("get_release_notes", "Get the notes and API changes of one release.", json!({"release": {"type": "integer"}}), &["release"]),
        tool("get_coverage", "Get the engine version, the counts and the age of the stored data.", json!({}), &[])
    ])
}

fn handle(api: &Api, message: &Value) -> Option<Value> {
    let id = message.get("id")?;
    let Some(method) = message["method"].as_str() else {
        return Some(failure(id, -32600, "The request has no method."));
    };
    let result = match method {
        "initialize" => {
            json!({"protocolVersion": PROTOCOL, "capabilities": {"tools": {}}, "serverInfo": {"name": "vw-docs-mcp", "version": env!("CARGO_PKG_VERSION")},
            "instructions": "Local, read-only reference of the Roblox engine. Search first, then get the entry."})
        }
        "ping" => json!({}),
        "tools/list" => json!({"tools": tools()}),
        "tools/call" => {
            let params = &message["params"];
            match tool(api, text(&params["name"]), &params["arguments"]) {
                Some(Ok(value)) => {
                    json!({"content": [{"type": "text", "text": value.to_string()}], "isError": false})
                }
                Some(Err(text)) => {
                    json!({"content": [{"type": "text", "text": text}], "isError": true})
                }
                None => return Some(failure(id, -32602, "There is no tool with this name.")),
            }
        }
        _ => return Some(failure(id, -32601, "This method is not supported.")),
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
}

fn tool(api: &Api, name: &str, args: &Value) -> Option<Result<Value, String>> {
    let call = |name: &str, args: Value| api.call(name, args, |_| {}).map_err(|e| e.message);
    let entry = |kind: &Value, name: &Value| {
        let found = call("entry", json!({"kind": kind, "name": name}))?;
        if found.is_null() {
            return Err(format!("There is no {} named {}.", text(kind), text(name)));
        }
        Ok(found)
    };
    let class = json!("class");
    Some(match name {
        "roblox_search_api" => {
            let mut query = json!({"q": args["query"], "limit": args["limit"].as_u64().unwrap_or(25).clamp(1, 100)});
            if let Some(kind) = args["kind"].as_str().filter(|k| *k != "all") {
                query["kinds"] = json!([kind])
            }
            call("search", query)
        }
        "roblox_get_class" => entry(&class, &args["name"]).map(|mut e| {
            let own: Vec<_> = list(&e["members"])
                .iter()
                .filter(|m| m["from"] == e["name"])
                .cloned()
                .collect();
            e["members"] = json!(own);
            e
        }),
        "roblox_get_properties" => entry(&class, &args["class_name"]).map(|e| {
            let all = args["include_inherited"] != false;
            list(&e["members"])
                .iter()
                .filter(|m| m["kind"] == "property" && (all || m["from"] == e["name"]))
                .cloned()
                .collect()
        }),
        "roblox_get_hierarchy" => entry(&class, &args["class_name"])
            .and_then(|_| call("map", json!({"name": args["class_name"]}))),
        "roblox_get_enum" => entry(&json!("enum"), &args["name"]),
        "roblox_get_entry" => entry(&args["kind"], &args["name"]),
        "get_release_notes" => call("release", json!({"release": args["release"]})),
        "get_coverage" => call("status", json!({})),
        _ => return None,
    })
}

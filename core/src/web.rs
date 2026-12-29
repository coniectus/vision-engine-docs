//! The web API of Roblox, read from its public `openapi.json`. This app only describes these addresses.
//! It never sends anything to them and never asks for a key or a login.
use crate::{api::ApiError, Store};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub(crate) const FILE: &str = "reference/cloud/openapi.json";

/// Who can use an address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Who {
    /// A script of a game, with a key from its secrets.
    Game,
    /// A program outside of games, with a key or the official login for apps.
    Key,
    /// Anybody. The file says that it works without a key and without a login.
    Open,
    /// Only somebody who is logged in on the website.
    Login,
    /// The file does not name anything that is needed.
    Unsaid,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Field {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub required: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub summary: String,
    /// The only values it takes, when there are few enough to name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Action {
    pub method: String,
    /// Without `https://`.
    pub address: String,
    pub title: String,
    #[serde(default)]
    pub about: String,
    pub group: String,
    pub who: Who,
    /// `stable`, `beta`, `experimental` or empty.
    #[serde(default)]
    pub stage: String,
    #[serde(default)]
    pub deprecated: bool,
    /// What to use now, in the words of the file.
    #[serde(default)]
    pub instead: String,
    /// An address that does the same in a newer way.
    #[serde(default)]
    pub newer: Option<String>,
    /// The member of the engine that does the same.
    #[serde(default)]
    pub engine: Option<String>,
    #[serde(default)]
    pub limit: Option<String>,
    /// What a key has to be allowed to do.
    #[serde(default)]
    pub scopes: Vec<String>,
    #[serde(default)]
    pub path: Vec<Field>,
    #[serde(default)]
    pub query: Vec<Field>,
    #[serde(default)]
    pub body: Vec<Field>,
}
impl Action {
    pub fn id(&self) -> String {
        format!("{} {}", self.method, self.address)
    }
}

const METHODS: [&str; 5] = ["get", "post", "put", "patch", "delete"];
const CHOICES: usize = 12;
/// References of the file can go in circles.
const DEEP: usize = 6;

fn text(v: &Value) -> String {
    let text = crate::explain::plain(v.as_str().unwrap_or_default());
    text.replace('\u{2014}', ",")
}
fn first(v: &Value) -> String {
    let text = text(v);
    let end = text
        .char_indices()
        .find(|(i, c)| {
            matches!(c, '.' | '!' | '?') && text[i + 1..].chars().next().is_none_or(|c| c == ' ')
        })
        .map_or(text.len(), |(i, _)| i + 1);
    text[..end].into()
}

/// The file lets many old addresses go without a login that then answer about whoever is logged in.
const OWN: [&str; 6] = [
    "authenticated",
    "current user",
    "logged in",
    "user ownership",
    "has been logged",
    "the user has",
];
/// Old reads that are sent with a body.
const READS: [&str; 4] = ["Get ", "Gets ", "Search ", "Returns "];
fn open(method: &str, title: &str, about: &str) -> bool {
    let said = format!("{title} {about}").to_lowercase();
    let reads = method == "get" || method == "post" && READS.iter().any(|r| title.starts_with(r));
    reads && !OWN.iter().any(|w| said.contains(w))
}
/// The file does not mark these as needed, but the oldest addresses for data stores answer nothing without them.
fn needed(path: &str, name: &str) -> bool {
    path.contains("/standard-datastores/datastore/")
        && matches!(
            name,
            "datastoreName" | "entryKey" | "versionId" | "incrementBy"
        )
}

struct Reader<'a> {
    schemas: &'a Value,
}
impl<'a> Reader<'a> {
    /// The schema itself, wherever the file keeps it.
    fn schema(&self, v: &'a Value) -> &'a Value {
        let mut v = v;
        for _ in 0..DEEP {
            let next = v["$ref"]
                .as_str()
                .or_else(|| v["allOf"][0]["$ref"].as_str())
                .and_then(|r| r.rsplit('/').next());
            match next {
                Some(name) if self.schemas[name].is_object() => v = &self.schemas[name],
                _ => break,
            }
        }
        v
    }
    fn field(&self, name: &str, given: &'a Value, required: bool) -> Field {
        let schema = self.schema(given);
        let about = [&given["description"], &schema["description"]];
        let choices = schema["enum"].as_array().map_or(&[][..], Vec::as_slice);
        let choice = |v: &Value| v.as_str().map_or_else(|| v.to_string(), Into::into);
        Field {
            name: name.into(),
            kind: schema["type"].as_str().unwrap_or("object").into(),
            required,
            summary: about
                .into_iter()
                .map(first)
                .find(|s| !s.is_empty())
                .unwrap_or_default(),
            choices: if choices.len() <= CHOICES {
                choices.iter().map(choice).collect()
            } else {
                Vec::new()
            },
        }
    }
    /// What a person fills in. What only the answer has is left out.
    fn body(&self, v: &'a Value, deep: usize, out: &mut BTreeMap<String, Field>) {
        if deep > DEEP {
            return;
        }
        let own = v["$ref"].as_str().and_then(|r| r.rsplit('/').next());
        let v = own.map_or(v, |name| &self.schemas[name]);
        for part in v["allOf"].as_array().into_iter().flatten() {
            self.body(part, deep + 1, out)
        }
        let needed = |name: &str| {
            let list = v["required"].as_array();
            list.is_some_and(|all| all.iter().any(|n| n == name))
        };
        for (name, given) in v["properties"].as_object().into_iter().flatten() {
            if given["readOnly"] != true && self.schema(given)["readOnly"] != true {
                out.insert(name.clone(), self.field(name, given, needed(name)));
            }
        }
    }
}

/// Everything the file describes. Another form of the file is an error, never half a list.
pub fn read(file: &str) -> anyhow::Result<Vec<Action>> {
    let file: Value = serde_json::from_str(file)?;
    let reader = Reader {
        schemas: &file["components"]["schemas"],
    };
    let paths = file["paths"]
        .as_object()
        .ok_or_else(|| anyhow::anyhow!("no paths"))?;
    let mut out = Vec::new();
    for (path, item) in paths {
        for method in METHODS {
            let o = &item[method];
            if !o.is_object() {
                continue;
            }
            let server = [o, item, &file]
                .into_iter()
                .find_map(|at| at["servers"][0]["url"].as_str())
                .ok_or_else(|| anyhow::anyhow!("no server for {path}"))?;
            let ways: Vec<_> = o["security"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_object)
                .collect();
            let needs: Vec<&String> = ways.iter().flat_map(|o| o.keys()).collect();
            let title = [&o["summary"], &o["description"]]
                .into_iter()
                .map(first)
                .find(|t| !t.is_empty())
                .unwrap_or_else(|| path.clone());
            let title = title.trim_end_matches('.').to_owned();
            let about = text(&o["description"]);
            let who = if o["x-roblox-engine-usability"]["apiKeyWithHttpService"] == true {
                Who::Game
            } else if ways.iter().any(|w| w.is_empty()) && open(method, &title, &about) {
                Who::Open
            } else if needs
                .iter()
                .any(|n| matches!(n.as_str(), "roblox-api-key" | "roblox-oauth2"))
            {
                Who::Key
            } else if needs.is_empty() {
                Who::Unsaid
            } else {
                Who::Login
            };
            let list = |place: &str| -> Vec<Field> {
                let of_all = item["parameters"].as_array().into_iter().flatten();
                of_all
                    .chain(o["parameters"].as_array().into_iter().flatten())
                    .filter(|p| p["in"] == place)
                    .filter_map(|p| {
                        let name = p["name"].as_str()?;
                        let must = p["required"] == true || needed(path, name);
                        let mut f = reader.field(name, &p["schema"], must);
                        let own = first(&p["description"]);
                        if !own.is_empty() {
                            f.summary = own
                        }
                        Some(f)
                    })
                    .collect()
            };
            // Two servers with the same path are told apart by a mark that is no part of the address.
            let address = path.split('#').next().unwrap_or(path);
            let mut body = BTreeMap::new();
            if let Some(kinds) = o["requestBody"]["content"].as_object() {
                let kind = kinds
                    .get("application/json")
                    .or_else(|| kinds.values().next());
                if let Some(kind) = kind {
                    reader.body(&kind["schema"], 0, &mut body)
                }
            }
            let mut body: Vec<_> = body.into_values().collect();
            body.sort_by_key(|f| !f.required);
            let limit = &o["x-roblox-rate-limits"]["perApiKeyOwner"];
            out.push(Action {
                method: method.to_uppercase(),
                address: format!("{}{address}", server.trim_start_matches("https://")),
                about: if about.trim_end_matches('.') == title {
                    String::new()
                } else {
                    about
                },
                title,
                group: o["x-roblox-primary-feature"]
                    .as_str()
                    .or_else(|| o["tags"][0].as_str())
                    .unwrap_or("Other")
                    .into(),
                who,
                stage: o["x-roblox-stability"]
                    .as_str()
                    .unwrap_or_default()
                    .to_lowercase(),
                deprecated: o["deprecated"] == true,
                instead: text(&o["x-roblox-deprecated"]["description"]),
                newer: o["x-roblox-recommended-alternatives"][0]["url"]
                    .as_str()
                    // One language of a thing does not replace the thing.
                    .filter(|u| !u.contains("{languageCode}") || path.contains("{languageCode}"))
                    .map(|u| u.trim_start_matches("https://").into()),
                engine: o["x-roblox-lua-equivalent"].as_str().map(Into::into),
                limit: limit["maxInPeriod"]
                    .as_u64()
                    .zip(limit["period"].as_str())
                    .map(|(n, period)| format!("{n} per {}", period.to_lowercase())),
                scopes: o["x-roblox-scopes"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|s| s["name"].as_str().map(Into::into))
                    .collect(),
                path: list("path"),
                query: list("query"),
                body,
            })
        }
    }
    out.sort_by_key(Action::id);
    out.dedup_by_key(|a| a.id());
    anyhow::ensure!(!out.is_empty(), "no addresses");
    Ok(out)
}

pub(crate) fn load(s: &Store) -> anyhow::Result<Vec<Action>> {
    let mut rows = s.conn.prepare("SELECT data FROM web_actions ORDER BY id")?;
    let rows = rows.query_map([], |r| r.get::<_, String>(0))?;
    rows.map(|r| Ok(serde_json::from_str(&r?)?)).collect()
}
pub(crate) fn save(tx: &rusqlite::Connection, all: &[Action]) -> anyhow::Result<()> {
    tx.execute_batch("DELETE FROM web_actions")?;
    let mut row = tx.prepare("INSERT INTO web_actions VALUES(?,?)")?;
    for a in all {
        row.execute(rusqlite::params![a.id(), serde_json::to_string(a)?])?;
    }
    Ok(())
}

/// The whole list with what a row shows.
pub(crate) fn list(s: &Store) -> Result<Value, ApiError> {
    let items: Vec<_> = load(s)?
        .iter()
        .map(|a| json!({"id":a.id(),"method":a.method,"address":a.address,"title":a.title,"group":a.group,"who":a.who,"deprecated":a.deprecated}))
        .collect();
    Ok(json!({ "items": items }))
}
pub(crate) fn entry(s: &Store, id: &str) -> Result<Value, ApiError> {
    use rusqlite::OptionalExtension;
    let row: Option<String> = s
        .conn
        .query_row("SELECT data FROM web_actions WHERE id=?", [id], |r| {
            r.get(0)
        })
        .optional()?;
    Ok(row
        .and_then(|r| serde_json::from_str(&r).ok())
        .unwrap_or(Value::Null))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_says_who_can_use_it_and_what_to_send() {
        let file = json!({
            "servers": [{"url": "https://apis.example"}],
            "components": {"schemas": {
                "Base": {"required": ["text"], "properties": {"text": {"type": "string", "description": "What to say. More."}, "id": {"type": "string", "readOnly": true}}},
                "Send": {"allOf": [{"$ref": "#/components/schemas/Base"}], "properties": {"color": {"$ref": "#/components/schemas/Color"}, "again": {"$ref": "#/components/schemas/Send"}}},
                "Color": {"type": "string", "enum": ["Red", "Blue"], "description": "A color."},
                "Round": {"allOf": [{"$ref": "#/components/schemas/Round"}]}
            }},
            "paths": {
                "/v1/rooms/{room}": {
                    "parameters": [{"name": "room", "in": "path", "required": true, "schema": {"type": "integer"}}],
                    "post": {
                        "summary": "Send a message", "description": "Sends a [message](/a.md) to a `room`.",
                        "security": [{"roblox-api-key": []}], "x-roblox-engine-usability": {"apiKeyWithHttpService": true},
                        "x-roblox-primary-feature": "Rooms", "x-roblox-stability": "BETA",
                        "x-roblox-rate-limits": {"perApiKeyOwner": {"period": "MINUTE", "maxInPeriod": 50}},
                        "requestBody": {"content": {"application/json": {"schema": {"$ref": "#/components/schemas/Send"}}}}
                    },
                    "get": {"summary": "Read", "security": [{"cookie": []}], "deprecated": true, "servers": [{"url": "https://old.example"}],
                        "requestBody": {"content": {"application/json": {"schema": {"$ref": "#/components/schemas/Round"}}}}}
                }
            }
        });
        let all = read(&file.to_string()).unwrap();
        let ids: Vec<_> = all.iter().map(Action::id).collect();
        assert_eq!(
            ids,
            [
                "GET old.example/v1/rooms/{room}",
                "POST apis.example/v1/rooms/{room}"
            ]
        );
        assert_eq!((all[0].who, all[0].deprecated), (Who::Login, true));
        let send = &all[1];
        assert_eq!(
            (
                send.who,
                send.stage.as_str(),
                send.limit.as_deref(),
                send.about.as_str()
            ),
            (
                Who::Game,
                "beta",
                Some("50 per minute"),
                "Sends a message to a room."
            )
        );
        assert_eq!(send.path[0].kind, "integer");
        let body: Vec<_> = send
            .body
            .iter()
            .map(|f| (f.name.as_str(), f.required))
            .collect();
        // The one that is needed comes first, and what only the answer has is not there.
        assert_eq!(body, [("text", true), ("again", false), ("color", false)]);
        assert_eq!(send.body[0].summary, "What to say.");
        assert_eq!(send.body[2].choices, ["Red", "Blue"]);
    }
    #[test]
    fn what_works_without_a_login_is_told_apart_from_what_needs_one() {
        let ways = json!([{}, {"cookie": []}]);
        let of = |method: &str, path: &str, says: &str| {
            let o = json!({"summary": says, "security": ways, "parameters": [
                {"name": "entryKey", "in": "query", "schema": {"type": "string"}}, {"name": "scope", "in": "query", "schema": {"type": "string"}}
            ], "x-roblox-recommended-alternatives": [{"url": "https://b.example/{languageCode}"}]});
            let file =
                json!({"servers": [{"url": "https://a.example"}], "paths": {path: {method: o}}});
            read(&file.to_string()).unwrap().remove(0)
        };
        for (method, says, who) in [
            ("get", "Gets the picture of a user", Who::Open),
            ("post", "Get users by usernames.", Who::Open),
            ("post", "Overwrites a badge icon", Who::Login),
            ("delete", "Gets rid of it", Who::Login),
            (
                "get",
                "Gets the money of the authenticated user",
                Who::Login,
            ),
        ] {
            assert_eq!(of(method, "/a", says).who, who, "{method} {says}");
        }
        let a = of("get", "/v1/icon#a.example", "Gets it");
        assert_eq!((a.address.as_str(), a.newer), ("a.example/v1/icon", None));
        assert!(!a.query[0].required);
        let store = of("get", "/standard-datastores/datastore/entries", "Gets it");
        assert_eq!([0, 1].map(|i| store.query[i].required), [true, false]);
    }
    #[test]
    fn a_file_in_another_form_is_refused() {
        for file in [
            "",
            "[]",
            "{}",
            r#"{"paths":{}}"#,
            r#"{"paths":{"/a":{"get":{}}}}"#,
        ] {
            assert!(read(file).is_err(), "{file}");
        }
    }
    #[test]
    #[ignore = "needs VW_WEB_FILE, a downloaded openapi.json"]
    fn the_real_file_is_read_completely() {
        let file = std::fs::read_to_string(std::env::var("VW_WEB_FILE").unwrap()).unwrap();
        let start = std::time::Instant::now();
        let all = read(&file).unwrap();
        let count = |w| all.iter().filter(|a| a.who == w).count();
        println!(
            "{} in {:?}, game {}, key {}, open {}, login {}, unsaid {}, {} KB",
            all.len(),
            start.elapsed(),
            count(Who::Game),
            count(Who::Key),
            count(Who::Open),
            count(Who::Login),
            count(Who::Unsaid),
            serde_json::to_string(&all).unwrap().len() / 1024
        );
        if let Ok(to) = std::env::var("VW_WEB_OUT") {
            let rows: Vec<_> = all.iter().map(|a| (a.id(), a)).collect();
            std::fs::write(to, serde_json::to_string(&rows).unwrap()).unwrap()
        }
        assert!(all.len() > 1000 && all.iter().all(|a| !a.title.is_empty()));
    }
}

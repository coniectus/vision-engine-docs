//! A small app for somebody's own game, made of picked blocks. It runs on their computer and holds the key itself.
//! This app only writes the files. Every address and permission comes from the web API that Roblox describes.
use super::{error, example, Bundle};
use crate::{
    api::ApiError,
    web::{Action, Who},
    Store,
};
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;

const BLOCKS: &str = include_str!("starter/blocks.json");
const APP: &str = include_str!("starter/app.mjs");
const PAGE: &str = include_str!("starter/page.html");
const HOST: &str = "apis.roblox.com";

struct Block<'a> {
    id: &'a str,
    block: &'a Value,
    action: &'a Action,
    scopes: Vec<&'a str>,
}
/// The blocks whose address still takes a key and is not on its way out.
fn usable<'a>(all: &'a Map<String, Value>, web: &'a [Action]) -> Vec<Block<'a>> {
    let one = |(id, block): (&'a String, &'a Value)| {
        let address = format!("{HOST}{}", block["path"].as_str()?);
        let action = web.iter().find(|a| {
            a.address == address
                && block["method"] == a.method.as_str()
                && matches!(a.who, Who::Game | Who::Key)
                && !a.deprecated
        })?;
        let known: Vec<_> = action.scopes.iter().map(String::as_str).collect();
        let scopes = match block["scopes"].as_array() {
            Some(few) => few.iter().filter_map(Value::as_str).collect(),
            None => known.clone(),
        };
        let fits = scopes.iter().all(|s| known.contains(s));
        fits.then_some(Block {
            id,
            block,
            action,
            scopes,
        })
    };
    let mut found: Vec<_> = all.iter().filter_map(one).collect();
    // First what only looks, then what changes something.
    found.sort_by_key(|b| (b.action.method != "GET", b.id != "game", b.id != "message"));
    found
}
fn blocks() -> Map<String, Value> {
    serde_json::from_str(BLOCKS).unwrap_or_default()
}
/// `5000 per minute` as the app counts it.
fn limit(text: &str) -> Option<Value> {
    let (most, period) = text.split_once(" per ")?;
    let every = match period {
        "second" => 1000,
        "minute" => 60_000,
        _ => return None,
    };
    let most: u64 = most.replace(',', "").parse().ok()?;
    Some(json!({"most": most, "every": every}))
}

pub(super) fn list(store: &Store) -> Result<Vec<Value>, ApiError> {
    let (all, web) = (blocks(), crate::web::load(store)?);
    let blocks = usable(&all, &web).into_iter().map(|b| {
        json!({"id": b.id, "title": b.block["title"], "about": b.block["about"], "scopes": b.scopes})
    });
    Ok(blocks.collect())
}

pub(super) fn make(store: &Store, picked: &Value) -> Result<Bundle, ApiError> {
    let (all, web) = (blocks(), crate::web::load(store)?);
    let usable = usable(&all, &web);
    let picked: Vec<_> = picked
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    if picked.is_empty() {
        return Err(error("Choose at least one block."));
    }
    let mut chosen = Vec::new();
    let mut permissions: BTreeSet<&str> = BTreeSet::new();
    for id in &picked {
        let Some(b) = usable.iter().find(|b| b.id == *id) else {
            return Err(error(format!("The block {id} is not available.")));
        };
        permissions.extend(&b.scopes);
        let mut block = json!({"id": id});
        for (k, v) in b.block.as_object().into_iter().flatten() {
            block[k] = v.clone()
        }
        if let Some(limit) = b.action.limit.as_deref().and_then(limit) {
            block["limit"] = limit
        }
        chosen.push(block)
    }
    let mut list: String = permissions
        .iter()
        .map(|p| format!("   - `{p}`\n"))
        .collect();
    if list.is_empty() {
        list = "   - none\n".into()
    }
    let readme = format!(
        "# Game desk\n\nA small app for your own game. It runs on your computer and talks only to Roblox.\n\n\
         1. Install Node 22 or newer.\n\
         2. Make a key on https://create.roblox.com/dashboard/credentials for one game only, with these permissions:\n{list}\
         3. Copy `.env.example` to `.env` and fill in the key and the universe id of the game. Find it on https://create.roblox.com/dashboard/creations: open the menu of the game and choose Copy Universe ID. The number in the address of the game page is the place id, which does not work here.\n\
         4. Run `node app.mjs` and open the address it prints.\n\n\
         Never share `.env`. If the key gets out, delete it on the same page and make a new one.\n\
         The app never asks for your login cookie. Nothing should.\n"
    );
    let text = serde_json::to_string_pretty(&chosen).map_err(|e| error(e.to_string()))?;
    let file = |name: &str, text: &str| (name.to_owned(), text.as_bytes().to_vec());
    Ok(Bundle {
        files: vec![
            file("app.mjs", APP),
            file("page.html", PAGE),
            file("blocks.json", &(text + "\n")),
            file(".env.example", "ROBLOX_KEY=\nUNIVERSE_ID=\n"),
            file(".gitignore", ".env\n"),
            file("README.md", &readme),
        ],
        count: chosen.len(),
        version: "unknown".into(),
        example: example(
            "shell",
            "node app.mjs",
            "Starts the app and prints its address.",
        ),
    })
}
pub(super) fn steps(folder: &str) -> Value {
    json!([
        {"title":"Locate the files","text":format!("The files are in {folder}.")},
        {"title":"Make a key","text":"README.md names the permissions it needs. Make it for one game only and put it in a file called .env, as .env.example shows. README.md also says where to find the universe id. Never share that file."},
        {"title":"Start it","text":"Install Node 22 or newer, open a terminal in the folder and run this:","code":"node app.mjs"}
    ])
}

#[cfg(test)]
#[test]
fn a_block_without_a_fitting_address_is_left_out() {
    let all = blocks();
    let message = &all["message"];
    let action = |change: fn(&mut Action)| {
        let mut a: Action = serde_json::from_value(json!({
            "method": "POST", "address": format!("{HOST}{}", message["path"].as_str().unwrap()), "title": "a", "group": "a", "who": "game",
            "scopes": ["universe-messaging-service:publish"], "path": [], "query": [], "body": []
        }))
        .unwrap();
        change(&mut a);
        [a]
    };
    assert_eq!(usable(&all, &action(|_| ())).len(), 1);
    let bad: [fn(&mut Action); 4] = [
        |a| a.deprecated = true,
        |a| a.who = Who::Login,
        |a| a.method = "GET".into(),
        |a| a.address += "x",
    ];
    for change in bad {
        assert!(usable(&all, &action(change)).is_empty())
    }
    assert_eq!(
        limit("5,000 per minute"),
        Some(json!({"most":5000,"every":60000}))
    );
    assert_eq!(limit("a lot"), None);
}

//! Command line shell around the one dispatch of the core library.
mod mcp;
mod serve;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use serde_json::{json, Value};
use std::{path::PathBuf, process::ExitCode};
use vw_docs_core::{
    api::{db_path, Api, ApiError},
    Store,
};

#[derive(Parser)]
#[command(name = "vw-docs", version, about = "Vision Engine Docs")]
struct Cli {
    /// Library file. Without it the usual data folder is used.
    #[arg(long, global = true, env = "VW_DOCS_DB")]
    db: Option<PathBuf>,
    /// Allow writing to the library in the source folder.
    #[arg(long, global = true)]
    allow_original: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Bring everything to the newest documentation.
    Update {
        /// Only these parts: api, docs, releases.
        parts: Vec<String>,
        /// Only look, change nothing.
        #[arg(long)]
        check: bool,
    },
    /// Find classes, members, enums and guides.
    Search {
        #[arg(required = true)]
        words: Vec<String>,
        #[arg(long, default_value_t = 15)]
        limit: usize,
        /// Include deprecated and internal entries.
        #[arg(long)]
        hidden: bool,
    },
    /// Show one entry, for example `Part` or `Enum.Material`.
    Show { name: String },
    /// Export the library or some entries.
    Export {
        /// luau-types, json, typescript, markdown or vdp.
        format: String,
        folder: PathBuf,
        /// Class names to export with what they need. Without them everything is exported.
        names: Vec<String>,
    },
    /// Answer tools over the Model Context Protocol on standard input and output.
    Mcp,
    #[cfg(feature = "package")]
    /// Build the data package and its check vectors in a folder.
    Pack {
        #[arg(long)]
        out: PathBuf,
        /// Mark the package as reproduced after every check vector passed.
        #[arg(long)]
        verify_reproduced: bool,
    },
    /// Make one library call with JSON arguments. Progress goes to standard error.
    Call {
        name: String,
        #[arg(default_value = "{}")]
        args: String,
    },
    /// Read every text of the library and count what is left of page source.
    CheckTexts,
    /// Answer one JSON request per line, several at the same time.
    ServeStdio,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            match e.downcast_ref::<ApiError>() {
                Some(err) => {
                    eprintln!("{}", err.message);
                    if let Some(hint) = &err.hint {
                        eprintln!("{hint}")
                    }
                }
                None => eprintln!("{e:#}"),
            }
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> Result<bool> {
    vw_docs_core::store::protect_original();
    if cli.allow_original {
        vw_docs_core::store::allow_original()
    }
    let path = cli.db.unwrap_or_else(db_path);
    if let Command::ServeStdio = cli.command {
        return serve::run(path).map(|_| true);
    }
    // These only read, so they also work on a library that must not be written.
    #[cfg(feature = "package")]
    if let Command::Pack {
        out,
        verify_reproduced,
    } = &cli.command
    {
        let store = Store::open_read_only(&path)?;
        let packed = vw_docs_core::package::pack(&store, *verify_reproduced)?;
        for name in &packed.mismatches {
            eprintln!("The package runtime answers differently: {name}")
        }
        let file = packed.write(out)?;
        println!("{} ({})", file.display(), packed.mark);
        return Ok(packed.mismatches.is_empty());
    }
    if let Command::CheckTexts = cli.command {
        let found = vw_docs_core::text::check(&Store::open_read_only(&path)?)
            .context("This library has an older layout. Open a copy of it once and check that.")?;
        println!("{}", serde_json::to_string_pretty(&found)?);
        return Ok(found["after"].as_object().is_some_and(|a| a.is_empty()));
    }
    let api = Api::open(&path)?;
    let quiet = |_: Value| {};
    match cli.command {
        Command::ServeStdio => unreachable!("answered above"),
        Command::Update { parts, check } => {
            let args = if parts.is_empty() {
                json!({})
            } else {
                json!({ "parts": parts })
            };
            let name = if check { "update.check" } else { "update.run" };
            let report = api.call(name, args, |p| {
                let count = match (p["done"].as_u64(), p["total"].as_u64()) {
                    (Some(done), Some(total)) => format!(" ({done} of {total})"),
                    _ => String::new(),
                };
                eprintln!("{:9}{}{count}", text(&p["part"]), text(&p["text"]));
            })?;
            for part in list(&report["parts"]) {
                let detail = part["message"].as_str().unwrap_or_default();
                if check {
                    println!("{:9}{} {detail}", text(&part["id"]), text(&part["state"]))
                } else {
                    println!(
                        "{:9}{}: {} new, {} changed, {} removed {detail}",
                        text(&part["id"]),
                        text(&part["state"]),
                        part["added"],
                        part["changed"],
                        part["removed"]
                    )
                }
            }
            Ok(check || report["ok"] == true)
        }
        Command::Search {
            words,
            limit,
            hidden,
        } => {
            let found = api.call(
                "search",
                json!({"q": words.join(" "), "limit": limit, "hidden": hidden}),
                quiet,
            )?;
            for hit in list(&found["hits"]) {
                let owner = hit["owner"].as_str().map(|o| format!("{o}."));
                println!(
                    "{:9}{}{}  {}",
                    text(&hit["kind"]),
                    owner.unwrap_or_default(),
                    text(&hit["name"]),
                    text(&hit["summary"])
                )
            }
            println!("{} found", found["total"]);
            Ok(found["total"] != 0)
        }
        Command::Show { name } => show(&api, &name),
        Command::Export {
            format,
            folder,
            names,
        } => {
            let scope = if names.is_empty() {
                json!({"all": true})
            } else {
                let roots = names
                    .iter()
                    .map(|n| json!({"kind": kind_of(&api, n), "name": n}))
                    .collect::<Vec<_>>();
                json!({"roots": roots, "withRelated": true})
            };
            let done = api.call(
                "export.write",
                json!({"format": format, "scope": scope, "folder": folder}),
                quiet,
            )?;
            for file in list(&done["files"]) {
                println!(
                    "{:8}{} ({} bytes)",
                    text(&file["state"]),
                    text(&file["path"]),
                    file["bytes"]
                )
            }
            Ok(true)
        }
        Command::Mcp => mcp::run(&api).map(|_| true),
        #[cfg(feature = "package")]
        Command::Pack { .. } => unreachable!(),
        Command::CheckTexts => unreachable!(),
        Command::Call { name, args } => {
            let args = serde_json::from_str(&args).context("The arguments are not valid JSON.")?;
            let value = api.call(&name, args, |p| eprintln!("{p}"))?;
            println!("{value}");
            Ok(true)
        }
    }
}

fn text(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}
fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}
fn row(v: &Value) -> String {
    vw_docs_core::text::line(text(v))
}

const KINDS: [&str; 5] = ["class", "datatype", "library", "global", "enum"];
fn find(api: &Api, name: &str) -> Result<Option<Value>> {
    let name = name
        .strip_prefix("Enum.")
        .map_or(("", name), |n| ("enum", n));
    for kind in KINDS.iter().chain(&["guide"]) {
        if name.0.is_empty() || name.0 == *kind {
            let entry = api.call("entry", json!({"kind": kind, "name": name.1}), |_| {})?;
            if !entry.is_null() {
                return Ok(Some(entry));
            }
        }
    }
    Ok(None)
}
fn kind_of(api: &Api, name: &str) -> String {
    let entry = find(api, name).ok().flatten().unwrap_or_default();
    entry["kind"].as_str().unwrap_or("class").to_owned()
}

fn show(api: &Api, name: &str) -> Result<bool> {
    let Some(entry) = find(api, name)? else {
        println!("Nothing is named {name}. Try: vw-docs search {name}");
        return Ok(false);
    };
    println!("{} ({})", text(&entry["name"]), text(&entry["kind"]));
    println!("{}", row(&entry["summary"]));
    let chain: Vec<_> = list(&entry["chain"]).iter().map(text).collect();
    if chain.len() > 1 {
        println!("{}", chain.join(" > "))
    }
    if let Some(note) = entry["deprecated"].as_str() {
        println!("Deprecated: {note}")
    }
    let mut from = "";
    for m in list(&entry["members"]) {
        if text(&m["from"]) != from {
            from = text(&m["from"]);
            println!("\n{from}")
        }
        println!(
            "  {:12}{} {}  {}",
            text(&m["kind"]),
            text(&m["name"]),
            text(&m["signature"]),
            row(&m["summary"])
        )
    }
    for item in list(&entry["items"]) {
        println!(
            "  {} = {}  {}",
            text(&item["name"]),
            item["value"],
            row(&item["summary"])
        )
    }
    if entry["kind"] == "guide" {
        println!("\n{}", text(&entry["body"]))
    }
    println!("\n{}", text(&entry["url"]));
    Ok(true)
}

//! One JSON request per line in, answers and progress per line out. Every request has its own thread,
//! so a search or a stop is answered while an update runs.
use anyhow::Result;
use serde_json::{json, Value};
use std::{
    io::{BufRead, Write},
    path::PathBuf,
    sync::{Arc, Mutex},
    thread,
};
use vw_docs_core::api::{Api, ApiError};

fn send(value: Value) {
    let mut out = std::io::stdout().lock();
    // A closed pipe means the caller left. The input ends then as well.
    let _ = writeln!(out, "{value}").and_then(|_| out.flush());
}

pub fn run(path: PathBuf) -> Result<()> {
    let slot: Arc<Mutex<Option<Arc<Api>>>> = Arc::default();
    let mut running: Vec<thread::JoinHandle<()>> = Vec::new();
    for line in std::io::stdin().lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let Ok(request) = serde_json::from_str::<Value>(&line) else {
            send(
                json!({"id": null, "error": {"code": "invalid", "message": "The line is not valid JSON."}}),
            );
            continue;
        };
        running.retain(|t| !t.is_finished());
        let (slot, path) = (slot.clone(), path.clone());
        running.push(thread::spawn(move || {
            let id = request["id"].clone();
            let answer = || -> Result<Value, ApiError> {
                let api = {
                    let mut slot = slot.lock().unwrap_or_else(|e| e.into_inner());
                    match slot.as_ref() {
                        Some(api) => api.clone(),
                        None => slot.insert(Arc::new(Api::open(&path)?)).clone(),
                    }
                };
                let args = match &request["args"] {
                    Value::Null => json!({}),
                    args => args.clone(),
                };
                let name = request["name"].as_str().unwrap_or_default();
                api.call(name, args, |p| send(json!({"id": id, "progress": p})))
            };
            send(match answer() {
                Ok(result) => json!({"id": id, "result": result}),
                Err(error) => json!({"id": id, "error": error}),
            })
        }));
    }
    // The caller is gone: stop a running update, then let every answer finish.
    if let Some(api) = slot.lock().unwrap_or_else(|e| e.into_inner()).clone() {
        let _ = api.call("update.cancel", json!({}), |_| {});
    }
    for thread in running {
        let _ = thread.join();
    }
    Ok(())
}

//! The newest turns in a soul's ravel graph, via one Syrinx query, cached per
//! store for a few seconds. Text is cut in the query; its full length is sent too.
//! `kind` is this server's guess at what each turn is (ravel gives a person's
//! words and tool output the same role), not a fact in the graph.

use crate::syrinx::Syrinx;
use reqwest::StatusCode;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;

// Reads raveld's `recent` graph (its newest 500 turns). No subselect: it
// makes the store read every timestamp, ~10x slower on large stores.
const NEWEST: &str = r#"PREFIX ravel: <https://subtexture.org/ontology/ravel/>
PREFIX rdfs: <http://www.w3.org/2000/01/rdf-schema#>
SELECT ?t ?ts ?role ?peer ?sender ?before (SUBSTR(?text, 1, 700) AS ?start) (STRLEN(?text) AS ?len) WHERE {
  GRAPH <ravel/NamedGraph/recent> { ?l rdfs:member ?t }
  ?t ravel:timestamp ?ts ; ravel:role ?role .
  OPTIONAL { ?t ravel:text ?text }
  OPTIONAL { ?t ravel:claimedSenderPane ?peer }
  OPTIONAL { ?t ravel:claimedSender ?sender }
  OPTIONAL { ?t ravel:parentTurn ?p . ?p ravel:role ?before }
} ORDER BY DESC(?ts) LIMIT 40"#;

/// How long an answer stands before ravel is asked again.
const REST: Duration = Duration::from_secs(3);

#[derive(Clone, Serialize)]
pub struct Turn {
    /// The end of the turn's address in the graph.
    pub id: String,
    /// When it was said, as ravel holds it.
    pub at: String,
    /// The role ravel stores: "assistant" or "user".
    pub role: String,
    /// This server's reading: "soul", "tool call", "person", "tool output",
    /// "another soul" or "harness note".
    pub kind: &'static str,
    /// For a turn from another soul: the name it claimed (unchecked by ravel).
    pub from: Option<String>,
    /// The first 700 characters.
    pub text: String,
    /// The whole length, in characters.
    pub length: u64,
}

#[derive(Clone, Serialize)]
pub struct Newest {
    /// Oldest first, so a page adds new ones at the bottom.
    pub turns: Vec<Turn>,
    /// How long ravel took to answer, in milliseconds.
    pub took_ms: u64,
}

#[derive(Default)]
pub struct Turns {
    last: Mutex<HashMap<String, (Arc<Newest>, Instant)>>,
}

impl Turns {
    /// `store` is `{squad}/{username}`.
    pub async fn now(&self, syrinx: &Syrinx, store: &str, onward: Option<&str>) -> Result<Arc<Newest>, String> {
        let mut last = self.last.lock().await;
        if let Some((n, when)) = last.get(store) {
            if when.elapsed() < REST {
                return Ok(n.clone());
            }
        }
        let began = Instant::now();
        let (code, body) = syrinx.sparql_for(&format!("/ravel/{store}/sparql"), NEWEST, onward).await?;
        if code != StatusCode::OK {
            let why = body.get("error").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| body.to_string());
            return Err(format!("Syrinx answered {code} when asked for this soul's newest turns in ravel: {why}"));
        }
        let rows = body.pointer("/results/bindings").and_then(Value::as_array).ok_or("Syrinx's answer for the newest turns held no result rows")?;
        let mut turns: Vec<Turn> = rows.iter().filter_map(turn).collect();
        turns.reverse();
        let n = Arc::new(Newest { turns, took_ms: began.elapsed().as_millis() as u64 });
        last.insert(store.to_string(), (n.clone(), Instant::now()));
        Ok(n)
    }
}

fn turn(row: &Value) -> Option<Turn> {
    let field = |k: &str| row.pointer(&format!("/{k}/value")).and_then(Value::as_str);
    let role = field("role")?.to_string();
    let text = field("start").unwrap_or("").to_string();
    let kind = kind(&role, &text, field("peer").is_some(), field("before").is_some());
    Some(Turn {
        id: field("t")?.rsplit('/').next().unwrap_or("").to_string(),
        at: field("ts")?.to_string(),
        role,
        kind,
        from: field("sender").map(str::to_string),
        length: field("len").and_then(|l| l.parse().ok()).unwrap_or(0),
        text,
    })
}

/// What a turn is, read from the signs ravel does store.
fn kind(role: &str, text: &str, from_peer: bool, follows_a_stored_turn: bool) -> &'static str {
    const HARNESS: [&str; 3] = ["This session is being continued", "<system-reminder>", "<task-notification>"];
    if role == "assistant" {
        return if text.is_empty() { "tool call" } else { "soul" };
    }
    if from_peer {
        "another soul"
    } else if HARNESS.iter().any(|h| text.starts_with(h)) {
        "harness note"
    } else if follows_a_stored_turn {
        "tool output"
    } else {
        "person"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn each_turn_is_read_for_what_it_is() {
        assert_eq!(kind("assistant", "hello", false, true), "soul");
        assert_eq!(kind("assistant", "", false, true), "tool call");
        assert_eq!(kind("user", "ok, open", false, false), "person");
        assert_eq!(kind("user", "total 0", false, true), "tool output");
        assert_eq!(kind("user", "[nomia] live now", true, false), "another soul");
        assert_eq!(kind("user", "<system-reminder>x", false, false), "harness note");
    }

    #[test]
    fn a_row_becomes_a_turn_with_its_true_length() {
        let row = json!({"t": {"value": "https://subtexture.org/x/y/ravel/Turn/abc123"}, "ts": {"value": "2026-11-21T20:00:00Z"}, "role": {"value": "user"}, "start": {"value": "hi"}, "len": {"value": "9000"}});
        let t = turn(&row).unwrap();
        assert_eq!((t.id.as_str(), t.kind, t.length), ("abc123", "person", 9000));
    }
}

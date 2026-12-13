//! Phantasm: a soul's existing pictures nearest to its latest conversation turns.
//! Reads the turns from ravel via Syrinx, then calls pand's `POST /pan/search`
//! directly (Syrinx does not pass on that route). Read-only; the last answer is
//! kept per store and pand is asked again only when the words change.

use crate::pand::Pand;
use crate::syrinx::Syrinx;
use reqwest::StatusCode;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::Mutex;

/// How many of the newest spoken turns are read.
const TURNS: usize = 2;
/// How much of each turn is used, in characters.
const PER_TURN: usize = 500;
/// The pand search index: one vector per picture (image, captions and render
/// request); pand embeds the query text with the same model.
pub const INDEX: &str = "qwen3-vl-embedding-2b";
/// How many pictures are asked for.
const PICTURES: usize = 9;
/// Graph pattern pand applies before ranking; `?s` is the picture. Rejected
/// pictures are never shown, per goodlux.
pub const GATE: &str = "FILTER NOT EXISTS { ?s pan:isRejected true }";

// Until ravel marks tool output, a user turn counts as speech only when the
// turn before it is not stored; peer messages and harness notes are dropped.
// Reads the `recent` graph with no subselect, and tests the parent turn with
// OPTIONAL/!BOUND, not FILTER NOT EXISTS: the other forms are ~100x slower on large stores.
const HEARD: &str = "PREFIX ravel: <https://subtexture.org/ontology/ravel/>
PREFIX rdfs: <http://www.w3.org/2000/01/rdf-schema#>
SELECT ?role ?ts ?text WHERE {
  GRAPH <ravel/NamedGraph/recent> { ?l rdfs:member ?t }
  ?t ravel:timestamp ?ts ; ravel:role ?role ; ravel:text ?text .
  OPTIONAL { ?t ravel:parentTurn ?p . ?p ravel:role ?before }
  FILTER(STR(?role) = \"assistant\" || !BOUND(?before))
  FILTER NOT EXISTS { ?t ravel:claimedSenderPane ?peer }
  FILTER(!STRSTARTS(?text, \"This session is being continued\") && !STRSTARTS(?text, \"<system-reminder>\") && !STRSTARTS(?text, \"<task-notification>\"))
} ORDER BY DESC(?ts) LIMIT 2";

#[derive(Clone, Serialize)]
pub struct Said {
    /// "assistant" (the soul) or "user" (the person).
    pub role: String,
    /// When, as ravel holds it.
    pub at: String,
    pub text: String,
}

#[derive(Clone, Serialize)]
pub struct Hit {
    pub id: String,
    pub score: f64,
}

#[derive(Clone, Serialize)]
pub struct Recall {
    /// The turns the pictures were chosen from, oldest first: the order they
    /// are joined for the search and shown in the newest-turns column.
    pub said: Vec<Said>,
    /// The pictures nearest to those words, nearest first.
    pub hits: Vec<Hit>,
    /// When pand was asked, in seconds since 1970.
    pub asked: u64,
    /// The search index used, and how many pictures it holds, when pand
    /// says. The page shows both.
    pub index: &'static str,
    pub among: Option<u64>,
    /// How many turns, and how many characters of each, made the words.
    pub turns: usize,
    pub per_turn: usize,
    /// The exact search text sent to pand, and how long pand took, in ms.
    pub words: String,
    pub took_ms: u64,
    /// How many pictures pand was asked for, and the graph pattern it ran first.
    pub asked_for: usize,
    pub gate: &'static str,
}

/// How long an answer stands before ravel is asked again. The lock is held
/// while asking, so concurrent panels wait rather than ask twice.
const REST: std::time::Duration = std::time::Duration::from_secs(4);

#[derive(Default)]
pub struct Phantasm {
    last: Mutex<HashMap<String, (String, Arc<Recall>, Option<std::time::Instant>)>>,
}

impl Phantasm {
    /// `store` is `{squad}/{username}`. `onward` is the caller's own token;
    /// with none, pand is sent copia's, for the person.
    pub async fn now(&self, syrinx: &Syrinx, pand: &Pand, store: &str, onward: Option<&str>) -> Result<Arc<Recall>, String> {
        let mut last = self.last.lock().await;
        if let Some((_, recall, Some(when))) = last.get(store) {
            if when.elapsed() < REST {
                return Ok(recall.clone());
            }
        }
        let said = heard(syrinx, store, onward).await?;
        let words = said.iter().map(|s| s.text.as_str()).collect::<Vec<_>>().join("\n");
        if let Some((was, recall, when)) = last.get_mut(store) {
            if *was == words {
                *when = Some(std::time::Instant::now());
                return Ok(recall.clone());
            }
        }
        let began = std::time::Instant::now();
        let hits = if words.trim().is_empty() { Vec::new() } else { pand.search(store, INDEX, GATE, &words, PICTURES, onward).await? };
        let took_ms = began.elapsed().as_millis() as u64;
        let asked = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let among = pand.index_count(store, INDEX, onward).await;
        let recall = Arc::new(Recall { said, hits, asked, index: INDEX, among, turns: TURNS, per_turn: PER_TURN, words: words.clone(), took_ms, asked_for: PICTURES, gate: GATE });
        last.insert(store.to_string(), (words, recall.clone(), Some(std::time::Instant::now())));
        Ok(recall)
    }
}

async fn heard(syrinx: &Syrinx, store: &str, onward: Option<&str>) -> Result<Vec<Said>, String> {
    let (code, body) = syrinx.sparql_for(&format!("/ravel/{store}/sparql"), HEARD, onward).await?;
    if code != StatusCode::OK {
        let why = body.get("error").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| body.to_string());
        return Err(format!("Syrinx answered {code} when asked for this soul's newest conversation turns: {why}"));
    }
    let rows = body.pointer("/results/bindings").and_then(Value::as_array).ok_or("Syrinx's answer for the newest conversation turns held no result rows")?;
    // ravel hands them over newest first; they are used oldest first.
    let mut newest: Vec<Said> = rows.iter().take(TURNS).filter_map(said).collect();
    newest.reverse();
    Ok(newest)
}

fn said(row: &Value) -> Option<Said> {
    let field = |k: &str| row.pointer(&format!("/{k}/value")).and_then(Value::as_str);
    let text: String = field("text")?.chars().take(PER_TURN).collect();
    Some(Said { role: field("role")?.to_string(), at: field("ts")?.to_string(), text })
}

/// pand's hit ids come as `<pan/Image/abc>`; the page wants `abc`.
pub fn bare(id: &str) -> &str {
    id.trim_matches(|c| c == '<' || c == '>').rsplit('/').next().unwrap_or(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_hit_id_is_cut_down_to_the_part_the_page_uses() {
        assert_eq!(bare("<pan/Image/abcd2345>"), "abcd2345");
        assert_eq!(bare("abcd2345"), "abcd2345");
    }

    #[test]
    fn a_turn_is_cut_to_length_and_a_row_without_text_is_left_out() {
        let long = "a".repeat(PER_TURN + 50);
        let row = json!({"role": {"value": "user"}, "ts": {"value": "2026-11-21T15:00:00Z"}, "text": {"value": long}});
        assert_eq!(said(&row).unwrap().text.len(), PER_TURN);
        assert!(said(&json!({"role": {"value": "user"}, "ts": {"value": "x"}})).is_none());
    }
}

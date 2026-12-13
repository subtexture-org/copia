//! Word match: past turns in a soul's ravel store containing words from the
//! person's newest message (literal words; ravel has no semantic search).
//! The full-store scan runs once per new message, never on a timer; turns from
//! the last `RECENT_HOURS` are excluded. A "user" match may be a tool or a peer.

use crate::syrinx::Syrinx;
use axum::http::StatusCode;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;

/// How many words are picked from the message, at most.
const WORDS: usize = 5;
/// A word shorter than this is never picked.
const SHORTEST: usize = 4;
/// How many matching turns are asked for.
const MATCHES: usize = 10;
/// Turns newer than this many hours before the message are left out.
const RECENT_HOURS: i64 = 3;
/// How long the newest message stands before ravel is asked for it again.
const REST: Duration = Duration::from_secs(4);

/// The newest thing the person said: a "user" turn with no stored turn before it
/// (a tool's output has one), not from another soul, not a harness note.
const NEWEST_MESSAGE: &str = "PREFIX ravel: <https://subtexture.org/ontology/ravel/>
PREFIX rdfs: <http://www.w3.org/2000/01/rdf-schema#>
SELECT ?ts ?text WHERE {
  GRAPH <ravel/NamedGraph/recent> { ?l rdfs:member ?t }
  ?t ravel:timestamp ?ts ; ravel:role ?role ; ravel:text ?text .
  FILTER(STR(?role) = \"user\")
  OPTIONAL { ?t ravel:parentTurn ?p . ?p ravel:role ?before }
  FILTER(!BOUND(?before))
  FILTER NOT EXISTS { ?t ravel:claimedSenderPane ?peer }
  FILTER(!STRSTARTS(?text, \"This session is being continued\") && !STRSTARTS(?text, \"<system-reminder>\") && !STRSTARTS(?text, \"<task-notification>\") && !STRSTARTS(?text, \"--herdr\"))
} ORDER BY DESC(?ts) LIMIT 1";

/// Words too common to say anything about a message.
const COMMON: &[&str] = &[
    "about", "actually", "after", "again", "also", "always", "another", "anything", "because", "been", "before", "being", "best", "better", "both", "call", "came", "come", "comes", "could", "couldn", "didn", "does", "doesn", "doing", "done", "down", "each", "else", "even", "ever", "every", "feel", "from",
    "getting", "give", "goes", "going", "gonna", "good", "great", "guess", "happen", "happening", "have", "having", "here", "idea", "into", "just", "keep", "kind", "know", "last", "least", "like", "little", "look", "looking", "made", "make", "making", "many", "maybe", "mean", "more", "most", "much", "need",
    "never", "next", "nice", "okay", "once", "only", "other", "over", "please", "pretty", "probably", "really", "right", "said", "same", "seems", "should", "show", "some", "something", "sort", "still", "such", "sure", "take", "tell", "than", "thank", "thanks", "that", "their", "them", "then", "there", "these",
    "they", "thing", "things", "think", "thinking", "this", "those", "though", "through", "time", "today", "tried", "trying", "understand", "until", "very", "want", "wanted", "well", "were", "what", "when", "where", "whether", "which", "while", "will", "with", "without", "work", "working", "works",
    "would", "yeah", "your", "yours", "instead", "could", "doing", "since", "them", "have", "what", "like", "just",
];

#[derive(Clone, Serialize)]
pub struct Match {
    /// The turn's own id in ravel.
    pub id: String,
    pub at: String,
    /// "user" or "assistant", as ravel holds it.
    pub role: String,
    /// Which of the picked words this turn holds.
    pub words: Vec<String>,
    /// About 500 characters of the turn around the first word found.
    pub near: String,
    /// How long the whole turn is, in characters.
    pub length: u64,
}

#[derive(Clone, Serialize)]
pub struct Found {
    /// The person's message the words came from, and when it was said.
    pub message: String,
    pub message_at: String,
    /// The words picked from it and searched for.
    pub words: Vec<String>,
    /// Turns from this moment on were left out.
    pub before: String,
    pub recent_hours: i64,
    pub matches: Vec<Match>,
    /// When ravel was searched, in seconds since 1970, and how long it took.
    pub asked: u64,
    pub took_ms: u64,
    /// The question exactly as it was sent to ravel.
    pub query: String,
}

#[derive(Default)]
pub struct WordMatch {
    last: Mutex<HashMap<String, (Arc<Found>, Instant)>>,
}

impl WordMatch {
    /// `store` is `{squad}/{username}`.
    pub async fn now(&self, syrinx: &Syrinx, store: &str, onward: Option<&str>) -> Result<Option<Arc<Found>>, String> {
        let mut last = self.last.lock().await;
        if let Some((found, when)) = last.get(store) {
            if when.elapsed() < REST {
                return Ok(Some(found.clone()));
            }
        }
        let path = format!("/ravel/{store}/sparql");
        let rows = ask(syrinx, &path, NEWEST_MESSAGE, onward, "for the newest message from the person").await?;
        let field = |r: &Value, k: &str| r.pointer(&format!("/{k}/value")).and_then(Value::as_str).map(str::to_string);
        let Some((message_at, message)) = rows.first().and_then(|r| Some((field(r, "ts")?, field(r, "text")?))) else {
            return Ok(None);
        };
        if let Some((found, when)) = last.get_mut(store) {
            if found.message_at == message_at {
                *when = Instant::now();
                return Ok(Some(found.clone()));
            }
        }
        let words = pick(&message);
        let before = cut(&message_at);
        let query = question(&words, &before);
        let began = Instant::now();
        let matches = if words.is_empty() {
            Vec::new()
        } else {
            let rows = ask(syrinx, &path, &query, onward, "for past turns holding the picked words").await?;
            rows.iter().filter_map(|r| one(r, &words)).collect()
        };
        let took_ms = began.elapsed().as_millis() as u64;
        let asked = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let found = Arc::new(Found { message, message_at, words, before, recent_hours: RECENT_HOURS, matches, asked, took_ms, query });
        last.insert(store.to_string(), (found.clone(), Instant::now()));
        Ok(Some(found))
    }
}

async fn ask(syrinx: &Syrinx, path: &str, query: &str, onward: Option<&str>, what: &str) -> Result<Vec<Value>, String> {
    let (code, body) = syrinx.sparql_for(path, query, onward).await?;
    if code != StatusCode::OK {
        let why = body.get("error").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| body.to_string());
        return Err(format!("Syrinx answered {code} when ravel was asked {what}: {why}"));
    }
    body.pointer("/results/bindings").and_then(Value::as_array).cloned().ok_or_else(|| format!("Syrinx's answer held no result rows when ravel was asked {what}"))
}

/// The words searched for: lowercase alphanumeric, at least `SHORTEST` long,
/// not in `COMMON`, deduplicated. The longest `WORDS` are kept (longer is
/// taken as rarer), in the order said.
pub fn pick(message: &str) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    for w in message.to_lowercase().split(|c: char| !c.is_ascii_alphanumeric()) {
        if w.len() >= SHORTEST && !COMMON.contains(&w) && !seen.iter().any(|s| s == w) {
            seen.push(w.to_string());
        }
    }
    let mut by_length: Vec<usize> = (0..seen.len()).collect();
    by_length.sort_by_key(|&i| std::cmp::Reverse(seen[i].len()));
    by_length.truncate(WORDS);
    by_length.sort();
    by_length.into_iter().map(|i| seen[i].clone()).collect()
}

/// `RECENT_HOURS` before the message, written as ravel writes a time, so
/// the two compare as text. A time that cannot be read is used unchanged.
fn cut(message_at: &str) -> String {
    match chrono::DateTime::parse_from_rfc3339(message_at) {
        Ok(t) => (t.to_utc() - chrono::Duration::hours(RECENT_HOURS)).format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string(),
        Err(_) => message_at.to_string(),
    }
}

/// One flat query, no subselect, with a LIMIT, to keep ravel's cost bounded.
/// Words are only a-z and 0-9, so they are safe inside the quotes.
fn question(words: &[String], before: &str) -> String {
    let n = words.len();
    let binds: String = words.iter().enumerate().map(|(i, w)| format!("  BIND(CONTAINS(?l, \"{w}\") AS ?m{i})\n")).collect();
    let any = (0..n).map(|i| format!("?m{i}")).collect::<Vec<_>>().join(" || ");
    let count = (0..n).map(|i| format!("IF(?m{i}, 1, 0)")).collect::<Vec<_>>().join(" + ");
    let first = words.iter().enumerate().rev().fold(String::new(), |rest, (i, w)| if rest.is_empty() { format!("\"{w}\"") } else { format!("IF(?m{i}, \"{w}\", {rest})") });
    // REGEX first, so only matching turns are lowercased: ~8x faster on large stores.
    let either = words.join("|");
    let vars = (0..n).map(|i| format!("?m{i}")).collect::<Vec<_>>().join(" ");
    format!(
        "PREFIX ravel: <https://subtexture.org/ontology/ravel/>
SELECT ?t ?ts ?role ?n {vars} (STRLEN(?text) AS ?len)
       (SUBSTR(?text, IF(STRLEN(STRBEFORE(?l, ?w)) > 160, STRLEN(STRBEFORE(?l, ?w)) - 160, 1), 520) AS ?near) WHERE {{
  ?t ravel:text ?text ; ravel:timestamp ?ts ; ravel:role ?role .
  FILTER(STR(?ts) < \"{before}\")
  FILTER(REGEX(?text, \"{either}\", \"i\"))
  BIND(LCASE(?text) AS ?l)
{binds}  FILTER({any})
  BIND({count} AS ?n)
  BIND({first} AS ?w)
}} ORDER BY DESC(?n) DESC(?ts) LIMIT {MATCHES}"
    )
}

fn one(row: &Value, words: &[String]) -> Option<Match> {
    let field = |k: &str| row.pointer(&format!("/{k}/value")).and_then(Value::as_str);
    let held = words.iter().enumerate().filter(|(i, _)| field(&format!("m{i}")) == Some("true")).map(|(_, w)| w.clone()).collect();
    Some(Match {
        id: field("t")?.rsplit('/').next()?.to_string(),
        at: field("ts")?.to_string(),
        role: field("role")?.to_string(),
        words: held,
        near: field("near").unwrap_or("").to_string(),
        length: field("len").and_then(|l| l.parse().ok()).unwrap_or(0),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_longest_uncommon_words_are_picked_in_the_order_said() {
        let got = pick("I think we should make an indicator when the new Phantasm search is happening, on the last two messages");
        assert_eq!(got, ["indicator", "phantasm", "search", "messages"]);
    }

    #[test]
    fn a_message_of_common_words_picks_nothing() {
        assert!(pick("ok, that is good, thank you").is_empty());
    }

    #[test]
    fn the_cut_is_hours_before_the_message() {
        assert_eq!(cut("2026-11-22T14:17:03.757Z"), "2026-11-22T11:17:03.757Z");
    }

    #[test]
    fn the_question_names_every_word_and_stays_flat() {
        let q = question(&["boat".into(), "harbour".into()], "2026-11-22T11:17:03.757Z");
        assert!(q.contains("CONTAINS(?l, \"boat\") AS ?m0"));
        assert!(q.contains("FILTER(?m0 || ?m1)"));
        assert!(q.contains("REGEX(?text, \"boat|harbour\", \"i\")"));
        assert!(q.contains("IF(?m0, \"boat\", \"harbour\")"));
        assert_eq!(q.matches("SELECT").count(), 1);
    }
}

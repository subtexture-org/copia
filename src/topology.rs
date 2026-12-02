//! Topology: per-turn findings of ravel's `spectral-spo` extractor for a
//! soul's newest conversation: each measured turn's numbers and label, the
//! entity mentions in its text and the relations between them. Read through
//! Syrinx from raveld's four topology views; offsets are Unicode code points,
//! half open. The built answer is kept per store until ravel measures again.

use crate::syrinx::Syrinx;
use reqwest::StatusCode;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;

#[derive(Serialize, Debug, PartialEq)]
pub struct Topology {
    /// None when ravel has not measured this conversation.
    /// The id of the soul's newest conversation, the one asked about.
    pub conversation: String,
    pub status: Option<Status>,
    /// False while ravel's relations view is not asked for (see `RELATIONS`).
    pub relations_read: bool,
    /// Measured turns only, in conversation order. Tool output and harness
    /// notices are never measured, so these are fewer than the transcript's.
    pub turns: Vec<Turn>,
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Turn {
    pub id: String,
    pub role: String,
    /// "assistant", "human" or "peer".
    pub speaker: String,
    pub author: String,
    /// When it was said, as ravel holds it.
    pub at: String,
    pub text: String,
    /// None if the row came without numbers.
    pub measured: Option<Measured>,
    pub mentions: Vec<Mention>,
    pub relations: Vec<Relation>,
}

/// One turn's label and numbers, named as the extractor names them.
#[derive(Serialize, Debug, PartialEq)]
pub struct Measured {
    /// The label without its `regime/` prefix, e.g. "muse-bridge".
    pub label: String,
    pub delta_s: f64,
    pub f_open: f64,
    pub delta_h: f64,
    pub bridges: u32,
    pub retractions: u32,
    pub max_span: u32,
    pub fiedler: f64,
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Mention {
    pub start: usize,
    pub end: usize,
    /// The extractor's canonical form of what is mentioned.
    pub entity: String,
    /// The mention's type without its `entity/` prefix, e.g. "concept".
    pub kind: String,
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Relation {
    pub subj: String,
    pub pred: String,
    pub obj: String,
    /// "assert", "retract" or "question".
    pub polarity: String,
    /// "bridge", "open", "local" or "retract".
    pub channel: String,
    /// How many turns back the older end was first said.
    pub span: u32,
    /// Where the subject and the object are mentioned in this turn's text.
    pub head: (usize, usize),
    pub tail: (usize, usize),
    /// For a retraction: the earlier relation it withdraws.
    pub withdraws: Option<Withdrawn>,
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Withdrawn {
    pub turn: String,
    pub subj: String,
    pub pred: String,
    pub obj: String,
}

/// What ravel says about its measuring of one conversation.
#[derive(Serialize, Debug, PartialEq, Clone, Default)]
pub struct Status {
    /// The extractor, e.g. "spectral-spo", and its version.
    pub reader: String,
    pub version: String,
    /// The mention finder used: "pattern" or "gliner".
    pub backend: String,
    pub computed_at: String,
    /// The last turn measured. Later turns are not measured yet.
    pub through_event_id: String,
    pub turns: u64,
}

fn rows(body: &Value) -> Option<&Vec<Value>> {
    body.pointer("/results/bindings").and_then(Value::as_array)
}

/// The first row of the status view, if there is one.
pub fn status(body: &Value) -> Option<Status> {
    let row = rows(body)?.first()?;
    let s = |k: &str| row.pointer(&format!("/{k}/value")).and_then(Value::as_str).unwrap_or("").to_string();
    Some(Status { reader: s("reader"), version: s("version"), backend: s("backend"), computed_at: s("computed_at"), through_event_id: s("through_event_id"), turns: s("turns").parse().unwrap_or(0) })
}

/// Off until ravel's relations view is safe on a large conversation: before
/// its fix it can take raveld past its memory limit.
const RELATIONS: bool = false;

/// The named graph of the conversation with the newest turn. raveld's
/// topology views take a conversation id, which is that graph's last segment.
const NEWEST: &str = r#"PREFIX ravel: <https://repolex.ai/ontology/ravel/>
SELECT ?g (MAX(?ts) AS ?last) WHERE { GRAPH ?g { ?t a ravel:Turn ; ravel:timestamp ?ts } } GROUP BY ?g ORDER BY DESC(?last) LIMIT 1"#;

/// How long the newest conversation's id stands before ravel is asked again.
const SAME_CONVERSATION: Duration = Duration::from_secs(30);

#[derive(Default)]
pub struct Topologies {
    newest: Mutex<HashMap<String, (String, Instant)>>,
    last: Mutex<HashMap<String, Arc<Topology>>>,
}

impl Topologies {
    /// `store` is `{squad}/{username}`. Asks ravel for the status every time,
    /// and for the three large views only when `computed_at` has changed.
    pub async fn now(&self, syrinx: &Syrinx, store: &str, onward: Option<&str>) -> Result<Arc<Topology>, String> {
        let conversation = self.newest(syrinx, store, onward).await?;
        let conversation = conversation.as_str();
        let view = |name: &'static str| async move {
            let (code, body) = syrinx.get_for(&format!("/ravel/{store}/topology/{conversation}/{name}"), onward).await?;
            if code != StatusCode::OK {
                let why = body.get("error").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| body.to_string());
                return Err(format!("Syrinx answered {code} when asked for ravel's topology {name} of this soul's newest conversation: {why}"));
            }
            Ok(body)
        };
        let mut last = self.last.lock().await;
        let Some(status) = status(&view("status").await?) else {
            return Ok(Arc::new(Topology { conversation: conversation.to_string(), status: None, relations_read: RELATIONS, turns: vec![] }));
        };
        if let Some(had) = last.get(store) {
            if had.conversation == conversation && had.status.as_ref() == Some(&status) {
                return Ok(had.clone());
            }
        }
        let (turns, mentions) = (view("turns").await?, view("mentions").await?);
        let relations = if RELATIONS { view("relations").await? } else { Value::Null };
        let none = vec![];
        let built = Arc::new(from_bindings(rows(&turns).unwrap_or(&none), rows(&mentions).unwrap_or(&none), rows(&relations).unwrap_or(&none), conversation, status));
        last.insert(store.to_string(), built.clone());
        Ok(built)
    }

    async fn newest(&self, syrinx: &Syrinx, store: &str, onward: Option<&str>) -> Result<String, String> {
        let mut newest = self.newest.lock().await;
        if let Some((id, when)) = newest.get(store) {
            if when.elapsed() < SAME_CONVERSATION {
                return Ok(id.clone());
            }
        }
        let (code, body) = syrinx.sparql_for(&format!("/ravel/{store}/sparql"), NEWEST, onward).await?;
        if code != StatusCode::OK {
            let why = body.get("error").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| body.to_string());
            return Err(format!("Syrinx answered {code} when asked which of this soul's conversations in ravel is newest: {why}"));
        }
        let graph = body.pointer("/results/bindings/0/g/value").and_then(Value::as_str).ok_or("ravel holds no conversation for this soul")?;
        let id = graph.rsplit('/').next().unwrap_or("").to_string();
        newest.insert(store.to_string(), (id.clone(), Instant::now()));
        Ok(id)
    }
}

/// Builds the page's answer from the result rows of ravel's turns, mentions
/// and relations views (SPARQL JSON bindings).
pub fn from_bindings(turns: &[Value], mentions: &[Value], relations: &[Value], conversation: &str, status: Status) -> Topology {
    let s = |row: &Value, k: &str| row.pointer(&format!("/{k}/value")).and_then(Value::as_str).unwrap_or("").to_string();
    let n = |row: &Value, k: &str| row.pointer(&format!("/{k}/value")).and_then(Value::as_str).and_then(|v| v.parse::<f64>().ok());
    let u = |row: &Value, k: &str| n(row, k).unwrap_or(0.0) as usize;
    let mut rows: Vec<&Value> = turns.iter().collect();
    rows.sort_by_key(|r| u(r, "turn_index"));
    let mut out: Vec<Turn> = rows
        .iter()
        .map(|r| {
            let id = s(r, "event_id");
            let measured = match n(r, "delta_s") {
                Some(delta_s) => Some(Measured {
                    label: s(r, "regime").trim_start_matches("regime/").to_string(),
                    delta_s,
                    f_open: n(r, "f_open").unwrap_or(0.0),
                    delta_h: n(r, "delta_h").unwrap_or(0.0),
                    bridges: u(r, "bridges") as u32,
                    retractions: u(r, "retractions") as u32,
                    max_span: u(r, "max_span") as u32,
                    fiedler: n(r, "fiedler").unwrap_or(0.0),
                }),
                None => None,
            };
            Turn { text: s(r, "text"), id, role: s(r, "role"), speaker: s(r, "speaker"), author: s(r, "author"), at: s(r, "timestamp"), measured, mentions: vec![], relations: vec![] }
        })
        .collect();
    let at: HashMap<String, usize> = out.iter().enumerate().map(|(i, t)| (t.id.clone(), i)).collect();
    for r in mentions {
        let Some(&i) = at.get(&s(r, "event_id")) else { continue };
        out[i].mentions.push(Mention { start: u(r, "start"), end: u(r, "end"), entity: s(r, "canonical"), kind: s(r, "event_type").trim_start_matches("entity/").to_string() });
    }
    for r in relations {
        let Some(&i) = at.get(&s(r, "event_id")) else { continue };
        let withdraws = match s(r, "supersedes_event_id") {
            turn if turn.is_empty() => None,
            turn => Some(Withdrawn { turn, subj: s(r, "supersedes_subj"), pred: s(r, "supersedes_pred"), obj: s(r, "supersedes_obj") }),
        };
        out[i].relations.push(Relation {
            subj: s(r, "subj"),
            pred: s(r, "pred"),
            obj: s(r, "obj"),
            polarity: s(r, "polarity"),
            channel: s(r, "channel"),
            span: u(r, "span_turns") as u32,
            head: (u(r, "head_start"), u(r, "head_end")),
            tail: (u(r, "tail_start"), u(r, "tail_end")),
            withdraws,
        });
    }
    for t in &mut out {
        t.mentions.sort_by_key(|m| (m.start, m.end));
    }
    Topology { conversation: conversation.to_string(), status: Some(status), relations_read: RELATIONS, turns: out }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn v(x: &str) -> Value {
        json!({ "value": x })
    }

    #[test]
    fn view_rows_become_turns_in_order_with_their_mentions_and_relations() {
        let turn = |id: &str, i: &str| json!({"event_id": v(id), "turn_index": v(i), "role": v("user"), "speaker": v("human"), "author": v("asker"), "timestamp": v("2026-01-01T00:00:00Z"), "text": v("first"), "regime": v("regime/steady"), "delta_s": v("0.5"), "f_open": v("1.25"), "delta_h": v("0"), "bridges": v("0"), "retractions": v("1"), "max_span": v("1"), "fiedler": v("1.0")});
        let turns = [turn("t2", "7"), turn("t1", "3"), json!({"event_id": v("t3"), "turn_index": v("9")})];
        let mentions = [json!({"event_id": v("t1"), "start": v("8"), "end": v("12"), "event_type": v("entity/concept"), "canonical": v("pump")})];
        let relations = [json!({"event_id": v("t1"), "subj": v("pump"), "pred": v("feeds"), "obj": v("tank"), "polarity": v("retract"), "head_start": v("8"), "head_end": v("12"), "tail_start": v("22"), "tail_end": v("28"), "channel": v("retract"), "span_turns": v("1"), "supersedes_event_id": v("t0"), "supersedes_subj": v("pump"), "supersedes_pred": v("feeds"), "supersedes_obj": v("tank")})];
        let t = from_bindings(&turns, &mentions, &relations, "c1", Status::default());
        assert_eq!(t.turns.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["t1", "t2", "t3"]);
        let m = t.turns[0].measured.as_ref().unwrap();
        assert_eq!((m.label.as_str(), m.f_open, m.retractions), ("steady", 1.25, 1));
        assert!(t.turns[2].measured.is_none());
        assert_eq!((t.turns[0].speaker.as_str(), t.turns[0].text.as_str(), t.turns[0].mentions[0].entity.as_str()), ("human", "first", "pump"));
        let r = &t.turns[0].relations[0];
        assert_eq!((r.head, r.tail, r.withdraws.as_ref().unwrap().turn.as_str()), ((8, 12), (22, 28), "t0"));
    }

    #[test]
    fn an_empty_status_view_means_not_measured() {
        assert_eq!(status(&json!({"results": {"bindings": []}})), None);
        let one = json!({"results": {"bindings": [{"reader": v("spectral-spo"), "version": v("1"), "backend": v("pattern"), "computed_at": v("2026-01-01T00:00:00Z"), "through_event_id": v("t9"), "turns": v("12")}]}});
        let s = status(&one).unwrap();
        assert_eq!((s.backend.as_str(), s.turns, s.through_event_id.as_str()), ("pattern", 12, "t9"));
    }
}

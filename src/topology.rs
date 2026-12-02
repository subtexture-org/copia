//! Topology: per-turn findings of ravel's `spectral-spo` extractor for one
//! conversation: each turn's numbers and label, the entity mentions in its
//! text and the relations between them. Offsets are Unicode code points, half
//! open. Until ravel serves these, they are read from sample files in the
//! extractor's row format (`--topology-sample`).

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;

#[derive(Serialize, Debug, PartialEq)]
pub struct Topology {
    /// Where the findings were read from, in words for the page.
    pub source: String,
    /// The extractor that made them.
    pub extractor: String,
    /// In conversation order.
    pub turns: Vec<Turn>,
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Turn {
    pub id: String,
    pub role: String,
    pub author: String,
    pub text: String,
    /// None until the extractor has measured this turn.
    pub measured: Option<Measured>,
    pub mentions: Vec<Mention>,
    pub relations: Vec<Relation>,
}

/// One turn's label and numbers, named as the extractor names them.
#[derive(Serialize, Deserialize, Debug, PartialEq)]
pub struct Measured {
    /// The label without its `regime/` prefix, e.g. "muse-bridge".
    #[serde(default)]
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

#[derive(Serialize, Deserialize, Debug, PartialEq)]
pub struct Withdrawn {
    #[serde(rename(deserialize = "event_id"))]
    pub turn: String,
    pub subj: String,
    pub pred: String,
    pub obj: String,
}

#[derive(Deserialize)]
struct SampleTurn {
    event_id: String,
    role: String,
    author: String,
    text: String,
}

/// Reads `<dir>/<name>_turns.json` and `<dir>/<name>_expected.jsonl`, taking
/// the first pair found.
pub fn from_sample(dir: &Path) -> Result<Topology, String> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("the topology sample folder {} could not be read: {e}", dir.display()))?;
    let mut turns_files: Vec<_> = entries.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.ends_with("_turns.json"))).collect();
    turns_files.sort();
    let Some(turns_file) = turns_files.first() else {
        return Err(format!("the topology sample folder {} holds no file ending _turns.json", dir.display()));
    };
    let rows_file = turns_file.with_file_name(turns_file.file_name().unwrap().to_string_lossy().replace("_turns.json", "_expected.jsonl"));
    let read = |p: &Path| std::fs::read_to_string(p).map_err(|e| format!("{} could not be read: {e}", p.display()));
    let mut t = from_rows(&read(turns_file)?, &read(&rows_file)?)?;
    t.source = format!("sample files {} and {}, not ravel", turns_file.display(), rows_file.display());
    Ok(t)
}

/// `turns` is a JSON list of `{event_id, role, author, text}`; `rows` is one
/// JSON finding per line, of kind "entity", "relation" or "regime".
pub fn from_rows(turns: &str, rows: &str) -> Result<Topology, String> {
    let said: Vec<SampleTurn> = serde_json::from_str(turns).map_err(|e| format!("the turns file is not a list of turns: {e}"))?;
    let mut out: Vec<Turn> = said
        .into_iter()
        .map(|t| Turn { id: t.event_id, role: t.role, author: t.author, text: t.text, measured: None, mentions: vec![], relations: vec![] })
        .collect();
    let at: HashMap<String, usize> = out.iter().enumerate().map(|(i, t)| (t.id.clone(), i)).collect();
    let mut extractor = String::new();
    for (n, line) in rows.lines().enumerate().filter(|(_, l)| !l.trim().is_empty()) {
        let bad = |what: &str| format!("finding on line {} {what}", n + 1);
        let row: Value = serde_json::from_str(line).map_err(|e| bad(&format!("is not JSON: {e}")))?;
        let text = |k: &str| row.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let place = |v: &Value| Some((v.get("start")?.as_u64()? as usize, v.get("end")?.as_u64()? as usize));
        let turn = at.get(&text("event_id")).ok_or_else(|| bad("names a turn that is not in the turns file"))?;
        let turn = &mut out[*turn];
        let signal = row.get("signal").cloned().unwrap_or(Value::Null);
        if extractor.is_empty() {
            extractor = text("reader");
        }
        match text("kind").as_str() {
            "entity" => {
                let (start, end) = place(&row).ok_or_else(|| bad("is a mention without start and end"))?;
                let entity = signal.get("canonical").and_then(Value::as_str).unwrap_or("").to_string();
                turn.mentions.push(Mention { start, end, entity, kind: text("event_type").trim_start_matches("entity/").to_string() });
            }
            "relation" => {
                let end = |k: &str| row.get(k).and_then(place).ok_or_else(|| bad(&format!("is a relation without a {k}")));
                turn.relations.push(Relation {
                    subj: text("subj"),
                    pred: text("pred"),
                    obj: text("obj"),
                    polarity: text("polarity"),
                    channel: signal.get("channel").and_then(Value::as_str).unwrap_or("").to_string(),
                    span: signal.get("span_turns").and_then(Value::as_u64).unwrap_or(0) as u32,
                    head: end("head")?,
                    tail: end("tail")?,
                    withdraws: row.get("supersedes").filter(|s| !s.is_null()).and_then(|s| serde_json::from_value(s.clone()).ok()),
                });
            }
            "regime" => {
                let mut m: Measured = serde_json::from_value(signal).map_err(|e| bad(&format!("is a turn's numbers with one missing: {e}")))?;
                m.label = text("event_type").trim_start_matches("regime/").to_string();
                turn.measured = Some(m);
            }
            other => return Err(bad(&format!("has the unknown kind \"{other}\""))),
        }
    }
    for t in &mut out {
        t.mentions.sort_by_key(|m| (m.start, m.end));
    }
    Ok(Topology { source: String::new(), extractor, turns: out })
}

/// How far the extractor has got with a conversation.
#[derive(Serialize, Debug, PartialEq, Default)]
pub struct Status {
    /// How many turns were measured, in conversation order from the first.
    pub computed_through: usize,
    /// "pattern" or "gliner".
    pub finder: String,
    pub version: String,
}

/// Builds the page's answer from the result rows of ravel's three topology
/// queries (SPARQL JSON bindings) and each turn's text by turn id. A turn
/// past `computed_through` is left unmeasured even if a row carries numbers.
pub fn from_bindings(turns: &[Value], mentions: &[Value], relations: &[Value], texts: &HashMap<String, String>, status: &Status) -> Topology {
    let s = |row: &Value, k: &str| row.pointer(&format!("/{k}/value")).and_then(Value::as_str).unwrap_or("").to_string();
    let n = |row: &Value, k: &str| row.pointer(&format!("/{k}/value")).and_then(Value::as_str).and_then(|v| v.parse::<f64>().ok());
    let u = |row: &Value, k: &str| n(row, k).unwrap_or(0.0) as usize;
    let mut rows: Vec<&Value> = turns.iter().collect();
    rows.sort_by_key(|r| u(r, "turn_index"));
    let mut out: Vec<Turn> = rows
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let id = s(r, "event_id");
            let measured = match (i < status.computed_through, n(r, "delta_s")) {
                (true, Some(delta_s)) => Some(Measured {
                    label: s(r, "regime").trim_start_matches("regime/").to_string(),
                    delta_s,
                    f_open: n(r, "f_open").unwrap_or(0.0),
                    delta_h: n(r, "delta_h").unwrap_or(0.0),
                    bridges: u(r, "bridges") as u32,
                    retractions: u(r, "retractions") as u32,
                    max_span: u(r, "max_span") as u32,
                    fiedler: n(r, "fiedler").unwrap_or(0.0),
                }),
                _ => None,
            };
            Turn { text: texts.get(&id).cloned().unwrap_or_default(), id, role: s(r, "role"), author: s(r, "author"), measured, mentions: vec![], relations: vec![] }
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
    Topology { source: format!("ravel, mention finder \"{}\", extractor version {}", status.finder, status.version), extractor: "spectral-spo".into(), turns: out }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TURNS: &str = r#"[
      {"event_id": "t1", "role": "user", "author": "asker", "text": "Does the pump feed the tank?"},
      {"event_id": "t2", "role": "assistant", "author": "helper", "text": "No, the pump feeds the filter."},
      {"event_id": "t3", "role": "user", "author": "asker", "text": "ok"}
    ]"#;
    const ROWS: &str = r#"{"kind": "entity", "reader": "spectral-spo", "event_type": "entity/concept", "event_id": "t2", "start": 22, "end": 28, "signal": {"canonical": "filter"}}
{"kind": "entity", "reader": "spectral-spo", "event_type": "entity/concept", "event_id": "t2", "start": 8, "end": 12, "signal": {"canonical": "pump"}}
{"kind": "relation", "reader": "spectral-spo", "event_id": "t2", "subj": "pump", "pred": "feeds", "obj": "tank", "polarity": "retract", "head": {"event_id": "t2", "start": 8, "end": 12}, "tail": {"event_id": "t2", "start": 22, "end": 28}, "supersedes": {"event_id": "t1", "subj": "pump", "pred": "feeds", "obj": "tank", "polarity": "question"}, "signal": {"channel": "retract", "span_turns": 1}}
{"kind": "regime", "reader": "spectral-spo", "event_type": "regime/structural-retraction", "event_id": "t2", "start": 0, "end": 30, "signal": {"delta_s": 0.5, "f_open": 1.25, "delta_h": 0.0, "bridges": 0, "retractions": 1, "max_span": 1, "fiedler": 1.0}}
"#;

    #[test]
    fn rows_land_on_their_turns_and_an_unmeasured_turn_stays_unmeasured() {
        let t = from_rows(TURNS, ROWS).unwrap();
        assert_eq!(t.extractor, "spectral-spo");
        assert_eq!(t.turns.len(), 3);
        let second = &t.turns[1];
        assert_eq!(second.mentions.iter().map(|m| m.entity.as_str()).collect::<Vec<_>>(), ["pump", "filter"]);
        let m = second.measured.as_ref().unwrap();
        assert_eq!((m.label.as_str(), m.retractions, m.f_open), ("structural-retraction", 1, 1.25));
        let r = &second.relations[0];
        assert_eq!((r.channel.as_str(), r.span, r.head, r.tail), ("retract", 1, (8, 12), (22, 28)));
        assert_eq!(r.withdraws.as_ref().unwrap().turn, "t1");
        assert!(t.turns[0].measured.is_none() && t.turns[2].measured.is_none());
    }

    #[test]
    fn a_finding_for_an_unknown_turn_is_refused_with_its_line() {
        let row = r#"{"kind": "regime", "event_id": "t9", "signal": {}}"#;
        assert!(from_rows(TURNS, row).unwrap_err().contains("line 1"));
    }

    #[test]
    fn query_rows_build_the_same_answer_and_a_turn_past_the_computed_count_is_unmeasured() {
        use serde_json::json;
        let v = |x: &str| json!({ "value": x });
        let turn = |id: &str, i: &str| json!({"event_id": v(id), "turn_index": v(i), "role": v("user"), "author": v("asker"), "regime": v("regime/steady"), "delta_s": v("0.5"), "f_open": v("1.25"), "delta_h": v("0"), "bridges": v("0"), "retractions": v("1"), "max_span": v("1"), "fiedler": v("1.0")});
        let turns = [turn("t2", "1"), turn("t1", "0")];
        let mentions = [json!({"event_id": v("t1"), "start": v("8"), "end": v("12"), "event_type": v("entity/concept"), "canonical": v("pump")})];
        let relations = [json!({"event_id": v("t1"), "subj": v("pump"), "pred": v("feeds"), "obj": v("tank"), "polarity": v("retract"), "head_start": v("8"), "head_end": v("12"), "tail_start": v("22"), "tail_end": v("28"), "channel": v("retract"), "span_turns": v("1"), "supersedes_event_id": v("t0"), "supersedes_subj": v("pump"), "supersedes_pred": v("feeds"), "supersedes_obj": v("tank")})];
        let texts = HashMap::from([("t1".to_string(), "first".to_string())]);
        let status = Status { computed_through: 1, finder: "pattern".into(), version: "1".into() };
        let t = from_bindings(&turns, &mentions, &relations, &texts, &status);
        assert_eq!(t.turns.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["t1", "t2"]);
        assert_eq!(t.turns[0].measured.as_ref().unwrap().f_open, 1.25);
        assert!(t.turns[1].measured.is_none());
        assert_eq!((t.turns[0].text.as_str(), t.turns[0].mentions[0].entity.as_str()), ("first", "pump"));
        let r = &t.turns[0].relations[0];
        assert_eq!((r.head, r.tail, r.withdraws.as_ref().unwrap().turn.as_str()), ((8, 12), (22, 28), "t0"));
    }
}

//! One squaddie's pictures as a scrollable list, read from their Pan store via
//! Syrinx. Cached for a minute (large stores take seconds); the page can force a refresh.
//! A picture's time is `pan:renderRequestDate`, never inferred. Its id is the
//! last part of its address, whatever prefix comes before.

use crate::syrinx::Syrinx;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::Mutex;

const PAN: &str = "https://subtexture.org/ontology/pan/";
const KEEP: Duration = Duration::from_secs(60);

/// Columns, newest first. Index i is one picture across all four.
#[derive(Serialize, Default, Debug, PartialEq)]
pub struct Listing {
    /// When Syrinx was asked, Unix seconds.
    pub built: u64,
    pub ids: Vec<String>,
    /// Unix seconds of when each picture was asked for.
    pub t: Vec<i64>,
    pub rating: Vec<u8>,
    /// 1 picked, 0 neither, -1 rejected.
    pub flag: Vec<i8>,
    /// Pictures whose date could not be read, left out of the list.
    pub undated: usize,
}

#[derive(Default)]
pub struct Gallery {
    kept: Mutex<HashMap<String, (Instant, Arc<Listing>)>>,
}

impl Gallery {
    /// The squaddie's list: cached if under a minute old and not `fresh`.
    pub async fn listing(&self, syrinx: &Syrinx, id: &str, onward: Option<&str>, fresh: bool) -> Result<Arc<Listing>, String> {
        if !fresh {
            if let Some((at, l)) = self.kept.lock().await.get(id) {
                if at.elapsed() < KEEP {
                    return Ok(Arc::clone(l));
                }
            }
        }
        let l = Arc::new(build(syrinx, id, onward).await?);
        self.kept.lock().await.insert(id.to_string(), (Instant::now(), Arc::clone(&l)));
        Ok(l)
    }
}

async fn build(syrinx: &Syrinx, id: &str, onward: Option<&str>) -> Result<Listing, String> {
    // `id` is the store as Syrinx names it: `{squad}/{username}`.
    let path = format!("/pan/{id}/sparql");
    // Pictures only: a pan:Video carries a request date too, and is not a picture.
    let dates = format!("PREFIX pan: <{PAN}> SELECT ?m ?d WHERE {{ ?m a pan:Image ; pan:renderRequestDate ?d }}");
    // UNION, not OPTIONALs: the OPTIONAL form is ~7x slower on large stores.
    let marks = format!(
        "PREFIX pan: <{PAN}> SELECT ?m ?r ?p ?x WHERE {{ \
         {{ ?m pan:rating ?r }} UNION {{ ?m pan:isPicked ?p }} UNION {{ ?m pan:isRejected ?x }} }}"
    );
    let (dates, marks) = tokio::join!(syrinx.sparql_for(&path, &dates, onward), syrinx.sparql_for(&path, &marks, onward));
    let built = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    Ok(assemble(built, &rows(dates)?, &rows(marks)?))
}

/// The rows of a SELECT. No rows is an error, never an empty list, so a failed
/// query never looks like "no pictures".
fn rows(answer: crate::syrinx::Answer) -> Result<Vec<Value>, String> {
    let (code, body) = answer?;
    if !code.is_success() {
        let why = body.get("error").and_then(|e| e.as_str()).map(str::to_string).unwrap_or_else(|| body.to_string());
        return Err(format!("Syrinx answered {code}: {why}"));
    }
    // Syrinx hands on the daemon's own answer; before 0.17 it wrapped it in "result".
    body.pointer("/results/bindings")
        .or_else(|| body.pointer("/result/results/bindings"))
        .and_then(|b| b.as_array())
        .cloned()
        .ok_or_else(|| "Syrinx's answer held no result rows".to_string())
}

fn value<'a>(row: &'a Value, var: &str) -> Option<&'a str> {
    row.get(var)?.get("value")?.as_str()
}

/// The last part of an address: the picture's id, whatever comes before it.
fn last(iri: &str) -> Option<&str> {
    iri.rsplit('/').next().filter(|s| !s.is_empty())
}

fn assemble(built: u64, dates: &[Value], marks: &[Value]) -> Listing {
    let mut seen: HashMap<&str, i64> = HashMap::with_capacity(dates.len());
    let mut undated = 0;
    for r in dates {
        let Some(id) = value(r, "m").and_then(last) else { continue };
        match value(r, "d").and_then(|d| chrono::DateTime::parse_from_rfc3339(d).ok()) {
            // A picture asked for twice is listed once, at its first asking.
            Some(t) => {
                let t = t.timestamp();
                seen.entry(id).and_modify(|old| *old = (*old).min(t)).or_insert(t);
            }
            None => undated += 1,
        }
    }
    let mut order: Vec<(i64, &str)> = seen.into_iter().map(|(id, t)| (t, id)).collect();
    // Newest first; the id breaks ties so two builds list a store the same way.
    order.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(b.1)));
    let pos: HashMap<&str, usize> = order.iter().enumerate().map(|(i, (_, id))| (*id, i)).collect();
    let n = order.len();
    let mut l = Listing { built, undated, rating: vec![0; n], flag: vec![0; n], ..Default::default() };
    for (t, id) in &order {
        l.t.push(*t);
        l.ids.push(id.to_string());
    }
    for r in marks {
        let Some(&i) = value(r, "m").and_then(last).and_then(|id| pos.get(id)) else { continue };
        if let Some(stars) = value(r, "r").and_then(|v| v.parse::<f64>().ok()) {
            l.rating[i] = stars.clamp(0.0, 5.0) as u8;
        }
        // A reject wins over a pick if a picture somehow carries both.
        if value(r, "x") == Some("true") {
            l.flag[i] = -1;
        } else if value(r, "p") == Some("true") && l.flag[i] == 0 {
            l.flag[i] = 1;
        }
    }
    l
}

/// A picture set's name, as Pan allows one in an address.
pub fn set_id(id: &str) -> bool {
    (1..=120).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.')
}

/// The ids of one set's pictures, oldest first, uncached (a set grows while
/// being made). Rejected pictures are left out, per goodlux.
pub async fn set_members(syrinx: &Syrinx, store: &str, set: &str, onward: Option<&str>) -> Result<Vec<String>, String> {
    let q = format!(
        "PREFIX pan: <{PAN}> SELECT ?m ?d WHERE {{ ?m pan:relatedToId <https://subtexture.org/{store}/pan/ImageSet/{set}> ; a pan:Image . \
         OPTIONAL {{ ?m pan:renderRequestDate ?d }} FILTER NOT EXISTS {{ ?m pan:isRejected true }} }} ORDER BY ?d ?m"
    );
    let got = rows(syrinx.sparql_for(&format!("/pan/{store}/sparql"), &q, onward).await)?;
    let mut ids: Vec<String> = Vec::new();
    for r in &got {
        if let Some(id) = value(r, "m").and_then(last) {
            if image_id(id) && !ids.iter().any(|i| i == id) {
                ids.push(id.to_string());
            }
        }
    }
    Ok(ids)
}

/// A picture's id as pand takes it. Checked so nothing else from the address
/// bar is ever put into a path.
pub fn image_id(id: &str) -> bool {
    (4..=40).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn d(m: &str, when: &str) -> Value {
        json!({"m": {"type": "uri", "value": m}, "d": {"type": "literal", "value": when}})
    }

    #[test]
    fn newest_first_and_the_id_is_the_last_part_of_either_address_shape() {
        let dates = [
            d("https://subtexture.org/pan/Image/aaaa1111", "2026-11-01T10:00:00-08:00"),
            d("https://subtexture.org/squad0n3/s0ultw0/pan/Image/bbbb2222", "2026-11-02T10:00:00-08:00"),
            d("https://subtexture.org/pan/Image/cccc3333", "not a date"),
            // Asked for twice: listed once, at the first asking.
            d("https://subtexture.org/pan/Image/aaaa1111", "2026-11-03T10:00:00-08:00"),
        ];
        let marks = [
            json!({"m": {"value": "https://subtexture.org/pan/Image/aaaa1111"}, "r": {"value": "4"}}),
            json!({"m": {"value": "https://subtexture.org/pan/Image/aaaa1111"}, "p": {"value": "true"}}),
            json!({"m": {"value": "https://subtexture.org/squad0n3/s0ultw0/pan/Image/bbbb2222"}, "x": {"value": "true"}}),
            json!({"m": {"value": "https://subtexture.org/pan/Image/zzzz9999"}, "r": {"value": "5"}}),
        ];
        let l = assemble(7, &dates, &marks);
        assert_eq!(l.ids, ["bbbb2222", "aaaa1111"]);
        assert!(l.t[0] > l.t[1]);
        assert_eq!(l.rating, [0, 4]);
        assert_eq!(l.flag, [-1, 1]);
        assert_eq!(l.undated, 1);
    }

    #[test]
    fn an_answer_without_rows_is_an_error_not_an_empty_list() {
        let ok = reqwest::StatusCode::OK;
        assert!(rows(Ok((ok, json!({"result": {"results": {"bindings": []}}})))).unwrap().is_empty());
        assert!(rows(Ok((ok, json!({"result": "something else"})))).is_err());
        assert!(rows(Ok((reqwest::StatusCode::BAD_REQUEST, json!({"error": "refused"})))).unwrap_err().contains("refused"));
        assert!(rows(Err("down".into())).is_err());
    }

    #[test]
    fn a_picture_id_is_lowercase_letters_and_digits() {
        assert!(image_id("ieiz35fp"));
        assert!(!image_id("../x"));
        assert!(!image_id("abc"));
        assert!(!image_id("ABCDEFGH"));
    }
}

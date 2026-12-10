//! Picture files and picture search, from pand (Pan's daemon): the only daemon
//! besides Syrinx this server calls, because Syrinx returns no files.
//! pand decides who may read a picture by the token: a soul's own, or copia's
//! service token for the person.

use std::time::Duration;

pub const DEFAULT_PORT: u16 = 7401;

pub struct Pand {
    base: String,
    http: reqwest::Client,
}

impl Pand {
    pub fn new(base: &str) -> Self {
        let http = reqwest::Client::builder().connect_timeout(Duration::from_secs(3)).build().expect("an http client");
        Pand { base: base.trim_end_matches('/').to_string(), http }
    }

    /// `/media/{id}` or `/media/{id}/thumbnail`; the `/pan` route prefix is
    /// added here. The browser's Range header is passed on so video can stream.
    pub async fn fetch(&self, path: &str, range: Option<&str>, token: Option<&str>) -> Result<reqwest::Response, String> {
        let mut req = self.http.get(format!("{}/pan{path}", self.base));
        if let Some(r) = range {
            req = req.header(reqwest::header::RANGE, r);
        }
        if let Some(t) = token {
            req = req.bearer_auth(t);
        }
        req.send().await.map_err(|e| format!("pand at {} did not answer: {e}", self.base))
    }

    /// A small JSON answer, such as `/media/{id}/facts`. Short timeout: a
    /// soul's prompt waits on it.
    pub async fn json(&self, path: &str, token: Option<&str>) -> Result<serde_json::Value, String> {
        let mut req = self.http.get(format!("{}/pan{path}", self.base)).timeout(Duration::from_millis(1500));
        if let Some(t) = token {
            req = req.bearer_auth(t);
        }
        let r = req.send().await.map_err(|e| format!("pand at {} did not answer: {e}", self.base))?;
        if !r.status().is_success() {
            return Err(format!("pand answered {} to {path}", r.status()));
        }
        r.json().await.map_err(|e| format!("pand's answer to {path} was not JSON: {e}"))
    }

    /// The pictures in one store nearest to a text. pand embeds the text
    /// itself, which can take a few seconds.
    pub async fn search(&self, store: &str, index: &str, gate: &str, text: &str, k: usize, token: Option<&str>) -> Result<Vec<crate::phantasm::Hit>, String> {
        let mut req = self
            .http
            .post(format!("{}/pan/search", self.base))
            .timeout(Duration::from_secs(30))
            .json(&serde_json::json!({ "store": store, "index": index, "where": gate, "text": text, "k": k }));
        if let Some(t) = token {
            req = req.bearer_auth(t);
        }
        let r = req.send().await.map_err(|e| format!("pand at {} did not answer: {e}", self.base))?;
        let code = r.status();
        let body: serde_json::Value = r.json().await.map_err(|e| format!("pand's answer to a search was not JSON: {e}"))?;
        if !code.is_success() {
            let why = body.get("error").and_then(|e| e.as_str()).map(str::to_string).unwrap_or_else(|| body.to_string());
            return Err(format!("pand answered {code} to a search of {store}: {why}"));
        }
        let hits = body.get("hits").and_then(|h| h.as_array()).ok_or("pand's answer to a search held no list of hits")?;
        Ok(hits
            .iter()
            .filter_map(|h| {
                let id = crate::phantasm::bare(h.get("id")?.as_str()?).to_string();
                Some(crate::phantasm::Hit { id, score: h.get("score").and_then(|s| s.as_f64()).unwrap_or(0.0) })
            })
            .collect())
    }

    /// How many pictures a store's search index holds, from pand's store
    /// list. `None` when pand does not list it.
    pub async fn index_count(&self, store: &str, index: &str, token: Option<&str>) -> Option<u64> {
        let mut req = self.http.get(format!("{}/pan/stores", self.base)).timeout(Duration::from_millis(1500));
        if let Some(t) = token {
            req = req.bearer_auth(t);
        }
        let r = req.send().await.ok()?;
        let all: serde_json::Value = r.json().await.ok()?;
        all.as_array()?
            .iter()
            .find(|s| format!("{}/{}", s["org"].as_str().unwrap_or(""), s["store"].as_str().unwrap_or("")) == store)?
            .pointer(&format!("/indexes/{index}/count"))?
            .as_u64()
    }
}

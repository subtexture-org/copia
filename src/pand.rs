//! Picture files and picture search, from pand (Pan's daemon): the only daemon
//! besides Syrinx this server calls, because Syrinx returns no files.
//! pand decides who may read a picture by the token: a soul's own, or copia's
//! service token for the person. A soul's token is sent once, unchanged; on a
//! 401 to copia's own token, a fresh one is fetched and the call made once more,
//! as the Syrinx client does.

use crate::identity::ServiceToken;
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

pub const DEFAULT_PORT: u16 = 7403;

pub struct Pand {
    base: String,
    http: reqwest::Client,
    identity: Arc<ServiceToken>,
}

impl Pand {
    pub fn new(base: &str, identity: Arc<ServiceToken>) -> Self {
        let http = reqwest::Client::builder().connect_timeout(Duration::from_secs(3)).build().expect("an http client");
        Pand { base: base.trim_end_matches('/').to_string(), http, identity }
    }

    /// One call with the right token. `onward` is a soul's own token, sent
    /// once and never replaced by copia's; with none, copia's is sent and
    /// refreshed once on a 401.
    async fn sent<F, Fut>(&self, onward: Option<&str>, call: F) -> Result<reqwest::Response, String>
    where
        F: Fn(Option<String>) -> Fut,
        Fut: Future<Output = reqwest::Result<reqwest::Response>>,
    {
        let did_not = |e: reqwest::Error| format!("pand at {} did not answer: {e}", self.base);
        if let Some(t) = onward {
            return call(Some(t.to_string())).await.map_err(did_not);
        }
        let token = self.identity.get().await;
        let r = call(token.clone()).await.map_err(did_not)?;
        if r.status() != reqwest::StatusCode::UNAUTHORIZED || token.is_none() {
            return Ok(r);
        }
        let fresh = self.identity.refused().await;
        call(fresh).await.map_err(did_not)
    }

    fn with(req: reqwest::RequestBuilder, token: Option<String>) -> reqwest::RequestBuilder {
        match token {
            Some(t) => req.bearer_auth(t),
            None => req,
        }
    }

    /// `/media/{id}` or `/media/{id}/thumbnail`; the `/pan` route prefix is
    /// added here. The browser's Range header is passed on so video can stream.
    pub async fn fetch(&self, path: &str, range: Option<&str>, onward: Option<&str>) -> Result<reqwest::Response, String> {
        self.sent(onward, |token| {
            let mut req = self.http.get(format!("{}/pan{path}", self.base));
            if let Some(r) = range {
                req = req.header(reqwest::header::RANGE, r);
            }
            Self::with(req, token).send()
        })
        .await
    }

    /// A small JSON answer, such as `/media/{id}/facts`. Short timeout: a
    /// soul's prompt waits on it.
    pub async fn json(&self, path: &str, onward: Option<&str>) -> Result<serde_json::Value, String> {
        let r = self
            .sent(onward, |token| Self::with(self.http.get(format!("{}/pan{path}", self.base)).timeout(Duration::from_millis(1500)), token).send())
            .await?;
        if !r.status().is_success() {
            return Err(format!("pand answered {} to {path}", r.status()));
        }
        r.json().await.map_err(|e| format!("pand's answer to {path} was not JSON: {e}"))
    }

    /// The pictures in one store nearest to a text. pand embeds the text
    /// itself, which can take a few seconds.
    pub async fn search(&self, store: &str, index: &str, gate: &str, text: &str, k: usize, onward: Option<&str>) -> Result<Vec<crate::phantasm::Hit>, String> {
        let body = serde_json::json!({ "store": store, "index": index, "where": gate, "text": text, "k": k });
        let r = self
            .sent(onward, |token| Self::with(self.http.post(format!("{}/pan/search", self.base)).timeout(Duration::from_secs(30)).json(&body), token).send())
            .await?;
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
    pub async fn index_count(&self, store: &str, index: &str, onward: Option<&str>) -> Option<u64> {
        let r = self
            .sent(onward, |token| Self::with(self.http.get(format!("{}/pan/stores", self.base)).timeout(Duration::from_millis(1500)), token).send())
            .await
            .ok()?;
        let all: serde_json::Value = r.json().await.ok()?;
        all.as_array()?
            .iter()
            .find(|s| format!("{}/{}", s["org"].as_str().unwrap_or(""), s["store"].as_str().unwrap_or("")) == store)?
            .pointer(&format!("/indexes/{index}/count"))?
            .as_u64()
    }
}

//! Client for Syrinx (m4xx), the read-only port over git-lex, Pan and ravel;
//! routes are in its `GET /openapi.json`. Per goodlux, CoPIA reads facts only
//! through Syrinx, never from pand, gitlexd or raveld directly.
//! Sends copia's service token when granted; on a 401, fetch a fresh token once,
//! and if that is refused too, send none for a while.

use crate::identity::ServiceToken;
use reqwest::StatusCode;
use serde_json::Value;
use std::sync::Arc;
use std::time::Duration;

pub const DEFAULT_URL: &str = "http://127.0.0.1:7405";

pub struct Syrinx {
    base: String,
    http: reqwest::Client,
    identity: Arc<ServiceToken>,
}

/// Syrinx's status and JSON, passed on unchanged. Err when Syrinx could not
/// be reached, naming the address tried.
pub type Answer = Result<(StatusCode, Value), String>;

impl Syrinx {
    pub fn new(base: &str, identity: Arc<ServiceToken>) -> Self {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(3))
            .timeout(Duration::from_secs(120))
            .build()
            .expect("an http client");
        Syrinx { base: base.trim_end_matches('/').to_string(), http, identity }
    }

    pub fn url(&self) -> &str {
        &self.base
    }

    /// Ask as copia, for the person who granted it.
    pub async fn get(&self, path: &str) -> Answer {
        self.send(path, None).await
    }

    /// Ask for a caller. A soul's token is sent once, unchanged, and never
    /// replaced by copia's, so a refused soul never gets the person's reach.
    pub async fn get_for(&self, path: &str, onward: Option<&str>) -> Answer {
        match onward {
            Some(token) => self.once(path, None, Some(token)).await,
            None => self.send(path, None).await,
        }
    }

    /// One SPARQL question, as text, to a route that takes one, for a caller
    /// (see `get_for` for what `onward` means).
    pub async fn sparql_for(&self, path: &str, query: &str, onward: Option<&str>) -> Answer {
        match onward {
            Some(token) => self.once(path, Some(query), Some(token)).await,
            None => self.send(path, Some(query)).await,
        }
    }

    async fn send(&self, path: &str, sparql: Option<&str>) -> Answer {
        let token = self.identity.get().await;
        let (code, body) = self.once(path, sparql, token.as_deref()).await?;
        if code != StatusCode::UNAUTHORIZED || token.is_none() {
            return Ok((code, body));
        }
        // Refused: a fresh token, once.
        let fresh = self.identity.refused().await;
        if fresh.is_none() {
            return self.once(path, sparql, None).await;
        }
        let (code, body) = self.once(path, sparql, fresh.as_deref()).await?;
        if code != StatusCode::UNAUTHORIZED {
            return Ok((code, body));
        }
        let why = body.get("error").and_then(|e| e.as_str()).unwrap_or("Syrinx refused a fresh token").to_string();
        self.identity.distrust(why).await;
        self.once(path, sparql, None).await
    }

    async fn once(&self, path: &str, sparql: Option<&str>, token: Option<&str>) -> Answer {
        let url = format!("{}{}", self.base, path);
        let mut req = match sparql {
            Some(q) => self.http.post(&url).header("Content-Type", "application/sparql-query").body(q.to_string()),
            None => self.http.get(&url),
        };
        if let Some(t) = token {
            req = req.bearer_auth(t);
        }
        let resp = req.send().await.map_err(|e| format!("Syrinx at {} did not answer: {e}", self.base))?;
        let code = resp.status();
        let text = resp.text().await.map_err(|e| format!("Syrinx at {} cut its answer short: {e}", self.base))?;
        let body = serde_json::from_str(&text).unwrap_or_else(|_| Value::String(text));
        Ok((code, body))
    }
}

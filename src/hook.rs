//! The two harness hooks for the tee. `prompt`: when sharing is on and the
//! person's screen changed since this session was told, add what is on it to
//! the prompt's context. `read-seen`: when the soul reads a Pan picture, show it
//! on the page. Every failure is silence and exit 0, so the chat is never blocked.

use clap::Subcommand;
use serde_json::{Value, json};
use std::io::Read;
use std::path::PathBuf;
use std::time::Duration;

#[derive(Subcommand, Debug)]
pub enum Hook {
    /// On a message to the soul: report the person's screen if it changed.
    Prompt,
    /// After the soul reads a file: if it is a Pan picture, show that.
    ReadSeen,
}

pub async fn run(which: &Hook, port: u16) -> i32 {
    let mut input = String::new();
    let _ = std::io::stdin().read_to_string(&mut input);
    let input: Value = serde_json::from_str(&input).unwrap_or(Value::Null);
    let out = match which {
        Hook::Prompt => prompt(&input, port).await,
        Hook::ReadSeen => read_seen(&input, port).await,
    };
    if let Some(text) = out {
        println!("{text}");
    }
    0
}

/// A message from another soul via herdr: not the person, so no screen report.
pub fn from_a_peer(prompt: &str) -> bool {
    prompt.trim_start().starts_with("--herdr v=1 ")
}

async fn prompt(input: &Value, port: u16) -> Option<String> {
    if from_a_peer(input.get("prompt").and_then(|p| p.as_str()).unwrap_or("")) {
        return None;
    }
    let session = input.get("session_id").and_then(|s| s.as_str()).unwrap_or("none");
    let (soul, token) = crate::show::me().await.ok()?;
    let mark = told_file(&soul, session);
    let last = std::fs::read_to_string(&mark).ok().and_then(|t| t.trim().parse::<u64>().ok());
    let mut url = format!("http://127.0.0.1:{port}/api/squad/{soul}/tee/context");
    if let Some(n) = last {
        url.push_str(&format!("?since={n}"));
    }
    let r = client()?.get(url).bearer_auth(&token).send().await.ok()?;
    let view = r.headers().get("x-copia-view").and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<u64>().ok());
    if r.status().as_u16() != 200 {
        return None;
    }
    let words = r.text().await.ok()?;
    if let (Some(v), Some(dir)) = (view, mark.parent()) {
        let _ = std::fs::create_dir_all(dir);
        let _ = std::fs::write(&mark, v.to_string());
    }
    // Claude Code's shape for adding to the prompt's context.
    Some(json!({ "hookSpecificOutput": { "hookEventName": "UserPromptSubmit", "additionalContext": words } }).to_string())
}

async fn read_seen(input: &Value, port: u16) -> Option<String> {
    let path = input.get("tool_input").and_then(|t| t.get("file_path").or_else(|| t.get("path"))).and_then(|p| p.as_str())?;
    let id = pan_media_id(path)?;
    let tool = input.get("tool_name").and_then(|t| t.as_str()).unwrap_or("Read");
    let (soul, token) = crate::show::me().await.ok()?;
    let _ = client()?
        .post(format!("http://127.0.0.1:{port}/api/squad/{soul}/tee/event"))
        .bearer_auth(&token)
        .json(&json!({ "tool": tool, "summary": format!("read the picture <pan/Image/{id}>"), "media": id }))
        .send()
        .await;
    None
}

fn client() -> Option<reqwest::Client> {
    reqwest::Client::builder().timeout(Duration::from_millis(1500)).build().ok()
}

/// File holding the view this session was last told about. Kept in the cache
/// dir, outside any soul's repo.
fn told_file(soul: &str, session: &str) -> PathBuf {
    let base = std::env::var("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".into())).join(".cache"));
    let safe: String = session.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(80).collect();
    base.join("copia").join("tee").join(format!("{}.{}", &soul[..soul.len().min(12)], if safe.is_empty() { "none" } else { &safe }))
}

/// The Pan id of a picture or clip file in a Pan store, from its path:
/// `.../_ignore/media/.../YYYYMMDD-HHMMSS-<8 letters and digits>.<ext>`.
pub fn pan_media_id(path: &str) -> Option<String> {
    if !path.contains("/_ignore/media/") {
        return None;
    }
    let name = path.rsplit('/').next()?;
    let (stem, ext) = name.rsplit_once('.')?;
    if ext.is_empty() || !ext.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return None;
    }
    let mut parts = stem.split('-');
    let (date, time, id) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() {
        return None;
    }
    let digits = |s: &str, n: usize| s.len() == n && s.bytes().all(|b| b.is_ascii_digit());
    let ok = digits(date, 8) && digits(time, 6) && id.len() == 8 && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit());
    ok.then(|| id.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_peers_message_is_not_the_person() {
        assert!(from_a_peer("--herdr v=1 from=m4xx pane=w1:p1--\nhello"));
        assert!(!from_a_peer("what is on my screen?"));
        assert!(!from_a_peer("he wrote --herdr v=1 in the middle"));
    }

    #[test]
    fn a_pan_file_gives_its_id_and_other_files_give_none() {
        assert_eq!(pan_media_id("/x/s0ultw0/.pan/_ignore/media/image/img/source/2026/11/20261119-101500-abcd2345.png").as_deref(), Some("abcd2345"));
        assert_eq!(pan_media_id("/x/_ignore/media/video/20261119-101500-abc12345.mp4").as_deref(), Some("abc12345"));
        assert!(pan_media_id("/x/Soul/Journal/day-19.md").is_none());
        assert!(pan_media_id("/x/_ignore/media/image/notes.png").is_none());
        assert!(pan_media_id("/x/_ignore/media/image/20261119-101500-ABCD2345.png").is_none());
    }
}

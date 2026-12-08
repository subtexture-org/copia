//! The two harness hooks for the tee. `prompt`: when sharing is on and the
//! person's screen changed since this session was told, add what is on it to
//! the prompt's context. `read-seen`: when the soul reads a Pan picture, show it
//! on the page. Every failure is silence and exit 0, so the chat is never blocked.
//! Two harnesses are served: Claude Code, and Antigravity's `.agents` hooks.

use clap::{Subcommand, ValueEnum};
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

#[derive(ValueEnum, Clone, Copy, Debug, PartialEq)]
pub enum Harness {
    /// Claude Code: `.claude` hooks.
    Claude,
    /// Antigravity: `.agents` hooks. It expects a JSON object on every run.
    Agents,
}

pub async fn run(which: &Hook, harness: Harness, port: u16) -> i32 {
    let mut input = String::new();
    let _ = std::io::stdin().read_to_string(&mut input);
    let input: Value = serde_json::from_str(&input).unwrap_or(Value::Null);
    // Antigravity names the soul's folder in the input; git-lex is asked there.
    if let Some(folder) = workspace(&input, harness) {
        let _ = std::env::set_current_dir(folder);
    }
    let words = match which {
        Hook::Prompt => prompt(&input, harness, port).await,
        Hook::ReadSeen => {
            read_seen(&input, harness, port).await;
            None
        }
    };
    if let Some(text) = printed(words.as_deref(), harness) {
        println!("{text}");
    }
    0
}

fn workspace(input: &Value, harness: Harness) -> Option<&str> {
    if harness != Harness::Agents {
        return None;
    }
    input.get("workspacePaths")?.get(0)?.as_str()
}

/// What the harness reads back: the words to add to the turn, or its "nothing".
fn printed(words: Option<&str>, harness: Harness) -> Option<String> {
    match (harness, words) {
        (Harness::Claude, Some(w)) => Some(json!({ "hookSpecificOutput": { "hookEventName": "UserPromptSubmit", "additionalContext": w } }).to_string()),
        (Harness::Claude, None) => None,
        (Harness::Agents, Some(w)) => Some(json!({ "injectSteps": [{ "ephemeralMessage": w }] }).to_string()),
        (Harness::Agents, None) => Some("{}".to_string()),
    }
}

/// The session the harness names, for remembering what it was last told.
fn session(input: &Value, harness: Harness) -> &str {
    let key = match harness {
        Harness::Claude => "session_id",
        Harness::Agents => "conversationId",
    };
    input.get(key).and_then(|s| s.as_str()).unwrap_or("none")
}

/// The file a tool call read, where each harness puts it.
fn file_read(input: &Value, harness: Harness) -> Option<&str> {
    let (call, keys): (&str, &[&str]) = match harness {
        Harness::Claude => ("tool_input", &["file_path", "path"]),
        // `Path` is Antigravity's current name for it, `AbsolutePath` the earlier one.
        Harness::Agents => ("toolCall", &["Path", "AbsolutePath", "file_path", "path"]),
    };
    let mut args = input.get(call)?;
    if harness == Harness::Agents {
        args = args.get("args")?;
    }
    keys.iter().find_map(|k| args.get(k).and_then(|p| p.as_str()))
}

/// A message from another soul via herdr: not the person, so no screen report.
pub fn from_a_peer(prompt: &str) -> bool {
    prompt.trim_start().starts_with("--herdr v=1 ")
}

async fn prompt(input: &Value, harness: Harness, port: u16) -> Option<String> {
    if from_a_peer(input.get("prompt").and_then(|p| p.as_str()).unwrap_or("")) {
        return None;
    }
    let session = session(input, harness);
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
    Some(words)
}

async fn read_seen(input: &Value, harness: Harness, port: u16) -> Option<()> {
    let id = pan_media_id(file_read(input, harness)?)?;
    let tool = input.get("tool_name").or_else(|| input.get("toolCall").and_then(|c| c.get("name"))).and_then(|t| t.as_str()).unwrap_or("Read");
    let (soul, token) = crate::show::me().await.ok()?;
    let _ = client()?
        .post(format!("http://127.0.0.1:{port}/api/squad/{soul}/tee/event"))
        .bearer_auth(&token)
        .json(&json!({ "tool": tool, "summary": format!("read the picture <pan/Image/{id}>"), "media": id }))
        .send()
        .await;
    Some(())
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
    fn each_harness_is_answered_in_its_own_shape() {
        let claude: Value = serde_json::from_str(&printed(Some("on screen"), Harness::Claude).unwrap()).unwrap();
        assert_eq!(claude["hookSpecificOutput"]["additionalContext"], "on screen");
        assert!(printed(None, Harness::Claude).is_none());
        let agents: Value = serde_json::from_str(&printed(Some("on screen"), Harness::Agents).unwrap()).unwrap();
        assert_eq!(agents["injectSteps"][0]["ephemeralMessage"], "on screen");
        assert_eq!(printed(None, Harness::Agents).as_deref(), Some("{}"));
    }

    #[test]
    fn each_harness_names_the_session_folder_and_file_in_its_own_place() {
        let claude = json!({ "session_id": "s1", "tool_input": { "file_path": "/a.png" }, "workspacePaths": ["/not/used"] });
        assert_eq!(session(&claude, Harness::Claude), "s1");
        assert_eq!(file_read(&claude, Harness::Claude), Some("/a.png"));
        assert!(workspace(&claude, Harness::Claude).is_none());
        let agents = json!({ "conversationId": "c1", "workspacePaths": ["/soul"], "toolCall": { "args": { "AbsolutePath": "/b.png" } } });
        assert_eq!(session(&agents, Harness::Agents), "c1");
        assert_eq!(file_read(&agents, Harness::Agents), Some("/b.png"));
        assert_eq!(workspace(&agents, Harness::Agents), Some("/soul"));
        assert_eq!(session(&json!({}), Harness::Agents), "none");
        assert_eq!(file_read(&json!({ "toolCall": { "name": "read_file", "args": { "Path": "/c.png" } } }), Harness::Agents), Some("/c.png"));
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

//! Which ids are souls with a key on this machine, from git-lex's public
//! `agents.json` in the identity folder tessera resolves:
//! `~/.config/subtexture/identity/`, else `~/.lex/identity/` (Syrinx's `/squad` also lists
//! non-souls). Read on every call so new souls appear without a restart;
//! an unreadable file is an error, never "nobody is bound".

use serde_json::Value;
use std::collections::HashMap;
use std::path::PathBuf;

pub fn file() -> PathBuf {
    match tessera::SubtexturePaths::from_env() {
        Ok(p) => p.identity_dir().join("agents.json"),
        Err(_) => PathBuf::from(".lex/identity/agents.json"),
    }
}

/// First commit (40 hex) to the name git-lex lists it under.
pub fn bound() -> Result<HashMap<String, String>, String> {
    let path = file();
    let text = std::fs::read_to_string(&path).map_err(|e| format!("could not read {}: {e}", path.display()))?;
    parse(&text).ok_or_else(|| format!("{} is not the list this server expects", path.display()))
}

/// The soul named by the last part of a token's address (40-hex first commit
/// or username), as (first commit, name). Ok(None): no such soul; Err: the
/// list could not be read.
pub fn find(last: &str) -> Result<Option<(String, String)>, String> {
    let path = file();
    let text = std::fs::read_to_string(&path).map_err(|e| format!("could not read {}: {e}", path.display()))?;
    find_in(&text, last).ok_or_else(|| format!("{} is not the list this server expects", path.display()))
}

/// The one bound soul whose first commit starts with these hex characters,
/// or whose username this is. Ok(None) when none does, or more than one.
pub fn resolve(id: &str) -> Result<Option<String>, String> {
    let list = bound()?;
    if let Some((genesis, _)) = find(id)? {
        return Ok(Some(genesis));
    }
    let id = id.to_ascii_lowercase();
    let mut hits = list.keys().filter(|g| g.starts_with(&id));
    Ok(match (hits.next(), hits.next()) {
        (Some(g), None) => Some(g.clone()),
        _ => None,
    })
}

/// First commit to username, for the souls that have one.
pub fn usernames() -> Result<HashMap<String, String>, String> {
    let path = file();
    let text = std::fs::read_to_string(&path).map_err(|e| format!("could not read {}: {e}", path.display()))?;
    let v: Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut out = HashMap::new();
    for a in v.get("agents").and_then(|a| a.as_array()).into_iter().flatten() {
        if let (Some(g), Some(u)) = (a.get("genesis").and_then(|g| g.as_str()), a.get("username").and_then(|u| u.as_str())) {
            out.insert(g.to_string(), u.to_string());
        }
    }
    Ok(out)
}

/// Genesis to squad, for each bound soul. Stores are named `{squad}/{username}`.
pub fn squads() -> Result<HashMap<String, String>, String> {
    let path = file();
    let text = std::fs::read_to_string(&path).map_err(|e| format!("could not read {}: {e}", path.display()))?;
    let v: Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut out = HashMap::new();
    for a in v.get("agents").and_then(|a| a.as_array()).into_iter().flatten() {
        if let (Some(g), Some(q)) = (a.get("genesis").and_then(|g| g.as_str()), a.get("squad").and_then(|u| u.as_str())) {
            out.insert(g.to_string(), q.to_string());
        }
    }
    Ok(out)
}

/// git-lex's username shape: lowercase letters and digits in groups joined by
/// single dashes. Checked before an address-bar name is looked up.
pub fn username_shaped(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && s.split('-').all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()))
}

fn find_in(text: &str, last: &str) -> Option<Option<(String, String)>> {
    let v: Value = serde_json::from_str(text).ok()?;
    if last.is_empty() {
        return Some(None);
    }
    for a in v.get("agents")?.as_array()? {
        let genesis = a.get("genesis")?.as_str()?;
        let username = a.get("username").and_then(|n| n.as_str());
        if genesis == last || username == Some(last) {
            let name = username.or_else(|| a.get("name").and_then(|n| n.as_str())).unwrap_or("");
            return Some(Some((genesis.to_string(), name.to_string())));
        }
    }
    Some(None)
}

fn parse(text: &str) -> Option<HashMap<String, String>> {
    let v: Value = serde_json::from_str(text).ok()?;
    let mut out = HashMap::new();
    for a in v.get("agents")?.as_array()? {
        let genesis = a.get("genesis")?.as_str()?;
        let name = a.get("name").and_then(|n| n.as_str()).unwrap_or("");
        out.insert(genesis.to_string(), name.to_string());
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_username_is_letters_digits_and_single_dashes() {
        assert!(username_shaped("s0ul0n3"));
        assert!(username_shaped("w4r3z-lex"));
        assert!(!username_shaped("a--b"));
        assert!(!username_shaped("-a"));
        assert!(!username_shaped("A"));
        assert!(!username_shaped("a/../b"));
        assert!(!username_shaped(""));
    }

    #[test]
    fn reads_the_list_and_refuses_another_shape() {
        let m = parse(r#"{"agents":[{"genesis":"0123456789abcdef0123456789abcdef01234567","name":"s0ul0n3","public_key":"x"}]}"#).unwrap();
        assert_eq!(m["0123456789abcdef0123456789abcdef01234567"], "s0ul0n3");
        assert!(parse(r#"{"keys":[]}"#).is_none());
        assert!(parse("not json").is_none());
    }

    #[test]
    fn a_soul_is_found_by_first_commit_or_username_and_never_by_display_name() {
        let list = r#"{"agents":[
            {"genesis":"0123456789abcdef0123456789abcdef01234567","name":"s0ul0n3","username":"s0ul0n3"},
            {"genesis":"fedcba9876543210fedcba9876543210fedcba98","name":"s0ultw0"}]}"#;
        let me = ("0123456789abcdef0123456789abcdef01234567".to_string(), "s0ul0n3".to_string());
        assert_eq!(find_in(list, "s0ul0n3"), Some(Some(me.clone())));
        assert_eq!(find_in(list, "0123456789abcdef0123456789abcdef01234567"), Some(Some(me)));
        // A display name is not an identity: two repos have shared one before.
        assert_eq!(find_in(list, "s0ultw0"), Some(None));
        assert_eq!(find_in(list, ""), Some(None));
        assert!(find_in("not json", "x").is_none());
    }
}

//! Who is calling, checked before anything is answered: copia's token reads
//! every store, so callers must prove who they are. The person: a cookie holding
//! the secret in a 0600 file (`copia-app --enter`); sees every store. A soul: its
//! git-lex Bearer token, checked with tessera and forwarded unchanged; sees only
//! its own store. Anyone else, or a token signed by another service: 401.

use crate::souls;
use std::io::{Read, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const COOKIE: &str = "copia_app";

#[derive(Clone, Debug, PartialEq)]
pub enum Caller {
    /// The person this machine belongs to, through their browser.
    Person,
    /// A soul, proven by its own token. `token` goes onward unchanged.
    Soul { genesis: String, name: String, token: String },
}

impl Caller {
    /// May this caller see the store of the squaddie with this first commit?
    /// Every route asks this.
    pub fn may_see(&self, genesis: &str) -> bool {
        match self {
            Caller::Person => true,
            Caller::Soul { genesis: mine, .. } => mine == genesis,
        }
    }

    /// The token to send onward in place of copia's own, if any.
    pub fn onward(&self) -> Option<&str> {
        match self {
            Caller::Person => None,
            Caller::Soul { token, .. } => Some(token),
        }
    }
}

pub struct Callers {
    secret: String,
    secret_file: PathBuf,
    /// git-lex's key list, via tessera, which re-reads keys and grants itself.
    keys: tessera::HostKeys,
}

/// `~/.config/copia/app_secret`, beside the machine config.
pub fn secret_file() -> PathBuf {
    let base = std::env::var("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".into())).join(".config"));
    base.join("copia").join("app_secret")
}

impl Callers {
    /// Read the secret, or make one. A file readable by others is replaced.
    pub fn open(file: &Path) -> Result<Self, String> {
        let secret = match read_secret(file) {
            Some(s) => s,
            None => make_secret(file)?,
        };
        let keys = tessera::HostKeys::new(souls::file().with_file_name("jwks.json"));
        Ok(Callers { secret, secret_file: file.to_path_buf(), keys })
    }

    /// The secret, for the `--enter` URL only; never printed or logged.
    pub fn secret(&self) -> &str {
        &self.secret
    }

    pub fn secret_file(&self) -> &Path {
        &self.secret_file
    }

    /// Is this the person's secret? Constant-time comparison.
    pub fn is_secret(&self, offered: &str) -> bool {
        let (a, b) = (self.secret.as_bytes(), offered.as_bytes());
        if a.len() != b.len() {
            return false;
        }
        a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
    }

    /// The cookie to set once the secret has been shown.
    pub fn cookie(&self) -> String {
        format!("{COOKIE}={}; HttpOnly; SameSite=Strict; Path=/; Max-Age=2592000", self.secret)
    }

    /// Who a request is from, given its Cookie and Authorization headers.
    pub fn who(&self, cookie: Option<&str>, authorization: Option<&str>) -> Result<Caller, String> {
        // A token, when sent, decides, so a soul's request is never answered
        // as the person because a cookie came along too.
        if let Some(auth) = authorization {
            let token = auth
                .strip_prefix("Bearer ")
                .or_else(|| auth.strip_prefix("bearer "))
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .ok_or("the Authorization header is not a Bearer token")?;
            return self.soul(token);
        }
        match cookie.and_then(|c| cookie_value(c, COOKIE)) {
            Some(v) if self.is_secret(v) => Ok(Caller::Person),
            Some(_) => Err("this browser's pass is no longer good; run `copia-app --enter` again".into()),
            None => Err("no pass and no token; a person runs `copia-app --enter`, a soul sends its git-lex token".into()),
        }
    }

    fn soul(&self, token: &str) -> Result<Caller, String> {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let known = self.keys.verify_token(token, now).map_err(|e| e.0)?;
        judge(&known, token)
    }
}

/// Turn a checked token into a caller, or a refusal.
fn judge(known: &tessera::Caller, token: &str) -> Result<Caller, String> {
    if let Some(actor) = &known.actor {
        return Err(format!("this token was signed by the service \"{actor}\"; copia takes a soul's own token"));
    }
    let name = known.username.clone().unwrap_or_else(|| known.genesis.chars().take(8).collect());
    Ok(Caller::Soul { genesis: known.genesis.clone(), name, token: token.to_string() })
}

/// One cookie's value out of a Cookie header.
fn cookie_value<'a>(header: &'a str, name: &str) -> Option<&'a str> {
    header.split(';').filter_map(|p| p.trim().split_once('=')).find(|(k, _)| *k == name).map(|(_, v)| v)
}

fn well_formed(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn read_secret(file: &Path) -> Option<String> {
    let meta = std::fs::metadata(file).ok()?;
    if meta.permissions().mode() & 0o077 != 0 {
        return None;
    }
    let s = std::fs::read_to_string(file).ok()?.trim().to_string();
    well_formed(&s).then_some(s)
}

fn make_secret(file: &Path) -> Result<String, String> {
    let mut bytes = [0u8; 32];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .map_err(|e| format!("could not read random bytes: {e}"))?;
    let secret: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("could not make {}: {e}", dir.display()))?;
    }
    let _ = std::fs::remove_file(file);
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(file)
        .map_err(|e| format!("could not write {}: {e}", file.display()))?;
    f.write_all(secret.as_bytes()).map_err(|e| format!("could not write {}: {e}", file.display()))?;
    Ok(secret)
}

/// Is the Host header this server's own address? Refusing others blocks DNS
/// rebinding from other sites.
pub fn own_host(host: Option<&str>, port: u16) -> bool {
    matches!(host, Some(h) if h == format!("127.0.0.1:{port}") || h == format!("localhost:{port}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    
    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("copia-app-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d.join("app_secret")
    }

    #[test]
    fn the_secret_is_made_private_and_kept_across_starts() {
        let f = tmp("kept");
        let a = Callers::open(&f).unwrap();
        assert_eq!(std::fs::metadata(&f).unwrap().permissions().mode() & 0o777, 0o600);
        let b = Callers::open(&f).unwrap();
        assert!(b.is_secret(&a.secret));
        assert!(!b.is_secret(""));
        assert!(!b.is_secret(&"0".repeat(64)));
    }

    #[test]
    fn a_secret_others_could_read_is_replaced() {
        let f = tmp("loose");
        let old = Callers::open(&f).unwrap().secret;
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o644)).unwrap();
        let new = Callers::open(&f).unwrap();
        assert!(!new.is_secret(&old));
        assert_eq!(std::fs::metadata(&f).unwrap().permissions().mode() & 0o777, 0o600);
    }

    #[test]
    fn no_pass_and_a_wrong_pass_are_both_refused() {
        let c = Callers::open(&tmp("who")).unwrap();
        assert!(c.who(None, None).is_err());
        assert!(c.who(Some("copia_app=nope"), None).is_err());
        assert!(c.who(Some("other=1"), None).is_err());
        let good = format!("a=b; {COOKIE}={}", c.secret);
        assert_eq!(c.who(Some(&good), None), Ok(Caller::Person));
    }

    #[test]
    fn a_token_decides_even_when_a_good_cookie_rides_along() {
        let c = Callers::open(&tmp("both")).unwrap();
        let good = format!("{COOKIE}={}", c.secret);
        // Not a token at all: refused, and not answered as the person.
        assert!(c.who(Some(&good), Some("Bearer not-a-token")).is_err());
        assert!(c.who(Some(&good), Some("Basic abc")).is_err());
    }

    #[test]
    fn a_service_token_is_refused() {
        let known = tessera::Caller {
            subject: "https://repolex.ai/7r1pl3f0rc3/goodlux/soul/Soul/goodlux".into(),
            genesis: "4d2437304347fdb68873e076f8909a035e01c4c5".into(),
            username: Some("goodlux".into()),
            squad: Some("7r1pl3f0rc3".into()),
            actor: Some("subtexture-ui".into()),
            scope: None,
            expires: 0,
        };
        assert!(judge(&known, "t").unwrap_err().contains("subtexture-ui"));
    }

    #[test]
    fn a_soul_sees_itself_and_the_person_sees_all() {
        let me = Caller::Soul { genesis: "aa".into(), name: "x".into(), token: "t".into() };
        assert!(me.may_see("aa"));
        assert!(!me.may_see("bb"));
        assert!(Caller::Person.may_see("bb"));
        assert_eq!(me.onward(), Some("t"));
        assert_eq!(Caller::Person.onward(), None);
    }

    #[test]
    fn only_this_servers_own_address_is_a_host() {
        assert!(own_host(Some("127.0.0.1:8882"), 8882));
        assert!(own_host(Some("localhost:8882"), 8882));
        assert!(!own_host(Some("evil.example:8882"), 8882));
        assert!(!own_host(Some("127.0.0.1:8881"), 8882));
        assert!(!own_host(None, 8882));
    }
}

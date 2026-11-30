//! copia's service token from `git lex identity token --service copia`, carrying
//! the person's grant (subtexture/docs/git-lex/2026_11_17_SERVICE_IDENTITY_AND_GRANTS.md).
//! Copied from subtexture-ui src/shared/identity.rs (w3bl0rd); keep in step.
//! No token means no Authorization header. Re-asked every few minutes so a revoke
//! takes effect; never falls back to the owner's token. Souls send their own.

use std::time::{Duration, Instant};
use tokio::sync::Mutex;

/// The name this server is granted under.
pub const SERVICE: &str = "copia";

/// How long an answer is kept, token or not. Well under the token's 12-hour life.
const KEEP: Duration = Duration::from_secs(300);
/// How long git-lex may take to answer before the server gives up asking.
const WAIT: Duration = Duration::from_secs(10);

pub struct ServiceToken {
    cmd: Vec<String>,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    token: Option<String>,
    asked: Option<Instant>,
    /// Why there is no token, from git-lex; logged on change, shown on the page.
    why_not: Option<String>,
}

impl ServiceToken {
    /// The one the server uses: asks git-lex for copia's token.
    pub fn from_git_lex() -> Self {
        Self::with_command(["git", "lex", "identity", "token", "--service", SERVICE])
    }

    pub fn with_command<const N: usize>(cmd: [&str; N]) -> Self {
        ServiceToken { cmd: cmd.iter().map(|s| s.to_string()).collect(), state: Mutex::new(State::default()) }
    }

    /// The token to send, or None to send no header.
    pub async fn get(&self) -> Option<String> {
        let mut s = self.state.lock().await;
        if s.asked.is_none_or(|t| t.elapsed() >= KEEP) {
            self.ask(&mut s).await;
        }
        s.token.clone()
    }

    /// A daemon refused the token: ask git-lex again now.
    pub async fn refused(&self) -> Option<String> {
        let mut s = self.state.lock().await;
        self.ask(&mut s).await;
        s.token.clone()
    }

    /// A daemon refused a token fresh from git-lex as well: stop sending one
    /// for a while rather than have every call refused, and say why.
    pub async fn distrust(&self, why: String) {
        let mut s = self.state.lock().await;
        if s.why_not.as_deref() != Some(why.as_str()) {
            eprintln!("identity: sending none to the daemons ({why})");
        }
        s.token = None;
        s.why_not = Some(why);
        s.asked = Some(Instant::now());
    }

    /// Why there is no token, or None when there is one.
    pub async fn why_not(&self) -> Option<String> {
        self.state.lock().await.why_not.clone()
    }

    async fn ask(&self, s: &mut State) {
        let (token, why) = match run(&self.cmd).await {
            Ok(t) => (Some(t), None),
            Err(why) => (None, Some(why)),
        };
        if why != s.why_not {
            match &why {
                Some(w) => eprintln!("identity: sending none to the daemons ({w})"),
                None => eprintln!("identity: sending copia's token to the daemons"),
            }
        }
        s.token = token;
        s.why_not = why;
        s.asked = Some(Instant::now());
    }
}

/// Run the command; Ok(token) only on exit 0 with a non-empty first line.
async fn run(cmd: &[String]) -> Result<String, String> {
    let (prog, args) = cmd.split_first().ok_or("no command")?;
    let out = tokio::time::timeout(
        WAIT,
        tokio::process::Command::new(prog).args(args).stdin(std::process::Stdio::null()).kill_on_drop(true).output(),
    )
    .await
    .map_err(|_| format!("{prog} did not answer within {} s", WAIT.as_secs()))?
    .map_err(|e| format!("could not run {prog}: {e}"))?;
    decide(out.status.success(), &out.stdout, &out.stderr)
}

fn decide(ok: bool, stdout: &[u8], stderr: &[u8]) -> Result<String, String> {
    let token = String::from_utf8_lossy(stdout).lines().next().unwrap_or("").trim().to_string();
    if ok && !token.is_empty() {
        return Ok(token);
    }
    let first = String::from_utf8_lossy(stderr).lines().next().unwrap_or("").trim().to_string();
    Err(if first.is_empty() { "no token and no reason given".into() } else { first })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_clean_success_is_a_token() {
        assert_eq!(decide(true, b"eyJ.a.b\n", b""), Ok("eyJ.a.b".into()));
        assert!(decide(true, b"", b"").is_err());
        assert_eq!(
            decide(false, b"", b"fatal: this is the Claude Code session (started in /x).\nmore"),
            Err("fatal: this is the Claude Code session (started in /x).".into())
        );
        // Something on stdout is not a token unless the command succeeded.
        assert!(decide(false, b"eyJ.a.b\n", b"No owner is recorded").is_err());
    }

    #[tokio::test]
    async fn a_missing_program_means_no_token() {
        let o = ServiceToken::with_command(["/nonexistent/git-lex-for-test"]);
        assert_eq!(o.get().await, None);
        assert!(o.why_not().await.unwrap().starts_with("could not run"));
    }
}

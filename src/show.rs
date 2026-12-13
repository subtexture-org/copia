//! Shared-screen commands run from a soul's session (`show`, `screen`,
//! `place`, ...). Identity and token come from git-lex. Document text is read
//! here and sent; the CoPIA server never opens a file in a soul's repo.

use clap::Subcommand;
use serde_json::{Value, json};
use std::io::Read;
use std::path::PathBuf;

// Help text: the first paragraph of each doc comment is the `-h` line;
// `--help` prints the whole comment.
#[derive(Subcommand, Debug)]
pub enum Act {
    /// Put something on your screen: a document, a flowchart, a picture.
    ///
    /// Opens a new panel on the screen you share with the person. It prints
    /// the panel's id, which place, focus and close take.
    Show {
        /// What kind of panel: markdown, mermaid, text, image, video, gallery, phantasm, phantasm2, wordmatch, topology or set.
        ///
        /// markdown, mermaid and text show a document you give. image and
        /// video show one Pan picture or clip. set shows one set of pictures
        /// by its name. gallery, phantasm, phantasm2 and wordmatch take
        /// nothing: they show live views of your pictures and conversation.
        kind: String,
        /// The picture's Pan id, or the set's name. Leave out for documents.
        ///
        /// For image and video: the Pan id, bare or as <pan/Image/id>. For
        /// set: the set's name. For markdown, mermaid and text, give the
        /// text with --file or on standard input instead.
        value: Option<String>,
        /// Read the document's text from this file.
        ///
        /// The file is read here and its text sent; the CoPIA server never
        /// opens a file in your repo.
        #[arg(long, short)]
        file: Option<PathBuf>,
        /// The panel's title. Defaults to the file's name.
        #[arg(long, short)]
        title: Option<String>,
    },
    /// List what is open on your screen, so you know what the person sees.
    ///
    /// First whether sharing is on and what is in focus, then one line per
    /// panel, top panel first: its id, kind, title, place, size and who
    /// opened it.
    Screen,
    /// Move or resize a panel, and bring it to the front.
    ///
    /// Give only what changes; with no numbers it just comes to the front.
    /// Positions and sizes are in pixels of the shared screen.
    Place {
        /// The panel's id, as show or screen printed it.
        panel: String,
        /// Left edge, in pixels from the left of the screen.
        #[arg(long)]
        x: Option<f64>,
        /// Top edge, in pixels from the top.
        #[arg(long)]
        y: Option<f64>,
        /// Width in pixels.
        #[arg(long)]
        w: Option<f64>,
        /// Height in pixels.
        #[arg(long)]
        h: Option<f64>,
    },
    /// Put a Pan picture in front of the person and mark it as what you are both looking at.
    ///
    /// Opens the picture in a panel and sets the focus on it, in one step.
    Go {
        /// The Pan picture id.
        id: String,
        /// The panel's title. Defaults to the picture's id.
        #[arg(long, short)]
        title: Option<String>,
    },
    /// Mark what you are looking at: a picture, a panel, or both.
    ///
    /// The person sees the mark, so they know what you mean by "this one".
    /// With --clear, nothing is marked.
    Focus {
        /// A Pan picture id.
        media: Option<String>,
        /// The panel it is in.
        #[arg(long)]
        panel: Option<String>,
        /// Mark nothing: take the current mark away.
        #[arg(long)]
        clear: bool,
    },
    /// Close one panel by id, or every panel with --all.
    Close {
        /// The panel's id, as show or screen printed it.
        panel: Option<String>,
        /// Close every panel on the screen.
        #[arg(long)]
        all: bool,
    },
}

pub async fn run(act: &Act, port: u16) -> i32 {
    match go(act, port).await {
        Ok(line) => {
            println!("{line}");
            0
        }
        Err(why) => {
            eprintln!("{}: {why}", std::env::args().next().as_deref().and_then(|a| a.rsplit('/').next()).unwrap_or("cosee"));
            1
        }
    }
}

async fn go(act: &Act, port: u16) -> Result<String, String> {
    let (soul, token) = me().await?;
    let base = format!("http://127.0.0.1:{port}/api/squad/{soul}/screen");
    let http = reqwest::Client::new();
    let send = |req: reqwest::RequestBuilder| async {
        let r = req.bearer_auth(&token).send().await.map_err(|e| format!("CoPIA on port {port} did not answer: {e}"))?;
        let code = r.status();
        let body: Value = r.json().await.unwrap_or(Value::Null);
        if code.is_success() {
            Ok(body)
        } else {
            Err(body.get("error").and_then(|e| e.as_str()).map(str::to_string).unwrap_or_else(|| format!("CoPIA answered {code}")))
        }
    };
    match act {
        Act::Show { kind, value, file, title } => {
            let body = match (kind.as_str(), value, file) {
                ("gallery" | "phantasm" | "phantasm2" | "wordmatch", _, _) => String::new(),
                ("image" | "video", Some(id), _) => pan_id(id),
                ("image" | "video", None, _) => return Err(format!("show {kind} needs the Pan id")),
                ("set", Some(id), _) => pan_id(id),
                ("set", None, _) => return Err("show set needs the set's name".into()),
                (_, _, Some(f)) => std::fs::read_to_string(f).map_err(|e| format!("could not read {}: {e}", f.display()))?,
                (_, Some(text), None) => text.clone(),
                (_, None, None) => {
                    let mut s = String::new();
                    std::io::stdin().read_to_string(&mut s).map_err(|e| format!("could not read standard input: {e}"))?;
                    s
                }
            };
            let title = title.clone().or_else(|| file.as_ref().and_then(|f| f.file_name()).map(|n| n.to_string_lossy().into_owned())).unwrap_or_default();
            let p = send(http.post(&base).json(&json!({ "kind": kind, "title": title, "body": body }))).await?;
            Ok(format!("on screen: {} \"{}\" ({})", text(&p, "id"), text(&p, "title"), text(&p, "kind")))
        }
        Act::Screen => {
            let s = send(http.get(&base)).await?;
            let panels = s.get("panels").and_then(|p| p.as_array()).cloned().unwrap_or_default();
            let mut out = vec![if s.get("coview").and_then(|c| c.as_bool()).unwrap_or(false) {
                "sharing is on: you are told what is on this screen when the person writes to you".to_string()
            } else {
                "sharing is off: the person has not let you be told what is on this screen".to_string()
            }];
            match s.get("focus").filter(|f| !f.is_null()) {
                Some(f) => out.push(format!(
                    "focus: {}{} (by {})",
                    if text(f, "media").is_empty() { String::new() } else { format!("<pan/Image/{}> ", text(f, "media")) },
                    if text(f, "panel").is_empty() { String::new() } else { format!("in panel {}", text(f, "panel")) },
                    text(f, "by")
                )),
                None => out.push("focus: none".into()),
            }
            if panels.is_empty() {
                out.push("nothing is open on your screen".into());
                return Ok(out.join("\n"));
            }
            // Last in the list is on top.
            out.extend(panels
                .iter()
                .rev()
                .map(|p| {
                    format!(
                        "{}  {}  \"{}\"  at {},{}  size {}x{}  opened by {}",
                        text(p, "id"),
                        text(p, "kind"),
                        text(p, "title"),
                        num(p, "x"),
                        num(p, "y"),
                        num(p, "w"),
                        num(p, "h"),
                        text(p, "by")
                    )
                })
                .collect::<Vec<_>>());
            Ok(out.join("\n"))
        }
        Act::Go { id, title } => {
            let id = &pan_id(id);
            let p = send(http.post(&base).json(&json!({ "kind": "image", "title": title.clone().unwrap_or_else(|| id.clone()), "body": id }))).await?;
            send(http.put(format!("{base}/focus")).json(&json!({ "media": id, "panel": text(&p, "id") }))).await?;
            Ok(format!("on screen and in focus: {} <pan/Image/{id}>", text(&p, "id")))
        }
        Act::Focus { clear: true, .. } => {
            send(http.put(format!("{base}/focus")).json(&json!({}))).await?;
            Ok("focus cleared".into())
        }
        Act::Focus { media, panel, .. } => {
            if media.is_none() && panel.is_none() {
                return Err("focus needs a picture id, --panel, or --clear".into());
            }
            send(http.put(format!("{base}/focus")).json(&json!({ "media": media, "panel": panel }))).await?;
            Ok("focus set".into())
        }
        Act::Place { panel, x, y, w, h } => {
            let s = send(http.get(&base)).await?;
            let now = s
                .get("panels")
                .and_then(|p| p.as_array())
                .and_then(|a| a.iter().find(|p| text(p, "id") == panel))
                .cloned()
                .ok_or_else(|| format!("no panel {panel} on your screen; `screen` lists them"))?;
            let at = json!({
                "x": x.unwrap_or(num(&now, "x")),
                "y": y.unwrap_or(num(&now, "y")),
                "w": w.unwrap_or(num(&now, "w")),
                "h": h.unwrap_or(num(&now, "h")),
            });
            send(http.put(format!("{base}/{panel}")).json(&at)).await?;
            Ok(format!("{panel} in front, at {},{} size {}x{}", at["x"], at["y"], at["w"], at["h"]))
        }
        Act::Close { all: true, .. } => {
            let r = send(http.delete(&base)).await?;
            Ok(format!("closed {}", r.get("closed").and_then(|n| n.as_u64()).unwrap_or(0)))
        }
        Act::Close { panel: Some(id), .. } => {
            send(http.delete(format!("{base}/{id}"))).await?;
            Ok(format!("closed {id}"))
        }
        Act::Close { panel: None, all: false } => Err("close needs a panel id, or --all".into()),
    }
}

/// A Pan id as people write it: bare, `<pan/Image/id>`, or a full address.
/// The id is the last part.
pub fn pan_id(given: &str) -> String {
    given.trim().trim_start_matches('<').trim_end_matches('>').rsplit('/').next().unwrap_or("").to_string()
}

fn num(v: &Value, key: &str) -> f64 {
    v.get(key).and_then(|n| n.as_f64()).unwrap_or(0.0).round()
}

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(|s| s.as_str()).unwrap_or("")
}

/// The folder of this session's soul, as git-lex names it.
#[allow(dead_code)]
pub async fn folder() -> Result<PathBuf, String> {
    let show = git_lex(&["identity", "show"]).await?;
    show.lines()
        .find_map(|l| l.strip_prefix("folder").map(str::trim).filter(|v| v.starts_with('/')))
        .map(PathBuf::from)
        .ok_or_else(|| "git lex identity show named no folder for this session".to_string())
}

/// This session's soul (40 hex) and its token, both from git-lex.
pub async fn me() -> Result<(String, String), String> {
    let show = git_lex(&["identity", "show"]).await?;
    let soul = show
        .lines()
        .find_map(|l| l.strip_prefix("id").map(str::trim).filter(|v| v.len() == 40 && v.bytes().all(|b| b.is_ascii_hexdigit())))
        .ok_or("git lex identity show named no soul for this session")?
        .to_string();
    let token = git_lex(&["identity", "token"]).await?.lines().next().unwrap_or("").trim().to_string();
    if token.is_empty() {
        return Err("git lex identity token printed nothing".into());
    }
    Ok((soul, token))
}

async fn git_lex(args: &[&str]) -> Result<String, String> {
    let out = tokio::process::Command::new("git")
        .arg("lex")
        .args(args)
        .stdin(std::process::Stdio::null())
        .output()
        .await
        .map_err(|e| format!("could not run git lex: {e}"))?;
    if !out.status.success() {
        let why = String::from_utf8_lossy(&out.stderr).lines().next().unwrap_or("").trim().to_string();
        return Err(format!("git lex {} failed: {why}", args.join(" ")));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

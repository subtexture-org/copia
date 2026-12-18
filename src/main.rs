//! copia-app: the CoPIA server for every soul on this machine, one tab per squaddie.
//! Reads facts only from Syrinx (`syrinx.rs`), acting for the person who granted
//! it (`identity.rs`). This file serves the page and its `/api` routes; the
//! browser talks only to this server, never to a daemon.

mod callers;
mod phantasm;
#[allow(dead_code)]
mod places;
mod topology;
mod turns;
mod wordmatch;
mod gallery;
mod identity;
mod pand;
mod screen;
mod show;
mod souls;
mod syrinx;
mod tee;

use axum::{
    Extension, Json, Router,
    extract::{Path as AxPath, Query, Request, State},
    http::{HeaderMap, StatusCode, header},
    middleware::{self, Next},
    response::{Html, IntoResponse, Redirect, Response},
    routing::{get, put},
};
use callers::Caller;
use clap::Parser;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Parser, Debug)]
#[command(name = "copia-app", about = "CoPIA: one window per squaddie, read through Syrinx", version)]
struct Args {
    /// Port for CoPIA itself. The default is [ports] copia in the stack's
    /// shared config.toml, else 8401.
    #[arg(long, default_value_t = places::port("copia", 8401))]
    port: u16,

    /// Where Syrinx listens. The default port is [ports] syrinx, else 7400.
    #[arg(long, default_value_t = places::local("syrinx", syrinx::DEFAULT_PORT))]
    syrinx: String,

    /// Where pand listens. Asked for picture files only. The default port is
    /// [ports] pan, else 7403.
    #[arg(long, default_value_t = places::local("pan", pand::DEFAULT_PORT))]
    pand: String,

    /// Do not open a browser tab on startup.
    #[arg(long)]
    no_open: bool,

    /// Open the browser on a running CoPIA and log it in with the secret from
    /// its 0600 file. Starts no server.
    #[arg(long)]
    enter: bool,

    /// For a soul's session: show something on its screen, or read it.
    /// Needs a running CoPIA.
    #[command(subcommand)]
    act: Option<show::Act>,

    /// Serve the page from this build directory, re-read on every request,
    /// in place of the page compiled into this program. For work on the page.
    #[arg(long)]
    web: Option<PathBuf>,
}

struct Shell {
    syrinx: syrinx::Syrinx,
    identity: Arc<identity::ServiceToken>,
    callers: callers::Callers,
    gallery: gallery::Gallery,
    phantasm: phantasm::Phantasm,
    turns: turns::Turns,
    wordmatch: wordmatch::WordMatch,
    screens: screen::Screens,
    ledger: tee::Ledger,
    pand: pand::Pand,
    topology: topology::Topologies,
    port: u16,
    /// Set by --web; without it the compiled-in page is served.
    web_dir: Option<PathBuf>,
    started: std::time::Instant,
    auth_mode: LiveAuthMode,
}

type S = State<Arc<Shell>>;

#[tokio::main]
async fn main() {
    let args = Args::parse();
    if let Some(act) = &args.act {
        std::process::exit(show::run(act, args.port).await);
    }
    let identity = Arc::new(identity::ServiceToken::from_git_lex());
    let kept = places::secret_file().and_then(|secret| Ok((secret, places::screens_file()?)));
    let (secret_file, screens_file) = match kept {
        Ok(files) => files,
        Err(e) => {
            eprintln!("copia-app: {e}");
            std::process::exit(1);
        }
    };
    let callers = match callers::Callers::open(&secret_file) {
        Ok(c) => c,
        Err(e) => {
            // No secret means no way to tell the person from anyone else.
            eprintln!("copia-app: {e}");
            std::process::exit(1);
        }
    };
    let addr = format!("127.0.0.1:{}", args.port);
    if args.enter {
        let _ = open::that_detached(format!("http://{addr}/enter?key={}", callers.secret()));
        println!("Opened CoPIA at http://{addr} in the browser.");
        return;
    }
    let shell = Arc::new(Shell {
        syrinx: syrinx::Syrinx::new(&args.syrinx, Arc::clone(&identity)),
        identity: Arc::clone(&identity),
        callers,
        gallery: gallery::Gallery::default(),
        phantasm: phantasm::Phantasm::default(),
        turns: turns::Turns::default(),
        wordmatch: wordmatch::WordMatch::default(),
        ledger: tee::Ledger::default(),
        screens: screen::Screens::kept_in(screens_file),
        pand: pand::Pand::new(&args.pand, Arc::clone(&identity)),
        topology: topology::Topologies::default(),
        port: args.port,
        web_dir: args.web.clone(),
        started: std::time::Instant::now(),
        auth_mode: LiveAuthMode::default(),
    });

    // Everything behind `checked` needs a known caller. Two routes are in
    // front of it: `/enter`, how the person's browser becomes known, and
    // `/copia/health`, which says only that this server is up.
    let app = Router::new()
        .route("/", get(index))
        .route("/api/status", get(api_status))
        .route("/api/squad", get(api_squad))
        .route("/api/squad/{id}", get(api_squaddie))
        .route("/api/squad/{id}/screen", get(api_screen).post(api_screen_open).delete(api_screen_clear))
        .route("/api/squad/{id}/screen/focus", put(api_focus))
        .route("/api/squad/{id}/screen/coview", put(api_coview))
        .route("/api/squad/{id}/tee", get(api_tee))
        .route("/api/squad/{id}/tee/context", get(api_tee_context))
        .route("/api/squad/{id}/tee/event", axum::routing::post(api_tee_event))
        .route("/api/squad/{id}/screen/{panel}", put(api_screen_place).delete(api_screen_close))
        .route("/api/squad/{id}/images", get(api_images))
        .route("/api/squad/{id}/phantasm", get(api_phantasm))
        .route("/api/squad/{id}/turns", get(api_turns))
        .route("/api/squad/{id}/wordmatch", get(api_wordmatch))
        .route("/api/squad/{id}/topology", get(api_topology))
        .route("/api/squad/{id}/set/{set}", get(api_set))
        .route("/api/squad/{id}/thumb/{image}", get(api_thumb))
        .route("/api/squad/{id}/media/{image}", get(api_media))
        .route("/{*asset}", get(static_asset))
        .layer(middleware::from_fn_with_state(Arc::clone(&shell), checked))
        .route("/enter", get(enter))
        .route("/copia/health", get(health))
        .layer(middleware::from_fn_with_state(Arc::clone(&shell), own_host))
        .with_state(Arc::clone(&shell));

    // Fixed port, and it fails loudly if taken.
    let listener = match tokio::net::TcpListener::bind(&addr).await {
        Ok(l) => l,
        Err(e) => {
            eprintln!("copia-app: could not bind {addr}: {e}");
            eprintln!("Something already holds port {}. Stop it, or pass --port.", args.port);
            std::process::exit(1);
        }
    };
    let url = format!("http://{addr}");
    println!("copia-app listening on {url}");
    match &args.web {
        Some(dir) => println!("Page served from {}, re-read on every request", dir.display()),
        None => println!("Page served from this program (pass --web <dir> to serve a build directory)"),
    }
    println!("Syrinx {}", args.syrinx);
    println!("Callers are checked. A person gets in with: copia-app --enter");
    println!("(the secret is in {}, never printed)", shell.callers.secret_file().display());
    if !args.no_open {
        let _ = open::that_detached(format!("{url}/enter?key={}", shell.callers.secret()));
    }
    let serve = axum::serve(listener, app).with_graceful_shutdown(async {
        let _ = tokio::signal::ctrl_c().await;
        println!();
    });
    if let Err(e) = serve.await {
        eprintln!("server error: {e}");
    }
}

/// Refuse a request that names this server by any address but its own.
async fn own_host(State(s): S, req: Request, next: Next) -> Response {
    let host = req.headers().get(header::HOST).and_then(|h| h.to_str().ok());
    if !callers::own_host(host, s.port) {
        return err(StatusCode::FORBIDDEN, "CoPIA answers only as 127.0.0.1 or localhost on its own port");
    }
    next.run(req).await
}

/// Find out who is asking, or refuse. The caller rides along on the request
/// so every route can ask it what it may see.
async fn checked(State(s): S, mut req: Request, next: Next) -> Response {
    let h = req.headers();
    let cookie = h.get(header::COOKIE).and_then(|v| v.to_str().ok());
    let auth = h.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok());
    match s.callers.who(cookie, auth) {
        Ok(caller) => {
            req.extensions_mut().insert(caller);
            next.run(req).await
        }
        Err(why) if req.uri().path().starts_with("/api/") => err(StatusCode::UNAUTHORIZED, why),
        Err(why) => (StatusCode::UNAUTHORIZED, Html(not_let_in(&why))).into_response(),
    }
}

fn not_let_in(why: &str) -> String {
    let why = why.replace('&', "&amp;").replace('<', "&lt;");
    format!(
        "<!doctype html><meta charset=utf-8><title>CoPIA</title>\
         <pre style=\"font:14px ui-monospace,monospace;padding:2rem;white-space:pre-wrap\">\
         CoPIA is running, and it does not know who you are.\n\n{why}\n\n\
         In a terminal on this machine, run:\n\n    copia-app --enter\n</pre>"
    )
}

#[derive(serde::Deserialize)]
struct EnterKey {
    key: Option<String>,
}

/// The person's browser shows the secret once and is given the cookie. The
/// redirect takes the secret out of the address bar.
async fn enter(State(s): S, Query(q): Query<EnterKey>, headers: HeaderMap) -> Response {
    // Only a navigation the person made: a page on another site must not be
    // able to probe this route from inside the browser.
    if headers.get("sec-fetch-site").and_then(|v| v.to_str().ok()).is_some_and(|v| v != "none" && v != "same-origin") {
        return (StatusCode::FORBIDDEN, Html(not_let_in("that request came from another site"))).into_response();
    }
    match q.key.as_deref() {
        Some(k) if s.callers.is_secret(k) => {
            ([(header::SET_COOKIE, s.callers.cookie()), (header::CACHE_CONTROL, "no-store".to_string())], Redirect::to("/"))
                .into_response()
        }
        _ => (StatusCode::UNAUTHORIZED, Html(not_let_in("that key is not this server's secret"))).into_response(),
    }
}

fn err(code: StatusCode, msg: impl Into<String>) -> Response {
    (code, Json(json!({ "error": msg.into() }))).into_response()
}

/// A squaddie's id as Syrinx takes it: 6 to 40 hex characters. Checked here so
/// nothing else from the address bar is ever put into a path.
fn squaddie_id(id: &str) -> bool {
    (6..=40).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The stack's auth_mode, re-read at most every 2 seconds so a change takes
/// effect without a restart, as across the stack. A setting that cannot be
/// read counts as enforced, with the reason.
#[derive(Default)]
struct LiveAuthMode {
    last: std::sync::Mutex<Option<(std::time::Instant, tessera::AuthMode, Option<String>)>>,
}

impl LiveAuthMode {
    const KEPT: std::time::Duration = std::time::Duration::from_secs(2);

    fn now(&self) -> (tessera::AuthMode, Option<String>) {
        let mut last = self.last.lock().unwrap_or_else(|p| p.into_inner());
        if let Some((at, mode, why)) = last.as_ref() {
            if at.elapsed() < Self::KEPT {
                return (*mode, why.clone());
            }
        }
        let (mode, why) = match tessera::SubtexturePaths::from_env().and_then(|p| p.auth_mode()) {
            Ok(m) => (m, None),
            Err(e) => (tessera::AuthMode::Enforced, Some(e.to_string())),
        };
        *last = Some((std::time::Instant::now(), mode, why.clone()));
        (mode, why)
    }
}

/// That this server is up. Answered from memory: it asks no other service
/// and names no squaddie, so it needs no caller. `authMode` is the stack's
/// setting (see `LiveAuthMode`), with `authModeError` when it could not be read.
async fn health(State(s): S) -> Response {
    let (mode, why) = s.auth_mode.now();
    let mode = Some(mode.as_str());
    let mut body = json!({
        "app": "copia",
        "status": "ok",
        "version": env!("CARGO_PKG_VERSION"),
        "port": s.port,
        "uptimeSeconds": s.started.elapsed().as_secs(),
        "authMode": mode,
    });
    if let Some(why) = &why {
        body["authModeError"] = json!(why);
    }
    Json(body).into_response()
}

/// Whether Syrinx answers, and who it believes is calling: shown as Syrinx
/// reports it, not as this server's token claims.
async fn api_status(State(s): S, Extension(caller): Extension<Caller>) -> Response {
    let (health, who) = tokio::join!(s.syrinx.get("/health"), s.syrinx.get_for("/whoami", caller.onward()));
    let you = match &caller {
        Caller::Person => json!({ "kind": "person" }),
        Caller::Soul { genesis, name, .. } => json!({ "kind": "soul", "genesis": genesis, "name": name }),
    };
    let syrinx = match health {
        Ok((code, body)) if code.is_success() => json!({
            "up": true, "url": s.syrinx.url(),
            "version": body.get("version"), "engines": body.get("engines"), "error": null,
        }),
        Ok((code, _)) => json!({ "up": false, "url": s.syrinx.url(), "error": format!("Syrinx answered {code}") }),
        Err(e) => json!({ "up": false, "url": s.syrinx.url(), "error": e }),
    };
    // `known` is false when the question could not be asked, so the page can
    // draw "could not find out" differently from "nobody".
    let seen_as = match who {
        Ok((code, body)) if code.is_success() => json!({ "known": true, "caller": body.get("caller") }),
        Ok((code, _)) => json!({ "known": false, "error": format!("Syrinx answered {code} to /whoami") }),
        Err(e) => json!({ "known": false, "error": e }),
    };
    Json(json!({
        "syrinx": syrinx,
        "caller": seen_as,
        "you": you,
        "service": { "name": identity::SERVICE, "no_token_because": s.identity.why_not().await },
    }))
    .into_response()
}

/// Every squaddie Syrinx lists, each marked with whether it is a soul with a
/// key on this machine. Syrinx's rows are passed on unchanged otherwise.
async fn api_squad(State(s): S, Extension(caller): Extension<Caller>) -> Response {
    let (code, body) = match s.syrinx.get_for("/squad", caller.onward()).await {
        Ok(a) => a,
        Err(e) => return err(StatusCode::BAD_GATEWAY, e),
    };
    if !code.is_success() {
        return (code, Json(body)).into_response();
    }
    let (bound, bound_error) = match souls::bound() {
        Ok(b) => (Some(b), None),
        Err(e) => (None, Some(e)),
    };
    // A body without the "squad" list is an error, not an empty list.
    let Some(squad) = body.get("squad").and_then(|a| a.as_array()).cloned() else {
        return err(StatusCode::BAD_GATEWAY, "Syrinx's answer to /squad held no \"squad\" list");
    };
    // Which soul a row is: by first commit, else username, else short id.
    // Rows lack the first commit when gitlexd is down; git-lex's list fills in.
    let usernames = souls::usernames().unwrap_or_default();
    let whose = |a: &Value| -> Option<String> {
        if let Some(g) = a.get("genesis").and_then(|g| g.as_str()) {
            return Some(g.to_string());
        }
        // Syrinx 0.16 names a row by user name only.
        if let Some(n) = a.get("name").and_then(|n| n.as_str()) {
            if let Some((g, _)) = usernames.iter().find(|(_, u)| u.as_str() == n) {
                return Some(g.clone());
            }
        }
        let id = a.get("id").and_then(|i| i.as_str())?.to_ascii_lowercase();
        if !squaddie_id(&id) {
            return None;
        }
        let b = bound.as_ref()?;
        let mut hits = b.keys().filter(|g| g.starts_with(&id));
        match (hits.next(), hits.next()) {
            (Some(g), None) => Some(g.clone()),
            _ => None,
        }
    };
    let mut out: Vec<Value> = Vec::new();
    let mut listed: std::collections::HashSet<String> = std::collections::HashSet::new();
    for mut a in squad {
        let genesis = whose(&a);
        // A caller is told only of the stores it may see. A row that cannot
        // be matched to anyone is shown to the person only.
        let may = match &genesis {
            Some(g) => caller.may_see(g),
            None => caller == Caller::Person,
        };
        if !may {
            continue;
        }
        // null, not false, when the list of souls could not be read.
        let mark = match (&bound, &genesis) {
            (Some(b), Some(g)) => Value::Bool(b.contains_key(g)),
            (Some(_), None) => Value::Bool(false),
            (None, _) => Value::Null,
        };
        if let Some(o) = a.as_object_mut() {
            if let Some(g) = &genesis {
                if o.get("genesis").is_none_or(|v| v.is_null()) {
                    o.insert("genesis".into(), json!(g));
                }
                if o.get("name").is_none_or(|v| v.is_null()) {
                    if let Some(n) = bound.as_ref().and_then(|b| b.get(g)).filter(|n| !n.is_empty()) {
                        o.insert("name".into(), json!(n));
                    }
                }
                o.insert("username".into(), json!(usernames.get(g)));
                if o.get("id").is_none_or(|v| v.is_null()) {
                    o.insert("id".into(), json!(&g[..6.min(g.len())]));
                }
                listed.insert(g.clone());
            }
            o.insert("bound".into(), mark);
        }
        out.push(a);
    }
    // A soul with a key here that no daemon listed still has a screen.
    if let Some(b) = &bound {
        for (g, n) in b {
            if !listed.contains(g) && caller.may_see(g) {
                let name = if n.is_empty() { Value::Null } else { json!(n) };
                out.push(json!({ "id": &g[..6.min(g.len())], "genesis": g, "name": name, "username": usernames.get(g), "stores": {}, "as_of": {}, "bound": true }));
            }
        }
    }
    let squad = out;
    Json(json!({ "squad": squad, "bound_error": bound_error })).into_response()
}

/// One squaddie's record, with how fresh each of its stores is (`as_of`).
async fn api_squaddie(State(s): S, Extension(caller): Extension<Caller>, AxPath(id): AxPath<String>) -> Response {
    let id = match may_ask_about(&caller, &id) {
        Ok(id) => id,
        Err(no) => return no,
    };
    let name = match syrinx_name(&id) {
        Ok(n) => n,
        Err(no) => return no,
    };
    match s.syrinx.get_for(&format!("/squad/{name}"), caller.onward()).await {
        // Passed on as "squaddie", with the ids the page keys on added.
        Ok((code, body)) if code.is_success() => match body.get("squaddie") {
            Some(one) => {
                let mut one = one.clone();
                if let Some(o) = one.as_object_mut() {
                    let genesis = souls::find(&name).ok().flatten().map(|(g, _)| g);
                    o.insert("id".into(), json!(genesis.as_deref().map(|g| &g[..6.min(g.len())])));
                    o.insert("genesis".into(), json!(genesis));
                    o.insert("username".into(), json!(name));
                }
                Json(json!({ "squaddie": one })).into_response()
            }
            None => err(StatusCode::BAD_GATEWAY, "Syrinx's answer held no \"squaddie\" record"),
        },
        Ok((code, body)) => (code, Json(body)).into_response(),
        Err(e) => err(StatusCode::BAD_GATEWAY, e),
    }
}

/// First check on every per-squaddie route: a valid id this caller may see.
/// Decided before any daemon is asked, so a refusal leaks nothing.
fn may_ask_about(caller: &Caller, id: &str) -> Result<String, Response> {
    // A username in the address becomes the first commit here. Tried as a
    // username first, so an all-hex username still resolves as one.
    let named = if souls::username_shaped(id) {
        match souls::find(id) {
            Ok(found) => found.map(|(genesis, _)| genesis),
            Err(e) => return Err(err(StatusCode::BAD_GATEWAY, e)),
        }
    } else {
        None
    };
    let id = match named {
        Some(genesis) => genesis,
        None if squaddie_id(id) => id.to_ascii_lowercase(),
        None if souls::username_shaped(id) => return Err(err(StatusCode::NOT_FOUND, "no soul with a key on this machine has that username")),
        None => return Err(err(StatusCode::BAD_REQUEST, "a squaddie is named by username, or by 6 to 40 hex characters of its id")),
    };
    if let Caller::Soul { genesis, .. } = caller {
        if !genesis.starts_with(&id) {
            return Err(err(StatusCode::FORBIDDEN, "a soul is shown its own store, not another soul's"));
        }
    }
    Ok(id)
}

/// The username Syrinx names this soul by. A soul with no username cannot be
/// asked about there.
fn syrinx_name(id: &str) -> Result<String, Response> {
    let names = souls::usernames().map_err(|e| err(StatusCode::BAD_GATEWAY, e))?;
    let mut hits = names.iter().filter(|(genesis, _)| genesis.starts_with(id));
    match (hits.next(), hits.next()) {
        (Some((_, name)), None) => Ok(name.clone()),
        _ => Err(err(StatusCode::NOT_FOUND, "that soul has no user name on this machine, and Syrinx names a squaddie by user name")),
    }
}

/// Whose screen an id in the address means: a bound soul, and one this
/// caller may see. A soul's screen is its own; the person may use any.
fn screen_of(caller: &Caller, id: &str) -> Result<String, Response> {
    if let Caller::Soul { genesis, name, .. } = caller {
        return if id == name || (squaddie_id(id) && genesis.starts_with(&id.to_ascii_lowercase())) {
            Ok(genesis.clone())
        } else {
            Err(err(StatusCode::FORBIDDEN, "a soul is shown its own screen, not another soul's"))
        };
    }
    match souls::resolve(id) {
        Ok(Some(genesis)) => Ok(genesis),
        Ok(None) => Err(err(StatusCode::NOT_FOUND, "no one soul with a key on this machine has that id")),
        Err(e) => Err(err(StatusCode::BAD_GATEWAY, e)),
    }
}

fn opened_by(caller: &Caller) -> &'static str {
    match caller {
        Caller::Person => "person",
        Caller::Soul { .. } => "soul",
    }
}

async fn api_screen(State(s): S, Extension(caller): Extension<Caller>, AxPath(id): AxPath<String>) -> Response {
    match screen_of(&caller, &id) {
        Ok(soul) => Json(s.screens.read(&soul).await).into_response(),
        Err(no) => no,
    }
}

async fn api_screen_open(State(s): S, Extension(caller): Extension<Caller>, AxPath(id): AxPath<String>, Json(new): Json<screen::NewPanel>) -> Response {
    let soul = match screen_of(&caller, &id) {
        Ok(soul) => soul,
        Err(no) => return no,
    };
    match s.screens.open(&soul, new, opened_by(&caller)).await {
        Ok(p) => Json(p).into_response(),
        Err(e) => err(StatusCode::BAD_REQUEST, e),
    }
}

async fn api_screen_place(State(s): S, Extension(caller): Extension<Caller>, AxPath((id, panel)): AxPath<(String, String)>, Json(at): Json<screen::Place>) -> Response {
    let soul = match screen_of(&caller, &id) {
        Ok(soul) => soul,
        Err(no) => return no,
    };
    if s.screens.place(&soul, &panel, at).await { Json(json!({ "ok": true })).into_response() } else { err(StatusCode::NOT_FOUND, "no such panel") }
}

async fn api_screen_close(State(s): S, Extension(caller): Extension<Caller>, AxPath((id, panel)): AxPath<(String, String)>) -> Response {
    let soul = match screen_of(&caller, &id) {
        Ok(soul) => soul,
        Err(no) => return no,
    };
    if s.screens.close(&soul, &panel).await { Json(json!({ "ok": true })).into_response() } else { err(StatusCode::NOT_FOUND, "no such panel") }
}

async fn api_screen_clear(State(s): S, Extension(caller): Extension<Caller>, AxPath(id): AxPath<String>) -> Response {
    match screen_of(&caller, &id) {
        Ok(soul) => Json(json!({ "closed": s.screens.clear(&soul).await })).into_response(),
        Err(no) => no,
    }
}

async fn api_focus(State(s): S, Extension(caller): Extension<Caller>, AxPath(id): AxPath<String>, Json(new): Json<screen::NewFocus>) -> Response {
    let soul = match screen_of(&caller, &id) {
        Ok(soul) => soul,
        Err(no) => return no,
    };
    match s.screens.focus(&soul, new, opened_by(&caller)).await {
        Ok(f) => Json(json!({ "focus": f })).into_response(),
        Err(e) => err(StatusCode::BAD_REQUEST, e),
    }
}

#[derive(serde::Deserialize)]
struct Switch {
    on: bool,
}

/// The switch is the person's consent to be watched, so only the person
/// turns it. A soul can read it (it is in the screen) and cannot set it.
async fn api_coview(State(s): S, Extension(caller): Extension<Caller>, AxPath(id): AxPath<String>, Json(sw): Json<Switch>) -> Response {
    if caller != Caller::Person {
        return err(StatusCode::FORBIDDEN, "only the person switches sharing on or off, on the page");
    }
    match screen_of(&caller, &id) {
        Ok(soul) => Json(json!({ "coview": s.screens.coview(&soul, sw.on).await })).into_response(),
        Err(no) => no,
    }
}

#[derive(serde::Deserialize)]
struct Since {
    #[serde(default)]
    since: Option<u64>,
    #[serde(default)]
    after: Option<u64>,
}

/// What the soul's hook is told about the person's screen: 204 when sharing
/// is off or nothing changed since `since`; else the words, also logged on the ledger.
async fn api_tee_context(State(s): S, Extension(caller): Extension<Caller>, AxPath(id): AxPath<String>, Query(q): Query<Since>) -> Response {
    let soul = match screen_of(&caller, &id) {
        Ok(soul) => soul,
        Err(no) => return no,
    };
    let screen = s.screens.read(&soul).await;
    let view = [("x-copia-view", screen.view.to_string())];
    if !screen.coview || q.since == Some(screen.view) {
        return (StatusCode::NO_CONTENT, view).into_response();
    }
    let about = match screen.focus.as_ref().and_then(|f| f.media.as_deref()) {
        Some(m) => {
                        // No caption is not a reason to tell the soul nothing.
            s.pand.json(&format!("/media/{m}/facts"), caller.onward()).await.map(|f| tee::about(&f)).unwrap_or_default()
        }
        None => tee::About::default(),
    };
    let words = tee::words(&screen, &about);
    // Only a soul asking is a soul being told. The person looking at the
    // same words (to check them) puts nothing on the ledger.
    if matches!(caller, Caller::Soul { .. }) {
        s.ledger.told(&soul, &words).await;
    }
    (view, words).into_response()
}

async fn api_tee_event(State(s): S, Extension(caller): Extension<Caller>, AxPath(id): AxPath<String>, Json(l): Json<tee::Looked>) -> Response {
    let soul = match screen_of(&caller, &id) {
        Ok(soul) => soul,
        Err(no) => return no,
    };
    if !matches!(caller, Caller::Soul { .. }) {
        return err(StatusCode::FORBIDDEN, "this line is a soul's tool saying what it looked at");
    }
    // Sharing off turns the tee off both ways; the tool gets 204 and carries on.
    if !s.screens.read(&soul).await.coview {
        return StatusCode::NO_CONTENT.into_response();
    }
    match s.ledger.looked(&soul, l).await {
        Ok(line) => Json(line).into_response(),
        Err(e) => err(StatusCode::BAD_REQUEST, e),
    }
}

async fn api_tee(State(s): S, Extension(caller): Extension<Caller>, AxPath(id): AxPath<String>, Query(q): Query<Since>) -> Response {
    match screen_of(&caller, &id) {
        Ok(soul) => Json(json!({ "lines": s.ledger.since(&soul, q.after.unwrap_or(0)).await })).into_response(),
        Err(no) => no,
    }
}

#[derive(serde::Deserialize)]
struct Fresh {
    fresh: Option<String>,
}

/// The squaddie's pictures, newest first. `?fresh=1` asks Syrinx again now.
async fn api_images(State(s): S, Extension(caller): Extension<Caller>, AxPath(id): AxPath<String>, Query(q): Query<Fresh>) -> Response {
    let id = match may_ask_about(&caller, &id) {
        Ok(id) => id,
        Err(no) => return no,
    };
    let name = match syrinx_name(&id) {
        Ok(n) => n,
        Err(no) => return no,
    };
    // Syrinx reads a store on the path its own daemon uses: squad, then name.
    let squad = match souls::squads() {
        Ok(all) => all.iter().find(|(genesis, _)| genesis.starts_with(&id)).map(|(_, q)| q.clone()),
        Err(e) => return err(StatusCode::BAD_GATEWAY, e),
    };
    let Some(squad) = squad else {
        return err(StatusCode::NOT_FOUND, "that soul has no squad on this machine, and Syrinx names a store by squad and user name");
    };
    match s.gallery.listing(&s.syrinx, &format!("{squad}/{name}"), caller.onward(), q.fresh.is_some()).await {
        Ok(l) => Json(&*l).into_response(),
        Err(e) => err(StatusCode::BAD_GATEWAY, e),
    }
}

/// Pictures this soul has made that are nearest to what its conversation is
/// saying now. See `phantasm.rs`.
async fn api_phantasm(State(s): S, Extension(caller): Extension<Caller>, AxPath(id): AxPath<String>) -> Response {
    let id = match may_ask_about(&caller, &id) {
        Ok(id) => id,
        Err(no) => return no,
    };
    let name = match syrinx_name(&id) {
        Ok(n) => n,
        Err(no) => return no,
    };
    let squad = match souls::squads() {
        Ok(all) => all.iter().find(|(genesis, _)| genesis.starts_with(&id)).map(|(_, q)| q.clone()),
        Err(e) => return err(StatusCode::BAD_GATEWAY, e),
    };
    let Some(squad) = squad else {
        return err(StatusCode::NOT_FOUND, "that soul has no squad on this machine, and a store is named by squad and user name");
    };
    // The soul's own token, or copia's for the person (chosen in `pand`).
    match s.phantasm.now(&s.syrinx, &s.pand, &format!("{squad}/{name}"), caller.onward()).await {
        Ok(d) => Json(&*d).into_response(),
        Err(e) => err(StatusCode::BAD_GATEWAY, e),
    }
}

/// The newest turns in this soul's ravel graph. See `turns.rs`.
async fn api_turns(State(s): S, Extension(caller): Extension<Caller>, AxPath(id): AxPath<String>) -> Response {
    let id = match may_ask_about(&caller, &id) {
        Ok(id) => id,
        Err(no) => return no,
    };
    let name = match syrinx_name(&id) {
        Ok(n) => n,
        Err(no) => return no,
    };
    let squad = match souls::squads() {
        Ok(all) => all.iter().find(|(genesis, _)| genesis.starts_with(&id)).map(|(_, q)| q.clone()),
        Err(e) => return err(StatusCode::BAD_GATEWAY, e),
    };
    let Some(squad) = squad else {
        return err(StatusCode::NOT_FOUND, "that soul has no squad on this machine, and a store is named by squad and user name");
    };
    match s.turns.now(&s.syrinx, &format!("{squad}/{name}"), caller.onward()).await {
        Ok(n) => Json(&*n).into_response(),
        Err(e) => err(StatusCode::BAD_GATEWAY, e),
    }
}

/// Past turns holding words from the person's newest message. See
/// `wordmatch.rs`.
async fn api_wordmatch(State(s): S, Extension(caller): Extension<Caller>, AxPath(id): AxPath<String>) -> Response {
    let id = match may_ask_about(&caller, &id) {
        Ok(id) => id,
        Err(no) => return no,
    };
    let name = match syrinx_name(&id) {
        Ok(n) => n,
        Err(no) => return no,
    };
    let squad = match souls::squads() {
        Ok(all) => all.iter().find(|(genesis, _)| genesis.starts_with(&id)).map(|(_, q)| q.clone()),
        Err(e) => return err(StatusCode::BAD_GATEWAY, e),
    };
    let Some(squad) = squad else {
        return err(StatusCode::NOT_FOUND, "that soul has no squad on this machine, and a store is named by squad and user name");
    };
    match s.wordmatch.now(&s.syrinx, &format!("{squad}/{name}"), caller.onward()).await {
        Ok(found) => Json(found.as_deref()).into_response(),
        Err(e) => err(StatusCode::BAD_GATEWAY, e),
    }
}

/// ravel's `spectral-spo` findings for this soul's newest conversation. See
/// `topology.rs`. With `?have=<computed_at>` matching, answers null.
async fn api_topology(State(s): S, Extension(caller): Extension<Caller>, AxPath(id): AxPath<String>, Query(q): Query<std::collections::HashMap<String, String>>) -> Response {
    let id = match may_ask_about(&caller, &id) {
        Ok(id) => id,
        Err(no) => return no,
    };
    let name = match syrinx_name(&id) {
        Ok(n) => n,
        Err(no) => return no,
    };
    let squad = match souls::squads() {
        Ok(all) => all.iter().find(|(genesis, _)| genesis.starts_with(&id)).map(|(_, q)| q.clone()),
        Err(e) => return err(StatusCode::BAD_GATEWAY, e),
    };
    let Some(squad) = squad else {
        return err(StatusCode::NOT_FOUND, "that soul has no squad on this machine, and a store is named by squad and user name");
    };
    match s.topology.now(&s.syrinx, &format!("{squad}/{name}"), caller.onward()).await {
        Ok(t) if t.status.as_ref().is_some_and(|st| q.get("have") == Some(&st.computed_at)) => Json(Value::Null).into_response(),
        Ok(t) => Json(&*t).into_response(),
        Err(e) => err(StatusCode::BAD_GATEWAY, e),
    }
}

/// The pictures of one of this soul's picture sets, oldest first.
async fn api_set(State(s): S, Extension(caller): Extension<Caller>, AxPath((id, set)): AxPath<(String, String)>) -> Response {
    let id = match may_ask_about(&caller, &id) {
        Ok(id) => id,
        Err(no) => return no,
    };
    if !gallery::set_id(&set) {
        return err(StatusCode::BAD_REQUEST, "that is not a picture set's name");
    }
    let name = match syrinx_name(&id) {
        Ok(n) => n,
        Err(no) => return no,
    };
    let squad = match souls::squads() {
        Ok(all) => all.iter().find(|(genesis, _)| genesis.starts_with(&id)).map(|(_, q)| q.clone()),
        Err(e) => return err(StatusCode::BAD_GATEWAY, e),
    };
    let Some(squad) = squad else {
        return err(StatusCode::NOT_FOUND, "that soul has no squad on this machine, and a store is named by squad and user name");
    };
    match gallery::set_members(&s.syrinx, &format!("{squad}/{name}"), &set, caller.onward()).await {
        Ok(ids) => Json(serde_json::json!({ "set": set, "ids": ids })).into_response(),
        Err(e) => err(StatusCode::BAD_GATEWAY, e),
    }
}

async fn api_thumb(State(s): S, Extension(caller): Extension<Caller>, AxPath((id, image)): AxPath<(String, String)>) -> Response {
    picture(&s, &caller, &id, &image, "/thumbnail", None).await
}

async fn api_media(State(s): S, Extension(caller): Extension<Caller>, AxPath((id, image)): AxPath<(String, String)>, headers: HeaderMap) -> Response {
    let range = headers.get(header::RANGE).and_then(|v| v.to_str().ok()).map(str::to_string);
    picture(&s, &caller, &id, &image, "", range.as_deref()).await
}

/// One file from pand, passed on as pand sent it and not read into memory.
async fn picture(s: &Shell, caller: &Caller, id: &str, image: &str, part: &str, range: Option<&str>) -> Response {
    if let Err(no) = may_ask_about(caller, id) {
        return no;
    }
    if !gallery::image_id(image) {
        return err(StatusCode::BAD_REQUEST, "a picture id is lowercase letters and digits");
    }
    // The soul's own token, or copia's for the person (chosen in `pand`).
    let resp = match s.pand.fetch(&format!("/media/{image}{part}"), range, caller.onward()).await {
        Ok(r) => r,
        Err(e) => return err(StatusCode::BAD_GATEWAY, e),
    };
    let code = StatusCode::from_u16(resp.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
    let mut out = Response::builder().status(code);
    for name in [header::CONTENT_TYPE, header::CONTENT_LENGTH, header::CONTENT_RANGE, header::ACCEPT_RANGES] {
        if let Some(v) = resp.headers().get(name.as_str()).and_then(|v| v.to_str().ok()) {
            out = out.header(name, v);
        }
    }
    // A picture's bytes never change under its id, so the browser may keep
    // them; "private" keeps them out of anything shared.
    if code.is_success() {
        out = out.header(header::CACHE_CONTROL, "private, max-age=86400");
    }
    out.body(axum::body::Body::from_stream(resp.bytes_stream())).unwrap_or_else(|_| err(StatusCode::BAD_GATEWAY, "could not pass the file on"))
}

/// The page and its files keep the same names from build to build, so the
/// browser must ask each time whether it has the latest.
const NO_CACHE: &str = "no-cache, must-revalidate";

/// The page as built when this program was compiled.
#[derive(rust_embed::RustEmbed)]
#[folder = "web/dist"]
struct Page;

/// One file of the page: from --web's directory if given, else compiled in.
fn page_file(s: &Shell, rel: &str) -> Result<Vec<u8>, StatusCode> {
    let Some(dir) = &s.web_dir else {
        return Page::get(rel).map(|f| f.data.into_owned()).ok_or(StatusCode::NOT_FOUND);
    };
    let root = dir.canonicalize().map_err(|_| StatusCode::NOT_FOUND)?;
    let canon = dir.join(rel).canonicalize().map_err(|_| StatusCode::NOT_FOUND)?;
    if !canon.starts_with(&root) {
        return Err(StatusCode::FORBIDDEN);
    }
    std::fs::read(&canon).map_err(|_| StatusCode::NOT_FOUND)
}

async fn index(State(s): S) -> Response {
    match page_file(&s, "index.html") {
        Ok(html) => ([(header::CACHE_CONTROL, NO_CACHE)], Html(html)).into_response(),
        Err(_) => Html(format!(
            "<pre style=\"font:14px ui-monospace,monospace;padding:2rem\">\
             copia-app is running, but --web names a directory with no built page.\n\n\
             Looked in: {}\n\n\
             Build it with:  cd web &amp;&amp; npm install &amp;&amp; npm run build\n\
             Or leave --web off to serve the page compiled into this program.\n</pre>",
            s.web_dir.as_deref().unwrap_or(Path::new("")).display()
        ))
        .into_response(),
    }
}

async fn static_asset(State(s): S, AxPath(asset): AxPath<String>) -> Response {
    let rel = asset.trim_start_matches('/');
    let ct = match rel.rsplit_once('.').map(|(_, e)| e) {
        Some("js") | Some("mjs") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("html") => "text/html; charset=utf-8",
        Some("json") => "application/json",
        Some("svg") => "image/svg+xml",
        Some("woff2") => "font/woff2",
        _ => "application/octet-stream",
    };
    match page_file(&s, rel) {
        Ok(bytes) => ([(header::CONTENT_TYPE, ct), (header::CACHE_CONTROL, NO_CACHE)], bytes).into_response(),
        Err(StatusCode::FORBIDDEN) => err(StatusCode::FORBIDDEN, "outside the web root"),
        Err(_) => err(StatusCode::NOT_FOUND, "not found"),
    }
}

#[cfg(test)]
mod tests {
    use super::squaddie_id;

    #[test]
    fn a_squaddie_id_is_hex_only() {
        assert!(squaddie_id("012345"));
        assert!(squaddie_id("0123456789abcdef0123456789abcdef01234567"));
        assert!(!squaddie_id("78db5"));
        assert!(!squaddie_id("012345/../health"));
        assert!(!squaddie_id("zzzzzz"));
    }
}

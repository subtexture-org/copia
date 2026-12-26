//! coquette: puts stills, videos and imported pictures on Horae's queue for
//! the soul whose session runs it, and refuses before sending if Horae does
//! not serve that soul. Horae's address is `horae_url` in
//! `~/.config/subtexture/copia/config.toml`, else `[ports] horae` in the stack's
//! shared config.toml. Deliberately no default command (per goodlux).

// Only the session-identity helpers of show.rs are used here.
#[allow(dead_code)]
#[allow(dead_code)]
#[path = "../places.rs"]
mod places;
#[path = "../show.rs"]
mod show;
#[path = "../shotlist.rs"]
mod shotlist;
use shotlist::{Line, is_video, read_line, shots_in};

use base64::Engine;
use clap::{Args, CommandFactory, FromArgMatches, Parser, Subcommand};
use serde_json::{Map, Value, json};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// What Horae records as where a direct prompt came from.
const ORIGIN: &str = "direct-prompt";
const DEFAULT_HORAE_PORT: u16 = 7405;
const DEFAULT_PUNCTUM_PORT: u16 = 7404;
const MOST_BYTES: u64 = 64 * 1024 * 1024;
const PICTURE_ENDINGS: [&str; 8] = ["png", "jpg", "jpeg", "webp", "gif", "bmp", "tif", "tiff"];
const CANON: [(&str, &str); 5] = [("Being", "&"), ("Outfit", "$"), ("Place", "@"), ("Item", ""), ("Action", "")];

/// The set every imported picture joins. Standard origin sets are `imported`,
/// `conversational` and `chevron`; a picture in none was asked for directly.
const IMPORTED_SET: &str = "imported";

// Help text: the first paragraph of each doc comment is the `-h` line;
// `--help` prints the whole comment.

#[derive(Parser, Debug)]
#[command(name = "coquette", version, about = "The soul's making hand: send stills, videos and existing pictures to Horae", after_help = AFTER)]
struct Cli {
    /// The port CoPIA listens on.
    ///
    /// After a send, coquette tells CoPIA on this port what was sent, for the
    /// shared screen. If CoPIA is not running, the send still happens.
    #[arg(long, global = true, default_value_t = places::port("copia", 8401))]
    port: u16,
    #[command(subcommand)]
    cmd: Cmd,
}

const AFTER: &str = "The first word is the command, always. With none, nothing is sent.\n\n  coquette image \"<words>\"                          a still, rendered exactly as written\n  coquette image \"<words>\" --steer punctum:0.20     a still steered along Punctum axes\n  coquette image --shotlist <Copia/Shotlist/x.md>   every line, into the shot list's set\n  coquette video \"<words>\" --source-img-id <id>     a 12-second video from one still\n  coquette image \"<words>\" --source-img-id <id>     a new still built on one in Pan\n  coquette import <file or address>                 one picture, into imported (+ any --set-id)\n  coquette models                                   the image models and shapes Horae takes\n\n-h gives one line per option; --help explains each one.\nText that starts with a dash goes after a bare --.\nHorae's address: horae_url in ~/.config/subtexture/copia/config.toml, else [ports] horae in ~/.config/subtexture/config.toml.";

#[derive(Subcommand, Debug)]
enum Cmd {
    /// A still: your words, rendered exactly as written.
    ///
    /// Each shot is one prompt, sent to Horae as typed. Nothing rewrites it.
    /// Give shots on the line, or a whole shot list with --shotlist.
    Image(Shots),
    /// A 12-second video that starts from one still already in your Pan.
    ///
    /// Horae reads the still from Pan, crops it to a shape the video model
    /// takes, and fixes the length and size. Only words and still are sent.
    Video(Video),
    /// Bring ONE existing picture in: a file, or an http(s) address.
    ///
    /// The picture joins the set "imported", always. It is captioned and
    /// indexed like any other, but never rendered.
    Import(Import),
    /// The image models and shapes Horae takes right now, asked of Horae.
    ///
    /// The list lives in Horae's config, not in coquette, so this is always
    /// current. Use a name with `image --model` and a shape with `--aspect`.
    Models,
    /// Bring in every picture in ONE directory, into the set "imported".
    ///
    /// Folders inside it are not searched. Every file is checked before the
    /// first is sent, so a bad file stops the run before anything goes.
    ImportDirectory(Import),
    /// The canon in your own repo: beings, outfits, places, items, actions.
    ///
    /// Read from the documents under Copia/ in this soul's repo.
    List {
        /// Being, Outfit, Place, Item or Action. None: all of them.
        class: Vec<String>,
    },
    /// How your queue on Horae is doing.
    Status,
}

#[derive(Args, Debug)]
struct Shots {
    /// The shots: one prompt per argument, sent in this order.
    ///
    /// Quote each one. Leave them out when using --shotlist.
    shots: Vec<String>,
    /// Send every line of a Shotlist document.
    ///
    /// Give the file (Copia/Shotlist/<name>.md) or its id (<copia/Shotlist/<name>>).
    /// It needs copia.Shotlist.id and the shots under "## The lines". Make one
    /// with `git lex create shotlist <name>`. One random seed for the whole list;
    /// it goes in the bulk lane, and the pictures join the set <name>.
    #[arg(long)]
    shotlist: Option<String>,
    /// A set these pictures join. Give it more than once for several.
    ///
    /// With --shotlist, the shot list's own set is always added. Without
    /// either, a new set is made for a burst of two or more shots, and a
    /// single shot joins none.
    #[arg(long)]
    set_id: Vec<String>,
    /// Hold one seed for every shot (including --shotlist runs).
    ///
    /// A whole number from 0 to 4294967295, or -1 to let the renderer roll
    /// one. Use it to compare prompts or steering passes with the seed held still.
    #[arg(long, allow_hyphen_values = true)]
    seed: Option<i64>,
    /// How many pictures per shot.
    ///
    /// With more than one, each picture drifts from the seed by --variation
    /// (1.0 unless you say otherwise).
    #[arg(long, help_heading = "Batch: several pictures per shot")]
    batch: Option<u32>,
    /// How far each batch member drifts from the seed, 0.0 to 1.0. Default 1.0 with --batch above 1.
    ///
    /// 0.0 makes near-copies, 1.0 makes unrelated pictures. With --batch 1
    /// or no --batch, it is off unless you give it.
    #[arg(long, help_heading = "Batch: several pictures per shot")]
    variation: Option<f64>,
    /// The seed each batch member drifts towards.
    ///
    /// Needs --variation, or --batch above 1, to have anything to drift.
    /// Without it one is rolled and printed, so a run can be repeated.
    #[arg(long, allow_hyphen_values = true, help_heading = "Batch: several pictures per shot")]
    subseed: Option<i64>,
    /// The picture's shape as width:height, such as 3:4, 2:3, 1:1 or 16:9, or square, portrait, landscape.
    ///
    /// Ratios are width:height, so 3:4 is taller than wide. The aliases are
    /// square=1:1, portrait=3:4 and landscape=4:3.
    /// The ratio goes to Horae, which picks the pixels for the model that
    /// renders it and refuses a ratio it does not take (`coquette models`
    /// lists them). Without --aspect, Horae uses its default shape.
    #[arg(long)]
    aspect: Option<String>,
    /// Start from a picture already in Pan, and build on it: its Pan id.
    ///
    /// Bare or as <pan/Image/id>. The renderer works from its pixels instead
    /// of noise. The new picture keeps the start picture's size, so --aspect
    /// is refused with it. Each new picture is linked to the
    /// start one in Pan.
    #[arg(long)]
    source_img_id: Option<String>,
    /// Start picture against prompt, 0.0 to 1.0: lower keeps more of the start picture, higher follows the prompt more. Default: the render server's, 0.75.
    ///
    /// Only with --source-img-id.
    #[arg(long)]
    denoising_strength: Option<f64>,
    /// Steer Krea2 generation along one or more Punctum axes (Plato's Compass).
    ///
    /// Examples: `--steer punctum`, `--steer punctum:0.20`, or
    /// `--steer punctum:0.15,aesthetic:0.10,weirdness:0.05`. Works with inline
    /// shots and with --shotlist.
    #[arg(long, conflicts_with = "steer_set", help_heading = "Punctum steering")]
    steer: Option<String>,
    /// Which Punctum judge store to steer by: `<org>/<store>` or `<store>`.
    ///
    /// Bare `<store>` resolves under this soul's squad. When omitted, uses the
    /// richest fitted judge store in this squad.
    #[arg(long, requires = "steer", help_heading = "Punctum steering")]
    steer_judge: Option<String>,
    /// Steer Krea2 on the fly from a Pan ImageSet (`<org>/<store>/<set>` or `<set>`).
    ///
    /// Builds a concept direction from the set's images vs the corpus mean via
    /// the cached universal Krea2 bridge.
    #[arg(long, conflicts_with = "steer", help_heading = "Punctum steering")]
    steer_set: Option<String>,
    /// Steering strength override in radians (-0.50 to 0.50; default 0.20).
    #[arg(long, allow_hyphen_values = true, help_heading = "Punctum steering")]
    steer_eta: Option<f32>,
    /// Which image model renders the stills, by the name Horae knows it as.
    ///
    /// Left out, Horae uses its default (krea2). Passed to Horae exactly as
    /// written; Horae refuses a name it does not know. Punctum steering works
    /// with krea2 only.
    #[arg(long)]
    model: Option<String>,
    /// Show what would be sent, and send nothing: one line per shot, then the count.
    #[arg(long, short = 'n')]
    dry_run: bool,
    /// With --dry-run: print each shot's full request to Horae as JSON instead of the one-line summary.
    #[arg(long, requires = "dry_run")]
    json: bool,
}

#[derive(Args, Debug)]
struct Video {
    /// What happens in the video, in your words.
    ///
    /// Say what the frame does rather than what it must not do: the video
    /// model cannot follow "not".
    prompt: String,
    /// The still the video starts from: its Pan id, or its full address.
    #[arg(long)]
    source_img_id: String,
    /// Name the set this video joins.
    #[arg(long)]
    set_id: Option<String>,
    /// Hold this seed.
    ///
    /// The same still, words and seed give the same video.
    #[arg(long, allow_hyphen_values = true)]
    seed: Option<i64>,
    /// Show what would be sent, and send nothing.
    #[arg(long, short = 'n')]
    dry_run: bool,
}

#[derive(Args, Debug)]
struct Import {
    /// The file, address or directory. Exactly one.
    source: Vec<String>,
    /// Another set the pictures join, besides "imported". Give it more than once for several.
    ///
    /// Every import always joins the set "imported"; this adds to it, it
    /// never replaces it.
    #[arg(long)]
    set_id: Vec<String>,
    /// Show what would be sent, and send nothing.
    ///
    /// Every file is still checked, so a dry run tells the truth about what
    /// a real run would do.
    #[arg(long, short = 'n')]
    dry_run: bool,
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let mut command = Cli::command();
    // Help for `image` names the models Horae takes, asked live so coquette
    // never carries a list of its own. Only asked when help was asked for.
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "-h" || a == "--help") && args.iter().any(|a| a == "image") {
        let line = match live_models().await {
            Ok(m) => format!("Which image model renders the stills. Horae takes: {} (default {}).", m.models.iter().map(|x| x.id.as_str()).collect::<Vec<_>>().join(", "), m.default),
            Err(_) => "Which image model renders the stills. Horae did not answer; `coquette models` lists them when it is up.".to_string(),
        };
        command = command.mut_subcommand("image", |c| c.mut_arg("model", |a| a.help(line.clone()).long_help(line)));
    }
    let cli = match Cli::from_arg_matches(&command.get_matches()) {
        Ok(c) => c,
        Err(e) => e.exit(),
    };
    if let Err(why) = run(&cli).await {
        eprintln!("coquette: {why}");
        std::process::exit(1);
    }
}

async fn run(cli: &Cli) -> Result<(), String> {
    match &cli.cmd {
        Cmd::Image(s) => burst(cli, s).await,
        Cmd::Video(v) => video(cli, v).await,
        Cmd::Models => {
            let m = live_models().await?;
            println!("default: {}", m.default);
            for model in &m.models {
                println!("{}", model.id);
                for (ratio, w, h) in &model.sizes {
                    println!("  {ratio:>5}  {w}x{h}");
                }
            }
            println!("Ratios are width:height. --aspect aliases: square=1:1, portrait=3:4, landscape=4:3.");
            Ok(())
        }
        Cmd::Import(i) => {
            let [src] = i.source.as_slice() else {
                return Err(format!(
                    "import takes exactly ONE source, got {}. This is deliberate: for many pictures use `coquette import-directory <dir>`",
                    i.source.len()
                ));
            };
            import(cli, std::slice::from_ref(src), &i.set_id, i.dry_run).await
        }
        Cmd::ImportDirectory(i) => {
            let [dir] = i.source.as_slice() else {
                return Err("import-directory takes exactly one directory".into());
            };
            let d = Path::new(dir);
            if !d.is_dir() {
                return Err(format!("not a directory: {dir:?} (one file: coquette import <file>)"));
            }
            let mut found: Vec<String> = std::fs::read_dir(d)
                .map_err(|e| format!("could not read {dir:?}: {e}"))?
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.is_file() && is_picture(p))
                .map(|p| p.to_string_lossy().into_owned())
                .collect();
            found.sort();
            if found.is_empty() {
                return Err(format!("no pictures in {dir:?} (looked for {}; folders inside it are not searched)", PICTURE_ENDINGS.join(", ")));
            }
            import(cli, &found, &i.set_id, i.dry_run).await
        }
        Cmd::List { class } => list(class).await,
        Cmd::Status => status().await,
    }
}

// ── a video ─────────────────────────────────────────────────────────────────

/// One video request: the still's Pan id and the words, nothing else. Horae
/// picks the shape, crops, and fixes length, size and strength.
async fn video(cli: &Cli, c: &Video) -> Result<(), String> {
    let id = show::pan_id(&c.source_img_id);
    let mut payload = Map::new();
    payload.insert("prompt".into(), json!(c.prompt));
    payload.insert("startImage".into(), json!(id));
    if let Some(set) = &c.set_id {
        payload.insert("setId".into(), json!(set));
    }
    if let Some(seed) = c.seed {
        payload.insert("seed".into(), json!(seed));
    }
    let body = json!({ "process": "clip", "origin": "direct", "payload": payload });
    if c.dry_run {
        println!("coquette: would send 1 video, and sends nothing:\n{}", serde_json::to_string_pretty(&body).unwrap_or_default());
        return Ok(());
    }
    let to = Horae::for_me().await?;
    let ticket = to.queue_clip(&body).await?;
    println!("coquette: 1 video on the queue  (for {})\n\n  ticket {ticket}  → video from {id}: {}", to.who, short(&c.prompt, 70));
    to.tell_copia(cli.port, &format!("sent 1 video from {} (ticket {ticket}): {}", show::pan_id(&c.source_img_id), short(&c.prompt, 120))).await;
    Ok(())
}

impl Horae {
    /// Put one clip on the queue (POST /horae/{org}/{store}/queue); its ticket.
    async fn queue_clip(&self, body: &Value) -> Result<String, String> {
        let r = self
            .http
            .post(format!("{}/horae/{}/{}/queue", self.base, self.org, self.store))
            .bearer_auth(&self.token)
            .json(body)
            .send()
            .await
            .map_err(|e| format!("Horae at {} did not answer: {e}", self.base))?;
        let code = r.status();
        let text = r.text().await.unwrap_or_default();
        if !code.is_success() {
            return Err(format!("Horae answered {code}: {}", short(&text, 400)));
        }
        let out: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        out.get("id").and_then(|i| i.as_str()).map(str::to_string).ok_or_else(|| format!("Horae answered {code} with no ticket id: {}", short(&text, 200)))
    }
}

// ── direct prompts ──────────────────────────────────────────────────────────

async fn burst(cli: &Cli, s: &Shots) -> Result<(), String> {
    let (shotlist, video, lines) = match &s.shotlist {
        Some(_) if !s.shots.is_empty() => return Err("give shots on the line or with --shotlist, not both. Nothing was sent.".into()),
        Some(_) if s.source_img_id.is_some() || s.denoising_strength.is_some() => {
            return Err("--source-img-id and --denoising-strength are not used with --shotlist: put the picture and its settings on each line, as `<pan/Image/ID> denoising_strength=0.6: prompt`. Nothing was sent.".into());
        }
        Some(f) => {
            let (id, video, lines) = load_shotlist(f).await?;
            (Some(id), video, lines)
        }
        None => (None, false, s.shots.iter().map(|t| Line { prompt: t.clone(), ..Default::default() }).collect()),
    };
    if lines.is_empty() {
        return Err("nothing to send: give at least one shot, or --shotlist".into());
    }
    if video {
        return clips(cli, s, shotlist.as_deref().unwrap_or_default(), &lines).await;
    }
    let mut render = render_for(s)?;
    if s.aspect.is_some() && lines.iter().any(|l| l.source.is_some()) {
        return Err("--aspect cannot be used with a shot list that has lines starting from a picture: those keep the picture's own shape. Nothing was sent.".into());
    }
    let model = s.model.as_deref().map(str::trim).filter(|m| !m.is_empty());
    let aspect = s.aspect.as_deref().map(str::trim).filter(|a| !a.is_empty()).map(aspect_ratio);
    if s.aspect.is_some() && aspect.is_none() {
        return Err("--aspect wants a ratio such as 4:5, or square, portrait or landscape. Nothing was sent.".into());
    }
    if s.model.is_some() && model.is_none() {
        return Err("--model wants a name, such as krea2. Nothing was sent.".into());
    }
    if model.is_some_and(|m| m != "krea2") && (s.steer.is_some() || s.steer_set.is_some()) {
        return Err("--steer and --steer-set work with krea2 only: leave out --model or give --model krea2. Nothing was sent.".into());
    }
    let steer_info = resolve_steering(s).await?;
    if let Some(ref st) = steer_info {
        render.insert("alwayson_scripts".into(), st.alwayson_scripts.clone());
    }
    let own = shotlist.as_deref().map(shotlist_set);
    let mut set_ids = sets(own.as_deref(), &s.set_id);
    if set_ids.is_empty() && lines.len() > 1 {
        set_ids.push(format!("burst-{}x-{:05}", lines.len(), fnv(&lines[0].prompt) % 100_000));
    }
    let n = lines.len();

    let mut head = format!("coquette: sending {n} still{}", plural(n));
    if let Some(m) = model {
        head.push_str(&format!("  (model: {m})"));
    }
    if !set_ids.is_empty() {
        head.push_str(&format!("  (sets: {})", set_ids.join(", ")));
    }
    if let Some(a) = &aspect {
        head.push_str(&format!("  (aspect: {a})"));
    }
    if let Some(seed) = render.get("seed") {
        head.push_str(&format!(
            "  (seed: {seed}, {})",
            match (s.seed.is_some(), s.dry_run) {
                (true, _) => "pinned by --seed",
                (false, false) => "held for the whole list",
                (false, true) => "held for the whole list; the real send rolls a new one",
            }
        ));
    }
    if let Some(b) = render.get("batch_size").and_then(|b| b.as_u64()) {
        head.push_str(&format!("  (batch: {b} per shot)"));
    }
    if let (Some(v), Some(ss)) = (render.get("subseed_strength"), render.get("subseed")) {
        head.push_str(&format!("  (variation: {v}, subseed {ss})"));
    }
    if let Some(sl) = &shotlist {
        head.push_str(&format!("  (shotlist: {sl} → bulk lane)"));
    }
    if let Some(ref st) = steer_info {
        head.push_str(&format!(
            "  (steer: {} eta={:.2} via {} [{}])",
            st.axes_spec, st.eta, st.judge, st.steer_digest
        ));
    }
    let start = s.source_img_id.as_deref().map(show::pan_id);
    let bodies: Vec<Value> = lines
        .iter()
        .map(|l| {
            let mut body = Map::new();
            body.insert("origin".into(), json!(ORIGIN));
            body.insert("mode".into(), json!("render_see"));
            body.insert("prompt".into(), json!(l.prompt));
            if let Some(m) = model {
                body.insert("model".into(), json!(m));
            }
            if let Some(a) = &aspect {
                body.insert("aspect".into(), json!(a));
            }
            if !set_ids.is_empty() {
                body.insert("set-ids".into(), json!(set_ids));
            }
            if let Some(sl) = &shotlist {
                body.insert("shotlist-id".into(), json!(sl));
            }
            let mut render = render.clone();
            let mut denoise = s.denoising_strength;
            for (k, v) in &l.settings {
                match k.as_str() {
                    "denoising_strength" => denoise = Some(*v),
                    "seed" | "subseed" | "batch_size" => {
                        render.insert(k.clone(), json!(*v as i64));
                    }
                    _ => {
                        render.insert(k.clone(), json!(v));
                    }
                }
            }
            if let Some(id) = l.source.as_ref().or(start.as_ref()) {
                body.insert("start-image".into(), json!(id));
                if let Some(v) = denoise {
                    body.insert("denoising-strength".into(), json!(v));
                }
            }
            if !render.is_empty() {
                body.insert("render_payload".into(), Value::Object(render));
            }
            Value::Object(body)
        })
        .collect();

    if s.dry_run {
        if s.json {
            println!("{head}   [DRY RUN: sending nothing; each line's request to Horae's POST /enqueue follows]\n");
            for (i, b) in bodies.iter().enumerate() {
                println!("  [{}/{n}] {}", i + 1, serde_json::to_string(b).unwrap_or_default());
            }
        } else {
            println!("{head}   [DRY RUN: sending nothing; --json prints each full request]\n");
            for (i, l) in lines.iter().enumerate() {
                let from = l.source.as_ref().or(start.as_ref()).map(|id| format!(" (from {id})")).unwrap_or_default();
                println!("  [{}/{n}] → image{from}: {}", i + 1, short(&l.prompt, 72));
            }
        }
        println!("\ncoquette: dry run, {n} still{} would be sent; nothing was sent.", plural(n));
        return Ok(());
    }
    let to = Horae::for_me().await?;
    println!("{head}  (for {})\n", to.who);
    for (i, (l, body)) in lines.iter().zip(&bodies).enumerate() {
        let ticket = to.enqueue(body).await.map_err(|e| format!("shot {}/{n} was not queued ({e}). {i} were sent before this; the rest are NOT sent.", i + 1))?;
        let from = l.source.as_ref().or(start.as_ref()).map(|id| format!(" (from {id})")).unwrap_or_default();
        println!("  [{}/{n}] ticket {ticket}  → image{from}: {}", i + 1, short(&l.prompt, 72));
        to.tell_copia(cli.port, &format!("sent 1 still (ticket {ticket}): {}", l.prompt)).await;
    }
    println!("\ncoquette: {n} still{} on the queue.", plural(n));
    Ok(())
}

/// A video shot list: one clip per line, each from its own Pan picture, via
/// POST /queue (process clip). Clips are always 12 s (per goodlux). They join
/// the list's VideoSet plus any --set-id, and link any Action on the line.
async fn clips(cli: &Cli, s: &Shots, shotlist: &str, lines: &[Line]) -> Result<(), String> {
    for (flag, given) in [("--aspect", s.aspect.is_some()), ("--batch", s.batch.is_some()), ("--variation", s.variation.is_some()), ("--subseed", s.subseed.is_some()), ("--model", s.model.is_some())] {
        if given {
            return Err(format!("{flag} is not used for a video shot list. Nothing was sent."));
        }
    }
    let set_ids = sets(Some(&shotlist_set(shotlist)), &s.set_id);
    let n = lines.len();
    let bodies: Vec<Value> = lines
        .iter()
        .map(|l| {
            let mut payload = Map::new();
            payload.insert("prompt".into(), json!(l.prompt));
            payload.insert("startImage".into(), json!(l.source.clone().unwrap_or_default()));
            payload.insert("setId".into(), json!(set_ids[0]));
            for (k, v) in &l.settings {
                payload.insert(k.clone(), json!(*v as i64));
            }
            let mut links: Vec<String> = set_ids[1..].iter().map(|x| format!("<pan/VideoSet/{x}>")).collect();
            links.extend(l.links.iter().cloned());
            let mut body = json!({ "process": "clip", "origin": "direct", "payload": payload });
            if !links.is_empty() {
                body["relatedToId"] = json!(links);
            }
            body
        })
        .collect();
    let head = format!("coquette: sending {n} video{}  (sets: {})  (shotlist: {shotlist})", plural(n), set_ids.join(", "));
    if s.dry_run {
        if s.json {
            println!("{head}   [DRY RUN: sending nothing; each line's request to Horae's POST /queue follows]\n");
            for (i, b) in bodies.iter().enumerate() {
                println!("  [{}/{n}] {}", i + 1, serde_json::to_string(b).unwrap_or_default());
            }
        } else {
            println!("{head}   [DRY RUN: sending nothing; --json prints each full request]\n");
            for (i, l) in lines.iter().enumerate() {
                println!("  [{}/{n}] → video from {}: {}", i + 1, l.source.clone().unwrap_or_default(), short(&l.prompt, 72));
            }
        }
        println!("\ncoquette: dry run, {n} video{} would be sent; nothing was sent.", plural(n));
        return Ok(());
    }
    let to = Horae::for_me().await?;
    println!("{head}  (for {})\n", to.who);
    for (i, (l, body)) in lines.iter().zip(&bodies).enumerate() {
        let ticket = to.queue_clip(body).await.map_err(|e| format!("video {}/{n} was not queued ({e}). {i} were sent before this; the rest are NOT sent.", i + 1))?;
        let from = l.source.clone().unwrap_or_default();
        println!("  [{}/{n}] ticket {ticket}  → video from {from}: {}", i + 1, short(&l.prompt, 72));
        to.tell_copia(cli.port, &format!("sent 1 video from {from} (ticket {ticket}): {}", short(&l.prompt, 120))).await;
    }
    println!("\ncoquette: {n} video{} on the queue.", plural(n));
    Ok(())
}

/// The render settings this run overrides. Only what was asked for is sent;
/// the render server owns every default.
fn render_for(s: &Shots) -> Result<Map<String, Value>, String> {
    let top = u32::MAX as i64;
    for (flag, v) in [("--seed", s.seed), ("--subseed", s.subseed)] {
        if v.is_some_and(|v| !(-1..=top).contains(&v)) {
            return Err(format!("{flag} wants -1 or 0..{top}"));
        }
    }
    if s.source_img_id.is_some() && s.aspect.is_some() {
        return Err("--aspect cannot be used with --source-img-id: the new picture keeps the start picture's own shape. Nothing was sent.".into());
    }
    if s.denoising_strength.is_some() && s.source_img_id.is_none() {
        return Err("--denoising-strength needs --source-img-id: it says how much the start picture may change. Nothing was sent.".into());
    }
    if s.denoising_strength.is_some_and(|v| !(0.0..=1.0).contains(&v)) {
        return Err("--denoising-strength wants 0.0 to 1.0. Nothing was sent.".into());
    }
    if s.steer_eta.is_some() && s.steer.is_none() && s.steer_set.is_none() {
        return Err("--steer-eta needs --steer or --steer-set. Nothing was sent.".into());
    }
    if s.steer_eta.is_some_and(|v| !v.is_finite() || !(-0.50..=0.50).contains(&v)) {
        return Err("--steer-eta wants -0.50 to 0.50 radians. Nothing was sent.".into());
    }
    let mut r = Map::new();
    // One seed for the whole run: the one named, or one rolled for a shot list.
    let seed = match (s.seed, &s.shotlist) {
        (Some(v), _) => Some(v),
        (None, Some(_)) => Some(random_u32()? as i64),
        (None, None) => None,
    };
    if let Some(v) = seed {
        r.insert("seed".into(), json!(v));
    }
    if let Some(b) = s.batch {
        if b < 1 {
            return Err("--batch wants a count of 1 or more".into());
        }
        r.insert("batch_size".into(), json!(b));
    }
    if s.variation.is_some_and(|v| !(0.0..=1.0).contains(&v)) {
        return Err("--variation wants 0.0 to 1.0".into());
    }
    let strength = s.variation.or((s.batch.unwrap_or(1) > 1).then_some(1.0));
    match (strength, s.subseed) {
        (Some(v), sub) => {
            r.insert("subseed_strength".into(), json!(v));
            // Named, or worked out from the pinned seed so the pair repeats,
            // or rolled once and printed.
            let sub = match (sub, s.seed) {
                (Some(x), _) => x,
                (None, Some(seed)) => (mix(seed as u64) & 0xffff_ffff) as i64,
                (None, None) => random_u32()? as i64,
            };
            r.insert("subseed".into(), json!(sub));
        }
        (None, Some(_)) => {
            return Err("--subseed needs something to drift: add --variation F (0.0 to 1.0), or --batch N above 1. Alone it would be ignored.".into());
        }
        (None, None) => {}
    }
    Ok(r)
}

/// A Shotlist document's id, medium and lines, by path or by id. Only a real
/// Shotlist is accepted. Sending the id puts the run in the bulk lane.
async fn load_shotlist(given: &str) -> Result<(String, bool, Vec<Line>), String> {
    let mut p = PathBuf::from(given);
    if !p.is_file() {
        if let Some(inner) = given.trim().strip_prefix("<copia/Shotlist/").and_then(|r| r.strip_suffix('>')) {
            p = show::folder().await?.join("Copia/Shotlist").join(format!("{inner}.md"));
        }
    }
    let raw = std::fs::read_to_string(&p).map_err(|e| format!("could not read the shot list {given:?}: {e}. Nothing was sent."))?;
    let (id, shots) = shotlist_parts(&raw, given)?;
    let video = is_video(&raw);
    let mut lines = Vec::new();
    for (i, t) in shots.iter().enumerate() {
        lines.push(read_line(t, video).map_err(|e| format!("the shot list {given:?}, line {} ({:?}): {e}. Nothing was sent.", i + 1, short(t, 60)))?);
    }
    Ok((id, video, lines))
}

/// What makes a file a Shotlist: frontmatter with copia.Shotlist.id, and
/// the shots under "## The lines".
fn shotlist_parts(raw: &str, given: &str) -> Result<(String, Vec<String>), String> {
    let not = |why: &str| format!("{given:?} is not a Shotlist document: {why}. Make one with `git lex create shotlist <name>`. Nothing was sent.");
    let id = front(raw, "copia.Shotlist.id").ok_or_else(|| not("its frontmatter has no copia.Shotlist.id"))?;
    let id = if id.starts_with('<') { id } else { format!("<copia/Shotlist/{id}>") };
    if !id.starts_with("<copia/Shotlist/") || !id.ends_with('>') {
        return Err(not(&format!("its id {id} is not of the form <copia/Shotlist/name>")));
    }
    let has_lines = raw.lines().any(|l| l.trim().to_ascii_lowercase().starts_with("## the lines"));
    if !has_lines {
        return Err(not("it has no \"## The lines\" section"));
    }
    let shots = shots_in(raw, given)?;
    if shots.is_empty() {
        return Err(format!("the shot list {given:?} has no lines under \"## The lines\". Nothing was sent."));
    }
    Ok((id, shots))
}

/// The set a shot list's pictures join: <copia/Shotlist/tide> gives "tide".
fn shotlist_set(id: &str) -> String {
    id.trim_start_matches("<copia/Shotlist/").trim_end_matches('>').to_string()
}

/// The sets a request joins: `first`, then the given ones, trimmed, with
/// blanks and repeats dropped. Sent as set-ids (<pan/ImageSet/{name}>).
fn sets(first: Option<&str>, given: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for s in first.into_iter().chain(given.iter().map(String::as_str)) {
        let s = s.trim();
        if !s.is_empty() && !out.iter().any(|o| o == s) {
            out.push(s.to_string());
        }
    }
    out
}

// ── import ──────────────────────────────────────────────────────────────────

async fn import(cli: &Cli, sources: &[String], extra: &[String], dry_run: bool) -> Result<(), String> {
    let set_ids = sets(Some(IMPORTED_SET), extra);
    let set_id = set_ids.join(", ");
    // Check every source before reading any, so a dry run is truthful and a
    // real run cannot stop half way on a bad name.
    for src in sources {
        if is_address(src) {
            continue;
        }
        let p = Path::new(src);
        let meta = std::fs::metadata(p).map_err(|_| format!("no such file: {src:?}"))?;
        if !meta.is_file() {
            return Err(format!("not a file: {src:?} (for a folder use: coquette import-directory)"));
        }
        if !is_picture(p) {
            return Err(format!("{src:?} does not look like a picture (endings taken: {})", PICTURE_ENDINGS.join(", ")));
        }
        if meta.len() == 0 {
            return Err(format!("{src:?} is empty"));
        }
        if meta.len() > MOST_BYTES {
            return Err(format!("{src:?} is larger than {} MB", MOST_BYTES / 1024 / 1024));
        }
    }
    let n = sources.len();
    let head = format!("coquette: importing {n} picture{} → import  (sets: {set_id})", plural(n));
    if dry_run {
        println!("{head}   [DRY RUN: sending nothing]\n");
        for (i, src) in sources.iter().enumerate() {
            println!("  [{}/{n}] would import: {src}", i + 1);
        }
        return Ok(());
    }
    let to = Horae::for_me().await?;
    println!("{head}  (for {})\n", to.who);
    for (i, src) in sources.iter().enumerate() {
        let bytes = read_picture(&to.http, src).await?;
        let body = json!({ "origin": "import", "mode": "see_only", "image-b64": base64::engine::general_purpose::STANDARD.encode(&bytes), "set-ids": set_ids });
        let ticket = to.enqueue(&body).await.map_err(|e| format!("import {}/{n} was not queued ({e}). {i} were sent before this; the rest are NOT sent.", i + 1))?;
        println!("  [{}/{n}] ticket {ticket}  {src}", i + 1);
    }
    to.tell_copia(cli.port, &format!("imported {n} picture{} into the sets {set_id}", plural(n))).await;
    println!("\nin the sets: {set_id}");
    Ok(())
}

async fn read_picture(http: &reqwest::Client, src: &str) -> Result<Vec<u8>, String> {
    let bytes = if is_address(src) {
        let r = http.get(src).timeout(Duration::from_secs(30)).send().await.map_err(|e| format!("could not fetch {src:?}: {e}"))?;
        if !r.status().is_success() {
            return Err(format!("{src:?} answered {}", r.status()));
        }
        let kind = r.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("").split(';').next().unwrap_or("").trim().to_string();
        if !kind.is_empty() && !kind.starts_with("image/") {
            return Err(format!("{src:?} served {kind:?}, not a picture"));
        }
        r.bytes().await.map_err(|e| format!("could not read {src:?}: {e}"))?.to_vec()
    } else {
        let mut b = Vec::new();
        std::fs::File::open(src).and_then(|mut f| f.read_to_end(&mut b)).map_err(|e| format!("could not read {src:?}: {e}"))?;
        b
    };
    if bytes.is_empty() {
        return Err(format!("{src:?} is empty"));
    }
    if bytes.len() as u64 > MOST_BYTES {
        return Err(format!("{src:?} is larger than {} MB", MOST_BYTES / 1024 / 1024));
    }
    Ok(bytes)
}

fn is_address(s: &str) -> bool {
    let l = s.to_ascii_lowercase();
    l.starts_with("http://") || l.starts_with("https://")
}

fn is_picture(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()).is_some_and(|e| PICTURE_ENDINGS.contains(&e.to_ascii_lowercase().as_str()))
}

// ── list, status ────────────────────────────────────────────────────────────

/// The canon in the soul's own repo, read from its documents.
async fn list(classes: &[String]) -> Result<(), String> {
    let root = show::folder().await?;
    let wanted: Vec<(&str, &str)> = if classes.is_empty() {
        CANON.to_vec()
    } else {
        let mut out = Vec::new();
        for c in classes {
            let hit = CANON.iter().find(|(name, _)| name.eq_ignore_ascii_case(c)).ok_or_else(|| format!("unknown class {c:?} (one of {})", CANON.map(|(n, _)| n).join(", ")))?;
            out.push(*hit);
        }
        out
    };
    for (class, sigil) in wanted {
        let dir = root.join("Copia").join(class);
        let mut rows: Vec<(String, String)> = Vec::new();
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let p = entry.path();
            let Some(stem) = p.file_stem().and_then(|s| s.to_str()) else { continue };
            if p.extension().and_then(|e| e.to_str()) != Some("md") || stem.starts_with("__") {
                continue;
            }
            let text = std::fs::read_to_string(&p).unwrap_or_default();
            // The title, or the class's own name field (itemName, beingName ...) when the title is empty.
            let own = format!("copia.{class}.{}{}Name", class[..1].to_lowercase(), &class[1..]);
            let title = [format!("copia.{class}.title"), own].iter().find_map(|k| front(&text, k).filter(|v| !v.trim().is_empty())).unwrap_or_default();
            rows.push((stem.to_string(), title));
        }
        rows.sort();
        let how = if sigil.is_empty() { String::new() } else { format!(", written {sigil}<id> in a chevron") };
        println!("\n{class}  ({}){how}", rows.len());
        for (id, title) in rows {
            println!("  {sigil}{id:<28} {title}");
        }
    }
    println!();
    Ok(())
}

/// One value out of a document's frontmatter, by its key.
fn front(text: &str, key: &str) -> Option<String> {
    let mut lines = text.lines();
    if lines.next()?.trim() != "---" {
        return None;
    }
    for l in lines {
        if l.trim() == "---" {
            break;
        }
        if let Some(v) = l.strip_prefix(key).and_then(|r| r.trim_start().strip_prefix(':')) {
            let v = v.trim();
            // A key left empty, as a template leaves it, holds only its comment.
            let v = if v.starts_with('#') { "" } else { v };
            let v = if let Some(q) = v.strip_prefix('"') { q.split('"').next().unwrap_or("") } else { v.split(" #").next().unwrap_or("").trim() };
            return (!v.is_empty()).then(|| v.to_string());
        }
    }
    None
}

async fn status() -> Result<(), String> {
    let to = Horae::for_me().await?;
    let ask = to.http.get(format!("{}/horae/{}/{}/queue", to.base, to.org, to.store)).bearer_auth(&to.token);
    let r = ask.send().await.map_err(|e| format!("Horae at {} did not answer: {e}", to.base))?;
    let code = r.status();
    let body: Value = r.json().await.unwrap_or(Value::Null);
    if !code.is_success() {
        return Err(format!("Horae answered {code} to the queue status: {body}"));
    }
    println!("queue for {} on {}:\n{}", to.who, to.base, serde_json::to_string_pretty(&body).unwrap_or_default());
    Ok(())
}

// ── Horae ───────────────────────────────────────────────────────────────────

struct Horae {
    base: String,
    soul: String,
    who: String,
    token: String,
    http: reqwest::Client,
    /// Squad and user name: how Horae names this soul's store.
    org: String,
    store: String,
}

impl Horae {
    /// Horae, for this session's soul. Refuses before anything is sent if
    /// Horae does not serve that soul's store.
    async fn for_me() -> Result<Self, String> {
        let (soul, token) = show::me().await.map_err(|e| format!("{e}. coquette sends for the soul whose session runs it, and this is not one."))?;
        let base = horae_url()?;
        let http = reqwest::Client::builder().connect_timeout(Duration::from_secs(3)).timeout(Duration::from_secs(60)).build().map_err(|e| e.to_string())?;
        let listed = http.get(format!("{base}/horae/stores")).bearer_auth(&token).send().await.map_err(|e| format!("Horae at {base} did not answer: {e}"))?;
        if !listed.status().is_success() {
            return Err(format!("{base} answered {} to /horae/stores, so it is not the Horae this tool sends to. Nothing was sent.", listed.status()));
        }
        let stores: Vec<Value> = listed.json().await.map_err(|e| format!("Horae at {base} answered /horae/stores with something that is not a list: {e}"))?;
        let (org, store) = squad_and_username().await?;
        let served = stores.iter().any(|s| s.get("org").and_then(|v| v.as_str()) == Some(org.as_str()) && s.get("store").and_then(|v| v.as_str()) == Some(store.as_str()));
        if !served {
            return Err(format!(
                "Horae at {base} does not serve {org}/{store}. It serves {} stores. Nothing was sent. A store is added to Horae in Horae's own config",
                stores.len()
            ));
        }
        Ok(Horae { base, soul, who: format!("{org}/{store}"), token, http, org, store })
    }

    /// One request onto the queue (POST /enqueue); returns the ticket id,
    /// which may be a number or a string.
    async fn enqueue(&self, body: &Value) -> Result<String, String> {
        let ask = self.http.post(format!("{}/horae/{}/{}/enqueue", self.base, self.org, self.store));
        let r = ask
            .bearer_auth(&self.token)
            .json(body)
            .send()
            .await
            .map_err(|e| format!("Horae at {} did not answer: {e}", self.base))?;
        let code = r.status();
        let text = r.text().await.unwrap_or_default();
        if !code.is_success() {
            return Err(format!("Horae answered {code}: {}", short(&text, 400)));
        }
        let out: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        match out.get("id") {
            Some(Value::String(s)) => Ok(s.clone()),
            Some(Value::Number(n)) => Ok(n.to_string()),
            _ => Err(format!("Horae answered {code} with no ticket id: {}", short(&text, 200))),
        }
    }

    /// Report the send to CoPIA's shared screen, if it is running. Never
    /// holds up or fails a send.
    async fn tell_copia(&self, port: u16, summary: &str) {
        let _ = self
            .http
            .post(format!("http://127.0.0.1:{port}/api/squad/{}/tee/event", self.soul))
            .timeout(Duration::from_millis(300))
            .bearer_auth(&self.token)
            .json(&json!({ "tool": "coquette", "summary": summary }))
            .send()
            .await;
    }
}

/// The squad and user name of this session's soul, from its `.lex/repo.yml`.
async fn squad_and_username() -> Result<(String, String), String> {
    let file = show::folder().await?.join(".lex/repo.yml");
    let text = std::fs::read_to_string(&file).map_err(|e| format!("could not read {}: {e}", file.display()))?;
    let value = |key: &str| {
        text.lines()
            .find_map(|l| l.strip_prefix(key).and_then(|r| r.strip_prefix(':')))
            .map(|v| v.trim().trim_matches(|c| c == '"' || c == '\'').to_string())
            .filter(|v| !v.is_empty())
            .ok_or_else(|| format!("{} names no {key}", file.display()))
    };
    Ok((value("squad")?, value("username")?))
}

/// Horae's address: `horae_url` in CoPIA's config.toml, else this machine at
/// `[ports] horae` from the stack's shared config.toml, else at horaed's
/// default port. Deliberately no flag or env var (per goodlux).
/// The ratio sent to Horae for an --aspect value. The three words are
/// shorthand kept for skills and habits; anything else goes as written.
fn aspect_ratio(a: &str) -> String {
    match a.to_ascii_lowercase().as_str() {
        "square" => "1:1".into(),
        "portrait" => "3:4".into(),
        "landscape" => "4:3".into(),
        _ => a.to_string(),
    }
}

/// One model Horae takes, with the pixels it renders each ratio at.
struct LiveModel {
    id: String,
    sizes: Vec<(String, u64, u64)>,
}

/// What Horae says it takes, from its open GET /horae/image-models.
struct LiveModels {
    default: String,
    models: Vec<LiveModel>,
}

async fn live_models() -> Result<LiveModels, String> {
    let url = format!("{}/horae/image-models", horae_url()?);
    let http = reqwest::Client::builder().connect_timeout(Duration::from_secs(2)).timeout(Duration::from_secs(4)).build().map_err(|e| e.to_string())?;
    let v: Value = http.get(&url).send().await.map_err(|e| format!("Horae did not answer at {url}: {e}"))?
        .error_for_status().map_err(|e| format!("Horae refused {url}: {e}"))?
        .json().await.map_err(|e| format!("Horae's answer from {url} was not JSON: {e}"))?;
    let models: Vec<LiveModel> = v.get("models").and_then(|m| m.as_array()).map(|a| {
        a.iter().filter_map(|m| {
            let id = m.get("id")?.as_str()?.to_string();
            let sizes = m.get("sizes").and_then(|s| s.as_object()).map(|o| {
                o.iter().filter_map(|(ratio, wh)| Some((ratio.clone(), wh.get("width")?.as_u64()?, wh.get("height")?.as_u64()?))).collect()
            }).unwrap_or_default();
            Some(LiveModel { id, sizes })
        }).collect()
    }).unwrap_or_default();
    if models.is_empty() {
        return Err(format!("Horae's answer from {url} lists no models"));
    }
    Ok(LiveModels {
        default: v.get("default").and_then(|d| d.as_str()).unwrap_or(&models[0].id).to_string(),
        models,
    })
}

fn horae_url() -> Result<String, String> {
    let default = || places::local("horae", DEFAULT_HORAE_PORT);
    let file = places::config_file()?;
    let text = match std::fs::read_to_string(&file) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(default()),
        Err(e) => return Err(format!("could not read {}: {e}", file.display())),
    };
    let config: toml::Table = text.parse().map_err(|e| format!("{} is not valid TOML: {e}", file.display()))?;
    match config.get("horae_url") {
        None => Ok(default()),
        Some(toml::Value::String(u)) if !u.trim().is_empty() => Ok(u.trim().trim_end_matches('/').to_string()),
        Some(other) => Err(format!("horae_url in {} must be an address in quotes, not {other}", file.display())),
    }
}

fn punctum_url() -> Result<String, String> {
    let default = || places::local("punctum", DEFAULT_PUNCTUM_PORT);
    let file = places::config_file()?;
    let text = match std::fs::read_to_string(&file) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(default()),
        Err(e) => return Err(format!("could not read {}: {e}", file.display())),
    };
    let config: toml::Table = text.parse().map_err(|e| format!("{} is not valid TOML: {e}", file.display()))?;
    match config.get("punctum_url") {
        None => Ok(default()),
        Some(toml::Value::String(u)) if !u.trim().is_empty() => Ok(u.trim().trim_end_matches('/').to_string()),
        Some(other) => Err(format!("punctum_url in {} must be an address in quotes, not {other}", file.display())),
    }
}

struct ResolvedSteer {
    judge: String,
    axes_spec: String,
    eta: f64,
    steer_digest: String,
    alwayson_scripts: Value,
}

fn parse_judge_spec(given: &str, default_org: Option<&str>) -> Result<(String, String), String> {
    let trimmed = given.trim().trim_matches('/');
    if let Some((org, store)) = trimmed.split_once('/') {
        if org.trim().is_empty() || store.trim().is_empty() || store.contains('/') {
            return Err(format!("--steer-judge wants <org>/<store> or <store>, got {given:?}"));
        }
        return Ok((org.trim().to_string(), store.trim().to_string()));
    }
    if trimmed.is_empty() {
        return Err("--steer-judge must not be empty".into());
    }
    let org = default_org.ok_or_else(|| {
        format!("--steer-judge {given:?} has no org prefix and this session is not inside a squad repo; pass <org>/<store>")
    })?;
    Ok((org.to_string(), trimmed.to_string()))
}

fn parse_steer_set_spec(given: &str, default_org_store: Option<(&str, &str)>) -> Result<String, String> {
    let trimmed = given.trim().trim_matches('/');
    let parts: Vec<&str> = trimmed.split('/').collect();
    match parts.as_slice() {
        [org, store, set_id] if !org.is_empty() && !store.is_empty() && !set_id.is_empty() => {
            Ok(format!("{org}/{store}/{set_id}"))
        }
        [set_id] if !set_id.is_empty() => {
            let (org, store) = default_org_store.ok_or_else(|| {
                format!("--steer-set {given:?} needs <org>/<store>/<set> outside a soul repo")
            })?;
            Ok(format!("{org}/{store}/{set_id}"))
        }
        _ => Err(format!("--steer-set wants <org>/<store>/<set> or <set>, got {given:?}")),
    }
}

async fn resolve_steering(s: &Shots) -> Result<Option<ResolvedSteer>, String> {
    if s.steer.is_none() && s.steer_set.is_none() {
        return Ok(None);
    }
    let base = punctum_url()?;
    let http = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(3))
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())?;
    let token = show::me().await.ok().map(|(_, t)| t);
    let me_org_store = squad_and_username().await.ok();

    let resp = if let Some(ref set_raw) = s.steer_set {
        let set_spec = parse_steer_set_spec(
            set_raw,
            me_org_store.as_ref().map(|(o, u)| (o.as_str(), u.as_str())),
        )?;
        let mut payload = Map::new();
        payload.insert("positiveSet".into(), json!(set_spec));
        if let Some(eta) = s.steer_eta {
            payload.insert("eta".into(), json!(eta));
        }
        let mut req = http.post(format!("{base}/punctum/krea2/steer-from-set")).json(&payload);
        if let Some(ref tok) = token {
            req = req.bearer_auth(tok);
        }
        req.send()
            .await
            .map_err(|e| format!("Punctum at {base} did not answer: {e}. Nothing was sent."))?
    } else {
        let axes = s.steer.as_deref().unwrap_or("punctum");
        let (org, store) = if let Some(ref judge_raw) = s.steer_judge {
            parse_judge_spec(judge_raw, me_org_store.as_ref().map(|(o, _)| o.as_str()))?
        } else {
            pick_default_steer_judge(&http, &base, token.as_deref(), me_org_store.as_ref().map(|(o, _)| o.as_str())).await?
        };
        let mut query: Vec<(&str, String)> = vec![("axes", axes.to_string())];
        if let Some(eta) = s.steer_eta {
            query.push(("eta", format!("{eta}")));
        }
        let mut req = http
            .get(format!("{base}/punctum/{org}/{store}/krea2/steer"))
            .query(&query);
        if let Some(ref tok) = token {
            req = req.bearer_auth(tok);
        }
        req.send()
            .await
            .map_err(|e| format!("Punctum at {base} did not answer: {e}. Nothing was sent."))?
    };

    let code = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if !code.is_success() {
        return Err(format!("Punctum steering failed ({code}): {}. Nothing was sent.", short(&text, 400)));
    }
    let val: Value = serde_json::from_str(&text)
        .map_err(|e| format!("Punctum returned unreadable steering payload: {e}. Nothing was sent."))?;
    let alwayson_scripts = val
        .get("alwaysonScripts")
        .cloned()
        .filter(|v| v.is_object())
        .ok_or_else(|| "Punctum steering response missing alwaysonScripts. Nothing was sent.".to_string())?;
    Ok(Some(ResolvedSteer {
        judge: val.get("judge").and_then(|v| v.as_str()).unwrap_or("unknown").to_string(),
        axes_spec: val.get("axesSpec").and_then(|v| v.as_str()).unwrap_or("punctum").to_string(),
        eta: val.get("eta").and_then(|v| v.as_f64()).unwrap_or(0.20),
        steer_digest: val.get("steerDigest").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        alwayson_scripts,
    }))
}

async fn pick_default_steer_judge(
    http: &reqwest::Client,
    base: &str,
    token: Option<&str>,
    preferred_org: Option<&str>,
) -> Result<(String, String), String> {
    let mut req = http.get(format!("{base}/punctum/stores"));
    if let Some(tok) = token {
        req = req.bearer_auth(tok);
    }
    let resp = req
        .send()
        .await
        .map_err(|e| format!("Punctum at {base} did not answer: {e}. Nothing was sent."))?;
    if !resp.status().is_success() {
        return Err(format!("Punctum /punctum/stores answered {}. Pass --steer-judge <org>/<store>.", resp.status()));
    }
    let stores: Value = resp
        .json()
        .await
        .map_err(|e| format!("Punctum /punctum/stores unreadable: {e}"))?;
    let list = stores
        .as_array()
        .or_else(|| stores.get("stores").and_then(|v| v.as_array()))
        .ok_or_else(|| "Punctum /punctum/stores did not return a list".to_string())?;

    let mut best: Option<(u64, String, String)> = None;
    for item in list {
        let Some(org) = item.get("org").and_then(|v| v.as_str()) else { continue };
        let Some(store) = item.get("store").and_then(|v| v.as_str()) else { continue };
        if let Some(pref) = preferred_org {
            if org != pref {
                continue;
            }
        }
        let trials = item
            .get("as_of")
            .and_then(|a| a.get("trials"))
            .or_else(|| item.get("trials"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        if best.as_ref().is_none_or(|(bt, _, _)| trials > *bt) {
            best = Some((trials, org.to_string(), store.to_string()));
        }
    }
    match best {
        Some((trials, org, store)) if trials > 0 => Ok((org, store)),
        _ => Err("no fitted Punctum judge store found; pass --steer-judge <org>/<store>".into()),
    }
}

// ── small things ────────────────────────────────────────────────────────────

fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

fn short(s: &str, most: usize) -> String {
    if s.chars().count() <= most { s.to_string() } else { format!("{}…", s.chars().take(most.saturating_sub(1)).collect::<String>()) }
}

fn fnv(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3))
}

/// One number worked out from another, the same every time (splitmix64).
fn mix(x: u64) -> u64 {
    let mut z = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

fn random_u32() -> Result<u32, String> {
    let mut b = [0u8; 4];
    std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)).map_err(|e| format!("could not read random bytes: {e}"))?;
    Ok(u32::from_le_bytes(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shots(args: &[&str]) -> Shots {
        let mut v = vec!["coquette", "image"];
        v.extend(args);
        match Cli::try_parse_from(v).unwrap().cmd {
            Cmd::Image(s) => s,
            _ => unreachable!(),
        }
    }

    #[test]
    fn there_is_no_default_command_and_the_chevron_commands_are_gone() {
        assert!(Cli::try_parse_from(["coquette", "direct-chevron", ">> x <<"]).is_err());
        assert!(Cli::try_parse_from(["coquette", "composed-chevron", ">> x <<"]).is_err());
        assert!(Cli::try_parse_from(["coquette", "a shot with no lane"]).is_err());
        assert!(Cli::try_parse_from(["coquette", "image", "shot", "--sze", "1024x1024"]).is_err());
        // Text that starts with a dash goes after a bare --.
        assert_eq!(shots(&["--", "--not a flag"]).shots, vec!["--not a flag"]);
    }

    #[test]
    fn nothing_rides_unless_asked_for() {
        assert!(render_for(&shots(&["x"])).unwrap().is_empty());
        assert_eq!(aspect_ratio("portrait"), "3:4");
        assert_eq!(aspect_ratio("Square"), "1:1");
        assert_eq!(aspect_ratio("landscape"), "4:3");
        assert_eq!(aspect_ratio("16:9"), "16:9");
        // The shape goes to Horae as a ratio, never as pixels.
        assert!(render_for(&shots(&["x", "--aspect", "landscape"])).unwrap().is_empty());
        assert!(Cli::try_parse_from(["coquette", "image", "x", "--size", "1024x1536"]).is_err());
    }

    #[test]
    fn seeds_and_batches_follow_the_rules() {
        // A pinned seed gives the same subseed every time.
        let a = render_for(&shots(&["x", "--seed", "7", "--batch", "4"])).unwrap();
        let b = render_for(&shots(&["x", "--seed", "7", "--batch", "4"])).unwrap();
        assert_eq!(a["subseed"], b["subseed"]);
        assert_eq!(a["subseed_strength"].as_f64(), Some(1.0));
        assert_eq!(a["batch_size"].as_u64(), Some(4));
        assert_eq!(render_for(&shots(&["x", "--seed", "-1"])).unwrap()["seed"].as_i64(), Some(-1));
        assert!(render_for(&shots(&["x", "--subseed", "5"])).is_err());
        assert_eq!(render_for(&shots(&["--shotlist", "list.md", "--seed", "7"])).unwrap()["seed"].as_i64(), Some(7));
        assert!(render_for(&shots(&["x", "--variation", "1.5"])).is_err());
        assert!(render_for(&shots(&["x", "--seed", "4294967296"])).is_err());
        // A shot list rolls one seed for the whole list.
        assert!(render_for(&shots(&["--shotlist", "list.md"])).unwrap().contains_key("seed"));
        // --file is not accepted; it is --shotlist.
        assert!(Cli::try_parse_from(["coquette", "image", "--file", "list.md"]).is_err());
    }

    #[test]
    fn only_a_real_shotlist_is_taken() {
        let good = "---\ncopia.Shotlist.id: <copia/Shotlist/tide>\n---\n## The lines\na shot\nanother\n## Notes\nnot a shot\n";
        assert_eq!(shotlist_parts(good, "t.md").unwrap(), ("<copia/Shotlist/tide>".into(), vec!["a shot".into(), "another".into()]));
        // A bare id is taken and put in its brackets.
        let bare = "---\ncopia.Shotlist.id: tide\n---\n## The lines\na shot\n";
        assert_eq!(shotlist_parts(bare, "t.md").unwrap().0, "<copia/Shotlist/tide>");
        // A plain list of prompts is refused.
        assert!(shotlist_parts("one\ntwo\n", "list.txt").unwrap_err().contains("not a Shotlist document"));
        // An empty id, as the template leaves it, is refused.
        assert!(shotlist_parts("---\ncopia.Shotlist.id: # required, IRI\n---\n## The lines\na\n", "t.md").is_err());
        // An id but no lines section is refused.
        assert!(shotlist_parts("---\ncopia.Shotlist.id: <copia/Shotlist/t>\n---\na shot\n", "t.md").unwrap_err().contains("The lines"));
        // Another class's id is refused.
        assert!(shotlist_parts("---\ncopia.Shotlist.id: <copia/Brief/t>\n---\n## The lines\na\n", "t.md").is_err());
        // A video list still is.
        assert!(shotlist_parts("---\ncopia.Shotlist.id: <copia/Shotlist/v>\ncopia.Shotlist.shotlistMedium: video\n---\n## The lines\nabc: a clip\n", "v.md").is_ok());
    }

    #[test]
    fn imports_always_join_imported_and_may_join_more() {
        let c = Cli::try_parse_from(["coquette", "import", "a.png", "--set-id", "beach", "--set-id", "trip"]).unwrap();
        let Cmd::Import(i) = c.cmd else { panic!() };
        assert_eq!(sets(Some(IMPORTED_SET), &i.set_id), ["imported", "beach", "trip"]);
        // Naming "imported" again, or a blank, adds nothing.
        assert_eq!(sets(Some(IMPORTED_SET), &["imported".into(), " ".into()]), ["imported"]);
    }

    #[test]
    fn a_start_picture_keeps_its_shape() {
        assert!(render_for(&shots(&["x", "--source-img-id", "abc", "--denoising-strength", "0.6"])).is_ok());
        assert!(render_for(&shots(&["x", "--source-img-id", "abc", "--aspect", "square"])).is_err());
        assert!(render_for(&shots(&["x", "--denoising-strength", "0.6"])).is_err());
        assert!(render_for(&shots(&["x", "--source-img-id", "abc", "--denoising-strength", "1.5"])).is_err());
    }

    #[test]
    fn a_shot_list_names_its_own_set() {
        assert_eq!(shotlist_set("<copia/Shotlist/tide>"), "tide");
        assert_eq!(sets(Some("tide"), &["extra".into(), "tide".into()]), ["tide", "extra"]);
    }

    #[test]
    fn a_shot_list_document_gives_only_its_lines() {
        let doc = "---\ncopia.Shotlist.title: \"x\"\n---\n# Title\nintro prose\n## The lines\n1. first shot\n2) second shot\n- third\n\n# a comment\n## Notes\nnot a shot\n";
        assert_eq!(shots_in(doc, "x.md").unwrap(), vec!["first shot", "second shot", "third"]);
        assert_eq!(shots_in("one\n\n# skip\n* two\n3.14 is not a marker\n", "x").unwrap(), vec!["one", "two", "3.14 is not a marker"]);
        let video = "---\ncopia.Shotlist.shotlistMedium: \"video\"  # clips\n---\n## The lines\n1. a clip\n";
        assert_eq!(shots_in(video, "v.md").unwrap(), vec!["a clip"]);
        let image = "---\ncopia.Shotlist.shotlistMedium: image\n---\na still\n";
        assert_eq!(shots_in(image, "i.md").unwrap(), vec!["a still"]);
    }

    #[test]
    fn frontmatter_values_are_read_with_or_without_quotes() {
        let t = "---\ncopia.Being.title: \"Example\"  # the name\ncopia.Being.id: <copia/Being/example>\n---\nbody copia.Being.title: no\n";
        assert_eq!(front(t, "copia.Being.title").as_deref(), Some("Example"));
        assert_eq!(front(t, "copia.Being.id").as_deref(), Some("<copia/Being/example>"));
        assert!(front("no frontmatter", "x").is_none());
    }

    #[test]
    fn steering_flags_validate_and_parse_specs() {
        assert!(render_for(&shots(&["x", "--steer", "punctum:0.20"])).is_ok());
        assert!(render_for(&shots(&["x", "--steer", "punctum:0.15,aesthetic:0.10", "--steer-eta", "0.25"])).is_ok());
        assert!(render_for(&shots(&["x", "--steer-eta", "0.20"])).is_err());
        assert!(render_for(&shots(&["x", "--steer", "punctum", "--steer-eta", "0.90"])).is_err());
        assert!(Cli::try_parse_from(["coquette", "image", "x", "--steer", "punctum", "--steer-set", "s"]).is_err());
        assert_eq!(parse_judge_spec("org/judge", None).unwrap(), ("org".into(), "judge".into()));
        assert_eq!(parse_judge_spec("judge", Some("org")).unwrap(), ("org".into(), "judge".into()));
        assert!(parse_judge_spec("judge", None).is_err());
        assert_eq!(parse_steer_set_spec("org/store/cat-night", None).unwrap(), "org/store/cat-night");
        assert_eq!(parse_steer_set_spec("cat-night", Some(("org", "store"))).unwrap(), "org/store/cat-night");
    }
}

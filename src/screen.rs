//! The panels open on each soul's CoPIA screen, read and written by both the
//! soul and the person. Saved after every change to `~/.config/copia/screens.json`
//! (0600) so a restart restores them; delete the file to clear all screens.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::Mutex;

/// The kinds of panel the page knows how to draw.
pub const KINDS: [&str; 11] = ["markdown", "mermaid", "text", "image", "video", "gallery", "phantasm", "phantasm2", "wordmatch", "topology", "set"];

/// The kinds whose body is one Pan id.
fn holds_media(kind: &str) -> bool {
    kind == "image" || kind == "video"
}
const MOST_PANELS: usize = 40;
const LONGEST_BODY: usize = 2_000_000;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Panel {
    pub id: String,
    pub kind: String,
    pub title: String,
    /// The text for markdown, mermaid and text; a Pan picture id for image;
    /// empty for gallery and phantasm.
    pub body: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// Who opened it: "soul" or "person".
    pub by: String,
    /// When, Unix seconds.
    pub at: u64,
}

#[derive(Deserialize)]
pub struct NewPanel {
    pub kind: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub body: String,
}

#[derive(Deserialize)]
pub struct Place {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// What one side is looking at closely: a picture opened large, a panel
/// brought forward, a moment in a clip.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Focus {
    /// A Pan picture or clip id.
    pub media: Option<String>,
    /// The panel it is in.
    pub panel: Option<String>,
    /// Where a clip is paused, in seconds.
    pub seconds: Option<f64>,
    /// Who set it: "soul" or "person".
    pub by: String,
    pub at: u64,
}

#[derive(Deserialize, Default)]
pub struct NewFocus {
    #[serde(default)]
    pub media: Option<String>,
    #[serde(default)]
    pub panel: Option<String>,
    #[serde(default)]
    pub seconds: Option<f64>,
}

#[derive(Serialize, Deserialize, Default, Clone)]
pub struct Screen {
    /// Goes up by one on every change, so the page can tell "nothing new".
    pub rev: u64,
    /// Goes up only when content changes (panel opened or closed, focus,
    /// sharing), not on drags. The soul is re-told only when this moves.
    #[serde(default)]
    pub view: u64,
    /// The person's switch: may this soul be told what is on this screen?
    /// Off until the person turns it on.
    #[serde(default)]
    pub coview: bool,
    #[serde(default)]
    pub focus: Option<Focus>,
    pub panels: Vec<Panel>,
    /// How many panels this screen has ever had: the next panel's number.
    #[serde(default)]
    made: u64,
}

#[derive(Default)]
pub struct Screens {
    /// By the soul's first commit.
    all: Mutex<HashMap<String, Screen>>,
    /// Where the screens are copied to; None keeps them in memory only.
    file: Option<std::path::PathBuf>,
}

impl Screens {
    /// Screens as the file last held them. A file that is missing starts
    /// empty; one that cannot be read is reported and left untouched.
    pub fn kept_in(file: std::path::PathBuf) -> Self {
        let all = match std::fs::read_to_string(&file) {
            Ok(text) => match serde_json::from_str::<HashMap<String, Screen>>(&text) {
                Ok(mut all) => {
                    // Saved screens may hold older names for the phantasm kind.
                    for p in all.values_mut().flat_map(|s| s.panels.iter_mut()) {
                        if p.kind == "daydream" || p.kind == "anamnesis" {
                            p.kind = "phantasm".into();
                            p.title = "Phantasm".into();
                        }
                    }
                    all
                }
                Err(e) => {
                    eprintln!("screens: {} could not be read ({e}); starting empty and not writing over it", file.display());
                    return Screens::default();
                }
            },
            Err(_) => HashMap::new(),
        };
        Screens { all: Mutex::new(all), file: Some(file) }
    }

    /// Copy every screen to the file: written beside it first, then moved
    /// into place, so a crash mid-write cannot leave half a file.
    fn save(&self, all: &HashMap<String, Screen>) {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let Some(file) = &self.file else { return };
        let tmp = file.with_extension("json.tmp");
        let done = serde_json::to_vec(all).map_err(|e| e.to_string()).and_then(|bytes| {
            let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp).map_err(|e| e.to_string())?;
            f.write_all(&bytes).map_err(|e| e.to_string())?;
            std::fs::rename(&tmp, file).map_err(|e| e.to_string())
        });
        if let Err(e) = done {
            eprintln!("screens: could not save to {}: {e}", file.display());
        }
    }

    pub async fn read(&self, soul: &str) -> Screen {
        self.all.lock().await.get(soul).cloned().unwrap_or_default()
    }

    pub async fn open(&self, soul: &str, new: NewPanel, by: &str) -> Result<Panel, String> {
        if !KINDS.contains(&new.kind.as_str()) {
            return Err(format!("\"{}\" is not a kind of panel; the kinds are {}", new.kind, KINDS.join(", ")));
        }
        if new.body.len() > LONGEST_BODY {
            return Err(format!("that is {} bytes; a panel holds at most {LONGEST_BODY}", new.body.len()));
        }
        if holds_media(&new.kind) && !crate::gallery::image_id(new.body.trim()) {
            return Err("an image or video panel's body is a Pan id".into());
        }
        if new.kind == "set" && !crate::gallery::set_id(new.body.trim()) {
            return Err("a set panel's body is the name of a picture set in Pan".into());
        }
        let mut all = self.all.lock().await;
        let s = all.entry(soul.to_string()).or_default();
        if s.panels.len() >= MOST_PANELS {
            return Err(format!("{MOST_PANELS} panels are open already; close some first"));
        }
        s.made += 1;
        s.rev += 1;
        s.view += 1;
        // Each new panel opens a little down and right of the last, so one
        // never lands exactly on top of another.
        let step = ((s.made - 1) % 8) as f64 * 24.0;
        let (w, h) = match new.kind.as_str() {
            "gallery" => (920.0, 640.0),
            "phantasm" => (760.0, 820.0),
            "phantasm2" => (900.0, 860.0),
            "wordmatch" => (760.0, 820.0),
            "topology" => (980.0, 860.0),
            "set" => (760.0, 640.0),
            "image" | "video" => (560.0, 600.0),
            _ => (640.0, 520.0),
        };
        let title = match new.title.trim() {
            "" => new.kind.clone(),
            t => t.chars().take(200).collect(),
        };
        let p = Panel {
            id: format!("p{}", s.made),
            body: if holds_media(&new.kind) { new.body.trim().to_string() } else { new.body },
            kind: new.kind,
            title,
            x: 40.0 + step,
            y: 30.0 + step,
            w,
            h,
            by: by.to_string(),
            at: SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0),
        };
        s.panels.push(p.clone());
        self.save(&all);
        Ok(p)
    }

    /// Move or resize. Also brings the panel to the front: last is on top.
    pub async fn place(&self, soul: &str, id: &str, at: Place) -> bool {
        let mut all = self.all.lock().await;
        let Some(s) = all.get_mut(soul) else { return false };
        let Some(i) = s.panels.iter().position(|p| p.id == id) else { return false };
        let mut p = s.panels.remove(i);
        let ok = |v: f64, lo: f64, hi: f64| if v.is_finite() { v.clamp(lo, hi) } else { lo };
        p.x = ok(at.x, 0.0, 20_000.0);
        p.y = ok(at.y, 0.0, 20_000.0);
        p.w = ok(at.w, 160.0, 6_000.0);
        p.h = ok(at.h, 100.0, 6_000.0);
        s.panels.push(p);
        s.rev += 1;
        self.save(&all);
        true
    }

    pub async fn close(&self, soul: &str, id: &str) -> bool {
        let mut all = self.all.lock().await;
        let Some(s) = all.get_mut(soul) else { return false };
        let before = s.panels.len();
        s.panels.retain(|p| p.id != id);
        let closed = s.panels.len() != before;
        if closed {
            if s.focus.as_ref().is_some_and(|f| f.panel.as_deref() == Some(id)) {
                s.focus = None;
            }
            s.rev += 1;
            s.view += 1;
            self.save(&all);
        }
        closed
    }

    /// Set what is being looked at closely, or clear it with nothing named.
    /// Setting the same thing again changes nothing.
    pub async fn focus(&self, soul: &str, new: NewFocus, by: &str) -> Result<Option<Focus>, String> {
        let media = new.media.map(|m| m.trim().to_string()).filter(|m| !m.is_empty());
        if media.as_deref().is_some_and(|m| !crate::gallery::image_id(m)) {
            return Err("media is a Pan picture id".into());
        }
        let mut all = self.all.lock().await;
        let s = all.entry(soul.to_string()).or_default();
        let panel = new.panel.filter(|p| s.panels.iter().any(|q| &q.id == p));
        let seconds = new.seconds.filter(|t| t.is_finite() && *t >= 0.0);
        let next = if media.is_none() && panel.is_none() {
            None
        } else {
            Some(Focus { media, panel, seconds, by: by.to_string(), at: SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) })
        };
        let same = match (&s.focus, &next) {
            (None, None) => true,
            (Some(a), Some(b)) => a.media == b.media && a.panel == b.panel && a.seconds == b.seconds,
            _ => false,
        };
        if !same {
            s.focus = next;
            s.rev += 1;
            s.view += 1;
            self.save(&all);
        }
        Ok(s_focus(&all, soul))
    }

    /// The person's switch for telling the soul what is on this screen.
    pub async fn coview(&self, soul: &str, on: bool) -> bool {
        let mut all = self.all.lock().await;
        let s = all.entry(soul.to_string()).or_default();
        if s.coview != on {
            s.coview = on;
            s.rev += 1;
            s.view += 1;
            self.save(&all);
        }
        on
    }

    pub async fn clear(&self, soul: &str) -> usize {
        let mut all = self.all.lock().await;
        let Some(s) = all.get_mut(soul) else { return 0 };
        let n = s.panels.len();
        if n > 0 {
            s.panels.clear();
            s.focus = None;
            s.rev += 1;
            s.view += 1;
            self.save(&all);
        }
        n
    }
}

fn s_focus(all: &HashMap<String, Screen>, soul: &str) -> Option<Focus> {
    all.get(soul).and_then(|s| s.focus.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn moving_a_panel_does_not_count_as_something_new_to_tell() {
        let s = Screens::default();
        let p = s.open("aa", new("text", "x"), "soul").await.unwrap();
        let before = s.read("aa").await;
        s.place("aa", &p.id, Place { x: 5.0, y: 5.0, w: 300.0, h: 300.0 }).await;
        let after = s.read("aa").await;
        assert!(after.rev > before.rev);
        assert_eq!(after.view, before.view);
    }

    #[tokio::test]
    async fn focus_is_set_once_cleared_and_dropped_with_its_panel() {
        let s = Screens::default();
        let p = s.open("aa", new("image", "ahttcivf"), "soul").await.unwrap();
        let f = NewFocus { media: Some("ahttcivf".into()), panel: Some(p.id.clone()), seconds: None };
        s.focus("aa", f, "person").await.unwrap();
        let v = s.read("aa").await.view;
        let again = NewFocus { media: Some("ahttcivf".into()), panel: Some(p.id.clone()), seconds: None };
        s.focus("aa", again, "person").await.unwrap();
        assert_eq!(s.read("aa").await.view, v);
        assert!(s.focus("aa", NewFocus { media: Some("../x".into()), ..Default::default() }, "person").await.is_err());
        s.close("aa", &p.id).await;
        assert!(s.read("aa").await.focus.is_none());
        assert!(!s.read("aa").await.coview);
    }

    fn new(kind: &str, body: &str) -> NewPanel {
        NewPanel { kind: kind.into(), title: String::new(), body: body.into() }
    }

    #[tokio::test]
    async fn one_souls_screen_is_not_anothers() {
        let s = Screens::default();
        s.open("aa", new("text", "mine"), "soul").await.unwrap();
        assert_eq!(s.read("aa").await.panels.len(), 1);
        assert!(s.read("bb").await.panels.is_empty());
    }

    #[tokio::test]
    async fn open_move_close_each_raise_the_revision() {
        let s = Screens::default();
        let a = s.open("aa", new("markdown", "# hi"), "soul").await.unwrap();
        let b = s.open("aa", new("text", "x"), "person").await.unwrap();
        assert_ne!((a.x, a.y), (b.x, b.y));
        assert_eq!(a.title, "markdown");
        assert_eq!(s.read("aa").await.rev, 2);
        // Moving brings a panel to the front, and silly sizes are held in.
        assert!(s.place("aa", &a.id, Place { x: 5.0, y: f64::NAN, w: 1.0, h: 300.0 }).await);
        let now = s.read("aa").await;
        assert_eq!(now.rev, 3);
        assert_eq!(now.panels.last().unwrap().id, a.id);
        assert_eq!((now.panels[1].y, now.panels[1].w), (0.0, 160.0));
        assert!(s.close("aa", &b.id).await);
        assert!(!s.close("aa", &b.id).await);
        assert_eq!(s.read("aa").await.rev, 4);
        assert_eq!(s.clear("aa").await, 1);
    }

    #[tokio::test]
    async fn a_restart_brings_the_screens_back() {
        let file = std::env::temp_dir().join(format!("copia-screens-test-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let a = Screens::kept_in(file.clone());
        a.open("aa", new("text", "kept"), "soul").await.unwrap();
        a.open("aa", new("text", "closed"), "soul").await.unwrap();
        a.close("aa", "p2").await;
        let b = Screens::kept_in(file.clone());
        let again = b.read("aa").await;
        assert_eq!(again.panels.len(), 1);
        assert_eq!(again.panels[0].body, "kept");
        // The next panel does not reuse a closed one's id.
        assert_eq!(b.open("aa", new("text", "x"), "soul").await.unwrap().id, "p3");
        let _ = std::fs::remove_file(&file);
    }

    #[tokio::test]
    async fn an_unknown_kind_and_a_bad_picture_id_are_refused() {
        let s = Screens::default();
        assert!(s.open("aa", new("spreadsheet", ""), "soul").await.is_err());
        assert!(s.open("aa", new("image", "../../etc"), "soul").await.is_err());
        assert!(s.open("aa", new("image", " ieiz35fp\n"), "soul").await.is_ok());
        assert!(s.open("aa", new("video", "abc12345"), "soul").await.is_ok());
        assert!(s.open("aa", new("video", "not an id"), "soul").await.is_err());
    }
}

//! The tee: each side sees what the other is looking at. Person to soul: the
//! screen description given to the soul's prompt (sharing on, screen changed)
//! is logged so the person sees the exact words. Soul to person: a soul's tool
//! posts one line per thing it looks at. In memory, newest 100 lines per soul.

use crate::screen::Screen;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::Mutex;

const KEPT: usize = 100;
const LONGEST: usize = 4_000;

#[derive(Serialize, Clone, Debug)]
pub struct Line {
    /// Counts up per soul, so the page can ask for "after this one".
    pub n: u64,
    pub at: u64,
    /// "told" is what the soul was told about the screen; "looked" is what
    /// the soul's tool reported doing.
    pub way: &'static str,
    /// The tool that reported, for "looked".
    pub tool: String,
    pub text: String,
    /// A Pan picture id, when the line is about one.
    pub media: Option<String>,
}

#[derive(Deserialize)]
pub struct Looked {
    pub tool: String,
    pub summary: String,
    #[serde(default)]
    pub media: Option<String>,
}

#[derive(Default)]
pub struct Ledger {
    all: Mutex<HashMap<String, (u64, VecDeque<Line>)>>,
}

impl Ledger {
    async fn add(&self, soul: &str, way: &'static str, tool: &str, text: &str, media: Option<String>) -> Line {
        let mut all = self.all.lock().await;
        let (n, lines) = all.entry(soul.to_string()).or_default();
        *n += 1;
        let line = Line {
            n: *n,
            at: SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0),
            way,
            tool: tool.chars().take(60).collect(),
            text: text.chars().take(LONGEST).collect(),
            media,
        };
        lines.push_back(line.clone());
        while lines.len() > KEPT {
            lines.pop_front();
        }
        line
    }

    pub async fn told(&self, soul: &str, text: &str) -> Line {
        self.add(soul, "told", "", text, None).await
    }

    pub async fn looked(&self, soul: &str, l: Looked) -> Result<Line, String> {
        if l.tool.trim().is_empty() || l.summary.trim().is_empty() {
            return Err("a line needs the tool's name and a summary".into());
        }
        let media = match l.media.as_deref().map(str::trim).filter(|m| !m.is_empty()) {
            Some(m) if crate::gallery::image_id(m) => Some(m.to_string()),
            Some(_) => return Err("media is a Pan picture id".into()),
            None => None,
        };
        Ok(self.add(soul, "looked", l.tool.trim(), l.summary.trim(), media).await)
    }

    /// Lines after `after`, oldest first.
    pub async fn since(&self, soul: &str, after: u64) -> Vec<Line> {
        self.all.lock().await.get(soul).map(|(_, l)| l.iter().filter(|x| x.n > after).cloned().collect()).unwrap_or_default()
    }
}

/// What is known about the picture in focus, from pand.
#[derive(Default)]
pub struct About {
    pub title: Option<String>,
    pub caption: Option<String>,
}

/// The words a soul is told about the person's screen. Deterministic and short:
/// each word costs the soul context.
pub fn words(s: &Screen, about: &About) -> String {
    let mut out = vec![format!("[copia screen · view {}]", s.view)];
    let one = |t: &str, most: usize| -> String {
        let flat = t.split_whitespace().collect::<Vec<_>>().join(" ");
        if flat.chars().count() > most { format!("{}…", flat.chars().take(most).collect::<String>()) } else { flat }
    };
    match &s.focus {
        Some(f) => {
            let mut line = String::from("focus:");
            if let Some(m) = &f.media {
                line.push_str(&format!(" <pan/Image/{m}>"));
                if let Some(t) = &about.title {
                    line.push_str(&format!(" \"{}\"", one(t, 120)));
                }
            }
            if let Some(p) = &f.panel {
                line.push_str(&format!(" in panel {p}"));
            }
            if let Some(t) = f.seconds {
                line.push_str(&format!(" at {t:.1}s"));
            }
            line.push_str(&format!(" (by {})", f.by));
            out.push(line);
            if let Some(c) = &about.caption {
                out.push(format!("caption: {}", one(c, 400)));
            }
        }
        None => out.push("focus: none".into()),
    }
    if s.panels.is_empty() {
        out.push("open panels: none".into());
    } else {
        // Front first, as the person sees them stacked.
        let list = s
            .panels
            .iter()
            .rev()
            .map(|p| {
                let what = match p.kind.as_str() {
                    "image" => format!(" <pan/Image/{}>", p.body),
                    "video" => format!(" <pan/Video/{}>", p.body),
                    _ => String::new(),
                };
                format!("{} {}{} \"{}\"", p.id, p.kind, what, one(&p.title, 60))
            })
            .collect::<Vec<_>>()
            .join(" | ");
        out.push(format!("open panels ({}), front first: {list}", s.panels.len()));
    }
    out.join("\n")
}

/// Title and short caption from pand's `/media/{id}/facts` (property, value)
/// pairs, matching the property by its last part.
pub fn about(facts: &serde_json::Value) -> About {
    let mut a = About::default();
    let Some(list) = facts.get("facts").and_then(|f| f.as_array()) else { return a };
    for f in list {
        let (key, value) = match f {
            serde_json::Value::Array(p) if p.len() == 2 => (p[0].as_str(), p[1].as_str()),
            serde_json::Value::Object(o) => (
                o.get("predicate").or_else(|| o.get("p")).and_then(|v| v.as_str()),
                o.get("value").or_else(|| o.get("o")).or_else(|| o.get("object")).and_then(|v| v.as_str()),
            ),
            _ => (None, None),
        };
        let (Some(key), Some(value)) = (key, value) else { continue };
        let last = key.trim_end_matches('>').rsplit(['/', '#', ':']).next().unwrap_or("");
        let value = value.trim().trim_matches('"');
        if value.is_empty() {
            continue;
        }
        match last {
            "title" if a.title.is_none() => a.title = Some(value.to_string()),
            "shortCaption" if a.caption.is_none() => a.caption = Some(value.to_string()),
            _ => {}
        }
    }
    a
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::{Focus, Panel};
    use serde_json::json;

    fn panel(id: &str, kind: &str, title: &str, body: &str) -> Panel {
        Panel { id: id.into(), kind: kind.into(), title: title.into(), body: body.into(), x: 0.0, y: 0.0, w: 300.0, h: 200.0, by: "soul".into(), at: 0 }
    }

    #[test]
    fn the_words_name_the_focus_and_the_panels_front_first() {
        let mut s = Screen::default();
        s.view = 7;
        s.panels = vec![panel("p1", "markdown", "notes", "# long text that is not repeated"), panel("p2", "image", "a picture", "abcd2345")];
        s.focus = Some(Focus { media: Some("abcd2345".into()), panel: Some("p2".into()), seconds: None, by: "person".into(), at: 0 });
        let w = words(&s, &About { title: Some("A  Made\nUp Title".into()), caption: Some("a room".into()) });
        assert_eq!(
            w,
            "[copia screen · view 7]\nfocus: <pan/Image/abcd2345> \"A Made Up Title\" in panel p2 (by person)\ncaption: a room\nopen panels (2), front first: p2 image <pan/Image/abcd2345> \"a picture\" | p1 markdown \"notes\""
        );
        assert!(!w.contains("long text"));
    }

    #[test]
    fn an_empty_screen_says_so() {
        assert_eq!(words(&Screen::default(), &About::default()), "[copia screen · view 0]\nfocus: none\nopen panels: none");
    }

    #[test]
    fn title_and_caption_are_read_from_pairs_in_either_shape() {
        let a = about(&json!({"facts":[["https://subtexture.org/ontology/pan/shortCaption","\"a goat\""],["pan:title","Up the rock"],["pan:rating","4"]]}));
        assert_eq!(a.caption.as_deref(), Some("a goat"));
        assert_eq!(a.title.as_deref(), Some("Up the rock"));
        assert!(about(&json!({"nothing":1})).title.is_none());
    }

    #[tokio::test]
    async fn the_ledger_keeps_the_newest_hundred_and_counts_on() {
        let l = Ledger::default();
        for i in 0..130 {
            l.told("aa", &format!("{i}")).await;
        }
        let all = l.since("aa", 0).await;
        assert_eq!(all.len(), 100);
        assert_eq!(all.last().unwrap().n, 130);
        assert_eq!(l.since("aa", 129).await.len(), 1);
        assert!(l.since("bb", 0).await.is_empty());
        assert!(l.looked("aa", Looked { tool: "cosee".into(), summary: "x".into(), media: Some("../x".into()) }).await.is_err());
    }
}

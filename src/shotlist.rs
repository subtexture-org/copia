//! Reads the shots out of a shot-list file. Shared by coquette (sends them)
//! and cosee (matches a finished picture to its line), so both read lines alike.

pub fn shots_in(raw: &str, _path: &str) -> Result<Vec<String>, String> {
    let mut lines: Vec<&str> = raw.lines().collect();
    if lines.first().is_some_and(|l| l.trim() == "---") {
        if let Some(end) = lines.iter().skip(1).position(|l| l.trim() == "---") {
            lines = lines.split_off(end + 2);
        }
    }
    let heading = |l: &str| {
        let l = l.trim().to_ascii_lowercase();
        l.strip_prefix("##").is_some_and(|r| r.starts_with(char::is_whitespace) && r.split_whitespace().collect::<Vec<_>>().starts_with(&["the", "lines"]))
    };
    let sectioned = lines.iter().any(|l| heading(l));
    let mut inside = false;
    let mut shots = Vec::new();
    for line in lines {
        let l = line.trim();
        if sectioned {
            if heading(l) {
                inside = true;
                continue;
            }
            if inside && l.starts_with("##") {
                break;
            }
            if !inside {
                continue;
            }
        }
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let l = strip_marker(l);
        if !l.is_empty() {
            shots.push(l.to_string());
        }
    }
    Ok(shots)
}

/// Drop a leading "3. ", "3) ", "- " or "* ".
fn strip_marker(l: &str) -> &str {
    let digits = l.bytes().take_while(|b| b.is_ascii_digit()).count();
    let rest = if digits > 0 {
        l[digits..].strip_prefix(['.', ')'])
    } else {
        l.strip_prefix(['-', '*'])
    };
    match rest {
        Some(r) if r.starts_with(char::is_whitespace) => r.trim_start(),
        _ => l,
    }
}

/// Whether the frontmatter says copia.Shotlist.shotlistMedium: video. Absent
/// means image.
pub fn is_video(raw: &str) -> bool {
    let mut lines = raw.lines();
    if lines.next().map(str::trim) != Some("---") {
        return false;
    }
    lines.take_while(|l| l.trim() != "---").any(|l| {
        let l = l.split('#').next().unwrap_or("");
        l.split_once(':').is_some_and(|(k, v)| k.trim() == "copia.Shotlist.shotlistMedium" && v.trim().trim_matches(['"', '\'']) == "video")
    })
}

/// One line of a shot list, read.
#[derive(Debug, Default, PartialEq)]
pub struct Line {
    /// The Pan id of the picture this line starts from, bare.
    pub source: Option<String>,
    /// Render settings named on the line, under the render server's names.
    pub settings: Vec<(String, f64)>,
    /// Other links named on the line (an Action), bracketed.
    pub links: Vec<String>,
    /// The words, exactly as written.
    pub prompt: String,
}

/// Settings a still's line may name, under the render server's own names.
pub const IMAGE_SETTINGS: &[&str] = &["denoising_strength", "seed", "subseed", "subseed_strength", "batch_size"];
/// Settings a video's line may name.
pub const VIDEO_SETTINGS: &[&str] = &["seed"];

/// Read one line. Forms:
///   `prompt`                                      the whole line is the prompt
///   `<pan/Image/ID> [setting=value ...]: prompt`  built from that Pan picture
/// Video lines always use the second form; the id may be bare. Also accepted:
/// `<id> <seconds>s <action id>: prompt` (seconds ignored, action becomes a link).
pub fn read_line(line: &str, video: bool) -> Result<Line, String> {
    let line = line.trim();
    if !video && !line.starts_with("<pan/Image/") {
        return Ok(Line { prompt: line.to_string(), ..Default::default() });
    }
    let (head, prompt) = match line.strip_prefix("<pan/Image/").and_then(|r| r.split_once('>')) {
        Some((id, rest)) => {
            let (more, prompt) = rest.split_once(':').ok_or("no \":\" between the picture and the prompt")?;
            (format!("{id} {more}"), prompt)
        }
        None => {
            let (head, prompt) = line.split_once(':').ok_or("a video line needs `<pan/Image/ID>: prompt`")?;
            (head.to_string(), prompt)
        }
    };
    let prompt = prompt.trim();
    if prompt.is_empty() {
        return Err("no prompt after the \":\"".into());
    }
    let mut tokens = head.split_whitespace();
    let id = tokens.next().ok_or("no picture id before the \":\"")?;
    let id = id.trim_start_matches("<pan/Image/").trim_end_matches('>');
    let allowed = if video { VIDEO_SETTINGS } else { IMAGE_SETTINGS };
    let mut out = Line { source: Some(id.to_string()), prompt: prompt.to_string(), ..Default::default() };
    for t in tokens {
        if let Some((k, v)) = t.split_once('=') {
            if !allowed.contains(&k) {
                return Err(format!("unknown setting {k:?} (one of: {})", allowed.join(", ")));
            }
            let n: f64 = v.parse().map_err(|_| format!("{k}={v:?} is not a number"))?;
            let ok = match k {
                "denoising_strength" | "subseed_strength" => (0.0..=1.0).contains(&n),
                "seed" | "subseed" => n.fract() == 0.0 && (-1.0..=u32::MAX as f64).contains(&n),
                _ => n.fract() == 0.0 && (1.0..=4.0).contains(&n),
            };
            if !ok {
                return Err(format!("{k}={v} is out of range"));
            }
            out.settings.push((k.to_string(), n));
        } else if video && t.strip_suffix('s').is_some_and(|n| !n.is_empty() && n.parse::<f64>().is_ok()) {
            // A length like `12s`: ignored, every clip is 12 s.
        } else if video {
            let b = if t.starts_with('<') { t.to_string() } else { format!("<copia/Action/{t}>") };
            out.links.push(b);
        } else {
            return Err(format!("{t:?} is not a setting (write setting=value)"));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_line_is_all_prompt() {
        let l = read_line("STYLE: lamplight, from the left", false).unwrap();
        assert_eq!(l, Line { prompt: "STYLE: lamplight, from the left".into(), ..Default::default() });
    }

    #[test]
    fn an_image_line_may_start_from_a_picture() {
        let l = read_line("<pan/Image/abc> denoising_strength=0.4 seed=7: same pose, winter coat", false).unwrap();
        assert_eq!(l.source.as_deref(), Some("abc"));
        assert_eq!(l.settings, vec![("denoising_strength".into(), 0.4), ("seed".into(), 7.0)]);
        assert_eq!(l.prompt, "same pose, winter coat");
        assert_eq!(read_line("<pan/Image/abc>: she turns: slowly", false).unwrap().prompt, "she turns: slowly");
        assert!(read_line("<pan/Image/abc> steps=9: x", false).is_err());
        assert!(read_line("<pan/Image/abc> denoising_strength=2: x", false).is_err());
        assert!(read_line("<pan/Image/abc> no prompt", false).is_err());
    }

    #[test]
    fn video_lines_read_both_forms() {
        let new = read_line("<pan/Image/abc> seed=3: she turns", true).unwrap();
        assert_eq!((new.source.as_deref(), new.settings.len(), new.prompt.as_str()), (Some("abc"), 1, "she turns"));
        let old = read_line("abc 12s sway: she sways", true).unwrap();
        assert_eq!(old.source.as_deref(), Some("abc"));
        assert_eq!(old.links, vec!["<copia/Action/sway>"]);
        assert!(old.settings.is_empty());
        assert!(read_line("abc 12s: x", true).unwrap().links.is_empty());
        assert!(read_line("no colon here", true).is_err());
        assert!(read_line("<pan/Image/abc> denoising_strength=0.5: x", true).is_err());
    }

    #[test]
    fn the_medium_is_read_from_frontmatter() {
        assert!(is_video("---\ncopia.Shotlist.shotlistMedium: \"video\"  # clips\n---\nx\n"));
        assert!(!is_video("---\ncopia.Shotlist.shotlistMedium: image\n---\nx\n"));
        assert!(!is_video("no frontmatter\n"));
    }
}

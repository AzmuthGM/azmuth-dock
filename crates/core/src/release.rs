//! New versions: what GitHub says about the newest one, and what is remembered from one run to the next.
use crate::config::Lang;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fmt;
use std::sync::OnceLock;

/// Where releases come from.
pub const REPO: &str = "AzmuthGM/azmuth-dock";
/// Bundled changelog for offline / immediate "What's new" notes.
const CHANGELOG: &str = include_str!("../../../CHANGELOG.md");
/// The file of a release that is the program.
const FILE: &str = "azmuth-dock.exe";
/// Nothing this program has a reason to be bigger than.
pub const LARGEST: u64 = 64 << 20;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u32, pub u32, pub u32);
impl Version {
    /// `0.2.0`, also with a `v` in front. A beta has more after that and is not for everybody, so it is none.
    pub fn parse(s: &str) -> Option<Version> {
        let mut n = s.trim().trim_start_matches('v').split('.').map(|p| p.parse::<u32>().ok().filter(|_| p.bytes().all(|b| b.is_ascii_digit())));
        let v = Version(n.next()??, n.next()??, n.next()??);
        n.next().is_none().then_some(v)
    }
    /// The one that is running.
    pub fn own() -> Version {
        Version::parse(env!("CARGO_PKG_VERSION")).unwrap_or_default()
    }
}
impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Note {
    Head(String),
    Item(String),
    Text(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: Version,
    pub notes: Vec<Note>,
    pub localized: Vec<(Lang, Vec<Note>)>,
    /// Where the program can be fetched, and the same for somebody who has signed in.
    pub url: String,
    pub api: String,
    pub size: u64,
    /// SHA-256 in small hexadecimal letters.
    pub sum: String,
    pub page: String,
}

impl Release {
    /// Use the active language, then English or another available translation.
    pub fn notes_for(&self, lang: Lang) -> &[Note] {
        let target = if lang == Lang::Auto { Lang::En } else { lang };
        self.localized
            .iter()
            .find(|(l, n)| *l == target && !n.is_empty())
            .or_else(|| self.localized.iter().find(|(l, n)| *l == Lang::En && !n.is_empty()))
            .or_else(|| self.localized.iter().find(|(_, n)| !n.is_empty()))
            .map_or(self.notes.as_slice(), |(_, n)| n.as_slice())
    }
}

/// Extract the Markdown body of a single `## X.Y.Z` section from `CHANGELOG.md`.
fn changelog_section(md: &str, target: Version) -> Option<String> {
    let mut active = false;
    let mut out = String::new();
    for line in md.lines() {
        if let Some(rest) = line.strip_prefix("## ") {
            if active {
                break;
            }
            let token = rest.split_whitespace().next().unwrap_or("");
            active = Version::parse(token) == Some(target);
            continue;
        }
        if active {
            out.push_str(line);
            out.push('\n');
        }
    }
    (!out.trim().is_empty()).then_some(out)
}

/// Release metadata and localized notes bundled for `v` from `CHANGELOG.md`.
pub fn bundled(v: Version) -> Option<Release> {
    let section = changelog_section(CHANGELOG, v)?;
    let (notes, localized) = parse_notes(&section);
    if notes.is_empty() && localized.is_empty() {
        return None;
    }
    Some(Release { version: v, notes, localized, url: String::new(), api: String::new(), size: 0, sum: String::new(), page: format!("https://github.com/{REPO}/releases/tag/v{v}") })
}

/// Bundled release notes for the version currently running.
pub fn own() -> Option<&'static Release> {
    static OWN: OnceLock<Option<Release>> = OnceLock::new();
    OWN.get_or_init(|| bundled(Version::own())).as_ref()
}

/// The answer of `/repos/…/releases/latest`. A release that lacks anything needed to check the file is none.
pub fn read(json: &str) -> Option<Release> {
    let v: Value = serde_json::from_str(json).ok()?;
    let text = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    if ["draft", "prerelease"].iter().any(|k| v.get(k).and_then(Value::as_bool).unwrap_or(false)) {
        return None;
    }
    let file = v.get("assets")?.as_array()?.iter().find(|a| text(a, "name") == FILE)?;
    let digest = text(file, "digest").to_lowercase();
    let (notes, localized) = parse_notes(&text(&v, "body"));
    let r = Release {
        version: Version::parse(&text(&v, "tag_name"))?,
        notes,
        localized,
        url: text(file, "browser_download_url"),
        api: text(file, "url"),
        size: file.get("size")?.as_u64()?,
        sum: digest.strip_prefix("sha256:")?.into(),
        page: text(&v, "html_url"),
    };
    let ours = r.url.starts_with(&format!("https://github.com/{REPO}/releases/download/"))
        && r.api.starts_with(&format!("https://api.github.com/repos/{REPO}/releases/assets/"))
        && r.page.starts_with(&format!("https://github.com/{REPO}/releases/"));
    let whole = r.sum.len() == 64 && r.sum.bytes().all(|b| b.is_ascii_hexdigit()) && (1..=LARGEST).contains(&r.size);
    (ours && whole).then_some(r)
}

type LocalizedNotes = Vec<(Lang, Vec<Note>)>;

fn note_lang(title: &str) -> Option<Lang> {
    match title.trim().to_lowercase().as_str() {
        "english" | "en" => Some(Lang::En),
        "tiếng việt" | "tieng viet" | "vietnamese" | "vi" => Some(Lang::Vi),
        "polski" | "polish" | "pl" => Some(Lang::Pl),
        _ => None,
    }
}

fn is_rule(s: &str) -> bool {
    let mut chars = s.chars().filter(|c| !c.is_whitespace());
    let Some(mark @ ('-' | '*' | '_')) = chars.next() else { return false };
    chars.next() == Some(mark) && chars.next() == Some(mark) && chars.all(|c| c == mark)
}

fn bucket(localized: &mut LocalizedNotes, lang: Lang) -> &mut Vec<Note> {
    let pos = localized.iter().position(|(l, _)| *l == lang).unwrap_or_else(|| {
        localized.push((lang, vec![]));
        localized.len() - 1
    });
    &mut localized[pos].1
}

fn push_note(list: &mut Vec<Note>, note: Note, on: bool) {
    if let (true, Note::Text(text), Some(Note::Item(t) | Note::Text(t))) = (on, &note, list.last_mut()) {
        t.push(' ');
        t.push_str(text);
    } else {
        list.push(note);
    }
}

/// Parse all notes for older releases and each language independently for newer ones.
fn parse_notes(md: &str) -> (Vec<Note>, LocalizedNotes) {
    let mut all = vec![];
    let mut localized = vec![];
    let mut current: Option<(Lang, usize)> = None;
    let mut on = false;
    for l in md.lines().map(str::trim) {
        if l.is_empty() || l.starts_with("<!--") {
            on = false;
            continue;
        }
        if is_rule(l) {
            current = None;
            on = false;
            continue;
        }
        let level = l.bytes().take_while(|&b| b == b'#').count();
        let note = if level > 0 {
            on = false;
            let title = plain(&l[level..]);
            if let Some(lang) = note_lang(&title) {
                current = Some((lang, level));
                all.push(Note::Head(title));
                continue;
            }
            if current.is_some_and(|(_, cur_level)| level <= cur_level) {
                current = None;
            }
            Note::Head(title)
        } else if let Some(t) = l.strip_prefix("- ").or_else(|| l.strip_prefix("* ")) {
            Note::Item(plain(t))
        } else {
            Note::Text(plain(l))
        };
        let text = match &note {
            Note::Head(t) | Note::Item(t) | Note::Text(t) => t,
        };
        if text.is_empty() {
            continue;
        }
        if let Some((lang, _)) = current {
            push_note(bucket(&mut localized, lang), note.clone(), on);
        }
        push_note(&mut all, note, on);
        on = level == 0;
    }
    all.truncate(60);
    for (_, notes) in &mut localized {
        notes.truncate(60);
    }
    localized.retain(|(_, notes)| !notes.is_empty());
    (all, localized)
}
/// Without the signs that make words bold, and with links reduced to their words.
fn plain(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(a) = rest.find('[') {
        let Some((b, c)) = rest[a..].find("](").and_then(|b| Some((a + b, a + b + rest[a + b..].find(')')?))) else { break };
        out += &rest[..a];
        out += &rest[a + 1..b];
        rest = &rest[c + 1..];
    }
    out += rest;
    out.replace("**", "").replace('`', "").trim().chars().take(400).collect()
}

/// Kept in `update.json`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Memory {
    /// The version that ran last.
    pub ran: String,
    /// The newest one the user was told about.
    pub told: String,
    /// One that did not start and was taken back.
    pub failed: String,
}
#[derive(Clone, Debug, PartialEq)]
pub enum News {
    Updated,
    Failed(String),
}
impl Memory {
    /// Called once at every start: is there something to say about the version now running?
    pub fn begin(&mut self, own: Version) -> Option<News> {
        let was = Version::parse(&std::mem::replace(&mut self.ran, own.to_string()));
        match std::mem::take(&mut self.failed) {
            f if !f.is_empty() => Some(News::Failed(f)),
            _ => was.filter(|w| *w < own).map(|_| News::Updated),
        }
    }
    /// Whether this version is still news. It is only once.
    pub fn tell(&mut self, v: Version) -> bool {
        let new = Version::parse(&self.told).is_none_or(|t| t < v);
        if new {
            self.told = v.to_string();
        }
        new
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(change: impl Fn(&mut Value)) -> Option<Release> {
        let mut v = serde_json::json!({
            "tag_name": "v0.3.0", "draft": false, "prerelease": false, "html_url": "https://github.com/AzmuthGM/azmuth-dock/releases/tag/v0.3.0",
            "body": "## New\r\n\r\n- **Updates** from the [program](https://x.y/z) itself,\r\n  with `notes`\r\n* Second\r\n\r\nThanks!\r\n",
            "assets": [{
                "name": "azmuth-dock.exe", "size": 3000000, "digest": "sha256:BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD",
                "url": "https://api.github.com/repos/AzmuthGM/azmuth-dock/releases/assets/1",
                "browser_download_url": "https://github.com/AzmuthGM/azmuth-dock/releases/download/v0.3.0/azmuth-dock.exe",
            }],
        });
        change(&mut v);
        read(&v.to_string())
    }

    #[test]
    fn versions() {
        let v = |s| Version::parse(s);
        assert_eq!(v("v0.2.10"), Some(Version(0, 2, 10)));
        assert!(v("0.2.10") > v("0.2.9") && v("1.0.0") > v("0.99.99"));
        for bad in ["", "v", "1.2", "1.2.3.4", "0.3.0-beta", "1.+2.3", "1.2.99999999999"] {
            assert_eq!(v(bad), None, "{bad}");
        }
        assert_eq!(Version::own().to_string(), env!("CARGO_PKG_VERSION"));
    }
    #[test]
    fn a_release() {
        let r = answer(|_| {}).unwrap();
        assert_eq!((r.version, r.size), (Version(0, 3, 0), 3_000_000));
        assert!(r.sum.starts_with("ba7816bf"));
        assert_eq!(r.notes, [Note::Head("New".into()), Note::Item("Updates from the program itself, with notes".into()), Note::Item("Second".into()), Note::Text("Thanks!".into())]);
    }
    #[test]
    fn localized_notes() {
        let r = answer(|v| {
            v["body"] = "### English\r\n#### New\r\n- Updates\r\n  with details\r\n### Tiếng Việt\r\n#### Điểm mới\r\n- Bản dịch\r\n### Polski\r\n- Nowości\r\n---\r\n[Portable EXE](https://x.y/) · [Windows MSI](https://x.y/)".into();
        }).unwrap();
        assert_eq!(r.notes_for(Lang::En), [Note::Head("New".into()), Note::Item("Updates with details".into())]);
        assert_eq!(r.notes_for(Lang::Vi), [Note::Head("Điểm mới".into()), Note::Item("Bản dịch".into())]);
        assert_eq!(r.notes_for(Lang::Pl), [Note::Item("Nowości".into())]);
        assert_eq!(r.notes_for(Lang::Auto), r.notes_for(Lang::En));
    }

    #[test]
    fn localized_notes_fallback() {
        let r = answer(|v| v["body"] = "### English\n- Updates\n### Tiếng Việt\n- Bản dịch".into()).unwrap();
        assert_eq!(r.notes_for(Lang::Pl), r.notes_for(Lang::En));
        let legacy = answer(|_| {}).unwrap();
        assert_eq!(legacy.notes_for(Lang::Vi), legacy.notes.as_slice());
        let long = answer(|v| v["body"] = format!("### English\n{}### Tiếng Việt\n- Bản dịch", "- Updates\n".repeat(65)).into()).unwrap();
        assert_eq!(long.notes_for(Lang::En).len(), 60);
        assert_eq!(long.notes_for(Lang::Vi), [Note::Item("Bản dịch".into())]);
    }

    #[test]
    fn bundled_own_release_has_localized_notes() {
        let r = own().expect("current version should have a CHANGELOG.md section");
        assert_eq!(r.version, Version::own());
        assert!(!r.notes_for(Lang::En).is_empty());
        assert!(!r.notes_for(Lang::Vi).is_empty());
        assert!(!r.notes_for(Lang::Pl).is_empty());
        assert!(r.page.ends_with(&format!("/v{}", Version::own())));
    }

    /// Whatever cannot be checked, or comes from somewhere else, is not offered.
    #[test]
    fn not_a_release() {
        assert_eq!(answer(|v| v["prerelease"] = true.into()), None);
        assert_eq!(answer(|v| v["assets"][0]["name"] = "smooth-arm64.exe".into()), None);
        assert_eq!(answer(|v| v["assets"][0]["digest"] = Value::Null), None);
        assert_eq!(answer(|v| v["assets"][0]["digest"] = "sha256:12".into()), None);
        assert_eq!(answer(|v| v["assets"][0]["size"] = (1u64 << 40).into()), None);
        assert_eq!(answer(|v| v["assets"][0]["browser_download_url"] = "https://github.com/fursonek/smooth-shell/releases/download/v0.3.0/azmuth-dock.exe".into()), None);
        assert_eq!(answer(|v| v["assets"][0]["browser_download_url"] = "http://github.com/fursonek/smooth/releases/download/v0.3.0/azmuth-dock.exe".into()), None);
        assert_eq!(read(r#"{"message": "Not Found"}"#), None);
    }
    #[test]
    fn told_once() {
        let mut m = Memory::default();
        assert!(m.tell(Version(0, 3, 0)) && !m.tell(Version(0, 3, 0)) && !m.tell(Version(0, 2, 9)) && m.tell(Version(0, 3, 1)));
    }
    #[test]
    fn after_an_update() {
        let mut m = Memory::default();
        // The very first start is no update.
        assert_eq!(m.begin(Version(0, 2, 0)), None);
        assert_eq!(m.begin(Version(0, 3, 0)), Some(News::Updated));
        assert_eq!(m.begin(Version(0, 3, 0)), None);
        // Back to an old one by hand.
        assert_eq!(m.begin(Version(0, 2, 0)), None);
        m.failed = "0.3.1".into();
        assert_eq!(m.begin(Version(0, 2, 0)), Some(News::Failed("0.3.1".into())));
        assert_eq!(m.begin(Version(0, 2, 0)), None);
    }
}

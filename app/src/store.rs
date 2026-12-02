//! Saved data: posts, profile and settings.

use crate::i18n::t;
use chrono::{Local, NaiveDate};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::RwLock;

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Post {
    pub id: u64,
    pub title: String,
    pub text: String,
    /// Audience, goal, first comment and other notes (not published).
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub planned: Option<NaiveDate>,
    #[serde(default)]
    pub image_path: Option<String>,
    #[serde(default)]
    pub image_hint: String,
    /// Marked to publish now.
    #[serde(default)]
    pub ready: bool,
    #[serde(default)]
    pub published: bool,
    #[serde(default)]
    pub published_at: Option<String>,
    #[serde(default)]
    pub published_via: String,
    #[serde(default)]
    pub linkedin_url: Option<String>,
    #[serde(default)]
    pub created_at: String,
}

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Change {
    pub date: String,
    pub text: String,
}

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct ProfileItem {
    pub id: u64,
    /// Built-in section: headline, about, experience, skills. Empty for custom ones.
    #[serde(default)]
    pub key: String,
    pub label: String,
    /// LinkedIn's character limit (0 = none).
    pub limit: usize,
    /// The new version prepared with AI.
    pub draft: String,
    /// What is on LinkedIn today.
    pub on_linkedin: String,
    #[serde(default)]
    pub history: Vec<Change>,
    #[serde(default)]
    pub custom: bool,
}

impl ProfileItem {
    pub fn pending(&self) -> bool {
        self.draft.trim() != self.on_linkedin.trim()
    }

    /// The section's name in the current language.
    pub fn display_label(&self) -> String {
        match self.key.as_str() {
            "headline" => t("Headline", "Titular").into(),
            "about" => t("About", "Acerca de").into(),
            "experience" => t("Experience: current role", "Experiencia: puesto actual").into(),
            "skills" => t("Skills (one per line)", "Habilidades (una por línea)").into(),
            _ => self.label.clone(),
        }
    }
}

fn default_lang() -> String {
    "en".into()
}

pub const GEMINI_MODEL: &str = "gemini-3.1-flash-image";
/// Models of earlier versions that are replaced by the current default.
const OLD_GEMINI_MODELS: [&str; 2] = ["gemini-2.5-flash-image", "gemini-2.5-flash-image-preview"];

fn default_openrouter_model() -> String {
    "google/gemini-3.1-flash-image".into()
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Settings {
    #[serde(default = "default_lang")]
    pub language: String,
    /// Secret: kept only in this computer's credentials file, never in the data folder.
    #[serde(default, skip_serializing)]
    pub gemini_key: String,
    pub gemini_model: String,
    /// Who creates the images: "cloudflare" (free), "openrouter" or "gemini".
    #[serde(default)]
    pub image_provider: String,
    /// Secret: kept only in this computer's credentials file, never in the data folder.
    #[serde(default, skip_serializing)]
    pub cloudflare_account: String,
    /// Secret: kept only in this computer's credentials file, never in the data folder.
    #[serde(default, skip_serializing)]
    pub cloudflare_token: String,
    /// Secret: kept only in this computer's credentials file, never in the data folder.
    #[serde(default, skip_serializing)]
    pub openrouter_key: String,
    #[serde(default = "default_openrouter_model")]
    pub openrouter_model: String,
    pub aspect: String,
    pub image_style: String,
    pub auto_image: bool,
    /// Secret: kept only in this computer's credentials file, never in the data folder.
    #[serde(default, skip_serializing)]
    pub linkedin_token: String,
    pub linkedin_version: String,
    pub person_urn: String,
    pub person_name: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: default_lang(),
            gemini_key: String::new(),
            gemini_model: GEMINI_MODEL.into(),
            image_provider: "cloudflare".into(),
            cloudflare_account: String::new(),
            cloudflare_token: String::new(),
            openrouter_key: String::new(),
            openrouter_model: default_openrouter_model(),
            aspect: "1:1".into(),
            image_style: "Professional, clean and modern illustration with sober colours and blue accents, \
                          suitable for LinkedIn. Simple composition with one clear visual idea."
                .into(),
            auto_image: true,
            linkedin_token: String::new(),
            linkedin_version: "202606".into(),
            person_urn: String::new(),
            person_name: String::new(),
        }
    }
}

pub const FORMAT: &str = "amatla";
pub const SCHEMA_VERSION: u32 = 1;
pub const DATA_FILE: &str = "amatla-data.json";
pub const SCHEMA_FILE: &str = "amatla-data.schema.json";
const OLD_DATA_FILE: &str = "datos.json";
const SCHEMA_TEXT: &str = include_str!("../schema/amatla-data.schema.json");

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Store {
    #[serde(rename = "$schema", default)]
    pub schema: String,
    #[serde(default)]
    pub format: String,
    #[serde(default)]
    pub schema_version: u32,
    pub posts: Vec<Post>,
    pub profile: Vec<ProfileItem>,
    #[serde(default)]
    pub settings: Settings,
    pub next_id: u64,
}

pub fn now_text() -> String {
    Local::now().format("%Y-%m-%d %H:%M").to_string()
}

fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf))
}

pub fn is_portable() -> bool {
    exe_dir().map(|d| d.join("portable.txt").exists() || d.join("AmatlaData").is_dir()).unwrap_or(false)
}

/// This computer's own folder for Amatla: beside the program in the portable version
/// (a `portable.txt` file or an `AmatlaData` folder next to it), otherwise the system's
/// application-data folder. Keys and the chosen data location are kept here.
pub fn base_dir() -> PathBuf {
    if is_portable() {
        if let Some(d) = exe_dir() {
            return d.join("AmatlaData");
        }
    }
    let base = if cfg!(target_os = "windows") {
        std::env::var("APPDATA").map(PathBuf::from).ok()
    } else if cfg!(target_os = "macos") {
        std::env::var("HOME").ok().map(|h| PathBuf::from(h).join("Library").join("Application Support"))
    } else {
        std::env::var("XDG_DATA_HOME")
            .map(PathBuf::from)
            .ok()
            .or_else(|| std::env::var("HOME").ok().map(|h| PathBuf::from(h).join(".local").join("share")))
    };
    base.unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
        .join("Amatla")
}

#[derive(Serialize, Deserialize, Default)]
struct Location {
    #[serde(default)]
    data_dir: Option<String>,
}

fn location_file() -> PathBuf {
    base_dir().join("location.json")
}

static DATA_DIR: RwLock<Option<PathBuf>> = RwLock::new(None);

/// The folder chosen for posts, profile and images (the default is `base_dir`).
pub fn data_dir() -> PathBuf {
    if let Some(d) = DATA_DIR.read().ok().and_then(|g| g.clone()) {
        return d;
    }
    let chosen = std::fs::read_to_string(location_file())
        .ok()
        .and_then(|t| serde_json::from_str::<Location>(&t).ok())
        .and_then(|l| l.data_dir)
        .filter(|d| !d.trim().is_empty())
        .map(PathBuf::from);
    let d = chosen.unwrap_or_else(base_dir);
    if let Ok(mut g) = DATA_DIR.write() {
        *g = Some(d.clone());
    }
    d
}

/// True when the person picked a folder other than the default one.
pub fn custom_data_dir() -> bool {
    data_dir() != base_dir()
}

/// Remember a new data folder (None = back to the default).
pub fn set_data_dir(dir: Option<&Path>) -> Result<(), String> {
    std::fs::create_dir_all(base_dir()).map_err(|e| e.to_string())?;
    let loc = Location { data_dir: dir.map(|d| d.to_string_lossy().to_string()) };
    let text = serde_json::to_string_pretty(&loc).map_err(|e| e.to_string())?;
    std::fs::write(location_file(), text).map_err(|e| e.to_string())?;
    if let Ok(mut g) = DATA_DIR.write() {
        *g = Some(dir.map(Path::to_path_buf).unwrap_or_else(base_dir));
    }
    Ok(())
}

pub fn images_dir() -> PathBuf {
    data_dir().join("images")
}

/// Whether a folder already holds Amatla data.
pub fn has_data(dir: &Path) -> bool {
    dir.join(DATA_FILE).exists() || dir.join(OLD_DATA_FILE).exists()
}

#[derive(Serialize, Deserialize, Default)]
struct Credentials {
    #[serde(default)]
    gemini_key: String,
    #[serde(default)]
    linkedin_token: String,
    #[serde(default)]
    cloudflare_account: String,
    #[serde(default)]
    cloudflare_token: String,
    #[serde(default)]
    openrouter_key: String,
}

fn credentials_file() -> PathBuf {
    base_dir().join("credentials.json")
}

/// Image paths are kept relative to the data folder inside the file, so the whole
/// folder can be moved or synced; in memory they are full paths.
fn to_relative(path: &str, dir: &Path) -> String {
    match Path::new(path).strip_prefix(dir) {
        Ok(rel) => rel.to_string_lossy().replace('\\', "/"),
        Err(_) => path.to_string(),
    }
}

fn to_absolute(path: &str, dir: &Path) -> String {
    let p = Path::new(path);
    if p.is_absolute() {
        path.to_string()
    } else {
        let rel: PathBuf = path.split(['/', '\\']).filter(|c| !c.is_empty()).collect();
        dir.join(rel).to_string_lossy().to_string()
    }
}

impl Store {
    pub fn new_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    /// Read the data file of a folder (new name first, then the first version's).
    fn read_from(dir: &Path) -> Option<Result<Store, String>> {
        let file = [DATA_FILE, OLD_DATA_FILE].iter().map(|f| dir.join(f)).find(|f| f.exists())?;
        Some(
            std::fs::read_to_string(&file)
                .map_err(|e| e.to_string())
                .and_then(|t| serde_json::from_str::<Store>(&t).map_err(|e| e.to_string()))
                .map(|mut s| {
                    for p in s.posts.iter_mut() {
                        if let Some(ip) = &p.image_path {
                            p.image_path = Some(to_absolute(ip, dir));
                        }
                    }
                    s
                }),
        )
    }

    /// Load data; with none, prepare examples. Returns (data, was_new).
    pub fn load() -> (Store, bool) {
        let dir = data_dir();
        let (mut s, fresh) = match Store::read_from(&dir) {
            Some(Ok(s)) => (s, false),
            Some(Err(_)) => {
                let stamp = Local::now().format("%Y%m%d-%H%M%S");
                let _ = std::fs::copy(dir.join(DATA_FILE), dir.join(format!("amatla-data-damaged-{stamp}.json")));
                (Store::sample(), true)
            }
            None => (Store::sample(), true),
        };
        s.migrate();
        s.load_credentials();
        (s, fresh)
    }

    /// Open the data that is already in another folder (keys stay as they are).
    pub fn load_from(dir: &Path) -> Result<Store, String> {
        let mut s = match Store::read_from(dir) {
            Some(r) => r?,
            None => return Err(t("No Amatla data in that folder.", "No hay datos de Amatla en esa carpeta.").into()),
        };
        s.migrate();
        s.load_credentials();
        Ok(s)
    }

    fn load_credentials(&mut self) {
        let creds = std::fs::read_to_string(credentials_file())
            .ok()
            .and_then(|t| serde_json::from_str::<Credentials>(&t).ok())
            .unwrap_or_default();
        // Keys saved inside the data file by the first version move to the credentials file.
        if self.settings.gemini_key.is_empty() {
            self.settings.gemini_key = creds.gemini_key;
        }
        if self.settings.linkedin_token.is_empty() {
            self.settings.linkedin_token = creds.linkedin_token;
        }
        self.settings.cloudflare_account = creds.cloudflare_account;
        self.settings.cloudflare_token = creds.cloudflare_token;
        self.settings.openrouter_key = creds.openrouter_key;
        // Data from before there was a choice: keep Gemini for whoever already had a key.
        if self.settings.image_provider.is_empty() {
            self.settings.image_provider = if self.settings.gemini_key.trim().is_empty() { "cloudflare" } else { "gemini" }.into();
        }
    }

    /// Give built-in profile sections their key (data saved by the first version).
    fn migrate(&mut self) {
        if OLD_GEMINI_MODELS.contains(&self.settings.gemini_model.trim()) {
            self.settings.gemini_model = GEMINI_MODEL.into();
        }
        for p in self.profile.iter_mut().filter(|p| !p.custom && p.key.is_empty()) {
            let l = p.label.to_lowercase();
            p.key = if l.starts_with("titular") || l.starts_with("headline") {
                "headline"
            } else if l.starts_with("acerca") || l.starts_with("about") {
                "about"
            } else if l.starts_with("experiencia") || l.starts_with("experience") {
                "experience"
            } else if l.starts_with("habilidades") || l.starts_with("skills") {
                "skills"
            } else {
                ""
            }
            .into();
        }
    }

    pub fn save(&self) -> Result<(), String> {
        self.save_to(&data_dir())?;
        // Keys go to this computer's own folder only.
        let base = base_dir();
        std::fs::create_dir_all(&base).map_err(|e| e.to_string())?;
        let creds = Credentials {
            gemini_key: self.settings.gemini_key.clone(),
            linkedin_token: self.settings.linkedin_token.clone(),
            cloudflare_account: self.settings.cloudflare_account.clone(),
            cloudflare_token: self.settings.cloudflare_token.clone(),
            openrouter_key: self.settings.openrouter_key.clone(),
        };
        let text = serde_json::to_string_pretty(&creds).map_err(|e| e.to_string())?;
        std::fs::write(credentials_file(), text).map_err(|e| e.to_string())
    }

    /// Write the data file (and its schema) into a folder.
    pub fn save_to(&self, dir: &Path) -> Result<(), String> {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let mut out = self.clone();
        out.schema = format!("./{SCHEMA_FILE}");
        out.format = FORMAT.into();
        out.schema_version = SCHEMA_VERSION;
        for p in out.posts.iter_mut() {
            if let Some(ip) = &p.image_path {
                p.image_path = Some(to_relative(ip, dir));
            }
        }
        let tmp = dir.join(format!("{DATA_FILE}.tmp"));
        let text = serde_json::to_string_pretty(&out).map_err(|e| e.to_string())?;
        std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, dir.join(DATA_FILE)).map_err(|e| e.to_string())?;
        let schema = dir.join(SCHEMA_FILE);
        if std::fs::read_to_string(&schema).map(|t| t != SCHEMA_TEXT).unwrap_or(true) {
            let _ = std::fs::write(schema, SCHEMA_TEXT);
        }
        Ok(())
    }

    /// Copy everything (data and images) into another folder and switch to it.
    /// Data already there is kept as a backup copy first. The old folder is left as it was.
    pub fn move_to(&mut self, dir: &Path) -> Result<(), String> {
        std::fs::create_dir_all(dir.join("images")).map_err(|e| e.to_string())?;
        let stamp = Local::now().format("%Y%m%d-%H%M%S");
        if dir.join(DATA_FILE).exists() {
            std::fs::rename(dir.join(DATA_FILE), dir.join(format!("amatla-data-backup-{stamp}.json")))
                .map_err(|e| e.to_string())?;
        }
        for p in self.posts.iter_mut() {
            let Some(src) = p.image_path.clone() else { continue };
            let src = PathBuf::from(src);
            let Some(name) = src.file_name() else { continue };
            let dest = dir.join("images").join(name);
            if src.exists() && src != dest {
                std::fs::copy(&src, &dest).map_err(|e| e.to_string())?;
            }
            if dest.exists() {
                p.image_path = Some(dest.to_string_lossy().to_string());
            }
        }
        self.save_to(dir)?;
        set_data_dir(Some(dir))
    }

    pub fn default_profile(&mut self) {
        let items = [
            ("headline", "Headline", 220),
            ("about", "About", 2600),
            ("experience", "Experience: current role", 2000),
            ("skills", "Skills (one per line)", 0),
        ];
        for (key, label, limit) in items {
            let id = self.new_id();
            self.profile.push(ProfileItem {
                id,
                key: key.into(),
                label: label.into(),
                limit,
                ..Default::default()
            });
        }
    }

    pub fn sample() -> Store {
        let mut s = Store::default();
        s.default_profile();
        s.profile[0].on_linkedin = "IT Manager".into();
        s.profile[0].draft = "IT Manager | Digital transformation in hospitality | AI-driven automation".into();
        s.profile[1].on_linkedin = "Write your current \"About\" section here.".into();
        s.profile[1].draft = s.profile[1].on_linkedin.clone();

        let today = Local::now().date_naive();
        let samples = [
            (
                "Example: 3 lessons from automating processes",
                "This year we automated repetitive tasks in our IT department.\n\n\
                 What we learned:\n1. Start with whatever takes the most time.\n2. Measure before and after.\n\
                 3. Involve the team from day one.\n\nWhich process would you automate first?\n\n#DigitalTransformation #AI",
                Some(2),
                true,
            ),
            (
                "Example: AI as an assistant, not a replacement",
                "Using AI every day doesn't mean we stop thinking.\n\nIt means spending more time deciding \
                 and less time writing from scratch.\n\n#Productivity #ArtificialIntelligence",
                Some(5),
                false,
            ),
            (
                "Example: information security for small teams",
                "You don't need a big budget to start protecting your information.\n\n\
                 Unique passwords, two-step verification and tested backups already make a big difference.",
                None,
                false,
            ),
        ];
        for (title, text, days, ready) in samples {
            let id = s.new_id();
            s.posts.push(Post {
                id,
                title: title.into(),
                text: text.into(),
                source: "Example".into(),
                planned: days.map(|d| today + chrono::Duration::days(d)),
                ready,
                created_at: now_text(),
                ..Default::default()
            });
        }
        let id = s.new_id();
        s.posts.push(Post {
            id,
            title: "Example: a post already published".into(),
            text: "This is an example of a post that was already published. It appears in the Log.".into(),
            source: "Example".into(),
            planned: Some(today - chrono::Duration::days(3)),
            published: true,
            published_at: Some((Local::now() - chrono::Duration::days(3)).format("%Y-%m-%d %H:%M").to_string()),
            published_via: "Manual".into(),
            created_at: now_text(),
            ..Default::default()
        });
        s
    }
}

/// Remove Markdown that LinkedIn doesn't show (**bold**, # headings).
pub fn strip_markdown(text: &str) -> String {
    text.lines()
        .map(|l| {
            let t = l.trim_start();
            let rest = t.trim_start_matches('#');
            let t = if t.starts_with('#') && rest.starts_with(' ') { rest.trim_start() } else { l };
            t.replace("**", "").replace("__", "")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn is_heading(line: &str) -> Option<String> {
    let t = line.trim().trim_matches(|c| c == '*' || c == '#' || c == '_' || c == ' ');
    if t.is_empty() || t.chars().count() > 90 {
        return None;
    }
    let low = t.to_lowercase();
    let starts = [
        "post ", "publicación ", "publicacion ", "mensaje ", "message ", "día ", "dia ", "day ", "semana ", "week ",
    ];
    if starts.iter().any(|p| low.starts_with(p))
        && low
            .split_whitespace()
            .nth(1)
            .map(|w| w.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false))
            .unwrap_or(false)
    {
        Some(t.to_string())
    } else {
        None
    }
}

/// Split pasted text (e.g. Claude's answer) into several posts. Returns (title, text).
pub fn split_bulk(input: &str, clean: bool) -> Vec<(String, String)> {
    let mut blocks: Vec<(Option<String>, Vec<String>)> = vec![(None, vec![])];
    let has_sep = input.lines().any(is_separator);
    for line in input.lines() {
        if has_sep && is_separator(line) {
            blocks.push((None, vec![]));
            continue;
        }
        if !has_sep {
            if let Some(h) = is_heading(line) {
                blocks.push((Some(h), vec![]));
                continue;
            }
        } else if let Some(h) = is_heading(line) {
            let last = blocks.last_mut().unwrap();
            if last.0.is_none() && last.1.iter().all(|l| l.trim().is_empty()) {
                last.0 = Some(h);
                continue;
            }
        }
        blocks.last_mut().unwrap().1.push(line.to_string());
    }
    let mut out = vec![];
    for (head, lines) in blocks {
        let body = lines.join("\n");
        let body = if clean { strip_markdown(&body) } else { body };
        let body = body.trim().to_string();
        if body.is_empty() {
            continue;
        }
        let title = head.unwrap_or_else(|| title_from(&body));
        out.push((title, body));
    }
    out
}

fn is_separator(line: &str) -> bool {
    let t = line.trim();
    t.len() >= 3 && (t.chars().all(|c| c == '-') || t.chars().all(|c| c == '*') || t.chars().all(|c| c == '='))
}

pub fn title_from(body: &str) -> String {
    let first = body.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
    let mut t: String = first.chars().take(60).collect();
    if first.chars().count() > 60 {
        t.push('…');
    }
    if t.is_empty() {
        crate::i18n::t("Untitled post", "Mensaje sin título").into()
    } else {
        t
    }
}

pub fn save_image_bytes(post_id: u64, bytes: &[u8], ext: &str) -> Result<String, String> {
    let dir = images_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let stamp = Local::now().format("%Y%m%d-%H%M%S");
    let path = dir.join(format!("post-{post_id}-{stamp}.{ext}"));
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    Ok(path.to_string_lossy().to_string())
}

pub fn import_image(post_id: u64, src: &Path) -> Result<String, String> {
    let bytes = std::fs::read(src).map_err(|e| e.to_string())?;
    image::load_from_memory(&bytes)
        .map_err(|_| t("That file isn't an image that can be read.", "Ese archivo no es una imagen que se pueda leer.").to_string())?;
    let ext = src.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_else(|| "png".into());
    save_image_bytes(post_id, &bytes, &ext)
}

// ---------------------------------------------------------------- Markdown import / export

/// A post read from a Markdown file.
pub struct MdPost {
    pub title: String,
    pub text: String,
    pub notes: String,
    pub hint: String,
    pub planned: Option<NaiveDate>,
}

const MONTH_WORDS: [(&str, u32); 24] = [
    ("ene", 1), ("feb", 2), ("mar", 3), ("abr", 4), ("may", 5), ("jun", 6),
    ("jul", 7), ("ago", 8), ("sep", 9), ("oct", 10), ("nov", 11), ("dic", 12),
    ("jan", 1), ("apr", 4), ("aug", 8), ("dec", 12), ("set", 9), ("febr", 2),
    ("marz", 3), ("abri", 4), ("mayo", 5), ("juni", 6), ("juli", 7), ("agos", 8),
];

/// Reads a date such as "lun 9 nov", "9 nov 2026" or "2026-11-09". Ranges ("2-6 nov")
/// and vague text ("sin fecha", "cuanto antes") give None.
pub fn parse_loose_date(text: &str, default_year: i32) -> Option<NaiveDate> {
    let t = text.trim().to_lowercase();
    if let Ok(d) = NaiveDate::parse_from_str(t.get(..10).unwrap_or(""), "%Y-%m-%d") {
        return Some(d);
    }
    let words: Vec<&str> = t.split(|c: char| c.is_whitespace() || c == ',' || c == '.').filter(|w| !w.is_empty()).collect();
    let days: Vec<u32> = words.iter().filter_map(|w| w.parse::<u32>().ok()).filter(|d| (1..=31).contains(d)).collect();
    if days.len() != 1 || words.iter().any(|w| w.contains('-')) {
        return None;
    }
    let month = words.iter().rev().find_map(|w| {
        let w: String = w.chars().take(4).collect();
        MONTH_WORDS.iter().find(|(m, _)| w.starts_with(m)).map(|(_, n)| *n)
    })?;
    let year = words.iter().filter_map(|w| w.parse::<i32>().ok()).find(|y| *y > 1999).unwrap_or(default_year);
    NaiveDate::from_ymd_opt(year, month, days[0])
}

/// Reads posts from Markdown in the layout used by AI-written campaign files:
/// each post is a `## ` heading (parts separated by " · ", e.g. `## P6 · lun 9 nov · ES · Topic`)
/// followed by notes and the post text inside a ``` block. Sections without a ``` block
/// (sources, checklists) are skipped.
pub fn parse_markdown_posts(md: &str, default_year: i32) -> Vec<MdPost> {
    let mut out = vec![];
    let mut sections: Vec<(String, Vec<&str>)> = vec![];
    for line in md.lines() {
        if let Some(h) = line.strip_prefix("## ") {
            sections.push((h.trim().to_string(), vec![]));
        } else if let Some(sec) = sections.last_mut() {
            sec.1.push(line);
        }
    }
    for (heading, lines) in sections {
        let mut body = vec![];
        let mut notes = vec![];
        let mut in_code = false;
        let mut got_code = false;
        for l in lines {
            if l.trim_start().starts_with("```") {
                if in_code {
                    in_code = false;
                    got_code = true;
                } else if !got_code {
                    in_code = true;
                }
                continue;
            }
            if in_code {
                body.push(l);
            } else if !l.trim().is_empty() && l.trim() != "---" {
                notes.push(l.trim().to_string());
            }
        }
        if !got_code {
            continue;
        }
        let text = strip_markdown(&body.join("\n")).trim().to_string();
        if text.is_empty() {
            continue;
        }
        let parts: Vec<&str> = heading.split(" · ").map(str::trim).collect();
        let (title, planned) = if parts.len() >= 4 {
            (format!("{} · {}", parts[0], parts[3..].join(" · ")), parse_loose_date(parts[1], default_year))
        } else {
            (heading.clone(), None)
        };
        if parts.len() >= 3 {
            notes.insert(0, format!("{}: {} · {}", t("Date / language in the file", "Fecha / idioma en el archivo"), parts[1], parts[2]));
        }
        let all_notes = notes.join("\n");
        let hint = all_notes
            .lines()
            .find_map(|l| {
                let low = l.to_lowercase();
                ["imagen sugerida:", "suggested image:"].iter().find_map(|k| low.find(k).map(|i| l[i + k.len()..].trim().to_string()))
            })
            .unwrap_or_default();
        out.push(MdPost { title, text, notes: all_notes, hint, planned });
    }
    out
}

/// The posts as a Markdown file with the same layout, so other tools (and people) can read it.
pub fn export_markdown(store: &Store) -> String {
    let mut s = String::new();
    s.push_str(&crate::tf!("# Posts · Amatla · {}\n\n", "# Publicaciones · Amatla · {}\n\n", now_text()));
    s.push_str(t(
        "Exported from Amatla. The app's own data is amatla-data.json; this file is only a readable copy.\n\n",
        "Exportado desde Amatla. Los datos de la app están en amatla-data.json; este archivo es solo una copia legible.\n\n",
    ));
    s.push_str(t("| # | Title | Planned | Status |\n|---|---|---|---|\n", "| # | Título | Planeado | Estado |\n|---|---|---|---|\n"));
    let status = |p: &Post| -> String {
        if p.published {
            crate::tf!("Published {}", "Publicado {}", p.published_at.clone().unwrap_or_default())
        } else if p.ready {
            t("Ready", "Listo").into()
        } else {
            t("Pending", "Pendiente").into()
        }
    };
    for (n, p) in store.posts.iter().enumerate() {
        let planned = p.planned.map(|d| d.format("%Y-%m-%d").to_string()).unwrap_or_default();
        s.push_str(&format!("| {} | {} | {} | {} |\n", n + 1, p.title.replace('|', "/"), planned, status(p)));
    }
    for p in &store.posts {
        let planned = p.planned.map(|d| d.format("%Y-%m-%d").to_string()).unwrap_or_else(|| t("no date", "sin fecha").into());
        s.push_str(&format!("\n---\n\n## {} · {} · {}\n\n", p.title, planned, status(p)));
        if !p.notes.trim().is_empty() {
            s.push_str(p.notes.trim());
            s.push_str("\n\n");
        }
        if let Some(u) = &p.linkedin_url {
            s.push_str(&format!("LinkedIn: {u}\n\n"));
        }
        s.push_str("```text\n");
        s.push_str(p.text.trim());
        s.push_str("\n```\n");
    }
    s
}

const DIAS: [&str; 7] = ["lun", "mar", "mié", "jue", "vie", "sáb", "dom"];
const MESES: [&str; 12] = ["ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic"];
const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// A date in words, in the current language.
pub fn fecha(d: NaiveDate) -> String {
    use chrono::Datelike;
    let wd = d.weekday().num_days_from_monday() as usize;
    let m = d.month0() as usize;
    if crate::i18n::is_en() {
        format!("{}, {} {}, {}", DAYS[wd], MONTHS[m], d.day(), d.year())
    } else {
        format!("{} {} {} {}", DIAS[wd], d.day(), MESES[m], d.year())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn splits_claude_answer() {
        let t = "Here you go:\n\n**Post 1: Leadership**\nText **one**\n#AI\n\n**Post 2 - Data**\nText two\n";
        let v = split_bulk(t, true);
        assert_eq!(v.len(), 3);
        assert_eq!(v[1].0, "Post 1: Leadership");
        assert_eq!(v[1].1, "Text one\n#AI");
        let v = split_bulk("uno\n---\ndos\n---\n", true);
        assert_eq!(v.len(), 2);
    }
    #[test]
    fn linkedin_escape() {
        assert_eq!(crate::api::little_text("Hola (mundo) #IA"), r"Hola \(mundo\) {hashtag|\#|IA}");
    }
    #[test]
    fn reads_campaign_markdown() {
        let md = "# Posts

| P1 | x |

---

## P6 · mar 10 nov · ES · Migrar sin perder clientes

Audiencia: PYME. Imagen sugerida: una captura del antes.

```text
Texto **uno**

#WordPress #SEO
```

Primer comentario: link

## P1 · semana 2-6 nov · ES · Otro

```text
Dos
```

## Fuentes

- algo
";
        let v = parse_markdown_posts(md, 2026);
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].title, "P6 · Migrar sin perder clientes");
        assert_eq!(v[0].text, "Texto uno

#WordPress #SEO");
        assert_eq!(v[0].planned, NaiveDate::from_ymd_opt(2026, 11, 10));
        assert_eq!(v[0].hint, "una captura del antes.");
        assert!(v[0].notes.contains("Primer comentario"));
        assert_eq!(v[1].planned, None);
    }
    #[test]
    fn dates_in_both_languages() {
        let d = NaiveDate::from_ymd_opt(2026, 12, 2).unwrap();
        crate::i18n::set(crate::i18n::Lang::En);
        assert_eq!(fecha(d), "Wed, Dec 2, 2026");
    }
}

#[cfg(test)]
mod folder_tests {
    use super::*;
    #[test]
    fn images_are_saved_relative_and_read_back_absolute() {
        let dir = std::env::temp_dir().join(format!("amatla-test-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("images")).unwrap();
        let img = dir.join("images").join("post-1.png");
        let mut s = Store::default();
        s.settings.gemini_key = "secret-key".into();
        s.settings.cloudflare_token = "secret-cf".into();
        s.settings.cloudflare_account = "secret-account".into();
        s.settings.openrouter_key = "secret-or".into();
        s.posts.push(Post { id: 1, title: "a".into(), text: "b".into(), image_path: Some(img.to_string_lossy().to_string()), ..Default::default() });
        s.save_to(&dir).unwrap();
        let text = std::fs::read_to_string(dir.join(DATA_FILE)).unwrap();
        assert!(text.contains(r#""images/post-1.png""#));
        assert!(text.contains(r#""schema_version": 1"#));
        for secret in ["secret-key", "secret-cf", "secret-account", "secret-or"] {
            assert!(!text.contains(secret), "keys must never be written to the data folder");
        }
        assert!(dir.join(SCHEMA_FILE).exists());
        let back = Store::read_from(&dir).unwrap().unwrap();
        assert_eq!(back.posts[0].image_path.as_deref(), Some(img.to_string_lossy().as_ref()));
        // the written file must validate as JSON with the declared schema reference
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["$schema"], "./amatla-data.schema.json");
        assert_eq!(v["format"], "amatla");
    }
}

#[cfg(test)]
mod real_file {
    /// Reads a real campaign file when AMATLA_MD points to one (skipped otherwise).
    #[test]
    fn reads_real_markdown_if_given() {
        let Ok(path) = std::env::var("AMATLA_MD") else { return };
        let md = std::fs::read_to_string(path).unwrap();
        for p in super::parse_markdown_posts(&md, 2026) {
            println!("{} | {:?} | {} chars | hint: {}", p.title, p.planned, p.text.chars().count(), p.hint.chars().take(50).collect::<String>());
        }
    }
}

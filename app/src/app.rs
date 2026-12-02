//! The window and its screens.

use crate::api;
use crate::i18n::{self, t, Lang};
use crate::tf;
use crate::store::{self, Change, Post, ProfileItem, Store};
use eframe::egui::{
    self, Align, Color32, CornerRadius, Layout, Margin, RichText, Sense, Stroke, TextureHandle, Vec2,
};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};

const ACCENT: Color32 = Color32::from_rgb(10, 102, 194);
const ACCENT_DARK: Color32 = Color32::from_rgb(0, 65, 130);
const BG: Color32 = Color32::from_rgb(243, 242, 239);
const BORDER: Color32 = Color32::from_rgb(222, 220, 216);
const MUTED: Color32 = Color32::from_rgb(96, 96, 96);
const TEXT: Color32 = Color32::from_rgb(29, 29, 29);
const GREEN: Color32 = Color32::from_rgb(5, 118, 66);
const GREEN_BG: Color32 = Color32::from_rgb(218, 241, 227);
const ORANGE: Color32 = Color32::from_rgb(168, 84, 0);
const ORANGE_BG: Color32 = Color32::from_rgb(253, 236, 206);
const RED: Color32 = Color32::from_rgb(180, 35, 24);
const RED_BG: Color32 = Color32::from_rgb(253, 226, 224);
const BLUE_BG: Color32 = Color32::from_rgb(226, 239, 252);
const POST_LIMIT: usize = 3000;

/// Third-party crates and their license texts, gathered by build.rs.
mod third_party {
    include!(concat!(env!("OUT_DIR"), "/third_party.rs"));
}

/// The Amatla logo (branding/Amatla-logo.png with transparent corners).
const LOGO_PNG: &[u8] = include_bytes!("../assets/amatla-logo-512.png");
/// A smaller copy for the logo inside the window.
const LOGO_SMALL_PNG: &[u8] = include_bytes!("../assets/amatla-logo-128.png");

pub fn icon() -> egui::IconData {
    icon_sized(256)
}

/// The app icon (the Amatla logo) at any size.
pub fn icon_sized(n: u32) -> egui::IconData {
    let img = image::load_from_memory(LOGO_PNG).expect("logo PNG").to_rgba8();
    let img = if img.width() == n { img } else { image::imageops::resize(&img, n, n, image::imageops::FilterType::Lanczos3) };
    egui::IconData { rgba: img.into_raw(), width: n, height: n }
}

/// The logo as a texture, for the header and the About screen.
fn logo_texture(ctx: &egui::Context) -> TextureHandle {
    let img = image::load_from_memory(LOGO_SMALL_PNG).expect("logo PNG").to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let color = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
    ctx.load_texture("amatla-logo", color, egui::TextureOptions::LINEAR)
}

/// Draw the logo in a square of side `side`.
fn logo(ui: &mut egui::Ui, tex: &TextureHandle, side: f32) {
    ui.add(egui::Image::new((tex.id(), egui::vec2(side, side))));
}

enum Job {
    Image { post_id: u64, request: api::ImageRequest },
    Publish { post_id: u64, token: String, version: String, author: String, title: String, text: String, image: Option<String> },
    Verify { token: String },
    CheckUpdate,
}

enum Done {
    Image { post_id: u64, result: Result<String, String> },
    Published { post_id: u64, result: Result<String, String> },
    Verified(Result<(String, String), String>),
    Update(Result<(String, String), String>),
}

fn spawn_worker(ctx: egui::Context, out: Sender<Done>) -> Sender<Job> {
    let (tx, rx) = channel::<Job>();
    std::thread::spawn(move || {
        while let Ok(job) = rx.recv() {
            let done = match job {
                Job::Image { post_id, request } => {
                    let result = api::create_image(&request)
                        .and_then(|(bytes, ext)| store::save_image_bytes(post_id, &bytes, &ext));
                    Done::Image { post_id, result }
                }
                Job::Publish { post_id, token, version, author, title, text, image } => {
                    let bytes = match &image {
                        Some(p) => match std::fs::read(p) {
                            Ok(b) => Some(b),
                            Err(e) => {
                                let _ = out.send(Done::Published { post_id, result: Err(tf!("Could not read the image: {}", "No se pudo leer la imagen: {}", e)) });
                                ctx.request_repaint();
                                continue;
                            }
                        },
                        None => None,
                    };
                    let result = api::linkedin_publish(&token, &version, &author, &title, &text, bytes);
                    Done::Published { post_id, result }
                }
                Job::Verify { token } => Done::Verified(api::linkedin_whoami(&token)),
                Job::CheckUpdate => Done::Update(api::latest_release()),
            };
            let _ = out.send(done);
            ctx.request_repaint();
        }
    });
    tx
}

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Posts,
    Registro,
    Perfil,
    Ajustes,
    Acerca,
}

#[derive(PartialEq, Clone, Copy)]
enum RegView {
    Publicados,
    SinPublicar,
}

pub struct App {
    store: Store,
    logo: TextureHandle,
    dirty: bool,
    persist: bool,
    save_error: Option<String>,
    tab: Tab,
    selected: Option<u64>,
    img_tx: Sender<Job>,
    net_tx: Sender<Job>,
    rx: Receiver<Done>,
    generating: HashSet<u64>,
    image_err: HashMap<u64, String>,
    publishing: HashSet<u64>,
    publish_err: HashMap<u64, String>,
    verifying: bool,
    verify_msg: Option<Result<String, String>>,
    textures: HashMap<String, Option<TextureHandle>>,
    show_bulk: bool,
    bulk_text: String,
    bulk_clean: bool,
    bulk_source: String,
    show_publish: bool,
    search: String,
    reg_view: RegView,
    toast: Option<(String, f64)>,
    /// Posts waiting for the person to confirm their deletion.
    confirm_delete: Vec<u64>,
    /// Also remove the image files of deleted posts.
    delete_images: bool,
    /// A chosen folder that already holds Amatla data: (folder, is the default folder).
    folder_prompt: Option<(PathBuf, bool)>,
    /// Start with Settings scrolled to the bottom (screenshots of the data folder card).
    settings_to_end: bool,
    show_key: bool,
    /// Checking GitHub for a newer version.
    checking_update: bool,
    /// Result of the last check: (latest version, its page) or an error.
    update_result: Option<Result<(String, String), String>>,
    /// Filter for the list of third-party licenses.
    license_filter: String,
    show_token: bool,
    new_section: String,
    screenshot: Option<PathBuf>,
    frames: u32,
    shot_requested: bool,
}

fn rgb_lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

const PALETTES: [(Color32, Color32); 5] = [
    (Color32::from_rgb(10, 102, 194), Color32::from_rgb(112, 181, 249)),
    (Color32::from_rgb(0, 95, 115), Color32::from_rgb(148, 210, 189)),
    (Color32::from_rgb(68, 55, 150), Color32::from_rgb(160, 140, 230)),
    (Color32::from_rgb(181, 80, 30), Color32::from_rgb(244, 172, 92)),
    (Color32::from_rgb(30, 60, 90), Color32::from_rgb(110, 150, 190)),
];

/// Dibuja una imagen de muestra (degradado) cuando todavía no hay imagen.
fn placeholder(ui: &mut egui::Ui, size: Vec2, seed: u64, label: Option<&str>) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let (a, b) = PALETTES[(seed as usize) % PALETTES.len()];
    let mut mesh = egui::Mesh::default();
    let mid = rgb_lerp(a, b, 0.5);
    mesh.colored_vertex(rect.left_top(), a);
    mesh.colored_vertex(rect.right_top(), mid);
    mesh.colored_vertex(rect.right_bottom(), b);
    mesh.colored_vertex(rect.left_bottom(), mid);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    let painter = ui.painter_at(rect);
    painter.add(egui::Shape::mesh(mesh));
    let w = rect.width();
    painter.circle_filled(rect.right_top() + egui::vec2(-w * 0.22, rect.height() * 0.3), w * 0.2, Color32::from_white_alpha(38));
    painter.circle_filled(rect.left_bottom() + egui::vec2(w * 0.2, -rect.height() * 0.18), w * 0.12, Color32::from_white_alpha(28));
    if let Some(t) = label {
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            t,
            egui::FontId::proportional(if w > 200.0 { 17.0 } else { 11.0 }),
            Color32::WHITE,
        );
    }
    resp
}

/// Name shown to people for each image service.
fn provider_name(p: &str) -> &'static str {
    match p {
        "gemini" => "Gemini",
        "openrouter" => "OpenRouter",
        _ => "Cloudflare",
    }
}

/// Paid models offered for OpenRouter (any other id can be typed in).
const OPENROUTER_MODELS: [(&str, &str); 4] = [
    ("google/gemini-3.1-flash-image", "Nano Banana 2 (Google)"),
    ("openai/gpt-image-2", "GPT Image 2 (OpenAI)"),
    ("bytedance-seed/seedream-5-0-lite", "Seedream 5.0 Lite (ByteDance)"),
    ("black-forest-labs/flux-3-image", "FLUX 3 (Black Forest Labs)"),
];

fn chip(ui: &mut egui::Ui, text: impl Into<String>, fg: Color32, bg: Color32) {
    let text = RichText::new(text.into()).color(fg).size(12.5);
    // A chip never breaks its text: if it doesn't fit on this row, it moves whole to the next one.
    let galley = egui::WidgetText::from(text.clone()).into_galley(
        ui,
        Some(egui::TextWrapMode::Extend),
        f32::INFINITY,
        egui::TextStyle::Body,
    );
    let needed = galley.size().x + 16.0;
    if ui.layout().main_wrap && needed > ui.available_width() && ui.available_width() < ui.max_rect().width() {
        ui.end_row();
    }
    egui::Frame::default()
        .fill(bg)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.add(egui::Label::new(text).wrap_mode(egui::TextWrapMode::Extend));
        });
}

fn card<R>(ui: &mut egui::Ui, selected: bool, add: impl FnOnce(&mut egui::Ui) -> R) -> egui::InnerResponse<R> {
    egui::Frame::default()
        .fill(if selected { Color32::from_rgb(245, 250, 255) } else { Color32::WHITE })
        .stroke(Stroke::new(if selected { 2.0_f32 } else { 1.0 }, if selected { ACCENT } else { BORDER }))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(14))
        .show(ui, add)
}

fn primary(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(text).color(Color32::WHITE).strong())
            .fill(ACCENT)
            .corner_radius(CornerRadius::same(16))
            .min_size(egui::vec2(0.0, 32.0)),
    )
}

fn secondary(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(text).color(ACCENT))
            .fill(Color32::WHITE)
            .stroke(Stroke::new(1.0_f32, ACCENT))
            .corner_radius(CornerRadius::same(16))
            .min_size(egui::vec2(0.0, 30.0)),
    )
}

fn section_title(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).size(20.0).strong().color(TEXT));
}

fn sources() -> [&'static str; 5] {
    ["Claude", "Gemini", "ChatGPT", t("Own", "Propio"), t("Other", "Otro")]
}

/// Show a file in the system's file manager.
fn reveal_file(path: &str) {
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("explorer").arg(format!("/select,{path}")).spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg("-R").arg(path).spawn();
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    if let Some(dir) = std::path::Path::new(path).parent() {
        let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
    }
}

fn open_folder(path: &std::path::Path) {
    let _ = std::fs::create_dir_all(path);
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("explorer").arg(path).spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(path).spawn();
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(path).spawn();
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, screenshot: Option<PathBuf>, start_tab: Option<String>, lang: Option<String>) -> Self {
        setup_style(&cc.egui_ctx);
        let (store, fresh) = Store::load();
        i18n::set(Lang::from_code(lang.as_deref().unwrap_or(&store.settings.language)));
        cc.egui_ctx.send_viewport_cmd(egui::ViewportCommand::Title(i18n::app_title().into()));
        let persist = screenshot.is_none();
        let (out_tx, rx) = channel();
        let img_tx = spawn_worker(cc.egui_ctx.clone(), out_tx.clone());
        let net_tx = spawn_worker(cc.egui_ctx.clone(), out_tx);
        let selected = store.posts.iter().find(|p| !p.published).map(|p| p.id);
        Self {
            logo: logo_texture(&cc.egui_ctx),
            store,
            dirty: fresh && persist,
            persist,
            save_error: None,
            tab: match start_tab.as_deref() {
                Some("registro") => Tab::Registro,
                Some("perfil") => Tab::Perfil,
                Some("ajustes") | Some("datos") => Tab::Ajustes,
                Some("acerca") | Some("about") => Tab::Acerca,
                _ => Tab::Posts,
            },
            selected,
            img_tx,
            net_tx,
            rx,
            generating: HashSet::new(),
            image_err: HashMap::new(),
            publishing: HashSet::new(),
            publish_err: HashMap::new(),
            verifying: false,
            verify_msg: None,
            textures: HashMap::new(),
            show_bulk: false,
            bulk_text: String::new(),
            bulk_clean: true,
            bulk_source: "Claude".into(),
            show_publish: false,
            search: String::new(),
            reg_view: RegView::Publicados,
            toast: None,
            confirm_delete: Vec::new(),
            delete_images: true,
            folder_prompt: None,
            settings_to_end: start_tab.as_deref() == Some("datos"),
            show_key: false,
            checking_update: false,
            update_result: None,
            license_filter: String::new(),
            show_token: false,
            new_section: String::new(),
            screenshot,
            frames: 0,
            shot_requested: false,
        }
    }

    fn set_language(&mut self, ctx: &egui::Context, lang: Lang) {
        i18n::set(lang);
        self.store.settings.language = lang.code().into();
        self.dirty = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(i18n::app_title().into()));
    }

    fn notify(&mut self, ctx: &egui::Context, text: impl Into<String>) {
        self.toast = Some((text.into(), ctx.input(|i| i.time) + 3.5));
    }

    fn texture(&mut self, ctx: &egui::Context, path: &str) -> Option<TextureHandle> {
        if let Some(t) = self.textures.get(path) {
            return t.clone();
        }
        let t = image::open(path).ok().map(|img| {
            let img = if img.width() > 1600 || img.height() > 1600 { img.thumbnail(1600, 1600) } else { img };
            let rgba = img.to_rgba8();
            let size = [rgba.width() as usize, rgba.height() as usize];
            ctx.load_texture(path, egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()), egui::TextureOptions::LINEAR)
        });
        self.textures.insert(path.to_string(), t.clone());
        t
    }

    fn idx(&self, id: u64) -> Option<usize> {
        self.store.posts.iter().position(|p| p.id == id)
    }

    /// Whether the chosen image service has what it needs.
    fn image_ready(&self) -> bool {
        let s = &self.store.settings;
        match s.image_provider.as_str() {
            "gemini" => !s.gemini_key.trim().is_empty(),
            "openrouter" => !s.openrouter_key.trim().is_empty(),
            _ => !s.cloudflare_account.trim().is_empty() && !s.cloudflare_token.trim().is_empty(),
        }
    }

    fn linkedin_ready(&self) -> bool {
        !self.store.settings.linkedin_token.trim().is_empty() && !self.store.settings.person_urn.is_empty()
    }

    fn request_image(&mut self, id: u64) {
        if self.generating.contains(&id) {
            return;
        }
        let Some(i) = self.idx(id) else { return };
        let p = &self.store.posts[i];
        let s = &self.store.settings;
        let prompt = api::image_prompt(&s.image_style, &p.image_hint, &p.title, &p.text);
        let job = Job::Image {
            post_id: id,
            request: api::ImageRequest {
                provider: s.image_provider.clone(),
                prompt,
                aspect: s.aspect.clone(),
                gemini_key: s.gemini_key.clone(),
                gemini_model: s.gemini_model.clone(),
                cloudflare_account: s.cloudflare_account.clone(),
                cloudflare_token: s.cloudflare_token.clone(),
                openrouter_key: s.openrouter_key.clone(),
                openrouter_model: s.openrouter_model.clone(),
            },
        };
        self.image_err.remove(&id);
        self.generating.insert(id);
        let _ = self.img_tx.send(job);
    }

    fn request_publish(&mut self, id: u64) {
        if self.publishing.contains(&id) {
            return;
        }
        let Some(i) = self.idx(id) else { return };
        let p = &self.store.posts[i];
        let s = &self.store.settings;
        let job = Job::Publish {
            post_id: id,
            token: s.linkedin_token.clone(),
            version: s.linkedin_version.clone(),
            author: s.person_urn.clone(),
            title: p.title.clone(),
            text: p.text.clone(),
            image: p.image_path.clone().filter(|x| std::path::Path::new(x).exists()),
        };
        self.publish_err.remove(&id);
        self.publishing.insert(id);
        let _ = self.net_tx.send(job);
    }

    fn mark_published(&mut self, id: u64, via: &str, url: Option<String>) {
        if let Some(i) = self.idx(id) {
            let p = &mut self.store.posts[i];
            p.published = true;
            p.ready = false;
            p.published_at = Some(store::now_text());
            p.published_via = via.into();
            p.linkedin_url = url;
            self.dirty = true;
        }
        if self.selected == Some(id) {
            self.selected = self.store.posts.iter().find(|p| !p.published).map(|p| p.id);
        }
    }

    fn add_post(&mut self, title: String, text: String, source: String) -> u64 {
        let id = self.store.new_id();
        self.store.posts.push(Post {
            id,
            title,
            text,
            source,
            created_at: store::now_text(),
            ..Default::default()
        });
        self.dirty = true;
        if self.store.settings.auto_image && self.image_ready() && !self.store.posts[self.store.posts.len() - 1].text.trim().is_empty() {
            self.request_image(id);
        }
        id
    }

    fn copy_text(&mut self, ctx: &egui::Context, text: &str) {
        match arboard::Clipboard::new().and_then(|mut c| c.set_text(text.to_string())) {
            Ok(_) => {}
            Err(_) => ctx.copy_text(text.to_string()),
        }
        self.notify(ctx, t("Text copied. Paste it into LinkedIn with Ctrl+V.", "Texto copiado. Pégalo en LinkedIn con Ctrl+V."));
    }

    fn copy_image(&mut self, ctx: &egui::Context, path: &str) {
        let res = image::open(path).map_err(|e| e.to_string()).and_then(|img| {
            let rgba = img.to_rgba8();
            let data = arboard::ImageData {
                width: rgba.width() as usize,
                height: rgba.height() as usize,
                bytes: std::borrow::Cow::Owned(rgba.into_raw()),
            };
            arboard::Clipboard::new().and_then(|mut c| c.set_image(data)).map_err(|e| e.to_string())
        });
        match res {
            Ok(_) => self.notify(ctx, t("Image copied. In LinkedIn, paste it with Ctrl+V inside the post.", "Imagen copiada. En LinkedIn, pégala con Ctrl+V dentro de la publicación.")),
            Err(e) => self.notify(ctx, tf!("Could not copy the image: {}", "No se pudo copiar la imagen: {}", e)),
        }
    }

    fn paste_text(&mut self) -> Option<String> {
        arboard::Clipboard::new().ok()?.get_text().ok()
    }

    fn process_results(&mut self, ctx: &egui::Context) {
        while let Ok(done) = self.rx.try_recv() {
            match done {
                Done::Image { post_id, result } => {
                    self.generating.remove(&post_id);
                    match result {
                        Ok(path) => {
                            if let Some(i) = self.idx(post_id) {
                                self.store.posts[i].image_path = Some(path);
                                self.dirty = true;
                            }
                        }
                        Err(e) => {
                            self.image_err.insert(post_id, e);
                        }
                    }
                }
                Done::Published { post_id, result } => {
                    self.publishing.remove(&post_id);
                    match result {
                        Ok(url) => {
                            self.mark_published(post_id, "API", Some(url));
                            self.notify(ctx, t("Published on LinkedIn! You'll find it in the Log.", "¡Publicado en LinkedIn! Lo encuentras en el Registro."));
                        }
                        Err(e) => {
                            self.publish_err.insert(post_id, e);
                        }
                    }
                }
                Done::Verified(r) => {
                    self.verifying = false;
                    match r {
                        Ok((urn, name)) => {
                            self.store.settings.person_urn = urn;
                            self.store.settings.person_name = name.clone();
                            self.dirty = true;
                            self.verify_msg = Some(Ok(tf!("Connected as {}", "Conectado como {}", name)));
                        }
                        Err(e) => {
                            self.store.settings.person_urn.clear();
                            self.dirty = true;
                            self.verify_msg = Some(Err(e));
                        }
                    }
                }
                Done::Update(r) => {
                    self.checking_update = false;
                    self.update_result = Some(r);
                }
            }
        }
    }

    fn handle_drops(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        if dropped.is_empty() {
            return;
        }
        let Some(id) = self.selected.filter(|_| self.tab == Tab::Posts) else {
            self.notify(ctx, t("Open a post in Posts and drop the image there.", "Abre un mensaje en Publicaciones y suelta ahí la imagen."));
            return;
        };
        match store::import_image(id, &dropped[0]) {
            Ok(path) => {
                if let Some(i) = self.idx(id) {
                    self.store.posts[i].image_path = Some(path);
                    self.dirty = true;
                }
                self.notify(ctx, t("Image added to the post.", "Imagen agregada al mensaje."));
            }
            Err(e) => self.notify(ctx, e),
        }
    }

    // ------------------------------------------------------------------ encabezado y menú

    fn header(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("top")
            .frame(egui::Frame::default().fill(Color32::WHITE).inner_margin(Margin::symmetric(20, 12)).stroke(Stroke::new(1.0_f32, BORDER)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    logo(ui, &self.logo, 38.0);
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Amatla").size(19.0).strong().color(TEXT));
                        ui.label(RichText::new(t("LinkedIn Studio", "Estudio de LinkedIn")).size(12.5).color(MUTED));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let current = i18n::get();
                        let mut chosen = current;
                        egui::ComboBox::from_id_salt("lang_top")
                            .selected_text(format!("🌐 {}", current.name()))
                            .width(130.0)
                            .show_ui(ui, |ui| {
                                for l in Lang::ALL {
                                    ui.selectable_value(&mut chosen, l, l.name());
                                }
                            });
                        if chosen != current {
                            self.set_language(ctx, chosen);
                        }
                        ui.add_space(8.0);
                        let s = &self.store.settings;
                        if !s.person_urn.is_empty() {
                            chip(ui, format!("LinkedIn: {}", if s.person_name.is_empty() { t("connected", "conectado") } else { &s.person_name }), GREEN, GREEN_BG);
                        } else {
                            chip(ui, t("LinkedIn: not connected", "LinkedIn: sin conectar"), ORANGE, ORANGE_BG);
                        }
                        let service = provider_name(&s.image_provider);
                        if self.image_ready() {
                            chip(ui, tf!("Images: {}", "Imágenes: {}", service), GREEN, GREEN_BG);
                        } else {
                            chip(ui, tf!("Images: {} not set up", "Imágenes: falta configurar {}", service), ORANGE, ORANGE_BG);
                        }
                        if !self.generating.is_empty() {
                            ui.spinner();
                            ui.label(RichText::new(tf!("Creating {} image(s)…", "Creando {} imagen(es)…", self.generating.len())).color(MUTED));
                        }
                    });
                });
            });
    }

    fn nav(&mut self, ctx: &egui::Context) {
        let pending = self.store.posts.iter().filter(|p| !p.published).count();
        let ready = self.store.posts.iter().filter(|p| !p.published && p.ready).count();
        let published = self.store.posts.iter().filter(|p| p.published).count();
        let profile_pending = self.store.profile.iter().filter(|p| p.pending()).count();
        egui::SidePanel::left("nav")
            .exact_width(220.0)
            .resizable(false)
            .frame(egui::Frame::default().fill(Color32::WHITE).inner_margin(Margin::symmetric(12, 16)).stroke(Stroke::new(1.0_f32, BORDER)))
            .show(ctx, |ui| {
                let items = [
                    (Tab::Posts, t("📝  Posts", "📝  Publicaciones"), pending.to_string()),
                    (Tab::Registro, t("📚  Log", "📚  Registro"), published.to_string()),
                    (Tab::Perfil, t("👤  My profile", "👤  Mi perfil"), if profile_pending > 0 { tf!("{} changes", "{} cambios", profile_pending) } else { String::new() }),
                    (Tab::Ajustes, t("⚙  Settings", "⚙  Ajustes"), String::new()),
                    (Tab::Acerca, t("ℹ  About", "ℹ  Acerca de"), format!("v{}", env!("CARGO_PKG_VERSION"))),
                ];
                for (tab, label, badge) in items {
                    let sel = self.tab == tab;
                    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 42.0), Sense::click());
                    if sel {
                        ui.painter().rect_filled(rect, CornerRadius::same(8), BLUE_BG);
                        ui.painter().rect_filled(egui::Rect::from_min_size(rect.min, egui::vec2(4.0, rect.height())), CornerRadius::same(2), ACCENT);
                    } else if resp.hovered() {
                        ui.painter().rect_filled(rect, CornerRadius::same(8), BG);
                    }
                    ui.painter().text(
                        rect.left_center() + egui::vec2(14.0, 0.0),
                        egui::Align2::LEFT_CENTER,
                        label,
                        egui::FontId::proportional(15.5),
                        if sel { ACCENT_DARK } else { TEXT },
                    );
                    if !badge.is_empty() {
                        ui.painter().text(rect.right_center() - egui::vec2(10.0, 0.0), egui::Align2::RIGHT_CENTER, badge, egui::FontId::proportional(13.0), MUTED);
                    }
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        self.tab = tab;
                    }
                    ui.add_space(4.0);
                }
                ui.add_space(18.0);
                egui::Frame::default().fill(BG).corner_radius(CornerRadius::same(10)).inner_margin(Margin::same(12)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(t("Summary", "Resumen")).strong().color(TEXT));
                    ui.add_space(4.0);
                    ui.label(RichText::new(tf!("{} not published", "{} sin publicar", pending)).color(MUTED));
                    ui.label(RichText::new(tf!("{} ready to publish", "{} listos para publicar", ready)).color(if ready > 0 { ACCENT } else { MUTED }));
                    ui.label(RichText::new(tf!("{} published", "{} publicados", published)).color(MUTED));
                });
                if let Some(e) = &self.save_error {
                    ui.add_space(10.0);
                    ui.label(RichText::new(tf!("Could not save: {}", "No se pudo guardar: {}", e)).color(RED).size(12.0));
                }
            });
    }

    // ------------------------------------------------------------------ Publicaciones

    fn posts_tab(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            section_title(ui, t("Posts to publish", "Publicaciones por hacer"));
            ui.add_space(12.0);
            if primary(ui, t("+ New post", "+ Nuevo mensaje")).clicked() {
                let id = self.add_post(t("New post", "Nuevo mensaje").into(), String::new(), t("Own", "Propio").into());
                self.selected = Some(id);
            }
            if secondary(ui, t("📋 Paste several", "📋 Pegar varios")).on_hover_text(t("Paste several posts at once (for example Claude's answer).", "Pega varios mensajes de una vez (por ejemplo, la respuesta de Claude).")).clicked() {
                self.show_bulk = true;
            }
            if secondary(ui, t("📥 Import Markdown…", "📥 Importar Markdown…"))
                .on_hover_text(t(
                    "Reads posts written as “## P1 · date · language · topic” followed by the text in a ``` block.",
                    "Lee posts escritos como «## P1 · fecha · idioma · tema» seguidos del texto en un bloque ```.",
                ))
                .clicked()
            {
                self.import_markdown(ctx);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add(egui::TextEdit::singleline(&mut self.search).hint_text(t("🔎 Search…", "🔎 Buscar…")).desired_width(200.0));
                if ui.button(t("Sort by date", "Ordenar por fecha")).on_hover_text(t("Puts the nearest dates first; posts without a date go last.", "Pone primero los que tienen la fecha más próxima; los que no tienen fecha van al final.")).clicked() {
                    sort_by_date(&mut self.store.posts);
                    self.dirty = true;
                }
            });
        });
        ui.add_space(8.0);

        let ready: Vec<u64> = self.store.posts.iter().filter(|p| !p.published && p.ready).map(|p| p.id).collect();
        egui::Frame::default()
            .fill(if ready.is_empty() { Color32::WHITE } else { BLUE_BG })
            .stroke(Stroke::new(1.0_f32, if ready.is_empty() { BORDER } else { ACCENT }))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::symmetric(14, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    if ready.is_empty() {
                        ui.label(RichText::new(t("Tick ☑ the posts you want to publish now. You decide the order and the date.", "Marca la casilla ☑ de los mensajes que quieres publicar ahora. Tú decides el orden y la fecha.")).color(MUTED));
                    } else {
                        ui.label(RichText::new(tf!("{} post(s) ready to publish now", "{} mensaje(s) listos para publicar ahora", ready.len())).strong().color(ACCENT_DARK));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if primary(ui, t("🚀 Publish the selected ones", "🚀 Publicar los seleccionados")).clicked() {
                                self.show_publish = true;
                            }
                            if ui.button(RichText::new(t("🗑 Delete selected", "🗑 Borrar seleccionados")).color(RED)).clicked() {
                                self.confirm_delete = ready.clone();
                            }
                            if ui.button(t("Clear selection", "Quitar selección")).clicked() {
                                for p in self.store.posts.iter_mut() {
                                    p.ready = false;
                                }
                                self.dirty = true;
                            }
                        });
                    }
                });
            });
        ui.add_space(10.0);

        egui::SidePanel::left("post_list")
            .resizable(true)
            .default_width(440.0)
            .width_range(340.0..=620.0)
            .frame(egui::Frame::default().inner_margin(Margin { left: 0, right: 10, top: 0, bottom: 0 }))
            .show_inside(ui, |ui| self.post_list(ctx, ui));
        egui::CentralPanel::default()
            .frame(egui::Frame::default().inner_margin(Margin { left: 10, right: 0, top: 0, bottom: 0 }))
            .show_inside(ui, |ui| self.post_editor(ctx, ui));
    }

    fn post_list(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let q = self.search.to_lowercase();
        let ids: Vec<u64> = self
            .store
            .posts
            .iter()
            .filter(|p| !p.published)
            .filter(|p| q.is_empty() || p.title.to_lowercase().contains(&q) || p.text.to_lowercase().contains(&q))
            .map(|p| p.id)
            .collect();
        if ids.is_empty() {
            ui.add_space(30.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(t("No pending posts", "No hay mensajes pendientes")).size(17.0).color(MUTED));
                ui.label(RichText::new(t("Add a new one or paste several from your AI.", "Agrega uno nuevo o pega varios de tu IA.")).color(MUTED));
            });
            return;
        }
        let total = ids.len();
        let mut action: Option<(u64, i32)> = None;
        egui::ScrollArea::vertical().id_salt("list").auto_shrink([false, false]).show(ui, |ui| {
            for (n, id) in ids.iter().enumerate() {
                let Some(i) = self.idx(*id) else { continue };
                let tex = self.store.posts[i].image_path.clone().and_then(|p| self.texture(ctx, &p));
                let generating = self.generating.contains(id);
                let has_err = self.image_err.contains_key(id);
                let sel = self.selected == Some(*id);
                let resp = ui
                    .scope_builder(egui::UiBuilder::new().sense(Sense::click()), |ui| {
                        card(ui, sel, |ui| {
                            ui.set_width(ui.available_width());
                            let p = &mut self.store.posts[i];
                            ui.horizontal(|ui| {
                                if ui.checkbox(&mut p.ready, "").on_hover_text(t("Publish now", "Publicar ahora")).changed() {
                                    self.dirty = true;
                                }
                                let size = egui::vec2(64.0, 64.0);
                                match &tex {
                                    Some(t) => {
                                        ui.add(egui::Image::new((t.id(), size)).corner_radius(CornerRadius::same(6)));
                                    }
                                    None => {
                                        placeholder(ui, size, p.id, Some(if generating { t("creating…", "creando…") } else { t("no image", "sin imagen") }));
                                    }
                                }
                                // Leave room on the right for the move and delete buttons.
                                let text_w = (ui.available_width() - 48.0).max(80.0);
                                ui.vertical(|ui| {
                                    ui.set_max_width(text_w);
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new(format!("{}.", n + 1)).color(MUTED));
                                        ui.add(egui::Label::new(RichText::new(&p.title).strong().color(TEXT).size(15.0)).truncate());
                                    });
                                    ui.horizontal_wrapped(|ui| {
                                        match p.planned {
                                            Some(d) => chip(ui, format!("📅 {}", store::fecha(d)), ACCENT_DARK, BLUE_BG),
                                            None => chip(ui, t("No date", "Sin fecha"), MUTED, BG),
                                        }
                                        if p.ready {
                                            chip(ui, t("Publish now", "Publicar ahora"), Color32::WHITE, ACCENT);
                                        }
                                        if generating {
                                            chip(ui, t("Creating image…", "Creando imagen…"), ORANGE, ORANGE_BG);
                                        } else if has_err {
                                            chip(ui, t("Image error", "Error en imagen"), RED, RED_BG);
                                        } else if tex.is_some() {
                                            chip(ui, t("🖼 Has image", "🖼 Con imagen"), GREEN, GREEN_BG);
                                        }
                                        if !p.source.is_empty() {
                                            chip(ui, &p.source, MUTED, BG);
                                        }
                                    });
                                });
                                ui.with_layout(Layout::top_down(Align::Max), |ui| {
                                    ui.add_enabled_ui(n > 0, |ui| {
                                        if ui.small_button("⏶").on_hover_text(t("Move up", "Subir")).clicked() {
                                            action = Some((*id, -1));
                                        }
                                    });
                                    ui.add_enabled_ui(n + 1 < total, |ui| {
                                        if ui.small_button("⏷").on_hover_text(t("Move down", "Bajar")).clicked() {
                                            action = Some((*id, 1));
                                        }
                                    });
                                    if ui.small_button(RichText::new("🗑").color(RED)).on_hover_text(t("Delete this post", "Borrar este mensaje")).clicked() {
                                        action = Some((*id, 0));
                                    }
                                });
                            });
                        });
                    })
                    .response;
                if resp.clicked() {
                    self.selected = Some(*id);
                }
                ui.add_space(8.0);
            }
        });
        if let Some((id, dir)) = action {
            if dir == 0 {
                self.confirm_delete = vec![id];
            } else {
                move_post(&mut self.store.posts, id, dir);
                self.dirty = true;
            }
        }
    }

    fn post_editor(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let Some(id) = self.selected.filter(|id| self.idx(*id).map(|i| !self.store.posts[i].published).unwrap_or(false)) else {
            ui.add_space(40.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(t("Pick a post from the list to view and edit it", "Elige un mensaje de la lista para verlo y editarlo")).size(16.0).color(MUTED));
            });
            return;
        };
        let i = self.idx(id).unwrap();
        let tex = self.store.posts[i].image_path.clone().and_then(|p| self.texture(ctx, &p));
        let generating = self.generating.contains(&id);
        let img_err = self.image_err.get(&id).cloned();
        let image_ready = self.image_ready();
        let service = provider_name(&self.store.settings.image_provider);
        let mut want_image = false;
        let mut want_copy_text = false;
        let mut want_copy_img = false;
        let mut want_delete = false;
        let mut want_publish_now = false;

        egui::ScrollArea::vertical().id_salt("editor").auto_shrink([false, false]).show(ui, |ui| {
            card(ui, false, |ui| {
                ui.set_width(ui.available_width());
                let p = &mut self.store.posts[i];
                ui.horizontal(|ui| {
                    ui.label(RichText::new(t("Title (only for you)", "Título (solo para ti)")).color(MUTED));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.add(egui::Button::new(RichText::new(t("🗑 Delete", "🗑 Eliminar")).color(RED)).frame(false)).clicked() {
                            want_delete = true;
                        }
                    });
                });
                if ui.add(egui::TextEdit::singleline(&mut p.title).font(egui::TextStyle::Heading).desired_width(ui.available_width() - 16.0)).changed() {
                    self.dirty = true;
                }
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(t("Date I want to publish it:", "Fecha en que quiero publicarlo:")).color(MUTED));
                    match p.planned.as_mut() {
                        Some(d) => {
                            let before = *d;
                            ui.add(egui_extras::DatePickerButton::new(d).id_salt("fecha").format("%d/%m/%Y"));
                            if *d != before {
                                self.dirty = true;
                            }
                            if ui.small_button(t("Remove date", "Quitar fecha")).clicked() {
                                p.planned = None;
                                self.dirty = true;
                            }
                        }
                        None => {
                            if ui.button(t("📅 Set date", "📅 Poner fecha")).clicked() {
                                p.planned = Some(chrono::Local::now().date_naive());
                                self.dirty = true;
                            }
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(RichText::new(t("Source:", "Origen:")).color(MUTED));
                    egui::ComboBox::from_id_salt("origen")
                        .selected_text(if p.source.is_empty() { "—" } else { &p.source })
                        .show_ui(ui, |ui| {
                            for s in sources() {
                                if ui.selectable_label(p.source == s, s).clicked() {
                                    p.source = s.into();
                                    self.dirty = true;
                                }
                            }
                        });
                    ui.add_space(14.0);
                    if ui.checkbox(&mut p.ready, RichText::new(t("Publish now", "Publicar ahora")).strong()).changed() {
                        self.dirty = true;
                    }
                });
                ui.add_space(10.0);
                let count = p.text.chars().count();
                ui.horizontal(|ui| {
                    ui.label(RichText::new(t("Post text", "Texto de la publicación")).strong().color(TEXT));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(format!("{count} / {POST_LIMIT}")).color(if count > POST_LIMIT { RED } else { MUTED }));
                        if ui.small_button(t("📋 Copy text", "📋 Copiar texto")).clicked() {
                            want_copy_text = true;
                        }
                    });
                });
                if ui
                    .add(egui::TextEdit::multiline(&mut p.text).desired_rows(12).desired_width(ui.available_width() - 16.0).hint_text(t("Write or paste the post here…", "Escribe o pega aquí el mensaje…")))
                    .changed()
                {
                    self.dirty = true;
                }
                if count > POST_LIMIT {
                    ui.label(RichText::new(t("LinkedIn accepts up to 3000 characters per post.", "LinkedIn acepta hasta 3000 caracteres por publicación.")).color(RED));
                }
                let has_notes = !p.notes.trim().is_empty();
                egui::CollapsingHeader::new(RichText::new(t("Notes (audience, goal, first comment…) — not published", "Notas (audiencia, objetivo, primer comentario…) — no se publican")).color(MUTED))
                    .id_salt(("notes", p.id))
                    .default_open(has_notes)
                    .show(ui, |ui| {
                        if ui.add(egui::TextEdit::multiline(&mut p.notes).desired_rows(3).desired_width(ui.available_width() - 16.0)).changed() {
                            self.dirty = true;
                        }
                    });
            });
            ui.add_space(10.0);
            card(ui, false, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(t("Post image", "Imagen del mensaje")).strong().color(TEXT));
                ui.add_space(6.0);
                let max = egui::vec2(ui.available_width().min(460.0), 400.0);
                match &tex {
                    Some(t) => {
                        let s = t.size_vec2();
                        let k = (max.x / s.x).min(max.y / s.y);
                        ui.add(egui::Image::new((t.id(), s * k)).corner_radius(CornerRadius::same(8)));
                    }
                    None => {
                        let label = if generating { tf!("{} is creating the image…", "{} está creando la imagen…", service) } else { t("No image yet", "Todavía no hay imagen").to_string() };
                        placeholder(ui, egui::vec2(max.x, max.x * 0.56), id, Some(label.as_str()));
                    }
                }
                ui.add_space(8.0);
                let p = &mut self.store.posts[i];
                ui.horizontal_wrapped(|ui| {
                    if generating {
                        ui.spinner();
                        ui.label(tf!("Creating image with {}…", "Creando imagen con {}…", service));
                    } else {
                        let label = if tex.is_some() { tf!("🎨 Create another image with {}", "🎨 Crear otra imagen con {}", service) } else { tf!("🎨 Create image with {}", "🎨 Crear imagen con {}", service) };
                        if ui.add_enabled(image_ready, egui::Button::new(label)).on_disabled_hover_text(t("Set up an image service in Settings", "Configura un servicio de imágenes en Ajustes")).clicked() {
                            want_image = true;
                        }
                    }
                    if tex.is_some() {
                        if ui.button(t("📋 Copy image", "📋 Copiar imagen")).clicked() {
                            want_copy_img = true;
                        }
                        if ui.button(t("📂 Show file", "📂 Ver archivo")).clicked() {
                            if let Some(path) = &p.image_path {
                                reveal_file(path);
                            }
                        }
                    }
                });
                ui.add_space(4.0);
                ui.label(RichText::new(t("Ideas for the image (optional): e.g. “an office with a sea view, warm tones”", "Ideas para la imagen (opcional): por ejemplo «una oficina con vista al mar, tonos cálidos»")).color(MUTED).size(12.5));
                if ui.add(egui::TextEdit::singleline(&mut p.image_hint).desired_width(ui.available_width() - 16.0)).changed() {
                    self.dirty = true;
                }
                ui.label(RichText::new(t("You can also drag one of your own images onto this window to use it.", "También puedes arrastrar una imagen tuya a esta ventana para usarla.")).color(MUTED).size(12.5));
                if let Some(e) = &img_err {
                    ui.add_space(4.0);
                    ui.label(RichText::new(format!("⚠ {e}")).color(RED));
                }
                if !image_ready {
                    ui.label(RichText::new(t("To create images automatically, set up an image service in Settings (Cloudflare is free).", "Para crear imágenes automáticamente, configura un servicio de imágenes en Ajustes (Cloudflare es gratis).")).color(ORANGE));
                }
            });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if primary(ui, t("🚀 Publish this post", "🚀 Publicar este mensaje")).clicked() {
                    want_publish_now = true;
                }
                ui.label(RichText::new(t("Opens the publishing window with just this post.", "Se abre la ventana de publicación solo con este mensaje.")).color(MUTED));
            });
            ui.add_space(20.0);
        });

        if want_image {
            self.request_image(id);
        }
        if want_copy_text {
            let t = self.store.posts[i].text.clone();
            self.copy_text(ctx, &t);
        }
        if want_copy_img {
            if let Some(p) = self.store.posts[i].image_path.clone() {
                self.copy_image(ctx, &p);
            }
        }
        if want_delete {
            self.confirm_delete = vec![id];
        }
        if want_publish_now {
            for p in self.store.posts.iter_mut() {
                if !p.published {
                    p.ready = p.id == id;
                }
            }
            self.dirty = true;
            self.show_publish = true;
        }
    }

    // ------------------------------------------------------------------ ventanas

    fn bulk_window(&mut self, ctx: &egui::Context) {
        if !self.show_bulk {
            return;
        }
        let mut open = true;
        let mut add = false;
        let preview = store::split_bulk(&self.bulk_text, self.bulk_clean);
        egui::Window::new(t("Paste several posts", "Pegar varios mensajes"))
            .open(&mut open)
            .collapsible(false)
            .default_size([720.0, 560.0])
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(t("Paste your AI's full answer here. Posts are separated by a line of dashes (---) \
                          or by headings such as “Post 1”, “Post 2”. Dates the AI suggests are not used: you set them later.",
                          "Pega aquí la respuesta completa de tu IA. Cada mensaje se separa con una línea de guiones (---) \
                          o con encabezados como «Post 1», «Publicación 2». Las fechas que te sugiera la IA no se usan: tú las pones después."));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button(t("📋 Paste from clipboard", "📋 Pegar del portapapeles")).clicked() {
                        if let Some(t) = self.paste_text() {
                            self.bulk_text = t;
                        }
                    }
                    ui.checkbox(&mut self.bulk_clean, t("Remove formatting (** and #) that LinkedIn doesn't show", "Quitar formato (** y #) que LinkedIn no muestra"));
                    ui.label(t("Source:", "Origen:"));
                    egui::ComboBox::from_id_salt("bulk_src").selected_text(&self.bulk_source).show_ui(ui, |ui| {
                        for s in sources() {
                            ui.selectable_value(&mut self.bulk_source, s.to_string(), s);
                        }
                    });
                });
                egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                    ui.add(egui::TextEdit::multiline(&mut self.bulk_text).desired_rows(14).desired_width(ui.available_width() - 16.0));
                });
                ui.add_space(6.0);
                ui.label(RichText::new(tf!("{} post(s) found:", "Se encontraron {} mensaje(s):", preview.len())).strong());
                egui::ScrollArea::vertical().id_salt("bulk_prev").max_height(120.0).show(ui, |ui| {
                    for (n, (title, body)) in preview.iter().enumerate() {
                        ui.label(tf!("{}. {}  ({} characters)", "{}. {}  ({} caracteres)", n + 1, title, body.chars().count()));
                    }
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.add_enabled(!preview.is_empty(), egui::Button::new(RichText::new(t("Add to my list", "Agregar a mi lista")).color(Color32::WHITE).strong()).fill(ACCENT)).clicked() {
                        add = true;
                    }
                    if self.store.settings.auto_image && self.image_ready() {
                        ui.label(RichText::new(t("An image will be created for each one automatically.", "Se creará una imagen para cada uno automáticamente.")).color(MUTED));
                    }
                });
            });
        if add {
            let src = self.bulk_source.clone();
            let mut last = None;
            for (t, body) in preview {
                last = Some(self.add_post(t, body, src.clone()));
            }
            self.notify(ctx, t("Posts added to the end of your list.", "Mensajes agregados al final de tu lista."));
            self.bulk_text.clear();
            self.selected = last.or(self.selected);
            open = false;
        }
        self.show_bulk = open;
    }

    fn publish_window(&mut self, ctx: &egui::Context) {
        if !self.show_publish {
            return;
        }
        let ids: Vec<u64> = self.store.posts.iter().filter(|p| !p.published && p.ready).map(|p| p.id).collect();
        if ids.is_empty() && self.publishing.is_empty() {
            self.show_publish = false;
            return;
        }
        let api_ok = self.linkedin_ready();
        let mut open = true;
        let mut acts: Vec<(u64, &str)> = vec![];
        egui::Window::new(t("Publish on LinkedIn", "Publicar en LinkedIn"))
            .open(&mut open)
            .collapsible(false)
            .default_size([760.0, 560.0])
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                if api_ok {
                    ui.horizontal(|ui| {
                        ui.label(t("You can publish them directly with your connected account, or do it yourself in the browser.", "Puedes publicarlos directo con tu cuenta conectada, o hacerlo tú en el navegador."));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if primary(ui, t("Publish all now", "Publicar todos ahora")).clicked() {
                                for id in &ids {
                                    acts.push((*id, "api"));
                                }
                            }
                        });
                    });
                } else {
                    ui.label(RichText::new(
                        t("Your LinkedIn account isn't connected, so you publish from the browser: \
                         1) Copy the text  2) Open LinkedIn and paste it  3) Copy the image and paste it  4) Mark “I published it”.",
                        "Tu cuenta de LinkedIn no está conectada, así que se publica desde el navegador: \
                         1) Copia el texto  2) Abre LinkedIn y pégalo  3) Copia la imagen y pégala  4) Marca «Ya lo publiqué»."),
                    ).color(MUTED));
                }
                ui.add_space(8.0);
                egui::ScrollArea::vertical().max_height(460.0).show(ui, |ui| {
                    for id in &ids {
                        let Some(i) = self.idx(*id) else { continue };
                        let tex = self.store.posts[i].image_path.clone().and_then(|p| self.texture(ctx, &p));
                        let p = &self.store.posts[i];
                        card(ui, false, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                match &tex {
                                    Some(t) => {
                                        ui.add(egui::Image::new((t.id(), egui::vec2(90.0, 90.0))).corner_radius(CornerRadius::same(6)));
                                    }
                                    None => {
                                        placeholder(ui, egui::vec2(90.0, 90.0), p.id, Some(t("no image", "sin imagen")));
                                    }
                                }
                                ui.vertical(|ui| {
                                    ui.label(RichText::new(&p.title).strong().size(15.0));
                                    let preview: String = p.text.chars().take(160).collect();
                                    ui.label(RichText::new(preview.replace('\n', " ")).color(MUTED).size(13.0));
                                    ui.add_space(4.0);
                                    ui.horizontal_wrapped(|ui| {
                                        if self.publishing.contains(id) {
                                            ui.spinner();
                                            ui.label(t("Publishing…", "Publicando…"));
                                        } else {
                                            if api_ok && primary(ui, t("Publish now", "Publicar ahora")).clicked() {
                                                acts.push((*id, "api"));
                                            }
                                            if ui.button(t("1 · Copy text", "1 · Copiar texto")).clicked() {
                                                acts.push((*id, "copy"));
                                            }
                                            if ui.button(t("2 · Open LinkedIn", "2 · Abrir LinkedIn")).clicked() {
                                                acts.push((*id, "open"));
                                            }
                                            if tex.is_some() && ui.button(t("3 · Copy image", "3 · Copiar imagen")).clicked() {
                                                acts.push((*id, "img"));
                                            }
                                            if ui.add(egui::Button::new(RichText::new(t("✔ I published it", "✔ Ya lo publiqué")).color(GREEN))).clicked() {
                                                acts.push((*id, "done"));
                                            }
                                            if ui.small_button(t("Not yet", "Todavía no")).on_hover_text(t("Removes it from the selection", "Lo quita de la selección")).clicked() {
                                                acts.push((*id, "unready"));
                                            }
                                        }
                                    });
                                    if let Some(e) = self.publish_err.get(id) {
                                        ui.label(RichText::new(format!("⚠ {e}")).color(RED));
                                    }
                                });
                            });
                        });
                        ui.add_space(8.0);
                    }
                });
            });
        for (id, act) in acts {
            match act {
                "api" => self.request_publish(id),
                "copy" => {
                    if let Some(i) = self.idx(id) {
                        let t = self.store.posts[i].text.clone();
                        self.copy_text(ctx, &t);
                    }
                }
                "open" => ctx.open_url(egui::OpenUrl::new_tab("https://www.linkedin.com/feed/?shareActive=true")),
                "img" => {
                    if let Some(p) = self.idx(id).and_then(|i| self.store.posts[i].image_path.clone()) {
                        self.copy_image(ctx, &p);
                    }
                }
                "done" => {
                    self.mark_published(id, "Manual", None);
                    self.notify(ctx, t("Done: it left your list and is now in the Log.", "Listo: se quitó de tu lista y quedó en el Registro."));
                }
                "unready" => {
                    if let Some(i) = self.idx(id) {
                        self.store.posts[i].ready = false;
                        self.dirty = true;
                    }
                }
                _ => {}
            }
        }
        self.show_publish = open;
    }

    // ------------------------------------------------------------------ data folder and import

    fn choose_folder(&mut self, ctx: &egui::Context) {
        let Some(dir) = rfd::FileDialog::new()
            .set_title(t("Choose the folder for Amatla's data", "Elige la carpeta para los datos de Amatla"))
            .set_directory(store::data_dir())
            .pick_folder()
        else {
            return;
        };
        self.switch_folder(ctx, dir, false);
    }

    /// Move to another data folder: ask first when it already has Amatla data,
    /// otherwise copy the current data there.
    fn switch_folder(&mut self, ctx: &egui::Context, dir: PathBuf, is_default: bool) {
        if dir == store::data_dir() {
            return;
        }
        if store::has_data(&dir) {
            self.folder_prompt = Some((dir, is_default));
        } else {
            self.copy_data_to(ctx, &dir, is_default);
        }
    }

    fn copy_data_to(&mut self, ctx: &egui::Context, dir: &std::path::Path, is_default: bool) {
        let res = self.store.move_to(dir).and_then(|_| if is_default { store::set_data_dir(None) } else { Ok(()) });
        match res {
            Ok(_) => {
                self.textures.clear();
                self.notify(ctx, tf!(
                    "Your data is now in {}. The previous copy stays where it was.",
                    "Tus datos ahora están en {}. La copia anterior se queda donde estaba.",
                    dir.display()
                ));
            }
            Err(e) => self.notify(ctx, tf!("Could not use that folder: {}", "No se pudo usar esa carpeta: {}", e)),
        }
    }

    fn open_data_in(&mut self, ctx: &egui::Context, dir: &std::path::Path, is_default: bool) {
        match Store::load_from(dir) {
            Ok(mut s) => {
                // Keep the language the person is using now.
                s.settings.language = i18n::get().code().into();
                let res = if is_default { store::set_data_dir(None) } else { store::set_data_dir(Some(dir)) };
                if let Err(e) = res {
                    self.notify(ctx, tf!("Could not use that folder: {}", "No se pudo usar esa carpeta: {}", e));
                    return;
                }
                self.store = s;
                self.textures.clear();
                self.selected = self.store.posts.iter().find(|p| !p.published).map(|p| p.id);
                self.notify(ctx, tf!("Opened the data in {}.", "Se abrieron los datos de {}.", dir.display()));
            }
            Err(e) => self.notify(ctx, tf!("Could not read that data: {}", "No se pudieron leer esos datos: {}", e)),
        }
    }

    fn folder_window(&mut self, ctx: &egui::Context) {
        let Some((dir, is_default)) = self.folder_prompt.clone() else { return };
        let mut choice = 0;
        egui::Window::new(t("This folder already has Amatla data", "Esta carpeta ya tiene datos de Amatla"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(RichText::new(dir.display().to_string()).strong());
                ui.add_space(6.0);
                ui.label(t("What do you want to do?", "¿Qué quieres hacer?"));
                ui.add_space(6.0);
                if primary(ui, t("Open the data in that folder", "Abrir los datos de esa carpeta")).clicked() {
                    choice = 1;
                }
                ui.label(RichText::new(t("Your current data stays where it is.", "Tus datos actuales se quedan donde están.")).color(MUTED).size(12.5));
                ui.add_space(6.0);
                if secondary(ui, t("Replace it with my current data", "Reemplazarlos con mis datos actuales")).clicked() {
                    choice = 2;
                }
                ui.label(RichText::new(t("A backup copy of the data there is kept first.", "Antes se guarda una copia de respaldo de los datos de esa carpeta.")).color(MUTED).size(12.5));
                ui.add_space(8.0);
                if ui.button(t("Cancel", "Cancelar")).clicked() {
                    choice = 3;
                }
            });
        match choice {
            1 => {
                self.folder_prompt = None;
                self.open_data_in(ctx, &dir, is_default);
            }
            2 => {
                self.folder_prompt = None;
                self.copy_data_to(ctx, &dir, is_default);
            }
            3 => self.folder_prompt = None,
            _ => {}
        }
    }

    fn import_markdown(&mut self, ctx: &egui::Context) {
        let Some(path) = rfd::FileDialog::new()
            .set_title(t("Choose a Markdown file with posts", "Elige un archivo Markdown con posts"))
            .add_filter("Markdown", &["md", "markdown", "txt"])
            .pick_file()
        else {
            return;
        };
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) => {
                self.notify(ctx, tf!("Could not read the file: {}", "No se pudo leer el archivo: {}", e));
                return;
            }
        };
        use chrono::Datelike;
        let found = store::parse_markdown_posts(&text, chrono::Local::now().year());
        if found.is_empty() {
            self.notify(ctx, t(
                "No posts found. Each post needs a “## ” heading and its text inside a ``` block.",
                "No se encontraron posts. Cada post necesita un encabezado «## » y su texto dentro de un bloque ```.",
            ));
            return;
        }
        let (mut added, mut skipped) = (0, 0);
        let mut first = None;
        for m in found {
            if self.store.posts.iter().any(|p| p.title.trim() == m.title.trim() || p.text.trim() == m.text.trim()) {
                skipped += 1;
                continue;
            }
            let id = self.store.new_id();
            self.store.posts.push(Post {
                id,
                title: m.title,
                text: m.text,
                notes: m.notes,
                image_hint: m.hint,
                planned: m.planned,
                source: "Markdown".into(),
                created_at: store::now_text(),
                ..Default::default()
            });
            first.get_or_insert(id);
            added += 1;
            if self.store.settings.auto_image && self.image_ready() {
                self.request_image(id);
            }
        }
        self.dirty = true;
        if first.is_some() {
            self.selected = first;
        }
        self.notify(ctx, tf!(
            "{} post(s) imported, {} already in your list.",
            "{} post(s) importados, {} ya estaban en tu lista.",
            added,
            skipped
        ));
    }

    fn delete_window(&mut self, ctx: &egui::Context) {
        if self.confirm_delete.is_empty() {
            return;
        }
        let ids = self.confirm_delete.clone();
        let titles: Vec<String> = ids.iter().filter_map(|id| self.idx(*id)).map(|i| self.store.posts[i].title.clone()).collect();
        if titles.is_empty() {
            self.confirm_delete.clear();
            return;
        }
        let any_published = ids.iter().filter_map(|id| self.idx(*id)).any(|i| self.store.posts[i].published);
        let mut close = false;
        let mut confirmed = false;
        let title = if titles.len() == 1 {
            t("Delete post?", "¿Borrar mensaje?").to_string()
        } else {
            tf!("Delete {} posts?", "¿Borrar {} mensajes?", titles.len())
        };
        egui::Window::new(title)
            .id(egui::Id::new("delete_window"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                for t in titles.iter().take(8) {
                    ui.label(RichText::new(format!("• {t}")).strong());
                }
                if titles.len() > 8 {
                    ui.label(tf!("…and {} more", "…y {} más", titles.len() - 8));
                }
                ui.add_space(6.0);
                ui.label(RichText::new(if any_published {
                    t("They are removed completely, also from the Log. This can't be undone. (It does not delete anything already on LinkedIn.)",
                      "Se quitan por completo, también del Registro. No se puede deshacer. (No borra nada que ya esté en LinkedIn.)")
                } else {
                    t("They are removed completely. This can't be undone.", "Se quitan por completo. No se puede deshacer.")
                }).color(MUTED));
                ui.checkbox(&mut self.delete_images, t("Also delete their image files", "Borrar también sus imágenes"));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.add(egui::Button::new(RichText::new(t("Delete", "Borrar")).color(Color32::WHITE)).fill(RED)).clicked() {
                        confirmed = true;
                        close = true;
                    }
                    if ui.button(t("Cancel", "Cancelar")).clicked() {
                        close = true;
                    }
                });
            });
        if confirmed {
            let images_dir = store::images_dir();
            let mut removed = 0;
            for id in &ids {
                if let Some(i) = self.idx(*id) {
                    let p = self.store.posts.remove(i);
                    removed += 1;
                    // Only files the app keeps in its own images folder, and only when no other post uses them.
                    if let Some(img) = p.image_path.filter(|_| self.delete_images) {
                        let path = std::path::PathBuf::from(&img);
                        let shared = self.store.posts.iter().any(|q| q.image_path.as_deref() == Some(img.as_str()));
                        if !shared && path.starts_with(&images_dir) {
                            let _ = std::fs::remove_file(&path);
                            self.textures.remove(&img);
                        }
                    }
                    self.generating.remove(id);
                    self.image_err.remove(id);
                }
            }
            if self.selected.map(|s| ids.contains(&s)).unwrap_or(false) {
                self.selected = self.store.posts.iter().find(|p| !p.published).map(|p| p.id);
            }
            self.dirty = true;
            self.notify(ctx, tf!("{} post(s) deleted.", "{} mensaje(s) borrados.", removed));
        }
        if close {
            self.confirm_delete.clear();
        }
    }

    // ------------------------------------------------------------------ Registro

    fn registro_tab(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            section_title(ui, t("Publishing log", "Registro de publicaciones"));
            ui.add_space(16.0);
            let np = self.store.posts.iter().filter(|p| p.published).count();
            let nu = self.store.posts.len() - np;
            ui.selectable_value(&mut self.reg_view, RegView::Publicados, RichText::new(tf!("✔ Published ({})", "✔ Publicados ({})", np)).size(15.0));
            ui.selectable_value(&mut self.reg_view, RegView::SinPublicar, RichText::new(tf!("⏳ Not published ({})", "⏳ Sin publicar ({})", nu)).size(15.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if secondary(ui, t("📤 Export to Markdown", "📤 Exportar a Markdown"))
                    .on_hover_text(t(
                        "Writes amatla-posts.md in your data folder: every post with its date and status, easy to read or give to an AI.",
                        "Escribe amatla-posts.md en tu carpeta de datos: cada post con su fecha y estado, fácil de leer o de pasar a una IA.",
                    ))
                    .clicked()
                {
                    let path = store::data_dir().join("amatla-posts.md");
                    match std::fs::create_dir_all(store::data_dir()).and_then(|_| std::fs::write(&path, store::export_markdown(&self.store))) {
                        Ok(_) => {
                            reveal_file(&path.to_string_lossy());
                            self.notify(ctx, tf!("Saved {}", "Guardado en {}", path.display()));
                        }
                        Err(e) => self.notify(ctx, tf!("Could not save: {}", "No se pudo guardar: {}", e)),
                    }
                }
            });
        });
        ui.label(RichText::new(match self.reg_view {
            RegView::Publicados => t("Everything you've published, newest first. It no longer appears in your pending list.", "Todo lo que ya publicaste, del más reciente al más antiguo. Ya no aparece en tu lista de pendientes."),
            RegView::SinPublicar => t("What you haven't published yet, in your list's order.", "Lo que todavía no publicas, en el orden de tu lista."),
        }).color(MUTED));
        ui.add_space(10.0);

        let mut ids: Vec<u64> = self
            .store
            .posts
            .iter()
            .filter(|p| p.published == (self.reg_view == RegView::Publicados))
            .map(|p| p.id)
            .collect();
        if self.reg_view == RegView::Publicados {
            let posts = &self.store.posts;
            ids.sort_by(|a, b| {
                let pa = posts.iter().find(|p| p.id == *a).and_then(|p| p.published_at.clone());
                let pb = posts.iter().find(|p| p.id == *b).and_then(|p| p.published_at.clone());
                pb.cmp(&pa)
            });
        }
        if ids.is_empty() {
            ui.add_space(30.0);
            ui.label(RichText::new(t("Nothing here yet.", "Nada por aquí todavía.")).color(MUTED).size(16.0));
            return;
        }
        let mut act: Option<(u64, &str)> = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for id in ids {
                let Some(i) = self.idx(id) else { continue };
                let tex = self.store.posts[i].image_path.clone().and_then(|p| self.texture(ctx, &p));
                let p = &self.store.posts[i];
                card(ui, false, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        match &tex {
                            Some(t) => {
                                ui.add(egui::Image::new((t.id(), egui::vec2(72.0, 72.0))).corner_radius(CornerRadius::same(6)));
                            }
                            None => {
                                placeholder(ui, egui::vec2(72.0, 72.0), p.id, None);
                            }
                        }
                        ui.vertical(|ui| {
                            ui.label(RichText::new(&p.title).strong().size(15.0).color(TEXT));
                            ui.horizontal_wrapped(|ui| {
                                if p.published {
                                    chip(ui, tf!("Published {}", "Publicado el {}", p.published_at.clone().unwrap_or_default()), GREEN, GREEN_BG);
                                    if !p.published_via.is_empty() {
                                        chip(ui, if p.published_via == "API" { t("From the app", "Desde la app") } else { t("By hand", "A mano") }, MUTED, BG);
                                    }
                                } else if p.ready {
                                    chip(ui, t("Ready to publish", "Listo para publicar"), Color32::WHITE, ACCENT);
                                } else {
                                    chip(ui, t("Pending", "Pendiente"), ORANGE, ORANGE_BG);
                                }
                                if let Some(d) = p.planned {
                                    chip(ui, tf!("Planned: {}", "Planeado: {}", store::fecha(d)), ACCENT_DARK, BLUE_BG);
                                }
                                if !p.source.is_empty() {
                                    chip(ui, tf!("Source: {}", "Origen: {}", p.source), MUTED, BG);
                                }
                            });
                            let preview: String = p.text.chars().take(220).collect();
                            ui.label(RichText::new(preview.replace('\n', " ")).color(MUTED).size(13.0));
                            ui.horizontal(|ui| {
                                if p.published {
                                    if let Some(u) = &p.linkedin_url {
                                        if ui.link(t("View on LinkedIn", "Ver en LinkedIn")).clicked() {
                                            act = Some((id, "link"));
                                            let _ = u;
                                        }
                                    }
                                    if ui.small_button(t("📋 Copy text", "📋 Copiar texto")).clicked() {
                                        act = Some((id, "copy"));
                                    }
                                    if ui.small_button(t("↩ Back to pending", "↩ Regresar a pendientes")).clicked() {
                                        act = Some((id, "back"));
                                    }
                                    if ui.small_button(RichText::new(t("Remove from log", "Borrar del registro")).color(RED)).clicked() {
                                        act = Some((id, "del"));
                                    }
                                } else {
                                    if ui.small_button(t("Open in Posts", "Abrir en Publicaciones")).clicked() {
                                        act = Some((id, "open"));
                                    }
                                    if ui.small_button(RichText::new(t("🗑 Delete", "🗑 Borrar")).color(RED)).clicked() {
                                        act = Some((id, "del"));
                                    }
                                }
                            });
                        });
                    });
                });
                ui.add_space(8.0);
            }
        });
        if let Some((id, a)) = act {
            let Some(i) = self.idx(id) else { return };
            match a {
                "link" => {
                    if let Some(u) = self.store.posts[i].linkedin_url.clone() {
                        ctx.open_url(egui::OpenUrl::new_tab(u));
                    }
                }
                "copy" => {
                    let t = self.store.posts[i].text.clone();
                    self.copy_text(ctx, &t);
                }
                "back" => {
                    let p = &mut self.store.posts[i];
                    p.published = false;
                    p.published_at = None;
                    p.linkedin_url = None;
                    self.dirty = true;
                }
                "del" => {
                    self.confirm_delete = vec![id];
                }
                "open" => {
                    self.selected = Some(id);
                    self.tab = Tab::Posts;
                }
                _ => {}
            }
        }
    }

    // ------------------------------------------------------------------ Perfil

    fn perfil_tab(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            section_title(ui, t("My LinkedIn profile", "Mi perfil de LinkedIn"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if secondary(ui, t("🌐 Open my profile on LinkedIn", "🌐 Abrir mi perfil en LinkedIn")).clicked() {
                    ctx.open_url(egui::OpenUrl::new_tab("https://www.linkedin.com/in/me/"));
                }
            });
        });
        ui.label(RichText::new(
            t("Keep here what you improve with AI. When something changes it shows “Not on LinkedIn yet”: copy it, \
             paste it into your profile (it opens in the browser) and mark “I updated it”. LinkedIn doesn't let other \
             apps change your profile for you, so this step happens in the browser.",
            "Guarda aquí lo que vas mejorando con la IA. Cuando algo cambia, aparece «Pendiente de subir»: cópialo, \
             pégalo en tu perfil (se abre en el navegador) y marca «Ya lo actualicé». LinkedIn no permite que otras \
             aplicaciones cambien el perfil por ti, por eso este paso se hace en el navegador."),
        ).color(MUTED));
        ui.add_space(10.0);

        let mut act: Option<(u64, &str, Option<usize>)> = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for item in self.store.profile.iter_mut() {
                let id = item.id;
                card(ui, false, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        if item.custom {
                            if ui.add(egui::TextEdit::singleline(&mut item.label).font(egui::TextStyle::Heading).desired_width(320.0)).changed() {
                                self.dirty = true;
                            }
                        } else {
                            ui.label(RichText::new(item.display_label()).size(17.0).strong().color(TEXT));
                        }
                        if item.pending() {
                            chip(ui, t("Not on LinkedIn yet", "Pendiente de subir a LinkedIn"), ORANGE, ORANGE_BG);
                        } else if !item.on_linkedin.is_empty() {
                            chip(ui, t("✔ Same as on LinkedIn", "✔ Igual que en LinkedIn"), GREEN, GREEN_BG);
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if item.custom && ui.add(egui::Button::new(RichText::new("🗑").color(RED)).frame(false)).on_hover_text(t("Remove section", "Quitar sección")).clicked() {
                                act = Some((id, "remove", None));
                            }
                            let n = item.draft.chars().count();
                            if item.limit > 0 {
                                ui.label(RichText::new(format!("{n} / {}", item.limit)).color(if n > item.limit { RED } else { MUTED }));
                            } else {
                                ui.label(RichText::new(tf!("{} characters", "{} caracteres", n)).color(MUTED));
                            }
                        });
                    });
                    ui.add_space(4.0);
                    ui.label(RichText::new(t("New version (what you prepared with AI)", "Nueva versión (lo que preparaste con la IA)")).color(MUTED).size(12.5));
                    let rows = if item.limit > 0 && item.limit <= 220 { 2 } else { 6 };
                    if ui.add(egui::TextEdit::multiline(&mut item.draft).desired_rows(rows).desired_width(ui.available_width() - 16.0)).changed() {
                        self.dirty = true;
                    }
                    ui.horizontal_wrapped(|ui| {
                        if ui.button(t("📥 Paste what I copied from the AI", "📥 Pegar lo que copié de la IA")).clicked() {
                            act = Some((id, "paste", None));
                        }
                        if ui.button(t("📋 Copy", "📋 Copiar")).clicked() {
                            act = Some((id, "copy", None));
                        }
                        if ui.button(t("🌐 Open my profile", "🌐 Abrir mi perfil")).clicked() {
                            act = Some((id, "open", None));
                        }
                        if ui.add_enabled(item.pending(), egui::Button::new(RichText::new(t("✔ I updated it on LinkedIn", "✔ Ya lo actualicé en LinkedIn")).color(GREEN))).clicked() {
                            act = Some((id, "synced", None));
                        }
                    });
                    egui::CollapsingHeader::new(RichText::new(tf!("What's on LinkedIn today and history ({} changes)", "Lo que hay hoy en LinkedIn e historial ({} cambios)", item.history.len())).color(MUTED))
                        .id_salt(("hist", id))
                        .show(ui, |ui| {
                            ui.label(RichText::new(t("On LinkedIn today:", "Hoy en LinkedIn:")).color(MUTED).size(12.5));
                            if ui.add(egui::TextEdit::multiline(&mut item.on_linkedin).desired_rows(2).desired_width(ui.available_width() - 16.0)).changed() {
                                self.dirty = true;
                            }
                            for (n, h) in item.history.iter().enumerate().rev() {
                                ui.separator();
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(tf!("Uploaded {}", "Subido el {}", h.date)).strong().size(12.5));
                                    if ui.small_button(t("Use again", "Usar de nuevo")).clicked() {
                                        act = Some((id, "restore", Some(n)));
                                    }
                                });
                                let t: String = h.text.chars().take(300).collect();
                                ui.label(RichText::new(t).color(MUTED).size(12.5));
                            }
                        });
                });
                ui.add_space(10.0);
            }
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.new_section).hint_text(t("Another section: e.g. “Previous role”, “Featured”…", "Otra sección: p. ej. «Experiencia anterior», «Destacado»…")).desired_width(360.0));
                if ui.add_enabled(!self.new_section.trim().is_empty(), egui::Button::new(t("+ Add section", "+ Agregar sección"))).clicked() {
                    act = Some((0, "add", None));
                }
            });
            ui.add_space(20.0);
        });

        if let Some((id, a, n)) = act {
            if a == "add" {
                let nid = self.store.new_id();
                let label = std::mem::take(&mut self.new_section).trim().to_string();
                self.store.profile.push(ProfileItem { id: nid, label, limit: 2000, custom: true, ..Default::default() });
                self.dirty = true;
                return;
            }
            let Some(i) = self.store.profile.iter().position(|p| p.id == id) else { return };
            match a {
                "paste" => {
                    if let Some(t) = self.paste_text() {
                        self.store.profile[i].draft = t.trim().to_string();
                        self.dirty = true;
                    }
                }
                "copy" => {
                    let t = self.store.profile[i].draft.clone();
                    self.copy_text(ctx, &t);
                }
                "open" => ctx.open_url(egui::OpenUrl::new_tab("https://www.linkedin.com/in/me/")),
                "synced" => {
                    let it = &mut self.store.profile[i];
                    it.on_linkedin = it.draft.clone();
                    it.history.push(Change { date: store::now_text(), text: it.draft.clone() });
                    self.dirty = true;
                    self.notify(ctx, t("Noted: your profile is up to date in this section.", "Anotado: tu perfil está al día en esta sección."));
                }
                "restore" => {
                    if let Some(h) = n.and_then(|n| self.store.profile[i].history.get(n)).map(|h| h.text.clone()) {
                        self.store.profile[i].draft = h;
                        self.dirty = true;
                    }
                }
                "remove" => {
                    self.store.profile.remove(i);
                    self.dirty = true;
                }
                _ => {}
            }
        }
    }

    // ------------------------------------------------------------------ Ajustes

    fn ajustes_tab(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        section_title(ui, t("Settings", "Ajustes"));
        ui.add_space(8.0);
        let mut verify = false;
        let mut new_lang: Option<Lang> = None;
        let mut folder_action: Option<u8> = None;
        let to_end = self.settings_to_end;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            card(ui, false, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("🌐 Language · Idioma").size(17.0).strong());
                ui.label(RichText::new(t(
                    "Choose the language of the app. Your posts are not translated.",
                    "Elige el idioma de la aplicación. Tus mensajes no se traducen.",
                )).color(MUTED));
                ui.horizontal(|ui| {
                    for l in Lang::ALL {
                        if ui.selectable_label(i18n::get() == l, RichText::new(l.name()).size(15.0)).clicked() {
                            new_lang = Some(l);
                        }
                    }
                });
            });
            ui.add_space(10.0);
            card(ui, false, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(t("🎨 Automatic images", "🎨 Imágenes automáticas")).size(17.0).strong());
                ui.label(RichText::new(t("Choose who creates the images for your posts.", "Elige quién crea las imágenes de tus mensajes.")).color(MUTED));
                ui.add_space(4.0);
                {
                    let s = &mut self.store.settings;
                    ui.horizontal_wrapped(|ui| {
                        for (v, l) in [
                            ("cloudflare", t("Cloudflare — free", "Cloudflare — gratis")),
                            ("openrouter", t("OpenRouter — paid, many models", "OpenRouter — de pago, varios modelos")),
                            ("gemini", t("Google Gemini — paid", "Google Gemini — de pago")),
                        ] {
                            if ui.selectable_label(s.image_provider == v, RichText::new(l).size(14.5)).clicked() {
                                s.image_provider = v.into();
                                self.dirty = true;
                            }
                        }
                    });
                }
                ui.add_space(6.0);
                match self.store.settings.image_provider.as_str() {
                    "gemini" => {
                        ui.label(RichText::new(t(
                            "1) Go to Google AI Studio  2) Create an API key  3) Turn on billing for its project (Google's free tier does not include images)  4) Paste the key here.",
                            "1) Entra a Google AI Studio  2) Crea una clave de API  3) Activa la facturación de su proyecto (el nivel gratuito de Google no incluye imágenes)  4) Pega la clave aquí.",
                        )).color(MUTED));
                        if ui.link(t("Open Google AI Studio to create the key", "Abrir Google AI Studio para crear la clave")).clicked() {
                            ctx.open_url(egui::OpenUrl::new_tab("https://aistudio.google.com/apikey"));
                        }
                    }
                    "openrouter" => {
                        ui.label(RichText::new(t(
                            "One key for the most used paid models (Nano Banana, GPT Image, Seedream, FLUX). 1) Create an OpenRouter account  2) Add credit  3) Create a key and paste it here. An image costs about US$0.03–0.07.",
                            "Una sola clave para los modelos de pago más usados (Nano Banana, GPT Image, Seedream, FLUX). 1) Crea una cuenta en OpenRouter  2) Agrega saldo  3) Crea una clave y pégala aquí. Cada imagen cuesta unos US$0.03–0.07.",
                        )).color(MUTED));
                        if ui.link(t("Open OpenRouter to create the key", "Abrir OpenRouter para crear la clave")).clicked() {
                            ctx.open_url(egui::OpenUrl::new_tab("https://openrouter.ai/settings/keys"));
                        }
                    }
                    _ => {
                        ui.label(RichText::new(t(
                            "Free, no card needed: about 100 images a day with FLUX. 1) Create a free Cloudflare account  2) Copy your Account ID (Workers AI page)  3) Create an API token with the “Workers AI” template  4) Paste both here.\n\
                             Cloudflare draws square images; other shapes are cut from the centre.",
                            "Gratis y sin tarjeta: unas 100 imágenes al día con FLUX. 1) Crea una cuenta gratuita de Cloudflare  2) Copia tu Account ID (página de Workers AI)  3) Crea un token de API con la plantilla «Workers AI»  4) Pega ambos aquí.\n\
                             Cloudflare dibuja imágenes cuadradas; las otras formas se recortan del centro.",
                        )).color(MUTED));
                        ui.horizontal(|ui| {
                            if ui.link(t("Open Workers AI (Account ID)", "Abrir Workers AI (Account ID)")).clicked() {
                                ctx.open_url(egui::OpenUrl::new_tab("https://dash.cloudflare.com/?to=/:account/ai/workers-ai"));
                            }
                            ui.label("·");
                            if ui.link(t("Create the API token", "Crear el token de API")).clicked() {
                                ctx.open_url(egui::OpenUrl::new_tab("https://dash.cloudflare.com/profile/api-tokens"));
                            }
                        });
                    }
                }
                ui.add_space(6.0);
                let s = &mut self.store.settings;
                egui::Grid::new("gem").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                    match s.image_provider.as_str() {
                        "gemini" => {
                            ui.label(t("Gemini key", "Clave de Gemini"));
                            ui.horizontal(|ui| {
                                if ui.add(egui::TextEdit::singleline(&mut s.gemini_key).password(!self.show_key).desired_width(380.0)).changed() {
                                    self.dirty = true;
                                }
                                ui.checkbox(&mut self.show_key, t("Show", "Mostrar"));
                            });
                            ui.end_row();
                            ui.label(t("Image model", "Modelo de imagen"));
                            if ui.add(egui::TextEdit::singleline(&mut s.gemini_model).desired_width(380.0)).on_hover_text(t("Usually no need to change it (Nano Banana 2).", "Normalmente no hay que cambiarlo (Nano Banana 2).")).changed() {
                                self.dirty = true;
                            }
                            ui.end_row();
                        }
                        "openrouter" => {
                            ui.label(t("OpenRouter key", "Clave de OpenRouter"));
                            ui.horizontal(|ui| {
                                if ui.add(egui::TextEdit::singleline(&mut s.openrouter_key).password(!self.show_key).desired_width(380.0)).changed() {
                                    self.dirty = true;
                                }
                                ui.checkbox(&mut self.show_key, t("Show", "Mostrar"));
                            });
                            ui.end_row();
                            ui.label(t("Image model", "Modelo de imagen"));
                            ui.vertical(|ui| {
                                ui.horizontal_wrapped(|ui| {
                                    for (id, name) in OPENROUTER_MODELS {
                                        if ui.selectable_label(s.openrouter_model == id, name).clicked() {
                                            s.openrouter_model = id.into();
                                            self.dirty = true;
                                        }
                                    }
                                });
                                if ui.add(egui::TextEdit::singleline(&mut s.openrouter_model).desired_width(380.0)).on_hover_text(t("Or type any image model id from openrouter.ai/models.", "O escribe el id de cualquier modelo de imagen de openrouter.ai/models.")).changed() {
                                    self.dirty = true;
                                }
                            });
                            ui.end_row();
                        }
                        _ => {
                            ui.label(t("Account ID", "Account ID (ID de cuenta)"));
                            if ui.add(egui::TextEdit::singleline(&mut s.cloudflare_account).desired_width(380.0)).changed() {
                                self.dirty = true;
                            }
                            ui.end_row();
                            ui.label(t("API token", "Token de API"));
                            ui.horizontal(|ui| {
                                if ui.add(egui::TextEdit::singleline(&mut s.cloudflare_token).password(!self.show_key).desired_width(380.0)).changed() {
                                    self.dirty = true;
                                }
                                ui.checkbox(&mut self.show_key, t("Show", "Mostrar"));
                            });
                            ui.end_row();
                        }
                    }
                    ui.label(t("Image shape", "Forma de la imagen"));
                    ui.horizontal(|ui| {
                        for (v, l) in [("1:1", t("Square", "Cuadrada")), ("4:5", t("Portrait", "Vertical")), ("16:9", t("Landscape", "Horizontal"))] {
                            if ui.selectable_label(s.aspect == v, format!("{l} ({v})")).clicked() {
                                s.aspect = v.into();
                                self.dirty = true;
                            }
                        }
                    });
                    ui.end_row();
                    ui.label(t("Style of your images", "Estilo de tus imágenes"));
                    if ui.add(egui::TextEdit::multiline(&mut s.image_style).desired_rows(3).desired_width(520.0)).changed() {
                        self.dirty = true;
                    }
                    ui.end_row();
                    ui.label("");
                    if ui.checkbox(&mut s.auto_image, t("Create the image automatically when I add a post", "Crear la imagen automáticamente cuando agrego un mensaje")).changed() {
                        self.dirty = true;
                    }
                    ui.end_row();
                });
            });
            ui.add_space(10.0);
            card(ui, false, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(t("🔗 LinkedIn (publish from the app)", "🔗 LinkedIn (publicar desde la app)")).size(17.0).strong());
                ui.label(RichText::new(
                    t("Optional. Without connecting, you can still publish by copying and pasting in the browser.\n\
                     To connect: 1) In LinkedIn Developers create an app and add the products “Share on LinkedIn” and \
                     “Sign In with LinkedIn using OpenID Connect”.  2) In the token generator tick openid, profile and \
                     w_member_social.  3) Paste the token here and press Connect. The token lasts about 60 days.",
                    "Opcional. Sin conectar, igual puedes publicar copiando y pegando en el navegador.\n\
                     Para conectar: 1) En LinkedIn Developers crea una app y agrega los productos «Share on LinkedIn» y \
                     «Sign In with LinkedIn using OpenID Connect».  2) Con el generador de tokens marca openid, profile y \
                     w_member_social.  3) Pega el token aquí y pulsa Conectar. El token dura unos 60 días."),
                ).color(MUTED));
                ui.horizontal(|ui| {
                    if ui.link(t("Open LinkedIn Developers", "Abrir LinkedIn Developers")).clicked() {
                        ctx.open_url(egui::OpenUrl::new_tab("https://www.linkedin.com/developers/apps"));
                    }
                    ui.label("·");
                    if ui.link(t("Open the token generator", "Abrir el generador de tokens")).clicked() {
                        ctx.open_url(egui::OpenUrl::new_tab("https://www.linkedin.com/developers/tools/oauth/token-generator"));
                    }
                });
                ui.add_space(6.0);
                let s = &mut self.store.settings;
                egui::Grid::new("li").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                    ui.label(t("Access token", "Token de acceso"));
                    ui.horizontal(|ui| {
                        if ui.add(egui::TextEdit::singleline(&mut s.linkedin_token).password(!self.show_token).desired_width(380.0)).changed() {
                            self.dirty = true;
                        }
                        ui.checkbox(&mut self.show_token, t("Show", "Mostrar"));
                    });
                    ui.end_row();
                    ui.label(t("API version", "Versión de la API"));
                    if ui.add(egui::TextEdit::singleline(&mut s.linkedin_version).desired_width(120.0)).on_hover_text(t("Format YYYYMM. If LinkedIn says the version doesn't exist or is no longer used, enter a recent month.", "Formato AAAAMM. Si LinkedIn dice que la versión no existe o ya no se usa, pon un mes reciente.")).changed() {
                        self.dirty = true;
                    }
                    ui.end_row();
                    ui.label("");
                    ui.horizontal(|ui| {
                        if self.verifying {
                            ui.spinner();
                            ui.label(t("Checking…", "Revisando…"));
                        } else if primary(ui, t("Connect", "Conectar")).clicked() {
                            verify = true;
                        }
                        match &self.verify_msg {
                            Some(Ok(m)) => {
                                ui.label(RichText::new(format!("✔ {m}")).color(GREEN));
                            }
                            Some(Err(e)) => {
                                ui.label(RichText::new(format!("⚠ {e}")).color(RED));
                            }
                            None if !s.person_urn.is_empty() => {
                                ui.label(RichText::new(tf!("✔ Connected as {}", "✔ Conectado como {}", s.person_name)).color(GREEN));
                            }
                            None => {}
                        }
                    });
                    ui.end_row();
                });
            });
            ui.add_space(10.0);
            card(ui, false, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(t("💾 Data folder", "💾 Carpeta de datos")).size(17.0).strong());
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(t("Your posts, profile and images are saved in:", "Tus mensajes, perfil e imágenes se guardan en:")).color(MUTED));
                    ui.label(RichText::new(store::data_dir().display().to_string()).strong().color(TEXT));
                    if store::custom_data_dir() {
                        chip(ui, t("Your folder", "Tu carpeta"), ACCENT_DARK, BLUE_BG);
                    } else {
                        chip(ui, t("Default folder", "Carpeta predeterminada"), MUTED, BG);
                    }
                });
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    if primary(ui, t("📁 Change folder…", "📁 Cambiar carpeta…")).clicked() {
                        folder_action = Some(1);
                    }
                    if ui.button(t("📂 Open the folder", "📂 Abrir la carpeta")).clicked() {
                        open_folder(&store::data_dir());
                    }
                    if store::custom_data_dir() && ui.button(t("↩ Back to the default folder", "↩ Volver a la carpeta predeterminada")).clicked() {
                        folder_action = Some(2);
                    }
                });
                ui.add_space(6.0);
                ui.label(RichText::new(t(
                    "Format: one JSON file (amatla-data.json) described by a standard JSON Schema (amatla-data.schema.json, saved beside it), \
                     plus an “images” folder. Image paths are relative, so you can move, copy or sync the whole folder. \
                     Other tools and AIs can read it, and you can export a readable Markdown copy from the Log.",
                    "Formato: un archivo JSON (amatla-data.json) descrito por un esquema JSON estándar (amatla-data.schema.json, guardado a su lado), \
                     más una carpeta «images». Las rutas de las imágenes son relativas, así que puedes mover, copiar o sincronizar la carpeta completa. \
                     Otras herramientas e IA pueden leerlo, y desde el Registro puedes exportar una copia legible en Markdown.",
                )).color(MUTED));
                ui.label(RichText::new(tf!(
                    "🔒 Your image service keys and LinkedIn token are never saved in the data folder: they stay only on this computer, in {}.",
                    "🔒 Tus claves de servicios de imágenes y tu token de LinkedIn nunca se guardan en la carpeta de datos: se quedan solo en esta computadora, en {}.",
                    store::base_dir().display()
                )).color(MUTED));
                if store::is_portable() {
                    ui.label(RichText::new(t(
                        "Portable version: the program's own folder (AmatlaData) travels with it, for example on a USB drive.",
                        "Versión portable: la carpeta propia del programa (AmatlaData) viaja con él, por ejemplo en una memoria USB.",
                    )).color(ACCENT_DARK));
                }
                if to_end {
                    ui.scroll_to_cursor(Some(Align::Max));
                }
            });
        });
        if let Some(l) = new_lang {
            self.set_language(ctx, l);
        }
        match folder_action {
            Some(1) => self.choose_folder(ctx),
            Some(2) => self.switch_folder(ctx, store::base_dir(), true),
            _ => {}
        }
        if verify {
            self.verifying = true;
            self.verify_msg = None;
            let _ = self.net_tx.send(Job::Verify { token: self.store.settings.linkedin_token.clone() });
        }
    }

    // ------------------------------------------------------------------ Acerca de

    fn acerca_tab(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        const VERSION: &str = env!("CARGO_PKG_VERSION");
        const COMMIT: &str = env!("AMATLA_COMMIT");
        const COMMIT_DATE: &str = env!("AMATLA_COMMIT_DATE");
        const REPO: &str = env!("CARGO_PKG_REPOSITORY");
        const LICENSE_TEXT: &str = include_str!("../../LICENSE");

        section_title(ui, t("About Amatla", "Acerca de Amatla"));
        ui.add_space(8.0);
        let mut check_update = false;
        let mut copy_info = false;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            // 1. Name, version and what it does.
            card(ui, false, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    logo(ui, &self.logo, 64.0);
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Amatla").size(22.0).strong().color(TEXT));
                            chip(ui, format!("v{VERSION}"), ACCENT_DARK, BLUE_BG);
                        });
                        ui.label(RichText::new(t(
                            "Write, illustrate and publish your LinkedIn posts, and keep a log of everything you publish.",
                            "Escribe, ilustra y publica tus mensajes de LinkedIn, y lleva un registro de todo lo que publicas.",
                        )).color(MUTED));
                    });
                });
                ui.add_space(6.0);
                // 9. Build details.
                ui.label(RichText::new(if COMMIT_DATE.is_empty() {
                    tf!("Build: {}", "Compilación: {}", COMMIT)
                } else {
                    tf!("Build: {} ({})", "Compilación: {} ({})", COMMIT, COMMIT_DATE)
                }).size(12.5).color(MUTED));
                // 2. Author.
                ui.label(RichText::new("© 2026 Victor Garcia Sanchez (vgarcias)").size(12.5).color(MUTED));
            });
            ui.add_space(10.0);

            // 10 + 4 + 8. Updates, links and support.
            card(ui, false, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(t("🔄 Updates and help", "🔄 Actualizaciones y ayuda")).size(17.0).strong());
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    if self.checking_update {
                        ui.spinner();
                        ui.label(t("Checking…", "Revisando…"));
                    } else if primary(ui, t("Check for updates", "Buscar actualizaciones")).clicked() {
                        check_update = true;
                    }
                    match &self.update_result {
                        Some(Ok((latest, page))) if api::version_newer(latest, VERSION) => {
                            ui.label(RichText::new(tf!("Version {} is available.", "Hay una versión nueva: {}.", latest)).color(ORANGE).strong());
                            if ui.link(t("Download it", "Descargarla")).clicked() {
                                ctx.open_url(egui::OpenUrl::new_tab(page));
                            }
                        }
                        Some(Ok(_)) => {
                            ui.label(RichText::new(t("✔ You have the latest version.", "✔ Tienes la versión más reciente.")).color(GREEN));
                        }
                        Some(Err(e)) => {
                            ui.label(RichText::new(format!("⚠ {e}")).color(RED));
                        }
                        None => {}
                    }
                });
                ui.label(RichText::new(t(
                    "Amatla only contacts GitHub when you press this button.",
                    "Amatla solo consulta GitHub cuando pulsas este botón.",
                )).size(12.5).color(MUTED));
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    for (label, url) in [
                        (t("Source code", "Código fuente"), REPO.to_string()),
                        (t("All versions", "Todas las versiones"), format!("{REPO}/releases")),
                        (t("Report a problem", "Reportar un problema"), format!("{REPO}/issues")),
                    ] {
                        if ui.link(label).clicked() {
                            ctx.open_url(egui::OpenUrl::new_tab(url));
                        }
                        ui.label("·");
                    }
                    if ui.button(t("📋 Copy system info", "📋 Copiar información del sistema")).on_hover_text(t(
                        "Copies the version, system and image service, to paste into a problem report. It contains no keys or tokens.",
                        "Copia la versión, el sistema y el servicio de imágenes, para pegarlos en un reporte. No incluye claves ni tokens.",
                    )).clicked() {
                        copy_info = true;
                    }
                });
            });
            ui.add_space(10.0);

            // 7. Where the data lives.
            card(ui, false, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(t("💾 Your data", "💾 Tus datos")).size(17.0).strong());
                let same = !store::custom_data_dir();
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(if same {
                        t("Posts, profile, images, keys and settings:", "Mensajes, perfil, imágenes, claves y ajustes:")
                    } else {
                        t("Posts, profile and images:", "Mensajes, perfil e imágenes:")
                    }).color(MUTED));
                    ui.label(RichText::new(store::data_dir().display().to_string()).strong().color(TEXT));
                    if ui.button(t("📂 Open", "📂 Abrir")).clicked() {
                        open_folder(&store::data_dir());
                    }
                });
                if !same {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(t("Keys and settings of this computer:", "Claves y ajustes de esta computadora:")).color(MUTED));
                        ui.label(RichText::new(store::base_dir().display().to_string()).strong().color(TEXT));
                        if ui.button(t("📂 Open", "📂 Abrir")).on_hover_text(t("Holds your keys and tokens: don't share its contents.", "Guarda tus claves y tokens: no compartas su contenido.")).clicked() {
                            open_folder(&store::base_dir());
                        }
                    });
                }
                ui.label(RichText::new(t(
                    "Amatla has no account or server of its own: everything stays on your computer.",
                    "Amatla no tiene cuenta ni servidor propio: todo se queda en tu computadora.",
                )).color(MUTED));
            });
            ui.add_space(10.0);

            // 6. Third-party services.
            card(ui, false, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(t("🌍 Services you connect", "🌍 Servicios que conectas")).size(17.0).strong());
                ui.label(RichText::new(t(
                    "When you create an image, Amatla sends the post text and the image instructions to the service you chose \
                     (Cloudflare, OpenRouter or Google Gemini). When you publish, it sends the post and its image to LinkedIn. \
                     Each service applies its own terms, privacy policy, limits and prices, and uses your own key or token: \
                     you are responsible for that account and its use. Amatla is not affiliated with any of them.",
                    "Cuando creas una imagen, Amatla envía el texto del mensaje y las instrucciones de la imagen al servicio que elegiste \
                     (Cloudflare, OpenRouter o Google Gemini). Cuando publicas, envía el mensaje y su imagen a LinkedIn. \
                     Cada servicio aplica sus propios términos, política de privacidad, límites y precios, y usa tu propia clave o token: \
                     tú eres responsable de esa cuenta y de su uso. Amatla no está afiliado a ninguno de ellos.",
                )).color(MUTED));
                ui.horizontal_wrapped(|ui| {
                    for (label, url) in [
                        ("Cloudflare", "https://www.cloudflare.com/website-terms/"),
                        ("OpenRouter", "https://openrouter.ai/terms"),
                        ("Google Gemini", "https://ai.google.dev/gemini-api/terms"),
                        ("LinkedIn", "https://www.linkedin.com/legal/l/api-terms-of-use"),
                    ] {
                        if ui.link(tf!("{} terms", "Términos de {}", label)).clicked() {
                            ctx.open_url(egui::OpenUrl::new_tab(url));
                        }
                    }
                });
            });
            ui.add_space(10.0);

            // 3. Amatla's license.
            card(ui, false, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(t("📜 License", "📜 Licencia")).size(17.0).strong());
                ui.label(RichText::new(t(
                    "Amatla is free software under the MIT license: you can use, copy, modify and share it, also commercially, \
                     as long as you keep the copyright and license notice. It comes without any warranty.",
                    "Amatla es software libre con licencia MIT: puedes usarlo, copiarlo, modificarlo y compartirlo, también con fines comerciales, \
                     siempre que conserves el aviso de copyright y de licencia. Se ofrece sin ninguna garantía.",
                )).color(MUTED));
                egui::CollapsingHeader::new(t("Read the full license", "Leer la licencia completa"))
                    .id_salt("own_license")
                    .show(ui, |ui| {
                        ui.label(RichText::new(LICENSE_TEXT).monospace().size(12.0).color(TEXT));
                    });
            });
            ui.add_space(10.0);

            // 5. Third-party licenses.
            card(ui, false, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(t("🧩 Third-party licenses", "🧩 Licencias de terceros")).size(17.0).strong());
                ui.label(RichText::new(tf!(
                    "Amatla is built with {} open-source libraries. These are their licenses.",
                    "Amatla está hecho con {} bibliotecas de código abierto. Estas son sus licencias.",
                    third_party::CRATES.len()
                )).color(MUTED));
                ui.horizontal(|ui| {
                    ui.label("🔍");
                    ui.add(egui::TextEdit::singleline(&mut self.license_filter).hint_text(t("Search a library or license", "Busca una biblioteca o licencia")).desired_width(280.0));
                });
                ui.add_space(4.0);
                let filter = self.license_filter.trim().to_lowercase();
                for (name, version, license, text) in third_party::CRATES {
                    if !filter.is_empty() && !name.to_lowercase().contains(&filter) && !license.to_lowercase().contains(&filter) {
                        continue;
                    }
                    egui::CollapsingHeader::new(RichText::new(format!("{name} {version}  —  {license}")).size(13.5))
                        .id_salt(("tp", *name, *version))
                        .show(ui, |ui| {
                            ui.label(RichText::new(third_party::TEXTS[*text]).monospace().size(11.5).color(TEXT));
                        });
                }
            });
        });

        if check_update {
            self.checking_update = true;
            self.update_result = None;
            let _ = self.net_tx.send(Job::CheckUpdate);
        }
        if copy_info {
            let s = &self.store.settings;
            let info = format!(
                "Amatla {VERSION} ({COMMIT}{}{})\n{}: {} {}\n{}: {}\n{}: {}{}\n{}: {}",
                if COMMIT_DATE.is_empty() { "" } else { ", " },
                COMMIT_DATE,
                t("System", "Sistema"),
                std::env::consts::OS,
                std::env::consts::ARCH,
                t("Language", "Idioma"),
                i18n::get().code(),
                t("Image service", "Servicio de imágenes"),
                provider_name(&s.image_provider),
                if self.image_ready() { "" } else { t(" (not set up)", " (sin configurar)") },
                t("Version type", "Tipo de versión"),
                if store::is_portable() { t("portable", "portable") } else { t("installed", "instalada") },
            );
            self.copy_text(ctx, &info);
        }
    }

    fn screenshot_step(&mut self, ctx: &egui::Context) {
        let Some(path) = self.screenshot.clone() else { return };
        self.frames += 1;
        ctx.request_repaint();
        if self.frames >= 120 && !self.shot_requested {
            self.shot_requested = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
        }
        let shot = ctx.input(|i| {
            i.raw.events.iter().find_map(|e| match e {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(img) = shot {
            let [w, h] = img.size;
            let mut bytes = Vec::with_capacity(w * h * 4);
            for c in &img.pixels {
                bytes.extend_from_slice(&c.to_array());
            }
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Some(buf) = image::RgbaImage::from_raw(w as u32, h as u32, bytes) {
                if let Err(e) = buf.save(&path) {
                    eprintln!("No se pudo guardar la captura: {e}");
                }
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

fn sort_by_date(posts: &mut [Post]) {
    // Orden estable: solo reordena los no publicados por fecha (sin fecha al final).
    let mut pending: Vec<Post> = posts.iter().filter(|p| !p.published).cloned().collect();
    pending.sort_by_key(|p| (p.planned.is_none(), p.planned));
    let mut it = pending.into_iter();
    for slot in posts.iter_mut() {
        if !slot.published {
            *slot = it.next().unwrap();
        }
    }
}

fn move_post(posts: &mut [Post], id: u64, dir: i32) {
    let visible: Vec<usize> = posts.iter().enumerate().filter(|(_, p)| !p.published).map(|(i, _)| i).collect();
    let Some(pos) = visible.iter().position(|&i| posts[i].id == id) else { return };
    let target = pos as i32 + dir;
    if target < 0 || target as usize >= visible.len() {
        return;
    }
    posts.swap(visible[pos], visible[target as usize]);
}

fn setup_style(ctx: &egui::Context) {
    let mut v = egui::Visuals::light();
    v.panel_fill = BG;
    v.window_fill = Color32::WHITE;
    v.extreme_bg_color = Color32::from_rgb(250, 250, 248);
    v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(200, 198, 194));
    v.faint_bg_color = Color32::from_rgb(248, 248, 246);
    v.selection.bg_fill = Color32::from_rgb(190, 215, 245);
    v.selection.stroke = Stroke::new(1.0_f32, ACCENT);
    v.hyperlink_color = ACCENT;
    v.window_corner_radius = CornerRadius::same(12);
    v.widgets.inactive.corner_radius = CornerRadius::same(6);
    v.widgets.hovered.corner_radius = CornerRadius::same(6);
    v.widgets.active.corner_radius = CornerRadius::same(6);
    v.widgets.inactive.weak_bg_fill = Color32::from_rgb(236, 236, 233);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    ctx.set_visuals(v);
    ctx.style_mut(|s| {
        use egui::{FontFamily::Proportional, FontId, TextStyle};
        s.text_styles.insert(TextStyle::Body, FontId::new(14.5, Proportional));
        s.text_styles.insert(TextStyle::Button, FontId::new(14.5, Proportional));
        s.text_styles.insert(TextStyle::Heading, FontId::new(19.0, Proportional));
        s.text_styles.insert(TextStyle::Small, FontId::new(12.0, Proportional));
        s.spacing.item_spacing = egui::vec2(8.0, 6.0);
        s.spacing.button_padding = egui::vec2(12.0, 5.0);
        s.spacing.interact_size.y = 28.0;
    });
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.process_results(ctx);
        self.handle_drops(ctx);
        // Delete key: delete the open post (when not typing in a text box).
        if self.tab == Tab::Posts
            && self.confirm_delete.is_empty()
            && !ctx.wants_keyboard_input()
            && ctx.input(|i| i.key_pressed(egui::Key::Delete))
        {
            if let Some(id) = self.selected {
                self.confirm_delete = vec![id];
            }
        }
        self.header(ctx);
        self.nav(ctx);
        egui::CentralPanel::default()
            .frame(egui::Frame::default().fill(BG).inner_margin(Margin::same(20)))
            .show(ctx, |ui| match self.tab {
                Tab::Posts => self.posts_tab(ctx, ui),
                Tab::Registro => self.registro_tab(ctx, ui),
                Tab::Perfil => self.perfil_tab(ctx, ui),
                Tab::Ajustes => self.ajustes_tab(ctx, ui),
                Tab::Acerca => self.acerca_tab(ctx, ui),
            });
        self.bulk_window(ctx);
        self.publish_window(ctx);
        self.delete_window(ctx);
        self.folder_window(ctx);

        let now = ctx.input(|i| i.time);
        if let Some((text, until)) = self.toast.clone() {
            if now < until {
                egui::Area::new(egui::Id::new("toast"))
                    .anchor(egui::Align2::CENTER_BOTTOM, [0.0, -24.0])
                    .show(ctx, |ui| {
                        egui::Frame::default()
                            .fill(Color32::from_rgb(40, 40, 40))
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(Margin::symmetric(16, 10))
                            .show(ui, |ui| {
                                ui.label(RichText::new(text).color(Color32::WHITE));
                            });
                    });
                ctx.request_repaint_after(std::time::Duration::from_millis(250));
            } else {
                self.toast = None;
            }
        }
        if !self.generating.is_empty() || !self.publishing.is_empty() || self.verifying || self.checking_update {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }

        if self.dirty {
            self.dirty = false;
            if self.persist {
                self.save_error = self.store.save().err();
            }
        }
        self.screenshot_step(ctx);
    }
}

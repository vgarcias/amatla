// Desktop app (Windows, macOS, Linux). On Windows, no console window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod i18n;
mod api;
mod app;
mod store;

use eframe::egui;
use std::path::PathBuf;

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let mut screenshot: Option<PathBuf> = None;
    let mut tab: Option<String> = None;
    let mut lang: Option<String> = None;
    let mut i = 1;
    while i < args.len() {
        if args[i] == "--screenshot" && i + 1 < args.len() {
            screenshot = Some(PathBuf::from(&args[i + 1]));
            i += 1;
        } else if args[i] == "--icon-png" && i + 1 < args.len() {
            // Used by the packaging scripts to make the icon file.
            let icon = app::icon_sized(512);
            if let Some(img) = image::RgbaImage::from_raw(icon.width, icon.height, icon.rgba) {
                let _ = img.save(&args[i + 1]);
            }
            return Ok(());
        } else if args[i] == "--lang" && i + 1 < args.len() {
            lang = Some(args[i + 1].clone());
            i += 1;
        } else if args[i] == "--tab" && i + 1 < args.len() {
            tab = Some(args[i + 1].clone());
            i += 1;
        }
        i += 1;
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(i18n::app_title())
            .with_inner_size([1360.0, 860.0])
            .with_min_inner_size([980.0, 620.0])
            .with_icon(app::icon()),
        ..Default::default()
    };
    eframe::run_native(
        "Amatla",
        options,
        Box::new(move |cc| Ok(Box::new(app::App::new(cc, screenshot, tab, lang)))),
    )
}



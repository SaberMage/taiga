#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod dialogs;
mod now_playing;
mod search;
mod sync;
mod tray;
mod views;

use app::App;
use sync::Sync;
use taiga_core::anilist::AniList;
use taiga_core::changes::Remote;
use taiga_core::{Data, Service, state, v1};

// [impl->REQ-HAZARD-STATE-DIR]
/// The name of the state folder. It must not be "taiga": see docs/KNOWN-HAZARDS.md, 1.1.
const APP_ID: &str = "taiga-rs";

// [impl->REQ-STATE-FILE]
/// Loads the data of v1 and the state. `File` is the lock of the state folder.
fn load() -> Result<(Data, Option<(Sync, std::fs::File)>), String> {
    let dir = v1::default_dir().ok_or("Cannot find the data folder. Set TAIGA_DATA.")?;
    let mut data = v1::load(&dir)?;
    if data.service != Service::AniList {
        return Ok((data, None));
    }
    let folder = eframe::storage_dir(APP_ID).ok_or("Cannot find the state folder.")?;
    let lock = state::lock(&folder)?;
    let file = state::path(&folder, &data);
    state::load(&file, &mut data)?;
    let token_file = sync::token_file(&file);
    let connect = move || {
        // [impl->REQ-ANILIST-LOGIN] A token of the login in this application comes first.
        let own = std::fs::read_to_string(&token_file).map(|t| t.trim().to_owned());
        let token = match own {
            Ok(token) if !token.is_empty() => token,
            _ => v1::anilist_token(&dir)?,
        };
        if let Some(expiry) = taiga_core::anilist::token_expiry(&token)
            && expiry <= chrono::Utc::now().timestamp()
        {
            let date = chrono::DateTime::from_timestamp(expiry, 0)
                .map(|d| {
                    d.with_timezone(&chrono::Local)
                        .format("%Y-%m-%d")
                        .to_string()
                })
                .unwrap_or_default();
            return Err(format!(
                "The AniList authorization expired on {date}. Log in to AniList again."
            ));
        }
        Ok(Box::new(AniList::new(token)) as Box<dyn Remote>)
    };
    Ok((data, Some((Sync::new(file, Box::new(connect)), lock))))
}

fn main() -> eframe::Result {
    let (data, sync) = match load() {
        Ok((data, sync)) => (Ok(data), sync),
        Err(error) => (Err(error), None),
    };
    let (sync, _lock) = sync.unzip();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Taiga")
            .with_app_id(APP_ID)
            .with_inner_size([1200.0, 800.0])
            .with_min_inner_size([640.0, 400.0])
            .with_icon(match tray::pixels() {
                Ok((rgba, width, height)) => egui::IconData {
                    rgba,
                    width,
                    height,
                },
                Err(_) => egui::IconData::default(),
            }),
        ..Default::default()
    };
    eframe::run_native(
        APP_ID,
        options,
        Box::new(|cc| {
            egui_extras::install_image_loaders(&cc.egui_ctx);
            add_bold_font(&cc.egui_ctx);
            let open = |path: &std::path::Path| open::that_detached(path);
            let mut app = App::new(data, Box::new(open));
            match app.data.service {
                Service::AniList => {
                    app.sync = sync;
                    if app.sync.is_some() {
                        let source = std::sync::Arc::new(taiga_core::anilist::search);
                        app.search = Some(search::SearchPage::new(source));
                    }
                }
                _ => {
                    app.message = "Edits and synchronization are available only for AniList.".into()
                }
            }
            if let Some(prefs) = cc
                .storage
                .and_then(|s| eframe::get_value(s, eframe::APP_KEY))
            {
                app.set_prefs(prefs);
            }
            app.start_scan(&cc.egui_ctx);
            app.start_detection(&cc.egui_ctx);
            match tray::Tray::new(&cc.egui_ctx) {
                Ok(tray) => app.tray = Some(tray),
                Err(error) => app.message = error,
            }
            Ok(Box::new(app))
        }),
    )
}

/// Adds the bold font of the system as the family `now_playing::BOLD`, if the system has one.
fn add_bold_font(ctx: &egui::Context) {
    const FILES: [&str; 3] = [
        r"C:\Windows\Fonts\segoeuib.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
        "/System/Library/Fonts/Supplemental/Arial Bold.ttf",
    ];
    let Some(bytes) = FILES.iter().find_map(|f| std::fs::read(f).ok()) else {
        return;
    };
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        now_playing::BOLD.into(),
        std::sync::Arc::new(egui::FontData::from_owned(bytes)),
    );
    // The fonts of the normal text give the characters that the bold font does not have.
    let mut family = vec![now_playing::BOLD.to_owned()];
    family.extend(fonts.families[&egui::FontFamily::Proportional].clone());
    fonts
        .families
        .insert(egui::FontFamily::Name(now_playing::BOLD.into()), family);
    ctx.set_fonts(fonts);
}

#[cfg(test)]
mod tests {
    // [unit->REQ-HAZARD-STATE-DIR]
    #[test]
    fn the_state_folder_is_not_the_taiga_folder() {
        assert_ne!(super::APP_ID.to_lowercase(), "taiga");
        let dir = eframe::storage_dir(super::APP_ID).unwrap();
        assert!(dir.components().any(|c| c.as_os_str() == "taiga-rs"));
    }

    // [unit->REQ-GUI-STACK]
    #[test]
    fn the_dependencies_do_not_include_qt() {
        let lock = include_str!("../../../Cargo.lock");
        let mut names = lock.lines().filter_map(|l| l.strip_prefix("name = \""));
        assert!(
            !names.any(|n| n.starts_with("qt") || n.starts_with("cxx-qt") || n.contains("qmeta"))
        );
    }
}

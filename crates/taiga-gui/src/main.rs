#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod views;

use app::App;

// [impl->REQ-HAZARD-STATE-DIR]
/// The name of the state folder. It must not be "taiga": see docs/KNOWN-HAZARDS.md, 1.1.
const APP_ID: &str = "taiga-rs";

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Taiga")
            .with_app_id(APP_ID)
            .with_inner_size([1200.0, 800.0])
            .with_min_inner_size([640.0, 400.0]),
        ..Default::default()
    };
    eframe::run_native(
        APP_ID,
        options,
        Box::new(|cc| {
            egui_extras::install_image_loaders(&cc.egui_ctx);
            let data = taiga_core::v1::default_dir()
                .ok_or_else(|| "Cannot find the data folder. Set TAIGA_DATA.".to_owned())
                .and_then(|dir| taiga_core::v1::load(&dir));
            let open = |path: &std::path::Path| open::that_detached(path);
            let mut app = App::new(data, Box::new(open));
            if let Some(prefs) = cc
                .storage
                .and_then(|s| eframe::get_value(s, eframe::APP_KEY))
            {
                app.set_prefs(prefs);
            }
            app.start_scan(&cc.egui_ctx);
            Ok(Box::new(app))
        }),
    )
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

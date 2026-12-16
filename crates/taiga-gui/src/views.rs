//! The list view, the card view, and the library view.

use std::collections::HashSet;
use std::path::PathBuf;

use egui::load::TexturePoll;
use egui::{
    Align2, Color32, CornerRadius, FontId, Key, Label, Rect, Response, RichText, ScrollArea, Sense,
    Ui, UiBuilder, Vec2, pos2, vec2,
};
use egui_extras::{Column as Width, TableBuilder};
use taiga_core::folders::{self, Item};
use taiga_core::list::{Column, progress_ratio};
use taiga_core::{Anime, ListEntry, ListStatus, format};

use crate::app::{App, Page};
use crate::dialogs;

const ROW_HEIGHT: f32 = 24.0;
const CARD_HEIGHT: f32 = 210.0;
const POSTER_WIDTH: f32 = 140.0;
const CARD_SPACING: f32 = 16.0;

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

fn cell(ui: &mut Ui, text: impl Into<egui::WidgetText>) {
    ui.add(Label::new(text).truncate().selectable(false));
}

pub fn empty(ui: &mut Ui, text: &str) {
    ui.centered_and_justified(|ui| ui.label(RichText::new(text).italics()));
}

fn progress_bar(ui: &Ui, rect: Rect, anime: &Anime, entry: &ListEntry, ratio: f32) {
    let painter = ui.painter_at(rect);
    let radius = CornerRadius::same(3);
    painter.rect_filled(rect, radius, Color32::from_gray(60));
    let filled = Rect::from_min_size(rect.min, vec2(rect.width() * ratio, rect.height()));
    painter.rect_filled(filled, radius, Color32::from_rgb(58, 122, 70));
    let watched = match anime.episode_count {
        count if count > 0 => entry.watched_episodes.clamp(0, count),
        _ => entry.watched_episodes.max(0),
    };
    let text = format!("{watched}/{}", format::number(anime.episode_count));
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        FontId::proportional(12.0),
        Color32::WHITE,
    );
}

/// Selects the anime on a click, and plays its next episode on a double-click.
fn anime_clicks(app: &mut App, response: &Response, id: i32) {
    if response.clicked() || response.double_clicked() {
        app.selected_anime = Some(id);
    }
    if response.double_clicked() {
        app.play_next();
    }
}

// [impl->REQ-VIEW-LIST]
pub fn list(app: &mut App, ui: &mut Ui) {
    if app.rows.is_empty() {
        return empty(ui, "No items found.");
    }
    const COLUMNS: [Column; 6] = [
        Column::Title,
        Column::Progress,
        Column::Score,
        Column::Type,
        Column::Season,
        Column::LastUpdated,
    ];
    let data = app.data.clone();
    let (mut sort, mut clicks, mut action) = (app.sort, None, None);
    TableBuilder::new(ui)
        .striped(true)
        .sense(Sense::click())
        .auto_shrink(false)
        .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
        .column(Width::remainder().at_least(200.0).clip(true))
        .columns(Width::initial(110.0).resizable(true).clip(true), 5)
        .header(ROW_HEIGHT, |mut header| {
            for column in COLUMNS {
                header.col(|ui| {
                    let arrow = match sort.primary {
                        key if key.column != column => "",
                        key if key.descending => " ▼",
                        _ => " ▲",
                    };
                    let text = format!("{}{arrow}", column.name());
                    if ui.selectable_label(false, text).clicked() {
                        sort.select(column);
                    }
                });
            }
        })
        .body(|body| {
            body.rows(ROW_HEIGHT, app.rows.len(), |mut row| {
                let id = app.rows[row.index()];
                let (anime, entry) = (&data.anime[&id], &data.entries[&id]);
                row.set_selected(app.selected_anime == Some(id));
                row.col(|ui| cell(ui, data.title(anime)));
                row.col(|ui| {
                    let rect = ui.max_rect().shrink(3.0);
                    let ratio = progress_ratio(anime, entry, app.today);
                    progress_bar(ui, rect, anime, entry, ratio);
                });
                row.col(|ui| cell(ui, format::rating(entry.score, data.rating)));
                row.col(|ui| cell(ui, format::anime_type(anime.kind)));
                row.col(|ui| cell(ui, format::season(anime.date_started)));
                row.col(|ui| cell(ui, format::relative_time(entry.last_updated, now())));
                let response = row.response();
                if let Some(new) = dialogs::menu(app, &response, id) {
                    action = Some((id, new));
                }
                if response.clicked() || response.double_clicked() {
                    clicks = Some((response, id));
                }
            });
        });
    app.sort = sort;
    if let Some((response, id)) = clicks {
        anime_clicks(app, &response, id);
    }
    if let Some((id, action)) = action {
        app.act(id, action);
    }
}

/// The number of columns and the width of a card. Source: upstream `ListItemDelegateCards`.
fn card_grid(available: f32) -> (usize, f32) {
    let columns = (1..=4)
        .rev()
        .find(|n| available - *n as f32 * CARD_SPACING > *n as f32 * 360.0)
        .unwrap_or(1);
    let spacing = (columns - 1) as f32 * CARD_SPACING;
    (columns, ((available - spacing) / columns as f32).floor())
}

// [impl->REQ-VIEW-CARDS]
pub fn cards(app: &mut App, ui: &mut Ui) {
    if app.rows.is_empty() {
        return empty(ui, "No items found.");
    }
    let rows = std::mem::take(&mut app.rows);
    card_rows(app, ui, &rows, None);
    app.rows = rows;
}

/// The cards of the anime in `rows`. A different `results` starts again at the top.
pub fn card_rows(app: &mut App, ui: &mut Ui, rows: &[i32], results: Option<String>) {
    let (columns, width) = card_grid(ui.available_width() - ui.spacing().scroll.bar_width);
    ui.spacing_mut().item_spacing = Vec2::splat(CARD_SPACING);
    let (mut clicks, mut action) = (None, None);
    ScrollArea::vertical()
        .id_salt(results)
        .auto_shrink(false)
        .show_rows(
            ui,
            CARD_HEIGHT,
            rows.len().div_ceil(columns),
            |ui, visible| {
                for row in visible {
                    ui.horizontal(|ui| {
                        for id in rows.iter().skip(row * columns).take(columns) {
                            let (response, add) = card(app, ui, *id, width);
                            if let Some(status) = add {
                                action = Some((*id, dialogs::Action::Add(status)));
                            }
                            if let Some(new) = dialogs::menu(app, &response, *id) {
                                action = Some((*id, new));
                            }
                            if response.clicked() || response.double_clicked() {
                                clicks = Some((response, *id));
                            }
                        }
                    });
                }
            },
        );
    if let Some((response, id)) = clicks {
        anime_clicks(app, &response, id);
    }
    if let Some((id, action)) = action {
        app.act(id, action);
    }
}

/// The second value is the list status that the user selected for a new entry.
fn card(app: &App, ui: &mut Ui, id: i32, width: f32) -> (Response, Option<ListStatus>) {
    let (anime, entry) = (&app.data.anime[&id], app.data.entries.get(&id));
    let (rect, response) = ui.allocate_exact_size(vec2(width, CARD_HEIGHT), Sense::click());
    let selected = app.selected_anime == Some(id);
    let visuals = ui.visuals();
    let fill = match response.hovered() {
        true => visuals.widgets.hovered.weak_bg_fill,
        false => visuals.faint_bg_color,
    };
    let border = match selected {
        true => visuals.selection.stroke,
        false => visuals.widgets.noninteractive.bg_stroke,
    };
    ui.painter()
        .rect(rect, 4.0, fill, border, egui::StrokeKind::Inside);

    let poster = Rect::from_min_size(rect.min, vec2(POSTER_WIDTH, CARD_HEIGHT));
    paint_poster(app, ui, anime, poster);
    let bar = Rect::from_min_max(pos2(poster.left(), poster.bottom() - 28.0), poster.max);
    let mut add = None;
    if let Some(entry) = entry {
        let ratio = progress_ratio(anime, entry, app.today);
        progress_bar(ui, bar.shrink(4.0), anime, entry, ratio);
    } else if app.sync.is_some() {
        let mut ui = ui.new_child(UiBuilder::new().max_rect(bar.shrink(4.0)));
        ui.centered_and_justified(|ui| {
            ui.menu_button("Add to list", |ui| add = dialogs::statuses(ui));
        });
    }

    let text = Rect::from_min_max(pos2(poster.right(), rect.top()), rect.max).shrink(10.0);
    // `new_child` does not move the cursor of the row, so the next card keeps its position.
    let layout = egui::Layout::top_down(egui::Align::Min);
    let ui = &mut ui.new_child(UiBuilder::new().max_rect(text).layout(layout));
    {
        ui.set_clip_rect(text.intersect(ui.clip_rect()));
        ui.spacing_mut().item_spacing = vec2(0.0, 3.0);
        cell(ui, RichText::new(app.data.title(anime)).strong().size(15.0));
        let mut summary = vec![format::anime_type(anime.kind).to_owned()];
        if anime.episode_count != 1 {
            summary.push(format!("{} episodes", format::number(anime.episode_count)));
        }
        summary.push(format::season(anime.date_started));
        summary.push(format::score(anime.score));
        cell(ui, RichText::new(summary.join(" · ")).strong());
        let dates = format::date_range(anime.date_started, anime.date_finished);
        cell(
            ui,
            format!("{dates} ({})", format::airing_status(anime.status)),
        );
        let companies = match anime.studios.is_empty() {
            true => &anime.producers,
            false => &anime.studios,
        };
        for names in [&anime.genres, companies] {
            if !names.is_empty() {
                cell(ui, names.join(", "));
            }
        }
        if let Some(note) = app.list_note(id).filter(|_| app.page == Page::Search) {
            cell(
                ui,
                RichText::new(note).color(Color32::from_rgb(120, 200, 130)),
            );
        }
        // The card cannot show more than this, and the layout of a long text is slow.
        let synopsis: String = format::plain_text(&anime.synopsis)
            .chars()
            .take(400)
            .collect();
        ui.add(Label::new(RichText::new(synopsis).weak().size(11.0)).selectable(false));
    }
    (response, add)
}

/// `file://C:/x` would make `C:` the name of a server, so the path always starts with a slash.
fn file_uri(path: &std::path::Path) -> String {
    let path = path.display().to_string().replace('\\', "/");
    format!("file:///{}", path.trim_start_matches('/'))
}

// ponytail: egui keeps each poster in memory, and posters from the web load again in each session.
// Add a disk cache and `forget_image` when the memory for a large list is a problem.
fn paint_poster(app: &App, ui: &Ui, anime: &Anime, rect: Rect) {
    ui.painter().rect_filled(rect, 4.0, Color32::from_gray(40));
    let uri = if app.posters.contains(&anime.id) {
        let path = app.data.poster_dir.join(format!("{}.jpg", anime.id));
        file_uri(&path)
    } else if anime.image_url.starts_with("https://") {
        anime.image_url.clone()
    } else {
        return;
    };
    match egui::Image::from_uri(uri).load_for_size(ui.ctx(), rect.size()) {
        Ok(TexturePoll::Ready { texture }) => {
            // Fills the rectangle, and cuts the two sides that are too long.
            let scale = (rect.width() / texture.size.x).max(rect.height() / texture.size.y);
            let shown = rect.size() / (texture.size * scale);
            let uv = Rect::from_center_size(pos2(0.5, 0.5), shown);
            ui.painter().image(texture.id, rect, uv, Color32::WHITE);
        }
        Ok(TexturePoll::Pending { .. }) => {
            egui::Spinner::new()
                .paint_at(ui, Rect::from_center_size(rect.center(), Vec2::splat(24.0)));
        }
        Err(_) => {} // the gray rectangle stays
    }
}

/// The visible items of a folder, with their depth in the tree.
fn flatten<'a>(
    item: &'a Item,
    expanded: &HashSet<PathBuf>,
    depth: usize,
    rows: &mut Vec<(usize, &'a Item)>,
) {
    for child in item.children.iter().flatten() {
        rows.push((depth, child));
        if expanded.contains(&child.path) {
            flatten(child, expanded, depth + 1, rows);
        }
    }
}

// [impl->REQ-VIEW-LIBRARY]
pub fn library(app: &mut App, ui: &mut Ui) {
    let Some(root) = app.roots.get(app.root) else {
        return empty(
            ui,
            "No library folder. Add a folder in the settings of Taiga.",
        );
    };
    let mut rows = vec![];
    flatten(root, &app.expanded, 0, &mut rows);
    if rows.is_empty() {
        return empty(ui, "No items found.");
    }
    let data = app.data.clone();
    let (mut selected, mut activated): (Option<Item>, Option<Item>) = (None, None);
    let enter = ui.input(|i| i.key_pressed(Key::Enter));
    TableBuilder::new(ui)
        .id_salt(app.root)
        .striped(true)
        .sense(Sense::click())
        .auto_shrink(false)
        .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
        .column(Width::remainder().at_least(200.0).clip(true))
        .column(Width::initial(260.0).resizable(true).clip(true))
        .columns(Width::initial(90.0).resizable(true).clip(true), 3)
        .header(ROW_HEIGHT, |mut header| {
            for name in ["Name", "Anime", "Episode", "Size", "Last modified"] {
                header.col(|ui| cell(ui, RichText::new(name).strong()));
            }
        })
        .body(|body| {
            body.rows(ROW_HEIGHT, rows.len(), |mut row| {
                let (depth, item) = rows[row.index()];
                let current = app.selected_path.as_ref() == Some(&item.path);
                row.set_selected(current);
                let folder = item.children.is_some();
                let mut arrow = false;
                row.col(|ui| {
                    ui.add_space(depth as f32 * 18.0);
                    if folder {
                        let open = app.expanded.contains(&item.path);
                        let text = if open { "▾" } else { "▸" };
                        arrow = ui.add(egui::Button::new(text).frame(false)).clicked();
                    }
                    let name = RichText::new(&item.name);
                    let playable = folder || folders::path_to_open(item).is_some();
                    cell(ui, if playable { name } else { name.weak() });
                });
                let video = item.video.clone().unwrap_or_default();
                row.col(|ui| match data.anime.get(&video.anime_id) {
                    Some(anime) => cell(ui, data.title(anime)),
                    None => cell(ui, RichText::new(&video.title).weak()),
                });
                row.col(|ui| match video.episodes {
                    Some((first, last)) if first != last => cell(ui, format!("{first}-{last}")),
                    Some((first, _)) => cell(ui, first.to_string()),
                    None => {}
                });
                row.col(|ui| {
                    if !folder {
                        cell(ui, format::file_size(item.size));
                    }
                });
                row.col(|ui| cell(ui, format::relative_time(item.modified, now())));
                let response = row.response();
                if response.clicked() {
                    selected = Some(item.clone());
                }
                if arrow || response.double_clicked() || (enter && current) {
                    activated = Some(item.clone());
                }
            });
        });
    if let Some(item) = selected {
        app.selected_anime = item.video.map(|v| v.anime_id).filter(|id| *id != 0);
        app.selected_path = Some(item.path);
    }
    if let Some(item) = activated {
        if item.children.is_none() {
            app.play(&item);
        } else if !app.expanded.remove(&item.path) {
            app.expanded.insert(item.path);
        }
    }
}

#[cfg(test)]
pub mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use egui_kittest::{Harness, kittest::Queryable};
    use taiga_core::{Data, Rating, Service, recognition::Recognizer};

    use super::*;

    /// Uses the system fonts, as eframe does in the application.
    fn builder() -> egui_kittest::HarnessBuilder<App> {
        Harness::builder().with_context_setup(|ctx| {
            let fonts = egui_system_font_provider::SystemFontProvider::new();
            ctx.add_font_provider(std::sync::Arc::new(fonts));
        })
    }

    type Opened = Rc<RefCell<Vec<PathBuf>>>;

    pub fn harness(page: Page) -> (tempfile::TempDir, Opened, Harness<'static, App>) {
        let dir = tempfile::tempdir().unwrap();
        for file in ["Alpha/Alpha - 03.mkv", "Alpha/notes.txt", "Beta - 01.mkv"] {
            let path = dir.path().join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "data").unwrap();
        }
        let mut data = Data::empty(Service::AniList, Rating::AniList10);
        for (id, title, watched_episodes, score) in [(1, "Alpha", 2, 70), (2, "Beta", 0, 90)] {
            let anime = Anime {
                id,
                romaji: title.into(),
                episode_count: 12,
                genres: vec![format!("Genre {title}")],
                synopsis: format!("About <i>{title}</i>."),
                ..Default::default()
            };
            let entry = ListEntry {
                anime_id: id,
                status: ListStatus::Watching,
                watched_episodes,
                score,
                last_updated: 10 - i64::from(id),
                ..Default::default()
            };
            data.anime.insert(id, anime);
            data.entries.insert(id, entry);
        }
        let root = folders::scan(dir.path(), &Recognizer::new(&data)).unwrap();
        let opened = Opened::default();
        let log = opened.clone();
        let open = move |path: &std::path::Path| {
            log.borrow_mut().push(path.to_owned());
            Ok(())
        };
        let mut app = App::new(Ok(data), Box::new(open));
        app.roots = vec![root];
        app.page = page;
        let mut harness = builder().with_size([1200.0, 700.0]).build_eframe(|_| app);
        harness.run();
        (dir, opened, harness)
    }

    // [unit->REQ-VIEW-LIST]
    #[test]
    fn list_view_sorts_by_a_click_on_the_header() {
        let (_dir, _, mut harness) = harness(Page::List);
        harness.get_by_label("Alpha");
        assert_eq!(harness.state().rows, [1, 2]);
        harness.get_by_label("Score").click();
        harness.run();
        assert_eq!(harness.state().rows, [2, 1]);
        harness.get_by_label("Score ▼").click();
        harness.run();
        assert_eq!(harness.state().rows, [1, 2]);
    }

    // [unit->REQ-VIEW-CARDS]
    #[test]
    fn card_view_shows_the_summary_of_each_anime() {
        let (_dir, _, harness) = harness(Page::Cards);
        harness.get_by_label("Genre Alpha");
        harness.get_by_label("Genre Beta");
        harness.get_by_label("About Beta.");
    }

    // [unit->REQ-VIEW-CARDS]
    #[test]
    fn card_grid_has_one_to_four_columns() {
        for (width, columns) in [(300.0, 1), (700.0, 1), (800.0, 2), (1200.0, 3), (4000.0, 4)] {
            let (n, card) = card_grid(width);
            assert_eq!(n, columns, "{width}");
            assert!(card * n as f32 + CARD_SPACING * (n - 1) as f32 <= width);
        }
    }

    // [unit->REQ-VIEW-LIBRARY] [unit->REQ-PLAY]
    #[test]
    fn library_view_opens_folders_and_plays_the_next_episode() {
        let (dir, opened, mut harness) = harness(Page::Library);
        harness.get_by_label("Beta - 01.mkv");
        assert!(harness.query_by_label("Alpha - 03.mkv").is_none());
        harness.get_by_label("▸").click();
        harness.run();
        harness.get_by_label("Alpha - 03.mkv");
        harness.get_by_label("notes.txt");

        harness.get_by_label("Play next episode").click();
        harness.run();
        // Alpha has the latest change, and the user watched two of its episodes.
        assert_eq!(
            *opened.borrow(),
            [dir.path().join("Alpha").join("Alpha - 03.mkv")]
        );

        harness.state_mut().selected_anime = Some(2);
        harness.get_by_label("Play next episode").click();
        harness.run();
        assert_eq!(opened.borrow()[1], dir.path().join("Beta - 01.mkv"));
    }

    /// Draws each view with the real data into the folder `TAIGA_SHOTS`. Run it by hand:
    /// `cargo test -p taiga-gui screenshots -- --ignored`
    #[test]
    #[ignore = "needs the data of an installed Taiga v1"]
    fn screenshots() {
        let out = PathBuf::from(std::env::var_os("TAIGA_SHOTS").expect("TAIGA_SHOTS"));
        for (page, name) in [
            (Page::List, "list"),
            (Page::Cards, "cards"),
            (Page::Library, "library"),
            (Page::List, "edit"),
            (Page::Search, "search"),
        ] {
            let data = taiga_core::v1::load(&taiga_core::v1::default_dir().unwrap()).unwrap();
            let recognizer = Recognizer::new(&data);
            let root = folders::scan(&data.library_folders[0], &recognizer).unwrap();
            let mut app = App::new(Ok(data), Box::new(|_| Ok(())));
            app.expanded = root
                .children
                .iter()
                .flatten()
                .take(2)
                .map(|i| i.path.clone())
                .collect();
            app.roots = vec![root];
            app.page = page;
            let mut harness = builder()
                .with_size([1200.0, 700.0])
                .wgpu()
                .build_eframe(|cc| {
                    egui_extras::install_image_loaders(&cc.egui_ctx);
                    app
                });
            if name == "edit" {
                // The state file is in a temporary folder, and there is no connection.
                let file = out.join("screenshot-state.json");
                let connect = Box::new(|| Err("No connection".to_owned()));
                let app = harness.state_mut();
                app.sync = Some(crate::sync::Sync::new(file, connect));
                let id = app
                    .data
                    .entries
                    .values()
                    .find(|e| e.status == ListStatus::Watching);
                let id = id.unwrap().anime_id;
                app.act(id, dialogs::Action::Watched(1));
                app.act(id, dialogs::Action::Edit);
            }
            if name == "search" {
                // This request has no account data.
                let source = std::sync::Arc::new(taiga_core::anilist::search);
                let file = out.join("screenshot-state.json");
                let connect = Box::new(|| Err("No connection".to_owned()));
                harness.state_mut().sync = Some(crate::sync::Sync::new(file, connect));
                harness.state_mut().search = Some(crate::search::SearchPage::new(source));
                harness.step();
                harness.step();
                harness.get_by_label("Start search").click();
            }
            for _ in 0..40 {
                harness.step();
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            let image = harness.render().unwrap();
            image.save(out.join(format!("{name}.png"))).unwrap();
        }
    }

    // [unit->REQ-VIEW-CARDS]
    #[test]
    fn a_poster_uri_has_no_server_name() {
        let uri = |path: &str| file_uri(std::path::Path::new(path));
        assert_eq!(uri("/data/1.jpg"), "file:///data/1.jpg");
        assert_eq!(uri(r"C:\data\1.jpg"), "file:///C:/data/1.jpg");
    }

    #[test]
    fn a_load_error_is_visible() {
        let app = App::new(Err("No such file".into()), Box::new(|_| Ok(())));
        let mut harness = builder().build_eframe(|_| app);
        harness.run();
        harness.get_by_label("No such file");
    }
}

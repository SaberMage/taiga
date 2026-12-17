//! The list view, the card view, and the library view.

use std::collections::{BTreeSet, HashSet};
use std::path::PathBuf;

use egui::load::TexturePoll;
use egui::{
    Align2, Color32, CornerRadius, FontId, Key, Label, Rect, Response, RichText, ScrollArea, Sense,
    Ui, UiBuilder, Vec2, pos2, vec2,
};
use egui_extras::{Column as Width, TableBuilder};
use taiga_core::folders::{self, Item};
use taiga_core::list::{self, Column, progress_ratio};
use taiga_core::{AiringStatus, Anime, ListStatus, format};

use crate::app::{App, Page};
use crate::dialogs::{self, Action};

const ROW_HEIGHT: f32 = 24.0;
pub const CARD_HEIGHT: f32 = 210.0;
pub const POSTER_WIDTH: f32 = 140.0;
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

// [impl->REQ-LIST-PROGRESS-DETAIL]
/// The bar of the watched episodes, with thin bars for the aired episodes and for the episodes in the
/// library folders. Source: upstream v1 `DrawProgressBar`. Gives the action of the "-" or "+" button.
fn progress_bar(app: &App, ui: &mut Ui, rect: Rect, id: i32) -> Option<Action> {
    let (anime, entry) = (&app.data.anime[&id], &app.data.entries[&id]);
    let none = BTreeSet::new();
    let available = app.available.get(&id).unwrap_or(&none);
    let painter = ui.painter_at(rect);
    let radius = CornerRadius::same(3);
    painter.rect_filled(rect, radius, Color32::from_gray(60));
    let thin = |from: f32, to: f32, color| {
        let x = |ratio: f32| rect.left() + rect.width() * ratio;
        let part = Rect::from_min_max(
            pos2(x(from), rect.bottom() - 3.0),
            pos2(x(to), rect.bottom()),
        );
        painter.rect_filled(part, 0.0, color);
    };
    let aired = list::aired_ratio(anime, entry, app.today);
    if aired > 0.0 {
        thin(0.0, aired, Color32::from_gray(120));
    }
    let ratio = progress_ratio(anime, entry, app.today);
    let filled = Rect::from_min_size(rect.min, vec2(rect.width() * ratio, rect.height()));
    painter.rect_filled(filled, radius, Color32::from_rgb(58, 122, 70));
    for (from, to) in list::available_spans(anime, entry, available, app.today) {
        thin(from, to, Color32::from_rgb(120, 210, 110));
    }
    let watched = match anime.episode_count {
        count if count > 0 => entry.watched_episodes.clamp(0, count),
        _ => entry.watched_episodes.max(0),
    };
    let text = format!("{watched}/{}", format::number(anime.episode_count));
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        &text,
        FontId::proportional(12.0),
        Color32::WHITE,
    );
    let next = format::next_episode(anime, now());
    let tooltip = list::availability(anime, entry, available, app.today, next);
    let hover = ui.interact(rect, egui::Id::unique(("progress", id)), Sense::hover());
    let kind = egui::Role::ProgressIndicator;
    hover.widget_info(|| egui::WidgetInfo::labeled(kind, true, &text));
    if !tooltip.is_empty() {
        hover.on_hover_text(tooltip);
    }

    // Source: upstream v1 `AnimeListDialog::ListView::RefreshItem`.
    let status = entry.status;
    let changeable = status != ListStatus::Dropped
        && (status != ListStatus::Completed || entry.rewatching)
        && app.sync.is_some();
    if !changeable || !ui.rect_contains_pointer(rect) {
        return None;
    }
    let side = vec2(rect.height(), rect.height());
    let count = anime.episode_count;
    let mut action = None;
    let mut button = |min, text: &str, hint: &str, new| {
        // `new_child` does not move the cursor, so the layout around the bar stays the same.
        let mut ui = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(min, side)));
        let button = egui::Button::new(text).min_size(side);
        if ui.add(button).on_hover_text(hint).clicked() {
            action = Some(new);
        }
    };
    if entry.watched_episodes > 0 {
        button(rect.min, "-", "-1 episode", Action::Decrement);
    }
    if count <= 0 || count > entry.watched_episodes {
        let min = pos2(rect.right() - side.x, rect.top());
        let next = Action::Watched(entry.watched_episodes + 1);
        button(min, "+", "+1 episode", next);
    }
    action
}

// [impl->REQ-LIST-AIRING-MARKER] [impl->REQ-NOW-PLAYING-VIEW]
/// A colored dot for the airing status. Source: upstream v1 `StatusToIcon`. The anime that plays
/// has a play marker, as in v1 `OnAnimeWatchingStart`.
fn airing_marker(ui: &mut Ui, status: AiringStatus, id: i32, playing: bool) {
    if playing {
        let rect = ui.max_rect();
        let hover = ui.interact(rect, egui::Id::unique(("airing", id)), Sense::hover());
        hover.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, "Now playing"));
        let text = egui::RichText::new("▶").color(Color32::from_rgb(96, 198, 83));
        ui.label(text);
        hover.on_hover_text("Now playing");
        return;
    }
    let color = match status {
        AiringStatus::Airing => Color32::from_rgb(96, 198, 83),
        AiringStatus::Finished => Color32::from_rgb(80, 140, 230),
        AiringStatus::NotYetAired => Color32::from_rgb(220, 80, 80),
        AiringStatus::Unknown => Color32::from_gray(140),
    };
    let rect = ui.max_rect();
    ui.painter().circle_filled(rect.center(), 5.0, color);
    let hover = ui.interact(rect, egui::Id::unique(("airing", id)), Sense::hover());
    let name = format::airing_status(status);
    hover.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, name));
    hover.on_hover_text(name);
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
        .column(Width::exact(14.0))
        .column(Width::remainder().at_least(200.0).clip(true))
        .columns(Width::initial(110.0).resizable(true).clip(true), 5)
        .header(ROW_HEIGHT, |mut header| {
            header.col(|_| {});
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
                let playing = app.playing.as_ref().is_some_and(|p| p.found.anime_id == id);
                let status = list::airing_status(anime, app.today);
                row.col(|ui| airing_marker(ui, status, id, playing));
                row.col(|ui| cell(ui, data.title(anime)));
                row.col(|ui| {
                    let rect = ui.max_rect().shrink(3.0);
                    if let Some(new) = progress_bar(app, ui, rect, id) {
                        action = Some((id, new));
                    }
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
                            let (response, new) = card(app, ui, *id, width);
                            if let Some(new) = new {
                                action = Some((*id, new));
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

/// The second value is the action of a button on the card.
fn card(app: &App, ui: &mut Ui, id: i32, width: f32) -> (Response, Option<Action>) {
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
    let mut action = None;
    if entry.is_some() {
        action = progress_bar(app, ui, bar.shrink(4.0), id);
    } else if app.sync.is_some() {
        let mut ui = ui.new_child(UiBuilder::new().max_rect(bar.shrink(4.0)));
        ui.centered_and_justified(|ui| {
            ui.menu_button("Add to list", |ui| {
                action = dialogs::statuses(ui).map(Action::Add);
            });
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
        // [impl->REQ-AIRING-NEXT]
        if let Some(next) = format::next_episode(anime, now()) {
            cell(ui, next);
        }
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
    (response, action)
}

/// `file://C:/x` would make `C:` the name of a server, so the path always starts with a slash.
fn file_uri(path: &std::path::Path) -> String {
    let path = path.display().to_string().replace('\\', "/");
    format!("file:///{}", path.trim_start_matches('/'))
}

// ponytail: egui keeps each poster in memory. Use `forget_image` when the memory for a large list
// is a problem.
pub fn paint_poster(app: &App, ui: &Ui, anime: &Anime, rect: Rect) {
    ui.painter().rect_filled(rect, 4.0, Color32::from_gray(40));
    let Some(uri) = poster_uri(app, anime) else {
        return;
    };
    if let Some(path) = cached_poster(app, anime).filter(|_| uri.starts_with("https://")) {
        save_poster(ui.ctx(), &uri, &path);
    }
    match cover(ui, uri, rect.size()) {
        Some(Ok((texture, uv))) => {
            ui.painter().image(texture, rect, uv, Color32::WHITE);
        }
        Some(Err(())) => {
            egui::Spinner::new()
                .paint_at(ui, Rect::from_center_size(rect.center(), Vec2::splat(24.0)));
        }
        None => {} // the gray rectangle stays
    }
}

/// The poster file of v1, else the poster file in the cache, else the poster address.
pub fn poster_uri(app: &App, anime: &Anime) -> Option<String> {
    if app.posters.contains(&anime.id) {
        let path = app.data.poster_dir.join(format!("{}.jpg", anime.id));
        Some(file_uri(&path))
    } else if let Some(path) = cached_poster(app, anime).filter(|p| p.exists()) {
        Some(file_uri(&path))
    } else {
        anime
            .image_url
            .starts_with("https://")
            .then(|| anime.image_url.clone())
    }
}

// ponytail: one file check for each poster from the web in each frame, and a new cover address
// does not replace the file. Keep a set of the files and the address if this becomes a problem.
// [impl->REQ-POSTER-CACHE]
/// The cache file of the poster from the web: `<id>.<extension of the address>`.
fn cached_poster(app: &App, anime: &Anime) -> Option<PathBuf> {
    let extension = anime.image_url.rsplit_once('.')?.1;
    let valid = matches!(extension, "jpg" | "jpeg" | "png" | "webp" | "gif");
    let folder = app.poster_cache.as_ref().filter(|_| valid)?;
    Some(folder.join(format!("{}.{extension}", anime.id)))
}

/// Writes the poster that egui loaded from the web. A failure only means no cache.
fn save_poster(ctx: &egui::Context, uri: &str, path: &std::path::Path) {
    if path.exists() {
        return;
    }
    let Ok(egui::load::BytesPoll::Ready { bytes, .. }) = ctx.try_load_bytes(uri) else {
        return;
    };
    let temporary = path.with_extension("tmp");
    let _ = path
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(&temporary, &*bytes))
        .and_then(|()| std::fs::rename(&temporary, path));
}

/// The texture of an image, and the part of it that fills `size`: the two sides that are too
/// long are cut. `Some(Err(()))` while the image loads; `None` if it cannot load.
pub fn cover(ui: &Ui, uri: String, size: Vec2) -> Option<Result<(egui::TextureId, Rect), ()>> {
    match egui::Image::from_uri(uri).load_for_size(ui.ctx(), size) {
        Ok(TexturePoll::Ready { texture }) => {
            let scale = (size.x / texture.size.x).max(size.y / texture.size.y);
            let shown = size / (texture.size * scale);
            Some(Ok((
                texture.id,
                Rect::from_center_size(pos2(0.5, 0.5), shown),
            )))
        }
        Ok(TexturePoll::Pending { .. }) => Some(Err(())),
        Err(_) => None,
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
    use std::sync::Arc;

    use egui_kittest::{Harness, kittest::Queryable};
    use taiga_core::{Data, ListEntry, Rating, Service, recognition::Recognizer};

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
        app.available = folders::available(std::slice::from_ref(&root));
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

    /// The harness with a state file in the temporary folder and no connection.
    pub fn editable(page: Page) -> (tempfile::TempDir, Opened, Harness<'static, App>) {
        let (dir, opened, mut harness) = harness(page);
        let file = dir.path().join("state.json");
        let connect = Box::new(|| Err("No connection".to_owned()));
        harness.state_mut().sync = Some(crate::sync::Sync::new(file, connect));
        harness.run();
        (dir, opened, harness)
    }

    // [unit->REQ-LIST-PROGRESS-DETAIL] [unit->REQ-LIST-AIRING-MARKER]
    #[test]
    fn progress_bar_shows_the_missing_episodes_and_changes_the_progress() {
        let (_dir, _, mut harness) = editable(Page::List);
        // Without dates and a status, the anime is not yet aired.
        assert_eq!(harness.get_all_by_label("Not yet aired").count(), 2);
        // The library has only episode 3 of Alpha.
        harness.get_by_label("2/12").hover();
        for _ in 0..40 {
            harness.step();
        }
        harness.get_by_label("Missing: #1-2");
        harness.get_by_label("+").click();
        harness.run();
        assert_eq!(harness.state().data.entries[&1].watched_episodes, 3);
        harness.get_by_label("3/12").hover();
        harness.run();
        harness.get_by_label("-").click();
        harness.run();
        assert_eq!(harness.state().data.entries[&1].watched_episodes, 2);
        // Beta has no watched episode, so it has no "-" button.
        harness.get_by_label("0/12").hover();
        harness.run();
        assert!(harness.query_by_label("-").is_none());
        harness.get_by_label("+");
    }

    // [unit->REQ-MENU-FILES] [unit->REQ-MENU-INFO] [unit->REQ-MENU-NYAA]
    #[test]
    fn menu_opens_files_folders_and_information() {
        // The items that do not change the list work without a connection.
        let (dir, opened, mut harness) = harness(Page::List);
        let select = |harness: &mut Harness<App>, item: &str| {
            harness.get_by_label("Alpha").click_secondary();
            harness.run();
            harness.get_by_label(item).click();
            harness.run();
        };
        select(&mut harness, "Play next episode (#3)");
        select(&mut harness, "Open folder");
        select(&mut harness, "Search Nyaa.si");
        assert_eq!(
            *opened.borrow(),
            [
                dir.path().join("Alpha").join("Alpha - 03.mkv"),
                dir.path().join("Alpha"),
                PathBuf::from("https://nyaa.si/?f=0&c=1_2&q=Alpha"),
            ]
        );
        select(&mut harness, "Play last episode (#2)");
        assert_eq!(
            harness.state().message,
            "Episode 2 is not in the library folders."
        );
        assert!(harness.query_by_label("Edit…").is_none());

        select(&mut harness, "Information");
        harness.get_by_label("Genre Alpha");
        harness.get_by_label("About Alpha.");
        harness.get_by_label("Open on AniList").click();
        harness.run();
        let url = PathBuf::from("https://anilist.co/anime/1");
        assert_eq!(opened.borrow().last(), Some(&url));
        harness.get_by_label("Close").click();
        harness.run();
        assert!(harness.state().dialog.is_none());
    }

    // [unit->REQ-LIST-EXPORT]
    #[test]
    fn export_writes_the_list_to_the_folder() {
        let (dir, _, mut harness) = harness(Page::List);
        let folder = dir.path().join("export");
        std::fs::create_dir(&folder).unwrap();
        harness.get_by_label("Export").click();
        harness.run();
        harness.get_by_label("Markdown…").click();
        harness.run();
        let Some(dialogs::Dialog::Export { folder: text, .. }) = &mut harness.state_mut().dialog
        else {
            panic!("no export dialog");
        };
        *text = folder.display().to_string();
        harness.run();
        // The second "Export" is the button of the dialog.
        harness.get_all_by_label("Export").last().unwrap().click();
        harness.run();
        let files: Vec<_> = std::fs::read_dir(&folder).unwrap().collect();
        let path = files[0].as_ref().unwrap().path();
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text, "# Watching\n\n- Alpha (2/12)\n- Beta (0/12)\n");
        assert!(harness.state().message.starts_with("Exported list to"));
        assert!(harness.state().dialog.is_none());
    }

    // [unit->REQ-INFO-DETAILS]
    #[test]
    fn information_shows_the_details_and_opens_the_editor() {
        let (_dir, _, mut harness) = editable(Page::List);
        let data = Arc::make_mut(&mut harness.state_mut().data);
        let anime = data.anime.get_mut(&1).unwrap();
        anime.kind = taiga_core::AnimeType::Ova;
        anime.episode_length = 24;
        anime.tags = vec!["Tag Alpha".into()];
        harness.get_by_label("Alpha").click_secondary();
        harness.run();
        harness.get_by_label("Information").click();
        harness.run();
        harness.get_by_label("Tag Alpha");
        harness.get_by_label("24m per episode");
        harness.get_by_label("Edit…").click();
        harness.run();
        let dialog = &harness.state().dialog;
        assert!(matches!(dialog, Some(dialogs::Dialog::Edit(_))));
        harness.get_by_label("Save");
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
            app.available = folders::available(std::slice::from_ref(&root));
            app.roots = vec![root];
            app.page = page;
            let mut harness = builder()
                .with_size([1200.0, 700.0])
                .wgpu()
                .build_eframe(|cc| {
                    egui_extras::install_image_loaders(&cc.egui_ctx);
                    app
                });
            if name == "list" {
                let file = out.join("screenshot-state.json");
                let connect = Box::new(|| Err("No connection".to_owned()));
                harness.state_mut().sync = Some(crate::sync::Sync::new(file, connect));
                harness.step();
                let bars = harness.get_all_by_role(egui::Role::ProgressIndicator);
                bars.into_iter().nth(1).unwrap().hover();
            }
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

    // [unit->REQ-POSTER-CACHE]
    #[test]
    fn a_poster_from_the_web_goes_to_the_cache() {
        let (dir, _, mut harness) = harness(Page::Cards);
        let url = "https://example.invalid/cover/1.jpg";
        let cache = dir.path().join("posters");
        let app = harness.state_mut();
        app.poster_cache = Some(cache.clone());
        Arc::make_mut(&mut app.data)
            .anime
            .get_mut(&1)
            .unwrap()
            .image_url = url.into();
        // egui gives these bytes for the address, so the test uses no network.
        harness.ctx.include_bytes(url, b"poster".as_slice());
        let anime = harness.state().data.anime[&1].clone();
        assert_eq!(poster_uri(harness.state(), &anime).unwrap(), url);
        harness.run();
        assert_eq!(std::fs::read(cache.join("1.jpg")).unwrap(), b"poster");
        let uri = poster_uri(harness.state(), &anime).unwrap();
        assert_eq!(uri, file_uri(&cache.join("1.jpg")));
        // Without a cache folder, nothing is written.
        harness.state_mut().poster_cache = None;
        assert_eq!(poster_uri(harness.state(), &anime).unwrap(), url);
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

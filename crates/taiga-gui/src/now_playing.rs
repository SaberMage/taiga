//! The detection of media players, the list update, the "Now Playing" page, and the tray.
//! Source: upstream v1 `track/media.cpp`, `taiga/timer.cpp`, `ui/ui.cpp`, and
//! `ui/dlg/dlg_anime_info.cpp` (`NowPlayingDialog`).

use std::sync::mpsc::channel;
use std::time::Duration;

use egui::{Color32, FontId, Rect, Sense, Ui, ViewportCommand, WidgetInfo, pos2, vec2};
use taiga_core::ListStatus;
use taiga_core::folders::Item;
use taiga_core::playing::{self, Media};
use taiga_core::recognition::Recognizer;

use crate::app::{App, Page};
use crate::dialogs::{self, Action};
use crate::tray::Command;
use crate::views;

/// v1 `recognition/general/detectioninterval` has this default value.
const DETECTION_INTERVAL: Duration = Duration::from_secs(3);

impl App {
    // [impl->REQ-PLAYER-DETECT]
    /// Examines the windows in a thread. The thread sends the media when it changes.
    pub fn start_detection(&mut self, ctx: &egui::Context) {
        let (sender, receiver) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let players = playing::players();
            let mut last: Option<Vec<Media>> = None;
            loop {
                let found = playing::media(&players, &playing::windows());
                if last.as_ref() != Some(&found) {
                    // The receiver is gone if the user closed the application.
                    if sender.send(found.clone()).is_err() {
                        return;
                    }
                    ctx.request_repaint();
                    last = Some(found);
                }
                std::thread::sleep(DETECTION_INTERVAL);
            }
        });
        self.media = Some(receiver);
    }

    // [impl->REQ-NOW-PLAYING-TRACK]
    /// Follows the media, and sets the episode as watched when the update delay is over.
    pub fn track(&mut self, ctx: &egui::Context, now: i64) {
        if let Some(found) = self.media.as_ref().and_then(|r| r.try_iter().last()) {
            self.media_changed(&found, now);
        }
        let delay = self.data.behavior.update_delay;
        let Some(playing) = &mut self.playing else {
            return;
        };
        if let Some(number) = playing.due(&self.data, delay, now) {
            playing.done = true;
            let id = playing.found.anime_id;
            self.act(id, Action::Watched(number));
        } else if !playing.done && playing.episode(&self.data).is_some() {
            let seconds = playing.remaining(delay, now).max(1) as u64;
            ctx.request_repaint_after(Duration::from_secs(seconds));
        }
    }

    pub fn media_changed(&mut self, found: &[Media], now: i64) {
        let recognizer = self
            .recognizer
            .get_or_insert_with(|| Recognizer::new(&self.data));
        let before = self.playing.as_ref().map(|p| p.media.clone());
        self.playing = playing::follow(self.playing.take(), found, recognizer, now);
        let Some(playing) = &self.playing else {
            return;
        };
        if before.as_ref() == Some(&playing.media) {
            return;
        }
        let id = playing.found.anime_id;
        self.message = match self.data.anime.get(&id) {
            Some(anime) => format!("Watching: {}{}", self.data.title(anime), episode(playing)),
            None => format!("Watching: {} (not recognized)", playing.media.title),
        };
        if id != 0 && self.data.behavior.go_to_now_playing {
            self.page = Page::NowPlaying;
        }
    }

    // [impl->REQ-TRAY]
    /// Answers the tray icon, hides the window instead of a close, and updates the tooltip.
    pub fn tray_logic(&mut self, ctx: &egui::Context) {
        let Some(tray) = &mut self.tray else {
            return;
        };
        for command in tray.commands() {
            match command {
                Command::Show => {
                    ctx.send_viewport_cmd(ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(ViewportCommand::Focus);
                }
                Command::Exit => {
                    self.quitting = true;
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            }
        }
        let close = ctx.input(|i| i.viewport().close_requested());
        if close && self.data.behavior.close_to_tray && !self.quitting {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(ViewportCommand::Visible(false));
        }
        let mut tooltip = String::from("Taiga");
        if let Some(playing) = &self.playing
            && let Some(anime) = self.data.anime.get(&playing.found.anime_id)
        {
            let title = self.data.title(anime);
            tooltip += &format!("\nWatching: {title}{}", episode(playing));
        }
        tray.set_tooltip(tooltip);
    }
}

/// " #n", or nothing for media without an episode number.
pub(crate) fn episode(playing: &playing::Playing) -> String {
    match playing.found.episodes {
        Some((first, last)) if first != last => format!(" #{first}-{last}"),
        Some((_, last)) => format!(" #{last}"),
        None => String::new(),
    }
}

// [impl->REQ-NOW-PLAYING-VIEW]
/// The media that plays, or the next episodes to watch.
pub fn page(app: &mut App, ui: &mut Ui) {
    // [impl->REQ-SPLASH-UI]
    ui.checkbox(
        &mut app.reduce_motion,
        "Reduce motion in the follow-up splash",
    );
    let Some(playing) = app.playing.clone() else {
        return continue_watching(app, ui);
    };
    let id = playing.found.anime_id;
    let Some(anime) = app.data.anime.get(&id).cloned() else {
        ui.heading(&playing.found.title);
        ui.label(format!("{}: {}", playing.media.player, playing.media.title));
        ui.add_space(8.0);
        ui.label("Taiga cannot identify this title.");
        if let Some(search) = &mut app.search
            && ui.button("Search AniList").clicked()
        {
            search.search_for(&playing.found.title, ui.ctx());
            app.page = Page::Search;
        }
        return;
    };
    ui.horizontal_top(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(160.0, 225.0), egui::Sense::hover());
        views::paint_poster(app, ui, &anime, rect);
        ui.vertical(|ui| {
            ui.heading(app.data.title(&anime));
            ui.label(format!("Now playing: Episode{}", episode(&playing)));
            ui.label(format!("Player: {}", playing.media.player));
            ui.add_space(8.0);
            let delay = app.data.behavior.update_delay;
            let now = chrono::Utc::now().timestamp();
            let update = playing.episode(&app.data).filter(|_| !playing.done);
            if let Some(number) = update {
                let seconds = playing.remaining(delay, now);
                ui.label(format!(
                    "List update in {}:{:02} (episode {number})",
                    seconds / 60,
                    seconds % 60
                ));
                if ui.button("Cancel update").clicked()
                    && let Some(playing) = &mut app.playing
                {
                    playing.done = true;
                }
            }
            ui.add_space(8.0);
            let mut action = None;
            ui.horizontal(|ui| {
                let entry = app.data.entries.get(&id);
                let in_list = entry.is_some_and(|e| e.status != ListStatus::NotInList);
                if app.sync.is_some() {
                    if in_list {
                        if ui.button("Edit").clicked() {
                            action = Some(Action::Edit);
                        }
                    } else {
                        ui.menu_button("Add to list", |ui| {
                            action = dialogs::statuses(ui).map(Action::Add);
                        });
                    }
                }
                let next = playing.found.episodes.map_or(1, |(_, last)| last + 1);
                let more = anime.episode_count <= 0 || next <= anime.episode_count;
                if more && ui.button(format!("Play next episode (#{next})")).clicked() {
                    action = Some(Action::Play(next));
                }
            });
            if let Some(action) = action {
                app.selected_anime = Some(id);
                app.act(id, action);
            }
        });
    });
}

/// The next episodes of the anime that the user watches, as large posters. A click plays the
/// episode. v1 shows the same episodes as a list of links.
fn continue_watching(app: &mut App, ui: &mut Ui) {
    ui.heading("Continue watching");
    let watching = |file: &&Item| {
        let entry = file
            .video
            .as_ref()
            .and_then(|v| app.data.entries.get(&v.anime_id));
        entry.is_some_and(|e| e.status == ListStatus::Watching)
    };
    let files: Vec<Item> = taiga_core::folders::playable(&app.data, &app.roots)
        .into_iter()
        .filter(watching)
        .take(20)
        .cloned()
        .collect();
    if files.is_empty() {
        ui.label("No next episode is in the library folders.");
        if ui.button("Scan available episodes").clicked() {
            app.scan_wanted = true;
        }
        return;
    }
    // 50% larger than the poster of a card.
    let size = vec2(views::POSTER_WIDTH, views::CARD_HEIGHT) * 1.5;
    let (mut clicked, mut action) = (None, None);
    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(24.0, 24.0);
            for file in &files {
                let Some(id) = file.video.as_ref().map(|v| v.anime_id) else {
                    continue;
                };
                let (Some(anime), Some(entry)) =
                    (app.data.anime.get(&id), app.data.entries.get(&id))
                else {
                    continue;
                };
                let (title, number) = (app.data.title(anime), entry.watched_episodes + 1);
                let (rect, tile) = ui.allocate_exact_size(size, Sense::click());
                views::paint_poster(app, ui, anime, rect);
                let episode = (anime.episode_count != 1).then_some(number);
                caption(ui, rect, title, episode, 1.0);
                let text = format!("{title} #{number}");
                tile.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, &text));
                if let Some(new) = dialogs::menu(app, &tile, id) {
                    action = Some((id, new));
                }
                let tile = tile.on_hover_cursor(egui::CursorIcon::PointingHand);
                if tile.on_hover_text(&file.name).clicked() {
                    clicked = Some(file.clone());
                }
            }
        });
    });
    if let Some(file) = clicked {
        app.play(&file);
    }
    if let Some((id, action)) = action {
        app.selected_anime = Some(id);
        app.act(id, action);
    }
}

/// The title and the episode number in a row at the bottom of the poster. The row has a black
/// background that is darker on the right side, and the text has a soft black shadow. The row is at most 40% of the poster. The tops of
/// the letters of the title and of the number are on one line when the title is short. The number
/// is at the bottom of the row. An anime with one episode has no number. On a larger poster, such
/// as in the splash, all sizes grow with the poster.
pub(crate) fn caption(ui: &Ui, poster: Rect, title: &str, number: Option<i32>, opacity: f32) {
    let scale = poster.width() / (views::POSTER_WIDTH * 1.5);
    let padding = 8.0 * scale;
    let mut painter = ui.painter_at(poster);
    painter.multiply_opacity(opacity);
    let number_font = FontId::proportional(36.0 * scale);
    let number =
        number.map(|n| painter.layout_no_wrap(n.to_string(), number_font.clone(), Color32::WHITE));
    let number_width = number.as_ref().map_or(0.0, |n| n.size().x + padding);
    let width = (poster.width() - number_width - 2.0 * padding).max(20.0);
    let font = FontId::proportional(15.0 * scale);
    let line = ui.fonts_mut(|f| f.row_height(&font));
    let probe = painter.layout_no_wrap("A".into(), font.clone(), Color32::WHITE);
    // The title moves down by the difference between the tops of the first letters.
    let title_y = number
        .as_ref()
        .map_or(0.0, |n| (ink_top(n) - ink_top(&probe)).max(0.0));
    let room = poster.height() * 0.4 - 2.0 * padding - title_y;
    let mut job = egui::text::LayoutJob::simple(title.to_owned(), font, Color32::WHITE, width);
    job.wrap.max_rows = ((room / line).floor() as usize).max(1);
    let title = painter.layout_job(job);
    let number_height = number.as_ref().map_or(0.0, |n| n.size().y);
    let height = number_height.max(title_y + title.size().y) + 2.0 * padding;
    let row = Rect::from_min_max(pos2(poster.left(), poster.bottom() - height), poster.max);

    let mut background = egui::Mesh::default();
    let (left, right) = (
        Color32::from_black_alpha(77),
        Color32::from_black_alpha(166),
    );
    background.colored_vertex(row.left_top(), left);
    background.colored_vertex(row.right_top(), right);
    background.colored_vertex(row.right_bottom(), right);
    background.colored_vertex(row.left_bottom(), left);
    background.add_triangle(0, 1, 2);
    background.add_triangle(0, 2, 3);
    painter.add(background);

    let top = row.top() + padding;
    shadowed(&painter, pos2(row.left() + padding, top + title_y), title);
    if let Some(number) = number {
        let corner = row.right_bottom() - vec2(padding, padding) - number.size();
        shadowed(&painter, corner, number);
    }
}

/// Paints the text on a semitransparent black shadow that is offset down and to the right.
fn shadowed(painter: &egui::Painter, pos: egui::Pos2, galley: std::sync::Arc<egui::Galley>) {
    for (offset, alpha) in [(2.0, 70), (1.0, 110)] {
        let shadow = Color32::from_black_alpha(alpha);
        painter.galley_with_override_text_color(pos + vec2(offset, offset), galley.clone(), shadow);
    }
    painter.galley(pos, galley, Color32::WHITE);
}

/// The distance from the top of the text to the top of its first visible letter.
fn ink_top(galley: &egui::Galley) -> f32 {
    let Some(row) = galley.rows.first() else {
        return 0.0;
    };
    row.glyphs
        .iter()
        .find(|g| g.uv_rect.size.y > 0.0)
        .map_or(0.0, |g| row.pos.y + g.pos.y + g.uv_rect.offset.y)
}

#[cfg(test)]
mod tests {
    use egui_kittest::kittest::Queryable;

    use super::*;
    use crate::views::tests::editable;

    // [unit->REQ-NOW-PLAYING-VIEW] [unit->REQ-NOW-PLAYING-TRACK] [unit->REQ-MENU-INFO]
    #[test]
    fn shows_the_media_and_updates_the_list() {
        let (dir, opened, mut harness) = editable(Page::List);
        let now = chrono::Utc::now().timestamp();
        let alpha = Media {
            player: "mpv".into(),
            title: "[Group] Alpha - 03 [1080p].mkv".into(),
            window: 0,
        };
        harness
            .state_mut()
            .media_changed(std::slice::from_ref(&alpha), now);
        harness.run();
        assert_eq!(harness.state().page, Page::NowPlaying);
        harness.get_by_label("Now playing: Episode #3");
        harness.get_by_label("List update in 2:00 (episode 3)");
        harness.get_by_label("Play next episode (#4)");

        // The list shows the play marker.
        harness.get_by_label("Watching (2)").click();
        harness.run();
        harness.get_by_label("Now playing");

        // The update is due after the delay.
        let ctx = harness.ctx.clone();
        harness.state_mut().track(&ctx, now + 119);
        assert_eq!(harness.state().data.entries[&1].watched_episodes, 2);
        harness.state_mut().track(&ctx, now + 120);
        assert_eq!(harness.state().data.entries[&1].watched_episodes, 3);
        assert!(harness.state().playing.as_ref().unwrap().done);

        // Media that is not recognized.
        let unknown = Media {
            player: "mpv".into(),
            title: "Unknown Show - 05.mkv".into(),
            window: 0,
        };
        harness.state_mut().page = Page::List;
        harness.state_mut().media_changed(&[unknown], now);
        harness.run();
        assert_eq!(harness.state().page, Page::List);
        harness.get_by_label("Now Playing").click();
        harness.run();
        harness.get_by_label("Taiga cannot identify this title.");

        // Without media, the page shows the next episodes in the library.
        harness.state_mut().media_changed(&[], now);
        harness.run();
        harness.get_by_label("Continue watching");
        harness.get_by_label("Beta #1").click();
        harness.run();
        assert_eq!(*opened.borrow(), [dir.path().join("Beta - 01.mkv")]);
        // The poster has the menu of the anime list.
        harness.get_by_label("Beta #1").click_secondary();
        harness.run();
        harness.get_by_label("Information").click();
        harness.run();
        assert!(matches!(
            harness.state().dialog,
            Some(crate::dialogs::Dialog::Info(2))
        ));
        harness.state_mut().dialog = None;

        // Only the anime that the user watches.
        let data = std::sync::Arc::make_mut(&mut harness.state_mut().data);
        data.entries.get_mut(&2).unwrap().status = ListStatus::Planning;
        harness.run();
        assert!(harness.query_by_label("Beta #1").is_none());
        harness.get_by_label("No next episode is in the library folders.");
    }
}

//! The menu of an anime, the edit dialog, the removal dialog, and the dialog of waiting changes.

use egui::{Color32, ComboBox, DragValue, Grid, Id, Key, Modal, Response, TextEdit, Ui};
use taiga_core::changes::{self, Change};
use taiga_core::{FuzzyDate, ListEntry, ListStatus, Rating, folders, format};

use crate::app::App;

pub enum Dialog {
    Edit(Box<Draft>),
    Remove(i32),
    Changes,
    Info(i32),
    /// The token that the user pastes.
    Login(String),
    /// The format (Markdown or XML) and the folder.
    Export {
        markdown: bool,
        folder: String,
    },
}

/// The values in the edit dialog.
pub struct Draft {
    /// The entry when the dialog opened. A synchronization can change the list after that.
    original: ListEntry,
    entry: ListEntry,
    started: String,
    completed: String,
}

impl Draft {
    fn new(entry: &ListEntry) -> Box<Self> {
        Box::new(Self {
            original: entry.clone(),
            entry: entry.clone(),
            started: entry.date_started.to_input(),
            completed: entry.date_completed.to_input(),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Add(ListStatus),
    Watched(i32),
    /// One watched episode less.
    Decrement,
    Edit,
    Remove,
    Info,
    Nyaa,
    OpenFolder,
    Scan,
    /// Plays the file of the episode.
    Play(i32),
}

/// The menu items for the status of a new entry.
pub fn statuses(ui: &mut Ui) -> Option<ListStatus> {
    let clicked = |status: &ListStatus| ui.button(format::list_status(*status)).clicked();
    // `filter` draws all items. `find` would stop at the first click.
    ListStatus::IN_LIST.into_iter().filter(clicked).last()
}

// [impl->REQ-MENU-FILES] [impl->REQ-MENU-INFO] [impl->REQ-MENU-NYAA]
/// The context menu of an anime. The items that change the list need a connection to the service.
pub fn menu(app: &App, response: &Response, id: i32) -> Option<Action> {
    let entry = app.data.entries.get(&id);
    let editable = app.sync.is_some();
    let mut action = None;
    response.context_menu(|ui| {
        let mut item = |ui: &mut Ui, text: &str, new: Action| {
            if ui.button(text).clicked() {
                action = Some(new);
            }
        };
        item(ui, "Information", Action::Info);
        item(ui, "Search Nyaa.si", Action::Nyaa);
        let Some(entry) = entry else {
            if editable {
                ui.separator();
                ui.menu_button("Add to list", |ui| {
                    action = statuses(ui).map(Action::Add).or(action);
                });
            }
            return;
        };
        let watched = entry.watched_episodes;
        let next = folders::next_episode(&app.data, id).unwrap_or(1);
        if editable {
            ui.separator();
            // After the last episode, the next episode is 1. That must not reset a completed anime.
            if next > watched {
                item(
                    ui,
                    &format!("Mark episode {next} as watched"),
                    Action::Watched(next),
                );
            }
            item(ui, "Edit…", Action::Edit);
            item(ui, "Remove from list…", Action::Remove);
        }
        ui.separator();
        item(ui, "Open folder", Action::OpenFolder);
        item(ui, "Scan available episodes", Action::Scan);
        ui.separator();
        item(
            ui,
            &format!("Play next episode (#{next})"),
            Action::Play(next),
        );
        if watched > 0 {
            item(
                ui,
                &format!("Play last episode (#{watched})"),
                Action::Play(watched),
            );
        }
    });
    action
}

impl App {
    // [impl->REQ-EDIT-ENTRY] [impl->REQ-EDIT-WATCHED]
    pub fn act(&mut self, id: i32, action: Action) {
        match action {
            Action::Add(status) => {
                let now = chrono::Utc::now().timestamp();
                if self
                    .commit_edit(|d| changes::add(d, id, status, now))
                    .is_some()
                {
                    let name = format::list_status(status);
                    self.message = format!("{}: added as {name}", self.title_of(id));
                    // The library can have files that nobody could recognize before.
                    self.scan_wanted = true;
                }
                return;
            }
            Action::Info => return self.dialog = Some(Dialog::Info(id)),
            Action::Nyaa => {
                let title = self.title_of(id);
                if let Some(page) = &mut self.torrents {
                    page.search(&title);
                    return self.page = crate::app::Page::Torrents;
                }
                let url = format::nyaa_url(&title);
                return self.open_or_explain(std::path::Path::new(&url), "the web browser");
            }
            Action::Scan => return self.scan_wanted = true,
            Action::Play(number) => {
                let file = self.roots.iter().find_map(|r| r.episode(id, number));
                return match file.cloned() {
                    Some(file) => self.play(&file),
                    None => {
                        self.message = format!("Episode {number} is not in the library folders.")
                    }
                };
            }
            Action::OpenFolder => return self.open_folder(id),
            _ => {}
        }
        let (Some(anime), Some(entry)) = (self.data.anime.get(&id), self.data.entries.get(&id))
        else {
            return;
        };
        match action {
            Action::Watched(episode) => {
                let entry = changes::watched(anime, entry, episode, FuzzyDate::today());
                let message = format!("{}: episode {episode} watched", self.data.title(anime));
                if self.save_entry(entry) {
                    self.message = message;
                }
            }
            Action::Decrement => {
                let mut entry = entry.clone();
                entry.watched_episodes = (entry.watched_episodes - 1).max(0);
                let message = format!(
                    "{}: {} episodes watched",
                    self.data.title(anime),
                    entry.watched_episodes
                );
                if self.save_entry(entry) {
                    self.message = message;
                }
            }
            Action::Edit => self.dialog = Some(Dialog::Edit(Draft::new(entry))),
            Action::Remove => self.dialog = Some(Dialog::Remove(id)),
            _ => {}
        }
    }

    // [impl->REQ-MENU-FILES]
    /// Opens the folder of the next episode, or of a different episode of the anime.
    fn open_folder(&mut self, id: i32) {
        let next = folders::next_file(&self.data, &self.roots, id);
        let mut any = None;
        for root in &self.roots {
            root.visit(&mut |item| {
                if any.is_none() && item.video.as_ref().is_some_and(|v| v.anime_id == id) {
                    any = Some(item);
                }
            });
        }
        match next.or(any).and_then(|file| file.path.parent()) {
            Some(folder) => {
                let folder = folder.to_owned();
                self.open_or_explain(&folder, "the folder");
            }
            None => self.message = "No episode of this anime is in the library folders.".into(),
        }
    }

    pub fn save_entry(&mut self, entry: ListEntry) -> bool {
        let now = chrono::Utc::now().timestamp();
        self.commit_edit(|data| changes::edit(data, entry, now))
            .is_some()
    }

    pub(crate) fn title_of(&self, id: i32) -> String {
        match self.data.anime.get(&id) {
            Some(anime) => self.data.title(anime).to_owned(),
            None => format!("Anime {id}"),
        }
    }

    pub fn show_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.dialog.take() else {
            return;
        };
        let response = Modal::new(Id::unique("dialog")).show(ctx, |ui| match &mut dialog {
            Dialog::Edit(draft) => self.edit_dialog(ui, draft),
            Dialog::Remove(id) => self.remove_dialog(ui, *id),
            Dialog::Changes => self.changes_dialog(ui),
            Dialog::Info(id) => self.info_dialog(ui, *id),
            Dialog::Login(token) => self.login_dialog(ui, token),
            Dialog::Export { markdown, folder } => self.export_dialog(ui, *markdown, folder),
        });
        // A click outside must not discard the values that the user typed.
        let closed = match dialog {
            Dialog::Edit(_) | Dialog::Login(_) | Dialog::Export { .. } => {
                ctx.input(|i| i.key_pressed(Key::Escape))
            }
            _ => response.should_close(),
        };
        if !response.inner && !closed {
            self.dialog = Some(dialog);
        }
    }

    /// Returns true when the dialog is complete.
    fn edit_dialog(&mut self, ui: &mut Ui, draft: &mut Draft) -> bool {
        let id = draft.entry.anime_id;
        let count = self.data.anime.get(&id).map_or(0, |a| a.episode_count);
        ui.set_width(420.0);
        ui.heading(self.title_of(id));
        ui.add_space(8.0);
        let dates = [&draft.started, &draft.completed].map(|text| FuzzyDate::from_input(text));
        Grid::new("edit").num_columns(2).show(ui, |ui| {
            let Draft {
                original, entry, ..
            } = draft;

            let label = ui.label("Status").id;
            ui.horizontal(|ui| {
                let status = entry.status;
                ComboBox::from_id_salt("status")
                    .selected_text(format::list_status(status))
                    .show_ui(ui, |ui| {
                        for status in ListStatus::IN_LIST {
                            let name = format::list_status(status);
                            ui.selectable_value(&mut entry.status, status, name);
                        }
                    })
                    .response
                    .labelled_by(label);
                if entry.status != status {
                    // AniList has one value for the status and for the rewatch flag.
                    entry.rewatching = false;
                    if entry.status == ListStatus::Completed && count > 0 {
                        entry.watched_episodes = count;
                    }
                }
                if ui.checkbox(&mut entry.rewatching, "Rewatching").changed() {
                    set_rewatching(entry, original);
                }
            });
            ui.end_row();

            let label = ui.label("Episodes watched").id;
            ui.horizontal(|ui| {
                let last = if count > 0 { count } else { 9999 };
                let last = last.max(original.watched_episodes);
                ui.add(DragValue::new(&mut entry.watched_episodes).range(0..=last))
                    .labelled_by(label);
                ui.label(format!("of {}", format::number(count)));
            });
            ui.end_row();

            let label = ui.label("Times rewatched").id;
            ui.add(DragValue::new(&mut entry.rewatched_times).range(0..=999))
                .labelled_by(label);
            ui.end_row();

            let label = ui.label("Score").id;
            score(ui, &mut entry.score, self.data.rating).labelled_by(label);
            ui.end_row();

            for (name, text, date) in [
                ("Started", &mut draft.started, dates[0]),
                ("Completed", &mut draft.completed, dates[1]),
            ] {
                let label = ui.label(name).id;
                ui.horizontal(|ui| {
                    let edit = TextEdit::singleline(text).hint_text("YYYY-MM-DD");
                    ui.add(edit.desired_width(110.0)).labelled_by(label);
                    if ui.button("Today").clicked() {
                        *text = FuzzyDate::today().to_input();
                    }
                    if date.is_none() {
                        ui.colored_label(ui.visuals().error_fg_color, "Not a date");
                    }
                });
                ui.end_row();
            }

            let label = ui.label("Notes").id;
            ui.add(TextEdit::multiline(&mut draft.entry.notes).desired_rows(3))
                .labelled_by(label);
            ui.end_row();
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let valid = dates.iter().all(Option::is_some);
            if ui.add_enabled(valid, egui::Button::new("Save")).clicked()
                && let [Some(started), Some(completed)] = dates
            {
                draft.entry.date_started = started;
                draft.entry.date_completed = completed;
                let current = self.data.entries.get(&id);
                let entry = changes::rebase(&draft.original, &draft.entry, current);
                // After a failure, the dialog stays open with the values of the user.
                return self.save_entry(entry);
            }
            ui.button("Cancel").clicked()
        })
        .inner
    }

    // [impl->REQ-MENU-INFO] [impl->REQ-INFO-DETAILS]
    fn info_dialog(&mut self, ui: &mut Ui, id: i32) -> bool {
        let data = self.data.clone();
        let Some(anime) = data.anime.get(&id) else {
            return true;
        };
        ui.set_width(640.0);
        ui.heading(data.title(anime));
        ui.add_space(8.0);
        let service = format::service(data.service);
        let mut open_page = false;
        ui.horizontal_top(|ui| {
            let (rect, poster) =
                ui.allocate_exact_size(egui::vec2(160.0, 230.0), egui::Sense::click());
            crate::views::paint_poster(self, ui, anime, rect);
            let hint = format!("Open on {service}");
            poster.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Link, true, &hint));
            let poster = poster.on_hover_cursor(egui::CursorIcon::PointingHand);
            open_page = poster.on_hover_text(&hint).clicked();
            let list = |names: &[String]| names.join(", ");
            let rows = [
                ("Romaji", anime.romaji.clone()),
                ("English", anime.english.clone()),
                ("Japanese", anime.japanese.clone()),
                ("Synonyms", list(&anime.synonyms)),
                ("Type", format::anime_type(anime.kind).to_owned()),
                ("Episodes", format::number(anime.episode_count)),
                ("Duration", format::duration(anime)),
                ("Status", format::airing_status(anime.status).to_owned()),
                ("Season", format::season(anime.date_started)),
                (
                    "Dates",
                    format::date_range(anime.date_started, anime.date_finished),
                ),
                ("Score", format::score(anime.score)),
                ("Genres", list(&anime.genres)),
                ("Tags", list(&anime.tags)),
                ("Studios", list(&anime.studios)),
                ("Producers", list(&anime.producers)),
                (
                    "Next episode",
                    format::next_episode(anime, chrono::Utc::now().timestamp()).unwrap_or_default(),
                ),
            ];
            Grid::new("info").num_columns(2).show(ui, |ui| {
                for (name, value) in rows.iter().filter(|(_, v)| !v.is_empty()) {
                    ui.strong(*name);
                    ui.add(egui::Label::new(value).wrap());
                    ui.end_row();
                }
            });
        });
        if open_page {
            let url = format::anime_url(data.service, id);
            self.open_or_explain(std::path::Path::new(&url), "the web browser");
        }
        ui.add_space(8.0);
        egui::ScrollArea::vertical()
            .max_height(220.0)
            .show(ui, |ui| ui.label(format::plain_text(&anime.synopsis)));
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            // Upstream shows the entry editor in a tab of this window.
            let editable = self.sync.is_some() && data.entries.contains_key(&id);
            if editable && ui.button("Edit…").clicked() {
                self.act(id, Action::Edit);
                return true;
            }
            ui.button("Close").clicked()
        })
        .inner
    }

    // [impl->REQ-ANILIST-LOGIN]
    /// The login of upstream v1: AniList shows a token, and the user pastes it here.
    fn login_dialog(&mut self, ui: &mut Ui, token: &mut String) -> bool {
        ui.set_width(460.0);
        ui.heading("Log in to AniList");
        ui.add_space(8.0);
        ui.label("1. Open AniList in the web browser, and permit the access for Taiga.");
        if ui.button("Open AniList").clicked() {
            let url = std::path::Path::new(taiga_core::anilist::LOGIN_URL);
            self.open_or_explain(url, "the web browser");
        }
        ui.add_space(8.0);
        ui.label("2. Copy the token from the AniList page, and paste it here.");
        let field = egui::TextEdit::singleline(token)
            .password(true)
            .hint_text("Token")
            .desired_width(f32::INFINITY);
        ui.add(field);
        let valid = taiga_core::anilist::token_expiry(token.trim()).is_some();
        if !token.trim().is_empty() && !valid {
            ui.colored_label(ui.visuals().warn_fg_color, "This is not an AniList token.");
        }
        ui.add_space(8.0);
        let mut done = false;
        ui.horizontal(|ui| {
            if ui.add_enabled(valid, egui::Button::new("Log in")).clicked() {
                done = true;
                let saved = self.sync.as_mut().map(|s| s.save_token(token.trim()));
                match saved {
                    Some(Ok(())) => self.start_sync(ui.ctx()),
                    Some(Err(error)) => self.message = error,
                    None => {}
                }
            }
            done |= ui.button("Cancel").clicked();
        });
        done
    }

    // [impl->REQ-LIST-EXPORT]
    /// Upstream asks for a folder and writes `animelist_<time>.<extension>` in it.
    fn export_dialog(&mut self, ui: &mut Ui, markdown: bool, folder: &mut String) -> bool {
        let extension = if markdown { "md" } else { "xml" };
        ui.set_width(460.0);
        ui.heading(format!(
            "Export the list as {}",
            if markdown { "Markdown" } else { "XML" }
        ));
        ui.add_space(8.0);
        let label = ui.label("Folder").id;
        ui.horizontal(|ui| {
            #[cfg(windows)]
            if ui.button("Browse…").clicked()
                && let Some(path) = rfd::FileDialog::new()
                    .set_directory(folder.trim())
                    .pick_folder()
            {
                *folder = path.display().to_string();
            }
            let field = TextEdit::singleline(folder).desired_width(f32::INFINITY);
            ui.add(field).labelled_by(label);
        });
        let valid = std::path::Path::new(folder.trim()).is_dir();
        if !valid {
            ui.colored_label(ui.visuals().warn_fg_color, "This folder does not exist.");
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.add_enabled(valid, egui::Button::new("Export")).clicked() {
                let now = chrono::Utc::now();
                let name = format!("animelist_{}.{extension}", now.timestamp());
                let path = std::path::Path::new(folder.trim()).join(name);
                let text = if markdown {
                    taiga_core::export::markdown(&self.data)
                } else {
                    let time = now.to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
                    taiga_core::export::xml(&self.data, &time)
                };
                self.message = match std::fs::write(&path, text) {
                    Ok(()) => format!("Exported list to {}.", path.display()),
                    Err(error) => format!("Could not export list to {}: {error}", path.display()),
                };
                return true;
            }
            ui.button("Cancel").clicked()
        })
        .inner
    }

    fn remove_dialog(&mut self, ui: &mut Ui, id: i32) -> bool {
        let service = format::service(self.data.service);
        ui.set_width(380.0);
        ui.heading("Remove from list?");
        ui.label(format!(
            "{}\n\nThe next synchronization removes the score, the progress, the dates, and the \
             notes from {service}. You can discard the change before that.",
            self.title_of(id)
        ));
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let remove = ui.button("Remove").clicked();
            if remove {
                self.commit_edit(|data| changes::remove(data, id));
            }
            ui.button("Cancel").clicked() || remove
        })
        .inner
    }

    // [impl->REQ-VIEW-CHANGES]
    fn changes_dialog(&mut self, ui: &mut Ui) -> bool {
        let service = format::service(self.data.service);
        let running = self.sync.as_ref().is_some_and(|s| s.is_running());
        let data = self.data.clone();
        ui.set_width(520.0);
        ui.heading(format!("Changes that {service} does not have yet"));
        ui.add_space(8.0);
        if data.changes.is_empty() {
            ui.label("There are no changes.");
        }
        egui::ScrollArea::vertical()
            .max_height(360.0)
            .show(ui, |ui| {
                for (id, change) in &data.changes {
                    ui.horizontal(|ui| {
                        // A change that is on its way to the service is not discardable.
                        let button = ui.add_enabled(!running, egui::Button::new("Discard"));
                        if button.clicked() {
                            self.commit_edit(|data| changes::discard(data, *id));
                        }
                        ui.vertical(|ui| {
                            ui.strong(self.title_of(*id));
                            ui.label(describe(change, data.entries.get(id)));
                            if !change.error.is_empty() {
                                let color: Color32 = ui.visuals().error_fg_color;
                                ui.colored_label(color, &change.error);
                            }
                        });
                    });
                }
            });
        ui.add_space(8.0);
        ui.weak(format!(
            "After you discard an edit, the next synchronization restores the values from {service}."
        ));
        ui.button("Close").clicked()
    }
}

pub(crate) fn describe(change: &Change, entry: Option<&ListEntry>) -> String {
    if let Some(entry) = entry.filter(|_| change.added) {
        return format!("Add to list as {}", format::list_status(entry.status));
    }
    if change.removed.is_some() {
        return "Remove from list".into();
    }
    let names: Vec<_> = change.fields.iter().map(|f| f.name()).collect();
    format!("Set {}", names.join(", "))
}

/// Source: upstream `MediaDialog`. A new rewatch of a completed anime starts at episode 0.
fn set_rewatching(entry: &mut ListEntry, original: &ListEntry) {
    if entry.rewatching {
        entry.status = ListStatus::Watching;
        let completed = original.status == ListStatus::Completed;
        if completed && entry.watched_episodes == original.watched_episodes {
            entry.watched_episodes = 0;
        }
    } else {
        entry.status = original.status;
        if entry.watched_episodes == 0 {
            entry.watched_episodes = original.watched_episodes;
        }
    }
}

pub fn score(ui: &mut Ui, score: &mut i32, rating: Rating) -> Response {
    match rating {
        Rating::AniList100 => ui.add(DragValue::new(score).range(0..=100)),
        Rating::AniList10Decimal => {
            let mut value = f64::from(*score) / 10.0;
            let widget = DragValue::new(&mut value)
                .range(0.0..=10.0)
                .speed(0.1)
                .fixed_decimals(1);
            let response = ui.add(widget);
            if response.changed() {
                *score = (value * 10.0).round() as i32;
            }
            response
        }
        _ => {
            ComboBox::from_id_salt("score")
                .selected_text(format::rating(*score, rating))
                .show_ui(ui, |ui| {
                    for value in format::rating_values(rating) {
                        ui.selectable_value(score, *value, format::rating(*value, rating));
                    }
                })
                .response
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // [unit->REQ-EDIT-ENTRY]
    #[test]
    fn a_new_rewatch_starts_at_the_first_episode() {
        let original = ListEntry {
            status: ListStatus::Completed,
            watched_episodes: 12,
            ..Default::default()
        };
        let mut entry = original.clone();
        entry.rewatching = true;
        set_rewatching(&mut entry, &original);
        assert_eq!(entry.status, ListStatus::Watching);
        assert_eq!(entry.watched_episodes, 0);
        entry.rewatching = false;
        set_rewatching(&mut entry, &original);
        assert_eq!(entry, original);
    }
}

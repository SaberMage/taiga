//! The state of the application, the sidebar, and the toolbar.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};

use serde::{Deserialize, Serialize};
use taiga_core::folders::{self, Item};
use taiga_core::list::{self, Column, Filter, Sort};
use taiga_core::playing::{Media, Playing};
use taiga_core::recognition::Recognizer;
use taiga_core::{Data, FuzzyDate, ListStatus, format};

use crate::dialogs::{Action, Dialog};
use crate::search::SearchPage;
use crate::sync::Sync;
use crate::torrents::TorrentsPage;
use crate::tray::Tray;
use crate::{now_playing, views};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Page {
    #[default]
    List,
    NowPlaying,
    Cards,
    Library,
    Search,
    Torrents,
    History,
    Stats,
}

/// A status view (see CONTEXT.md): a list status, or `None` for all the statuses.
type View = Option<ListStatus>;

/// The choices that stay between sessions.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    /// The page of a view without a page in `pages`.
    list_page: Page,
    /// The sort of a view without a sort in `sorts`.
    sort: Sort,
    automatic_sync: bool,
    /// The list or the cards of each view.
    pages: HashMap<View, Page>,
    sorts: HashMap<(View, Page), Sort>,
    /// The splash shows its parts without the motion.
    reduce_motion: bool,
}

type Open = Box<dyn Fn(&Path) -> std::io::Result<()>>;

pub struct App {
    pub data: Arc<Data>,
    error: Option<String>,
    open: Open,
    /// Without it, the user cannot edit the list.
    pub sync: Option<Sync>,
    pub dialog: Option<Dialog>,
    pub search: Option<SearchPage>,
    /// Without it, there is no Torrents page.
    pub torrents: Option<TorrentsPage>,
    pub page: Page,
    list_page: Page,
    default_sort: Sort,
    pages: HashMap<View, Page>,
    sorts: HashMap<(View, Page), Sort>,
    pub filter: Filter,
    pub sort: Sort,
    /// The result of the filter and the sort. It changes only when one of them changes.
    pub rows: Vec<i32>,
    applied: Option<(Filter, Sort)>,
    pub today: FuzzyDate,
    pub posters: HashSet<i32>,
    /// The folder of the posters from the web. `None` without a state folder.
    pub poster_cache: Option<PathBuf>,
    pub selected_anime: Option<i32>,
    pub roots: Vec<Item>,
    /// The episodes in the library folders, for each anime.
    pub available: HashMap<i32, BTreeSet<i32>>,
    pub root: usize,
    /// The next frame starts a scan.
    pub scan_wanted: bool,
    scan: Option<Receiver<Vec<Result<Item, String>>>>,
    pub expanded: HashSet<PathBuf>,
    pub selected_path: Option<PathBuf>,
    pub message: String,
    /// The media that plays now.
    pub playing: Option<Playing>,
    pub media: Option<Receiver<Vec<Media>>>,
    pub recognizer: Option<Recognizer>,
    pub splash: crate::splash::Splash,
    pub reduce_motion: bool,
    pub tray: Option<Tray>,
    /// The user selected "Exit". The close button then does not hide the window.
    pub quitting: bool,
}

impl App {
    pub fn new(data: Result<Data, String>, open: Open) -> Self {
        let (data, error) = match data {
            Ok(data) => (data, None),
            Err(error) => {
                let (service, rating) =
                    (taiga_core::Service::AniList, taiga_core::Rating::AniList10);
                (Data::empty(service, rating), Some(error))
            }
        };
        let posters = std::fs::read_dir(&data.poster_dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|file| file.path().file_stem()?.to_str()?.parse().ok())
            .collect();
        let watching = data.count(Some(ListStatus::Watching)) > 0;
        Self {
            filter: Filter {
                status: watching.then_some(ListStatus::Watching),
                ..Default::default()
            },
            data: Arc::new(data),
            error,
            open,
            sync: None,
            dialog: None,
            search: None,
            torrents: None,
            page: Page::List,
            list_page: Page::List,
            default_sort: Sort::default(),
            pages: HashMap::new(),
            sorts: HashMap::new(),
            sort: Sort::default(),
            rows: Vec::new(),
            applied: None,
            today: FuzzyDate::today_in_japan(),
            posters,
            poster_cache: None,
            selected_anime: None,
            roots: Vec::new(),
            available: HashMap::new(),
            root: 0,
            scan_wanted: false,
            scan: None,
            expanded: HashSet::new(),
            selected_path: None,
            message: String::new(),
            playing: None,
            media: None,
            recognizer: None,
            splash: Default::default(),
            reduce_motion: false,
            tray: None,
            quitting: false,
        }
    }

    pub fn set_prefs(&mut self, prefs: Prefs) {
        self.default_sort = prefs.sort;
        self.list_page = prefs.list_page;
        self.pages = prefs.pages;
        self.sorts = prefs.sorts;
        self.reduce_motion = prefs.reduce_motion;
        if let Some(sync) = &mut self.sync {
            sync.set_automatic(prefs.automatic_sync);
        }
        self.page = Page::Library; // nothing to remember yet
        self.show_view(self.filter.status, None);
    }

    pub fn prefs(&self) -> Prefs {
        let mut prefs = Prefs {
            list_page: self.list_page,
            sort: self.default_sort,
            automatic_sync: self.sync.as_ref().is_some_and(Sync::automatic),
            pages: self.pages.clone(),
            sorts: self.sorts.clone(),
            reduce_motion: self.reduce_motion,
        };
        if matches!(self.page, Page::List | Page::Cards) {
            let view = self.filter.status;
            prefs.pages.insert(view, self.page);
            prefs.sorts.insert((view, self.page), self.sort);
        }
        prefs
    }

    // [impl->REQ-VIEW-MEMORY]
    /// Shows a view with its page and its sort. `None` is the page that the view had last.
    pub fn show_view(&mut self, view: View, page: Option<Page>) {
        let Prefs { pages, sorts, .. } = self.prefs();
        (self.pages, self.sorts) = (pages, sorts);
        let page = page
            .or(self.pages.get(&view).copied())
            .unwrap_or(self.list_page);
        self.filter.status = view;
        self.page = page;
        self.list_page = page;
        self.sort = self
            .sorts
            .get(&(view, page))
            .copied()
            .unwrap_or(self.default_sort);
    }

    /// The views must use the new data.
    pub fn refresh(&mut self) {
        self.applied = None;
    }

    pub fn start_scan(&mut self, ctx: &egui::Context) {
        let (sender, receiver) = channel();
        let (data, ctx) = (self.data.clone(), ctx.clone());
        std::thread::spawn(move || {
            let recognizer = Recognizer::new(&data);
            let scan = |folder| folders::scan(folder, &recognizer);
            // The receiver is gone if the user closed the application.
            let _ = sender.send(data.library_folders.iter().map(|f| scan(f)).collect());
            ctx.request_repaint();
        });
        self.scan = Some(receiver);
    }

    fn receive_scan(&mut self) {
        let Some(result) = self.scan.as_ref().and_then(|r| r.try_recv().ok()) else {
            return;
        };
        self.scan = None;
        self.roots.clear();
        for root in result {
            match root {
                Ok(root) => self.roots.push(root),
                Err(error) => self.message = error,
            }
        }
        self.root = self.root.min(self.roots.len().saturating_sub(1));
        self.available = folders::available(&self.roots);
    }

    // [impl->REQ-PLAY]
    pub fn play(&mut self, item: &Item) {
        let Some(path) = folders::path_to_open(item) else {
            return;
        };
        self.message = match (self.open)(path) {
            Ok(()) => format!("Playing {}", item.name),
            Err(error) => format!("Cannot open {}: {error}", item.name),
        };
    }

    /// Plays the next episode of the selected anime, or of the anime that the user watched last.
    pub fn play_next(&mut self) {
        let file = match self.selected_anime {
            Some(id) => folders::next_file(&self.data, &self.roots, id),
            None => folders::playable(&self.data, &self.roots).first().copied(),
        };
        self.play_or_explain(file.cloned());
    }

    fn play_random(&mut self) {
        let files = folders::playable(&self.data, &self.roots);
        // The clock is sufficiently random for this choice.
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.subsec_nanos() as usize / 100);
        let file = files.get(nanos % files.len().max(1)).copied().cloned();
        self.play_or_explain(file);
    }

    /// `what` names the target in the message of a failure.
    pub fn open_or_explain(&mut self, path: &Path, what: &str) {
        if let Err(error) = (self.open)(path) {
            self.message = format!("Cannot open {what}: {error}");
        }
    }

    fn play_or_explain(&mut self, file: Option<Item>) {
        match file {
            Some(file) => self.play(&file),
            None => self.message = "The next episode is not in the library folders.".into(),
        }
    }

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(8.0);
        let now_playing = self.page == Page::NowPlaying;
        if ui.selectable_label(now_playing, "Now Playing").clicked() {
            self.page = Page::NowPlaying;
        }
        let history = self.page == Page::History;
        if ui.selectable_label(history, "History").clicked() {
            self.page = Page::History;
        }
        let stats = self.page == Page::Stats;
        if ui.selectable_label(stats, "Statistics").clicked() {
            self.page = Page::Stats;
        }
        ui.add_space(8.0);
        ui.strong("Anime list");
        let statuses = ListStatus::IN_LIST.map(Some);
        for status in std::iter::once(None).chain(statuses) {
            let name = status.map_or("All", format::list_status);
            let text = format!("{name} ({})", self.data.count(status));
            let list = matches!(self.page, Page::List | Page::Cards);
            let current = list && self.filter.status == status;
            if ui.selectable_label(current, text).clicked() {
                self.show_view(status, None);
            }
        }
        if self.search.is_some() {
            ui.add_space(8.0);
            ui.strong("AniList");
            let search = self.page == Page::Search;
            if ui.selectable_label(search, "Search").clicked() {
                self.page = Page::Search;
            }
        }
        ui.add_space(8.0);
        ui.strong("Files");
        let library = self.page == Page::Library;
        if ui.selectable_label(library, "Library").clicked() {
            self.page = Page::Library;
        }
        if self.torrents.is_some() {
            let torrents = self.page == Page::Torrents;
            if ui.selectable_label(torrents, "Torrents").clicked() {
                self.page = Page::Torrents;
            }
        }
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        // The items of a narrow window continue on the next line.
        ui.horizontal_wrapped(|ui| {
            if self.page == Page::Library {
                let name = |app: &Self, i: usize| app.roots.get(i).map(|r| r.name.clone());
                egui::ComboBox::from_label("Location")
                    .selected_text(name(self, self.root).unwrap_or("No library folder".into()))
                    .show_ui(ui, |ui| {
                        for i in 0..self.roots.len() {
                            let text = name(self, i).unwrap_or_default();
                            ui.selectable_value(&mut self.root, i, text);
                        }
                    });
                if self.scan.is_some() {
                    ui.spinner();
                } else if ui.button("Scan again").clicked() {
                    self.start_scan(ui.ctx());
                }
            } else if self.page == Page::Search {
                self.search_toolbar(ui);
            } else if self.page == Page::Torrents {
                self.torrents_toolbar(ui);
            } else {
                for (page, name) in [(Page::List, "List"), (Page::Cards, "Cards")] {
                    if ui.selectable_label(self.page == page, name).clicked() {
                        self.show_view(self.filter.status, Some(page));
                    }
                }
                let arrow = if self.sort.primary.descending {
                    "▼"
                } else {
                    "▲"
                };
                let text = format!("Sort: {} {arrow}", self.sort.primary.column.name());
                ui.menu_button(text, |ui| {
                    for column in Column::ALL {
                        let current = self.sort.primary.column == column;
                        if ui.selectable_label(current, column.name()).clicked() {
                            self.sort.select(column);
                        }
                    }
                });
                let search = egui::TextEdit::singleline(&mut self.filter.text)
                    .hint_text("Search titles")
                    .desired_width(220.0);
                ui.add(search);
                ui.menu_button("Export", |ui| {
                    for (markdown, name) in [(true, "Markdown…"), (false, "XML…")] {
                        if ui.button(name).clicked() {
                            let folder = std::env::var_os("USERPROFILE")
                                .or_else(|| std::env::var_os("HOME"))
                                .map(|home| std::path::Path::new(&home).join("Documents"))
                                .filter(|path| path.is_dir())
                                .map(|path| path.display().to_string())
                                .unwrap_or_default();
                            self.dialog = Some(Dialog::Export { markdown, folder });
                        }
                    }
                });
            }
            ui.separator();
            if ui.button("Play next episode").clicked() {
                self.play_next();
            }
            if ui.button("Play random anime").clicked() {
                self.play_random();
            }
            self.sync_toolbar(ui);
        });
    }
}

impl App {
    fn sync_toolbar(&mut self, ui: &mut egui::Ui) {
        let Some(sync) = &self.sync else {
            return;
        };
        let running = sync.is_running();
        ui.separator();
        let selected = self
            .selected_anime
            .filter(|id| self.data.entries.contains_key(id));
        let edit = ui.add_enabled(selected.is_some(), egui::Button::new("Edit"));
        if let Some(id) = selected.filter(|_| edit.clicked()) {
            self.act(id, Action::Edit);
        }
        let hint = format!(
            "Last synchronization: {}",
            match self.data.synchronized {
                0 => "never".into(),
                time => format::relative_time(time, chrono::Utc::now().timestamp()),
            }
        );
        let button = ui.add_enabled(!running, egui::Button::new("Synchronize"));
        if button.on_hover_text(hint).clicked() {
            self.start_sync(ui.ctx());
        }
        let ready = self.data.synchronized != 0;
        if let Some(sync) = &mut self.sync {
            let mut automatic = sync.automatic();
            let check = egui::Checkbox::new(&mut automatic, "Automatic");
            let check = ui
                .add_enabled(ready, check)
                .on_hover_text("Synchronize at the start and 10 seconds after an edit")
                .on_disabled_hover_text("Available after the first synchronization");
            if check.changed() {
                sync.set_automatic(automatic);
            }
        }
        let count = self.data.changes.len();
        if count > 0 && ui.button(format!("Changes ({count})")).clicked() {
            self.dialog = Some(Dialog::Changes);
        }
        if running {
            ui.spinner();
        } else if let Some(failure) = self.sync.as_ref().and_then(|s| s.failure.clone()) {
            let text =
                egui::RichText::new("⚠ Synchronization failed").color(ui.visuals().warn_fg_color);
            ui.label(text).on_hover_text(failure);
            if ui.button("Log in to AniList").clicked() {
                self.dialog = Some(Dialog::Login(String::new()));
            }
        }
    }
}

impl eframe::App for App {
    /// It runs also when the window is hidden in the tray.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.receive_scan();
        self.receive_sync(ctx);
        self.synchronize_when_due(ctx);
        self.receive_search();
        self.receive_torrents(ctx);
        if std::mem::take(&mut self.scan_wanted) {
            self.start_scan(ctx);
        }
        let now = chrono::Utc::now().timestamp();
        self.track(ctx, now);
        self.follow_splash(ctx, now);
        self.tray_logic(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::Panel::left("sidebar")
            .exact_size(160.0)
            .resizable(false)
            .show(ui, |ui| self.sidebar(ui));
        egui::Panel::top("toolbar").show(ui, |ui| self.toolbar(ui));
        egui::Panel::bottom("status").show(ui, |ui| {
            let count = match (&self.search, self.page) {
                (Some(search), Page::Search) => format!("{} results", search.count()),
                _ if self.page == Page::Torrents => match &self.torrents {
                    Some(page) => format!("{} torrents", page.count()),
                    None => String::new(),
                },
                _ => format!("{} anime", self.rows.len()),
            };
            let idle = self.message.is_empty() && self.page != Page::Library;
            ui.label(if idle { &count } else { &self.message });
        });

        let wanted = (self.filter.clone(), self.sort);
        if self.applied.as_ref() != Some(&wanted) {
            self.rows = list::select(&self.data, &self.filter, &self.sort, self.today);
            self.applied = Some(wanted);
        }

        egui::CentralPanel::default().show(ui, |ui| {
            if let Some(error) = &self.error {
                ui.heading("Taiga cannot load the anime list");
                ui.label(error);
                return;
            }
            match self.page {
                Page::NowPlaying => now_playing::page(self, ui),
                Page::List => views::list(self, ui),
                Page::Cards => views::cards(self, ui),
                Page::Library => views::library(self, ui),
                Page::Search => self.search_results(ui),
                Page::Torrents => self.torrents_table(ui),
                Page::History => crate::history::page(self, ui),
                Page::Stats => crate::stats::page(self, ui),
            }
        });
        self.show_dialog(ui.ctx());
        crate::splash::declare(ui.ctx(), &self.splash.view);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, eframe::APP_KEY, &self.prefs());
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::kittest::Queryable;

    use super::*;
    use crate::views::tests::harness;

    // [unit->REQ-VIEW-MEMORY]
    #[test]
    fn each_view_remembers_its_page_and_sort() {
        let (_dir, _, mut harness) = harness(Page::List);
        let column = |h: &egui_kittest::Harness<App>| h.state().sort.primary.column;
        harness.get_by_label("Score").click();
        harness.run();
        harness.get_by_label("Cards").click();
        harness.run();
        assert_eq!(harness.state().sort, Sort::default());
        harness.state_mut().sort.select(Column::Type);
        harness.get_by_label("List").click();
        harness.run();
        assert_eq!(column(&harness), Column::Score);

        harness.get_by_label("All (2)").click();
        harness.run();
        assert_eq!(harness.state().page, Page::List);
        assert_eq!(harness.state().sort, Sort::default());
        harness.get_by_label("Cards").click();
        harness.run();
        harness.get_by_label("Watching (2)").click();
        harness.run();
        assert_eq!(harness.state().page, Page::List);
        assert_eq!(column(&harness), Column::Score);

        // The settings stay between sessions.
        let prefs = harness.state().prefs();
        let text = ron::to_string(&prefs).unwrap();
        assert_eq!(ron::from_str::<Prefs>(&text).unwrap(), prefs);
        let mut app = App::new(
            Ok(harness.state().data.as_ref().clone()),
            Box::new(|_| Ok(())),
        );
        app.set_prefs(prefs);
        assert_eq!(
            (app.page, app.sort.primary.column),
            (Page::List, Column::Score)
        );
        app.show_view(Some(ListStatus::Watching), Some(Page::Cards));
        assert_eq!(app.sort.primary.column, Column::Type);
        app.show_view(None, None);
        assert_eq!(app.page, Page::Cards);
    }
}

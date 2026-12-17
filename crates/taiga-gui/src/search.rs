//! The search page: the filters, the request in the background, and the results as cards.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};

use egui::{ComboBox, TextEdit, Ui};
use taiga_core::anilist::{Found, Search, Season};
use taiga_core::changes::{self, Error};
use taiga_core::{Data, FuzzyDate, format};

use crate::app::App;
use crate::views;

pub type Source = Arc<dyn Fn(&Search, u32) -> Result<Found, Error> + Send + Sync>;

type Answer = Result<Found, Error>;

pub struct SearchPage {
    source: Source,
    filter: Search,
    /// The filter and the number of the last page that arrived.
    shown: Option<(Search, u32)>,
    more: bool,
    rows: Vec<i32>,
    request: Option<(Search, u32, Receiver<Answer>)>,
}

impl SearchPage {
    pub fn new(source: Source) -> Self {
        Self {
            source,
            filter: Search::default(),
            shown: None,
            more: false,
            rows: Vec::new(),
            request: None,
        }
    }

    /// Starts a search for a title.
    pub fn search_for(&mut self, text: &str, ctx: &egui::Context) {
        self.filter = Search {
            text: text.into(),
            ..Default::default()
        };
        self.start(self.filter.clone(), 1, ctx);
    }

    pub fn count(&self) -> usize {
        self.rows.len()
    }

    /// Starts a request. The answer of an older request is then not used.
    fn start(&mut self, filter: Search, page: u32, ctx: &egui::Context) {
        let (sender, receiver) = channel();
        let (source, wanted, ctx) = (self.source.clone(), filter.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = sender.send(source(&wanted, page));
            ctx.request_repaint();
        });
        self.request = Some((filter, page, receiver));
    }

    /// Returns true when the user wants a new search.
    fn filters(&mut self, ui: &mut Ui) -> bool {
        let before = (self.filter.season, self.filter.year, self.filter.adult);
        let text = TextEdit::singleline(&mut self.filter.text).hint_text("Search AniList");
        let text = ui.add(text.desired_width(220.0));
        let enter = text.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));

        let season = &mut self.filter.season;
        ComboBox::from_label("Season")
            .width(80.0)
            .selected_text(season.map_or("Any".into(), |s| format!("{s:?}")))
            .show_ui(ui, |ui| {
                ui.selectable_value(season, None, "Any");
                for value in Season::ALL {
                    ui.selectable_value(season, Some(value), format!("{value:?}"));
                }
            });
        let this_year = FuzzyDate::today().year;
        let year = &mut self.filter.year;
        ComboBox::from_label("Year")
            .width(70.0)
            .selected_text(year.map_or("Any".into(), |y| y.to_string()))
            .show_ui(ui, |ui| {
                ui.selectable_value(year, None, "Any");
                for value in (1940..=this_year + 1).rev() {
                    ui.selectable_value(year, Some(value), value.to_string());
                }
            });
        if self.filter.season.is_some() && before.0.is_none() && self.filter.year.is_none() {
            self.filter.year = Some(this_year);
        }
        ui.checkbox(&mut self.filter.adult, "Adult");
        let changed = before != (self.filter.season, self.filter.year, self.filter.adult);
        ui.button("Start search").clicked() || enter || changed
    }
}

impl App {
    // [impl->REQ-SEARCH]
    pub fn search_toolbar(&mut self, ui: &mut Ui) {
        let Some(search) = &mut self.search else {
            return;
        };
        if search.filters(ui) {
            search.start(search.filter.clone(), 1, ui.ctx());
            self.message.clear();
        }
        if search.request.is_some() {
            ui.spinner();
        } else if let Some((filter, page)) = search.shown.clone().filter(|_| search.more)
            && ui.button("More results").clicked()
        {
            search.start(filter, page + 1, ui.ctx());
        }
    }

    pub fn receive_search(&mut self) {
        let Some(search) = &mut self.search else {
            return;
        };
        let received = search.request.as_ref().and_then(|r| r.2.try_recv().ok());
        let Some(answer) = received else {
            return;
        };
        let Some((filter, page, _)) = search.request.take() else {
            return;
        };
        match answer {
            Ok(found) => {
                if page == 1 {
                    search.rows.clear();
                }
                // The results stay in the memory. The state file gets an anime only when the user
                // adds it.
                let data: &mut Data = Arc::make_mut(&mut self.data);
                for anime in found.anime {
                    // The order on the service can change between two pages.
                    if !search.rows.contains(&anime.id) {
                        search.rows.push(anime.id);
                    }
                    changes::update_anime(data, anime);
                }
                search.more = found.more;
                search.shown = Some((filter, page));
            }
            Err(error) => self.message = error.message,
        }
    }

    pub fn search_results(&mut self, ui: &mut Ui) {
        let Some(search) = &mut self.search else {
            return;
        };
        if search.rows.is_empty() {
            let text = match search.shown {
                Some(_) => "No anime found.",
                None => "Type a title and press Enter, or select a season.",
            };
            return views::empty(ui, text);
        }
        let rows = std::mem::take(&mut search.rows);
        let page = search.shown.as_ref().map(|s| &s.0).cloned();
        views::card_rows(self, ui, &rows, page.map(|s| format!("{s:?}")));
        if let Some(search) = &mut self.search {
            search.rows = rows;
        }
    }

    /// The text on a card that tells the user that the anime is already in the list.
    pub fn list_note(&self, id: i32) -> Option<String> {
        let entry = self.data.entries.get(&id)?;
        Some(format!(
            "In your list: {}",
            format::list_status(entry.status)
        ))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use egui_kittest::{Harness, kittest::Queryable};
    use taiga_core::{Anime, ListStatus};

    use super::*;
    use crate::app::Page;
    use crate::views::tests::harness;

    type Log = Arc<Mutex<Vec<(Search, u32)>>>;

    /// Alpha is in the list, and Gamma is not. The text "fail" makes an error.
    fn start() -> (tempfile::TempDir, Log, Harness<'static, App>) {
        let (dir, _, mut app) = harness(Page::Search);
        let log = Log::default();
        let requests = log.clone();
        let source = move |search: &Search, page: u32| {
            requests.lock().unwrap().push((search.clone(), page));
            if search.text == "fail" {
                return Err(Error {
                    message: "No connection.".into(),
                    stops: true,
                });
            }
            let anime = |id, title: &str| Anime {
                id,
                romaji: title.into(),
                episode_count: 12,
                ..Default::default()
            };
            let pages = [
                vec![anime(3, "Gamma"), anime(1, "Alpha")],
                vec![anime(1, "Alpha"), anime(4, "Delta")],
            ];
            Ok(Found {
                anime: pages[page as usize - 1].clone(),
                more: page == 1,
            })
        };
        let file = dir.path().join("state.json");
        let connect = Box::new(|| Err(String::new()));
        app.state_mut().sync = Some(crate::sync::Sync::new(file, connect));
        app.state_mut().search = Some(SearchPage::new(Arc::new(source)));
        app.run();
        (dir, log, app)
    }

    fn wait(app: &mut Harness<'static, App>) {
        app.step();
        for _ in 0..200 {
            app.step();
            if app.state().search.as_ref().unwrap().request.is_none() {
                app.run();
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("The search does not stop.");
    }

    fn click(app: &mut Harness<'static, App>, label: &str) {
        app.get_by_label(label).click();
        wait(app);
    }

    // [unit->REQ-SEARCH]
    #[test]
    fn shows_the_results_and_the_next_page() {
        let (_dir, log, mut app) = start();
        assert!(log.lock().unwrap().is_empty());
        app.state_mut().search.as_mut().unwrap().filter.text = "a".into();
        click(&mut app, "Start search");
        app.get_by_label("Gamma");
        app.get_by_label("In your list: Watching");
        assert!(app.query_by_label("Beta").is_none());

        // The next page belongs to the results, and not to the new text.
        app.state_mut().search.as_mut().unwrap().filter.text = "b".into();
        click(&mut app, "More results");
        assert_eq!(app.state().search.as_ref().unwrap().rows, [3, 1, 4]);
        let last = log.lock().unwrap().last().unwrap().clone();
        assert_eq!((&*last.0.text, last.1), ("a", 2));
        assert!(app.query_by_label("More results").is_none());
    }

    // [unit->REQ-SEARCH]
    #[test]
    fn a_failure_keeps_the_results() {
        let (_dir, _, mut app) = start();
        click(&mut app, "Start search");
        app.state_mut().search.as_mut().unwrap().filter.text = "fail".into();
        click(&mut app, "Start search");
        app.get_by_label("No connection.");
        app.get_by_label("Gamma");
    }

    // [unit->REQ-ADD-ENTRY]
    #[test]
    fn adds_a_result_to_the_list() {
        let (dir, _, mut app) = start();
        click(&mut app, "Start search");
        // Alpha is in the list, so only Gamma has the button.
        app.get_by_label("Add to list").click();
        app.run();
        app.get_by_label("Planning").click();
        app.run();
        app.get_by_label("In your list: Planning");
        assert!(app.query_by_label("Add to list").is_none());
        assert!(app.state().data.changes[&3].added);

        // The state file has the new anime, but not the other results.
        let mut saved = Data::empty(taiga_core::Service::AniList, taiga_core::Rating::AniList10);
        taiga_core::state::load(&dir.path().join("state.json"), &mut saved).unwrap();
        assert_eq!(saved.entries[&3].status, ListStatus::Planning);
        assert_eq!(saved.anime[&3].romaji, "Gamma");

        app.get_by_label("Changes (1)").click();
        app.run();
        app.get_by_label("Add to list as Planning");
        app.get_by_label("Discard").click();
        app.run();
        assert!(!app.state().data.entries.contains_key(&3));
    }
}

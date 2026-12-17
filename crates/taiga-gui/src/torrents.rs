//! The Torrents page: the new torrents of the source feed, the search feed of one anime, the v1
//! filters, and the download with qBittorrent. See `docs/plans/M8-TORRENTS-PLAN.md`.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};

use egui::{Sense, Ui};
use egui_extras::{Column as Width, TableBuilder};
use taiga_core::feed::download;
use taiga_core::feed::filter::{self, Archive, Discard, State};
use taiga_core::feed::{self, Item, Settings};
use taiga_core::format;
use taiga_core::recognition::Recognizer;

use crate::app::App;
use crate::views;

/// Reads a URL. The tests replace it.
pub type Fetch = Arc<dyn Fn(&str) -> Result<Vec<u8>, String> + Send + Sync>;
/// Starts a program. The tests replace it.
pub type Launcher = Arc<dyn Fn(&Path, &[OsString]) -> Result<(), String> + Send + Sync>;

/// The answer of a download: the titles that qBittorrent got, and the errors.
type Downloaded = (Vec<String>, Vec<String>);

pub struct TorrentsPage {
    settings: Settings,
    archive: Archive,
    /// `history.xml` in the state folder. The v1 file does not change.
    archive_file: PathBuf,
    /// The folder of the `.torrent` files in the state folder.
    torrent_dir: PathBuf,
    fetch: Fetch,
    launch: Launcher,
    /// What the table shows, for example "New torrents".
    pub heading: String,
    pub items: Vec<Item>,
    pub states: Vec<State>,
    pub checked: Vec<bool>,
    request: Option<Receiver<Result<Vec<u8>, String>>>,
    /// A feed to read at the next frame: the URL and the heading.
    wanted: Option<(String, String)>,
    download: Option<Receiver<Downloaded>>,
    /// Items to download at the next frame.
    queued: Vec<Item>,
}

impl TorrentsPage {
    /// `folder` is the folder of the page in the state folder.
    pub fn new(
        settings: Settings,
        v1_archive: Archive,
        folder: &Path,
        fetch: Fetch,
        launch: Launcher,
    ) -> Self {
        let archive_file = folder.join("history.xml");
        let own = std::fs::read_to_string(&archive_file)
            .ok()
            .and_then(|xml| Archive::parse(&xml).ok())
            .unwrap_or_default();
        Self {
            archive: v1_archive.merge(&own, settings.archive_max),
            settings,
            archive_file,
            torrent_dir: folder.join("torrents"),
            fetch,
            launch,
            heading: String::new(),
            items: Vec::new(),
            states: Vec::new(),
            checked: Vec::new(),
            request: None,
            wanted: None,
            download: None,
            queued: Vec::new(),
        }
    }

    pub fn busy(&self) -> bool {
        self.request.is_some()
            || self.wanted.is_some()
            || self.download.is_some()
            || !self.queued.is_empty()
    }

    /// The number of rows that the table shows.
    pub fn count(&self) -> usize {
        self.states.iter().filter(|s| !hidden(s)).count()
    }

    fn start(&mut self, url: String, heading: String, ctx: &egui::Context) {
        let (sender, receiver) = channel();
        let (fetch, ctx) = (self.fetch.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = sender.send(fetch(&url));
            ctx.request_repaint();
        });
        self.heading = heading;
        self.request = Some(receiver);
    }

    // [impl->REQ-TORRENTS-PAGE]
    /// Reads the source feed.
    pub fn check(&mut self, ctx: &egui::Context) {
        self.start(self.settings.source.clone(), "New torrents".into(), ctx);
    }

    // [impl->REQ-TORRENTS-PAGE] [impl->REQ-MENU-NYAA]
    /// Reads the search feed for a title at the next frame.
    pub fn search(&mut self, title: &str) {
        let url = feed::search_url(&self.settings.search, title);
        self.wanted = Some((url, format!("Search: {title}")));
    }

    /// Downloads an item at the next frame.
    pub fn send(&mut self, item: Item) {
        self.queued.push(item);
    }
}

fn hidden(state: &State) -> bool {
    matches!(state, State::Discarded(_, Discard::Hide))
}

impl App {
    // [impl->REQ-TORRENTS-PAGE]
    pub fn receive_torrents(&mut self, ctx: &egui::Context) {
        let queued = self
            .torrents
            .as_mut()
            .map(|p| std::mem::take(&mut p.queued));
        if let Some(items) = queued.filter(|q| !q.is_empty()) {
            self.download(items, ctx);
        }
        let mut read = false;
        let Some(page) = &mut self.torrents else {
            return;
        };
        if let Some((url, heading)) = page.wanted.take() {
            page.start(url, heading, ctx);
        }
        if let Some(answer) = page.request.as_ref().and_then(|r| r.try_recv().ok()) {
            page.request = None;
            match answer.and_then(|bytes| feed::parse(&String::from_utf8_lossy(&bytes))) {
                Ok(mut items) => {
                    let new;
                    let recognizer = match &self.recognizer {
                        Some(recognizer) => recognizer,
                        None => {
                            new = Recognizer::new(&self.data);
                            &new
                        }
                    };
                    feed::recognize(&mut items, recognizer);
                    let filters = match page.settings.filters_enabled {
                        true => page.settings.filters.as_slice(),
                        false => &[],
                    };
                    page.states = filter::apply(filters, &items, &self.data, &page.archive);
                    page.checked = page
                        .states
                        .iter()
                        .map(|s| matches!(s, State::Selected(_)))
                        .collect();
                    page.items = items;
                    self.message.clear();
                    read = true;
                }
                Err(error) => self.message = error,
            }
        }
        if let Some((done, errors)) = page.download.as_ref().and_then(|r| r.try_recv().ok()) {
            page.download = None;
            for title in &done {
                page.archive.add(title, page.settings.archive_max);
            }
            let saved =
                std::fs::create_dir_all(page.torrent_dir.parent().unwrap_or(Path::new(".")))
                    .and_then(|()| std::fs::write(&page.archive_file, page.archive.to_xml()));
            for (i, item) in page.items.iter().enumerate() {
                if done.contains(&item.title) {
                    page.states[i] = State::Discarded(filter::ARCHIVE.into(), Discard::Default);
                    page.checked[i] = false;
                }
            }
            self.message = match (errors.first(), saved) {
                (Some(error), _) => error.clone(),
                (None, Err(e)) => format!("Cannot save the archive of the torrents: {e}"),
                (None, Ok(())) => format!("Sent {} torrents to qBittorrent.", done.len()),
            };
        }
        if read {
            self.splash_feed_read(ctx);
        }
    }

    // [impl->REQ-TORRENT-DOWNLOAD]
    /// Sends the checked items to qBittorrent in the background.
    fn download_checked(&mut self, ctx: &egui::Context) {
        let Some(page) = &self.torrents else {
            return;
        };
        let items = (page.items.iter().zip(&page.checked))
            .filter(|(_, c)| **c)
            .map(|(item, _)| item.clone())
            .collect();
        self.download(items, ctx);
    }

    // [impl->REQ-TORRENT-DOWNLOAD]
    /// Sends items to qBittorrent in the background.
    fn download(&mut self, items: Vec<Item>, ctx: &egui::Context) {
        let Some(page) = &mut self.torrents else {
            return;
        };
        let mut plans = Vec::new();
        let mut errors = Vec::new();
        for item in &items {
            let title = match self.data.anime.get(&item.anime_id) {
                Some(anime) => self.data.title(anime).to_owned(),
                None => item.anime_title.clone(),
            };
            let folder = download::anime_folder(&self.roots, item.anime_id);
            match download::plan(
                &page.settings,
                item,
                &title,
                folder.as_deref(),
                &page.torrent_dir,
            ) {
                Ok(plan) => plans.push((item.title.clone(), plan)),
                Err(error) => errors.push(error),
            }
        }
        let (sender, receiver) = channel();
        let (fetch, launch, ctx) = (page.fetch.clone(), page.launch.clone(), ctx.clone());
        std::thread::spawn(move || {
            let mut done = Vec::new();
            for (title, plan) in plans {
                match download::run(&plan, &*fetch, &*launch) {
                    Ok(()) => done.push(title),
                    Err(error) => errors.push(error),
                }
            }
            let _ = sender.send((done, errors));
            ctx.request_repaint();
        });
        page.download = Some(receiver);
    }

    // [impl->REQ-TORRENTS-PAGE]
    pub fn torrents_toolbar(&mut self, ui: &mut Ui) {
        let Some(page) = &mut self.torrents else {
            return;
        };
        if page.busy() {
            ui.spinner();
            return;
        }
        if ui.button("Check new torrents").clicked() {
            page.check(ui.ctx());
        }
        let checked = page.checked.iter().filter(|c| **c).count();
        let text = format!("Download ({checked})");
        if ui
            .add_enabled(checked > 0, egui::Button::new(text))
            .clicked()
        {
            self.download_checked(ui.ctx());
        }
    }

    // [impl->REQ-TORRENTS-PAGE]
    pub fn torrents_table(&mut self, ui: &mut Ui) {
        let Some(page) = &mut self.torrents else {
            return;
        };
        if page.items.is_empty() {
            let text = match page.heading.as_str() {
                "" => {
                    "Click \"Check new torrents\", or select \"Search Nyaa\" in the menu of an anime."
                }
                _ => "The feed has no torrents.",
            };
            return views::empty(ui, text);
        }
        ui.strong(&page.heading);
        let rows: Vec<usize> = (0..page.items.len())
            .filter(|&i| !hidden(&page.states[i]))
            .collect();
        let data = self.data.clone();
        const HEADERS: [&str; 8] = [
            "",
            "Anime",
            "Episode",
            "Group",
            "Resolution",
            "Size",
            "Seeders",
            "Filter",
        ];
        TableBuilder::new(ui)
            .striped(true)
            .sense(Sense::click())
            .auto_shrink(false)
            .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
            .column(Width::exact(24.0))
            .column(Width::remainder().at_least(200.0).clip(true))
            .columns(Width::initial(80.0).resizable(true).clip(true), 5)
            .column(Width::initial(160.0).clip(true))
            .header(24.0, |mut header| {
                for name in HEADERS {
                    header.col(|ui| {
                        ui.strong(name);
                    });
                }
            })
            .body(|body| {
                body.rows(24.0, rows.len(), |mut row| {
                    let i = rows[row.index()];
                    let (item, state) = (&page.items[i], &page.states[i]);
                    let inactive = matches!(state, State::Discarded(_, Discard::Deactivate));
                    let checked = &mut page.checked[i];
                    row.col(|ui| {
                        ui.add_enabled(!inactive, egui::Checkbox::without_text(checked))
                            .on_hover_text(&item.title);
                    });
                    let anime = match data.anime.get(&item.anime_id) {
                        Some(anime) => data.title(anime).to_owned(),
                        None => item.anime_title.clone(),
                    };
                    let episode = match item.episodes {
                        Some((first, last)) if first != last => format!("{first}-{last}"),
                        Some((_, last)) => last.to_string(),
                        None => String::new(),
                    };
                    let size = match item.size {
                        0 => String::new(),
                        size => format::file_size(size),
                    };
                    let seeders = item.seeders.map(|s| s.to_string()).unwrap_or_default();
                    let filter = match state {
                        State::None => "",
                        State::Selected(name) | State::Discarded(name, _) => name,
                    };
                    let dim = state.is_discarded();
                    for text in [
                        &anime,
                        &episode,
                        &item.group,
                        &item.resolution,
                        &size,
                        &seeders,
                    ] {
                        row.col(|ui| {
                            let text = egui::RichText::new(text.as_str());
                            ui.label(if dim { text.weak() } else { text });
                        });
                    }
                    row.col(|ui| {
                        ui.label(egui::RichText::new(filter).weak());
                    });
                    if row.response().double_clicked() && !inactive {
                        *checked = !*checked;
                    }
                });
            });
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use egui_kittest::{Harness, kittest::Queryable};
    use taiga_core::Anime;

    use super::*;
    use crate::app::Page;
    use crate::views::tests::harness;

    type Launched = Arc<Mutex<Vec<Vec<OsString>>>>;

    fn fixture(name: &str) -> Vec<u8> {
        let path = format!(
            "{}/../../tests/data/feed/{name}",
            env!("CARGO_MANIFEST_DIR")
        );
        std::fs::read(path).unwrap()
    }

    /// The source feed is the TokyoTosho fixture. "Tensei Shitara Ken Deshita II" is in the list,
    /// and its episode 12 in 720p is in the archive.
    fn start() -> (tempfile::TempDir, Launched, Harness<'static, App>) {
        let (dir, _, mut harness) = harness(Page::Torrents);
        let app = harness.state_mut();
        let data = Arc::make_mut(&mut app.data);
        let anime = Anime {
            id: 9,
            romaji: "Tensei Shitara Ken Deshita II".into(),
            episode_count: 12,
            ..Default::default()
        };
        data.anime.insert(9, anime);
        data.entries.insert(
            9,
            taiga_core::ListEntry {
                anime_id: 9,
                status: taiga_core::ListStatus::Watching,
                watched_episodes: 11,
                ..Default::default()
            },
        );
        let settings = Settings {
            application: "qbittorrent.exe".into(),
            download_path: dir.path().join("downloads").display().to_string(),
            auto_create_folder: true,
            filters: filter_settings(),
            ..Settings::default()
        };
        let mut archive = Archive::default();
        archive.add(
            "[Erai-raws] Tensei Shitara Ken Deshita II - 12 [720p HIDIVE WEB-DL AVC AAC][CDA124A8].mkv",
            10,
        );
        let fetch = |url: &str| match url {
            u if u.contains("tokyotosho") => Ok(fixture("tokyotosho.xml")),
            u if u.contains("nyaa.si/?page=rss") => Ok(fixture("nyaa.xml")),
            u if u.ends_with(".torrent") => Ok(b"d4:infoe".to_vec()),
            _ => Err("no".into()),
        };
        let launched = Launched::default();
        let log = launched.clone();
        let launch = move |_: &Path, arguments: &[OsString]| {
            log.lock().unwrap().push(arguments.to_vec());
            Ok(())
        };
        app.torrents = Some(TorrentsPage::new(
            settings,
            archive,
            &dir.path().join("feed"),
            Arc::new(fetch),
            Arc::new(launch),
        ));
        harness.run();
        (dir, launched, harness)
    }

    /// Reavo's filters, in short: hide the anime that are not in the list, select 1080p.
    fn filter_settings() -> Vec<filter::Filter> {
        let condition = |element: &str, value: &str| filter::Condition {
            element: element.into(),
            operator: "equals".into(),
            value: value.into(),
        };
        vec![
            filter::Filter {
                name: "Not in list".into(),
                enabled: true,
                option: Discard::Hide,
                conditions: vec![condition("user_status", "0")],
                ..Default::default()
            },
            filter::Filter {
                name: "1080p".into(),
                enabled: true,
                action: filter::Action::Select,
                match_all: true,
                conditions: vec![condition("episode_video_resolution", "1080p")],
                ..Default::default()
            },
        ]
    }

    fn wait(harness: &mut Harness<'static, App>) {
        for _ in 0..200 {
            // The spinner repaints all the time.
            harness.run_steps(2);
            if !harness.state().torrents.as_ref().unwrap().busy() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("the page stays busy");
    }

    // [unit->REQ-TORRENTS-PAGE] [unit->REQ-TORRENT-DOWNLOAD] [unit->REQ-FEED-ARCHIVE]
    #[test]
    fn checks_the_feed_and_downloads_the_selected_items() {
        let (dir, launched, mut harness) = start();
        harness.get_by_label("Check new torrents").click();
        wait(&mut harness);
        let page = harness.state().torrents.as_ref().unwrap();
        // Only the anime in the list shows: the 1080p item is checked, and the 720p item is in
        // the archive.
        assert_eq!(page.count(), 2);
        assert_eq!(page.checked.iter().filter(|c| **c).count(), 1);
        harness.get_by_label("Download (1)").click();
        wait(&mut harness);

        let launched = launched.lock().unwrap();
        assert_eq!(launched.len(), 1);
        let save = launched[0][0].to_string_lossy().into_owned();
        assert!(save.starts_with("--save-path="), "{save}");
        assert!(save.ends_with("Tensei Shitara Ken Deshita II"), "{save}");
        let file = PathBuf::from(&launched[0][1]);
        assert_eq!(std::fs::read(&file).unwrap(), b"d4:infoe");
        assert!(file.starts_with(dir.path().join("feed")));

        let archive = std::fs::read_to_string(dir.path().join("feed/history.xml")).unwrap();
        assert!(archive.contains("Tensei Shitara Ken Deshita II - 12 [1080p"));
        let page = harness.state().torrents.as_ref().unwrap();
        assert_eq!(page.checked.iter().filter(|c| **c).count(), 0);
        assert!(harness.state().message.contains("Sent 1 torrents"));
    }

    // [unit->REQ-TORRENTS-PAGE] [unit->REQ-MENU-NYAA]
    #[test]
    fn the_anime_menu_searches_nyaa() {
        let (_dir, launched, mut harness) = start();
        harness.state_mut().page = Page::List;
        harness.run();
        harness.get_by_label("Alpha").click_secondary();
        harness.run();
        harness.get_by_label("Search Nyaa.si").click();
        wait(&mut harness);
        let app = harness.state();
        assert_eq!(app.page, Page::Torrents);
        let page = app.torrents.as_ref().unwrap();
        assert_eq!(page.heading, "Search: Alpha");
        assert_eq!(page.items.len(), 6);
        assert!(launched.lock().unwrap().is_empty());
    }
}

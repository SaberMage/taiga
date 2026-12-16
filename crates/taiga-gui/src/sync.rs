//! Saves the edits, and synchronizes the list with the service in the background.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};

use taiga_core::changes::{self, Error, Merged, Pending, Remote, RemoteList};
use taiga_core::{Anime, Data, ListEntry, format, state};

use crate::app::App;

type Connect = Box<dyn Fn() -> Result<Box<dyn Remote>, String>>;

type Answer = Result<Option<(Anime, ListEntry)>, Error>;

enum Event {
    List(Box<dyn Remote>, Result<RemoteList, Error>),
    Answer(Box<(Pending, Answer)>),
    Done,
}

#[derive(Default)]
struct Report {
    merged: Merged,
    sent: usize,
    refused: usize,
    failure: Option<String>,
}

pub struct Sync {
    file: PathBuf,
    connect: Connect,
    events: Option<Receiver<Event>>,
    report: Report,
}

impl Sync {
    /// `file` is the state file. `connect` makes a client with the authorization of the user.
    pub fn new(file: PathBuf, connect: Connect) -> Self {
        Self {
            file,
            connect,
            events: None,
            report: Report::default(),
        }
    }

    pub fn is_running(&self) -> bool {
        self.events.is_some()
    }
}

impl App {
    /// Changes the data only if the state file accepts the new data.
    pub fn commit<T>(&mut self, change: impl FnOnce(&mut Data) -> T) -> Option<T> {
        let file = &self.sync.as_ref()?.file;
        let mut data = Data::clone(&self.data);
        let result = change(&mut data);
        if let Err(error) = state::save(file, &data) {
            self.message = error;
            return None;
        }
        self.data = Arc::new(data);
        self.refresh();
        Some(result)
    }

    // [impl->REQ-SYNC-FETCH]
    /// Gets the list first, so that the merge finds the edits that the user made in other places.
    pub fn start_sync(&mut self, ctx: &egui::Context) {
        let Some(sync) = self.sync.as_mut().filter(|s| !s.is_running()) else {
            return;
        };
        let remote = match (sync.connect)() {
            Ok(remote) => remote,
            Err(error) => {
                self.message = error;
                return;
            }
        };
        let (sender, receiver) = channel();
        sync.events = Some(receiver);
        sync.report = Report::default();
        self.message = format!("Synchronizing with {}…", format::service(self.data.service));
        let (account, ctx) = (self.data.account.clone(), ctx.clone());
        std::thread::spawn(move || {
            let list = remote.fetch(&account);
            // The receiver is gone if the user closed the application.
            let _ = sender.send(Event::List(remote, list));
            ctx.request_repaint();
        });
    }

    // [impl->REQ-SYNC-SEND]
    fn send_changes(&mut self, remote: Box<dyn Remote>, ctx: &egui::Context) {
        let (sender, receiver) = channel();
        let (pending, ctx) = (changes::pending(&self.data), ctx.clone());
        if let Some(sync) = &mut self.sync {
            sync.events = Some(receiver);
        }
        std::thread::spawn(move || {
            for pending in pending {
                let answer = remote.send(&pending);
                let stops = answer.as_ref().is_err_and(|e| e.stops);
                let _ = sender.send(Event::Answer(Box::new((pending, answer))));
                ctx.request_repaint();
                if stops {
                    break;
                }
            }
            let _ = sender.send(Event::Done);
            ctx.request_repaint();
        });
    }

    pub fn receive_sync(&mut self, ctx: &egui::Context) {
        loop {
            let events = self.sync.as_ref().and_then(|s| s.events.as_ref());
            let Some(event) = events.and_then(|e| e.try_recv().ok()) else {
                return;
            };
            match event {
                Event::List(remote, Ok(list)) => {
                    let now = chrono::Utc::now().timestamp();
                    let merged = self.commit(|data| {
                        data.synchronized = now;
                        changes::merge(data, list)
                    });
                    let Some(merged) = merged else {
                        // The message already contains the reason.
                        return self.stop_sync();
                    };
                    if merged.new_anime {
                        self.start_scan(ctx);
                    }
                    self.report(|r| r.merged = merged);
                    self.send_changes(remote, ctx);
                }
                Event::List(_, Err(error)) => {
                    self.message = error.message;
                    return self.stop_sync();
                }
                Event::Answer(answer) => {
                    let (pending, answer) = *answer;
                    match &answer {
                        Ok(_) => self.report(|r| r.sent += 1),
                        Err(e) if e.stops => self.report(|r| r.failure = Some(e.message.clone())),
                        Err(_) => self.report(|r| r.refused += 1),
                    }
                    if self
                        .commit(|data| changes::complete(data, &pending, answer))
                        .is_none()
                    {
                        return self.stop_sync();
                    }
                }
                Event::Done => {
                    self.message = self.sync.as_ref().map_or(String::new(), |s| {
                        let name = format::service(self.data.service);
                        summary(name, &s.report)
                    });
                    self.stop_sync();
                }
            }
        }
    }

    fn report(&mut self, change: impl FnOnce(&mut Report)) {
        if let Some(sync) = &mut self.sync {
            change(&mut sync.report);
        }
    }

    fn stop_sync(&mut self) {
        if let Some(sync) = &mut self.sync {
            sync.events = None;
        }
    }
}

fn summary(service: &str, report: &Report) -> String {
    let changes = |n: usize| format!("{n} {}", if n == 1 { "change" } else { "changes" });
    let mut text = match &report.failure {
        Some(failure) => format!("{failure} {} sent.", changes(report.sent)),
        None => format!(
            "Synchronized with {service}: {} sent, {} anime added, {} removed.",
            changes(report.sent),
            report.merged.added,
            report.merged.removed
        ),
    };
    if report.refused > 0 {
        text += &format!(" {service} refused {}.", changes(report.refused));
    }
    text
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use egui_kittest::{Harness, kittest::Queryable};
    use taiga_core::{ListStatus, Rating};

    use super::*;
    use crate::app::Page;
    use crate::views::tests::harness;

    /// A service in memory. It refuses the score 13, and it is not available after `broken`.
    #[derive(Clone, Default)]
    struct Fake {
        items: Arc<Mutex<Vec<(Anime, ListEntry)>>>,
        broken: bool,
    }

    impl Remote for Fake {
        fn fetch(&self, _: &str) -> Result<RemoteList, Error> {
            let items = self.items.lock().unwrap().clone();
            let rating = Rating::AniList10;
            Ok(RemoteList { rating, items })
        }

        fn send(&self, pending: &Pending) -> Result<Option<(Anime, ListEntry)>, Error> {
            if self.broken || pending.entry.score == 13 {
                return Err(Error {
                    message: "It failed.".into(),
                    stops: self.broken,
                });
            }
            let mut items = self.items.lock().unwrap();
            let id = pending.entry.anime_id;
            let anime = items.iter().find(|i| i.0.id == id).unwrap().0.clone();
            items.retain(|i| i.0.id != id);
            if pending.change.removed.is_some() {
                return Ok(None);
            }
            items.push((anime.clone(), pending.entry.clone()));
            Ok(Some((anime, pending.entry.clone())))
        }
    }

    struct Test {
        _library: tempfile::TempDir,
        state: tempfile::TempDir,
        fake: Fake,
        app: Harness<'static, App>,
    }

    fn start(broken: bool) -> Test {
        let (_library, _, mut app) = harness(Page::List);
        let state = tempfile::tempdir().unwrap();
        let data = app.state().data.clone();
        let item = |(id, entry): (&i32, &ListEntry)| (data.anime[id].clone(), entry.clone());
        let fake = Fake {
            items: Arc::new(Mutex::new(data.entries.iter().map(item).collect())),
            broken,
        };
        let remote = fake.clone();
        let connect = move || Ok(Box::new(remote.clone()) as Box<dyn Remote>);
        let file = state.path().join("state.json");
        app.state_mut().sync = Some(Sync::new(file, Box::new(connect)));
        app.run();
        Test {
            _library,
            state,
            fake,
            app,
        }
    }

    impl Test {
        fn click(&mut self, label: &str) {
            self.app.get_by_label(label).click();
            self.app.run();
        }

        fn menu(&mut self, anime: &str, item: &str) {
            self.app.get_by_label(anime).click_secondary();
            self.app.run();
            self.click(item);
        }

        fn synchronize(&mut self) {
            self.app.get_by_label("Synchronize").click();
            self.app.step();
            for _ in 0..200 {
                self.app.step();
                if !self.app.state().sync.as_ref().unwrap().is_running() {
                    self.app.run();
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            panic!("The synchronization does not stop.");
        }

        fn message(&self) -> &str {
            &self.app.state().message
        }
    }

    // [unit->REQ-EDIT-WATCHED] [unit->REQ-SYNC-SEND] [unit->REQ-STATE-FILE]
    #[test]
    fn a_watched_episode_goes_to_the_file_and_to_the_service() {
        let mut test = start(false);
        test.menu("Alpha", "Mark episode 3 as watched");
        assert_eq!(test.app.state().data.entries[&1].watched_episodes, 3);
        let mut saved = Data::clone(&test.app.state().data);
        saved.entries.clear();
        state::load(&test.state.path().join("state.json"), &mut saved).unwrap();
        assert_eq!(saved.entries[&1].watched_episodes, 3);
        assert_eq!(saved.changes.len(), 1);

        test.app.get_by_label("Changes (1)");
        test.synchronize();
        assert!(
            test.message().contains("1 change sent"),
            "{}",
            test.message()
        );
        assert!(test.app.query_by_label("Changes (1)").is_none());
        let items = test.fake.items.lock().unwrap();
        let alpha = items.iter().find(|i| i.0.id == 1).unwrap();
        assert_eq!(alpha.1.watched_episodes, 3);
    }

    // [unit->REQ-EDIT-WATCHED]
    #[test]
    fn a_completed_anime_has_no_next_episode_to_mark() {
        let mut test = start(false);
        test.app.state_mut().commit(|data| {
            let entry = data.entries.get_mut(&1).unwrap();
            entry.watched_episodes = 12;
        });
        test.app.run();
        test.app.get_by_label("Alpha").click_secondary();
        test.app.run();
        test.app.get_by_label("Edit…");
        assert!(test.app.query_by_label_contains("Mark episode").is_none());
    }

    // [unit->REQ-EDIT-ENTRY]
    #[test]
    fn the_edit_dialog_saves_and_cancels() {
        let mut test = start(false);
        test.menu("Alpha", "Edit…");
        test.click("Rewatching");
        test.click("Cancel");
        assert!(test.app.state().data.changes.is_empty());

        test.menu("Alpha", "Edit…");
        test.click("Rewatching");
        // A synchronization changes the same entry during the edit.
        test.app.state_mut().commit(|data| {
            data.entries.get_mut(&1).unwrap().watched_episodes = 8;
        });
        test.click("Save");
        let data = &test.app.state().data;
        let entry = &data.entries[&1];
        assert!(entry.rewatching && test.app.state().dialog.is_none());
        assert_eq!(
            (entry.watched_episodes, entry.status),
            (8, ListStatus::Watching)
        );
        assert_eq!(data.changes[&1].fields.len(), 1);
    }

    // [unit->REQ-EDIT-ENTRY] [unit->REQ-VIEW-CHANGES]
    #[test]
    fn a_removal_needs_a_confirmation_and_can_be_discarded() {
        let mut test = start(false);
        test.menu("Alpha", "Remove from list…");
        assert!(test.app.state().data.changes.is_empty());
        test.click("Remove");
        assert!(test.app.query_by_label("Alpha").is_none());
        test.click("Changes (1)");
        test.app.get_by_label("Remove from list");
        test.click("Discard");
        test.app.get_by_label("There are no changes.");
        test.click("Close");
        test.app.get_by_label("Alpha");

        test.menu("Alpha", "Remove from list…");
        test.click("Remove");
        test.synchronize();
        assert_eq!(test.fake.items.lock().unwrap().len(), 1);
    }

    // [unit->REQ-VIEW-CHANGES] [unit->REQ-HAZARD-EDIT-LOST]
    #[test]
    fn a_refused_change_stays_visible() {
        let mut test = start(false);
        test.app.state_mut().commit(|data| {
            for (id, score) in [(1, 13), (2, 50)] {
                let entry = ListEntry {
                    score,
                    ..data.entries[&id].clone()
                };
                changes::edit(data, entry, 1);
            }
        });
        test.synchronize();
        assert!(
            test.message().contains("1 change sent"),
            "{}",
            test.message()
        );
        assert!(test.message().contains("refused 1 change"));
        test.click("Changes (1)");
        test.app.get_by_label("It failed.");
        test.app.get_by_label("Set score");
    }

    // [unit->REQ-SYNC-SEND] [unit->REQ-HAZARD-EDIT-LOST]
    #[test]
    fn a_failure_of_the_service_keeps_all_changes() {
        let mut test = start(true);
        test.menu("Alpha", "Mark episode 3 as watched");
        test.menu("Beta", "Mark episode 1 as watched");
        test.synchronize();
        assert_eq!(test.message(), "It failed. 0 changes sent.");
        assert_eq!(test.app.state().data.changes.len(), 2);
    }

    // [unit->REQ-STATE-FILE]
    #[test]
    fn an_edit_that_cannot_be_saved_changes_nothing() {
        let mut test = start(false);
        // A folder is in the place of the file.
        std::fs::create_dir(test.state.path().join("state.json")).unwrap();
        test.menu("Alpha", "Mark episode 3 as watched");
        assert!(test.message().starts_with("Cannot save the change"));
        assert_eq!(test.app.state().data.entries[&1].watched_episodes, 2);
    }
}

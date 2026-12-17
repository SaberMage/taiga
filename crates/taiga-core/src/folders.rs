//! The files in the library folders, and the episodes that the user can play.
//! Source: upstream `gui/models/library_model.cpp`, `track/scanner.cpp`, and `track/play.cpp`.

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::recognition::{Match, Recognizer};
use crate::{Data, ListStatus};

/// A file or a folder.
#[derive(Clone, Debug, Default)]
pub struct Item {
    pub path: PathBuf,
    pub name: String,
    pub size: u64,
    /// Unix time in seconds. 0 when unknown.
    pub modified: i64,
    /// `Some` for a folder. The folders are first, and the names are in order.
    pub children: Option<Vec<Item>>,
    /// `Some` for a video file.
    pub video: Option<Match>,
}

impl Item {
    /// Calls the function for this item and for each item in it.
    pub fn visit<'a>(&'a self, f: &mut impl FnMut(&'a Item)) {
        f(self);
        for child in self.children.iter().flatten() {
            child.visit(f);
        }
    }

    /// The file that contains the episode of the anime.
    pub fn episode(&self, anime_id: i32, number: i32) -> Option<&Item> {
        let mut found = None;
        self.visit(&mut |item| {
            let matches = item.video.as_ref().is_some_and(|video| {
                // The only episode of a movie usually has no number.
                let (first, last) = video.episodes.unwrap_or((1, 1));
                video.anime_id == anime_id && (first..=last).contains(&number)
            });
            if matches && found.is_none() {
                found = Some(item);
            }
        });
        found
    }
}

// [impl->REQ-LIST-PROGRESS-DETAIL]
/// The numbers of the episodes in the library folders, for each anime.
pub fn available(roots: &[Item]) -> HashMap<i32, BTreeSet<i32>> {
    let mut episodes: HashMap<i32, BTreeSet<i32>> = HashMap::new();
    for root in roots {
        root.visit(&mut |item| {
            if let Some(video) = item.video.as_ref().filter(|v| v.anime_id != 0) {
                // The only episode of a movie usually has no number.
                let (first, last) = video.episodes.unwrap_or((1, 1));
                episodes
                    .entry(video.anime_id)
                    .or_default()
                    .extend(first..=last);
            }
        });
    }
    episodes
}

// [impl->REQ-VIEW-LIBRARY] [impl->REQ-HAZARD-LIBRARY-READONLY]
/// Reads a folder and all the folders in it. It does not follow symbolic links, because a link can
/// make a loop.
pub fn scan(root: &Path, recognizer: &Recognizer) -> Result<Item, String> {
    let mut item = Item {
        path: root.to_owned(),
        name: root.display().to_string(),
        ..Default::default()
    };
    let entries = fs::read_dir(root).map_err(|e| format!("Cannot read {}: {e}", root.display()))?;
    let mut children: Vec<Item> = entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            let kind = entry.file_type().ok()?;
            let metadata = entry.metadata().ok()?;
            let modified = metadata
                .modified()
                .unwrap_or(SystemTime::UNIX_EPOCH)
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_secs() as i64);
            if kind.is_dir() {
                // A folder without read permission stays visible, and it is empty.
                let children = scan(&path, recognizer).ok().and_then(|item| item.children);
                return Some(Item {
                    path,
                    name,
                    modified,
                    children: Some(children.unwrap_or_default()),
                    ..Default::default()
                });
            }
            let parsed = recognizer.parse(&path);
            Some(Item {
                video: (kind.is_file() && parsed.is_video).then(|| recognizer.identify(&parsed)),
                path,
                name,
                size: metadata.len(),
                modified,
                children: None,
            })
        })
        .collect();
    children.sort_by_cached_key(|item| (item.children.is_none(), item.name.to_lowercase()));
    item.children = Some(children);
    Ok(item)
}

/// The episode after the last watched episode. For a completed anime, this is episode 1.
pub fn next_episode(data: &Data, anime_id: i32) -> Option<i32> {
    let count = data.anime.get(&anime_id)?.episode_count;
    let next = data
        .entries
        .get(&anime_id)
        .map_or(0, |e| e.watched_episodes)
        + 1;
    Some(if count > 0 && next > count { 1 } else { next })
}

// [impl->REQ-PLAY]
/// The file of the next episode of an anime.
pub fn next_file<'a>(data: &Data, roots: &'a [Item], anime_id: i32) -> Option<&'a Item> {
    let number = next_episode(data, anime_id)?;
    roots.iter().find_map(|root| root.episode(anime_id, number))
}

// [impl->REQ-PLAY]
/// The next files of all the anime that the user watches or plans to watch. The anime that changed
/// last is first.
pub fn playable<'a>(data: &Data, roots: &'a [Item]) -> Vec<&'a Item> {
    let mut entries: Vec<_> = data
        .entries
        .values()
        .filter(|e| {
            matches!(
                e.status,
                ListStatus::Watching | ListStatus::Paused | ListStatus::Planning
            )
        })
        .collect();
    entries.sort_by_key(|e| (e.status, std::cmp::Reverse(e.last_updated)));
    entries
        .iter()
        .filter_map(|e| next_file(data, roots, e.anime_id))
        .collect()
}

// [impl->REQ-HAZARD-OPEN-VIDEO-ONLY]
/// The path that the application can open with the default program. A file that is not a video can
/// be a program, so it gives `None`.
pub fn path_to_open(item: &Item) -> Option<&Path> {
    item.video.as_ref().map(|_| item.path.as_path())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Anime, ListEntry, Rating, Service};

    fn data() -> Data {
        let mut data = Data::empty(Service::AniList, Rating::AniList10);
        for (id, title, count, status, watched_episodes, last_updated) in [
            (1, "Series", 12, ListStatus::Watching, 1, 10),
            (2, "Movie", 1, ListStatus::Planning, 0, 30),
            (3, "Other", 12, ListStatus::Watching, 0, 20),
            (4, "Done", 2, ListStatus::Completed, 2, 40),
        ] {
            data.anime.insert(
                id,
                Anime {
                    id,
                    romaji: title.into(),
                    episode_count: count,
                    ..Default::default()
                },
            );
            data.entries.insert(
                id,
                ListEntry {
                    anime_id: id,
                    status,
                    watched_episodes,
                    last_updated,
                    ..Default::default()
                },
            );
        }
        data
    }

    fn library() -> (tempfile::TempDir, Item) {
        let dir = tempfile::tempdir().unwrap();
        for file in [
            "Series/Series - 01.mkv",
            "Series/Series - 02.mkv",
            "Series/Series - 02.ass",
            "Movie.mkv",
            "Other - 01-02.mkv",
            "Done - 01.mkv",
            "a setup.exe",
            "Series - 03.mkv.exe",
        ] {
            let path = dir.path().join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "data").unwrap();
        }
        let item = scan(dir.path(), &Recognizer::new(&data())).unwrap();
        (dir, item)
    }

    fn names(items: &[&Item]) -> Vec<String> {
        items.iter().map(|i| i.name.clone()).collect()
    }

    // [unit->REQ-VIEW-LIBRARY]
    #[test]
    fn scan_matches_videos_and_puts_folders_first() {
        let (_dir, root) = library();
        let children = root.children.unwrap();
        assert_eq!(children[0].name, "Series");
        assert_eq!(children[1].name, "a setup.exe");
        assert_eq!(children[1].size, 4);
        assert!(children[1].modified > 0);

        let series = children[0].children.as_ref().unwrap();
        assert!(series[1].video.is_none(), "{}", series[1].name);
        let video = series[2].video.as_ref().unwrap();
        assert_eq!((video.anime_id, video.episodes), (1, Some((2, 2))));
    }

    #[test]
    fn scan_reports_a_missing_folder() {
        let recognizer = Recognizer::new(&data());
        assert!(scan(Path::new("no-such-folder"), &recognizer).is_err());
    }

    // [unit->REQ-PLAY]
    #[test]
    fn finds_the_next_episode() {
        let (_dir, root) = library();
        let roots = [root];
        let next = |id| next_file(&data(), &roots, id).map(|i| i.name.as_str());
        assert_eq!(next(1), Some("Series - 02.mkv"));
        assert_eq!(next(2), Some("Movie.mkv"));
        assert_eq!(next(3), Some("Other - 01-02.mkv"));
        assert_eq!(next(4), Some("Done - 01.mkv")); // a completed anime starts again
        assert_eq!(next(5), None);
        // Watching is before planning. A completed anime is not in the result.
        assert_eq!(
            names(&playable(&data(), &roots)),
            ["Other - 01-02.mkv", "Series - 02.mkv", "Movie.mkv"]
        );
    }

    // [unit->REQ-LIST-PROGRESS-DETAIL]
    #[test]
    fn lists_the_available_episodes_of_each_anime() {
        let (_dir, root) = library();
        let episodes = available(&[root]);
        assert_eq!(episodes[&1], BTreeSet::from([1, 2]));
        assert_eq!(episodes[&2], BTreeSet::from([1]));
        assert_eq!(episodes[&3], BTreeSet::from([1, 2]));
        assert!(!episodes.contains_key(&0));
    }

    // [unit->REQ-HAZARD-OPEN-VIDEO-ONLY]
    #[test]
    fn opens_only_video_files() {
        let (_dir, root) = library();
        let mut open = vec![];
        root.visit(&mut |item| open.extend(path_to_open(item).map(Path::to_owned)));
        assert_eq!(open.len(), 5);
        assert!(open.iter().all(|p| p.extension().unwrap() == "mkv"));
    }

    // [unit->REQ-HAZARD-LIBRARY-READONLY]
    #[test]
    fn scan_changes_no_file() {
        let (dir, _) = library();
        let state = || {
            let root = scan(dir.path(), &Recognizer::new(&data())).unwrap();
            let mut files = vec![];
            root.visit(&mut |i| files.push((i.path.clone(), i.size, i.modified)));
            files
        };
        let before = state();
        assert_eq!(before.len(), 10);
        assert_eq!(before, state());
    }
}

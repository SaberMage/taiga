//! The state file: the list, the queue, and the anime of the list. v1 does not know this file.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::changes::Change;
use crate::{Anime, Data, ListEntry, Rating, Watched};

const VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
struct State {
    version: u32,
    rating: Rating,
    synchronized: i64,
    changes: BTreeMap<i32, Change>,
    entries: BTreeMap<i32, ListEntry>,
    anime: BTreeMap<i32, Anime>,
    /// A file of an earlier build has no history.
    #[serde(default)]
    history: Vec<Watched>,
}

/// The state file of the active account. Each account has its own file.
pub fn path(folder: &Path, data: &Data) -> PathBuf {
    let account: String = data
        .account
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '_' })
        .collect();
    folder.join(format!("{account}@{:?}.json", data.service).to_lowercase())
}

// [impl->REQ-STATE-FILE] [impl->REQ-HAZARD-STATE-CORRUPT]
/// Puts the state over the data of v1. Without a file, the data does not change.
pub fn load(path: &Path, data: &mut Data) -> Result<(), String> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(format!("Cannot read the state file: {e}")),
    };
    // The file name contains the account name, so the message gives only the folder.
    let folder = path.parent().unwrap_or(path).display();
    let state: State = serde_json::from_str(&text)
        .map_err(|e| format!("The state file in {folder} is damaged: {e}"))?;
    if state.version != VERSION {
        return Err(format!(
            "A different version of the application wrote the state file in {folder}"
        ));
    }
    data.rating = state.rating;
    data.synchronized = state.synchronized;
    data.changes = state.changes;
    data.entries = state.entries;
    data.history = state.history;
    for (id, mut anime) in state.anime {
        if let Some(previous) = data.anime.get_mut(&id) {
            anime.user_titles = std::mem::take(&mut previous.user_titles);
        }
        data.anime.insert(id, anime);
    }
    Ok(())
}

// ponytail: writes the complete file for each change. That is some megabytes for a large list. Use
// a database if this becomes slow.
/// Writes a new file and then replaces the old file, so a crash cannot damage the state.
pub fn save(path: &Path, data: &Data) -> Result<(), String> {
    let used = |id: &i32| data.entries.contains_key(id) || data.changes.contains_key(id);
    let state = State {
        version: VERSION,
        rating: data.rating,
        synchronized: data.synchronized,
        changes: data.changes.clone(),
        entries: data.entries.clone(),
        anime: data
            .anime
            .iter()
            .filter(|(id, _)| used(id))
            .map(|(id, anime)| (*id, anime.clone()))
            .collect(),
        history: data.history.clone(),
    };
    let text = serde_json::to_string(&state).map_err(|e| e.to_string())?;
    let temporary = path.with_extension("tmp");
    let write = || {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        let mut file = File::create(&temporary)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temporary, path)
    };
    write().map_err(|e| format!("Cannot save the change: {e}"))
}

/// Makes sure that only one instance uses the folder. Keep the file open.
pub fn lock(folder: &Path) -> Result<File, String> {
    let open = || {
        fs::create_dir_all(folder)?;
        File::create(folder.join("lock"))
    };
    let file = open().map_err(|e| format!("Cannot open {}: {e}", folder.display()))?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(_) => Err("The application is already open.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Service, changes};

    fn data() -> Data {
        let mut data = Data::empty(Service::AniList, Rating::AniList10);
        data.account = "Some/User".into();
        for id in [1, 2] {
            let anime = Anime {
                id,
                user_titles: vec![format!("Title {id}")],
                ..Default::default()
            };
            data.anime.insert(id, anime);
        }
        let entry = ListEntry {
            anime_id: 1,
            watched_episodes: 2,
            ..Default::default()
        };
        data.entries.insert(1, entry);
        data
    }

    // [unit->REQ-STATE-FILE] [unit->REQ-HISTORY-OWN]
    #[test]
    fn the_state_survives_a_restart() {
        let folder = tempfile::tempdir().unwrap();
        let mut first = data();
        let path = path(&folder.path().join("new"), &first);
        assert!(path.ends_with("some_user@anilist.json"));
        load(&path, &mut first).unwrap();
        let entry = ListEntry {
            watched_episodes: 3,
            ..first.entries[&1].clone()
        };
        changes::edit(&mut first, entry, 50);
        save(&path, &first).unwrap();
        save(&path, &first).unwrap();

        let mut second = data();
        load(&path, &mut second).unwrap();
        assert_eq!(second.entries, first.entries);
        assert_eq!(second.changes, first.changes);
        assert_eq!(second.history, first.history);
        assert_eq!(second.history.len(), 1);
        assert_eq!(second.anime[&1].user_titles, ["Title 1"]);
        assert_eq!(second.anime.len(), 2);
    }

    // [unit->REQ-HAZARD-STATE-CORRUPT]
    #[test]
    fn a_damaged_file_is_an_error_and_stays_on_the_disk() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("state.json");
        for text in ["{", r#"{"version":2}"#] {
            fs::write(&path, text).unwrap();
            assert!(load(&path, &mut data()).is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), text);
        }
    }

    // [unit->REQ-HAZARD-STATE-CORRUPT]
    #[test]
    fn a_second_instance_cannot_use_the_folder() {
        let folder = tempfile::tempdir().unwrap();
        let first = lock(folder.path()).unwrap();
        assert!(lock(folder.path()).is_err());
        drop(first);
        lock(folder.path()).unwrap();
    }
}

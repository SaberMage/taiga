//! Finds the media that a media player plays, and decides the list update.
//! Source: upstream v1 `track/media.cpp`, `media/anime_util.cpp`, and the players data of
//! Anisthesia (`data/players.anisthesia`, public domain). See ADR 0005.

use std::path::Path;

use regex::Regex;

use crate::recognition::{Match, Recognizer};
use crate::{Data, ListStatus};

/// A media player that shows the media title in its window title.
pub struct Player {
    pub name: String,
    windows: Vec<Regex>,
    executables: Vec<Regex>,
    title_format: Regex,
}

/// A visible top-level window.
#[derive(Clone, Debug, Default)]
pub struct Window {
    pub class: String,
    /// The file name of the program, without the extension.
    pub executable: String,
    pub title: String,
    /// The window handle of the system.
    pub handle: usize,
}

/// The media in one player.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Media {
    pub player: String,
    pub title: String,
    /// The handle of the player window.
    pub window: usize,
}

// [impl->REQ-PLAYER-DATA]
/// The players of the Anisthesia data that have a `window_title` format. The web browsers need the
/// address of the page, so they are not in the result.
pub fn players() -> Vec<Player> {
    parse_players(include_str!("../data/players.anisthesia"))
}

/// Name, windows, executables, title format, and "is a web browser".
type Entry<'a> = (&'a str, Vec<&'a str>, Vec<&'a str>, Option<&'a str>, bool);

fn parse_players(text: &str) -> Vec<Player> {
    let mut entries: Vec<Entry> = Vec::new();
    let (mut section, mut strategy) = ("", "");
    for line in text.lines() {
        let value = line.trim_start_matches('\t');
        let depth = line.len() - value.len();
        let value = value.trim_end();
        if value.is_empty() || value.starts_with('#') {
            continue;
        }
        if depth == 0 {
            entries.push((value, Vec::new(), Vec::new(), None, false));
            continue;
        }
        let Some(entry) = entries.last_mut() else {
            continue;
        };
        match (depth, section) {
            (1, _) => section = value,
            (2, "windows:") => entry.1.push(value),
            (2, "executables:") => entry.2.push(value),
            (2, "type:") => entry.4 = value == "web_browser",
            (2, "strategies:") => strategy = value,
            (3, "strategies:") if strategy == "window_title:" => entry.3 = Some(value),
            _ => {}
        }
    }
    entries
        .into_iter()
        .filter(|e| !e.4)
        .filter_map(|(name, windows, executables, format, _)| {
            Some(Player {
                name: name.into(),
                windows: windows
                    .into_iter()
                    .filter_map(|w| pattern(w, false))
                    .collect(),
                executables: executables
                    .into_iter()
                    .filter_map(|e| pattern(e, true))
                    .collect(),
                title_format: whole(format?, false)?,
            })
        })
        .collect()
}

/// A value that starts with `^` is a regular expression. Other values are exact text.
fn pattern(value: &str, ignore_case: bool) -> Option<Regex> {
    if value.starts_with('^') {
        whole(value, ignore_case)
    } else {
        whole(&regex::escape(value), ignore_case)
    }
}

/// A regular expression that must match the whole text, as `std::regex_match` of upstream.
fn whole(expression: &str, ignore_case: bool) -> Option<Regex> {
    let flags = if ignore_case { "(?i)" } else { "" };
    Regex::new(&format!("{flags}^(?:{expression})$")).ok()
}

impl Player {
    /// True when the window class and the program are those of this player.
    pub fn owns(&self, window: &Window) -> bool {
        self.windows.iter().any(|r| r.is_match(&window.class))
            && self
                .executables
                .iter()
                .any(|r| r.is_match(&window.executable))
    }

    // [impl->REQ-PLAYER-DATA]
    /// The media title in a window of this player. The first group that is not empty is the title.
    /// A match without such a group is a window of the player without media.
    pub fn media_title(&self, window: &Window) -> Option<String> {
        if !self.owns(window) {
            return None;
        }
        let groups = self.title_format.captures(&window.title)?;
        let title = groups.iter().skip(1).flatten().find(|g| !g.is_empty())?;
        Some(title.as_str().trim().to_owned())
    }
}

/// The media in the windows, in the order of the windows.
pub fn media(players: &[Player], windows: &[Window]) -> Vec<Media> {
    windows
        .iter()
        .filter_map(|window| {
            players.iter().find_map(|player| {
                let title = player.media_title(window)?;
                Some(Media {
                    player: player.name.clone(),
                    title,
                    window: window.handle,
                })
            })
        })
        .collect()
}

// [impl->REQ-PLAYER-DETECT]
/// The visible top-level windows of the desktop.
#[cfg(windows)]
pub fn windows() -> Vec<Window> {
    use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
        QueryFullProcessImageNameW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible,
    };
    use windows_sys::core::BOOL;

    fn text(buffer: &[u16], length: usize) -> String {
        String::from_utf16_lossy(&buffer[..length.min(buffer.len())])
    }

    // SAFETY: each call gets a valid buffer and its length. The process handle is closed.
    unsafe fn executable(window: HWND) -> String {
        let mut id = 0;
        unsafe { GetWindowThreadProcessId(window, &mut id) };
        let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id) };
        if process.is_null() {
            return String::new();
        }
        let mut buffer = [0u16; 1024];
        let mut length = buffer.len() as u32;
        let ok = unsafe {
            QueryFullProcessImageNameW(
                process,
                PROCESS_NAME_WIN32,
                buffer.as_mut_ptr(),
                &mut length,
            )
        };
        unsafe { CloseHandle(process) };
        if ok == 0 {
            return String::new();
        }
        let path = text(&buffer, length as usize);
        Path::new(&path)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    unsafe extern "system" fn visit(window: HWND, list: LPARAM) -> BOOL {
        // SAFETY: `list` is the vector that `windows` gives to `EnumWindows`.
        let list = unsafe { &mut *(list as *mut Vec<Window>) };
        if unsafe { IsWindowVisible(window) } == 0 {
            return 1;
        }
        let mut buffer = [0u16; 512];
        let length = unsafe { GetWindowTextW(window, buffer.as_mut_ptr(), buffer.len() as i32) };
        if length <= 0 {
            return 1;
        }
        let title = text(&buffer, length as usize);
        let length = unsafe { GetClassNameW(window, buffer.as_mut_ptr(), buffer.len() as i32) };
        list.push(Window {
            class: text(&buffer, length.max(0) as usize),
            executable: unsafe { executable(window) },
            title,
            handle: window as usize,
        });
        1
    }

    let mut list: Vec<Window> = Vec::new();
    // SAFETY: `visit` uses the pointer only during this call.
    unsafe { EnumWindows(Some(visit), &mut list as *mut Vec<Window> as LPARAM) };
    list
}

/// Other systems need a different method. They have no detection yet.
#[cfg(not(windows))]
pub fn windows() -> Vec<Window> {
    Vec::new()
}

/// The media that plays, and the anime of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Playing {
    pub media: Media,
    /// The anime id is 0 when the title is not recognized.
    pub found: Match,
    /// Unix time in seconds of the first detection.
    pub started: i64,
    /// True after the list update, or after the user cancels it.
    pub done: bool,
}

// [impl->REQ-NOW-PLAYING-TRACK]
/// The media after a detection. The current media stays while a player has it. Else the first
/// media is new, and the recognizer finds its anime.
pub fn follow(
    current: Option<Playing>,
    found: &[Media],
    recognizer: &Recognizer,
    now: i64,
) -> Option<Playing> {
    if let Some(current) = current.filter(|c| found.contains(&c.media)) {
        return Some(current);
    }
    let media = found.first()?.clone();
    let parsed = recognizer.parse(Path::new(&media.title));
    Some(Playing {
        found: recognizer.identify(&parsed),
        media,
        started: now,
        done: false,
    })
}

impl Playing {
    // [impl->REQ-NOW-PLAYING-TRACK]
    /// The episode for the list update, if the rules of v1 `IsUpdateAllowed` permit an update.
    pub fn episode(&self, data: &Data) -> Option<i32> {
        let anime = data.anime.get(&self.found.anime_id)?;
        let entry = data
            .entries
            .get(&anime.id)
            .filter(|e| e.status != ListStatus::NotInList)?;
        if entry.status == ListStatus::Completed && !entry.rewatching {
            return None;
        }
        let total = anime.episode_count;
        let number = match self.found.episodes {
            Some((_, last)) => last,
            None if total == 1 => 1,
            None => return None,
        };
        let watched = entry.watched_episodes;
        let valid = number >= 0
            && (total <= 0 || number <= total)
            && (number > watched || (number == watched && total == 1));
        valid.then_some(number)
    }

    /// The seconds to the list update.
    pub fn remaining(&self, delay: i64, now: i64) -> i64 {
        (self.started + delay - now).max(0)
    }

    /// The episode to set as watched now, if the update is due.
    pub fn due(&self, data: &Data, delay: i64, now: i64) -> Option<i32> {
        if self.done || self.remaining(delay, now) > 0 {
            return None;
        }
        self.episode(data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Anime, ListEntry, Rating, Service};

    fn window(class: &str, executable: &str, title: &str) -> Window {
        Window {
            class: class.into(),
            executable: executable.into(),
            title: title.into(),
            handle: 0,
        }
    }

    // [unit->REQ-PLAYER-DATA]
    #[test]
    fn reads_the_players_and_the_titles() {
        let players = players();
        let names: Vec<&str> = players.iter().map(|p| p.name.as_str()).collect();
        assert!(names.contains(&"mpv") && names.contains(&"MPC-HC"));
        // Web browsers need the address of the page.
        assert!(!names.contains(&"Google Chrome"));
        // A player with only `open_files` has no title format.
        assert!(!names.contains(&"5KPlayer"));

        let found = media(
            &players,
            &[
                window("Notepad", "notepad", "file.txt - Notepad"),
                window("mpv", "mpv", "No file - mpv"),
                Window {
                    handle: 5,
                    ..window("mpv", "mpv", "[Group] Alpha - 03 [1080p].mkv - mpv")
                },
                // The regular expression of the executable, and the case of the name.
                window("MediaPlayerClassicW", "MPC-HC64_nvo", "Beta - 01.mkv"),
                window("MediaPlayerClassicW", "mpc-hc64", "MPC-HC"),
                // The regular expression of the window class.
                window(
                    "Qt5151QWindowIcon",
                    "vlc",
                    "Gamma 02.mp4 - VLC media player",
                ),
                window("Qt5151QWindowIcon", "vlc", "VLC media player"),
            ],
        );
        let titles: Vec<&str> = found.iter().map(|m| m.title.as_str()).collect();
        assert_eq!(
            titles,
            [
                "[Group] Alpha - 03 [1080p].mkv",
                "Beta - 01.mkv",
                "Gamma 02.mp4"
            ]
        );
        assert_eq!(found[0].player, "mpv");
        // The media carries its player window, for the splash.
        assert_eq!(found[0].window, 5);
    }

    fn data(watched: i32, status: ListStatus) -> Data {
        let mut data = Data::empty(Service::AniList, Rating::AniList10);
        let anime = Anime {
            id: 7,
            romaji: "Alpha".into(),
            episode_count: 12,
            ..Default::default()
        };
        data.anime.insert(7, anime);
        let entry = ListEntry {
            anime_id: 7,
            status,
            watched_episodes: watched,
            ..Default::default()
        };
        data.entries.insert(7, entry);
        data
    }

    fn media_of(title: &str) -> Media {
        Media {
            player: "mpv".into(),
            title: title.into(),
            window: 0,
        }
    }

    // [unit->REQ-NOW-PLAYING-TRACK]
    #[test]
    fn recognizes_the_media_and_updates_after_the_delay() {
        let data = data(2, ListStatus::Watching);
        let recognizer = Recognizer::new(&data);
        let alpha = media_of("[Group] Alpha - 03 [1080p].mkv");
        let other = media_of("Unknown Show - 05.mkv");

        let playing = follow(None, std::slice::from_ref(&alpha), &recognizer, 100).unwrap();
        assert_eq!((playing.found.anime_id, playing.started), (7, 100));
        assert_eq!(playing.due(&data, 120, 219), None);
        assert_eq!(playing.remaining(120, 219), 1);
        assert_eq!(playing.due(&data, 120, 220), Some(3));
        let done = Playing {
            done: true,
            ..playing.clone()
        };
        assert_eq!(done.due(&data, 120, 500), None);

        // The current media stays while a player has it.
        let kept = follow(
            Some(playing.clone()),
            &[other.clone(), alpha],
            &recognizer,
            150,
        );
        assert_eq!(kept.as_ref(), Some(&playing));
        let changed = follow(Some(playing), &[other], &recognizer, 160).unwrap();
        assert_eq!((changed.found.anime_id, changed.started), (0, 160));
        assert_eq!(changed.episode(&data), None);
        assert_eq!(follow(Some(changed), &[], &recognizer, 170), None);
    }

    // [unit->REQ-NOW-PLAYING-TRACK]
    #[test]
    fn follows_the_update_rules_of_v1() {
        let playing = |episodes| Playing {
            media: Media::default(),
            found: Match {
                anime_id: 7,
                title: "Alpha".into(),
                episodes,
            },
            started: 0,
            done: false,
        };
        let watching = data(2, ListStatus::Watching);
        assert_eq!(playing(Some((3, 3))).episode(&watching), Some(3));
        assert_eq!(playing(Some((3, 4))).episode(&watching), Some(4));
        // An old episode, an episode after the last one, and no episode number.
        assert_eq!(playing(Some((2, 2))).episode(&watching), None);
        assert_eq!(playing(Some((13, 13))).episode(&watching), None);
        assert_eq!(playing(None).episode(&watching), None);
        // A completed anime, unless the user watches it again.
        let mut completed = data(0, ListStatus::Completed);
        assert_eq!(playing(Some((1, 1))).episode(&completed), None);
        completed.entries.get_mut(&7).unwrap().rewatching = true;
        assert_eq!(playing(Some((1, 1))).episode(&completed), Some(1));
        // An anime that is not in the list.
        let mut absent = data(0, ListStatus::Watching);
        absent.entries.clear();
        assert_eq!(playing(Some((1, 1))).episode(&absent), None);
        // A movie has one episode.
        let mut movie = data(0, ListStatus::Planning);
        movie.anime.get_mut(&7).unwrap().episode_count = 1;
        assert_eq!(playing(None).episode(&movie), Some(1));
    }
}

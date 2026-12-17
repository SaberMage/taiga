//! Reader for the v1 data folder. It never writes. Source: upstream `compat/`.

use std::fs;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use chrono::{Local, NaiveDateTime, TimeZone};
use roxmltree::{Document, Node};

use crate::feed::{self, filter::Archive};
use crate::{
    AiringStatus, Anime, AnimeType, Behavior, Data, FuzzyDate, ListEntry, ListStatus, Rating,
    Service, TitleLanguage, Watched,
};

/// The data folder: `TAIGA_DATA`, or the folder of the installed Taiga v1.
pub fn default_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("TAIGA_DATA") {
        return Some(dir.into());
    }
    let roaming = PathBuf::from(std::env::var_os("APPDATA")?);
    Some(roaming.join("Taiga").join("data"))
}

// [impl->REQ-DATA-V1] [impl->REQ-HAZARD-V1-READONLY]
/// Loads the anime, the list of the active account, and the library folders.
pub fn load(dir: &Path) -> Result<Data, String> {
    let settings = read(&dir.join("settings.xml"))?;
    let settings = parse(&settings, "settings.xml")?;
    let find = |path: &[&str]| {
        path.iter()
            .try_fold(settings.root_element(), |node, name| child(node, name))
    };

    let service_name = attribute(find(&["account", "update"]), "activeservice");
    let login = find(&["account", service_name]);
    let username = attribute(login, "username");
    if username.is_empty() {
        return Err("settings.xml has no active account".into());
    }
    let (service, rating) = match (service_name, attribute(login, "ratingsystem")) {
        ("anilist", "POINT_100") => (Service::AniList, Rating::AniList100),
        ("anilist", "POINT_10_DECIMAL") => (Service::AniList, Rating::AniList10Decimal),
        ("anilist", "POINT_5") => (Service::AniList, Rating::AniList5),
        ("anilist", "POINT_3") => (Service::AniList, Rating::AniList3),
        ("anilist", _) => (Service::AniList, Rating::AniList10),
        ("kitsu", "simple") => (Service::Kitsu, Rating::KitsuSimple),
        ("kitsu", "advanced") => (Service::Kitsu, Rating::KitsuAdvanced),
        ("kitsu", _) => (Service::Kitsu, Rating::KitsuRegular),
        ("myanimelist", _) => (Service::MyAnimeList, Rating::MyAnimeList),
        _ => {
            return Err(format!(
                "settings.xml has an unknown service: {service_name}"
            ));
        }
    };
    let mut data = Data::empty(service, rating);
    data.account = username.into();

    data.title_language = match attribute(find(&["program", "list", "action"]), "titlelang") {
        "english" => TitleLanguage::English,
        "native" => TitleLanguage::Native,
        _ => TitleLanguage::Romaji,
    };
    let update = find(&["account", "update"]);
    let general = find(&["program", "general"]);
    let defaults = Behavior::default();
    data.behavior = Behavior {
        update_delay: attribute(update, "delay")
            .parse()
            .unwrap_or(defaults.update_delay),
        go_to_now_playing: attribute(update, "gotonowplaying") != "false",
        close_to_tray: attribute(general, "close") == "true",
    };
    data.poster_dir = dir.join("db").join("image");
    data.library_folders = find(&["anime", "folders"])
        .into_iter()
        .flat_map(|n| n.children())
        .filter_map(|n| n.attribute("folder"))
        .filter(|folder| !folder.is_empty())
        .map(PathBuf::from)
        .collect();
    // Without this file, the application cannot redirect episodes, but it can continue.
    let relations = dir.join("db").join("anime-relations.txt");
    data.relations = fs::read_to_string(relations).unwrap_or_default();

    let database = read(&dir.join("db").join("anime.xml"))?;
    data.anime = anime_elements(&parse(&database, "db/anime.xml")?)
        .filter_map(|node| read_anime(node, service_name))
        .map(|anime| (anime.id, anime))
        .collect();
    for item in find(&["anime", "items"])
        .into_iter()
        .flat_map(|n| n.children())
    {
        let id = attribute(Some(item), "id").parse().unwrap_or(0);
        if let Some(anime) = data.anime.get_mut(&id) {
            anime.user_titles = split(attribute(Some(item), "titles"), "; ");
        }
    }

    let list = dir
        .join("user")
        .join(format!("{username}@{service_name}"))
        .join("anime.xml");
    // The path contains the account name, so the message does not contain the path.
    let list = fs::read_to_string(list)
        .map_err(|e| format!("Cannot read the anime list of the {service_name} account: {e}"))?;
    data.entries = anime_elements(&parse(&clean(&list), "the anime list")?)
        .map(read_entry)
        .map(|entry| (entry.anime_id, entry))
        .collect();

    let history = dir
        .join("user")
        .join(format!("{username}@{service_name}"))
        .join("history.xml");
    // The history is not necessary. Without a file that is correct, it is empty.
    if let Ok(text) = fs::read_to_string(history) {
        data.v1_history = read_history(&clean(&text));
    }

    Ok(data)
}

// [impl->REQ-HISTORY-V1] [impl->REQ-HAZARD-V1-READONLY]
/// Reads `history/items`. The time is local time, `YYYY-MM-DD hh:mm:ss`. An item with a time that
/// is not valid is skipped.
fn read_history(text: &str) -> Vec<Watched> {
    let Ok(document) = Document::parse(text) else {
        return Vec::new();
    };
    let items = child(document.root_element(), "items");
    items
        .into_iter()
        .flat_map(|n| n.children())
        .filter(|n| n.has_tag_name("item"))
        .filter_map(|item| {
            let time =
                NaiveDateTime::parse_from_str(attribute(Some(item), "time"), "%Y-%m-%d %H:%M:%S")
                    .ok()?;
            Some(Watched {
                anime_id: attribute(Some(item), "anime_id").parse().ok()?,
                episode: attribute(Some(item), "episode").parse().ok()?,
                time: Local.from_local_datetime(&time).earliest()?.timestamp(),
            })
        })
        .collect()
}

/// Reads the AniList access token. The caller must not save it or show it.
pub fn anilist_token(dir: &Path) -> Result<String, String> {
    let settings = read(&dir.join("settings.xml"))?;
    let settings = parse(&settings, "settings.xml")?;
    let account = child(settings.root_element(), "account").and_then(|n| child(n, "anilist"));
    match attribute(account, "token") {
        "" => Err("There is no AniList authorization. Authorize the account in Taiga v1.".into()),
        token => Ok(token.into()),
    }
}

// [impl->REQ-FEED-FILTER] [impl->REQ-HAZARD-V1-READONLY]
/// Reads the torrent settings and filters. Without the `rss` element, the v1 defaults apply.
pub fn torrent_settings(dir: &Path) -> Result<feed::Settings, String> {
    let settings = read(&dir.join("settings.xml"))?;
    let settings = parse(&settings, "settings.xml")?;
    let torrent = child(settings.root_element(), "rss").and_then(|n| child(n, "torrent"));
    Ok(torrent.map(feed::read_settings).unwrap_or_default())
}

// [impl->REQ-FEED-ARCHIVE] [impl->REQ-HAZARD-V1-READONLY]
/// Reads the archive of the downloaded torrents, `feed/history.xml`. Without the file, it is empty.
pub fn feed_archive(dir: &Path) -> Result<Archive, String> {
    let path = dir.join("feed").join("history.xml");
    if !path.exists() {
        return Ok(Archive::default());
    }
    Archive::parse(&read(&path)?)
}

fn read(path: &Path) -> Result<String, String> {
    fs::read_to_string(path)
        .map(|text| clean(&text))
        .map_err(|e| format!("Cannot read {}: {e}", path.display()))
}

fn parse<'a>(text: &'a str, name: &str) -> Result<Document<'a>, String> {
    Document::parse(text).map_err(|e| format!("Cannot parse {name}: {e}"))
}

// [impl->REQ-HAZARD-V1-XML]
/// Removes the `<meta>` element before the root element, and references to control characters.
fn clean(text: &str) -> String {
    let mut text = text.trim_start_matches('\u{feff}').to_owned();
    if let (Some(start), Some(end)) = (text.find("<meta>"), text.find("</meta>"))
        && start < end
    {
        text.replace_range(start..end + "</meta>".len(), "");
    }

    let mut result = String::with_capacity(text.len());
    let mut rest = text.as_str();
    while let Some(start) = rest.find("&#") {
        result.push_str(&rest[..start]);
        rest = &rest[start..];
        let end = rest.find(';').map_or(2, |i| i + 1);
        let code = rest[2..end].trim_end_matches(';');
        let code = match code.strip_prefix('x') {
            Some(hex) => u32::from_str_radix(hex, 16),
            None => code.parse(),
        };
        if !matches!(code, Ok(0..=8 | 0xB | 0xC | 0xE..=0x1F)) {
            result.push_str(&rest[..end]);
        }
        rest = &rest[end..];
    }
    result.push_str(rest);
    result
}

fn child<'a, 'd>(node: Node<'a, 'd>, name: &str) -> Option<Node<'a, 'd>> {
    node.children().find(|n| n.has_tag_name(name))
}

fn attribute<'a>(node: Option<Node<'a, '_>>, name: &str) -> &'a str {
    node.and_then(|n| n.attribute(name)).unwrap_or_default()
}

fn anime_elements<'a, 'd>(document: &'a Document<'d>) -> impl Iterator<Item = Node<'a, 'd>> {
    document
        .root_element()
        .children()
        .filter(|n| n.has_tag_name("anime"))
}

fn text(node: Node, name: &str) -> String {
    child(node, name)
        .and_then(|n| n.text())
        .unwrap_or_default()
        .into()
}

fn value<T: FromStr + Default>(node: Node, name: &str) -> T {
    text(node, name).trim().parse().unwrap_or_default()
}

fn split(text: &str, separator: &str) -> Vec<String> {
    text.split(separator)
        .filter(|s| !s.is_empty())
        .map(Into::into)
        .collect()
}

fn read_anime(node: Node, service: &str) -> Option<Anime> {
    let id = node
        .children()
        .find(|n| n.has_tag_name("id") && n.attribute("name") == Some(service))?
        .text()?
        .trim()
        .parse()
        .ok()
        .filter(|id| *id != 0)?;
    Some(Anime {
        id,
        romaji: text(node, "title"),
        english: text(node, "english"),
        japanese: text(node, "japanese"),
        synonyms: node
            .children()
            .filter(|n| n.has_tag_name("synonym"))
            .filter_map(|n| n.text().map(Into::into))
            .collect(),
        user_titles: Vec::new(),
        kind: AnimeType::from_disk(value(node, "type")),
        status: AiringStatus::from_disk(value(node, "status")),
        episode_count: value(node, "episode_count"),
        episode_length: value(node, "episode_length"),
        date_started: FuzzyDate::parse(&text(node, "date_start")),
        date_finished: FuzzyDate::parse(&text(node, "date_end")),
        image_url: text(node, "image"),
        genres: split(&text(node, "genres"), ", "),
        tags: split(&text(node, "tags"), ", "),
        producers: split(&text(node, "producers"), ", "),
        studios: split(&text(node, "studios"), ", "),
        score: value(node, "score"),
        synopsis: text(node, "synopsis"),
        last_aired_episode: value(node, "last_aired_episode"),
        next_episode_time: value(node, "next_episode_time"),
    })
}

fn read_entry(node: Node) -> ListEntry {
    ListEntry {
        id: value(node, "library_id"),
        anime_id: value(node, "id"),
        watched_episodes: value(node, "progress"),
        score: value(node, "score"),
        status: ListStatus::from_disk(value(node, "status")),
        rewatched_times: value(node, "rewatched_times"),
        rewatching: value::<i32>(node, "rewatching") != 0,
        date_started: FuzzyDate::parse(&text(node, "date_start")),
        date_completed: FuzzyDate::parse(&text(node, "date_end")),
        last_updated: value(node, "last_updated"),
        notes: text(node, "notes"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/data/v1");

    /// Copies the upstream fixture into the folder layout that v1 uses.
    fn data_folder() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let settings = fs::read_to_string(format!("{FIXTURE}/settings.xml")).unwrap();
        let cleaned = clean(&settings);
        let document = Document::parse(&cleaned).unwrap();
        let account = child(document.root_element(), "account").unwrap();
        let user = attribute(child(account, "myanimelist"), "username");
        let user_dir = dir.path().join("user").join(format!("{user}@myanimelist"));
        fs::create_dir_all(&user_dir).unwrap();
        fs::create_dir_all(dir.path().join("db")).unwrap();
        fs::create_dir_all(dir.path().join("feed")).unwrap();
        fs::write(dir.path().join("settings.xml"), &settings).unwrap();
        for (from, to) in [
            ("db/anime.xml", dir.path().join("db/anime.xml")),
            ("user/anime.xml", user_dir.join("anime.xml")),
            ("feed/history.xml", dir.path().join("feed/history.xml")),
            ("user/history.xml", user_dir.join("history.xml")),
        ] {
            fs::copy(format!("{FIXTURE}/{from}"), to).unwrap();
        }
        dir
    }

    fn snapshot(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
        let mut files = vec![];
        for item in fs::read_dir(dir).unwrap() {
            let path = item.unwrap().path();
            if path.is_dir() {
                files.extend(snapshot(&path));
            } else {
                files.push((path.clone(), fs::read(&path).unwrap()));
            }
        }
        files.sort();
        files
    }

    // [unit->REQ-DATA-V1] [unit->REQ-HAZARD-V1-XML] [unit->REQ-NOW-PLAYING-TRACK]
    #[test]
    fn loads_the_upstream_fixture() {
        // The fixture has the `<meta>` elements and the reference `&#03;`.
        let data = load(data_folder().path()).unwrap();
        assert_eq!(data.service, Service::MyAnimeList);
        assert_eq!(data.rating, Rating::MyAnimeList);
        assert_eq!(data.title_language, TitleLanguage::English);
        // The fixture sets the delay, and has no `gotonowplaying` and no `close`.
        let behavior = Behavior {
            update_delay: 90,
            ..Default::default()
        };
        assert_eq!(data.behavior, behavior);
        assert_eq!(
            data.library_folders,
            [PathBuf::from(r"D:\Anime"), PathBuf::from(r"E:\Anime")]
        );

        // The third anime has no id on the active service.
        assert_eq!(data.anime.keys().copied().collect::<Vec<_>>(), [1, 5114]);
        let anime = &data.anime[&5114];
        assert_eq!(anime.romaji, "Fullmetal Alchemist: Brotherhood");
        assert_eq!(anime.japanese, "鋼の錬金術師 FULLMETAL ALCHEMIST");
        assert_eq!(anime.synonyms.len(), 2);
        assert_eq!(anime.user_titles, ["Hagane", "FMA"]);
        assert_eq!(anime.kind, AnimeType::Tv);
        assert_eq!(anime.status, AiringStatus::Finished);
        assert_eq!(anime.genres, ["Action", "Adventure", "Drama"]);
        assert_eq!(anime.tags, ["Military", "Shounen"]);
        assert_eq!(anime.date_started, FuzzyDate::new(2009, 4, 5));
        assert_eq!(anime.score, 9.1);

        let entry = &data.entries[&5114];
        assert_eq!(entry.status, ListStatus::Completed);
        assert_eq!((entry.watched_episodes, entry.score), (64, 100));
        assert_eq!((entry.id, entry.rewatching), (123_456_789, false));
        assert_eq!(entry.notes, "Best & brightest");
        assert_eq!(data.entries[&1].date_started, FuzzyDate::new(2024, 5, 0));
        assert_eq!(data.entries[&1].last_updated, 0);
    }

    // [unit->REQ-FEED-FILTER] [unit->REQ-FEED-ARCHIVE]
    #[test]
    fn reads_the_torrent_settings_and_the_archive() {
        let dir = data_folder();
        let settings = torrent_settings(dir.path()).unwrap();
        assert!(
            settings
                .source
                .starts_with("https://www.tokyotosho.info/rss.php")
        );
        assert_eq!(
            settings.search,
            "https://nyaa.si/?page=rss&c=1_2&f=0&q=%title%"
        );
        assert_eq!(settings.download_path, r"D:\Downloads\");
        assert!(settings.auto_set_folder && settings.auto_create_folder);
        assert!(!settings.use_magnet);
        assert_eq!(
            settings.application,
            r"C:\Program Files\qBittorrent\qbittorrent.exe"
        );
        assert_eq!((settings.filters.len(), settings.archive_max), (10, 1000));
        assert_eq!(settings.filters[6].anime, [159559]);

        let archive = feed_archive(dir.path()).unwrap();
        assert!(archive.contains("[HorribleSubs] Kiznaiver - 05 [720p].mkv"));
        let empty = tempfile::tempdir().unwrap();
        assert_eq!(feed_archive(empty.path()).unwrap(), Archive::default());
        assert_eq!(torrent_settings(empty.path()).map(|_| ()).ok(), None);
    }

    // [unit->REQ-HAZARD-V1-READONLY]
    #[test]
    fn load_changes_no_file() {
        let dir = data_folder();
        let before = snapshot(dir.path());
        load(dir.path()).unwrap();
        torrent_settings(dir.path()).unwrap();
        feed_archive(dir.path()).unwrap();
        assert_eq!(before, snapshot(dir.path()));
    }

    // [unit->REQ-HAZARD-V1-XML]
    #[test]
    fn cleans_only_illegal_references() {
        assert_eq!(
            clean("a&#03;b&#x1F;c&#10;d&#233;e&#x;f&#"),
            "abc&#10;d&#233;e&#x;f&#"
        );
    }

    // [unit->REQ-HISTORY-V1]
    #[test]
    fn reads_the_history_and_skips_a_time_that_is_not_valid() {
        let data = load(data_folder().path()).unwrap();
        let local = |w: &Watched| {
            let time = Local.timestamp_opt(w.time, 0).unwrap();
            (
                w.anime_id,
                w.episode,
                time.format("%Y-%m-%d %H:%M:%S").to_string(),
            )
        };
        let items: Vec<_> = data.v1_history.iter().map(local).collect();
        assert_eq!(
            items,
            [
                (5114, 63, "2023-03-03 21:30:00".to_owned()),
                (5114, 64, "2023-03-04 22:00:15".to_owned()),
            ]
        );
        assert!(read_history("not xml").is_empty());
    }

    #[test]
    fn reports_a_missing_folder() {
        let error = load(Path::new("no-such-folder")).unwrap_err();
        assert!(error.contains("settings.xml"));
    }
}

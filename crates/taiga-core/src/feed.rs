//! The torrent feeds of Nyaa and TokyoTosho: the reader. See `docs/plans/M8-TORRENTS-PLAN.md`.

pub mod download;
pub mod filter;

use std::time::Duration;

use anitomy_ng::{ElementKind, Options};

use crate::recognition::{self, Episodes, Recognizer};
use filter::Filter;

/// The v1 settings of the torrents: `rss/torrent` in `settings.xml`.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// The feed of the new torrents.
    pub source: String,
    /// The search feed. `%title%` is the title of the anime.
    pub search: String,
    /// The folder for the downloads when the anime has no folder.
    pub download_path: String,
    /// Give qBittorrent a folder for the download.
    pub auto_set_folder: bool,
    /// The folder is the folder of the anime in the library, if it has one.
    pub auto_use_folder: bool,
    /// Else the folder is a new folder with the title of the anime in `download_path`.
    pub auto_create_folder: bool,
    pub use_magnet: bool,
    /// The path of qBittorrent.
    pub application: String,
    pub filters_enabled: bool,
    pub archive_max: usize,
    pub filters: Vec<Filter>,
}

impl Default for Settings {
    /// The v1 default values.
    fn default() -> Self {
        Self {
            source: "https://www.tokyotosho.info/rss.php?filter=1,11&zwnj=0".into(),
            search: "https://nyaa.si/?page=rss&c=1_2&f=0&q=%title%".into(),
            download_path: String::new(),
            auto_set_folder: true,
            auto_use_folder: true,
            auto_create_folder: false,
            use_magnet: false,
            application: String::new(),
            filters_enabled: true,
            archive_max: 1000,
            filters: Vec::new(),
        }
    }
}

// [impl->REQ-FEED-FILTER]
/// Reads the `<torrent>` element of v1 `rss`. A missing value keeps its default.
pub fn read_settings(torrent: roxmltree::Node) -> Settings {
    let mut settings = Settings::default();
    let child = |name| torrent.children().find(|n| n.has_tag_name(name));
    let attr = |name, attr| child(name).and_then(|n: roxmltree::Node| n.attribute(attr));
    let flag = |value: Option<&str>, default| value.map_or(default, |v| v == "true");
    if let Some(v) = attr("source", "address") {
        settings.source = v.into();
    }
    if let Some(v) = attr("search", "address") {
        settings.search = v.into();
    }
    if let Some(v) = attr("options", "downloadpath") {
        settings.download_path = v.into();
    }
    settings.auto_set_folder = flag(attr("options", "autosetfolder"), settings.auto_set_folder);
    settings.auto_use_folder = flag(attr("options", "autousefolder"), settings.auto_use_folder);
    settings.auto_create_folder = flag(
        attr("options", "autocreatefolder"),
        settings.auto_create_folder,
    );
    settings.use_magnet = flag(attr("options", "downloadusemagnet"), settings.use_magnet);
    if let Some(v) = attr("application", "path") {
        settings.application = v.into();
    }
    if let Some(node) = child("filter") {
        settings.filters_enabled = flag(node.attribute("enabled"), true);
        if let Some(max) = node
            .attribute("archive_maxcount")
            .and_then(|v| v.parse().ok())
        {
            settings.archive_max = max;
        }
        settings.filters = filter::read(node);
    }
    settings
}

/// One item of a feed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    /// The title in the feed. It is usually the name of the file or of the folder.
    pub title: String,
    /// The link to the `.torrent` file.
    pub link: String,
    pub magnet: String,
    /// The page of the item on the site.
    pub page: String,
    /// The size in bytes. 0 when the feed does not tell it.
    pub size: u64,
    /// Unix seconds. 0 when the feed does not tell it.
    pub date: i64,
    pub seeders: Option<u32>,
    pub leechers: Option<u32>,
    pub info_hash: String,

    /// From the title.
    pub anime_title: String,
    pub episodes: Option<Episodes>,
    pub group: String,
    pub resolution: String,
    pub version: String,
    /// 0 when the anime is unknown. `recognize` sets it.
    pub anime_id: i32,
}

impl Item {
    /// The last episode of the item, or 0.
    pub fn episode(&self) -> i32 {
        self.episodes.map_or(0, |e| e.1)
    }
}

// [impl->REQ-FEED-READ]
/// Reads an RSS feed of Nyaa or of TokyoTosho. The title of each item is parsed, but the anime is
/// not known before `recognize`.
pub fn parse(xml: &str) -> Result<Vec<Item>, String> {
    let doc = roxmltree::Document::parse(xml).map_err(|e| format!("The feed is not valid: {e}"))?;
    let channel = doc
        .root_element()
        .children()
        .find(|n| n.has_tag_name("channel"))
        .ok_or("The feed has no channel.")?;
    Ok(channel
        .children()
        .filter(|n| n.has_tag_name("item"))
        .map(|node| {
            let text = |name: &str| {
                node.children()
                    .find(|n| n.tag_name().name() == name)
                    .and_then(|n| n.text())
                    .unwrap_or_default()
                    .trim()
                    .to_owned()
            };
            let description = text("description");
            let link = text("link");
            let size = match text("size") {
                s if !s.is_empty() => s,
                // TokyoTosho puts it in the description: "Size: 495.59MB<br />".
                _ => after(&description, "Size: ", "<").to_owned(),
            };
            let mut item = Item {
                title: text("title"),
                magnet: match after(&description, "href=\"magnet:", "\"") {
                    "" if link.starts_with("magnet:") => link.clone(),
                    "" => String::new(),
                    rest => format!("magnet:{rest}"),
                },
                link: if link.starts_with("magnet:") {
                    String::new()
                } else {
                    link
                },
                page: text("guid"),
                size: parse_size(&size),
                date: chrono::DateTime::parse_from_rfc2822(&text("pubDate"))
                    .map_or(0, |d| d.timestamp()),
                seeders: text("seeders").parse().ok(),
                leechers: text("leechers").parse().ok(),
                info_hash: text("infoHash"),
                ..Item::default()
            };
            parse_title(&mut item);
            item
        })
        .collect())
}

/// The text between `start` and the next `end`, or "".
fn after<'a>(text: &'a str, start: &str, end: &str) -> &'a str {
    text.split_once(start)
        .map_or("", |(_, rest)| rest.split(end).next().unwrap_or_default())
}

fn parse_title(item: &mut Item) {
    let elements = anitomy_ng::parse(&item.title, Options::default());
    let parsed = recognition::parse_elements(&elements, true);
    let find = |kind| {
        recognition::find(&elements, kind)
            .unwrap_or_default()
            .to_owned()
    };
    item.anime_title = parsed.title;
    item.episodes = parsed.episodes;
    item.group = find(ElementKind::ReleaseGroup);
    item.resolution = find(ElementKind::VideoResolution);
    item.version = find(ElementKind::ReleaseVersion);
}

/// "6.6 GiB", "495.59MB", or "1 GiB" in bytes. A kilobyte is 1024 bytes, as in v1.
pub fn parse_size(text: &str) -> u64 {
    let text = text.trim();
    let end = text
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(text.len());
    let number: f64 = text[..end].parse().unwrap_or(0.0);
    let unit = text[end..].trim().to_ascii_uppercase();
    let power = match unit.chars().next() {
        Some('K') => 1,
        Some('M') => 2,
        Some('G') => 3,
        Some('T') => 4,
        _ => 0,
    };
    (number * 1024f64.powi(power)) as u64
}

// [impl->REQ-FEED-READ]
/// Finds the anime of each item with the recognizer of the library.
pub fn recognize(items: &mut [Item], recognizer: &Recognizer) {
    for item in items {
        let elements = anitomy_ng::parse(&item.title, Options::default());
        let found = recognizer.identify(&recognition::parse_elements(&elements, true));
        item.anime_id = found.anime_id;
        item.episodes = found.episodes;
    }
}

/// Reads a feed from the web.
pub fn fetch(url: &str) -> Result<Vec<u8>, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(30)))
        .user_agent(concat!("taiga-rs/", env!("CARGO_PKG_VERSION")))
        .build()
        .into();
    agent
        .get(url)
        .call()
        .map_err(|e| format!("Cannot read {url}: {e}"))?
        .body_mut()
        .with_config()
        .limit(32 << 20)
        .read_to_vec()
        .map_err(|e| format!("Cannot read {url}: {e}"))
}

/// The URL of the search feed for a title. v1 replaces `%title%`.
pub fn search_url(template: &str, title: &str) -> String {
    template.replace("%title%", &crate::format::url_encode(title))
}

// [impl->REQ-SPLASH-NYAA]
/// The item of one episode of an anime, as `filter::apply` gave `states`. A selected item comes
/// before an item that no filter selects. A discarded item and a batch do not count.
pub fn find_episode(
    items: &[Item],
    states: &[filter::State],
    anime_id: i32,
    episode: i32,
) -> Option<usize> {
    let find = |selected: bool| {
        (0..items.len()).find(|&i| {
            let state = states.get(i).cloned().unwrap_or_default();
            items[i].anime_id == anime_id
                && items[i].episodes == Some((episode, episode))
                && match state {
                    filter::State::Selected(_) => true,
                    filter::State::None => !selected,
                    filter::State::Discarded(..) => false,
                }
        })
    };
    find(true).or_else(|| find(false))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> String {
        let path = format!(
            "{}/../../tests/data/feed/{name}",
            env!("CARGO_MANIFEST_DIR")
        );
        std::fs::read_to_string(path).unwrap()
    }

    // [unit->REQ-FEED-READ]
    #[test]
    fn reads_a_nyaa_feed() {
        let items = parse(&fixture("nyaa.xml")).unwrap();
        assert_eq!(items.len(), 6);
        let first = &items[0];
        assert!(
            first
                .title
                .starts_with("[Erai-raws] Sousou no Frieren 2nd Season")
        );
        assert_eq!(first.link, "https://nyaa.si/download/2160092.torrent");
        assert_eq!(first.page, "https://nyaa.si/view/2160092");
        assert_eq!(first.seeders, Some(39));
        assert_eq!(first.leechers, Some(3));
        assert_eq!(first.info_hash, "ef3e7ad1b12bdd9fc341691d8866cd1fa8374a4b");
        assert_eq!(first.size, (6.6 * 1024f64.powi(3)) as u64);
        assert!(first.date > 0);
        assert_eq!(first.group, "Erai-raws");
        assert_eq!(first.resolution, "1080p");
        assert!(first.magnet.is_empty());
    }

    // [unit->REQ-FEED-READ]
    #[test]
    fn reads_a_tokyotosho_feed() {
        let items = parse(&fixture("tokyotosho.xml")).unwrap();
        assert_eq!(items.len(), 8);
        let first = &items[1];
        assert_eq!(first.anime_title, "Tensei Shitara Ken Deshita II");
        assert_eq!(first.episodes, Some((12, 12)));
        assert_eq!(first.group, "Erai-raws");
        assert_eq!(first.resolution, "1080p");
        assert_eq!(first.link, "https://nyaa.si/download/2198062.torrent");
        assert!(first.magnet.starts_with("magnet:?xt=urn:btih:STBJ4GH4"));
        assert_eq!(first.size, (917.54 * 1024f64.powi(2)) as u64);
        assert_eq!(first.seeders, None);
        assert!(first.date > 0);
    }

    // [unit->REQ-FEED-READ]
    #[test]
    fn recognizes_the_anime_of_the_items() {
        let mut data = crate::Data::empty(crate::Service::AniList, crate::Rating::AniList10);
        let anime = crate::Anime {
            id: 5,
            romaji: "Tensei Shitara Ken Deshita II".into(),
            episode_count: 12,
            ..Default::default()
        };
        data.anime.insert(5, anime);
        let mut items = parse(&fixture("tokyotosho.xml")).unwrap();
        recognize(&mut items, &Recognizer::new(&data));
        let ids: Vec<i32> = items.iter().map(|i| i.anime_id).collect();
        assert_eq!(ids, [0, 5, 5, 0, 0, 0, 0, 0]);
        assert_eq!(items[2].episode(), 12);
    }

    #[test]
    fn rejects_a_page_that_is_not_a_feed() {
        assert!(parse("<html><body/></html>").is_err());
        assert!(parse("not xml").is_err());
    }

    #[test]
    fn reads_sizes() {
        assert_eq!(parse_size("1 GiB"), 1 << 30);
        assert_eq!(parse_size("1.5KB"), 1536);
        assert_eq!(parse_size("12 B"), 12);
        assert_eq!(parse_size(""), 0);
    }

    #[test]
    fn makes_the_search_url() {
        let template = "https://nyaa.si/?page=rss&c=1_2&f=0&q=%title%";
        assert_eq!(
            search_url(template, "Frieren: Beyond"),
            "https://nyaa.si/?page=rss&c=1_2&f=0&q=Frieren%3A%20Beyond"
        );
    }

    // [unit->REQ-SPLASH-NYAA]
    #[test]
    fn finds_the_item_of_the_next_episode() {
        use filter::{Discard, State};
        let item = |title: &str, anime_id| {
            let mut item = Item {
                title: title.into(),
                ..Item::default()
            };
            parse_title(&mut item);
            item.anime_id = anime_id;
            item
        };
        let items = [
            item("[A] Alpha - 01-12 (1080p)", 1),
            item("[B] Alpha - 04 (720p)", 1),
            item("[C] Alpha - 04 (1080p)", 1),
            item("[D] Alpha - 04 (480p)", 1),
            item("[E] Beta - 04 (1080p)", 2),
        ];
        let discarded = State::Discarded("x".into(), Discard::Default);
        let states = [
            State::Selected("all".into()),
            State::None,
            State::Selected("1080p".into()),
            discarded.clone(),
            State::Selected("1080p".into()),
        ];
        assert_eq!(find_episode(&items, &states, 1, 4), Some(2));
        let none = [
            State::None,
            State::None,
            discarded.clone(),
            discarded,
            State::None,
        ];
        assert_eq!(find_episode(&items, &none, 1, 4), Some(1));
        assert_eq!(find_episode(&items, &states, 1, 5), None);
        assert_eq!(find_episode(&items, &states, 3, 4), None);
    }

    /// Reads the real feeds with the v1 settings, list, and filters, and prints the result. It
    /// reads the v1 data folder and never writes to it. It downloads no torrent.
    /// Run it by hand: `cargo test -p taiga-core live_feeds -- --ignored --nocapture`
    #[test]
    #[ignore = "needs the data of an installed Taiga v1 and a connection to the feeds"]
    fn live_feeds() {
        let dir = crate::v1::default_dir().unwrap();
        let data = crate::v1::load(&dir).unwrap();
        let settings = crate::v1::torrent_settings(&dir).unwrap();
        let archive = crate::v1::feed_archive(&dir).unwrap_or_default();
        let recognizer = Recognizer::new(&data);
        let title = data
            .entries
            .values()
            .find(|e| e.status == crate::ListStatus::Watching)
            .and_then(|e| data.anime.get(&e.anime_id))
            .map(|a| data.title(a).to_owned())
            .unwrap();
        for url in [
            settings.source.clone(),
            search_url(&settings.search, &title),
        ] {
            let mut items = parse(&String::from_utf8_lossy(&fetch(&url).unwrap())).unwrap();
            recognize(&mut items, &recognizer);
            let states = filter::apply(&settings.filters, &items, &data, &archive);
            let known = items.iter().filter(|i| i.anime_id > 0).count();
            let selected = states
                .iter()
                .filter(|s| matches!(s, filter::State::Selected(_)))
                .count();
            println!(
                "{url}: {} items, {known} known, {selected} selected",
                items.len()
            );
            assert!(!items.is_empty(), "{url}");
        }
    }
}

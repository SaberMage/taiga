//! The v1 torrent filters and the archive. Source: Taiga v1 `track/feed_filter.cpp` (from its
//! behavior; the v1 code is not in this repository) and the v1 `settings.xml`.

use std::collections::HashSet;

use roxmltree::Node;

use super::{Item, parse_size};
use crate::Data;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Action {
    #[default]
    Discard,
    Select,
    Prefer,
}

/// What happens to an item that a filter discards.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Discard {
    /// The item shows, not checked. The user can check it.
    #[default]
    Default,
    /// The item shows, and the user cannot check it.
    Deactivate,
    /// The item does not show.
    Hide,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Condition {
    pub element: String,
    pub operator: String,
    pub value: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Filter {
    pub name: String,
    pub enabled: bool,
    pub action: Action,
    pub option: Discard,
    /// True for `match="all"`, false for `match="any"`.
    pub match_all: bool,
    /// The filter applies only to these anime. Empty for all anime.
    pub anime: Vec<i32>,
    pub conditions: Vec<Condition>,
}

/// The result of the filters for one item.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum State {
    /// No filter selects or discards the item. It is not checked.
    #[default]
    None,
    /// The item is checked. The text is the name of the filter.
    Selected(String),
    /// The item is not checked.
    Discarded(String, Discard),
}

impl State {
    pub fn is_discarded(&self) -> bool {
        matches!(self, Self::Discarded(..))
    }
}

/// The name of the "filter" of the items in the archive.
pub const ARCHIVE: &str = "Archive";

// [impl->REQ-FEED-FILTER]
/// Reads the `<filter>` element of v1 `rss/torrent`.
pub fn read(node: Node) -> Vec<Filter> {
    node.children()
        .filter(|n| n.has_tag_name("item"))
        .map(|item| {
            let attr = |name| item.attribute(name).unwrap_or_default();
            Filter {
                name: attr("name").into(),
                enabled: attr("enabled") != "false",
                action: match attr("action") {
                    "select" => Action::Select,
                    "prefer" => Action::Prefer,
                    _ => Action::Discard,
                },
                option: match attr("option") {
                    "deactivate" => Discard::Deactivate,
                    "hide" => Discard::Hide,
                    _ => Discard::Default,
                },
                match_all: attr("match") != "any",
                anime: item
                    .children()
                    .filter(|n| n.has_tag_name("anime"))
                    .filter_map(|n| n.attribute("id")?.parse().ok())
                    .collect(),
                conditions: item
                    .children()
                    .filter(|n| n.has_tag_name("condition"))
                    .map(|n| Condition {
                        element: n.attribute("element").unwrap_or_default().into(),
                        operator: n.attribute("operator").unwrap_or_default().into(),
                        value: n.attribute("value").unwrap_or_default().into(),
                    })
                    .collect(),
            }
        })
        .collect()
}

/// A value of an item for a condition: a number, or a text.
enum Value {
    Number(f64),
    Text(String),
}

fn element(item: &Item, data: &Data, element: &str) -> Option<Value> {
    use Value::*;
    let anime = data.anime.get(&item.anime_id);
    let entry = data.entries.get(&item.anime_id);
    let number = |n: i32| Some(Number(n.into()));
    match element {
        "meta_id" => number(item.anime_id),
        "meta_status" => number(anime.map_or(0, |a| a.status as i32)),
        "meta_type" => number(anime.map_or(0, |a| a.kind as i32)),
        "meta_episodes" => number(anime.map_or(0, |a| a.episode_count)),
        "user_status" => number(entry.map_or(0, |e| e.status as i32)),
        "episode_number" => number(item.episode()),
        "episode_version" => number(item.version.parse().unwrap_or(1)),
        "file_size" => Some(Number(item.size as f64)),
        "episode_title" => Some(Text(item.anime_title.clone())),
        "episode_group" => Some(Text(item.group.clone())),
        "episode_video_resolution" => Some(Text(item.resolution.clone())),
        "file_title" => Some(Text(item.title.clone())),
        "file_link" => Some(Text(item.link.clone())),
        _ => None,
    }
}

fn holds(condition: &Condition, item: &Item, data: &Data) -> bool {
    let Some(left) = element(item, data, &condition.element) else {
        return false;
    };
    let entry = data.entries.get(&item.anime_id);
    let anime = data.anime.get(&item.anime_id);
    let value = condition
        .value
        .replace(
            "%watched%",
            &entry.map_or(0, |e| e.watched_episodes).to_string(),
        )
        .replace("%total%", &anime.map_or(0, |a| a.episode_count).to_string());
    let op = condition.operator.as_str();
    match left {
        Value::Number(left) => {
            let right = if condition.element == "file_size" {
                parse_size(&value) as f64
            } else {
                value.trim().parse().unwrap_or(0.0)
            };
            match op {
                "equals" => left == right,
                "notequals" => left != right,
                "gt" => left > right,
                "ge" => left >= right,
                "lt" => left < right,
                "le" => left <= right,
                _ => false,
            }
        }
        Value::Text(left) => {
            let (left, right) = (left.to_lowercase(), value.to_lowercase());
            match op {
                "equals" => left == right,
                "notequals" => left != right,
                "beginswith" => left.starts_with(&right),
                "endswith" => left.ends_with(&right),
                "contains" => left.contains(&right),
                "notcontains" => !left.contains(&right),
                _ => false,
            }
        }
    }
}

impl Filter {
    /// True if the filter applies to the anime of the item and its conditions hold.
    fn matches(&self, item: &Item, data: &Data) -> bool {
        if !self.anime.is_empty() && !self.anime.contains(&item.anime_id) {
            return false;
        }
        let mut results = self.conditions.iter().map(|c| holds(c, item, data));
        if self.match_all {
            results.all(|r| r)
        } else {
            results.any(|r| r)
        }
    }
}

// [impl->REQ-FEED-FILTER] [impl->REQ-FEED-ARCHIVE]
/// The state of each item, as v1 does it:
///
/// 1. An item in the archive is discarded.
/// 2. Each discard filter discards the items that it matches. Each select filter selects the items
///    that it matches. A discarded item stays discarded.
/// 3. Each prefer filter: when it matches an item, it discards the other items of the same anime
///    and episode that it does not match.
pub fn apply(filters: &[Filter], items: &[Item], data: &Data, archive: &Archive) -> Vec<State> {
    let mut states: Vec<State> = items
        .iter()
        .map(|item| match archive.contains(&item.title) {
            true => State::Discarded(ARCHIVE.into(), Discard::Default),
            false => State::None,
        })
        .collect();
    let enabled = || filters.iter().filter(|f| f.enabled);

    for filter in enabled().filter(|f| f.action != Action::Prefer) {
        for (item, state) in items.iter().zip(&mut states) {
            if state.is_discarded() || !filter.matches(item, data) {
                continue;
            }
            *state = match filter.action {
                Action::Select => State::Selected(filter.name.clone()),
                _ => State::Discarded(filter.name.clone(), filter.option),
            };
        }
    }

    for filter in enabled().filter(|f| f.action == Action::Prefer) {
        let matched: Vec<bool> = items.iter().map(|i| filter.matches(i, data)).collect();
        for (i, item) in items.iter().enumerate() {
            if !matched[i] || states[i].is_discarded() {
                continue;
            }
            for (j, other) in items.iter().enumerate() {
                if !matched[j]
                    && !states[j].is_discarded()
                    && other.anime_id == item.anime_id
                    && other.episode() == item.episode()
                {
                    states[j] = State::Discarded(filter.name.clone(), filter.option);
                }
            }
        }
    }
    states
}

/// The titles of the items that the user downloaded. The newest title is last.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Archive {
    titles: Vec<String>,
    set: HashSet<String>,
}

impl Archive {
    pub fn contains(&self, title: &str) -> bool {
        self.set.contains(title)
    }

    /// Adds a title. The oldest titles go when there are more than `max`.
    pub fn add(&mut self, title: &str, max: usize) {
        if self.set.insert(title.into()) {
            self.titles.push(title.into());
        }
        while self.titles.len() > max {
            let old = self.titles.remove(0);
            self.set.remove(&old);
        }
    }

    // [impl->REQ-FEED-ARCHIVE]
    /// Reads `history.xml`: `<archive><item title="..."/></archive>`. In the v1 file, the newest
    /// title is first.
    pub fn parse(xml: &str) -> Result<Self, String> {
        let doc = roxmltree::Document::parse(xml).map_err(|e| format!("Bad archive: {e}"))?;
        let mut archive = Self::default();
        let titles: Vec<&str> = doc
            .root_element()
            .children()
            .filter(|n| n.has_tag_name("item"))
            .filter_map(|n| n.attribute("title"))
            .collect();
        for title in titles.into_iter().rev() {
            archive.add(title, usize::MAX);
        }
        Ok(archive)
    }

    /// The text of the archive, in the v1 format.
    pub fn to_xml(&self) -> String {
        let mut xml = String::from("<?xml version=\"1.0\"?>\n<archive>\n");
        for title in self.titles.iter().rev() {
            let title = title
                .replace('&', "&amp;")
                .replace('"', "&quot;")
                .replace('<', "&lt;")
                .replace('>', "&gt;");
            xml.push_str(&format!("\t<item title=\"{title}\" />\n"));
        }
        xml.push_str("</archive>\n");
        xml
    }

    /// Both archives: the titles of `other` come after the titles of `self`.
    pub fn merge(mut self, other: &Archive, max: usize) -> Self {
        for title in &other.titles {
            self.add(title, max);
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Anime, ListEntry, ListStatus, Rating, Service};

    const FILTERS: &str = r#"<filter>
        <item action="discard" match="all" option="default" enabled="true" name="Discard dropped">
            <condition element="user_status" operator="equals" value="4" />
        </item>
        <item action="discard" match="any" option="deactivate" enabled="true" name="Not in list">
            <condition element="user_status" operator="equals" value="0" />
        </item>
        <item action="discard" match="any" option="default" enabled="true" name="Watched">
            <condition element="episode_number" operator="le" value="%watched%" />
        </item>
        <item action="discard" match="all" option="hide" enabled="true" name="ESP">
            <condition element="episode_group" operator="endswith" value="Esp" />
        </item>
        <item action="prefer" match="any" option="default" enabled="true" name="New versions">
            <condition element="episode_version" operator="gt" value="1" />
        </item>
        <item action="prefer" match="any" option="default" enabled="true" name="Groups">
            <anime id="1" />
            <condition element="episode_group" operator="contains" value="Erai" />
        </item>
        <item action="select" match="all" option="default" enabled="true" name="1080p small">
            <condition element="episode_video_resolution" operator="equals" value="1080p" />
            <condition element="file_size" operator="lt" value="1 GiB" />
        </item>
        <item action="select" match="all" option="default" enabled="false" name="Off">
            <condition element="file_size" operator="gt" value="0" />
        </item>
    </filter>"#;

    fn filters() -> Vec<Filter> {
        read(roxmltree::Document::parse(FILTERS).unwrap().root_element())
    }

    fn data() -> Data {
        let mut data = Data::empty(Service::AniList, Rating::AniList10);
        for (id, status) in [(1, ListStatus::Watching), (2, ListStatus::Dropped)] {
            let anime = Anime {
                id,
                episode_count: 12,
                ..Default::default()
            };
            data.anime.insert(id, anime);
            let entry = ListEntry {
                anime_id: id,
                status,
                watched_episodes: 3,
                ..Default::default()
            };
            data.entries.insert(id, entry);
        }
        data
    }

    fn item(title: &str, anime_id: i32, episode: i32, group: &str, size: u64) -> Item {
        Item {
            title: title.into(),
            anime_id,
            episodes: Some((episode, episode)),
            group: group.into(),
            resolution: "1080p".into(),
            size,
            ..Default::default()
        }
    }

    fn names(states: &[State]) -> Vec<String> {
        states
            .iter()
            .map(|s| match s {
                State::None => "-".into(),
                State::Selected(name) => format!("+{name}"),
                State::Discarded(name, Discard::Default) => format!("x{name}"),
                State::Discarded(name, Discard::Deactivate) => format!("d{name}"),
                State::Discarded(name, Discard::Hide) => format!("h{name}"),
            })
            .collect()
    }

    // [unit->REQ-FEED-FILTER]
    #[test]
    fn reads_the_v1_filters() {
        let filters = filters();
        assert_eq!(filters.len(), 8);
        assert_eq!(filters[1].option, Discard::Deactivate);
        assert!(!filters[1].match_all);
        assert_eq!(filters[5].anime, [1]);
        assert_eq!(filters[6].action, Action::Select);
        assert_eq!(filters[6].conditions[1].value, "1 GiB");
        assert!(!filters[7].enabled);
    }

    // [unit->REQ-FEED-FILTER]
    #[test]
    fn applies_the_filters_as_v1() {
        const MIB: u64 = 1 << 20;
        let items = [
            item("dropped", 2, 5, "Erai-raws", 500 * MIB),
            item("not in list", 0, 5, "Erai-raws", 500 * MIB),
            item("watched", 1, 3, "Erai-raws", 500 * MIB),
            item("spanish", 1, 4, "SubsEsp", 500 * MIB),
            item("small", 1, 4, "Erai-raws", 500 * MIB),
            item("big", 1, 5, "Erai-raws", 2048 * MIB),
            item("other group", 1, 4, "Other", 500 * MIB),
        ];
        let states = apply(&filters(), &items, &data(), &Archive::default());
        assert_eq!(
            names(&states),
            [
                "xDiscard dropped",
                "dNot in list",
                "xWatched",
                "hESP",
                "+1080p small",
                "-",
                "xGroups"
            ]
        );
    }

    // [unit->REQ-FEED-FILTER]
    #[test]
    fn prefers_a_new_version() {
        let mut v2 = item("v2", 1, 4, "A", 0);
        v2.version = "2".into();
        let items = [item("v1", 1, 4, "A", 0), v2, item("next", 1, 5, "A", 0)];
        let states = apply(&filters(), &items, &data(), &Archive::default());
        assert_eq!(
            names(&states),
            ["xNew versions", "+1080p small", "+1080p small"]
        );
    }

    // [unit->REQ-FEED-ARCHIVE]
    #[test]
    fn discards_the_items_in_the_archive() {
        let mut archive = Archive::default();
        archive.add("small", 10);
        let items = [item("small", 1, 4, "Erai-raws", 1)];
        let states = apply(&filters(), &items, &data(), &archive);
        assert_eq!(names(&states), ["xArchive"]);
    }

    // [unit->REQ-FEED-ARCHIVE]
    #[test]
    fn reads_and_writes_the_v1_archive() {
        let xml = "<?xml version=\"1.0\"?>\n<archive>\n\t<item title=\"new &amp; &quot;x&quot;\" />\n\t<item title=\"old\" />\n</archive>\n";
        let mut archive = Archive::parse(xml).unwrap();
        assert!(archive.contains("new & \"x\""));
        assert_eq!(archive.to_xml(), xml);
        archive.add("newest", 2);
        assert!(!archive.contains("old"));
        assert!(archive.contains("newest"));
    }
}

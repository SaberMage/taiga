//! Rules of the anime list: airing status, progress, filter, and sort.
//! Source: upstream `media/anime_utils.cpp`, `media/anime_list_utils.cpp`, and
//! `gui/models/anime_list_proxy_model.cpp`.

use std::cmp::Ordering;
use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::{AiringStatus, Anime, AnimeType, Data, FuzzyDate, ListEntry, ListStatus};

// [impl->REQ-LIST-PROGRESS]
pub fn airing_status(anime: &Anime, today: FuzzyDate) -> AiringStatus {
    // A service is correct about the past. Its other data can be stale.
    if anime.status == AiringStatus::Finished {
        return AiringStatus::Finished;
    }
    let (start, end) = (anime.date_started, anime.date_finished);
    if !end.is_empty() && end < today {
        AiringStatus::Finished
    } else if !start.is_empty() && start <= today {
        AiringStatus::Airing
    } else {
        AiringStatus::NotYetAired
    }
}

/// The episode count, or a typical count for the number of known episodes. 0 is "no estimate".
pub(crate) fn estimate_episode_count(anime: &Anime, last_known: i32) -> i32 {
    match last_known {
        _ if anime.episode_count > 0 => anime.episode_count,
        ..12 => 12,
        12..24 => 26,
        24..50 => 52,
        _ => 0,
    }
}

/// Counts the weeks since the start of a TV series. 0 is "no estimate".
fn estimate_last_aired(anime: &Anime, today: FuzzyDate) -> i32 {
    let (Some(start), Some(today)) = (anime.date_started.exact(), today.exact()) else {
        return 0;
    };
    // The time of the broadcast is unknown, so one day is subtracted.
    let days = (today - start).num_days() - 1;
    if anime.kind != AnimeType::Tv || days < 0 {
        return 0;
    }
    let weeks = (days / 7) as i32;
    if anime.episode_count > 0 && weeks >= anime.episode_count {
        anime.episode_count
    } else if weeks < 13 {
        weeks + 1
    } else {
        0
    }
}

/// The number of the last aired episode, or an estimate.
pub fn last_episode(anime: &Anime, entry: &ListEntry, today: FuzzyDate) -> i32 {
    if airing_status(anime, today) == AiringStatus::Finished {
        return anime.episode_count;
    }
    entry
        .watched_episodes
        .max(anime.last_aired_episode)
        .max(estimate_last_aired(anime, today))
}

// [impl->REQ-LIST-PROGRESS]
pub fn progress_ratio(anime: &Anime, entry: &ListEntry, today: FuzzyDate) -> f32 {
    let watched = entry.watched_episodes;
    if watched <= 0 {
        return 0.0;
    }
    let last = last_episode(anime, entry, today);
    let total = estimate_episode_count(anime, last);
    if total > 0 {
        (watched as f32 / total as f32).min(1.0)
    } else {
        (0.8 * watched as f32 / last as f32).min(0.8)
    }
}

// [impl->REQ-LIST-PROGRESS-DETAIL]
/// The part of the bar for the aired episodes. Source: upstream v1 `GetProgressRatios`.
pub fn aired_ratio(anime: &Anime, entry: &ListEntry, today: FuzzyDate) -> f32 {
    let last = last_episode(anime, entry, today);
    match estimate_episode_count(anime, last) {
        _ if last <= 0 => 0.0,
        0 if last > entry.watched_episodes => 0.85,
        0 => 0.8,
        total => (last as f32 / total as f32).min(1.0),
    }
}

// [impl->REQ-LIST-PROGRESS-DETAIL]
/// The parts of the bar, from 0 to 1, for the episodes in the library folders. Source: upstream v1
/// `DrawProgressBar`. Without an episode count, the episodes use 80% of the bar.
pub fn available_spans(
    anime: &Anime,
    entry: &ListEntry,
    available: &BTreeSet<i32>,
    today: FuzzyDate,
) -> Vec<(f32, f32)> {
    let last = last_episode(anime, entry, today);
    let total = estimate_episode_count(anime, last);
    let count = total.max(last);
    if count <= 0 {
        return vec![];
    }
    let bar = if total > 0 { 1.0 } else { 0.8 };
    let width = bar / count as f32;
    available
        .range(1..=count)
        .map(|i| (width * (i - 1) as f32, (width * *i as f32).min(bar)))
        .collect()
}

// [impl->REQ-LIST-PROGRESS-DETAIL]
/// The tooltip of the progress bar: the missing episodes, and the aired episodes. Source: upstream
/// v1 `GetAvailableEpisodesTooltip`. `next` is the text of the next episode, if it is known.
pub fn availability(
    anime: &Anime,
    entry: &ListEntry,
    available: &BTreeSet<i32>,
    today: FuzzyDate,
    next: Option<String>,
) -> String {
    let aired = last_episode(anime, entry, today);
    let count = aired.max(available.last().copied().unwrap_or(0));
    let missing: Vec<i32> = (1..=count).filter(|i| !available.contains(i)).collect();
    let mut lines = vec![];
    if missing.len() == count as usize && count > 0 {
        lines.push("All episodes are missing".to_owned());
    } else if count > 0 && missing.is_empty() {
        lines.push("All episodes are in library folders".to_owned());
    } else if !missing.is_empty() {
        // 1, 3, 4, 5 becomes "#1, #3-5".
        let mut ranges: Vec<(i32, i32)> = vec![];
        for i in missing {
            match ranges.last_mut() {
                Some(range) if range.1 == i - 1 => range.1 = i,
                _ => ranges.push((i, i)),
            }
        }
        let ranges: Vec<String> = ranges
            .iter()
            .map(|(a, b)| match a == b {
                true => format!("#{a}"),
                false => format!("#{a}-{b}"),
            })
            .collect();
        lines.push(format!("Missing: {}", ranges.join(", ")));
    }
    if airing_status(anime, today) != AiringStatus::Finished {
        if let Some(next) = next {
            lines.push(next);
        } else if aired > entry.watched_episodes {
            lines.push(format!("Aired: #{aired} (estimated)"));
        }
    }
    lines.join("\n")
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Filter {
    /// `None` selects all the entries that are in the list.
    pub status: Option<ListStatus>,
    pub text: String,
}

impl Filter {
    // [impl->REQ-LIST-FILTER]
    fn accepts(&self, anime: &Anime, entry: &ListEntry) -> bool {
        let status_matches = match self.status {
            Some(status) => entry.status == status,
            None => entry.status != ListStatus::NotInList,
        };
        let text = self.text.trim().to_lowercase();
        status_matches
            && (text.is_empty()
                || [&anime.romaji, &anime.english, &anime.japanese]
                    .into_iter()
                    .chain(&anime.synonyms)
                    .any(|title| title.to_lowercase().contains(&text)))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Column {
    Title,
    Progress,
    Duration,
    Rewatches,
    Score,
    Average,
    Type,
    Season,
    Started,
    Completed,
    LastUpdated,
    Notes,
}

impl Column {
    pub const ALL: [Self; 12] = [
        Self::Title,
        Self::Progress,
        Self::Duration,
        Self::Rewatches,
        Self::Score,
        Self::Average,
        Self::Type,
        Self::Season,
        Self::Started,
        Self::Completed,
        Self::LastUpdated,
        Self::Notes,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Title => "Title",
            Self::Progress => "Progress",
            Self::Duration => "Duration",
            Self::Rewatches => "Rewatches",
            Self::Score => "Score",
            Self::Average => "Average",
            Self::Type => "Type",
            Self::Season => "Season",
            Self::Started => "Started",
            Self::Completed => "Completed",
            Self::LastUpdated => "Last updated",
            Self::Notes => "Notes",
        }
    }

    fn descending_first(self) -> bool {
        !matches!(self, Self::Title | Self::Type | Self::Notes)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SortKey {
    pub column: Column,
    pub descending: bool,
}

const BY_TITLE: SortKey = SortKey {
    column: Column::Title,
    descending: false,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sort {
    pub primary: SortKey,
    pub secondary: Option<SortKey>,
}

impl Default for Sort {
    fn default() -> Self {
        Self {
            primary: BY_TITLE,
            secondary: None,
        }
    }
}

impl Sort {
    // [impl->REQ-LIST-SORT]
    /// Selects a column. The previous column becomes the secondary sort. If the column is already
    /// the primary sort, the order reverses.
    pub fn select(&mut self, column: Column) {
        if self.primary.column == column {
            self.primary.descending = !self.primary.descending;
        } else {
            self.secondary = Some(self.primary);
            self.primary = SortKey {
                column,
                descending: column.descending_first(),
            };
        }
    }
}

type Row<'a> = (&'a Anime, &'a ListEntry);

fn compare(data: &Data, a: Row, b: Row, key: SortKey, today: FuzzyDate) -> Ordering {
    let title = |r: Row| data.title(r.0).to_lowercase();
    let progress = |r: Row| progress_ratio(r.0, r.1, today);
    let episodes = |r: Row| estimate_episode_count(r.0, last_episode(r.0, r.1, today));
    let order = match key.column {
        Column::Title => title(a).cmp(&title(b)),
        Column::Progress => progress(a)
            .total_cmp(&progress(b))
            .then_with(|| episodes(a).cmp(&episodes(b))),
        Column::Duration => a.0.episode_length.cmp(&b.0.episode_length),
        Column::Rewatches => a.1.rewatched_times.cmp(&b.1.rewatched_times),
        Column::Score => a.1.score.cmp(&b.1.score),
        Column::Average => a.0.score.total_cmp(&b.0.score),
        Column::Type => a.0.kind.cmp(&b.0.kind),
        Column::Season => a.0.date_started.cmp(&b.0.date_started),
        Column::Started => a.1.date_started.cmp(&b.1.date_started),
        Column::Completed => a.1.date_completed.cmp(&b.1.date_completed),
        Column::LastUpdated => a.1.last_updated.cmp(&b.1.last_updated),
        Column::Notes => a.1.notes.cmp(&b.1.notes),
    };
    if key.descending {
        order.reverse()
    } else {
        order
    }
}

// [impl->REQ-LIST-FILTER] [impl->REQ-LIST-SORT]
/// The ids of the list entries that the filter accepts, in sort order.
pub fn select(data: &Data, filter: &Filter, sort: &Sort, today: FuzzyDate) -> Vec<i32> {
    let mut rows: Vec<Row> = data
        .entries
        .values()
        .filter_map(|entry| Some((data.anime.get(&entry.anime_id)?, entry)))
        .filter(|(anime, entry)| filter.accepts(anime, entry))
        .collect();
    let keys = [Some(sort.primary), sort.secondary, Some(BY_TITLE)];
    rows.sort_by(|a, b| {
        keys.iter()
            .flatten()
            .map(|key| compare(data, *a, *b, *key, today))
            .find(|order| order.is_ne())
            .unwrap_or(Ordering::Equal)
    });
    rows.into_iter().map(|(anime, _)| anime.id).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Rating, Service};

    const TODAY: FuzzyDate = FuzzyDate {
        year: 2024,
        month: 6,
        day: 15,
    };

    // [unit->REQ-LIST-PROGRESS]
    #[test]
    fn progress_ratio_agrees_with_upstream_cases() {
        // Cases from upstream tests/media/anime_list_utils_test.cpp.
        for (episode_count, last_aired_episode, watched_episodes, ratio) in [
            (24, 0, 6, 0.25),
            (12, 0, 15, 1.0),
            (0, 0, 0, 0.0),
            (0, 0, 3, 0.25),
            (0, 0, 13, 0.5),
            (0, 0, 26, 0.5),
            (0, 20, 13, 0.5),
            (0, 100, 50, 0.4),
            (0, 0, 60, 0.8),
            (-1, 0, 3, 0.25),
        ] {
            let anime = Anime {
                episode_count,
                last_aired_episode,
                ..Default::default()
            };
            let entry = ListEntry {
                watched_episodes,
                ..Default::default()
            };
            assert_eq!(progress_ratio(&anime, &entry, TODAY), ratio);
        }
    }

    // [unit->REQ-LIST-PROGRESS-DETAIL]
    #[test]
    fn progress_details_agree_with_upstream_v1() {
        let anime = |episode_count, last_aired_episode| Anime {
            episode_count,
            last_aired_episode,
            status: AiringStatus::Airing,
            ..Default::default()
        };
        let entry = |watched_episodes| ListEntry {
            watched_episodes,
            ..Default::default()
        };
        assert_eq!(aired_ratio(&anime(12, 6), &entry(3), TODAY), 0.5);
        assert_eq!(aired_ratio(&anime(0, 60), &entry(3), TODAY), 0.85);
        assert_eq!(aired_ratio(&anime(0, 60), &entry(60), TODAY), 0.8);
        assert_eq!(aired_ratio(&anime(12, 0), &entry(0), TODAY), 0.0);

        let files = BTreeSet::from([1, 2, 4, 20]);
        let spans = available_spans(&anime(4, 4), &entry(0), &files, TODAY);
        assert_eq!(spans, [(0.0, 0.25), (0.25, 0.5), (0.75, 1.0)]);
        let spans = available_spans(&anime(0, 60), &entry(0), &BTreeSet::from([60]), TODAY);
        assert_eq!(spans.len(), 1);
        assert!((spans[0].1 - 0.8).abs() < 1e-6);

        let text = |a: &Anime, watched, files: &[i32], next: Option<&str>| {
            let files = files.iter().copied().collect();
            availability(a, &entry(watched), &files, TODAY, next.map(str::to_owned))
        };
        let next = Some("Episode #7 airing Monday 01:00");
        assert_eq!(
            text(&anime(12, 6), 2, &[1, 3, 4, 5], next),
            "Missing: #2, #6\nEpisode #7 airing Monday 01:00"
        );
        assert_eq!(
            text(&anime(12, 6), 2, &[], None),
            "All episodes are missing\nAired: #6 (estimated)"
        );
        assert_eq!(
            text(&anime(12, 2), 2, &[1, 2], None),
            "All episodes are in library folders"
        );
        let mut finished = anime(2, 0);
        finished.status = AiringStatus::Finished;
        assert_eq!(
            text(&finished, 0, &[1, 2], next),
            "All episodes are in library folders"
        );
    }

    // [unit->REQ-LIST-PROGRESS]
    #[test]
    fn airing_status_uses_dates_unless_finished() {
        let status = |status, start: &str, end: &str| {
            let anime = Anime {
                status,
                date_started: FuzzyDate::parse(start),
                date_finished: FuzzyDate::parse(end),
                ..Default::default()
            };
            airing_status(&anime, TODAY)
        };
        use AiringStatus::*;
        assert_eq!(status(Finished, "", ""), Finished);
        assert_eq!(status(Airing, "", ""), NotYetAired);
        assert_eq!(status(NotYetAired, "2024-06-15", ""), Airing);
        assert_eq!(status(Airing, "2024-01-01", "2024-06-14"), Finished);
        assert_eq!(status(Airing, "2024-06-16", ""), NotYetAired);
    }

    fn data() -> Data {
        let mut data = Data::empty(Service::MyAnimeList, Rating::MyAnimeList);
        for (id, romaji, english, status, score, watched_episodes) in [
            (1, "banana", "Yellow", ListStatus::Watching, 80, 1),
            (2, "Apple", "Red", ListStatus::Completed, 80, 3),
            (3, "cherry", "", ListStatus::Watching, 90, 2),
            (4, "Date", "", ListStatus::NotInList, 0, 0),
        ] {
            let anime = Anime {
                id,
                romaji: romaji.into(),
                english: english.into(),
                japanese: "日本語".into(),
                synonyms: vec![format!("syn{id}")],
                episode_count: 12,
                ..Default::default()
            };
            let entry = ListEntry {
                anime_id: id,
                status,
                score,
                watched_episodes,
                ..Default::default()
            };
            data.anime.insert(id, anime);
            data.entries.insert(id, entry);
        }
        data
    }

    // [unit->REQ-LIST-FILTER]
    #[test]
    fn filters_by_status_and_all_titles() {
        let data = data();
        let ids = |status, text: &str| {
            let filter = Filter {
                status,
                text: text.into(),
            };
            select(&data, &filter, &Sort::default(), TODAY)
        };
        assert_eq!(ids(None, ""), [2, 1, 3]);
        assert_eq!(ids(Some(ListStatus::Watching), ""), [1, 3]);
        assert_eq!(ids(None, " YELLOW "), [1]);
        assert_eq!(ids(None, "日本"), [2, 1, 3]);
        assert_eq!(ids(None, "syn3"), [3]);
        assert!(ids(Some(ListStatus::Completed), "banana").is_empty());
        assert_eq!(data.count(None), 3);
        assert_eq!(data.count(Some(ListStatus::Watching)), 2);
    }

    // [unit->REQ-LIST-SORT]
    #[test]
    fn previous_sort_orders_equal_items() {
        let data = data();
        let ids = |sort: &Sort| select(&data, &Filter::default(), sort, TODAY);
        let mut sort = Sort::default();

        sort.select(Column::Score);
        assert_eq!(ids(&sort), [3, 2, 1]); // 80 = 80: title ascending
        sort.select(Column::Score);
        assert_eq!(ids(&sort), [2, 1, 3]); // the reversed order keeps the title ascending

        sort = Sort::default();
        sort.select(Column::Title); // descending
        sort.select(Column::Score);
        assert_eq!(ids(&sort), [3, 1, 2]); // 80 = 80: title descending
        sort.select(Column::Progress);
        assert_eq!(ids(&sort), [2, 3, 1]);

        for column in Column::ALL {
            sort.select(column);
            assert_eq!(ids(&sort).len(), 3, "{column:?}");
        }
    }
}

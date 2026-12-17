//! The statistics of the anime list. Source: upstream v1 `taiga/stats.cpp`.

use crate::list::{estimate_episode_count, last_episode};
use crate::{Anime, AnimeType, Data, FuzzyDate, ListStatus};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stats {
    pub anime: usize,
    /// The watched episodes, with the rewatched episodes.
    pub episodes: i64,
    /// Seconds.
    pub spent_watching: i64,
    /// Seconds to watch the rest of each entry that is not completed and not dropped.
    pub planned: i64,
    /// 0 to 100. 0 when no entry has a score.
    pub mean_score: f32,
    pub score_deviation: f32,
    /// The number of entries for each 10 points: index 0 is 1 to 9, index 10 is 100.
    pub scores: [usize; 11],
}

/// Minutes of one episode. v1 `EstimateDuration`.
fn duration(anime: &Anime) -> i64 {
    let minutes = match anime.kind {
        _ if anime.episode_length > 0 => anime.episode_length,
        AnimeType::Movie => 90,
        AnimeType::Special => 12,
        AnimeType::Music => 5,
        _ => 24,
    };
    i64::from(minutes)
}

// [impl->REQ-STATS]
pub fn calculate(data: &Data, today: FuzzyDate) -> Stats {
    let mut stats = Stats::default();
    let mut scores = Vec::new();
    for entry in data.entries.values() {
        let anime = data.anime.get(&entry.anime_id).cloned().unwrap_or_default();
        stats.anime += 1;
        let watched = i64::from(entry.watched_episodes)
            + i64::from(entry.rewatched_times * anime.episode_count);
        stats.episodes += watched;
        stats.spent_watching += watched * duration(&anime) * 60;
        if !matches!(entry.status, ListStatus::Completed | ListStatus::Dropped) {
            let count = estimate_episode_count(&anime, last_episode(&anime, entry, today));
            let rest = i64::from(count - entry.watched_episodes).max(0);
            stats.planned += rest * duration(&anime) * 60;
        }
        if entry.score > 0 {
            scores.push(entry.score as f32);
            stats.scores[(entry.score / 10).clamp(0, 10) as usize] += 1;
        }
    }
    if !scores.is_empty() {
        let count = scores.len() as f32;
        stats.mean_score = scores.iter().sum::<f32>() / count;
        let squares: f32 = scores.iter().map(|s| (s - stats.mean_score).powi(2)).sum();
        stats.score_deviation = (squares / count).sqrt();
    }
    stats
}

/// For example `2 days 3 hours 5 minutes`, or `None`. v1 `ToDateString`.
pub fn duration_text(seconds: i64) -> String {
    let parts = [
        (seconds / 86400, "day"),
        (seconds / 3600 % 24, "hour"),
        (seconds / 60 % 60, "minute"),
    ];
    let text: Vec<String> = parts
        .iter()
        .filter(|(value, _)| *value > 0)
        .map(|(value, name)| format!("{value} {name}{}", if *value > 1 { "s" } else { "" }))
        .collect();
    if text.is_empty() {
        "None".into()
    } else {
        text.join(" ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ListEntry, Rating, Service};

    // [unit->REQ-STATS]
    #[test]
    fn calculates_the_values_of_v1() {
        let mut data = Data::empty(Service::AniList, Rating::AniList100);
        let anime = [
            (1, AnimeType::Tv, 12, 0),
            (2, AnimeType::Movie, 1, 0),
            (3, AnimeType::Tv, 0, 30),
        ];
        for (id, kind, episode_count, episode_length) in anime {
            let anime = Anime {
                id,
                kind,
                episode_count,
                episode_length,
                ..Default::default()
            };
            data.anime.insert(id, anime);
        }
        let entries = [
            (1, ListStatus::Completed, 12, 1, 80),
            (2, ListStatus::Watching, 0, 0, 0),
            (3, ListStatus::Watching, 4, 0, 100),
        ];
        for (anime_id, status, watched_episodes, rewatched_times, score) in entries {
            let entry = ListEntry {
                anime_id,
                status,
                watched_episodes,
                rewatched_times,
                score,
                ..Default::default()
            };
            data.entries.insert(anime_id, entry);
        }
        let stats = calculate(&data, FuzzyDate::new(2026, 12, 17));
        assert_eq!(stats.anime, 3);
        assert_eq!(stats.episodes, 12 + 12 + 4);
        assert_eq!(stats.spent_watching, (24 * 24 + 4 * 30) * 60);
        // The movie: 1 × 90 minutes. Anime 3 has no count: the estimate is 12, so 8 × 30 minutes.
        assert_eq!(stats.planned, (90 + 8 * 30) * 60);
        assert_eq!(stats.mean_score, 90.0);
        assert_eq!(stats.score_deviation, 10.0);
        assert_eq!(stats.scores[8], 1);
        assert_eq!(stats.scores[10], 1);
        assert_eq!(duration_text(stats.planned), "5 hours 30 minutes");
        assert_eq!(duration_text(86400 + 60), "1 day 1 minute");
        assert_eq!(duration_text(0), "None");
    }
}

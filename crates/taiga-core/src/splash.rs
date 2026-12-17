//! The follow-up splash screen: when it opens, and what it shows. See
//! `docs/plans/M7-FOLLOW-UP-SPLASH-PLAN.md` and ADR 0007.

use crate::Data;
use crate::playing::Playing;

/// The media must play this number of seconds, or the splash does not open.
pub const MIN_SECONDS: i64 = 180;

/// The stage of the splash.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stage {
    #[default]
    Idle,
    /// A player is open, but not in full screen. The splash is hidden.
    Playing,
    /// The player is in full screen. The splash is behind it.
    Armed,
    /// The player closed. The splash is in front. Only the user closes it.
    Shown,
}

// [impl->REQ-SPLASH-STAGE]
/// The next stage. `player` is `None` when no player window is open, else whether the player is in
/// full screen. Only an armed splash comes to the front when the player closes.
pub fn advance(stage: Stage, player: Option<bool>) -> Stage {
    match (stage, player) {
        (Stage::Shown, _) => Stage::Shown,
        (Stage::Armed, None) => Stage::Shown,
        (_, None) => Stage::Idle,
        (_, Some(true)) => Stage::Armed,
        (_, Some(false)) => Stage::Playing,
    }
}

/// What the splash shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// No splash.
    #[default]
    None,
    /// The episode is watched, and the next episode is in the library. The number is the episode
    /// that played, for "Replay".
    UpNext(i32),
    /// "Up next", with "Resume episode n" in the centre.
    Resume(i32),
    /// The episode is watched, but the next episode is not in the library. The splash shows
    /// "Ready to watch", or "Episode n is on Nyaa" when the search feed has the next episode.
    NextMissing(i32),
    /// The last episode of the anime is watched.
    Finished,
    ReadyToWatch,
}

// [impl->REQ-SPLASH-MODE]
/// The mode of the splash after the media that played until `ended` (Unix seconds).
/// `next_in_library` tells if the file of the next episode is in the library folders.
pub fn mode(playing: &Playing, data: &Data, ended: i64, next_in_library: bool) -> Mode {
    if ended - playing.started < MIN_SECONDS {
        return Mode::None;
    }
    let anime = data.anime.get(&playing.found.anime_id);
    let entry = anime.and_then(|a| data.entries.get(&a.id));
    let (Some(anime), Some(entry)) = (anime, entry) else {
        return Mode::ReadyToWatch;
    };
    let total = anime.episode_count;
    let number = match playing.found.episodes {
        Some((_, last)) => last,
        None if total == 1 => 1,
        None => return Mode::ReadyToWatch,
    };
    if entry.watched_episodes < number {
        Mode::Resume(number)
    } else if number == total {
        Mode::Finished
    } else if next_in_library {
        Mode::UpNext(number)
    } else {
        Mode::NextMissing(number)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::playing::Media;
    use crate::recognition::Match;
    use crate::{Anime, ListEntry, ListStatus, Rating, Service};

    // [unit->REQ-SPLASH-STAGE]
    #[test]
    fn the_splash_follows_the_player_window() {
        use Stage::*;
        let windowed = Some(false);
        let full = Some(true);
        assert_eq!(advance(Idle, None), Idle);
        assert_eq!(advance(Idle, windowed), Playing);
        assert_eq!(advance(Playing, full), Armed);
        // Out of full screen, the splash hides; back in full screen, it comes back.
        assert_eq!(advance(Armed, windowed), Playing);
        assert_eq!(advance(Playing, full), Armed);
        // A windowed player that closes gives no splash.
        assert_eq!(advance(Playing, None), Idle);
        assert_eq!(advance(Armed, None), Shown);
        // Only the user closes the splash.
        assert_eq!(advance(Shown, None), Shown);
        assert_eq!(advance(Shown, full), Shown);
    }

    fn data(watched: i32) -> Data {
        let mut data = Data::empty(Service::AniList, Rating::AniList10);
        let anime = Anime {
            id: 7,
            episode_count: 12,
            ..Default::default()
        };
        data.anime.insert(7, anime);
        let entry = ListEntry {
            anime_id: 7,
            status: ListStatus::Watching,
            watched_episodes: watched,
            ..Default::default()
        };
        data.entries.insert(7, entry);
        data
    }

    fn playing(anime_id: i32, episode: Option<i32>) -> Playing {
        Playing {
            media: Media::default(),
            found: Match {
                anime_id,
                title: String::new(),
                episodes: episode.map(|n| (n, n)),
            },
            started: 1000,
            done: true,
        }
    }

    // [unit->REQ-SPLASH-MODE]
    #[test]
    fn the_mode_follows_the_table_of_the_plan() {
        let end = 1000 + MIN_SECONDS;
        let fifth = playing(7, Some(5));
        // Less than 3 minutes.
        assert_eq!(mode(&fifth, &data(5), end - 1, true), Mode::None);
        // Watched, and the next episode is in the library.
        assert_eq!(mode(&fifth, &data(5), end, true), Mode::UpNext(5));
        // Not in the library.
        assert_eq!(mode(&fifth, &data(5), end, false), Mode::NextMissing(5));
        // Not watched.
        assert_eq!(mode(&fifth, &data(4), end, true), Mode::Resume(5));
        // The last episode.
        let last = playing(7, Some(12));
        assert_eq!(mode(&last, &data(12), end, false), Mode::Finished);
        assert_eq!(mode(&last, &data(11), end, false), Mode::Resume(12));
        // Unknown media, or no episode number.
        assert_eq!(
            mode(&playing(0, Some(5)), &data(5), end, true),
            Mode::ReadyToWatch
        );
        assert_eq!(
            mode(&playing(7, None), &data(5), end, true),
            Mode::ReadyToWatch
        );
    }

    // [unit->REQ-SPLASH-MODE]
    #[test]
    fn a_movie_without_a_number_is_episode_one() {
        let mut data = data(1);
        data.anime.get_mut(&7).unwrap().episode_count = 1;
        let movie = playing(7, None);
        assert_eq!(
            mode(&movie, &data, 1000 + MIN_SECONDS, false),
            Mode::Finished
        );
    }
}

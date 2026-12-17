//! Text for the views. Source: upstream `gui/utils/format.cpp` and the `*_ratings.cpp` files.

use crate::{AiringStatus, Anime, AnimeType, FuzzyDate, ListStatus, Rating, Service};

pub fn number(value: i32) -> String {
    if value > 0 {
        value.to_string()
    } else {
        "?".into()
    }
}

// [impl->REQ-INFO-DETAILS]
/// Source: upstream `MediaDialog::initDetails`. Empty for TV and for an unknown length.
pub fn duration(anime: &Anime) -> String {
    if anime.episode_length <= 0 || anime.kind == AnimeType::Tv {
        return String::new();
    }
    let length = format!("{}m", anime.episode_length);
    if anime.episode_count == 1 {
        length
    } else {
        format!("{length} per episode")
    }
}

pub fn file_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// The community score as a percentage, for example `85.5%`.
pub fn score(value: f32) -> String {
    let text = format!("{:.2}", value * 10.0);
    format!("{}%", text.trim_end_matches('0').trim_end_matches('.'))
}

pub fn anime_type(value: AnimeType) -> &'static str {
    match value {
        AnimeType::Unknown => "Unknown",
        AnimeType::Tv => "TV",
        AnimeType::Ova => "OVA",
        AnimeType::Movie => "Movie",
        AnimeType::Special => "Special",
        AnimeType::Ona => "ONA",
        AnimeType::Music => "Music",
    }
}

pub fn airing_status(value: AiringStatus) -> &'static str {
    match value {
        AiringStatus::Unknown => "Unknown",
        AiringStatus::Finished => "Finished",
        AiringStatus::Airing => "Airing",
        AiringStatus::NotYetAired => "Not yet aired",
    }
}

pub fn list_status(value: ListStatus) -> &'static str {
    match value {
        ListStatus::NotInList => "Not in list",
        ListStatus::Watching => "Watching",
        ListStatus::Completed => "Completed",
        ListStatus::Paused => "Paused",
        ListStatus::Dropped => "Dropped",
        ListStatus::Planning => "Planning",
    }
}

pub fn service(value: Service) -> &'static str {
    match value {
        Service::MyAnimeList => "MyAnimeList",
        Service::Kitsu => "Kitsu",
        Service::AniList => "AniList",
    }
}

/// The scores that the user can select on AniList. Source: upstream `anilist_ratings.cpp`.
pub fn rating_values(system: Rating) -> &'static [i32] {
    match system {
        Rating::AniList5 => &[0, 10, 30, 50, 70, 90],
        Rating::AniList3 => &[0, 35, 60, 85],
        _ => &[0, 10, 20, 30, 40, 50, 60, 70, 80, 90, 100],
    }
}

/// The season of a start date. December belongs to the winter of the next year.
pub fn season(date: FuzzyDate) -> String {
    let name = match date.month {
        12 | 1 | 2 => "Winter",
        3..=5 => "Spring",
        6..=8 => "Summer",
        9..=11 => "Fall",
        _ if date.year == 0 => return "?".into(),
        _ => return date.year.to_string(),
    };
    match date.year {
        0 => name.into(),
        year => format!("{name} {}", year + u16::from(date.month == 12)),
    }
}

pub fn date(value: FuzzyDate) -> String {
    let first_day = FuzzyDate {
        day: value.day.max(1),
        ..value
    };
    match (value.month, first_day.exact()) {
        (0, _) if value.year > 0 => value.year.to_string(),
        (_, Some(date)) if value.day > 0 => date.format("%d %b %Y").to_string(),
        (_, Some(date)) => date.format("%b %Y").to_string(),
        _ => "?".into(),
    }
}

pub fn date_range(from: FuzzyDate, to: FuzzyDate) -> String {
    if from == to {
        date(from)
    } else {
        format!("{} to {}", date(from), date(to))
    }
}

// [impl->REQ-AIRING-NEXT]
/// For example `Episode #5 airing Thursday 17:30`, in the local time. A time in the past is old
/// data, so it gives `None`. Source: upstream v1 `GetAvailableEpisodesTooltip`.
pub fn next_episode(anime: &Anime, now: i64) -> Option<String> {
    next_episode_in(anime, now, &chrono::Local)
}

fn next_episode_in<Z: chrono::TimeZone>(anime: &Anime, now: i64, zone: &Z) -> Option<String>
where
    Z::Offset: std::fmt::Display,
{
    let time = anime.next_episode_time;
    if time <= now {
        return None;
    }
    let time = chrono::DateTime::from_timestamp(time, 0)?.with_timezone(zone);
    let number = anime.last_aired_episode + 1;
    Some(format!(
        "Episode #{number} airing {}",
        time.format("%A %H:%M")
    ))
}

// [impl->REQ-MENU-INFO]
/// The page of an anime on the website of the service.
pub fn anime_url(service: Service, id: i32) -> String {
    match service {
        Service::AniList => format!("https://anilist.co/anime/{id}"),
        Service::Kitsu => format!("https://kitsu.app/anime/{id}"),
        Service::MyAnimeList => format!("https://myanimelist.net/anime/{id}"),
    }
}

// [impl->REQ-MENU-NYAA]
/// The search page of nyaa.si for a title, in the category "Anime - English-translated". Source:
/// upstream v1 `res/menu.xml`.
pub fn nyaa_url(title: &str) -> String {
    format!("https://nyaa.si/?f=0&c=1_2&q={}", url_encode(title))
}

/// Percent-encodes all bytes but the unreserved characters of RFC 3986.
pub fn url_encode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// The time between two Unix times, for example `3 days ago`.
pub fn relative_time(time: i64, now: i64) -> String {
    if time == 0 {
        return "-".into();
    }
    let seconds = (now - time).abs() as f64;
    let days = seconds / 86400.0;
    let (value, unit) = match seconds {
        s if s < 90.0 => (0.0, ""),
        s if s < 45.0 * 60.0 => (s / 60.0, "minute"),
        s if s < 22.0 * 3600.0 => (s / 3600.0, "hour"),
        _ if days < 25.0 => (days, "day"),
        _ if days < 345.0 => (days / 30.436875, "month"),
        _ => (days / 365.2425, "year"),
    };
    let text = match value.round() as i64 {
        _ if unit.is_empty() => "a moment".into(),
        1 => format!("1 {unit}"),
        n => format!("{n} {unit}s"),
    };
    if time > now {
        format!("in {text}")
    } else {
        format!("{text} ago")
    }
}

/// The user score in the format of the service.
pub fn rating(score: i32, system: Rating) -> String {
    if score <= 0 {
        return "-".into();
    }
    let half_points = score / 5; // 0 to 20
    let pick = |names: &[&str], index: usize| names[index.min(names.len() - 1)].to_owned();
    let steps = |limits: &[i32]| limits.iter().filter(|limit| score >= **limit).count();
    match system {
        Rating::AniList100 => score.to_string(),
        Rating::AniList10Decimal => format!("{:.1}", f64::from(score) / 10.0),
        Rating::AniList10 => (score / 10).to_string(),
        Rating::AniList5 => {
            let stars = 1 + steps(&[30, 50, 70, 90]);
            "★".repeat(stars) + &"☆".repeat(5 - stars)
        }
        Rating::AniList3 => pick(&[":(", ":|", ":)"], steps(&[36, 61])),
        Rating::KitsuSimple => pick(
            &["-", "Awful", "Meh", "Good", "Great"],
            (half_points as usize).div_ceil(5),
        ),
        Rating::KitsuRegular => format!("★ {:.1}", f64::from(half_points / 2) / 2.0),
        Rating::KitsuAdvanced => format!("{:.1}", f64::from(half_points) / 2.0),
        Rating::MyAnimeList => pick(
            &[
                "-",
                "(1) Appalling",
                "(2) Horrible",
                "(3) Very Bad",
                "(4) Bad",
                "(5) Average",
                "(6) Fine",
                "(7) Good",
                "(8) Very Good",
                "(9) Great",
                "(10) Masterpiece",
            ],
            (score / 10) as usize,
        ),
    }
}

/// The synopsis without HTML tags, in one line.
pub fn plain_text(html: &str) -> String {
    let mut text = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(start) = rest.find('<') {
        text.push_str(&rest[..start]);
        rest = &rest[start + 1..];
        // Same as the upstream expression `<[^<>]+>`.
        match rest.find(['<', '>']) {
            Some(end) if end > 0 && rest.as_bytes()[end] == b'>' => {
                if rest.starts_with("br") {
                    text.push(' ');
                }
                rest = &rest[end + 1..];
            }
            _ => text.push('<'),
        }
    }
    text.push_str(rest);
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    // [unit->REQ-MENU-INFO]
    #[test]
    fn anime_url_uses_the_service() {
        assert_eq!(
            anime_url(Service::AniList, 21),
            "https://anilist.co/anime/21"
        );
    }

    // [unit->REQ-INFO-DETAILS]
    #[test]
    fn duration_is_only_for_types_other_than_tv() {
        let anime = |kind, episode_count| Anime {
            kind,
            episode_count,
            episode_length: 24,
            ..Default::default()
        };
        assert_eq!(duration(&anime(AnimeType::Tv, 12)), "");
        assert_eq!(duration(&anime(AnimeType::Movie, 1)), "24m");
        assert_eq!(duration(&anime(AnimeType::Ova, 0)), "24m per episode");
        assert_eq!(duration(&Anime::default()), "");
    }

    // [unit->REQ-MENU-NYAA]
    #[test]
    fn nyaa_url_encodes_the_title() {
        assert_eq!(
            nyaa_url("Spy×Family: Part 2"),
            "https://nyaa.si/?f=0&c=1_2&q=Spy%C3%97Family%3A%20Part%202"
        );
    }

    // [unit->REQ-AIRING-NEXT]
    #[test]
    fn next_episode_gives_the_day_and_time() {
        let anime = Anime {
            last_aired_episode: 4,
            next_episode_time: 1_800_000_000, // Friday 2027-01-15 08:00 UTC
            ..Default::default()
        };
        let text = next_episode_in(&anime, 1_799_000_000, &chrono::Utc);
        assert_eq!(text.as_deref(), Some("Episode #5 airing Friday 08:00"));
        assert_eq!(next_episode_in(&anime, 1_800_000_001, &chrono::Utc), None);
        assert_eq!(next_episode(&Anime::default(), 0), None);
    }

    #[test]
    fn formats_agree_with_upstream() {
        let d = FuzzyDate::parse;
        assert_eq!(score(6.8), "68%");
        assert_eq!(score(8.55), "85.5%");
        assert_eq!(score(10.0), "100%");
        assert_eq!(score(0.0), "0%");
        assert_eq!(file_size(512), "512 B");
        assert_eq!(file_size(1536), "1.5 KiB");
        assert_eq!(season(d("2018-12-25")), "Winter 2019");
        assert_eq!(season(d("2018-04-00")), "Spring 2018");
        assert_eq!(season(d("2018-00-00")), "2018");
        assert_eq!(season(d("")), "?");
        assert_eq!(date(d("2002-07-02")), "02 Jul 2002");
        assert_eq!(date(d("2002-07-00")), "Jul 2002");
        assert_eq!(date(d("2002-00-00")), "2002");
        assert_eq!(date(d("2002-02-31")), "?");
        assert_eq!(date(d("")), "?");
        assert_eq!(plain_text("a<br><br>\nb <i>c</i> <3 < d"), "a b c <3 < d");
        assert_eq!(plain_text("日本<b>語</b>"), "日本語");
    }

    #[test]
    fn relative_times() {
        let now = 1_700_000_000;
        let ago = |seconds: i64| relative_time(now - seconds, now);
        assert_eq!(relative_time(0, now), "-");
        assert_eq!(ago(10), "a moment ago");
        assert_eq!(ago(120), "2 minutes ago");
        assert_eq!(ago(3600), "1 hour ago");
        assert_eq!(ago(3 * 86400), "3 days ago");
        assert_eq!(ago(60 * 86400), "2 months ago");
        assert_eq!(ago(730 * 86400), "2 years ago");
        assert_eq!(ago(-7200), "in 2 hours");
    }

    #[test]
    fn ratings_agree_with_upstream() {
        for (value, system, text) in [
            (0, Rating::AniList10, "-"),
            (85, Rating::AniList100, "85"),
            (85, Rating::AniList10Decimal, "8.5"),
            (85, Rating::AniList10, "8"),
            (10, Rating::AniList5, "★☆☆☆☆"),
            (90, Rating::AniList5, "★★★★★"),
            (35, Rating::AniList3, ":("),
            (60, Rating::AniList3, ":|"),
            (85, Rating::AniList3, ":)"),
            (10, Rating::KitsuSimple, "Awful"),
            (100, Rating::KitsuSimple, "Great"),
            (70, Rating::KitsuRegular, "★ 3.5"),
            (75, Rating::KitsuAdvanced, "7.5"),
            (100, Rating::MyAnimeList, "(10) Masterpiece"),
        ] {
            assert_eq!(rating(value, system), text, "{value} {system:?}");
        }
    }
}

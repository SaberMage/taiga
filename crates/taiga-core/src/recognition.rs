//! Finds the anime and the episode of a video file from its path.
//! Source: upstream `track/recognition*.cpp` and `anime-relations`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anitomy_ng::{Element, ElementKind, Options};
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use crate::{Anime, Data, Service};

/// The first and the last episode number of a file. They are equal for a single episode.
pub type Episodes = (i32, i32);

/// What the name of a file tells about its content.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Parsed {
    pub title: String,
    pub season: i32,
    pub episodes: Option<Episodes>,
    /// False when the name does not have the extension of a video file.
    pub is_video: bool,
    /// True for an opening, an ending, or a preview.
    is_extra: bool,
}

/// The result of the recognition of one video file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Match {
    /// 0 when the anime is unknown.
    pub anime_id: i32,
    /// The title in the file name.
    pub title: String,
    pub episodes: Option<Episodes>,
}

struct Relation {
    source: Episodes,
    destination_id: i32,
    destination: Episodes,
}

/// An index of the titles of all anime.
pub struct Recognizer {
    /// Normalized title to anime ids, with the best match first.
    titles: HashMap<String, Vec<(i32, f32)>>,
    episode_counts: HashMap<i32, i32>,
    relations: HashMap<i32, Vec<Relation>>,
    library_folders: Vec<PathBuf>,
}

impl Recognizer {
    pub fn new(data: &Data) -> Self {
        let mut titles: HashMap<String, Vec<(i32, f32)>> = HashMap::new();
        for anime in data.anime.values() {
            for (title, weight) in weighted_titles(anime) {
                let title = normalize(&title);
                if title.is_empty() {
                    continue;
                }
                let matches = titles.entry(title).or_default();
                match matches.iter_mut().find(|(id, _)| *id == anime.id) {
                    Some((_, w)) => *w = w.max(weight),
                    None => matches.push((anime.id, weight)),
                }
            }
        }
        for matches in titles.values_mut() {
            matches.sort_by(|a, b| b.1.total_cmp(&a.1));
        }
        Self {
            titles,
            episode_counts: data
                .anime
                .values()
                .map(|a| (a.id, a.episode_count))
                .collect(),
            relations: parse_relations(&data.relations, data.service),
            library_folders: data.library_folders.clone(),
        }
    }

    // [impl->REQ-FILE-RECOGNITION]
    /// Parses the file name. If it has no title, the title comes from the parent folders.
    pub fn parse(&self, path: &Path) -> Parsed {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let mut elements = anitomy_ng::parse(&name, Options::default());
        if find(&elements, ElementKind::Title).is_none()
            && let Some((title, season)) = self.parse_parents(path)
        {
            elements.push(Element {
                kind: ElementKind::Title,
                value: title,
                position: 0,
            });
            if let Some(season) = season.filter(|_| find(&elements, ElementKind::Season).is_none())
            {
                elements.push(Element {
                    kind: ElementKind::Season,
                    value: season,
                    position: 0,
                });
            }
        }
        parse_elements(&elements, is_video(path))
    }
    // [impl->REQ-FILE-RECOGNITION]
    /// Finds the anime. The episode numbers change if the episode belongs to a sequel.
    pub fn identify(&self, parsed: &Parsed) -> Match {
        let unknown = Match {
            anime_id: 0,
            title: parsed.title.clone(),
            episodes: parsed.episodes,
        };
        if parsed.is_extra {
            return unknown;
        }
        // Upstream ignores the season number, so it reports "Title S02E01" as the first season.
        // This project reports such a file as unknown if the second season is not in the database.
        let title = if parsed.season > 1 {
            normalize(&format!("{} Season {}", parsed.title, parsed.season))
        } else {
            normalize(&parsed.title)
        };
        for (id, _) in self.titles.get(&title).into_iter().flatten() {
            if is_valid_episode(parsed, self.episode_counts[id]) {
                return Match {
                    anime_id: *id,
                    ..unknown
                };
            }
            if let Some((id, episodes)) = parsed.episodes.and_then(|e| self.redirect(*id, e)) {
                return Match {
                    anime_id: id,
                    episodes: Some(episodes),
                    ..unknown
                };
            }
        }
        unknown
    }

    /// Both ends of a range must go to the same anime.
    fn redirect(&self, id: i32, episodes: Episodes) -> Option<(i32, Episodes)> {
        let find = |episode: i32| {
            self.relations.get(&id)?.iter().find_map(|r| {
                let distance = episode - r.source.0;
                let (first, last) = r.destination;
                if !(r.source.0..=r.source.1).contains(&episode) {
                    None
                } else if first == last {
                    Some((r.destination_id, first))
                } else {
                    (distance <= last - first).then_some((r.destination_id, first + distance))
                }
            })
        };
        let (first_id, first) = find(episodes.0)?;
        let (last_id, last) = find(episodes.1)?;
        (first_id == last_id).then_some((first_id, (first, last)))
    }

    /// The title and the season from a maximum of two parent folders.
    fn parse_parents(&self, path: &Path) -> Option<(String, Option<String>)> {
        const NOT_A_TITLE: [&str; 5] = ["anime", "download", "downloads", "extra", "extras"];
        let mut season = None;
        for folder in path.ancestors().skip(1).take(2) {
            if self
                .library_folders
                .iter()
                .any(|root| same_path(root, folder))
            {
                return None;
            }
            let name = folder.file_name()?.to_string_lossy();
            let elements = anitomy_ng::parse(&name, Options::default());
            if !NOT_A_TITLE.contains(&name.to_lowercase().as_str())
                && find(&elements, ElementKind::Title).is_some()
            {
                let options = Options {
                    parse_episode: false,
                    parse_episode_title: false,
                    parse_file_checksum: false,
                    parse_file_extension: false,
                    ..Options::default()
                };
                let elements = anitomy_ng::parse(&name, options);
                let title = find(&elements, ElementKind::Title).unwrap_or(&name);
                let own_season = find(&elements, ElementKind::Season).map(Into::into);
                return Some((title.to_owned(), season.or(own_season)));
            }
            season = season.or_else(|| find(&elements, ElementKind::Season).map(Into::into));
        }
        None
    }
}

/// The `Parsed` of the elements of a name.
pub(crate) fn parse_elements(elements: &[Element], is_video: bool) -> Parsed {
    let mut title = find(elements, ElementKind::Title)
        .unwrap_or_default()
        .to_owned();
    let numbers: Vec<&str> = elements
        .iter()
        .filter(|e| e.kind == ElementKind::Episode)
        .map(|e| e.value.as_str())
        .collect();
    let mut episodes = numbers
        .first()
        .zip(numbers.last())
        .map(|(first, last)| (leading_number(first), leading_number(last)));
    // An episode such as 7.5 is usually a recap or a special, not an episode of the series.
    if let Some(number) = numbers.first().filter(|n| n.contains('.'))
        && !title.is_empty()
    {
        title = format!("{title} Episode {number}");
        episodes = None;
    }

    const EXTRAS: [&str; 8] = [
        "op", "opening", "ncop", "ed", "ending", "nced", "preview", "pv",
    ];
    Parsed {
        title,
        season: find(elements, ElementKind::Season).map_or(0, leading_number),
        episodes,
        is_video,
        // Season 0 contains the specials. They are not episodes of the series.
        is_extra: find(elements, ElementKind::Season).is_some_and(|s| s.parse() == Ok(0))
            || elements.iter().any(|e| {
                e.kind == ElementKind::Type && EXTRAS.contains(&e.value.to_lowercase().as_str())
            }),
    }
}

pub(crate) fn find(elements: &[Element], kind: ElementKind) -> Option<&str> {
    elements
        .iter()
        .find(|e| e.kind == kind)
        .map(|e| e.value.as_str())
}

/// `anitomy_ng` also gives a file extension for subtitles, so it cannot answer this question.
fn is_video(path: &Path) -> bool {
    const EXTENSIONS: [&str; 19] = [
        "3gp", "asf", "avi", "divx", "flv", "m2ts", "m4v", "mkv", "mov", "mp4", "mpeg", "mpg",
        "ogm", "ogv", "rm", "rmvb", "ts", "webm", "wmv",
    ];
    path.extension().is_some_and(|extension| {
        EXTENSIONS.contains(&extension.to_string_lossy().to_lowercase().as_str())
    })
}

fn leading_number(text: &str) -> i32 {
    let end = text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len());
    text[..end].parse().unwrap_or(0)
}

fn same_path(a: &Path, b: &Path) -> bool {
    // `components` ignores a separator at the end of the path.
    let key = |p: &Path| {
        p.components()
            .collect::<PathBuf>()
            .to_string_lossy()
            .to_lowercase()
    };
    key(a) == key(b)
}

fn is_valid_episode(parsed: &Parsed, episode_count: i32) -> bool {
    match parsed.episodes {
        _ if episode_count < 1 => true,
        Some((_, last)) => (1..=episode_count).contains(&last),
        // A movie has no episode number. A folder can contain all the episodes.
        None => episode_count == 1 || !parsed.is_video,
    }
}

fn weighted_titles(anime: &Anime) -> Vec<(String, f32)> {
    let mut titles = vec![
        (anime.romaji.clone(), 1.0),
        (anime.english.clone(), 1.0),
        (anime.japanese.clone(), 1.0),
    ];
    titles.extend(anime.user_titles.iter().map(|t| (t.clone(), 2.0)));
    titles.extend(anime.synonyms.iter().map(|t| (t.clone(), 0.5)));
    let year = anime.date_started.year.to_string();
    if anime.date_started.year > 0 && !anime.romaji.contains(&year) {
        titles.push((format!("{} ({year})", anime.romaji), 0.5));
    }
    titles
}

/// Reads the rules of `anime-relations.txt` for one service. It ignores a rule with an error.
fn parse_relations(text: &str, service: Service) -> HashMap<i32, Vec<Relation>> {
    let column = match service {
        Service::MyAnimeList => 0,
        Service::Kitsu => 1,
        Service::AniList => 2,
    };
    let mut relations: HashMap<i32, Vec<Relation>> = HashMap::new();
    let lines = text.lines().map(str::trim);
    for line in lines.skip_while(|l| *l != "::rules").skip(1) {
        let Some((source, destination)) = line
            .strip_prefix("- ")
            .and_then(|rule| rule.split_once(" -> "))
        else {
            continue;
        };
        let (destination, redirects_itself) = match destination.strip_suffix('!') {
            Some(rest) => (rest, true),
            None => (destination, false),
        };
        let side = |text: &str| {
            let (ids, range) = text.split_once(':')?;
            let id = ids.split('|').nth(column)?.to_owned();
            let (first, last) = range.split_once('-').unwrap_or((range, range));
            let last = if last == "?" {
                i32::MAX
            } else {
                last.parse().ok()?
            };
            Some((id, (first.parse().ok()?, last)))
        };
        let (Some((source_id, source)), Some((destination_id, destination))) =
            (side(source), side(destination))
        else {
            continue;
        };
        let Ok(source_id) = source_id.parse::<i32>() else {
            continue; // "?" is an unknown id
        };
        let destination_id = match destination_id.as_str() {
            "~" => source_id,
            id => match id.parse() {
                Ok(id) => id,
                Err(_) => continue,
            },
        };
        let mut add = |id| {
            relations.entry(id).or_default().push(Relation {
                source,
                destination_id,
                destination,
            });
        };
        add(source_id);
        if redirects_itself {
            add(destination_id);
        }
    }
    relations
}

/// Replaces `from` where no letter or number is adjacent to it.
fn replace_word(text: &str, from: &str, to: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut copied = 0;
    for (start, _) in text.match_indices(from) {
        let end = start + from.len();
        let free = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
        if free(text[..start].chars().next_back()) && free(text[end..].chars().next()) {
            result.push_str(&text[copied..start]);
            result.push_str(to);
            copied = end;
        }
    }
    result.push_str(&text[copied..]);
    result
}

/// Makes titles with different spellings equal, for example "Title II" and "Title 2nd Season".
fn normalize(title: &str) -> String {
    // These words need the original letter case: "II" is a number, but "ii" is not.
    const BEFORE_CASE_FOLD: [(&str, &str); 14] = [
        ("II", "2"),
        ("III", "3"),
        ("IV", "4"),
        ("V", "5"),
        ("VI", "6"),
        ("VII", "7"),
        ("VIII", "8"),
        ("IX", "9"),
        ("XI", "11"),
        ("XII", "12"),
        ("XIII", "13"),
        ("wa", "ha"),
        ("e", "he"),
        ("o", "wo"),
    ];
    const AFTER_CASE_FOLD: [(&str, &str); 18] = [
        ("first", "1st"),
        ("second", "2nd"),
        ("third", "3rd"),
        ("fourth", "4th"),
        ("fifth", "5th"),
        ("sixth", "6th"),
        ("seventh", "7th"),
        ("eighth", "8th"),
        ("ninth", "9th"),
        ("&", "and"),
        ("the animation", ""),
        ("the", ""),
        ("episode", ""),
        ("oad", "ova"),
        ("oav", "ova"),
        ("specials", "sp"),
        ("special", "sp"),
        ("(tv)", ""),
    ];
    const ORDINALS: [&str; 6] = ["1st", "2nd", "3rd", "4th", "5th", "6th"];

    let mut text = title.to_owned();
    for (from, to) in &BEFORE_CASE_FOLD[..11] {
        text = replace_word(&text, from, to);
    }
    for (from, to) in [
        ("@", "a"),
        ("×", "x"),
        ("Ō", "ou"),
        ("ō", "ou"),
        ("ū", "uu"),
    ] {
        text = text.replace(from, to);
    }
    for (from, to) in &BEFORE_CASE_FOLD[11..] {
        text = replace_word(&text, from, to);
    }
    text = text
        .nfkd()
        .filter(|c| !is_combining_mark(*c))
        .nfkc()
        .collect::<String>()
        .to_lowercase();
    for (from, to) in &AFTER_CASE_FOLD[..9] {
        text = replace_word(&text, from, to);
    }
    for (index, ordinal) in ORDINALS.iter().enumerate() {
        let n = index + 1;
        for from in [
            format!("{ordinal} season"),
            format!("season {n}"),
            format!("series {n}"),
            format!("s{n}"),
        ] {
            text = replace_word(&text, &from, &n.to_string());
        }
    }
    for (from, to) in &AFTER_CASE_FOLD[9..] {
        text = replace_word(&text, from, to);
    }
    text.retain(|c| match c as u32 {
        0..=0xFF => c.is_alphanumeric(),
        0x2001..0x2767 | 0x301C => false, // stars, hearts, notes, and the wave dash
        _ => true,
    });
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FuzzyDate, Rating};

    fn recognizer() -> Recognizer {
        let mut data = Data::empty(Service::AniList, Rating::AniList10);
        let anime = |id, episode_count, romaji: &str| Anime {
            id,
            episode_count,
            romaji: romaji.into(),
            ..Default::default()
        };
        for item in [
            anime(10, 12, "Series"),
            anime(20, 12, "Series 2nd Season"),
            Anime {
                english: "English Title".into(),
                synonyms: vec!["Alt".into()],
                user_titles: vec!["Custom Title".into()],
                date_started: FuzzyDate::new(2020, 4, 1),
                ..anime(30, 24, "Title")
            },
            anime(40, 1, "Movie"),
        ] {
            data.anime.insert(item.id, item);
        }
        data.library_folders = vec!["/root/Library/".into()];
        data.relations = "::meta\n- version: 1.3.0\n::rules\n\
            - 1|1|10:13-24 -> 2|2|20:1-12\n\
            - 1|1|10:0 -> 4|4|40:1\n\
            - 1|1|? :1 -> broken\n"
            .into();
        Recognizer::new(&data)
    }

    // [unit->REQ-FILE-RECOGNITION]
    #[test]
    fn identifies_the_upstream_cases() {
        // Cases from upstream tests/track/recognition_test.cpp, and season numbers.
        let recognizer = recognizer();
        for (name, id, episode) in [
            ("[Group] Series - 03 [1080p].mkv", 10, Some(3)),
            ("English Title - 01.mkv", 30, Some(1)),
            ("Alt - 01.mkv", 30, Some(1)),
            ("Custom Title - 01.mkv", 30, Some(1)),
            ("Movie.mkv", 40, None),
            ("Unknown - 01.mkv", 0, Some(1)),
            ("Series - 30.mkv", 0, Some(30)),
            ("Series - NCOP.mkv", 0, None),
            ("[Group] Series - 15 [1080p].mkv", 20, Some(3)),
            ("Series S02E04 1080p WEB-DL.mkv", 20, Some(4)),
            ("Series S03E04 1080p WEB-DL.mkv", 0, Some(4)),
            ("Series S01E04 1080p WEB-DL.mkv", 10, Some(4)),
            ("Series S00E04 1080p WEB-DL.mkv", 0, Some(4)),
        ] {
            let path = Path::new("/root/Library").join(name);
            let found = recognizer.identify(&recognizer.parse(&path));
            assert_eq!(found.anime_id, id, "{name}");
            assert_eq!(found.episodes, episode.map(|e| (e, e)), "{name}");
        }
    }

    // [unit->REQ-FILE-RECOGNITION]
    #[test]
    fn uses_the_parent_folders_when_the_name_has_no_title() {
        // Cases from upstream tests/track/recognition_path_test.cpp.
        let recognizer = recognizer();
        for (folder, title, season) in [
            ("Title", "Title", 0),
            ("[Group] Title [1080p]", "Title", 0),
            ("Title/Season 2", "Title", 2),
            ("Title/Extras", "Title", 0),
            ("", "", 0),
            ("Downloads", "", 0),
            ("Title/Season 2/Extras", "", 0),
        ] {
            let path = Path::new("/root/Library")
                .join(folder)
                .join("Episode 01.mkv");
            let parsed = recognizer.parse(&path);
            assert_eq!(parsed.title, title, "{folder}");
            assert_eq!(parsed.season, season, "{folder}");
        }
    }

    // [unit->REQ-FILE-RECOGNITION]
    #[test]
    fn parses_video_files_and_fractional_episodes() {
        let parse = |name: &str| recognizer().parse(Path::new(name));
        assert!(parse("Title - 01.mkv").is_video);
        assert!(!parse("Title - 01.ass").is_video);
        assert!(!parse("Title - 01").is_video);
        let recap = parse("[Group] Title - 07.5 [1080p].mkv");
        assert_eq!(recap.title, "Title Episode 07.5");
        assert_eq!(recap.episodes, None);
    }

    // [unit->REQ-FILE-RECOGNITION]
    #[test]
    fn normalizes_the_upstream_cases() {
        // Cases from upstream tests/track/recognition_normalize_test.cpp.
        for (title, expected) in [
            ("THE iDOLM@STER", "idolmaster"),
            ("Tasogare Otome × Amnesia", "tasogareotomexamnesia"),
            ("Shōjo Kakumei Utena", "shoujokakumeiutena"),
            ("Kaguya-sama wa Kokurasetai", "kaguyasamahakokurasetai"),
            ("Gintama II", "gintama2"),
            ("Black Lagoon: The Second Barrage", "blacklagoon2ndbarrage"),
            ("Shingeki no Kyojin Season 2", "shingekinokyojin2"),
            ("Shingeki no Kyojin 3rd Season", "shingekinokyojin3"),
            ("Hellsing OAV", "hellsingova"),
            ("Clannad Special", "clannadsp"),
            ("Clannad (TV)", "clannad"),
        ] {
            assert_eq!(normalize(title), expected);
        }
    }
}

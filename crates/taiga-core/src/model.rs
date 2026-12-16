use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::date::FuzzyDate;

/// Makes an enumeration whose numeric values are the on-disk values of upstream Taiga.
macro_rules! disk_enum {
    ($name:ident { $first:ident, $($variant:ident),* $(,)? }) => {
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum $name { #[default] $first, $($variant),* }

        impl $name {
            pub fn from_disk(value: i32) -> Self {
                [Self::$first, $(Self::$variant),*]
                    .into_iter()
                    .find(|v| *v as i32 == value)
                    .unwrap_or_default()
            }
        }
    };
}

disk_enum!(AnimeType {
    Unknown,
    Tv,
    Ova,
    Movie,
    Special,
    Ona,
    Music
});
disk_enum!(AiringStatus {
    Unknown,
    Finished,
    Airing,
    NotYetAired
});
disk_enum!(ListStatus {
    NotInList,
    Watching,
    Completed,
    Paused,
    Dropped,
    Planning
});

impl ListStatus {
    /// The statuses of entries that are in the list, in display order.
    pub const IN_LIST: [Self; 5] = [
        Self::Watching,
        Self::Completed,
        Self::Paused,
        Self::Dropped,
        Self::Planning,
    ];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TitleLanguage {
    #[default]
    Romaji,
    English,
    Native,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Service {
    MyAnimeList,
    Kitsu,
    AniList,
}

/// The rating format that the user selected on the active service.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rating {
    AniList100,
    AniList10Decimal,
    AniList10,
    AniList5,
    AniList3,
    KitsuSimple,
    KitsuRegular,
    KitsuAdvanced,
    MyAnimeList,
}

#[derive(Clone, Debug, Default)]
pub struct Anime {
    pub id: i32,
    pub romaji: String,
    pub english: String,
    pub japanese: String,
    pub synonyms: Vec<String>,
    /// Titles that the user added for file recognition.
    pub user_titles: Vec<String>,
    pub kind: AnimeType,
    pub status: AiringStatus,
    /// 0 or less when the count is unknown.
    pub episode_count: i32,
    /// Minutes. 0 or less when the length is unknown.
    pub episode_length: i32,
    pub date_started: FuzzyDate,
    pub date_finished: FuzzyDate,
    pub image_url: String,
    pub genres: Vec<String>,
    pub producers: Vec<String>,
    pub studios: Vec<String>,
    /// Community score from 0 to 10.
    pub score: f32,
    pub synopsis: String,
    pub last_aired_episode: i32,
}

impl Anime {
    pub fn title(&self, language: TitleLanguage) -> &str {
        let preferred = match language {
            TitleLanguage::Romaji => &self.romaji,
            TitleLanguage::English => &self.english,
            TitleLanguage::Native => &self.japanese,
        };
        if preferred.is_empty() {
            &self.romaji
        } else {
            preferred
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct ListEntry {
    pub anime_id: i32,
    pub watched_episodes: i32,
    /// User score from 0 to 100.
    pub score: i32,
    pub status: ListStatus,
    pub rewatched_times: i32,
    pub date_started: FuzzyDate,
    pub date_completed: FuzzyDate,
    /// Unix time in seconds. 0 when unknown.
    pub last_updated: i64,
    pub notes: String,
}

/// All the data that the application reads from the v1 data folder.
#[derive(Clone, Debug)]
pub struct Data {
    pub service: Service,
    pub rating: Rating,
    pub title_language: TitleLanguage,
    pub anime: BTreeMap<i32, Anime>,
    pub entries: BTreeMap<i32, ListEntry>,
    pub library_folders: Vec<PathBuf>,
    pub poster_dir: PathBuf,
    /// The text of `anime-relations.txt`, or an empty text.
    pub relations: String,
}

impl Data {
    pub fn empty(service: Service, rating: Rating) -> Self {
        Self {
            service,
            rating,
            title_language: TitleLanguage::Romaji,
            anime: BTreeMap::new(),
            entries: BTreeMap::new(),
            library_folders: Vec::new(),
            poster_dir: PathBuf::new(),
            relations: String::new(),
        }
    }

    pub fn title<'a>(&self, anime: &'a Anime) -> &'a str {
        anime.title(self.title_language)
    }

    /// The number of entries in the list, for one status or for all of them.
    pub fn count(&self, status: Option<ListStatus>) -> usize {
        self.entries
            .values()
            .filter(|e| self.anime.contains_key(&e.anime_id))
            .filter(|e| status.map_or(e.status != ListStatus::NotInList, |s| e.status == s))
            .count()
    }
}

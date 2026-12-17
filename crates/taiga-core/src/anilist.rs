//! The AniList client. Source: upstream `sync/anilist/`. API: <https://docs.anilist.co/>

use std::time::Duration;

use serde_json::{Map, Value, json};

use crate::changes::{Error, Field, Pending, Remote, RemoteList};
use crate::{AiringStatus, Anime, AnimeType, FuzzyDate, ListEntry, ListStatus, Rating};

const URL: &str = "https://graphql.anilist.co";

const VIEWER: &str = "{ Viewer { name mediaListOptions { scoreFormat } } }";

/// The service gives a maximum of 500 entries in one chunk.
const LIST: &str = "query ($userName: String!, $chunk: Int!) {
  MediaListCollection(userName: $userName, type: ANIME, chunk: $chunk, perChunk: 500) {
    hasNextChunk
    lists { entries { ...MediaListFragment } }
  }
}";

const SAVE: &str = "mutation ($id: Int, $mediaId: Int, $status: MediaListStatus, $scoreRaw: Int,
  $progress: Int, $repeat: Int, $notes: String, $startedAt: FuzzyDateInput,
  $completedAt: FuzzyDateInput) {
  SaveMediaListEntry(id: $id, mediaId: $mediaId, status: $status, scoreRaw: $scoreRaw,
    progress: $progress, repeat: $repeat, notes: $notes, startedAt: $startedAt,
    completedAt: $completedAt) { ...MediaListFragment }
}";

const DELETE: &str = "mutation ($id: Int!) { DeleteMediaListEntry(id: $id) { deleted } }";

const FRAGMENT: &str = "
fragment MediaListFragment on MediaList {
  id status score(format: POINT_100) progress repeat notes updatedAt
  startedAt { year month day }
  completedAt { year month day }
  media { ...MediaFragment }
}";

const MEDIA: &str = "
fragment MediaFragment on Media {
  id format status description episodes duration countryOfOrigin genres synonyms averageScore
  title { romaji(stylised: true) english(stylised: true) native(stylised: true) }
  startDate { year month day }
  endDate { year month day }
  coverImage { extraLarge }
  tags { name isMediaSpoiler }
  studios { edges { isMain node { name } } }
  nextAiringEpisode { episode airingAt }
}";

const SEARCH: &str = "query ($query: String, $season: MediaSeason, $year: Int, $isAdult: Boolean,
  $sort: [MediaSort], $page: Int) {
  Page(page: $page, perPage: 50) {
    pageInfo { hasNextPage }
    media(search: $query, season: $season, seasonYear: $year, isAdult: $isAdult, type: ANIME,
      sort: $sort) { ...MediaFragment }
  }
}";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Season {
    Winter,
    Spring,
    Summer,
    Fall,
}

impl Season {
    pub const ALL: [Self; 4] = [Self::Winter, Self::Spring, Self::Summer, Self::Fall];
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Search {
    pub text: String,
    pub season: Option<Season>,
    pub year: Option<u16>,
    /// Include adult anime.
    pub adult: bool,
}

/// One page of search results, in the order of the service.
#[derive(Clone, Debug, Default)]
pub struct Found {
    pub anime: Vec<Anime>,
    pub more: bool,
}

// [impl->REQ-SEARCH]
/// Gets a page of results. The first page is 1. The request does not contain the access token.
pub fn search(search: &Search, page: u32) -> Result<Found, Error> {
    AniList::new(String::new()).search(search, page)
}

// [impl->REQ-HAZARD-TOKEN-SECRET]
/// This type has no `Debug`, and no message contains the token.
pub struct AniList {
    url: String,
    token: String,
    agent: ureq::Agent,
}

struct Failure {
    /// 0 when there is no answer.
    status: u16,
    message: String,
}

impl From<Failure> for Error {
    fn from(failure: Failure) -> Self {
        Self {
            stops: matches!(failure.status, 0 | 401 | 403 | 429 | 500..),
            message: failure.message,
        }
    }
}

fn unreadable() -> Error {
    Error {
        message: "AniList sent an answer that the application cannot read.".into(),
        stops: true,
    }
}

// [impl->REQ-ANILIST-LOGIN]
/// The page where the user permits the access. AniList then shows the token to copy. The client
/// is the client of upstream v1 (`sync/anilist_util.cpp`).
pub const LOGIN_URL: &str =
    "https://anilist.co/api/v2/oauth/authorize?client_id=161&response_type=token";

// [impl->REQ-SYNC-FETCH]
/// The expiry time of an authorization, in Unix seconds. An AniList token is a JSON Web Token.
pub fn token_expiry(token: &str) -> Option<i64> {
    let mut bytes = Vec::new();
    let (mut bits, mut count) = (0u32, 0);
    for c in token.split('.').nth(1)?.bytes().filter(|&c| c != b'=') {
        let value = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'-' | b'+' => 62,
            b'_' | b'/' => 63,
            _ => return None,
        };
        bits = (bits << 6) | u32::from(value);
        count += 6;
        if count >= 8 {
            count -= 8;
            bytes.push((bits >> count) as u8);
            bits &= (1 << count) - 1;
        }
    }
    serde_json::from_slice::<Value>(&bytes).ok()?["exp"].as_i64()
}

impl AniList {
    pub fn new(token: String) -> Self {
        Self::with_url(URL.into(), token)
    }

    fn with_url(url: String, token: String) -> Self {
        let agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(60)))
            .user_agent(concat!("taiga-rs/", env!("CARGO_PKG_VERSION")))
            .build()
            .into();
        Self { url, token, agent }
    }

    /// Sends a query and returns the object `data`.
    fn post(&self, query: &str, variables: Value) -> Result<Value, Failure> {
        let fail = |status, message| Failure { status, message };
        let mut request = self.agent.post(&self.url);
        if !self.token.is_empty() {
            request = request.header("Authorization", format!("Bearer {}", self.token));
        }
        let mut response = request
            .header("Content-Type", "application/json")
            .header("Accept", "application/json")
            .send(json!({ "query": query, "variables": variables }).to_string())
            .map_err(|e| fail(0, format!("Cannot connect to AniList: {e}")))?;
        let status = response.status().as_u16();
        if status == 429 {
            let message = "AniList received too many requests. Try again in one minute.";
            return Err(fail(status, message.into()));
        }
        let body = response
            .body_mut()
            .with_config()
            .limit(64 << 20)
            .read_to_string()
            .map_err(|e| fail(0, format!("Cannot read the answer of AniList: {e}")))?;
        let bad_status = || format!("AniList sent the HTTP status {status}.");
        let mut body: Value =
            serde_json::from_str(&body).map_err(|_| fail(status.max(500), bad_status()))?;

        // An answer with an error can also contain a part of the data.
        if let Some(error) = body["errors"].as_array().and_then(|e| e.first()) {
            let validation = error["validation"]
                .as_object()
                .and_then(|v| v.values().next()?.get(0)?.as_str());
            let message = validation
                .or(error["message"].as_str())
                .unwrap_or("unknown error");
            if status == 401 || message == "Invalid token" {
                let message = "AniList refused the authorization. Log in to AniList again.";
                return Err(fail(401, message.into()));
            }
            let status = match error["status"].as_u64() {
                Some(code) => code as u16,
                None => status.max(400),
            };
            return Err(fail(status, format!("AniList: {message}")));
        }
        if status != 200 {
            return Err(fail(status, bad_status()));
        }
        Ok(body["data"].take())
    }

    fn search(&self, search: &Search, page: u32) -> Result<Found, Error> {
        let text = search.text.trim();
        let mut variables = json!({
            "page": page,
            "sort": [if text.is_empty() { "POPULARITY_DESC" } else { "SEARCH_MATCH" }],
        });
        // A variable with the value null is a filter for null, so each variable is optional.
        if !text.is_empty() {
            variables["query"] = text.into();
        }
        if let Some(season) = search.season {
            variables["season"] = format!("{season:?}").to_uppercase().into();
        }
        if let Some(year) = search.year {
            variables["year"] = year.into();
        }
        if !search.adult {
            variables["isAdult"] = false.into();
        }
        let data = self.post(&format!("{SEARCH}{MEDIA}"), variables)?;
        let page = &data["Page"];
        let media = page["media"].as_array().ok_or_else(unreadable)?;
        let anime: Option<_> = media.iter().map(parse_media).collect();
        Ok(Found {
            anime: anime.ok_or_else(unreadable)?,
            more: page["pageInfo"]["hasNextPage"].as_bool().unwrap_or(false),
        })
    }
}

impl Remote for AniList {
    // [impl->REQ-SYNC-FETCH] [impl->REQ-HAZARD-SYNC-ACCOUNT] [impl->REQ-HAZARD-SYNC-PARTIAL]
    fn fetch(&self, account: &str) -> Result<RemoteList, Error> {
        let viewer = self.post(VIEWER, json!({}))?;
        let name = viewer["Viewer"]["name"].as_str().ok_or_else(unreadable)?;
        if !name.eq_ignore_ascii_case(account) {
            return Err(Error {
                message: "The authorization belongs to a different AniList account.".into(),
                stops: true,
            });
        }
        let format = viewer["Viewer"]["mediaListOptions"]["scoreFormat"].as_str();
        let rating = rating(format.unwrap_or_default());

        let mut items = vec![];
        for chunk in 1.. {
            let query = format!("{LIST}{FRAGMENT}{MEDIA}");
            let data = self.post(&query, json!({ "userName": name, "chunk": chunk }))?;
            let collection = &data["MediaListCollection"];
            let lists = collection["lists"].as_array().ok_or_else(unreadable)?;
            let before = items.len();
            for list in lists {
                for entry in list["entries"].as_array().ok_or_else(unreadable)? {
                    items.push(parse_entry(entry).ok_or_else(unreadable)?);
                }
            }
            if !collection["hasNextChunk"]
                .as_bool()
                .ok_or_else(unreadable)?
            {
                break;
            }
            // Without this check, a defect of the service makes an endless loop.
            if items.len() == before {
                return Err(unreadable());
            }
        }
        Ok(RemoteList { rating, items })
    }

    // [impl->REQ-SYNC-SEND]
    fn send(&self, pending: &Pending) -> Result<Option<(Anime, ListEntry)>, Error> {
        if pending.change.removed.is_some() {
            return match self.post(DELETE, json!({ "id": pending.entry.id })) {
                Err(failure) if failure.status != 404 => Err(failure.into()),
                _ => Ok(None),
            };
        }
        let data = self.post(&format!("{SAVE}{FRAGMENT}{MEDIA}"), variables(pending))?;
        parse_entry(&data["SaveMediaListEntry"])
            .map(Some)
            .ok_or_else(unreadable)
    }
}

fn variables(pending: &Pending) -> Value {
    let entry = &pending.entry;
    let mut result = Map::new();
    result.insert("mediaId".into(), entry.anime_id.into());
    if entry.id != 0 {
        result.insert("id".into(), entry.id.into());
    }
    for field in pending.change.fields_to_send() {
        let (name, value) = match field {
            Field::Episode => ("progress", entry.watched_episodes.into()),
            Field::Score => ("scoreRaw", entry.score.into()),
            Field::Status if entry.rewatching => ("status", "REPEATING".into()),
            Field::Status => match STATUSES.iter().find(|s| s.1 == entry.status) {
                Some(status) => ("status", status.0.into()),
                None => continue,
            },
            Field::RewatchedTimes => ("repeat", entry.rewatched_times.into()),
            Field::DateStarted => ("startedAt", date_variable(entry.date_started)),
            Field::DateCompleted => ("completedAt", date_variable(entry.date_completed)),
            Field::Notes => ("notes", entry.notes.as_str().into()),
        };
        result.insert(name.into(), value);
    }
    result.into()
}

fn date_variable(date: FuzzyDate) -> Value {
    let part = |value: u16| Some(value).filter(|v| *v > 0);
    json!({
        "year": part(date.year),
        "month": part(date.month.into()),
        "day": part(date.day.into()),
    })
}

const STATUSES: [(&str, ListStatus); 6] = [
    ("CURRENT", ListStatus::Watching),
    ("COMPLETED", ListStatus::Completed),
    ("PAUSED", ListStatus::Paused),
    ("DROPPED", ListStatus::Dropped),
    ("PLANNING", ListStatus::Planning),
    ("REPEATING", ListStatus::Watching),
];

fn rating(name: &str) -> Rating {
    match name {
        "POINT_100" => Rating::AniList100,
        "POINT_10_DECIMAL" => Rating::AniList10Decimal,
        "POINT_5" => Rating::AniList5,
        "POINT_3" => Rating::AniList3,
        _ => Rating::AniList10,
    }
}

fn text(json: &Value) -> String {
    json.as_str().unwrap_or_default().into()
}

fn int(json: &Value) -> i32 {
    json.as_i64().unwrap_or(0).try_into().unwrap_or(0)
}

fn texts(json: &Value) -> Vec<String> {
    let items = json.as_array().into_iter().flatten();
    items.map(text).filter(|t| !t.is_empty()).collect()
}

fn date(json: &Value) -> FuzzyDate {
    let part = |name| json[name].as_u64().unwrap_or(0);
    FuzzyDate::new(part("year") as u16, part("month") as u8, part("day") as u8)
}

fn parse_entry(json: &Value) -> Option<(Anime, ListEntry)> {
    let anime = parse_media(&json["media"])?;
    let status = json["status"].as_str()?;
    let entry = ListEntry {
        id: json["id"].as_i64()?,
        anime_id: anime.id,
        watched_episodes: int(&json["progress"]),
        score: int(&json["score"]),
        status: STATUSES.iter().find(|s| s.0 == status)?.1,
        rewatched_times: int(&json["repeat"]),
        rewatching: status == "REPEATING",
        date_started: date(&json["startedAt"]),
        date_completed: date(&json["completedAt"]),
        last_updated: json["updatedAt"].as_i64().unwrap_or(0),
        notes: text(&json["notes"]),
    };
    Some((anime, entry))
}

fn parse_media(json: &Value) -> Option<Anime> {
    let id = Some(int(&json["id"])).filter(|id| *id != 0)?;
    let mut synonyms = texts(&json["synonyms"]);
    let mut japanese = text(&json["title"]["native"]);
    if json["countryOfOrigin"] != "JP" && !japanese.is_empty() {
        synonyms.insert(0, std::mem::take(&mut japanese));
    }
    let companies = |main: bool| {
        let edges = json["studios"]["edges"].as_array().into_iter().flatten();
        edges
            .filter(|e| e["isMain"].as_bool().unwrap_or(false) == main)
            .map(|e| text(&e["node"]["name"]))
            .collect()
    };
    Some(Anime {
        id,
        romaji: text(&json["title"]["romaji"]),
        english: text(&json["title"]["english"]),
        japanese,
        synonyms,
        user_titles: Vec::new(),
        kind: match json["format"].as_str().unwrap_or_default() {
            "TV" | "TV_SHORT" => AnimeType::Tv,
            "MOVIE" => AnimeType::Movie,
            "SPECIAL" => AnimeType::Special,
            "OVA" => AnimeType::Ova,
            "ONA" => AnimeType::Ona,
            "MUSIC" => AnimeType::Music,
            _ => AnimeType::Unknown,
        },
        status: match json["status"].as_str().unwrap_or_default() {
            "FINISHED" => AiringStatus::Finished,
            "RELEASING" => AiringStatus::Airing,
            "NOT_YET_RELEASED" | "CANCELLED" => AiringStatus::NotYetAired,
            _ => AiringStatus::Unknown,
        },
        episode_count: int(&json["episodes"]),
        episode_length: int(&json["duration"]),
        date_started: date(&json["startDate"]),
        date_finished: date(&json["endDate"]),
        image_url: text(&json["coverImage"]["extraLarge"]),
        genres: texts(&json["genres"]),
        tags: json["tags"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|t| !t["isMediaSpoiler"].as_bool().unwrap_or(false))
            .map(|t| text(&t["name"]))
            .filter(|t| !t.is_empty())
            .collect(),
        producers: companies(false),
        studios: companies(true),
        score: int(&json["averageScore"]) as f32 / 10.0,
        synopsis: text(&json["description"]),
        last_aired_episode: (int(&json["nextAiringEpisode"]["episode"]) - 1).max(0),
        next_episode_time: json["nextAiringEpisode"]["airingAt"]
            .as_i64()
            .unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::thread::JoinHandle;

    use super::*;
    use crate::changes::Change;

    const TOKEN: &str = "secret-token";

    // [unit->REQ-SYNC-FETCH]
    #[test]
    fn reads_the_expiry_of_a_token() {
        assert_eq!(
            token_expiry("eyJhbGciOiJSUzI1NiJ9.eyJzdWIiOiI3IiwiZXhwIjoxNzk3NDExMjY1fQ.sig"),
            Some(1_797_411_265)
        );
        assert_eq!(token_expiry(TOKEN), None);
        assert_eq!(token_expiry("a.%%%.c"), None);
    }

    fn server(answers: Vec<(u16, Value)>) -> (AniList, JoinHandle<Vec<Value>>) {
        server_for(TOKEN, answers)
    }

    /// Gives one answer to each request, and returns the variables of the requests.
    fn server_for(
        token: &'static str,
        answers: Vec<(u16, Value)>,
    ) -> (AniList, JoinHandle<Vec<Value>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let thread = std::thread::spawn(move || {
            let answer = |(status, body): (u16, Value)| {
                let mut stream = listener.accept().unwrap().0;
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let (mut length, mut authorized) = (0, false);
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    let line = line.trim().to_lowercase();
                    if let Some(value) = line.strip_prefix("content-length:") {
                        length = value.trim().parse().unwrap();
                    }
                    authorized |= line.starts_with("authorization:");
                    if line.is_empty() {
                        break;
                    }
                }
                assert_eq!(authorized, !token.is_empty());
                let mut request = vec![0; length];
                reader.read_exact(&mut request).unwrap();
                let body = body.to_string();
                write!(
                    stream,
                    "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
                .unwrap();
                let mut request: Value = serde_json::from_slice(&request).unwrap();
                request["variables"].take()
            };
            answers.into_iter().map(answer).collect()
        });
        (AniList::with_url(url, token.into()), thread)
    }

    fn viewer(name: &str) -> (u16, Value) {
        let options = json!({ "scoreFormat": "POINT_5" });
        let viewer = json!({ "name": name, "mediaListOptions": options });
        (200, json!({ "data": { "Viewer": viewer } }))
    }

    fn entry(id: i32) -> Value {
        json!({
            "id": 5_000_000_000_i64, "status": "REPEATING", "score": 70, "progress": 3,
            "repeat": 1, "notes": null, "updatedAt": 1_700_000_000,
            "startedAt": { "year": 2024, "month": 5, "day": null },
            "completedAt": { "year": null, "month": null, "day": null },
            "media": {
                "id": id, "format": "TV_SHORT", "status": "RELEASING", "episodes": null,
                "countryOfOrigin": "CN", "synonyms": ["S"], "averageScore": 81,
                "title": { "romaji": "R", "english": null, "native": "N" },
                "studios": { "edges": [
                    { "isMain": true, "node": { "name": "Studio" } },
                    { "isMain": false, "node": { "name": "Producer" } },
                ] },
                "nextAiringEpisode": { "episode": 5, "airingAt": 1800000000 },
                "tags": [
                    { "name": "Tag", "isMediaSpoiler": false },
                    { "name": "Spoiler", "isMediaSpoiler": true },
                ],
            },
        })
    }

    fn chunk(entries: Value, next: bool) -> (u16, Value) {
        let collection = json!({ "hasNextChunk": next, "lists": [{ "entries": entries }] });
        (
            200,
            json!({ "data": { "MediaListCollection": collection } }),
        )
    }

    fn failure(status: u16, message: &str) -> (u16, Value) {
        let error = json!({ "message": message, "status": status });
        (status, json!({ "errors": [error], "data": null }))
    }

    fn pending(fields: &[Field], entry: ListEntry) -> Pending {
        let change = Change {
            fields: fields.iter().copied().collect(),
            ..Default::default()
        };
        Pending { entry, change }
    }

    // [unit->REQ-SYNC-FETCH] [unit->REQ-AIRING-NEXT] [unit->REQ-INFO-DETAILS]
    #[test]
    fn gets_all_chunks_of_the_list() {
        let answers = vec![
            viewer("User"),
            chunk(json!([entry(1), entry(2)]), true),
            chunk(json!([entry(3)]), false),
        ];
        let (client, requests) = server(answers);
        let list = client.fetch("user").unwrap();
        let ids: Vec<_> = list.items.iter().map(|i| i.0.id).collect();
        assert_eq!(ids, [1, 2, 3]);
        assert_eq!(list.rating, Rating::AniList5);
        let requests = requests.join().unwrap();
        assert_eq!(requests[2], json!({ "userName": "User", "chunk": 2 }));

        let (anime, entry) = &list.items[0];
        assert_eq!(anime.kind, AnimeType::Tv);
        assert_eq!(anime.synonyms, ["N", "S"]);
        assert_eq!((&*anime.japanese, anime.last_aired_episode), ("", 4));
        assert_eq!(anime.next_episode_time, 1800000000);
        assert_eq!(anime.tags, ["Tag"]);
        assert_eq!(
            (&*anime.studios[0], &*anime.producers[0]),
            ("Studio", "Producer")
        );
        assert_eq!((entry.id, entry.score), (5_000_000_000, 70));
        assert_eq!(
            (entry.status, entry.rewatching),
            (ListStatus::Watching, true)
        );
        assert_eq!(entry.date_started, FuzzyDate::new(2024, 5, 0));
        assert!(entry.date_completed.is_empty());
    }

    // [unit->REQ-SEARCH] [unit->REQ-HAZARD-TOKEN-SECRET]
    #[test]
    fn a_search_uses_only_the_selected_filters_and_no_token() {
        let found = json!({ "pageInfo": { "hasNextPage": true }, "media": [entry(1)["media"]] });
        let found = (200, json!({ "data": { "Page": found } }));
        let broken = (
            200,
            json!({ "data": { "Page": { "media": [{ "id": null }] } } }),
        );
        let (client, requests) = server_for("", vec![found.clone(), found, broken]);
        let by_text = Search {
            text: " Title ".into(),
            ..Default::default()
        };
        let by_season = Search {
            season: Some(Season::Fall),
            year: Some(2026),
            adult: true,
            ..Default::default()
        };
        let result = client.search(&by_text, 1).unwrap();
        assert_eq!((result.anime[0].id, result.more), (1, true));
        client.search(&by_season, 2).unwrap();
        assert!(client.search(&by_season, 3).is_err());

        let requests = requests.join().unwrap();
        let text =
            json!({ "page": 1, "sort": ["SEARCH_MATCH"], "query": "Title", "isAdult": false });
        assert_eq!(requests[0], text);
        let season =
            json!({ "page": 2, "sort": ["POPULARITY_DESC"], "season": "FALL", "year": 2026 });
        assert_eq!(requests[1], season);
    }

    /// Sends the real queries that need no account: `cargo test -p taiga-core live -- --ignored`
    #[test]
    #[ignore = "needs a connection to AniList"]
    fn live_search() {
        let by_season = Search {
            season: Some(Season::Fall),
            year: Some(2016),
            ..Default::default()
        };
        let found = super::search(&by_season, 1).unwrap();
        assert_eq!((found.anime.len(), found.more), (50, true));
        assert!(found.anime.iter().all(|a| !a.image_url.is_empty()));
        let by_text = Search {
            text: "sousou no frieren".into(),
            ..Default::default()
        };
        let found = super::search(&by_text, 1).unwrap();
        assert!(
            found
                .anime
                .iter()
                .any(|a| a.id == 154587 && a.episode_count == 28)
        );
    }

    // [unit->REQ-HAZARD-SYNC-ACCOUNT]
    #[test]
    fn refuses_the_authorization_of_a_different_account() {
        let (client, requests) = server(vec![viewer("Other")]);
        assert!(client.fetch("user").is_err());
        assert_eq!(requests.join().unwrap().len(), 1);
    }

    // [unit->REQ-HAZARD-SYNC-PARTIAL]
    #[test]
    fn a_partial_list_is_an_error() {
        let mut no_status = entry(2);
        no_status["status"] = Value::Null;
        let mut partial = chunk(json!([entry(1)]), false);
        partial.1["errors"] = json!([{ "message": "Timeout" }]);
        for answer in [
            chunk(json!([entry(1), no_status]), false),
            chunk(json!([entry(1), { "id": 1 }]), false),
            chunk(Value::Null, false),
            chunk(json!([]), true),
            partial,
            (200, json!({ "data": { "MediaListCollection": null } })),
            failure(500, "Internal Server Error"),
        ] {
            let (client, _) = server(vec![viewer("user"), answer]);
            assert!(client.fetch("user").is_err());
        }
        // The second chunk fails.
        let answers = vec![
            viewer("user"),
            chunk(json!([entry(1)]), true),
            failure(429, ""),
        ];
        assert!(server(answers).0.fetch("user").is_err());
    }

    // [unit->REQ-SYNC-SEND]
    #[test]
    fn sends_only_the_changed_fields() {
        let saved = json!({ "data": { "SaveMediaListEntry": entry(1) } });
        let (client, requests) = server(vec![(200, saved)]);
        let local = ListEntry {
            id: 9,
            anime_id: 1,
            watched_episodes: 3,
            score: 70,
            status: ListStatus::Paused,
            ..Default::default()
        };
        let fields = [Field::Episode, Field::Status, Field::DateCompleted];
        let answer = client.send(&pending(&fields, local)).unwrap().unwrap();
        assert_eq!(answer.1.id, 5_000_000_000);
        let empty = json!({ "year": null, "month": null, "day": null });
        let expected = json!({
            "id": 9, "mediaId": 1, "progress": 3, "status": "PAUSED", "completedAt": empty,
        });
        assert_eq!(requests.join().unwrap(), [expected]);
    }

    // [unit->REQ-SYNC-SEND]
    #[test]
    fn a_removal_of_a_missing_entry_is_complete() {
        let deleted = json!({ "data": { "DeleteMediaListEntry": { "deleted": true } } });
        let answers = vec![
            (200, deleted),
            failure(404, "Not Found."),
            failure(400, "No"),
        ];
        let (client, requests) = server(answers);
        let entry = ListEntry {
            id: 9,
            ..Default::default()
        };
        let mut removal = pending(&[], entry.clone());
        removal.change.removed = Some(entry);
        assert!(client.send(&removal).unwrap().is_none());
        assert!(client.send(&removal).unwrap().is_none());
        assert!(!client.send(&removal).unwrap_err().stops);
        assert_eq!(requests.join().unwrap()[0], json!({ "id": 9 }));
    }

    // [unit->REQ-SYNC-SEND] [unit->REQ-HAZARD-TOKEN-SECRET]
    #[test]
    fn explains_each_failure_without_the_token() {
        let validation = json!({ "message": "validation", "status": 400,
            "validation": { "progress": ["The progress is too high."] } });
        let again = "Log in to AniList again";
        for (answer, stops, text) in [
            (failure(401, "Unauthorized."), true, again),
            (failure(400, "Invalid token"), true, again),
            (failure(429, "Too Many Requests."), true, "too many"),
            (failure(503, "Down"), true, "Down"),
            (
                (400, json!({ "errors": [validation] })),
                false,
                "The progress is too high.",
            ),
        ] {
            let (client, _) = server(vec![answer]);
            let change = pending(&[Field::Episode], ListEntry::default());
            let error = client.send(&change).unwrap_err();
            assert_eq!(error.stops, stops, "{text}");
            assert!(error.message.contains(text), "{}", error.message);
            assert!(!error.message.contains(TOKEN));
        }
        let closed = AniList::with_url("http://127.0.0.1:1".into(), TOKEN.into());
        let error = closed.fetch("user").unwrap_err();
        assert!(error.stops && !error.message.contains(TOKEN));
    }
}

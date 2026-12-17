//! Edits of the anime list, the queue of changes, and the merge with the list of the service.
//! Source: upstream `sync/list_updates.cpp`, `sync/queue.cpp`, and `media/anime_list_utils.cpp`.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::{Anime, Data, FuzzyDate, ListEntry, ListStatus, Rating, Watched};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Field {
    Episode,
    Score,
    /// The list status and the rewatch flag. AniList keeps them in one value.
    Status,
    RewatchedTimes,
    DateStarted,
    DateCompleted,
    Notes,
}

impl Field {
    pub const ALL: [Self; 7] = [
        Self::Episode,
        Self::Score,
        Self::Status,
        Self::RewatchedTimes,
        Self::DateStarted,
        Self::DateCompleted,
        Self::Notes,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Episode => "episode",
            Self::Score => "score",
            Self::Status => "status",
            Self::RewatchedTimes => "times rewatched",
            Self::DateStarted => "start date",
            Self::DateCompleted => "completion date",
            Self::Notes => "notes",
        }
    }

    fn copy(self, from: &ListEntry, to: &mut ListEntry) {
        match self {
            Self::Episode => to.watched_episodes = from.watched_episodes,
            Self::Score => to.score = from.score,
            Self::Status => {
                to.status = from.status;
                to.rewatching = from.rewatching;
            }
            Self::RewatchedTimes => to.rewatched_times = from.rewatched_times,
            Self::DateStarted => to.date_started = from.date_started,
            Self::DateCompleted => to.date_completed = from.date_completed,
            Self::Notes => to.notes.clone_from(&from.notes),
        }
    }

    fn differs(self, a: &ListEntry, b: &ListEntry) -> bool {
        let mut copy = b.clone();
        self.copy(a, &mut copy);
        copy != *b
    }
}

/// A change of one list entry that the service does not have yet.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Change {
    /// The edited fields. They stay here after a removal, because the user can discard the removal.
    pub fields: BTreeSet<Field>,
    /// The user added the entry here. `fields` contains only the edits after that.
    #[serde(default)]
    pub added: bool,
    /// The entry that the user removed from the list.
    pub removed: Option<ListEntry>,
    /// The reason why the service refused the change.
    pub error: String,
}

impl Change {
    /// The fields that the service must get. A new entry needs all of them.
    pub fn fields_to_send(&self) -> Vec<Field> {
        match self.added {
            true => Field::ALL.into(),
            false => self.fields.iter().copied().collect(),
        }
    }
}

/// A change with the values to send.
#[derive(Clone, Debug, PartialEq)]
pub struct Pending {
    pub entry: ListEntry,
    pub change: Change,
}

/// The complete list of the account on the service.
#[derive(Clone, Debug)]
pub struct RemoteList {
    pub rating: Rating,
    pub items: Vec<(Anime, ListEntry)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    pub message: String,
    /// The next requests will fail too, for example because there is no connection.
    pub stops: bool,
}

/// An anime list service. The calls block.
pub trait Remote: Send {
    /// Gets the complete list, or fails. `account` is the name of the owner of the list.
    fn fetch(&self, account: &str) -> Result<RemoteList, Error>;
    /// Sends one change. The answer is the new entry, or nothing after a removal.
    fn send(&self, pending: &Pending) -> Result<Option<(Anime, ListEntry)>, Error>;
}

// [impl->REQ-EDIT-ENTRY]
/// Saves an entry, and puts the fields that are different in the queue.
pub fn edit(data: &mut Data, mut entry: ListEntry, now: i64) {
    let new = ListEntry {
        anime_id: entry.anime_id,
        ..Default::default()
    };
    let previous = data.entries.get(&entry.anime_id).unwrap_or(&new);
    let different = |f: &Field| f.differs(&entry, previous);
    let fields: Vec<_> = Field::ALL.into_iter().filter(different).collect();
    if fields.is_empty() {
        return;
    }
    // [impl->REQ-HISTORY-OWN]
    if entry.watched_episodes > previous.watched_episodes {
        data.history.push(Watched {
            anime_id: entry.anime_id,
            episode: entry.watched_episodes,
            time: now,
        });
    }
    entry.last_updated = now;
    let change = data.changes.entry(entry.anime_id).or_default();
    change.fields.extend(fields);
    change.error.clear();
    data.entries.insert(entry.anime_id, entry);
}

// [impl->REQ-ADD-ENTRY] [impl->REQ-HAZARD-ADD-OVERWRITE]
/// Adds an anime to the list. An entry that is in the list does not change.
pub fn add(data: &mut Data, anime_id: i32, status: ListStatus, now: i64) {
    let Some(anime) = data.anime.get(&anime_id) else {
        return;
    };
    if data.entries.contains_key(&anime_id) {
        return;
    }
    if data.changes.contains_key(&anime_id) {
        // The removal is still in the queue, so the service has the entry. This is an edit of it.
        discard(data, anime_id);
        if let Some(mut entry) = data.entries.get(&anime_id).cloned() {
            entry.status = status;
            entry.rewatching = false;
            edit(data, entry, now);
        }
        return;
    }
    let completed = status == ListStatus::Completed;
    let entry = ListEntry {
        anime_id,
        status,
        watched_episodes: if completed {
            anime.episode_count.max(0)
        } else {
            0
        },
        last_updated: now,
        ..Default::default()
    };
    let change = Change {
        added: true,
        ..Default::default()
    };
    data.entries.insert(anime_id, entry);
    data.changes.insert(anime_id, change);
}

/// Puts the fields that the user edited in the current entry, which can be newer than `original`.
pub fn rebase(original: &ListEntry, edited: &ListEntry, current: Option<&ListEntry>) -> ListEntry {
    let Some(current) = current else {
        // A synchronization removed the entry, so the service needs a new entry.
        return ListEntry {
            id: 0,
            ..edited.clone()
        };
    };
    let mut entry = current.clone();
    for field in Field::ALL {
        if field.differs(edited, original) {
            field.copy(edited, &mut entry);
        }
    }
    entry
}

// [impl->REQ-EDIT-WATCHED]
/// The entry after the user watched the episode `number`.
pub fn watched(anime: &Anime, entry: &ListEntry, number: i32, today: FuzzyDate) -> ListEntry {
    let mut entry = entry.clone();
    let last = anime.episode_count > 0 && number == anime.episode_count;
    entry.watched_episodes = number;
    if number == 1 && entry.date_started.is_empty() {
        entry.date_started = today;
    }
    if last && entry.date_completed.is_empty() {
        entry.date_completed = today;
    }
    if last && entry.rewatching {
        entry.rewatching = false;
        entry.rewatched_times += 1;
    }
    if last {
        entry.status = ListStatus::Completed;
    } else if !entry.rewatching {
        entry.status = ListStatus::Watching;
    }
    entry
}

/// Removes an entry from the list, and puts the removal in the queue.
pub fn remove(data: &mut Data, anime_id: i32) {
    if let Some(entry) = data.entries.remove(&anime_id) {
        if data.changes.get(&anime_id).is_some_and(|c| c.added) {
            // The service did not get the entry. If it has an older one, that one must stay.
            data.changes.remove(&anime_id);
            return;
        }
        let change = data.changes.entry(anime_id).or_default();
        change.removed = Some(entry);
        change.error.clear();
    }
}

/// Takes a change out of the queue. A removed entry comes back immediately, and an added entry goes
/// away. The next synchronization restores the other values.
pub fn discard(data: &mut Data, anime_id: i32) {
    let Some(mut change) = data.changes.remove(&anime_id) else {
        return;
    };
    if change.added {
        data.entries.remove(&anime_id);
    }
    if let Some(entry) = change.removed.take() {
        data.entries.insert(anime_id, entry);
        if !change.fields.is_empty() {
            data.changes.insert(anime_id, change);
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Merged {
    pub added: usize,
    pub removed: usize,
    /// The list contains an anime that was not in the database.
    pub new_anime: bool,
}

// [impl->REQ-SYNC-FETCH] [impl->REQ-HAZARD-EDIT-LOST]
/// Replaces the local list with the list of the service, but keeps each field that waits in the
/// queue.
pub fn merge(data: &mut Data, remote: RemoteList) -> Merged {
    let mut result = Merged::default();
    data.rating = remote.rating;
    let mut local = std::mem::take(&mut data.entries);

    // An entry can occur more than one time, because a custom list repeats it.
    let items: BTreeMap<i32, _> = remote.items.into_iter().map(|i| (i.0.id, i)).collect();
    // If the service does not have an entry, its removal is complete.
    data.changes
        .retain(|id, c| c.removed.is_none() || items.contains_key(id));

    for (id, (anime, mut entry)) in items {
        result.new_anime |= !data.anime.contains_key(&id);
        update_anime(data, anime);
        let previous = local.remove(&id);
        if let Some(change) = data.changes.get_mut(&id) {
            if let Some(removed) = &mut change.removed {
                removed.id = entry.id;
                continue;
            }
            // The entry is not new for the service. Only the later edits can change it.
            change.added = false;
            if let Some(previous) = &previous {
                change.fields.retain(|f| f.differs(previous, &entry));
                for field in &change.fields {
                    field.copy(previous, &mut entry);
                }
                if change.fields.is_empty() {
                    data.changes.remove(&id);
                } else {
                    entry.last_updated = previous.last_updated;
                }
            }
        }
        result.added += usize::from(previous.is_none());
        data.entries.insert(id, entry);
    }

    // The service does not have the entries that are still in `local`.
    for (id, mut entry) in local {
        match data.changes.get_mut(&id) {
            // The user edited the entry here, so the service must get it again in full.
            Some(change) => {
                entry.id = 0;
                if !change.added {
                    change.fields.extend(Field::ALL);
                }
                data.entries.insert(id, entry);
            }
            None => result.removed += 1,
        }
    }
    result
}

/// Puts new details in the anime database.
pub fn update_anime(data: &mut Data, mut anime: Anime) {
    if let Some(previous) = data.anime.get_mut(&anime.id) {
        anime.user_titles = std::mem::take(&mut previous.user_titles);
    }
    data.anime.insert(anime.id, anime);
}

// [impl->REQ-SYNC-SEND]
/// The changes to send.
pub fn pending(data: &Data) -> Vec<Pending> {
    let pending = |(id, change): (&i32, &Change)| {
        let entry = change.removed.as_ref().or_else(|| data.entries.get(id))?;
        Some(Pending {
            entry: entry.clone(),
            change: change.clone(),
        })
    };
    data.changes.iter().filter_map(pending).collect()
}

// [impl->REQ-SYNC-SEND] [impl->REQ-HAZARD-EDIT-LOST]
/// Records the answer of the service to one change.
pub fn complete(
    data: &mut Data,
    sent: &Pending,
    answer: Result<Option<(Anime, ListEntry)>, Error>,
) {
    let id = sent.entry.anime_id;
    let remote = match answer {
        Ok(remote) => remote,
        Err(error) => {
            // A connection failure is not a property of this change.
            if let Some(change) = data.changes.get_mut(&id).filter(|_| !error.stops) {
                change.error = error.message;
            }
            return;
        }
    };
    let same = pending(data).contains(sent);
    if same {
        data.changes.remove(&id);
    }
    let Some((anime, entry)) = remote else {
        return;
    };
    update_anime(data, anime);
    if same {
        data.entries.insert(id, entry);
        return;
    }
    // The user changed the entry during the request. The change stays in the queue.
    let Some(change) = data.changes.get_mut(&id) else {
        // The user removed a new entry while the service added it.
        let change = Change {
            removed: Some(entry),
            ..Default::default()
        };
        data.changes.insert(id, change);
        return;
    };
    change.added = false;
    if let Some(local) = change.removed.as_mut().or(data.entries.get_mut(&id)) {
        local.id = entry.id;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Service;

    fn anime(id: i32) -> Anime {
        Anime {
            id,
            episode_count: 12,
            ..Default::default()
        }
    }

    fn entry(anime_id: i32, watched_episodes: i32) -> ListEntry {
        ListEntry {
            id: 100 + i64::from(anime_id),
            anime_id,
            watched_episodes,
            status: ListStatus::Watching,
            ..Default::default()
        }
    }

    fn data(entries: &[ListEntry]) -> Data {
        let mut data = Data::empty(Service::AniList, Rating::AniList10);
        for entry in entries {
            data.anime.insert(entry.anime_id, anime(entry.anime_id));
            data.entries.insert(entry.anime_id, entry.clone());
        }
        data
    }

    fn remote(entries: &[ListEntry]) -> RemoteList {
        let item = |e: &ListEntry| (anime(e.anime_id), e.clone());
        RemoteList {
            rating: Rating::AniList100,
            items: entries.iter().map(item).collect(),
        }
    }

    fn fields(data: &Data, id: i32) -> Vec<Field> {
        data.changes[&id].fields.iter().copied().collect()
    }

    fn id_and_episode(data: &Data) -> (i64, i32) {
        (data.entries[&1].id, data.entries[&1].watched_episodes)
    }

    // [unit->REQ-HISTORY-OWN]
    #[test]
    fn a_higher_episode_makes_a_history_item() {
        let mut data = data(&[entry(1, 2)]);
        edit(&mut data, entry(1, 3), 50);
        edit(&mut data, entry(1, 1), 60);
        let mut notes = entry(1, 1);
        notes.notes = "Good".into();
        edit(&mut data, notes, 70);
        edit(&mut data, entry(2, 4), 80);
        let watched = Watched {
            anime_id: 1,
            episode: 3,
            time: 50,
        };
        let new = Watched {
            anime_id: 2,
            episode: 4,
            time: 80,
        };
        assert_eq!(data.history, [watched, new]);
    }

    // [unit->REQ-EDIT-ENTRY]
    #[test]
    fn an_edit_queues_only_the_different_fields() {
        let mut data = data(&[entry(1, 2)]);
        edit(&mut data, entry(1, 2), 50);
        assert!(data.changes.is_empty());

        edit(&mut data, entry(1, 3), 50);
        let mut next = data.entries[&1].clone();
        next.notes = "Good".into();
        edit(&mut data, next, 60);
        assert_eq!(fields(&data, 1), [Field::Episode, Field::Notes]);
        assert_eq!(data.entries[&1].last_updated, 60);
    }

    // [unit->REQ-EDIT-ENTRY]
    #[test]
    fn a_discarded_removal_restores_the_entry() {
        let mut data = data(&[entry(1, 2)]);
        edit(&mut data, entry(1, 3), 50);
        let edited = data.entries[&1].clone();
        remove(&mut data, 1);
        assert!(data.entries.is_empty());
        assert_eq!(pending(&data)[0].entry.id, 101);
        discard(&mut data, 1);
        assert_eq!(data.entries[&1], edited);
        // The edit before the removal still waits.
        assert_eq!(fields(&data, 1), [Field::Episode]);
        discard(&mut data, 1);
        assert!(data.changes.is_empty());
    }

    /// A list without the anime 1, which the user then adds.
    fn data_with_added(status: ListStatus) -> Data {
        let mut data = data(&[]);
        data.anime.insert(1, anime(1));
        add(&mut data, 1, status, 50);
        data
    }

    // [unit->REQ-ADD-ENTRY]
    #[test]
    fn a_new_entry_goes_to_the_service_in_full() {
        let mut data = data_with_added(ListStatus::Completed);
        assert_eq!(id_and_episode(&data), (0, 12));
        add(&mut data, 1, ListStatus::Dropped, 60);
        assert_eq!(data.entries[&1].status, ListStatus::Completed);

        merge(&mut data, remote(&[]));
        let sent = pending(&data);
        assert_eq!(sent[0].change.fields_to_send(), Field::ALL);
        complete(&mut data, &sent[0], Ok(Some((anime(1), entry(1, 12)))));
        assert!(data.changes.is_empty());
        assert_eq!(id_and_episode(&data), (101, 12));
    }

    // [unit->REQ-HAZARD-ADD-OVERWRITE]
    #[test]
    fn a_new_entry_does_not_replace_an_entry_of_the_service() {
        let old = ListEntry {
            status: ListStatus::Completed,
            score: 90,
            ..entry(1, 12)
        };
        let mut data = data_with_added(ListStatus::Planning);
        merge(&mut data, remote(std::slice::from_ref(&old)));
        assert_eq!(data.entries[&1], old);
        assert!(data.changes.is_empty());

        // An edit after the addition is intentional.
        let mut data = data_with_added(ListStatus::Planning);
        let mut edited = data.entries[&1].clone();
        edited.notes = "Good".into();
        edit(&mut data, edited, 60);
        merge(&mut data, remote(std::slice::from_ref(&old)));
        assert_eq!(data.entries[&1].status, ListStatus::Completed);
        assert_eq!(data.entries[&1].notes, "Good");
        assert_eq!(pending(&data)[0].change.fields_to_send(), [Field::Notes]);
    }

    // [unit->REQ-HAZARD-ADD-OVERWRITE]
    #[test]
    fn the_removal_of_a_new_entry_does_not_go_to_the_service() {
        for cancel in [remove, discard] {
            let mut data = data_with_added(ListStatus::Planning);
            cancel(&mut data, 1);
            assert!(data.entries.is_empty() && data.changes.is_empty());
        }
        // But the service gets the removal if the addition is already on its way.
        let mut data = data_with_added(ListStatus::Planning);
        let sent = pending(&data);
        remove(&mut data, 1);
        complete(&mut data, &sent[0], Ok(Some((anime(1), entry(1, 0)))));
        assert!(data.entries.is_empty());
        assert_eq!(pending(&data)[0].entry.id, 101);
    }

    // [unit->REQ-ADD-ENTRY]
    #[test]
    fn a_removed_entry_that_comes_back_keeps_its_data() {
        let scored = ListEntry {
            score: 90,
            ..entry(1, 5)
        };
        let mut data = data(&[scored]);
        remove(&mut data, 1);
        add(&mut data, 1, ListStatus::Paused, 60);
        assert_eq!(
            (id_and_episode(&data), data.entries[&1].score),
            ((101, 5), 90)
        );
        assert_eq!(fields(&data, 1), [Field::Status]);
    }

    // [unit->REQ-HAZARD-EDIT-LOST]
    #[test]
    fn an_edit_during_an_addition_stays_in_the_queue() {
        let mut data = data_with_added(ListStatus::Watching);
        let sent = pending(&data);
        let mut edited = data.entries[&1].clone();
        edited.watched_episodes = 1;
        edit(&mut data, edited, 60);
        complete(&mut data, &sent[0], Ok(Some((anime(1), entry(1, 0)))));
        assert_eq!(id_and_episode(&data), (101, 1));
        assert_eq!(pending(&data)[0].change.fields_to_send(), [Field::Episode]);
    }

    // [unit->REQ-EDIT-WATCHED]
    #[test]
    fn the_first_and_the_last_episode_set_the_dates_and_the_status() {
        let today = FuzzyDate::new(2026, 12, 16);
        let planned = ListEntry {
            status: ListStatus::Planning,
            ..entry(1, 0)
        };
        let first = watched(&anime(1), &planned, 1, today);
        assert_eq!(first.status, ListStatus::Watching);
        assert_eq!(first.date_started, today);
        assert!(first.date_completed.is_empty());

        let last = watched(&anime(1), &first, 12, today);
        assert_eq!(last.status, ListStatus::Completed);
        assert_eq!(last.date_completed, today);

        let again = ListEntry {
            rewatching: true,
            ..entry(1, 11)
        };
        let again = watched(&anime(1), &again, 12, today);
        assert_eq!((again.rewatching, again.rewatched_times), (false, 1));
        assert_eq!(again.status, ListStatus::Completed);
    }

    // [unit->REQ-HAZARD-EDIT-LOST]
    #[test]
    fn an_open_dialog_does_not_undo_a_merge() {
        let scored = ListEntry {
            score: 90,
            ..entry(1, 2)
        };
        let result = rebase(&entry(1, 2), &scored, Some(&entry(1, 5)));
        assert_eq!((result.watched_episodes, result.score), (5, 90));
        let result = rebase(&entry(1, 2), &scored, None);
        assert_eq!((result.id, result.watched_episodes), (0, 2));
    }

    // [unit->REQ-SYNC-FETCH]
    #[test]
    fn a_merge_takes_the_list_of_the_service() {
        let mut data = data(&[entry(1, 2), entry(2, 5)]);
        data.anime.get_mut(&1).unwrap().user_titles = vec!["Mine".into()];
        // A custom list repeats the entry 1.
        let list = remote(&[entry(1, 4), entry(1, 4), entry(3, 0)]);
        let merged = merge(&mut data, list);
        let expected = Merged {
            added: 1,
            removed: 1,
            new_anime: true,
        };
        assert_eq!(merged, expected);
        assert_eq!(data.entries.keys().copied().collect::<Vec<_>>(), [1, 3]);
        assert_eq!(data.entries[&1].watched_episodes, 4);
        assert_eq!(data.anime[&1].user_titles, ["Mine"]);
        assert_eq!(data.rating, Rating::AniList100);
    }

    // [unit->REQ-HAZARD-EDIT-LOST]
    #[test]
    fn a_merge_keeps_the_edits_from_the_two_sides() {
        let mut data = data(&[entry(1, 2)]);
        edit(&mut data, entry(1, 3), 50);
        let other = ListEntry {
            score: 90,
            ..entry(1, 2)
        };
        merge(&mut data, remote(&[other]));
        let local = &data.entries[&1];
        assert_eq!((local.watched_episodes, local.score), (3, 90));
        assert_eq!(fields(&data, 1), [Field::Episode]);

        // The service has the same value, so there is nothing to send.
        merge(&mut data, remote(&[entry(1, 3)]));
        assert!(data.changes.is_empty());
    }

    // [unit->REQ-HAZARD-EDIT-LOST]
    #[test]
    fn a_merge_keeps_an_edited_entry_that_the_service_does_not_have() {
        let mut data = data(&[entry(1, 2)]);
        edit(&mut data, entry(1, 3), 50);
        merge(&mut data, remote(&[]));
        assert_eq!(id_and_episode(&data), (0, 3));
        assert_eq!(fields(&data, 1), Field::ALL);
    }

    // [unit->REQ-HAZARD-EDIT-LOST]
    #[test]
    fn a_merge_keeps_a_removal_until_the_service_does_it() {
        let mut data = data(&[entry(1, 2)]);
        remove(&mut data, 1);
        let other = ListEntry {
            id: 7,
            ..entry(1, 2)
        };
        merge(&mut data, remote(&[other]));
        assert!(data.entries.is_empty());
        assert_eq!(pending(&data)[0].entry.id, 7);
        merge(&mut data, remote(&[]));
        assert!(data.changes.is_empty());
    }

    // [unit->REQ-SYNC-SEND]
    #[test]
    fn an_answer_empties_the_queue() {
        let mut data = data(&[entry(1, 2), entry(2, 0)]);
        edit(&mut data, entry(1, 3), 50);
        remove(&mut data, 2);
        let sent = pending(&data);
        let answer = ListEntry {
            last_updated: 99,
            ..entry(1, 3)
        };
        let reply = Ok(Some((anime(1), answer.clone())));
        complete(&mut data, &sent[0], reply);
        complete(&mut data, &sent[1], Ok(None));
        assert!(data.changes.is_empty());
        assert_eq!(data.entries.into_values().collect::<Vec<_>>(), [answer]);
    }

    // [unit->REQ-HAZARD-EDIT-LOST]
    #[test]
    fn an_edit_during_a_request_stays_in_the_queue() {
        let unknown = |episode| ListEntry {
            id: 0,
            ..entry(1, episode)
        };
        let mut data = data(&[unknown(2)]);
        edit(&mut data, unknown(3), 50);
        let sent = pending(&data);
        edit(&mut data, unknown(4), 51);
        complete(&mut data, &sent[0], Ok(Some((anime(1), entry(1, 3)))));
        assert_eq!(id_and_episode(&data), (101, 4));
        assert_eq!(fields(&data, 1), [Field::Episode]);

        let sent = pending(&data);
        remove(&mut data, 1);
        complete(&mut data, &sent[0], Ok(Some((anime(1), entry(1, 4)))));
        assert!(data.entries.is_empty());
        assert!(data.changes[&1].removed.is_some());
    }

    // [unit->REQ-HAZARD-EDIT-LOST]
    #[test]
    fn a_failure_keeps_the_change() {
        let mut data = data(&[entry(1, 2)]);
        edit(&mut data, entry(1, 3), 50);
        let sent = pending(&data);
        for (stops, shown) in [(true, ""), (false, "Refused")] {
            let message = "Refused".into();
            complete(&mut data, &sent[0], Err(Error { message, stops }));
            assert_eq!(data.changes[&1].error, shown);
            assert_eq!(id_and_episode(&data), (101, 3));
        }
    }
}

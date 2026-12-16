# M2 — edits and synchronization

## Goal

Reavo changes the anime list in `taiga-rs`, and AniList gets the changes. No edit is lost when the
connection fails, or when the list changes in two places.

<!-- [doc->REQ-STATE-FILE] -->
## Scope: state file

The application keeps the list, the queue of changes, and the anime of the list in its own state
file (ADR-0004). It still reads v1 at each start, for the account, the library folders, the anime
database, and the posters. When the state file exists, its list replaces the list of v1. The v1 data
folder stays read-only.

<!-- [doc->REQ-EDIT-ENTRY] -->
## Scope: edits

The edit dialog changes the status, the episodes, the score, the dates, the rewatch data, and the
notes. The rules follow `src/gui/media/media_dialog.cpp`. The user can also remove an entry, after a
confirmation. An edit goes to the state file before the views show it. The queue records only the
fields that are different.

<!-- [doc->REQ-EDIT-WATCHED] -->
The context menu marks the next episode as watched. The first episode sets the start date. The last
episode sets the completion date and the status "completed". The source is `entryWithEpisodeWatched`
in `src/media/anime_list_utils.cpp`. A completed anime does not have this menu item, because its next
episode is 1.

<!-- [doc->REQ-SYNC-FETCH] -->
## Scope: synchronization

The button "Synchronize" starts the procedure. It never starts without the user.

1. The client checks that the authorization belongs to the account of the list.
2. The client gets the complete list. If one part fails, the local list does not change.
3. The merge takes the list of the service. It keeps each field that waits in the queue.
4. The client sends the changes one at a time.

Upstream sends the queue first, and gets the list only when the queue is empty. Here, the list comes
first, because an edit in a different place then survives for each field that the user did not edit
here.

<!-- [doc->REQ-SYNC-SEND] -->
The client sends only the changed fields. A change leaves the queue only after AniList accepts it.
When there is no connection, no authorization, or too many requests, the client stops, and the queue
stays. When AniList refuses one change, the client continues with the next change. A second send of
the same change is harmless.

<!-- [doc->REQ-VIEW-CHANGES] -->
## Scope: waiting changes

The toolbar shows the number of waiting changes. A dialog shows each change with the reason of a
refusal. The user can discard a change.

## Authorization

The application reads the AniList token from `settings.xml` of v1 for each synchronization. It does
not save the token and does not show it. When AniList refuses the token, the user authorizes the
account again in v1.

## Not in scope

- Kitsu and MyAnimeList. The active account is on AniList. With a different service, the list is
  read-only, and the application says so. A new service needs one implementation of `Remote`.
- A window for the authorization, and an automatic synchronization.
- An anime that is not in the list. This needs the search, which is a later milestone.
- The history of watched episodes.

## Known limits

- v1 keeps its unsent changes in `history.xml`. This application does not see them. If v1 sends them
  later, they replace newer values on AniList. Synchronize v1 before you edit here.
- After the first edit or synchronization, the list of v1 is no longer the source. A change in v1
  arrives here through AniList.

## Open question

The tests use a server on the local computer. Reavo must approve the first synchronization with the
real account, because it can change that account.

## Gate

Build, `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`, and `traceable-reqs check` are
green.

# M12 — Information window

## Goal

The "Information" window shows the details that the v2 `MediaDialog` shows (`gui/media/`). Before
this milestone, the window did not show the duration and the tags, and it did not open the entry
editor. It needs no decision from Reavo.

## Scope

<!-- [doc->REQ-INFO-DETAILS] -->

- The anime has tags. The v1 reader reads them from `<tags>` in `db/anime.xml`. The AniList query
  gets them, and the application ignores the tags that are spoilers (`isMediaSpoiler`), as upstream
  does.
- The row "Duration" shows the episode length, for example "24m per episode". For one episode, it
  shows only "24m". There is no row for TV and for an unknown length.
- The row "Tags" comes after the row "Genres".
- When the anime is in the list and there is a connection to the service, the button "Edit…" opens
  the edit dialog. Upstream shows the editor in the tab "List" of the same window.

## Not in scope

- The tab "Settings" of upstream: the display title, the recognition titles, the torrent title, and
  the library folder of one anime. These need a place in the state file. That is a decision for
  Reavo.
- F5 to get the anime again from the service. The size and the position of the window between
  sessions.

## Tasks

- [x] T1 Tags in the model, the v1 reader, and the AniList client, with tests.
- [x] T2 The rows "Duration" and "Tags" and the button "Edit…", with a GUI test.
- [x] T3 Requirement, documentation, and the morning test list.

## Gate

Build, `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`, and `traceable-reqs check` are
green.

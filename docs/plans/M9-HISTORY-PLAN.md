# M9 — History

## Goal

The user sees the episodes that they watched, with the date and the time, and the changes that
the service does not have yet. Taiga v1 has this feature (the "History" page). With M8, the
features of Reavo's list are done. This milestone continues the v1 parity, and it needs no
decision from Reavo.

## What v1 does

- `user/<username>@<service>/history.xml`, `history/items`: one item for each watched episode,
  with `anime_id`, `episode`, and `time` (`YYYY-MM-DD hh:mm:ss`, local time).
- `history/queue`: the changes that the service does not have yet. This project already reads
  them into its own queue.
- The History page shows the items, the newest first: the anime, the episode, and the time. A
  menu removes one item or all the items. v1 keeps a limited number of items.

## Scope

- **Reader (`taiga-core`):** read the history items of v1. The fixture
  `tests/data/v1/user/history.xml` has them. An item with a time that is not valid is skipped.
- **Own history:** the application keeps its own history in its state folder. Each list update
  (Now Playing, the splash, the "+" button) adds an item. It never writes to the v1 data folder.
  The page shows the v1 items and the own items together.
- **The History page (GUI):** a page in the sidebar. A table shows the time, the anime, and the
  episode, the newest first. A second part shows the queue. "Remove" in the menu of an item
  removes it from the own history. A v1 item cannot be removed.

## Open design questions

1. **Which changes make a history item.** v1 adds an item for each watched episode only.
   Proposal: the same. A change of the score or the status does not make an item.
2. **The limit of the items.** Proposal: no limit. The file is small.
3. **The time zone.** v1 writes the local time. Proposal: keep Unix seconds in the own history,
   and read the v1 time as local time.

## Tasks

- [ ] T1 `taiga-core`: read the v1 history items, and the own history file (read, add, remove,
  write).
- [ ] T2 Add an item at each list update of a watched episode.
- [ ] T3 The History page, with the queue.
- [ ] T4 Requirements, documentation, and the morning test list.

## Not in scope

- History of the manga list, statistics, and export.

## Gate

Build, `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`, and `traceable-reqs check` are
green.

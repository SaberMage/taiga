# M10 — Statistics

## Goal

The user sees the statistics of the anime list. Taiga v1 has this feature (the "Statistics"
dialog, `taiga/stats.cpp`). It needs no decision from Reavo.

## Scope

<!-- [doc->REQ-STATS] -->

- **Calculation (`taiga-core`):** the same values as v1 `Statistics`:
  - the number of anime in the list;
  - the watched episodes, with the rewatched episodes (`rewatched_times` × the episode count);
  - the time spent watching, from the watched episodes and the episode length;
  - the time to watch the rest of the list, for each entry that is not completed and not dropped;
  - the mean score and the standard deviation of the scores that are not 0;
  - the score distribution in 11 groups of 10 points.
- The episode length and the episode count use the v1 estimates when they are unknown: 24 minutes
  (TV, OVA, ONA), 90 (movie), 12 (special), 5 (music); `list::estimate_episode_count`.
- **The Statistics page (GUI):** a page in the sidebar with the values and a bar for each score
  group.

## Not in scope

- The v1 "local data" part (the number and the size of the poster and torrent files), and the
  uptime of the application.

## Tasks

- [x] T1 `taiga-core::stats`, with a unit test.
- [x] T2 The Statistics page, with a GUI test.
- [x] T3 Requirement, documentation, and the morning test list.

## Gate

Build, `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`, and `traceable-reqs check` are
green.

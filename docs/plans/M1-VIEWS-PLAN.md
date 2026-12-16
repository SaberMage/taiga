# M1 — library view, list view, and card view

## Goal

Reavo starts `taiga-rs`, sees the real anime list as a table and as cards, and plays an episode from
the local library folders.

<!-- [doc->REQ-DATA-V1] -->
## Scope: data

The application reads the v1 data folder and never writes to it. It finds the active service and the
account in `settings.xml`. It then reads `db/anime.xml` and the list of that account. The environment
variable `TAIGA_DATA` selects a different folder. If the load fails, the application shows the error
and the folder.

<!-- [doc->REQ-LIST-PROGRESS] -->
## Scope: list rules

The airing status and the progress ratio follow `src/media/anime_utils.cpp` and
`src/media/anime_list_utils.cpp`. The upstream test cases are the conformance cases.

<!-- [doc->REQ-LIST-FILTER] -->
The sidebar selects all entries or one list status, and shows the number of entries. The search box
compares the text with the romaji, English, and Japanese titles and with the synonyms. It ignores
letter case.

<!-- [doc->REQ-LIST-SORT] -->
The user can sort by 12 columns. The previous sort column orders the items that are equal. The title
is the last criterion.

<!-- [doc->REQ-VIEW-LIST] -->
## Scope: list view

A table shows the title, progress, score, type, season, and last update. A click on a column header
sorts by that column. A second click reverses the order.

<!-- [doc->REQ-VIEW-CARDS] -->
## Scope: card view

A grid shows cards of equal width in 1 to 4 columns. The window width sets the number of columns. A
card has the same content as the upstream card. The poster comes from the v1 data folder. If the
folder does not have the poster, the application gets it from the image URL.

<!-- [doc->REQ-VIEW-LIBRARY] -->
## Scope: library view

The user selects a library folder from the settings. A tree shows its folders and files with the
columns name, anime, episode, size, and last modified. The scan runs in the background. A button
starts a new scan.

<!-- [doc->REQ-FILE-RECOGNITION] -->
The recognition follows `src/track/recognition*.cpp`, with `anime-relations.txt` from the v1 data
folder. Two rules are different on purpose, because upstream can play the incorrect file:

- Upstream ignores the season number. Here, `Title S02E01` is not an episode of the first season.
- `Title S00E01` is a special. It is not an episode of the series.

<!-- [doc->REQ-PLAY] -->
A double-click or Enter opens a video file in the default player. "Play next episode" uses the
selected file or anime. Without a selection, it uses the anime that the user watched last. "Play
random anime" selects an anime that the user watches, paused, or plans to watch. Both actions use the
episode after the last watched episode.

## Not in scope

Edits, synchronization, the details dialog, playback detection, context menus, and a poster cache on
disk. Rename, delete, and move in the library view are also not in scope.

## Open questions

1. The format of the remake's own database is a decision for the milestone that adds edits.
2. v1 keeps changes that it did not send yet in `history.xml`. M1 does not show these changes.

## Tasks

1. `taiga-core`: model, list rules, formats, and v1 reader.
2. `taiga-core`: recognition, folder scan, and selection of the next file.
3. `taiga-gui`: shell, list view, card view, and library view.
4. Check all views with the real data.

## Gate

Build, `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`, and `traceable-reqs check` are
green.

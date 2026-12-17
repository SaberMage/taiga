# M13 — List export

## Goal

The user exports the anime list to a file, as upstream v2 does (`gui/list/list_export.cpp`). It
needs no decision from Reavo.

## Scope

<!-- [doc->REQ-LIST-EXPORT] -->

- The toolbar of the list pages has the menu "Export" with the items "Markdown…" and "XML…".
- A dialog asks for the folder. On Windows, the button "Browse…" opens the folder selection
  window of the system. The default is the folder `Documents` of the user. The application
  writes `animelist_<Unix time>.<md or xml>` in that folder. The status bar shows the path, or the
  error.
- Markdown: one section `# <status>` for each list status, in the order of the statuses. Each line
  is `- <title> (<watched>/<episode count or ?>)`, in alphabetical order without case.
- XML: the MyAnimeList export format of upstream, with the same elements and values. The score is
  0 to 10. `update_on_import` is 1 when the queue has a change for the anime. The user name is
  empty, because the active service is AniList.
- The export does not include the entries that the user removed.

## Not in scope

- A folder selection window on systems other than Windows. There, the user types or pastes the
  folder.

## Tasks

- [x] T1 `taiga_core::export`, with tests for the two formats.
- [x] T2 The menu and the dialog, with a GUI test that writes to a temporary folder.
- [x] T3 Requirement, documentation, and the morning test list.

## Gate

Build, `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`, and `traceable-reqs check` are
green.

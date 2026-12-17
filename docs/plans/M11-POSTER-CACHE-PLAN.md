# M11 — Poster cache

## Goal

The posters of the anime that have no v1 poster load from the disk after the first session. Before
this milestone, the application loaded these posters from the web in each session (M1: "without a
disk cache"). It needs no decision from Reavo.

## Scope

<!-- [doc->REQ-POSTER-CACHE] -->

- The cache is the folder `posters` in the state folder. The application never writes to the v1
  folder `db/image`.
- The name of a cache file is `<anime id>.<extension of the poster address>`. Only the extensions
  `jpg`, `jpeg`, `png`, `webp`, and `gif` are permitted.
- The order of the sources: the v1 poster, then the cache file, then the poster address.
- When the list view or the card view shows a poster from the web, the application writes the
  bytes that egui loaded to the cache. It writes a temporary file and then renames it. A failure
  only means that there is no cache file.
- Without a state folder (a service that is not AniList), there is no cache.

## Not in scope

- A new poster address for an anime does not replace its cache file. Removal of old files.

## Tasks

- [x] T1 The cache: read and write, with a GUI test that uses no network.
- [x] T2 Requirement, documentation, and the morning test list.

## Gate

Build, `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`, and `traceable-reqs check` are
green.

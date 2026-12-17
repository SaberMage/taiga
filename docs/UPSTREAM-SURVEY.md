# Upstream survey

This document describes the upstream v2 code at commit `80e0b3f6`. Use it to find the C++ source of
a rule before you write the rule in Rust. The terms are in `CONTEXT.md`.

## Size

| Folder | Lines | Content |
|---|---:|---|
| `src/gui` | 11895 | Qt Widgets windows, pages, models, and painters |
| `src/sync` | 4987 | AniList, Kitsu, and MyAnimeList clients, and the update queue |
| `src/track` | 2629 | Media player detection, episode recognition, and update decisions |
| `src/media` | 1682 | Anime model, anime list, seasons, history, and SQLite database |
| `src/share` | 1338 | Discord rich presence and HTTP webhook |
| `src/compat` | 967 | Readers for the v1 XML files |
| `src/base`, `src/taiga`, `src/app` | 2271 | Utilities, settings, accounts, network, startup, and migration |

## Features

| Feature | Upstream source | State in this project |
|---|---|---|
| List view | `gui/common/anime_list_view.cpp`, `gui/models/` | M1 |
| Card view | `gui/common/anime_list_item_delegate_cards.cpp` | M1 |
| Sort, secondary sort, and filters | `gui/models/anime_list_proxy_model.cpp` | M1 |
| v1 data reader | `compat/` | M1, read only |
| Posters | `gui/utils/image_provider.cpp` | M1. M11: disk cache for the posters from the web |
| Anime details and entry editor | `gui/media/` | M2: entry editor. M12: details without the settings tab |
| Search and seasons | `gui/search/`, `sync/` | M3, only AniList |
| Service synchronization and queue | `sync/` | M2, only AniList |
| Playback detection | `track/`, `deps/anisthesia` | M6 |
| Library view | `gui/library/`, `gui/models/library_model.cpp`, `track/scanner.cpp` | M1, without rename, delete, and move |
| Recognition of file names | `track/recognition*`, `deps/anitomy` | M1 |
| History, sharing, export, and settings | `gui/history/`, `share/`, `gui/list/`, `gui/settings/` | M9: history (done). M10: statistics (done). M13: list export (done) |
| Torrents | Placeholder in v2, complete in v1 | M8: v1 feeds, filters, archive, qBittorrent mode 2 |

## Data model

- An **anime** has one id, which belongs to the active service. Upstream v2 keeps the anime in the
  table `anime` of `media.sqlite`. v1 keeps them in `db/anime.xml`, with one id for each service.
- A **list entry** refers to the anime by that id. v1 keeps one list for each account in
  `user/<username>@<service>/anime.xml`.
- The scale of a user score is 0 to 100 for all services. Each service formats the score
  differently. The community score is 0 to 10, and the application shows it as a percentage.
- The numeric values of type, status, age rating, and list status are the on-disk values.

## Anime list services

| Service | Protocol | Authentication | Rating formats |
|---|---|---|---|
| AniList | GraphQL | OAuth token | 100 points, 10 points with decimals, 10 points, 5 stars, 3 smileys |
| Kitsu | JSON:API | Password grant | Simple, regular, advanced |
| MyAnimeList | REST | OAuth with refresh token | 10 points |

Upstream writes each local change to the list first. It then puts the change in a queue, which
sends it to the service and reconciles the answer. The API notes are in `docs/reference/`.

## The list view and the card view

These two views show the anime list. Both use the same model, the same filters, and the same sort. The user changes the view with
a menu. The application keeps the view and the sort between sessions.

**List view:** a table with 12 columns and rows of 24 pixels. The visible columns for a list are
title, progress, score, type, season, and last updated. The other columns are hidden by default.

**Card view:** cards of 210 pixels in height, with a poster of 140 by 210 pixels, in a maximum of 4
columns. A card shows the progress bar over the poster. Next to the poster, it shows the title, a
summary line, the dates, the genres, the studios, and the start of the synopsis.

## The library view

The user selects one library folder. A tree shows its files and folders, with the columns name,
anime, episode, size, and last modified. The application parses each video file name and finds the
anime. Other files are gray, and programs are red. Enter or a double-click opens a file. The toolbar
has the actions "play next episode" and "play random anime". In v2 at this commit, these two actions
have an icon but no function.

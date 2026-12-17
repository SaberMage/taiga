# M8 — Torrents: Nyaa and qBittorrent

## Goal

The user finds the new episodes of the anime in the list, and sends them to qBittorrent from the
application. Taiga v1 has this feature (the "Torrents" page). Reavo asked for it, with Nyaa and
qBittorrent. The follow-up splash of M7 gets its "Episode n is on Nyaa" part.

## What v1 does, and what Reavo has

Reavo's v1 settings (`settings.xml`, `rss/torrent`):

- Source feed: `https://www.tokyotosho.info/rss.php?filter=1,11&zwnj=0`.
- Search feed: `https://nyaa.si/?page=rss&c=1_2&f=0&q=%title%`.
- Options: `newaction="1"` (notify), `downloadpath` = the library folder, `autosetfolder`,
  `autousefolder`, `autocreatefolder` are on. Sort by episode number, ascending. No magnet links.
- Application: `mode="2"` (a given application), `path` = `qbittorrent.exe`, `open="true"`.
- Nine filters: discard, select, and prefer actions. They use the list status, the airing status,
  the episode number against `%watched%`, the release group, the version, the resolution, and the
  file size. Some filters are for one anime only.
- `feed/history.xml`: the archive of the titles that the user downloaded before (1000 at most).
- `feed/<base64 of the host>/`: the `.torrent` files that v1 downloaded.

## Scope

<!-- [doc->REQ-FEED-READ] [doc->REQ-FEED-FILTER] [doc->REQ-FEED-ARCHIVE] [doc->REQ-TORRENT-DOWNLOAD]
[doc->REQ-TORRENTS-PAGE] [doc->REQ-MENU-NYAA] [doc->REQ-SPLASH-NYAA] -->

- **Feeds (`taiga-core`):** read an RSS feed of Nyaa and of TokyoTosho. Each item has a title, a
  link, a size, a date, and (Nyaa) the seeders, the leechers, and the info hash. The application
  recognizes the title with the recognizer of the library.
- **Filters (`taiga-core`):** read the v1 filters from `settings.xml`, and apply them as v1 does:
  the actions discard, select, and prefer; the options default, deactivate, and hide; `match` all
  or any; the anime limits; `%watched%` and the other values. The result for each item is
  selected, discarded, or not selected, with the name of the filter.
- **Archive:** an item that is in the archive is not new. The application reads the v1 archive.
  It keeps its own archive in its state folder. It never writes to the v1 data folder.
- **The Torrents page (GUI):** "Check new torrents" reads the source feed. "Search" reads the
  search feed for one anime. A table shows the anime, the episode, the group, the resolution, the
  size, the seeders, the filter, and a check box. "Download" sends the checked items.
- **Download:** as v1 mode 2. The application downloads the `.torrent` file into its state folder,
  and starts qBittorrent with the file and `--save-path` = the folder of the anime in the library
  (`autosetfolder`). Then it adds the title to the archive.
- **The anime menu:** "Search Nyaa" opens the Torrents page with a search for the anime. The old
  menu item opened the web browser.
- **The splash:** when the next episode is not in the library but the search feed has it, the
  "Up next" mode shows "Episode n is on Nyaa: Download".

## Constraints for this milestone

- No real torrent download without Reavo's approval. Tests use a fake launcher and a fake HTTP
  source. A live check may read the feeds. It must not start qBittorrent.
- The v1 data folder stays unchanged.

## Open design questions

1. **qBittorrent: the command line or the Web API.** Proposal: the command line, as v1 mode 2.
   It needs no password and no settings in qBittorrent. The Web API can come later.
2. **Automatic checks** (`autocheck`, `checkinterval`). Reavo has them off. Proposal: not in M8.
3. **Magnet links.** Reavo has them off. Proposal: use the `.torrent` link. Use the magnet link
   only when the item has no `.torrent` link.

## Tasks

- [x] T1 `taiga-core::feed`: RSS reader for Nyaa and TokyoTosho, with fixtures in `tests/data/`.
- [x] T2 `taiga-core::feed`: the v1 filters (reader and evaluation), and the archive.
- [x] T3 `taiga-core::feed`: the download plan (the folder and the qBittorrent command line) as a
  pure function. A `Launcher` that the GUI can replace in tests.
- [x] T4 The Torrents page, "Search Nyaa" in the anime menu, and the download.
- [x] T5 The splash part "Episode n is on Nyaa: Download".
- [x] T6 Requirements, documentation, a live check of the feeds (no download), and the morning
  test list.
  The live check (`live_feeds`, 2026-12-17): the TokyoTosho feed had 150 items, 13 of them for
  anime in the list, and the filters selected 3. The Nyaa search had 29 items. No download.

## Not in scope

- Other torrent applications, the Web API of qBittorrent, and automatic checks.
- Editing the filters in the application. M8 uses the v1 filters as they are.

## Gate

Build, `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`, and `traceable-reqs check` are
green.

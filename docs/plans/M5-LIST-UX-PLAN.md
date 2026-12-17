# M5 — list and card details from v1

## Goal

Reavo asked for a list of features. Most of them come from Taiga v1. This milestone does the
features that change the list view, the card view, and the menu of an anime. The other features
are in later milestones:

- M6: the "Now Playing" view, and the icon in the system tray.
- M7: the "Torrents" view, and the torrent search.

## Scope

<!-- [doc->REQ-VIEW-MEMORY] -->
### Each status view remembers its settings

A status view is an item in the sidebar of the anime list: "All", "Watching", "Completed", and the
other statuses. Each status view remembers the list or the cards. Each combination of a status view
and a page (list or cards) remembers its sort. The application keeps these settings between
sessions. A status view without a setting uses the sort and the page that the application saved
before this milestone. Upstream has one sort for all the status views.

<!-- [doc->REQ-LIST-PROGRESS-DETAIL] -->
### The progress bar

Source: upstream v1 `ui/dlg/dlg_anime_list.cpp` and `media/anime_util.cpp`.

- A thin bar at the bottom shows the aired episodes.
- A second thin bar shows each episode that is in the library folders.
- When the pointer is on the bar, a tooltip shows the missing episodes, and the time of the next
  episode or the estimated number of aired episodes.
- When the pointer is on the bar, a "−" button and a "+" button show at the two ends. They change
  the number of watched episodes by one. They do not show for a dropped anime, or for a completed
  anime that the user does not watch again.

<!-- [doc->REQ-AIRING-NEXT] -->
### The time of the next episode

AniList gives the time of the next episode (`nextAiringEpisode.airingAt`). v1 keeps it in
`next_episode_time`. The card shows "Episode #n airing Thursday 17:30" under the dates. The time is
in the local time zone. A time in the past is old data, so the application does not show it.

<!-- [doc->REQ-LIST-AIRING-MARKER] -->
### The airing status marker

The first column of the list shows a colored dot: green for airing, blue for finished, red for not
yet aired, and gray for unknown. The tooltip gives the name of the status.

<!-- [doc->REQ-MENU-FILES] [doc->REQ-MENU-INFO] [doc->REQ-MENU-NYAA] -->
### The menu of an anime

- "Information" opens a window with all the data of the anime.
- "Search Nyaa.si" opens the search page of nyaa.si for the title in the web browser.
- "Open folder" opens the folder of the next episode, or the folder of a different episode.
- "Scan available episodes" reads the library folders again.
- "Play next episode (#n+1)" and "Play last episode (#n)" play the file of that episode.

The menu items that do not change the list work without a connection to AniList.

## Not in scope

- The search page keeps the cards only.
- v1 counts the episodes in the library when it estimates the aired episodes. This milestone does
  not do that.
- v1 opens the folder and selects the file. This milestone opens the folder only.

## Gate

Build, `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`, and `traceable-reqs check` are
green.

# M6 — Now Playing and the system tray

## Goal

Taiga v1 finds the video that a media player plays. It shows the anime on the "Now Playing" page,
and it updates the list after the user watches the episode. v1 also has an icon in the system tray.
This milestone does these two features.

Source: upstream v1 `track/media.cpp`, `media/anime_util.cpp` (`StartWatching`, `UpdateList`,
`IsUpdateAllowed`), `taiga/timer.cpp`, `ui/dlg/dlg_anime_info.cpp` (`NowPlayingDialog`),
`ui/ui.cpp` (`OnAnimeWatchingStart`), `ui/dlg/dlg_main.cpp` (tray), and the players data of
Anisthesia (`data/players.anisthesia`).

## Scope

<!-- [doc->REQ-PLAYER-DATA] [doc->REQ-PLAYER-DETECT] -->
### Detection of media players

- The application contains the players data of Anisthesia. The data is in the public domain.
- Each 3 seconds, the application examines the visible windows. A window is a player when its
  window class and the name of its program agree with an entry of the data.
- The title of the media comes from the window title, with the `window_title` format of the
  player. A format that starts with `^` is a regular expression. The first group that is not empty
  is the title. A match without a group gives no title.
- If the current media is still in a player, the application keeps it.

<!-- [doc->REQ-NOW-PLAYING-TRACK] -->
### Recognition and the list update

- The application recognizes the title with the same rules as the files in the library folders.
- When the update delay is over and the media is still in the player, the application sets the
  episode as watched. The update delay comes from the v1 setting `account/update/delay`. Its default
  value is 120 seconds.
- The rules of v1 `IsUpdateAllowed` apply: the anime is in the list, the anime is not completed
  (unless the user watches it again), and the episode is after the last watched episode and not
  after the last episode. A file without an episode number is episode 1 of an anime that has one
  episode.
- The application does one update for each media. The user can cancel the update.

<!-- [doc->REQ-NOW-PLAYING-VIEW] -->
### The "Now Playing" page

- The sidebar has the item "Now Playing".
- Without media, the page shows "Continue watching": the next episodes in the library folders of
  the anime with the status "Watching". Each episode shows as a large poster (50% wider than the
  poster of a card). A row at the bottom of the poster shows the title on the left and the
  episode number in large text on the right. The number is at the bottom of the row. For a short
  title, the tops of the letters of the title and of the number are on one line. The row is at most
  40% of the poster height, and a longer title ends with "…". An anime with one episode has no
  number. The row has a black background: 30% opacity on the left side and 65% on the right side.
  The title and the number have a soft, semitransparent black shadow.
  A click plays the episode. The poster has the menu of the anime list.
- With recognized media, the page shows the poster, the title, the episode, the player, and the
  time to the list update. It has the buttons "Cancel update", "Edit" or "Add to list", and
  "Play next episode".
- With media that is not recognized, the page shows the title and a button that searches AniList.
- When the application recognizes new media, it shows the page. The v1 setting
  `account/update/gotonowplaying` controls this.
- In the list, the first column shows a play marker for the anime that plays.

<!-- [doc->REQ-TRAY] -->
### The system tray

- The application shows its icon in the system tray. The tooltip shows "Watching: title #n" when
  media plays.
- A click on the icon shows the window. The menu of the icon has "Open Taiga" and "Exit".
- When the v1 setting `program/general/close` is on, the close button of the window hides the
  window. "Exit" stops the application.

<!-- [doc->REQ-MENU-INFO] [doc->REQ-SYNC-FETCH] -->
### Changes after the review of Reavo

- A click on the poster in the "Information" window opens the page of the anime on the service.
- The toolbar shows "⚠ Synchronization failed" after a failed synchronization. Its tooltip gives
  the reason. Other messages can replace the message in the status bar, but not this one.
- An AniList authorization has an expiry date. When the date is in the past, the application does
  not connect, and it tells the user to log in to AniList again.

<!-- [doc->REQ-ANILIST-LOGIN] -->
### The login to AniList

- After a failed synchronization, the toolbar shows the button "Log in to AniList".
- The login window opens the AniList page in the web browser. The user permits the access, copies
  the token from the page, and pastes it in the window. The application then synchronizes.
- The application keeps the token in a file beside its state file. It does not change the data
  folder of v1. The token of this application comes first. Without it, the application uses the
  token of v1. See ADR 0006.

<!-- [doc->REQ-PLAY-MONITOR] -->
### The monitor of the player

- On Windows, the application opens a file on the monitor that has the center of its window. Thus
  the player appears on the same monitor as the application. When the window is minimized, Windows
  selects the monitor.
- Some players ignore the monitor that Windows gives. mpv is one of them. Thus, for 15 seconds
  after it opens a file, the application looks for a new window of a known player. It moves that
  window to the monitor of the application. The window keeps its position relative to the monitor.
  A full-screen window fills the monitor. A player that uses its open window again does not move.

## Not in scope

- The players that need the list of open files or UI Automation: web browsers, and players
  without a `window_title` format. See ADR 0005.
- The confirmation before the update (`asktoconfirm`), "wait for the player to close"
  (`waitplayer`), "check that the player is active" (`checkplayer`), and minimize to tray.
- The list of similar titles for media that is not recognized.
- Notification balloons, and the share menu.

## Gate

Build, `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`, and `traceable-reqs check` are
green.

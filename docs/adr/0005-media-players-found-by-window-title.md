# Media players are found by their window title

## Status

accepted (2026-12-17)

## Context

The "Now Playing" page must know the media that a media player plays. Upstream v1 uses Anisthesia,
a C++ library of the same author. Anisthesia has three methods on Windows:

- `window_title`: it reads the title of the player window.
- `open_files`: it reads the open files of the player process. This needs undocumented calls of
  Windows.
- `ui_automation`: it reads the address and the tabs of a web browser.

The players data of Anisthesia (`data/players.anisthesia`) is in the public domain.

## Decision

- `taiga-core` contains the players data, and it uses only the `window_title` method. The data
  gives the window class, the program name, and the title format of each player. The crate `regex`
  (MIT or Apache-2.0) reads the regular expressions of the data. The crate `windows-sys`
  (MIT or Apache-2.0) reads the windows.
- The web browsers and the players without a title format are not supported.
- The crate `tray-icon` (MIT or Apache-2.0) shows the icon in the system tray. It works on Windows,
  macOS, and Linux, and it has no Qt dependency. The window logic is in `App::logic` of eframe,
  because eframe calls it also when the window is hidden.

## Consequences

- The detection is correct only if the player shows the file name in its window title. Most players
  do this by default. VLC needs a setting (see the comment in the players data).
- To support more players, add the `open_files` method later. It is a large body of unsafe code.
- On other systems, `playing::windows` gives no windows. Each system needs its own method.

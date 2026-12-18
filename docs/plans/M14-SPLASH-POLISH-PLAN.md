# M14 — Splash changes from Reavo

## Goal

The changes to the follow-up splash (M7) that Reavo sent on 2026-12-18.

## Scope

<!-- [doc->REQ-SPLASH-NOW-PLAYING] [doc->REQ-SPLASH-UI] -->

- The cascade moves at half the speed of M7 (`SPEED`).
- A poster has the caption of the Now Playing page: the title and the episode number on a dark
  row at the bottom of the poster. On the larger poster, all sizes grow with the poster. The label
  below the poster is removed. The reflection stays.
- The current time (for example "9:05 PM") is in the top right corner.
- "Return to desktop" is in the top left corner: a large gray icon (`assets/desktop.svg`) with
  dimmed text below it. Up goes to it, and Down goes back to the parts.
- The heading ("Ready to watch", "Up next", "Finished") is larger.
- The edges: the black fill covers the whole window, and the window has no rounded corners and no
  border of Windows 11 (`DwmSetWindowAttribute`). The window is not resizable.
- While the media plays, the splash behind the player shows "Now playing" and "<title> #<episode>"
  in large dark gray text. When the player closes, this text fades out (`FADE_OUT`), and then the
  cascade starts.

## Tasks

- [x] T1 The changes, with updated tests, and screenshots from `splash_screenshots`.
- [x] T2 Requirement, documentation, and the morning test list.

## Gate

Build, `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`, and `traceable-reqs check` are
green. The edges need a check on a real monitor: the screenshot test cannot show the Windows border.

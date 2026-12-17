# M7 — The follow-up splash screen

## Goal

After an episode, the user must not see the desktop first. A full-screen splash screen opens
behind the media player. When the player closes, the splash shows what to watch next. The user
starts the next episode with one key. Taiga v1 does not have this feature. Reavo asked for it.

## Scope

<!-- [doc->REQ-SPLASH-STAGE] -->
### When the splash opens and closes

```
idle ──media plays──▶ playing ──player is full screen──▶ armed (splash behind the player)
                         ▲                                   │
                         └──player leaves full screen────────┤ (the splash hides)
                                                             │
                                          player closes ─────▼
                                     shown (black, then the cascade) ──Esc / an action──▶ idle
```

- The splash opens on the monitor of the player, behind the player window. It does not take the
  focus while the player is open.
- When the player leaves full screen but stays open, the splash hides. When the player is full
  screen again, the splash comes back behind it.
- When the player closes, the splash comes to the front. It is black first. Then its parts fade in,
  one after the other.
- The application examines the player window more frequently while the splash is armed. Thus the
  user does not see a black screen for a long time.

<!-- [doc->REQ-SPLASH-MODE] -->
### What the splash shows

The rules use the episode that played, and the time from the start of the media to its end.

| Case | Mode |
|---|---|
| The media played for less than 3 minutes | No splash |
| The episode is watched, and the next episode is in the library | "Up next" |
| The media played for 3 minutes or more, but the episode is not watched | "Up next", with "Resume episode n" in the centre |
| The episode is the last episode of the anime | "Finished" |
| Another case | "Ready to watch" |

- **Up next:** three large parts in the centre: ⏪ "Replay episode n", the poster of the next
  episode, and ➡ "All unwatched anime". A small part at the bottom right: 🖥 "Return to desktop".
- **Ready to watch:** the posters of "Continue watching" from the Now Playing page, in the style of
  the splash, and "Return to desktop". "All unwatched anime" changes the splash to this mode in place.
- **Finished:** <!-- [doc->REQ-SPLASH-FINISHED] --> a score input, a notes input, and "Save".
  "Save" starts a count of 5 seconds with an "Undo" button. At the end of the count, the
  application saves the score and the notes, and the splash changes to "Ready to watch". "Undo"
  stops the count, and nothing is saved. Esc during the count saves at once and closes the splash.
  Reavo agreed to this design.
- **A next episode that is out but not in the library:** this milestone keeps a place for it. M8
  (Nyaa and qBittorrent) fills the place with "Episode n is on Nyaa: Download".

<!-- [doc->REQ-SPLASH-UI] -->
### Input and motion

- The poster of the next episode has the focus first. Enter starts the selected part. The arrow
  keys move the focus. Esc is "Return to desktop". The mouse also works.
- "Return to desktop" only closes the splash.
- Each part moves up a short distance with a damped motion and fades in from 0 opacity. Near the
  end of the motion, a soft reflection fades in below each poster. The parts start one after the
  other. The full cascade takes less than about 1 second.
- Input works during the cascade.
- A setting "Reduce motion" shows the parts without the motion.
- The posters use 45% of the height of the screen and 90% of its width at most. A long title
  stops at the width of its poster with "…".

## Open design questions

1. **A second window or the main window.** Decided: a second egui viewport. Win32 calls put it
   behind the player and give it the focus. See ADR 0007.
2. **The 5-second confirmation in "Finished".** Decided: "Save" starts a 5-second count with an
   "Undo" button. At the end of the count, the application saves the score and the notes. Reavo
   agreed.
3. **Full screen.** A player window is full screen when its rectangle is the rectangle of its
   monitor.

## Tasks

- [x] T1 Spike: a full-screen splash viewport on a given monitor, behind a given window, without
  the focus. It must work while the main window is hidden in the tray. Check it with Reavo's mpv.
- [x] T2 `taiga-core`: the splash state machine and the choice of the mode, as pure functions with
  unit tests.
- [x] T3 The player window: `Media` carries the window handle. Full-screen check. A fast check of
  the window while the splash is armed.
- [x] T4 The splash UI: the modes, the icons, keyboard and mouse input, the cascade, the
  reflection, and "Reduce motion".
- [x] T5 "Finished": score, notes, and the 5-second confirmation.
- [x] T6 Requirements, documentation, ADR 0007, and a visual check with kittest. The test
  `splash_screenshots` draws the splash with the real data (run it by hand). The live check with
  real mpv on 2026-12-17 passed: the splash was the next window below the full-screen player, it
  hid when the player left full screen, and it came back. After 3 minutes of play, the player
  closed. The splash came to the front with the focus and showed "Up next". Esc hid it. The check
  found one fault: the taskbar was above the splash. The splash is now topmost while it is in front. A live check of this fix is still to do.

## Not in scope

- The Nyaa and qBittorrent parts (M8).
- Other systems than Windows. The splash needs the window handles of the player.

## Gate

Build, `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`, and `traceable-reqs check` are
green.

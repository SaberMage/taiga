# M7 — The follow-up splash screen

## Goal

After an episode, the user must not see the desktop first. A full-screen splash screen opens
behind the media player. When the player closes, the splash shows what to watch next. The user
starts the next episode with one key. Taiga v1 does not have this feature. Reavo asked for it.

## Scope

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
- **Finished:** a score input and a notes input, then a confirmation with a time of 5 seconds.
  After it, the splash changes to "Ready to watch".
- **A next episode that is out but not in the library:** this milestone keeps a place for it. M8
  (Nyaa and qBittorrent) fills the place with "Episode n is on Nyaa: Download".

### Input and motion

- The poster of the next episode has the focus first. Enter starts the selected part. The arrow
  keys move the focus. Esc is "Return to desktop". The mouse also works.
- "Return to desktop" only closes the splash.
- Each part moves up a short distance with a damped motion and fades in from 0 opacity. Near the
  end of the motion, a soft reflection fades in below each poster. The parts start one after the
  other. The full cascade takes less than about 1 second.
- Input works during the cascade.
- A setting "Reduce motion" shows the parts without the motion.

## Open design questions

1. **A second window or the main window.** A second egui viewport keeps the main window as it is.
   The main window in full screen is simpler, but it moves the main window. The spike (T1) decides.
   Record the decision as ADR 0007.
2. **The 5-second confirmation in "Finished".** Proposal: "Save" starts a 5-second count with an
   "Undo" button. At the end of the count, the application saves the score and the notes. Ask Reavo.
3. **Full screen.** A player window is full screen when its rectangle is the rectangle of its
   monitor.

## Tasks

- [ ] T1 Spike: a full-screen splash viewport on a given monitor, behind a given window, without
  the focus. It must work while the main window is hidden in the tray. Check it with Reavo's mpv.
- [ ] T2 `taiga-core`: the splash state machine and the choice of the mode, as pure functions with
  unit tests.
- [ ] T3 The player window: `Media` carries the window handle. Full-screen check. A fast check of
  the window while the splash is armed.
- [ ] T4 The splash UI: the modes, the icons, keyboard and mouse input, the cascade, the
  reflection, and "Reduce motion".
- [ ] T5 "Finished": score, notes, and the 5-second confirmation.
- [ ] T6 Requirements, documentation, ADR 0007, and a visual check with kittest.

## Not in scope

- The Nyaa and qBittorrent parts (M8).
- Other systems than Windows. The splash needs the window handles of the player.

## Gate

Build, `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`, and `traceable-reqs check` are
green.

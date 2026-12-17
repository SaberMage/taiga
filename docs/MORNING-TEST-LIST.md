# Tests for Reavo (morning of 2026-12-18)

Start Taiga from `target\release\taiga-rs.exe`. Only one Taiga can be open at a time.

## M7: the follow-up splash

1. Play an episode from the library in mpv, in full screen. Watch it for 3 minutes or more.
2. Close the player. The splash must come to the front at once: black, then the parts. The
   taskbar must not be above the splash (this fix had no live check).
3. Make sure the poster of the next episode has the focus. Push Enter. The next episode must start.
4. Make the player windowed during playback. The splash must not show when you close it.
5. Watch the last episode of an anime for 3 minutes or more, then close the player. The splash
   must show "Finished" with the score and the notes. Click "Save", then "Undo": nothing is saved.
   Click "Save" and wait 5 seconds: the score and the notes are saved, and "Ready to watch" shows.
6. Turn on "Reduce motion" on the Now Playing page. The parts must come without motion.

## M8: Torrents

The items come when M8 is done.

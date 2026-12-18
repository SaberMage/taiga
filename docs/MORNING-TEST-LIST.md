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

The Torrents page shows in the sidebar under "Files". It uses the torrent settings and the
filters of Taiga v1. The application never changes the v1 files.

1. Open the Torrents page. Click "Check new torrents". The new torrents of TokyoTosho must show.
   The anime that are not in your list must not show. Your filters must check the items that you
   want, and the "Filter" column must name the filter.
2. Right-click an anime in the list and select "Search Nyaa.si". The Torrents page must open with
   the Nyaa results for that anime.
3. **Only if you agree to a real download:** check one item and click "Download (1)".
   qBittorrent must open with the torrent, and the save folder must be the folder of the anime in
   your library. Search again: the item must now show as "Archive".
4. Watch an episode for 3 minutes or more in full screen when the next episode is not in your
   library, but is on Nyaa. Close the player. The splash must show "Episode n is on Nyaa:
   Download" after one or two seconds. **Only if you agree to a real download**, push Enter:
   qBittorrent must open with that episode.

## M9: History

The History page shows in the sidebar under "Now Playing".

1. Open the History page. The episodes from the Taiga v1 history must show, the newest first,
   with the date and the time. They have no "Remove" button.
2. Click "+" on an anime in the list. A new item must show at the top of the History page with a
   "Remove" button. Click "-" to undo the episode (both changes go to AniList at the next
   synchronization). Click "Remove" to remove the item.
3. If the list has changes that AniList does not have yet, the "Queue" part must show them above
   the table.

## M10: Statistics

1. Open the Statistics page in the sidebar. Compare the values with the Statistics dialog of
   Taiga v1. The anime count, the episodes, and the mean score must be the
   same, if the list did not change after the last use of Taiga v1.

## M11: Poster cache

1. Open the card view of an anime that you added after the last use of Taiga v1. Its poster must
   show. The folder `%APPDATA%\taiga-rs\data\posters` must now have a file for it.
2. Close Taiga, disconnect from the network, and start Taiga again. The poster must still show.

## M12: Information window

1. Right-click a movie or an OVA in the list, and click "Information". The rows "Duration" and
   "Tags" must show. Compare the tags with the page of the anime on AniList. Spoiler tags must not
   show.
2. Click "Edit…". The edit dialog of the anime must open.

## M13: List export

1. On the anime list, click "Export" and then "Markdown…". Click "Browse…". A folder selection
   window must open. Select a folder, then click "Export" in the dialog. The status
   bar must show the path of a new file in your folder `Documents`. Open the file. Each status must
   have a section with the titles in alphabetical order.
2. Do the same with "XML…". Open the file. It must have one `<anime>` element for each anime in
   the list.

## M14: Splash changes

1. Play an episode in full screen for more than 3 minutes, then close the player. Before the
   player closes, "Now playing" and the title with the episode number can show for a short time.
   After the player closes, this text must fade out before the posters come in, more slowly than
   before.
2. The posters must have the same caption as on the Now Playing page. The time must be in the top
   right corner. "Return to desktop" must be a gray icon with text in the top left corner.
3. Look at the edges of the screen. The desktop must not show at any edge or corner.

# CONTEXT — glossary & domain model

> **Authoritative for meaning.** When code, prose, or a plan disagrees with a definition here,
> **this file wins**. Update it inline as decisions crystallize. ADRs (`docs/adr/`) record
> *decisions*; this file records *meaning*. The format guide is `docs/formats/context-format.md`.

## Glossary

**Anime** — one title in the **anime database**, with its titles, type, dates, episode count,
genres, and community score. It carries no data about the user. Distinct from a **list entry**.

**Anime database** — all the anime that Taiga knows. An anime can be in the database and not in
the **anime list**.

**List entry** — the data of the user for one **anime**: list status, watched episodes, score,
dates, and notes.

**Anime list** — all the **list entries** of the user on the active **service**. An entry with the
status "not in list", or an entry that waits for deletion, is not in the anime list.

**List status** — the position of an entry in the anime list: watching, completed, paused, dropped,
or planning. Distinct from **airing status**.

**Airing status** — the broadcast state of an **anime**: finished, airing, or not yet aired.

**Service** — the website that owns the list: AniList, Kitsu, or MyAnimeList. One service is
active at a time. Anime ids, list entries, and scores all belong to the active service.

**Fuzzy date** — a date in which the year, the month, or the day can be unknown. An unknown part
sorts after each known part.

**Progress ratio** — the watched part of an anime, from 0 to 1. When the episode count is unknown,
Taiga estimates it.

**Library folder** — a folder on the disk in which the user keeps video files. The settings contain
the library folders.

**Library view** — the view that shows the files of a **library folder** as a tree, with the **anime**
and the episode of each video file. Distinct from the **list view**, which shows the **anime list**.

**Available episode** — an episode of an **anime** that has a video file in a **library folder**.

**Status view** — an item of the **anime list** in the sidebar: all the entries, or the entries with
one **list status**. Each status view shows the **list view** or the **card view**, and it remembers
its choice and its sort.

**Media player** — a program that plays video files. The application finds a media player from
its window, with the players data of Anisthesia.

**Now Playing** — the page that shows the **media** in a **media player**, and the time to the
**list update** of its episode. Without media, it shows the next episodes to watch.

**Media** — the title that a **media player** shows. **Recognition** finds its anime and episode.

**List update** — the change that sets the episode of the **media** as watched, after the update
delay.

**Recognition** — the procedure that finds the anime and the episode of a video file from its path.

**Change** — an edit or a removal of one **list entry** that the **service** does not have yet. It
records which fields are different.

**Queue** — all the **changes**. A change leaves the queue when the service accepts it, or when the
user discards it.

**Synchronization** — the procedure that gets the list from the service, does the **merge**, and
sends the queue.

**Merge** — the step that replaces the local list with the list of the service, and keeps each field
that is in the queue.

**State file** — the file in which this application keeps the list and the queue of one account. It
is not in the **v1 data folder**.

**List view** — the view that shows the **anime list** as a table with one row for each anime.

**Card view** — the view that shows the **anime list** as a grid of cards. Each card has a
**poster**, the progress, and a summary.

**History** — the episodes that the user watched, with the time. The application reads the v1
history and does not change it. It keeps its own items in the state file.

**Poster** — the cover image of an **anime**.

**Feed** — an RSS list of torrents. The **source feed** (TokyoTosho for Reavo) has the new
torrents. The **search feed** (Nyaa) has the torrents for one anime title.

**Filter** — a v1 rule that discards, selects, or prefers the **feed** items that agree with its
conditions. The application reads the filters from the v1 settings and does not change them.

**Torrent archive** — the titles of the torrents that the user downloaded before. An item in the
archive is not new. The application reads the v1 archive and keeps its own in its state folder.

**Torrents page** — the page that reads a **feed**, applies the **filters**, and sends the checked
items to qBittorrent with the folder of the anime in the **library folder**.

**Upstream** — the C++/Qt application in `erengy/taiga`. **v1** is its released line. **v2** is its
Qt rewrite.

**v1 data folder** — the folder in which Taiga v1 keeps its XML files and posters. On Windows it is
`%APPDATA%/Taiga/data`. It belongs to v1, and this project only reads it.

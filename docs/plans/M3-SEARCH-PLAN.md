# M3 — search and new entries

## Goal

Reavo finds an anime on AniList and adds it to the list, without Taiga v1 and without the website.

<!-- [doc->REQ-SEARCH] -->
## Scope: search

A page in the sidebar searches AniList by title, season, and year. Without a title, the most popular
anime come first. The results are cards. The card of an anime that is in the list shows its status
and its progress. One page has 50 results, and a button gets the next page. Upstream gets all pages of
a season automatically. Here, the user asks for each page, because AniList permits only 30 requests
in one minute.

Adult anime are in the results only when the user selects the check box. The request does not contain
the access token, so a search works without an authorization and cannot change the account.

The results stay in memory. The state file gets an anime only when the user adds it.

<!-- [doc->REQ-ADD-ENTRY] -->
## Scope: new entries

A button on the card, and the context menu, add the anime with a list status. The source is `addToList`
in `src/gui/media/media_menu.cpp`. The status "completed" also sets all episodes as watched. The new
entry waits in the queue, as each other change does. The library folders are scanned again, because
they can contain files of the new anime.

The local list can be older than the list on AniList. Thus a new entry is not the same as an edit:

- If AniList already has the entry, the entry of AniList stays. Only edits that the user made after
  the addition change it.
- If the user removes a new entry before the synchronization, the queue gets no removal.

## Not in scope

Filters for the type and the airing status, other sort orders, a table of results, and the details
dialog.

## Checks with the real service

The ignored test `live_search` and the ignored test `screenshots` send a real search. They contain no
account data. No test synchronizes a real account.

## Gate

Build, `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`, and `traceable-reqs check` are
green.

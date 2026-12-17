# The application has its own AniList login

## Status

accepted (2026-12-17)

## Context

An AniList token is valid for one year. Before this decision, the application used only the token
in the settings of Taiga v1, so the user had to start Taiga v1 to log in again. The application must
not change the data folder of v1 (docs/KNOWN-HAZARDS.md).

## Decision

- The login uses the method of upstream v1 (`sync/anilist_util.cpp`): the "implicit grant" of
  AniList with the client 161 of Taiga. AniList shows the token on its page, and the user pastes it
  in the application. This method needs no server and no client secret.
- The application keeps the token in `<account>@anilist.token` beside its state file. The token of
  this file comes first. Without the file, the application uses the token of v1.
- The application reads the expiry date in the token, and it does not connect with an expired
  token.

## Consequences

- The AniList page names the client "Taiga". The remake derives from Taiga, so this is correct.
  If AniList or upstream objects, register a separate client and change `anilist::LOGIN_URL`.
- The token is a plain-text file in the folder of the user, as in v1.

# M4 — automatic synchronization

## Goal

Reavo edits the list, and AniList gets the edits without a click on "Synchronize".

<!-- [doc->REQ-SYNC-AUTO] -->
## Scope

The toolbar has the check box "Automatic". When it is on, a synchronization starts at these times:

- when the application starts, and when the user selects the check box
- 10 seconds after the last edit, so that a group of edits goes to AniList together
- 5 minutes after a failure, for example when there is no connection

The times come from `src/sync/queue.cpp`. An automatic synchronization does the same steps as the
button. If the user closes the application before the 10 seconds end, the edits stay in the queue, and
the next start sends them. A change that AniList refused does not start a new synchronization.

The check box is off by default. Upstream has it on. It becomes available after the first successful
synchronization, so that the user starts the first connection to the account.

## Not in scope

A regular synchronization without an edit, and a notification outside the window.

## Gate

Build, `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`, and `traceable-reqs check` are
green.

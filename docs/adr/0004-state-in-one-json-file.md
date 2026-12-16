# The state is one JSON file for each account

## Status

accepted (2026-12-16)

## Context

Edits need a place to live before the service has them. The v1 data folder is read-only (hazard 1.2).
Upstream v2 uses SQLite. The list of Reavo has 564 entries, and the application needs all of them in
memory for the views.

## Decision

The application writes **one JSON file for each account** in its own state folder. The file contains
the list, the queue, and the anime of the list. Each save writes a new file, and then replaces the
old file. A lock file permits only one instance. We rejected SQLite, because it needs a C library and
a schema, and the application makes no queries. We also rejected the v1 XML format, because it has no
place for the queue of this application.

## Consequences

- The list and the queue are always consistent, because they are in one file.
- Each edit writes the complete file. If this becomes slow, or if the application keeps the full
  anime database, we must move to a database.
- The file has a version number. The application refuses a version that it does not know.
- The file has no token and no password.

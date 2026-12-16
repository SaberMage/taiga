# Known Hazards

> A **conformance checklist, not advice.** Each hazard below is a first-class
> `REQ-HAZARD-*` requirement in `traceable-reqs.toml`, and is **not "covered" until a test tags
> it** (`unit`, plus `int` where the failure is cross-process / cross-node). This file exists to
> make "we won't re-break X" mechanical: an entry without a passing tagged test is an open risk,
> and `traceable-reqs check` will say so once the hazard is activated.

A hazard earns a place here when it is an invariant you have *paid for once* (a real bug, an
incident) or one you have *committed never to introduce*. State it so a test can prove it.

## Entry format

Each entry is one numbered subsection with these fields:

- **Failure** — the concrete bad behavior: what goes wrong, under what sequence / timing / input.
- **Invariant** — the property that MUST hold, phrased so a test can assert it (the thing the
  `REQ-HAZARD-*` requires).
- **Mapping / notes** — where this lives in *this* project, and anything that changes the shape
  of the test (e.g. "in-process now, so use a lock instead of racing on disk").
- **cite** — where the failure / fix is evidenced (an incident, a prior commit, a source path);
  reference only — the binding evidence is the tagged test.

Mirror each entry as a requirement:

```toml
[[requirements]]
id = "REQ-HAZARD-EXAMPLE"
title = "The invariant, stated so a test can prove it"
required_stages = []   # activate (["unit"] or ["unit","int"]) when you cover it
```

---

## 1. User data

### 1.1 The state folder collides with Taiga (`REQ-HAZARD-STATE-DIR`)

- **Failure:** eframe keeps its state in `%APPDATA%/<app id>/data`. Windows ignores letter case.
  With the app id `taiga`, the state file goes into the data folder of the installed Taiga.
- **Invariant:** The app id, in lower case, is not equal to `taiga`.
- **Mapping / notes:** `APP_ID` in `crates/taiga-gui/src/main.rs`.
- **cite:** `eframe` storage folder rules, and `src/taiga/path.cpp`.

### 1.2 The application changes the v1 data (`REQ-HAZARD-V1-READONLY`)

- **Failure:** Reavo continues to use Taiga v1. A write from this project can damage the list, the
  queue, or the account data.
- **Invariant:** After a load, each file in the v1 data folder has the same bytes as before, and
  the folder has no new file.
- **Mapping / notes:** `crates/taiga-core/src/v1.rs` is the only code that opens this folder.
- **cite:** `src/app/migration.cpp` reads a copy of the folder for the same reason.

### 1.3 The scan changes the video files (`REQ-HAZARD-LIBRARY-READONLY`)

- **Failure:** A scan renames, moves, or changes a file of the user.
- **Invariant:** A second scan finds the same paths, sizes, and times as the first scan.
- **Mapping / notes:** `scan` in `crates/taiga-core/src/folders.rs`.
- **cite:** This project has made a commitment never to introduce this failure.

### 1.4 The application starts a program from a download (`REQ-HAZARD-OPEN-VIDEO-ONLY`)

- **Failure:** A download contains `Title - 01.mkv.exe`. A double-click starts the program.
- **Invariant:** The application gives a path to the operating system only for a video file.
- **Mapping / notes:** Upstream refuses a list of known program types. This project permits only a
  list of known video types. `path_to_open` in `folders.rs` is the only source of these paths.
- **cite:** <https://github.com/erengy/taiga/issues/1232>

### 1.5 The state of the user is lost (`REQ-HAZARD-STATE-CORRUPT`)

- **Failure:** The application cannot read the state file, starts with an empty queue, and then writes
  over the file. Or two instances write the same file, and the last one removes the edits of the
  other.
- **Invariant:** A load error leaves the file as it is, and the application does not permit edits. A
  second instance cannot lock the state folder.
- **Mapping / notes:** `load` and `lock` in `crates/taiga-core/src/state.rs`.
- **cite:** This project has made a commitment never to introduce this failure.

## 2. Data formats

### 2.1 The v1 files are not well-formed XML (`REQ-HAZARD-V1-XML`)

- **Failure:** v1 writes a `<meta>` element before the root element. It also writes references to
  control characters, for example `&#03;`. A strict XML parser rejects both, and the list is empty.
- **Invariant:** The reader loads a file that has both defects.
- **Mapping / notes:** The reader cleans the text before it parses the text.
- **cite:** `src/compat/common.cpp`.

## 3. Synchronization

### 3.1 An edit is lost (`REQ-HAZARD-EDIT-LOST`)

- **Failure:** The list of the service replaces an edit that waits in the queue. Or the user edits an
  entry during a request, and the answer removes the new edit from the queue. Or an edit dialog that
  was open during a merge writes the old values back.
- **Invariant:** A field leaves the queue only when the service has the same value. The edit dialog
  changes only the fields that the user edited.
- **Mapping / notes:** `merge`, `complete`, and `rebase` in `crates/taiga-core/src/changes.rs`.
- **cite:** `modifiedWhileProcessing_` in `src/sync/queue.cpp`.

### 3.2 A partial answer removes entries (`REQ-HAZARD-SYNC-PARTIAL`)

- **Failure:** AniList sends an error together with a part of the list, or a maximum of 500 entries in
  one answer. The merge then removes each entry that is not in the answer.
- **Invariant:** The client returns the complete list or an error. One entry that it cannot read is an
  error.
- **Mapping / notes:** `fetch` in `crates/taiga-core/src/anilist.rs`.
- **cite:** `MediaListCollection` in `docs/reference/anilist-api.graphql`.

### 3.3 The changes go to a different account (`REQ-HAZARD-SYNC-ACCOUNT`)

- **Failure:** The token in the v1 settings belongs to a different user. The application writes the
  changes into the list of that user.
- **Invariant:** The client compares the owner of the token with the account before it gets the list.
- **Mapping / notes:** `fetch` is always the first step of a synchronization.
- **cite:** This project has made a commitment never to introduce this failure.

### 3.4 The access token becomes visible (`REQ-HAZARD-TOKEN-SECRET`)

- **Failure:** An error message, a log, or the state file contains the token. The token gives full
  access to the account.
- **Invariant:** No error message contains the token. The state has no field for the token.
- **Mapping / notes:** `AniList` in `anilist.rs` has no `Debug` implementation.
- **cite:** `src/taiga/accounts.cpp` keeps the token away from the other settings.

### 3.5 A new entry replaces an old entry (`REQ-HAZARD-ADD-OVERWRITE`)

- **Failure:** The local list is old. The user adds an anime as "planning", but AniList already has it
  as "completed" with a score. The synchronization replaces the old entry. Or the user removes the new
  entry again, and the synchronization removes the old entry.
- **Invariant:** The entry of the service stays. The removal of an entry that the service did not get
  from here does not go to the service.
- **Mapping / notes:** `Change::added` in `crates/taiga-core/src/changes.rs`.
- **cite:** This project has made a commitment never to introduce this failure.

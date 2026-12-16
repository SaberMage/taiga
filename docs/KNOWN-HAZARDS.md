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

## 2. Data formats

### 2.1 The v1 files are not well-formed XML (`REQ-HAZARD-V1-XML`)

- **Failure:** v1 writes a `<meta>` element before the root element. It also writes references to
  control characters, for example `&#03;`. A strict XML parser rejects both, and the list is empty.
- **Invariant:** The reader loads a file that has both defects.
- **Mapping / notes:** The reader cleans the text before it parses the text.
- **cite:** `src/compat/common.cpp`.

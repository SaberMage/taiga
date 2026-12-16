# anitomy-ng parses the file names

## Status

accepted (2026-12-16)

## Context

The library view must find the title, the season, and the episode in a file name. Upstream uses
Anitomy, a C++ library of the same author. The rules are large, and release groups use many forms.

## Decision

We use the crate **anitomy-ng** 1.0. It is a port of Anitomy in safe Rust, and its tests use the data
of upstream. Its license is MPL-2.0, which is compatible with GPL-3.0. We rejected bindings to the
C++ library, because they need a C++ compiler for each build.

## Consequences

- The crate also gives a file extension for subtitles and archives. Thus `taiga-core` has its own list
  of video extensions.
- If the crate has no more maintenance, we can copy its code into this repository.

# The Rust workspace is beside the upstream code

## Status

accepted (2026-12-16)

## Context

The remake starts from the upstream repository and copies many of its rules. The upstream tree
already uses `src/` and `tests/`. Upstream v2 continues to change.

## Decision

The Rust code is in `crates/`. The upstream C++ code stays at its original paths and does not
change on this branch. `taiga-core` holds the domain model and the data readers. `taiga-gui` holds
the application. We do not delete the C++ code while features remain to be copied.

## Consequences

- A merge from upstream has conflicts only in the files that both trees share, for example
  `AGENTS.md` and `.gitignore`.
- Tests can use the upstream fixtures in `tests/data/`.
- The repository has two build systems until the remake is complete.

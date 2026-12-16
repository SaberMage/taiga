# taiga-rs — agent working rules

> **Canonical source of truth for how agents work in this repo.** Harness-agnostic:
> Claude Code reads it via the one-line `CLAUDE.md` (`@AGENTS.md`); other harnesses read
> this file directly. Edit working rules HERE, never in `CLAUDE.md`.

`taiga-rs` is a remake of Taiga, the desktop anime list manager, in Rust and without Qt.

**Orientation — read before working:** the current `docs/plans/*-PLAN.md` (the immediate work),
`docs/UPSTREAM-SURVEY.md` (what the C++ application does), `CONTEXT.md` (glossary/model,
authoritative for meaning), `docs/adr/` (decisions), `docs/KNOWN-HAZARDS.md` (invariants we must
not re-break), `docs/{DOCS-STRATEGY,TRACEABILITY}.md`.

## Repository layout

- `crates/taiga-core/` — domain model, list rules, and data readers. It has no GUI dependency.
- `crates/taiga-gui/` — the desktop application.
- `src/`, `tests/`, `deps/`, `cmake/`, `setup/`, `scripts/` — the upstream C++/Qt code. It is
  reference only. Do not change it on this branch. Its own agent rules are in the upstream
  `AGENTS.md`, which `git show 80e0b3f6:AGENTS.md` prints.

## Build and test

```sh
cargo build --workspace
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
traceable-reqs check
```

Tests read the fixtures in `tests/data/`. Tests must not read or write real user data.

## Requirement traceability (binding)

This project uses [`traceable-reqs`](https://github.com/BigscreenVR/traceable-reqs)
(`traceable-reqs.toml` = the authoritative `REQ-*` registry). The full contract is
`docs/TRACEABILITY.md`. The rules you must follow:

1. **Tag evidence in the same change.** When you write a function/test/doc-section that
   satisfies a requirement stage, add its tag in that same commit. The tag forms are in
   `docs/TRACEABILITY.md`. Stages: `doc` / `impl` / `unit` / `int`. Tag *on or immediately
   above* the real evidence — never at file tops to satisfy coverage.
2. **Run `traceable-reqs check` before declaring work done.** Exit-1 means missing/invalid
   evidence — fix it, don't ship it.
3. **New requirement → add it to `traceable-reqs.toml` first** (with a `REQ-*` id), then
   satisfy it. No untracked work; no untagged evidence.
4. **KNOWN-HAZARDS are `REQ-HAZARD-*` requirements** — each needs a test before it's
   "covered." Treat the hazard list as a conformance checklist you must satisfy, not advice.
5. **Activate, don't pre-fail.** Requirements you aren't yet working stay
   `required_stages = []`. Activate (set real stages) only when starting the milestone that
   delivers them.

## Writing standard: ASD-STE100 (binding)

Write all text for a person or an agent in ASD-STE100 (Simplified Technical English). It applies to these texts:

- reports and gate records
- pull requests, issues, requests, and comments
- changelogs and release notes
- commit message bodies
- documentation and requirement text
- messages to other agents

Code, identifiers, commands, and quoted text keep their exact form. The full rule set, the word list, and the audit command are in `docs/WRITING-STE100.md`. Read it before you write a changelog, a pull request, or a report.

## Other conventions

- Match surrounding code style. Copy the upstream data formats and the numeric values of the
  upstream enumerations verbatim. They are the on-disk format of real user data.
- The project is GPL-3.0, because it derives from a GPL-3.0 codebase. Each new dependency must
  have a compatible license. A Qt dependency or a paid dependency is not permitted.
- Honor every `docs/KNOWN-HAZARDS.md` invariant. Each is a `REQ-HAZARD-*` with a test.
- Docs are dual-audience (human + AI dev-agent) per `docs/DOCS-STRATEGY.md`.
- Commit messages end with the project's co-author trailer: `Co-authored by: taiga-rs`.
- Commit and push to `origin rust-remake` as work lands. Do not push to a different branch.

## Plans and context hygiene

- **JIT plans.** Plan the next immediate body of work just-in-time (a short
  `docs/plans/*-PLAN.md`), not the whole project up front. A plan names scope, open design
  questions, tasks, and the gate (build + tests + `traceable-reqs check` green).
- If you finish a significant body of work without need for user intervention, or if your
  context gets too high, you can clear your own context and keep moving:
  1. Create a JIT plan for the next immediate body of work, if it isn't already planned.
  2. Commune the immediate next steps and a broad summary of project status and end goal, then
     recharge.

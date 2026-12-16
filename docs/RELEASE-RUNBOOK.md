# Release runbook

> How a `taiga-rs` release ships. No release exists yet, and no release workflow exists yet. The
> spine is fixed (changelog · bump · regenerate docs · tag · GitHub Release · docs publish);
> **signing / publish specifics are project-filled** — some projects delegate signing to an
> upstream binary, some self-sign, some do neither.

## One-time setup

None. The project does not sign its releases.

## Per release

1. **Bump** the version (`[workspace.package]` in `Cargo.toml`) if needed; **regenerate
   generated docs** (`mdbook build docs-site`, when the site exists); land everything green.
2. **Write the user-facing changelog** — add a `## [<version>] - <date>` section at the top of
   `CHANGELOG.md` with **Added / Changed / Fixed** subsections. This section becomes the GitHub
   Release **body** verbatim, so it is the changelog every user reads. Rules:
   - **User-facing UX only.** What a person using the product notices or does differently. Name
     the actual commands / flags / surfaces they touch.
   - **No internal lingo** — no requirement ids, internal module names, commit hashes, or
     milestone / hazard codes. A reader who has never seen the source must understand every line.
   - **Flag breaking changes** prominently under Changed.
   - The release **fails loudly** if the tagged version has no `## [<version>]` section — the
     changelog is not optional.
3. **Tag**: `git tag <vX.Y.Z> && git push origin <vX.Y.Z>`. This triggers:
   - the **release workflow** — build artifacts, extract this version's `CHANGELOG.md` section
     into the release body, and create the **GitHub Release on this same repo** with the built
     artifacts + checksums;
   - the **docs-publish workflow** — build `docs-site/` and publish to GitHub Pages (drift-gated;
     see `docs/DOCS-STRATEGY.md`).
4. **Sign + publish** (project-specific):
   No signing. Publish the draft release after the gates are green.

## Notes

- The version of `taiga-rs` is independent of the upstream Taiga version.
- `CHANGELOG.md` in the root is the upstream changelog. Put the `taiga-rs` sections above the
  upstream sections, with the title `## [taiga-rs <version>] - <date>`.

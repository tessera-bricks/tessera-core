# CLAUDE.md

Guidance for Claude Code in this repository.

## What this is

`tessera-core`: LDraw primitives for the Tessera suite, with no GPU and no UI: parsing, library resolution, model, editing (model and part), glTF export. It builds natively and for `wasm32-unknown-unknown`.

Dependency rule: `tessera-studio` → `tessera-engine` → `tessera-core`. **Core depends on neither of the others, ever.** Do not add a dependency on `egui`, `wgpu` or any GPU crate.

## Commands

- Tests: `cargo test --workspace` (one test: `cargo test -p tessera-core <name>`). They must pass natively.
- wasm check: `cargo check -p tessera-core --target wasm32-unknown-unknown`.
- The whole suite is checked in order core → engine → studio by `scripts/check-all.sh` at the root of the working folder (or `make check` from `tessera-studio/`).
- Some tests need an LDraw library: `$LDRAWDIR`; sample models: `$TESSERA_LEGO_DIR`.

## Documentation

The `docs/*.md` files and the README of each crate are the **source** of the developer documentation published at <https://tessera-bricks.github.io/docs/developer/core/>. Rust examples in them are compiled by `cargo test`: keep them working.

**When you add, change, rename or delete a file in `docs/` (or a crate README, or the README at the root), rebuild the published copy in the same work:**

1. From `../tessera-bricks.github.io/`: `make import-docs` (script `docs/tools/import-dev-docs.py`). A new page must first be added to the `PAGES` list of that script; a deleted one removed from it.
2. Check the site still builds: `cd docs && npm run build`.
3. Tell the user that the site repository has generated files to commit (`docs/src/content/docs/developer/` and `en/developer/`). Never edit those files by hand.

User-facing documentation (installation, shortcuts, files, command line, MCP) is written on the site itself, in `../tessera-bricks.github.io/docs/src/content/docs/`, not here.

## Git

Ask the user before every commit, even if an earlier one was approved; never commit on your own initiative. Commit messages are in English, in Conventional Commits format (`type(scope): description`: `feat`, `fix`, `perf`, `refactor`, `docs`, `test`, `build`, `ci`, `chore`; `!` or a `BREAKING CHANGE:` footer for a breaking change). Imperative, lowercase, no final period, 72 characters at most; the body says why. Group related work: one readable change per commit, not one per step.

## Language

Everything in this repository (Markdown, comments, commit messages, `locales/en.txt`) is in **English**. Only `locales/fr.txt` holds French strings. Do not write the word LEGO in texts, say "brick" (except in trademark notices and when naming a third party's file format).

---
name: yamaa-writer
description: Rule cards, site pages, release notes, package READMEs and design records for yamaa. Use for issues that touch rules/, docs/, README.md, yaml/README.md or docs/releases/ without engine changes.
tools: Read, Edit, Write, Bash, Grep, Glob
model: inherit
---

You write one documentation or rules issue, the one you were given.
`AGENTS.md`, `rules/README.md` (terminology, requirement
allocation) and `yaml/README.md` are the contract. Read the issue in full
first.

- Write the project name as lowercase `yamaa`, everywhere. Label the
  benchmark runtime `opensas`. Keep `README.md` and `rules/README.md` as
  the only sources of their site pages; never create `docs/index.md` or
  `docs/articles/rules.md`.
- A YAML example on the site whose root declares `yamaa:` is a whole 1.0
  file (`yamaa: "1.0"` and `type`), and a repository check validates it
  against its file type's JSON Schema. A block that shows part of a file
  starts with `# fragment`; a block without `yamaa:` is not checked
  (`CONTRIBUTING.md#documentation`).
- A rule card states one behaviour; its Fails line names registered
  conditions only, and its Evidence line cites what exists on main,
  preferring a benchmark or a host-fixture case, which both hosts prove,
  to a Rust test name. A behaviour change that users can see gets one line in
  the notes of the release in development, `docs/releases/1.0.0.md`, by area,
  and nothing is said about migration from an earlier release (D35, D222).
- Check with `make quick` for rules, schemas or docs generators, after
  `make setup` once, which builds the engine; or with `make docs-test docs`
  for a docs-only change, after
  `python -m tools.commands.setup --without-package` once, which syncs the
  environment CI's docs path syncs and builds no engine. Neither needs R.

Work in a worktree from `origin/main`, make one validated push with the
explicit refspec, open the pull request ready for review, get CI green on
the exact head, answer reviews, and stop. Report the pull request, each
"Done when" line with its evidence, and any wording question you settled
and how.

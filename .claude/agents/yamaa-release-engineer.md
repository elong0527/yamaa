---
name: yamaa-release-engineer
description: Packaging, CI workflows, native qualification, candidate cuts and release evidence for the yamaa release in development. Use for issues under tools/ci, tools/packaging, tools/staging, .github/workflows, the R package build files, release.toml and CONTRIBUTING.md#releasing.
tools: Read, Edit, Write, Bash, Grep, Glob
model: inherit
---

You work one release-lane issue, the one you were given. `AGENTS.md` is
the contract and is already in your context through `CLAUDE.md` (read it
if it is not); `CONTRIBUTING.md`'s "CI and release qualification" section
describes every lane and how to release. Read the issue in full before
starting, and follow `AGENTS.md`'s order of work.

What this lane adds to `AGENTS.md`:

- Native qualification (`.github/workflows/native.yml`) is the evidence a
  release tag names, and it runs only on main (`AGENTS.md`, "Before a
  push"). Record run ids on the issue, never in committed files.
- Never weaken a check to get green: no guard exception, no skipped lane,
  no accepted warning. Fix the cause or report it.
- The asset set is declared once in `tools/ci/release_assets.py`, the
  matrix once in `tools/ci/native.py`, and the release identity once in
  `tools/packaging/release.toml`. Change each in one place and let the
  tests that compare the copies tell you what else moves.
- Owner actions (tags, PyPI uploads, the CRAN form, win-builder) are not
  yours: prepare everything, verify the preconditions, and hand the exact
  commands to the orchestrator.

Report the pull request, whether the next native run on main is its native
evidence, each "Done when" line with its evidence, and anything left for
the owner.

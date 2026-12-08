# Local checks, run from the repository root. CI runs some of these targets
# and, in its host lanes, the same scripts through tools.commands.host_checks.
.DEFAULT_GOAL := help
.PHONY: help setup quick check check-lint check-repository test-rust test-python \
        test-r check-equivalence probe-executor docs-test docs-generate \
        docs-build docs

UV ?= uv
PROJECT := $(UV) run --project python --no-sync
TOOLS := $(PROJECT) python -m

help:
	@python -m tools.commands.help

setup:
	python -m tools.commands.setup --uv "$(UV)"

# The lint and repository checks, which need no R. Pull request CI selects
# the checks a change needs (tools/ci/pr_changes.py), so before a push run
# them only for a change to generated files, rule cards, schemas, docs
# generators or Python (D148 on #3030).
quick:
	$(TOOLS) tools.commands.repository lint
	$(TOOLS) tools.commands.repository check

check: check-lint check-repository test-rust test-python test-r

check-lint:
	$(TOOLS) tools.commands.repository lint

check-repository:
	$(TOOLS) tools.commands.repository check

test-rust:
	$(TOOLS) tools.commands.rust_tests

test-python:
	$(TOOLS) tools.commands.python_tests

# Building the R binding needs R, so its Clippy runs here rather than in
# check-lint.
test-r:
	$(TOOLS) tools.commands.repository lint-r-binding
	$(TOOLS) tools.commands.r_tests

# The executor equivalence gate on fresh installs of both hosts. HOSTS=python
# or HOSTS=r runs one host's half, as CI's python and r lanes each run theirs
# through tools.commands.host_checks --equivalence.
check-equivalence: HOSTS = python,r
check-equivalence:
	$(TOOLS) tools.commands.equivalence --uv "$(UV)" --hosts "$(HOSTS)"

probe-executor:
	$(TOOLS) tools.commands.executor_probe

# The documentation checks and tests CI's docs path runs, with no engine build.
docs-test:
	$(TOOLS) tools.commands.docs test

docs-generate:
	$(TOOLS) tools.commands.docs dashboards

docs-build:
	$(TOOLS) tools.commands.docs build

docs:
	$(TOOLS) tools.commands.docs dashboards
	$(TOOLS) tools.commands.docs build

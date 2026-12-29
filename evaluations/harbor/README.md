# Agent evaluation with Harbor

An agent receives a benchmark's prompt and input datasets, writes an R,
Python or opensas program, and reproduces the independently authored
expected datasets. [Harbor](https://github.com/harbor-framework/harbor)
runs the agent and verifier in separate Docker images. Evaluation results
live on Harbor Hub or in the chosen output directory.

## Sources and generated output

| Source | Purpose |
|---|---|
| `prompts/<benchmark>/full.md` and `conventions.md` | authored requests; the brief tier is derived from the full prompt when used |
| `solutions/<benchmark>/result.R`, `result.py`, `result.sas` | independent reference programs written from the prompt and inputs |
| `scaffold.py`, `check.py` | the full prompt's parts the benchmark fixes, and the prompt checks shared by writers, verifiers and tests |
| `packet.py`, `author.py` | prompt writing without the expected data: the writer's sources, writing and candidate solver tasks or plain folders, and a redacted solver report |
| `system-*.md` | language policy and packages available to the agent |
| `Dockerfile`, `install-r-packages.R`, `install-opensas.sh`, `images.py` | language images and their runtime checks |
| `build.py` | tasks, dataset pages, and model job configurations |
| `grade.py`, `sandbox.py` | grading and isolated program reruns |
| `smoke.py` | the offline Docker preflight: oracle and nop trials through Harbor's verifier, with no model |
| `measurements.json` | authored scaling columns and text substitutions for changed-input checks |
| `leaderboards/config.yaml` | shared Hub schemas, columns, ranking and minimum attempts |
| `leaderboards/task-populations.json` | frozen benchmark populations for versioned boards |
| `leaderboard.py`, `hub.py`, `run.py` | result aggregation and private Hub publication |
| `snapshot.py` | the tasks of a release, built and published under its version |
| `tests/` | prompt, reference, grading, isolation and Hub controls |
| `pyproject.toml`, `uv.lock` | the evaluation's own environment, locked apart from the package: Harbor, the engine built from the checkout and the repository tools |

Benchmark lifecycle, standard, domain and track exclusions come from each
case's `benchmarks/<name>/benchmark.yaml`; a case the opensas track cannot run
states why in `harbor.opensas_exclusion`. Adding a benchmark needs its
metadata, authored prompts and independent reference programs; it needs no
committed brief prompt or per-language leaderboard definition. Follow the
[prompt recipe](prompts/recipe.md) and [tier contract](prompts/README.md).
Prompts are written without the expected data: `author.py` runs the writer
in a Harbor sandbox that holds only the benchmark's sources, and tries each
candidate with solvers that see only the prompt and inputs (recipe section
7); without Docker, `author.py prepare` builds the same folders for
subagents. Nothing the solvers do reaches a writer, and those jobs run
locally and are never uploaded.
The [opensas guide](solutions/opensas.md) covers its runtime and supported
inputs. An explicit request for an excluded track fails with the reason
from that case's metadata.

Tasks, jobs, image diagnostics and exported Hub configurations are generated
outside the checkout. The default is `~/.cache/yamaa-harbor/`, or
`$XDG_CACHE_HOME/yamaa-harbor`; commands accepting `--out` can override it.
A build replaces the tasks, dataset pages and job configurations in that
output directory, while preserving completed jobs.

## Setup and local checks

Use a Docker engine with nftables `fib` support for Harbor's network
allowlist, such as Linux or OrbStack. Install the locked evaluation
environment from the repository root:

```bash
uv sync --project evaluations/harbor
uv run --project evaluations/harbor --no-sync python -m evaluations.harbor.images build
uv run --project evaluations/harbor --no-sync python -m evaluations.harbor.images verify
uv run --project evaluations/harbor --no-sync pytest evaluations/harbor/tests
```

Images are separate agent/verifier pairs for R, Python and opensas. Each
agent image exposes its required runtime, OpenCode and shell text tools.
The verifier adds the trusted Python grader. R packages are installed and
checked by `install-r-packages.R`, shared by the image and CI. Local
reference tests skip unavailable optional runtimes; CI requires its R
packages and runs opensas oracle checks in the built image.

`images verify` checks approved packages, foreign-runtime isolation and
OpenCode permissions before and after Harbor's pinned installer. A local
provider tests both allowed and denied calls, and the exact set of tools the
agent is offered, without a model credential.
The `Harbor` workflow runs on manual dispatch.
Its `solutions` job checks references and prompts; its `oracle` job runs the
harness controls, image checks and real oracle/nop trials; its `advisories`
job checks `uv.lock` with pip-audit and OSV-Scanner.

Run an offline Docker preflight before spending model tokens:

```bash
uv run --project evaluations/harbor --no-sync python -m evaluations.harbor.smoke \
    --out /tmp/yamaa-harbor-preflight
```

The default samples buildable tasks and saves the selection and seed.
Use `--language opensas --all-cases` for its full supported population,
`--benchmarks <name> ...` for specific tasks, and `--seed` to repeat a
sample. Oracle must pass and nop must fail through Harbor's actual
verifier, with no model API calls.

## Build and run a model

```bash
uv run --project evaluations/harbor --no-sync python -m evaluations.harbor.build \
    --model openai/<model> --language python --prompt full \
    --out /tmp/yamaa-harbor-model
uv run --project evaluations/harbor --no-sync python -m evaluations.harbor.run \
    -c /tmp/yamaa-harbor-model/configs/<generated-job>.json
```

`build --help` lists model variants, provider overrides, attempts and
concurrency. Defaults build R and Python full-prompt tasks for every
prompted benchmark. `--prompt conventions brief` selects the other tiers;
each language and tier has a separate dataset and job. Credentials come
from the provider's named environment variable and stay out of task files.

`run` preserves each task and `evaluation.json` before execution. A model
job requires a trajectory, uploads its completed tasks, datasets, job and
eligible leaderboard rows privately to the `yamaa` organization, verifies
the associations, then cleans uploaded local artifacts. Log in with
`harbor auth login` before a publication run. Use the generated jobs from
a committed tree so the stored source revision names the prompts answered.
Restore a cleaned job with `harbor job download <job-id>`.

`--variant` is the model's reasoning effort, such as `max`; OpenCode refuses
one the model does not have. OpenCode is Harbor's `opencode-v2` agent at the
release `build.py` pins, with the model list that release ships, so a model
newer than the pin needs a new pin.

Finish a stopped job from its directory:

```bash
uv run --project evaluations/harbor --no-sync python -m evaluations.harbor.run \
    --resume /tmp/yamaa-harbor-model/jobs/<job>
```

Resume keeps every finished attempt, failed ones included, and runs the
missing and cancelled ones. `--redo <ErrorType>` also repeats the attempts that
error ended, for an outage or a provider's usage limit; name the error before
looking at scores. Repeated attempts are kept in `<job>-set-aside`.

Try new settings on a few benchmarks under another dataset name, so the
published datasets keep every task: `--benchmarks <names> --dataset-prefix
yamaa/yamaa-pilot`. No leaderboard ranks such a job; its upload ends with that
error and keeps the local results.

## Release snapshots

A task's version is the yamaa release that its tree prepares, which
`tools/packaging/release.toml` declares. From 1.0.0, each final release
freezes its tasks on the Hub as its git tag freezes the benchmarks: every
prompted benchmark in each language and prompt tier, except the opensas
exclusions, private to the `yamaa` organization. Each task and dataset carries
the release's version as its Hub tag, so `yamaa/yamaa-sdtm-adam-r@1.0.0` names
the snapshot, while `latest` moves on with later publications.

```bash
uv run --project evaluations/harbor --no-sync python -m evaluations.harbor.snapshot \
    --out /tmp/yamaa-harbor-snapshot
```

builds the snapshot and publishes nothing. With `--publish`, from a clean
checkout of the release's tag and after `harbor auth login`, it also publishes
it; any other checkout, and a candidate, is refused. A dataset that already
carries the tag is left as it is, so an interrupted publication is run again.
A snapshot holds tasks, not results: it runs no model. The command names the
leaderboard that ranks each dataset, or says that none does: a release whose
prompted benchmarks changed needs a new population version first.

## Grading contract

The agent sees its system prompt, task prompt and `/app/input/` data.
Specifications, input schemas, benchmark READMEs, expected data and
references stay out of the agent image. Only the model API host is
reachable while the agent works; the verifier has no network.

Each track requires its own program (`result.R`, `result.py` or
`result.sas`). Calls to another runtime, helper compiler or web tool fail
the language policy, including denied attempts, shell wrappers and bridges
inside a program. Merely naming a runtime in text is allowed. OpenCode
permissions provide an early guard; the independent trajectory audit
makes the scoring decision. An agent gets the shell and the file tools only:
no subagent, second session or Code Mode, whose work the trajectory would not
show.

A passing result must match every requested dataset and reproduce it from
a clean output directory. The verifier also reruns both the reference and
agent program after dropping selected subjects and after changing supported
identifiers, ages, measurements and complete dates. `measurements.json`
adds benchmark-specific numeric measurements and exact text substitutions.
Substitutions cycle through their declared replacements, including empty
units; categorical codes and counts are not measurements. Partial dates
remain unchanged, and so does a completed date stored beside one
(`CMSTDTC_IMP` beside `CMSTDTC`). A changed identifier keeps its length, so a
program may size a text column for the identifiers it was given. A subject the
full prompt names keeps its records and its identifier, since a rule of the
prompt depends on it. These
checks exercise supported counterfactuals and do not prove generalization to
every input.

Reruns execute as an unprivileged user with no access to expected files or
references. Only the program and the original inputs stay in `/app`, R
reads no user profile or environment file, inputs are restored between
runs, outputs are removed, and remaining child processes are killed. A
reference must first reproduce the original expected data. Its recomputed
answer supplies expectations for cross-subject derivations; subject-local
results use restricted expected data when the reference agrees. A reference
failure is a verifier error.

Key cells match exactly, as values of their column type. In the other
columns, integer cells compare exactly, other numbers within `1e-9` times
the largest of 1 and the two values' magnitudes (an absolute `1e-9` when
both are below 1), and text including spaces exactly. Empty cells, `NA`,
`NaN`, `nan`, `.`, `NULL` and `None` mean no value; dates also accept
midnight datetimes, and times of day compare as times.
Row and column order are reported without affecting the score. Extra rows
or columns reduce partial accuracy, and symlink outputs are rejected.
Execution or policy failures receive zero partial credit. Reward is one
only when every required comparison passes. The verifier saves
`grade.json`, `reward.json` and per-file cell differences.

## Versioned leaderboards

`leaderboard.py` derives one board per frozen population, language and
prompt tier. Task names, dataset packages and runtime references come from
`build.py`; Hub schemas and ranking come from `leaderboards/config.yaml`.
Historical populations in `task-populations.json` stay frozen. New tasks can
be evaluated immediately, then admitted to a new population version without
changing previous scores. Version 7 is the population of yamaa 1.0.0: every
SDTM and ADaM benchmark of the release, 205 in all, so a model job over a
dataset of its [snapshot](#release-snapshots) is ranked. A benchmark that any
population names stays on main.

A row represents one job with one agent, model, variant and source commit.
Export requires every board task, equal attempts, finished trials, uniform
agent settings, the expected grading protocol and image references, and
unchanged task resources, timeouts, network and verifier. Export pins the
full source commit in the board identity and metadata. Jobs from different
commits are compared separately.

An opensas board's runtime is the release that `install-opensas.sh` names
at the board's source commit. The image reference,
`yamaa-harbor-agent-opensas:0.8`, does not change between releases, so a
local image can hold an older release than the commit pins. After checking
out a commit, run `images build` and `images verify` again before running
jobs: `verify` compares `opensas --version` with the pinned release. Upstream
withdrew opensas v0.7.4, so a board whose source commit pins v0.7.4 keeps
its rows as recorded, but its images can no longer be built from a fresh
download. Only a machine that still holds a v0.7.4 image, or Docker's cache
of its installation layer, can rerun its jobs. Later commits pin
v0.7.5, and their jobs form new boards.

Boards rank by mean per-task reward, then cell accuracy and cost per
attempt. A model that a subscription covers reports no charge, so its cost is
the list price in `build.py`, reasoning tokens included. When the connection
drops in the middle of an answer and the agent asks again, the provider
reports no tokens for the part it cut off, so the token and cost totals leave
that part out. An errored trial counts as zero. A rank is a claim that a row
scored below the first row of the rank above it, on the tasks both ran.
Each displayed row carries its paired difference from the row above (the
row above's mean per-task reward minus its own, over their shared tasks)
with a 95 percent bootstrap interval that resamples tasks for both rows
together, 2,000 times with a fixed seed. Ranks are given to groups: the top
row starts the first group, and each later row is compared the same way
with the first row of the current group. When that interval includes zero,
or the two share fewer than two tasks, the row cannot be told apart from
the group's first row and shares its rank; otherwise it starts a new group,
ranked at its position. Anchoring each group to its first row keeps a chain
of small steps from sharing one rank across a large gap, so a row can show
an interval that includes zero against the row above yet take a new rank.
A row published before rows recorded their reward per task has an empty
rank and comparison until its job is published again, and its neighbours
compare past it. With one attempt per task, the minimum a board
accepts, the interval measures variation between tasks only, not between
runs of the same agent. Additional metrics include mean row accuracy, token
and cost totals, runtime, each row's own bootstrap interval over tasks, its
mean reward per task, and Harbor's unbiased pass-at-k estimator when enough
attempts exist. Choose attempts before running compared models and keep
task populations and settings equal. Compare prompt tiers using paired
runs; a brief score includes guesses about sponsor choices omitted from
that prompt.

For manual export of restored jobs:

```bash
uv run --project evaluations/harbor --no-sync python -m evaluations.harbor.leaderboard \
    export <board-name> <job-directory> --out /tmp/yamaa-harbor-export
```

The command prints the Hub create commands. Review the generated definition
and rows before running them. Export compares only the jobs it is given,
so give it every job of the board; a job the evaluation run publishes
instead rewrites the ranks and paired differences of every row on its Hub
board. Preserve a published board's population,
source commit and runtime contract when adding compatible rows. A checkout
ranks only jobs of its own grading protocol, so add a row to a board of an
earlier protocol from a checkout of that board's source commit.

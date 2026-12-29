"""Build Harbor tasks, datasets, and job files from yamaa benchmarks.

Every benchmark with a full prompt, `prompts/<benchmark>/full.md`, becomes one
Harbor task per prompt tier and language. `--prompt` picks the tiers (full,
conventions, brief; what each means is in `prompts/README.md`), the full
prompt by default:

    <out>/tasks/<benchmark>[-<tier>]-<language>/   <out> is ~/.cache/yamaa-harbor;
                           a full-prompt task has no tier in its name
      task.toml            deny-all network; the job adds the model API host
      instruction.md       the language's system prompt, then the
                           benchmark's prompt of that tier verbatim
      README.md            the task's page on Harbor Hub
      environment/         FROM the base image, plus the benchmark's input/
      tests/               grade.py, contract.json, the golden files, and the
                           reference solution for the held-out rerun, built
                           into the separate verifier image
      solution/            result.R/result.py/result.sas run by the oracle:
                           the benchmark's reference solution in solutions/
    <out>/datasets/[<tier>-]<language>/README.md   the page of one Harbor Hub
                           dataset, <prefix>-[<tier>-]<language>
    <out>/configs/<job>.json   one Harbor job per tier, language, and
                           variant: the agent, model, variant, provider host
                           and key name
    <out>/jobs/            Harbor job directories

Each language is its own dataset (`yamaa/yamaa-sdtm-adam-r`,
`yamaa/yamaa-sdtm-adam-python`, `yamaa/yamaa-sdtm-adam-opensas`), so R,
Python and opensas are assessed and ranked independently, and so is each
tier (`yamaa/yamaa-sdtm-adam-brief-r`). Tasks never name a model or
provider; the job files do, so one build runs against any provider.
"""

from __future__ import annotations

import argparse
import csv
import json
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

from evaluations.harbor import grade, scaffold
from evaluations.harbor.brief import brief
from tools.benchmark import directories, load_metadata
from tools.packaging import release_identity

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
BENCHMARKS = ROOT / "benchmarks"
PROMPTS = HERE / "prompts"
TIERS = {
    "full": "the complete request, every rule an expected cell depends on",
    "conventions": "the full prompt with its rules cut down to the sponsor's "
    "conventions",
    "brief": "the full prompt without its rules",
}
# Reference solutions, written from the benchmark's full prompt and inputs alone.
SOLUTIONS = HERE / "solutions"
REPO = "https://github.com/elong0527/yamaa"
DATASET_PREFIX = "yamaa/yamaa-sdtm-adam"
AGENT_IMAGES = {
    language: f"yamaa-harbor-agent-{language}:0.8"
    for language in ("r", "python", "opensas")
}
VERIFIER_IMAGES = {
    language: f"yamaa-harbor-verifier-{language}:0.8" for language in AGENT_IMAGES
}
# What the verifier checks, recorded in every task and required by the
# leaderboards: 3 adds changed derivation values, replayed partial credit and
# complete job evidence; 4 isolates language images and records both runtime
# references; 5 runs OpenCode 2 and audits commands inside `eval` and `find -exec`;
# 6 keeps the subjects a prompt names, and a completed date with its partial one;
# 7 keeps the length of a renamed subject, matches numbers within 1e-5, and tells
# a variable or shell function from the program or command that shares its name.
GRADING_PROTOCOL = "7"
OPENCODE_VERSION = "2.6.7"
# List prices in US dollars per million uncached input, cached input and output
# tokens (reasoning included), for models a subscription reports as free.
LIST_PRICES = {"opencode-go/muse-ember-1.1": (0.07, 0.002, 0.35)}
# Build output and Harbor job directories stay outside the repository, whose
# validators read every file in the tree.
OUT = Path(os.environ.get("XDG_CACHE_HOME") or Path.home() / ".cache") / "yamaa-harbor"

PROVIDERS = {
    "anthropic": ("api.anthropic.com", "ANTHROPIC_API_KEY"),
    "openai": ("api.openai.com", "OPENAI_API_KEY"),
    "xai": ("api.x.ai", "XAI_API_KEY"),
    "opencode": ("opencode.ai", "OPENCODE_API_KEY"),
    "opencode-go": ("opencode.ai", "OPENCODE_API_KEY"),
}
# The benchmark's prompt.md stays language-agnostic; the system prompt names
# the language and the required script.
LANGUAGES = {
    "r": {
        "script": "result.R",
        "system": "system-r.md",
        "label": "R",
        "runner": "Rscript",
    },
    "python": {
        "script": "result.py",
        "system": "system-python.md",
        "label": "Python",
        "runner": "python3",
    },
    "opensas": {
        "script": "result.sas",
        "system": "system-opensas.md",
        "label": "opensas",
        "runner": "opensas",
    },
}
INTERPRETER_COMMANDS = ("R", "Rscript", "r", "python", "python3", "opensas")
DEFAULT_LANGUAGES = ("r", "python")
# Harbor installs OpenCode with nvm and npm during agent setup only.
SETUP_HOSTS = (
    "raw.githubusercontent.com",
    "github.com",
    "nodejs.org",
    "registry.npmjs.org",
)
# The only tools an agent gets: `edit` also covers `write`, and
# `external_directory` lets the others reach paths outside /app. OpenCode offers
# many more, and a release can add one: the web, Code Mode (JavaScript with its
# own network access), and subagents, sessions and automations, which can call
# another model and whose calls the audited trajectory leaves out.
TOOLS_ALLOWED = ("shell", "read", "edit", "glob", "grep", "external_directory")
# What a model sees of them. Removing a git worktree counts as an edit; a task
# has none.
TOOLS_OFFERED = {"shell", "read", "edit", "write", "glob", "grep"}
TOOLS_OFFERED |= {"opencode_worktree_remove"}
FOREIGN_COMMANDS = {
    "r": ("python*", "pip*", "ipython*", "jupyter*", "uv", "uvx", "opensas", "sas"),
    "python": ("R", "Rscript", "r", "opensas", "sas"),
    "opensas": (
        "R",
        "Rscript",
        "r",
        "python*",
        "pip*",
        "ipython*",
        "jupyter*",
        "uv",
        "uvx",
    ),
}
OTHER_RUNTIMES = (
    "lua*",
    "node",
    "nodejs",
    "npm",
    "npx",
    "bunx",
    "deno",
    "bun",
    "perl",
    "ruby",
    "julia",
    "php",
    "java",
    "javac",
    "gcc",
    "g++",
    "clang*",
    "cc",
    "c++",
    "rustc",
    "cargo",
    "zig",
    "go",
)


def tool_permissions(language: str | None) -> dict:
    """Prevent common foreign-runtime calls; the independent audit remains required.

    OpenCode checks every command of a pipeline or list, but not the text an
    `eval` runs, so `eval` itself is denied. The denials are written twice: a
    policy is one that nothing overrides, and as permission rules they make
    OpenCode refuse a command it cannot take apart instead of running it. A
    pattern ending in ` *` also matches the program without arguments.
    """
    denied = []
    if language is not None:
        for program in (*FOREIGN_COMMANDS[language], *OTHER_RUNTIMES):
            denied += [("shell", f"{program} *"), ("shell", f"*/{program} *")]
        for command in ("eval", "pip install", "pip3 install", "uv pip install"):
            denied.append(("shell", f"{command} *"))
    # The last rule that matches a call decides it.
    rules = [
        ("*", "*", "deny"),
        *((tool, "*", "allow") for tool in TOOLS_ALLOWED),
        *((tool, resource, "deny") for tool, resource in denied),
    ]
    return {
        "permissions": [
            {"action": action, "resource": resource, "effect": effect}
            for action, resource, effect in rules
        ],
        "policies": [
            {
                "action": "tool.use",
                "resource": f"{action}:{resource}",
                "effect": effect,
            }
            for action, resource, effect in rules
        ],
    }


def opencode_settings(permissions: dict) -> dict:
    """OpenCode's configuration for a trial: nothing outside the task changes it."""
    return {
        "update": "disable",
        "formatter": False,
        "snapshots": False,
        **permissions,
    }


# Settings OpenCode reads from its environment only: the model list, prices and
# effort levels are the ones its pinned release ships.
OPENCODE_ENV = {
    "OPENCODE_DISABLE_MODELS_FETCH": "1",
    "OPENCODE_DISABLE_AUTOUPDATE": "1",
    "OPENCODE_DISABLE_CLAUDE_CODE": "1",
}


SETUP_TIMEOUT_SEC = 900.0
NULL_TOKENS = {"", "NA", "NaN", "nan", ".", "NULL", "None"}


class BuildError(ValueError):
    pass


def task_version() -> str:
    """A task's version is that of the yamaa release its tree prepares."""
    return release_identity.read().cargo


def git_commit() -> str:
    def git(*args: str) -> str:
        return subprocess.run(
            ["git", *args], cwd=ROOT, capture_output=True, text=True, check=True
        ).stdout.strip()

    commit = git("rev-parse", "HEAD")
    dirty = git("status", "--porcelain", "--", "benchmarks", "evaluations")
    return commit + ("+dirty" if dirty else "")


def opensas_exclusions():
    return {
        case.name: metadata["harbor"]["opensas_exclusion"]
        for case in directories(BENCHMARKS)
        if (metadata := load_metadata(case)).get("harbor", {}).get("opensas_exclusion")
    }


def system_prompt(language: str) -> str:
    if language not in LANGUAGES:
        raise BuildError(f"unknown language {language!r}; want {', '.join(LANGUAGES)}")
    return (HERE / LANGUAGES[language]["system"]).read_text(encoding="utf-8").strip()


def instruction(language: str, prompt: str) -> str:
    return system_prompt(language) + "\n\n---\n\n" + prompt.strip() + "\n"


def output_specs(benchmark: Path) -> list[dict]:
    """Each specification that writes a golden dataset, in the order the
    prompt lists them (`scaffold.output_specs`): domains built together (DM
    and SUPPDM) each write their own golden.
    """
    specs = []
    for spec in scaffold.output_specs(benchmark):
        output = spec["output"]
        if not (benchmark / "expected" / Path(output["path"]).name).is_file():
            continue
        if output.get("report"):
            raise BuildError(f"{benchmark.name}: run reports are not graded yet")
        specs.append(spec)
    if not specs:
        raise BuildError(f"{benchmark.name}: no specification writes a golden dataset")
    return specs


def _output_contract(benchmark: Path, spec: dict) -> dict:
    output = spec["output"]
    name = Path(output["path"]).name
    columns = list(output["columns"])
    keys = list(spec["keys"])
    declared = {c["name"]: c.get("type") for c in spec.get("columns", [])}
    types = {}
    for column in columns:
        kind = declared.get(column)
        if kind not in ("str", "int", "float", "date", "datetime", "time"):
            raise BuildError(f"{benchmark.name}: {column} has type {kind!r}")
        types[column] = kind
    with (benchmark / "expected" / name).open(newline="", encoding="utf-8") as handle:
        reader = csv.reader(handle)
        header = next(reader)
        rows = list(reader)
    if header != columns:
        raise BuildError(
            f"{benchmark.name}: golden {name} header differs from the spec"
        )
    seen = set()
    for row in rows:
        record = dict(zip(header, row, strict=True))
        key = tuple(record[k] for k in keys)
        if key in seen or any(part.strip() == "" for part in key):
            raise BuildError(f"{benchmark.name}: golden key {key} is not unique")
        seen.add(key)
        # The grader reads these tokens as no value, so a golden cell that
        # holds one as text could never be matched.
        literal = [v for v in row if v.strip() and v.strip() in NULL_TOKENS]
        if literal:
            raise BuildError(f"{benchmark.name}: golden {name} holds {literal[0]!r}")
    return {"file": name, "columns": columns, "keys": keys, "types": types}


def named_subjects(benchmark: Path) -> list[str]:
    """The input subjects the full prompt names, because a rule of theirs does.

    The reruns on changed inputs leave them alone. Every tier shares the list,
    so its tasks are graded on the same inputs.
    """
    prompt = PROMPTS / benchmark.name / "full.md"
    if not prompt.is_file():
        return []
    said = set(re.findall(r"[\w.-]*\w", prompt.read_text(encoding="utf-8")))
    _, subjects = grade._input_subjects(benchmark / "input")
    return [s for s in subjects if not s.isdecimal() and s in said]


def contract_for(benchmark: Path, language: str) -> dict:
    """Outputs, columns, keys and column types, checked against the golden."""
    if language not in LANGUAGES:
        raise BuildError(f"unknown language {language!r}; want {', '.join(LANGUAGES)}")
    exclusion = load_metadata(benchmark).get("harbor", {}).get("opensas_exclusion")
    if language == "opensas" and exclusion:
        raise BuildError(f"{benchmark.name}: {exclusion}")
    outputs = [_output_contract(benchmark, s) for s in output_specs(benchmark)]
    return {
        "benchmark": benchmark.name,
        "language": language,
        "script": LANGUAGES[language]["script"],
        "outputs": outputs,
        # Outputs keyed by subject are rechecked on inputs whose subject
        # identifiers and supported derivation inputs are changed at runtime.
        "challenge_required": any("USUBJID" in o["columns"] for o in outputs),
        "named_subjects": named_subjects(benchmark),
    }


def _as_text(data: bytes) -> str | None:
    """The file as text a script can hold verbatim, or None for binary data.

    A carriage return or other control character could be rewritten when the
    script itself is read, so such a file is written from its bytes instead.
    """
    try:
        text = data.decode("utf-8")
    except UnicodeDecodeError:
        return None
    if any(ord(c) < 32 and c not in "\n\t" for c in text):
        return None
    return text


def _variable(name: str, language: str) -> str:
    base = re.sub(r"\W", "_", name)
    return base.lower() if language == "r" else base.upper()


def _r_literal(text: str) -> str:
    # An R raw string r"-(...)-" ends at the first `)-"`; add dashes until the
    # text holds no such sequence.
    dashes = "---"
    while f'){dashes}"' in text:
        dashes += "-"
    return f'r"{dashes}({text}){dashes}"'


def _python_literal(text: str) -> str:
    body = text.replace("\\", "\\\\")
    if '"""' in body or body.endswith('"'):
        body = body.replace('"', '\\"')
    return f'"""\\\n{body}"""'


def oracle_script(language: str, golden: list[Path]) -> str:
    """A script in the track's language that writes the golden files byte for
    byte, so the oracle also passes the grader's rerun.

    It holds each golden as readable text, so a reviewer can see what the
    oracle writes; only a binary golden (parquet) is held as bytes.
    """
    if language not in DEFAULT_LANGUAGES:
        raise BuildError("literal golden writers are only available for R and Python")
    label = LANGUAGES[language]["label"]
    script = LANGUAGES[language]["script"]
    lines = [
        f"# Oracle for Harbor's oracle agent ({label} track).",
        "#",
        "# Not a derivation: it writes the benchmark's expected datasets exactly",
        "# as stored, to check that the task builds, that the verifier's rerun",
        "# reproduces the output, and that the grader scores 1. An agent's own",
        f"# script is in its trial's artifacts at /app/output/{script}.",
        "",
    ]
    if language == "python":
        lines += ["from pathlib import Path", ""]
    for path in golden:
        data = path.read_bytes()
        text = _as_text(data)
        target = f"/app/output/{path.name}"
        variable = _variable(path.name, language)
        if language == "r":
            if text is None:
                values = ", ".join(f"0x{b:02x}" for b in data)
                lines.append(f"{variable} <- as.raw(c({values}))")
            else:
                lines.append(f"{variable} <- charToRaw({_r_literal(text)})")
            lines += [f'writeBin({variable}, "{target}")', ""]
        else:
            if text is None:
                lines.append(f'{variable} = bytes.fromhex("{data.hex()}")')
            else:
                lines.append(f"{variable} = {_python_literal(text)}.encode()")
            lines += [f'Path("{target}").write_bytes({variable})', ""]
    return "\n".join(lines)


def task_name(
    benchmark: str, language: str, tier: str = "full", *, candidate: bool = False
) -> str:
    """`<benchmark>-[<tier>-]<language>`; the language stays last
    (`task_language`)."""
    if tier not in TIERS:
        raise BuildError(f"unknown prompt tier {tier!r}; want {', '.join(TIERS)}")
    if candidate and tier != "full":
        raise BuildError("a candidate prompt stands in for the full prompt only")
    tier = "candidate" if candidate else tier
    return "-".join(p for p in (benchmark, tier, language) if p and p != "full")


def task_toml(
    benchmark: str,
    tags: dict[str, str],
    domain: str,
    commit: str,
    language: str,
    tier: str = "full",
    *,
    image: str | None = None,
    verifier_image: str | None = None,
    challenge_required: bool = False,
    candidate: bool = False,
) -> str:
    standard, lifecycle = tags["standard"], tags["lifecycle"]
    noun = "datasets" if " and " in domain else "dataset"
    label = LANGUAGES[language]["label"]
    source = "" if tier == "full" else f", from its {tier} prompt"
    # A candidate prompt's task is graded without a reference and never
    # ranked: no leaderboard accepts its grading protocol.
    protocol = GRADING_PROTOCOL
    if candidate:
        source, protocol = ", from a candidate full prompt", f"{protocol}-candidate"
    return f"""\
schema_version = "1.4"
artifacts = ["/app", "/logs/agent/trajectory.json"]

[task]
name = "yamaa/{task_name(benchmark, language, tier, candidate=candidate)}"
version = "{task_version()}"
description = "Create the {domain} {noun} of the yamaa benchmark {benchmark} in {label}{source}."
keywords = ["cdisc", "{standard.lower()}", "clinical-data"]

[metadata]
benchmark = "{benchmark}"
language = "{language}"
prompt = "{tier}"
standard = "{standard}"
domain = "{domain}"
lifecycle = "{lifecycle}"
yamaa_commit = "{commit}"
grading_protocol = "{protocol}"
image_reference = {json.dumps(image or AGENT_IMAGES[language])}
verifier_image_reference = {json.dumps(verifier_image or VERIFIER_IMAGES[language])}
challenge_required = {str(challenge_required).lower()}
publicly_indexed = {str(not candidate).lower()}

[agent]
timeout_sec = 1800.0
user = "agent"
network_mode = "allowlist"
allowed_hosts = []

[environment]
build_timeout_sec = 1800.0
cpus = 2
memory_mb = 4096
network_mode = "allowlist"
allowed_hosts = []

[verifier]
environment_mode = "separate"
timeout_sec = 900.0

[verifier.environment]
network_mode = "no-network"
"""


def _source_link(commit: str, path: str) -> str:
    """`path` at the build's commit on GitHub, or the bare path when the
    build is not from a commit (a test) or not from a clean tree."""
    if not re.fullmatch(r"[0-9a-f]{40}", commit):
        return f"`{path}`"
    return f"[`{path}`]({REPO}/tree/{commit}/{path})"


def _commit_label(commit: str) -> str:
    sha, dirty, _ = commit.partition("+")
    label = f"`{sha[:8]}`" if re.fullmatch(r"[0-9a-f]{40}", sha) else f"`{sha}`"
    return label + (" with uncommitted changes" if dirty else "")


def benchmark_title(benchmark: Path) -> str:
    readme = (benchmark / "README.md").read_text(encoding="utf-8")
    title = re.search(r"^# (.+)$", readme, re.MULTILINE)
    return title.group(1).strip() if title else benchmark.name


def _benchmark_body(benchmark: Path) -> str:
    lines = (benchmark / "README.md").read_text(encoding="utf-8").splitlines()
    body = [line for line in lines if not line.startswith("# ")]
    return "\n".join(body).strip()


def prompt_text(benchmark: Path, tier: str = "full") -> str:
    if tier not in TIERS:
        raise BuildError(f"unknown prompt tier {tier!r}; want {', '.join(TIERS)}")
    directory = PROMPTS / benchmark.name
    if tier == "brief":
        return brief((directory / "full.md").read_text(encoding="utf-8"))
    return (directory / f"{tier}.md").read_text(encoding="utf-8")


def reference_solution(benchmark: Path, language: str) -> Path | None:
    path = SOLUTIONS / benchmark.name / LANGUAGES[language]["script"]
    return path if path.is_file() else None


def task_readme(
    benchmark: Path,
    contract: dict,
    inputs: list[str],
    commit: str,
    tier: str = "full",
    *,
    candidate: bool = False,
) -> str:
    """The task page on Harbor Hub. It sits at the task root, which never
    enters the agent's container."""
    language = contract["language"]
    label, script = LANGUAGES[language]["label"], contract["script"]
    other = " or ".join(v["label"] for k, v in LANGUAGES.items() if k != language)
    article = "an" if language == "r" else "a"
    runner = LANGUAGES[language]["runner"]
    tags = load_metadata(benchmark)
    domain = " and ".join(s["domain"] for s in output_specs(benchmark))
    tiers = _source_link(commit, "evaluations/harbor/prompts/README.md")
    if candidate:
        oracle = """\
The agent gets a candidate full prompt that is not committed yet
(`evaluations/harbor/author.py`). No reference solution is written from it
yet, so this task has no oracle, skips the held-out and changed-input
reruns, and is never ranked."""
    elif tier == "full":
        oracle = f"""\
`solution/{script}` is the benchmark's reference solution, written from its
full prompt and inputs alone. Harbor's oracle agent runs it to check that
the prompt can be solved and that the grader scores a correct answer 1."""
    else:
        oracle = f"""\
`solution/{script}` is the benchmark's reference solution, written from its
full prompt and inputs alone. Harbor's oracle agent runs it to check that
the task builds and that the grader scores a correct answer 1. The agent
gets the {tier} prompt, which states less, so a passing oracle does not
show that this prompt alone can be solved."""
    outputs = "\n".join(
        f"- `/app/output/{o['file']}`, keyed by {', '.join(f'`{k}`' for k in o['keys'])},"
        f" with columns {', '.join(f'`{c}`' for c in o['columns'])}."
        for o in contract["outputs"]
    )
    given = (
        ""
        if tier == "full"
        else f"\nThe agent gets the benchmark's {tier} prompt: {TIERS[tier]}.\n"
        f"{tiers} says what each prompt tier keeps.\n"
    )
    source_tier = "full" if tier == "brief" else tier
    prompt = f"evaluations/harbor/prompts/{benchmark.name}/{source_tier}.md"
    prompt_row = f"{tier}: {_source_link(commit, prompt)}"
    if candidate:
        prompt_row = "a candidate full prompt, not committed"
    return f"""\
# yamaa/{task_name(benchmark.name, language, tier, candidate=candidate)}

The agent writes the {domain} data of the yamaa benchmark
`{benchmark.name}` with {article} {label} script, in a sandbox with no internet, and
is graded cell by cell against the benchmark's expected data.
{given}
| | |
|---|---|
| Benchmark | {_source_link(commit, f"benchmarks/{benchmark.name}")} |
| Prompt | {prompt_row} |
| Standard and domain | {tags["standard"]}, {domain} |
| Track | {label}: `/app/output/{script}`, rerun with `{runner}` |
| Lifecycle | {tags["lifecycle"]} |
| Built from | yamaa commit {_commit_label(commit)} |

## The benchmark: {benchmark_title(benchmark)}

{_benchmark_body(benchmark)}

## What the agent gets

- `instruction.md`: the {label} system prompt, then the benchmark's {tier}
  prompt verbatim.
- Its input data in `/app/input/`: {", ".join(f"`{name}`" for name in inputs)}.
- {label} with the packages the system prompt lists, preinstalled; it may
  not install others.

The benchmark's specification, README, expected data, and input schemas
never enter the agent's container.

## Network

- **While the agent works:** only the model provider's API host, which the
  job adds. Every other host is blocked, and OpenCode's `webfetch` and
  `websearch` tools are denied.
- **During setup:** the job also opens the hosts Harbor installs OpenCode
  from (GitHub, `nodejs.org`, the npm registry), before the agent starts.
- **The verifier:** no network.

## Grading

`tests/grade.py` sets the reward to 1 only when all of these hold:

{outputs}
- Each cell matches the expected value read as its column's type: integers
  exactly, other numbers within a relative 1e-9, dates also as midnight
  datetimes, times of day as `hh:mm:ss`, text exactly.
  Column and row order are not graded.
- `/app/output/{script}`, rerun by the verifier with `{runner}` after its
  output is deleted, writes the same data again.
- Held out: rerun on inputs without selected subjects and recompute the
  answer. Use the golden restricted to the kept subjects when the reference
  agrees; otherwise use the reference's validated answer on the reduced
  inputs. The reference must first match the original golden. A check that
  does not discriminate is recorded and skipped; a reference crash or
  invalid output is a verifier error.
- Changed inputs: when the output carries subjects, rerun with identifiers
  renamed and supported ages, measurements and complete dates changed, it
  writes the data the reference computes from those inputs. The seed and
  changed columns are recorded in the grade.
- The trajectory and the script use no {other} and no web tool, and a
  model's job must leave a trajectory to check.

Every rerun restores the original inputs and runs the script as an
unprivileged user that cannot read the grading files; an output that is a
symlink is rejected.

`reward.json` also reports `cell_accuracy`, `row_accuracy`, `reproduced`,
`web_tool_calls`, `language_violations`, `held_out_checked`, `held_out`,
`challenge_checked`, and `challenge_passed`.
Partial accuracy is the minimum across the submitted files and every checked
rerun. A failed execution or policy violation gets zero partial credit, while
an executable, partly correct derivation keeps credit. Extra rows and columns
reduce accuracy; missing columns cannot count as fully correct rows.

## Oracle

{oracle}
An agent's own script is in its trial's artifacts at `/app/output/{script}`.
"""


def task_language(task: Path) -> str:
    return task.name.rpartition("-")[2]


def task_tier(task: Path) -> str:
    config = (task / "task.toml").read_text(encoding="utf-8")
    return re.search(r'^prompt = "(.+)"$', config, re.MULTILINE).group(1)


def dataset_name(prefix: str, language: str, tier: str = "full") -> str:
    return f"{prefix}-{language}" if tier == "full" else f"{prefix}-{tier}-{language}"


def dataset_dir(language: str, tier: str = "full") -> str:
    return language if tier == "full" else f"{tier}-{language}"


def dataset_readme(
    prefix: str, language: str, tasks: list[Path], commit: str, tier: str = "full"
) -> str:
    rows = []
    for task in sorted(tasks):
        config = (task / "task.toml").read_text(encoding="utf-8")
        benchmark = re.search(r'^benchmark = "(.+)"$', config, re.MULTILINE).group(1)
        domain = re.search(r'^domain = "(.+)"$', config, re.MULTILINE).group(1)
        standard = re.search(r'^standard = "(.+)"$', config, re.MULTILINE).group(1)
        rows.append(
            f"| `yamaa/{task.name}` | {benchmark_title(BENCHMARKS / benchmark)} "
            f"| {standard} | {domain} |"
        )
    label, script = LANGUAGES[language]["label"], LANGUAGES[language]["script"]
    article = "an" if language == "r" else "a"
    others = [lang for lang in LANGUAGES if lang != language]
    other_label = " or ".join(LANGUAGES[lang]["label"] for lang in others)
    other_datasets = ", ".join(
        f"`{dataset_name(prefix, lang, tier)}`" for lang in others
    )
    track = f"{label} track" if tier == "full" else f"{label} track, {tier} prompts"
    given = (
        ""
        if tier == "full"
        else f"\n\nEvery task gives the agent the benchmark's {tier} prompt: "
        f"{TIERS[tier]}.\n"
        f"{_source_link(commit, 'evaluations/harbor/prompts/README.md')} says "
        "what each prompt tier keeps. The same tasks on the full prompt are the\n"
        f"dataset `{dataset_name(prefix, language)}`."
    )
    return f"""\
# {dataset_name(prefix, language, tier)}

Agent evaluation tasks built from [yamaa]({REPO}) benchmarks, {track}.
In each task an AI coding agent gets a benchmark's prompt and input data in
a sandbox with no internet, writes {article} {label} script that derives the
requested CDISC dataset, and is graded cell by cell against the benchmark's
expected data. The other language datasets are {other_datasets}, each with
its own supported cases and leaderboard.{given}

Built from yamaa commit {_commit_label(commit)} by
{_source_link(commit, "evaluations/harbor/build.py")}.

## Tasks

| Task | Benchmark | Standard | Domain |
|---|---|---|---|
{chr(10).join(rows)}

## How every task runs

- **{label} only.** The instruction is the {label} system prompt, then the
  benchmark's {tier} prompt. The agent must write `/app/output/{script}`;
  calling {other_label} zeroes the trial.
- **Closed book.** The agent sees only its instruction and `/app/input/`.
  While it works, only the model provider's API host is reachable, and
  OpenCode's web tools are denied. The verifier has no network.
- **Graded on reproduced data.** The reward is 1 when every requested
  dataset matches the expected data cell by cell, and the verifier's rerun
  of the agent's script from a clean state writes the same data. Rerun
  again without every third subject, the script must write the expected
  data of the subjects kept, so writing the rows literally does not pass.
- **Oracle.** Each task's `solution/` holds the script Harbor's oracle agent
  runs: the benchmark's reference solution, written from its full prompt,
  which must score 1, changed-input reruns included.

Each task's README has its benchmark, inputs, outputs, and grading rules.
The harness is described in
{_source_link(commit, "evaluations/harbor/README.md")}.
"""


def build_task(
    benchmark: Path,
    tasks: Path,
    image: str | None,
    commit: str,
    language: str,
    tier: str = "full",
    *,
    verifier_image: str | None = None,
    candidate: str | None = None,
) -> Path:
    """`candidate` stands in for the committed full prompt (`author.py solve`).
    No reference is written from it yet, so its task has no oracle, skips
    the held-out and changed-input reruns, and is never ranked.
    """
    contract = contract_for(benchmark, language)
    image = image or AGENT_IMAGES[language]
    verifier_image = verifier_image or VERIFIER_IMAGES[language]
    trial = candidate is not None
    # The held-out and changed-input reruns compute their answers with the
    # reference, so a ranked task cannot be graded without one.
    reference = None if trial else reference_solution(benchmark, language)
    if trial:
        contract["challenge_required"] = False
    elif reference is None:
        raise BuildError(
            f"{benchmark.name}-{language}: a derivation reference is required"
        )
    domain = " and ".join(s["domain"] for s in output_specs(benchmark))
    prompt = (candidate if trial else prompt_text(benchmark, tier)).strip()
    task = tasks / task_name(benchmark.name, language, tier, candidate=trial)
    if task.exists():
        shutil.rmtree(task)
    (task / "environment").mkdir(parents=True)
    (task / "tests").mkdir()

    task_text = task_toml(
        benchmark.name,
        load_metadata(benchmark),
        domain,
        commit,
        language,
        tier,
        image=image,
        verifier_image=verifier_image,
        challenge_required=contract["challenge_required"],
        candidate=trial,
    )
    (task / "task.toml").write_text(task_text)
    (task / "instruction.md").write_text(instruction(language, prompt))

    # Data files only: an input schema (`*.schema.yaml`) is the yamaa
    # specification whose output columns type the input, not source data.
    shutil.copytree(
        benchmark / "input",
        task / "environment" / "input",
        ignore=shutil.ignore_patterns("*.yaml", "*.yml"),
    )
    (task / "environment" / "Dockerfile").write_text(
        f"FROM {image}\nCOPY --chown=agent:agent input/ /app/input/\n"
    )
    inputs = sorted(p.name for p in (task / "environment" / "input").iterdir())
    (task / "README.md").write_text(
        task_readme(benchmark, contract, inputs, commit, tier, candidate=trial)
    )

    golden = [benchmark / "expected" / o["file"] for o in contract["outputs"]]
    (task / "tests" / "expected").mkdir()
    for path in golden:
        shutil.copyfile(path, task / "tests" / "expected" / path.name)
    shutil.copyfile(HERE / "grade.py", task / "tests" / "grade.py")
    shutil.copyfile(HERE / "measurements.json", task / "tests" / "measurements.json")
    # The sandbox runs the agent's script as an unprivileged user, restores
    # these original inputs before every rerun, and keeps /tests private.
    shutil.copyfile(HERE / "sandbox.py", task / "tests" / "sandbox.py")
    shutil.copyfile(task / "task.toml", task / "tests" / "task.toml")
    shutil.copytree(task / "environment" / "input", task / "tests" / "input")
    (task / "tests" / "contract.json").write_text(json.dumps(contract, indent=2))
    (task / "tests" / "test.sh").write_text(
        "#!/usr/bin/env bash\n"
        "# No reward.json on a grader crash, so Harbor records a verifier error.\n"
        "set -euo pipefail\n"
        "python3 /tests/grade.py --rerun --sandbox\n"
    )
    (task / "tests" / "Dockerfile").write_text(
        f"FROM {verifier_image}\n"
        "COPY --chmod=755 test.sh /tests/test.sh\n"
        "COPY grade.py sandbox.py measurements.json contract.json task.toml /tests/\n"
        "COPY input/ /tests/input/\n"
        "COPY expected/ /tests/expected/\n"
        + ("" if reference is None else "COPY reference/ /tests/reference/\n")
        + "RUN chmod 700 /tests\n"
    )
    if reference is None:
        return task
    script = LANGUAGES[language]["script"]
    (task / "tests" / "reference").mkdir()
    shutil.copyfile(reference, task / "tests" / "reference" / script)
    (task / "solution" / "expected").mkdir(parents=True)
    for path in golden:
        shutil.copyfile(path, task / "solution" / "expected" / path.name)
    shutil.copyfile(reference, task / "solution" / script)
    runner = LANGUAGES[language]["runner"]
    solve = task / "solution" / "solve.sh"
    solve.write_text(
        "#!/usr/bin/env bash\n"
        "# Oracle: runs the reference solution to prove packaging, the reruns,\n"
        "# and grading.\n"
        "set -euo pipefail\n"
        "mkdir -p /app/output\n"
        f"cp /solution/{script} /app/output/{script}\n"
        f"{runner} /app/output/{script}\n"
    )
    solve.chmod(0o755)
    return task


def job_config(
    tasks: list[Path],
    *,
    model: str,
    api_host: str | None,
    key_env: str | None,
    variant: str | None,
    n_attempts: int,
    n_concurrent: int,
    job_name: str | None,
    jobs_dir: Path,
    dataset: str | None = None,
    permissions: dict | None = None,
) -> dict:
    """`permissions` replaces the language policy of the tasks' track, for
    jobs that write prompts (`author.py`)."""
    if permissions is None:
        languages = {task_language(task) for task in tasks}
        if len(languages) > 1:
            raise BuildError("one model job must have exactly one language")
        permissions = tool_permissions(next(iter(languages), None))
    provider = model.partition("/")[0]
    known_host, known_key = PROVIDERS.get(provider, (None, None))
    host, key = api_host or known_host, key_env or known_key
    if not host or not key:
        raise BuildError(
            f"unknown provider {provider!r}; pass --api-host and --key-env"
        )
    kwargs: dict = {
        "version": OPENCODE_VERSION,
        "opencode_config": opencode_settings(permissions),
    }
    if variant:
        kwargs["variant"] = variant
    config: dict = {
        "jobs_dir": str(jobs_dir),
        "n_attempts": n_attempts,
        "n_concurrent_trials": n_concurrent,
        "retry": {"max_retries": 0},
        "environment": {
            "type": "docker",
            "extra_allowed_hosts": sorted({host, *SETUP_HOSTS}),
        },
        # Without a trajectory the language and web-tool audit has nothing
        # to read, so a model's trial must leave one.
        "verifier": {"env": {"YAMAA_REQUIRE_TRAJECTORY": "1"}},
        "agents": [
            {
                "name": "opencode-v2",
                "model_name": model,
                "kwargs": kwargs,
                "env": {
                    key: "${" + key + "}",
                    **OPENCODE_ENV,
                },
                "extra_allowed_hosts": [host],
                # Installing OpenCode is slow when many trials download at
                # once; the agent's own time limit stays the task's.
                "override_setup_timeout_sec": SETUP_TIMEOUT_SEC,
            }
        ],
        "tasks": [
            {"path": str(t), **({"source": dataset} if dataset else {})} for t in tasks
        ],
    }
    if job_name:
        config["job_name"] = job_name
    return config


def build_selection(
    names: list[str],
    *,
    languages: list[str],
    tasks_dir: Path,
    image: str | None,
    commit: str,
    strict: bool,
    tiers: tuple[str, ...] = ("full",),
    verifier_image: str | None = None,
) -> tuple[list[Path], list[str]]:
    """With `strict` (explicit `--benchmarks`) an unsupported benchmark
    raises; otherwise it is skipped and reported, so the default
    every-prompt build keeps working as new prompts land ahead of grader
    support.
    """
    tasks, skipped = [], []
    for name in names:
        for tier in tiers:
            for language in languages:
                try:
                    tasks.append(
                        build_task(
                            BENCHMARKS / name,
                            tasks_dir,
                            image,
                            commit,
                            language,
                            tier,
                            verifier_image=verifier_image,
                        )
                    )
                except BuildError as exc:
                    if strict:
                        raise
                    skipped.append(f"{task_name(name, language, tier)}: {exc}")
    return tasks, skipped


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--benchmarks", nargs="*", help="default: every prompt")
    parser.add_argument(
        "--language",
        nargs="*",
        choices=sorted(LANGUAGES),
        default=sorted(DEFAULT_LANGUAGES),
        help="default: R and Python; --language opensas selects the confident native-input cases",
    )
    parser.add_argument(
        "--prompt",
        nargs="*",
        choices=list(TIERS),
        default=["full"],
        help="prompt tiers, one dataset and job each; default: the full prompt",
    )
    parser.add_argument("--model", required=True, help="provider/model")
    parser.add_argument("--api-host", help="model API host, for other providers")
    parser.add_argument("--key-env", help="API key variable, for other providers")
    parser.add_argument(
        "--variant",
        nargs="*",
        help="OpenCode model variants (reasoning effort), one job each",
    )
    parser.add_argument("--n-attempts", type=int, default=1)
    parser.add_argument("--n-concurrent", type=int, default=1)
    parser.add_argument("--job-name", help="job name prefix; default: the model's name")
    parser.add_argument(
        "--dataset-prefix",
        default=DATASET_PREFIX,
        help="Harbor Hub dataset name, before -[<tier>-]<language>",
    )
    parser.add_argument("--image", help="agent image override; requires one --language")
    parser.add_argument(
        "--verifier-image", help="verifier image override; requires one --language"
    )
    parser.add_argument("--out", type=Path, default=OUT)
    args = parser.parse_args()

    if (args.image or args.verifier_image) and len(args.language) != 1:
        parser.error("image overrides require exactly one language")

    names = args.benchmarks or sorted(p.parent.name for p in PROMPTS.glob("*/full.md"))
    commit = git_commit()
    out = args.out.resolve()
    tasks_dir, datasets_dir, configs_dir = (
        out / "tasks",
        out / "datasets",
        out / "configs",
    )
    # Start clean: a task left from an earlier build would still be picked up
    # by `harbor run -p <tasks>`, a dataset manifest would still list it, and
    # a job file would still run it.
    for directory in (tasks_dir, datasets_dir, configs_dir):
        if directory.exists():
            shutil.rmtree(directory)
    tasks, skipped = build_selection(
        names,
        languages=args.language,
        tasks_dir=tasks_dir,
        image=args.image,
        verifier_image=args.verifier_image,
        commit=commit,
        strict=args.benchmarks is not None,
        tiers=tuple(args.prompt),
    )
    if not tasks:
        raise BuildError("no buildable benchmark with a full prompt")
    for line in skipped:
        print(f"skip {line}", file=sys.stderr)
    base = args.job_name or args.model.rpartition("/")[2]
    configs_dir.mkdir(parents=True)
    print(
        f"built {len(tasks)} task(s) ({', '.join(args.prompt)}; "
        f"{', '.join(args.language)}) in {tasks_dir}"
    )
    groups = sorted({(task_tier(t), task_language(t)) for t in tasks})
    for tier, language in groups:
        own = [t for t in tasks if (task_tier(t), task_language(t)) == (tier, language)]
        readme = datasets_dir / dataset_dir(language, tier) / "README.md"
        readme.parent.mkdir(parents=True)
        readme.write_text(
            dataset_readme(args.dataset_prefix, language, own, commit, tier)
        )
        print(f"dataset {dataset_name(args.dataset_prefix, language, tier)}: {readme}")
        stem = (base, None if tier == "full" else tier, language)
        for variant in args.variant or [None]:
            name = "-".join(part for part in (*stem, variant) if part)
            config = job_config(
                own,
                model=args.model,
                api_host=args.api_host,
                key_env=args.key_env,
                variant=variant,
                n_attempts=args.n_attempts,
                n_concurrent=args.n_concurrent,
                job_name=name,
                jobs_dir=out / "jobs",
                dataset=dataset_name(args.dataset_prefix, language, tier),
            )
            job = configs_dir / f"{name}.json"
            job.write_text(json.dumps(config, indent=2) + "\n")
            print(f"job: {job}")


if __name__ == "__main__":
    main()

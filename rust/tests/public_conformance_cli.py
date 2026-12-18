"""Run the benchmark corpus through an installed `yamaa` command-line binary.

The command line's public conformance runner (#3060). It reads the plan that
`python -m tools.conformance.public_conformance plan` writes, stages each
benchmark without its expected files, runs the binary with `--format json` for
each call the plan gives the command line, and records the exit status,
standard error and the JSON document of each run. As the Python and R runners
do (#3312), the record keeps the paths a save wrote relative to the case's
root. Run it with python -I: it needs the standard library alone, and the
comparator stays the only reader of expected truth.

The plan excludes, for the command line, each benchmark whose project supplies
project functions: these runs start no interpreter worker, so a specification
that calls one fails before it reads data (#3030 section 2.3).

The binary reads only 1.x files (#3030 D122, D125), so the runner runs
converted copies, which `python -m tools.commands.cli_conformance` writes.
Each run must exit with status 0 or 1 and print one JSON document; any other
run, such as one that exits 2 (D68), makes its record an error.
"""

from __future__ import annotations

import argparse
import json
import shutil
import subprocess
from pathlib import Path

PROTOCOL = "public-conformance/1"
TIMEOUT = 600


def write_json(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(
        json.dumps(value, indent=2, ensure_ascii=True) + "\n", encoding="utf-8"
    )


def invoke(binary, arguments, cwd):
    result = subprocess.run(
        [binary, *arguments],
        cwd=cwd,
        capture_output=True,
        timeout=TIMEOUT,
        check=False,
    )
    return {
        "exit_status": result.returncode,
        "stdout": result.stdout.decode("utf-8", "replace"),
        "stderr": result.stderr.decode("utf-8", "replace"),
    }


def observe(example, fixtures, work, binary):
    record = {"example": example["name"], "excluded": None, "calls": [], "error": None}
    planned = example["cli"]
    if planned["excluded"]:
        record["excluded"] = planned["excluded"]
        return record
    case = work / example["name"]
    shutil.copytree(
        fixtures / example["name"],
        case,
        symlinks=True,
        ignore=shutil.ignore_patterns("expected", "README.md", "benchmark.yaml"),
    )
    for call in planned["calls"]:
        if call["arguments"] is None:
            raise ValueError(
                f"the plan gives {call['specification']} no command line: "
                "its specification names no domain for --spec"
            )
        ran = invoke(binary, ["--format", "json", *call["arguments"]], case)
        stdout = ran.pop("stdout")
        ran["document"] = document(ran, stdout, case)
        record["calls"].append({**call, **ran})
    return record


def document(ran, stdout, case):
    if ran["exit_status"] not in (0, 1):
        raise ValueError(
            f"yamaa exited with status {ran['exit_status']}: {ran['stderr']}"
        )
    if not stdout.endswith("\n") or "\n" in stdout[:-1]:
        raise ValueError("yamaa printed no single JSON line")
    printed = json.loads(stdout)
    if not (
        isinstance(printed, dict)
        and isinstance(printed.get("status"), str)
        and isinstance(printed.get("issues"), list)
        and isinstance(printed.get("paths"), list)
    ):
        raise ValueError("yamaa printed no result with a status, issues and paths")
    printed["paths"] = relative(printed["paths"], case)
    return printed


def relative(paths, case):
    """The paths a save wrote, relative to the case's root.

    The binary prints absolute paths with forward slashes (D38). A path that
    has a backslash or a `..` part, or that is not below the case, stays as
    printed, for the comparator to refuse. The comparison is of spellings
    alone, so `..` would otherwise climb out of the case unnoticed.
    """

    def one(path):
        if not isinstance(path, str) or "\\" in path or ".." in Path(path).parts:
            return path
        try:
            return Path(path).relative_to(case).as_posix()
        except ValueError:
            return path

    return [one(path) for path in paths]


def state(record):
    if record["error"]:
        return "error"
    if record["excluded"]:
        return "excluded"
    return "observed"


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--plan", type=Path, required=True)
    parser.add_argument("--fixtures", type=Path, required=True)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--source-revision", required=True)
    parser.add_argument("--evidence")
    args = parser.parse_args(argv)
    fixtures, output = args.fixtures.resolve(), args.output.resolve()
    binary = args.binary.resolve()
    if output.exists() or output.is_relative_to(fixtures):
        parser.error("output must be a fresh directory outside the fixture tree")
    if not binary.is_file():
        parser.error(f"no yamaa binary at {binary}")
    plan = json.loads((args.plan / "plan.json").read_text(encoding="utf-8"))
    if plan["protocol"] != PROTOCOL:
        parser.error("unknown plan protocol")
    version = invoke(str(binary), ["--version"], None)
    if version["exit_status"] != 0:
        parser.error(f"yamaa --version failed: {version['stderr']}")
    write_json(
        output / "run.json",
        {
            "protocol": PROTOCOL,
            "runtime": "cli",
            "version": version["stdout"],
            "source_revision": args.source_revision,
            "evidence": args.evidence,
        },
    )
    counts = dict.fromkeys(("excluded", "observed", "error"), 0)
    for example in plan["examples"]:
        try:
            record = observe(example, fixtures, output / "work", str(binary))
        except Exception as error:  # noqa: BLE001 -- retain one record for every benchmark
            record = {
                "example": example["name"],
                "excluded": None,
                "calls": [],
                "error": f"{type(error).__name__}: {error}",
            }
        write_json(output / "records" / (example["name"] + ".json"), record)
        counts[state(record)] += 1
        print(example["name"], state(record), flush=True)
    print(json.dumps({"runtime": "cli", **counts}, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

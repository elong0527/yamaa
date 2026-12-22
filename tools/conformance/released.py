"""Run the newest release's benchmarks on the current engine (#3030 D20).

From 1.0.0, every 1.x release keeps the results of the releases before it. The
benchmarks at the newest yamaa-v<M>.<m>.<p> tag of the release's own major say
what those results are, so this gate runs that corpus, its expected files
included, on the freshly installed package. The benchmarks on main are the
current truth and stay free to change; nothing here reads them.

Two things of the released corpus are not its results. Each `r/renv.lock` pins
the yamaa version the corpus was released with, so the staged copy pins the
one that runs. A benchmark that a reviewed defect fix changes is listed in
tools/validation/interface_exceptions.yaml under the manifest `benchmarks`,
as `benchmarks/<name>`: its result is reported and refuses nothing.

A benchmark that declares a `define` call also released a define.xml and
transport files, or the refusal of its composition. The domain runner leaves
those out, so the gate composes them from the released expected datasets with
the installed command line. The Python lane does this for both hosts: one
engine composes the submission of either.

At major 0, and at M.0.0 before its tag exists, no release has frozen a
result, so there is no corpus to run.
"""

import io
import json
import shutil
import subprocess
import tarfile

from tools.conformance import public_conformance
from tools.git import git, revision
from tools.packaging import release_identity
from tools.paths import ROOT
from tools.staging.stage_define_inputs import stage_benchmarks
from tools.validation.check_interface_stability import (
    BENCHMARKS,
    EXCEPTIONS,
    load_exceptions,
    own_release,
)


def stage(root, tag, directory, version):
    """Write the benchmarks at `tag` below `directory`, their R locks pinning
    the yamaa `version` that runs them, and return their directory."""
    archive = git(root, "archive", "--format=tar", tag, "--", BENCHMARKS)
    with tarfile.open(fileobj=io.BytesIO(archive)) as files:
        files.extractall(directory, filter="data")
    fixtures = directory / BENCHMARKS
    for lock in sorted(fixtures.glob("*/r/renv.lock")):
        document = json.loads(lock.read_text(encoding="utf-8"))
        document["Packages"]["yamaa"]["Version"] = version
        lock.write_text(json.dumps(document, indent=2) + "\n", encoding="utf-8")
    return fixtures


def composed(case, source, directory, command):
    """How the submission of `case`, staged at `source`, differs from what its
    benchmark released, or None. `command` starts the yamaa command line."""
    shutil.copytree(source, directory, ignore=shutil.ignore_patterns("expected"))
    for name in case["published"]:
        shutil.copy2(source / "expected" / name, directory / name)
    before = {path.name for path in directory.iterdir()}
    arguments = [case["project"], "--section", case["standard"]]
    arguments += ["--created", case["created"]]
    completed = subprocess.run(
        [*command, "--format", "json", "submission", *arguments],
        cwd=directory,
        capture_output=True,
        text=True,
        encoding="utf-8",
    )
    if completed.returncode not in (0, 1):
        return f"the command line exits {completed.returncode}: {completed.stderr}"
    issues = json.loads(completed.stdout)["issues"]
    written = {path.name for path in directory.iterdir()} - before
    if want := case["error"]:
        # error.yaml states a first issue, and only the context it compares.
        first = issues[0] if issues else {}
        found = {key: first.get(key) for key in want}
        if "context" in want:
            context = first.get("context") or {}
            found["context"] = {key: context.get(key) for key in want["context"]}
        if found != want:
            return f"its first issue is {json.dumps(found)}"
    elif issues:
        return f"its composition fails: {json.dumps(issues[0])}"
    if written != set(case["expected"]):
        return f"it writes {', '.join(sorted(written)) or 'nothing'}"
    for name in case["expected"]:
        if (directory / name).read_bytes() != (source / "expected" / name).read_bytes():
            return f"its {name} differs"
    return None


def submissions(fixtures, work, command):
    """The benchmarks of `fixtures` whose submission is not the released one."""
    staged = work / "submissions"
    stage_benchmarks(staged, fixtures)
    manifest = json.loads((staged / "manifest.json").read_text(encoding="utf-8"))
    failing = []
    for case in manifest["cases"]:
        name = case["name"]
        if difference := composed(
            case, staged / name, work / "composed" / name, command
        ):
            print(f"{BENCHMARKS}/{name}: {difference}", flush=True)
            failing.append(name)
    return failing


def judge(failing, exceptions, tag):
    """The lines to print about the benchmarks of `tag` that failed, and
    whether one that no exception names did."""
    refused = [name for name in failing if name not in exceptions]
    lines = [
        f"{name} no longer gives its {tag} result, as {EXCEPTIONS} excepts "
        f"({exceptions[name]['rule']}, #{exceptions[name]['issue']})"
        for name in failing
        if name in exceptions
    ]
    lines += [
        f"NOTE: {EXCEPTIONS}: {name} gives its {tag} result here; remove the entry "
        "once no host's lane reports a difference"
        for name in exceptions
        if name not in failing
    ]
    if refused:
        lines.append(
            f"ERROR: {', '.join(refused)}: the result differs from {tag}'s. A 1.x "
            "release keeps every result; a reviewed defect fix lists the benchmark "
            f"it changes in {EXCEPTIONS}"
        )
    else:
        lines.append(f"PASS: the benchmarks of {tag} give the results it released")
    return lines, bool(refused)


def run(work, conformance, root=ROOT, *, command=()):
    """Judge the newest release's benchmarks: 0 when they keep their results.

    `conformance(work, plan, revision, fixtures)` runs one host's installed
    package on the planned benchmarks and writes `work / "inventory.json"`.
    `command` starts the installed command line that composes their
    submissions; a host without one leaves them to the host that has it.
    """
    identity = release_identity.read(root)
    tag = own_release(root, identity)
    if tag is None:
        print(f"PASS: {identity} follows no release whose results are frozen")
        return 0
    exceptions = {
        element: entry
        for (manifest, element), entry in load_exceptions(root).items()
        if manifest == BENCHMARKS
    }
    work.mkdir(parents=True)
    fixtures = stage(root, tag, work / "corpus", identity.r)
    plan = work / "plan"
    if status := public_conformance.main(
        ["plan", "--fixtures", str(fixtures), "--output", str(plan)]
    ):
        return status
    conformance(work / "run", plan, revision(root), fixtures)
    inventory = public_conformance.read_json(work / "run" / "inventory.json")
    failing = set(inventory["gate"]["failing"])
    if command:
        failing |= set(submissions(fixtures, work, command))
    failing = [f"{BENCHMARKS}/{name}" for name in sorted(failing)]
    lines, refused = judge(failing, exceptions, tag)
    for line in lines:
        print(line, flush=True)
    return int(refused)

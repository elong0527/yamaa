from __future__ import annotations

import csv
import importlib
import json
import shutil
import subprocess
from pathlib import Path

import pytest

from evaluations.harbor.tests.test_harbor_evaluation import _exclude_from_opensas

ROOT = Path(__file__).parents[3]
HARBOR = ROOT / "evaluations" / "harbor"


def _load(name):
    return importlib.import_module(f"evaluations.harbor.{name}")


build, grade = _load("build"), _load("grade")
PROMPTED = sorted(p.parent.name for p in build.PROMPTS.glob("*/full.md"))
CONFIDENT = sorted(set(PROMPTED) - set(build.opensas_exclusions()))


def test_opensas_selection_builds_all_supported_native_input_cases(tmp_path):
    tasks, skipped = build.build_selection(
        PROMPTED,
        languages=["opensas"],
        tasks_dir=tmp_path,
        image=None,
        commit="test",
        strict=False,
    )
    assert len(tasks) == len(CONFIDENT)
    assert sorted(t.name for t in tasks) == sorted(
        f"{name}-opensas" for name in CONFIDENT
    )
    assert len(skipped) == len(build.opensas_exclusions())
    for name, reason in build.opensas_exclusions().items():
        assert any(name in note and reason in note for note in skipped)
    for task in tasks:
        contract = json.loads((task / "tests/contract.json").read_text())
        assert contract["script"] == "result.sas"
        assert (
            "opensas /app/output/result.sas" in (task / "solution/solve.sh").read_text()
        )
        reference = build.SOLUTIONS / contract["benchmark"] / "result.sas"
        assert (
            task / "tests/reference/result.sas"
        ).read_bytes() == reference.read_bytes()
        assert all(p.suffix == ".csv" for p in (task / "environment/input").iterdir())


def test_explicit_unsupported_opensas_case_fails_instead_of_silently_staging(
    tmp_path, monkeypatch
):
    # Seam: no committed case declares an exclusion, so the metadata does here.
    name, reason = "adam-adsl-age-group", "opensas cannot run this case"
    _exclude_from_opensas(monkeypatch, name, reason)
    assert build.opensas_exclusions() == {name: reason}
    with pytest.raises(build.BuildError, match=f"{name}: {reason}"):
        build.build_task(build.BENCHMARKS / name, tmp_path, None, "test", "opensas")


def test_every_opensas_board_ranks_the_same_confident_set():
    populations = json.loads(
        (HARBOR / "leaderboards/task-populations.json").read_text()
    )
    from evaluations.harbor import leaderboard

    for board in leaderboard.load_leaderboards():
        if not board["harbor"]["name"].endswith("-opensas"):
            continue
        parts = board["harbor"]["name"].split("-")
        version, tier = parts[2], parts[3] if len(parts) == 5 else "full"
        population = set(populations[version])
        confident = population - set(build.opensas_exclusions())
        assert confident <= set(CONFIDENT)
        assert sorted(board["tasks"]) == sorted(
            build.task_name(n, "opensas", tier) for n in confident
        )
        assert board["image_reference"] == build.AGENT_IMAGES["opensas"]
        assert board["package"] == build.dataset_name(
            build.DATASET_PREFIX, "opensas", tier
        )


@pytest.mark.parametrize(
    "text",
    [
        "proc python; submit; endsubmit; run;",
        "PROC LUA; run;",
        "data x; call system('python3 x.py'); run;",
        "%sysexec Rscript x.R;",
        "filename x pipe 'python3 x.py';",
        "x 'Rscript x.R';",
        "data y; run; x python3 x.py;",
        "x (python3 x.py);",
        "systask command 'python3 x.py';",
    ],
)
def test_opensas_language_bridges_fail(tmp_path, text):
    (tmp_path / "result.sas").write_text(text)
    assert not grade.grade_script(
        {"script": "result.sas", "language": "opensas"}, tmp_path
    )["passed"]


@pytest.mark.parametrize(
    "text",
    [
        '/* proc python; */ data x; message="proc lua;"; run;',
        "* call system('python3 x.py'); data x; label='x'; run;",
        "%* proc lua; data x; label='proc python'; run;",
        "data record; x=1; x+1; run;",
        # From a real answer: an array named x, filled one element at a time.
        "data y; array x(200); n = n + 1; x(n) = aval; x(dim(x)) + 1; run;",
    ],
)
def test_opensas_mentions_are_not_language_calls(tmp_path, text):
    (tmp_path / "result.sas").write_text(text)
    assert grade.grade_script(
        {"script": "result.sas", "language": "opensas"}, tmp_path
    )["passed"]


@pytest.mark.parametrize(
    "command",
    [
        "python3 x.py",
        "env Rscript x.R",
        "uv run x.py",
        "lua x.lua",
        "node x.js",
        "gcc x.c",
    ],
)
def test_opensas_trajectory_rejects_other_language_commands(command):
    assert grade.other_language_calls(command, "opensas")


def test_opensas_trajectory_allows_its_interpreter_and_text_mentions():
    assert grade.other_language_calls("opensas /app/output/result.sas", "opensas") == []
    assert (
        grade.other_language_calls("grep 'python3' /app/output/result.sas", "opensas")
        == []
    )


@pytest.mark.parametrize("name", CONFIDENT)
def test_confident_opensas_reference_matches_original_golden(tmp_path, name):
    if not shutil.which("opensas"):
        pytest.skip("opensas is not installed; Harbor Oracle runs every case in Docker")
    benchmark = build.BENCHMARKS / name
    shutil.copytree(
        benchmark / "input",
        tmp_path / "input",
        ignore=shutil.ignore_patterns("*.yaml", "*.yml"),
    )
    output = tmp_path / "output"
    output.mkdir()
    script = output / "result.sas"
    script.write_text(
        (build.SOLUTIONS / name / script.name)
        .read_text()
        .replace("/app/", f"{tmp_path.as_posix()}/")
    )
    subprocess.run(
        ["opensas", str(script)], cwd=tmp_path, check=True, capture_output=True
    )
    result = grade.grade(
        build.contract_for(benchmark, "opensas"),
        benchmark / "expected",
        output,
        tmp_path / "none.json",
    )
    assert result["passed"], result
    # Changed-input reference outputs become goldens. They need canonical
    # headers even though an agent's column order is not itself graded.
    for spec in build.contract_for(benchmark, "opensas")["outputs"]:
        header, _ = grade.read_rows(output / spec["file"])
        assert header == spec["columns"], (name, spec["file"], header)


@pytest.mark.parametrize(
    "subject,field,number",
    [
        ("CATH-UCSD-0001", "CMAENO1", "999"),
        ("CATH-UCSD-0001", "CMAENO2", "999"),
        ("CATH-UCSD-0002", "CMAENO1", "3"),
    ],
    ids=["first-reference", "second-reference", "other-subject-only"],
)
def test_relrec_opensas_refuses_unmatched_event_references(
    tmp_path, subject, field, number
):
    # Benchmark/host readers run yamaa; Harbor's golden reader expects a CSV.
    # This seam observes an independent opensas process's refusal exit and
    # absence of a published CSV, which those fixture readers cannot express.
    if not shutil.which("opensas"):
        pytest.skip("opensas is not installed; Harbor Oracle runs every case in Docker")
    name = "sdtm-relrec-links"
    shutil.copytree(build.BENCHMARKS / name / "input", tmp_path / "input")
    cm = tmp_path / "input/cm.csv"
    header, rows = grade.read_rows(cm)
    row = next(r for r in rows if r["USUBJID"] == subject and r["CMSEQ"] == "1")
    row[field] = number
    with cm.open("w", newline="", encoding="utf-8") as stream:
        writer = csv.DictWriter(stream, fieldnames=header)
        writer.writeheader()
        writer.writerows(rows)
    output = tmp_path / "output"
    output.mkdir()
    script = output / "result.sas"
    script.write_text(
        (build.SOLUTIONS / name / script.name)
        .read_text()
        .replace("/app/", f"{tmp_path.as_posix()}/")
    )
    result = subprocess.run(
        ["opensas", str(script)], cwd=tmp_path, capture_output=True, text=True
    )
    observed = {
        "returncode": result.returncode,
        "csv_published": (output / "relrec.csv").exists(),
    }
    assert observed == {"returncode": 1, "csv_published": False}, (
        subject,
        field,
        number,
        result.stdout,
        result.stderr,
    )


def _edge_case(tmp_path, name, inputs, output_name, *, rejects=False):
    if not shutil.which("opensas"):
        pytest.skip("opensas is not installed")
    source = tmp_path / "input"
    source.mkdir()
    for file, rows in inputs.items():
        with (source / file).open("w", newline="") as handle:
            csv.writer(handle).writerows(rows)
    output = tmp_path / "output"
    output.mkdir()
    script = output / "result.sas"
    script.write_text(
        (build.SOLUTIONS / name / script.name)
        .read_text()
        .replace("/app/", f"{tmp_path.as_posix()}/")
    )
    completed = subprocess.run(
        ["opensas", str(script)],
        cwd=tmp_path,
        check=not rejects,
        capture_output=True,
    )
    if rejects:
        assert {
            "returncode": completed.returncode,
            "csv_published": (output / output_name).exists(),
        } == {"returncode": 1, "csv_published": False}, (
            completed.stdout,
            completed.stderr,
        )
        return []
    with (output / output_name).open(newline="") as handle:
        return list(csv.DictReader(handle))


@pytest.mark.parametrize("result", ["0.9", ""])
def test_opensas_lab_unit_mismatch_refuses_publication(tmp_path, result):
    # Observe the independent process's refusal and absence of a CSV; the
    # benchmark's host readers cannot exercise opensas process termination.
    _edge_case(
        tmp_path,
        "sdtm-lb-ranges",
        {
            "dm.csv": [["STUDYID", "USUBJID", "SEX"], ["S", "S-1", "M"]],
            "lb_raw.csv": [
                [
                    "STUDYID",
                    "USUBJID",
                    "LBSEQ",
                    "LBTESTCD",
                    "LBTEST",
                    "LBSTRESN",
                    "LBSTRESU",
                ],
                ["S", "S-1", "1", "CREAT", "Creatinine", result, "umol/L"],
            ],
            "lbrange.csv": [
                ["LBTESTCD", "SEX", "UNIT", "NRLO", "NRHI"],
                ["CREAT", "M", "mg/dL", "0.7", "1.3"],
            ],
        },
        "lb.csv",
        rejects=True,
    )


def test_opensas_repeated_exposures_keep_one_subject_and_first_nonmissing_treatment(
    tmp_path,
):
    rows = _edge_case(
        tmp_path,
        "sdtm-dm-arms",
        {
            "rand.csv": [
                ["STUDYID", "USUBJID", "RANDCD", "RAND", "SCRNFL"],
                ["S", "S-1", "PBO", "Placebo", ""],
            ],
            "ex.csv": [
                ["STUDYID", "USUBJID", "EXTRT"],
                ["S", "S-1", ""],
                ["S", "S-1", "PLACEBO"],
                ["S", "S-1", "VITAMIN D3"],
            ],
        },
        "dm.csv",
    )
    assert len(rows) == 1
    assert rows[0]["ACTARMCD"] == "PBO"


def test_opensas_missing_lab_results_have_no_toxicity_grade(tmp_path):
    rows = _edge_case(
        tmp_path,
        "sdtm-lb-grading",
        {
            "lb_raw.csv": [
                [
                    "STUDYID",
                    "USUBJID",
                    "LBSEQ",
                    "LBTESTCD",
                    "LBSTRESN",
                    "LBSTNRLO",
                    "REPROGRADE",
                ],
                ["S", "S-1", 1, "ANC", "", "1.8", ""],
                ["S", "S-1", 2, "HGB", "", "12.0", ""],
            ],
        },
        "lb.csv",
    )
    assert len(rows) == 2
    assert all(row["LBTOXGR"] == "" for row in rows)


def test_opensas_censors_at_last_assessment_without_a_disposition_reason(tmp_path):
    rows = _edge_case(
        tmp_path,
        "adam-adtte-pro-deterioration",
        {
            "adsl.csv": [
                ["STUDYID", "USUBJID", "RANDDT", "DTHDT"],
                ["S", "S-1", "2026-01-15", ""],
            ],
            "qs.csv": [
                ["STUDYID", "USUBJID", "QSSEQ", "AVISIT", "ADT", "AVAL"],
                ["S", "S-1", 1, "BASELINE", "2026-01-15", 80],
                ["S", "S-1", 2, "WEEK 8", "2026-03-12", 75],
            ],
            "ds.csv": [["STUDYID", "USUBJID", "DSDECOD", "DSDTC", "DSSEQ"]],
        },
        "adtte.csv",
    )
    assert len(rows) == 1
    assert rows[0]["ADT"] == "2026-03-12"
    assert rows[0]["CNSR"] == "1"
    assert rows[0]["CNSDTDSC"] == "STUDY COMPLETION"
    assert rows[0]["SRCSEQ"] == "2"

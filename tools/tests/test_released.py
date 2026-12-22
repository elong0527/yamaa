"""The gate on the newest release's benchmarks (#3030 D20): which corpus it
stages, and how it judges the results, in temporary repositories. Each run of
an installed host is replaced; CI's host lanes run the real one."""

import contextlib
import io
import json
import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

import yaml
from tools.conformance import released
from tools.tests import support
from tools.validation import check_interface_stability as STABILITY
from tools.validation.interface_manifests import ManifestError

LOCK = {
    "R": {"Version": "4.6.1"},
    "Packages": {
        "yamaa": {"Package": "yamaa", "Version": "1.1.0"},
        "yamaabenchmarks": {"Package": "yamaabenchmarks", "Version": "1.0.0"},
    },
}
BASIC, BMI = "benchmarks/sdtm-dm-basic", "benchmarks/adam-adsl-bmi"


class Released(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.directory = Path(directory.name)
        self.repo = support.Repository(self.directory / "repo")
        self.repo.write(STABILITY.EXCEPTIONS, "exceptions: []\n")
        for name in (BASIC, BMI):
            self.repo.write(f"{name}/expected/dm.csv", "AGE\n30\n")
        self.repo.write(f"{BMI}/r/renv.lock", json.dumps(LOCK))
        self.repo.release("1.0.0")
        self.repo.commit()

    def run_gate(self, failing=()):
        """The gate's status, output and the corpus the host was given."""
        given = {}

        def conformance(work, plan, revision, fixtures):
            given.update(
                (path.relative_to(fixtures.parent).as_posix(), path.read_bytes())
                for path in sorted(fixtures.rglob("*"))
                if path.is_file()
            )
            support.write(
                work,
                "inventory.json",
                json.dumps({"gate": {"failing": list(failing)}}),
            )

        work = Path(tempfile.mkdtemp(dir=self.directory)) / "released"
        output = io.StringIO()
        with (
            mock.patch.object(released.public_conformance, "main", return_value=0),
            contextlib.redirect_stdout(output),
        ):
            status = released.run(work, conformance, self.repo.root)
        return status, output.getvalue().splitlines(), given

    def test_the_newest_release_of_the_major_gives_the_corpus(self):
        self.repo.tag("yamaa-v1.0.0")
        self.repo.edit(f"{BASIC}/expected/dm.csv", "30", "31")
        self.repo.tag("yamaa-v1.1.0")
        self.repo.edit(f"{BASIC}/expected/dm.csv", "31", "32")
        self.repo.tag("yamaa-v1.2.0-rc.1")
        self.repo.write("benchmarks/sdtm-dm-new/expected/dm.csv", "AGE\n1\n")
        self.repo.release("1.2.0", candidate=2)
        status, lines, given = self.run_gate()
        self.assertEqual(
            (status, lines),
            (0, ["PASS: the benchmarks of yamaa-v1.1.0 give the results it released"]),
        )
        # The R lock names the package that runs, and nothing else changes.
        lock = json.loads(given.pop(f"{BMI}/r/renv.lock"))
        running = json.loads(json.dumps(LOCK))
        running["Packages"]["yamaa"]["Version"] = "1.2.0"
        self.assertEqual(lock, running)
        self.assertEqual(
            given,
            {f"{BASIC}/expected/dm.csv": b"AGE\n31\n"}
            | {f"{BMI}/expected/dm.csv": b"AGE\n30\n"},
        )

    @unittest.skipUnless(hasattr(os, "symlink"), "needs symbolic links")
    def test_a_symbolic_link_of_the_corpus_stays_a_link(self):
        self.repo.write(f"{BASIC}/input/reference/lbref.csv", "LBTESTCD\n")
        (self.repo.root / BASIC / "input/lbref.csv").symlink_to("reference/lbref.csv")
        self.repo.tag("yamaa-v1.0.0")
        fixtures = released.stage(
            self.repo.root, "yamaa-v1.0.0", self.directory / "corpus", "1.0.1"
        )
        self.assertEqual(
            os.readlink(fixtures.parent / BASIC / "input/lbref.csv"),
            "reference/lbref.csv",
        )

    def test_a_changed_result_fails_unless_a_defect_fix_lists_its_benchmark(self):
        self.repo.tag("yamaa-v1.0.0")
        self.repo.release("1.0.1")
        failing = ["adam-adsl-bmi", "sdtm-dm-basic"]
        status, lines, _ = self.run_gate(failing)
        self.assertEqual(
            (status, lines),
            (
                1,
                [
                    f"ERROR: {BMI}, {BASIC}: the result differs from yamaa-v1.0.0's. "
                    "A 1.x release keeps every result; a reviewed defect fix lists "
                    "the benchmark it changes in "
                    "tools/validation/interface_exceptions.yaml"
                ],
            ),
        )
        entries = [
            {"manifest": "benchmarks", "element": BASIC, "rule": "CT-1", "issue": 7},
            {"manifest": "benchmarks", "element": BMI, "rule": "CT-2", "issue": 8},
            {"manifest": "rules", "element": "CT-2", "rule": "CT-2", "issue": 9},
        ]
        self.repo.write(STABILITY.EXCEPTIONS, yaml.safe_dump({"exceptions": entries}))
        status, lines, _ = self.run_gate(["sdtm-dm-basic"])
        self.assertEqual(
            (status, lines),
            (
                0,
                [
                    f"{BASIC} no longer gives its yamaa-v1.0.0 result, as "
                    "tools/validation/interface_exceptions.yaml excepts (CT-1, #7)",
                    "NOTE: tools/validation/interface_exceptions.yaml: "
                    f"{BMI} gives its yamaa-v1.0.0 result here; remove the entry "
                    "once no host's lane reports a difference",
                    "PASS: the benchmarks of yamaa-v1.0.0 give the results it released",
                ],
            ),
        )

    def test_a_submission_is_compared_with_the_released_one(self):
        # Stands for the installed command line: writes the files and prints
        # the issues that `answer.json` beside it names.
        program = self.directory / "yamaa.py"
        program.write_text(
            "import json, pathlib, sys\n"
            "answer = json.loads("
            "pathlib.Path(__file__).with_name('answer.json').read_text())\n"
            "assert sys.argv[1:] == answer['arguments'], sys.argv\n"
            "assert pathlib.Path('dm.csv').read_text() == 'AGE\\n30\\n'\n"
            "for name, text in answer['files'].items():\n"
            "    pathlib.Path(name).write_text(text)\n"
            "print(json.dumps({'issues': answer['issues']}))\n"
            "sys.exit(answer.get('status', int(bool(answer['issues']))))\n"
        )
        source = self.directory / "staged"
        support.write(source, "expected/dm.csv", "AGE\n30\n")
        support.write(source, "expected/define.xml", "<ODM/>")
        arguments = (
            "--format json submission project.yaml --section sdtm --created 2026"
        )
        issue = {
            "phase": "output",
            "condition": "transport_text_invalid",
            "spec_paths": ["datasets.DM.columns.AGE"],
            "context": {"dataset": "DM", "detail": "not compared"},
        }
        refusal = issue | {"context": {"dataset": "DM"}}
        moved = refusal | {"phase": "validation"}
        define = {"define.xml": "<ODM/>"}
        for index, (files, issues, error, difference) in enumerate(
            (
                (define, [], None, None),
                ({"define.xml": "<odm/>"}, [], None, "its define.xml differs"),
                ({}, [], None, "it writes nothing"),
                (
                    define | {"dm.xpt": ""},
                    [],
                    None,
                    "it writes define.xml, dm.xpt",
                ),
                ({}, [issue], None, f"its composition fails: {json.dumps(issue)}"),
                ({}, [issue, moved], refusal, None),
                ({}, [issue], moved, f"its first issue is {json.dumps(refusal)}"),
                (define, [issue], refusal, "it writes define.xml"),
            )
        ):
            with self.subTest(difference=difference, error=error):
                answer = {"arguments": arguments.split(), "files": files}
                program.with_name("answer.json").write_text(
                    json.dumps(answer | {"issues": issues})
                )
                case = {
                    "project": "project.yaml",
                    "standard": "sdtm",
                    "created": "2026",
                    "published": ["dm.csv"],
                    "expected": [] if error else ["define.xml"],
                    "error": error,
                }
                self.assertEqual(
                    released.composed(
                        case,
                        source,
                        self.directory / f"composed-{index}",
                        [sys.executable, str(program)],
                    ),
                    difference,
                )

    def test_no_corpus_runs_before_a_release_freezes_results(self):
        self.repo.tag("yamaa-v0.9.0")
        for version, candidate, identity in (
            ("0.9.1", None, "0.9.1"),
            ("1.0.0", 1, "1.0.0 release candidate 1"),
            ("1.0.0", None, "1.0.0"),
        ):
            with self.subTest(version=version, candidate=candidate):
                self.repo.release(version, candidate)
                self.assertEqual(
                    self.run_gate(["sdtm-dm-basic"]),
                    (
                        0,
                        [
                            f"PASS: {identity} follows no release whose results "
                            "are frozen"
                        ],
                        {},
                    ),
                )

    def test_a_clone_without_the_release_tags_fails(self):
        self.repo.release("1.0.1")
        with self.assertRaisesRegex(ManifestError, "none is present: fetch"):
            self.run_gate()


if __name__ == "__main__":
    unittest.main()

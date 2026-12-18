"""Project-run and project-function issue parity through the installed API.

Each case of the shared `project-parity` truth compares every issue row its
calls return with the authored rows, all twelve columns of D28 (#3030).
"""

from __future__ import annotations

import json
import tempfile
import unittest
from pathlib import Path

from host_fixtures import load as load_truth

import yamaa

TRUTH = load_truth(__file__, "project-parity")
HOST = "python"


def issues(call, root):
    path = root / call["path"]
    operation = call["operation"]
    if operation == "project_check":
        return yamaa.project(path).check().issues
    if operation == "project_run":
        return yamaa.project(path).run(call.get("section"))[call["member"]].issues
    if operation == "spec_run":
        return yamaa.project(path).spec(call["name"]).run().issues
    if operation == "submission":
        return (
            yamaa.project(path)
            .submission(call["section"], created=call["created"])
            .issues
        )
    raise ValueError(f"unknown operation: {operation}")


def calls(case):
    return case.get("calls") or [{"call": case["call"], "issues": case["issues"]}]


def expected(rows, root):
    """A call's rows for this host, with each stand-in filled and each
    `file`, written relative to the case's directory, as a location names
    it: the absolute path, resolved, with forward slashes (P-ISSUE-1)."""
    if isinstance(rows, dict):
        rows = rows[HOST]
    values = {"{root}": root.as_posix(), "{version}": yamaa.__version__}

    def filled(text, encode):
        for stand_in, value in values.items():
            text = text.replace(stand_in, encode(value))
        return text

    def as_json(value):
        return json.dumps(value, ensure_ascii=False)[1:-1]

    return [
        {
            **row,
            "file": None if row["file"] is None else (root / row["file"]).as_posix(),
            "message": filled(row["message"], str),
            "context": filled(row["context"], as_json),
        }
        for row in rows
    ]


class ProjectParity(unittest.TestCase):
    def test_issue_rows_equal_the_shared_project_truth(self):
        for case in TRUTH["cases"]:
            with (
                self.subTest(case=case["name"]),
                tempfile.TemporaryDirectory(
                    prefix="yamaa-project-parity-"
                ) as temporary,
            ):
                root = Path(temporary).resolve()
                files = {**case["files"], **case.get("host_files", {}).get(HOST, {})}
                for name, text in files.items():
                    target = root / name
                    target.parent.mkdir(parents=True, exist_ok=True)
                    target.write_bytes(text.encode("utf-8"))
                for entry in calls(case):
                    operation = entry["call"]["operation"]
                    with self.subTest(case=case["name"], call=operation):
                        self.assertEqual(
                            issues(entry["call"], root).to_pylist(),
                            expected(entry["issues"], root),
                            f"{case['name']}: {operation}",
                        )


if __name__ == "__main__":
    unittest.main()

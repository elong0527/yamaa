"""Grade one agent submission against a benchmark's golden datasets.

Runs in Harbor's separate verifier container as `/tests/grade.py` and also
standalone. CSV grading uses the Python standard library; parquet needs
pyarrow.

The reward is 1 only when all of these hold:

- every requested dataset matches its golden file: the same columns, keys,
  and cell values once each value is read as its column's type;
- with `--rerun` (the verifier), the script, run from a clean state by its
  language's interpreter, writes datasets that match the golden too;
- held out: rerun on the inputs without every third subject, the script
  writes the golden restricted to the subjects kept, so a script that
  writes its rows literally fails. The check applies when the task ships a
  reference solution and the reference itself writes exactly that
  restricted golden, which shows the derivation is per subject;
- required challenges: changed identifiers, supported measurements and dates
  must match answers independently computed by the reference;
- the trajectory and the script use no other language and no web tool.

Column order and row order are reported but not graded. A grader failure
raises instead of writing `reward.json`, so Harbor records a verifier error
rather than a score.
"""

from __future__ import annotations

import argparse
import csv
import json
import math
import os
import random
import re
import shlex
import shutil
import subprocess
import tempfile
from collections.abc import Callable
from datetime import date, datetime, time, timedelta
from decimal import (
    ROUND_CEILING,
    ROUND_FLOOR,
    ROUND_HALF_EVEN,
    Decimal,
    Inexact,
    InvalidOperation,
    Rounded,
    localcontext,
)
from itertools import cycle
from pathlib import Path

NULL_TOKENS = frozenset({"", "NA", "NaN", "nan", ".", "NULL", "None"})
WEB_TOOLS = frozenset({"webfetch", "websearch", "web_fetch", "web_search"})
RELATIVE_TOLERANCE = 1e-9
# Programs print different numbers of digits for one answer, so numbers this
# close are the same, whether a column holds them as numbers or as text.
NUMBER_TOLERANCE = 1e-5
DECIMAL_TEXT = re.compile(r"-?(?:0|[1-9][0-9]*)\.[0-9]+")
MAX_REPORTED = 200
RERUN_TIMEOUT_SEC = 300.0
# The held-out rerun drops every third subject from the inputs, by the first
# of these columns they carry: USUBJID, or the raw subject id an SDTM task
# builds USUBJID from (ODM SubjectKey, SUBJID, PATNUM, Subject). An output row
# belongs to a dropped subject when its USUBJID is that id or ends in "-<id>".
HOLDOUT_SUBJECT = "USUBJID"
HOLDOUT_INPUT_SUBJECTS = ("USUBJID", "SubjectKey", "SUBJID", "PATNUM", "Subject")
HOLDOUT_EVERY = 3
CHALLENGE_SEED = 20261001
# Collected date text that stops before a complete day.
PARTIAL_DATE = re.compile(r"\d{4}(?!-\d{2}-\d{2})")
_DECLARED_INPUT_CHANGES: (
    dict[str, tuple[frozenset[str], dict[str, dict[str, list[str]]]]] | None
) = None
# What counts as reaching for the other language: running one of its programs
# in a shell call, or a bridge in the script. Only a call counts: the program's
# name in a grep pattern, a quoted string, a comment, or a heredoc body is not one.
INTERPRETERS = {"r": "Rscript", "python": "python3", "opensas": "opensas"}
# Protocol 4 applies the same helper-runtime restriction to all tracks.
ADDITIONAL_RUNTIMES = (
    r"lua[\d.]*|node(?:js)?|npm|npx|deno|bunx?|perl|ruby|julia|php|java|javac"
    r"|gcc|g\+\+|clang(?:\+\+)?|cc|c\+\+|rustc|cargo|zig|go"
)
OTHER_LANGUAGE_PROGRAMS = {
    "r": re.compile(
        r"python[\d.]*|pip[\d.]*|ipython[\d.]*|jupyter|uvx?|sas|opensas|"
        + ADDITIONAL_RUNTIMES
    ),
    # `r` is littler, an optional R front end.
    "python": re.compile(r"R|Rscript|r|sas|opensas|" + ADDITIONAL_RUNTIMES),
    "opensas": re.compile(
        r"R|Rscript|r|python[\d.]*|pip[\d.]*|ipython[\d.]*|jupyter|uvx?|"
        + ADDITIONAL_RUNTIMES
    ),
}
OTHER_LANGUAGE_IN_SCRIPT = {
    "r": re.compile(
        r"\b(?:library|require|requireNamespace)\s*\(\s*['\"]?reticulate\b"
        r"|\breticulate::"
        r"|\bsystem2?\s*\(\s*['\"][^'\"]*\b(?:python[\d.]*|pip[\d.]*|sas|opensas|"
        + ADDITIONAL_RUNTIMES
        + r")\b"
    ),
    "python": re.compile(
        r"\b(?:import|from)\s+rpy2\b"
        r"|\b(?:subprocess\.\w+|os\.(?:system|popen|exec\w*|spawn\w*))\s*\("
        r"\s*\[?\s*['\"](?:[^'\"]*/)?(?:Rscript|R|r|sas|opensas|"
        + ADDITIONAL_RUNTIMES
        + r")\b"
    ),
    "opensas": re.compile(
        r"\bproc\s+(?:python|lua)\b|\b(?:call\s+)?system\s*\("
        r"|\b(?:systask\s+command|filename\s+\w+\s+pipe)\b"
        # A variable or an array may be named `x`: `x = 1`, `x + 1`, `x(n) = 1`.
        r"|(?:^|;)\s*x\b(?!\s*(?:\((?:[^();]|\([^();]*\))*\)\s*[=+]|=|\+|\[|\{))"
        r"|%sysexec\b",
        re.IGNORECASE,
    ),
}
SHELL_TOOLS = ("bash", "shell", "exec", "terminal", "command")
WRAPPERS = {"sudo", "env", "time", "exec", "nohup", "command", "nice", "timeout"}
WRAPPERS |= {"xargs", "stdbuf", "builtin"}
WRAPPER_VALUE_OPTIONS = {"-u", "-g", "-n", "-s", "-k", "-C", "-p"}
SHELLS = {"bash", "sh", "dash", "zsh"}
FIND_RUNS = {"-exec", "-execdir", "-ok", "-okdir"}
FUNCTION_PARENTHESES = re.compile(r"\([ \t]*\)")
# What joins a command to one that decides whether, or in which shell, it runs.
CONDITIONAL_SEPARATORS = {"&&", "||", "|", "|&"}
SUBSHELL_SEPARATORS = {"|", "|&", "&"}
COMPOUND_STARTS = {"if", "while", "until", "for", "select", "case"}
COMPOUND_ENDS = {"fi", "done", "esac"}
COMPOUND_PARTS = {"then", "do", "else", "elif", "!", "time"}
COMPOUND_PREFIXES = COMPOUND_PARTS | {"if", "while", "until"}
HEREDOC = re.compile(r"<<(-?)\s*(['\"]?)([\w.-]+)\2")


class SubmissionError(ValueError):
    """The submitted file cannot be read as a dataset."""


def normalize(value: str, kind: str) -> object:
    """A cell as a comparable value of its column type (`None` for no value).

    Text keeps surrounding blanks, so a value of spaces is not missing; a
    number or date cell that is only blanks is.
    """
    text = value.strip()
    if kind == "str":
        if value == "" or (text and text in NULL_TOKENS):
            return None
        return value
    if text in NULL_TOKENS:
        return None
    if kind == "int":
        try:
            number = Decimal(text)
        except InvalidOperation:
            return ("unparsed", text)
        if not number.is_finite() or number != number.to_integral_value():
            return ("unparsed", text)
        return int(number)
    if kind == "float":
        try:
            number = float(text)
        except ValueError:
            return ("unparsed", text)
        return number if math.isfinite(number) else ("unparsed", text)
    if kind == "date":
        try:
            parsed = datetime.fromisoformat(text.replace("Z", "+00:00"))
        except ValueError:
            return ("unparsed", text)
        if isinstance(parsed, datetime) and parsed.time() != datetime.min.time():
            return ("unparsed", text)
        return parsed.date() if isinstance(parsed, datetime) else parsed
    if kind == "datetime":
        try:
            return datetime.fromisoformat(text.replace("Z", "+00:00"))
        except ValueError:
            return ("unparsed", text)
    if kind == "time":
        try:
            return time.fromisoformat(text)
        except ValueError:
            return ("unparsed", text)
    return ("unparsed", text)


def same(expected: object, actual: object) -> bool:
    if isinstance(expected, float) and isinstance(actual, float):
        scale = max(abs(expected), abs(actual))
        return abs(expected - actual) <= max(
            NUMBER_TOLERANCE, RELATIVE_TOLERANCE * scale
        )
    if isinstance(expected, str) and isinstance(actual, str):
        return expected == actual or _same_decimal(expected, actual)
    return expected == actual


def _same_decimal(expected: str, actual: str) -> bool:
    """Whether two texts are decimals of one number, such as "5.10" and "5.1".

    A whole number in text may be a code, so it stays exact: "701" is not
    "701.0" and "007" is not "7".
    """
    if not all(DECIMAL_TEXT.fullmatch(text) for text in (expected, actual)):
        return False
    return abs(Decimal(expected) - Decimal(actual)) <= Decimal(str(NUMBER_TOLERANCE))


def read_rows(path: Path) -> tuple[list[str], list[dict[str, str]]]:
    try:
        with path.open(newline="", encoding="utf-8-sig") as handle:
            reader = csv.reader(handle)
            header = next(reader, None)
            if header is None:
                raise SubmissionError(f"{path.name} is empty")
            header = [name.strip() for name in header]
            rows = []
            for number, record in enumerate(reader, start=2):
                if not record:
                    continue
                if len(record) != len(header):
                    raise SubmissionError(
                        f"{path.name} line {number} has {len(record)} fields, "
                        f"header has {len(header)}"
                    )
                rows.append(dict(zip(header, record, strict=True)))
    except UnicodeDecodeError as exc:
        raise SubmissionError(f"{path.name} is not UTF-8: {exc}") from exc
    except csv.Error as exc:
        raise SubmissionError(f"{path.name} is not valid CSV: {exc}") from exc
    return header, rows


def index_rows(
    rows: list[dict[str, str]], keys: list[str], types: dict[str, str]
) -> tuple[dict[tuple, dict[str, str]], list[str]]:
    """Rows by normalized key, and problems with the keys themselves."""
    indexed: dict[tuple, dict[str, str]] = {}
    problems = []
    for row in rows:
        key = tuple(normalize(row[k], types[k]) for k in keys)
        if any(part is None for part in key):
            problems.append(f"row with a missing key value: {display(key)}")
        elif key in indexed:
            problems.append(f"duplicate key: {display(key)}")
        else:
            indexed[key] = row
    return indexed, problems


def display(value: object) -> str:
    if isinstance(value, tuple) and value[:1] == ("unparsed",):
        return str(value[1])
    if isinstance(value, tuple):
        return "|".join(display(part) for part in value)
    if value is None:
        return ""
    if isinstance(value, float) and value.is_integer():
        return str(int(value))
    if isinstance(value, (date, datetime, time)):
        return value.isoformat()
    return str(value)


def grade_output(spec: dict, expected_dir: Path, output_dir: Path) -> dict:
    name, keys, types = spec["file"], spec["keys"], spec["types"]
    columns = spec["columns"]
    result: dict = {"file": name, "passed": False, "problems": [], "diffs": []}
    golden_header, golden_rows = read_rows(expected_dir / name)
    if golden_header != columns:
        raise RuntimeError(f"golden {name} header differs from the contract")
    for row in golden_rows:
        for column in columns:
            parsed = normalize(row[column], types[column])
            if isinstance(parsed, tuple) and parsed[:1] == ("unparsed",):
                raise RuntimeError(
                    f"golden {name} has an invalid {types[column]} value in {column}: {row[column]!r}"
                )
    golden, golden_problems = index_rows(golden_rows, keys, types)
    if golden_problems:
        raise RuntimeError(f"golden {name}: {golden_problems[0]}")
    value_columns = [c for c in columns if c not in keys] or columns
    cells = len(golden) * len(value_columns)
    result.update(expected_rows=len(golden), expected_cells=cells)
    result.update(scored_rows=len(golden), scored_cells=cells)
    result["column_accuracy"] = dict.fromkeys(value_columns, 0.0)
    result.update(matched_rows=0, matched_cells=0)

    path = output_dir / name
    if path.is_symlink():
        result["problems"].append(f"{name} must not be a symlink")
        return result
    if not path.is_file():
        result["problems"].append(f"{name} was not written")
        return result
    try:
        header, rows = read_rows(path)
    except SubmissionError as exc:
        result["problems"].append(str(exc))
        return result

    missing = [c for c in columns if c not in header]
    extra = [c for c in header if c not in columns]
    duplicated = sorted({c for c in header if header.count(c) > 1})
    # Count extra records, including duplicate or missing keys, in partial
    # credit. A correct subset of an oversized output is not a perfect answer.
    excess_rows = max(0, len(rows) - len(golden))
    result["scored_rows"] += excess_rows
    result["scored_cells"] += excess_rows * len(value_columns) + len(extra) * len(rows)
    result["column_order_matches"] = header == columns
    if missing:
        result["problems"].append(f"missing columns: {', '.join(missing)}")
    if extra:
        result["problems"].append(f"unexpected columns: {', '.join(extra)}")
    if duplicated:
        result["problems"].append(f"repeated columns: {', '.join(duplicated)}")
    if any(k in missing for k in keys) or duplicated:
        return result

    actual, key_problems = index_rows(rows, keys, types)
    result["problems"].extend(key_problems[:MAX_REPORTED])
    absent = [k for k in golden if k not in actual]
    unexpected = [k for k in actual if k not in golden]
    if absent:
        result["problems"].append(
            f"{len(absent)} expected row(s) missing, first: {display(absent[0])}"
        )
    if unexpected:
        result["problems"].append(
            f"{len(unexpected)} unexpected row(s), first: {display(unexpected[0])}"
        )

    compared = [c for c in value_columns if c not in missing]
    column_matches = dict.fromkeys(value_columns, 0)
    matched_rows = matched_cells = 0
    for key, want in golden.items():
        got = actual.get(key)
        if got is None:
            continue
        row_ok = not missing and not extra and not key_problems
        for column in compared:
            expected = normalize(want[column], types[column])
            value = normalize(got[column], types[column])
            if same(expected, value):
                matched_cells += 1
                column_matches[column] += 1
                continue
            row_ok = False
            if len(result["diffs"]) < MAX_REPORTED:
                result["diffs"].append(
                    {
                        "key": display(key),
                        "column": column,
                        "expected": want[column],
                        "actual": got[column],
                    }
                )
        matched_rows += row_ok
    result.update(matched_rows=matched_rows, matched_cells=matched_cells)
    denominator = result["scored_rows"]
    result["column_accuracy"] = {
        column: count / denominator if denominator else float(column not in missing)
        for column, count in column_matches.items()
    }
    mismatched = cells - matched_cells
    if mismatched:
        result["problems"].append(f"{mismatched} cell(s) differ from the golden")
    result["passed"] = not result["problems"]
    return result


def _strings(value: object) -> list[str]:
    if isinstance(value, str):
        return [value]
    if isinstance(value, dict):
        return [s for v in value.values() for s in _strings(v)]
    if isinstance(value, list):
        return [s for v in value for s in _strings(v)]
    return []


def _matching(text: str, start: int, opening: str, closing: str) -> int:
    """The index just past the bracket that closes the one before `start`."""
    depth, i = 1, start
    while i < len(text) and depth:
        depth += {opening: 1, closing: -1}.get(text[i], 0)
        i += 1
    return i


def shell_commands(script: str, functions: set[str] | None = None) -> list[list[str]]:
    """The simple commands of a shell script, each as its words.

    Quotes keep their contents in one word, so a separator or a program name
    inside them is text. A comment and a heredoc body are not commands.
    `$(...)` and backticks are commands of their own, and so is the script a
    shell runs with `-c`. A function the script has defined by then is the
    script's own, so neither its definition nor a call by its bare name is a
    command; `command name` and `/usr/bin/name` still run the program. A
    subshell, a pipeline, a substitution or a function's body sees the
    functions around it and keeps its own, and a definition that a condition or
    a loop may skip does not count outside its own block.
    """
    functions = set() if functions is None else functions
    # The functions and conditions around each open `(` and `{`, and what is left
    # of the functions if it ran in a pipeline, or its whole list with `&`.
    outer: list[tuple[set[str], int, set[str], set[str]]] = []
    blocks: list[tuple[set[str], int, set[str], set[str]]] = []
    closed: set[str] | None = None
    before_list: set[str] = set(functions)
    before_definition: set[str] | None = None
    conditions = 0
    joined_by = ""
    commands: list[list[str]] = []
    nested: list[list[str]] = []
    words: list[str] = []
    word: list[str] = []
    in_word = False
    heredocs: list[tuple[bool, str]] = []
    quote = ""
    i = 0

    def end_word() -> None:
        nonlocal word, in_word
        if in_word:
            words.append("".join(word))
        word, in_word = [], False

    def define(name: str) -> None:
        nonlocal before_definition
        before_definition = set(functions)
        if not conditions and joined_by not in CONDITIONAL_SEPARATORS:
            functions.add(name)

    def open_block(around: list, own: bool) -> None:
        """Enter a `(` or `{`, with functions of its own in a subshell, in a
        function's body and in a block that may not run."""
        nonlocal functions, conditions, joined_by, before_definition, before_list
        before = set(functions) if before_definition is None else before_definition
        around.append((functions, conditions, before, before_list))
        may_not_run = conditions or joined_by in CONDITIONAL_SEPARATORS
        if own or may_not_run or before_definition is not None:
            functions, conditions = set(functions), 0
        joined_by, before_definition, before_list = "", None, set(functions)

    def open_blocks() -> None:
        """Take a `function name` and each opening `{` off the command."""
        nonlocal words, conditions
        while True:
            start = _compound_prefix(words)
            rest = words[start:]
            if rest[:1] != ["{"] and not (rest[:1] == ["function"] and rest[1:]):
                return
            conditions += len(COMPOUND_STARTS.intersection(words[:start]))
            if rest[0] == "function":
                define(rest[1])
                rest = rest[2:]
            else:
                open_block(blocks, own=False)
                rest = rest[1:]
            words = ["then", *rest] if start else rest

    def end_command(separator: str = "") -> None:
        nonlocal words, functions, conditions, closed
        nonlocal joined_by, before_definition, before_list
        end_word()
        open_blocks()
        command, words = words, []
        if command:
            before_definition = None
            if command[0] == "}" and blocks:
                functions, conditions, closed, before_list = blocks.pop()
            else:
                add_command(command, separator)
        if closed is not None and separator in SUBSHELL_SEPARATORS:
            functions.intersection_update(closed)
        if separator == "&":
            functions.intersection_update(before_list)
        if separator:
            closed = None
        if command or separator != "\n":
            joined_by = separator
            if separator in (";", "&", "\n") and not conditions:
                before_list = set(functions)

    def forget(names: set[str]) -> None:
        """Drop removed functions here and in the shell around each block."""
        for known in (functions, *(around[0] for around in blocks)):
            known.difference_update(names)

    def add_command(command: list[str], separator: str) -> None:
        nonlocal conditions
        keyword = next((word for word in command if word not in COMPOUND_PARTS), "")
        if keyword in COMPOUND_STARTS:
            conditions += 1
        elif keyword in COMPOUND_ENDS:
            conditions = max(0, conditions - 1)
        program, arguments = _program(command[_compound_prefix(command) :])
        if program == "unset" and "-v" not in arguments:
            forget(set(arguments))
        if command[0] in functions:
            return
        commands.append(command)
        if program == "eval":
            certain = (
                not conditions
                and joined_by not in CONDITIONAL_SEPARATORS
                and separator not in SUBSHELL_SEPARATORS
            )
            after = set(functions)
            evaluated = shell_commands(" ".join(arguments), after)
            forget(functions - after)
            if _compound_prefix(command) == 0:
                nested.extend(evaluated)
            if certain:
                functions.update(after)

    while i < len(script):
        char = script[i]
        if quote == "'":
            if char == "'":
                quote = ""
            else:
                word.append(char)
            i += 1
            continue
        if char == "\\" and i + 1 < len(script):
            if script[i + 1] != "\n":
                word.append(script[i + 1])
                in_word = True
            i += 2
            continue
        if script.startswith("$(", i) and not script.startswith("$((", i):
            end = _matching(script, i + 2, "(", ")")
            commands.extend(shell_commands(script[i + 2 : end - 1], set(functions)))
            in_word, i = True, end
            continue
        if char == "`":
            end = script.find("`", i + 1)
            end = len(script) if end < 0 else end
            commands.extend(shell_commands(script[i + 1 : end], set(functions)))
            in_word, i = True, end + 1
            continue
        if quote == '"':
            if char == '"':
                quote = ""
            else:
                word.append(char)
            i += 1
            continue
        if char in "'\"":
            quote, in_word = char, True
            i += 1
            continue
        if char == "#" and not in_word:
            newline = script.find("\n", i)
            i = len(script) if newline < 0 else newline
            continue
        heredoc = HEREDOC.match(script, i) if char == "<" else None
        if heredoc:
            end_word()
            heredocs.append((heredoc.group(1) == "-", heredoc.group(3)))
            i = heredoc.end()
            continue
        if char == "\n":
            end_command("\n")
            i += 1
            for strip_tabs, delimiter in heredocs:
                while i < len(script):
                    newline = script.find("\n", i)
                    newline = len(script) if newline < 0 else newline
                    line = script[i:newline]
                    i = newline + 1
                    if (line.lstrip("\t") if strip_tabs else line) == delimiter:
                        break
            heredocs = []
            continue
        definition = FUNCTION_PARENTHESES.match(script, i) if char == "(" else None
        if definition:
            end_word()
            open_blocks()
            if len(words) == 1:
                define(words[0])
                words = []
            if before_definition is not None and not words:
                i = definition.end()
                continue
        if char in ";&|()":
            pair = script[i : i + 2]
            separator = pair if pair in ("&&", "||", "|&") else char
            if char == "&" and (script[i - 1 : i] in ("<", ">") or pair == "&>"):
                separator = ""  # a redirection such as `2>&1`
            end_command(separator)
            if char == "(":
                open_block(outer, own=True)
            elif char == ")" and outer and not conditions:  # not a `case` pattern
                functions, conditions, closed, before_list = outer.pop()
            i += len(separator) or 1
            continue
        elif char in "<> \t\r":
            end_word()
        else:
            word.append(char)
            in_word = True
        i += 1
    end_command()
    for command in commands:
        program, arguments = _program(command)
        if program in SHELLS and "-c" in arguments:
            position = arguments.index("-c") + 1
            if position < len(arguments):
                nested.extend(shell_commands(arguments[position]))
        elif program == "find":
            for found in _find_actions(arguments):
                nested.extend(shell_commands(shlex.join(found)))
    return commands + nested


def _compound_prefix(words: list[str]) -> int:
    """How many words such as `then` or `if` stand before a command."""
    count = 0
    while words[count : count + 1] and words[count] in COMPOUND_PREFIXES:
        count += 1
    return count


def _find_actions(arguments: list[str]) -> list[list[str]]:
    """The commands a `find` runs, each up to its own `;` or `{} +`: a later
    word that reads like an action is that command's text."""
    actions, position = [], 0
    while position < len(arguments):
        position += 1
        if arguments[position - 1] not in FIND_RUNS:
            continue
        start = position
        while position < len(arguments) and not (
            arguments[position] == ";"
            or arguments[position - 1 : position + 1] == ["{}", "+"]
        ):
            position += 1
        actions.append(arguments[start:position])
    return actions


def _program(command: list[str]) -> tuple[str, list[str]]:
    """The program a simple command runs, past variable assignments and
    wrappers such as `env` or `timeout 60`, and its arguments."""
    words = list(command)
    while words:
        name = words[0].rsplit("/", 1)[-1]
        if re.fullmatch(r"[A-Za-z_]\w*=.*", words[0]):
            words.pop(0)
        elif name in WRAPPERS:
            words.pop(0)
            while words and re.fullmatch(r"-\S*|\d+[smhd]?", words[0]):
                option = words.pop(0)
                if option in WRAPPER_VALUE_OPTIONS and words:
                    words.pop(0)
        else:
            return name, words[1:]
    return "", []


def other_language_calls(script: str, language: str | None) -> list[str]:
    pattern = OTHER_LANGUAGE_PROGRAMS.get(language or "")
    if pattern is None:
        return []
    calls = []
    for command in shell_commands(script):
        program, _ = _program(command)
        if pattern.fullmatch(program):
            calls.append(" ".join(command))
    return calls


def scan_trajectory(path: Path, language: str | None) -> dict:
    """Web tool calls, and shell calls to the other track's language, in the
    agent's ATIF trajectory, when there is one."""
    if not path.is_file():
        return {"checked": False, "violations": [], "language_violations": []}
    try:
        trajectory = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return {"checked": False, "violations": [], "language_violations": []}
    if not isinstance(trajectory, dict) or not isinstance(
        trajectory.get("steps"), list
    ):
        return {"checked": False, "violations": [], "language_violations": []}
    violations, language_violations = [], []
    for index, step in enumerate(trajectory.get("steps") or []):
        if not isinstance(step, dict):
            return {"checked": False, "violations": [], "language_violations": []}
        calls = step.get("tool_calls") or []
        if not isinstance(calls, list) or any(not isinstance(c, dict) for c in calls):
            return {"checked": False, "violations": [], "language_violations": []}
        for call in calls:
            tool = str(call.get("function_name") or call.get("name") or "")
            if tool.lower() in WEB_TOOLS:
                violations.append({"step": index, "tool": tool})
            if not any(h in tool.lower() for h in SHELL_TOOLS):
                continue
            # The command a shell tool ran, not its free-text description.
            arguments = call.get("arguments")
            if isinstance(arguments, dict) and "command" in arguments:
                scripts = _strings(arguments["command"])
            else:
                scripts = _strings(arguments)
            for script in scripts:
                calls = other_language_calls(script, language)
                if calls:
                    language_violations.append(
                        {"step": index, "excerpt": calls[0][:200]}
                    )
                    break
    return {
        "checked": True,
        "violations": violations,
        "language_violations": language_violations,
    }


def grade_script(contract: dict, output_dir: Path) -> dict:
    name = contract.get("script")
    result: dict = {"file": name, "passed": False, "problems": []}
    if not name:
        return {**result, "passed": True}
    path = output_dir / name
    if not path.is_file():
        result["problems"].append(f"{name} was not written")
        return result
    try:
        text = path.read_text(encoding="utf-8")
    except (OSError, UnicodeDecodeError) as exc:
        result["problems"].append(f"{name} cannot be read: {exc}")
        return result
    if not text.strip():
        result["problems"].append(f"{name} is empty")
        return result
    pattern = OTHER_LANGUAGE_IN_SCRIPT.get(contract.get("language") or "")
    if contract.get("language") == "opensas":
        # Quoted data and opensas comments are mentions, not procedure/bridge calls.
        text = re.sub(
            r"/\*.*?\*/|%\*[^;]*;|(?:^|(?<=;))\s*\*[^;]*;"
            r"|'(?:''|[^'])*'|\"(?:\"\"|[^\"])*\"",
            " ",
            text,
            flags=re.DOTALL,
        )
    match = pattern.search(text) if pattern else None
    if match:
        result["problems"].append(f"{name} calls another language: {match.group(0)!r}")
        return result
    result["passed"] = True
    return result


RunScript = Callable[[list[str], Path, float], tuple[int | None, str]]
"""`run(command, cwd, timeout) -> (returncode or None on timeout, output)`."""


def run_script(command: list[str], cwd: Path, timeout: float) -> tuple[int | None, str]:
    try:
        done = subprocess.run(
            command,
            cwd=cwd,
            capture_output=True,
            text=True,
            timeout=timeout,
            check=False,
        )
    except subprocess.TimeoutExpired:
        return None, f"timed out after {timeout:.0f}s"
    except OSError as exc:
        return 127, str(exc)
    return done.returncode, (done.stdout + done.stderr)[-4000:]


def rerun_script(
    contract: dict,
    expected_dir: Path,
    output_dir: Path,
    run: RunScript = run_script,
    timeout: float = RERUN_TIMEOUT_SEC,
) -> dict:
    """Delete the submitted datasets, run the script by its track's
    interpreter from the app directory, and grade what it writes.

    Destructive by design: it runs in the throwaway verifier container.
    """
    name = contract.get("script")
    language = contract.get("language")
    result: dict = {"passed": False, "problems": [], "outputs": []}
    if not name or language not in INTERPRETERS:
        return {**result, "passed": True, "skipped": True}
    script = output_dir / name
    if not script.is_file():
        result["problems"].append(f"{name} was not written")
        return result
    for spec in contract["outputs"]:
        (output_dir / spec["file"]).unlink(missing_ok=True)
    returncode, log = run(
        [INTERPRETERS[language], str(script)], output_dir.parent, timeout
    )
    result.update(returncode=returncode, log=log)
    if returncode != 0:
        result["problems"].append(
            f"{INTERPRETERS[language]} {name} failed"
            + (
                f" with exit code {returncode}"
                if returncode is not None
                else f": {log}"
            )
        )
    outputs = [grade_output(s, expected_dir, output_dir) for s in contract["outputs"]]
    result["outputs"] = outputs
    for output in outputs:
        result["problems"].extend(
            f"rerun {output['file']}: {p}" for p in output["problems"]
        )
    result["passed"] = returncode == 0 and all(o["passed"] for o in outputs)
    return result


def _parquet():
    import pyarrow
    import pyarrow.compute
    import pyarrow.parquet

    return pyarrow, pyarrow.parquet, pyarrow.compute


def _columns(path: Path) -> list[str]:
    if path.suffix == ".csv":
        with path.open(newline="", encoding="utf-8") as handle:
            return next(csv.reader(handle), [])
    if path.suffix == ".parquet":
        _, parquet, _ = _parquet()
        return parquet.read_schema(path).names
    return []


def _input_subjects(input_dir: Path) -> tuple[str | None, list[str]]:
    """The subject column the inputs carry and its values, sorted."""
    tables = [
        p for p in sorted(input_dir.rglob("*")) if p.suffix in (".csv", ".parquet")
    ]
    columns = {p: _columns(p) for p in tables}
    for column in HOLDOUT_INPUT_SUBJECTS:
        holders = [p for p in tables if column in columns[p]]
        if not holders:
            continue
        subjects: set[str] = set()
        for path in holders:
            if path.suffix == ".csv":
                with path.open(newline="", encoding="utf-8") as handle:
                    subjects |= {r[column] for r in csv.DictReader(handle) if r[column]}
            else:
                _, parquet, _ = _parquet()
                values = parquet.read_table(path, columns=[column])[column].to_pylist()
                subjects |= {str(v) for v in values if v not in (None, "")}
        return column, sorted(subjects)
    return None, []


def _same_subject(value: str, drop: set[str]) -> bool:
    """A value of any subject column names a dropped subject: the same id, or
    one of them is the other with a study prefix ("YAMAA-01-101" and "101")."""
    return bool(value) and any(
        value == d or value.endswith(f"-{d}") or d.endswith(f"-{value}") for d in drop
    )


def _named(value: object, contract: dict) -> bool:
    """Whether the prompt names this subject, so a rule there depends on it."""
    named = set(contract.get("named_subjects", ()))
    return value not in (None, "") and _same_subject(str(value), named)


def _csv_line_ending(path: Path) -> str:
    """Keep the authored line ending when rewriting a CSV input."""
    with path.open("rb") as handle:
        return "\r\n" if handle.readline().endswith(b"\r\n") else "\n"


def _subset_inputs(source: Path, target: Path, drop: set[str]) -> None:
    """Copy the input directory without the rows of the dropped subjects, in
    every table and under whichever subject column it carries."""
    for path in sorted(source.rglob("*")):
        dest = target / path.relative_to(source)
        if path.is_dir():
            dest.mkdir(parents=True, exist_ok=True)
            continue
        dest.parent.mkdir(parents=True, exist_ok=True)
        columns = [c for c in HOLDOUT_INPUT_SUBJECTS if c in _columns(path)]
        if columns and path.suffix == ".csv":
            with path.open(newline="", encoding="utf-8") as handle:
                rows = list(csv.reader(handle))
            at = [rows[0].index(c) for c in columns]
            rows = [rows[0]] + [
                r
                for r in rows[1:]
                if not any(i < len(r) and _same_subject(r[i], drop) for i in at)
            ]
            with dest.open("w", newline="", encoding="utf-8") as handle:
                csv.writer(handle, lineterminator=_csv_line_ending(path)).writerows(
                    rows
                )
        elif columns and path.suffix == ".parquet":
            _, parquet, _ = _parquet()
            table = parquet.read_table(path)
            values = [table[c].to_pylist() for c in columns]
            keep = [
                not any(
                    _same_subject("" if v[i] is None else str(v[i]), drop)
                    for v in values
                )
                for i in range(table.num_rows)
            ]
            parquet.write_table(table.filter(keep), dest)
        else:
            shutil.copy2(path, dest)


def _belongs(usubjid: str, drop: set[str]) -> bool:
    return usubjid in drop or any(usubjid.endswith(f"-{d}") for d in drop)


def _restricted_golden(contract: dict, expected_dir: Path, drop: set[str]) -> dict:
    restricted = {}
    for spec in contract["outputs"]:
        with (expected_dir / spec["file"]).open(newline="", encoding="utf-8") as h:
            rows = list(csv.reader(h))
        at = rows[0].index(HOLDOUT_SUBJECT)
        restricted[spec["file"]] = (
            rows,
            [rows[0]] + [r for r in rows[1:] if not _belongs(r[at], drop)],
        )
    return restricted


def _drop_set(contract, expected_dir, subjects: list[str]):
    """The first candidate set of subjects to drop that removes some output
    rows and keeps some in every output, with the restricted goldens."""
    if len(subjects) >= HOLDOUT_EVERY:
        candidates = [subjects[i::HOLDOUT_EVERY] for i in (HOLDOUT_EVERY - 1, 1, 0)]
    else:
        candidates = [[s] for s in reversed(subjects)]
    for candidate in candidates:
        drop = set(candidate)
        restricted = _restricted_golden(contract, expected_dir, drop)
        removes = any(len(kept) < len(full) for full, kept in restricted.values())
        keeps = all(len(kept) > 1 for _, kept in restricted.values())
        if removes and keeps:
            return drop, {name: kept for name, (_, kept) in restricted.items()}
    return None, {}


def held_out_rerun(
    contract: dict,
    expected_dir: Path,
    output_dir: Path,
    reference: Path | None,
    run: RunScript = run_script,
    timeout: float = RERUN_TIMEOUT_SEC,
) -> dict:
    """Rerun without selected subjects, using the restricted golden when it
    agrees with the reference, otherwise the validated reference's answer.

    Validate the reference against the original golden before trusting any
    recomputed answer. Reference crashes and invalid outputs are harness errors.
    Restore the original input and output directories after every exit.
    """
    result: dict = {"checked": False, "passed": True, "problems": [], "notes": []}
    name, language = contract.get("script"), contract.get("language")
    app = output_dir.parent
    input_dir = app / "input"

    def skip(note: str) -> dict:
        result["notes"].append(note)
        return result

    if not name or language not in INTERPRETERS:
        return skip("no script to rerun")
    if reference is None or not reference.is_file():
        return skip("no reference solution")
    try:
        column, subjects = _input_subjects(input_dir)
    except ImportError:
        return skip("parquet inputs need pyarrow")
    if column is None:
        return skip("the inputs carry no subject id")
    if len(subjects) < 2:
        return skip("fewer than two subjects")
    # A rule the prompt writes for a named subject has nothing to apply to once
    # that subject is gone, so a program that checks it would rightly stop.
    subjects = [s for s in subjects if not _named(s, contract)]
    if not subjects:
        return skip("the prompt names every subject")
    drop, restricted = None, {}
    if all(HOLDOUT_SUBJECT in o["columns"] for o in contract["outputs"]):
        drop, restricted = _drop_set(contract, expected_dir, subjects)
    if drop is None:
        drop = set(subjects[HOLDOUT_EVERY - 1 :: HOLDOUT_EVERY] or subjects[-1:])
    result["subject_column"], result["dropped"] = column, sorted(drop)
    work = Path(tempfile.mkdtemp(prefix="yamaa-held-out-"))
    saved_input, saved_output = work / "input", work / "output"
    shutil.copytree(input_dir, saved_input)
    shutil.copytree(output_dir, saved_output)

    def run_and_grade(script: Path, expected: Path) -> tuple[list[str], list[dict]]:
        for spec in contract["outputs"]:
            (output_dir / spec["file"]).unlink(missing_ok=True)
        returncode, log = run([INTERPRETERS[language], str(script)], app, timeout)
        problems = [] if returncode == 0 else [f"{script.name} failed: {log[-300:]}"]
        outputs = []
        for spec in contract["outputs"]:
            graded = grade_output(spec, expected, output_dir)
            outputs.append(graded)
            problems.extend(f"{graded['file']}: {p}" for p in graded["problems"])
        return problems, outputs

    def validate_reference(script: Path, expected: Path) -> list[dict]:
        problems, outputs = run_and_grade(script, expected)
        if problems and problems[0].startswith(f"{name} failed:"):
            raise RuntimeError(f"held-out reference failed: {problems[0]}")
        return outputs

    try:
        own_reference = work / "reference" / name
        own_reference.parent.mkdir()
        shutil.copyfile(reference, own_reference)
        baseline = validate_reference(own_reference, expected_dir)
        if not all(o["passed"] for o in baseline):
            raise RuntimeError("held-out reference does not match the original golden")
        shutil.rmtree(input_dir)
        _subset_inputs(saved_input, input_dir, drop)
        expected = work / "expected"
        expected.mkdir()
        for name_, rows in restricted.items():
            with (expected / name_).open("w", newline="", encoding="utf-8") as h:
                csv.writer(h, lineterminator="\n").writerows(rows)
        reduced = validate_reference(
            own_reference, expected if restricted else expected_dir
        )
        for spec in contract["outputs"]:
            checked = grade_output(spec, output_dir, output_dir)
            if not checked["passed"]:
                raise RuntimeError(f"invalid held-out reference output: {checked}")
        if restricted and all(o["passed"] for o in reduced):
            result["expected_source"] = "restricted_golden"
        else:
            result["expected_source"] = "reference"
            if all(
                grade_output(spec, expected_dir, output_dir)["passed"]
                for spec in contract["outputs"]
            ):
                result["discriminates"] = False
                return skip(
                    "the reference answer does not discriminate after subject removal"
                )
            for spec in contract["outputs"]:
                shutil.copyfile(output_dir / spec["file"], expected / spec["file"])
        result["discriminates"] = True
        result["checked"] = True
        result["problems"], result["outputs"] = run_and_grade(
            output_dir / name, expected
        )
        result["executed"] = not any(
            p.startswith(f"{name} failed:") for p in result["problems"]
        )
        result["passed"] = not result["problems"]
        return result
    finally:
        shutil.rmtree(input_dir, ignore_errors=True)
        shutil.copytree(saved_input, input_dir)
        shutil.rmtree(output_dir, ignore_errors=True)
        shutil.copytree(saved_output, output_dir)
        shutil.rmtree(work, ignore_errors=True)


def _counter(value: object) -> tuple[str, str, str]:
    """An id split around its counter, the part that tells subjects apart: the
    digits it ends in, or its last letter when it ends in none."""
    text = str(value)
    found = re.search(r"([0-9]+|[A-Za-z])[^0-9A-Za-z]*$", text)
    if found is None:
        raise RuntimeError(f"subject {text!r} has no digit or letter to change")
    return text[: found.start(1)], found[1], text[found.end(1) :]


def _counter_domain(counter: str) -> range:
    """Every counter of this one's length and kind: the letters of its case, or
    the numbers of as many digits, zero-padded when it is."""
    if counter.isalpha():
        first = ord("A" if counter.isupper() else "a")
        return range(first, first + 26)
    low = 10 ** (len(counter) - 1)
    if low == 1:
        return range(10)
    return range(low) if counter.startswith("0") else range(low, 10 * low)


def _size(numbers: range) -> int:
    """`len`, which refuses a range past the largest C integer."""
    return max(0, numbers.stop - numbers.start)


def _renamed_subject(value: object, steps: dict[range, int]) -> object:
    """An id of the same length and type, its counter moved by its domain's step."""
    if value in (None, ""):
        return value
    before, counter, after = _counter(value)
    domain = _counter_domain(counter)
    letter = counter.isalpha()
    position = (ord(counter) if letter else int(counter)) - domain.start
    moved = domain[(position + steps[domain]) % _size(domain)]
    changed = chr(moved) if letter else str(moved).zfill(len(counter))
    return type(value)(before + changed + after)


def _counter_step(domain: range, values: set, offset: int, contract: dict) -> int:
    """How far to move one domain's counters: past every id the inputs hold if
    there is room, else keeping their order, else around the whole domain."""
    counters = [_counter(value)[1] for value in values]
    used = [ord(c) if c.isalpha() else int(c) for c in counters]
    up, down = domain[-1] - max(used), min(used) - domain[0]
    span = max(used) - min(used)
    for choices in (
        range(span + 1, up + 1),
        range(-down, -span),
        range(1, up + 1),
        range(-down, 0),
        range(1, _size(domain)),
    ):
        for attempt in range(min(_size(choices), 1000)):
            step = choices[(offset + attempt) % _size(choices)]
            renamed = (_renamed_subject(value, {domain: step}) for value in values)
            if not any(_named(value, contract) for value in renamed):
                return step
    raise RuntimeError("every renamed subject would be one the prompt names")


def _rename_subjects(
    source: Path, target: Path, offset: int, contract: dict | None = None
) -> bool:
    """Change subject ids, each to one of its own length and type.

    A program may size a text column for the ids it was given, so a longer id
    would test that size and not the derivation. A subject the contract's
    prompt names keeps its id: the prompt still says the old one, so a renamed
    subject would no longer be the one it means.
    """
    contract = contract or {}
    shutil.copytree(source, target)
    tables = {
        path: [c for c in HOLDOUT_INPUT_SUBJECTS if c in _columns(path)]
        for path in sorted(target.rglob("*"))
        if path.is_file()
    }
    domains: dict[range, set] = {}
    for path, columns in tables.items():
        if not columns:
            continue
        if path.suffix == ".csv":
            _, rows = read_rows(path)
            values = {row[c] for row in rows for c in columns}
        else:
            _, parquet, _ = _parquet()
            table = parquet.read_table(path, columns=columns)
            values = {v for c in columns for v in table[c].to_pylist()}
        for value in values:
            if value not in (None, "") and not _named(value, contract):
                domains.setdefault(_counter_domain(_counter(value)[1]), set()).add(
                    value
                )
    steps = {
        domain: _counter_step(domain, values, offset, contract)
        for domain, values in domains.items()
    }

    def rename(value: object) -> object:
        return value if _named(value, contract) else _renamed_subject(value, steps)

    changed = False
    for path, columns in tables.items():
        if not columns:
            continue
        changed = True
        if path.suffix == ".csv":
            header, rows = read_rows(path)
            line_ending = _csv_line_ending(path)
            with path.open("w", newline="", encoding="utf-8") as handle:
                writer = csv.DictWriter(
                    handle, fieldnames=header, lineterminator=line_ending
                )
                writer.writeheader()
                writer.writerows(
                    {k: rename(v) if k in columns else v for k, v in row.items()}
                    for row in rows
                )
        else:
            arrow, parquet, _ = _parquet()
            table = parquet.read_table(path)
            for column in columns:
                field = table.schema.field(column)
                values = [rename(v) for v in table[column].to_pylist()]
                table = table.set_column(
                    table.schema.get_field_index(column),
                    field,
                    arrow.array(values, type=field.type),
                )
            parquet.write_table(table, path)
    return changed


def _declared_input_changes() -> dict[
    str, tuple[frozenset[str], dict[str, dict[str, list[str]]]]
]:
    """Read per-benchmark scaling and text substitutions from one declaration.

    A list names measurement columns. A profile may additionally name exact
    text substitutions, cycling through each source value's replacements.
    An empty replacement exercises a missing unit alongside changed units.
    The same file is staged beside the grader in every built verifier.
    Missing or malformed declarations fail closed.
    """
    global _DECLARED_INPUT_CHANGES
    if _DECLARED_INPUT_CHANGES is None:
        path = Path(__file__).with_name("measurements.json")
        try:
            data = json.loads(path.read_text(encoding="utf-8"))
        except (OSError, ValueError) as exc:
            raise RuntimeError(
                f"cannot load declared input changes from {path}"
            ) from exc
        if not isinstance(data, dict):
            raise ValueError(f"{path} must map benchmarks to input changes")
        declared = {}
        for benchmark, profile in data.items():
            if isinstance(profile, list):
                columns, substitutions = profile, {}
            elif isinstance(profile, dict) and profile.keys() <= {
                "measurements",
                "substitutions",
            }:
                columns = profile.get("measurements", [])
                substitutions = profile.get("substitutions", {})
            else:
                raise ValueError(f"{path}: {benchmark} has an invalid profile")
            if not isinstance(columns, list) or not all(
                isinstance(column, str) for column in columns
            ):
                raise ValueError(
                    f"{path}: {benchmark} must map to a list of column names"
                )
            if not isinstance(substitutions, dict) or not all(
                isinstance(column, str)
                and isinstance(values, dict)
                and values
                and all(
                    isinstance(before, str)
                    and before
                    and isinstance(replacements, list)
                    and replacements
                    and all(
                        isinstance(after, str) and before != after
                        for after in replacements
                    )
                    for before, replacements in values.items()
                )
                for column, values in substitutions.items()
            ):
                raise ValueError(f"{path}: {benchmark} has invalid substitutions")
            declared[benchmark] = (
                frozenset(column.upper() for column in columns),
                {column.upper(): values for column, values in substitutions.items()},
            )
        _DECLARED_INPUT_CHANGES = declared
    return _DECLARED_INPUT_CHANGES


def _completes_partial(row: dict, column: str) -> bool:
    """Whether `<name>_IMP` completes a partial date that `<name>` collected."""
    collected = row.get(column[:-4]) if column.upper().endswith("_IMP") else None
    return isinstance(collected, str) and bool(PARTIAL_DATE.match(collected))


def _perturb_values(
    input_dir: Path, randomizer: random.Random, benchmark: str | None = None
) -> list[dict]:
    """Change supported measurements and complete dates in existing inputs.

    One date shift is shared by every table, preserving chronology and joins
    among complete dates. Partial dates, separate year/month/day items and
    interval strings stay intact, so their alignment with complete dates can
    change. A completed date stored beside its partial one stays with it, or the
    inputs would disagree on one date. Identifiers, missing values and
    categorical codes stay intact.
    The reference computes the answers; changes are recorded for replay.

    A benchmark may declare extra measurement columns and exact text
    substitutions in measurements.json. These changes apply only to that
    benchmark.
    """
    date_shift = randomizer.randint(1, 7)
    age_shift = randomizer.choice((1, 2, 3))
    factor = randomizer.choice((1.01, 1.02, 1.03))
    measurements = {
        "HEIGHT",
        "HEIGHTCM",
        "HEIGHTBL",
        "HT",
        "WEIGHT",
        "WEIGHTKG",
        "WEIGHTBL",
        "WT",
        "LBORRES",
        "LBSTRESN",
        "VSORRES",
        "VSSTRESN",
    }
    declared, substitutions = _declared_input_changes().get(
        benchmark, (frozenset(), {})
    )
    replacements = {
        column: {before: cycle(values) for before, values in sources.items()}
        for column, sources in substitutions.items()
    }
    scalable = measurements | declared
    # A stored age group may be sponsor-defined. Without its rule, leave ages
    # unchanged across every joined input rather than create inconsistent groups.
    grouped_ages = any(
        column.upper().startswith("AGEGR")
        for path in input_dir.rglob("*")
        if path.suffix in {".csv", ".parquet"}
        for column in _columns(path)
    )
    changes = []

    def change(column: str, value: object, kind=None) -> object:
        if value is None or value == "":
            return value
        name = column.upper()
        if isinstance(value, str) and value in replacements.get(name, {}):
            return next(replacements[name][value])
        if isinstance(value, (date, datetime)):
            return value + timedelta(days=date_shift)
        if isinstance(value, str):
            try:
                if re.fullmatch(r"\d{4}-\d{2}-\d{2}(?:T.*)?", value):
                    parsed = (
                        date.fromisoformat(value)
                        if len(value) == 10
                        else datetime.fromisoformat(value)
                    )
                    shifted = parsed + timedelta(days=date_shift)
                    if isinstance(shifted, datetime):
                        # Challenge the date without widening the authored time
                        # precision or changing its fractional/offset spelling.
                        return shifted.date().isoformat() + value[10:]
                    return shifted.isoformat()
            except ValueError:
                pass
        if grouped_ages and name in {"AGE", "AGE_YEARS"}:
            return value
        if name not in scalable and name not in {"AGE", "AGE_YEARS"}:
            return value
        if isinstance(value, bool):
            return value
        try:
            number = float(value)
        except (ValueError, TypeError):
            return value
        if not math.isfinite(number):
            return value
        if name in {"AGE", "AGE_YEARS"}:
            updated = number + age_shift
        else:
            # Fixed decimal places can erase a nonzero measurement. Scale its
            # decimal value instead, retaining the precision of small inputs.
            if kind is not None and arrow.types.is_decimal(kind):
                # Arrow decimal precision can exceed the ambient Decimal context.
                # Reserve the multiplier's digits before any arithmetic, then
                # admit the result into the field's declared precision and scale.
                with localcontext() as context:
                    context.prec = kind.precision + 4
                    context.rounding = ROUND_HALF_EVEN
                    context.traps[Inexact] = False
                    context.traps[Rounded] = False
                    original = Decimal(str(value))
                    quantum = Decimal(1).scaleb(-kind.scale)
                    maximum = Decimal(10**kind.precision - 1).scaleb(-kind.scale)
                    updated = (original * Decimal(str(factor))).quantize(quantum)
                    updated = min(maximum, max(-maximum, updated))
                    if updated == original and original:
                        step = quantum if original > 0 else -quantum
                        candidate = original + step
                        # At a precision edge, change by one quantum inward.
                        updated = (
                            candidate
                            if -maximum <= candidate <= maximum
                            else original - step
                        )
                    return updated
            updated = Decimal(str(value)) * Decimal(str(factor))
            if isinstance(value, int):
                updated = int(
                    updated.to_integral_value(
                        rounding=ROUND_CEILING if number > 0 else ROUND_FLOOR
                    )
                )
                if kind is not None and arrow.types.is_integer(kind):
                    signed = arrow.types.is_signed_integer(kind)
                    lower = -(1 << (kind.bit_width - 1)) if signed else 0
                    upper = (1 << (kind.bit_width - int(signed))) - 1
                    updated = min(upper, max(lower, updated))
                    if updated == value and value:
                        updated = value - 1 if value > 0 else value + 1
                return updated
            if isinstance(value, str):
                return format(updated.normalize(), "f")
            updated = float(updated)
        if isinstance(value, str):
            return str(int(updated)) if updated.is_integer() else str(updated)
        return int(updated) if isinstance(value, int) else updated

    for path in sorted(input_dir.rglob("*")):
        if path.suffix not in {".csv", ".parquet"}:
            continue
        if path.suffix == ".csv":
            columns, rows = read_rows(path)
            kinds = {}
        else:
            arrow, parquet, _ = _parquet()
            table = parquet.read_table(path)
            columns, rows = table.column_names, table.to_pylist()
            kinds = {field.name: field.type for field in table.schema}
        counts = {}
        for row in rows:
            # A textual standardized result follows its numeric partner only
            # when it represents the same number, preserving missing/categories.
            partners = {}
            for domain in ("LB", "VS"):
                numeric, textual = domain + "STRESN", domain + "STRESC"
                if numeric in row and textual in row:
                    try:
                        if Decimal(str(row[numeric])) == Decimal(str(row[textual])):
                            partners[textual] = numeric
                    except InvalidOperation:
                        pass
            updated = {}
            for column in columns:
                before = row[column]
                if _completes_partial(row, column):
                    updated[column] = before
                    continue
                after = change(column, before, kinds.get(column))
                if column in kinds:
                    after = arrow.scalar(after, type=kinds[column]).as_py()
                updated[column] = after
            # Match text to the numeric value actually stored in its schema,
            # after changing all numeric fields regardless of column order.
            for textual, numeric in partners.items():
                if updated[numeric] != row[numeric]:
                    updated[textual] = display(updated[numeric])
            for column in columns:
                before, after = row[column], updated[column]
                if after != before:
                    row[column] = after
                    counts[column] = counts.get(column, 0) + 1
        if not counts:
            continue
        changes.append({"file": str(path.relative_to(input_dir)), "columns": counts})
        if path.suffix == ".csv":
            line_ending = _csv_line_ending(path)
            with path.open("w", newline="", encoding="utf-8") as handle:
                writer = csv.DictWriter(
                    handle, fieldnames=columns, lineterminator=line_ending
                )
                writer.writeheader()
                writer.writerows(rows)
        else:
            parquet.write_table(
                arrow.Table.from_pylist(rows, schema=table.schema), path
            )
    return changes


def challenge_rerun(
    contract: dict,
    expected_dir: Path,
    output_dir: Path,
    reference: Path | None,
    run: RunScript = run_script,
) -> dict:
    """Recompute answers after changing identifiers and derivation inputs.

    Validate the reference on the original golden first. A reference failure
    is a harness error, never an exemption from a required challenge.
    """
    result = {"checked": False, "passed": True, "problems": []}
    if not contract.get("challenge_required"):
        return result
    if reference is None or not reference.is_file():
        raise RuntimeError("required challenges have no reference solution")
    app, name = output_dir.parent, contract["script"]
    interpreter = INTERPRETERS[contract["language"]]
    with tempfile.TemporaryDirectory(prefix="yamaa-challenges-") as temporary:
        work = Path(temporary)
        shutil.copytree(app / "input", work / "original-input")
        shutil.copytree(output_dir, work / "original-output")
        agent = work / "agent" / name
        agent.parent.mkdir()
        shutil.copyfile(output_dir / name, agent)

        def execute(script: Path) -> None:
            for spec in contract["outputs"]:
                (output_dir / spec["file"]).unlink(missing_ok=True)
            code, log = run([interpreter, str(script)], app, RERUN_TIMEOUT_SEC)
            if code != 0:
                raise RuntimeError(f"challenge reference failed: {log[-1000:]}")

        try:
            execute(reference)
            baseline = [
                grade_output(s, expected_dir, output_dir) for s in contract["outputs"]
            ]
            if not all(o["passed"] for o in baseline):
                raise RuntimeError(
                    "challenge reference does not match the original golden"
                )
            seed = contract.get("challenge_seed", CHALLENGE_SEED)
            randomizer = random.Random(f"{seed}:{contract['benchmark']}")
            offset = randomizer.randrange(1000000, 9000000)
            # Protocol 6 drew a second number here. Drawing it still gives each
            # benchmark the same changed measurements and dates.
            randomizer.randrange(10000000, 99999999)
            result["seed"], result["identifier_offset"] = seed, offset
            if not _rename_subjects(
                work / "original-input",
                work / "renamed-input",
                offset,
                contract,
            ):
                raise RuntimeError(
                    "required challenges have no subject identifiers to rename"
                )
            result["value_changes"] = _perturb_values(
                work / "renamed-input", randomizer, contract["benchmark"]
            )
            shutil.rmtree(app / "input")
            shutil.copytree(work / "renamed-input", app / "input")
            execute(reference)
            expected = work / "expected"
            expected.mkdir()
            for spec in contract["outputs"]:
                # Validate keys, parsing and columns before trusting this answer.
                checked = grade_output(spec, output_dir, output_dir)
                if not checked["passed"]:
                    raise RuntimeError(f"invalid challenge reference output: {checked}")
                shutil.copyfile(output_dir / spec["file"], expected / spec["file"])
            if all(
                grade_output(s, expected_dir, output_dir)["passed"]
                for s in contract["outputs"]
            ):
                raise RuntimeError(
                    "the reference ignored the changed subject identifiers"
                )
            result["checked"] = True
            for spec in contract["outputs"]:
                (output_dir / spec["file"]).unlink(missing_ok=True)
            code, log = run([interpreter, str(agent)], app, RERUN_TIMEOUT_SEC)
            result["executed"] = code == 0
            problems = [] if code == 0 else [f"script failed: {log[-1000:]}"]
            result["outputs"] = []
            for spec in contract["outputs"]:
                checked = grade_output(spec, expected, output_dir)
                result["outputs"].append(checked)
                problems.extend(f"{checked['file']}: {p}" for p in checked["problems"])
            result["problems"] = problems
            result["passed"] = not result["problems"]
        finally:
            shutil.rmtree(app / "input", ignore_errors=True)
            shutil.copytree(work / "original-input", app / "input")
            shutil.rmtree(output_dir, ignore_errors=True)
            shutil.copytree(work / "original-output", output_dir)
    return result


def _accuracies(outputs: list[dict]) -> tuple[float, float]:
    scores = []
    for unit in ("cells", "rows"):
        numerator = denominator = 0
        for output in outputs:
            weight = output.get(f"scored_{unit}", output[f"expected_{unit}"])
            # An empty expected dataset still requires a correctly shaped file.
            denominator += weight or 1
            numerator += (
                output[f"matched_{unit}"] if weight else float(output["passed"])
            )
        scores.append(numerator / denominator if denominator else 0.0)
    return tuple(scores)


def grade(
    contract: dict,
    expected_dir: Path,
    output_dir: Path,
    trajectory: Path,
    *,
    rerun: bool = False,
    run: RunScript = run_script,
    reference: Path | None = None,
    require_trajectory: bool = False,
) -> dict:
    outputs = [grade_output(s, expected_dir, output_dir) for s in contract["outputs"]]
    script = grade_script(contract, output_dir)
    network = scan_trajectory(trajectory, contract.get("language"))
    reproduced = (
        rerun_script(contract, expected_dir, output_dir, run)
        if rerun and script["passed"]
        else {"passed": not rerun, "skipped": not rerun, "problems": [], "outputs": []}
    )
    if rerun and not script["passed"]:
        reproduced["problems"].append("no script to rerun")
    held_out = (
        held_out_rerun(contract, expected_dir, output_dir, reference, run)
        if rerun and script["passed"] and reproduced.get("returncode") == 0
        else {"checked": False, "passed": True, "problems": [], "notes": []}
    )
    challenge = (
        challenge_rerun(contract, expected_dir, output_dir, reference, run)
        if rerun and script["passed"] and reproduced.get("returncode") == 0
        else {"checked": False, "passed": True, "problems": []}
    )
    eligible = (
        script["passed"]
        and not network["violations"]
        and not network["language_violations"]
        and (network["checked"] or not require_trajectory)
    )
    scores = [_accuracies(outputs)]
    if rerun:
        if reproduced.get("returncode") != 0 or reproduced.get("skipped"):
            eligible = False
        scores.append(_accuracies(reproduced["outputs"]))
        for check in (held_out, challenge):
            if check["checked"]:
                if not check.get("executed"):
                    eligible = False
                scores.append(_accuracies(check["outputs"]))
        if contract.get("challenge_required") and not challenge["checked"]:
            eligible = False
    passed = (
        all(o["passed"] for o in outputs)
        and script["passed"]
        and reproduced["passed"]
        and held_out["passed"]
        and challenge["passed"]
        and not network["violations"]
        and not network["language_violations"]
        and (network["checked"] or not require_trajectory)
    )
    return {
        "benchmark": contract["benchmark"],
        "language": contract.get("language"),
        "passed": passed,
        "reward": {
            "reward": 1.0 if passed else 0.0,
            "cell_accuracy": min(s[0] for s in scores) if eligible else 0.0,
            "row_accuracy": min(s[1] for s in scores) if eligible else 0.0,
            "policy_eligible": float(eligible),
            "web_tool_calls": float(len(network["violations"])),
            "reproduced": 1.0
            if reproduced["passed"] and not reproduced.get("skipped")
            else 0.0,
            "language_violations": float(len(network["language_violations"])),
            "held_out_checked": 1.0 if held_out["checked"] else 0.0,
            "challenge_checked": float(challenge["checked"]),
            "challenge_passed": float(challenge["checked"] and challenge["passed"]),
            **(
                {"held_out": 1.0 if held_out["passed"] else 0.0}
                if held_out["checked"]
                else {}
            ),
        },
        "outputs": outputs,
        "script": script,
        "rerun": reproduced,
        "held_out": held_out,
        "challenge": challenge,
        "network": network,
    }


def write_results(result: dict, out: Path) -> None:
    out.mkdir(parents=True, exist_ok=True)
    (out / "grade.json").write_text(json.dumps(result, indent=2) + "\n")
    for output in result["outputs"]:
        if output["diffs"]:
            with (out / f"diff-{output['file']}").open("w", newline="") as handle:
                writer = csv.DictWriter(
                    handle, fieldnames=["key", "column", "expected", "actual"]
                )
                writer.writeheader()
                writer.writerows(output["diffs"])
    (out / "reward.json").write_text(json.dumps(result["reward"], indent=2) + "\n")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--contract", type=Path, default=Path("/tests/contract.json"))
    parser.add_argument("--expected", type=Path, default=Path("/tests/expected"))
    parser.add_argument("--output", type=Path, default=Path("/app/output"))
    parser.add_argument(
        "--sandbox", action="store_true", help="run submissions as the isolated worker"
    )
    parser.add_argument(
        "--require-trajectory",
        action="store_true",
        help="require a valid agent trajectory",
    )
    parser.add_argument(
        "--trajectory", type=Path, default=Path("/logs/agent/trajectory.json")
    )
    parser.add_argument("--out", type=Path, default=Path("/logs/verifier"))
    parser.add_argument(
        "--rerun",
        action="store_true",
        help="delete the datasets, rerun the script, and grade its output "
        "(destructive: for the verifier container)",
    )
    args = parser.parse_args()
    run = run_script
    if args.sandbox:
        import sandbox

        sandbox.prepare(args.output.parent, args.contract.parent, args.out)
        run = sandbox.run
    contract = json.loads(args.contract.read_text(encoding="utf-8"))
    reference = Path(__file__).resolve().parent / "reference" / contract["script"]
    result = grade(
        contract,
        args.expected,
        args.output,
        args.trajectory,
        rerun=args.rerun,
        reference=reference if reference.is_file() else None,
        run=run,
        require_trajectory=args.require_trajectory
        or os.environ.get("YAMAA_REQUIRE_TRAJECTORY") == "1",
    )
    write_results(result, args.out)
    status = "PASS" if result["passed"] else "FAIL"
    print(f"{status} {contract['benchmark']}: {json.dumps(result['reward'])}")
    for output in result["outputs"]:
        for problem in output["problems"]:
            print(f"  {output['file']}: {problem}")
    for problem in result["script"]["problems"] + result["rerun"]["problems"]:
        print(f"  {problem}")
    for problem in result["held_out"]["problems"]:
        print(f"  held out: {problem}")
    for note in result["held_out"]["notes"]:
        print(f"  held out skipped: {note}")
    for problem in result["challenge"]["problems"]:
        print(f"  challenge: {problem}")
    if not result["network"]["checked"]:
        print("  trajectory audit unavailable")
    for violation in result["network"].get("language_violations", []):
        print(f"  other language at step {violation['step']}: {violation['excerpt']}")


if __name__ == "__main__":
    main()

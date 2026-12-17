"""The dependency lanes must select floors without changing release inputs."""

import json
import os
import re
import subprocess
import tempfile
import tomllib
import unittest
from datetime import datetime, timedelta, timezone
from pathlib import Path
from unittest import mock

from packaging.requirements import Requirement

from tools.ci import dependency_graphs
from tools.ci.dependency_graphs import (
    NOTICES,
    SOURCE_INPUTS,
    assert_msrv,
    holds,
    minimum_cargo,
    minimum_python,
    pin_manifest,
    prepare,
    run_graph,
)
from tools.packaging import generate_third_party_notices as notice_generator
from tools.packaging.check_minimum_rust import minimum as minimum_rust
from tools.paths import ROOT
from tools.tests import support

# Floors by interpreter in python/pyproject.toml. lxml's floor is the same on
# every interpreter; the others split at CPython 3.15.
EARLIER_FLOORS = {
    "lxml": "6.2.1",
    "pandas": "2.3.3",
    "polars": "1.35.2",
    "pyarrow": "23.0.1",
    "pydantic": "2.12.4",
}
PYTHON_315_FLOORS = {
    "lxml": "6.2.1",
    "pandas": "3.0.6",
    "polars": "2.0.0",
    "pyarrow": "26.0.0",
    "pydantic": "2.14.0",
}
# The smallest checkout that a graph's preparation reads: a workspace with no
# member to pin, a lock to drop and a Python project with no requirement.
SCRATCH_CHECKOUT = {
    "rust/Cargo.toml": (
        '[workspace]\nmembers = []\n\n[workspace.package]\nrust-version = "1.82"\n'
    ),
    "rust/Cargo.lock": "version = 4\n",
    "python/pyproject.toml": (
        "[project]\ndependencies = []\n\n"
        "[project.optional-dependencies]\ntest = []\n\n"
        "[dependency-groups]\ntooling = []\n\n"
        "[build-system]\nrequires = []\n"
    ),
    "benchmarks/negative-path-symlink/input/reference/lbref.csv": (
        "LBTESTCD,SEX,ANRHI\nALT,F,33\n"
    ),
}


SEVEN_DAYS = 7 * 24 * 60 * 60
# When a recorded lane starts: its clock reads this before its first command.
LANE_START = datetime(2026, 12, 9, 6, 0, tzinfo=timezone.utc)


def applicable(requirements, python):
    """Specifiers by package for the requirements that apply on one interpreter."""
    selected = {}
    for line in requirements:
        requirement = Requirement(line)
        if requirement.marker is None or requirement.marker.evaluate(
            {"python_version": python}
        ):
            selected.setdefault(requirement.name, []).append(str(requirement.specifier))
    return selected


class DependencyGraphsTests(unittest.TestCase):
    def test_cargo_minimum_syntax_fails_closed(self):
        for value, expected in [
            ("1.0.228", "=1.0.228"),
            (">=0.9.8, <2", "=0.9.8"),
            ("=57.3.0", "=57.3.0"),
        ]:
            with self.subTest(value=value):
                self.assertEqual(minimum_cargo(value), expected)
        for value in ["*", "1", "~1.2", ">1.2.3", "1.2.3 || 2.0.0"]:
            with self.subTest(value=value), self.assertRaises(ValueError):
                minimum_cargo(value)

    def test_pin_manifest_rejects_malformed_shapes_as_value_error(self):
        # Malformed Cargo.toml sections must follow the module's ValueError
        # convention, not escape as AttributeError/TypeError/KeyError.
        for content in [
            'target = "x"\n[dependencies]\nfoo = "1.2.3"\n',
            'dependencies = "x"\n',
            "dependencies = []\n",
            "[dependencies]\nfoo = 123\n",
            "[dependencies]\nfoo = []\n",
            "[dependencies]\nfoo = {}\n",
            "[dependencies]\nfoo = {version = 123}\n",
            '[target]\nx = "y"\n',
        ]:
            with self.subTest(content=content), tempfile.TemporaryDirectory() as td:
                path = Path(td) / "Cargo.toml"
                path.write_text(content)
                with self.assertRaises(ValueError):
                    pin_manifest(path)
        for value in (123, None, b"1.2.3"):
            with self.subTest(value=value), self.assertRaises(ValueError):
                minimum_cargo(value)
            with self.subTest(value=value, python=True), self.assertRaises(ValueError):
                minimum_python(value)

    def test_pin_manifest_pins_string_and_table_dependencies(self):
        with tempfile.TemporaryDirectory() as td:
            path = Path(td) / "Cargo.toml"
            path.write_text(
                '[dependencies]\nfoo = "1.2.3"\nbar = {version = ">=0.9.8, <2"}\n'
                'local = {path = "../local"}\n'
                'vendored = {version = ">=0.2.1, <0.3", path = "../../vendor/v"}\n'
                '[target.x.dependencies]\nbaz = "=2.0.0"\n'
            )
            pin_manifest(path)
            text = path.read_text()
            self.assertIn('foo = "=1.2.3"', text)
            self.assertIn('bar = {version = "=0.9.8"}', text)
            self.assertIn('baz = "=2.0.0"', text)
            self.assertIn('local = {path = "../local"}', text)
            # A vendored crate is a path dependency: its requirement stays.
            self.assertIn(
                'vendored = {version = ">=0.2.1, <0.3", path = "../../vendor/v"}', text
            )

    def test_pin_manifest_pins_every_dependency_table_cargo_reads(self):
        # Cargo still reads the underscore spellings of two tables.
        for table in (
            "dependencies",
            "build-dependencies",
            "build_dependencies",
            "dev-dependencies",
            "dev_dependencies",
        ):
            with self.subTest(table=table), tempfile.TemporaryDirectory() as td:
                path = Path(td) / "Cargo.toml"
                path.write_text(f'[{table}]\nfoo = "1.2.3"\n')
                pin_manifest(path)
                self.assertEqual(path.read_text(), f'[{table}]\nfoo = "=1.2.3"\n')

    def test_python_minimum_preserves_markers_and_extras(self):
        self.assertEqual(
            minimum_python('example[extra]>=2.3; python_version >= "3.12"'),
            'example[extra]==2.3; python_version >= "3.12"',
        )
        with self.assertRaises(ValueError):
            minimum_python("example>2")

    def test_python_minimum_keeps_one_pin_per_marker_split_floor(self):
        pins = [
            minimum_python("example>=1.2; python_version < '3.15'"),
            minimum_python("example>=2.0; python_version >= '3.15'"),
        ]
        self.assertEqual(
            pins,
            [
                'example==1.2; python_version < "3.15"',
                'example==2.0; python_version >= "3.15"',
            ],
        )
        self.assertEqual(applicable(pins, "3.14"), {"example": ["==1.2"]})
        self.assertEqual(applicable(pins, "3.15"), {"example": ["==2.0"]})

    def test_minimum_stage_keeps_the_vendored_parser_and_exact_policy_pins(self):
        locks = {
            name: (ROOT / name).read_bytes()
            for name in ("rust/Cargo.lock", "python/uv.lock")
        }
        with tempfile.TemporaryDirectory() as temporary:
            stage = Path(temporary) / "graph"
            self.assertEqual(prepare(ROOT, stage, "minimum"), "1.82")
            self.assertTrue((stage / ".git").is_dir())
            self.assertEqual(
                subprocess.check_output(["git", "-C", str(stage), "rev-parse", "HEAD"]),
                subprocess.check_output(["git", "-C", str(ROOT), "rev-parse", "HEAD"]),
            )
            self.assertEqual(
                subprocess.check_output(
                    ["git", "-C", str(stage), "ls-files", "rust/Cargo.toml"]
                ),
                b"rust/Cargo.toml\n",
            )
            adapters = tomllib.loads(
                (stage / "rust/crates/yamaa-adapters/Cargo.toml").read_text()
            )["dependencies"]
            self.assertEqual(adapters["toml"]["version"], "=0.9.8")
            self.assertEqual(adapters["arrow-array"]["version"], "=55.2.0")
            parser = adapters["yamaa-saphyr-parser"]
            self.assertEqual(parser["version"], "=0.2.1")
            self.assertEqual(parser["path"], "../../vendor/saphyr-parser")
            self.assertNotIn("saphyr-parser", adapters)
            self.assertNotIn(
                "patch", tomllib.loads((stage / "rust/Cargo.toml").read_text())
            )
            core = tomllib.loads(
                (stage / "rust/crates/yamaa-core/Cargo.toml").read_text()
            )["dependencies"]
            self.assertEqual(core["libm"]["version"], "=0.2.16")
            self.assertFalse((stage / "rust/Cargo.lock").exists())
            self.assertEqual(
                (stage / "python/uv.lock").read_bytes(), locks["python/uv.lock"]
            )
            requirements = (stage / "requirements.in").read_text().splitlines()
            for python, floors in (
                ("3.12", EARLIER_FLOORS),
                ("3.14", EARLIER_FLOORS),
                ("3.15", PYTHON_315_FLOORS),
            ):
                selected = applicable(requirements, python)
                for name, floor in floors.items():
                    with self.subTest(python=python, package=name):
                        self.assertEqual(selected[name], ["==" + floor])
        self.assertEqual(locks, {name: (ROOT / name).read_bytes() for name in locks})

    def test_newest_stage_retains_supported_ranges(self):
        with tempfile.TemporaryDirectory() as temporary:
            stage = Path(temporary) / "graph"
            prepare(ROOT, stage, "newest")
            for path in (
                "rust/crates/yamaa-adapters/Cargo.toml",
                "python/pyproject.toml",
            ):
                with self.subTest(path=path):
                    self.assertEqual(
                        (stage / path).read_bytes(), (ROOT / path).read_bytes()
                    )
            requirements = (stage / "requirements.in").read_text().splitlines()
            for python, floors in (
                ("3.14", EARLIER_FLOORS),
                ("3.15", PYTHON_315_FLOORS),
            ):
                selected = applicable(requirements, python)
                for name, floor in floors.items():
                    with self.subTest(python=python, package=name):
                        self.assertEqual(selected[name], [">=" + floor])
            self.assertFalse((stage / "rust/Cargo.lock").exists())

    def test_prepare_refuses_a_symlinked_python_manifest(self):
        # Internal seam: preserve benchmark links, while rejecting a writable
        # manifest link that an isolated license refresh could follow to source.
        with tempfile.TemporaryDirectory() as temporary:
            checkout = support.Repository(Path(temporary) / "checkout")
            for path, text in SCRATCH_CHECKOUT.items():
                if path != "python/pyproject.toml":
                    checkout.write(path, text)
            target = checkout.write(
                "metadata/pyproject.toml", SCRATCH_CHECKOUT["python/pyproject.toml"]
            )
            linked = checkout.root / "python/pyproject.toml"
            linked.parent.mkdir(parents=True)
            try:
                linked.symlink_to(target)
            except OSError as error:
                self.skipTest(f"symlinks are unavailable: {error}")
            checkout.commit()
            expected = target.read_bytes()
            with self.assertRaisesRegex(ValueError, "symlink"):
                prepare(checkout.root, Path(temporary) / "graph", "newest")
            self.assertEqual(target.read_bytes(), expected)

    def test_the_copy_keeps_a_symbolic_link_a_link(self):
        """A graph tests the checkout as Git holds it: a benchmark whose input
        is a symbolic link, refused for it (FILE-8), keeps the link."""
        with tempfile.TemporaryDirectory() as temporary:
            checkout = support.Repository(Path(temporary) / "checkout")
            for path, text in SCRATCH_CHECKOUT.items():
                checkout.write(path, text)
            linked = Path("benchmarks/negative-path-symlink/input/lbref.csv")
            try:
                (checkout.root / linked).symlink_to("reference/lbref.csv")
            except OSError as error:
                self.skipTest(f"symlinks are unavailable: {error}")
            checkout.commit()
            graph = Path(temporary) / "graph"
            prepare(checkout.root, graph, "newest")
            copied = graph / linked
            self.assertEqual(
                (
                    copied.is_symlink(),
                    os.readlink(copied) if copied.is_symlink() else None,
                ),
                (True, "reference/lbref.csv"),
            )

    def test_destination_cannot_change_source_or_overwrite_existing(self):
        for destination in (ROOT, ROOT / "nested-graph"):
            with self.subTest(destination=destination), self.assertRaises(ValueError):
                prepare(ROOT, destination, "minimum")
        with tempfile.TemporaryDirectory() as temporary, self.assertRaises(ValueError):
            prepare(ROOT, Path(temporary), "newest")

    def test_msrv_rejects_newer_packages_even_after_resolver_fallback(self):
        metadata = {
            "packages": [
                {
                    "name": "allowed",
                    "version": "1.0",
                    "rust_version": "1.82",
                    "edition": "2021",
                },
                {
                    "name": "unspecified",
                    "version": "1.0",
                    "rust_version": None,
                    "edition": "2018",
                },
            ]
        }
        assert_msrv(metadata, "1.82.0")
        for package, needed in (
            ({"rust_version": "1.83.0", "edition": "2021"}, "1.83.0"),
            # Edition 2024 needs Rust 1.85, declared rust-version or not.
            ({"rust_version": None, "edition": "2024"}, "1.85"),
        ):
            newer = {"name": "too-new", "version": "2.0", **package}
            with (
                self.subTest(package=package),
                self.assertRaisesRegex(ValueError, rf"too-new 2\.0 \(Rust {needed}\)"),
            ):
                assert_msrv({"packages": [*metadata["packages"], newer]}, "1.82")

    def test_holds_last_only_while_the_workspace_rust_cannot_lift_them(self):
        # Internal seam: the hold table against the workspace rust-version.
        # The change that raises it to 1.85 must remove the holds with it.
        held = [
            ("cargo", "update", "--package", "ahash", "--precise", "0.8.12"),
            ("cargo", "update", "--package", "const-random", "--precise", "0.1.18"),
            (
                "cargo",
                "update",
                "--package",
                "const-random-macro",
                "--precise",
                "0.1.16",
            ),
        ]
        self.assertEqual(holds(minimum_rust()), held, "workspace rust-version")
        for msrv in ("1.85", "1.85.1", "1.90"):
            with (
                self.subTest(msrv=msrv),
                self.assertRaisesRegex(
                    ValueError,
                    rf"^Rust {re.escape(msrv)} lifts the dependency graph holds of: "
                    r"ahash, const-random, const-random-macro$",
                ),
            ):
                holds(msrv)

    def test_lane_holds_the_resolved_graph_before_it_checks_the_rust(self):
        with tempfile.TemporaryDirectory() as temporary:
            destination = Path(temporary) / "graph"
            destination.mkdir()
            commands = self.lane_commands(ROOT, destination)
        cargo = [
            command
            for command in commands
            if command[0][0] == "cargo" and command[0][1] != "test"
        ]
        rust = destination / "rust"
        self.assertEqual(
            [(arguments[:2], cwd) for arguments, cwd in cargo],
            [
                (("cargo", "generate-lockfile"), rust),
                *[(("cargo", "update"), rust)] * 3,
                (("cargo", "metadata"), rust),
            ],
        )
        self.assertEqual([arguments for arguments, _ in cargo[1:4]], holds("1.82"))

    def lane_commands(
        self, source, destination, effect=None, youngest=None, environments=None
    ):
        """Run a newest lane with each command recorded instead of run.

        The youngest release the canonical lock ships was published at
        `youngest` rather than at a time read from crates.io, under a seven-day
        cooldown, and the clock reads LANE_START plus ten seconds for each
        command already recorded. Each command's environment, as it was when
        the command ran, is appended to `environments`.
        """
        commands = []

        def record(arguments, cwd, env):
            commands.append((tuple(arguments), cwd))
            if environments is not None:
                environments.append((tuple(arguments), dict(env or {})))

        def run(arguments, cwd=None, env=None, **_):
            record(arguments, cwd, env)
            if effect is not None:
                effect(arguments)
            return subprocess.CompletedProcess(arguments, 0)

        def check_output(arguments, cwd=None, env=None, text=False, **_):
            record(arguments, cwd, env)
            if arguments[:2] == ["cargo", "metadata"]:
                return json.dumps({"packages": []}).encode()
            return "" if text else b""

        def clock():
            return LANE_START + timedelta(seconds=10 * len(commands))

        with (
            mock.patch.object(dependency_graphs, "prepare", return_value="1.82"),
            mock.patch.object(
                dependency_graphs,
                "youngest_shipped",
                return_value=(SEVEN_DAYS, youngest),
            ),
            mock.patch.object(dependency_graphs, "now", clock),
            mock.patch.object(dependency_graphs.shutil, "which", return_value="x"),
            mock.patch.object(dependency_graphs.subprocess, "run", run),
            mock.patch.object(
                dependency_graphs.subprocess, "check_output", check_output
            ),
        ):
            run_graph(source, destination, "newest", "3.12")
        return commands

    def test_each_cargo_command_resolves_under_the_cooldown_measured_as_it_starts(
        self,
    ):
        # Internal seam: the environment run_graph gives each command it runs,
        # which no fixture reader observes.
        two_days = 2 * 24 * 60 * 60
        cases = (
            # No shipped release has a publication time: every command keeps
            # the configured cooldown.
            ("no shipped release has a time", None, lambda index: None),
            # Every shipped release is older than the cooldown.
            (
                "every shipped release is older than the cooldown",
                LANE_START - timedelta(seconds=SEVEN_DAYS),
                lambda index: None,
            ),
            # The youngest shipped release is two days old when the lane
            # starts; command `index` starts ten seconds per earlier command
            # later, so its age is that much more.
            (
                "the youngest shipped release is inside the cooldown",
                LANE_START - timedelta(seconds=two_days),
                lambda index: f"{two_days + 10 * index} seconds",
            ),
        )
        for label, youngest, expected in cases:
            with (
                self.subTest(case=label),
                tempfile.TemporaryDirectory() as temporary,
                mock.patch.dict(os.environ),
            ):
                os.environ.pop(dependency_graphs.AGE, None)
                destination = Path(temporary) / "graph"
                destination.mkdir()
                environments = []
                self.lane_commands(
                    ROOT, destination, youngest=youngest, environments=environments
                )
                cargo = [
                    (arguments[:2], environment.get(dependency_graphs.AGE))
                    for arguments, environment in environments
                    if arguments[0] == "cargo"
                ]
                self.assertEqual(
                    cargo,
                    [
                        (arguments[:2], expected(index))
                        for index, (arguments, _) in enumerate(environments)
                        if arguments[0] == "cargo"
                    ],
                    label,
                )
                self.assertEqual(
                    [command for command, _ in cargo],
                    [
                        ("cargo", "generate-lockfile"),
                        *[("cargo", "update")] * 3,
                        ("cargo", "metadata"),
                        ("cargo", "test"),
                    ],
                    label,
                )

    def test_lane_regenerates_its_notices_before_it_builds_or_stages(self):
        """Notice checks in a lane cover the graph that the lane resolved."""
        with tempfile.TemporaryDirectory() as temporary:
            destination = Path(temporary) / "graph"
            destination.mkdir()
            commands = self.lane_commands(ROOT, destination)
        python = str(
            destination
            / "python/.venv"
            / ("Scripts/python.exe" if os.name == "nt" else "bin/python")
        )
        install = ("uv", "pip", "install", "--python", python, "--no-deps")

        def step(*prefix):
            """The position of the one command that starts with prefix."""
            [index] = [
                index
                for index, (arguments, _) in enumerate(commands)
                if arguments[: len(prefix)] == prefix
            ]
            return index

        # The copy's own tools write the copy's notices from the resolved lock,
        # before the extension and the R package are built from that graph.
        generate = (python, "-m", "tools.packaging.generate_third_party_notices")
        notices = step(*generate)
        self.assertEqual(
            commands[notices],
            ((*generate, "--write", "--write-python-license"), destination),
        )
        for earlier in (("cargo", "generate-lockfile"), (*install, "--editable")):
            self.assertLess(step(*earlier), notices)
        for later in (
            (*install, "--no-build-isolation"),
            (python, "-m", "tools.commands.python_tests"),
            (python, "-m", "tools.commands.r_tests"),
        ):
            self.assertLess(notices, step(*later))

    def test_lane_runs_the_workspace_tests_through_the_shared_command(self):
        """The lane's workspace tests leave out the host bindings, as CI's do."""
        with tempfile.TemporaryDirectory() as temporary:
            destination = Path(temporary) / "graph"
            destination.mkdir()
            commands = self.lane_commands(ROOT, destination)
        python = str(
            destination
            / "python/.venv"
            / ("Scripts/python.exe" if os.name == "nt" else "bin/python")
        )
        ran = [arguments for arguments, _ in commands]
        self.assertIn((python, "-m", "tools.commands.rust_tests"), ran)
        self.assertNotIn(
            ("cargo", "test", "--locked", "--workspace"),
            [arguments[:4] for arguments in ran],
        )

    def test_lane_refuses_to_change_the_checkout_notices_or_python_manifest(self):
        self.assertEqual(
            NOTICES,
            tuple(
                (directory / notice_generator.NOTICES).relative_to(ROOT).as_posix()
                for directory in notice_generator.copies().values()
            ),
        )
        for changed in (NOTICES[1], "python/pyproject.toml"):
            with self.subTest(path=changed), tempfile.TemporaryDirectory() as temporary:
                source = Path(temporary) / "source"
                destination = Path(temporary) / "graph"
                for path in SOURCE_INPUTS:
                    (source / path).parent.mkdir(parents=True, exist_ok=True)
                    (source / path).write_text("canonical\n")
                destination.mkdir()

                def write_checkout_input(arguments):
                    if "--write" in arguments:
                        (source / changed).write_text("lane\n")

                with self.assertRaisesRegex(RuntimeError, re.escape(changed)):
                    self.lane_commands(source, destination, write_checkout_input)


# A canonical lock with two crates.io releases, a workspace member and a Git
# package, which the cooldown never looks up.
COOLDOWN_LOCK = """version = 4

[[package]]
name = "aged"
version = "1.0.0"
source = "registry+https://github.com/rust-lang/crates.io-index"

[[package]]
name = "fresh"
version = "2.1.0"
source = "registry+https://github.com/rust-lang/crates.io-index"

[[package]]
name = "member"
version = "0.1.0"

[[package]]
name = "from-git"
version = "0.3.0"
source = "git+https://example.invalid/from-git#0123456789"
"""
COOLDOWN_NOW = datetime(2026, 12, 9, 12, 0, tzinfo=timezone.utc)


class LaneCooldownTests(unittest.TestCase):
    # Internal seam: the cooldown a lane derives from the canonical lock and
    # the crates.io index, which a lane run reads from the network.

    def cooldown(self, fresh, lock=COOLDOWN_LOCK):
        """The lane cooldown of a scratch checkout whose `fresh` 2.1.0 record is
        `fresh`, beside a later release of it that the lock does not ship."""
        index = {
            "aged": [{"vers": "1.0.0", "pubtime": "2026-01-01T00:00:00Z"}],
            "fresh": [
                fresh,
                {"vers": "2.2.0", "pubtime": "2026-12-09T11:00:00Z"},
            ],
        }
        with tempfile.TemporaryDirectory() as temporary:
            source = Path(temporary)
            support.write(
                source,
                ".cargo/config.toml",
                '[registry]\nglobal-min-publish-age = "7 days"\n',
            )
            support.write(source, "rust/Cargo.lock", lock)
            configured, youngest = dependency_graphs.youngest_shipped(
                source,
                lambda name: "\n".join(map(json.dumps, index[name])) + "\n",
            )
            self.assertEqual(configured, SEVEN_DAYS)
            return dependency_graphs.lane_cooldown(configured, youngest, COOLDOWN_NOW)

    def test_a_lane_admits_the_youngest_release_the_canonical_lock_ships(self):
        cases = (
            (
                "every shipped release is older than the cooldown",
                {"vers": "2.1.0", "pubtime": "2026-12-01T12:00:00Z"},
                None,
            ),
            (
                "the youngest shipped release is exactly as old as the cooldown",
                {"vers": "2.1.0", "pubtime": "2026-12-02T12:00:00Z"},
                None,
            ),
            # 2 days, 8 hours, 51 minutes and 45 seconds before COOLDOWN_NOW.
            (
                "the youngest shipped release is inside the cooldown",
                {"vers": "2.1.0", "pubtime": "2026-12-07T03:08:15Z"},
                "204705 seconds",
            ),
            (
                "the index gives the shipped release no publication time",
                {"vers": "2.1.0"},
                None,
            ),
        )
        for label, fresh, expected in cases:
            with self.subTest(case=label):
                self.assertEqual(self.cooldown(fresh), expected, label)

    def test_a_shipped_release_the_index_does_not_list_fails_closed(self):
        with self.assertRaisesRegex(
            ValueError, re.escape("crates.io has no release fresh 2.1.0")
        ):
            self.cooldown({"vers": "2.0.0", "pubtime": "2026-12-07T03:08:15Z"})

    def test_publish_ages_read_cargo_units_and_refuse_other_forms(self):
        cases = (
            ("45 seconds", 45),
            ("90 minutes", 90 * 60),
            ("36 hours", 36 * 60 * 60),
            ("1 day", 24 * 60 * 60),
            ("7days", 7 * 24 * 60 * 60),
            ("2 weeks", 14 * 24 * 60 * 60),
        )
        for text, seconds in cases:
            with self.subTest(case=text):
                self.assertEqual(dependency_graphs.publish_age(text), seconds, text)
        for text in ("7", "7 d", "1 month", "seven days", "-1 day", ""):
            with self.subTest(case=text), self.assertRaises(ValueError):
                dependency_graphs.publish_age(text)

    def test_the_repository_cooldown_is_seven_days(self):
        config = tomllib.loads((ROOT / ".cargo/config.toml").read_text())
        self.assertEqual(
            dependency_graphs.publish_age(config["registry"]["global-min-publish-age"]),
            SEVEN_DAYS,
        )

    def test_index_paths_follow_the_sparse_index_layout(self):
        # The layout of the Cargo book's "Index Format": one- and two-letter
        # names under their length, three-letter names under 3 and their first
        # letter, and longer names under their first two pairs of letters, all
        # in lowercase.
        cases = (
            ("a", "1/a"),
            ("ab", "2/ab"),
            ("abc", "3/a/abc"),
            ("serde_json", "se/rd/serde_json"),
            ("Cargo", "ca/rg/cargo"),
        )
        for name, path in cases:
            with self.subTest(case=name):
                self.assertEqual(dependency_graphs.index_path(name), path, name)


if __name__ == "__main__":
    unittest.main()

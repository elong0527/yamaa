"""The crates that crates.io receives: which they are, what their manifests
declare, what their packages add to the command line's bundle, and how Cargo
is asked to package them."""

import shutil
import subprocess
import tempfile
import tomllib
import unittest
from pathlib import Path
from unittest import mock

from tools.ci.toolchain import channel
from tools.packaging import release_identity
from tools.paths import ROOT, WORKSPACE
from tools.staging import crates_io, engine_bundle
from tools.tests.support import Repository, git, init

VERSION = release_identity.read(ROOT).cargo
# The crates that crates.io receives (#5522): the engine crates and the
# command line, which share the release's version, and the vendored parser,
# which takes it in the staged workspace.
MEMBERS = ("yamaa-core", "yamaa-adapters", "yamaa-application", "yamaa", "yamaa-cli")
PARSER = "yamaa-saphyr-parser"
# The upstream release that the vendored parser is a copy of, its version in
# the checkout (rust/vendor/saphyr-parser/PROVENANCE.md).
UPSTREAM = "0.2.1"
# The members whose tables are generated from Unicode data, which their
# manifests license under Unicode-3.0.
UNICODE = ("yamaa-core", "yamaa-adapters")
# The example that the facade's documentation names
# (rust/crates/yamaa/src/lib.rs), which its package therefore carries.
EXAMPLE = "examples/memory.rs"
CRATE_FILES = sorted(f"{name}-{VERSION}.crate" for name in (*MEMBERS, PARSER))


def declarations(root):
    """Copy what the declaration check reads to `root`/rust: the manifests,
    and the readme, Unicode license and example files that a published crate
    holds."""
    workspace = root / "rust"
    for pattern in (
        "Cargo.toml",
        "crates/*/Cargo.toml",
        "crates/*/README.md",
        "crates/*/unicode/LICENSE.txt",
        f"crates/yamaa/{EXAMPLE}",
        "vendor/*/Cargo.toml",
        "vendor/*/PROVENANCE.md",
    ):
        for path in WORKSPACE.glob(pattern):
            target = workspace / path.relative_to(WORKSPACE)
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(path, target)
    return workspace


class DeclarationTests(unittest.TestCase):
    def test_the_tree_declares_exactly_the_published_crates(self):
        self.assertEqual(crates_io.published(), (*MEMBERS, PARSER))
        self.assertEqual(crates_io.declaration_errors(), [])

    def test_each_declaration_drift_is_refused_with_its_error(self):
        registry = 'publish = ["crates-io"]'
        for case, relative, old, new, error in (
            (
                "a published member that inherits the workspace's refusal",
                "crates/yamaa-core/Cargo.toml",
                registry,
                "publish.workspace = true",
                "crates/yamaa-core/Cargo.toml: yamaa-core is published, so it "
                'declares `publish = ["crates-io"]`',
            ),
            (
                "an unpublished member that names a registry",
                "crates/yamaa-boundary/Cargo.toml",
                "publish.workspace = true",
                registry,
                "crates/yamaa-boundary/Cargo.toml: yamaa-boundary is not "
                "published, so it declares `publish = false`, or inherits it "
                "from the workspace",
            ),
            (
                "a published member without a description",
                "crates/yamaa/Cargo.toml",
                "description = ",
                "# description = ",
                "crates/yamaa/Cargo.toml: yamaa is published without a description",
            ),
            (
                "a vendored crate that is not published",
                "vendor/saphyr-parser/Cargo.toml",
                registry,
                "publish = false",
                "vendor/saphyr-parser/Cargo.toml: yamaa-saphyr-parser is "
                'published, so it declares `publish = ["crates-io"]`',
            ),
            (
                "a vendored crate whose readme is missing",
                "vendor/saphyr-parser/Cargo.toml",
                'readme = "PROVENANCE.md"',
                'readme = "MISSING.md"',
                "vendor/saphyr-parser/Cargo.toml: yamaa-saphyr-parser is "
                "published without its MISSING.md",
            ),
        ):
            with self.subTest(case=case), tempfile.TemporaryDirectory() as directory:
                workspace = declarations(Path(directory))
                path = workspace / relative
                text = path.read_text()
                self.assertEqual(text.count(old), 1)
                path.write_text(text.replace(old, new))
                self.assertEqual(crates_io.declaration_errors(workspace), [error])

    def test_each_missing_file_of_a_published_member_is_refused(self):
        for case, relative, error in (
            (
                "its README",
                "crates/yamaa-cli/README.md",
                "crates/yamaa-cli/Cargo.toml: yamaa-cli is published without its "
                "README.md",
            ),
            (
                "the Unicode license its manifest names",
                "crates/yamaa-core/unicode/LICENSE.txt",
                "crates/yamaa-core/Cargo.toml: yamaa-core is licensed under "
                "Unicode-3.0 without unicode/LICENSE.txt",
            ),
            (
                "the example its documentation names",
                f"crates/yamaa/{EXAMPLE}",
                "crates/yamaa/Cargo.toml: yamaa is published without its "
                "examples/memory.rs",
            ),
        ):
            with self.subTest(case=case), tempfile.TemporaryDirectory() as directory:
                workspace = declarations(Path(directory))
                (workspace / relative).unlink()
                self.assertEqual(crates_io.declaration_errors(workspace), [error])


class StageTests(unittest.TestCase):
    def test_each_member_gains_the_license_its_readme_and_what_its_text_names(self):
        expected = []
        for member in MEMBERS:
            crate = WORKSPACE / "crates" / member
            expected.append((f"crates/{member}/LICENSE", ROOT / "LICENSE"))
            expected.append((f"crates/{member}/README.md", crate / "README.md"))
            if member in UNICODE:
                expected.append(
                    (
                        f"crates/{member}/unicode/LICENSE.txt",
                        crate / "unicode/LICENSE.txt",
                    )
                )
            if member == "yamaa":
                expected.append((f"crates/{member}/{EXAMPLE}", crate / EXAMPLE))
        self.assertEqual(list(crates_io.additions()), expected)

    def test_the_vendored_crates_join_the_bundles_workspace_as_members(self):
        expected = tomllib.loads(engine_bundle.workspace_manifest(crates_io.HOST))
        self.assertEqual(expected["workspace"].pop("exclude"), ["vendor/saphyr-parser"])
        expected["workspace"]["members"] = ["crates/*", "vendor/*"]
        self.assertEqual(tomllib.loads(crates_io.workspace_manifest()), expected)

    def test_a_workspace_that_excludes_another_directory_is_refused(self):
        with tempfile.TemporaryDirectory() as directory:
            workspace = declarations(Path(directory))
            path = workspace / "Cargo.toml"
            old = 'exclude = ["vendor/saphyr-parser"]'
            text = path.read_text()
            self.assertEqual(text.count(old), 1)
            path.write_text(
                text.replace(old, 'exclude = ["vendor/saphyr-parser", "scratch"]')
            )
            with self.assertRaisesRegex(
                ValueError,
                r"must exclude the vendored crates, \['vendor/saphyr-parser'\], and "
                r"nothing else, not \['scratch', 'vendor/saphyr-parser'\]",
            ):
                crates_io.workspace_manifest(workspace)

    def test_undeclared_crates_are_not_staged(self):
        with tempfile.TemporaryDirectory() as directory:
            workspace = declarations(Path(directory) / "tree")
            path = workspace / "crates/yamaa/Cargo.toml"
            path.write_text(path.read_text().replace("description = ", "# "))
            destination = Path(directory) / "staged"
            with self.assertRaisesRegex(
                ValueError, "yamaa is published without a description"
            ):
                crates_io.stage(destination, workspace)
            self.assertFalse(destination.exists())

    def test_the_stage_is_the_command_lines_bundle_with_the_additions(self):
        # The seam is what this stage adds to the bundle and rewrites in it.
        # Cargo trims the bundle's lock, which the bundle's own tests prove
        # (test_engine_bundle.py); here the canonical lock stands in, so this
        # test spawns nothing and reads no registry.
        def untrimmed(workspace, canonical):
            (workspace / "Cargo.lock").write_bytes(canonical.encode("utf-8"))
            return canonical

        with (
            tempfile.TemporaryDirectory() as directory,
            mock.patch.object(engine_bundle, "trim_lock", side_effect=untrimmed),
            mock.patch.object(engine_bundle, "verify_lock", return_value=[]),
            mock.patch.object(
                crates_io.subprocess, "run", side_effect=AssertionError("spawned")
            ),
        ):
            destination = Path(directory) / "rust"
            crates_io.stage(destination)
            staged = sorted(
                path.relative_to(destination).as_posix()
                for path in destination.rglob("*")
                if path.is_file()
            )
            bundle = [relative for relative, _ in engine_bundle.sources(crates_io.HOST)]
            added = [relative for relative, _ in crates_io.additions()]
            self.assertEqual(
                staged, sorted([*bundle, *added, "Cargo.toml", "Cargo.lock"])
            )
            self.assertEqual(
                (destination / "Cargo.toml").read_text(),
                crates_io.workspace_manifest(),
            )
            for relative, path in crates_io.additions():
                self.assertEqual(
                    (destination / relative).read_bytes(), path.read_bytes(), relative
                )
            self.assertEqual(crates_io.crate_files(destination), CRATE_FILES)
            # The vendored parser carries the release's version, and nothing
            # else in its manifest, the requirement on it or the lock moved.
            vendored = "vendor/saphyr-parser/Cargo.toml"
            adapters = "crates/yamaa-adapters/Cargo.toml"
            for relative, old, new in (
                (vendored, f'version = "{UPSTREAM}"', f'version = "{VERSION}"'),
                (
                    adapters,
                    f'{PARSER} = {{ version = "={UPSTREAM}"',
                    f'{PARSER} = {{ version = "={VERSION}"',
                ),
                (
                    "Cargo.lock",
                    f'name = "{PARSER}"\nversion = "{UPSTREAM}"',
                    f'name = "{PARSER}"\nversion = "{VERSION}"',
                ),
            ):
                with self.subTest(file=relative):
                    staged_text = (destination / relative).read_text()
                    self.assertEqual(staged_text.count(new), 1)
                    self.assertEqual(staged_text.count(old), 0)
            sources = dict(engine_bundle.sources(crates_io.HOST))
            self.assertEqual(
                (destination / vendored).read_text(),
                sources[vendored]
                .read_text()
                .replace(f'version = "{UPSTREAM}"', f'version = "{VERSION}"'),
            )


class ReleaseVendoredTests(unittest.TestCase):
    """The version a vendored crate takes in a staged workspace, over a
    workspace of one member and one vendored crate written here."""

    FILES = {
        "Cargo.toml": (
            '[workspace]\nmembers = ["crates/*", "vendor/*"]\n\n'
            '[workspace.package]\nversion = "1.2.3"\n'
        ),
        "crates/reader/Cargo.toml": (
            '[package]\nname = "reader"\nversion.workspace = true\n\n'
            "[dependencies]\n"
            'serde = { version = "0.2.1" }\n'
            'parser = { version = "=0.2.1", path = "../../vendor/parser" }\n'
        ),
        "vendor/parser/Cargo.toml": (
            '[package]\nname = "parser"\nversion = "0.2.1"\nedition = "2021"\n\n'
            '[dependencies]\nother = { version = "0.2.1" }\n'
        ),
        "Cargo.lock": (
            '[[package]]\nname = "other"\nversion = "0.2.1"\n\n'
            '[[package]]\nname = "parser"\nversion = "0.2.1"\n'
            'dependencies = [\n "other",\n]\n\n'
            '[[package]]\nname = "reader"\nversion = "1.2.3"\n'
            'dependencies = [\n "parser",\n]\n'
        ),
    }

    def staged(self, directory, changes=()):
        root = Path(directory)
        for relative, content in self.FILES.items():
            for file, old, new in changes:
                if file == relative:
                    self.assertEqual(content.count(old), 1)
                    content = content.replace(old, new)
            (root / relative).parent.mkdir(parents=True, exist_ok=True)
            (root / relative).write_text(content)
        return root

    def test_the_vendored_crate_its_requirement_and_its_lock_entry_take_the_release(
        self,
    ):
        with tempfile.TemporaryDirectory() as directory:
            root = self.staged(directory)
            crates_io.release_vendored(root)
            self.assertEqual(
                {relative: (root / relative).read_text() for relative in self.FILES},
                {
                    "Cargo.toml": self.FILES["Cargo.toml"],
                    "crates/reader/Cargo.toml": (
                        '[package]\nname = "reader"\nversion.workspace = true\n\n'
                        "[dependencies]\n"
                        'serde = { version = "0.2.1" }\n'
                        'parser = { version = "=1.2.3", path = "../../vendor/parser" }\n'
                    ),
                    "vendor/parser/Cargo.toml": (
                        '[package]\nname = "parser"\nversion = "1.2.3"\n'
                        'edition = "2021"\n\n'
                        '[dependencies]\nother = { version = "0.2.1" }\n'
                    ),
                    "Cargo.lock": (
                        '[[package]]\nname = "other"\nversion = "0.2.1"\n\n'
                        '[[package]]\nname = "parser"\nversion = "1.2.3"\n'
                        'dependencies = [\n "other",\n]\n\n'
                        '[[package]]\nname = "reader"\nversion = "1.2.3"\n'
                        'dependencies = [\n "parser",\n]\n'
                    ),
                },
            )

    def test_a_workspace_whose_three_spellings_are_not_found_is_refused(self):
        for case, change, error in (
            (
                "a requirement that is not exact",
                (
                    "crates/reader/Cargo.toml",
                    'parser = { version = "=0.2.1", ',
                    'parser = { version = "0.2.1", ',
                ),
                r'no member requires parser as `parser = \{ version = "=0\.2\.1",`',
            ),
            (
                "a lock without the crate at its version",
                (
                    "Cargo.lock",
                    'name = "parser"\nversion = "0.2.1"',
                    'name = "parser"\nversion = "0.2.2"',
                ),
                r'Cargo\.lock: `name = "parser"\nversion = "0\.2\.1"` occurs 0 times',
            ),
        ):
            with (
                self.subTest(case=case),
                tempfile.TemporaryDirectory() as directory,
                self.assertRaisesRegex(ValueError, error),
            ):
                crates_io.release_vendored(self.staged(directory, [change]))


class PackageTests(unittest.TestCase):
    """How Cargo is asked to package, with Cargo itself mocked: the release
    compatibility workflow and `make check-repository` run the real one."""

    def package(self, verify, written):
        """Package a staged workspace of one crate, `parser` 1.0.0, with a
        Cargo that writes the `written` crate files. Returns the packaged
        file names, Cargo's call, the scratch root and the calls that asked
        for the documentation."""

        def stage(destination, workspace):
            (destination / "crates/parser").mkdir(parents=True)
            (destination / "Cargo.toml").write_text(
                '[workspace]\nmembers = ["crates/*"]\n'
            )
            (destination / "crates/parser/Cargo.toml").write_text(
                '[package]\nname = "parser"\nversion = "1.0.0"\n'
            )

        def cargo(arguments, **options):
            target = Path(arguments[arguments.index("--target-dir") + 1])
            (target / "package/tmp-registry").mkdir(parents=True)
            for name in written:
                (target / "package" / name).write_bytes(b"")

        with (
            tempfile.TemporaryDirectory() as directory,
            mock.patch.object(crates_io, "stage", side_effect=stage),
            mock.patch.object(crates_io, "outside_checkouts") as outside,
            mock.patch.object(crates_io, "document") as document,
            mock.patch.object(crates_io.subprocess, "run", side_effect=cargo) as run,
        ):
            files = crates_io.package(Path(directory), verify=verify)
            outside.assert_called_once_with(Path(directory))
            [call] = run.call_args_list
            return (
                [path.name for path in files],
                call,
                Path(directory),
                document.call_args_list,
            )

    def test_cargo_packages_the_staged_workspace_with_the_pinned_toolchain(self):
        for verify, flags in ((True, []), (False, ["--no-verify"])):
            with self.subTest(verify=verify):
                files, call, root, documented = self.package(
                    verify, ["parser-1.0.0.crate"]
                )
                self.assertEqual(files, ["parser-1.0.0.crate"])
                # The crates are documented when they are built, after them.
                self.assertEqual(
                    documented,
                    [mock.call(root / "rust", root / "target", WORKSPACE)]
                    if verify
                    else [],
                )
                self.assertEqual(
                    call.args[0],
                    [
                        "cargo",
                        "package",
                        "--workspace",
                        "--locked",
                        *flags,
                        "--target-dir",
                        str(root / "target"),
                    ],
                )
                self.assertEqual(call.kwargs["cwd"], root / "rust")
                self.assertEqual(call.kwargs["env"]["RUSTUP_TOOLCHAIN"], channel())
                self.assertIs(call.kwargs["check"], True)

    def test_the_staged_crates_are_documented_as_docs_rs_marks_its_builds(self):
        with (
            tempfile.TemporaryDirectory() as directory,
            mock.patch.object(crates_io.subprocess, "run") as run,
        ):
            staged, target = Path(directory) / "rust", Path(directory) / "target"
            crates_io.document(staged, target)
        shared = ["--locked", "--target-dir", str(target)]
        self.assertEqual(
            [call.args[0] for call in run.call_args_list],
            [
                # Every crate's documentation builds.
                ["cargo", "doc", "--workspace", "--no-deps", *shared],
                # The facade's has no link that rustdoc cannot resolve.
                [
                    "cargo",
                    "rustdoc",
                    "--package",
                    "yamaa",
                    "--lib",
                    *shared,
                    "--",
                    "--deny",
                    "rustdoc::broken_intra_doc_links",
                ],
            ],
        )
        for call in run.call_args_list:
            with self.subTest(command=call.args[0][1]):
                environment = call.kwargs["env"]
                self.assertEqual(
                    (
                        call.kwargs["cwd"],
                        call.kwargs["check"],
                        environment["RUSTUP_TOOLCHAIN"],
                        environment["DOCS_RS"],
                        environment["RUSTDOCFLAGS"],
                    ),
                    (staged, True, channel(), "1", "--cfg docsrs"),
                )

    def test_another_set_of_crate_files_is_refused(self):
        for case, written in (
            (
                "a crate that is not published",
                ["other-1.0.0.crate", "parser-1.0.0.crate"],
            ),
            ("a published crate that is missing", []),
        ):
            with (
                self.subTest(case=case),
                self.assertRaisesRegex(
                    ValueError, "not the published crates parser-1.0.0.crate"
                ),
            ):
                self.package(True, written)


class DestinationTests(unittest.TestCase):
    """Where the staged workspace may be written."""

    def test_a_directory_inside_a_checkout_is_refused(self):
        with tempfile.TemporaryDirectory() as directory:
            root = init(Path(directory) / "tree").resolve()
            (root / "scratch").mkdir()
            for case, destination in (
                ("a directory of the checkout", root / "scratch"),
                ("a directory still to make", root / "scratch/new/stage"),
            ):
                with (
                    self.subTest(case=case),
                    self.assertRaises(ValueError) as raised,
                ):
                    crates_io.outside_checkouts(destination)
                self.assertEqual(
                    str(raised.exception),
                    f"{destination} is inside the git checkout {root}: stage the "
                    "crates in a directory outside every checkout",
                )

    def test_a_directory_git_finds_no_checkout_above_is_taken(self):
        with (
            tempfile.TemporaryDirectory() as directory,
            mock.patch.object(crates_io, "_git", return_value=None) as asked,
        ):
            crates_io.outside_checkouts(Path(directory) / "new/stage")
            asked.assert_called_once_with(
                Path(directory), "rev-parse", "--show-toplevel"
            )


class PublishTests(unittest.TestCase):
    """What is uploaded, and from which checkout, in a scratch repository with
    the staging and Cargo mocked: a release step runs the real ones."""

    TAG = "yamaa-v1.0.0"
    MANIFEST = "rust/vendor/parser/Cargo.toml"

    def publish(self, prepare, dry_run=False, verify=True, exclude=()):
        """Publish from a scratch checkout that `prepare` arranges; what it
        returns is kept as `self.prepared`. The stage copies the checkout's
        MANIFEST and the files of `self.also`. Cargo's calls, each as
        (arguments, keywords), are kept as `self.cargo`, what was staged, as
        (directory, workspace), as `self.staged`, and the directories asked
        to lie outside every checkout as `self.outside`. Returns the
        checkout."""
        real = subprocess.run
        self.cargo, self.staged, self.outside = [], [], []

        def run(arguments, **keywords):
            if arguments[0] != "cargo":
                return real(arguments, **keywords)
            self.cargo.append((arguments, keywords))
            return None

        with (
            tempfile.TemporaryDirectory() as directory,
            mock.patch.object(
                crates_io,
                "stage",
                side_effect=lambda destination, workspace: self.staged.append(
                    (destination, workspace)
                ),
            ),
            mock.patch.object(
                crates_io,
                "staged_files",
                side_effect=lambda workspace: [
                    workspace.parent / relative
                    for relative in (self.MANIFEST, *self.also)
                ],
            ),
            mock.patch.object(
                crates_io, "published", return_value=("yamaa-core", "yamaa")
            ),
            mock.patch.object(
                crates_io, "outside_checkouts", side_effect=self.outside.append
            ),
            mock.patch.object(crates_io.subprocess, "run", side_effect=run),
        ):
            root = Path(directory) / "tree"
            self.also = ()
            self.prepared = prepare(root)
            crates_io.publish(exclude, dry_run, verify, root)
            return root

    def repository(self, root):
        """A scratch repository that pins a toolchain, holds the file the
        stage copies and ignores `site/`."""
        repository = Repository(root)
        repository.write(
            "rust/rust-toolchain.toml", '[toolchain]\nchannel = "1.90.0"\n'
        )
        repository.write(self.MANIFEST, '[package]\nname = "parser"\n')
        repository.write(".gitignore", "site/\n")
        return repository

    def release(self, root):
        """The checkout of the final release 1.0.0, at its tag."""
        self.repository(root).tag(self.TAG)

    def test_a_release_is_uploaded_from_its_tag_with_the_pinned_toolchain(self):
        for exclude, options in (
            ((), []),
            (
                ("yamaa-core", "yamaa"),
                ["--exclude", "yamaa-core", "--exclude", "yamaa"],
            ),
        ):
            with self.subTest(exclude=exclude):
                root = self.publish(self.release, exclude=exclude)
                [(arguments, keywords)] = self.cargo
                [(directory, workspace)] = self.staged
                self.assertEqual(
                    arguments, ["cargo", "publish", "--workspace", "--locked", *options]
                )
                self.assertEqual(workspace, root / "rust")
                self.assertEqual(directory.name, "rust")
                self.assertEqual(self.outside, [directory.parent])
                self.assertFalse(directory.exists())
                self.assertEqual(keywords["cwd"], directory)
                self.assertEqual(keywords["env"]["RUSTUP_TOOLCHAIN"], "1.90.0")
                self.assertEqual(
                    keywords["env"]["CARGO_RESOLVER_INCOMPATIBLE_PUBLISH_AGE"], "allow"
                )
                self.assertIs(keywords["check"], True)

    def test_a_dry_run_rehearses_on_a_candidate_tree_with_changes(self):
        def candidate(root):
            repository = self.repository(root)
            repository.tag("yamaa-v1.0.0-rc.2")
            repository.write("note", "not committed\n")

        root = self.publish(candidate, dry_run=True, verify=False)
        [(arguments, _)] = self.cargo
        self.assertEqual(
            arguments,
            ["cargo", "publish", "--workspace", "--locked", "--dry-run", "--no-verify"],
        )
        self.assertEqual([workspace for _, workspace in self.staged], [root / "rust"])

    def test_an_upload_from_anything_but_the_release_is_refused(self):
        def candidate(root):
            self.repository(root).tag("yamaa-v1.0.0-rc.2")
            return (
                "release 1.0.0 release candidate 2 is a candidate: a version on "
                "crates.io is permanent, so only a final release is published "
                "there"
            )

        def untagged(root):
            repository = self.repository(root)
            repository.release("1.0.0")
            repository.commit()
            return (
                "tag yamaa-v1.0.0 is not in this checkout: the crates of release "
                "1.0.0 are published from the commit that its tag names"
            )

        def later(root):
            repository = self.repository(root)
            repository.tag(self.TAG)
            tagged = git(root, "rev-parse", "HEAD")
            repository.write("note", "after the release\n")
            repository.commit()
            return (
                f"the checkout is at {git(root, 'rev-parse', 'HEAD')}, not at "
                f"{tagged}, the commit of tag yamaa-v1.0.0: the crates of release "
                "1.0.0 are published from that commit"
            )

        def changed(root):
            repository = self.repository(root)
            repository.tag(self.TAG)
            repository.write("note", "not committed\n")
            return (
                "the checkout holds changes or untracked files: the crates of a "
                "release are published from its commit as it is"
            )

        def ignored(root):
            # git's status is silent about an ignored file, which the stage
            # copies from a vendored crate's directory all the same.
            repository = self.repository(root)
            repository.tag(self.TAG)
            self.also = ("rust/vendor/parser/site/probe.txt",)
            repository.write(self.also[0], "not in the release\n")
            return (
                "rust/vendor/parser/site/probe.txt: the stage copies this file, "
                "which the commit of tag yamaa-v1.0.0 does not hold"
            )

        def empty(root):
            init(root)
            (root / "tools/packaging").mkdir(parents=True)
            (root / release_identity.DECLARATION).write_text('version = "1.0.0"\n')
            return f"{root} is not a git checkout with a commit"

        for prepare in (candidate, untagged, later, changed, ignored, empty):
            with self.subTest(case=prepare.__name__):
                with self.assertRaises(ValueError) as raised:
                    self.publish(prepare)
                self.assertEqual(str(raised.exception), self.prepared)
                self.assertEqual((self.cargo, self.staged), ([], []))

    def test_an_upload_takes_only_published_crates_out_and_always_verifies(self):
        for case, options, dry_run, message in (
            (
                "an upload without its builds",
                {"verify": False},
                False,
                "an upload builds each crate from its package: verify it",
            ),
            (
                "a crate that is not published",
                {"exclude": ("yamaa-r", "yamaa")},
                True,
                "yamaa-r: not a crate that crates.io receives, so it cannot be "
                "excluded",
            ),
        ):
            with self.subTest(case=case):
                with self.assertRaises(ValueError) as raised:
                    self.publish(self.release, dry_run=dry_run, **options)
                self.assertEqual(str(raised.exception), message)
                self.assertEqual((self.cargo, self.staged), ([], []))


class CommandTests(unittest.TestCase):
    """The command line of the tool, with its operations mocked."""

    def test_publish_takes_its_own_options(self):
        for case, argv, expected in (
            ("an upload", ["publish"], ([], False, True)),
            ("a rehearsal", ["publish", "--dry-run"], ([], True, True)),
            (
                "a rehearsal without its builds or one crate",
                ["publish", "--dry-run", "--exclude", "yamaa-core", "--no-verify"],
                (["yamaa-core"], True, False),
            ),
            (
                "an upload without two crates",
                ["publish", "--exclude", "yamaa-core", "--exclude", "yamaa"],
                (["yamaa-core", "yamaa"], False, True),
            ),
        ):
            with (
                self.subTest(case=case),
                mock.patch.object(crates_io, "publish") as publish,
            ):
                crates_io.main(argv)
                publish.assert_called_once_with(*expected)

    def test_a_failure_ends_the_command_with_its_message_or_cargos_status(self):
        for case, argv, error, code in (
            (
                "a refusal",
                ["publish"],
                ValueError("not the release"),
                "not the release",
            ),
            (
                "a directory that exists",
                ["package", "crates"],
                FileExistsError("crates/rust already exists"),
                "crates/rust already exists",
            ),
            (
                "Cargo's own failure",
                ["package", "crates"],
                subprocess.CalledProcessError(101, ["cargo"]),
                101,
            ),
            (
                "an option another command does not take",
                ["check", "--dry-run"],
                None,
                2,
            ),
            (
                "a Cargo option that names another workspace",
                ["publish", "--manifest-path", "elsewhere/Cargo.toml"],
                None,
                2,
            ),
        ):
            with (
                self.subTest(case=case),
                mock.patch.object(crates_io, "publish", side_effect=error),
                mock.patch.object(crates_io, "package", side_effect=error),
                mock.patch("sys.stderr"),
                self.assertRaises(SystemExit) as raised,
            ):
                crates_io.main(argv)
            self.assertEqual(raised.exception.code, code)


if __name__ == "__main__":
    unittest.main()
